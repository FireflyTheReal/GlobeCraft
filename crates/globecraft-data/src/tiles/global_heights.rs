//! A coarse height map of the whole Earth, both poles included: NOAA's ETOPO 2022
//! (public domain, the ice's surface), every fifth minute of its 60″ grid, about 9 km
//! a cell. It is asked for once, from NOAA's ERDDAP (37 MB), the first time elevation
//! tiles are, and kept in the cache folder as 16-bit metres (18 MB). Offline, it
//! stands in for the coarse elevation tiles, so the relief shows without a network
//! (Julien, 12 Dec 2026). It is also the source meant for the relief past Web
//! Mercator's 85.05° and for the LiDAR view from afar (not drawn yet).
use globecraft_core::body::Body;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, RwLock};

/// NOAA's ERDDAP at PIFSC, every fifth row and column (checked 2026-12-13).
pub(crate) const URL: &str = "https://oceanwatch.pifsc.noaa.gov/erddap/griddap/ETOPO_2022_v1_60s.nc?z%5B0:5:10799%5D%5B0:5:21599%5D";
const FILE: &str = "etopo-2022-5min.i16";
/// The grid kept: rows from the south, columns eastward from Greenwich (ERDDAP's
/// ETOPO longitudes run 0–360°; read as from 180° W, every height lay half the
/// globe away until 2026-12-13), every fifth of the 60″ grid's, whose first cell
/// centres lie half a minute north of 90° S and east of Greenwich.
const ROWS: usize = 2_160;
const COLS: usize = 4_320;
const CELL_DEG: f64 = 5.0 / 60.0;
const FIRST_CENTRE_INSET_DEG: f64 = 0.5 / 60.0;
/// The download, at most.
const MAX_DOWNLOAD_BYTES: u64 = 48 << 20;
/// Tiles are made from it up to this level (its cells are about 9 km; level 6 is
/// about 2.4 km a texel at the equator for 256 texels).
pub(super) const MAX_ZOOM: u8 = 6;

static GRID: RwLock<Option<Arc<Grid>>> = RwLock::new(None);
static STARTED: AtomicBool = AtomicBool::new(false);

/// The other worlds' grids, and those asked for.
static WORLD_GRIDS: LazyLock<RwLock<HashMap<Body, Arc<Grid>>>> = LazyLock::new(Default::default);
static WORLDS_ASKED: LazyLock<Mutex<HashSet<Body>>> = LazyLock::new(Default::default);

/// Heights in metres, `ROWS` × `COLS`, rows from the south.
pub struct Grid {
    heights: Vec<i16>,
    /// The world's size against the Earth's: heights are told divided by it.
    scale: f32,
}

impl Grid {
    /// The height at (`lat`, `lon`), bilinear between the cells' centres; the
    /// longitude wraps, the latitude holds at the first and last rows.
    pub fn height_m(&self, lat: f64, lon: f64) -> f32 {
        let row = ((lat + 90.0 - FIRST_CENTRE_INSET_DEG) / CELL_DEG).clamp(0.0, (ROWS - 1) as f64);
        let col = ((lon - FIRST_CENTRE_INSET_DEG) / CELL_DEG).rem_euclid(COLS as f64);
        let (r0, c0) = (row.floor() as usize, col.floor() as usize);
        let (fr, fc) = ((row - r0 as f64) as f32, (col - c0 as f64) as f32);
        // `rem_euclid` of a hair below zero rounds up to the column count itself.
        let c0 = c0 % COLS;
        let (r1, c1) = ((r0 + 1).min(ROWS - 1), (c0 + 1) % COLS);
        let at = |r: usize, c: usize| f32::from(self.heights[r * COLS + c]);
        let south = at(r0, c0) + (at(r0, c1) - at(r0, c0)) * fc;
        let north = at(r1, c0) + (at(r1, c1) - at(r1, c0)) * fc;
        (south + (north - south) * fr) / self.scale
    }

