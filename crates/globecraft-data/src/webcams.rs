//! Live webcams (Julien 2026-12-05): public camera lists read every few hours, the
//! picked camera's current picture, sharper pictures and past ones where the service
//! keeps them. Which services and why are in `docs/research/WEBCAM_SOURCES.md`; every
//! one is official or the operator's own list, never a directory of unsecured private
//! cameras.
//!
//! A camera's picture is fetched only from its service's own image hosts
//! ([`WebcamSource::image_hosts`]): an address in a list is not trusted to point
//! anywhere else.
use globecraft_core::math::now_unix;
use std::sync::Arc;
use std::time::Duration;

mod americas;
mod americas_more;
mod archive;
mod asia_pacific;
mod cars;
mod decode;
mod ibi;
mod iteris;
mod keyed_more;
mod nordic;
mod onthesnow;
mod opendatahub;
mod picture;
mod polar;
mod records;
mod roundshot;
mod science;
mod sources;
#[cfg(test)]
mod tests;
mod texas;
mod us_maps;
mod video;
mod weather;
mod windy;

pub use archive::{ArchiveKind, Frame, WebcamArchive};
pub use picture::{PictureAsk, WebcamPick, WebcamPicture};
pub use sources::WebcamSource;
pub use video::WebcamVideo;

/// The lists change by the week (a camera added, one taken down): read again after
/// this, and after a failure this long, then longer.
const REFRESH: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY: Duration = Duration::from_secs(5 * 60);
/// The largest list: DGT's DATEX II publication is about 4 MB, Panomax's 1.4 MB.
const MAX_LIST_BYTES: u64 = 32 * 1024 * 1024;
/// Digitraffic asks every client to name itself in this header.
const DIGITRAFFIC_USER_HEADER: &str = "Digitraffic-User";
const DIGITRAFFIC_USER: &str = "GlobeCraft";

/// How far back a timelapse player goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelapseSpan {
    Day,
    Month,
    Year,
    Lifetime,
}

impl TimelapseSpan {
    pub const ALL: [Self; 4] = [Self::Day, Self::Month, Self::Year, Self::Lifetime];

    pub fn code(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Month => "month",
            Self::Year => "year",
            Self::Lifetime => "lifetime",
        }
    }

    /// The Fluent message naming it.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Day => "webcam-timelapse-day",
            Self::Month => "webcam-timelapse-month",
            Self::Year => "webcam-timelapse-year",
            Self::Lifetime => "webcam-timelapse-lifetime",
        }
    }
}

/// One camera.
#[derive(Clone, Debug, PartialEq)]
pub struct Webcam {
    pub source: WebcamSource,
    pub id: Arc<str>,
    pub name: Arc<str>,
    pub lat: f64,
    pub lon: f64,
    /// The middle of what it sees (degrees clockwise from north), when published.
    pub heading_deg: Option<f32>,
    /// How wide it sees (degrees), when published; 360 for a full panorama.
    pub fov_deg: Option<f32>,
    /// Its current pictures, one per view (a Finnish station turns to two or three),
    /// the first shown first.
    pub views: Arc<[Arc<str>]>,
    /// Its page at the service, when it has one.
    pub page: Option<Arc<str>>,
    /// Seconds between its pictures, when its list says.
    pub interval_secs: Option<u32>,
    /// Its live video (HLS), when it has one on its service's stream hosts: played in
    /// the app ([`WebcamVideo`]) or opened in the browser.
    pub stream: Option<Arc<str>>,
}

/// A view at least this wide is a whole panorama.
const FULL_PANORAMA_DEG: f32 = 359.0;
/// A view at least this wide is shown as a strip to look along.
const WIDE_DEG: f32 = 150.0;

impl Webcam {
    /// A 360° panorama.
    pub fn panorama(&self) -> bool {
        self.fov_deg.is_some_and(|fov| fov >= FULL_PANORAMA_DEG)
    }

    /// Wide enough that its picture is a strip (a panorama or nearly one).
    pub fn wide(&self) -> bool {
        self.fov_deg.is_some_and(|fov| fov >= WIDE_DEG)
    }

