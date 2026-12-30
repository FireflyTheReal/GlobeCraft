//! The way from one 360° photo to the next: both are projected onto the street and the
//! houses around them while the camera goes from one place to the other, so that what is
//! near passes by and what is far stays (as MapillaryJS does with its reconstructed
//! scenes; here the ground and the 3D buildings' heights are the scene).
use super::ground::CAMERA_HEIGHT_M;
use glam::DVec3;
use globecraft_data::buildings::BuildingTile;
use std::sync::Arc;

/// Directions walls are looked for in, and how far, in what steps (metres).
const DIRECTIONS: usize = 180;
const REACH_M: f64 = 120.0;
const MARCH_M: f64 = 1.5;
/// Lower than this a building is a wall or a shed one looks over (metres).
const MIN_WALL_M: f64 = 2.5;
/// What nothing stands in the way of is this far away (metres).
const FAR_M: f64 = 400.0;
/// A place's own building within this distance is an error of its position (metres).
const MISPLACED_M: f64 = 12.0;
/// Where no buildings are known the street is taken to be a corridor: this far to its
/// sides from its middle, and its walls so high (metres).
const HALF_STREET_M: f64 = 9.0;
const STREET_WALL_M: f64 = 12.0;
/// The photos step from one place to the other when they are this far apart at least and
/// at most (metres): nearer it is one spot, farther the way between is not to be guessed.
pub const LEAST_M: f64 = 2.0;
const MOST_M: f64 = 80.0;
/// The car or the person under a camera covers the street this far round its place; past
/// the second distance nothing of it shows (metres).
const COVERED_M: (f64, f64) = (3.5, 6.0);
/// There the photo come from, which shows the bare street, stays until this share of the
/// way is gone.
const BARE_UNTIL: f64 = 0.7;

/// A wall seen from a place: how far away, and how high it reaches over the camera.
#[derive(Clone, Copy, Debug)]
struct Wall {
    metres: f64,
    over_m: f64,
}

/// How far away things are around the place a photo was taken from.
struct Around {
    /// For each direction, clockwise from north, the walls that show, the nearest first,
    /// each reaching higher in the picture than those before it.
    walls: Vec<Vec<Wall>>,
}

impl Around {
    /// Around (`lat`, `lon`) among the buildings of `tiles`; without any there, in a
    /// street along `street_deg`.
    fn new(tiles: &[Arc<BuildingTile>], (lat, lon): (f64, f64), street_deg: f64) -> Self {
        let per_degree = globecraft_core::METERS_PER_DEGREE;
        let across = per_degree * lat.to_radians().cos().max(0.01);
        let height = |east: f64, north: f64| {
            let (lat, lon) = (lat + north / per_degree, lon + east / across);
            (tiles.iter())
                .find_map(|tile| tile.heights.at(lat, lon))
                .map(f64::from)
        };
        let mut found = false;
        let mut walls: Vec<Vec<Wall>> = (0..DIRECTIONS)
            .map(|direction| {
                let (east, north) = Self::bearing(direction).to_radians().sin_cos();
                let mut skyline: Vec<Wall> = Vec::new();
                let mut steepest = f64::MIN;
                let mut inside = true;
                let mut metres = MARCH_M;
                while metres <= REACH_M {
                    let top = height(east * metres, north * metres).unwrap_or(0.0);
                    inside &= top >= MIN_WALL_M && metres < MISPLACED_M;
                    let over_m = top - CAMERA_HEIGHT_M;
                    if !inside && top >= MIN_WALL_M && over_m / metres > steepest {
                        steepest = over_m / metres;
                        skyline.push(Wall { metres, over_m });
                        found = true;
                    }
                    metres += MARCH_M;
                }
                skyline
            })
            .collect();
        if !found {
            for (direction, walls) in walls.iter_mut().enumerate() {
                let aside = (Self::bearing(direction) - street_deg).to_radians().sin();
                let metres = HALF_STREET_M / aside.abs().max(HALF_STREET_M / FAR_M);
                walls.push(Wall {
                    metres,
                    over_m: STREET_WALL_M,
                });
            }
        }
        Self { walls }
    }

    fn bearing(direction: usize) -> f64 {
        direction as f64 * 360.0 / DIRECTIONS as f64
    }

