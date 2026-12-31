//! Earth to dig away and to fill in an area drawn on the ground: its heights on a grid
//! against a level, or against the plane that lies best through its edge. Reading the
//! heights is the frontend's job.
use crate::earth_model::EarthModel;
use crate::{KM_PER_DEGREE, METERS_PER_KM};

/// The grid has at most about so many points in the area's box a side.
const STEPS: usize = 96;
/// Points along the edge, spread by length.
const EDGE_POINTS: usize = 120;
/// Of the grid's heights this share must be there for an answer.
const ENOUGH: f64 = 0.98;

/// What the ground is measured against.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Base {
    /// The plane through the area's edge: what a heap or a pit adds to the ground round it.
    #[default]
    Edge,
    /// A level, metres over the sea.
    Level(f64),
}

/// Where the heights are read.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    /// Places in the area, each for `cell_m2` of it.
    pub inside: Vec<(f64, f64)>,
    pub edge: Vec<(f64, f64)>,
    pub cell_m2: f64,
    /// How far the places are apart.
    pub step_m: f64,
    middle: (f64, f64),
}

/// The result, cubic metres and metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volume {
    /// Above the base: to dig away.
    pub cut_m3: f64,
    /// Below it: to fill.
    pub fill_m3: f64,
    pub area_m2: f64,
    pub lowest_m: f64,
    pub highest_m: f64,
    /// The edge's mean height.
    pub edge_m: f64,
}

/// Metres east and north of `middle`, on the ground laid flat.
fn flat(at: (f64, f64), middle: (f64, f64)) -> (f64, f64) {
    let metres = KM_PER_DEGREE * METERS_PER_KM;
    let east = (at.1 - middle.1 + 180.0).rem_euclid(360.0) - 180.0;
    (
        east * metres * middle.0.to_radians().cos(),
        (at.0 - middle.0) * metres,
    )
}

/// The grid over the area within `ring`, places as latitude and longitude. `None` for no
/// area.
pub fn grid(ring: &[(f64, f64)], model: EarthModel) -> Option<Grid> {
    let first = *ring.first().filter(|_| ring.len() >= 3)?;
    let corners: Vec<(f64, f64)> = ring.iter().map(|&at| flat(at, first)).collect();
    let bounds = corners.iter().fold(
        [f64::MAX, f64::MIN, f64::MAX, f64::MIN],
        |[w, e, s, n], &(x, y)| [w.min(x), e.max(x), s.min(y), n.max(y)],
    );
    let [west, east, south, north] = bounds;
    let step_m = (east - west).max(north - south) / STEPS as f64;
    if !(step_m.is_finite() && step_m > 0.0) {
        return None;
    }
    let metres = KM_PER_DEGREE * METERS_PER_KM;
    let place = |x: f64, y: f64| {
        let lon = first.1 + x / (metres * first.0.to_radians().cos());
        (
            first.0 + y / metres,
            (lon + 180.0).rem_euclid(360.0) - 180.0,
        )
    };
    let within = |x: f64, y: f64| {
        let next = corners.iter().cycle().skip(1);
        (corners.iter().zip(next)).fold(false, |inside, (a, b)| {
            let crosses = (a.1 > y) != (b.1 > y);
            inside ^ (crosses && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0)
        })
    };
    let steps = |low: f64, high: f64| {
        let count = ((high - low) / step_m).ceil() as usize;
        (0..count).map(move |i| low + (i as f64 + 0.5) * step_m)
    };
    let inside: Vec<(f64, f64)> = (steps(south, north))
        .flat_map(|y| steps(west, east).map(move |x| (x, y)))
        .filter(|&(x, y)| within(x, y))
        .map(|(x, y)| place(x, y))
        .collect();
    if inside.is_empty() {
        return None;
    }
    let sides = || corners.iter().zip(corners.iter().cycle().skip(1));
    let length = |(a, b): (&(f64, f64), &(f64, f64))| (b.0 - a.0).hypot(b.1 - a.1);
    let round: f64 = sides().map(length).sum();
    let mut edge = Vec::new();
    for (a, b) in sides() {
        let pieces = (length((a, b)) / round * EDGE_POINTS as f64)
            .ceil()
            .max(1.0);
        edge.extend((0..pieces as usize).map(|i| {
            let share = i as f64 / pieces;
            place(a.0 + (b.0 - a.0) * share, a.1 + (b.1 - a.1) * share)
        }));
    }
    let area_m2 = crate::ruler::polygon_area_km2(ring, model) * METERS_PER_KM * METERS_PER_KM;
    Some(Grid {
        cell_m2: area_m2 / inside.len() as f64,
        inside,
        edge,
        step_m,
        middle: first,
    })
}

/// The plane `a + b · east + c · north` nearest to `heights` at `places` (least squares).
fn plane(places: &[(f64, f64)], heights: &[f64]) -> Option<[f64; 3]> {
    let count = places.len() as f64;
    let mean = |values: &mut dyn Iterator<Item = f64>| values.sum::<f64>() / count;
    let x = mean(&mut places.iter().map(|p| p.0));
    let y = mean(&mut places.iter().map(|p| p.1));
    let z = mean(&mut heights.iter().copied());
    let (mut xx, mut xy, mut yy, mut xz, mut yz) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (place, height) in places.iter().zip(heights) {
        let (dx, dy, dz) = (place.0 - x, place.1 - y, height - z);
        (xx, xy, yy) = (xx + dx * dx, xy + dx * dy, yy + dy * dy);
        (xz, yz) = (xz + dx * dz, yz + dy * dz);
    }
    let det = xx * yy - xy * xy;
    if !z.is_finite() {
        return None;
    }
    if det <= f64::EPSILON * xx * yy {
        return Some([z, 0.0, 0.0]);
    }
    let (b, c) = ((xz * yy - yz * xy) / det, (yz * xx - xz * xy) / det);
    Some([z - b * x - c * y, b, c])
}

