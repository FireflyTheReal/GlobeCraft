//! AISStream.io: ships' AIS reports streamed over a WebSocket from a worldwide network
//! of volunteer stations, with the user's free key (Settings › Keys). The backup when
//! OpenSeaFeed's worldwide snapshot fails (Julien, 12 Dec 2026). Only the view's area
//! is asked for, and asked again as the view moves; reports are kept by ship until
//! they are too old.
use super::{MAX_REPORT_AGE_SECS, Vessel, now_unix};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const STREAM_URL: &str = "wss://stream.aisstream.io/v0/stream";
/// The reports asked for: Class A and B positions and the ships' details.
const MESSAGE_TYPES: [&str; 3] = [
    "PositionReport",
    "StandardClassBPositionReport",
    "ShipStaticData",
];
/// Ships kept at most (the nearest reports win by arriving; the oldest go first).
const MAX_SHIPS: usize = 60_000;
/// After a failed connection, a new one this much later.
const RETRY: Duration = Duration::from_secs(30);
/// The interface is woken at most this often while reports arrive.
const REPAINT_EVERY: Duration = Duration::from_secs(2);
/// The area asked for reaches this many times past the view, so that moving about
/// does not ask again at once.
const ASKED_MARGIN: f64 = 2.0;
/// A larger frame than this is not a report.
const MAX_MESSAGE_BYTES: usize = 64 * 1024;

/// Areas to stream, as south, west, north and east in degrees (none crosses the
/// antimeridian).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Areas(pub(super) Vec<[f64; 4]>);

impl Areas {
    /// Round the view: a box reaching `RADIUS_PER_ALTITUDE` times the camera's
    /// altitude (times `margin`) from what it looks at, the whole Earth from far out,
    /// split at the antimeridian.
    pub(super) fn round(view: crate::ViewQuery, margin: f64) -> Self {
        /// Degrees of latitude per kilometre of altitude the box reaches out.
        const RADIUS_PER_ALTITUDE: f64 = 1.5 / 111.0;
        const MIN_RADIUS_DEG: f64 = 1.0;
        /// From this radius on, the whole Earth.
        const WHOLE_EARTH_RADIUS_DEG: f64 = 60.0;
        let radius = (view.altitude_km * RADIUS_PER_ALTITUDE).max(MIN_RADIUS_DEG) * margin;
        if radius >= WHOLE_EARTH_RADIUS_DEG {
            return Self(vec![[-90.0, -180.0, 90.0, 180.0]]);
        }
        let south = (view.latitude - radius).max(-90.0);
        let north = (view.latitude + radius).min(90.0);
        // Wider in longitude toward the poles, as far as a degree of it is shorter.
        let cos = view.latitude.to_radians().cos().max(0.1);
        let half = (radius / cos).min(180.0);
        let (west, east) = (view.longitude - half, view.longitude + half);
        if half >= 180.0 {
            return Self(vec![[south, -180.0, north, 180.0]]);
        }
        let mut boxes = vec![[south, west.max(-180.0), north, east.min(180.0)]];
        if west < -180.0 {
            boxes.push([south, west + 360.0, north, 180.0]);
        }
        if east > 180.0 {
            boxes.push([south, -180.0, north, east - 360.0]);
        }
        Self(boxes)
    }

    /// Whether `self` (asked with a margin) still serves a view whose areas are
    /// `now`: while the view stays inside.
    pub(super) fn serves(&self, now: &Self) -> bool {
        let inside = |[s, w, n, e]: [f64; 4]| {
            self.0
                .iter()
                .any(|[s0, w0, n0, e0]| s >= *s0 && w >= *w0 && n <= *n0 && e <= *e0)
        };
        let area =
            |boxes: &Self| -> f64 { boxes.0.iter().map(|[s, w, n, e]| (n - s) * (e - w)).sum() };
        // Inside, and not so much larger that most of what streams is out of sight.
        now.0.iter().all(|b| inside(*b)) && area(self) <= area(now) * 16.0
    }

    fn subscription(&self, key: &str) -> String {
        let boxes: Vec<[[f64; 2]; 2]> = self
            .0
            .iter()
            .map(|[s, w, n, e]| [[*s, *w], [*n, *e]])
            .collect();
        serde_json::json!({
            "APIKey": key,
            "BoundingBoxes": boxes,
            "FilterMessageTypes": MESSAGE_TYPES,
        })
        .to_string()
    }
}

