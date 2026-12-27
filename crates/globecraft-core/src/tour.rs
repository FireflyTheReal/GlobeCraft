//! Tours (E2): views to glide between, with pauses, and the app's time riding along.
//! Recorded from the user's own moves, kept in Places as KML `gx:Tour`, played back
//! frame by frame (`TourPlayer::advance`), independent of UI timing and input.
use crate::{body::Body, camera::Cam, earth_model::EarthModel, flight::Flight, math::wrap_lon};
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

/// A view of the solar system from outside: what it looks at (`sun`, `mars`, `io`,
/// `small:433`), from which side (degrees along and over the ecliptic) and how far (au).
#[derive(Clone, Debug, PartialEq)]
pub struct SpaceCam {
    pub center: String,
    pub along: f64,
    pub over: f64,
    pub distance_au: f64,
}

/// Where a view is: on the globe of a world, or in the solar system.
#[derive(Clone, Debug, PartialEq)]
pub enum Scene {
    World(Body),
    Space(SpaceCam),
}

impl Scene {
    /// In one word, as kept with a pre-rendered tour and in KML: `mars`, or
    /// `space/io/120.5/-14/0.02`.
    pub fn code(&self) -> String {
        match self {
            Self::World(body) => body.code().into(),
            Self::Space(cam) => format!(
                "space/{}/{}/{}/{}",
                cam.center, cam.along, cam.over, cam.distance_au
            ),
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        let Some(space) = code.strip_prefix("space/") else {
            return Body::from_code(code).map(Self::World);
        };
        // A comet's name may hold a stroke (`C/2023 A3`): the numbers are last.
        let mut parts = space.rsplitn(4, '/');
        let mut number = || {
            let value: f64 = parts.next()?.parse().ok()?;
            value.is_finite().then_some(value)
        };
        let (distance_au, over, along) = (number()?, number()?, number()?);
        (distance_au > 0.0).then_some(())?;
        Some(Self::Space(SpaceCam {
            center: parts.next()?.to_owned(),
            along,
            over,
            distance_au,
        }))
    }
}

impl Default for Scene {
    fn default() -> Self {
        Self::World(Body::Earth)
    }
}

/// One stop: the view, the app's time there (`None`: the time is left as it is),
/// the flight to it and the pause once there.
#[derive(Clone, Debug, PartialEq)]
pub struct TourStop {
    /// The view on the world's globe; in the solar system the one kept beside it.
    pub cam: Cam,
    pub scene: Scene,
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
    pub fn add_stop(
        &mut self,
        after: Option<usize>,
        (cam, scene): (Cam, Scene),
        time: Option<f64>,
    ) -> usize {
        let index = after.unwrap_or(self.stops.len()).min(self.stops.len());
        self.stops.insert(
            index,
            TourStop {
                cam,
                scene,
                time,
                fly_secs: ADDED_FLY_SECS,
                wait_secs: ADDED_WAIT_SECS,
            },
        );
        index + 1
    }