/// The volumes against `base`, from the heights at the grid's places (`inside`, then
/// `edge`). `None` while too many are missing.
pub fn volume(
    grid: &Grid,
    inside: &[Option<f32>],
    edge: &[Option<f32>],
    base: Base,
) -> Option<Volume> {
    let known = |places: &[(f64, f64)],
                 heights: &[Option<f32>]|
     -> Option<Vec<((f64, f64), f64)>> {
        let known: Vec<_> = (places.iter().zip(heights))
            .filter_map(|(&place, height)| Some((flat(place, grid.middle), f64::from((*height)?))))
            .collect();
        (known.len() as f64 >= ENOUGH * places.len() as f64 && !known.is_empty()).then_some(known)
    };
    let inside = known(&grid.inside, inside)?;
    let edge = known(&grid.edge, edge)?;
    let (places, heights): (Vec<_>, Vec<_>) = edge.into_iter().unzip();
    let [a, b, c] = match base {
        Base::Edge => plane(&places, &heights)?,
        Base::Level(level) => [level, 0.0, 0.0],
    };
    // What is missing is taken as the rest is.
    let cell_m2 = grid.cell_m2 * grid.inside.len() as f64 / inside.len() as f64;
    let mut out = Volume {
        cut_m3: 0.0,
        fill_m3: 0.0,
        area_m2: grid.cell_m2 * grid.inside.len() as f64,
        lowest_m: f64::MAX,
        highest_m: f64::MIN,
        edge_m: heights.iter().sum::<f64>() / heights.len() as f64,
    };
    for ((x, y), height) in inside {
        let over = height - (a + b * x + c * y);
        if over > 0.0 {
            out.cut_m3 += over * cell_m2;
        } else {
            out.fill_m3 -= over * cell_m2;
        }
        out.lowest_m = out.lowest_m.min(height);
        out.highest_m = out.highest_m.max(height);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A field 1 km a side in Jena.
    fn field() -> Vec<(f64, f64)> {
        let (lat, lon) = (50.93, 11.59);
        let (north, east) = (
            1.0 / KM_PER_DEGREE,
            1.0 / KM_PER_DEGREE / 50.93f64.to_radians().cos(),
        );
        vec![
            (lat, lon),
            (lat, lon + east),
            (lat + north, lon + east),
            (lat + north, lon),
        ]
    }

    fn heights(places: &[(f64, f64)], height: impl Fn(f64, f64) -> f64) -> Vec<Option<f32>> {
        let middle = field()[0];
        places
            .iter()
            .map(|&place| {
                let (x, y) = flat(place, middle);
                Some(height(x, y) as f32)
            })
            .collect()
    }

    #[test]
    fn a_heap_on_a_slope_is_what_stands_over_the_slope() {
        let grid = grid(&field(), EarthModel::Wgs84).unwrap();
        // A cone 200 m wide and 30 m high in the middle of ground rising 10 %.
        let ground = |x: f64, y: f64| {
            let cone = 30.0 * (1.0 - (x - 500.0).hypot(y - 500.0) / 100.0).max(0.0);
            200.0 + 0.1 * x - 0.05 * y + cone
        };
        let of = |base| {
            let inside = heights(&grid.inside, ground);
            volume(&grid, &inside, &heights(&grid.edge, ground), base).unwrap()
        };
        let heap = of(Base::Edge);
        let cone = std::f64::consts::PI * 100.0 * 100.0 * 30.0 / 3.0;
        assert!((heap.cut_m3 / cone - 1.0).abs() < 0.02, "{heap:?}");
        assert!(heap.fill_m3 < cone * 0.01, "{heap:?}");
        assert!((heap.area_m2 / 1e6 - 1.0).abs() < 0.01);
        // Against its lowest corner's level everything is dug away.
        let level = of(Base::Level(150.0));
        assert!(
            (level.cut_m3 / (75.0 * heap.area_m2 + cone) - 1.0).abs() < 0.01,
            "{level:?}"
        );
        assert!(level.fill_m3 < 1.0);
        let flooded = of(Base::Level(300.0));
        assert!(flooded.fill_m3 > 0.0 && flooded.cut_m3 < flooded.fill_m3);
    }

    #[test]
    fn without_most_heights_there_is_no_answer() {
        let grid = grid(&field(), EarthModel::PerfectSphere).unwrap();
        let mut inside = heights(&grid.inside, |_, _| 100.0);
        let edge = heights(&grid.edge, |_, _| 100.0);
        assert!(volume(&grid, &inside, &edge, Base::Edge).is_some());
        for height in inside.iter_mut().step_by(10) {
            *height = None;
        }
        assert!(volume(&grid, &inside, &edge, Base::Edge).is_none());
        assert!(super::grid(&field()[..2], EarthModel::Wgs84).is_none());
    }
}
