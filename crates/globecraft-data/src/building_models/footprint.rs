//! Where a model tile's buildings stand, as a grid on the ground: Overture's block is
//! replaced only where the model has a building, so what the model lacks (a house built
//! since) stays instead of leaving a hole.
use super::ModelBuilding;
use globecraft_core::METERS_PER_DEGREE;

/// The grid's step (metres), wider for a tile of more cells than `MAX_CELLS`.
const CELL_M: f64 = 4.0;
const MAX_CELLS: f64 = 1_000_000.0;

/// The ground under a tile's buildings, and one cell round it: two surveys of a house
/// differ by a few metres.
#[derive(Debug, Default)]
pub(super) struct Footprint {
    west: f64,
    south: f64,
    /// A cell's size (degrees).
    lon_step: f64,
    lat_step: f64,
    columns: usize,
    rows: usize,
    cells: Vec<u64>,
}

impl Footprint {
    /// The buildings' ground in their box (degrees).
    pub(super) fn new(buildings: &[ModelBuilding], [west, south, east, north]: [f64; 4]) -> Self {
        if !(west <= east && south <= north) {
            return Self::default();
        }
        let lon_m = METERS_PER_DEGREE * (0.5 * (south + north)).to_radians().cos().max(0.01);
        let (width_m, height_m) = ((east - west) * lon_m, (north - south) * METERS_PER_DEGREE);
        let cell_m = CELL_M.max((width_m * height_m / MAX_CELLS).sqrt());
        let mut grid = Self {
            west,
            south,
            lon_step: cell_m / lon_m,
            lat_step: cell_m / METERS_PER_DEGREE,
            columns: (width_m / cell_m) as usize + 1,
            rows: (height_m / cell_m) as usize + 1,
            cells: Vec::new(),
        };
        grid.cells = vec![0; (grid.columns * grid.rows).div_ceil(64)];
        for building in buildings {
            // The building's middle in cells, and its corners round it.
            let x = (building.lon - west) / grid.lon_step;
            let y = (building.lat - south) / grid.lat_step;
            let stretch = lon_m / (METERS_PER_DEGREE * building.lat.to_radians().cos().max(0.01));
            let place = |corner: u32| {
                building.points.get(corner as usize).map(|point| {
                    (
                        x + f64::from(point[0]) * stretch / cell_m,
                        y + f64::from(point[1]) / cell_m,
                    )
                })
            };
            for triangle in &building.triangles {
                if let [Some(a), Some(b), Some(c)] = triangle.map(place) {
                    grid.fill([a, b, c]);
                }
            }
        }
        grid
    }

    /// Marks the cells of a triangle (in cells): those along its sides, and those whose
    /// middle is inside.
    fn fill(&mut self, corners: [(f64, f64); 3]) {
        let [a, b, c] = corners;
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let steps = (to.0 - from.0).hypot(to.1 - from.1).ceil().max(1.0);
            for step in 0..=steps as usize {
                let t = step as f64 / steps;
                self.mark(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
            }
        }
        let side = |p: (f64, f64), q: (f64, f64), at: (f64, f64)| {
            (q.0 - p.0) * (at.1 - p.1) - (q.1 - p.1) * (at.0 - p.0)
        };
        let low = |f: fn(&(f64, f64)) -> f64| corners.iter().map(f).fold(f64::INFINITY, f64::min);
        let high = |f: fn(&(f64, f64)) -> f64| corners.iter().map(f).fold(0.0, f64::max);
        let columns = low(|p| p.0).max(0.0) as usize..=(high(|p| p.0) as usize).min(self.columns);
        for row in low(|p| p.1).max(0.0) as usize..=(high(|p| p.1) as usize).min(self.rows) {
            for column in columns.clone() {
                let at = (column as f64 + 0.5, row as f64 + 0.5);
                let sides = [side(a, b, at), side(b, c, at), side(c, a, at)];
                if sides.iter().all(|&s| s > 0.0) || sides.iter().all(|&s| s < 0.0) {
                    self.mark(at.0, at.1);
                }
            }
        }
    }

    /// Marks the cell at (`x`, `y`) and those round it.
    fn mark(&mut self, x: f64, y: f64) {
        let (column, row) = (x.floor() as i64, y.floor() as i64);
        for row in (row - 1).max(0)..=(row + 1).min(self.rows as i64 - 1) {
            for column in (column - 1).max(0)..=(column + 1).min(self.columns as i64 - 1) {
                let cell = row as usize * self.columns + column as usize;
                self.cells[cell / 64] |= 1 << (cell % 64);
            }
        }
    }

    /// Whether a building stands at (`lat`, `lon`).
    pub(super) fn covers(&self, lat: f64, lon: f64) -> bool {
        let x = (lon - self.west) / self.lon_step;
        let y = (lat - self.south) / self.lat_step;
        if !(x >= 0.0 && y >= 0.0 && x < self.columns as f64 && y < self.rows as f64) {
            return false;
        }
        let cell = y as usize * self.columns + x as usize;
        self.cells[cell / 64] >> (cell % 64) & 1 == 1
    }

    pub(super) fn bytes(&self) -> usize {
        self.cells.len() * 8
    }
}
