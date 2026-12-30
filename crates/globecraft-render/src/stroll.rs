//! Walking through the model of the streets, where nobody took a photo: an eye at a
//! person's height goes over the ground, looks around, and is stopped by houses.
use globecraft_core::camera::{Cam, StandingEye};
use globecraft_core::earth_model::EarthModel;
use globecraft_core::math::wrap_lon;
use globecraft_core::{METERS_PER_DEGREE, METERS_PER_KM};
use globecraft_data::buildings::BuildingTile;
use std::sync::Arc;

/// The eyes of someone who stands (metres).
const EYE_M: f64 = 1.7;
/// Up from straight down: level at first, and how far it may look down and up (degrees).
const LEVEL_DEG: f64 = 90.0;
const LEAST_PITCH_DEG: f64 = 5.0;
const MOST_PITCH_DEG: f64 = 175.0;
/// A block lower than this is stepped over (metres).
const MIN_WALL_M: f64 = 1.0;
/// So far a wall is kept away from (metres).
const ELBOW_M: f64 = 1.2;
/// The way is looked at in steps this long, or one would pass through a thin house
/// (metres).
const STRIDE_M: f64 = 0.7;
/// Metres a second, walking and in a hurry; a place pointed at is reached within
/// `GOAL_SECS`, but no slower than walking.
const WALK_M_S: f64 = 5.0;
const HURRY_M_S: f64 = 18.0;
const GOAL_SECS: f64 = 1.2;
/// Farther than this one does not walk at one bidding (metres).
const FARTHEST_GOAL_M: f64 = 80.0;
/// The ground is felt this far round the feet (metres): between two of its points the
/// drawn relief may lie a little higher.
const FEET_M: f64 = 1.5;
/// The eye goes up and down with the ground within about this time (seconds).
const LEVEL_SECS: f64 = 0.15;
/// Beside a wall inside a house one does not start: a free place is looked for this far
/// around (metres).
const FREE_WITHIN_M: f64 = 60.0;

/// What the keys, or the fingers, ask for: -1 to 1 ahead and to the right.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steps {
    pub ahead: f64,
    pub right: f64,
    pub hurry: bool,
}

/// Someone walking.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroll {
    lat: f64,
    lon: f64,
    heading_deg: f64,
    pitch_deg: f64,
    /// How high the ground under the feet is taken to be, once it is known (km).
    ground_km: Option<f64>,
    /// The place walked to, and how fast (metres a second).
    goal: Option<((f64, f64), f64)>,
    /// Whether a house was left, or never stood in: then walls stop.
    outside: bool,
}

/// `at` moved by so many metres east and north.
fn moved((lat, lon): (f64, f64), east_m: f64, north_m: f64) -> (f64, f64) {
    let across = METERS_PER_DEGREE * lat.to_radians().cos().max(0.01);
    (
        lat + north_m / METERS_PER_DEGREE,
        wrap_lon(lon + east_m / across),
    )
}

/// From one place to another: metres east and north.
fn offset(from: (f64, f64), to: (f64, f64)) -> (f64, f64) {
    let across = METERS_PER_DEGREE * from.0.to_radians().cos();
    (
        wrap_lon(to.1 - from.1) * across,
        (to.0 - from.0) * METERS_PER_DEGREE,
    )
}

/// Whether a house stands at `at`.
fn inside(houses: &[Arc<BuildingTile>], at: (f64, f64)) -> bool {
    (houses.iter())
        .find_map(|tile| tile.heights.at(at.0, at.1))
        .is_some_and(|height| f64::from(height) >= MIN_WALL_M)
}

impl Stroll {
    /// Someone at (`lat`, `lon`) who looks towards `heading_deg`.
    pub fn new((lat, lon): (f64, f64), heading_deg: f64) -> Self {
        Self {
            lat,
            lon,
            heading_deg,
            pitch_deg: LEVEL_DEG,
            ground_km: None,
            goal: None,
            outside: false,
        }
    }

    pub fn place(&self) -> (f64, f64) {
        (self.lat, self.lon)
    }

    /// Where one looks, clockwise from north.
    pub fn heading_deg(&self) -> f64 {
        self.heading_deg
    }

    /// Turns the head by so many degrees to the right and up.
    pub fn turn(&mut self, right_deg: f64, up_deg: f64) {
        self.heading_deg = (self.heading_deg + right_deg).rem_euclid(360.0);
        self.pitch_deg = (self.pitch_deg + up_deg).clamp(LEAST_PITCH_DEG, MOST_PITCH_DEG);
    }