    /// Stop `number` shows `cam` at `time` from now on; its flight and pause stay.
    pub fn set_view(
        &mut self,
        number: usize,
        (cam, scene): (Cam, Scene),
        time: Option<f64>,
    ) -> Result<(), String> {
        let stop = self.stop_mut(number)?;
        (stop.cam, stop.scene, stop.time) = (cam, scene, time);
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
/// the sun and the dated layers follow. Between two worlds the view rises, goes dark
/// and comes down again.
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
    Space { from: SpaceCam, to: SpaceCam },
    Change(Box<Change>),
}

/// What a tour shows in one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub cam: Cam,
    pub scene: Scene,
    pub time: f64,
    /// Between two things in the solar system: the one left, and how far the view has
    /// come to the scene's own (0 to 1).
    pub leaving: Option<(String, f64)>,
    /// How dark the picture is while the world changes, 0 to 1.
    pub dark: f32,
}

impl Shown {
    fn at(stop: &TourStop, time: f64) -> Self {
        Self {
            cam: stop.cam,
            scene: stop.scene.clone(),
            time: stop.time.unwrap_or(time),
            leaving: None,
            dark: 0.0,
        }
    }
}

/// A leg to another world, or to or from the solar system.
struct Change {
    from: (Cam, Scene),
    to: (Cam, Scene),
}

/// A globe is left for another world, and come to, from at least this far out (km): all
/// of it is in view.
const WHOLE_GLOBE_KM: f64 = 11_500.0;
/// The share of the leg on either side of its middle in which the picture goes dark.
const DARKENS_FOR: f64 = 0.14;
/// How much nearer the solar system view comes to what it leaves, and starts from what
/// it comes to.
const SPACE_NEARER: f64 = 0.45;

impl Change {
    fn view(&self, s: f64) -> Shown {
        let s = s.clamp(0.0, 1.0);
        // Out of the first in the first half, into the second in the other.
        let (side, near) = if s < 0.5 {
            (&self.from, 1.0 - 2.0 * s)
        } else {
            (&self.to, 2.0 * s - 1.0)
        };
        let near = near * near * (3.0 - 2.0 * near);
        let (mut cam, mut scene) = side.clone();
        match &mut scene {
            Scene::World(_) => {
                let out = cam.alt.max(WHOLE_GLOBE_KM);
                cam.alt = (out.ln() + (cam.alt.ln() - out.ln()) * near).exp();
                cam.tilt *= near;
                cam.look_up *= near;
            }
            Scene::Space(space) => space.distance_au *= SPACE_NEARER.powf(1.0 - near),
        }
        Shown {
            cam,
            scene,
            time: 0.0,
            leaving: None,
            dark: (1.0 - (s - 0.5).abs() / DARKENS_FOR).clamp(0.0, 1.0) as f32,
        }
    }
}

/// The solar system view from `from` to `to`, `u` of the way.
fn space_between(from: &SpaceCam, to: &SpaceCam, cam: Cam, u: f64) -> Shown {
    let round = wrap_lon(to.along - from.along);
    Shown {
        cam,
        scene: Scene::Space(SpaceCam {
            center: to.center.clone(),
            along: (from.along + round * u).rem_euclid(360.0),
            over: from.over + (to.over - from.over) * u,
            distance_au: from.distance_au * (to.distance_au / from.distance_au).powf(u),
        }),
        time: 0.0,
        leaving: (from.center != to.center).then(|| (from.center.clone(), u)),
        dark: 0.0,
    }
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
                    || !matches!(stop.scene, Scene::World(_))
                    || previous.scene != stop.scene
                    || next.scene != stop.scene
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

    fn leg_to(&self, (cam, scene): (Cam, Scene), stop: &TourStop, time: f64) -> Leg {
        let path = if scene != stop.scene {
            match (scene, &stop.scene) {
                (Scene::Space(from), Scene::Space(to)) => Path::Space {
                    from,
                    to: to.clone(),
                },
                (scene, to) => Path::Change(Box::new(Change {
                    from: (cam, scene),
                    to: (stop.cam, to.clone()),
                })),
            }
        } else if let Scene::Space(to) = &stop.scene {
            Path::Space {
                from: to.clone(),
                to: to.clone(),
            }
        } else if glides(&cam, &stop.cam, self.model) {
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

    /// What is shown after `dt` more seconds, from `view` and `time` now; `None` once
    /// the last pause is over.
    pub fn advance(&mut self, dt: f64, view: (Cam, Scene), time: f64) -> Option<Shown> {
        let mut dt = dt;
        loop {
            let stop = self.stops.get(self.index)?.clone();
            if let Some(left) = self.waiting {
                if left > dt {
                    self.waiting = Some(left - dt);
                    return Some(Shown::at(&stop, time));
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
                    (Some(_), Some(previous)) => {
                        let previous = &self.stops[previous];
                        (previous.cam, previous.scene.clone())
                    }
                    _ => view.clone(),
                };
                let leg = self.leg_to(from, &stop, time);
                self.leg = Some(leg);
            }
            let leg = self.leg.as_mut().expect("leg");
            leg.elapsed += dt;
            let on_globe = |cam| Shown {
                cam,
                ..Shown::at(&stop, time)
            };
            let part = (leg.elapsed / leg.secs).min(1.0);
            let eased = part * part * (3.0 - 2.0 * part);
            let ended = leg.elapsed >= leg.secs;
            let (shown, progress, finished) = match &mut leg.path {
                Path::Climb(flight) => {
                    let view = flight.advance(dt);
                    (on_globe(view), flight.progress(), flight.is_finished())
                }
                Path::Glide(glide) => {
                    let u = glide.along(leg.elapsed / leg.secs);
                    (on_globe(glide.view(u)), u, ended)
                }
                Path::Space { from, to } => {
                    (space_between(from, to, stop.cam, eased), eased, ended)
                }
                Path::Change(change) => (change.view(part), eased, ended),
            };
            let time = stop
                .time
                .map_or(time, |to| leg.from_time + (to - leg.from_time) * progress);
            if !finished {
                return Some(Shown { time, ..shown });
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
            return Some(Shown::at(&stop, time));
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
    last: (Cam, Scene, Option<f64>),
    /// When the view last changed (seconds since the recording started).
    changed_at: f64,
    /// When it started moving after the last stop.
    moving_since: Option<f64>,
    /// When the last stop was kept.
    kept_at: f64,
    clock: f64,
}

/// A stop a recording kept, and how long the view rested at the one before it.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptStop {
    pub wait_before_secs: f64,
    pub stop: TourStop,
}

impl TourRecorder {
    pub fn new((cam, scene): (Cam, Scene), time: Option<f64>) -> Self {
        Self {
            last: (cam, scene, time),
            changed_at: 0.0,
            moving_since: None,
            kept_at: 0.0,
            clock: 0.0,
        }
    }

    /// The stop a recording starts with: its view, flown to from anywhere.
    pub fn first_stop((cam, scene): (Cam, Scene), time: Option<f64>) -> TourStop {
        TourStop {
            cam,
            scene,
            time,
            fly_secs: FIRST_FLY_SECS,
            wait_secs: 0.0,
        }
    }

    /// One frame `dt` seconds after the last, with the view and the app's time now
    /// (`None` while it is the real time). The stop kept, if the view came to rest.
    pub fn step(
        &mut self,
        dt: f64,
        (cam, scene): (Cam, Scene),
        time: Option<f64>,
    ) -> Option<KeptStop> {
        self.clock += dt;
        let now = (cam, scene, time);
        if now != self.last {
            self.last = now;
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
                scene: now.1,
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
        assert_eq!(tour.add_stop(None, earth(cam(1.0, 0.0, 100.0)), None), 1);
        assert_eq!(
            tour.add_stop(None, earth(cam(3.0, 0.0, 100.0)), Some(5.0)),
            2
        );
        assert_eq!(tour.add_stop(Some(1), earth(cam(2.0, 0.0, 100.0)), None), 2);
        assert_eq!(tour.add_stop(Some(0), earth(cam(0.0, 0.0, 100.0)), None), 1);
        let lats = |t: &Tour| t.stops.iter().map(|s| s.cam.lat).collect::<Vec<_>>();
        assert_eq!(lats(&tour), [0.0, 1.0, 2.0, 3.0]);
        assert_eq!(tour.stops[3].time, Some(5.0));
        assert_eq!(tour.stops[0].fly_secs, ADDED_FLY_SECS);
        tour.set_view(2, earth(cam(1.5, 0.0, 50.0)), Some(9.0))
            .unwrap();
        assert_eq!(
            (tour.stops[1].cam.lat, tour.stops[1].time),
            (1.5, Some(9.0))
        );
        let timed = tour.set_timing(2, Some(100.0), Some(-1.0)).unwrap();
        assert_eq!((timed.fly_secs, timed.wait_secs), (MAX_FLY_SECS, 0.0));
        let timed = tour.set_timing(2, None, Some(4.0)).unwrap();
        assert_eq!((timed.fly_secs, timed.wait_secs), (MAX_FLY_SECS, 4.0));
        assert_eq!(tour.move_stop(1, 9).unwrap(), 4);
        assert_eq!(lats(&tour), [1.5, 2.0, 3.0, 0.0]);
        assert_eq!(tour.move_stop(4, 1).unwrap(), 1);
        assert_eq!(tour.remove_stop(2).unwrap().cam.lat, 1.5);
        assert_eq!(lats(&tour), [0.0, 2.0, 3.0]);
        assert!(
            tour.remove_stop(0).is_err()
                && tour.set_view(4, earth(cam(0.0, 0.0, 1.0)), None).is_err()
        );
        assert!(tour.move_stop(5, 1).is_err());
        assert_eq!(tour.stops.len(), 3);
    }

    fn earth(cam: Cam) -> (Cam, Scene) {
        (cam, Scene::default())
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
        let mut recorder = TourRecorder::new(earth(start), None);
        let mut stops = vec![TourRecorder::first_stop(earth(start), None)];
        let mut keep = |kept: Option<KeptStop>| {
            let Some(kept) = kept else {
                return false;
            };
            stops.last_mut().unwrap().wait_secs = kept.wait_before_secs;
            stops.push(kept.stop);
            true
        };
        let frame = 0.1;
        // Rest 1 s, move for 2 s, rest 1 s.
        for _ in 0..10 {
            assert!(!keep(recorder.step(frame, earth(start), None)));
        }
        let mut kept = 0;
        for step in 1..=20 {
            let view = cam(50.0 + f64::from(step) * 0.1, 11.0, 500.0);
            kept += u32::from(keep(recorder.step(frame, earth(view), None)));
        }
        let end = cam(52.0, 11.0, 500.0);
        for _ in 0..10 {
            kept += u32::from(keep(recorder.step(frame, earth(end), Some(1_000.0))));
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
            scene: Scene::default(),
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
        while let Some(next) = player.advance(0.02, earth(view), 0.0) {
            view = next.cam;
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
                    scene: Scene::default(),
                    time: Some(0.0),
                    fly_secs: 1.0,
                    wait_secs: 1.0,
                },
                TourStop {
                    cam: cam(52.0, 13.0, 300.0),
                    scene: Scene::default(),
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
        while let Some(next) = player.advance(0.05, earth(view), time) {
            (view, time) = (next.cam, next.time);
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

    #[test]
    fn a_scene_is_told_in_one_word_and_read_back() {
        let comet = Scene::Space(SpaceCam {
            center: "small:C/2023 A3".into(),
            along: 12.5,
            over: -3.0,
            distance_au: 2e-7,
        });
        for scene in [Scene::default(), Scene::World(Body::Titan), comet] {
            assert_eq!(Scene::from_code(&scene.code()), Some(scene));
        }
        for wrong in [
            "",
            "nowhere",
            "space/sun",
            "space/sun/1/2/x",
            "space/sun/1/2/0",
        ] {
            assert_eq!(Scene::from_code(wrong), None, "{wrong}");
        }
    }

    /// From the Alps into the solar system, on to Mars, down to its ground and home.
    #[test]
    fn a_tour_goes_from_world_to_world_and_through_space() {
        let space = |center: &str, along, distance_au| {
            Scene::Space(SpaceCam {
                center: center.into(),
                along,
                over: 10.0,
                distance_au,
            })
        };
        let at = |scene, cam| TourStop {
            cam,
            scene,
            time: None,
            fly_secs: 2.0,
            wait_secs: 0.2,
        };
        let low = cam(46.0, 7.7, 5.0);
        let tour = Tour {
            name: "T".into(),
            desc: String::new(),
            stops: vec![
                at(Scene::default(), low),
                at(space("earth", 350.0, 0.01), low),
                at(space("mars", 10.0, 0.0001), low),
                at(Scene::World(Body::Mars), cam(-4.0, 137.0, 20.0)),
                at(Scene::default(), low),
            ],
        };
        let mut player = TourPlayer::from_stop(&tour, EarthModel::Wgs84, 1);
        let mut now = earth(low);
        let mut seen: Vec<Shown> = Vec::new();
        while let Some(shown) = player.advance(0.02, now.clone(), 0.0) {
            // Nothing changes its world in the light.
            if let Some(before) = seen.last()
                && std::mem::discriminant(&before.scene) != std::mem::discriminant(&shown.scene)
            {
                assert!(before.dark > 0.85 && shown.dark > 0.85, "{}", shown.dark);
            }
            now = (shown.cam, shown.scene.clone());
            seen.push(shown);
        }
        // The camera went out before it left, and came down on Mars.
        assert!(
            seen.iter()
                .any(|s| s.scene == Scene::default() && s.cam.alt > 10_000.0)
        );
        let on_mars: Vec<_> = (seen.iter())
            .filter(|s| s.scene == Scene::World(Body::Mars))
            .collect();
        assert!(on_mars[0].cam.alt > 10_000.0);
        assert!(
            on_mars
                .iter()
                .any(|s| (s.cam.alt - 20.0).abs() < 1e-6 && s.dark == 0.0)
        );
        // From the Earth to Mars the shorter way round, both named on the way.
        let between: Vec<_> = seen.iter().filter(|s| s.leaving.is_some()).collect();
        assert!(between.len() > 80);
        for shown in between {
            let Scene::Space(cam) = &shown.scene else {
                panic!()
            };
            assert!(cam.center == "mars" && !(20.0..340.0).contains(&cam.along));
        }
        assert_eq!(seen.last().unwrap().cam, low);
    }
}
