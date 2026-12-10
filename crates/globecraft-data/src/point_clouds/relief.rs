//! Each point's hillshade, as LiDAR surveys show relief: the cloud's heights laid in a
//! grid (the highest point of each cell for the surface, with trees and roofs; the
//! lowest ground point for the bare earth), each cell's slope from its neighbours,
//! lit by a low sun from the north-west with the relief steepened. Computed once
//! when a cloud has loaded; the LiDAR view draws with it (`CloudPoint::relief`).
use super::CloudPoint;

/// The sun of the shading: from the north-west (clockwise from north), low.
const SUN_AZIMUTH_DEG: f64 = 315.0;
const SUN_ALTITUDE_DEG: f64 = 30.0;
/// Slopes steepened this many times: a survey's extra contrast.
const RELIEF_EXAGGERATION: f64 = 2.5;
/// A cell is this many times the points' spacing wide, and at least this wide
/// (metres): most cells then hold a point.
const CELL_PER_SPACING: f64 = 1.5;
const MIN_CELL_M: f64 = 0.5;
/// The grid has at most this many cells across (a cloud of 800 m: 1.6 m cells).
const MAX_CELLS_ACROSS: usize = 1024;
/// Empty cells (no point, or no ground point under a roof or dense trees) are filled
/// from their neighbours, this many times over.
const FILL_PASSES: usize = 4;
/// Metres per degree of latitude, and of longitude at the equator.
const M_PER_DEG_LAT: f64 = 110_574.0;
const M_PER_DEG_LON: f64 = 111_320.0;
/// ASPRS class 2: ground.
const GROUND_CLASS: u8 = 2;

/// Sets each point's `relief`: its surface's and the bare earth's shade under it.
pub(super) fn shade(points: &mut [CloudPoint], lat: f64, lon: f64, radius_m: f64) {
    if points.is_empty() || radius_m <= 0.0 {
        return;
    }
    let spacing = (std::f64::consts::PI * radius_m * radius_m / points.len() as f64).sqrt();
    let cell = (spacing * CELL_PER_SPACING)
        .max(MIN_CELL_M)
        .max(2.0 * radius_m / MAX_CELLS_ACROSS as f64);
    let across = ((2.0 * radius_m / cell).ceil() as usize + 1).min(MAX_CELLS_ACROSS + 1);
    let metres_per_lon = M_PER_DEG_LON * lat.to_radians().cos();
    // A point's cell, or none outside the grid.
    let cell_of = |point: &CloudPoint| {
        let x = (point.lon - lon) * metres_per_lon + radius_m;
        let y = (point.lat - lat) * M_PER_DEG_LAT + radius_m;
        let (column, row) = ((x / cell).floor(), (y / cell).floor());
        (column >= 0.0 && row >= 0.0 && (column as usize) < across && (row as usize) < across)
            .then(|| row as usize * across + column as usize)
    };
    let mut surface = vec![f32::NAN; across * across];
    let mut ground = vec![f32::NAN; across * across];
    for point in points.iter() {
        let Some(at) = cell_of(point) else {
            continue;
        };
        let height = point.height_m;
        if surface[at].is_nan() || height > surface[at] {
            surface[at] = height;
        }
        if point.class == GROUND_CLASS && (ground[at].is_nan() || height < ground[at]) {
            ground[at] = height;
        }
    }
    let surface = shaded(fill(surface, across), across, cell);
    let ground = shaded(fill(ground, across), across, cell);
    for point in points.iter_mut() {
        if let Some(at) = cell_of(point) {
            point.relief = [surface[at], ground[at]];
        }
    }
}

/// `heights` with empty cells (NaN) given their neighbours' mean, `FILL_PASSES` times.
fn fill(mut heights: Vec<f32>, across: usize) -> Vec<f32> {
    for _ in 0..FILL_PASSES {
        let before = heights.clone();
        let mut filled = false;
        for row in 0..across {
            for column in 0..across {
                if !before[row * across + column].is_nan() {
                    continue;
                }
                let (mut sum, mut count) = (0.0, 0);
                for (dr, dc) in NEIGHBOURS {
                    if let Some(h) =
                        at(&before, across, row, column, dr, dc).filter(|h| !h.is_nan())
                    {
                        sum += h;
                        count += 1;
                    }
                }
                if count > 0 {
                    heights[row * across + column] = sum / count as f32;
                    filled = true;
                }
            }
        }
        if !filled {
            break;
        }
    }
    heights
}

