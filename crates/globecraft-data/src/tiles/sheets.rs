//! Terrain kept as cloud-optimised GeoTIFF sheets on a national grid, read for a map
//! tile by projecting its pixels onto the sheets: LINZ's New Zealand 1 m DEM and DSM
//! (NZ Topo50 sheets in NZTM2000, LERC tiles on a public S3 bucket).
use super::cog::{self, Cog};
use super::regional::SIDE;
use serde::Deserialize;
use std::sync::Arc;

/// The grid a source's sheets lie on.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SheetGrid {
    /// NZ Topo50: sheets 24 km east–west by 36 km north–south in NZTM2000, named by
    /// a row of two letters (no I or O) and a two-digit column (`BX24`).
    NzTopo50,
}

/// NZ Topo50's west edge of column 00 and north edge of row AA (NZTM metres).
const TOPO50_WEST_M: f64 = 988_000.0;
const TOPO50_NORTH_M: f64 = 6_810_000.0;
const TOPO50_WIDTH_M: f64 = 24_000.0;
const TOPO50_HEIGHT_M: f64 = 36_000.0;
/// The letters of Topo50's rows.
const TOPO50_LETTERS: &[u8; 24] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";

/// Lattice points per tile side where the projection is computed exactly; the pixels
/// between are interpolated (millimetres off at zoom 12, where the lattice is 300 m).
const LATTICE: usize = 33;
/// Internal tiles read at once for one map tile.
const PARALLEL_TILE_READS: usize = 6;

/// NZTM2000: transverse Mercator on GRS80, central meridian 173° E, scale 0.9996,
/// false easting 1,600,000 m and northing 10,000,000 m.
const GRS80_A_M: f64 = 6_378_137.0;
const GRS80_F: f64 = 1.0 / 298.257_222_101;
const NZTM_LON0_DEG: f64 = 173.0;
const NZTM_K0: f64 = 0.9996;
const NZTM_FALSE_EASTING_M: f64 = 1_600_000.0;
const NZTM_FALSE_NORTHING_M: f64 = 10_000_000.0;

/// (`lat`, `lon`) in NZTM2000 (easting, northing): Krüger's series to the fourth order
/// of n, well under a millimetre across New Zealand.
pub fn nztm(lat: f64, lon: f64) -> (f64, f64) {
    let n = GRS80_F / (2.0 - GRS80_F);
    let (n2, n3, n4) = (n * n, n * n * n, n * n * n * n);
    let a = GRS80_A_M / (1.0 + n) * (1.0 + n2 / 4.0 + n4 / 64.0);
    let alpha = [
        n / 2.0 - 2.0 * n2 / 3.0 + 5.0 * n3 / 16.0 + 41.0 * n4 / 180.0,
        13.0 * n2 / 48.0 - 3.0 * n3 / 5.0 + 557.0 * n4 / 1440.0,
        61.0 * n3 / 240.0 - 103.0 * n4 / 140.0,
        49_561.0 * n4 / 161_280.0,
    ];
    let phi = lat.to_radians();
    let dlambda = (lon - NZTM_LON0_DEG).to_radians();
    let e2n = 2.0 * n.sqrt() / (1.0 + n);
    let t = (phi.sin().atanh() - e2n * (e2n * phi.sin()).atanh()).sinh();
    let xi0 = t.atan2(dlambda.cos());
    let eta0 = (dlambda.sin() / (1.0 + t * t).sqrt()).atanh();
    let (mut xi, mut eta) = (xi0, eta0);
    for (j, a_j) in alpha.iter().enumerate() {
        let k = 2.0 * (j + 1) as f64;
        xi += a_j * (k * xi0).sin() * (k * eta0).cosh();
        eta += a_j * (k * xi0).cos() * (k * eta0).sinh();
    }
    (
        NZTM_FALSE_EASTING_M + NZTM_K0 * a * eta,
        NZTM_FALSE_NORTHING_M + NZTM_K0 * a * xi,
    )
}

/// A sheet of the grid: its row and column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Sheet {
    row: i32,
    column: i32,
}