    /// An elevation tile's heights (`side` × `side`, rows from the north), sampled at
    /// its texels' centres; below sea level at sea level unless `below_sea`.
    pub(super) fn tile(
        &self,
        (zoom, x, y): (u8, u32, u32),
        side: usize,
        below_sea: bool,
    ) -> Vec<f32> {
        let n = f64::from(1u32 << zoom);
        let floor = if below_sea { f32::MIN } else { 0.0 };
        (0..side * side)
            .map(|i| {
                let (tx, ty) = ((i % side) as f64 + 0.5, (i / side) as f64 + 0.5);
                let mx = (f64::from(x) + tx / side as f64) / n;
                let my = (f64::from(y) + ty / side as f64) / n;
                let lon = mx * 360.0 - 180.0;
                let lat = (std::f64::consts::PI * (1.0 - 2.0 * my))
                    .sinh()
                    .atan()
                    .to_degrees();
                self.height_m(lat, lon).max(floor)
            })
            .collect()
    }

    /// Fills `heights` (an elevation tile's, `side` × `side`) past the latitude
    /// where the base source's heights end (`BASE_END_LATITUDE_DEG`) from the grid,
    /// blended in over `BASE_BLEND_DEG` before it: Mapterhorn's tiles hold zeros
    /// from there to the map's limit, a sunken band in front of the polar caps.
    /// Whether any texel changed.
    pub(super) fn fill_past_base(
        &self,
        (zoom, x, y): (u8, u32, u32),
        side: usize,
        below_sea: bool,
        heights: &mut [f32],
    ) -> bool {
        let n = f64::from(1u32 << zoom);
        let floor = if below_sea { f32::MIN } else { 0.0 };
        let start = BASE_END_LATITUDE_DEG - BASE_BLEND_DEG;
        let mut changed = false;
        for row in 0..side {
            let my = (f64::from(y) + (row as f64 + 0.5) / side as f64) / n;
            let lat = (std::f64::consts::PI * (1.0 - 2.0 * my))
                .sinh()
                .atan()
                .to_degrees();
            let past = (lat.abs() - start) / BASE_BLEND_DEG;
            if past <= 0.0 {
                continue;
            }
            let weight = past.min(1.0) as f32;
            for col in 0..side {
                let mx = (f64::from(x) + (col as f64 + 0.5) / side as f64) / n;
                let grid = self.height_m(lat, mx * 360.0 - 180.0).max(floor);
                let own = &mut heights[row * side + col];
                *own += (grid - *own) * weight;
            }
            changed = true;
        }
        changed
    }
}

/// Where the base elevation source's (Mapterhorn's) heights end, north and south:
/// its tiles hold zeros from here to the map's limit (`TILES_END_LATITUDE_DEG`).
pub const BASE_END_LATITUDE_DEG: f64 = 84.999;

/// The grid is blended in over this much latitude before `BASE_END_LATITUDE_DEG`.
const BASE_BLEND_DEG: f64 = 0.01;

/// The grid of the world shown, once it is on disk (read at the first call).
pub fn grid() -> Option<Arc<Grid>> {
    let world = globecraft_core::body::shown();
    if world != Body::Earth {
        return WORLD_GRIDS.read().ok()?.get(&world).cloned();
    }
    if let Some(grid) = GRID.read().ok().and_then(|g| g.clone()) {
        return Some(grid);
    }
    None
}

fn path() -> PathBuf {
    crate::paths::cache_dir().join(FILE)
}

/// Web Mercator's elevation tiles end at this latitude (north and south): past it
/// the map is the ground (`globecraft-render`'s polar caps draw it there).
pub const TILES_END_LATITUDE_DEG: f64 = 85.051_128_78;

/// A failed download is tried again after this long, with relief still shown.
const RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(600);

/// Starts reading the grid from disk, or downloading it while it is missing, in the
/// background: the tile asking does not wait for it.
pub(super) fn ensure() {
    let world = globecraft_core::body::shown();
    if world != Body::Earth {
        let first = (WORLDS_ASKED.lock()).is_ok_and(|mut asked| asked.insert(world));
        if first && super::worlds::has_heights(world) && !cfg!(test) {
            tokio::spawn(load_world(world));
        }
        return;
    }
    if STARTED.swap(true, Ordering::Relaxed) || cfg!(test) {
        return;
    }
    tokio::spawn(load());
}

/// As `ensure`, from outside the runtime: the LiDAR view from afar shows the map but
/// asks for no elevation tile, which would start it.
pub fn ensure_on(runtime: &tokio::runtime::Handle) {
    if STARTED.swap(true, Ordering::Relaxed) || cfg!(test) {
        return;
    }
    runtime.spawn(load());
}

