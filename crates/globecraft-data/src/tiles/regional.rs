//! Regional terrain (`docs/research/ELEVATION_SOURCES.md`, "Integration plan"):
//! national LiDAR terrain models laid over Mapterhorn's elevation tiles where they
//! cover them. Each is a `regional_elevation` source in `sources.json`, asked for one
//! tile's box in Web Mercator at the base tiles' 512 pixels, so its texels sit where
//! Mapterhorn's do and nothing is reprojected here. Its heights win where it has
//! them, fading in over `FEATHER_TEXELS` from the edge of its data; later sources in
//! the file win over earlier ones. Everything that reads elevation (the relief, the
//! cursor height, the ruler, picking, overlays raised onto the ground) sees the merged
//! tile under the base source's key.
//!
//! Answers are kept on disk as lossless Terrarium WebP with no-data transparent (a
//! fraction of a float GeoTIFF's size), under each source's own folder.

use super::{
    Elevation, Provider, SourceKind,
    disk::{DiskCache, Validity, now_secs},
    make_key,
};
use std::sync::{
    LazyLock,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

/// Texels per side regional models are asked for and merged at: Mapterhorn's.
pub(super) const SIDE: usize = 512;
/// Texels over which a regional model fades in from the edge of its data (the plan's
/// 32 to 64 pixels), so a coverage edge shows no step.
const FEATHER_TEXELS: f32 = 32.0;
/// Heights outside this range are fill values (−9999, 3.4e38 and the like).
const LOWEST_HEIGHT_M: f32 = -500.0;
const HIGHEST_HEIGHT_M: f32 = 9_000.0;
/// The base tiles' floor (`elevation::SEA_LEVEL_M`): the globe's surface.
const SEA_LEVEL_M: f32 = 0.0;
/// Most bytes one answer may have: an uncompressed 512 × 512 float32 GeoTIFF is 1 MB.
const MAX_ANSWER_BYTES: u64 = 4_000_000;
/// Pixels a side the geoid is asked for over a tile (`TileSource::geoid`): it changes
/// by well under a metre across one.
const GEOID_SIDE: u16 = 16;
/// Terrarium's offset (`Elevation::from_terrarium`), for the stored copies.
const TERRARIUM_OFFSET_M: f32 = 32_768.0;
/// Fractions of a metre a stored height keeps (Terrarium's blue channel).
const TERRARIUM_STEPS_PER_M: f32 = 256.0;

/// Regional sources switched away from their default (Data Sources), one bit per
/// source id: off for most, on for an opt-in one (`Source::opt_in`).
static SWITCHED: AtomicU32 = AtomicU32::new(0);
/// Whether the regional sources with a surface model use it (`set_surface`).
static SURFACE: AtomicBool = AtomicBool::new(false);
/// Whether the sea's depths are shown (`set_seafloor`).
static SEAFLOOR: AtomicBool = AtomicBool::new(false);
/// Ground up to this height counts as the sea's surface where the Seafloor is laid in
/// (Mapterhorn's sea is 0 m); higher ground keeps its own height, so a coarser
/// bathymetry texel spilling over a cliff coast does not cut into it.
const SEA_SURFACE_M: f32 = 0.5;
/// The tile key release a regional source's surface model is kept under on disk (its
/// terrain model's is 0).
const SURFACE_RELEASE: u16 = 1;

/// Every regional source, in the order they are laid on (the last wins).
pub fn sources() -> impl Iterator<Item = Provider> {
    Provider::all().filter(|provider| provider.source().kind == SourceKind::RegionalElevation)
}

/// Whether a regional source is used. All are until switched off, but an opt-in one
/// is not until switched on.
pub fn is_on(provider: Provider) -> bool {
    let switched = SWITCHED.load(Ordering::Relaxed) & bit(provider) != 0;
    switched == provider.source().opt_in
}

/// Switches a regional source on or off for the tiles made from now on; returns whether
/// that changed anything (the caller then drops the elevation tiles already made).
pub fn set_on(provider: Provider, on: bool) -> bool {
    let switched = on == provider.source().opt_in;
    let before = if switched {
        SWITCHED.fetch_or(bit(provider), Ordering::Relaxed)
    } else {
        SWITCHED.fetch_and(!bit(provider), Ordering::Relaxed)
    };
    let was_on = (before & bit(provider) != 0) == provider.source().opt_in;
    was_on != on
}

/// Shows the surface models (DSM: roofs, trees and bridges as measured) of the
/// regional sources that have one instead of their terrain, for the tiles made from now
/// on; returns whether that changed anything (the caller then drops the elevation
/// tiles already made).
pub fn set_surface(on: bool) -> bool {
    SURFACE.swap(on, Ordering::Relaxed) != on
}

/// Shows the sea's depths (and every height below sea level) for the elevation tiles
/// made from now on; returns whether that changed anything (the caller then drops the
/// elevation tiles already made).
pub fn set_seafloor(on: bool) -> bool {
    SEAFLOOR.swap(on, Ordering::Relaxed) != on
}

/// Whether the sea's depths are shown.
pub fn seafloor() -> bool {
    SEAFLOOR.load(Ordering::Relaxed)
}

/// The source of the sea's depths.
pub(super) fn bathymetry() -> Option<Provider> {
    Provider::all().find(|provider| provider.source().kind == SourceKind::Bathymetry)
}

/// Lays the sea's depths into `heights` where the ground stands at the sea's surface
/// (both the same size).
pub(super) fn lay_seafloor(heights: &mut [f32], depths: &[f32]) {
    for (height, &depth) in heights.iter_mut().zip(depths) {
        if *height <= SEA_SURFACE_M && depth < *height {
            *height = depth;
        }
    }
}

/// Whether the surface models are shown.
pub fn surface() -> bool {
    SURFACE.load(Ordering::Relaxed)
}

/// The template a regional source is asked with now, and the release its answers are
/// kept under: its surface model while the surface is shown and it has one.
fn template(provider: Provider) -> (String, u16) {
    let source = provider.source();
    match (&source.surface, &source.access) {
        (Some(model), _) if surface() => (model.clone(), SURFACE_RELEASE),
        (_, super::Access::Bbox { template } | super::Access::Sheets { template, .. }) => {
            (template.clone(), 0)
        }
        _ => (String::new(), 0),
    }
}

fn bit(provider: Provider) -> u32 {
    1 << provider.id()
}

/// The switched-on regional sources with heights in tile `z/x/y`, in laying order.
pub(super) fn covering(z: u8, x: u32, y: u32) -> Vec<Provider> {
    sources()
        .filter(|&provider| {
            let source = provider.source();
            is_on(provider)
                && (source.min_zoom..=source.max_zoom).contains(&z)
                && source.covers(z, x, y)
        })
        .collect()
}

/// Downloads at once from each source (its `max_parallel`): national servers are
/// asked gently.
static PERMITS: LazyLock<Vec<tokio::sync::Semaphore>> = LazyLock::new(|| {
    (0..super::source::MAX_SOURCES)
        .map(|id| {
            let limit = super::source::REGISTRY.by_id[id]
                .as_ref()
                .map_or(1, |source| usize::from(source.max_parallel));
            tokio::sync::Semaphore::new(limit)
        })
        .collect()
});

/// A regional source's heights for one tile.
pub(super) enum Layer {
    /// `SIDE` × `SIDE`, NaN where it has none.
    Heights(Vec<f32>),
    /// Not on disk, and not downloaded this time.
    NotStored,
    /// Could not be had (network or server trouble, or no longer wanted): the tile is
    /// made without it.
    Missing,
}

/// A regional source's heights for tile `z/x/y`: from the disk cache, else (with
/// `download`) downloaded and kept, once a download slot is free and if the tile is
/// still `wanted` then.
pub(super) async fn heights(
    provider: Provider,
    (z, x, y): (u8, u32, u32),
    disk: &DiskCache,
    download: Option<&(dyn Fn() -> bool + Sync)>,
) -> Layer {
    let (template, release) = template(provider);
    let Ok(path) = disk.path(make_key(provider, z, x, y, release)) else {
        return Layer::Missing;
    };
    if let Some((bytes, _)) = disk.read(&path).await {
        let read = bytes.len();
        match crate::cpu::run(crate::cpu::Service::Tiles, move || read_stored(&bytes)).await {
            Ok(heights) => {
                crate::download_stats::record(
                    crate::download_stats::DownloadKind::ImageryFromDisk,
                    read,
                );
                return Layer::Heights(heights);
            }
            Err(_) => {
                let _ = disk.invalidate(&path).await;
            }
        }
    }
    let Some(wanted) = download else {
        return Layer::NotStored;
    };
    let url = super::source::fill_box(&template, (z, x, y), provider.source().tile_px);
    let Ok(_permit) = PERMITS[provider.id() as usize].acquire().await else {
        return Layer::Missing;
    };
    if !wanted() {
        return Layer::Missing;
    }
    let Ok(client) = crate::http::client(crate::http::Policy::RegionalTerrain) else {
        return Layer::Missing;
    };
    if let super::Access::Sheets { grid, .. } = provider.source().access {
        return match super::sheets::heights(&client, &template, grid, (z, x, y)).await {
            Ok(heights) => keep(disk, &path, heights).await,
            Err(error) => {
                super::cache::report_first_failure(provider, &url, &error.to_string());
                Layer::Missing
            }
        };
    }
    let request = client.get(url.as_str());
    let bytes = match crate::http::body(request, MAX_ANSWER_BYTES).await {
        Ok(bytes) => bytes,
        Err(error) => {
            super::cache::report_first_failure(provider, &url, &error.to_string());
            return Layer::Missing;
        }
    };
    crate::download_stats::record(crate::download_stats::DownloadKind::Imagery, bytes.len());
    let geoid = match &provider.source().geoid {
        Some(template) => {
            let url = super::source::fill_box(template, (z, x, y), GEOID_SIDE);
            let request = client.get(url.as_str());
            match crate::http::body(request, MAX_ANSWER_BYTES).await {
                Ok(bytes) => Some(bytes),
                Err(error) => {
                    super::cache::report_first_failure(provider, &url, &error.to_string());
                    return Layer::Missing;
                }
            }
        }
        None => None,
    };
    let nodata = provider.source().nodata;
    let decoded = crate::cpu::run(crate::cpu::Service::Tiles, move || {
        let mut heights = read_geotiff(&bytes, SIDE, nodata)?;
        if let Some(geoid) = geoid {
            over_the_geoid(
                &mut heights,
                &read_geotiff(&geoid, usize::from(GEOID_SIDE), None)?,
            )?;
        }
        let stored = store(&heights)?;
        Ok((heights, stored))
    })
    .await;
    let (heights, stored) = match decoded {
        Ok(decoded) => decoded,
        Err(error) => {
            super::cache::report_first_failure(provider, &url, &error.to_string());
            return Layer::Missing;
        }
    };
    write(disk, &path, stored).await;
    Layer::Heights(heights)
}

/// Heights made here (from sheets), kept on disk as downloaded ones are.
async fn keep(disk: &DiskCache, path: &std::path::Path, heights: Vec<f32>) -> Layer {
    let kept = heights.clone();
    match crate::cpu::run(crate::cpu::Service::Tiles, move || store(&kept)).await {
        Ok(stored) => write(disk, path, stored).await,
        Err(_) => return Layer::Missing,
    }
    Layer::Heights(heights)
}

async fn write(disk: &DiskCache, path: &std::path::Path, stored: Vec<u8>) {
    let validity = Validity {
        fetched_secs: now_secs(),
        ..Validity::default()
    };
    let _ = disk
        .write_owned(path, stored, Some(validity), disk.epoch())
        .await;
}

/// Heights over the ellipsoid made heights over the geoid: `geoid` is its height over
/// the same box at a coarser square grid, read bilinearly.
fn over_the_geoid(heights: &mut [f32], geoid: &[f32]) -> Result<(), crate::Error> {
    let side = usize::from(GEOID_SIDE);
    if geoid.iter().any(|n| n.is_nan()) {
        return Err(crate::Error::msg("geoid heights missing"));
    }
    let at = |x: isize, y: isize| {
        let clamp = |c: isize| c.clamp(0, side as isize - 1) as usize;
        geoid[clamp(y) * side + clamp(x)]
    };
    let scale = side as f32 / SIDE as f32;
    for (i, height) in heights.iter_mut().enumerate() {
        let fx = ((i % SIDE) as f32 + 0.5) * scale - 0.5;
        let fy = ((i / SIDE) as f32 + 0.5) * scale - 0.5;
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let (x0, y0) = (x0 as isize, y0 as isize);
        let top = at(x0, y0) + (at(x0 + 1, y0) - at(x0, y0)) * tx;
        let bottom = at(x0, y0 + 1) + (at(x0 + 1, y0 + 1) - at(x0, y0 + 1)) * tx;
        *height -= top + (bottom - top) * ty;
    }
    Ok(())
}

/// Heights from a single-band float or integer GeoTIFF of `side` × `side` pixels, NaN
/// where it has none (its `GDAL_NODATA`, the source's `nodata`, NaN, fill values). A
/// file whose strips or tiles are all empty (GDAL's sparse files, what an ImageServer
/// sends outside its data) has none anywhere.
pub(super) fn read_geotiff(
    bytes: &[u8],
    side: usize,
    nodata: Option<f32>,
) -> Result<Vec<f32>, crate::Error> {
    use tiff::decoder::{Decoder, DecodingResult};
    use tiff::tags::Tag;
    let failed = |error: tiff::TiffError| crate::Error::msg(format!("GeoTIFF: {error}"));
    let mut decoder = Decoder::new(std::io::Cursor::new(bytes)).map_err(failed)?;
    if decoder.dimensions().map_err(failed)? != (side as u32, side as u32) {
        return Err(crate::Error::msg("GeoTIFF: not the size asked for"));
    }
    let counts = decoder
        .get_tag_u64_vec(Tag::StripByteCounts)
        .or_else(|_| decoder.get_tag_u64_vec(Tag::TileByteCounts))
        .map_err(failed)?;
    if counts.iter().all(|&count| count == 0) {
        return Ok(vec![f32::NAN; side * side]);
    }
    let gdal_nodata = decoder
        .get_tag_ascii_string(Tag::GdalNodata)
        .ok()
        .and_then(|text| text.trim().trim_end_matches('\0').parse::<f32>().ok());
    let values: Vec<f32> = match decoder.read_image().map_err(failed)? {
        DecodingResult::F32(values) => values,
        DecodingResult::F64(values) => values.into_iter().map(|v| v as f32).collect(),
        DecodingResult::I16(values) => values.into_iter().map(f32::from).collect(),
        DecodingResult::U16(values) => values.into_iter().map(f32::from).collect(),
        DecodingResult::I32(values) => values.into_iter().map(|v| v as f32).collect(),
        _ => return Err(crate::Error::msg("GeoTIFF: not a height grid")),
    };
    if values.len() != side * side {
        return Err(crate::Error::msg("GeoTIFF: more than one band"));
    }
    Ok(values
        .into_iter()
        .map(|v| {
            let fill = Some(v) == gdal_nodata || Some(v) == nodata;
            if fill || !(LOWEST_HEIGHT_M..=HIGHEST_HEIGHT_M).contains(&v) {
                f32::NAN
            } else {
                v
            }
        })
        .collect())
}

/// The stored copy: Terrarium RGB in a lossless WebP, transparent where no height.
fn store(heights: &[f32]) -> Result<Vec<u8>, crate::Error> {
    let mut rgba = Vec::with_capacity(heights.len() * 4);
    for &height in heights {
        if height.is_nan() {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            let steps = ((height + TERRARIUM_OFFSET_M) * TERRARIUM_STEPS_PER_M).round() as u32;
            rgba.extend_from_slice(&[(steps >> 16) as u8, (steps >> 8) as u8, steps as u8, 255]);
        }
    }
    let mut bytes = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut bytes)
        .encode(
            &rgba,
            SIDE as u32,
            SIDE as u32,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|error| crate::Error::msg(format!("storing regional heights: {error}")))?;
    Ok(bytes)
}