    /// Walks to a place pointed at, or as far towards it as one goes at a time.
    pub fn walk_to(&mut self, place: (f64, f64)) {
        let (east, north) = offset(self.place(), place);
        let metres = east.hypot(north);
        let share = (FARTHEST_GOAL_M / metres.max(1e-6)).min(1.0);
        let speed = (metres * share / GOAL_SECS).max(WALK_M_S);
        self.goal = Some((moved(self.place(), east * share, north * share), speed));
    }

    /// Walks so many metres ahead and to the right.
    pub fn walk(&mut self, ahead_m: f64, right_m: f64) {
        let (east, north) = self.along(ahead_m, right_m);
        self.walk_to(moved(self.place(), east, north));
    }

    /// Whether one is on the way to a place.
    pub fn walks(&self) -> bool {
        self.goal.is_some()
    }

    /// Metres east and north for metres ahead and to the right.
    fn along(&self, ahead: f64, right: f64) -> (f64, f64) {
        let (sin, cos) = self.heading_deg.to_radians().sin_cos();
        (ahead * sin + right * cos, ahead * cos - right * sin)
    }

    /// `secs` go by among `houses`. Whether one moved.
    pub fn step(&mut self, secs: f64, steps: Steps, houses: &[Arc<BuildingTile>]) -> bool {
        if !self.outside {
            self.outside = houses
                .iter()
                .any(|tile| tile.heights.at(self.lat, self.lon).is_some())
                && self.step_out(houses);
        }
        let speed = if steps.hurry { HURRY_M_S } else { WALK_M_S };
        let (east, north) = if steps.ahead != 0.0 || steps.right != 0.0 {
            self.goal = None;
            let slower = steps.ahead.hypot(steps.right).max(1.0);
            let metres = speed * secs / slower;
            self.along(steps.ahead * metres, steps.right * metres)
        } else if let Some((place, speed)) = self.goal {
            let (east, north) = offset(self.place(), place);
            let left = east.hypot(north);
            let metres = speed * secs;
            if left <= metres {
                self.goal = None;
                (east, north)
            } else {
                (east / left * metres, north / left * metres)
            }
        } else {
            return false;
        };
        let moved = self.go(east, north, houses);
        if !moved {
            self.goal = None;
        }
        moved
    }

    /// Goes so many metres east and north, along the walls in the way. Whether one moved.
    fn go(&mut self, east: f64, north: f64, houses: &[Arc<BuildingTile>]) -> bool {
        let strides = (east.hypot(north) / STRIDE_M).ceil().max(1.0);
        let (east, north) = (east / strides, north / strides);
        let mut any = false;
        for _ in 0..strides as usize {
            let free = |(east, north): &(f64, f64)| {
                let metres = east.hypot(*north);
                // An elbow's width ahead of the feet.
                let reach = (metres + ELBOW_M) / metres.max(1e-9);
                let ahead = moved(self.place(), east * reach, north * reach);
                metres > 1e-6 && !(self.outside && inside(houses, ahead))
            };
            let Some((east, north)) = [(east, north), (east, 0.0), (0.0, north)]
                .into_iter()
                .find(free)
            else {
                break;
            };
            (self.lat, self.lon) = moved(self.place(), east, north);
            any = true;
        }
        any
    }

    /// Out of a house one was put down in, to the nearest free place. Whether there is one.
    fn step_out(&mut self, houses: &[Arc<BuildingTile>]) -> bool {
        const DIRECTIONS: usize = 24;
        let mut metres = 0.0;
        while metres <= FREE_WITHIN_M {
            for direction in 0..DIRECTIONS {
                let angle = direction as f64 / DIRECTIONS as f64 * std::f64::consts::TAU;
                let at =
                    |metres: f64| moved(self.place(), angle.sin() * metres, angle.cos() * metres);
                if !inside(houses, at(metres)) {
                    // Not with the nose at its wall.
                    let clear = metres + 2.0 * ELBOW_M;
                    let to = if metres > 0.0 && !inside(houses, at(clear)) {
                        at(clear)
                    } else {
                        at(metres)
                    };
                    (self.lat, self.lon) = to;
                    return true;
                }
            }
            metres += STRIDE_M;
        }
        false
    }

