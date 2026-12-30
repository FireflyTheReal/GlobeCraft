//! Globe rasterization (CPU/GPU) and background frame coordination.
#![forbid(unsafe_code)]
use glam::{DVec3, Vec2, Vec3, Vec4};
mod atmosphere;
pub mod backend;
pub mod cancel;
pub mod celestial;
mod colour_match;
pub mod diagnostics;
#[cfg(feature = "gpu")]
mod gpu;
pub mod overlays;
mod pixel;
pub mod polar;
mod rays;
mod sharpen;
pub mod stars;
mod sun;
mod terrain;
pub use pixel::space_color;
use pixel::{Surface, sky, surface, with_air};
pub use terrain::{
    FULL_RELIEF, MAX_EXAGGERATION, MIN_EXAGGERATION, TERRAIN_MAX_ALTITUDE_KM, TerrainCfg,
    relief_fade, relief_max_altitude_km,
};
mod tuning;
pub mod worker;
pub mod zoom_out;
use globecraft_core::{EARTH_RADIUS_M, camera::Basis, math::v3_to_ll};
use globecraft_core::{METERS_PER_KM, METERS_PER_LATITUDE_DEGREE};
use globecraft_data::tiles::{
    KeyBuild, Lookup, Provider, Tile, TileCache, TileKey, make_key, unkey,
};
use rayon::prelude::*;
use rays::{RAY_LANES, RayCaster};
use std::{collections::HashMap, f64::consts::PI, sync::Arc, sync::LazyLock};
use tuning::{
    COLOR_CHANNEL_MAX, GRID_BLEND, GRID_COLOR, GRID_LINE_WIDTH_PX, IMAGERY_ZOOM_FADE_START,
    LOD_SHARPNESS_BIAS, MIN_LOD_INCIDENCE_COSINE, MIN_LOD_LATITUDE_COSINE, MIN_ZOOM_BLEND_FRACTION,
    MISSING_TILE_COLOR, NIGHT_BLUE_TINT, NIGHT_BRIGHTNESS, RGBA_CHANNELS, ROWS_PER_TILE_BATCH,
    SPACE_COLOR, TEXT_ZOOM_FADE_START, TILE_EXP2_LUT_STEPS, TILE_FILTER_RATIO_EXONENT_MAX,
    TILE_FILTER_RATIO_EXONENT_MIN, TILE_SIZE_PX, TWILIGHT_OFFSET, TWILIGHT_WIDTH,
    WEB_MERCATOR_MAX_LATITUDE_DEG,
};
use tuning::{
    DIRECT_RISE, EYE_TWILIGHT_COSINE, LUMINANCE, SHADE_DAY, SHADE_RISE, SKY_DAY_COSINE,
    SUN_RISE_FULL_COSINE, SUN_RISE_START_COSINE,
};
const GRID_STEPS_DEG: [f64; 12] = [
    30.0, 10.0, 5.0, 2.0, 1.0, 0.5, 0.2, 0.1, 0.05, 0.01, 0.005, 0.001,
];
const TARGET_GRID_DIVISIONS: f64 = 5.0;
const MIN_GRID_STEP_DEG: f64 = 0.001;

/// Geographic grid spacing for the raster's projected pixel footprint.
pub fn grid_step(altitude_km: f64, width: usize, height: usize) -> f64 {
    let mpp = altitude_km * METERS_PER_KM * 2.0 * globecraft_core::fov::half_tan() / height as f64;
    let span = (mpp * width as f64 / METERS_PER_LATITUDE_DEGREE).min(180.0);

    GRID_STEPS_DEG
        .iter()
        .copied()
        .find(|s| *s <= span / TARGET_GRID_DIVISIONS)
        .unwrap_or(MIN_GRID_STEP_DEG)
}

// ───────────────────────────── Rendering ─────────────────────────────

#[derive(Clone)]
pub struct RenderCfg {
    pub sky: Option<celestial::SkyBackdrop>,
    pub provider: Provider,
    pub terrain: Option<TerrainCfg>,
    pub rel: u16,
    pub grid: bool,
    pub grid_step: f64,
    pub atmo: bool,
    pub sun: Option<DVec3>,
    /// Displayed-pixel density factor used for the level of detail: the
    /// per-pixel angle of a low-resolution interactive raster is divided by
    /// this scale so motion frames pick the same zoom band as idle frames.
    /// 1.0 for full-resolution renders.
    pub lod_scale: f32,
    /// Fade between imagery levels near a level change, as on screen. Off for the
    /// sharper screenshots (Plus, Pro, Pro Max): each pixel then shows one level, the
    /// nearer one, so the picture depends only on which tiles were downloaded.
    pub level_blend: bool,
    /// Without the level fade: one imagery level for every pixel whose own level is
    /// within one of it, so a screenshot shows no seams between tile tiers (user,
    /// 2026-10-26). Pixels further off (a tilted view's far field) keep their own.
    pub fixed_level: Option<i32>,
    /// Night lights, by the edition of their tiles (see `TileSource::editions`).
    pub night_lights: Option<u16>,
    /// The stars, at this moment of the sky. They are drawn behind the frame: on
    /// screen by the app's sky layer, in screenshots by `still` (`stars::paint_behind`).
    pub stars: Option<globecraft_core::celestial::CelestialFrame>,
    /// The sky is drawn behind the frame at full resolution (the app's sky layer):
    /// sky pixels carry only the air's glow, as premultiplied colour over it, and are
    /// otherwise transparent. Motion frames render at a fraction of the size, which
    /// blurred the stars and the Milky Way and made stars blink (user, 2026-11-17).
    pub sky_behind: bool,
    /// The clouds, drawn into the sky when the camera is below their layer (above it
    /// the app draws them over the frame).
    pub clouds: Option<clouds::CloudsCfg>,
    /// How much the water shines (`LiveMaps::water`): with the sun, its glint.
    pub glint: Option<Arc<image::GrayImage>>,
    /// The aurora, glowing in the air.
    pub aurora: Option<aurora::AuroraCfg>,
    /// Under Earth Yesterday, its day (`tiles::source::daily_edition`): the caps past
    /// the Mercator limit show MODIS of that day in their projection, not the
    /// satellite imagery's (Julien, 2 Dec 2026: "polar imagery exclusive for satellite
    /// and wayback"; then the stretched Mercator pole showed in their place).
    pub polar_day: Option<u16>,
    /// Displayed pixels per tile pixel of a map with its names drawn in (Streets,
    /// Topographic): the screen's pixels per point, so the names show at the size they
    /// were drawn for, not half of it on a Retina screen (Julien, 2 Dec 2026). The
    /// imagery's level only; 1 for photographs.
    pub map_texel_px: f32,
    /// The LiDAR view: the ground without imagery, in the colour of its height between
    /// these heights and lit by a steep fixed hillshade (`terrain::Slope::lidar_light`).
    pub lidar: Option<LidarRelief>,
    /// The skyline toward the sun (`SunRidge::seen`), whose shadow the air before the
    /// ground lies in; without it only the globe itself shades the air.
    pub sun_ridge: Option<SunRidge>,
    /// The camera moves: a frontend may draw what it lays over the ground (the phone its
    /// buildings) as a frame before had it. The ground itself does not look at this.
    pub moving: bool,
}