/// Heights from a stored copy (`store`).
fn read_stored(bytes: &[u8]) -> Result<Vec<f32>, crate::Error> {
    let image = crate::bounded::image(bytes, crate::bounded::ImageLimit::TILE)?.into_rgba8();
    if image.dimensions() != (SIDE as u32, SIDE as u32) {
        return Err(crate::Error::msg(
            "stored regional heights of the wrong size",
        ));
    }
    Ok(image
        .as_raw()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[r, g, b, a]| {
            if a == 0 {
                f32::NAN
            } else {
                let steps = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
                steps as f32 / TERRARIUM_STEPS_PER_M - TERRARIUM_OFFSET_M
            }
        })
        .collect())
}

/// The part of a coarser tile `depth` levels above tile `x, y` under it, at `SIDE`
/// texels: what stands in where the base source has no tile this fine.
pub(super) fn under(ancestor: &Elevation, depth: u8, x: u32, y: u32) -> Vec<f32> {
    let n = f64::from(1u32 << depth);
    let mask = (1u32 << depth) - 1;
    let size = ancestor.size() as f64;
    let (ox, oy) = (f64::from(x & mask), f64::from(y & mask));
    (0..SIDE * SIDE)
        .map(|i| {
            let u = (ox + ((i % SIDE) as f64 + 0.5) / SIDE as f64) / n;
            let v = (oy + ((i / SIDE) as f64 + 0.5) / SIDE as f64) / n;
            ancestor.height_m(u * size, v * size)
        })
        .collect()
}

