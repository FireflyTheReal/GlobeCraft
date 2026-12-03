//! Tours (E2): views to glide between, with pauses, and the app's time riding along.
//! Recorded from the user's own moves, kept in Places as KML `gx:Tour`, played back
//! frame by frame (`TourPlayer::advance`), independent of UI timing and input.
use crate::{camera::Cam, earth_model::EarthModel, flight::Flight, math::wrap_lon};
use glam::DVec3;

/// A recorded flight is never shorter or longer than this (seconds).
pub const MIN_FLY_SECS: f64 = 0.5;
pub const MAX_FLY_SECS: f64 = 30.0;
/// A pause at a stop is never longer than this (seconds).
pub const MAX_WAIT_SECS: f64 = 10.0;
/// How long the view must stay still before a recording keeps it as a stop.
pub const RECORD_REST_SECS: f64 = 0.75;
/// The first stop is flown to from wherever the camera is in this long.
const FIRST_FLY_SECS: f64 = 2.0;
/// A stop added by hand: the flight to it and the pause there (seconds).
pub const ADDED_FLY_SECS: f64 = 3.0;
pub const ADDED_WAIT_SECS: f64 = 1.0;

/// One stop: the view, the app's time there (`None`: the time is left as it is),
/// the flight to it and the pause once there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TourStop {
    pub cam: Cam,
    pub time: Option<f64>,
    pub fly_secs: f64,
    pub wait_secs: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tour {
    pub name: String,
    pub desc: String,
    pub stops: Vec<TourStop>,
}

impl Tour {
    /// How long playing it takes, seconds.
    pub fn duration_secs(&self) -> f64 {
        self.stops.iter().map(|s| s.fly_secs + s.wait_secs).sum()
    }

    /// Stop `number` (counted from 1, as the user sees them).
    pub fn stop(&self, number: usize) -> Result<&TourStop, String> {
        number
            .checked_sub(1)
            .and_then(|index| self.stops.get(index))
            .ok_or_else(|| self.no_stop(number))
    }

    fn stop_mut(&mut self, number: usize) -> Result<&mut TourStop, String> {
        let error = self.no_stop(number);
        number
            .checked_sub(1)
            .and_then(|index| self.stops.get_mut(index))
            .ok_or(error)
    }

    fn no_stop(&self, number: usize) -> String {
        format!(
            "'{}' has no stop {number} (it has {})",
            self.name,
            self.stops.len()
        )
    }

    /// Adds the view `cam` at `time` as a stop after stop `after` (0: first; `None`:
    /// last), with the default flight and pause. Its number.
    pub fn add_stop(&mut self, after: Option<usize>, cam: Cam, time: Option<f64>) -> usize {
        let index = after.unwrap_or(self.stops.len()).min(self.stops.len());
        self.stops.insert(
            index,
            TourStop {
                cam,
                time,
                fly_secs: ADDED_FLY_SECS,
                wait_secs: ADDED_WAIT_SECS,
            },
        );
        index + 1
    }

    /// Stop `number` shows `cam` at `time` from now on; its flight and pause stay.
    pub fn set_view(&mut self, number: usize, cam: Cam, time: Option<f64>) -> Result<(), String> {
        let stop = self.stop_mut(number)?;
        (stop.cam, stop.time) = (cam, time);
        Ok(())
    }

    /// The flight to stop `number` and the pause there (seconds; `None` keeps one),
    /// within `MIN_FLY_SECS`–`MAX_FLY_SECS` and 0–`MAX_WAIT_SECS`.
    pub fn set_timing(
        &mut self,
        number: usize,
        fly_secs: Option<f64>,
        wait_secs: Option<f64>,
    ) -> Result<&TourStop, String> {
        let stop = self.stop_mut(number)?;
        if let Some(fly) = fly_secs.filter(|s| s.is_finite()) {
            stop.fly_secs = fly.clamp(MIN_FLY_SECS, MAX_FLY_SECS);
        }
        if let Some(wait) = wait_secs.filter(|s| s.is_finite()) {
            stop.wait_secs = wait.clamp(0.0, MAX_WAIT_SECS);
        }
        Ok(stop)
    }