    /// How far away what is seen toward `bearing_deg` and `up` (the tangent of the angle
    /// over the horizon) stands, along the ground (metres).
    fn metres(&self, bearing_deg: f64, up: f64) -> f64 {
        let ground = if up < 0.0 {
            CAMERA_HEIGHT_M / -up
        } else {
            f64::INFINITY
        };
        let direction = (bearing_deg.rem_euclid(360.0) / 360.0 * DIRECTIONS as f64).round();
        let wall = (self.walls[direction as usize % DIRECTIONS].iter())
            .find(|wall| wall.metres * up <= wall.over_m)
            .map_or(f64::INFINITY, |wall| wall.metres);
        ground.min(wall).min(FAR_M)
    }
}

/// A photo as one end of a step.
struct End {
    around: Around,
    /// Where its middle looks, degrees clockwise from north.
    facing_deg: f64,
    /// The way from here to the other end, in the photo's own frame.
    to_other: DVec3,
}

impl End {
    fn new(
        tiles: &[Arc<BuildingTile>],
        at: (f64, f64),
        facing_deg: f64,
        (bearing_deg, metres): (f64, f64),
    ) -> Self {
        let (right, ahead) = (bearing_deg - facing_deg).to_radians().sin_cos();
        Self {
            around: Around::new(tiles, at, bearing_deg),
            facing_deg,
            to_other: DVec3::new(right * metres, 0.0, ahead * metres),
        }
    }
}

/// The step from one 360° photo to another.
pub struct Step {
    from: End,
    to: End,
}

/// A place a photo was taken at and where its middle looks, degrees clockwise from north.
#[derive(Clone, Copy, Debug)]
pub struct Stand {
    pub lat: f64,
    pub lon: f64,
    pub facing_deg: f64,
}

impl Step {
    /// The step `from` one photo `to` another among the buildings of `tiles`; `None` when
    /// they stand on one spot or too far apart.
    pub fn new(from: Stand, to: Stand, tiles: &[Arc<BuildingTile>]) -> Option<Self> {
        let per_degree = globecraft_core::METERS_PER_DEGREE;
        let east = globecraft_core::math::wrap_lon(to.lon - from.lon)
            * per_degree
            * from.lat.to_radians().cos();
        let north = (to.lat - from.lat) * per_degree;
        let metres = east.hypot(north);
        if !(LEAST_M..=MOST_M).contains(&metres) {
            return None;
        }
        let bearing = east.atan2(north).to_degrees();
        Some(Self {
            from: End::new(
                tiles,
                (from.lat, from.lon),
                from.facing_deg,
                (bearing, metres),
            ),
            to: End::new(
                tiles,
                (to.lat, to.lon),
                to.facing_deg,
                (bearing + 180.0, metres),
            ),
        })
    }

    /// The photo come from, `gone` (0 to 1) of the way on.
    pub fn from(&self, gone: f64) -> Moved<'_> {
        Moved {
            end: &self.from,
            camera: self.from.to_other * gone,
            going: Some(gone),
        }
    }

    /// The photo gone to, `gone` (0 to 1) of the way there.
    pub fn to(&self, gone: f64) -> Moved<'_> {
        Moved {
            end: &self.to,
            camera: self.to.to_other * (1.0 - gone),
            going: None,
        }
    }
}

/// 0 up to `from`, 1 from `to` on, and smooth between them.
fn smooth(from: f64, to: f64, at: f64) -> f64 {
    let share = ((at - from) / (to - from)).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// A photo seen from beside the place it was taken at.
#[derive(Clone, Copy)]
pub struct Moved<'a> {
    end: &'a End,
    /// Where the camera is, from the photo's place and in its frame (metres).
    camera: DVec3,
    /// The share of the way gone, for the photo that gives way to the other.
    going: Option<f64>,
}