/// Gaps in a model narrower than about twice this are bridged from its own heights
/// around them: terrain models leave out buildings, bridges and water (AHN has heights
/// on half of central Amsterdam), which would otherwise let the base show through
/// everywhere in a city. Wider gaps are the edge of its data.
const GAP_BRIDGE_M: f64 = 150.0;
/// The Earth's equatorial radius (Web Mercator's sphere), metres.
const MERCATOR_RADIUS_M: f64 = 6_378_137.0;

/// The ground width of one of tile `z/y`'s texels at its middle, metres.
pub(super) fn texel_m(z: u8, y: u32) -> f64 {
    let n = f64::from(1u32 << z);
    let lat = (std::f64::consts::PI * (1.0 - 2.0 * (f64::from(y) + 0.5) / n))
        .sinh()
        .atan();
    std::f64::consts::TAU * MERCATOR_RADIUS_M * lat.cos() / (n * SIDE as f64)
}

/// Lays `layer` over `base` (both `SIDE` × `SIDE`, texels `texel_m` wide): its heights
/// where it has them or bridges a gap (`GAP_BRIDGE_M`), faded in over
/// `FEATHER_TEXELS` from the edge of its data. The tile's own edge does not count as
/// one, so the same data meets itself across tiles. Returns whether it had any
/// height here.
pub(super) fn lay(base: &mut [f32], layer: &[f32], texel_m: f64) -> bool {
    debug_assert!(base.len() == SIDE * SIDE && layer.len() == SIDE * SIDE);
    if layer.iter().all(|height| height.is_nan()) {
        return false;
    }
    let bridge_texels = (GAP_BRIDGE_M / texel_m.max(f64::EPSILON)) as f32;
    let to_data = distance_to(|i| !layer[i].is_nan());
    let to_edge = distance_to(|i| to_data[i] > bridge_texels);
    let filled = fill_gaps(layer);
    for (i, height) in base.iter_mut().enumerate() {
        if to_data[i] > bridge_texels {
            continue;
        }
        let t = (to_edge[i] / FEATHER_TEXELS).min(1.0);
        let weight = t * t * (3.0 - 2.0 * t);
        let laid = *height + (filled[i] - *height) * weight;
        *height = if seafloor() {
            laid
        } else {
            laid.max(SEA_LEVEL_M)
        };
    }
    true
}

