//! Worldwide vessel positions from OpenSeaFeed's public full-fleet AIS snapshot.
//! The network's real AIS reception is incomplete (especially far offshore).
//! A custom licensed GeoJSON URL overrides this source. When the worldwide provider
//! cannot be reached, Open Waters AIS gives the view's ships without an account
//! (`openwaters`); failing that AISStream.io streams them with the user's key
//! (`aisstream`, until it closes on 31 Dec 2026), else Finnish AIS stands in.
mod aisstream;
mod openwaters;
use globecraft_core::math::now_unix;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
const WORLD_URL: &str = "https://api.openseafeed.com/v1/snapshot";
const FINNISH_URL: &str = "https://meri.digitraffic.fi/api/ais/v1/locations";
const REFRESH: Duration = Duration::from_secs(120);
const RETRY: Duration = Duration::from_secs(90);
const MAX_CACHE_AGE: Duration = Duration::from_secs(15 * 60);
/// The streamed ships are taken for drawing this often.
const STREAM_SNAPSHOT_EVERY: Duration = Duration::from_secs(3);
const MAX_REPORT_AGE_SECS: f64 = 90.0 * 60.0;
/// A worldwide snapshot not here after this long, its ships not shown yet, counts as
/// failing: OpenSeaFeed took connections and never answered (13 Dec 2026), and its
/// 90 s timeout left the layer empty that long.
const SLOW_FEED: Duration = Duration::from_secs(15);
/// A feed's largest answer: the worldwide snapshot runs to tens of megabytes, and a
/// hard cap protects the application.
const MAX_FEED_BYTES: u64 = 150_000_000;

#[derive(Clone, Debug)]
pub struct Vessel {
    pub mmsi: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub course: f64,
    pub speed_knots: Option<f64>,
    /// AIS ship-and-cargo type code (30 fishing, 60-69 passenger, 70-79 cargo,
    /// 80-89 tanker, and so on).
    pub ship_type: Option<u16>,
    /// Reported destination, when the transponder sends one.
    pub destination: Option<String>,
    /// Reported arrival time at the destination, as the transponder sends it.
    pub eta: Option<String>,
    pub draught_m: Option<f64>,
    pub length_m: Option<f64>,
    pub beam_m: Option<f64>,
    pub observed_unix: f64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Source {
    #[default]
    World,
    Custom,
    FinlandFallback,
    AisStream,
    OpenWaters,
}
struct VesselBatch {
    vessels: Arc<[Vessel]>,
    source: Source,
}
#[derive(Default)]
pub struct LiveVessels {
    current: Arc<[Vessel]>,
    source: Source,
    loaded: Option<Instant>,
    fetch: crate::live::Fetch<VesselBatch>,
    /// Where the last download came from: the worldwide feed or the user's own, or a
    /// fallback (the stream then takes over, with a key).
    downloaded: Option<Source>,
    stream: Option<aisstream::AisStream>,
    streamed: Option<Instant>,
    open_waters: openwaters::OpenWaters,
    /// The attributions of the sources of the ships Open Waters gave.
    open_waters_credit: Vec<String>,
}
impl LiveVessels {
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        view: crate::ViewQuery,
        repaint: impl Fn() + Clone + Send + Sync + 'static,
    ) {
        if let Some(value) = self.fetch.receive("AIS") {
            self.downloaded = Some(value.source);
            let backup_shown = matches!(self.source, Source::AisStream | Source::OpenWaters)
                && self.loaded.is_some();
            if !backup_shown || matches!(value.source, Source::World | Source::Custom) {
                self.current = value.vessels;
                self.source = value.source;
                self.loaded = Some(Instant::now());
            }
        }
        let enabled = crate::live::ENABLED && enabled;
        self.fetch.start_when_due(
            runtime,
            enabled,
            (Some(REFRESH), RETRY),
            repaint.clone(),
            download,
        );
        // Slow before it ever answered (a slow refresh of shown ships is not failing).
        let world_shown =
            self.loaded.is_some() && matches!(self.source, Source::World | Source::Custom);
        let slow = !world_shown && self.fetch.waiting().is_some_and(|w| w >= SLOW_FEED);
        let feed_fails = self.fetch.error().is_some()
            || self.downloaded == Some(Source::FinlandFallback)
            || slow;
        self.update_open_waters(runtime, enabled && feed_fails, view, repaint.clone());
        // AISStream only while Open Waters fails too.
        let backup_fails = self.open_waters.error().is_some();
        self.update_stream(
            runtime,
            enabled && feed_fails && backup_fails,
            view,
            repaint,
        );
    }

