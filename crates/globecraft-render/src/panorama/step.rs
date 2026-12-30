//! The way from one 360° photo to the next: both are projected onto the street and the
//! houses around them while the camera goes from one place to the other, so that what is
//! near passes by and what is far stays (as MapillaryJS does with its reconstructed
//! scenes; here the ground and the 3D buildings' heights are the scene).
use super::around::{Around, FAR_M};
use glam::DVec3;
use globecraft_data::buildings::BuildingTile;
use std::sync::Arc;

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
            around: &self.from.around,
            facing_deg: self.from.facing_deg,
            camera: self.from.to_other * gone,
            going: Some((gone, self.from.to_other)),
        }
    }

    /// The photo gone to, `gone` (0 to 1) of the way there.
    pub fn to(&self, gone: f64) -> Moved<'_> {
        Moved {
            around: &self.to.around,
            facing_deg: self.to.facing_deg,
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
    around: &'a Around,
    /// Where the photo's middle looks, degrees clockwise from north.
    facing_deg: f64,
    /// Where the camera is, from the photo's place and in its frame (metres).
    camera: DVec3,
    /// The share of the way gone and the way, for the photo that gives way to the other.
    going: Option<(f64, DVec3)>,
}

impl<'a> Moved<'a> {
    /// Seen from `camera`, metres from the photo's place in its frame (an eye beside it).
    pub fn beside(around: &'a Around, facing_deg: f64, camera: DVec3) -> Self {
        Self {
            around,
            facing_deg,
            camera,
            going: None,
        }
    }

    /// Where the photo's point in the direction `toward` is seen from there, a direction in
    /// the photo's frame, and how much of it still shows (0 to 1).
    pub(super) fn seen(self, toward: DVec3) -> (DVec3, f32) {
        let level = toward.x.hypot(toward.z).max(1e-6);
        let bearing = toward.x.atan2(toward.z).to_degrees() + self.facing_deg;
        let metres = self.around.metres(bearing, toward.y / level);
        // Straight up it would be infinitely far.
        let place = toward * (metres / level).min(FAR_M);
        let shows = self.going.map_or(1.0, |(gone, to_other)| {
            let aside = place - to_other;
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
pub(super) mod tests {
    use super::super::around::HALF_STREET_M;
    use super::super::ground::CAMERA_HEIGHT_M;
    use super::*;
    use globecraft_data::buildings::{Building, Heights};

    const METRE: f64 = 1.0 / globecraft_core::METERS_PER_DEGREE;

    /// A house 10 m high from 20 to 40 m north of 48° N, 11° E, 60 m wide.
    pub(in crate::panorama) fn house() -> Vec<Arc<BuildingTile>> {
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
