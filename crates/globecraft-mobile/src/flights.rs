//! The aircraft picked on the globe, shown as the desktop shows it: its track since
//! take-off coloured by height, the way still ahead, both airports, and a card that is
//! kept up to date. Its lines are drawn at the heights it flew.
use crate::Globe;
use crate::layers::{Info, Mark};
use globecraft_core::{
    language::Lang,
    math::{great_circle, haversine_km, track_rgb, v3_to_ll},
    units::{DistanceUnits, KMH_PER_KNOT, MS_PER_FOOT_PER_MINUTE},
};
use globecraft_data::aircraft::{
    Aircraft,
    route::{FlightSelection, RouteAirport, SelectedFlight, TrackPoint},
};

pub(crate) const KM_PER_FOOT: f64 = 0.000_304_8;
/// The height at which the track's colours end, feet (the desktop's).
const TOP_FEET: f64 = 40_000.0;
/// The track's colour steps every this many feet.
const HEIGHT_BAND_FEET: f64 = 1_000.0;
/// Climbs and descents slower than this read as level flight, feet a minute.
const LEVEL_RATE_FPM: f64 = 50.0;
const TRACK_POINTS: f32 = 3.0;
const AHEAD_POINTS: f32 = 2.0;
const AHEAD: [u8; 3] = [235, 235, 235];
const AHEAD_STEP_KM: f64 = 40.0;
const AIRPORT: [u8; 3] = [255, 205, 110];
const AIRPORT_POINTS: f32 = 4.0;
/// The time shown is the present within this many seconds.
pub(crate) const NOW_SECS: f64 = 60.0;

/// A line in the air: (latitude, longitude, km over the sea).
pub(crate) struct AirPath {
    pub(crate) points: Vec<(f64, f64, f64)>,
    pub(crate) colour: [u8; 3],
    pub(crate) width: f32,
    pub(crate) dashed: bool,
}

/// Where the picked aircraft is at a time: position, height (km) and heading.
pub(crate) struct At {
    pub(crate) lat: f64,
    pub(crate) lon: f64,
    pub(crate) height_km: f64,
    pub(crate) heading_deg: f64,
}

fn height_km(feet: Option<f64>) -> f64 {
    feet.unwrap_or(0.0).max(0.0) * KM_PER_FOOT
}

/// The colour of a height, in bands; grey on the ground.
fn colour(feet: Option<f64>) -> [u8; 3] {
    track_rgb(feet.map(|feet| (feet / HEIGHT_BAND_FEET).round() * HEIGHT_BAND_FEET / TOP_FEET))
}

/// Where `flight` was at `unix`, from its track.
pub(crate) fn at(flight: &SelectedFlight, unix: f64) -> Option<At> {
    let next = flight.track.partition_point(|point| point.unix <= unix);
    let a = flight.track.get(next.checked_sub(1)?)?;
    let b = flight.track.get(next)?;
    let share = ((unix - a.unix) / (b.unix - a.unix).max(1.0)).clamp(0.0, 1.0);
    let mix = |a: f64, b: f64| a + (b - a) * share;
    let east = (b.lon - a.lon + 540.0).rem_euclid(360.0) - 180.0;
    Some(At {
        lat: mix(a.lat, b.lat),
        lon: (a.lon + east * share + 540.0).rem_euclid(360.0) - 180.0,
        height_km: mix(height_km(a.altitude_feet), height_km(b.altitude_feet)),
        heading_deg: (east * a.lat.to_radians().cos())
            .atan2(b.lat - a.lat)
            .to_degrees()
            .rem_euclid(360.0),
    })
}

