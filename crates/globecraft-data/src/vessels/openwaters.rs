//! Open Waters AIS (openwaters.io): the ships in and around the view from an open
//! network of government feeds, partner data and volunteer receivers, asked without
//! an account. The backup when OpenSeaFeed's worldwide snapshot fails, before
//! AISStream: Julien, 13 Dec 2026, "aisstream does not accept new logins"; it closes
//! on 31 Dec 2026. Anonymous requests may cover 100 square degrees and 120 a minute;
//! each source's attribution is shown with its ships, as the network asks.
use super::{Vessel, measurement, number, ship_type, text, valid_position};
use std::collections::BTreeMap;
use std::time::Duration;

const VESSELS_URL: &str = "https://ais.openwaters.io/v1/vessels";
/// The area asked for at most (square degrees): under the 100 an anonymous request
/// may cover, which a box of exactly 100 crossed once its corners were written out
/// ("bbox not allowed for this key", 13 Dec 2026).
const MAX_AREA_SQ_DEG: f64 = 96.0;
/// The ships in the area are asked for again this often: 100 square degrees of the
/// North Sea are 10,000 ships, 0.86 MB compressed (13 Dec 2026).
const REFRESH: Duration = Duration::from_secs(60);
const RETRY: Duration = Duration::from_secs(60);
/// A view that moves out of the area asks again, at most this often.
const MIN_ASK_GAP: Duration = Duration::from_secs(5);
/// The area asked reaches this many times past the view (within the limit).
const ASKED_MARGIN: f64 = 2.0;
/// An answer larger than this is not a list of ships in 100 square degrees.
const MAX_ANSWER_BYTES: u64 = 40_000_000;
/// Every source's attribution begins with the network's own, said once.
const NETWORK_ATTRIBUTION: &str = "Open Waters AIS (https://openwaters.io/ais/)";

/// The boxes asked for, south, west, north and east (degrees), none across the
/// antimeridian: round the view, `margin` times its reach, cut down about its middle
/// to the anonymous area.
pub(super) fn boxes(view: crate::ViewQuery, margin: f64) -> Vec<[f64; 4]> {
    let round = super::aisstream::Areas::round(view, margin).0;
    let area: f64 = round.iter().map(|[s, w, n, e]| (n - s) * (e - w)).sum();
    if area <= MAX_AREA_SQ_DEG {
        return round;
    }
    // Shrunk about the view's middle: half sides in degrees of latitude and longitude
    // in the same proportion as the view's box, their product a quarter of the limit.
    let cos = view.latitude.to_radians().cos().max(0.1);
    let half_lat = (MAX_AREA_SQ_DEG * cos / 4.0).sqrt();
    let half_lon = (half_lat / cos).min(180.0);
    let half_lat = MAX_AREA_SQ_DEG / 4.0 / half_lon;
    let south = (view.latitude - half_lat).max(-90.0);
    let north = (view.latitude + half_lat).min(90.0);
    let (west, east) = (view.longitude - half_lon, view.longitude + half_lon);
    let mut boxes = vec![[south, west.max(-180.0), north, east.min(180.0)]];
    if west < -180.0 {
        boxes.push([south, west + 360.0, north, 180.0]);
    }
    if east > 180.0 {
        boxes.push([south, -180.0, north, east - 360.0]);
    }
    boxes
}

/// What one answer held: the ships, and the attribution of each source among them.
pub(super) struct Answer {
    pub(super) vessels: Vec<Vessel>,
    pub(super) attributions: Vec<String>,
}

/// The polling of Open Waters while it is wanted: the area asked and the answer.
#[derive(Default)]
pub(super) struct OpenWaters {
    fetch: crate::live::Fetch<Answer>,
    asked: Option<(Vec<[f64; 4]>, std::time::Instant)>,
}

impl OpenWaters {
    /// Asks for the view's ships when due (every `REFRESH`, or when the view left the
    /// area asked); the answer that came, if one did.
    pub(super) fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        view: crate::ViewQuery,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Option<Answer> {
        let answer = self.fetch.receive("Open Waters AIS");
        let seen = boxes(view, 1.0);
        let left = self
            .asked
            .as_ref()
            .is_some_and(|(asked, at)| at.elapsed() >= MIN_ASK_GAP && !serves(asked, &seen));
        if left && !self.fetch.busy() {
            self.fetch = crate::live::Fetch::default();
        }
        let wanted = boxes(view, ASKED_MARGIN);
        let asking = wanted.clone();
        let mut started = false;
        self.fetch
            .start_when_due(runtime, true, (Some(REFRESH), RETRY), repaint, || {
                started = true;
                download(asking)
            });
        if started {
            self.asked = Some((wanted, std::time::Instant::now()));
        }
        answer
    }

