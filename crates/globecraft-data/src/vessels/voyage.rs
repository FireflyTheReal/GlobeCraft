//! One selected ship: where it has been since it left port (Open Waters keeps every
//! ship's positions for a year), which port that was, the port it reports to be bound for
//! with the way there by sea, and its position every few seconds.
use super::ports::{self, Port};
use super::sea_route::{self, ShipSize};
use super::{Vessel, measurement, number, openwaters, ship_type, text};
use globecraft_core::math::{haversine_km, now_unix};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const MAX_TRACK_BYTES: u64 = 8_000_000;
const MAX_DETAIL_BYTES: u64 = 1_000_000;
/// The track is asked for this far back; the voyage begins in it where the ship last
/// left a port.
const TRACK_SECS: f64 = 30.0 * 86_400.0;
/// How often its position is asked for, and its whole track anew. The network answers
/// 120 such requests a minute.
const POSITION_EVERY: Duration = Duration::from_secs(15);
const TRACK_EVERY: Duration = Duration::from_secs(600);
/// After a failure.
const RETRY: Duration = Duration::from_secs(60);
/// A stay in one place, this small and long, is one in port when a port is there.
const STAY_KM: f64 = 1.5;
const STAY_SECS: f64 = 3.0 * 3600.0;
/// Two stays this near are in the same port.
const SAME_PORT_KM: f64 = 5.0;
/// Stretches nobody heard the ship on, this long, are filled with the way by sea.
const FILL_KM: f64 = 30.0;
/// The way ahead is worked out again when the ship has come this far.
const AHEAD_KM: f64 = 5.0;
/// Reports this close in time are one.
const SAME_REPORT_SECS: f64 = 5.0;
/// A report from the ships' list replaces the ship's own only when this much newer: the
/// list's places are coarse from afar.
const CLEARLY_NEWER_SECS: f64 = 90.0;
/// Slower than this a ship lies still.
const STILL_KNOTS: f64 = 0.8;

/// Long lines get a point every this many km, to lie on the globe.
const STEP_KM: f64 = 40.0;
/// The track's colours run to this speed.
pub const TOP_KNOTS: f64 = 25.0;
/// Slower than this its track is grey.
const GREY_KNOTS: f64 = 0.5;
/// A report is sailed on along its course for at most this long.
const MAX_SAIL_ON_SECS: f64 = 30.0 * 60.0;
const KM_PER_NAUTICAL_MILE: f64 = 1.852;

/// One position of a ship's track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShipPoint {
    pub unix: f64,
    pub lat: f64,
    pub lon: f64,
    pub speed_knots: Option<f64>,
    /// Nobody heard the ship between the position before and this one.
    pub after_gap: bool,
}

/// What the ship's own record adds to its position.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShipDetails {
    pub imo: Option<u32>,
    pub callsign: Option<String>,
    /// Two letters.
    pub flag: Option<String>,
    /// AIS navigational status, 0 to 15.
    pub status: Option<u8>,
    pub year_built: Option<u32>,
    pub builder: Option<String>,
    pub gross_tonnage: Option<u32>,
}

/// What is known of the selected ship.
#[derive(Clone, Debug, Default)]
pub struct SelectedShip {
    pub mmsi: String,
    /// Its newest report.
    pub ship: Option<Vessel>,
    pub details: ShipDetails,
    /// Since it left port, oldest first (else as far back as it is known).
    pub track: Arc<[ShipPoint]>,
    /// The way by sea over each stretch nobody heard it on.
    pub gaps: Arc<[Vec<(f64, f64)>]>,
    /// The port it left; none when it left it before the track begins.
    pub origin: Option<&'static Port>,
    pub destination: Option<&'static Port>,
    /// The way by sea to its destination, from where it was when that was worked out.
    pub ahead: Arc<[(f64, f64)]>,
    /// The port it lies in now, and since when.
    pub in_port: Option<(&'static Port, f64)>,
    /// The track was asked for and the answer came.
    pub track_known: bool,
    pub error: Option<String>,
}

impl SelectedShip {
    /// Where it was at `unix`, from its track: position, course and speed. `None`
    /// before and after it.
    pub fn at(&self, unix: f64) -> Option<(f64, f64, f64, Option<f64>)> {
        let next = self.track.partition_point(|point| point.unix <= unix);
        let (a, b) = (self.track.get(next.checked_sub(1)?)?, self.track.get(next)?);
        let t = (unix - a.unix) / (b.unix - a.unix).max(1.0);
        let line = globecraft_core::math::great_circle((a.lat, a.lon), (b.lat, b.lon), 100);
        let point = line.get((t * 100.0) as usize)?;
        let (lat, lon) = globecraft_core::math::v3_to_ll(*point);
        let course = bearing((a.lat, a.lon), (b.lat, b.lon));
        Some((lat, lon, course, a.speed_knots))
    }

