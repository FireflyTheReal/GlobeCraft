//! The LiDAR view from afar: above the relief's ceiling (`TERRAIN_MAX_ALTITUDE_KM`)
//! the ground has no relief to colour, so the view coloured the whole globe as sea
//! level. It now colours it by the global height map (NOAA ETOPO 2022,
//! `globecraft_data::tiles::global_heights`) resampled once to a 2,048 × 1,024 grid
//! of whole metres (10.5′ cells), with its hillshade: on the CPU here and on the GPU
//! (`overview.wgsl`'s `far_height`, the same arithmetic in `f32`) from one texture.
//! Julien, 12 Dec 2026: "show in lidar view … from farther away".
use super::Slope;
use globecraft_core::EARTH_RADIUS_M;
use std::sync::OnceLock;

/// The grid's columns (from 180° W) and rows (from 90° S), cells centred: within the
/// smallest texture side every GPU offers (2,048).
pub(crate) const FAR_COLS: usize = 2048;
pub(crate) const FAR_ROWS: usize = 1024;
/// A cell's side, degrees (exact in binary).
const FAR_CELL_DEG: f32 = 180.0 / FAR_ROWS as f32;
/// The latitude's cosine at least, for the east slope's run near the poles.
pub(crate) const MIN_RUN_COSINE: f32 = 0.05;

pub(crate) struct FarHeights {
    heights: Vec<i16>,
}

static FAR: OnceLock<FarHeights> = OnceLock::new();

/// Puts made-up heights in place of the height map's for the whole process (the GPU
/// parity test of the far LiDAR view).
#[cfg(test)]
pub(crate) fn install(far: FarHeights) {
    let _ = FAR.set(far);
}

/// The grid made from the Earth's height map once it is on disk: `None` until then, and
/// while another world is shown, whose map would stand for the Earth's from then on.
pub(crate) fn shared() -> Option<&'static FarHeights> {
    if let Some(far) = FAR.get() {
        return Some(far);
    }
    if globecraft_core::body::shown() != globecraft_core::body::Body::Earth {
        return None;
    }
    let grid = globecraft_data::tiles::global_heights::grid()?;
    Some(FAR.get_or_init(|| FarHeights::from_fn(|lat, lon| grid.height_m(lat, lon))))
}

impl FarHeights {
    /// The grid of the heights `height(latitude°, longitude°)` gives at the cells'
    /// centres, rounded to whole metres.
    pub(crate) fn from_fn(height: impl Fn(f64, f64) -> f32) -> Self {
        let cell = f64::from(FAR_CELL_DEG);
        let heights = (0..FAR_ROWS * FAR_COLS)
            .map(|i| {
                let lat = -90.0 + ((i / FAR_COLS) as f64 + 0.5) * cell;
                let lon = -180.0 + ((i % FAR_COLS) as f64 + 0.5) * cell;
                height(lat, lon)
                    .round()
                    .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
            })
            .collect();
        Self { heights }
    }

    /// Row by row from the south, for the GPU's texture.
    #[cfg(feature = "gpu")]
    pub(crate) fn heights(&self) -> &[i16] {
        &self.heights
    }

    /// The height at a latitude and longitude (degrees), bilinear between the cells'
    /// centres; the longitude wraps, the latitude holds at the first and last rows.
    pub(crate) fn height_m(&self, lat: f32, lon: f32) -> f32 {
        let last_row = (FAR_ROWS - 1) as f32;
        let cols = FAR_COLS as f32;
        let row = ((lat + 90.0) / FAR_CELL_DEG - 0.5).clamp(0.0, last_row);
        let col = (lon + 180.0) / FAR_CELL_DEG - 0.5;
        let col = col - (col / cols).floor() * cols;
        let (r0, c0) = (row.floor(), col.floor());
        let (fr, fc) = (row - r0, col - c0);
        let (r0, c0) = (r0 as usize, (c0 as usize) % FAR_COLS);
        let (r1, c1) = ((r0 + 1).min(FAR_ROWS - 1), (c0 + 1) % FAR_COLS);
        let at = |r: usize, c: usize| f32::from(self.heights[r * FAR_COLS + c]);
        let south = at(r0, c0) + (at(r0, c1) - at(r0, c0)) * fc;
        let north = at(r1, c0) + (at(r1, c1) - at(r1, c0)) * fc;
        south + (north - south) * fr
    }

    /// The slope there (rise over run, east and north), from the heights a cell to
    /// either side: the hillshade's.
    pub(super) fn slope(&self, lat: f32, lon: f32) -> Slope {
        let run_m = 2.0 * FAR_CELL_DEG.to_radians() * EARTH_RADIUS_M as f32;
        let cosine = lat.to_radians().cos().max(MIN_RUN_COSINE);
        let east = (self.height_m(lat, lon + FAR_CELL_DEG)
            - self.height_m(lat, lon - FAR_CELL_DEG))
            / (run_m * cosine);
        let north = (self.height_m(lat + FAR_CELL_DEG, lon)
            - self.height_m(lat - FAR_CELL_DEG, lon))
            / run_m;
        Slope {
            east: f64::from(east),
            north: f64::from(north),
        }
    }
}

/// The LiDAR view's ground from afar at `normal` (the surface's, unit): its height
/// (metres, sea level for the sea) and its hillshade.
pub(crate) fn ground(far: &FarHeights, normal: glam::DVec3) -> (f32, f32) {
    let lat = normal.z.atan2(normal.x.hypot(normal.y)).to_degrees() as f32;
    let lon = normal.y.atan2(normal.x).to_degrees() as f32;
    (
        far.height_m(lat, lon).max(0.0),
        far.slope(lat, lon).lidar_light(1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_are_bilinear_and_wrap_and_slopes_face_the_rise() {
        // Rising 40 m a degree eastward from 180° W, and 80 m a degree northward.
        let far =
            FarHeights::from_fn(|lat, lon| (40.0 * (lon + 180.0) + 80.0 * (lat + 90.0)) as f32);
        let cell = FAR_CELL_DEG;
        let centre = |r: usize, c: usize| {
            (
                -90.0 + (r as f32 + 0.5) * cell,
                -180.0 + (c as f32 + 0.5) * cell,
            )
        };
        let (lat, lon) = centre(600, 700);
        let expected = 40.0 * (lon + 180.0) + 80.0 * (lat + 90.0);
        assert!((far.height_m(lat, lon) - expected.round()).abs() <= 0.5);
        // Halfway between two centres, halfway between their heights.
        let (lat2, lon2) = centre(600, 701);
        let mid = far.height_m(lat, (lon + lon2) / 2.0);
        assert!((mid - (far.height_m(lat, lon) + far.height_m(lat2, lon2)) / 2.0).abs() < 1e-3);
        // Across 180°: between the last column and the first.
        let (_, last) = centre(600, FAR_COLS - 1);
        let wrapped = far.height_m(lat, 180.0);
        let between = (far.height_m(lat, last) + far.height_m(lat, -180.0 + cell / 2.0)) / 2.0;
        assert!((wrapped - between).abs() < 1e-2, "{wrapped} {between}");
        // The slope: east and north both rise.
        let slope = far.slope(lat, lon);
        assert!(slope.east > 0.0 && slope.north > slope.east, "{slope:?}");
    }
}
