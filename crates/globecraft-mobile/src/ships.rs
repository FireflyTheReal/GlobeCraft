//! The ship picked on the globe, shown as the desktop shows it: its voyage since it left
//! port coloured by speed, the way by sea ahead of it and over stretches nobody heard it
//! on, both ports, the ship itself in amber, and a card that is kept up to date.
use crate::flights::{At, NOW_SECS, push_band};
use crate::layers::{Extras, Info, Mark, Path};
use crate::scene::Picked;
use globecraft_core::{
    language::Lang,
    math::track_rgb,
    units::{DistanceUnits, KMH_PER_KNOT},
};
use globecraft_data::{
    runtime::ServiceRuntime,
    vessels::{
        card,
        class::VesselClass,
        sea_route::length_km,
        voyage::{SelectedShip, ShipPoint, along_globe, sailed_on, speed_share},
    },
};

const TRACK_POINTS: f32 = 3.0;
const AHEAD_POINTS: f32 = 2.0;
const AHEAD: [u8; 3] = [235, 235, 235];
/// The way over a stretch nobody heard the ship on.
const GAP: [u8; 3] = [170, 176, 186];
const PORT: [u8; 3] = [255, 205, 110];
const PORT_POINTS: f32 = 4.0;
/// The track's colour steps every this many knots.
const SPEED_BAND_KNOTS: f64 = 1.0;
/// Slower than this a ship's arrival is not worked out.
const SAILING_KNOTS: f64 = 1.0;

/// A ship's page on the web.
pub(crate) fn page(mmsi: &str) -> String {
    format!("https://www.marinetraffic.com/en/ais/details/ships/mmsi:{mmsi}")
}

/// Where `ship` is at the time shown: now (`now`), or then while its track has it.
fn place(ship: &SelectedShip, unix: f64, now: f64) -> Option<(f64, f64)> {
    if (unix - now).abs() > NOW_SECS {
        return ship.at(unix).map(|(lat, lon, ..)| (lat, lon));
    }
    ship.ship.as_ref().map(|ship| sailed_on(ship, now))
}

/// The voyage's lines at the time shown; the way ahead only at the present.
fn paths(ship: &SelectedShip, unix: f64, now: f64) -> Vec<Path> {
    let replay = (unix - now).abs() > NOW_SECS;
    let shown = if replay {
        ship.track.partition_point(|point| point.unix <= unix)
    } else {
        ship.track.len()
    };
    let track = &ship.track[..shown];
    let at = place(ship, unix, now);
    let dashed = |line: &[(f64, f64)], colour| Path {
        points: along_globe(line),
        colour,
        width: AHEAD_POINTS,
        dashed: true,
    };
    let heard_after = track.iter().filter(|point| point.after_gap).count();
    let mut paths: Vec<Path> = ship.gaps[..heard_after.min(ship.gaps.len())]
        .iter()
        .map(|gap| dashed(gap, GAP))
        .collect();
    // To where it is now, unless nobody heard it on the way there.
    let unheard = ship.track.get(shown).is_some_and(|next| next.after_gap);
    let end = at.filter(|_| !unheard).map(|(lat, lon)| ShipPoint {
        unix,
        lat,
        lon,
        speed_knots: None,
        after_gap: false,
    });
    let points: Vec<ShipPoint> = track.iter().copied().chain(end).collect();
    let mut runs: Vec<Path> = Vec::new();
    for pair in points.windows(2) {
        let (a, b) = ((pair[0].lat, pair[0].lon), (pair[1].lat, pair[1].lon));
        if pair[1].after_gap {
            continue;
        }
        let knots = pair[0].speed_knots;
        let band = knots.map(|knots| (knots / SPEED_BAND_KNOTS).round() * SPEED_BAND_KNOTS);
        let colour = track_rgb(speed_share(band));
        match runs.last_mut() {
            Some(run) if run.colour == colour && run.points.last() == Some(&a) => {
                run.points.push(b);
            }
            _ => runs.push(Path {
                points: vec![a, b],
                colour,
                width: TRACK_POINTS,
                dashed: false,
            }),
        }
    }
    for run in &mut runs {
        run.points = along_globe(&run.points);
    }
    paths.append(&mut runs);
    if let (false, Some(at)) = (replay, at) {
        let ahead = ship.ahead_from(at);
        if ahead.len() > 1 {
            paths.push(dashed(&ahead, AHEAD));
        }
    }
    paths
}