    /// The way still ahead of a ship at `at`: from there past the corners it has not
    /// reached.
    pub fn ahead_from(&self, at: (f64, f64)) -> Vec<(f64, f64)> {
        let Some((_, corners)) = self.ahead.split_first() else {
            return Vec::new();
        };
        std::iter::once(at).chain(corners.iter().copied()).collect()
    }
}

/// Where `ship` is at `unix`: its report sailed on along its course at its speed.
pub fn sailed_on(ship: &Vessel, unix: f64) -> (f64, f64) {
    let age = (unix - ship.observed_unix).clamp(0.0, MAX_SAIL_ON_SECS);
    let km = ship.speed_knots.unwrap_or_default() * KM_PER_NAUTICAL_MILE * age / 3600.0;
    if km <= 0.0 {
        return (ship.lat, ship.lon);
    }
    globecraft_core::math::destination(ship.lat, ship.lon, ship.course, km)
}

/// `line` with points between its own, so that long pieces follow the globe.
pub fn along_globe(line: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut points: Vec<(f64, f64)> = line.first().copied().into_iter().collect();
    for pair in line.windows(2) {
        let steps = (haversine_km(pair[0], pair[1]) / STEP_KM).ceil() as usize;
        if steps > 1 {
            let between = globecraft_core::math::great_circle(pair[0], pair[1], steps);
            points.extend(
                between
                    .into_iter()
                    .skip(1)
                    .take(steps - 1)
                    .map(globecraft_core::math::v3_to_ll),
            );
        }
        points.push(pair[1]);
    }
    points
}

/// How fast `knots` is for the track's colours, 0 to 1 at `TOP_KNOTS`; none lying still
/// or unknown.
pub fn speed_share(knots: Option<f64>) -> Option<f64> {
    knots
        .filter(|knots| *knots >= GREY_KNOTS)
        .map(|knots| (knots / TOP_KNOTS).min(1.0))
}

fn bearing(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (la, lb) = (a.0.to_radians(), b.0.to_radians());
    let across = (b.1 - a.1).to_radians();
    let y = across.sin() * lb.cos();
    let x = la.cos() * lb.sin() - la.sin() * lb.cos() * across.cos();
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

/// The positions of an Open Waters track (GeoJSON), oldest first.
fn parse_track(json: &serde_json::Value) -> Vec<ShipPoint> {
    let geometry = &json["geometry"];
    let coordinates = match geometry["type"].as_str() {
        Some("Point") => std::slice::from_ref(&geometry["coordinates"]),
        _ => geometry["coordinates"]
            .as_array()
            .map_or(&[][..], Vec::as_slice),
    };
    let p = &json["properties"];
    let breaks: Vec<usize> = p["breaks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|index| index.as_u64().map(|index| index as usize))
        .collect();
    let mut track: Vec<ShipPoint> = Vec::with_capacity(coordinates.len());
    let mut after_gap = false;
    for (index, place) in coordinates.iter().enumerate() {
        after_gap |= breaks.contains(&index);
        let time = p["times"][index]
            .as_str()
            .and_then(|time| chrono::DateTime::parse_from_rfc3339(time).ok());
        let (Some(lon), Some(lat), Some(time)) = (place[0].as_f64(), place[1].as_f64(), time)
        else {
            continue;
        };
        let unix = time.timestamp_millis() as f64 / 1000.0;
        if !((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon))
            || track.last().is_some_and(|last| last.unix >= unix)
        {
            continue;
        }
        track.push(ShipPoint {
            unix,
            lat,
            lon,
            speed_knots: p["sog"][index]
                .as_f64()
                .filter(|speed| (0.0..=102.2).contains(speed)),
            after_gap: after_gap && !track.is_empty(),
        });
        after_gap = false;
    }
    track
}

/// A stay in port: the first and last position of it, and the port.
struct Stay {
    first: usize,
    last: usize,
    port: &'static Port,
}

fn stays(track: &[ShipPoint]) -> Vec<Stay> {
    let mut stays: Vec<Stay> = Vec::new();
    let mut first = 0;
    while first < track.len() {
        let here = (track[first].lat, track[first].lon);
        let last = track[first..]
            .iter()
            .take_while(|point| haversine_km(here, (point.lat, point.lon)) <= STAY_KM)
            .count()
            + first
            - 1;
        if track[last].unix - track[first].unix < STAY_SECS {
            first += 1;
            continue;
        }
        if let Some(port) = ports::at(here) {
            stays.push(Stay { first, last, port });
        }
        first = last + 1;
    }
    stays
}

/// A voyage: from the last port left (or the one before, for a ship lying in port).
#[derive(Default)]
struct Voyage {
    track: Vec<ShipPoint>,
    gaps: Vec<Vec<(f64, f64)>>,
    origin: Option<&'static Port>,
    in_port: Option<(&'static Port, f64)>,
}

fn voyage(track: Vec<ShipPoint>, size: ShipSize) -> Voyage {
    let mut found = stays(&track);
    let still = |point: &ShipPoint| point.speed_knots.is_none_or(|knots| knots < STILL_KNOTS);
    let mut in_port = None;
    let ends_in_port = found
        .last()
        .is_some_and(|stay| stay.last + 1 == track.len() && still(&track[stay.last]));
    if ends_in_port && let Some(stay) = found.pop() {
        in_port = Some((stay.port, track[stay.first].unix));
        // Another berth of the same port is not where it came from.
        let here = stay.port.at();
        found.retain(|other| haversine_km(here, other.port.at()) > SAME_PORT_KM);
    }
    let left = found.last();
    let origin = left.map(|stay| stay.port);
    let mut track = track[left.map_or(0, |stay| stay.last)..].to_vec();
    if let Some(first) = track.first_mut() {
        first.after_gap = false;
    }
    let gaps = track
        .windows(2)
        .filter(|pair| pair[1].after_gap)
        .map(|pair| ((pair[0].lat, pair[0].lon), (pair[1].lat, pair[1].lon)))
        .map(|(a, b)| {
            (haversine_km(a, b) > FILL_KM)
                .then(|| sea_route::route(a, b, size))
                .flatten()
                .unwrap_or_else(|| vec![a, b])
        })
        .collect();
    Voyage {
        track,
        gaps,
        origin,
        in_port,
    }
}

async fn track(mmsi: String, size: ShipSize) -> Result<Voyage, crate::Error> {
    let from = |unix: f64| {
        chrono::DateTime::from_timestamp(unix as i64, 0)
            .map(|time| time.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
            .unwrap_or_default()
    };
    let ask = async |since: f64| -> Result<(serde_json::Value, bool), crate::Error> {
        let url = format!(
            "{}/{mmsi}/track?from={}",
            openwaters::VESSELS_URL,
            from(since)
        );
        let body = crate::http::body(openwaters::request(&url)?, MAX_TRACK_BYTES).await?;
        let json = crate::http::parse_json(body).await?;
        let coarse = json["properties"]["truncated"].as_bool().unwrap_or(false);
        Ok((json, coarse))
    };
    let work = |json: serde_json::Value| {
        crate::cpu::run(crate::cpu::Service::Features, move || {
            Ok(voyage(parse_track(&json), size))
        })
    };
    let (json, coarse) = ask(now_unix() - TRACK_SECS).await?;
    let found = work(json).await?;
    // A month in a thousand positions is coarse: the voyage alone is told finer.
    match (coarse && found.origin.is_some(), found.track.first()) {
        (true, Some(first)) => {
            let (json, _) = ask(first.unix - STAY_SECS - 600.0).await?;
            let finer = work(json).await?;
            // Seen from closer the stay it began with may be too short to know.
            Ok(Voyage {
                origin: found.origin,
                in_port: found.in_port,
                track: finer
                    .track
                    .into_iter()
                    .filter(|point| point.unix >= first.unix)
                    .collect(),
                gaps: finer.gaps,
            })
        }
        _ => Ok(found),
    }
}

/// The ship's own record: its newest report and its details.
fn parse_ship(json: &serde_json::Value) -> Option<(Vessel, ShipDetails)> {
    let coords = json.pointer("/geometry/coordinates")?.as_array()?;
    let (lon, lat) = (number(coords.first())?, number(coords.get(1))?);
    let p = &json["properties"];
    let seen = chrono::DateTime::parse_from_rfc3339(p["seen"].as_str()?).ok()?;
    if !((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)) {
        return None;
    }
    let mmsi = number(p.get("mmsi")).or_else(|| number(json.get("id")))?;
    let whole = |value: Option<&serde_json::Value>| {
        number(value)
            .filter(|value| (1.0..4e9).contains(value))
            .map(|value| value as u32)
    };
    let registered = p.get("particulars");
    let of = |key: &str| registered.and_then(|registered| registered.get(key));
    let ship = Vessel {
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
        length_m: measurement(p.get("length")).or_else(|| measurement(of("length"))),
        beam_m: measurement(p.get("beam")),
        observed_unix: seen.timestamp_millis() as f64 / 1000.0,
    };
    let details = ShipDetails {
        imo: whole(p.get("imo")),
        callsign: text(p.get("callsign")),
        flag: text(p.get("flag")),
        status: number(p.get("nav_status"))
            .filter(|status| (0.0..=15.0).contains(status))
            .map(|status| status as u8),
        year_built: whole(of("year_built")),
        builder: text(of("builder")),
        gross_tonnage: whole(of("gross_tonnage")),
    };
    Some((ship, details))
}

async fn ship(mmsi: String) -> Result<Option<(Vessel, ShipDetails)>, crate::Error> {
    let answer = openwaters::request(&format!("{}/{mmsi}", openwaters::VESSELS_URL))?;
    let body = crate::http::body(answer, MAX_DETAIL_BYTES).await?;
    Ok(parse_ship(&crate::http::parse_json(body).await?))
}

fn size(ship: Option<&Vessel>) -> ShipSize {
    ShipSize {
        length_m: ship.and_then(|ship| ship.length_m),
        beam_m: ship.and_then(|ship| ship.beam_m),
        draught_m: ship.and_then(|ship| ship.draught_m),
    }
}

enum Update {
    Track(Result<Voyage, crate::Error>),
    Ship(Result<Option<Box<(Vessel, ShipDetails)>>, crate::Error>),
    Ahead(Option<Vec<(f64, f64)>>),
}

/// The selected ship and its downloads.
#[derive(Default)]
pub struct ShipSelection {
    ship: Option<SelectedShip>,
    channel: Option<(mpsc::Sender<Update>, mpsc::Receiver<Update>)>,
    track_due: Option<Instant>,
    ship_due: Option<Instant>,
    /// Where the way ahead was worked out from, and to which port.
    ahead_from: Option<((f64, f64), &'static str)>,
    /// What the destination was read from.
    destination_of: Option<(String, Option<&'static str>)>,
    busy: usize,
    /// Set by hand: nothing is downloaded.
    fixed: bool,
}

impl ShipSelection {
    /// Selects the ship with this MMSI; `known` is its report in the ships' list.
    pub fn select(&mut self, mmsi: &str, known: Option<Vessel>) {
        *self = Self {
            ship: Some(SelectedShip {
                mmsi: mmsi.to_owned(),
                ship: known,
                ..SelectedShip::default()
            }),
            channel: Some(mpsc::channel()),
            ..Self::default()
        };
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Selects a ship known in full, as finished downloads do (tests and screenshots);
    /// nothing more is downloaded for it.
    pub fn set(&mut self, ship: SelectedShip) {
        *self = Self {
            ship: Some(ship),
            fixed: true,
            ..Self::default()
        };
    }

    pub fn selected(&self) -> Option<&SelectedShip> {
        self.ship.as_ref()
    }

    /// Whether its first downloads are still running.
    pub fn loading(&self) -> bool {
        self.busy > 0
    }

    /// Takes finished downloads and starts the ones due. `listed`: the ship as the
    /// ships' list has it; `ask`: whether the network may be asked about it (not for a
    /// ship of the user's own feed).
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        listed: Option<&Vessel>,
        ask: bool,
        repaint: impl Fn() + Send + Sync + Clone + 'static,
    ) {
        if self.fixed {
            return;
        }
        self.receive();
        let (Some(selected), Some((send, _))) = (&mut self.ship, &self.channel) else {
            return;
        };
        if let Some(listed) = listed
            && selected.ship.as_ref().is_none_or(|known| {
                listed.observed_unix
                    > known.observed_unix + if ask { CLEARLY_NEWER_SECS } else { 0.0 }
            })
        {
            selected.keep(listed.clone(), None);
        }
        let now = Instant::now();
        let due = |at: &mut Option<Instant>, every: Duration| {
            let due = at.is_none_or(|at| now >= at);
            if due {
                *at = Some(now + every);
            }
            due
        };
        let ask = ask && crate::live::ENABLED && selected.mmsi.bytes().all(|b| b.is_ascii_digit());
        let mmsi = selected.mmsi.clone();
        if ask && due(&mut self.ship_due, POSITION_EVERY) {
            self.busy += 1;
            let (send, repaint, mmsi) = (send.clone(), repaint.clone(), mmsi.clone());
            runtime.spawn(async move {
                let _ = send.send(Update::Ship(
                    ship(mmsi).await.map(|ship| ship.map(Box::new)),
                ));
                repaint();
            });
        }
        if ask && due(&mut self.track_due, TRACK_EVERY) {
            self.busy += 1;
            let size = size(selected.ship.as_ref());
            let (send, repaint) = (send.clone(), repaint.clone());
            runtime.spawn(async move {
                let _ = send.send(Update::Track(track(mmsi, size).await));
                repaint();
            });
        }
        selected.find_destination(&mut self.destination_of);
        let to = selected.destination.zip(selected.ship.as_ref());
        let to = to.filter(|_| {
            selected.in_port.is_none_or(|(port, _)| {
                selected
                    .destination
                    .is_none_or(|to| haversine_km(port.at(), to.at()) > SAME_PORT_KM)
            })
        });
        match to {
            None => {
                selected.ahead = Arc::from([]);
                self.ahead_from = None;
            }
            Some((port, ship)) => {
                let at = (ship.lat, ship.lon);
                let near = |(from, to): ((f64, f64), &str)| {
                    to == port.code && haversine_km(from, at) < AHEAD_KM
                };
                if !self.ahead_from.is_some_and(near) {
                    self.ahead_from = Some((at, port.code.as_str()));
                    let (send, to, size) = (send.clone(), port.at(), size(Some(ship)));
                    runtime.spawn(async move {
                        let way = crate::cpu::run(crate::cpu::Service::Features, move || {
                            Ok(sea_route::route(at, to, size))
                        });
                        let _ = send.send(Update::Ahead(way.await.unwrap_or_default()));
                        repaint();
                    });
                }
            }
        }
    }

    fn receive(&mut self) {
        let (Some(selected), Some((_, receive))) = (&mut self.ship, &self.channel) else {
            return;
        };
        let retry = Some(Instant::now() + RETRY);
        while let Ok(update) = receive.try_recv() {
            if !matches!(update, Update::Ahead(_)) {
                self.busy = self.busy.saturating_sub(1);
            }
            match update {
                Update::Track(Ok(voyage)) => {
                    // The reports that came since the track was put together stay.
                    let end = voyage.track.last().map_or(0.0, |point| point.unix);
                    let mut track = voyage.track;
                    let newer = selected.track.iter().filter(|point| point.unix > end);
                    track.extend(newer.copied());
                    selected.track = track.into();
                    selected.gaps = voyage.gaps.into();
                    selected.origin = voyage.origin;
                    selected.in_port = voyage.in_port;
                    (selected.track_known, selected.error) = (true, None);
                }
                Update::Track(Err(error)) => {
                    selected.error = Some(error.to_string());
                    self.track_due = retry;
                }
                Update::Ship(Ok(ship)) => {
                    if let Some(ship) = ship {
                        let (ship, details) = *ship;
                        selected.keep(ship, Some(details));
                    }
                }
                Update::Ship(Err(_)) => self.ship_due = retry,
                Update::Ahead(way) => selected.ahead = way.unwrap_or_default().into(),
            }
        }
    }
}

impl SelectedShip {
    /// Takes a newer report, at the end of the track too.
    fn keep(&mut self, mut ship: Vessel, details: Option<ShipDetails>) {
        if let Some(known) = self.ship.take() {
            // The list's reports leave out what the ship's own record tells.
            ship.destination = ship.destination.or(known.destination);
            ship.eta = ship.eta.or(known.eta);
            ship.draught_m = ship.draught_m.or(known.draught_m);
            ship.length_m = ship.length_m.or(known.length_m);
            ship.beam_m = ship.beam_m.or(known.beam_m);
            ship.ship_type = ship.ship_type.or(known.ship_type);
            if ship.name.is_empty() {
                ship.name = known.name;
            }
        }
        let newer = self
            .track
            .last()
            .is_none_or(|last| last.unix + SAME_REPORT_SECS < ship.observed_unix);
        if newer {
            let mut track = self.track.to_vec();
            track.push(ShipPoint {
                unix: ship.observed_unix,
                lat: ship.lat,
                lon: ship.lon,
                speed_knots: ship.speed_knots,
                after_gap: false,
            });
            self.track = track.into();
        }
        if ship.speed_knots.is_some_and(|knots| knots > 3.0) {
            self.in_port = None;
        }
        self.ship = Some(ship);
        if let Some(details) = details {
            self.details = details;
        }
    }

    /// Reads the reported destination when it, or the port left, has changed.
    fn find_destination(&mut self, read: &mut Option<(String, Option<&'static str>)>) {
        let Some(ship) = &self.ship else { return };
        let reported = ship.destination.clone().unwrap_or_default();
        let from = (reported, self.origin.map(|port| port.code.as_str()));
        if read.as_ref() != Some(&from) {
            self.destination = ports::destination(&from.0, (ship.lat, ship.lon), self.origin);
            *read = Some(from);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A track of (hours, latitude, longitude, knots).
    fn made(points: &[(f64, f64, f64, f64)]) -> Vec<ShipPoint> {
        points
            .iter()
            .map(|&(hours, lat, lon, knots)| ShipPoint {
                unix: hours * 3600.0,
                lat,
                lon,
                speed_knots: Some(knots),
                after_gap: false,
            })
            .collect()
    }

    #[test]
    fn a_voyage_begins_where_the_ship_left_port() {
        let track = made(&[
            (0.0, 51.88, 4.28, 0.0),
            (30.0, 51.88, 4.28, 0.0),
            (34.0, 52.4, 3.6, 12.0),
            // Waiting at anchor, far from any port.
            (38.0, 54.05, 7.45, 0.1),
            (60.0, 54.05, 7.45, 0.1),
            (64.0, 53.9, 8.6, 11.0),
        ]);
        let found = voyage(track.clone(), ShipSize::default());
        assert_eq!(found.origin.unwrap().code, "NLRTM");
        assert_eq!(found.track.first().unwrap().unix, 30.0 * 3600.0);
        assert!(found.in_port.is_none());
        // Come to Hamburg it lies there, and still shows the way it came.
        let mut arrived = track;
        arrived.extend(made(&[(70.0, 53.53, 9.92, 0.0), (80.0, 53.53, 9.92, 0.0)]));
        let found = voyage(arrived, ShipSize::default());
        assert_eq!(found.origin.unwrap().code, "NLRTM");
        let (port, since) = found.in_port.unwrap();
        assert_eq!((port.code.as_str(), since), ("DEHAM", 70.0 * 3600.0));
    }

    #[test]
    fn a_track_keeps_its_gaps() {
        let json = serde_json::json!({
            "geometry": {"type": "LineString", "coordinates": [[4.0, 52.0], [3.5, 52.2], [-3.0, 49.0]]},
            "properties": {
                "times": ["2026-12-23T10:00:00Z", "2026-12-23T11:00:00Z", "2026-12-24T11:00:00Z"],
                "sog": [12.0, null, 14.5], "breaks": [2]
            }
        });
        let track = parse_track(&json);
        assert_eq!(track.len(), 3);
        assert_eq!(
            track.iter().map(|p| p.after_gap).collect::<Vec<_>>(),
            [false, false, true]
        );
        assert_eq!(track[1].speed_knots, None);
        let found = voyage(track, ShipSize::default());
        assert_eq!(found.gaps.len(), 1);
        // Through the Strait of Dover, not over England.
        assert!(found.gaps[0].len() > 2, "{:?}", found.gaps[0]);
        assert!(parse_track(&serde_json::json!({"geometry": null})).is_empty());
    }

    #[test]
    fn a_ships_own_record_is_read() {
        let mut json = serde_json::json!({
            "geometry": {"coordinates": [1.34, 50.95], "type": "Point"}, "id": 219_542_000,
            "properties": {
                "beam": 45, "callsign": "OZJF2", "cog": 223.7, "destination": "BEANT>MAPTM",
                "draught": 12.7, "eta": "12-27 12:30", "flag": "DK", "imo": 9_526_978,
                "length": 300, "mmsi": 219_542_000, "name": "MAERSK LABERINTO", "nav_status": 0,
                "seen": "2026-12-23T12:16:09Z", "sog": 9.1, "type": 70,
                "particulars": {"builder": "Hanwha Ocean", "year_built": 2012, "gross_tonnage": 89_505}
            }
        });
        let (ship, details) = parse_ship(&json).unwrap();
        assert_eq!(ship.destination.as_deref(), Some("BEANT>MAPTM"));
        assert_eq!((ship.length_m, ship.beam_m), (Some(300.0), Some(45.0)));
        assert_eq!(
            (details.imo, details.year_built),
            (Some(9_526_978), Some(2012))
        );
        assert_eq!(details.status, Some(0));

        let mut selection = ShipSelection::default();
        selection.select("219542000", None);
        let selected = selection.ship.as_mut().unwrap();
        selected.keep(ship.clone(), Some(details));
        selected.keep(ship, None);
        assert_eq!(selected.track.len(), 1, "a report is kept once");
        selected.find_destination(&mut selection.destination_of);
        assert_eq!(selected.destination.unwrap().code, "MAPTM");
        json["properties"]["destination"] = "__".into();
        assert_eq!(parse_ship(&json).unwrap().0.destination, None);
    }

    #[test]
    fn a_ship_was_between_two_reports() {
        let ship = SelectedShip {
            track: made(&[(0.0, 0.0, 0.0, 10.0), (2.0, 0.0, 1.0, 10.0)]).into(),
            ..SelectedShip::default()
        };
        let (lat, lon, course, _) = ship.at(3600.0).unwrap();
        assert!(lat.abs() < 1e-6 && (lon - 0.5).abs() < 0.01 && (course - 90.0).abs() < 0.01);
        assert!(ship.at(-1.0).is_none() && ship.at(3.0 * 3600.0).is_none());
    }

    #[tokio::test]
    #[ignore = "asks the network"]
    async fn a_live_voyage() {
        for mmsi in [
            "219542000",
            "566483000",
            "636021123",
            "220129000",
            "563234600",
        ] {
            let started = std::time::Instant::now();
            let found = track(mmsi.into(), ShipSize::default()).await.unwrap();
            let (ship, _) = ship(mmsi.into()).await.unwrap().unwrap();
            let to = ship.destination.as_deref().unwrap_or_default();
            let port = ports::destination(to, (ship.lat, ship.lon), found.origin);
            let ahead = port
                .and_then(|p| sea_route::route((ship.lat, ship.lon), p.at(), size(Some(&ship))));
            println!(
                "{}: {:?} -> {to:?} = {:?}; in port {:?}; {} positions, gaps {:?}, {:?} km to go; {:?}",
                ship.name,
                found.origin.map(|p| &p.code),
                port.map(|p| &p.code),
                found.in_port.map(|p| &p.0.code),
                found.track.len(),
                found.gaps.iter().map(Vec::len).collect::<Vec<_>>(),
                ahead.map(|line| sea_route::length_km(&line).round()),
                started.elapsed()
            );
        }
    }
}
