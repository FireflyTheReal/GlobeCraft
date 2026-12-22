//! Open Waters AIS (openwaters.io): the ships of the whole world from an open network
//! of government feeds, partner data and volunteer receivers, without an account. They
//! come as the network's vector tiles, which have no limit of area: the world coarsely
//! first (16 tiles, a second or two), then a level finer, and over both the view's own
//! tiles, where every ship is exact. A tile holds a ship in every few pixels at most, so
//! the coarse levels thin out crowded waters. A picked ship is asked for by itself, as
//! tiles leave out destinations. Its limit is 600 tiles a minute an address.
use super::{MAX_REPORT_AGE_SECS, Vessel, measurement, number, ship_type, text, valid_position};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const VESSELS_URL: &str = "https://ais.openwaters.io/v1/vessels";
const LAYER: &str = "vessels";
/// The world is shown from this level as soon as it is here (4,000 ships, 0.25 MB)…
const FIRST_ZOOM: u8 = 2;
/// …and from this one after it (over 9,000 ships, 0.5 MB on 22 Dec 2026).
const WORLD_ZOOM: u8 = 3;
/// The finest level the network makes.
const MAX_ZOOM: u8 = 14;
/// The view's box is about this many of its own tiles wide.
const TILES_ACROSS_VIEW: f64 = 4.0;
/// The world's tiles are asked for again this often, the view's this often (the
/// network makes them anew every 10 s at most).
const WORLD_REFRESH: Duration = Duration::from_secs(120);
const VIEW_REFRESH: Duration = Duration::from_secs(30);
/// Tiles of an earlier view stay this long, for coming back.
const KEPT: Duration = Duration::from_secs(300);
/// A failed tile is asked for again after this long.
const RETRY: Duration = Duration::from_secs(20);
/// Requests at once, and in any minute: two thirds of what the network allows.
const PARALLEL: usize = 16;
const MAX_A_MINUTE: usize = 400;
/// While tiles arrive, the ships shown are put together again this often.
const MERGE_EVERY: Duration = Duration::from_millis(500);
/// The picked ship's details are asked for this often.
const DETAIL_REFRESH: Duration = Duration::from_secs(60);
/// A coarser tile's report replaces a finer one's when it is this much newer: a report's
/// time is known to about 10 s, and a coarse tile's place to a kilometre.
const CLEARLY_NEWER_SECS: f64 = 90.0;
/// Without an answer for this long after a failure, the network counts as failing.
const FAILING_AFTER: Duration = Duration::from_secs(180);
const MAX_TILE_BYTES: u64 = 8 * 1024 * 1024;

/// A tile: level, column, row.
type Key = (u8, u32, u32);

/// Ships, and the sources they came from.
#[derive(Clone, Debug, Default)]
pub(super) struct Ships {
    pub(super) vessels: Arc<[Vessel]>,
    pub(super) sources: BTreeSet<String>,
}

struct Held {
    ships: Ships,
    at: Instant,
}

enum Arrived {
    Tile(Key, Result<Ships, crate::Error>),
    /// The network asks to wait; the tile is asked for again.
    Wait(Key, Duration),
    Merged(Ships),
    Detail(Option<Box<Vessel>>),
}

/// The tiles held, asked for and to come.
pub(super) struct OpenWaters {
    held: HashMap<Key, Held>,
    asking: HashSet<Key>,
    failed: HashMap<Key, Instant>,
    /// When requests were made, over the last minute.
    asked: VecDeque<Instant>,
    paused_until: Option<Instant>,
    error: Option<crate::Error>,
    answered: Option<Instant>,
    /// Tiles arrived since the ships were last put together.
    changed: bool,
    merging: bool,
    merged_at: Option<Instant>,
    detail: Option<Box<Vessel>>,
    /// The ship whose details were asked for, and when.
    detail_asked: Option<(String, Instant)>,
    channel: (mpsc::Sender<Arrived>, mpsc::Receiver<Arrived>),
}