    pub(super) fn error(&self) -> Option<&crate::Error> {
        self.fetch.error()
    }

    /// Stops asking (the worldwide feed answers again).
    pub(super) fn stop(&mut self) {
        *self = Self::default();
    }
}

/// Whether the boxes asked hold every box now seen.
fn serves(asked: &[[f64; 4]], seen: &[[f64; 4]]) -> bool {
    seen.iter().all(|[s, w, n, e]| {
        asked
            .iter()
            .any(|[s0, w0, n0, e0]| s >= s0 && w >= w0 && n <= n0 && e <= e0)
    })
}

async fn download(boxes: Vec<[f64; 4]>) -> Result<Answer, crate::Error> {
    let query: Vec<(&str, String)> = boxes
        .iter()
        .map(|[s, w, n, e]| ("bbox", format!("{s:.4},{w:.4},{n:.4},{e:.4}")))
        .collect();
    let request = crate::http::client(crate::http::Policy::Vessels)?
        .get(VESSELS_URL)
        .query(&query)
        .header(
            reqwest::header::USER_AGENT,
            crate::network::OPEN_WATERS_USER_AGENT,
        )
        .header("Accept", "application/geo+json, application/json");
    let json = crate::http::parse_json(crate::http::body(request, MAX_ANSWER_BYTES).await?).await?;
    if !json["features"].is_array() {
        return Err(crate::Error::msg("Open Waters AIS answered without ships"));
    }
    crate::cpu::run(crate::cpu::Service::Features, move || {
        Ok(parse(&json, globecraft_core::math::now_unix()))
    })
    .await
}

