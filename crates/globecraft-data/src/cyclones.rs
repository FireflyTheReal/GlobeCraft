//! Tropical cyclones (roadmap F7): every active storm GDACS follows, in every basin.
//! Its RSS feed lists them; each storm's GeoJSON holds its track every six hours with
//! the wind (past and forecast), the forecast cone and the 34, 50 and 64 kt wind radii
//! of each forecast hour, from JTWC, NHC and the regional centres. Refreshed while the
//! Cyclones layer is on. GDACS (European Commission JRC and UN OCHA): free use with
//! credit.
use globecraft_core::math::now_unix;
use std::{sync::Arc, time::Duration};

const RSS_URL: &str = "https://www.gdacs.org/xml/rss.xml";
/// A storm's GeoJSON (`{id}`: its event, `{episode}`: the latest advisory's episode).
/// The `gdacsapi` endpoints timed out from the cloud on 2026-12-08; these files did not.
const EVENT_URL: &str =
    "https://www.gdacs.org/datareport/resources/TC/{id}/geojson_{id}_{episode}.geojson";
/// GDACS renews a storm with each advisory, every six hours or so.
const REFRESH: Duration = Duration::from_secs(30 * 60);
const RETRY: Duration = Duration::from_secs(5 * 60);
/// The RSS file is about half a megabyte; a storm's GeoJSON about one.
const MAX_RSS_BYTES: u64 = 8_000_000;
const MAX_EVENT_BYTES: u64 = 16_000_000;
/// Storms read at most: more than ever run at once.
const MAX_STORMS: usize = 24;
/// GDACS's wind speeds are in km/h.
const KMH_PER_KNOT: f64 = 1.852;

/// How serious GDACS rates a storm for the people in its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alert {
    Green,
    Orange,
    Red,
}

/// One place on a storm's track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackPoint {
    pub lat: f64,
    pub lon: f64,
    /// When (seconds since 1970).
    pub unix: f64,
    /// The sustained wind (km/h).
    pub wind_kmh: f64,
    /// Forecast, not observed.
    pub forecast: bool,
}

/// The ground within a wind speed's reach at one forecast hour.
#[derive(Clone, Debug, PartialEq)]
pub struct WindRadii {
    pub unix: f64,
    /// 34, 50 or 64 kt: gale, storm and hurricane force.
    pub knots: u8,
    /// Its outlines (latitude, longitude).
    pub rings: Vec<Vec<(f64, f64)>>,
}

/// An active storm.
#[derive(Clone, Debug, PartialEq)]
pub struct Storm {
    pub name: String,
    pub alert: Alert,
    /// Its track, oldest first.
    pub track: Vec<TrackPoint>,
    /// The forecast cone's outlines.
    pub cone: Vec<Vec<(f64, f64)>>,
    pub radii: Vec<WindRadii>,
}

impl Storm {
    /// Where the storm is at `unix`, along its track (observed or forecast), and its
    /// wind there; `None` before its first point or after its last.
    pub fn at(&self, unix: f64) -> Option<TrackPoint> {
        let next = self.track.iter().position(|point| point.unix >= unix)?;
        let after = self.track[next];
        if next == 0 {
            return (after.unix == unix).then_some(after);
        }
        let before = self.track[next - 1];
        let span = after.unix - before.unix;
        let t = if span > 0.0 {
            (unix - before.unix) / span
        } else {
            1.0
        };
        let lon = before.lon + ((after.lon - before.lon + 540.0).rem_euclid(360.0) - 180.0) * t;
        Some(TrackPoint {
            lat: before.lat + (after.lat - before.lat) * t,
            lon: (lon + 540.0).rem_euclid(360.0) - 180.0,
            unix,
            wind_kmh: before.wind_kmh + (after.wind_kmh - before.wind_kmh) * t,
            forecast: after.forecast,
        })
    }

    /// The wind radii of the forecast hour nearest `unix` within the track's span.
    pub fn radii_at(&self, unix: f64) -> Vec<&WindRadii> {
        let (Some(first), Some(last)) = (self.track.first(), self.track.last()) else {
            return Vec::new();
        };
        if unix < first.unix || unix > last.unix {
            return Vec::new();
        }
        let Some(nearest) = self
            .radii
            .iter()
            .map(|radii| radii.unix)
            .min_by(|a, b| (a - unix).abs().total_cmp(&(b - unix).abs()))
        else {
            return Vec::new();
        };
        self.radii.iter().filter(|r| r.unix == nearest).collect()
    }
}

/// The Saffir-Simpson category of a sustained wind (km/h): 0 for a tropical storm,
/// −1 for a depression, 1 to 5 for a hurricane (typhoon, cyclone).
pub fn category(wind_kmh: f64) -> i8 {
    let knots = wind_kmh / KMH_PER_KNOT;
    match knots {
        k if k < 34.0 => -1,
        k if k < 64.0 => 0,
        k if k < 83.0 => 1,
        k if k < 96.0 => 2,
        k if k < 113.0 => 3,
        k if k < 137.0 => 4,
        _ => 5,
    }
}