impl Default for OpenWaters {
    fn default() -> Self {
        Self {
            held: HashMap::new(),
            asking: HashSet::new(),
            failed: HashMap::new(),
            asked: VecDeque::new(),
            paused_until: None,
            error: None,
            answered: None,
            changed: false,
            merging: false,
            merged_at: None,
            detail: None,
            detail_asked: None,
            channel: mpsc::channel(),
        }
    }
}

impl OpenWaters {
    /// Asks for the tiles that are due, nearest the need first; the ships put together
    /// anew, when they were. `picked` is the ship whose details are wanted.
    pub(super) fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        view: crate::ViewQuery,
        picked: Option<&str>,
        repaint: impl Fn() + Clone + Send + Sync + 'static,
    ) -> Option<Ships> {
        let shown = self.receive();
        let now = Instant::now();
        let seen = view_tiles(view);
        self.held.retain(|key, held| {
            key.0 == WORLD_ZOOM || seen.contains(key) || held.at.elapsed() < KEPT
        });
        for key in self.due(view, &seen) {
            if !self.may_ask(now) {
                break;
            }
            self.asked.push_back(now);
            self.asking.insert(key);
            let (send, repaint) = (self.channel.0.clone(), repaint.clone());
            runtime.spawn(async move {
                let _ = send.send(match tile(key).await {
                    Ok(Ok(ships)) => Arrived::Tile(key, Ok(ships)),
                    Ok(Err(wait)) => Arrived::Wait(key, wait),
                    Err(error) => Arrived::Tile(key, Err(error)),
                });
                repaint();
            });
        }
        self.ask_detail(runtime, picked, repaint.clone());
        self.merge(runtime, repaint);
        shown
    }

    fn receive(&mut self) -> Option<Ships> {
        let mut shown = None;
        while let Ok(arrived) = self.channel.1.try_recv() {
            match arrived {
                Arrived::Tile(key, Ok(ships)) => {
                    self.asking.remove(&key);
                    self.failed.remove(&key);
                    let at = Instant::now();
                    self.held.insert(key, Held { ships, at });
                    (self.error, self.answered, self.changed) = (None, Some(at), true);
                    if self.world_complete() {
                        self.held.retain(|key, _| key.0 >= WORLD_ZOOM);
                    }
                }
                Arrived::Tile(key, Err(error)) => {
                    self.asking.remove(&key);
                    self.failed.insert(key, Instant::now());
                    self.error = Some(error);
                }
                Arrived::Wait(key, wait) => {
                    self.asking.remove(&key);
                    self.wait(wait);
                }
                Arrived::Merged(ships) => {
                    self.merging = false;
                    shown = Some(ships);
                }
                Arrived::Detail(ship) => {
                    // An answer for a ship no longer picked is dropped.
                    let wanted = self.detail_asked.as_ref().map(|(mmsi, _)| mmsi);
                    if let Some(ship) = ship.filter(|ship| Some(&ship.mmsi) == wanted) {
                        self.detail = Some(ship);
                        self.changed = true;
                    }
                }
            }
        }
        shown
    }

    fn world_complete(&self) -> bool {
        let world = self.held.keys().filter(|key| key.0 == WORLD_ZOOM).count();
        world == 1 << (2 * WORLD_ZOOM)
    }

    /// The tiles to ask for now, in order: the coarse world until the finer one is
    /// here, the view's, then the world's from the view outward.
    fn due(&self, view: crate::ViewQuery, seen: &[Key]) -> Vec<Key> {
        let mut wanted: Vec<(Key, Duration)> = Vec::new();
        if !self.world_complete() {
            let first = world_tiles(FIRST_ZOOM, view);
            wanted.extend(first.into_iter().map(|key| (key, WORLD_REFRESH)));
        }
        wanted.extend(seen.iter().map(|&key| (key, VIEW_REFRESH)));
        let world = world_tiles(WORLD_ZOOM, view);
        wanted.extend(world.into_iter().map(|key| (key, WORLD_REFRESH)));
        wanted
            .into_iter()
            .filter(|(key, refresh)| {
                let held = self.held.get(key);
                !self.asking.contains(key)
                    && held.is_none_or(|held| held.at.elapsed() >= *refresh)
                    && self.failed.get(key).is_none_or(|at| at.elapsed() >= RETRY)
            })
            .map(|(key, _)| key)
            .collect()
    }

    /// Whether another request keeps within the network's limits.
    fn may_ask(&mut self, now: Instant) -> bool {
        while self
            .asked
            .front()
            .is_some_and(|at| now.duration_since(*at) >= Duration::from_secs(60))
        {
            self.asked.pop_front();
        }
        self.asking.len() < PARALLEL
            && self.asked.len() < MAX_A_MINUTE
            && self.paused_until.is_none_or(|until| now >= until)
    }

    fn ask_detail(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        picked: Option<&str>,
        repaint: impl Fn() + Send + Sync + 'static,
    ) {
        let Some(mmsi) = picked else {
            (self.detail, self.detail_asked) = (None, None);
            return;
        };
        if self
            .paused_until
            .is_some_and(|until| Instant::now() < until)
        {
            return;
        }
        let asked = self.detail_asked.as_ref();
        if asked.is_some_and(|(of, at)| of == mmsi && at.elapsed() < DETAIL_REFRESH) {
            return;
        }
        if asked.is_some_and(|(of, _)| of != mmsi) {
            self.detail = None;
        }
        self.detail_asked = Some((mmsi.to_owned(), Instant::now()));
        let (send, mmsi) = (self.channel.0.clone(), mmsi.to_owned());
        runtime.spawn(async move {
            // Without them the ship keeps what its tile says.
            let ship = detail(&mmsi).await.unwrap_or_else(|error| {
                crate::log_line!("Ships: no details of {mmsi}: {error}");
                None
            });
            let _ = send.send(Arrived::Detail(ship.map(Box::new)));
            repaint();
        });
    }

    /// Puts the ships of all tiles together, away from the interface's thread.
    fn merge(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        repaint: impl Fn() + Send + Sync + 'static,
    ) {
        let soon =
            !self.asking.is_empty() && self.merged_at.is_some_and(|at| at.elapsed() < MERGE_EVERY);
        if !self.changed || self.merging || soon {
            return;
        }
        (self.changed, self.merging, self.merged_at) = (false, true, Some(Instant::now()));
        let tiles: Vec<(u8, Ships)> = self
            .held
            .iter()
            .map(|(key, held)| (key.0, held.ships.clone()))
            .collect();
        let (send, detail) = (self.channel.0.clone(), self.detail.clone());
        runtime.spawn(async move {
            let ships = crate::cpu::run(crate::cpu::Service::Features, move || {
                let now = globecraft_core::math::now_unix();
                Ok(together(tiles, detail.as_deref(), now))
            })
            .await
            .unwrap_or_default();
            let _ = send.send(Arrived::Merged(ships));
            repaint();
        });
    }

    /// Asks for nothing for `pause`.
    pub(super) fn wait(&mut self, pause: Duration) {
        self.paused_until = Some(Instant::now() + pause);
    }

    pub(super) fn loading(&self) -> bool {
        !self.asking.is_empty() || self.merging
    }

    pub(super) fn error(&self) -> Option<&crate::Error> {
        self.error.as_ref()
    }

    /// Whether the network fails and has not answered for a while: its backups' turn.
    pub(super) fn failing(&self) -> bool {
        self.error.is_some() && self.answered.is_none_or(|at| at.elapsed() >= FAILING_AFTER)
    }
}