/// The heights the LiDAR view's colours span (metres above the sea): blue at
/// `low_m`, red at `high_m` (`lidar_height_colour`); or the ground all grey
/// (`LIDAR_GREY`), the hillshade alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LidarRelief {
    pub low_m: f32,
    pub high_m: f32,
    pub grey: bool,
}

/// The LiDAR view's ground in grey (Relief), before its hillshade.
pub const LIDAR_GREY: f32 = 0.72;

impl LidarRelief {
    /// The share of the span a height is at (0 to 1, clamped).
    pub fn share(self, height_m: f32) -> f32 {
        ((height_m - self.low_m) / (self.high_m - self.low_m).max(f32::MIN_POSITIVE))
            .clamp(0.0, 1.0)
    }
}

/// The LiDAR view's height colours, low to high (0–1, as the picture's bytes): deep
/// blue, cyan, green, yellow, orange, red. The points' (`buildings_depth.wgsl`) and the
/// legend's are these.
pub const LIDAR_HEIGHT_STOPS: [[f32; 3]; 6] = [
    [0.12, 0.16, 0.62],
    [0.05, 0.62, 0.86],
    [0.22, 0.78, 0.30],
    [0.96, 0.90, 0.22],
    [0.98, 0.55, 0.12],
    [0.86, 0.12, 0.12],
];

/// The colour at `share` (0 to 1) of `LIDAR_HEIGHT_STOPS`.
pub fn lidar_height_colour(share: f32) -> [f32; 3] {
    let at = share.clamp(0.0, 1.0) * (LIDAR_HEIGHT_STOPS.len() - 1) as f32;
    let low = (at as usize).min(LIDAR_HEIGHT_STOPS.len() - 2);
    let (a, b, t) = (
        LIDAR_HEIGHT_STOPS[low],
        LIDAR_HEIGHT_STOPS[low + 1],
        at - low as f32,
    );
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

impl RenderCfg {
    /// The bare globe of `provider`'s imagery: no relief, grid, air, sun, sky or
    /// layers, full resolution, levels blended. Frames and tests set what they add
    /// (`RenderCfg { atmo: true, ..RenderCfg::plain(provider) }`); the whole literal
    /// was copied some twenty times (audit 2026-12-01).
    pub fn plain(provider: Provider) -> Self {
        Self {
            sky: None,
            provider,
            terrain: None,
            rel: 0,
            grid: false,
            grid_step: 0.0,
            atmo: false,
            sun: None,
            lod_scale: 1.0,
            level_blend: true,
            fixed_level: None,
            night_lights: None,
            stars: None,
            sky_behind: false,
            clouds: None,
            glint: None,
            aurora: None,
            polar_day: None,
            map_texel_px: 1.0,
            lidar: None,
            sun_ridge: None,
            moving: false,
        }
    }

    /// Night lights without the sun: the whole globe is drawn as the night side is
    /// with it, dark ground and air. It used to show the lights over a lit globe
    /// under evenly lit air, unlike the night side (user, 2026-11-18).
    pub fn night_everywhere(&self) -> bool {
        self.sun.is_none() && self.night_lights.is_some()
    }
}

struct Local<'a, F> {
    lookup: &'a F,
    map: HashMap<TileKey, LocalTile, KeyBuild>,
    /// Elevation tiles the batch's rays use, held once so a ray refers to them by
    /// index: cloning the shared tile handle per ray made threads contend.
    dem: Vec<Arc<Tile>>,
    /// Where each tile of `dem` sits, and how far its relief has grown in.
    dem_placed: Vec<terrain::DemTile>,
    /// Where each held elevation tile is in `dem`.
    dem_index: HashMap<TileKey, usize, KeyBuild>,
    /// The frame's time: relief that arrived a moment before it is still growing.
    now: std::time::Instant,
    /// How the shown imagery's colours differ from Esri's where each polar cap
    /// begins (north, south), once measured (`polar::release_shift`).
    polar_shift: [polar::Shift; 2],
    /// The relief past Web Mercator's limit, from the global height map, once asked.
    polar_heights: terrain::PolarHeights,
}
enum LocalTile {
    Ready(Arc<Tile>),
    Pending,
    Absent(f32),
    /// The source has no tile here; coarser levels stand in and nothing waits for it.
    Unavailable,
}
impl<F: Fn(TileKey) -> Lookup> Local<'_, F> {
    fn tile_color(&mut self, k: TileKey, dist: f32, u: f64, v: f64, stride: f32) -> Option<Vec4> {
        match self.map.entry(k).or_insert_with(|| match (self.lookup)(k) {
            Lookup::Ready(tile) => LocalTile::Ready(tile),
            Lookup::Pending => LocalTile::Pending,
            Lookup::Absent => LocalTile::Absent(dist),
            Lookup::Unavailable => LocalTile::Unavailable,
        }) {
            LocalTile::Ready(tile) => Some(tile.sample(u, v, stride)),
            LocalTile::Pending | LocalTile::Unavailable => None,
            LocalTile::Absent(nearest) => {
                *nearest = nearest.min(dist);
                None
            }
        }
    }
    /// The mean colour of tile `k` around `(u, v)` (`Tile::mean_colour`), asking for
    /// the tile as `tile_color` does while it is not there.
    fn mean_colour(&mut self, k: TileKey, dist: f32, u: f64, v: f64, cells: usize) -> Option<Vec4> {
        match self.map.entry(k).or_insert_with(|| match (self.lookup)(k) {
            Lookup::Ready(tile) => LocalTile::Ready(tile),
            Lookup::Pending => LocalTile::Pending,
            Lookup::Absent => LocalTile::Absent(dist),
            Lookup::Unavailable => LocalTile::Unavailable,
        }) {
            LocalTile::Ready(tile) => tile.mean_colour(u, v, cells),
            LocalTile::Pending | LocalTile::Unavailable => None,
            LocalTile::Absent(nearest) => {
                *nearest = nearest.min(dist);
                None
            }
        }
    }
    #[cfg(test)]
    fn misses(self) -> impl Iterator<Item = (TileKey, f32)> {
        self.map.into_iter().filter_map(|(key, tile)| match tile {
            LocalTile::Absent(dist) => Some((key, dist)),
            _ => None,
        })
    }
}