    /// Open Waters while the worldwide feed fails: asked as the view moves, its ships
    /// shown; stopped when the feed answers again.
    fn update_open_waters(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        wanted: bool,
        view: crate::ViewQuery,
        repaint: impl Fn() + Send + Sync + 'static,
    ) {
        if !wanted {
            self.open_waters.stop();
            if self.source == Source::OpenWaters {
                self.current = Arc::from([]);
                self.loaded = None;
            }
            return;
        }
        if let Some(answer) = self.open_waters.update(runtime, view, repaint) {
            self.current = answer.vessels.into();
            self.open_waters_credit = answer.attributions;
            self.source = Source::OpenWaters;
            self.loaded = Some(Instant::now());
        }
    }

    /// AISStream while the worldwide feed and Open Waters fail and a key is set:
    /// started, moved with the view, its ships shown; stopped when either answers.
    fn update_stream(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        wanted: bool,
        view: crate::ViewQuery,
        repaint: impl Fn() + Send + Sync + 'static,
    ) {
        let key = crate::keys::get(crate::keys::AISSTREAM).filter(|_| wanted);
        let Some(key) = key else {
            if self.stream.take().is_some() && self.source == Source::AisStream {
                self.current = Arc::from([]);
                self.loaded = None;
            }
            return;
        };
        match &self.stream {
            Some(stream) if stream.key() == key => stream.follow(view),
            _ => {
                self.stream = Some(aisstream::AisStream::start(runtime, key, view, repaint));
            }
        }
        if self
            .streamed
            .is_none_or(|t| t.elapsed() >= STREAM_SNAPSHOT_EVERY)
            && let Some(stream) = &self.stream
        {
            self.streamed = Some(Instant::now());
            let ships = stream.ships();
            if !ships.is_empty() {
                self.current = ships.into();
                self.source = Source::AisStream;
                self.loaded = Some(Instant::now());
            }
        }
    }
    /// Shows recorded ships as if just downloaded, for screenshots and offline
    /// demonstrations; the next download is due as after a real one.
    pub fn show_recorded(&mut self, vessels: Vec<Vessel>) {
        self.current = vessels.into();
        self.source = Source::World;
        self.loaded = Some(Instant::now());
        self.fetch.loaded();
    }
    pub fn snapshot(&self) -> &[Vessel] {
        if self.loaded.is_some_and(|t| t.elapsed() <= MAX_CACHE_AGE) {
            &self.current
        } else {
            &[]
        }
    }
    pub fn shared_snapshot(&self) -> Option<Arc<[Vessel]>> {
        (!self.snapshot().is_empty()).then(|| self.current.clone())
    }
    /// The credits the shown ships ask for: none while none are loaded, or for the
    /// user's own feed. Open Waters' are the network's and then each source's the
    /// ships came from, one credit each so the line wraps between them.
    pub fn credits(&self, lang: globecraft_core::language::Lang) -> Vec<String> {
        if self.current.is_empty() {
            return Vec::new();
        }
        let key = match self.source {
            Source::World => "vessels-credit",
            Source::Custom => return Vec::new(),
            Source::FinlandFallback => "vessels-fallback-credit",
            Source::AisStream => "vessels-aisstream-credit",
            Source::OpenWaters => {
                let mut credits = self.open_waters_credit.clone();
                if let Some(network) = credits.first_mut() {
                    *network = lang.format(
                        "vessels-openwaters-credit",
                        &[("network", network.as_str().into())],
                    );
                }
                return credits;
            }
        };
        vec![lang.text(key).to_owned()]
    }