/// A storm the RSS lists: its event, latest episode, name and alert.
#[derive(Clone, Debug, PartialEq)]
struct Listed {
    event: String,
    episode: String,
    name: String,
    alert: Alert,
}

/// The tropical cyclones in GDACS's RSS feed.
fn listed(rss: &str) -> Vec<Listed> {
    let tag = |item: &str, name: &str| {
        let open = format!("<{name}>");
        let start = item.find(&open)? + open.len();
        let end = item[start..].find('<')? + start;
        Some(item[start..end].trim().to_owned())
    };
    rss.split("<item>")
        .skip(1)
        .filter(|item| tag(item, "gdacs:eventtype").as_deref() == Some("TC"))
        .filter_map(|item| {
            let event = tag(item, "gdacs:eventid")?;
            let episode = tag(item, "gdacs:episodeid")?;
            let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
            if !digits(&event) || !digits(&episode) {
                return None;
            }
            let name = tag(item, "gdacs:eventname").unwrap_or_else(|| event.clone());
            let alert = match tag(item, "gdacs:alertlevel").as_deref() {
                Some("Red") => Alert::Red,
                Some("Orange") => Alert::Orange,
                _ => Alert::Green,
            };
            Some(Listed {
                event,
                episode,
                name,
                alert,
            })
        })
        .take(MAX_STORMS)
        .collect()
}

/// `dd/mm/yyyy HH:MM:SS` (UTC), as GDACS writes a track point's time.
fn track_time(text: &str) -> Option<f64> {
    let (date, time) = text.trim().split_once(' ')?;
    let mut date = date.split('/').map(str::parse::<i64>);
    let (day, month, year) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let mut time = time.split(':').map(str::parse::<i64>);
    let (hour, minute) = (time.next()?.ok()?, time.next()?.ok()?);
    let days = globecraft_core::time::days_from_civil(year, month, day);
    Some((days * 86_400 + hour * 3_600 + minute * 60) as f64)
}

/// `08 Dec 2026 06:00:00` (UTC), as GDACS writes an advisory's time.
fn advisory_time(text: &str) -> Option<f64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut parts = text.split_whitespace();
    let day = parts.next()?.parse::<i64>().ok()?;
    let name = parts.next()?;
    let month = MONTHS.iter().position(|m| *m == name)? as i64 + 1;
    let year = parts.next()?.parse::<i64>().ok()?;
    let mut time = parts.next()?.split(':').map(str::parse::<i64>);
    let (hour, minute) = (time.next()?.ok()?, time.next()?.ok()?);
    let days = globecraft_core::time::days_from_civil(year, month, day);
    Some((days * 86_400 + hour * 3_600 + minute * 60) as f64)
}

/// `yyMMddHHmm` (UTC), a wind radii class's suffix.
fn radii_time(text: &str) -> Option<f64> {
    if text.len() != 10 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let part = |range: std::ops::Range<usize>| text[range].parse::<i64>().ok();
    let days = globecraft_core::time::days_from_civil(2000 + part(0..2)?, part(2..4)?, part(4..6)?);
    Some((days * 86_400 + part(6..8)? * 3_600 + part(8..10)? * 60) as f64)
}

/// A polygon's or multipolygon's outlines (GeoJSON is longitude first).
fn rings(geometry: &serde_json::Value) -> Vec<Vec<(f64, f64)>> {
    let ring = |ring: &serde_json::Value| -> Vec<(f64, f64)> {
        ring.as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some((p.get(1)?.as_f64()?, p.get(0)?.as_f64()?)))
            .collect()
    };
    let coordinates = geometry.get("coordinates");
    match geometry.get("type").and_then(serde_json::Value::as_str) {
        Some("Polygon") => coordinates
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .map(ring)
            .collect(),
        Some("MultiPolygon") => coordinates
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_array)
            .flatten()
            .map(ring)
            .collect(),
        _ => Vec::new(),
    }
    .into_iter()
    .filter(|ring| ring.len() >= 3)
    .collect()
}