/// Every tile of a level, those nearest the view first.
fn world_tiles(zoom: u8, view: crate::ViewQuery) -> Vec<Key> {
    let n = 1u32 << zoom;
    let (column, row) = position(view.latitude, view.longitude, zoom);
    let mut keys: Vec<Key> = (0..n)
        .flat_map(|y| (0..n).map(move |x| (zoom, x, y)))
        .collect();
    keys.sort_by_key(|&(_, x, y)| {
        let across = (f64::from(x) + 0.5 - column).abs();
        let across = across.min(f64::from(n) - across);
        ((across.hypot(f64::from(y) + 0.5 - row)) * 1_000.0) as u64
    });
    keys
}

/// A place in tiles of a level: column and row with their fractions.
fn position(lat: f64, lon: f64, zoom: u8) -> (f64, f64) {
    let n = f64::from(1u32 << zoom);
    let lat = lat.clamp(-85.05, 85.05).to_radians();
    (
        (lon + 180.0) / 360.0 * n,
        (1.0 - lat.tan().asinh() / std::f64::consts::PI) / 2.0 * n,
    )
}

/// The view's own tiles: none while the world's are as fine as it shows.
fn view_tiles(view: crate::ViewQuery) -> Vec<Key> {
    let boxes = super::aisstream::Areas::round(view, 1.0).0;
    let width: f64 = boxes.iter().map(|[_, w, _, e]| e - w).sum();
    let zoom = (TILES_ACROSS_VIEW * 360.0 / width.max(1e-6)).log2().floor();
    if zoom <= f64::from(WORLD_ZOOM) {
        return Vec::new();
    }
    let zoom = zoom.min(f64::from(MAX_ZOOM)) as u8;
    let last = (1u32 << zoom) - 1;
    let mut keys = Vec::new();
    for [south, west, north, east] in boxes {
        let (left, top) = position(north, west, zoom);
        let (right, bottom) = position(south, east, zoom);
        for y in top as u32..=(bottom as u32).min(last) {
            for x in left as u32..=(right as u32).min(last) {
                keys.push((zoom, x, y));
            }
        }
    }
    keys
}