/// Each texel's distance in texels to the nearest one where `seed` holds (chamfer,
/// two passes); infinite when none does.
fn distance_to(seed: impl Fn(usize) -> bool) -> Vec<f32> {
    let mut distance: Vec<f32> = (0..SIDE * SIDE)
        .map(|i| if seed(i) { 0.0 } else { f32::INFINITY })
        .collect();
    let diagonal = std::f32::consts::SQRT_2;
    for y in 0..SIDE {
        for x in 0..SIDE {
            let i = y * SIDE + x;
            let mut d = distance[i];
            if x > 0 {
                d = d.min(distance[i - 1] + 1.0);
            }
            if y > 0 {
                d = d.min(distance[i - SIDE] + 1.0);
                if x > 0 {
                    d = d.min(distance[i - SIDE - 1] + diagonal);
                }
                if x + 1 < SIDE {
                    d = d.min(distance[i - SIDE + 1] + diagonal);
                }
            }
            distance[i] = d;
        }
    }
    for y in (0..SIDE).rev() {
        for x in (0..SIDE).rev() {
            let i = y * SIDE + x;
            let mut d = distance[i];
            if x + 1 < SIDE {
                d = d.min(distance[i + 1] + 1.0);
            }
            if y + 1 < SIDE {
                d = d.min(distance[i + SIDE] + 1.0);
                if x + 1 < SIDE {
                    d = d.min(distance[i + SIDE + 1] + diagonal);
                }
                if x > 0 {
                    d = d.min(distance[i + SIDE - 1] + diagonal);
                }
            }
            distance[i] = d;
        }
    }
    distance
}