impl Sheet {
    fn at(grid: SheetGrid, (e, n): (f64, f64)) -> Self {
        match grid {
            SheetGrid::NzTopo50 => Self {
                row: ((TOPO50_NORTH_M - n) / TOPO50_HEIGHT_M).floor() as i32,
                column: ((e - TOPO50_WEST_M) / TOPO50_WIDTH_M).floor() as i32,
            },
        }
    }
    /// Its name, or `None` off the grid.
    fn name(self, grid: SheetGrid) -> Option<String> {
        match grid {
            SheetGrid::NzTopo50 => {
                let letters = TOPO50_LETTERS.len() as i32;
                if !(0..letters * letters).contains(&self.row) || !(0..100).contains(&self.column) {
                    return None;
                }
                Some(format!(
                    "{}{}{:02}",
                    TOPO50_LETTERS[(self.row / letters) as usize] as char,
                    TOPO50_LETTERS[(self.row % letters) as usize] as char,
                    self.column
                ))
            }
        }
    }
}

/// Map pixels' places in the grid's coordinates, `SIDE` × `SIDE`, row by row.
fn places(grid: SheetGrid, (z, x, y): (u8, u32, u32)) -> Vec<(f64, f64)> {
    let project = |lat: f64, lon: f64| match grid {
        SheetGrid::NzTopo50 => nztm(lat, lon),
    };
    let n = f64::from(1u32 << z) * SIDE as f64;
    let step = (SIDE - 1) as f64 / (LATTICE - 1) as f64;
    // The lattice over the pixels' centres.
    let lattice: Vec<(f64, f64)> = (0..LATTICE * LATTICE)
        .map(|i| {
            let (col, row) = ((i % LATTICE) as f64 * step, (i / LATTICE) as f64 * step);
            let (u, v) = (
                (f64::from(x) * SIDE as f64 + col + 0.5) / n,
                (f64::from(y) * SIDE as f64 + row + 0.5) / n,
            );
            let lon = u * 360.0 - 180.0;
            let lat = (std::f64::consts::PI * (1.0 - 2.0 * v))
                .sinh()
                .atan()
                .to_degrees();
            project(lat, lon)
        })
        .collect();
    let mut out = Vec::with_capacity(SIDE * SIDE);
    for row in 0..SIDE {
        let fy = row as f64 / step;
        let y0 = (fy.floor() as usize).min(LATTICE - 2);
        let ty = fy - y0 as f64;
        for col in 0..SIDE {
            let fx = col as f64 / step;
            let x0 = (fx.floor() as usize).min(LATTICE - 2);
            let tx = fx - x0 as f64;
            let at = |dx: usize, dy: usize| lattice[(y0 + dy) * LATTICE + x0 + dx];
            let lerp = |a: (f64, f64), b: (f64, f64), t: f64| {
                (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
            };
            let top = lerp(at(0, 0), at(1, 0), tx);
            let bottom = lerp(at(0, 1), at(1, 1), tx);
            out.push(lerp(top, bottom, ty));
        }
    }
    out
}

/// The level of `cog` to read for map texels `texel_m` wide: the coarsest whose pixels
/// are no wider.
fn level_for(cog: &Cog, texel_m: f64) -> usize {
    cog.levels
        .iter()
        .rposition(|level| level.pixel <= texel_m)
        .unwrap_or(0)
}

/// Heights for map tile `z/x/y` from the sheets at `template` (`{sheet}` is a sheet's
/// name): `SIDE` × `SIDE`, NaN where no sheet has any.
pub(super) async fn heights(
    client: &reqwest::Client,
    template: &str,
    grid: SheetGrid,
    (z, x, y): (u8, u32, u32),
) -> Result<Vec<f32>, crate::Error> {
    let places = crate::cpu::run(crate::cpu::Service::Tiles, move || {
        Ok(places(grid, (z, x, y)))
    })
    .await?;
    let texel_m = super::regional::texel_m(z, y);
    // The sheets the tile's pixels fall on.
    let mut sheets: Vec<Sheet> = Vec::new();
    for &place in &places {
        let sheet = Sheet::at(grid, place);
        if !sheets.contains(&sheet) {
            sheets.push(sheet);
        }
    }
    let places = Arc::new(places);
    let mut out = vec![f32::NAN; SIDE * SIDE];
    for sheet in sheets {
        let Some(name) = sheet.name(grid) else {
            continue;
        };
        let url = template.replace("{sheet}", &name);
        let Some(cog) = cog::header(client, &url).await? else {
            continue; // No sheet there (sea, or not flown).
        };
        let level = level_for(&cog, texel_m);
        let read = read_level(client, &url, &cog, level, grid, sheet, &places).await?;
        let cog = cog.clone();
        let places = places.clone();
        let laid = crate::cpu::run(crate::cpu::Service::Tiles, move || {
            Ok(sample(&cog, level, &read, grid, sheet, &places))
        })
        .await?;
        for (height, sampled) in out.iter_mut().zip(laid) {
            if !sampled.is_nan() {
                *height = sampled;
            }
        }
    }
    Ok(out)
}

/// A level's internal tiles that were read: by index.
type ReadTiles = std::collections::HashMap<usize, Vec<f32>>;

/// The pixel of `level` a place falls on, in fractional pixels from the west and north
/// edges, pixel centres at whole numbers.
fn pixel_of(cog: &Cog, level: usize, (e, n): (f64, f64)) -> (f64, f64) {
    let pixel = cog.levels[level].pixel;
    ((e - cog.west) / pixel - 0.5, (cog.north - n) / pixel - 0.5)
}

/// Reads the internal tiles of `level` that the places on `sheet` need.
async fn read_level(
    client: &reqwest::Client,
    url: &str,
    cog: &Arc<Cog>,
    level: usize,
    grid: SheetGrid,
    sheet: Sheet,
    places: &[(f64, f64)],
) -> Result<ReadTiles, crate::Error> {
    let at = &cog.levels[level];
    let (across, down) = (at.tiles_across(), at.height.div_ceil(at.tile_height));
    let mut wanted: Vec<usize> = Vec::new();
    for &place in places {
        if Sheet::at(grid, place) != sheet {
            continue;
        }
        let (px, py) = pixel_of(cog, level, place);
        // The four pixels a bilinear read takes.
        for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let (cx, cy) = (
                (px.floor() + dx).clamp(0.0, f64::from(at.width - 1)) as u32,
                (py.floor() + dy).clamp(0.0, f64::from(at.height - 1)) as u32,
            );
            let (tx, ty) = (cx / at.tile_width, cy / at.tile_height);
            if tx < across && ty < down {
                let index = (ty * across + tx) as usize;
                if !wanted.contains(&index) {
                    wanted.push(index);
                }
            }
        }
    }
    let mut read = ReadTiles::new();
    for batch in wanted.chunks(PARALLEL_TILE_READS) {
        let mut jobs = tokio::task::JoinSet::new();
        for &index in batch {
            let (client, url, cog) = (client.clone(), url.to_owned(), cog.clone());
            jobs.spawn(async move { (index, cog::tile(&client, &url, &cog, level, index).await) });
        }
        while let Some(done) = jobs.join_next().await {
            let (index, heights) = done.map_err(|error| crate::Error::msg(error.to_string()))?;
            read.insert(index, heights?);
        }
    }
    Ok(read)
}