/// The ships of an answer (a GeoJSON FeatureCollection of points), and the
/// attributions of the sources they came from.
pub(super) fn parse(json: &serde_json::Value, now: f64) -> Answer {
    let mut sources = std::collections::BTreeSet::new();
    let vessels = json["features"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|feature| {
            let coords = feature.pointer("/geometry/coordinates")?.as_array()?;
            let (lon, lat) = (number(coords.first())?, number(coords.get(1))?);
            let p = &feature["properties"];
            if p["kind"].as_str().is_some_and(|kind| kind != "vessel") {
                return None;
            }
            let observed = p["seen"]
                .as_str()
                .and_then(|seen| chrono::DateTime::parse_from_rfc3339(seen).ok())
                .map(|seen| seen.timestamp_millis() as f64 / 1000.0)?;
            if !valid_position(lat, lon, observed, now) {
                return None;
            }
            let mmsi = number(p.get("mmsi")).or_else(|| number(feature.get("id")))?;
            if let Some(source) = p["source"].as_str() {
                sources.insert(source.to_owned());
            }
            Some(Vessel {
                mmsi: format!("{mmsi:.0}"),
                name: text(p.get("name")).unwrap_or_default(),
                lat,
                lon,
                course: number(p.get("cog"))
                    .filter(|cog| *cog < 360.0)
                    .or_else(|| number(p.get("heading")).filter(|heading| *heading < 360.0))
                    .unwrap_or(0.0),
                speed_knots: number(p.get("sog")).filter(|s| (0.0..=102.2).contains(s)),
                ship_type: ship_type(p.get("type")),
                // "@" fills the unused characters of AIS text; "__" is no destination.
                destination: text(p.get("destination"))
                    .filter(|d| d.chars().any(|c| c.is_alphanumeric())),
                eta: text(p.get("eta")),
                draught_m: measurement(p.get("draught")),
                length_m: measurement(p.get("length")),
                beam_m: measurement(p.get("beam")),
                observed_unix: observed,
            })
        })
        .collect();
    let given: BTreeMap<String, String> = json["attribution"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(source, text)| Some((source.clone(), text.as_str()?.to_owned())))
        .collect();
    // The network once, then what each source adds to it.
    let mut attributions = vec![NETWORK_ATTRIBUTION.to_owned()];
    for source in sources {
        let Some(text) = given.get(&source) else {
            continue;
        };
        let own = text
            .strip_prefix(NETWORK_ATTRIBUTION)
            .unwrap_or(text)
            .trim_start_matches(['.', ' '])
            .trim();
        if !own.is_empty() && !attributions.iter().any(|a| a == own) {
            attributions.push(own.to_owned());
        }
    }
    Answer {
        vessels,
        attributions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_reads_its_ships_and_their_sources_attributions() {
        let json = serde_json::json!({
            "attribution": {
                "aishub": "Open Waters AIS (https://openwaters.io/ais/). AISHub (https://www.aishub.net)",
                "barentswatch": "Open Waters AIS (https://openwaters.io/ais/). Data delivered by BarentsWatch.",
                "station": "Open Waters AIS (https://openwaters.io/ais/)"
            },
            "features": [
                {"geometry": {"coordinates": [7.2, 53.36], "type": "Point"}, "id": 211451030,
                 "properties": {"beam": 9, "cog": 20.8, "destination": "STRA_ENBR\\CKE SEDELS",
                    "draught": 2.5, "eta": "11-21 18:10", "kind": "vessel", "length": 85,
                    "mmsi": 211451030, "name": " EMTE", "seen": "2026-12-13T11:38:45Z",
                    "sog": 0, "source": "aishub", "type": 70}, "type": "Feature"},
                {"geometry": {"coordinates": [7.21, 53.35], "type": "Point"}, "id": 211767680,
                 "properties": {"cog": 360, "heading": 120, "destination": " __", "kind": "vessel",
                    "mmsi": 211767680, "name": "GERHARD", "seen": "2026-12-13T11:39:57Z",
                    "sog": 102.3, "source": "station", "type": 20}, "type": "Feature"},
                {"geometry": {"coordinates": [7.3, 53.4], "type": "Point"}, "id": 992111111,
                 "properties": {"kind": "aton", "mmsi": 992111111,
                    "seen": "2026-12-13T11:39:57Z", "source": "barentswatch"}, "type": "Feature"},
                {"geometry": {"coordinates": [7.3, 53.4], "type": "Point"}, "id": 211000001,
                 "properties": {"kind": "vessel", "mmsi": 211000001,
                    "seen": "2026-12-13T08:00:00Z", "source": "barentswatch"}, "type": "Feature"}
            ],
            "type": "FeatureCollection"
        });
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-13T11:40:00Z")
            .unwrap()
            .timestamp() as f64;
        let answer = parse(&json, now);
        // The aid to navigation and the report 3 h 40 min old are left out.
        assert_eq!(answer.vessels.len(), 2);
        let emte = &answer.vessels[0];
        assert_eq!(
            (emte.mmsi.as_str(), emte.name.as_str()),
            ("211451030", "EMTE")
        );
        assert_eq!((emte.lat, emte.lon, emte.course), (53.36, 7.2, 20.8));
        assert_eq!(emte.ship_type, Some(70));
        assert_eq!(emte.length_m, Some(85.0));
        assert_eq!(emte.observed_unix, now - 75.0);
        // No course: the heading; no speed (102.3) and no destination ("__").
        let gerhard = &answer.vessels[1];
        assert_eq!(gerhard.course, 120.0);
        assert_eq!(
            (gerhard.speed_knots, gerhard.destination.as_deref()),
            (None, None)
        );
        // The network once, then AISHub's own part; the station's adds nothing.
        assert_eq!(
            answer.attributions,
            [NETWORK_ATTRIBUTION, "AISHub (https://www.aishub.net)"]
        );
    }

    #[test]
    fn the_area_asked_stays_within_the_anonymous_limit_about_the_view() {
        let view = |latitude: f64, longitude: f64, altitude_km: f64| crate::ViewQuery {
            latitude,
            longitude,
            altitude_km,
            tilt_deg: 0.0,
            heading_deg: 0.0,
        };
        let area = |boxes: &[[f64; 4]]| -> f64 {
            boxes.iter().map(|[s, w, n, e]| (n - s) * (e - w)).sum()
        };
        // Close up the view's own box; far out cut to 100 square degrees about it.
        let close = boxes(view(54.0, 8.0, 100.0), 1.0);
        assert!(area(&close) < MAX_AREA_SQ_DEG);
        for (lat, lon) in [(54.0, 8.0), (0.0, 0.0), (70.0, 179.0), (-35.0, -179.5)] {
            let far = boxes(view(lat, lon, 3_000.0), 2.0);
            assert!(
                (area(&far) - MAX_AREA_SQ_DEG).abs() < 1e-6,
                "{lat},{lon}: {far:?}"
            );
            assert!(
                far.iter()
                    .all(|[s, w, n, e]| s < n && w < e && *w >= -180.0 && *e <= 180.0)
            );
            let middle = &far[0];
            assert!(middle[0] < lat && lat < middle[2]);
        }
        // Across the antimeridian: two boxes, either side.
        assert_eq!(boxes(view(-35.0, -179.5, 3_000.0), 2.0).len(), 2);
        // Moving within the area asked does not ask again; leaving it does.
        let asked = boxes(view(54.0, 8.0, 100.0), ASKED_MARGIN);
        assert!(serves(&asked, &boxes(view(54.1, 8.1, 100.0), 1.0)));
        assert!(!serves(&asked, &boxes(view(58.0, 8.0, 100.0), 1.0)));
    }
}