    pub fn remove_stop(&mut self, number: usize) -> Result<TourStop, String> {
        self.stop(number)?;
        Ok(self.stops.remove(number - 1))
    }

    /// Moves stop `number` to place `to` (both from 1; past the end: last).
    pub fn move_stop(&mut self, number: usize, to: usize) -> Result<usize, String> {
        let stop = self.remove_stop(number)?;
        let index = to.saturating_sub(1).min(self.stops.len());
        self.stops.insert(index, stop);
        Ok(index + 1)
    }
}

/// A stop paused at for less than this (seconds) is flown through without slowing.
pub const PASS_THROUGH_WAIT_SECS: f64 = 0.05;
/// A leg up to this many times its higher altitude long glides near the ground
/// (straight, or curved where the view turns); a longer one climbs over (a `Flight`).
const GLIDE_MAX_DISTANCE_PER_ALTITUDE: f64 = 100.0;
/// Views turned less than this (degrees) glide straight from place to place.
const STRAIGHT_MAX_TURN_DEG: f64 = 10.0;
/// A view's heading shapes the curve only while the next place lies within this
/// angle of it (degrees): further aside, following it would loop.
const CURVE_MAX_ASIDE_DEG: f64 = 60.0;

/// Whether the camera glides from `from` to `to` (else it climbs over: a `Flight`).
pub fn glides(from: &Cam, to: &Cam, model: EarthModel) -> bool {
    model.distance_km((from.lat, from.lon), (to.lat, to.lon))
        <= GLIDE_MAX_DISTANCE_PER_ALTITUDE * from.alt.max(to.alt)
}

/// Plays a tour: from the camera where it starts, to each stop in its flight's time,
/// then its pause. Near legs glide: straight where the view keeps its direction,
/// along a curve where it turns, through stops without a pause at speed; far ones
/// climb over. The time moves from where it was to each stop's time along the way, so
/// the sun and the dated layers follow.
pub struct TourPlayer {
    stops: Vec<TourStop>,
    /// Per stop, the velocity it is flown through at (unit sphere per second); `None`
    /// where the camera stops there.
    through: Vec<Option<DVec3>>,
    model: EarthModel,
    index: usize,
    leg: Option<Leg>,
    /// Seconds still to wait at stop `index`, once there.
    waiting: Option<f64>,
    /// The velocity the last leg ended with, where it flew through its stop.
    carried: Option<DVec3>,
}

struct Leg {
    path: Path,
    from_time: f64,
    elapsed: f64,
    secs: f64,
}

enum Path {
    Climb(Flight),
    Glide(Glide),
}

/// A leg near the ground: the place along a cubic between the two places with the
/// given tangents (unit sphere, per unit of `u`), the rest eased from view to view.
struct Glide {
    from: Cam,
    to: Cam,
    p0: DVec3,
    p1: DVec3,
    t0: DVec3,
    t1: DVec3,
    /// Whether the camera stops at the leg's start and at its end.
    stops: (bool, bool),
}

impl Glide {
    /// How far along the leg the view is (0 to 1) after `s` of its time: eased at an
    /// end the camera stops at, at full speed through one it flies through.
    fn along(&self, s: f64) -> f64 {
        let s = s.clamp(0.0, 1.0);
        match self.stops {
            (true, true) => s * s * (3.0 - 2.0 * s),
            (true, false) => s * s * (2.0 - s),
            (false, true) => s * (1.0 + s - s * s),
            (false, false) => s,
        }
    }

    fn view(&self, u: f64) -> Cam {
        let (u2, u3) = (u * u, u * u * u);
        let place = self.p0 * (2.0 * u3 - 3.0 * u2 + 1.0)
            + self.t0 * (u3 - 2.0 * u2 + u)
            + self.p1 * (3.0 * u2 - 2.0 * u3)
            + self.t1 * (u3 - u2);
        let (lat, lon) = crate::math::v3_to_ll(place.normalize_or(self.p1));
        let (a, b) = (self.from, self.to);
        Cam {
            lat,
            lon,
            heading: wrap_lon(a.heading + wrap_lon(b.heading - a.heading) * u),
            alt: (a.alt.ln() + (b.alt.ln() - a.alt.ln()) * u).exp(),
            tilt: a.tilt + (b.tilt - a.tilt) * u,
            look_up: 0.0,
        }
        .with_tilt_clamped()
    }
}