/// Reads another world's grid from disk, or makes it from its map.
async fn load_world(world: Body) {
    let name = format!("world-heights-{}.i16", super::worlds::heights_folder(world));
    let path = crate::paths::cache_dir().join(name);
    let heights = match tokio::fs::read(&path).await {
        Ok(bytes) if bytes.len() == ROWS * COLS * 2 => decode_file(&bytes),
        _ => {
            let place = |row: usize, column: usize| {
                let at = |index: usize| FIRST_CENTRE_INSET_DEG + index as f64 * CELL_DEG;
                (at(row) - 90.0, at(column))
            };
            match super::worlds::coarse_heights(world, (ROWS, COLS), place).await {
                Ok(heights) => {
                    let bytes: Vec<u8> = heights.iter().flat_map(|h| h.to_le_bytes()).collect();
                    let write = move || crate::paths::write_atomic(&path, &bytes, false);
                    if let Ok(Err(error)) = tokio::task::spawn_blocking(write).await {
                        crate::log_line!("Heights of {}: not kept: {error}", world.code());
                    }
                    heights
                }
                Err(error) => {
                    crate::log_line!("Heights of {}: {error}", world.code());
                    tokio::time::sleep(RETRY_AFTER).await;
                    if let Ok(mut asked) = WORLDS_ASKED.lock() {
                        asked.remove(&world);
                    }
                    return;
                }
            }
        }
    };
    if let Ok(mut grids) = WORLD_GRIDS.write() {
        let scale = world.scale() as f32;
        grids.insert(world, Arc::new(Grid { heights, scale }));
    }
}

async fn load() {
    let path = path();
    let read = tokio::fs::read(&path).await.ok();
    let heights = match read {
        Some(bytes) if bytes.len() == ROWS * COLS * 2 => decode_file(&bytes),
        _ => match download().await {
            Ok(heights) => {
                let bytes: Vec<u8> = heights.iter().flat_map(|h| h.to_le_bytes()).collect();
                let written = tokio::task::spawn_blocking(move || {
                    crate::paths::write_atomic(&path, &bytes, false)
                })
                .await;
                if let Ok(Err(error)) = written {
                    crate::log_line!("Global heights: not kept on disk: {error}");
                }
                heights
            }
            Err(error) => {
                crate::log_line!(
                    "Global heights (ETOPO 2022): not downloaded: {error}; again in {} min",
                    RETRY_AFTER.as_secs() / 60
                );
                tokio::time::sleep(RETRY_AFTER).await;
                STARTED.store(false, Ordering::Relaxed);
                return;
            }
        },
    };
    if let Ok(mut grid) = GRID.write() {
        *grid = Some(Arc::new(Grid {
            heights,
            scale: 1.0,
        }));
    }
}

fn decode_file(bytes: &[u8]) -> Vec<i16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect()
}

async fn download() -> Result<Vec<i16>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::GlobalHeights)?;
    let bytes = crate::http::body(client.get(URL), MAX_DOWNLOAD_BYTES).await?;
    crate::cpu::run(crate::cpu::Service::Tiles, move || {
        let (shape, values) = netcdf3_variable(&bytes, "z")?;
        if shape != [ROWS, COLS] {
            return Err(crate::Error::msg(format!("ETOPO grid of {shape:?}")));
        }
        Ok(values
            .into_iter()
            .map(|v| v.round().clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16)
            .collect())
    })
    .await
}

/// Reads a NetCDF-3 header from its start.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], crate::Error> {
        let slice = self
            .bytes
            .get(self.at..self.at + n)
            .ok_or_else(|| crate::Error::msg("NetCDF: ends early"))?;
        self.at += n;
        Ok(slice)
    }

    fn word(&mut self) -> Result<usize, crate::Error> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
    }

    /// Bytes padded to four.
    fn padded(&mut self, n: usize) -> Result<&'a [u8], crate::Error> {
        let slice = self.take(n)?;
        self.take((4 - n % 4) % 4)?;
        Ok(slice)
    }

    fn name(&mut self) -> Result<String, crate::Error> {
        let n = self.word()?;
        Ok(String::from_utf8_lossy(self.padded(n)?).into_owned())
    }

    fn skip_attributes(&mut self) -> Result<(), crate::Error> {
        let _tag = self.word()?;
        for _ in 0..self.word()? {
            self.name()?;
            let size = type_size(self.word()?)?;
            let items = self.word()?;
            self.padded(items * size)?;
        }
        Ok(())
    }
}