    pub fn status(&self, lang: globecraft_core::language::Lang) -> String {
        if let Some(error) = self.stream.as_ref().and_then(|s| s.error()) {
            return format!("AISStream: {error}");
        }
        if let Some(error) = self
            .open_waters
            .error()
            .filter(|_| self.source != Source::OpenWaters || self.loaded.is_none())
        {
            return format!("Open Waters AIS: {error}");
        }
        if let Some(error) = self.fetch.error().filter(|_| self.stream.is_none()) {
            return format!("AIS: {error}");
        }
        if self.loaded.is_none() {
            return lang.text("vessels-loading-status").into();
        }
        let id = match self.source {
            Source::World => "vessels-world-status",
            Source::Custom => "vessels-custom-status",
            Source::FinlandFallback => "vessels-fallback-status",
            Source::AisStream => "vessels-aisstream-status",
            Source::OpenWaters => "vessels-openwaters-status",
        };
        lang.format(id, &[("count", self.snapshot().len().into())])
    }
}
async fn download() -> Result<VesselBatch, crate::Error> {
    if let Ok(url) = std::env::var("GLOBECRAFT_AIS_GEOJSON_URL") {
        if !url.starts_with("https://") {
            return Err(crate::Error::msg("AIS endpoint must use HTTPS"));
        }
        let json = request_json(&url).await?;
        if !json["features"].is_array() {
            return Err(crate::Error::msg(
                "Custom AIS endpoint must return a GeoJSON FeatureCollection",
            ));
        }
        return Ok(VesselBatch {
            vessels: crate::cpu::run(crate::cpu::Service::Features, move || {
                Ok(parse_ais_geojson(&json, now_unix()).into())
            })
            .await?,
            source: Source::Custom,
        });
    }
    match request_json(WORLD_URL).await {
        Ok(json) if json["vessels"].is_array() => {
            return Ok(VesselBatch {
                vessels: crate::cpu::run(crate::cpu::Service::Features, move || {
                    Ok(parse_world_snapshot(&json, now_unix()).into())
                })
                .await?,
                source: Source::World,
            });
        }
        // Why the worldwide feed was not used, for the log (the Finnish one follows).
        Ok(_) => crate::log_line!("Ships: the worldwide feed answered without a vessel list"),
        Err(error) => crate::log_line!("Ships: the worldwide feed failed: {error}"),
    }
    let json = request_json(FINNISH_URL).await?;
    if !json["features"].is_array() {
        return Err(crate::Error::msg(
            "No compatible worldwide or Finnish AIS feed",
        ));
    }
    Ok(VesselBatch {
        vessels: crate::cpu::run(crate::cpu::Service::Features, move || {
            Ok(parse_ais_geojson(&json, now_unix()).into())
        })
        .await?,
        source: Source::FinlandFallback,
    })
}
async fn request_json(url: &str) -> Result<serde_json::Value, crate::Error> {
    let req = crate::http::client(crate::http::Policy::Vessels)?
        .get(url)
        .header("Digitraffic-User", "GlobeCraft/EducationalGlobe")
        .header("Accept", "application/json")
        .header("Accept-Encoding", "gzip");
    crate::http::parse_json(crate::http::body(req, MAX_FEED_BYTES).await?).await
}
fn number(v: Option<&serde_json::Value>) -> Option<f64> {
    v.and_then(|x| {
        x.as_f64()
            .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
    })
    .filter(|v: &f64| v.is_finite())
}
fn valid_position(lat: f64, lon: f64, time: f64, now: f64) -> bool {
    (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
        && now - time <= MAX_REPORT_AGE_SECS
        && time - now <= 300.0
}
fn time_seconds(raw: f64) -> f64 {
    if raw > 1e11 { raw / 1000.0 } else { raw }
}
/// A non-empty reported string, trimmed.
fn text(value: Option<&serde_json::Value>) -> Option<String> {
    value
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}
/// The AIS ship-and-cargo type, restricted to the defined single-digit groups.
fn ship_type(value: Option<&serde_json::Value>) -> Option<u16> {
    number(value)
        .filter(|code| (0.0..=99.0).contains(code))
        .map(|code| code as u16)
}
/// A positive size given by the transponder, in metres.
fn measurement(value: Option<&serde_json::Value>) -> Option<f64> {
    number(value).filter(|value| *value > 0.0)
}
pub(crate) fn parse_world_snapshot(json: &serde_json::Value, now: f64) -> Vec<Vessel> {
    json["vessels"]
        .as_array()
        .into_iter()
        .flatten()
        .take(200_000)
        .filter_map(|p| {
            let lat = number(p.get("lat"))?;
            let lon = number(p.get("lon"))?;
            // OpenSeaFeed: "ts" is last observation in Unix milliseconds, not snapshot time.
            let observed = time_seconds(number(p.get("ts"))?);
            if !valid_position(lat, lon, observed, now) {
                return None;
            }
            let mmsi = p.get("mmsi")?.to_string().trim_matches('"').to_owned();
            let name = p["name"].as_str().unwrap_or("").trim().to_owned();
            Some(Vessel {
                mmsi,
                name,
                lat,
                lon,
                course: number(p.get("cog")).unwrap_or(0.0).rem_euclid(360.0),
                speed_knots: number(p.get("sog")).filter(|s| (0.0..=102.2).contains(s)),
                ship_type: ship_type(p.get("type")),
                destination: text(p.get("dest")).or_else(|| text(p.get("destination"))),
                eta: text(p.get("eta")),
                draught_m: measurement(p.get("draught")),
                length_m: measurement(p.get("len")).or_else(|| measurement(p.get("length"))),
                beam_m: measurement(p.get("beam")),
                observed_unix: observed,
            })
        })
        .collect()
}
pub(crate) fn parse_ais_geojson(json: &serde_json::Value, now: f64) -> Vec<Vessel> {
    json["features"]
        .as_array()
        .into_iter()
        .flatten()
        .take(30_000)
        .filter_map(|f| {
            let coords = f.pointer("/geometry/coordinates")?.as_array()?;
            let lon = number(coords.first())?;
            let lat = number(coords.get(1))?;
            let p = &f["properties"];
            let mmsi = p
                .get("mmsi")
                .or_else(|| p.get("MMSI"))
                .or_else(|| f.get("mmsi"))
                .or_else(|| f.get("id"))?
                .to_string()
                .trim_matches('"')
                .to_owned();
            // Fintraffic timestamp is only second-of-minute; use timestampExternal.
            let observed = number(p.get("timestampExternal").or_else(|| p.get("time")))
                .or_else(|| number(p.get("observed_unix")))
                .or_else(|| number(p.get("timestamp")).filter(|v| *v > 1e9))?;
            let observed = time_seconds(observed);
            if !valid_position(lat, lon, observed, now) {
                return None;
            }
            Some(Vessel {
                mmsi,
                name: p
                    .get("name")
                    .or_else(|| p.get("shipname"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_owned(),
                lat,
                lon,
                course: number(p.get("cog").or_else(|| p.get("course")))
                    .unwrap_or(0.0)
                    .rem_euclid(360.0),
                // AIS sends 102.3 for "not available" (audit 2026-12-01).
                speed_knots: number(p.get("sog").or_else(|| p.get("speed")))
                    .filter(|s| (0.0..=102.2).contains(s)),
                ship_type: ship_type(
                    p.get("shipType")
                        .or_else(|| p.get("ship_type"))
                        .or_else(|| p.get("type")),
                ),
                destination: text(p.get("destination")).or_else(|| text(p.get("dest"))),
                eta: text(p.get("eta")).or_else(|| text(p.get("etaRaw"))),
                draught_m: measurement(p.get("draught")),
                length_m: measurement(p.get("length")).or_else(|| measurement(p.get("len"))),
                beam_m: measurement(p.get("beam")),
                observed_unix: observed,
            })
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worldwide_snapshot_reads_milliseconds_and_multiple_regions() {
        let now = 1_800_000_000.0;
        let input = serde_json::json!({"generated_at":1_800_000_000_000u64,"vessels":[
            {"mmsi":123456789,"lat":-23.95,"lon":-46.3,"name":"SANTOS","ts":1_799_999_930_000u64,"sog":9.1,"cog":110.0,"type":70,"dest":"RIO","draught":8.4,"len":199.9,"beam":32.2},
            {"mmsi":987654321,"lat":35.7,"lon":139.8,"name":"TOKYO","ts":1_799_999_940_000u64},
            {"mmsi":111111111,"lat":60.1,"lon":25.0,"ts":1_799_900_000_000u64}
        ]});
        let ships = parse_world_snapshot(&input, now);
        assert_eq!(ships.len(), 2);
        assert_eq!(ships[0].name, "SANTOS");
        assert_eq!(ships[1].lat, 35.7);
        assert_eq!(ships[0].speed_knots, Some(9.1));
        assert_eq!(ships[0].ship_type, Some(70));
        assert_eq!(ships[0].destination.as_deref(), Some("RIO"));
        assert_eq!(ships[0].draught_m, Some(8.4));
        assert_eq!(ships[0].length_m, Some(199.9));
        assert_eq!(ships[0].beam_m, Some(32.2));
        assert_eq!(ships[1].ship_type, None);
    }
    #[test]
    fn geojson_preserves_external_timestamp() {
        let input = serde_json::json!({"features":[{"geometry":{"coordinates":[24.93,60.15]},
            "properties":{"mmsi":123456789,"sog":12.5,"cog":32,"timestampExternal":1_800_000_000_000u64,"shipType":60,"destination":"HELSINKI","draught":4.2,"length":45.0,"beam":9.5}}]});
        let v = parse_ais_geojson(&input, 1_800_000_002.0);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].speed_knots, Some(12.5));
        assert_eq!(v[0].observed_unix, 1_800_000_000.0);
        assert_eq!(v[0].ship_type, Some(60));
        assert_eq!(v[0].destination.as_deref(), Some("HELSINKI"));
        assert_eq!(v[0].draught_m, Some(4.2));
        assert_eq!(v[0].length_m, Some(45.0));
        assert_eq!(v[0].beam_m, Some(9.5));
    }
}