/// A storm from its GeoJSON. Track points after the advisory's time (`todate`) are the
/// forecast; without it, those GDACS gives a pressure of 0 (a new storm's first
/// advisory has every point at 0, the one at its time included).
fn storm(json: &serde_json::Value, listed: &Listed) -> Result<Storm, crate::Error> {
    let features = json
        .get("features")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| crate::Error::msg("storm GeoJSON without features"))?;
    let advisory = features.iter().find_map(|feature| {
        feature["properties"]
            .get("todate")
            .and_then(serde_json::Value::as_str)
            .and_then(advisory_time)
    });
    let mut track = Vec::new();
    let mut cone = Vec::new();
    let mut radii = Vec::new();
    for feature in features {
        let properties = &feature["properties"];
        let class = properties
            .get("Class")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let geometry = &feature["geometry"];
        if let Some(index) = class.strip_prefix("Point_")
            && index.bytes().all(|b| b.is_ascii_digit())
        {
            let coordinates = &geometry["coordinates"];
            let number = |key: &str| {
                properties.get(key).and_then(|v| {
                    v.as_f64()
                        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                })
            };
            let (Some(lon), Some(lat), Some(unix)) = (
                coordinates.get(0).and_then(serde_json::Value::as_f64),
                coordinates.get(1).and_then(serde_json::Value::as_f64),
                properties
                    .get("trackdate")
                    .and_then(serde_json::Value::as_str)
                    .and_then(track_time),
            ) else {
                continue;
            };
            track.push(TrackPoint {
                lat,
                lon,
                unix,
                wind_kmh: number("windspeed").unwrap_or(0.0),
                forecast: match advisory {
                    Some(advisory) => unix > advisory,
                    None => number("pressure").is_some_and(|pressure| pressure <= 0.0),
                },
            });
        } else if class == "Poly_Cones" {
            cone = rings(geometry);
        } else if let Some(rest) = class.strip_prefix("Poly_WindRadii_")
            && let Some((knots, time)) = rest.split_once('_')
            && let (Ok(knots), Some(unix)) = (knots.parse::<u8>(), radii_time(time))
        {
            radii.push(WindRadii {
                unix,
                knots,
                rings: rings(geometry),
            });
        }
    }
    if track.is_empty() {
        return Err(crate::Error::msg(format!("{}: no track", listed.name)));
    }
    track.sort_by(|a, b| a.unix.total_cmp(&b.unix));
    track.dedup_by(|a, b| a.unix == b.unix);
    Ok(Storm {
        name: listed.name.clone(),
        alert: listed.alert,
        track,
        cone,
        radii,
    })
}

/// The active storms.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Storms {
    pub storms: Vec<Storm>,
    /// When they were read (seconds since 1970).
    pub read_unix: f64,
}

/// The storms, kept up to date while the layer is on.
#[derive(Default)]
pub struct LiveCyclones {
    storms: Option<Arc<Storms>>,
    fetch: crate::live::Fetch<Storms>,
}

impl LiveCyclones {
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        repaint: impl Fn() + Send + Sync + 'static,
    ) {
        if let Some(value) = self.fetch.receive("GDACS") {
            self.storms = Some(Arc::new(value));
        }
        self.fetch.start_when_due(
            runtime,
            crate::live::ENABLED && enabled,
            (Some(REFRESH), RETRY),
            repaint,
            download,
        );
    }

    /// Replaces the storms, as a finished download does (screenshots and tests).
    pub fn set_storms(&mut self, storms: Storms) {
        self.storms = Some(Arc::new(storms));
        self.fetch.loaded();
    }

    pub fn storms(&self) -> Option<Arc<Storms>> {
        self.storms.clone()
    }

    pub fn status(&self, lang: globecraft_core::language::Lang) -> String {
        if let Some(error) = self.fetch.error() {
            return format!("GDACS: {error}");
        }
        let Some(storms) = &self.storms else {
            return lang.text("cyclones-loading-status").into();
        };
        let minutes = ((now_unix() - storms.read_unix) / 60.0).round().max(0.0) as i64;
        lang.format(
            "cyclones-loaded-status",
            &[
                ("count", (storms.storms.len() as i64).into()),
                ("minutes", minutes.into()),
            ],
        )
    }
}