/// A view's place on the unit sphere.
fn place(cam: &Cam) -> DVec3 {
    crate::math::ll_to_v3(cam.lat, cam.lon)
}

/// The way a view at `cam` looks along the ground (unit, tangent to the sphere).
fn facing(cam: &Cam) -> DVec3 {
    let (lat, lon, heading) = (
        cam.lat.to_radians(),
        cam.lon.to_radians(),
        cam.heading.to_radians(),
    );
    let north = DVec3::new(-lat.sin() * lon.cos(), -lat.sin() * lon.sin(), lat.cos());
    let east = DVec3::new(-lon.sin(), lon.cos(), 0.0);
    north * heading.cos() + east * heading.sin()
}

fn turned(a: &Cam, b: &Cam) -> bool {
    wrap_lon(b.heading - a.heading).abs() >= STRAIGHT_MAX_TURN_DEG
}

/// Whether `direction` lies within `CURVE_MAX_ASIDE_DEG` of `way`.
fn ahead(direction: DVec3, way: DVec3) -> bool {
    direction.normalize_or_zero().dot(way.normalize_or_zero())
        >= CURVE_MAX_ASIDE_DEG.to_radians().cos()
}

/// Tangent to the sphere at `p`.
fn tangent(v: DVec3, p: DVec3) -> DVec3 {
    v - p * v.dot(p)
}

impl TourPlayer {
    pub fn new(tour: &Tour, model: EarthModel) -> Self {
        Self::from_stop(tour, model, 0)
    }

    /// Plays from stop `index` (counted from 0) on: resuming a tour stopped on its way.
    pub fn from_stop(tour: &Tour, model: EarthModel, index: usize) -> Self {
        let stops = tour.stops.clone();
        let through = (0..stops.len())
            .map(|k| {
                let (Some(previous), Some(next)) =
                    (k.checked_sub(1).map(|i| &stops[i]), stops.get(k + 1))
                else {
                    return None;
                };
                let stop = &stops[k];
                if stop.wait_secs >= PASS_THROUGH_WAIT_SECS
                    || !glides(&previous.cam, &stop.cam, model)
                    || !glides(&stop.cam, &next.cam, model)
                {
                    return None;
                }
                let p = place(&stop.cam);
                let (into, out) = (p - place(&previous.cam), place(&next.cam) - p);
                let face = facing(&stop.cam);
                let direction = if (turned(&previous.cam, &stop.cam)
                    || turned(&stop.cam, &next.cam))
                    && ahead(face, into)
                    && ahead(face, out)
                {
                    face
                } else {
                    tangent(into.normalize_or_zero() + out.normalize_or_zero(), p)
                        .normalize_or_zero()
                };
                let speed = (into.length() + out.length())
                    / (stop.fly_secs + next.fly_secs).max(MIN_FLY_SECS);
                Some(direction * speed)
            })
            .collect();
        Self {
            index: index.min(stops.len()),
            stops,
            through,
            model,
            leg: None,
            waiting: None,
            carried: None,
        }
    }

    fn leg_to(&self, cam: Cam, stop: &TourStop, time: f64) -> Leg {
        let path = if glides(&cam, &stop.cam, self.model) {
            let (p0, p1) = (place(&cam), place(&stop.cam));
            let chord = p1 - p0;
            let length = chord.length();
            let curves = turned(&cam, &stop.cam);
            let shape = |face: DVec3| {
                if curves && ahead(face, chord) {
                    face * length
                } else {
                    chord
                }
            };
            let secs = stop.fly_secs;
            let passes = self.through.get(self.index).copied().flatten();
            Path::Glide(Glide {
                from: cam,
                to: stop.cam,
                p0,
                p1,
                t0: self
                    .carried
                    .map_or_else(|| shape(facing(&cam)), |v| v * secs),
                t1: passes.map_or_else(|| shape(facing(&stop.cam)), |v| v * secs),
                stops: (self.carried.is_none(), passes.is_none()),
            })
        } else {
            Path::Climb(
                Flight::new_for_model(cam, stop.cam.lat, stop.cam.lon, stop.cam.alt, self.model)
                    .with_orientation(Some(stop.cam.heading), Some(stop.cam.tilt))
                    .with_duration(stop.fly_secs),
            )
        };
        Leg {
            path,
            from_time: time,
            elapsed: 0.0,
            secs: stop.fly_secs.max(MIN_FLY_SECS),
        }
    }