/// The flight's lines at `unix`; `here` is where the aircraft is then. The way ahead
/// shows at the present only.
pub(crate) fn paths(
    flight: &SelectedFlight,
    here: Option<&At>,
    unix: f64,
    now: f64,
) -> Vec<AirPath> {
    let flown = |point: &&TrackPoint| point.unix <= unix;
    let mut points: Vec<(TrackPoint, f64)> = flight
        .track
        .iter()
        .take_while(flown)
        .map(|point| (*point, height_km(point.altitude_feet)))
        .collect();
    if let (Some(at), Some((last, _))) = (here, points.last().copied()) {
        let end = TrackPoint {
            unix,
            lat: at.lat,
            lon: at.lon,
            altitude_feet: last.altitude_feet,
        };
        points.push((end, at.height_km));
    }
    let mut runs: Vec<AirPath> = Vec::new();
    for pair in points.windows(2) {
        let of = |(point, height): &(TrackPoint, f64)| (point.lat, point.lon, *height);
        let (a, b, colour) = (of(&pair[0]), of(&pair[1]), colour(pair[0].0.altitude_feet));
        match runs.last_mut() {
            Some(run) if run.colour == colour => run.points.push(b),
            _ => runs.push(AirPath {
                points: vec![a, b],
                colour,
                width: TRACK_POINTS,
                dashed: false,
            }),
        }
    }
    if let (Some(route), Some(at), true) = (&flight.route, here, (unix - now).abs() <= NOW_SECS) {
        let (from, to) = (
            (at.lat, at.lon),
            (route.destination.lat, route.destination.lon),
        );
        let steps = (haversine_km(from, to) / AHEAD_STEP_KM).ceil().max(1.0) as usize;
        let line = great_circle(from, to, steps);
        let count = line.len().max(2) - 1;
        runs.push(AirPath {
            points: line
                .into_iter()
                .enumerate()
                .map(|(n, point)| {
                    let (lat, lon) = v3_to_ll(point);
                    // Down to the airport over the way ahead.
                    (lat, lon, at.height_km * (1.0 - n as f64 / count as f64))
                })
                .collect(),
            colour: AHEAD,
            width: AHEAD_POINTS,
            dashed: true,
        });
    }
    runs
}

/// Both airports of its route.
pub(crate) fn marks(flight: &SelectedFlight) -> Vec<Mark> {
    let mark = |airport: &RouteAirport| Mark {
        lat: airport.lat,
        lon: airport.lon,
        colour: AIRPORT,
        size: AIRPORT_POINTS,
        label: Some(airport.code.clone()),
        info: Info {
            title: format!("{} ({})", airport.name, airport.code),
            board: Some(airport.code.clone()),
            ..Info::default()
        },
    };
    flight.route.as_ref().map_or(Vec::new(), |route| {
        vec![mark(&route.origin), mark(&route.destination)]
    })
}

/// The ruler's bands of a trip: from, to (Unix seconds) and the colour, none for a way
/// only estimated.
pub(crate) type Band = (f64, f64, Option<[u8; 3]>);

pub(crate) fn bands(flight: &SelectedFlight, now: f64) -> Vec<Band> {
    let mut bands: Vec<Band> = Vec::new();
    for pair in flight.track.array_windows::<2>() {
        let [a, b] = pair;
        push_band(&mut bands, (a.unix, b.unix, Some(colour(a.altitude_feet))));
    }
    if let (Some(route), Some(position)) = (&flight.route, &flight.position)
        && let Some(knots) = position.speed_knots.filter(|knots| *knots > 50.0)
    {
        let km = haversine_km(
            (position.latitude, position.longitude),
            (route.destination.lat, route.destination.lon),
        );
        bands.push((now, now + km / (knots * KMH_PER_KNOT) * 3_600.0, None));
    }
    bands
}

/// Adds `band`, lengthening the last one when it goes on in the same colour.
pub(crate) fn push_band(bands: &mut Vec<Band>, band: Band) {
    match bands.last_mut() {
        Some(last) if last.2 == band.2 && band.0 - last.1 < 1.0 => last.1 = band.1,
        _ => bands.push(band),
    }
}

fn duration(secs: f64) -> String {
    let minutes = (secs / 60.0).round().max(0.0) as u64;
    match minutes / 60 {
        0 => format!("{minutes} min"),
        hours => format!("{hours} h {:02} min", minutes % 60),
    }
}