/// The stream while the layer wants it: a task that stays connected (again after a
/// failure) and keeps the ships reported, by MMSI.
pub(super) struct AisStream {
    ships: Arc<Mutex<HashMap<u64, Vessel>>>,
    error: Arc<Mutex<Option<String>>>,
    areas: tokio::sync::watch::Sender<Areas>,
    key: String,
    task: tokio::task::JoinHandle<()>,
}

impl AisStream {
    pub(super) fn start(
        runtime: &crate::runtime::ServiceRuntime,
        key: String,
        view: crate::ViewQuery,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let ships = Arc::new(Mutex::new(HashMap::new()));
        let error = Arc::new(Mutex::new(None));
        let (sender, receiver) = tokio::sync::watch::channel(Areas::round(view, ASKED_MARGIN));
        let task = runtime.handle().spawn(stream(
            key.clone(),
            receiver,
            ships.clone(),
            error.clone(),
            Arc::new(repaint),
        ));
        Self {
            ships,
            error,
            areas: sender,
            key,
            task,
        }
    }

    pub(super) fn key(&self) -> &str {
        &self.key
    }

    /// Streams round `view` from now on, unless the area streamed still covers it.
    pub(super) fn follow(&self, view: crate::ViewQuery) {
        self.areas.send_if_modified(|current| {
            if current.serves(&Areas::round(view, 1.0)) {
                return false;
            }
            *current = Areas::round(view, ASKED_MARGIN);
            true
        });
    }

    /// The ships reported recently enough, the old ones forgotten.
    pub(super) fn ships(&self) -> Vec<Vessel> {
        let now = now_unix();
        let Ok(mut ships) = self.ships.lock() else {
            return Vec::new();
        };
        ships.retain(|_, ship| now - ship.observed_unix <= MAX_REPORT_AGE_SECS);
        ships
            .values()
            .filter(|ship| ship.lat.is_finite() && ship.lon.is_finite())
            .cloned()
            .collect()
    }

    pub(super) fn error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|error| error.clone())
    }
}

impl Drop for AisStream {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Stays connected: a failed connection is tried again after `RETRY`.
async fn stream(
    key: String,
    mut areas: tokio::sync::watch::Receiver<Areas>,
    ships: Arc<Mutex<HashMap<u64, Vessel>>>,
    error: Arc<Mutex<Option<String>>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
) {
    loop {
        let result = connected(&key, &mut areas, &ships, &error, repaint.as_ref()).await;
        if let Err(cause) = result {
            crate::log_line!("Ships: AISStream: {cause}");
            if let Ok(mut error) = error.lock() {
                *error = Some(cause);
            }
            repaint();
        }
        tokio::time::sleep(RETRY).await;
    }
}

/// One connection: subscribes to the areas, takes in reports, subscribes again when
/// the areas change. Ends with the connection.
async fn connected(
    key: &str,
    areas: &mut tokio::sync::watch::Receiver<Areas>,
    ships: &Mutex<HashMap<u64, Vessel>>,
    error: &Mutex<Option<String>>,
    repaint: &(dyn Fn() + Send + Sync),
) -> Result<(), String> {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;
    let connector = tokio_tungstenite::Connector::Rustls(tls_config()?);
    let (mut socket, _) =
        tokio_tungstenite::connect_async_tls_with_config(STREAM_URL, None, false, Some(connector))
            .await
            .map_err(|e| format!("could not connect: {e}"))?;
    // The subscription goes first, within the three seconds the service waits.
    let subscription = areas.borrow_and_update().subscription(key);
    socket
        .send(Message::Text(subscription.into()))
        .await
        .map_err(|e| e.to_string())?;
    let mut woke = std::time::Instant::now();
    loop {
        tokio::select! {
            changed = areas.changed() => {
                if changed.is_err() {
                    return Ok(());
                }
                let subscription = areas.borrow_and_update().subscription(key);
                socket
                    .send(Message::Text(subscription.into()))
                    .await
                    .map_err(|e| e.to_string())?;
            }
            message = socket.next() => {
                let bytes = match message {
                    None => return Err("the stream closed".into()),
                    Some(Err(e)) => return Err(e.to_string()),
                    Some(Ok(Message::Text(text))) => text.as_bytes().to_vec(),
                    Some(Ok(Message::Binary(bytes))) => bytes.to_vec(),
                    Some(Ok(Message::Close(frame))) => {
                        return Err(frame.map_or_else(
                            || "the stream closed".to_owned(),
                            |frame| format!("the stream closed: {}", frame.reason),
                        ));
                    }
                    Some(Ok(_)) => continue,
                };
                if bytes.len() > MAX_MESSAGE_BYTES {
                    continue;
                }
                let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                    continue;
                };
                // A refused key or subscription answers {"error": ...}.
                if let Some(refused) = json.get("error").and_then(|e| e.as_str()) {
                    return Err(format!("refused: {refused}"));
                }
                if let Ok(mut ships) = ships.lock() {
                    take_report(&mut ships, &json, now_unix());
                }
                if let Ok(mut error) = error.lock() {
                    *error = None;
                }
                if woke.elapsed() >= REPAINT_EVERY {
                    woke = std::time::Instant::now();
                    repaint();
                }
            }
        }
    }
}