/// Fractional `2^x` table for per-pixel stride sizing: `EXP2_LUT[i] = 2^(i/TILE_EXP2_LUT_STEPS)`
/// for i ≤ 256, built once, so the per-pixel cost is an interpolated lookup
/// instead of a libm `powf` call.
/// Threads of the pool for work the interface's thread waits on.
const INTERFACE_POOL_THREADS: usize = 2;

/// A small pool of its own for work the interface's thread waits on (layers projected
/// for the view it draws): on the shared pool that work waited behind the rows of a
/// frame being drawn, up to 140 ms a frame (2026-11-18). `None` when no thread could
/// be started: the work then runs on the calling thread.
pub fn interface_pool() -> Option<&'static rayon::ThreadPool> {
    static POOL: LazyLock<Option<rayon::ThreadPool>> = LazyLock::new(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(INTERFACE_POOL_THREADS)
            .thread_name(|index| format!("globecraft-interface-{index}"))
            .build()
            .inspect_err(|error| {
                globecraft_data::log_line!("Could not start the interface's pool: {error}")
            })
            .ok()
    });
    POOL.as_ref()
}

/// Runs `work` on the interface's pool (`interface_pool`), or here without one.
pub(crate) fn on_interface_pool<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    match interface_pool() {
        Some(pool) => pool.install(work),
        None => work(),
    }
}

static EXP2_LUT: LazyLock<[f64; 257]> = LazyLock::new(|| {
    let mut lut = [0.0; 257];
    for (i, slot) in lut.iter_mut().enumerate() {
        *slot = 2f64.powf(i as f64 / TILE_EXP2_LUT_STEPS);
    }
    lut
});

/// Samples the tile at level `z`; if it has not loaded yet, falls back to coarser
/// (parent) levels. Returns the color and the level it actually came from.
fn sample_chain(
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
    prov: Provider,
    rel: u16,
    start: i32,
    s: &Surface,
) -> (Vec4, i32) {
    // Texels per raster pixel at level zz: the level of detail is
    // display-referenced, so reduced-scale motion frames and the oversampled
    // band base hold several texels per pixel. Past the filter-start ratio
    // those pixels area-average their texels instead of aliasing on four
    // bilinear taps; coarser fallback levels magnify and stay bilinear.
    //
    // The ratio is `2^exponent` and only the base level (and the blend walk
    // one level up) can pass the threshold: one level below the base the
    // ratio is ≤ 2^-frac < 1.25, so those levels skip the exponentiation
    // entirely, and the positive exponents resolve through a small
    // interpolated exp2 table instead of a libm call per pixel.
    let stride = |zz: i32| {
        let exponent = (zz - s.z0) as f64 + LOD_SHARPNESS_BIAS - s.frac as f64;
        if exponent <= TILE_FILTER_RATIO_EXONENT_MIN {
            return 1.0;
        }
        // The base sits at exponent 1 − frac and the blend walk one level up;
        // anything beyond reaches only the sampler's largest stride anyway.
        if exponent >= TILE_FILTER_RATIO_EXONENT_MAX {
            return Tile::MAX_SAMPLE_STRIDE as f32;
        }
        let whole = exponent.floor();
        let index = (exponent - whole) * TILE_EXP2_LUT_STEPS;
        let i = index as usize;
        let step = index - i as f64;
        let table = &*EXP2_LUT;
        // 2^whole is exact by construction (unit mantissa), and the fractional
        // part interpolates a 2^(i/steps) table; interpolation error stays
        // below ~3e-6 relative, invisible at 8-bit colors.
        let two = f64::from_bits((1023 + whole as u64) << 52);
        (table[i] + (table[i + 1] - table[i]) * step) as f32 * two as f32
    };
    let mut zz = start;
    while zz >= 0 {
        let n = (1u64 << zz) as f64;
        let tx = (s.u * n).floor().min(n - 1.0);
        let ty = (s.v * n).floor().min(n - 1.0);
        let k = make_key(prov, zz as u8, tx as u32, ty as u32, rel);
        if let Some(c) = loc.tile_color(k, s.dist, s.u * n - tx, s.v * n - ty, stride(zz)) {
            return (colour_match::matched(loc, prov, rel, s, c, zz), zz);
        }
        zz -= 1;
    }
    (MISSING_TILE_COLOR, -1)
}

fn shade_surface(
    surface: Surface,
    cfg: &RenderCfg,
    rel: u16,
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
    relief: Relief,
) -> Vec4 {
    if let Some(colour) = relief.colour {
        return finish_surface(colour, surface, relief, None);
    }
    if !cfg.level_blend {
        let natural = natural_level(&surface);
        let level = match cfg.fixed_level {
            Some(fixed) if (natural - fixed).abs() <= 1 => fixed,
            _ => natural,
        };
        let (col, _) = sample_chain(loc, cfg.provider, rel, level, &surface);
        let col = with_polar_cap(loc, cfg, &surface, col);
        return finish_surface(col, surface, relief, night_lights(loc, cfg, &surface));
    }
    let (mut col, _) = sample_chain(loc, cfg.provider, rel, surface.z0, &surface);
    let blend = if cfg.provider.is_imagery() {
        // Short fade at the end of the level band: with an oversampled base,
        // imagery stays sharp until the next level is almost fully in place.
        ((surface.frac - IMAGERY_ZOOM_FADE_START) / (1.0 - IMAGERY_ZOOM_FADE_START)).clamp(0.0, 1.0)
    } else {
        // Short fade at the end of the level band: text stays sharp until the
        // next level is almost fully in place.
        ((surface.frac - TEXT_ZOOM_FADE_START) / (1.0 - TEXT_ZOOM_FADE_START)).clamp(0.0, 1.0)
    };
    if blend > MIN_ZOOM_BLEND_FRACTION {
        let (c2, level) = sample_chain(loc, cfg.provider, rel, surface.z0 + 1, &surface);
        // Only blend when the finer level actually resolved. Blending a coarser
        // fallback back over the current image makes levels flash while tiles
        // load during zoom changes.
        if level == surface.z0 + 1 {
            col = col.lerp_monotonic(c2, blend);
        }
    }
    let col = with_polar_cap(loc, cfg, &surface, col);
    finish_surface(col, surface, relief, night_lights(loc, cfg, &surface))
}