/// `heights` with every gap filled smoothly from the heights around it (push-pull:
/// means of the known heights over ever coarser blocks, then each gap read from the
/// next coarser level, bilinearly).
fn fill_gaps(heights: &[f32]) -> Vec<f32> {
    let mut levels: Vec<(usize, Vec<f32>)> = vec![(SIDE, heights.to_vec())];
    while let Some((side, level)) = levels.last()
        && *side > 1
    {
        let half = side / 2;
        let next = (0..half * half)
            .map(|i| {
                let (x, y) = (2 * (i % half), 2 * (i / half));
                let quad = [
                    level[y * side + x],
                    level[y * side + x + 1],
                    level[(y + 1) * side + x],
                    level[(y + 1) * side + x + 1],
                ];
                let known: Vec<f32> = quad.into_iter().filter(|h| !h.is_nan()).collect();
                if known.is_empty() {
                    f32::NAN
                } else {
                    known.iter().sum::<f32>() / known.len() as f32
                }
            })
            .collect();
        levels.push((half, next));
    }
    for k in (0..levels.len() - 1).rev() {
        let (coarse_side, coarse) = (levels[k + 1].0, levels[k + 1].1.clone());
        let (side, level) = &mut levels[k];
        let side = *side;
        let at = |x: isize, y: isize| {
            let clamp = |c: isize| c.clamp(0, coarse_side as isize - 1) as usize;
            coarse[clamp(y) * coarse_side + clamp(x)]
        };
        for (i, height) in level.iter_mut().enumerate() {
            if !height.is_nan() {
                continue;
            }
            // This texel's centre in the coarser level's texel units.
            let fx = ((i % side) as f32 + 0.5) / 2.0 - 0.5;
            let fy = ((i / side) as f32 + 0.5) / 2.0 - 0.5;
            let (x0, y0) = (fx.floor(), fy.floor());
            let (tx, ty) = (fx - x0, fy - y0);
            let (x0, y0) = (x0 as isize, y0 as isize);
            let top = at(x0, y0) + (at(x0 + 1, y0) - at(x0, y0)) * tx;
            let bottom = at(x0, y0 + 1) + (at(x0 + 1, y0 + 1) - at(x0, y0 + 1)) * tx;
            *height = top + (bottom - top) * ty;
        }
    }
    levels.swap_remove(0).1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geotiff(values: &[f32], nodata: Option<&str>) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        let mut encoder = tiff::encoder::TiffEncoder::new(&mut bytes).unwrap();
        let mut image = encoder
            .new_image::<tiff::encoder::colortype::Gray32Float>(SIDE as u32, SIDE as u32)
            .unwrap();
        if let Some(nodata) = nodata {
            image
                .encoder()
                .write_tag(tiff::tags::Tag::GdalNodata, nodata)
                .unwrap();
        }
        image.write_data(values).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn geotiff_heights_drop_every_kind_of_no_data() {
        let mut values = vec![12.5_f32; SIDE * SIDE];
        values[1] = -9999.0;
        values[2] = 3.4e38;
        values[3] = f32::NAN;
        values[4] = 0.0;
        values[5] = 7.0;
        let heights = read_geotiff(&geotiff(&values, Some("7")), SIDE, Some(0.0)).unwrap();
        assert_eq!(heights[0], 12.5);
        assert!(heights[1..6].iter().all(|h| h.is_nan()));
        assert_eq!(heights[6], 12.5);
        // Another size than asked for is refused.
        assert!(read_geotiff(b"not a tiff", SIDE, None).is_err());
    }

    #[test]
    fn heights_over_the_ellipsoid_come_down_by_the_geoid() {
        // The geoid 30 m high in the west of the tile, 40 m in the east.
        let side = usize::from(GEOID_SIDE);
        let geoid: Vec<f32> = (0..side * side)
            .map(|i| 30.0 + 10.0 * (i % side) as f32 / (side - 1) as f32)
            .collect();
        let mut heights = vec![100.0_f32; SIDE * SIDE];
        over_the_geoid(&mut heights, &geoid).unwrap();
        assert!((heights[0] - 70.0).abs() < 0.5, "{}", heights[0]);
        assert!(
            (heights[SIDE - 1] - 60.0).abs() < 0.5,
            "{}",
            heights[SIDE - 1]
        );
        assert!(over_the_geoid(&mut heights, &vec![f32::NAN; side * side]).is_err());
    }

    #[test]
    fn stored_heights_come_back_within_terrariums_step() {
        let heights: Vec<f32> = (0..SIDE * SIDE)
            .map(|i| match i % 3 {
                0 => f32::NAN,
                1 => -3.25 + i as f32 * 1e-3,
                _ => 2_345.678,
            })
            .collect();
        let back = read_stored(&store(&heights).unwrap()).unwrap();
        for (a, b) in heights.iter().zip(&back) {
            if a.is_nan() {
                assert!(b.is_nan());
            } else {
                assert!(
                    (a - b).abs() <= 0.5 / TERRARIUM_STEPS_PER_M + 1e-3,
                    "{a} {b}"
                );
            }
        }
    }

    #[test]
    fn a_layer_wins_inside_its_data_and_fades_in_from_its_edge() {
        let mut base = vec![100.0_f32; SIDE * SIDE];
        // Heights in the right half only.
        let layer: Vec<f32> = (0..SIDE * SIDE)
            .map(|i| if i % SIDE >= SIDE / 2 { 50.0 } else { f32::NAN })
            .collect();
        // Texels 100 m wide: the empty half is too wide to bridge.
        assert!(lay(&mut base, &layer, 100.0));
        let row = &base[100 * SIDE..101 * SIDE];
        assert_eq!(row[0], 100.0);
        assert_eq!(row[SIDE / 2 - 3], 100.0);
        // Fading from the edge of its data …
        assert!(row[SIDE / 2] > 99.0);
        assert!(row[SIDE / 2 + 16] < 100.0 && row[SIDE / 2 + 16] > 50.0);
        // … and its own heights past the feather, up to the tile's edge.
        assert_eq!(row[SIDE / 2 + FEATHER_TEXELS as usize + 1], 50.0);
        assert_eq!(row[SIDE - 1], 50.0);
        // A layer without heights here changes nothing.
        let before = base.clone();
        assert!(!lay(&mut base, &vec![f32::NAN; SIDE * SIDE], 100.0));
        assert_eq!(base, before);
    }

    #[test]
    fn gaps_like_buildings_are_bridged_from_the_model_itself() {
        // A model at 20 m rising 1 m every texel eastward, with a 10-texel hole (a
        // building, 5 m at 0.5 m texels): the hole takes the slope's heights, not the
        // base's, and nothing around it fades to the base.
        let mut base = vec![100.0_f32; SIDE * SIDE];
        let mut layer: Vec<f32> = (0..SIDE * SIDE).map(|i| 20.0 + (i % SIDE) as f32).collect();
        for y in 200..210 {
            for x in 300..310 {
                layer[y * SIDE + x] = f32::NAN;
            }
        }
        assert!(lay(&mut base, &layer, 0.5));
        let hole = base[205 * SIDE + 305];
        assert!((hole - 325.0).abs() < 3.0, "{hole}");
        assert_eq!(base[205 * SIDE + 290], 310.0);
        assert_eq!(base[100 * SIDE + 10], 30.0);
        assert!(
            (texel_m(17, 43_000) - 0.38).abs() < 0.05,
            "{}",
            texel_m(17, 43_000)
        );
    }

    #[test]
    fn a_coarser_tile_stands_in_for_its_quarter() {
        // A 4-texel tile rising to the east: the eastern quarter-tile below holds its
        // eastern half's heights.
        let ancestor = Elevation::from_heights(4, (0..16).map(|i| (i % 4) as f32).collect());
        let east = under(&ancestor, 1, 1, 0);
        let west = under(&ancestor, 1, 0, 0);
        assert!(east[0] >= 1.5 && east[SIDE - 1] <= 3.0);
        assert!(west[0] <= 0.01 && west[SIDE - 1] <= 1.5 + 1e-3);
    }

    /// Live check of every regional source (run by hand: `cargo test -p
    /// globecraft-data live_regional -- --ignored --nocapture`): a zoom-14 tile in each
    /// one's coverage answers heights.
    #[test]
    #[ignore = "asks public map services"]
    fn live_regional_sources_answer_heights() {
        const PLACES: [(&str, f64, f64); 11] = [
            ("regional_ahn", 52.37, 4.89),
            ("regional_gugik", 50.06, 19.94),
            ("regional_cuzk", 50.08, 14.42),
            ("regional_south_tyrol", 46.50, 11.35),
            ("regional_emilia_romagna", 44.35, 11.00),
            ("regional_queensland", -27.47, 153.02),
            ("regional_usgs_3dep", 37.745, -119.533),
            ("regional_ign_france", 45.83, 6.86),
            ("regional_arcticdem", 78.22, 15.65),
            ("regional_rema", -77.85, 166.67),
            ("regional_hrdem", 45.42, -75.70),
        ];
        let runtime = tokio::runtime::Runtime::new().unwrap();
        for (code, lat, lon) in PLACES {
            let provider = Provider::all().find(|p| p.code() == code).unwrap();
            let n = 16384.0;
            let x = ((lon + 180.0) / 360.0 * n) as u32;
            let y =
                ((1.0 - lat.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * n) as u32;
            assert!(provider.source().covers(14, x, y), "{code}");
            let url = provider.url(14, x, y, 0);
            let started = std::time::Instant::now();
            let bytes = runtime
                .block_on(async {
                    let request =
                        crate::http::client(crate::http::Policy::RegionalTerrain)?.get(&url);
                    crate::http::body(request, MAX_ANSWER_BYTES).await
                })
                .unwrap_or_else(|error| panic!("{code}: {error:?}"));
            let mut heights = read_geotiff(&bytes, SIDE, provider.source().nodata)
                .unwrap_or_else(|error| panic!("{code}: {error}"));
            if let Some(template) = &provider.source().geoid {
                let url = super::super::source::fill_box(template, (14, x, y), GEOID_SIDE);
                let geoid = runtime
                    .block_on(async {
                        let request =
                            crate::http::client(crate::http::Policy::RegionalTerrain)?.get(&url);
                        crate::http::body(request, MAX_ANSWER_BYTES).await
                    })
                    .unwrap();
                let geoid = read_geotiff(&geoid, usize::from(GEOID_SIDE), None).unwrap();
                println!("{code}: geoid {:.1} m", geoid[0]);
                over_the_geoid(&mut heights, &geoid).unwrap();
            }
            let valid: Vec<f32> = heights.iter().copied().filter(|h| !h.is_nan()).collect();
            let stored = store(&heights).unwrap().len();
            println!(
                "{code}: {} KB in {:.1} s, {} of {} with heights, {:.1} to {:.1} m, stored {} KB",
                bytes.len() / 1024,
                started.elapsed().as_secs_f64(),
                valid.len(),
                heights.len(),
                valid.iter().copied().fold(f32::INFINITY, f32::min),
                valid.iter().copied().fold(f32::NEG_INFINITY, f32::max),
                stored / 1024
            );
            assert!(valid.len() > heights.len() / 4, "{code}");
        }
    }

    #[test]
    fn the_surface_is_asked_for_and_kept_apart_where_a_model_has_one() {
        let ahn = Provider::all()
            .find(|p| p.code() == "regional_ahn")
            .unwrap();
        let gugik = Provider::all()
            .find(|p| p.code() == "regional_gugik")
            .unwrap();
        assert!(!surface());
        assert!(template(ahn).0.contains("dtm_05m") && template(ahn).1 == 0);
        assert!(set_surface(true));
        assert!(!set_surface(true));
        assert!(template(ahn).0.contains("dsm_05m"));
        assert_eq!(template(ahn).1, SURFACE_RELEASE);
        // Poland has no surface model here: its terrain stays.
        assert_eq!(template(gugik).1, 0);
        assert!(set_surface(false));
        let disk = DiskCache::new(std::env::temp_dir().join("globecraft-surface-path"));
        let ground = disk.path(make_key(ahn, 15, 1, 2, 0)).unwrap();
        let surface = disk.path(make_key(ahn, 15, 1, 2, SURFACE_RELEASE)).unwrap();
        assert!(
            surface.ends_with(
                std::path::Path::new("regional_ahn")
                    .join("surface")
                    .join("15")
                    .join("1")
                    .join("2.tile")
            )
        );
        assert_ne!(ground, surface);
    }

    #[test]
    fn the_alaska_surface_is_off_until_switched_on_and_then_laid_over_3dep() {
        let alaska = sources()
            .find(|s| s.code() == "regional_arcticdem_alaska")
            .unwrap();
        // Denali's massif at zoom 14.
        let (z, lat, lon) = (14u8, 63.07f64, -151.0f64);
        let n = f64::from(1u32 << z);
        let x = ((lon + 180.0) / 360.0 * n) as u32;
        let y = ((1.0 - lat.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * n) as u32;
        assert!(!is_on(alaska));
        assert!(!covering(z, x, y).contains(&alaska));
        assert!(set_on(alaska, true), "a change");
        assert!(!set_on(alaska, true), "no change");
        let laid = covering(z, x, y);
        let codes: Vec<&str> = laid.iter().map(|p| p.code()).collect();
        let (dep, surface) = (
            codes.iter().position(|c| *c == "regional_usgs_3dep"),
            codes.iter().position(|c| *c == "regional_arcticdem_alaska"),
        );
        assert!(dep.is_some() && surface > dep, "{codes:?}");
        assert!(set_on(alaska, false));
        assert!(!is_on(alaska));
    }

    /// Every outline a source names exists, and every ArcGIS ImageServer is asked to
    /// mark where it has no data: without `noData` a block with some data wrote 0 m
    /// where it had none (pits along the Czech border in Saxony, 13 Dec 2026).
    #[test]
    fn outlines_exist_and_image_servers_mark_no_data() {
        for provider in sources() {
            let source = provider.source();
            if let Some(name) = &source.outline {
                assert!(
                    super::super::outline::known(name),
                    "{}: {name}",
                    provider.code()
                );
            }
            let template = match &source.access {
                super::super::Access::Bbox { template } => Some(template),
                _ => None,
            };
            for url in template.into_iter().chain(&source.surface) {
                if url.contains("/ImageServer/exportImage") {
                    assert!(url.contains("noData=-9999"), "{}", provider.code());
                }
            }
        }
    }

    #[test]
    fn regional_sources_are_asked_only_inside_their_coverage_and_zooms() {
        let ahn = Provider::all()
            .find(|p| p.code() == "regional_ahn")
            .unwrap();
        // Amsterdam at zoom 14 and 12; Paris at 14 (France's own model only); the
        // middle of the Atlantic.
        assert!(covering(14, 8414, 5384).contains(&ahn));
        assert!(!covering(12, 8414 >> 2, 5384 >> 2).contains(&ahn));
        let paris: Vec<&str> = covering(14, 8299, 5636).iter().map(|p| p.code()).collect();
        assert_eq!(paris, ["regional_ign_france"]);
        assert!(covering(14, 6000, 6000).is_empty());
        assert!(set_on(ahn, false));
        assert!(!covering(14, 8414, 5384).contains(&ahn));
        assert!(!set_on(ahn, false));
        assert!(set_on(ahn, true));
        assert!(covering(14, 8414, 5384).contains(&ahn));
    }
}
