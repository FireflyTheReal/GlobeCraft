//! What stands around the place a street-level photo was taken at: the ground, and the
//! walls of the 3D buildings (without any known, those of a street as it may be).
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
pub(super) const FAR_M: f64 = 400.0;
/// A place's own building within this distance is an error of its position (metres).
const MISPLACED_M: f64 = 12.0;
/// Where no buildings are known the street is taken to be a corridor: this far to its
/// sides from its middle, and its walls so high (metres).
pub(super) const HALF_STREET_M: f64 = 9.0;
const STREET_WALL_M: f64 = 12.0;
/// A wall seen from a place: how far away, and how high it reaches over the camera.
#[derive(Clone, Copy, Debug)]
pub struct Wall {
    pub metres: f64,
    pub over_m: f64,
}

/// How far away things are around the place a photo was taken from.
pub struct Around {
    /// For each direction, clockwise from north, the walls that show, the nearest first,
    /// each reaching higher in the picture than those before it.
    walls: Vec<Vec<Wall>>,
    /// They are buildings' of the map, not a street's as it may be.
    known: bool,
}

impl Around {
    /// Around (`lat`, `lon`) among the buildings of `tiles`; without any there, in a
    /// street along `street_deg`.
    pub fn new(tiles: &[Arc<BuildingTile>], (lat, lon): (f64, f64), street_deg: f64) -> Self {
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
        Self {
            walls,
            known: found,
        }
    }

    fn bearing(direction: usize) -> f64 {
        direction as f64 * 360.0 / DIRECTIONS as f64
    }

    /// How far away what is seen toward `bearing_deg` and `up` (the tangent of the angle
    /// over the horizon) stands, along the ground (metres).
    pub fn metres(&self, bearing_deg: f64, up: f64) -> f64 {
        let ground = if up < 0.0 {
            CAMERA_HEIGHT_M / -up
        } else {
            f64::INFINITY
        };
        let wall = (self.toward(bearing_deg).iter())
            .find(|wall| wall.metres * up <= wall.over_m)
            .map_or(f64::INFINITY, |wall| wall.metres);
        ground.min(wall).min(FAR_M)
    }

    /// Where the point of a photo in the direction `toward` stands, metres from the photo's
    /// place, both in the frame of the photo, whose middle looks `facing_deg`.
    pub fn place(&self, facing_deg: f64, toward: DVec3) -> DVec3 {
        let level = toward.x.hypot(toward.z).max(1e-6);
        let bearing = toward.x.atan2(toward.z).to_degrees() + facing_deg;
        let metres = self.metres(bearing, toward.y / level);
        // Straight up it would be infinitely far.
        toward * (metres / level).min(FAR_M)
    }

    /// The walls toward `bearing_deg`, the nearest first.
    pub fn toward(&self, bearing_deg: f64) -> &[Wall] {
        let direction = (bearing_deg.rem_euclid(360.0) / 360.0 * DIRECTIONS as f64).round();
        &self.walls[direction as usize % DIRECTIONS]
    }

    /// Whether the walls are the map's own.
    pub fn known(&self) -> bool {
        self.known
    }
}