/// A height's colour in the LiDAR view, opaque.
fn lidar_colour(lidar: LidarRelief, height_m: f32) -> Vec4 {
    if lidar.grey {
        return Vec3::splat(LIDAR_GREY).extend(1.0);
    }
    Vec3::from(lidar_height_colour(lidar.share(height_m))).extend(1.0)
}

/// The relief's part in a surface pixel's light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Relief {
    /// Hill shading without the sun (`terrain::Slope::chart_light`).
    chart: f32,
    /// With the sun: the cosine between the relief and the sun, its share of the sky,
    /// and the share of the sun's disc not hidden by relief.
    sun_cosine: Option<f64>,
    sky: f32,
    seen: f32,
    /// How far the ground's own horizon lies below the level one (radians,
    /// `terrain::horizon_dip`).
    dip: f64,
    /// A colour of its own in place of the imagery's: the LiDAR view's height colour.
    colour: Option<Vec4>,
}

impl Relief {
    pub(crate) const FLAT: Self = Self {
        chart: 1.0,
        sun_cosine: None,
        sky: 1.0,
        seen: 1.0,
        dip: 0.0,
        colour: None,
    };
}

/// Past the Web Mercator limit the polar imagery (see `polar`) takes over, fading in
/// just before it; while its tiles load, the stretched Mercator edge stays. Only under
/// satellite imagery: a street or topographic map keeps its own colours to its edge.
fn with_polar_cap(
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
    cfg: &RenderCfg,
    surface: &Surface,
    col: Vec4,
) -> Vec4 {
    // Earth Yesterday's own tiles cover the globe to the Mercator limit, over any
    // basemap: its day takes over from there only.
    let weight = match cfg.polar_day {
        Some(_) => f32::from(surface.lat.abs() >= polar::CAP_FULL_DEG),
        None if polar::under(cfg.provider) => polar::cap_weight(surface.lat),
        None => 0.0,
    };
    if weight <= 0.0 {
        return col;
    }
    polar::sample(loc, surface, cfg.polar_day, (cfg.provider, cfg.rel))
        .map_or(col, |polar| col.lerp_monotonic(polar, weight))
}

/// The single imagery level nearest a pixel's detail: its band, or the next one
/// past the middle of the band.
fn natural_level(surface: &Surface) -> i32 {
    surface.z0 + i32::from(surface.frac >= 0.5)
}

