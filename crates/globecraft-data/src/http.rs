use crate::network::{
    AIR_QUALITY_USER_AGENT, AIRCRAFT_USER_AGENT, AURORA_USER_AGENT, BOUNDARY_USER_AGENT,
    BUILDING_MODELS_USER_AGENT, CLOUD_USER_AGENT, CYCLONES_USER_AGENT, LIGHTNING_USER_AGENT,
    POINT_CLOUDS_USER_AGENT, RADAR_USER_AGENT, SATELLITES_USER_AGENT, SEARCH_USER_AGENT,
    STREET_PHOTOS_USER_AGENT, SUGGEST_USER_AGENT, TILE_USER_AGENT, TRAFFIC_USER_AGENT,
    USER_DATA_USER_AGENT, VESSELS_USER_AGENT, WAYBACK_USER_AGENT, WEBCAMS_USER_AGENT,
    WIND_USER_AGENT,
};
use std::time::Duration;
const JSON_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const JSON_READ_TIMEOUT: Duration = Duration::from_secs(90);
/// Whole-request ceiling for boundary JSON and PMTiles range reads, including a slow
/// body: connect and read timeouts alone let a trickle last indefinitely.
const BOUNDARY_TOTAL_TIMEOUT: Duration = Duration::from_secs(120);
/// Concurrent PMTiles range reads across every archive. They all come from the same
/// release host, so separate layers share one limit instead of multiplying it.
const BOUNDARY_RANGE_CONCURRENCY: usize = 6;
/// Place search (Nominatim): a stalled connection must not leave the search pending.
const SEARCH_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const SEARCH_TOTAL_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Policy {
    Tile,
    Boundary,
    Wayback,
    Search,
    /// Wikipedia: the beginning of one article.
    Encyclopedia,
    Suggest,
    Cloud,
    Radar,
    Traffic,
    Aircraft,
    Vessels,
    Aurora,
    Satellites,
    /// Map tiles and feature files the user added.
    UserData,
    /// Street-level photos: where they were taken, and the photos.
    StreetPhotos,
    /// The wind (NOAA GFS).
    Wind,
    /// Live webcams: the services' camera lists, and a picked camera's picture.
    Webcams,
    /// Tropical cyclones (GDACS).
    Cyclones,
    /// Lightning flashes (NOAA GOES GLM on AWS).
    Lightning,
    /// Air quality stations (OpenAQ, with the user's key).
    AirQuality,
    /// LiDAR point clouds (IGN LiDAR HD's EPT).
    PointClouds,
    /// Detailed 3D buildings (national 3D Tiles: 3D BAG, basemap.de, swisstopo, PLATEAU).
    BuildingModels,
    /// National terrain models (`tiles::regional`): their servers cut and project each
    /// tile on request, which took ČÚZK 13 to 24 s a tile on 2026-12-08.
    RegionalTerrain,
    /// The global height map (`tiles::global_heights`): one download of about 37 MB.
    GlobalHeights,
    /// Asteroids and comets (JPL) and the Sun as it is now (SDO, NOAA SWPC).
    Space,
}
/// A regional terrain tile's whole request, at most.
const REGIONAL_TERRAIN_TOTAL_TIMEOUT: Duration = Duration::from_secs(60);
/// The global height map's download, at most: long enough for 37 MB at about
/// 0.5 Mbit/s (the tile policy's 15 s cut it off, 2026-12-13).
const GLOBAL_HEIGHTS_TOTAL_TIMEOUT: Duration = Duration::from_secs(600);
/// Redirects followed at most, as reqwest's own policy.
const MAX_REDIRECTS: usize = 10;

/// Redirects of web data the user, a view link or the assistant added: one from a public
/// address to this computer or the local network is refused. Checking the address typed
/// was not enough: a public server answering 302 to `http://192.168.1.1/` sent the
/// request into the user's network (audit 2026-12-01).
fn stay_off_the_local_network(attempt: reqwest::redirect::Attempt) -> reqwest::redirect::Action {
    if attempt.previous().len() >= MAX_REDIRECTS {
        return attempt.error("too many redirects");
    }
    if !redirect_allowed(attempt.previous().first(), attempt.url()) {
        return attempt.error("a redirect to this computer or the local network was refused");
    }
    attempt.follow()
}

