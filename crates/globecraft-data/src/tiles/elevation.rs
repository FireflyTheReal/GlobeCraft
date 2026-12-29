//! Elevation tiles prepared for ray marching: heights in metres, decoded once, and a
//! pyramid of block maxima. A ray above a block's maximum cannot hit anything inside
//! it, so it skips the whole block in one step (the maximum-mipmap traversal).

/// Heights below sea level are drawn at sea level: the globe's surface is the floor
/// the ray marcher stops at (bathymetry and the Dead Sea shore read as flat water),
/// unless the Seafloor is shown (`regional::seafloor`).
const SEA_LEVEL_M: f32 = 0.0;

/// A square grid of heights and its block maxima.
pub struct Elevation {
    size: usize,
    heights: Vec<f32>,
    /// `maxima[k - 1]` holds one value per block of `2^k` × `2^k` texels (row-major,
    /// `size >> k` per side): the highest height a bilinear sample anywhere in that
    /// block can return; the last is the whole tile's. A single texel's (level 0, each
    /// with its neighbours, as bilinear taps reach one texel across) is read from the
    /// heights: kept, it was as large as them, and 43 % of a tile's memory.
    maxima: Vec<Vec<f32>>,
}

impl Elevation {
    /// Decodes Terrarium RGB, `(R * 256 + G + B / 256) - 32768` metres; heights below
    /// sea level are drawn at it unless `below_sea` (the Seafloor shown).
    pub fn from_terrarium(
        width: usize,
        height: usize,
        rgba: &[u8],
        below_sea: bool,
    ) -> Option<Self> {
        let floor = if below_sea { f32::MIN } else { SEA_LEVEL_M };
        if width != height || !width.is_power_of_two() || rgba.len() != width * height * 4 {
            return None;
        }
        let heights = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                let metres =
                    f32::from(p[0]) * 256.0 + f32::from(p[1]) + f32::from(p[2]) / 256.0 - 32768.0;
                metres.max(floor)
            })
            .collect();
        Some(Self::from_heights(width, heights))
    }

    /// A tile from heights in metres (row-major, `size` × `size`, a power of two).
    pub fn from_heights(size: usize, heights: Vec<f32>) -> Self {
        assert!(size.is_power_of_two() && heights.len() == size * size);
        // Level 0: each texel with its 3×3 neighbourhood, clamped at the tile edge.
        let at = |x: isize, y: isize| {
            let clamp = |c: isize| c.clamp(0, size as isize - 1) as usize;
            heights[clamp(y) * size + clamp(x)]
        };
        let mut level: Vec<f32> = (0..size * size)
            .map(|i| {
                let (x, y) = ((i % size) as isize, (i / size) as isize);
                let mut m = f32::MIN;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        m = m.max(at(x + dx, y + dy));
                    }
                }
                m
            })
            .collect();
        let mut maxima = Vec::with_capacity(size.trailing_zeros() as usize + 1);
        let mut side = size;
        loop {
            let next_side = side / 2;
            let next = (next_side > 0).then(|| {
                (0..next_side * next_side)
                    .map(|i| {
                        let (x, y) = (2 * (i % next_side), 2 * (i / next_side));
                        level[y * side + x]
                            .max(level[y * side + x + 1])
                            .max(level[(y + 1) * side + x])
                            .max(level[(y + 1) * side + x + 1])
                    })
                    .collect::<Vec<f32>>()
            });
            if side < size {
                maxima.push(level);
            }
            match next {
                Some(next) => {
                    level = next;
                    side = next_side;
                }
                None => break,
            }
        }
        Self {
            size,
            heights,
            maxima,
        }
    }

    /// Texels per side.
    pub fn size(&self) -> usize {
        self.size
    }
    /// The height samples (metres), row by row, `size` × `size`.
    pub fn heights(&self) -> &[f32] {
        &self.heights
    }
    /// The coarsest level: one block for the whole tile.
    pub fn top_level(&self) -> usize {
        self.maxima.len()
    }
    /// The highest point of the tile, in metres.
    pub fn max_m(&self) -> f32 {
        self.block_max_m(self.top_level(), 0, 0)
    }
    /// The highest bilinear height inside block `(bx, by)` of `level` (blocks of
    /// `2^level` texels), in metres.
    #[inline]
    pub fn block_max_m(&self, level: usize, bx: usize, by: usize) -> f32 {
        let side = self.size >> level;
        let (bx, by) = (bx.min(side - 1), by.min(side - 1));
        if level == 0 {
            return self.texel_max_m(bx, by);
        }
        self.maxima[level - 1][by * side + bx]
    }
    /// The most of a texel and its neighbours, clamped at the tile's edge.
    #[inline]
    fn texel_max_m(&self, x: usize, y: usize) -> f32 {
        let last = self.size - 1;
        let (left, right) = (x.saturating_sub(1), (x + 1).min(last));
        let row = |y: usize| {
            let row = &self.heights[y * self.size..][..self.size];
            row[left].max(row[x]).max(row[right])
        };
        row(y.saturating_sub(1))
            .max(row(y))
            .max(row((y + 1).min(last)))
    }
    /// Bilinear height at texel coordinates `(x, y)` (texel centres at `i + 0.5`).
    #[inline]
    pub fn height_m(&self, x: f64, y: f64) -> f32 {
        let last = self.size - 1;
        let x = (x - 0.5).clamp(0.0, last as f64);
        let y = (y - 0.5).clamp(0.0, last as f64);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(last), (y0 + 1).min(last));
        let (fx, fy) = ((x - x0 as f64) as f32, (y - y0 as f64) as f32);
        let h = |xx: usize, yy: usize| self.heights[yy * self.size + xx];
        let top = h(x0, y0) + (h(x1, y0) - h(x0, y0)) * fx;
        let bottom = h(x0, y1) + (h(x1, y1) - h(x0, y1)) * fx;
        top + (bottom - top) * fy
    }
    /// Height differences across `(x, y)` two texels apart, for shading: east minus
    /// west and north minus south of bilinear heights (metres). The same as four
    /// `height_m` calls inside the tile, with the cell shared.
    pub fn slopes_m(&self, x: f64, y: f64) -> (f32, f32) {
        let last = self.size as isize - 1;
        let (x, y) = (x - 0.5, y - 0.5);
        let (cell_x, cell_y) = (x.floor(), y.floor());
        let (fx, fy) = ((x - cell_x) as f32, (y - cell_y) as f32);
        let (x0, y0) = (cell_x as isize, cell_y as isize);
        let at = |xx: isize, yy: isize| {
            self.heights[yy.clamp(0, last) as usize * self.size + xx.clamp(0, last) as usize]
        };
        let bilinear = |cx: isize, cy: isize| {
            let top = at(cx, cy) + (at(cx + 1, cy) - at(cx, cy)) * fx;
            let bottom = at(cx, cy + 1) + (at(cx + 1, cy + 1) - at(cx, cy + 1)) * fx;
            top + (bottom - top) * fy
        };
        (
            bilinear(x0 + 1, y0) - bilinear(x0 - 1, y0),
            bilinear(x0, y0 - 1) - bilinear(x0, y0 + 1),
        )
    }
    /// Memory held, for the cache budget.
    pub fn bytes(&self) -> usize {
        (self.heights.len() + self.maxima.iter().map(Vec::len).sum::<usize>())
            * std::mem::size_of::<f32>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slopes_match_four_bilinear_samples_inside_the_tile() {
        let size = 16;
        let heights = (0..size * size)
            .map(|i| ((i % size) as f32 * 7.0 + (i / size) as f32 * 3.0).sin() * 100.0)
            .collect();
        let tile = Elevation::from_heights(size, heights);
        for (x, y) in [(3.2, 4.7), (8.5, 8.5), (5.9, 11.1)] {
            let (east, north) = tile.slopes_m(x, y);
            let want_east = tile.height_m(x + 1.0, y) - tile.height_m(x - 1.0, y);
            let want_north = tile.height_m(x, y - 1.0) - tile.height_m(x, y + 1.0);
            assert!((east - want_east).abs() < 1e-3, "{east} vs {want_east}");
            assert!((north - want_north).abs() < 1e-3, "{north} vs {want_north}");
        }
    }

    #[test]
    fn block_maxima_bound_every_bilinear_sample_inside_the_block() {
        let size = 16;
        let heights: Vec<f32> = (0..size * size)
            .map(|i| (((i * 7919) % 101) as f32) * 10.0)
            .collect();
        let tile = Elevation::from_heights(size, heights);
        assert_eq!(tile.top_level(), 4);
        for level in 0..=tile.top_level() {
            let block = 1 << level;
            for step in 0..400 {
                let x = (step % 20) as f64 * size as f64 / 20.0 + 0.013;
                let y = (step / 20) as f64 * size as f64 / 20.0 + 0.007;
                let (bx, by) = (x as usize / block, y as usize / block);
                assert!(tile.height_m(x, y) <= tile.block_max_m(level, bx, by) + 1e-3);
            }
        }
        assert_eq!(tile.max_m(), 1000.0);
        // The heights and a third of them on top: no second grid as large as the first.
        assert!(tile.bytes() < size * size * 4 * 11 / 8, "{}", tile.bytes());
    }

    #[test]
    fn terrarium_decodes_metres_and_floors_the_sea() {
        // 1000 m = [131, 232, 0]; -50 m = [127, 206, 0].
        let mut rgba = Vec::new();
        for _ in 0..2 {
            rgba.extend_from_slice(&[131, 232, 0, 255, 127, 206, 0, 255]);
        }
        let tile = Elevation::from_terrarium(2, 2, &rgba, false).unwrap();
        assert_eq!(tile.height_m(0.5, 0.5), 1000.0);
        assert_eq!(tile.height_m(1.5, 0.5), 0.0);
        assert!(Elevation::from_terrarium(3, 3, &[0; 36], false).is_none());
    }
}