/// The heights at the places on `sheet` (NaN elsewhere): bilinear between the four
/// pixels round each, or the nearest of them that has one where some have none.
fn sample(
    cog: &Cog,
    level: usize,
    read: &ReadTiles,
    grid: SheetGrid,
    sheet: Sheet,
    places: &[(f64, f64)],
) -> Vec<f32> {
    let at = &cog.levels[level];
    let across = at.tiles_across();
    let height_at = |cx: u32, cy: u32| -> f32 {
        let (tx, ty) = (cx / at.tile_width, cy / at.tile_height);
        read.get(&((ty * across + tx) as usize))
            .map_or(f32::NAN, |tile| {
                let (ix, iy) = (cx % at.tile_width, cy % at.tile_height);
                tile[(iy * at.tile_width + ix) as usize]
            })
    };
    places
        .iter()
        .map(|&place| {
            if Sheet::at(grid, place) != sheet {
                return f32::NAN;
            }
            let (px, py) = pixel_of(cog, level, place);
            let clamp = |v: f64, max: u32| v.clamp(0.0, f64::from(max - 1)) as u32;
            let (x0, y0) = (clamp(px.floor(), at.width), clamp(py.floor(), at.height));
            let (x1, y1) = (
                clamp(px.floor() + 1.0, at.width),
                clamp(py.floor() + 1.0, at.height),
            );
            let (tx, ty) = (
                (px - px.floor()).clamp(0.0, 1.0) as f32,
                (py - py.floor()).clamp(0.0, 1.0) as f32,
            );
            let corners = [
                (height_at(x0, y0), (1.0 - tx) * (1.0 - ty)),
                (height_at(x1, y0), tx * (1.0 - ty)),
                (height_at(x0, y1), (1.0 - tx) * ty),
                (height_at(x1, y1), tx * ty),
            ];
            if corners.iter().all(|(h, _)| !h.is_nan()) {
                corners.iter().map(|(h, w)| h * w).sum()
            } else {
                corners
                    .iter()
                    .filter(|(h, _)| !h.is_nan())
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map_or(f32::NAN, |(h, _)| *h)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Live check (`cargo test -p globecraft-data live_linz -- --ignored --nocapture`):
    /// LINZ's sheets answer heights over Wellington and Aoraki at zooms 12 to 17.
    #[test]
    #[ignore = "asks public map services"]
    fn live_linz_sheets_answer_heights() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let template = "https://nz-elevation.s3-ap-southeast-2.amazonaws.com/new-zealand/new-zealand/dem_1m/2193/{sheet}.tiff";
        // (place, lat, lon, zoom, lowest and highest heights expected)
        for (place, lat, lon, z, low, high) in [
            (
                "Wellington",
                -41.2865f64,
                174.7762f64,
                17u8,
                -5.0f32,
                120.0f32,
            ),
            ("Wellington", -41.2865, 174.7762, 14, -5.0, 500.0),
            ("Aoraki", -43.595, 170.142, 14, 500.0, 3_800.0),
            ("Aoraki", -43.595, 170.142, 12, 0.0, 3_800.0),
        ] {
            let n = f64::from(1u32 << z);
            let x = ((lon + 180.0) / 360.0 * n) as u32;
            let y =
                ((1.0 - lat.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * n) as u32;
            let started = std::time::Instant::now();
            let heights = runtime
                .block_on(async {
                    let client = crate::http::client(crate::http::Policy::RegionalTerrain)?;
                    heights(&client, template, SheetGrid::NzTopo50, (z, x, y)).await
                })
                .unwrap_or_else(|error| panic!("{place} z{z}: {error}"));
            let valid: Vec<f32> = heights.iter().copied().filter(|h| !h.is_nan()).collect();
            let (min, max) = valid
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), &h| (a.min(h), b.max(h)));
            println!(
                "{place} z{z}: {} of {} with heights, {min:.1} to {max:.1} m in {:.1} s",
                valid.len(),
                heights.len(),
                started.elapsed().as_secs_f64()
            );
            assert!(valid.len() > heights.len() / 4, "{place} z{z}");
            assert!(min >= low && max <= high, "{place} z{z}: {min} {max}");
        }
    }

    #[test]
    fn nztm_agrees_with_proj() {
        // PROJ 9 (pyproj, EPSG:4326 → EPSG:2193), 10 Dec 2026.
        for ((lon, lat), (e, n)) in [
            ((174.7762, -41.2865), (1_748_735.553_1, 5_427_916.478_9)),
            ((172.0, -34.2), (1_507_867.422_9, 6_215_216.110_5)),
            ((166.5, -46.9), (1_104_983.479_8, 4_785_403.427_7)),
            ((178.5, -37.6), (2_085_688.058_8, 5_824_316.105_4)),
            ((173.0, -40.0), (1_600_000.0, 5_572_242.781_4)),
        ] {
            let (east, north) = nztm(lat, lon);
            assert!(
                (east - e).abs() < 0.001 && (north - n).abs() < 0.001,
                "{east} {north}"
            );
        }
    }

    #[test]
    fn places_find_their_topo50_sheets() {
        // The sheets' corners as LINZ's GeoTIFFs give them (10 Dec 2026).
        for (name, west, north) in [
            ("AS21", 1_492_000.0, 6_234_000.0),
            ("AT24", 1_564_000.0, 6_198_000.0),
            ("BX24", 1_564_000.0, 5_190_000.0),
            ("CJ10", 1_228_000.0, 4_794_000.0),
        ] {
            let inside = Sheet::at(SheetGrid::NzTopo50, (west + 10.0, north - 10.0));
            assert_eq!(inside.name(SheetGrid::NzTopo50).as_deref(), Some(name));
            let beyond = Sheet::at(SheetGrid::NzTopo50, (west - 10.0, north + 10.0));
            assert_ne!(beyond.name(SheetGrid::NzTopo50).as_deref(), Some(name));
        }
        assert_eq!(Sheet { row: -1, column: 3 }.name(SheetGrid::NzTopo50), None);
    }

    #[test]
    fn a_tile_s_places_follow_the_projection_between_the_lattice_points() {
        // Wellington at zoom 15: every pixel within a millimetre of its exact place.
        let (z, x, y) = (15u8, 32_293u32, 20_518u32);
        let places = places(SheetGrid::NzTopo50, (z, x, y));
        let n = f64::from(1u32 << z) * SIDE as f64;
        for (col, row) in [(0, 0), (7, 300), (511, 511), (250, 17)] {
            let (u, v) = (
                (f64::from(x) * SIDE as f64 + col as f64 + 0.5) / n,
                (f64::from(y) * SIDE as f64 + row as f64 + 0.5) / n,
            );
            let lat = (std::f64::consts::PI * (1.0 - 2.0 * v))
                .sinh()
                .atan()
                .to_degrees();
            let (e, nn) = nztm(lat, u * 360.0 - 180.0);
            let (pe, pn) = places[row * SIDE + col];
            assert!((pe - e).abs() < 0.001 && (pn - nn).abs() < 0.001);
        }
    }

    #[test]
    fn the_coarsest_level_no_wider_than_the_texels_is_read() {
        let level = |pixel: f64| cog::test_level(pixel);
        let cog = Cog {
            levels: vec![level(1.0), level(2.0), level(4.0), level(8.0)],
            west: 0.0,
            north: 0.0,
            nodata: None,
        };
        assert_eq!(level_for(&cog, 0.5), 0);
        assert_eq!(level_for(&cog, 1.9), 0);
        assert_eq!(level_for(&cog, 3.0), 1);
        assert_eq!(level_for(&cog, 100.0), 3);
    }

    #[test]
    fn heights_are_bilinear_and_fall_back_to_the_nearest_where_some_are_missing() {
        // One 4 × 4 tile of a 4 × 4 sheet with 1 m pixels at the grid's AA00.
        let mut level = cog::test_level(1.0);
        (
            level.width,
            level.height,
            level.tile_width,
            level.tile_height,
        ) = (4, 4, 4, 4);
        let cog = Cog {
            levels: vec![level],
            west: TOPO50_WEST_M,
            north: TOPO50_NORTH_M,
            nodata: None,
        };
        let mut tile: Vec<f32> = (0..16).map(|i| i as f32).collect();
        tile[15] = f32::NAN;
        let read = ReadTiles::from([(0, tile)]);
        let sheet = Sheet { row: 0, column: 0 };
        let place = |px: f64, py: f64| (TOPO50_WEST_M + px + 0.5, TOPO50_NORTH_M - py - 0.5);
        let heights = sample(
            &cog,
            0,
            &read,
            SheetGrid::NzTopo50,
            sheet,
            &[place(0.5, 0.5), place(2.2, 2.6), place(-30.0, 0.0)],
        );
        // Between 0, 1, 4 and 5: 2.5.
        assert!((heights[0] - 2.5).abs() < 1e-5, "{}", heights[0]);
        // Next to the missing corner (15): the nearest with a height, 14.
        assert_eq!(heights[1], 14.0);
        // Off the sheet.
        assert!(heights[2].is_nan());
    }
}