    /// The view and time after `dt` more seconds, from `cam` and `time` now; `None`
    /// once the last pause is over.
    pub fn advance(&mut self, dt: f64, cam: Cam, time: f64) -> Option<(Cam, f64)> {
        let mut dt = dt;
        loop {
            let stop = *self.stops.get(self.index)?;
            if let Some(left) = self.waiting {
                if left > dt {
                    self.waiting = Some(left - dt);
                    return Some((stop.cam, stop.time.unwrap_or(time)));
                }
                dt -= left;
                self.waiting = None;
                self.index += 1;
                continue;
            }
            if self.leg.is_none() {
                // Flown through the last stop: the leg starts there, not at the frame
                // shown before it.
                let from = match (self.carried, self.index.checked_sub(1)) {
                    (Some(_), Some(previous)) => self.stops[previous].cam,
                    _ => cam,
                };
                let leg = self.leg_to(from, &stop, time);
                self.leg = Some(leg);
            }
            let leg = self.leg.as_mut().expect("leg");
            leg.elapsed += dt;
            let (view, progress, finished) = match &mut leg.path {
                Path::Climb(flight) => {
                    let view = flight.advance(dt);
                    (view, flight.progress(), flight.is_finished())
                }
                Path::Glide(glide) => {
                    let u = glide.along(leg.elapsed / leg.secs);
                    (glide.view(u), u, leg.elapsed >= leg.secs)
                }
            };
            let time = stop
                .time
                .map_or(time, |to| leg.from_time + (to - leg.from_time) * progress);
            if !finished {
                return Some((view, time));
            }
            let leftover = (leg.elapsed - leg.secs).max(0.0);
            let glided = matches!(leg.path, Path::Glide(_));
            self.leg = None;
            self.carried = self
                .through
                .get(self.index)
                .copied()
                .flatten()
                .filter(|_| glided);
            if self.carried.is_some() {
                // Flown through: on into the next leg with the frame's time left.
                self.index += 1;
                dt = leftover;
                if self.index < self.stops.len() {
                    continue;
                }
            }
            // Arrived: this frame shows the stop; the pause starts with the next.
            self.waiting = Some(stop.wait_secs);
            return Some((stop.cam, stop.time.unwrap_or(time)));
        }
    }

    /// The stop being flown to or waited at, from 0.
    pub fn stop_index(&self) -> usize {
        self.index
    }
}

/// Records a tour from the user's moves: after the view where the recording starts
/// (`TourRecorder::first_stop`), each view the camera rests at for
/// `RECORD_REST_SECS` after moving (or where the app's time was moved), with the time
/// it took to get there and the pause before it moved on.
pub struct TourRecorder {
    last: (Cam, Option<f64>),
    /// When the view last changed (seconds since the recording started).
    changed_at: f64,
    /// When it started moving after the last stop.
    moving_since: Option<f64>,
    /// When the last stop was kept.
    kept_at: f64,
    clock: f64,
}

/// A stop a recording kept, and how long the view rested at the one before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeptStop {
    pub wait_before_secs: f64,
    pub stop: TourStop,
}

impl TourRecorder {
    pub fn new(cam: Cam, time: Option<f64>) -> Self {
        Self {
            last: (cam, time),
            changed_at: 0.0,
            moving_since: None,
            kept_at: 0.0,
            clock: 0.0,
        }
    }

    /// The stop a recording starts with: its view, flown to from anywhere.
    pub fn first_stop(cam: Cam, time: Option<f64>) -> TourStop {
        TourStop {
            cam,
            time,
            fly_secs: FIRST_FLY_SECS,
            wait_secs: 0.0,
        }
    }