    /// Its service's own timelapse players, when it offers them (Windy's free tier
    /// lets them be opened or embedded, not their pictures taken out), by span.
    pub fn timelapses(&self) -> Vec<(TimelapseSpan, String)> {
        if self.source != WebcamSource::Windy {
            return Vec::new();
        }
        TimelapseSpan::ALL
            .into_iter()
            .map(|span| (span, windy::player(&self.id, span)))
            .collect()
    }

    /// How long its picture stays current: a shown picture is fetched again after
    /// this.
    pub fn refresh(&self) -> Duration {
        Duration::from_secs(
            self.interval_secs
                .map_or(self.source.refresh_secs(), u64::from),
        )
    }
}

/// One service's list as it was last read.
#[derive(Default)]
struct Feed {
    fetch: crate::live::Fetch<Vec<Webcam>>,
    cameras: Vec<Webcam>,
}

/// What the webcams are read for, each frame.
pub struct WebcamQuery<'a> {
    /// The layer shows on the Earth.
    pub enabled: bool,
    /// Whether the user has a service on.
    pub source_on: &'a dyn Fn(WebcamSource) -> bool,
    /// Where the view is: Windy is asked for the cameras around it.
    pub view: crate::ViewQuery,
}

/// The cameras of every service, read again every few hours while the layer shows;
/// Windy's around the view.
pub struct LiveWebcams {
    feeds: Vec<(WebcamSource, Feed)>,
    windy: windy::WindyFeed,
    /// The services shown when `current` was put together.
    shown: Vec<WebcamSource>,
    current: Arc<[Webcam]>,
}

impl Default for LiveWebcams {
    fn default() -> Self {
        Self {
            feeds: WebcamSource::ALL
                .into_iter()
                .filter(|source| *source != WebcamSource::Windy)
                .map(|source| (source, Feed::default()))
                .collect(),
            windy: windy::WindyFeed::default(),
            shown: Vec::new(),
            current: Arc::from(Vec::new()),
        }
    }
}

impl LiveWebcams {
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        query: WebcamQuery<'_>,
        repaint: impl Fn() + Send + Sync + Clone + 'static,
    ) {
        let mut changed = false;
        for (source, feed) in &mut self.feeds {
            let source = *source;
            if let Some(cameras) = feed.fetch.receive(source.name()) {
                feed.cameras = cameras;
                changed = true;
            }
            feed.fetch.start_when_due(
                runtime,
                crate::live::ENABLED
                    && query.enabled
                    && (query.source_on)(source)
                    && source.key().is_none_or(|id| crate::keys::get(id).is_some()),
                (Some(REFRESH), RETRY),
                repaint.clone(),
                move || download(source),
            );
        }
        let windy_on = (query.source_on)(WebcamSource::Windy)
            && crate::keys::get(crate::keys::WINDY).is_some();
        changed |= self.windy.update(
            runtime,
            crate::live::ENABLED && query.enabled && windy_on,
            query.view,
            repaint,
        );
        let shown: Vec<WebcamSource> = WebcamSource::ALL
            .into_iter()
            .filter(|source| (query.source_on)(*source))
            .collect();
        if changed || shown != self.shown {
            self.current = self
                .feeds
                .iter()
                .filter(|(source, _)| shown.contains(source))
                .flat_map(|(_, feed)| feed.cameras.iter().cloned())
                .chain(
                    shown
                        .contains(&WebcamSource::Windy)
                        .then(|| self.windy.cameras())
                        .into_iter()
                        .flatten(),
                )
                .collect();
            self.shown = shown;
        }
    }

    /// Every camera shown; the same list until a service's list or the services shown
    /// change.
    pub fn shared_snapshot(&self) -> Arc<[Webcam]> {
        Arc::clone(&self.current)
    }

    /// Cameras as if just read, for tests and screenshots.
    pub fn show_recorded(&mut self, cameras: Vec<Webcam>) {
        for (source, feed) in &mut self.feeds {
            feed.cameras = cameras
                .iter()
                .filter(|camera| camera.source == *source)
                .cloned()
                .collect();
            feed.fetch.loaded();
        }
        self.shown = WebcamSource::ALL.to_vec();
        self.current = cameras.into();
    }

    /// How many cameras each service gave, and why a service's last read failed.
    pub fn sources(&self) -> Vec<SourceStatus> {
        let mut statuses: Vec<SourceStatus> = self
            .feeds
            .iter()
            .map(|(source, feed)| SourceStatus {
                source: *source,
                cameras: feed.cameras.len(),
                error: feed.fetch.error().map(ToString::to_string),
            })
            .collect();
        statuses.push(SourceStatus {
            source: WebcamSource::Windy,
            cameras: self.windy.count(),
            error: self.windy.error(),
        });
        statuses
    }
}