/// The imagery level most of the picture would use (`RenderCfg::fixed_level`), from
/// a sparse grid of the view's surface pixels. `None` when no pixel shows the ground.
pub fn dominant_level(w: usize, h: usize, basis: &Basis, cfg: &RenderCfg) -> Option<i32> {
    const SAMPLES_PER_SIDE: usize = 64;
    let rays = RayCaster::new(w, h, basis);
    let step = (w.max(h) / SAMPLES_PER_SIDE).max(1);
    let mut counts: HashMap<i32, usize> = HashMap::new();
    for y in (0..h).step_by(step) {
        for x in (0..w).step_by(step) {
            let ray = if rays.uses_unit_sphere() {
                rays.cast_model::<false>(x, y)[0]
            } else {
                rays.cast_model::<true>(x, y)[0]
            };
            if ray.discriminant < 0.0 || ray.camera_dot >= 0.0 {
                continue;
            }
            let surface = if rays.uses_unit_sphere() {
                surface::<false>(x, y, w, h, &ray, cfg, &rays)
            } else {
                surface::<true>(x, y, w, h, &ray, cfg, &rays)
            };
            *counts.entry(natural_level(&surface)).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|&(level, count)| (count, level))
        .map(|(level, _)| level)
}

/// Grid, lighting and the air over the imagery colour of a surface pixel.
fn finish_surface(mut col: Vec4, surface: Surface, relief: Relief, lights: Option<Vec4>) -> Vec4 {
    if surface.grid {
        col = col.lerp_monotonic(GRID_COLOR, GRID_BLEND);
    }
    // Sunlight that crossed much air is orange: the ground glows at the terminator,
    // and loses the colour again as the night's own light takes over.
    let sunlight = surface.air.map_or(Vec4::ONE, |(air, _)| {
        Vec4::ONE + (air.sunlight - Vec4::ONE) * (1.0 - surface.darkness)
    });
    let ground = col;
    let light = match surface.daylight {
        // Sun and sky apart: relief and shadows hide the sun's (`pixel::Daylight`).
        Some(daylight) => {
            // Orange to red on the horizon; the sky's blue turns it pink on snow.
            let sun = surface.air.map_or(Vec4::ONE, |(air, _)| air.sunlight);
            let gain = relief
                .sun_cosine
                .map_or(daylight.flat_cosine, |cosine| cosine as f32);
            daylight
                .raised(relief.dip)
                .light(sun, gain, relief.seen, relief.sky)
        }
        None => Vec4::splat(surface.shade * relief.chart),
    };
    col = col * light
        + Vec4::new(0.0, 0.0, surface.night, 0.0)
        + sunlight * Vec4::new(surface.glint, surface.glint, surface.glint, 0.0);
    // The lights glow where it is dark: the night side, or everywhere without the sun.
    if let Some(lights) = lights {
        col += town_light(lights, ground, surface.distance_km) * surface.darkness;
    }
    let col = match surface.air {
        Some((air, share)) => air.over(col, share),
        None => col,
    };
    // The aurora glows in the air in front.
    pixel::screen(col.truncate(), surface.aurora).extend(col.w)
}

/// What the night lights add to ground coloured `ground`. From afar their own glow; near
/// by, where one of their pixels is a whole quarter of a town and would paint it white,
/// they light the ground instead, whose streets and roofs stay to be seen.
fn town_light(lights: Vec4, ground: Vec4, distance_km: f32) -> Vec4 {
    let far =
        (distance_km / LIGHTS_NEAR_KM).max(1.0).log2() / (LIGHTS_FAR_KM / LIGHTS_NEAR_KM).log2();
    lights * (ground * TOWN_LIGHT).lerp_monotonic(Vec4::ONE, far.min(1.0))
}

/// The night lights are light on the ground nearer than the first (km), and a glow of
/// their own farther than the second.
const LIGHTS_NEAR_KM: f32 = 10.0;
const LIGHTS_FAR_KM: f32 = 160.0;
/// The ground's brightness under a town's full light, against that by day.
const TOWN_LIGHT: f32 = 0.6;

/// The night-lights colour under `surface`, when the layer is on and the pixel is
/// dark enough to show it. Its tiles stop at zoom 8; closer views magnify them.
fn night_lights(
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
    cfg: &RenderCfg,
    surface: &Surface,
) -> Option<Vec4> {
    let edition = cfg.night_lights?;
    if surface.darkness < MIN_NIGHT_LIGHTS_DARKNESS {
        return None;
    }
    let level = natural_level(surface).min(i32::from(Provider::NightLights.max_zoom()));
    let (col, found) = sample_chain(loc, Provider::NightLights, edition, level, surface);
    let lights = (found >= 0).then_some(col);
    // Past the Mercator limit the tiles end and the day imagery showed through as a
    // disc (user, 2026-11-18). There are no lights there: the tiles' own colour at
    // their edge takes over, as the day imagery's polar caps do.
    let cap = polar::cap_weight(surface.lat);
    if cap <= 0.0 {
        return lights;
    }
    let [r, g, b] = if surface.lat > 0.0 {
        NIGHT_LIGHTS_NORTH_EDGE
    } else {
        NIGHT_LIGHTS_SOUTH_EDGE
    };
    let edge = Vec4::new(r, g, b, COLOR_CHANNEL_MAX) / COLOR_CHANNEL_MAX;
    Some(lights.map_or(edge, |lights| lights.lerp(edge, cap)))
}

/// Black Marble's mean colour along its last rows of tiles (both editions, measured
/// 2026-11-18): dark sea toward the north pole, moonlit ice toward the south.
const NIGHT_LIGHTS_NORTH_EDGE: [f32; 3] = [4.0, 5.0, 15.0];
const NIGHT_LIGHTS_SOUTH_EDGE: [f32; 3] = [43.0, 51.0, 85.0];

/// Below this darkness (twilight's bright end) the lights are not sampled at all.
const MIN_NIGHT_LIGHTS_DARKNESS: f32 = 0.01;

/// The view angle per displayed pixel (see `pixel::surface`).
pub(crate) fn pixel_angle(h: usize, half_tan: f64, cfg: &RenderCfg) -> f64 {
    2.0 * half_tan * cfg.lod_scale as f64 / h as f64
}

/// The air as this frame's camera sees it, when the frame has an atmosphere.
fn frame_air(rays: &RayCaster, cfg: &RenderCfg) -> Option<atmosphere::Frame> {
    let (camera, radius) = (rays.camera(), rays.camera_len_squared.sqrt());
    let night = cfg.night_everywhere();
    cfg.atmo
        .then(|| atmosphere::Frame::shown(camera, radius, cfg.sun, night))
        .flatten()
        .map(|air| air.behind_ridge(cfg.sun_ridge.filter(|_| cfg.sun.is_some())))
}

/// The relief's sunlight along a row (`terrain::sun_light`): within a stretch wholly
/// lit or wholly in shadow every second pixel takes its left neighbour's, at the same
/// depth. The march toward the sun cost as much as the view's (2026-11-22); edges and
/// the soft margins round them are still marched for every pixel.
#[derive(Default)]
pub(crate) struct SunSeen {
    /// The last pixel's column, light and distance, and whether its light was its
    /// left neighbour's too.
    last: Option<(usize, f32, f64, bool)>,
}

/// Neighbours count as at the same depth within this share of the distance.
pub(crate) const SAME_DEPTH_SHARE: f64 = 0.02;

impl SunSeen {
    fn at(&mut self, x: usize, distance: f64, march: impl FnOnce() -> f32) -> f32 {
        let left = self.last.filter(|&(last_x, _, last_distance, _)| {
            last_x + 1 == x && (distance - last_distance).abs() <= distance * SAME_DEPTH_SHARE
        });
        let seen = match left {
            Some((_, value, _, true)) if x % 2 == 1 && (value == 0.0 || value == 1.0) => value,
            _ => march(),
        };
        let same = left.is_some_and(|(_, value, _, _)| value == seen);
        self.last = Some((x, seen, distance, same));
        seen
    }
}

/// Where a row's relief marches may start.
#[derive(Clone, Copy, Default)]
pub(crate) struct MarchStarts<'a> {
    /// Per block of pixels (`terrain::beam_starts`; empty without relief or with
    /// `pixels`).
    beams: &'a [f64],
    /// Per pixel, from the GPU (`gpu::relief`).
    pixels: Option<&'a [f32]>,
    /// Where the GPU met the ground and the share of the sun it saw there (-1: none).
    hits: Option<&'a [f32]>,
    seen: Option<&'a [f32]>,
    /// Where the CPU may take the GPU's ground as its own (1).
    trusted: Option<&'a [f32]>,
}

impl<'a> MarchStarts<'a> {
    /// Row `y`'s starts from the GPU's walk (`gpu::relief`: planes of `w × h`).
    #[cfg(feature = "gpu")]
    pub(crate) fn walked(walk: &'a [f32], w: usize, h: usize, y: usize) -> Self {
        let row = |part: usize| Some(&walk[part * w * h + y * w..][..w]);
        Self {
            beams: &[],
            pixels: row(0),
            hits: row(1),
            seen: row(2),
            trusted: row(3),
        }
    }
    /// The share of the sun the GPU saw at pixel `x`'s ground, when it met the ground
    /// within a texel of `distance` (where the CPU did).
    fn gpu_sun(&self, x: usize, distance: f64, pixel_angle: f64) -> Option<f32> {
        let (hit, seen) = (f64::from(self.hits?[x]), self.seen?[x]);
        let texel = distance * pixel_angle * terrain::DEM_PIXELS_PER_TEXEL;
        (hit >= 0.0 && seen >= 0.0 && (hit - distance).abs() <= texel).then_some(seen)
    }
    /// Where the GPU met pixel `x`'s ground, when the CPU may take it as its own.
    fn gpu_hit(&self, x: usize) -> Option<f64> {
        let hit = f64::from(self.hits?[x]);
        (hit >= 0.0 && self.trusted?[x] > 0.5).then_some(hit)
    }
}

/// How the march of `relief_hits` measures the ray's place on the map.
#[cfg(feature = "gpu")]
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum HitMarch {
    /// As a frame marches: what a start for the march must not pass.
    Frame,
    /// Exactly at every texel: what a ground the GPU found exactly is checked against.
    Exact,
}