/// The ships of tiles of different levels, each ship once: from the finest tile that
/// has it, unless a coarser one's report is clearly newer. `detail` is the picked
/// ship's own answer.
fn together(mut tiles: Vec<(u8, Ships)>, detail: Option<&Vessel>, now: f64) -> Ships {
    tiles.sort_by_key(|(zoom, _)| std::cmp::Reverse(*zoom));
    let mut best: HashMap<&str, &Vessel> = HashMap::new();
    for ship in tiles.iter().flat_map(|(_, ships)| ships.vessels.iter()) {
        if now - ship.observed_unix > MAX_REPORT_AGE_SECS {
            continue;
        }
        best.entry(&ship.mmsi)
            .and_modify(|kept| {
                if ship.observed_unix > kept.observed_unix + CLEARLY_NEWER_SECS {
                    *kept = ship;
                }
            })
            .or_insert(ship);
    }
    let mut vessels: Vec<Vessel> = best.into_values().cloned().collect();
    // In a fixed order, so names do not jump between ships as tiles come.
    vessels.sort_unstable_by(|a, b| a.mmsi.cmp(&b.mmsi));
    if let Some(detail) = detail
        && let Some(ship) = vessels.iter_mut().find(|ship| ship.mmsi == detail.mmsi)
    {
        let tile = std::mem::replace(ship, detail.clone());
        if tile.observed_unix > detail.observed_unix + CLEARLY_NEWER_SECS {
            (ship.lat, ship.lon, ship.course) = (tile.lat, tile.lon, tile.course);
            (ship.speed_knots, ship.observed_unix) = (tile.speed_knots, tile.observed_unix);
        }
    }
    Ships {
        vessels: vessels.into(),
        sources: tiles
            .into_iter()
            .flat_map(|(_, ships)| ships.sources)
            .collect(),
    }
}

fn request(url: &str) -> Result<reqwest::RequestBuilder, crate::Error> {
    Ok(crate::http::client(crate::http::Policy::Vessels)?
        .get(url)
        .header(
            reqwest::header::USER_AGENT,
            crate::network::OPEN_WATERS_USER_AGENT,
        ))
}

/// A tile's ships, or how long the network asks to wait.
async fn tile((zoom, x, y): Key) -> Result<Result<Ships, Duration>, crate::Error> {
    let url =
        format!("{VESSELS_URL}/tiles/{zoom}/{x}/{y}?kind=vessel&max_age={MAX_REPORT_AGE_SECS:.0}");
    let bytes = match crate::http::body_or_retry_after(request(&url)?, MAX_TILE_BYTES).await? {
        crate::http::Fetched::Body(bytes) => bytes,
        crate::http::Fetched::RetryAfter(wait) => return Ok(Err(wait)),
    };
    crate::cpu::run(crate::cpu::Service::Features, move || {
        read_tile(&bytes, (zoom, x, y), globecraft_core::math::now_unix())
            .ok_or_else(|| crate::Error::msg("a tile of ships could not be read"))
    })
    .await
    .map(Ok)
}