    /// The camera and the ground it counts its distance from (km), `secs` after it was
    /// last asked for. `under` tells the ground's height at a place (km), as drawn.
    pub fn view(
        &mut self,
        secs: f64,
        model: EarthModel,
        under: impl Fn(f64, f64) -> Option<f64>,
    ) -> (Cam, f64) {
        let around = [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
        let ground = (around.iter())
            .filter_map(|(east, north)| {
                let (lat, lon) = moved(self.place(), east * FEET_M, north * FEET_M);
                under(lat, lon)
            })
            .reduce(f64::max);
        let felt = match (self.ground_km, ground) {
            (Some(was), Some(now)) => was + (now - was) * (1.0 - (-secs / LEVEL_SECS).exp()),
            (was, now) => now.or(was).unwrap_or(0.0),
        };
        if ground.is_some() {
            self.ground_km = Some(felt);
        }
        let height_km = EYE_M / METERS_PER_KM;
        let eye = StandingEye::at(self.place(), height_km, felt, self.heading_deg);
        (eye.view(0.0, self.pitch_deg, model), eye.ground_km())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_data::buildings::{Building, Heights};

    const START: (f64, f64) = (48.0, 11.0);

    /// A house from 10 to 30 m north of the start, 40 m wide.
    fn house() -> Vec<Arc<BuildingTile>> {
        let corner = |east, north| moved(START, east, north);
        let ring = vec![
            corner(-20.0, 10.0),
            corner(20.0, 10.0),
            corner(20.0, 30.0),
            corner(-20.0, 30.0),
        ];
        let block = Building {
            rings: vec![ring],
            walls: vec![vec![true; 4]],
            roof: vec![0, 1, 2, 0, 2, 3],
            base_m: 0.0,
            top_m: 10.0,
            roof_colour: None,
            wall_colour: None,
            shaped: None,
            open_roof: 2,
        };
        vec![Arc::new(BuildingTile {
            heights: Heights::of((48.002, 10.998), (47.998, 11.002), [&block]),
            buildings: vec![block],
        })]
    }

    fn away(stroll: &Stroll) -> (f64, f64) {
        offset(START, stroll.place())
    }

    #[test]
    fn a_wall_stops_a_walker_and_is_walked_along() {
        let ahead = Steps {
            ahead: 1.0,
            ..Steps::default()
        };
        let mut stroll = Stroll::new(START, 0.0);
        for _ in 0..100 {
            stroll.step(0.1, ahead, &house());
        }
        let (east, north) = away(&stroll);
        assert!(east.abs() < 0.01 && (6.0..10.0).contains(&north), "{north}");
        // Slantwise at it one goes along it, and past its corner on north.
        stroll.turn(45.0, 0.0);
        for _ in 0..200 {
            stroll.step(0.1, ahead, &house());
        }
        let (east, north) = away(&stroll);
        assert!(east > 20.0 && north > 30.0, "{east} {north}");
        // Without houses nothing stops.
        let mut free = Stroll::new(START, 0.0);
        free.step(4.0, ahead, &[]);
        assert!((away(&free).1 - 4.0 * WALK_M_S).abs() < 0.01);
    }

    #[test]
    fn a_place_pointed_at_is_reached_and_one_behind_a_wall_is_not() {
        let mut stroll = Stroll::new(START, 0.0);
        stroll.walk_to(moved(START, 12.0, -5.0));
        for _ in 0..40 {
            stroll.step(0.05, Steps::default(), &house());
        }
        let (east, north) = away(&stroll);
        assert!((east - 12.0).hypot(north + 5.0) < 0.01 && !stroll.walks());
        stroll.walk_to(moved(START, 12.0, 60.0));
        for _ in 0..100 {
            stroll.step(0.05, Steps::default(), &house());
        }
        assert!(away(&stroll).1 < 10.0 && !stroll.walks());
    }

    #[test]
    fn who_is_put_down_in_a_house_stands_beside_it() {
        let mut stroll = Stroll::new(moved(START, 0.0, 14.0), 0.0);
        stroll.step(0.1, Steps::default(), &house());
        assert!(!inside(&house(), stroll.place()));
        assert!(away(&stroll).1 < 10.0, "{:?}", away(&stroll));
    }

    #[test]
    fn the_eye_stands_over_the_ground_and_follows_it() {
        let model = EarthModel::Wgs84;
        let mut stroll = Stroll::new(START, 90.0);
        let (cam, ground_km) = stroll.view(0.1, model, |_, _| Some(0.5));
        assert_eq!(ground_km, 0.5);
        let height = |cam: &Cam, ground_km: f64| {
            let (eye, _) = StandingEye::of(cam, ground_km, model, |_, _| Some(0.5));
            eye.height_km()
        };
        assert!((height(&cam, ground_km) - 0.0017).abs() < 1e-5);
        // A step up is not a jump, and is over soon.
        let (_, rising) = stroll.view(0.05, model, |_, _| Some(0.502));
        assert!(rising > 0.5 && rising < 0.502);
        let (_, there) = stroll.view(2.0, model, |_, _| Some(0.502));
        assert!((there - 0.502).abs() < 1e-6);
        // Where the ground is not loaded it stays as it was.
        assert_eq!(stroll.view(1.0, model, |_, _| None).1, there);
    }
}
