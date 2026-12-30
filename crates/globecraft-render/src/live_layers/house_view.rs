//! Which spots on the ground the blocks of a city hide from the camera: the sun's march
//! over the blocks' surface model (`sun_march`), toward the eye instead of the sun.
use super::sun_march::SunMarch;
use glam::DVec3;
use globecraft_core::EARTH_RADIUS_M;
use globecraft_core::camera::Basis;
use globecraft_data::buildings::BuildingTile;
use std::sync::Arc;

/// Below this tilt walls hide next to nothing, and a mark is worth more than its hiding.
const MIN_TILT_DEG: f64 = 15.0;
/// A block stands in the way once it rises this far over the line to the eye (metres):
/// the surface model's cells are wider than the walls are sharp.
const OVER_LINE_M: f64 = 2.0;
/// The march begins this far from the spot (metres): one placed a little inside a
/// block's edge, as photos in narrow streets are, is not hidden by that block's cell.
const START_M: f64 = 6.0;

/// The blocks between the ground and the camera of a view.
pub struct HouseView<'a> {
    march: SunMarch<'a>,
    eye: DVec3,
}

impl<'a> HouseView<'a> {
    /// The test for the view `basis` over the blocks of `tiles`, when it is tilted
    /// enough for them to stand in the way.
    pub fn new(basis: &Basis, tiles: &'a [Arc<BuildingTile>]) -> Option<Self> {
        (basis.tilt_deg >= MIN_TILT_DEG && !tiles.is_empty()).then(|| Self {
            march: SunMarch::new(tiles, DVec3::Z),
            eye: basis.c,
        })
    }

    /// Whether a block hides the spot at (`lat`, `lon`), `foot` its place on the ground.
    pub fn hides(&self, lat: f64, lon: f64, foot: DVec3) -> bool {
        let to_eye = self.eye - foot;
        let up = foot.normalize();
        let rise = to_eye.dot(up);
        let across_m = (to_eye - up * rise).length() * EARTH_RADIUS_M;
        rise > 0.0
            && self
                .march
                .toward_eye(to_eye.normalize(), across_m)
                .cut_over(lat, lon, up, START_M, OVER_LINE_M)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_core::camera::Cam;
    use globecraft_data::buildings::{Building, Heights};

    /// A block 30 m tall, 30 m north to south, 40 m to 70 m south of 48° N.
    fn city() -> Vec<Arc<BuildingTile>> {
        let metre = 1.0 / globecraft_core::METERS_PER_DEGREE;
        let (south, north) = (48.0 - 70.0 * metre, 48.0 - 40.0 * metre);
        let block = Building {
            rings: vec![vec![
                (south, 10.999),
                (south, 11.001),
                (north, 11.001),
                (north, 10.999),
            ]],
            walls: vec![vec![true; 4]],
            roof: vec![0, 1, 2, 0, 2, 3],
            base_m: 0.0,
            top_m: 30.0,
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

    fn hides(tilt: f64, alt: f64, lat: f64) -> Option<bool> {
        let camera = Cam {
            lat: 48.0,
            lon: 11.0,
            heading: 0.0,
            alt,
            tilt,
            look_up: 0.0,
        };
        let basis = camera.basis_for_model(1.0, Default::default());
        let tiles = city();
        let view = HouseView::new(&basis, &tiles)?;
        Some(view.hides(lat, 11.0, basis.surface_position(lat, 11.0)))
    }

    #[test]
    fn a_block_hides_the_street_behind_it_only_in_a_low_view() {
        // Looking north over the block: from 10° above the ground it stands in the way,
        // from 40° the line passes over its roof (40 m away it is 34 m up).
        assert_eq!(hides(80.0, 0.4, 48.0), Some(true));
        assert_eq!(hides(50.0, 0.4, 48.0), Some(false));
        // Straight down nothing is tested.
        assert_eq!(hides(0.0, 0.4, 48.0), None);
    }

    #[test]
    fn a_block_behind_the_camera_hides_nothing() {
        // The camera stands 20 m south of the spot, before the block.
        assert_eq!(hides(80.0, 0.02, 48.0), Some(false));
    }
}