/// The eight neighbours of a cell (rows, columns).
const NEIGHBOURS: [(isize, isize); 8] = [
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, -1),
    (0, 1),
    (1, -1),
    (1, 0),
    (1, 1),
];

/// The height `dr` rows and `dc` columns from a cell, inside the grid.
fn at(
    heights: &[f32],
    across: usize,
    row: usize,
    column: usize,
    dr: isize,
    dc: isize,
) -> Option<f32> {
    let (row, column) = (row.checked_add_signed(dr)?, column.checked_add_signed(dc)?);
    (row < across && column < across).then(|| heights[row * across + column])
}

/// Each cell's shade (0 dark to 255 lit) under the sun: from its slope east and north
/// (central differences, one-sided at an edge or beside an empty cell).
fn shaded(heights: Vec<f32>, across: usize, cell: f64) -> Vec<u8> {
    let (azimuth, altitude) = (SUN_AZIMUTH_DEG.to_radians(), SUN_ALTITUDE_DEG.to_radians());
    let sun = glam::DVec3::new(
        altitude.cos() * azimuth.sin(),
        altitude.cos() * azimuth.cos(),
        altitude.sin(),
    );
    let mut out = vec![0; heights.len()];
    for row in 0..across {
        for column in 0..across {
            let here = heights[row * across + column];
            if here.is_nan() {
                continue;
            }
            // The slope along one axis: rows run north, columns east.
            let slope = |before: Option<f32>, after: Option<f32>| {
                let (before, after) = (
                    before.filter(|h| !h.is_nan()),
                    after.filter(|h| !h.is_nan()),
                );
                match (before, after) {
                    (Some(b), Some(a)) => f64::from(a - b) / (2.0 * cell),
                    (Some(b), None) => f64::from(here - b) / cell,
                    (None, Some(a)) => f64::from(a - here) / cell,
                    (None, None) => 0.0,
                }
            };
            let east = slope(
                at(&heights, across, row, column, 0, -1),
                at(&heights, across, row, column, 0, 1),
            );
            let north = slope(
                at(&heights, across, row, column, -1, 0),
                at(&heights, across, row, column, 1, 0),
            );
            let normal = glam::DVec3::new(
                -east * RELIEF_EXAGGERATION,
                -north * RELIEF_EXAGGERATION,
                1.0,
            )
            .normalize();
            out[row * across + column] = (normal.dot(sun).max(0.0) * 255.0).round() as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slopes_facing_the_sun_are_lit_and_those_turned_away_dark() {
        // A ridge running north-east across the middle: its north-west side rises
        // towards the crest, its south-east side falls away from the sun.
        let (lat, lon, radius_m): (f64, f64, f64) = (48.0, -2.0, 20.0);
        let metres_per_lon = M_PER_DEG_LON * lat.to_radians().cos();
        let mut points = Vec::new();
        for i in -40..=40 {
            for j in -40..=40 {
                let (x, y) = (f64::from(i) * 0.5, f64::from(j) * 0.5);
                // Distance across the ridge, positive towards the south-east.
                let across = (x - y) / std::f64::consts::SQRT_2;
                points.push(CloudPoint {
                    lat: lat + y / M_PER_DEG_LAT,
                    lon: lon + x / metres_per_lon,
                    height_m: (10.0 - across.abs()) as f32,
                    class: GROUND_CLASS,
                    relief: [0; 2],
                });
            }
        }
        shade(&mut points, lat, lon, radius_m);
        let shade_at = |x: f64, y: f64| {
            points
                .iter()
                .min_by(|a, b| {
                    let d = |p: &CloudPoint| {
                        ((p.lon - lon) * metres_per_lon - x)
                            .hypot((p.lat - lat) * M_PER_DEG_LAT - y)
                    };
                    d(a).total_cmp(&d(b))
                })
                .unwrap()
                .relief
        };
        let (lit, dark) = (shade_at(-5.0, 5.0), shade_at(5.0, -5.0));
        let flat = SUN_ALTITUDE_DEG.to_radians().sin();
        assert!(lit[0] > 200 && lit[1] == lit[0], "{lit:?}");
        assert!(dark[0] < 40, "{dark:?}");
        assert!(f64::from(lit[0]) / 255.0 > flat);
    }
}