/// How far each pixel's ray goes before the relief stops it, marched from the camera
/// (row by row; infinite where it meets none): what a start for the march must not
/// pass (`gpu::relief`'s self-check). With a sun, also the share of it seen there.
#[cfg(feature = "gpu")]
pub(crate) fn relief_hits(
    w: usize,
    h: usize,
    basis: &Basis,
    cfg: &RenderCfg,
    lookup: &(impl Fn(TileKey) -> Lookup + Sync),
    how: HitMarch,
) -> Vec<(f64, f32)> {
    let Some(relief) = cfg.terrain else {
        return vec![(f64::INFINITY, 1.0); w * h];
    };
    let rays = RayCaster::new(w, h, basis);
    let mut loc = Local {
        lookup,
        map: HashMap::default(),
        dem: Vec::new(),
        dem_placed: Vec::new(),
        dem_index: HashMap::default(),
        polar_shift: Default::default(),
        polar_heights: Default::default(),
        now: frame_now(),
    };
    let mut hits = Vec::with_capacity(w * h);
    for y in 0..h {
        for first_x in (0..w).step_by(RAY_LANES) {
            for ray in rays.cast(first_x, y).into_iter().take(w - first_x) {
                let hits_surface = ray.discriminant >= 0.0 && ray.camera_dot < 0.0;
                let march = if how == HitMarch::Exact {
                    terrain::march_exact
                } else {
                    terrain::march
                };
                hits.push(
                    match march(
                        &ray,
                        0.0,
                        hits_surface,
                        rays.camera(),
                        rays.model_geometry(),
                        relief,
                        pixel_angle(h, rays.half_tan(), cfg),
                        0.0,
                        &mut loc,
                    ) {
                        terrain::March::Hit(ground, _) => (
                            ground.distance,
                            cfg.sun.map_or(1.0, |sun| {
                                terrain::sun_light(
                                    &ground,
                                    sun,
                                    rays.model_geometry(),
                                    relief,
                                    pixel_angle(h, rays.half_tan(), cfg),
                                    &mut loc,
                                )
                            }),
                        ),
                        terrain::March::Floor | terrain::March::Miss => (f64::INFINITY, 1.0),
                    },
                );
            }
        }
    }
    hits
}

/// Renders row `y`.
fn render_row<const ELLIPSOID: bool>(
    y: usize,
    rays: &RayCaster,
    cfg: &RenderCfg,
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
    starts: MarchStarts,
    air: Option<&atmosphere::Frame>,
    row: &mut [u8],
) {
    let pixels: &mut [[u8; RGBA_CHANNELS]] = bytemuck::cast_slice_mut(row);
    let mut sun_seen = SunSeen::default();
    for (pack, pixels) in pixels.chunks_mut(RAY_LANES).enumerate() {
        let first_x = pack * RAY_LANES;
        let samples = rays.cast_model::<ELLIPSOID>(first_x, y);
        // A short final pack only shades real pixels; padded lanes make no lookups.
        for (lane, (pixel, ray)) in pixels.iter_mut().zip(samples).enumerate() {
            *pixel = pixel_colour::<ELLIPSOID>(
                first_x + lane,
                y,
                &ray,
                rays,
                cfg,
                loc,
                &starts,
                air,
                &mut sun_seen,
            );
        }
    }
}

/// Pixel `(x, y)`'s colour (`render_row`): the ground (the relief marched or taken
/// from the GPU's walk, or the surface), or the sky.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pixel_colour<const ELLIPSOID: bool>(
    x: usize,
    y: usize,
    ray: &rays::RaySample,
    rays: &RayCaster,
    cfg: &RenderCfg,
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
    starts: &MarchStarts,
    air: Option<&atmosphere::Frame>,
    sun_seen: &mut SunSeen,
) -> [u8; RGBA_CHANNELS] {
    let (w, h) = rays.pixels();
    let pixel_angle = pixel_angle(h, rays.half_tan(), cfg);
    let ray = *ray;
    let bb = ray.camera_dot;
    let disc = ray.discriminant;
    let hits_surface = disc >= 0.0 && bb < 0.0;
    let geometry = rays.model_geometry();
    let mut alpha = 1.0;
    let col = match cfg.terrain {
        // Relief: the ray is marched through the elevation model, which can
        // also stand above the horizon where the ellipsoid is missed.
        Some(relief) => {
            let offset = (x as f32 - w as f32 / 2.0, y as f32 - h as f32 / 2.0);
            let priority = offset.0 * offset.0 + offset.1 * offset.1;
            let met = starts.gpu_hit(x).and_then(|t| {
                terrain::met_at(
                    &ray,
                    t,
                    rays.camera(),
                    geometry,
                    relief,
                    pixel_angle,
                    priority,
                    loc,
                )
            });
            match met.unwrap_or_else(|| {
                terrain::march(
                    &ray,
                    match starts.pixels {
                        Some(pixels) => f64::from(pixels[x]),
                        None => starts
                            .beams
                            .get(x / terrain::BEAM_COLUMNS)
                            .copied()
                            .unwrap_or(0.0),
                    },
                    hits_surface,
                    rays.camera(),
                    geometry,
                    relief,
                    pixel_angle,
                    priority,
                    loc,
                )
            }) {
                terrain::March::Hit(ground, slope) => {
                    let light = match (cfg.lidar, cfg.sun) {
                        (Some(lidar), _) => {
                            let height = terrain::ground_height_m(&ground, geometry, relief);
                            Relief {
                                chart: slope.lidar_light(relief.fade),
                                colour: Some(lidar_colour(lidar, height as f32)),
                                ..Relief::FLAT
                            }
                        }
                        (None, Some(sun)) => Relief {
                            chart: 1.0,
                            sun_cosine: Some(slope.sun_cosine(ground.normal, sun, relief.fade)),
                            sky: slope.sky_share(relief.fade),
                            seen: match starts.gpu_sun(x, ground.distance, pixel_angle) {
                                Some(seen) => seen,
                                None => sun_seen.at(x, ground.distance, || {
                                    terrain::sun_light(
                                        &ground,
                                        sun,
                                        geometry,
                                        relief,
                                        pixel_angle,
                                        loc,
                                    )
                                }),
                            },
                            dip: terrain::horizon_dip(&ground, geometry, relief),
                            colour: None,
                        },
                        (None, None) => Relief {
                            chart: slope.chart_light(relief.fade),
                            sky: slope.sky_share(relief.fade),
                            ..Relief::FLAT
                        },
                    };
                    shade_surface(
                        with_air(
                            surface::<ELLIPSOID>(x, y, w, h, &ground, cfg, rays),
                            &ground,
                            air,
                        ),
                        cfg,
                        cfg.rel,
                        loc,
                        light,
                    )
                }
                terrain::March::Floor => shade_surface(
                    with_air(surface::<ELLIPSOID>(x, y, w, h, &ray, cfg, rays), &ray, air),
                    cfg,
                    cfg.rel,
                    loc,
                    Relief {
                        colour: cfg.lidar.map(|lidar| lidar_colour(lidar, 0.0)),
                        ..Relief::FLAT
                    },
                ),
                terrain::March::Miss => {
                    let sky = sky(&ray, rays, air, cfg);
                    alpha = sky.w;
                    sky
                }
            }
        }
        None if hits_surface => shade_surface(
            with_air(surface::<ELLIPSOID>(x, y, w, h, &ray, cfg, rays), &ray, air),
            cfg,
            cfg.rel,
            loc,
            // The LiDAR view from afar, above the relief: the global height map.
            match (cfg.lidar, terrain::far::shared()) {
                (Some(lidar), Some(far)) => {
                    let (height, chart) = terrain::far::ground(far, ray.normal);
                    Relief {
                        chart,
                        colour: Some(lidar_colour(lidar, height)),
                        ..Relief::FLAT
                    }
                }
                (Some(lidar), None) => Relief {
                    colour: Some(lidar_colour(lidar, 0.0)),
                    ..Relief::FLAT
                },
                (None, _) => Relief::FLAT,
            },
        ),
        None => {
            let sky = sky(&ray, rays, air, cfg);
            alpha = sky.w;
            sky
        }
    };
    let channels = col.clamp(Vec4::ZERO, Vec4::ONE) * COLOR_CHANNEL_MAX;
    [
        channels.x as u8,
        channels.y as u8,
        channels.z as u8,
        (alpha * COLOR_CHANNEL_MAX) as u8,
    ]
}