async fn download() -> Result<Storms, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Cyclones)?;
    let rss = crate::http::body(client.get(RSS_URL), MAX_RSS_BYTES).await?;
    let rss = String::from_utf8_lossy(&rss).into_owned();
    let mut storms = Vec::new();
    for listed in listed(&rss) {
        let url = EVENT_URL
            .replace("{id}", &listed.event)
            .replace("{episode}", &listed.episode);
        // One storm failing leaves the others.
        let Ok(bytes) = crate::http::body(client.get(url.as_str()), MAX_EVENT_BYTES).await else {
            crate::log_line!("Cyclones: {} not read from {url}", listed.name);
            continue;
        };
        let json = match crate::http::parse_json(bytes).await {
            Ok(json) => json,
            Err(error) => {
                crate::log_line!("Cyclones: {} did not parse: {error}", listed.name);
                continue;
            }
        };
        match crate::cpu::run(crate::cpu::Service::Features, move || storm(&json, &listed)).await {
            Ok(storm) => storms.push(storm),
            Err(error) => crate::log_line!("Cyclones: {error}"),
        }
    }
    Ok(Storms {
        storms,
        read_unix: now_unix(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RSS: &str = r#"<rss><channel>
        <item><title>Green notification for tropical cyclone BERTRAND-27.</title>
          <gdacs:eventtype>TC</gdacs:eventtype><gdacs:alertlevel>Orange</gdacs:alertlevel>
          <gdacs:eventid>1001353</gdacs:eventid><gdacs:episodeid>24</gdacs:episodeid>
          <gdacs:eventname>BERTRAND-27</gdacs:eventname></item>
        <item><gdacs:eventtype>EQ</gdacs:eventtype><gdacs:eventid>1</gdacs:eventid>
          <gdacs:episodeid>1</gdacs:episodeid></item>
        <item><gdacs:eventtype>TC</gdacs:eventtype><gdacs:eventid>../x</gdacs:eventid>
          <gdacs:episodeid>1</gdacs:episodeid></item>
        </channel></rss>"#;

    #[test]
    fn the_rss_lists_the_cyclones_only_with_safe_ids() {
        assert_eq!(
            listed(RSS),
            [Listed {
                event: "1001353".into(),
                episode: "24".into(),
                name: "BERTRAND-27".into(),
                alert: Alert::Orange,
            }]
        );
    }

    #[test]
    fn a_storm_reads_its_track_forecast_cone_and_wind_radii() {
        let json = serde_json::json!({"type": "FeatureCollection", "features": [
            {"type": "Feature", "properties": {"Class": "Point_Centroid", "todate": "08 Dec 2026 06:00:00"},
             "geometry": {"type": "Point", "coordinates": [0.0, 0.0]}},
            {"type": "Feature", "properties": {"Class": "Point_1", "trackdate": "08/12/2026 06:00:00",
              "windspeed": "211.1", "pressure": "950"},
             "geometry": {"type": "Point", "coordinates": [81.35, -6.54]}},
            {"type": "Feature", "properties": {"Class": "Point_0", "trackdate": "08/12/2026 00:00:00",
              "windspeed": 232.2, "pressure": 939},
             "geometry": {"type": "Point", "coordinates": [82.21, -6.18]}},
            {"type": "Feature", "properties": {"Class": "Point_2", "trackdate": "08/12/2026 18:00:00",
              "windspeed": 200.5, "pressure": 0},
             "geometry": {"type": "Point", "coordinates": [80.58, -7.27]}},
            {"type": "Feature", "properties": {"Class": "Poly_Cones"},
             "geometry": {"type": "Polygon", "coordinates": [[[80, -6], [82, -6], [81, -8], [80, -6]]]}},
            {"type": "Feature", "properties": {"Class": "Poly_WindRadii_64_2612080600"},
             "geometry": {"type": "Polygon", "coordinates": [[[81, -6], [82, -6], [82, -7], [81, -6]]]}}
        ]});
        let listed = &listed(RSS)[0];
        let storm = storm(&json, listed).unwrap();
        assert_eq!(storm.name, "BERTRAND-27");
        assert_eq!(storm.track.len(), 3);
        assert!(storm.track.windows(2).all(|w| w[0].unix < w[1].unix));
        assert!(!storm.track[1].forecast && storm.track[2].forecast);
        assert_eq!(storm.cone[0][0], (-6.0, 80.0));
        assert_eq!(storm.radii[0].knots, 64);
        let six = track_time("08/12/2026 06:00:00").unwrap();
        assert_eq!(advisory_time("08 Dec 2026 06:00:00"), Some(six));
        assert_eq!(storm.radii[0].unix, six);
        // Halfway between midnight and six: halfway along, wind between.
        let at = storm.at(six - 3.0 * 3600.0).unwrap();
        assert!((at.lon - 81.78).abs() < 1e-9 && (at.wind_kmh - 221.65).abs() < 1e-6);
        assert!(storm.at(six - 7.0 * 3600.0).is_none());
        assert_eq!(storm.radii_at(six + 3600.0).len(), 1);
        assert!(storm.radii_at(six + 86_400.0).is_empty());
        // 232 km/h is 125 kt: category 4; 50 km/h a depression, 63 a storm.
        assert_eq!(category(232.2), 4);
        assert_eq!(category(50.0), -1);
        assert_eq!(category(63.3), 0);
        assert_eq!(category(120.0), 1);
    }

    /// GDACS answers with today's storms. Run with the Mac checks.
    #[tokio::test]
    #[ignore = "network: downloads GDACS's cyclones"]
    async fn the_live_storms_parse() {
        let storms = download().await.expect("storms");
        for storm in &storms.storms {
            println!(
                "STORM {} {:?}: {} track points ({} forecast), cone {}, {} wind radii",
                storm.name,
                storm.alert,
                storm.track.len(),
                storm.track.iter().filter(|p| p.forecast).count(),
                storm.cone.len(),
                storm.radii.len()
            );
        }
    }
}