fn read_tile(bytes: &[u8], (zoom, x, y): Key, now: f64) -> Option<Ships> {
    let mut vessels = Vec::new();
    let mut sources = BTreeSet::new();
    let n = f64::from(1u32 << zoom);
    for layer in crate::mvt::decode(bytes, |name| name == LAYER)? {
        let extent = f64::from(layer.extent);
        for feature in &layer.features {
            let number = |key| {
                layer
                    .tag(feature, key)
                    .and_then(crate::mvt::Value::as_number)
            };
            let (Some(mmsi), Some(age), Some(&(at_x, at_y))) = (
                number("mmsi"),
                number("age_s"),
                feature.parts.first().and_then(|part| part.first()),
            ) else {
                continue;
            };
            let lon = (f64::from(x) + at_x / extent) / n * 360.0 - 180.0;
            let v = std::f64::consts::PI * (1.0 - 2.0 * (f64::from(y) + at_y / extent) / n);
            let lat = v.sinh().atan().to_degrees();
            let observed = now - age;
            // A tile's margin repeats its neighbours' ships, past the date line too.
            if !valid_position(lat, lon, observed, now) {
                continue;
            }
            let text = |key| layer.tag(feature, key).and_then(crate::mvt::Value::as_text);
            if let Some(source) = text("source") {
                sources.insert(source.to_owned());
            }
            let size = |key| number(key).filter(|metres| *metres > 0.0);
            vessels.push(Vessel {
                mmsi: format!("{mmsi:.0}"),
                name: text("name").unwrap_or("").trim().to_owned(),
                lat,
                lon,
                course: number("cog")
                    .filter(|cog| *cog < 360.0)
                    .or_else(|| number("hdg").filter(|heading| *heading < 360.0))
                    .unwrap_or(0.0),
                speed_knots: number("sog").filter(|s| (0.0..=102.2).contains(s)),
                ship_type: number("type")
                    .filter(|code| (0.0..=99.0).contains(code))
                    .map(|code| code as u16),
                destination: None,
                eta: None,
                draught_m: None,
                length_m: size("length"),
                beam_m: size("beam"),
                observed_unix: observed,
            });
        }
    }
    Some(Ships {
        vessels: vessels.into(),
        sources,
    })
}

/// One ship with what tiles leave out; `None` when its report is too old.
async fn detail(mmsi: &str) -> Result<Option<Vessel>, crate::Error> {
    if !mmsi.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(None);
    }
    let answer = request(&format!("{VESSELS_URL}/{mmsi}"))?;
    let json = crate::http::parse_json(crate::http::body(answer, MAX_TILE_BYTES).await?).await?;
    Ok(read_detail(&json, globecraft_core::math::now_unix()))
}

fn read_detail(feature: &serde_json::Value, now: f64) -> Option<Vessel> {
    let coords = feature.pointer("/geometry/coordinates")?.as_array()?;
    let (lon, lat) = (number(coords.first())?, number(coords.get(1))?);
    let p = &feature["properties"];
    let seen = chrono::DateTime::parse_from_rfc3339(p["seen"].as_str()?).ok()?;
    let observed = seen.timestamp_millis() as f64 / 1000.0;
    if !valid_position(lat, lon, observed, now) {
        return None;
    }
    let mmsi = number(p.get("mmsi")).or_else(|| number(feature.get("id")))?;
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
        destination: text(p.get("destination")).filter(|d| d.chars().any(char::is_alphanumeric)),
        eta: text(p.get("eta")),
        draught_m: measurement(p.get("draught")),
        length_m: measurement(p.get("length")),
        beam_m: measurement(p.get("beam")),
        observed_unix: observed,
    })
}