/// One service's state for the Layers pane.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceStatus {
    pub source: WebcamSource,
    pub cameras: usize,
    pub error: Option<String>,
}

/// Reads one service's list and decodes it off the async workers.
async fn download(source: WebcamSource) -> Result<Vec<Webcam>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Webcams)?;
    if source == WebcamSource::Caltrans {
        // Twelve lists, one per district, read one after another; a district that
        // fails leaves the others, and only all failing is an error.
        let mut cameras = Vec::new();
        let mut last_error = None;
        for district in sources::CALTRANS_DISTRICTS {
            let bytes = match crate::http::body(
                client.get(sources::caltrans_list(district)),
                MAX_LIST_BYTES,
            )
            .await
            {
                Ok(bytes) => bytes,
                Err(error) => {
                    crate::log_line!("Caltrans district {district} did not load: {error}");
                    last_error = Some(error);
                    continue;
                }
            };
            let now = now_unix();
            cameras.extend(
                crate::cpu::run(crate::cpu::Service::Features, move || {
                    decode::list(source, &bytes, now)
                })
                .await?,
            );
        }
        return match last_error {
            Some(error) if cameras.is_empty() => Err(error),
            _ => Ok(cameras),
        };
    }
    if source == WebcamSource::Roundshot {
        return roundshot::cameras().await;
    }
    if let Some(cameras) = science::fixed(source).or_else(|| polar::cameras(source)) {
        return Ok(cameras);
    }
    if source == WebcamSource::Illinois {
        return illinois(&client).await;
    }
    let key = match source.key() {
        Some(id) => Some(
            crate::keys::get(id)
                .ok_or_else(|| crate::Error::msg(format!("{} needs a key", source.name())))?,
        ),
        None => None,
    };
    if source == WebcamSource::OnTheSnow {
        return onthesnow::cameras(key.as_deref().unwrap_or_default()).await;
    }
    let mut cameras = Vec::new();
    for request in list_requests(&client, source, key.as_deref()) {
        let bytes = crate::http::body(request, MAX_LIST_BYTES).await?;
        let now = now_unix();
        cameras.extend(
            crate::cpu::run(crate::cpu::Service::Features, move || {
                decode::list(source, &bytes, now)
            })
            .await?,
        );
    }
    if source == WebcamSource::Vancouver {
        return Ok(americas_more::vancouver_views(cameras).await);
    }
    Ok(cameras)
}

/// Illinois' layer, a page of cameras at a time until it says no more follow.
async fn illinois(client: &reqwest::Client) -> Result<Vec<Webcam>, crate::Error> {
    let mut cameras = Vec::new();
    for page in 0..americas_more::ILLINOIS_MAX_PAGES {
        let offset = (page * americas_more::ILLINOIS_PAGE_SIZE).to_string();
        let request = client.get(WebcamSource::Illinois.list()).query(&[
            ("resultOffset", offset.as_str()),
            (
                "resultRecordCount",
                &americas_more::ILLINOIS_PAGE_SIZE.to_string(),
            ),
        ]);
        let bytes = crate::http::body(request, MAX_LIST_BYTES).await?;
        let (found, more) = crate::cpu::run(crate::cpu::Service::Features, move || {
            let json: serde_json::Value = serde_json::from_slice(&bytes)?;
            Ok::<_, crate::Error>((
                americas_more::illinois(&json),
                americas_more::illinois_more(&json),
            ))
        })
        .await?;
        cameras.extend(found);
        if !more {
            break;
        }
    }
    if cameras.is_empty() {
        return Err(crate::Error::msg("Illinois DOT listed no cameras"));
    }
    Ok(cameras)
}