    /// One frame `dt` seconds after the last, with the view and the app's time now
    /// (`None` while it is the real time). The stop kept, if the view came to rest.
    pub fn step(&mut self, dt: f64, cam: Cam, time: Option<f64>) -> Option<KeptStop> {
        self.clock += dt;
        if (cam, time) != self.last {
            self.last = (cam, time);
            self.changed_at = self.clock;
            self.moving_since.get_or_insert(self.clock - dt);
            return None;
        }
        let started = self.moving_since?;
        if self.clock - self.changed_at < RECORD_REST_SECS {
            return None;
        }
        let kept = KeptStop {
            wait_before_secs: (started - self.kept_at).clamp(0.0, MAX_WAIT_SECS),
            stop: TourStop {
                cam,
                time,
                fly_secs: (self.changed_at - started).clamp(MIN_FLY_SECS, MAX_FLY_SECS),
                wait_secs: 0.0,
            },
        };
        self.kept_at = self.clock;
        self.moving_since = None;
        Some(kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stops are added after any one, replaced, timed within the limits, moved and
    /// removed by their numbers from 1; a number past the stops is an error.
    #[test]
    fn stops_are_edited_by_their_numbers() {
        let mut tour = Tour {
            name: "T".into(),
            desc: String::new(),
            stops: Vec::new(),
        };
        assert_eq!(tour.add_stop(None, cam(1.0, 0.0, 100.0), None), 1);
        assert_eq!(tour.add_stop(None, cam(3.0, 0.0, 100.0), Some(5.0)), 2);
        assert_eq!(tour.add_stop(Some(1), cam(2.0, 0.0, 100.0), None), 2);
        assert_eq!(tour.add_stop(Some(0), cam(0.0, 0.0, 100.0), None), 1);
        let lats = |t: &Tour| t.stops.iter().map(|s| s.cam.lat).collect::<Vec<_>>();
        assert_eq!(lats(&tour), [0.0, 1.0, 2.0, 3.0]);
        assert_eq!(tour.stops[3].time, Some(5.0));
        assert_eq!(tour.stops[0].fly_secs, ADDED_FLY_SECS);
        tour.set_view(2, cam(1.5, 0.0, 50.0), Some(9.0)).unwrap();
        assert_eq!(
            (tour.stops[1].cam.lat, tour.stops[1].time),
            (1.5, Some(9.0))
        );
        let timed = *tour.set_timing(2, Some(100.0), Some(-1.0)).unwrap();
        assert_eq!((timed.fly_secs, timed.wait_secs), (MAX_FLY_SECS, 0.0));
        let timed = *tour.set_timing(2, None, Some(4.0)).unwrap();
        assert_eq!((timed.fly_secs, timed.wait_secs), (MAX_FLY_SECS, 4.0));
        assert_eq!(tour.move_stop(1, 9).unwrap(), 4);
        assert_eq!(lats(&tour), [1.5, 2.0, 3.0, 0.0]);
        assert_eq!(tour.move_stop(4, 1).unwrap(), 1);
        assert_eq!(tour.remove_stop(2).unwrap().cam.lat, 1.5);
        assert_eq!(lats(&tour), [0.0, 2.0, 3.0]);
        assert!(
            tour.remove_stop(0).is_err() && tour.set_view(4, cam(0.0, 0.0, 1.0), None).is_err()
        );
        assert!(tour.move_stop(5, 1).is_err());
        assert_eq!(tour.stops.len(), 3);
    }

    fn cam(lat: f64, lon: f64, alt: f64) -> Cam {
        Cam {
            lat,
            lon,
            heading: 0.0,
            alt,
            tilt: 0.0,
            look_up: 0.0,
        }
    }

    #[test]
    fn a_recording_keeps_each_view_rested_at_with_its_flight_and_pause() {
        let start = cam(50.0, 11.0, 500.0);
        let mut recorder = TourRecorder::new(start, None);
        let mut stops = vec![TourRecorder::first_stop(start, None)];
        let mut keep = |kept: Option<KeptStop>| {
            if let Some(kept) = kept {
                stops.last_mut().unwrap().wait_secs = kept.wait_before_secs;
                stops.push(kept.stop);
            }
            kept.is_some()
        };
        let frame = 0.1;
        // Rest 1 s, move for 2 s, rest 1 s.
        for _ in 0..10 {
            assert!(!keep(recorder.step(frame, start, None)));
        }
        let mut kept = 0;
        for step in 1..=20 {
            let view = cam(50.0 + f64::from(step) * 0.1, 11.0, 500.0);
            kept += u32::from(keep(recorder.step(frame, view, None)));
        }
        let end = cam(52.0, 11.0, 500.0);
        for _ in 0..10 {
            kept += u32::from(keep(recorder.step(frame, end, Some(1_000.0))));
        }
        assert_eq!(
            kept, 1,
            "the time moved with the last step: still the same stop"
        );
        assert_eq!(stops.len(), 2);
        assert!(
            (stops[0].wait_secs - 1.0).abs() < 0.11,
            "{}",
            stops[0].wait_secs
        );
        assert!(
            (stops[1].fly_secs - 2.0).abs() < 0.21,
            "{}",
            stops[1].fly_secs
        );
        assert_eq!(stops[1].time, Some(1_000.0));
    }

    fn stop(lat: f64, lon: f64, alt: f64, heading: f64, wait_secs: f64) -> TourStop {
        TourStop {
            cam: Cam {
                heading,
                tilt: 60.0,
                ..cam(lat, lon, alt)
            },
            time: None,
            fly_secs: 2.0,
            wait_secs,
        }
    }

    /// Every view a tour shows, frame by frame, from its first stop on.
    fn play(stops: Vec<TourStop>, from: usize) -> Vec<Cam> {
        let tour = Tour {
            name: "T".into(),
            desc: String::new(),
            stops,
        };
        let mut player = TourPlayer::from_stop(&tour, EarthModel::PerfectSphere, from);
        let mut view = tour.stops[from.saturating_sub(1)].cam;
        let mut seen = Vec::new();
        while let Some((next, _)) = player.advance(0.02, view, 0.0) {
            view = next;
            seen.push(view);
        }
        seen
    }

    /// Off the great circle through `a` and `b` (lat, lon), in km.
    fn aside_km(view: &Cam, a: (f64, f64), b: (f64, f64)) -> f64 {
        let ll = |p: (f64, f64)| crate::math::ll_to_v3(p.0, p.1);
        let normal = ll(a).cross(ll(b)).normalize();
        ll((view.lat, view.lon)).dot(normal).abs() * crate::EARTH_RADIUS_KM
    }

    /// Two low views facing the same way glide straight along the ground between
    /// their places: no climb, nothing off the line (a flight climbed 1.4 km here).
    #[test]
    fn views_facing_the_same_way_glide_straight() {
        let (a, b) = ((53.18, 8.62), (53.19, 8.64));
        let seen = play(
            vec![
                stop(a.0, a.1, 0.05, 50.0, 1.0),
                stop(b.0, b.1, 0.05, 52.0, 0.0),
            ],
            1,
        );
        assert!(seen.iter().all(|v| aside_km(v, a, b) < 1e-6), "a curve");
        assert!(seen.iter().all(|v| v.alt <= 0.050_000_1), "a climb");
        let last = seen.last().unwrap();
        assert!((last.lat - b.0).abs() < 1e-12 && (last.lon - b.1).abs() < 1e-12);
    }

    /// A view that turns by 90° curves: it leaves along its own heading and arrives
    /// along the next one's, off the straight line between them.
    #[test]
    fn a_turning_view_curves() {
        let (a, b) = ((53.18, 8.62), (53.19, 8.64));
        // North at the start, east at the end: the place to the north-east is ahead.
        let seen = play(
            vec![
                stop(a.0, a.1, 0.05, 0.0, 1.0),
                stop(b.0, b.1, 0.05, 90.0, 0.0),
            ],
            1,
        );
        let widest = seen.iter().map(|v| aside_km(v, a, b)).fold(0.0, f64::max);
        assert!(widest > 0.05, "{widest} km off the line");
        // Early on it moves north, not along the line (north-east).
        let early = seen[10];
        assert!(early.lat - a.0 > 3.0 * (early.lon - a.1) * a.0.to_radians().cos());
        assert!(seen.iter().all(|v| v.alt <= 0.050_000_1), "a climb");
    }

    /// A stop without a pause is flown through: the view never rests there, its
    /// speed past it stays near the speed before it.
    #[test]
    fn a_stop_without_a_pause_is_flown_through() {
        let seen = play(
            vec![
                stop(53.18, 8.60, 0.2, 90.0, 1.0),
                stop(53.18, 8.62, 0.2, 90.0, 0.0),
                stop(53.18, 8.64, 0.2, 90.0, 0.0),
            ],
            1,
        );
        let steps: Vec<f64> = seen
            .windows(2)
            .map(|w| (w[1].lon - w[0].lon).abs())
            .collect();
        let middle = seen.iter().position(|v| v.lon >= 8.62).unwrap();
        let (before, after) = (steps[middle - 2], steps[middle]);
        assert!(before > 0.0 && after > 0.0, "it rested at the stop");
        assert!((after / before - 1.0).abs() < 0.1, "{before} then {after}");
    }

    /// Far apart for their height, the camera climbs over instead.
    #[test]
    fn far_stops_are_climbed_over() {
        let seen = play(
            vec![
                stop(53.0, 8.0, 0.05, 0.0, 0.0),
                stop(48.0, 2.0, 0.05, 0.0, 0.0),
            ],
            1,
        );
        assert!(seen.iter().any(|v| v.alt > 10.0));
    }

    /// Resumed from a stop, the tour plays that stop and the ones after it only.
    #[test]
    fn a_tour_resumes_from_a_stop() {
        let stops = vec![
            stop(53.18, 8.60, 0.2, 90.0, 0.5),
            stop(53.18, 8.62, 0.2, 90.0, 0.5),
            stop(53.18, 8.64, 0.2, 90.0, 0.5),
        ];
        let seen = play(stops, 2);
        assert!(seen.iter().all(|v| v.lon >= 8.62 - 1e-9));
        assert!((seen.last().unwrap().lon - 8.64).abs() < 1e-12);
    }

    #[test]
    fn a_tour_plays_its_flights_and_pauses_with_the_time_riding_along() {
        let tour = Tour {
            name: "Trip".into(),
            desc: String::new(),
            stops: vec![
                TourStop {
                    cam: cam(50.0, 11.0, 500.0),
                    time: Some(0.0),
                    fly_secs: 1.0,
                    wait_secs: 1.0,
                },
                TourStop {
                    cam: cam(52.0, 13.0, 300.0),
                    time: Some(3_600.0),
                    fly_secs: 2.0,
                    wait_secs: 0.5,
                },
            ],
        };
        assert_eq!(tour.duration_secs(), 4.5);
        let mut player = TourPlayer::new(&tour, EarthModel::PerfectSphere);
        let (mut view, mut time) = (cam(0.0, 0.0, 10_000.0), 100.0);
        let mut seen = Vec::new();
        let mut elapsed = 0.0_f64;
        while let Some((next, at)) = player.advance(0.05, view, time) {
            (view, time) = (next, at);
            elapsed += 0.05;
            seen.push((elapsed, player.stop_index(), time));
        }
        assert!((elapsed - 4.5).abs() < 0.11, "{elapsed}");
        assert!((view.lat - 52.0).abs() < 1e-9 && (view.alt - 300.0).abs() < 1e-6);
        assert_eq!(time, 3_600.0);
        // Halfway through the second flight, the time is about halfway too.
        let (_, _, middle) = seen
            .iter()
            .find(|(at, index, _)| *index == 1 && *at >= 3.0)
            .unwrap();
        assert!((1_000.0..2_600.0).contains(middle), "{middle}");
        // During the first pause the view and time stay at the first stop.
        let pause: Vec<_> = seen
            .iter()
            .filter(|(at, ..)| (1.1..1.9).contains(at))
            .collect();
        assert!(pause.iter().all(|(_, index, at)| *index == 0 && *at == 0.0));
    }
}