/// What each source asks to be credited with (openwaters.io/ais/faq/license, read
/// 2026-12-22), each text once; a source not known here by its own name.
pub(super) fn credits(sources: &BTreeSet<String>) -> Vec<String> {
    let mut credits: Vec<String> = Vec::new();
    for source in sources {
        let credit = match source.split(':').next().unwrap_or(source) {
            "aishub" => "Data: AISHub contributors",
            "aisstream" => "aisstream.io",
            "barentswatch" => {
                "Data delivered by BarentsWatch, AIS data from the Norwegian Coastal Administration (NLOD 2.0)"
            }
            "kystverket" => {
                "Contains data under NLOD 2.0 distributed by the Norwegian Coastal Administration"
            }
            "digitraffic" => "Source: Fintraffic / digitraffic.fi, license CC BY 4.0",
            "station" | "udp" | "mmsi" | "peer" => {
                "Contains information from the Open Waters AIS volunteer database (ODbL 1.0)"
            }
            other => other,
        };
        if !credits.iter().any(|known| known == credit) {
            credits.push(credit.to_owned());
        }
    }
    credits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mvt::encode::{TestFeature, TestValue, layer, tile as encoded};

    const NOW: f64 = 1_800_000_000.0;

    fn view(latitude: f64, longitude: f64, altitude_km: f64) -> crate::ViewQuery {
        crate::ViewQuery {
            latitude,
            longitude,
            altitude_km,
            tilt_deg: 0.0,
            heading_deg: 0.0,
        }
    }

    fn ship(mmsi: &str, lat: f64, age: f64) -> Vessel {
        Vessel {
            mmsi: mmsi.into(),
            name: String::new(),
            lat,
            lon: 8.0,
            course: 0.0,
            speed_knots: None,
            ship_type: None,
            destination: None,
            eta: None,
            draught_m: None,
            length_m: None,
            beam_m: None,
            observed_unix: NOW - age,
        }
    }

    fn ships(vessels: &[Vessel], source: &str) -> Ships {
        Ships {
            vessels: vessels.into(),
            sources: BTreeSet::from([source.to_owned()]),
        }
    }

    #[test]
    fn a_tile_reads_its_ships_where_they_are() {
        let feature = |mmsi: i64, age: i64, at: (i32, i32)| TestFeature {
            tags: vec![
                ("mmsi", TestValue::Int(mmsi)),
                ("age_s", TestValue::Int(age)),
                ("name", TestValue::Text(" MAYA ")),
                ("source", TestValue::Text("aishub")),
                ("cog", TestValue::Int(360)),
                ("hdg", TestValue::Int(120)),
                ("sog", TestValue::Int(9)),
                ("type", TestValue::Int(70)),
                ("length", TestValue::Int(130)),
                ("beam", TestValue::Int(0)),
            ],
            kind: 1,
            parts: vec![vec![at]],
        };
        let bytes = encoded(&[layer(
            "vessels",
            4096,
            &[
                feature(205_214_000, 57, (2048, 4096)),
                // Too old, and past the date line in the margin.
                feature(1, 6_000, (2048, 2048)),
                feature(2, 10, (-20, 2048)),
            ],
        )]);
        // Level 1's north-western tile: its middle bottom is the equator at 90° west.
        let read = read_tile(&bytes, (1, 0, 0), NOW).unwrap();
        assert_eq!(read.vessels.len(), 1);
        let maya = &read.vessels[0];
        assert_eq!(
            (maya.mmsi.as_str(), maya.name.as_str()),
            ("205214000", "MAYA")
        );
        assert!(maya.lat.abs() < 1e-9 && (maya.lon + 90.0).abs() < 1e-9);
        assert_eq!((maya.course, maya.speed_knots), (120.0, Some(9.0)));
        assert_eq!(
            (maya.ship_type, maya.length_m, maya.beam_m),
            (Some(70), Some(130.0), None)
        );
        assert_eq!(maya.observed_unix, NOW - 57.0);
        assert_eq!(credits(&read.sources), ["Data: AISHub contributors"]);
    }

    #[test]
    fn the_finest_tile_places_a_ship_unless_its_report_is_clearly_older() {
        let coarse = ships(
            &[
                ship("1", 54.0, 10.0),
                ship("2", 54.0, 10.0),
                ship("3", 0.0, 10.0),
            ],
            "station:a",
        );
        let fine = ships(&[ship("1", 54.01, 40.0), ship("2", 54.01, 600.0)], "udp:b");
        let all = together(vec![(3, coarse), (9, fine)], None, NOW);
        let lat: Vec<f64> = all.vessels.iter().map(|ship| ship.lat).collect();
        assert_eq!(lat, [54.01, 54.0, 0.0]);
        // Two kinds of volunteers, one credit.
        assert_eq!(credits(&all.sources).len(), 1);
    }

    #[test]
    fn a_picked_ship_takes_its_own_details_and_the_newer_place() {
        let tiles = || vec![(3, ships(&[ship("1", 54.0, 10.0)], "aishub"))];
        let mut own = ship("1", 54.02, 20.0);
        own.destination = Some("RIO".into());
        let all = together(tiles(), Some(&own), NOW);
        assert_eq!(all.vessels[0].lat, 54.02);
        assert_eq!(all.vessels[0].destination.as_deref(), Some("RIO"));
        own.observed_unix = NOW - 900.0;
        let all = together(tiles(), Some(&own), NOW);
        assert_eq!(all.vessels[0].lat, 54.0);
        assert_eq!(all.vessels[0].destination.as_deref(), Some("RIO"));
    }

    #[test]
    fn the_coarse_world_comes_first_then_the_view_then_the_finer_world() {
        let waters = OpenWaters::default();
        let bight = view(54.0, 8.0, 100.0);
        let seen = view_tiles(bight);
        assert!((4..=36).contains(&seen.len()), "{}", seen.len());
        let due = waters.due(bight, &seen);
        assert_eq!(due.len(), 16 + seen.len() + 64);
        assert!(due[..16].iter().all(|key| key.0 == FIRST_ZOOM));
        // The tile the view is in leads.
        assert_eq!(due[0], (2, 2, 1));
        assert!(due[16].0 > WORLD_ZOOM && due.last().unwrap().0 == WORLD_ZOOM);
        // From far out the world's own tiles do, wherever the view is.
        assert!(view_tiles(view(0.0, 0.0, 12_000.0)).is_empty());
        for (lat, lon, altitude) in [(54.0, 8.0, 1.0), (89.0, 0.0, 50.0), (-35.0, -179.9, 300.0)] {
            let tiles = view_tiles(view(lat, lon, altitude));
            assert!(tiles.len() <= 60, "{lat} {lon}: {}", tiles.len());
            assert!(
                tiles
                    .iter()
                    .all(|&(zoom, x, y)| x < 1 << zoom && y < 1 << zoom)
            );
        }
    }

    #[test]
    fn requests_keep_within_the_minutes_limit_and_the_networks_pauses() {
        let mut waters = OpenWaters::default();
        let now = Instant::now();
        assert!(waters.may_ask(now));
        waters.asked = std::iter::repeat_n(now, MAX_A_MINUTE).collect();
        assert!(!waters.may_ask(now));
        assert!(waters.may_ask(now + Duration::from_secs(61)));
        waters.paused_until = Some(now + Duration::from_secs(90));
        assert!(!waters.may_ask(now + Duration::from_secs(61)));
    }

    #[test]
    fn a_ships_own_answer_reads_its_destination() {
        let mut json = serde_json::json!({
            "geometry": {"coordinates": [104.97, -1.92], "type": "Point"}, "id": 525_022_305,
            "properties": {"beam": 15, "cog": 315.7, "destination": "L.GAUNG/DUMAI",
                "draught": 2.5, "eta": "12-26 14:00", "length": 95, "mmsi": 525_022_305,
                "name": "MT SP1 BSI", "seen": "2026-12-22T20:52:10Z", "sog": 2.2, "type": 80}
        });
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-22T20:53:10Z")
            .unwrap()
            .timestamp() as f64;
        let ship = read_detail(&json, now).unwrap();
        assert_eq!(ship.mmsi, "525022305");
        assert_eq!(ship.destination.as_deref(), Some("L.GAUNG/DUMAI"));
        assert_eq!(
            (ship.draught_m, ship.observed_unix),
            (Some(2.5), now - 60.0)
        );
        json["properties"]["destination"] = "__".into();
        assert_eq!(read_detail(&json, now).unwrap().destination, None);
        assert!(read_detail(&json, now + 7_200.0).is_none());
    }
}