/// Whether a request first sent to `from` may follow a redirect to `to`: anywhere,
/// except from a public address into this computer or the local network.
fn redirect_allowed(from: Option<&reqwest::Url>, to: &reqwest::Url) -> bool {
    use globecraft_core::web_address::{host, is_local_host};
    let local = |url: &reqwest::Url| host(url.as_str()).is_none_or(|host| is_local_host(&host));
    !local(to) || from.is_some_and(local)
}

pub(crate) fn client(policy: Policy) -> Result<reqwest::Client, crate::Error> {
    if crate::network::offline() {
        return Err(crate::Error::Offline);
    }
    use std::{
        collections::HashMap,
        sync::{Mutex, OnceLock},
    };
    static CLIENTS: OnceLock<Mutex<HashMap<Policy, reqwest::Client>>> = OnceLock::new();
    let mut clients = CLIENTS
        .get_or_init(Default::default)
        .lock()
        .expect("HTTP client pool poisoned");
    if let Some(client) = clients.get(&policy) {
        return Ok(client.clone());
    }
    let mut builder = reqwest::Client::builder();
    let agent = match policy {
        Policy::Tile | Policy::RegionalTerrain | Policy::GlobalHeights | Policy::Space => {
            TILE_USER_AGENT
        }
        Policy::Search | Policy::Encyclopedia => SEARCH_USER_AGENT,
        Policy::Boundary => BOUNDARY_USER_AGENT,
        Policy::Wayback => WAYBACK_USER_AGENT,
        Policy::Suggest => SUGGEST_USER_AGENT,
        Policy::Cloud => CLOUD_USER_AGENT,
        Policy::Radar => RADAR_USER_AGENT,
        Policy::Traffic => TRAFFIC_USER_AGENT,
        Policy::Aircraft => AIRCRAFT_USER_AGENT,
        Policy::Vessels => VESSELS_USER_AGENT,
        Policy::Aurora => AURORA_USER_AGENT,
        Policy::Cyclones => CYCLONES_USER_AGENT,
        Policy::Lightning => LIGHTNING_USER_AGENT,
        Policy::AirQuality => AIR_QUALITY_USER_AGENT,
        Policy::PointClouds => POINT_CLOUDS_USER_AGENT,
        Policy::BuildingModels => BUILDING_MODELS_USER_AGENT,
        Policy::Satellites => SATELLITES_USER_AGENT,
        Policy::UserData => USER_DATA_USER_AGENT,
        Policy::StreetPhotos => STREET_PHOTOS_USER_AGENT,
        Policy::Wind => WIND_USER_AGENT,
        Policy::Webcams => WEBCAMS_USER_AGENT,
    };
    builder = builder.user_agent(agent);
    match policy {
        Policy::Tile => builder = builder.timeout(Duration::from_secs(15)),
        // HTTP/1.1 only: South Tyrol's GeoServer sends a tile over HTTP/2 in so many
        // small frames that the h2 client ends the connection as a flood
        // ("too_many_data_frames", 2026-12-08).
        Policy::RegionalTerrain => {
            builder = builder
                .http1_only()
                .connect_timeout(JSON_CONNECT_TIMEOUT)
                .timeout(REGIONAL_TERRAIN_TOTAL_TIMEOUT)
        }
        Policy::Boundary => {
            builder = builder
                .connect_timeout(JSON_CONNECT_TIMEOUT)
                .read_timeout(JSON_READ_TIMEOUT)
                .timeout(BOUNDARY_TOTAL_TIMEOUT)
        }
        Policy::Wayback => {
            builder = builder
                .connect_timeout(Duration::from_secs(15))
                .read_timeout(Duration::from_secs(60))
        }
        Policy::Suggest => builder = builder.timeout(Duration::from_secs(8)),
        Policy::Cloud => builder = builder.timeout(Duration::from_secs(65)),
        Policy::Radar | Policy::Traffic => builder = builder.timeout(Duration::from_secs(12)),
        Policy::Aircraft
        | Policy::Aurora
        | Policy::Cyclones
        | Policy::Lightning
        | Policy::AirQuality
        | Policy::PointClouds
        | Policy::BuildingModels
        | Policy::Satellites
        | Policy::Wind => builder = builder.timeout(Duration::from_secs(25)),
        Policy::GlobalHeights => {
            builder = builder
                .connect_timeout(JSON_CONNECT_TIMEOUT)
                .read_timeout(JSON_READ_TIMEOUT)
                .timeout(GLOBAL_HEIGHTS_TOTAL_TIMEOUT)
        }
        // The worldwide ship snapshot is tens of megabytes.
        Policy::Vessels => {
            builder = builder
                .connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(90))
        }
        Policy::UserData | Policy::StreetPhotos | Policy::Webcams => {
            builder = builder
                .connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(60))
                .redirect(reqwest::redirect::Policy::custom(
                    stay_off_the_local_network,
                ))
        }
        // A place search that never answers must end: without a limit its
        // "searching" status stayed for good.
        Policy::Space => {
            builder = builder
                .connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(60))
        }
        Policy::Search | Policy::Encyclopedia => {
            builder = builder
                .connect_timeout(SEARCH_CONNECT_TIMEOUT)
                .timeout(SEARCH_TOTAL_TIMEOUT)
        }
    }
    let client = builder.build()?;
    clients.insert(policy, client.clone());
    Ok(client)
}
/// The semaphore a policy's PMTiles range reads share, when they are limited.
pub(crate) fn range_limit(policy: Policy) -> Option<&'static tokio::sync::Semaphore> {
    static BOUNDARY: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    (policy == Policy::Boundary)
        .then(|| BOUNDARY.get_or_init(|| tokio::sync::Semaphore::new(BOUNDARY_RANGE_CONCURRENCY)))
}
/// A response body of at most `limit` bytes; [`crate::Error::TooLarge`] for a longer one,
/// rather than the first `limit` bytes of it (a cut CSV would load with rows missing).
pub(crate) async fn body(
    request: reqwest::RequestBuilder,
    limit: u64,
) -> Result<Vec<u8>, crate::Error> {
    let response = request.send().await?.error_for_status()?;
    read_limited(response, limit).await
}
pub(crate) async fn read_limited(
    mut response: reqwest::Response,
    limit: u64,
) -> Result<Vec<u8>, crate::Error> {
    if response
        .content_length()
        .is_some_and(|length| length > limit)
    {
        return Err(crate::Error::TooLarge { limit });
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if (bytes.len() + chunk.len()) as u64 > limit {
            return Err(crate::Error::TooLarge { limit });
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
/// A response body, or how long the server asked us to wait (429 Too Many Requests or
/// 503 Service Unavailable, with `Retry-After` in seconds when given).
pub(crate) enum Fetched {
    Body(Vec<u8>),
    RetryAfter(Duration),
}
/// Waited when a server throttles without saying for how long.
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(10);
/// The longest wait honoured; tiles are retried after it whatever the server says.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(120);

/// `body`, but a throttling answer comes back as `Fetched::RetryAfter` instead of an error.
pub(crate) async fn body_or_retry_after(
    request: reqwest::RequestBuilder,
    limit: u64,
) -> Result<Fetched, crate::Error> {
    Ok(match conditional_body(request, limit).await? {
        Conditional::Body { bytes, .. } => Fetched::Body(bytes),
        Conditional::RetryAfter(wait) => Fetched::RetryAfter(wait),
        Conditional::NotModified => {
            return Err(crate::Error::msg(
                "304 Not Modified for an unconditional request",
            ));
        }
    })
}
/// A response to a request that may carry `If-None-Match` or `If-Modified-Since`.
pub(crate) enum Conditional {
    /// The body, with the validators to ask again with.
    Body {
        bytes: Vec<u8>,
        etag: Option<String>,
        last_modified: Option<String>,
    },
    /// 304: what the asker holds is still current.
    NotModified,
    RetryAfter(Duration),
}
/// Like [`body_or_retry_after`], keeping the response's `ETag` and `Last-Modified`
/// and reporting a 304 answer.
pub(crate) async fn conditional_body(
    request: reqwest::RequestBuilder,
    limit: u64,
) -> Result<Conditional, crate::Error> {
    answer(request.send().await?, limit).await
}
/// What an answer whose headers have come says: see [`conditional_body`].
pub(crate) async fn answer(
    response: reqwest::Response,
    limit: u64,
) -> Result<Conditional, crate::Error> {
    let status = response.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS
        || status == reqwest::StatusCode::SERVICE_UNAVAILABLE
    {
        let wait = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok())
            .map_or(DEFAULT_RETRY_AFTER, Duration::from_secs);
        return Ok(Conditional::RetryAfter(wait.min(MAX_RETRY_AFTER)));
    }
    if status == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(Conditional::NotModified);
    }
    let response = response.error_for_status()?;
    let header = |name: reqwest::header::HeaderName| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let (etag, last_modified) = (
        header(reqwest::header::ETAG),
        header(reqwest::header::LAST_MODIFIED),
    );
    let bytes = read_limited(response, limit).await?;
    Ok(Conditional::Body {
        bytes,
        etag,
        last_modified,
    })
}
pub(crate) async fn parse_json(bytes: Vec<u8>) -> Result<serde_json::Value, crate::Error> {
    tokio::task::spawn_blocking(move || serde_json::from_slice(&bytes))
        .await?
        .map_err(Into::into)
}
#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    async fn server(
        responses: Vec<(&'static str, &'static str)>,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let job = tokio::spawn(async move {
            for (status, body) in responses {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = [0u8; 2048];
                let _ = socket.read(&mut request).await.unwrap();
                socket.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
            }
        });
        (url, job)
    }
    #[test]
    fn redirects_from_the_web_stay_off_the_local_network() {
        let url = |text: &str| reqwest::Url::parse(text).unwrap();
        let public = url("https://data.example/a.geojson");
        assert!(redirect_allowed(
            Some(&public),
            &url("https://cdn.example/a")
        ));
        for local in [
            "http://192.168.1.1/admin",
            "http://127.0.0.%31:8080/",
            "http://[::1]/",
            "http://router.local/",
        ] {
            assert!(!redirect_allowed(Some(&public), &url(local)), "{local}");
        }
        // The user's own server on this computer may redirect within it.
        let own = url("http://localhost:8080/tiles");
        assert!(redirect_allowed(
            Some(&own),
            &url("http://127.0.0.1:8080/t")
        ));
    }

    #[tokio::test]
    async fn body_rejects_long_responses_and_http_errors() {
        let (url, job) = server(vec![("200 OK", "hello world"), ("200 OK", "hello")]).await;
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        assert!(matches!(
            body(client.get(&url), 4).await,
            Err(crate::Error::TooLarge { limit: 4 })
        ));
        assert_eq!(body(client.get(&url), 5).await.unwrap(), b"hello");
        job.await.unwrap();
        let (url, job) = server(vec![("500 Server Error", "bad")]).await;
        assert!(matches!(
            body(client.get(url), 100).await,
            Err(crate::Error::Http(_))
        ));
        job.await.unwrap();
    }

    #[tokio::test]
    async fn throttling_answers_say_how_long_to_wait() {
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let (url, job) = server(vec![("429 Too Many Requests\r\nRetry-After: 7", "")]).await;
        assert!(matches!(
            body_or_retry_after(client.get(url), 100).await,
            Ok(Fetched::RetryAfter(wait)) if wait == Duration::from_secs(7)
        ));
        job.await.unwrap();
        let (url, job) = server(vec![("503 Service Unavailable", "")]).await;
        assert!(matches!(
            body_or_retry_after(client.get(url), 100).await,
            Ok(Fetched::RetryAfter(wait)) if wait == DEFAULT_RETRY_AFTER
        ));
        job.await.unwrap();
        let (url, job) = server(vec![("200 OK", "tile")]).await;
        assert!(matches!(
            body_or_retry_after(client.get(url), 100).await,
            Ok(Fetched::Body(bytes)) if bytes == b"tile"
        ));
        job.await.unwrap();
    }
}