/// Renders an RGBA frame and queues missing tiles, coarse zoom levels first.
pub fn render_frame(
    w: usize,
    h: usize,
    basis: &Basis,
    cfg: &RenderCfg,
    cache: &TileCache,
) -> Vec<u8> {
    let frame = render_view(w, h, basis, cfg, cache);
    cache.prioritize_view(&frame.required_tiles());
    frame.pixels
}

pub struct RenderedView {
    pub pixels: Vec<u8>,
    /// Tiles that were unavailable when sampled, including work already pending.
    pub waiting: Vec<TileKey>,
    pub requests: Vec<TileKey>,
}

impl RenderedView {
    /// New misses and already-pending dependencies, in coarse-first order, the
    /// elevation first at each level: without it the GPU's walk gives up on its rays
    /// and the CPU draws the relief (a PowerVR phone over the Alps with 30–48 imagery
    /// downloads running: most walks gave up, 2026-11-26).
    pub fn required_tiles(&self) -> Vec<TileKey> {
        let mut keys = self.requests.clone();
        let admitted: std::collections::HashSet<_> = keys.iter().copied().collect();
        keys.extend(
            self.waiting
                .iter()
                .copied()
                .filter(|key| !admitted.contains(key)),
        );
        keys.sort_by_key(|&key| {
            let (provider, zoom, ..) = unkey(key);
            (
                zoom,
                provider != globecraft_data::tiles::Provider::TerrainDem,
            )
        });
        keys
    }
}

pub fn render_view(
    w: usize,
    h: usize,
    basis: &Basis,
    cfg: &RenderCfg,
    cache: &TileCache,
) -> RenderedView {
    render_view_into(w, h, basis, cfg, cache, Vec::new())
}

pub fn render_view_into(
    w: usize,
    h: usize,
    basis: &Basis,
    cfg: &RenderCfg,
    cache: &TileCache,
    buffer: Vec<u8>,
) -> RenderedView {
    render_rows_into(w, h, 0..h, basis, cfg, cache, buffer)
}

/// Rows `rows` of a `w`×`h` view: a strip of a picture too large to hold at once.
pub fn render_rows(
    w: usize,
    h: usize,
    rows: std::ops::Range<usize>,
    basis: &Basis,
    cfg: &RenderCfg,
    cache: &TileCache,
) -> RenderedView {
    render_rows_into(w, h, rows, basis, cfg, cache, Vec::new())
}

fn render_rows_into(
    w: usize,
    h: usize,
    rows: std::ops::Range<usize>,
    basis: &Basis,
    cfg: &RenderCfg,
    cache: &TileCache,
    buffer: Vec<u8>,
) -> RenderedView {
    render_relief_rows_into(w, h, rows, basis, cfg, cache, buffer, None).0
}

/// A whole view with relief whose marches start at `starts` (one per pixel, row by
/// row: how far each ray is known to stay above the relief, from the GPU's
/// `gpu::relief`), and the elevation tiles it held: the GPU's for the next frame.
#[cfg(feature = "gpu")]
pub(crate) fn render_relief_view_into(
    w: usize,
    h: usize,
    basis: &Basis,
    cfg: &RenderCfg,
    cache: &TileCache,
    buffer: Vec<u8>,
    starts: Option<&[f32]>,
) -> (RenderedView, Vec<TileKey>) {
    render_relief_rows_into(w, h, 0..h, basis, cfg, cache, buffer, starts)
}

#[allow(clippy::too_many_arguments)]
fn render_relief_rows_into(
    w: usize,
    h: usize,
    rows: std::ops::Range<usize>,
    basis: &Basis,
    cfg: &RenderCfg,
    cache: &TileCache,
    buffer: Vec<u8>,
    starts: Option<&[f32]>,
) -> (RenderedView, Vec<TileKey>) {
    let Pixels {
        pixels: buf,
        misses: mut list,
        waiting,
        relief_tiles,
    } = render_pixels_with(
        w,
        h,
        rows,
        basis,
        cfg,
        &|key| cache.lookup(key),
        buffer,
        starts,
    );

    // Request missing tiles: lowest zoom first, then closest to the center.
    list.sort_by(|a, b| {
        unkey(a.0)
            .1
            .cmp(&unkey(b.0).1)
            .then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
    });
    let requests = list.into_iter().map(|(key, _)| key).collect();
    (
        RenderedView {
            pixels: buf,
            waiting,
            requests,
        },
        relief_tiles,
    )
}

#[cfg(test)]
fn render_pixels(
    w: usize,
    h: usize,
    basis: &Basis,
    cfg: &RenderCfg,
    lookup: &(impl Fn(TileKey) -> Lookup + Sync),
) -> (Vec<u8>, Vec<(TileKey, f32)>) {
    let (pixels, misses, _) = render_pixels_tracked(w, h, basis, cfg, lookup);
    (pixels, misses)
}

#[cfg(test)]
fn render_pixels_tracked(
    w: usize,
    h: usize,
    basis: &Basis,
    cfg: &RenderCfg,
    lookup: &(impl Fn(TileKey) -> Lookup + Sync),
) -> (Vec<u8>, Vec<(TileKey, f32)>, Vec<TileKey>) {
    render_pixels_into(w, h, 0..h, basis, cfg, lookup, Vec::new())
}