/// TLS with the web's root certificates and rustls' own aws-lc provider (rustls is
/// built with two providers here, so none is chosen by default).
fn tls_config() -> Result<Arc<rustls::ClientConfig>, String> {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| e.to_string())?
    .with_root_certificates(roots)
    .with_no_client_auth();
    Ok(Arc::new(config))
}

/// Folds one of AISStream's reports into `ships`: a position moves the ship (made at
/// its first report), its details fill in the rest.
pub(super) fn take_report(ships: &mut HashMap<u64, Vessel>, json: &serde_json::Value, now: f64) {
    let number = |v: &serde_json::Value| v.as_f64().filter(|v| v.is_finite());
    let meta = &json["MetaData"];
    let Some(mmsi) = meta["MMSI"].as_u64().filter(|m| *m > 0) else {
        return;
    };
    let name = meta["ShipName"].as_str().map(str::trim).unwrap_or("");
    let kind = json["MessageType"].as_str().unwrap_or("");
    let message = &json["Message"][kind];
    match kind {
        "PositionReport" | "StandardClassBPositionReport" => {
            let (Some(lat), Some(lon)) = (
                number(&message["Latitude"]).or_else(|| number(&meta["latitude"])),
                number(&message["Longitude"]).or_else(|| number(&meta["longitude"])),
            ) else {
                return;
            };
            // AIS sends 91 and 181 for "not available".
            if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
                return;
            }
            if !ships.contains_key(&mmsi) && ships.len() >= MAX_SHIPS {
                let oldest = ships
                    .iter()
                    .min_by(|a, b| a.1.observed_unix.total_cmp(&b.1.observed_unix))
                    .map(|(mmsi, _)| *mmsi);
                if let Some(oldest) = oldest {
                    ships.remove(&oldest);
                }
            }
            let ship = ships.entry(mmsi).or_insert_with(|| Vessel {
                mmsi: mmsi.to_string(),
                name: String::new(),
                lat,
                lon,
                course: 0.0,
                speed_knots: None,
                ship_type: None,
                destination: None,
                eta: None,
                draught_m: None,
                length_m: None,
                beam_m: None,
                observed_unix: now,
            });
            ship.lat = lat;
            ship.lon = lon;
            // 360 is "not available" for the course; keep the last one then.
            if let Some(course) = number(&message["Cog"]).filter(|c| (0.0..360.0).contains(c)) {
                ship.course = course;
            }
            ship.speed_knots = number(&message["Sog"]).filter(|s| (0.0..=102.2).contains(s));
            ship.observed_unix = now;
            if !name.is_empty() {
                name.clone_into(&mut ship.name);
            }
        }
        "ShipStaticData" => {
            // Details only for a ship already placed: they carry no position.
            let Some(ship) = ships.get_mut(&mmsi) else {
                return;
            };
            let text = |v: &serde_json::Value| {
                v.as_str()
                    .map(|s| s.trim().trim_end_matches('@').trim().to_owned())
                    .filter(|s| !s.is_empty())
            };
            if let Some(name) = text(&message["Name"]) {
                ship.name = name;
            }
            ship.ship_type = number(&message["Type"])
                .filter(|t| (1.0..=99.0).contains(t))
                .map(|t| t as u16);
            ship.destination = text(&message["Destination"]);
            ship.draught_m = number(&message["MaximumStaticDraught"]).filter(|d| *d > 0.0);
            let dimension = &message["Dimension"];
            let sum = |a: &str, b: &str| {
                Some(number(&dimension[a])? + number(&dimension[b])?).filter(|v| *v > 0.0)
            };
            ship.length_m = sum("A", "B");
            ship.beam_m = sum("C", "D");
            let eta = &message["Eta"];
            ship.eta = match (
                eta["Month"].as_u64(),
                eta["Day"].as_u64(),
                eta["Hour"].as_u64(),
                eta["Minute"].as_u64(),
            ) {
                // Month 0 and day 0 are "not available".
                (Some(month @ 1..=12), Some(day @ 1..=31), Some(hour), Some(minute))
                    if hour < 24 && minute < 60 =>
                {
                    Some(format!("{month:02}-{day:02} {hour:02}:{minute:02} UTC"))
                }
                _ => None,
            };
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_place_a_ship_and_its_details_fill_it_in() {
        let mut ships = HashMap::new();
        let position = serde_json::json!({
            "MessageType": "PositionReport",
            "MetaData": {"MMSI": 259000420, "ShipName": "AUGUSTSON   ", "latitude": 66.02, "longitude": 12.25},
            "Message": {"PositionReport": {"Cog": 308.0, "Sog": 12.4, "Latitude": 66.02695, "Longitude": 12.2538}}
        });
        take_report(&mut ships, &position, 1000.0);
        let ship = &ships[&259000420];
        assert_eq!((ship.lat, ship.lon), (66.02695, 12.2538));
        assert_eq!(ship.name, "AUGUSTSON");
        assert_eq!((ship.course, ship.speed_knots), (308.0, Some(12.4)));
        let details = serde_json::json!({
            "MessageType": "ShipStaticData",
            "MetaData": {"MMSI": 259000420, "ShipName": "AUGUSTSON"},
            "Message": {"ShipStaticData": {"Name": "AUGUSTSON@@@", "Type": 70, "Destination": "BODO",
                "MaximumStaticDraught": 6.2, "Dimension": {"A": 80, "B": 20, "C": 8, "D": 7},
                "Eta": {"Month": 12, "Day": 14, "Hour": 6, "Minute": 30}}}
        });
        take_report(&mut ships, &details, 1001.0);
        let ship = &ships[&259000420];
        assert_eq!(ship.ship_type, Some(70));
        assert_eq!(ship.destination.as_deref(), Some("BODO"));
        assert_eq!((ship.length_m, ship.beam_m), (Some(100.0), Some(15.0)));
        assert_eq!(ship.eta.as_deref(), Some("12-14 06:30 UTC"));
        // Details of a ship never placed, or a position "not available", change nothing.
        let unknown = serde_json::json!({"MessageType": "ShipStaticData",
            "MetaData": {"MMSI": 1}, "Message": {"ShipStaticData": {"Type": 30}}});
        take_report(&mut ships, &unknown, 1002.0);
        let lost = serde_json::json!({"MessageType": "PositionReport", "MetaData": {"MMSI": 2},
            "Message": {"PositionReport": {"Latitude": 91.0, "Longitude": 181.0}}});
        take_report(&mut ships, &lost, 1002.0);
        assert_eq!(ships.len(), 1);
    }

    /// The TLS settings build without a process-wide default provider.
    #[test]
    fn tls_is_set_up_with_its_own_provider() {
        assert!(tls_config().is_ok());
        let subscription = Areas(vec![[1.0, 2.0, 3.0, 4.0]]).subscription("k");
        let json: serde_json::Value = serde_json::from_str(&subscription).unwrap();
        assert_eq!(
            json["BoundingBoxes"],
            serde_json::json!([[[1.0, 2.0], [3.0, 4.0]]])
        );
        assert_eq!(json["APIKey"], "k");
    }

    #[test]
    fn the_area_follows_the_view_and_splits_at_the_antimeridian() {
        let view = |latitude, longitude, altitude_km| crate::ViewQuery {
            latitude,
            longitude,
            altitude_km,
            ..Default::default()
        };
        // From far out: the whole Earth.
        assert_eq!(
            Areas::round(view(0.0, 0.0, 20_000.0), 1.0).0,
            vec![[-90.0, -180.0, 90.0, 180.0]]
        );
        // Over Bergen at 300 km: a box of about 8° round it, with the margin.
        let bergen = Areas::round(view(60.4, 5.3, 300.0), ASKED_MARGIN);
        assert_eq!(bergen.0.len(), 1);
        let [s, w, n, e] = bergen.0[0];
        assert!(s < 60.4 && n > 60.4 && w < 5.3 && e > 5.3 && n - s < 20.0);
        // Moving a little stays served; far does not.
        assert!(bergen.serves(&Areas::round(view(60.9, 5.9, 300.0), 1.0)));
        assert!(!bergen.serves(&Areas::round(view(50.0, 5.4, 300.0), 1.0)));
        // Over Fiji: both sides of the antimeridian.
        let fiji = Areas::round(view(-17.0, 179.5, 300.0), 1.0);
        assert_eq!(fiji.0.len(), 2);
        assert!(
            fiji.0
                .iter()
                .all(|[_, w, _, e]| (-180.0..=180.0).contains(w) && w < e)
        );
    }
}