/// See [`Extras::ship_bands`].
fn bands(ship: &SelectedShip, now: f64) -> Vec<crate::flights::Band> {
    let mut bands = Vec::new();
    for [a, b] in ship.track.array_windows::<2>() {
        let band = a
            .speed_knots
            .map(|knots| (knots / SPEED_BAND_KNOTS).round() * SPEED_BAND_KNOTS);
        let colour = (!b.after_gap).then(|| track_rgb(speed_share(band)));
        push_band(&mut bands, (a.unix, b.unix, colour));
    }
    let knots = ship.ship.as_ref().and_then(|ship| ship.speed_knots);
    if let (Some(at), Some(knots)) = (
        place(ship, now, now),
        knots.filter(|knots| *knots > SAILING_KNOTS),
    ) {
        let km = length_km(&ship.ahead_from(at));
        if km > 0.0 {
            bands.push((now, now + km / (knots * KMH_PER_KNOT) * 3_600.0, None));
        }
    }
    bands
}

/// The ship's ports.
fn marks(ship: &SelectedShip, lang: Lang) -> Vec<Mark> {
    let here = ship.in_port.map(|(port, _)| port);
    let mut ports: Vec<_> = [ship.origin, ship.destination, here]
        .into_iter()
        .flatten()
        .collect();
    ports.sort_by_key(|port| &port.code);
    ports.dedup_by_key(|port| &port.code);
    let mark = |(lat, lon), colour, size, name: &str| Mark {
        lat,
        lon,
        colour,
        size,
        label: Some(name.to_owned()),
        info: Info {
            title: name.to_owned(),
            ..Info::default()
        },
    };
    ports
        .into_iter()
        .map(|port| mark(port.at(), PORT, PORT_POINTS, port.name(lang)))
        .collect()
}

impl Extras {
    /// Selects the ship with this MMSI, or none (an empty one); whether one is selected.
    pub(crate) fn select_ship(&mut self, mmsi: &str) -> bool {
        if mmsi.is_empty() || !self.is_on("ships") {
            self.ship.clear();
            return false;
        }
        if self.ship.selected().is_none_or(|ship| ship.mmsi != mmsi) {
            let ships = self.vessels.snapshot();
            let listed = ships.iter().find(|ship| ship.mmsi == mmsi).cloned();
            self.ship.select(mmsi, listed);
        }
        true
    }

    /// Downloads for the selected ship; a small one, so on any network.
    pub(crate) fn update_ship(&mut self, runtime: &ServiceRuntime) {
        let Some(mmsi) = self.ship.selected().map(|ship| ship.mmsi.clone()) else {
            return;
        };
        if !self.is_on("ships") {
            self.ship.clear();
            return;
        }
        let listed = self.vessels.snapshot().iter().find(|s| s.mmsi == mmsi);
        self.ship
            .update(runtime, listed, !self.vessels.own_feed(), || {});
    }

    pub(crate) fn ship_paths(&self, unix: f64, now: f64) -> Vec<Path> {
        self.ship
            .selected()
            .map_or(Vec::new(), |ship| paths(ship, unix, now))
    }

    pub(crate) fn ship_marks(&self, lang: Lang) -> Vec<Mark> {
        self.ship
            .selected()
            .map_or(Vec::new(), |ship| marks(ship, lang))
    }

    /// The selected ship where it is at the time shown.
    pub(crate) fn picked_ship(&self, unix: f64, now: f64) -> Option<Picked<VesselClass>> {
        let ship = self.ship.selected()?;
        let (lat, lon) = place(ship, unix, now)?;
        let known = ship.ship.as_ref();
        let replay = (unix - now).abs() > NOW_SECS;
        let course = replay
            .then(|| ship.at(unix).map(|(_, _, course, _)| course))
            .flatten()
            .or_else(|| known.map(|ship| ship.course));
        Some(Picked {
            id: ship.mmsi.clone(),
            name: known.map_or(String::new(), |ship| ship.name.clone()),
            at: At {
                lat,
                lon,
                height_km: 0.0,
                heading_deg: course.unwrap_or(0.0),
            },
            class: VesselClass::from_code(known.and_then(|ship| ship.ship_type)),
            length_m: known.and_then(|ship| ship.length_m),
        })
    }