/// The card: `{"hex","title","sub","lines","follow"}`.
pub(crate) fn card(selection: &FlightSelection, now: f64, lang: Lang) -> Option<serde_json::Value> {
    let flight = selection.selected()?;
    let units = DistanceUnits::Metric;
    let message =
        |id: &str, name: &'static str, value: String| lang.format(id, &[(name, value.into())]);
    let place = |airport: &RouteAirport| match airport.name.as_str() {
        "" => airport.code.clone(),
        name => format!("{name} ({})", airport.code),
    };
    let mut lines = vec![match &flight.route {
        Some(route) => lang.format(
            "flight-card-route",
            &[
                ("from", place(&route.origin).into()),
                ("to", place(&route.destination).into()),
            ],
        ),
        None if !flight.route_known => lang.text("flight-card-route-loading").to_owned(),
        None => lang.text("flight-card-route-unknown").to_owned(),
    }];
    if flight.route.as_ref().is_some_and(|route| !route.plausible) {
        lines.push(lang.text("flight-card-route-unsure").to_owned());
    }
    let position = flight.position.as_ref();
    let details = position.and_then(|position| position.details.as_deref());
    let join = |parts: Vec<Option<String>>| {
        let parts: Vec<String> = parts.into_iter().flatten().collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    };
    lines.extend(join(vec![
        flight
            .aircraft
            .description
            .clone()
            .or_else(|| details.and_then(|details| Some(details.type_code.as_ref()?.to_string()))),
        details.and_then(|details| Some(details.registration.as_ref()?.to_string())),
        flight.aircraft.operator.clone(),
        flight
            .aircraft
            .year
            .clone()
            .map(|year| message("flight-card-built", "year", year)),
    ]));
    let height = |feet: f64| units.length(feet * KM_PER_FOOT * 1_000.0, 0);
    let sub = position.and_then(|position: &Aircraft| {
        join(vec![
            position.altitude_feet.map(height),
            position
                .speed_knots
                .map(|knots| units.speed(knots * KMH_PER_KNOT)),
        ])
    });
    lines.extend(join(vec![
        position
            .and_then(|position| position.vertical_rate_fpm)
            .map(|rate| {
                if rate.abs() < LEVEL_RATE_FPM {
                    lang.text("flight-card-level").to_owned()
                } else {
                    units.vertical_rate(rate * MS_PER_FOOT_PER_MINUTE)
                }
            }),
        position.map(|position| {
            message(
                "flight-card-track",
                "degrees",
                format!("{:.0}", position.heading_deg),
            )
        }),
        details.and_then(|details| {
            Some(message(
                "flight-card-squawk",
                "code",
                details.squawk.as_ref()?.to_string(),
            ))
        }),
    ]));
    let to_go = flight.route.as_ref().zip(position).map(|(route, at)| {
        haversine_km(
            (at.latitude, at.longitude),
            (route.destination.lat, route.destination.lon),
        )
    });
    lines.extend(join(vec![
        flight
            .track
            .first()
            .map(|first| message("flight-card-flown", "time", duration(now - first.unix))),
        to_go.map(|km| message("flight-card-to-go", "distance", format!("{km:.0} km"))),
    ]));
    if flight.track.is_empty() {
        if let Some(error) = &flight.error {
            // Without the address it was asked at: that fills a phone's card.
            let error = error.split(" for url").next().unwrap_or(error);
            lines.push(message("flight-card-error", "error", error.to_owned()));
        } else if selection.loading() {
            lines.push(lang.text("flight-card-track-loading").to_owned());
        }
    }
    lines.push(lang.text("flight-card-source").to_owned());
    let title = match flight.callsign.as_str() {
        "" => flight.hex.to_uppercase(),
        callsign => callsign.to_owned(),
    };
    Some(serde_json::json!({
        "hex": flight.hex, "title": title, "sub": sub, "lines": lines,
        "follow": format!("plane:{}", flight.hex),
    }))
}

impl Globe {
    /// Picks the aircraft with this transponder address, or none (an empty one), and
    /// its card.
    pub fn select_plane(&mut self, hex: &str) -> Option<String> {
        if hex.is_empty() {
            self.picked_flight.clear();
            return None;
        }
        if self.picked_flight.selected().is_none_or(|f| f.hex != hex) {
            let list = self.planes.aircraft();
            let listed = list.iter().find(|plane| &*plane.hex == hex).cloned();
            let callsign = listed
                .as_ref()
                .map_or("", |plane| &plane.callsign)
                .to_owned();
            self.picked_flight.select(hex, &callsign, listed);
        }
        self.update_picked_flight();
        self.plane_card()
    }

    /// The picked aircraft's card as it stands, for the hosts to ask again.
    pub fn plane_card(&self) -> Option<String> {
        Some(card(&self.picked_flight, Self::now_unix(), self.lang)?.to_string())
    }

    /// Downloads for the picked aircraft: its track, route and place.
    pub(crate) fn update_picked_flight(&mut self) {
        let Some(hex) = self
            .picked_flight
            .selected()
            .map(|flight| flight.hex.clone())
        else {
            return;
        };
        let list = self.planes.aircraft();
        let listed = list.iter().find(|plane| *plane.hex == *hex);
        let airports = self.extras.airports();
        self.picked_flight
            .update(&self.runtime, airports, listed, || {});
    }

    /// Where the picked aircraft was at the time shown, when that is not the present.
    pub(crate) fn picked_then(&self) -> Option<At> {
        let unix = self.scene_unix();
        let flight = self.picked_flight.selected()?;
        ((unix - Self::now_unix()).abs() > NOW_SECS)
            .then(|| at(flight, unix))
            .flatten()
    }