#[cfg(any(test, feature = "gpu"))]
fn render_pixels_into(
    w: usize,
    h: usize,
    rows: std::ops::Range<usize>,
    basis: &Basis,
    cfg: &RenderCfg,
    lookup: &(impl Fn(TileKey) -> Lookup + Sync),
    buf: Vec<u8>,
) -> (Vec<u8>, Vec<(TileKey, f32)>, Vec<TileKey>) {
    let frame = render_pixels_with(w, h, rows, basis, cfg, lookup, buf, None);
    (frame.pixels, frame.misses, frame.waiting)
}

/// A frame's pixels, the tiles it missed (with the nearest pixel's priority) and
/// waited for, and the elevation tiles it looked for (`render_pixels_with`).
pub(crate) struct Pixels {
    pub(crate) pixels: Vec<u8>,
    pub(crate) misses: Vec<(TileKey, f32)>,
    pub(crate) waiting: Vec<TileKey>,
    pub(crate) relief_tiles: Vec<TileKey>,
}

/// `render_pixels_into` with the relief's march starts (see `render_relief_view_into`),
/// and the elevation tiles held.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_pixels_with(
    w: usize,
    h: usize,
    rows: std::ops::Range<usize>,
    basis: &Basis,
    cfg: &RenderCfg,
    lookup: &(impl Fn(TileKey) -> Lookup + Sync),
    mut buf: Vec<u8>,
    starts: Option<&[f32]>,
) -> Pixels {
    let first_row = rows.start;
    buf.resize(w * rows.len() * RGBA_CHANNELS, 0);
    let row_bytes = w * RGBA_CHANNELS;
    let rays = RayCaster::new(w, h, basis);
    let unit_sphere = rays.uses_unit_sphere();
    let air = frame_air(&rays, cfg);
    let now = frame_now();
    // The GPU's walk: four planes the march reads (`gpu::relief`), more after them.
    let starts = starts.filter(|starts| cfg.terrain.is_some() && starts.len() >= 4 * w * h);
    // A frame abandoned on the way (`cancel`) leaves its remaining batches undrawn.
    let cancel = cancel::flag();
    let per_batch: Vec<_> = buf
        .par_chunks_mut(row_bytes * ROWS_PER_TILE_BATCH)
        .enumerate()
        .map(|(batch, rows)| {
            if cancel::set(&cancel) {
                return (Vec::new(), Vec::new());
            }
            // Neighboring rows share tiles. Keep handles only for this small batch,
            // avoiding repeated Moka reads without retaining tiles between frames.
            let mut loc = Local {
                lookup,
                map: HashMap::default(),
                dem: Vec::new(),
                dem_placed: Vec::new(),
                dem_index: HashMap::default(),
                polar_shift: Default::default(),
                polar_heights: Default::default(),
                now,
            };
            let batch_first = first_row + batch * ROWS_PER_TILE_BATCH;
            let batch_rows = batch_first..batch_first + rows.len() / row_bytes;
            // Relief: one cone per block of pixels clears the open air first, unless
            // the GPU did for each pixel.
            let beams = match cfg.terrain {
                Some(relief) if starts.is_none() => terrain::beam_starts(
                    &rays,
                    w,
                    h,
                    batch_rows,
                    relief,
                    pixel_angle(h, rays.half_tan(), cfg),
                    &mut loc,
                ),
                _ => Vec::new(),
            };
            for (offset, row) in rows.chunks_mut(row_bytes).enumerate() {
                let y = first_row + batch * ROWS_PER_TILE_BATCH + offset;
                let gpu_row =
                    |part: usize| starts.map(|starts| &starts[part * w * h + y * w..][..w]);
                let marches = MarchStarts {
                    beams: &beams,
                    pixels: gpu_row(0),
                    hits: gpu_row(1),
                    seen: gpu_row(2),
                    trusted: gpu_row(3),
                };
                if unit_sphere {
                    render_row::<false>(y, &rays, cfg, &mut loc, marches, air.as_ref(), row);
                } else {
                    render_row::<true>(y, &rays, cfg, &mut loc, marches, air.as_ref(), row);
                }
            }
            // Missing ones too: the GPU's next walk must know that they are.
            let relief_tiles: Vec<TileKey> = (loc.map.keys().copied())
                .filter(|&key| globecraft_data::tiles::unkey(key).0 == Provider::TerrainDem)
                .collect();
            let misses: Vec<(TileKey, Option<f32>)> = loc
                .map
                .into_iter()
                .filter_map(|(key, tile)| match tile {
                    LocalTile::Ready(_) | LocalTile::Unavailable => None,
                    LocalTile::Pending => Some((key, None)),
                    LocalTile::Absent(distance) => Some((key, Some(distance))),
                })
                .collect();
            (misses, relief_tiles)
        })
        .collect();

    let mut misses: HashMap<TileKey, f32> = HashMap::new();
    let mut waiting = std::collections::HashSet::new();
    let mut relief_tiles = std::collections::HashSet::new();
    for (batch_misses, batch_tiles) in per_batch {
        relief_tiles.extend(batch_tiles);
        waiting.extend(batch_misses.iter().map(|entry| entry.0));
        for (k, distance) in batch_misses {
            if let Some(d) = distance {
                let e = misses.entry(k).or_insert(f32::MAX);
                *e = e.min(d);
            }
        }
    }
    Pixels {
        pixels: buf,
        misses: misses.into_iter().collect(),
        waiting: waiting.into_iter().collect(),
        relief_tiles: relief_tiles.into_iter().collect(),
    }
}

/// The moment a frame's growing tiles are drawn at; a test may hold it.
fn frame_now() -> std::time::Instant {
    #[cfg(test)]
    if let Some(held) = *HELD_NOW.lock().unwrap() {
        return held;
    }
    std::time::Instant::now()
}
#[cfg(test)]
static HELD_NOW: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

#[cfg(test)]
mod tests;

#[cfg(test)]
mod benchmarks;

pub mod aircraft;
pub mod aurora;
pub mod clouds;
pub mod ground_overlays;
pub mod horizon;
mod latest_worker;
pub mod planet;
pub mod scale_bar;
pub mod screen_raster;
pub mod sight;
mod sun_ridge;
pub use sun_ridge::SunRidge;
pub mod weather;

pub mod close_up;
pub mod night_sky;
pub mod panorama;
pub mod shape_view;
pub mod sky_craft;
pub mod sky_view;
pub mod solar_system;
pub mod space_paint;
pub mod space_view;
pub mod still;
pub mod street_photos;
pub mod street_plan;
pub mod stroll;
pub mod surface_weather;
pub mod symbols;
pub mod view;
pub mod webcams;
pub mod wind;

pub mod live_layers;
pub mod motion;
