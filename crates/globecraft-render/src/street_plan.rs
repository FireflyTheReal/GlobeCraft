//! The small plan beside a street-level photo: the roads and houses around the place it
//! was taken at, and which roads one can go on along. Metres from there, east to the
//! right and south down, as on a screen with north up.
use emath::{Pos2, Rect, Vec2};
use globecraft_core::METERS_PER_DEGREE;
use globecraft_core::math::wrap_lon;
use globecraft_data::buildings::BuildingTile;
use globecraft_data::street_photos::coverage::Coverage;
use std::sync::Arc;

/// How wide a road of each kind is drawn (metres).
fn width_m(kind: &str) -> f32 {
    match kind.trim_end_matches("_link") {
        "motorway" | "trunk" => 16.0,
        "primary" => 13.0,
        "secondary" => 11.0,
        "tertiary" => 9.0,
        "service" | "track" => 4.0,
        _ => 7.0,
    }
}

/// A line of the plan.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanLine {
    pub points: Vec<Pos2>,
    pub width_m: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreetPlan {
    pub roads: Vec<PlanLine>,
    /// The roads with photos, and whether 360° ones.
    pub covered: Vec<(Vec<Pos2>, bool)>,
    /// The houses' outlines, closed by themselves.
    pub houses: Vec<Vec<Pos2>>,
}

/// A touch on the plan means a road with photos this near (metres).
const MEANT_WITHIN_M: f32 = 45.0;

impl StreetPlan {
    /// The point of a road with photos nearest to `at`, near enough to be meant.
    pub fn meant(&self, at: Pos2) -> Option<Pos2> {
        (self.covered.iter())
            .filter_map(|(road, _)| crate::street_photos::nearest_on(road, at))
            .filter(|on| on.distance(at) <= MEANT_WITHIN_M)
            .min_by(|a, b| a.distance_sq(at).total_cmp(&b.distance_sq(at)))
    }
}

/// Turns places into metres from the plan's middle, and back.
#[derive(Clone, Copy, Debug)]
pub struct PlanFrame {
    lat: f64,
    lon: f64,
    metres_per_lon: f64,
}

impl PlanFrame {
    pub fn at((lat, lon): (f64, f64)) -> Self {
        Self {
            lat,
            lon,
            metres_per_lon: METERS_PER_DEGREE * lat.to_radians().cos().max(0.01),
        }
    }

    pub fn point(&self, (lat, lon): (f64, f64)) -> Pos2 {
        let east = wrap_lon(lon - self.lon) * self.metres_per_lon;
        let south = (self.lat - lat) * METERS_PER_DEGREE;
        Pos2::new(east as f32, south as f32)
    }

    pub fn place(&self, at: Pos2) -> (f64, f64) {
        (
            self.lat - f64::from(at.y) / METERS_PER_DEGREE,
            wrap_lon(self.lon + f64::from(at.x) / self.metres_per_lon),
        )
    }

    /// `line`, when some of it lies within `reach`.
    fn line(&self, line: &[(f64, f64)], reach: Rect) -> Option<Vec<Pos2>> {
        let points: Vec<Pos2> = line.iter().map(|&place| self.point(place)).collect();
        (Rect::from_points(&points).intersects(reach)).then_some(points)
    }
}

/// What lies within `reach_m` of `at`.
pub fn street_plan(
    at: (f64, f64),
    reach_m: f32,
    coverage: &Coverage,
    houses: &[Arc<BuildingTile>],
) -> StreetPlan {
    let frame = PlanFrame::at(at);
    let reach = Rect::from_center_size(Pos2::ZERO, Vec2::splat(2.0 * reach_m));
    let roads = (coverage.roads())
        .filter_map(|road| {
            Some(PlanLine {
                points: frame.line(&road.points, reach)?,
                width_m: width_m(&road.kind),
            })
        })
        .collect();
    let covered = (coverage.network().iter())
        .flat_map(|network| &network.lines)
        .filter_map(|line| Some((frame.line(&line.points, reach)?, line.panorama)))
        .collect();
    let houses = (houses.iter())
        .flat_map(|tile| &tile.buildings)
        .filter_map(|house| frame.line(house.rings.first()?, reach))
        .collect();
    StreetPlan {
        roads,
        covered,
        houses,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_touch_means_the_nearest_road_with_photos() {
        let road = |east: f32| {
            let points = vec![Pos2::new(east, -100.0), Pos2::new(east, 100.0)];
            (points, false)
        };
        let plan = StreetPlan {
            covered: vec![road(-20.0), road(30.0)],
            ..StreetPlan::default()
        };
        assert_eq!(
            plan.meant(Pos2::new(8.0, 50.0)),
            Some(Pos2::new(30.0, 50.0))
        );
        assert_eq!(plan.meant(Pos2::new(90.0, 0.0)), None);
    }

    #[test]
    fn places_and_the_plan_go_both_ways() {
        let frame = PlanFrame::at((50.9, 11.6));
        let north_east = frame.point((50.901, 11.601));
        assert!((north_east.y + 111.2).abs() < 0.5 && (north_east.x - 70.1).abs() < 0.5);
        let (lat, lon) = frame.place(north_east);
        assert!((lat - 50.901).abs() < 1e-6 && (lon - 11.601).abs() < 1e-6);
        let reach = Rect::from_center_size(Pos2::ZERO, Vec2::splat(100.0));
        assert!(frame.line(&[(50.9, 11.6), (50.91, 11.6)], reach).is_some());
        assert!(frame.line(&[(50.95, 11.6), (50.96, 11.6)], reach).is_none());
        // Across the date line a road stays short.
        let far = PlanFrame::at((0.0, 179.999)).point((0.0, -179.999));
        assert!((far.x - 222.4).abs() < 1.0, "{far:?}");
    }
}