    /// The selected ship's voyage for the time ruler: its colours by speed, none where
    /// nobody heard it and for the way still ahead.
    pub(crate) fn ship_bands(&self, now: f64) -> Vec<crate::flights::Band> {
        self.ship
            .selected()
            .map_or(Vec::new(), |ship| bands(ship, now))
    }

    /// Where the selected ship is, if it is the one with this MMSI.
    pub(crate) fn ship_position(&self, mmsi: &str, unix: f64, now: f64) -> Option<(f64, f64)> {
        let ship = self.ship.selected().filter(|ship| ship.mmsi == mmsi)?;
        place(ship, unix, now)
    }

    /// The selected ship's card: `{"mmsi","title","lines","follow"}`, its route first.
    pub(crate) fn ship_card(&self, now: f64, lang: Lang) -> Option<serde_json::Value> {
        let ship = self.ship.selected()?;
        let at = ship.ship.as_ref().map(|ship| sailed_on(ship, now));
        let loading = self.ship.loading();
        let card = card::lines(ship, at, now, lang, DistanceUnits::Metric, loading);
        let lines: Vec<String> = std::iter::once(card.route).chain(card.details).collect();
        Some(serde_json::json!({
            "mmsi": ship.mmsi, "title": card.title, "lines": lines,
            "follow": at.map(|_| format!("ship:{}", ship.mmsi)),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_data::vessels::{Vessel, ports};

    fn ship() -> SelectedShip {
        let point = |unix: f64, lon: f64, knots: f64, after_gap: bool| ShipPoint {
            unix,
            lat: 50.0,
            lon,
            speed_knots: Some(knots),
            after_gap,
        };
        SelectedShip {
            mmsi: "219542000".into(),
            ship: Some(Vessel {
                mmsi: "219542000".into(),
                name: "MAERSK LABERINTO".into(),
                lat: 50.0,
                lon: -4.0,
                course: 270.0,
                speed_knots: Some(12.0),
                ship_type: Some(70),
                destination: None,
                eta: None,
                draught_m: None,
                length_m: None,
                beam_m: None,
                observed_unix: 40_000.0,
            }),
            track: vec![
                point(0.0, 0.0, 12.0, false),
                point(10_000.0, -1.0, 12.0, false),
                point(20_000.0, -2.0, 5.0, false),
                point(30_000.0, -3.0, 12.0, true),
                point(40_000.0, -4.0, 12.0, false),
            ]
            .into(),
            gaps: vec![vec![(50.0, -2.0), (49.9, -2.5), (50.0, -3.0)]].into(),
            origin: ports::destination("BEANR", (51.0, 1.5), None),
            destination: ports::destination("MAPTM", (51.0, 1.5), None),
            ahead: vec![(50.0, -4.0), (48.9, -5.8), (35.9, -5.5)].into(),
            track_known: true,
            ..SelectedShip::default()
        }
    }

    #[test]
    fn a_voyage_is_coloured_by_speed_dashed_where_unheard_and_ahead() {
        let ship = ship();
        let now = 40_000.0;
        let lines = paths(&ship, now, now);
        let of = |colour: [u8; 3]| lines.iter().filter(|line| line.colour == colour).count();
        assert_eq!((of(GAP), of(AHEAD)), (1, 1));
        // At 12 knots before the stretch nobody heard it on, and after it.
        assert_eq!(lines.iter().filter(|line| !line.dashed).count(), 2);
        let names: Vec<_> = marks(&ship, Lang::En)
            .into_iter()
            .map(|mark| mark.info.title)
            .collect();
        assert_eq!(names, ["Antwerp", "Tanger-Med"]);
    }

    #[test]
    fn at_an_earlier_time_the_ship_is_where_it_was_then() {
        let ship = ship();
        let now = 40_000.0;
        let (lat, lon) = place(&ship, 5_000.0, now).unwrap();
        assert!(
            (lat - 50.0).abs() < 0.05 && (lon + 0.5).abs() < 0.05,
            "{lat} {lon}"
        );
        let lines = paths(&ship, 5_000.0, now);
        assert!(lines.iter().all(|line| !line.dashed));
        assert_eq!(lines.len(), 1);
        assert!(place(&ship, -10_000.0, now).is_none());
    }
}