/// Bytes per value of a NetCDF-3 type: byte, char, short, int, float, double.
fn type_size(kind: usize) -> Result<usize, crate::Error> {
    match kind {
        1 | 2 => Ok(1),
        3 => Ok(2),
        4 | 5 => Ok(4),
        6 => Ok(8),
        _ => Err(crate::Error::msg(format!("NetCDF: type {kind}"))),
    }
}

/// A variable of a classic or 64-bit-offset NetCDF-3 file (what ERDDAP sends): its
/// dimensions' lengths and its values, unpacked from big-endian numbers.
fn netcdf3_variable(bytes: &[u8], name: &str) -> Result<(Vec<usize>, Vec<f64>), crate::Error> {
    let bad = |what: &str| crate::Error::msg(format!("NetCDF: {what}"));
    let mut r = Reader { bytes, at: 0 };
    let magic = r.take(4)?;
    if &magic[..3] != b"CDF" || !matches!(magic[3], 1 | 2) {
        return Err(bad("not a classic file"));
    }
    let wide = magic[3] == 2;
    // The record count, then the dimensions.
    r.word()?;
    let _tag = r.word()?;
    let mut dims = Vec::new();
    for _ in 0..r.word()? {
        r.name()?;
        dims.push(r.word()?);
    }
    r.skip_attributes()?;
    let _tag = r.word()?;
    for _ in 0..r.word()? {
        let var = r.name()?;
        let mut shape = Vec::new();
        for _ in 0..r.word()? {
            let id = r.word()?;
            shape.push(*dims.get(id).ok_or_else(|| bad("dimension"))?);
        }
        r.skip_attributes()?;
        let kind = r.word()?;
        let _vsize = r.word()?;
        let begin = if wide {
            let b = r.take(8)?;
            u64::from_be_bytes(b.try_into().map_err(|_| bad("offset"))?) as usize
        } else {
            r.word()?
        };
        if var != name {
            continue;
        }
        let size = type_size(kind)?;
        let n: usize = shape.iter().product();
        let data = bytes
            .get(begin..begin + n * size)
            .ok_or_else(|| bad("data ends early"))?;
        let values = data
            .chunks_exact(size)
            .map(|b| match kind {
                3 => f64::from(i16::from_be_bytes([b[0], b[1]])),
                4 => f64::from(i32::from_be_bytes([b[0], b[1], b[2], b[3]])),
                5 => f64::from(f32::from_be_bytes([b[0], b[1], b[2], b[3]])),
                6 => f64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]),
                _ => f64::from(b[0] as i8),
            })
            .collect();
        return Ok((shape, values));
    }
    Err(bad("no such variable"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small classic NetCDF file as ERDDAP writes one: two dimensions, a global and
    /// a variable attribute, and float heights.
    fn netcdf(rows: usize, cols: usize, values: &[f32]) -> Vec<u8> {
        let mut out = b"CDF\x01".to_vec();
        let word = |out: &mut Vec<u8>, v: usize| out.extend((v as u32).to_be_bytes());
        let text = |out: &mut Vec<u8>, s: &str| {
            out.extend((s.len() as u32).to_be_bytes());
            out.extend(s.as_bytes());
            out.extend(std::iter::repeat_n(0, (4 - s.len() % 4) % 4));
        };
        word(&mut out, 0);
        word(&mut out, 0x0A);
        word(&mut out, 2);
        text(&mut out, "latitude");
        word(&mut out, rows);
        text(&mut out, "longitude");
        word(&mut out, cols);
        // One global attribute: title = "ETOPO".
        word(&mut out, 0x0C);
        word(&mut out, 1);
        text(&mut out, "title");
        word(&mut out, 2);
        word(&mut out, 5);
        out.extend(b"ETOPO\0\0\0");
        word(&mut out, 0x0B);
        word(&mut out, 1);
        text(&mut out, "z");
        word(&mut out, 2);
        word(&mut out, 0);
        word(&mut out, 1);
        // One variable attribute: units = "m".
        word(&mut out, 0x0C);
        word(&mut out, 1);
        text(&mut out, "units");
        word(&mut out, 2);
        word(&mut out, 1);
        out.extend(b"m\0\0\0");
        word(&mut out, 5);
        word(&mut out, values.len() * 4);
        let begin = out.len() + 4;
        word(&mut out, begin);
        for v in values {
            out.extend(v.to_be_bytes());
        }
        out
    }

    #[test]
    fn erddap_netcdf_is_read() {
        let file = netcdf(2, 3, &[1.0, 2.0, 3.0, -4.5, 5.0, 6.0]);
        let (shape, values) = netcdf3_variable(&file, "z").unwrap();
        assert_eq!(shape, [2, 3]);
        assert_eq!(values, [1.0, 2.0, 3.0, -4.5, 5.0, 6.0]);
        assert!(netcdf3_variable(&file, "missing").is_err());
        assert!(netcdf3_variable(b"HDF5", "z").is_err());
    }

    #[test]
    fn heights_are_bilinear_and_wrap_round_the_earth() {
        // Rows from the south: everything 100 m, a 1,000 m cell at the equator's
        // first column and the pole's last row at 3,000 m.
        let mut heights = vec![100i16; ROWS * COLS];
        heights[(ROWS / 2) * COLS] = 1_000;
        for c in 0..COLS {
            heights[(ROWS - 1) * COLS + c] = 3_000;
        }
        let grid = Grid {
            heights,
            scale: 1.0,
        };
        let cell = CELL_DEG;
        // The cell's centre (just east of Greenwich), and halfway to its western
        // neighbour, the last column, across 0°.
        let (lat, lon) = (
            -90.0 + FIRST_CENTRE_INSET_DEG + (ROWS / 2) as f64 * cell,
            FIRST_CENTRE_INSET_DEG,
        );
        assert!((grid.height_m(lat, lon) - 1_000.0).abs() < 1.0);
        assert!((grid.height_m(lat, lon - cell / 2.0) - 550.0).abs() < 1.0);
        // Half the globe away it is not.
        assert!((grid.height_m(lat, lon - 180.0) - 100.0).abs() < 1.0);
        // The North Pole itself reads the last row.
        assert!((grid.height_m(90.0, 10.0) - 3_000.0).abs() < 1.0);
        // The zoom-1 tile east of Greenwich and north of the equator has the 1,000 m
        // cell in its bottom-left texel, which sits on the equator's first column.
        let side = COLS;
        let tile = grid.tile((1, 1, 0), side, false);
        assert!(
            tile[(side - 1) * side] > 500.0,
            "{}",
            tile[(side - 1) * side]
        );
        assert!(tile.iter().filter(|&&h| h > 150.0).count() <= 4);
        // Sea floor is lifted to sea level unless asked for.
        let deep = Grid {
            heights: vec![-4_000i16; ROWS * COLS],
            scale: 1.0,
        };
        assert_eq!(deep.tile((0, 0, 0), 2, false), vec![0.0; 4]);
        assert_eq!(deep.tile((0, 0, 0), 2, true), vec![-4_000.0; 4]);
    }

    #[test]
    fn the_band_past_the_base_source_is_filled_from_the_grid() {
        // Antarctica's plateau at 3000 m; the base tile's zeros past 85° S rise to it,
        // the rows before stay as they were.
        let grid = Grid {
            heights: vec![3_000i16; ROWS * COLS],
            scale: 1.0,
        };
        let (zoom, side) = (8u8, 512usize);
        let (x, y) = (199u32, 255u32);
        let lat = |row: usize| {
            let my = (f64::from(y) + (row as f64 + 0.5) / side as f64) / 256.0;
            (std::f64::consts::PI * (1.0 - 2.0 * my))
                .sinh()
                .atan()
                .to_degrees()
        };
        let mut heights: Vec<f32> = (0..side * side)
            .map(|i| if lat(i / side) < -85.0 { 0.0 } else { 2_500.0 })
            .collect();
        assert!(grid.fill_past_base((zoom, x, y), side, false, &mut heights));
        for row in [0, 100, 250] {
            assert_eq!(heights[row * side], 2_500.0, "row {row} at {}", lat(row));
        }
        for row in [300, 400, 511] {
            assert!((heights[row * side + 7] - 3_000.0).abs() < 1.0, "row {row}");
        }
        // Tiles short of the band are left alone.
        let mut north = vec![1.0f32; side * side];
        assert!(!grid.fill_past_base((zoom, x, 100), side, false, &mut north));
    }
}
