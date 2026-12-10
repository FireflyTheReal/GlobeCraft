//! The ground under a national model's building: where it stands so that none of
//! its feet hang in the air, and the relief under each of its corners for its roof's
//! photograph.
use super::METRES_PER_RADIUS;
use crate::overlays::Ground;
use globecraft_data::building_models::ModelBuilding;

/// A building's corners this little over its lowest are its feet: the ones that stand
/// on the ground (metres).
const FOOT_BAND_M: f32 = 0.5;
/// The steepest ground a building is taken to stand on, rise over run: a height under
/// a corner of its box farther from the middle's than this allows (and
/// `UNDERFOOT_SLACK_M`) is a tile not loaded there, and the middle's stands in.
const UNDERFOOT_MAX_SLOPE: f64 = 1.5;
const UNDERFOOT_SLACK_M: f64 = 5.0;

/// The relief under a building: its heights (world units, as drawn) at the corners of
/// the box round its footprint, bilinear between them.
pub(super) struct Underfoot {
    /// The box: metres east and north of the building's middle.
    west: f64,
    east: f64,
    south: f64,
    north: f64,
    /// South-west, south-east, north-west, north-east.
    heights: [f64; 4],
}

impl Underfoot {
    pub(super) fn of(building: &ModelBuilding, ground: Option<&dyn Ground>) -> Self {
        let (mut west, mut east, mut south, mut north) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for &[e, n, _] in &building.points {
            (west, east) = (west.min(f64::from(e)), east.max(f64::from(e)));
            (south, north) = (south.min(f64::from(n)), north.max(f64::from(n)));
        }
        let Some(ground) = ground else {
            return Self {
                west,
                east,
                south,
                north,
                heights: [0.0; 4],
            };
        };
        let (lat, lon) = (building.lat, building.lon);
        let middle = ground.height(lat, lon);
        let metres_per_deg_lon =
            globecraft_core::METERS_PER_DEGREE * lat.to_radians().cos().max(1e-6);
        let heights = [(west, south), (east, south), (west, north), (east, north)].map(|(e, n)| {
            let height = ground.height(
                lat + n / globecraft_core::METERS_PER_DEGREE,
                lon + e / metres_per_deg_lon,
            );
            let reach = (UNDERFOOT_MAX_SLOPE * e.hypot(n) + UNDERFOOT_SLACK_M)
                * f64::from(crate::MAX_EXAGGERATION)
                / METRES_PER_RADIUS;
            if (height - middle).abs() > reach {
                middle
            } else {
                height
            }
        });
        Self {
            west,
            east,
            south,
            north,
            heights,
        }
    }

    /// The ground's height under a point `e` metres east and `n` north of the middle.
    pub(super) fn at(&self, e: f64, n: f64) -> f64 {
        let share = |v: f64, low: f64, high: f64| {
            if high > low {
                ((v - low) / (high - low)).clamp(0.0, 1.0)
            } else {
                0.5
            }
        };
        let (x, y) = (
            share(e, self.west, self.east),
            share(n, self.south, self.north),
        );
        let [sw, se, nw, ne] = self.heights;
        let south = sw + (se - sw) * x;
        let north = nw + (ne - nw) * x;
        south + (north - south) * y
    }

    /// Where a building's lowest point goes: as high as lets none of its feet hang
    /// over the ground. Standing it at the ground under its middle left the downhill
    /// side of a building on a slope in the air (Davos, 10 Dec).
    pub(super) fn floor(&self, building: &ModelBuilding) -> f64 {
        building
            .points
            .iter()
            .filter(|point| point[2] <= FOOT_BAND_M)
            .map(|&[e, n, u]| {
                self.at(f64::from(e), f64::from(n)) - f64::from(u) / METRES_PER_RADIUS
            })
            .fold(f64::INFINITY, f64::min)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ground rising northward at 30 % from 1,500 m at latitude 46.8° (world units);
    /// nothing loaded north of 46.81°.
    struct Slope;
    impl Ground for Slope {
        fn height(&self, lat: f64, _lon: f64) -> f64 {
            if lat > 46.81 {
                return 0.0;
            }
            let north_m = (lat - 46.8) * globecraft_core::METERS_PER_DEGREE;
            (1_500.0 + 0.3 * north_m) / METRES_PER_RADIUS
        }
    }

    #[test]
    fn a_building_on_a_slope_stands_on_its_lowest_foot_and_hangs_nowhere() {
        let building = super::super::tests::model_box(46.8, 9.83);
        let underfoot = Underfoot::of(&building, Some(&Slope));
        let floor = underfoot.floor(&building);
        // Its southern (downhill) wall stands on the ground there: 3 m below the middle.
        let metres = |world: f64| world * METRES_PER_RADIUS;
        assert!((metres(floor) - 1_497.0).abs() < 0.05, "{}", metres(floor));
        for &[e, n, u] in building.points.iter().filter(|p| p[2] <= FOOT_BAND_M) {
            let ground = Slope.height(
                46.8 + f64::from(n) / globecraft_core::METERS_PER_DEGREE,
                9.83 + f64::from(e)
                    / (globecraft_core::METERS_PER_DEGREE * 46.8f64.to_radians().cos()),
            );
            assert!(metres(floor) + f64::from(u) <= metres(ground) + 0.05);
        }
        // The ground under a roof corner is the relief's there, not the floor's.
        assert!((metres(underfoot.at(0.0, 10.0)) - 1_503.0).abs() < 0.05);
    }

    #[test]
    fn a_corner_over_relief_not_loaded_takes_the_middles_height() {
        // A building astride the edge of what has loaded: its north-east corner reads 0.
        let building = super::super::tests::model_box(46.80995, 9.83);
        let underfoot = Underfoot::of(&building, Some(&Slope));
        let middle = Slope.height(46.80995, 9.83);
        assert!(
            underfoot
                .heights
                .iter()
                .all(|&h| (h - middle).abs() * METRES_PER_RADIUS < 10.0)
        );
        assert!(underfoot.floor(&building) * METRES_PER_RADIUS > 1_500.0);
    }
}