/// The requests that read a service's list: usually one, with the user's key in the
/// way the service asks for it.
fn list_requests(
    client: &reqwest::Client,
    source: WebcamSource,
    key: Option<&str>,
) -> Vec<reqwest::RequestBuilder> {
    let request = client.get(source.list());
    let key = key.unwrap_or_default();
    match source {
        WebcamSource::Digitraffic => {
            vec![request.header(DIGITRAFFIC_USER_HEADER, DIGITRAFFIC_USER)]
        }
        WebcamSource::Nzta => vec![request.header(reqwest::header::ACCEPT, "application/json")],
        WebcamSource::Ibi(_) => vec![request.query(&[("key", key)])],
        WebcamSource::Wsdot => vec![request.query(&[("AccessCode", key)])],
        WebcamSource::Ohgo => {
            vec![request.header(reqwest::header::AUTHORIZATION, format!("APIKEY {key}"))]
        }
        WebcamSource::TripCheck => vec![request.header("Ocp-Apim-Subscription-Key", key)],
        WebcamSource::Nsw => {
            vec![request.header(reqwest::header::AUTHORIZATION, format!("apikey {key}"))]
        }
        // Road cameras, then flood cameras.
        WebcamSource::Qld => vec![
            request.query(&[("apikey", key)]),
            client
                .get(sources::QLD_FLOOD_CAMERAS)
                .query(&[("apikey", key)]),
        ],
        // Expressways, then national roads, over the whole country.
        WebcamSource::KoreaIts => asia_pacific::KOREA_ROAD_KINDS
            .iter()
            .map(|kind| {
                let [west, east, south, north] = asia_pacific::KOREA_BOUNDS;
                client.get(source.list()).query(&[
                    ("apiKey", key),
                    ("type", kind),
                    ("cctvType", asia_pacific::KOREA_HLS_TYPE),
                    ("minX", west),
                    ("maxX", east),
                    ("minY", south),
                    ("maxY", north),
                    ("getType", "json"),
                ])
            })
            .collect(),
        // Every district, then its cameras.
        WebcamSource::TxDot => texas::DISTRICTS
            .iter()
            .map(|district| client.get(texas::list(district)))
            .collect(),
        WebcamSource::Faa => vec![request.bearer_auth(key)],
        WebcamSource::Nps => vec![request.header("X-Api-Key", key)],
        // "user:password".
        WebcamSource::Vegvesen => {
            let (user, password) = key.split_once(':').unwrap_or((key, ""));
            vec![request.basic_auth(user, Some(password))]
        }
        WebcamSource::Trafikverket => vec![
            client
                .post(source.list())
                .header(reqwest::header::CONTENT_TYPE, "text/xml")
                .body(nordic::trafikverket_query(key)),
        ],
        _ => vec![request],
    }
}

/// Whether `address` is an HTTPS address on one of `source`'s image hosts.
fn allowed_picture(source: WebcamSource, address: &str) -> bool {
    on_hosts(source.image_hosts(), address)
}

/// Whether `address` is an HTTPS address, without a port, on one of `hosts`
/// (`*.example.com` standing for any host under that domain).
fn on_hosts(hosts: &[&str], address: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(address) else {
        return false;
    };
    url.scheme() == "https"
        && url.port().is_none()
        && url.host_str().is_some_and(|host| {
            hosts
                .iter()
                .any(|allowed| match allowed.strip_prefix("*.") {
                    Some(domain) => host
                        .strip_suffix(domain)
                        .is_some_and(|sub| sub.ends_with('.') && sub.len() > 1),
                    None => host == *allowed,
                })
        })
}