    /// Where the aircraft `hex` is at the time shown.
    pub(crate) fn plane_position(&self, hex: &str) -> Option<(f64, f64)> {
        let now = Self::now_unix();
        let picked = self
            .picked_flight
            .selected()
            .filter(|flight| flight.hex == hex);
        if picked.is_some()
            && let Some(then) = self.picked_then()
        {
            return Some((then.lat, then.lon));
        }
        self.planes.position(hex, now).or_else(|| {
            let position = picked?.position.as_ref()?;
            Some((position.latitude, position.longitude))
        })
    }

    /// The picked aircraft's lines at the time shown.
    pub(crate) fn flight_paths(&self) -> Vec<AirPath> {
        let Some(flight) = self.picked_flight.selected() else {
            return Vec::new();
        };
        let (unix, now) = (self.scene_unix(), Self::now_unix());
        let here = self.picked_then().or_else(|| {
            let position = flight.position.as_ref()?;
            let (lat, lon) = self.planes.position(&flight.hex, now)?;
            Some(At {
                lat,
                lon,
                height_km: height_km(position.altitude_feet),
                heading_deg: position.heading_deg,
            })
        });
        paths(flight, here.as_ref(), unix, now)
    }

    /// The time ruler's trip while a ship or an aircraft is picked:
    /// `{"start","end","bands":[[from,to,"#rrggbb"|null],…]}` (Unix seconds; no colour
    /// for a way unheard or only estimated). None without a track.
    pub fn trip_json(&self) -> Option<String> {
        let now = Self::now_unix();
        let bands = match self.picked_flight.selected() {
            Some(flight) => bands(flight, now),
            None => self.extras.ship_bands(now),
        };
        let (start, end) = (bands.first()?.0, bands.last()?.1.max(now));
        let bands: Vec<_> = bands
            .iter()
            .map(|(from, to, colour)| {
                let colour = colour.map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"));
                serde_json::json!([from, to, colour])
            })
            .collect();
        Some(serde_json::json!({ "start": start, "end": end, "bands": bands }).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flight() -> SelectedFlight {
        let point = |unix: f64, lat: f64, feet: f64| TrackPoint {
            unix,
            lat,
            lon: 10.0,
            altitude_feet: Some(feet),
        };
        let airport = |code: &str, lat: f64| RouteAirport {
            code: code.into(),
            name: String::new(),
            lat,
            lon: 10.0,
        };
        SelectedFlight {
            hex: "abc123".into(),
            callsign: "GCR417".into(),
            track: vec![
                point(0.0, 53.0, 0.0),
                point(600.0, 52.0, 30_000.0),
                point(1_200.0, 51.0, 30_000.0),
                point(1_800.0, 50.0, 30_000.0),
            ]
            .into(),
            route: Some(globecraft_data::aircraft::route::Route {
                origin: airport("HAM", 53.6),
                destination: airport("FCO", 41.8),
                plausible: true,
            }),
            route_known: true,
            ..SelectedFlight::default()
        }
    }

    #[test]
    fn a_flight_is_where_its_track_had_it_heading_the_way_it_flew() {
        let flight = flight();
        let at = at(&flight, 900.0).unwrap();
        assert!((at.lat - 51.5).abs() < 1e-9 && (at.lon - 10.0).abs() < 1e-9);
        assert!((at.heading_deg - 180.0).abs() < 1e-6);
        assert!((at.height_km - 9.144).abs() < 1e-6);
        assert!(super::at(&flight, -1.0).is_none());
        assert!(super::at(&flight, 5_000.0).is_none(), "past the track");
    }

    #[test]
    fn its_track_is_coloured_by_height_and_the_way_ahead_shows_only_now() {
        let flight = flight();
        let here = at(&flight, 1_500.0).unwrap();
        let now = paths(&flight, Some(&here), 1_500.0, 1_500.0);
        // The climb, the cruise, and the way ahead down to the ground.
        assert_eq!(now.len(), 3);
        assert!(now[2].dashed && now[2].points.last().unwrap().2.abs() < 1e-9);
        assert!((now[2].points.last().unwrap().0 - 41.8).abs() < 1e-6);
        let then = paths(&flight, Some(&here), 1_500.0, 9_000.0);
        assert!(then.iter().all(|path| !path.dashed));
        let bands = bands(&flight, 1_800.0);
        assert_eq!(bands.len(), 2, "one a colour: {bands:?}");
        assert_eq!((bands[1].0, bands[1].1), (600.0, 1_800.0));
    }
}