impl Moved<'_> {
    /// Where the photo's point in the direction `toward` is seen from there, a direction in
    /// the photo's frame, and how much of it still shows (0 to 1).
    pub(super) fn seen(self, toward: DVec3) -> (DVec3, f32) {
        let level = toward.x.hypot(toward.z).max(1e-6);
        let bearing = toward.x.atan2(toward.z).to_degrees() + self.end.facing_deg;
        let metres = self.end.around.metres(bearing, toward.y / level);
        // Straight up it would be infinitely far.
        let place = toward * (metres / level).min(FAR_M);
        let shows = self.going.map_or(1.0, |gone| {
            let aside = place - self.end.to_other;
            let bare = if place.y < 0.0 {
                1.0 - smooth(COVERED_M.0, COVERED_M.1, aside.x.hypot(aside.z))
            } else {
                0.0
            };
            let (there, elsewhere) = (1.0 - smooth(BARE_UNTIL, 1.0, gone), 1.0 - gone);
            elsewhere + (there - elsewhere) * bare
        });
        ((place - self.camera).normalize_or(toward), shows as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_data::buildings::{Building, Heights};

    const METRE: f64 = 1.0 / globecraft_core::METERS_PER_DEGREE;

    /// A house 10 m high from 20 to 40 m north of 48° N, 11° E, 60 m wide.
    fn house() -> Vec<Arc<BuildingTile>> {
        let (south, north) = (48.0 + 20.0 * METRE, 48.0 + 40.0 * METRE);
        let aside = 30.0 * METRE / 48.0_f64.to_radians().cos();
        let (west, east) = (11.0 - aside, 11.0 + aside);
        let block = Building {
            rings: vec![vec![
                (south, west),
                (south, east),
                (north, east),
                (north, west),
            ]],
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
            heights: Heights::of((48.01, 10.99), (47.99, 11.01), [&block]),
            buildings: vec![block],
        })]
    }

    #[test]
    fn the_ground_and_the_houses_are_as_far_as_they_stand() {
        let around = Around::new(&house(), (48.0, 11.0), 0.0);
        // The wall to the north, where one looks at it level.
        assert!((around.metres(0.0, 0.0) - 20.0).abs() < 5.0);
        // The ground before it, and the sky over it.
        assert!((around.metres(0.0, -CAMERA_HEIGHT_M / 10.0) - 10.0).abs() < 1e-6);
        assert_eq!(around.metres(0.0, 1.0), FAR_M);
        // Nothing stands to the south.
        assert_eq!(around.metres(180.0, 0.0), FAR_M);
        // Without buildings: a street, open along itself and closed aside.
        let street = Around::new(&[], (48.0, 11.0), 90.0);
        assert_eq!(street.metres(90.0, 0.0), FAR_M);
        assert!((street.metres(0.0, 0.0) - HALF_STREET_M).abs() < 1e-6);
    }

    #[test]
    fn a_step_ends_where_the_next_photo_was_taken() {
        let from = Stand {
            lat: 48.0,
            lon: 11.0,
            facing_deg: 0.0,
        };
        // Ten metres north, its middle looking east.
        let to = Stand {
            lat: 48.0 + 10.0 * METRE,
            facing_deg: 90.0,
            ..from
        };
        let step = Step::new(from, to, &house()).unwrap();
        let level = DVec3::new(0.3, 0.1, 1.0).normalize();
        // Each photo is itself at its own end.
        assert!((step.from(0.0).seen(level).0 - level).length() < 1e-9);
        assert!((step.to(1.0).seen(level).0 - level).length() < 1e-9);
        // On the way north the ground ahead comes nearer: it is seen farther down.
        let ground = DVec3::new(0.0, -CAMERA_HEIGHT_M, 15.0).normalize();
        assert!(step.from(0.6).seen(ground).0.y < ground.y - 0.05);
        // The next photo's ground 5 m ahead of its place (north: its left), from halfway.
        let left = DVec3::new(-5.0, -CAMERA_HEIGHT_M, 0.0);
        let seen = step.to(0.5).seen(left.normalize()).0;
        let wanted = DVec3::new(-10.0, -CAMERA_HEIGHT_M, 0.0).normalize();
        assert!((seen - wanted).length() < 1e-6, "{seen}");
        // Where the next camera's car stands the bare street stays, elsewhere it goes evenly.
        let car = DVec3::new(0.0, -CAMERA_HEIGHT_M, 10.0).normalize();
        assert!(step.from(0.6).seen(car).1 > 0.99 && step.to(0.6).seen(car).1 == 1.0);
        assert!((step.from(0.6).seen(ground).1 - 0.6).abs() < 0.21);
        assert!(step.from(1.0).seen(car).1 < 1e-6);
        // One spot on two days, and photos of two places, are no step.
        assert!(Step::new(from, from, &[]).is_none());
        let far = Stand { lat: 48.01, ..from };
        assert!(Step::new(from, far, &[]).is_none());
    }
}
