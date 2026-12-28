//! Relief for the CPU ray caster: each view ray is marched through the elevation model
//! (Mapterhorn Terrarium tiles) until it hits the ground, so mountains hide what lies
//! behind them and stand against the sky up to the horizon.
//!
//! The march uses each tile's pyramid of block maxima (`globecraft_data::tiles::
//! Elevation`): while the ray is above a block's highest point it jumps to the block's
//! far edge, so open air and valleys cost a few steps and only the last texels before
//! the ground are walked one by one. The elevation level follows the distance, so the
//! far landscape uses coarse tiles. Missing tiles are requested with the pixel's screen
//! priority and drawn flat (at sea level) until they arrive.
//!
//! This replaced a 2.5D displacement (2026-10-26) that smeared imagery on tilted
//! views, had no occlusion and switched off toward the horizon.
use super::{Local, LocalTile, Lookup, Provider, TileKey, make_key, rays};
use crate::tuning::{SUN_RISE_START_COSINE, WEB_MERCATOR_MAX_LATITUDE_DEG};
use glam::DVec3;
use globecraft_core::{EARTH_RADIUS_M, earth_model::SurfaceGeometry};
use globecraft_data::tiles::{Elevation, Tile};
use std::f64::consts::PI;
use std::sync::Arc;

mod beam;
pub(crate) mod cap;
pub(crate) mod far;
pub(crate) use cap::PolarHeights;

/// Terrain is drawn below this camera altitude. From `TERRAIN_FADE_FROM_KM` up it
/// flattens with the altitude (`relief_fade`), so it is gone here: switched off at
/// once, a tilted view of the Alps lost its relief in one frame (user's recording,
/// 2026-11-17). 300 km made 150–300 km "ultra laggy" (mostly frames thrown away,
/// since fixed; relief frames also cost four to five flat ones); 150 km faded too
/// quickly, 200 km is nicer (user, 2026-11-17).
pub const TERRAIN_MAX_ALTITUDE_KM: f64 = 200.0;
/// Below this camera altitude relief stands at its full height.
const TERRAIN_FADE_FROM_KM: f64 = 100.0;
/// Without smoothing (`TerrainCfg::without_smoothing`), relief stands at its full
/// height below this altitude and is off above it: the cheapest relief.
const SHARP_RELIEF_MAX_ALTITUDE_KM: f64 = 150.0;

/// How many times farther the relief of the world shown reaches than the Earth's: as its
/// mountains stand higher against its size, they are seen from farther off.
fn reaches() -> f64 {
    /// From higher up the whole world is seen, and its relief costs without showing.
    const MOST: f64 = 12.0;
    let world = globecraft_core::body::shown();
    let highest = world.relief_m().map_or(0.0, |(_, ceiling)| ceiling);
    (highest / world.scale() / MAX_TERRAIN_M).clamp(1.0, MOST)
}

/// The highest camera altitude relief is drawn at, with or without smoothing.
pub fn relief_max_altitude_km(smooth: bool) -> f64 {
    reaches()
        * if smooth {
            TERRAIN_MAX_ALTITUDE_KM
        } else {
            SHARP_RELIEF_MAX_ALTITUDE_KM
        }
}

/// Relief at its full height (`relief_fade`).
pub const FULL_RELIEF: f32 = 1.0;

/// The share of its height relief stands at for a camera `altitude_km` high: 1 up to
/// `TERRAIN_FADE_FROM_KM`, easing to 0 at `TERRAIN_MAX_ALTITUDE_KM`; without
/// smoothing, 1 below `SHARP_RELIEF_MAX_ALTITUDE_KM` and 0 above.
pub fn relief_fade(altitude_km: f64, smooth: bool) -> f32 {
    let altitude_km = altitude_km / reaches();
    if !smooth {
        return if altitude_km <= SHARP_RELIEF_MAX_ALTITUDE_KM {
            1.0
        } else {
            0.0
        };
    }
    let t = ((altitude_km - TERRAIN_FADE_FROM_KM)
        / (TERRAIN_MAX_ALTITUDE_KM - TERRAIN_FADE_FROM_KM))
        .clamp(0.0, 1.0);
    (1.0 - t * t * (3.0 - 2.0 * t)) as f32
}
/// Accepted vertical exaggeration.
pub const MIN_EXAGGERATION: f32 = 0.5;
pub const MAX_EXAGGERATION: f32 = 3.0;

/// Finest elevation zoom requested (Mapterhorn's and the 0.5 m regional models' finest:
/// ~0.4 m a texel in Europe); finer imagery reuses its relief. Each level asked for
/// only as close as its texels cover two pixels, so a finer one adds tiles only
/// near a low camera (15 before 8 Dec, Julien: "raise zoom limit").
pub(crate) const DEM_MAX_ZOOM: i32 = 17;
/// Elevation texels per screen pixel along the ray: relief varies slowly, so a texel
/// may cover two pixels.
pub(crate) const DEM_PIXELS_PER_TEXEL: f64 = 2.0;
/// The finest elevation level of the world shown.
fn finest_level() -> i32 {
    let world = globecraft_core::body::shown();
    globecraft_data::tiles::worlds::finest_heights(world)
        .map_or(DEM_MAX_ZOOM, |finest| i32::from(finest).min(DEM_MAX_ZOOM))
}
/// Above every summit (Everest 8,849 m): rays higher than this cannot hit the ground.
pub(crate) const MAX_TERRAIN_M: f64 = 8_900.0;
/// The lowest and the highest the ground of `world` lies, metres in the globe's measure:
/// the Earth's from the sea's surface.
fn ground_range_m(world: globecraft_core::body::Body) -> (f64, f64) {
    if world == globecraft_core::body::Body::Earth {
        return (0.0, MAX_TERRAIN_M);
    }
    let (floor, ceiling) = world.relief_m().unwrap_or_default();
    (floor / world.scale(), ceiling / world.scale())
}
/// No ground of the world shown stands higher, metres in the globe's measure.
pub(crate) fn highest_ground_m() -> f64 {
    ground_range_m(globecraft_core::body::shown()).1
}
/// Steps per ray before it gives up and keeps the ellipsoid (a safety bound; typical
/// rays need tens).
const MAX_MARCH_STEPS: usize = 512;
/// Past a block edge by this much (texels), so the next step starts in the next block.
const BLOCK_EXIT_TEXELS: f64 = 1e-3;
/// The most that nudge may be along the ray (world units, about 6 cm): a ray that
/// barely moves across the map (looking straight down) must not leap past the ground.
const MAX_NUDGE: f64 = 1e-8;
/// Elevation tiles are 512 texels across (Mapterhorn).
pub(crate) const DEM_TILE_TEXELS: f64 = 512.0;
/// Linear steps between exact measurements, in texels.
const REANCHOR_TEXELS: f64 = 48.0;
/// The same for `march_exact`: measured exactly every texel, as the GPU's walk measures
/// every step (2026-11-24: of the grounds the GPU took past the frame's march's, three
/// in four were the frame's linear steps between measurements).
#[cfg(feature = "gpu")]
const EXACT_REANCHOR_TEXELS: f64 = 1.0;
/// Secant refinements of a hit between the last point above and the first below.
const HIT_REFINEMENTS: usize = 3;
/// Hill shading: light from the north-west and above, independent of real sunlight.
pub(crate) const LIGHT_UP: f64 = 0.7;
pub(crate) const LIGHT_NORTH: f64 = 0.55;
pub(crate) const LIGHT_WEST: f64 = 0.45;
pub(crate) const SHADE_BASE: f64 = 0.9;
pub(crate) const SHADE_GAIN: f64 = 0.7;
pub(crate) const MIN_SHADE: f64 = 0.58;
pub(crate) const MAX_SHADE: f64 = 1.25;
/// The LiDAR view's hill shading (`Slope::lidar_light`): the same light, the slopes
/// steepened this many times and the shade's range widened, for a survey's contrast
/// (banks, ditches and old fields read on ground that looks flat). Three times and
/// a gain of 1.5 left a town's roofs and walls pure white and black (Brixen,
/// 2026-12-09).
pub(crate) const LIDAR_SLOPE_GAIN: f64 = 2.0;
pub(crate) const LIDAR_SHADE_BASE: f64 = 0.95;
pub(crate) const LIDAR_SHADE_GAIN: f64 = 1.25;
pub(crate) const LIDAR_MIN_SHADE: f64 = 0.22;
pub(crate) const LIDAR_MAX_SHADE: f64 = 1.35;
/// Steepest slope (rise over run) the shading uses; cliffs beyond it shade the same.
pub(crate) const MAX_SLOPE: f64 = 5.0;
/// Keeps slope distances finite next to the poles.
pub(crate) const MIN_LATITUDE_COSINE: f64 = 0.015;

#[cfg(test)]
thread_local! {
    /// March steps and tile look-ups on this thread (probes).
    pub(crate) static COUNTS: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };
}

/// Terrain settings of a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainCfg {
    exaggeration: f64,
    /// `relief_fade`: the hill shading fades with the heights, or the view darkened
    /// and the shading appeared at once where relief switched on (user, 2026-11-17).
    pub(crate) fade: f32,
    /// Heights and shading blend between elevation levels, and arriving tiles grow
    /// in; off, each level and tile shows at once (Settings › Graphics, for speed).
    smooth: bool,
    /// The lowest the ground may lie, metres (before exaggeration): 0, the sea's
    /// surface, or `SEAFLOOR_DEPTH_M` below it while the Seafloor is shown.
    floor_m: f64,
    /// The highest it may stand, metres.
    ceiling_m: f64,
    /// The finest elevation level there is, `DEM_MAX_ZOOM` on the Earth. Asked for a
    /// finer one, another world's relief stood in for it everywhere, which the GPU's walk
    /// gives up on: the CPU drew a frame a second over Mars (Julien, 26 Dec 2026).
    finest: i32,
}

/// The deepest the ground lies with the Seafloor shown (the Challenger Deep, 10,935 m).
pub const SEAFLOOR_DEPTH_M: f64 = 11_000.0;

impl TerrainCfg {
    /// The exaggeration the heights stand at (after `fade`).
    pub(crate) fn exaggeration(self) -> f64 {
        self.exaggeration
    }
    /// Whether heights blend between levels (see `without_smoothing`).
    #[cfg(feature = "gpu")]
    pub(crate) fn smooth(self) -> bool {
        self.smooth
    }
    /// Relief with the given vertical exaggeration (clamped to the accepted range),
    /// flattened by `fade` (0–1, `relief_fade`).
    /// Whether the relief has faded out (the camera above `relief_max_altitude_km`):
    /// the LiDAR view then shows the global height map instead (`terrain::far`).
    pub fn faded_out(&self) -> bool {
        self.fade <= 0.0
    }
    pub fn new(exaggeration: f32, fade: f32) -> Self {
        let (floor_m, ceiling_m) = ground_range_m(globecraft_core::body::shown());
        Self {
            exaggeration: f64::from(exaggeration.clamp(MIN_EXAGGERATION, MAX_EXAGGERATION))
                * f64::from(fade.clamp(0.0, 1.0)),
            fade: fade.clamp(0.0, 1.0),
            smooth: true,
            floor_m,
            ceiling_m,
            finest: finest_level(),
        }
    }
    /// The finest elevation level there is.
    pub(crate) fn finest(self) -> i32 {
        self.finest
    }
    /// This relief with the ground below the sea's surface as deep as it lies (the
    /// Seafloor): rays go on under sea level to the sea's floor.
    pub fn with_seafloor(self) -> Self {
        Self {
            floor_m: self.floor_m.min(-SEAFLOOR_DEPTH_M),
            ..self
        }
    }
    /// How far down rays go (metres, ≤ 0): the sea's surface, or the Seafloor's depth.
    #[cfg(feature = "gpu")]
    pub(crate) fn floor_m(self) -> f64 {
        self.floor_m
    }
    /// How high the highest ground may stand, metres.
    #[cfg(feature = "gpu")]
    pub(crate) fn ceiling_m(self) -> f64 {
        self.ceiling_m
    }
    /// Whether the ground may lie below the sea's surface (`with_seafloor`).
    pub fn below_sea(self) -> bool {
        self.floor_m < 0.0
    }
    /// This relief without blending between levels or growing tiles in: faster.
    pub fn without_smoothing(self) -> Self {
        Self {
            smooth: false,
            ..self
        }
    }
}

/// What a view ray met.
pub(super) enum March {
    /// The ground: the ray moved to the hit, and the relief's slope there.
    Hit(rays::RaySample, Slope),
    /// No relief in the way before the globe's surface (sea level, or no elevation
    /// loaded): the ellipsoid hit stands.
    Floor,
    /// Nothing: sky.
    Miss,
}

/// The march toward the sun starts this high over the ground (metres, before
/// exaggeration), so the slope it leaves does not shade itself.
pub(crate) const SHADOW_LIFT_M: f64 = 20.0;
/// …and at least this many of the elevation texels it reads above it, times the
/// exaggeration: a coarser level's heights stand above the finer ground on slopes.
pub(crate) const SHADOW_LIFT_TEXELS: f64 = 1.5;
/// The march toward the sun reads the elevation this many times coarser than the
/// view: the shadow's edge is soft anyway, and it reads fewer, smaller tiles.
pub(crate) const SHADOW_DETAIL_COARSER: f64 = 4.0;
/// Tiles only the shadows need are asked for after the view's own.
const SHADOW_REQUEST_PRIORITY: f32 = f32::MAX;
/// The sun's angular radius: a ray this close to a ridge still sees part of the disc.
pub(crate) const SUN_RADIUS_RAD: f64 = 0.004_65;
/// How uncertain an elevation texel's height is, as a share of its width: a ray that
/// clears the ground by less than this sees the sun only in part. With a hard edge,
/// a low sun cast every far, coarse texel (200–400 m wide at sunrise) as a sharp
/// strip of shadow kilometres long, which jumped from block to block as the sun
/// rose (user's recording, 2026-11-20 22:48).
pub(crate) const SHADOW_SOFT_TEXEL_SHARE: f64 = 0.3;

/// What the march toward the sun learns on its way: the least clearance over the
/// ground, as a share of the margin within which the sun is partly hidden there (the
/// disc's own size seen from that far, and the heights' uncertainty). 1 or more: in
/// full sun.
pub(super) struct SunMargin {
    least: f64,
    /// The heights' share of the margin stays under half the lift the march starts
    /// with, so open ground in the sun keeps all of it.
    most_uncertain: f64,
}

impl SunMargin {
    fn new(lift: f64) -> Self {
        Self {
            least: f64::INFINITY,
            most_uncertain: lift / 2.0,
        }
    }
    /// The ray passes `clearance` over the ground `along` from where it started, over
    /// texels `texel` wide (both in Earth radii, the height as exaggerated).
    fn observe(&mut self, clearance: f64, along: f64, texel: f64, exaggeration: f64) {
        let margin = along * SUN_RADIUS_RAD
            + (texel * SHADOW_SOFT_TEXEL_SHARE * exaggeration).min(self.most_uncertain);
        if margin > 0.0 {
            self.least = self.least.min(clearance / margin);
        }
    }
    /// The share of the sun's light that gets through (0 to 1, eased).
    fn light(&self) -> f32 {
        let x = self.least.clamp(0.0, 1.0) as f32;
        x * x * (3.0 - 2.0 * x)
    }
}

/// The share of the sun's disc seen from `ground` (a relief hit, `hit.distance` from
/// the camera) past the relief toward the sun (`sun`, a unit vector): 0 in the
/// shadow, 1 in the sun, with the shadow faded as the relief is. Relief hides only the
/// sun's direct light (`pixel::Daylight`), which comes in as the sun rises, so the
/// shadows deepen with it instead of throwing whole valleys dark at once at sunrise
/// (user's recording, 2026-11-20 22:48).
pub(super) fn sun_light(
    hit: &rays::RaySample,
    sun: DVec3,
    geometry: SurfaceGeometry,
    terrain: TerrainCfg,
    pixel_angle: f64,
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
) -> f32 {
    let up = hit.normal;
    // Below the ground's own horizon there is no direct light to hide.
    if terrain.fade <= 0.0
        || sun.dot(up) + horizon_dip(hit, geometry, terrain) <= SUN_RISE_START_COSINE
    {
        return 1.0;
    }
    let to_world = terrain.exaggeration / EARTH_RADIUS_M;
    let texel = hit.distance * pixel_angle * SHADOW_DETAIL_COARSER * DEM_PIXELS_PER_TEXEL;
    let lift = (SHADOW_LIFT_M * to_world).max(texel * SHADOW_LIFT_TEXELS * terrain.exaggeration);
    let start = hit.point + up * lift;
    // The march picks its elevation level by the distance from where it starts: from
    // a point as far behind as the camera is, it reads the levels the view reads.
    let behind = hit.distance;
    let ray = rays::RaySample {
        direction: sun,
        ..*hit
    };
    let mut margin = SunMargin::new(lift);
    let sun_seen = match march_near(
        &ray,
        behind,
        false,
        start - sun * behind,
        geometry,
        terrain,
        pixel_angle * SHADOW_DETAIL_COARSER,
        SHADOW_REQUEST_PRIORITY,
        loc,
        Some(&mut margin),
        REANCHOR_TEXELS,
    ) {
        March::Hit(..) => 0.0,
        March::Floor | March::Miss => margin.light(),
    };
    1.0 - terrain.fade * (1.0 - sun_seen)
}

/// A loaded elevation tile (by its index in the batch's `Local::dem`) and where it sits.
#[derive(Clone, Copy)]
pub(super) struct Grid {
    index: usize,
    /// Tiles per side at the tile's level.
    n: f64,
    tx: f64,
    ty: f64,
    /// Texels per side.
    size: f64,
}

impl Grid {
    fn elevation<'a>(&self, dem: &'a [Arc<Tile>]) -> &'a Elevation {
        dem[self.index]
            .elevation()
            .expect("elevation tiles decode with heights")
    }
    /// Texel coordinates of `(u, v)` in this tile (outside `0..size` when not in it).
    fn texel(&self, (u, v): (f64, f64)) -> (f64, f64) {
        (
            (u * self.n - self.tx) * self.size,
            (v * self.n - self.ty) * self.size,
        )
    }
    /// The `(u, v)` of texel coordinates `(x, y)` of this tile.
    fn uv(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (
            (self.tx + x / self.size) / self.n,
            (self.ty + y / self.size) / self.n,
        )
    }
    fn contains(&self, (x, y): (f64, f64)) -> bool {
        (0.0..self.size).contains(&x) && (0.0..self.size).contains(&y)
    }
    /// How far along the straight line from texel position `from` to `to` (inside this
    /// tile) it enters the tile, as a share of the line: 0 when `from` is inside.
    fn entry(&self, from: (f64, f64), to: (f64, f64)) -> f64 {
        let axis = |a: f64, b: f64| {
            let edge = if a < 0.0 {
                0.0
            } else if a >= self.size {
                self.size
            } else {
                return 0.0;
            };
            ((edge - a) / (b - a)).clamp(0.0, 1.0)
        };
        axis(from.0, to.0).max(axis(from.1, to.1))
    }
    /// No bilinear height between `from` and `to` (`(u, v)` corners of a square no
    /// wider than this tile) is above this, in metres.
    fn top_between_m(&self, dem: &[Arc<Tile>], from: (f64, f64), to: (f64, f64)) -> f32 {
        let elevation = self.elevation(dem);
        let last = self.size - 1.0;
        let (x0, y0) = self.texel(from);
        let (x1, y1) = self.texel(to);
        let (x0, y0) = (x0.clamp(0.0, last), y0.clamp(0.0, last));
        let (x1, y1) = (x1.clamp(0.0, last), y1.clamp(0.0, last));
        // Blocks at least as wide as the square: it lies in at most two by two.
        let width = (x1 - x0).max(y1 - y0).max(1.0);
        let level = (width.log2().ceil() as usize).min(elevation.top_level());
        let (bx, by) = (
            (x0 as usize >> level, x1 as usize >> level),
            (y0 as usize >> level, y1 as usize >> level),
        );
        [(bx.0, by.0), (bx.1, by.0), (bx.0, by.1), (bx.1, by.1)]
            .into_iter()
            .map(|(bx, by)| elevation.block_max_m(level, bx, by))
            .fold(f32::MIN, f32::max)
    }
}

/// An elevation tile that arrived a moment ago: its relief grows from what stood
/// there before instead of snapping to its heights.
#[derive(Clone, Copy)]
struct Morph {
    /// 0 as the tile arrives to 1 when its own heights stand (`Tile::grown`).
    grown: f32,
    /// The coarser tile that stood in for it (its index in `Local::dem`), itself
    /// perhaps still growing; sea level when there was none.
    from: Option<usize>,
}

/// How many growing tiles down a tile's heights follow (its stand-in, and that
/// one's): below, a tile's own heights stand. Only a jump to a new place, every
/// level arriving at once, makes longer chains; followed all the way down at every
/// step, a frame there took minutes instead of a second (2026-11-17).
const MORPH_DEPTH: u8 = 2;

/// The elevation tile a ray is over.
#[derive(Clone, Copy)]
pub(super) struct DemTile {
    grid: Grid,
    morph: Option<Morph>,
}

impl std::ops::Deref for DemTile {
    type Target = Grid;
    fn deref(&self) -> &Grid {
        &self.grid
    }
}

/// The elevation tiles a batch holds: `placed[i]` says where `tiles[i]` sits.
#[derive(Clone, Copy)]
struct Held<'a> {
    tiles: &'a [Arc<Tile>],
    placed: &'a [DemTile],
}

impl<'a> Held<'a> {
    fn of<F>(loc: &'a Local<'_, F>) -> Self {
        Self {
            tiles: &loc.dem,
            placed: &loc.dem_placed,
        }
    }
}

impl DemTile {
    /// The growth this tile shows at `depth` down a chain of growing tiles: none
    /// from `MORPH_DEPTH` on.
    fn morph_at(&self, depth: u8) -> Option<Morph> {
        self.morph.filter(|_| depth < MORPH_DEPTH)
    }
    /// The height at `(u, v)`, in metres: this tile's, or on the way to it from
    /// the stand-in's.
    fn height_m(&self, held: Held, uv: (f64, f64)) -> f32 {
        self.height_at(held, uv, 0)
    }
    fn height_at(&self, held: Held, uv: (f64, f64), depth: u8) -> f32 {
        let (x, y) = self.texel(uv);
        let own = self.elevation(held.tiles).height_m(x, y);
        let Some(morph) = self.morph_at(depth) else {
            return own;
        };
        let before = morph
            .from
            .map_or(0.0, |from| held.placed[from].height_at(held, uv, depth + 1));
        before + (own - before) * morph.grown
    }
    /// No height in block `(bx, by)` of `level` is above this, in metres.
    #[inline]
    fn block_top_m(&self, held: Held, level: usize, bx: usize, by: usize) -> f32 {
        let own = self.elevation(held.tiles).block_max_m(level, bx, by);
        let Some(morph) = self.morph_at(0) else {
            return own;
        };
        let block = (1usize << level) as f64;
        let corner = |bx: usize, by: usize| self.uv((bx as f64 * block, by as f64 * block));
        own.max(Self::top_before_m(
            morph,
            held,
            corner(bx, by),
            corner(bx + 1, by + 1),
            0,
        ))
    }
    /// No height between `from` and `to` (`(u, v)` corners of a square inside this
    /// tile) is above this, in metres. A growing tile's heights lie between its own
    /// and its stand-in's, so under both tops.
    fn top_between_m(&self, held: Held, from: (f64, f64), to: (f64, f64)) -> f32 {
        self.top_between_at(held, from, to, 0)
    }
    fn top_between_at(&self, held: Held, from: (f64, f64), to: (f64, f64), depth: u8) -> f32 {
        let own = self.grid.top_between_m(held.tiles, from, to);
        self.morph_at(depth).map_or(own, |morph| {
            own.max(Self::top_before_m(morph, held, from, to, depth))
        })
    }
    /// `top_between_m` when the square lies inside this tile; `None` otherwise.
    fn top_within_m(&self, held: Held, from: (f64, f64), to: (f64, f64)) -> Option<f32> {
        let inside =
            |(x, y): (f64, f64)| (0.0..=self.size).contains(&x) && (0.0..=self.size).contains(&y);
        (inside(self.texel(from)) && inside(self.texel(to)))
            .then(|| self.top_between_m(held, from, to))
    }
    /// No height of this tile is above this over block `(x, y)` of `level` of the next
    /// finer level's elevation pyramid, numbered across that whole level: the same
    /// ground is one block of the level below here (half a texel at level 0). `None`
    /// when this tile is not of the next coarser level, or the block is not in it.
    fn top_over_finer_m(
        &self,
        held: Held,
        finer: i32,
        level: usize,
        (x, y): (usize, usize),
    ) -> Option<f32> {
        if self.level() != finer - 1 {
            return None;
        }
        let (level, x, y) = if level == 0 {
            (0, x / 2, y / 2)
        } else {
            (level - 1, x, y)
        };
        let per_tile = (self.size as usize) >> level;
        let (x0, y0) = (self.tx as usize * per_tile, self.ty as usize * per_tile);
        ((x0..x0 + per_tile).contains(&x) && (y0..y0 + per_tile).contains(&y))
            .then(|| self.block_top_m(held, level, x - x0, y - y0))
    }
    /// The tile's level.
    fn level(&self) -> i32 {
        self.n.log2().round() as i32
    }
    fn top_before_m(morph: Morph, held: Held, from: (f64, f64), to: (f64, f64), depth: u8) -> f32 {
        morph.from.map_or(0.0, |below| {
            held.placed[below].top_between_at(held, from, to, depth + 1)
        })
    }
    /// The slope at `uv`, on the way from the stand-in's while growing.
    fn shade(&self, held: Held, uv: (f64, f64), up: DVec3, to_world: f64) -> Slope {
        self.shade_at(held, uv, up, to_world, 0)
    }
    fn shade_at(&self, held: Held, uv: (f64, f64), up: DVec3, to_world: f64, depth: u8) -> Slope {
        let own = slope(&self.grid, self.elevation(held.tiles), uv, up, to_world);
        let Some(morph) = self.morph_at(depth) else {
            return own;
        };
        let before = morph.from.map_or(Slope::FLAT, |from| {
            held.placed[from].shade_at(held, uv, up, to_world, depth + 1)
        });
        before.lerp(own, f64::from(morph.grown))
    }
}

/// The finest loaded elevation tile at or below `zoom` under `(u, v)`. Missing levels are
/// recorded for the downloader with screen priority `dist`.
fn dem_tile(
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
    zoom: i32,
    (u, v): (f64, f64),
    dist: f32,
) -> Option<DemTile> {
    if !(0.0..=1.0).contains(&v) || !(0.0..1.0).contains(&u) {
        return None;
    }
    (0..=zoom.clamp(0, DEM_MAX_ZOOM))
        .rev()
        .find_map(|level| dem_tile_at(loc, level, (u, v), dist))
}

/// The elevation tile of `level` under `(u, v)`, when it is loaded; when it is
/// missing, it is recorded for the downloader with screen priority `dist`.
fn dem_tile_at(
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
    level: i32,
    (u, v): (f64, f64),
    dist: f32,
) -> Option<DemTile> {
    let n = (1u64 << level) as f64;
    let tx = (u * n).floor().min(n - 1.0);
    let ty = (v * n).floor().min(n - 1.0);
    let release = globecraft_data::tiles::worlds::elevation_release();
    let key = make_key(
        Provider::TerrainDem,
        level as u8,
        tx as u32,
        ty as u32,
        release,
    );
    if let Some(&index) = loc.dem_index.get(&key) {
        return Some(loc.dem_placed[index]);
    }
    let tile = loc
        .map
        .entry(key)
        .or_insert_with(|| match (loc.lookup)(key) {
            Lookup::Ready(tile) => LocalTile::Ready(tile),
            Lookup::Pending => LocalTile::Pending,
            Lookup::Absent => LocalTile::Absent(dist),
            Lookup::Unavailable => LocalTile::Unavailable,
        });
    let tile = match tile {
        LocalTile::Ready(tile) if tile.elevation().is_some() => tile.clone(),
        LocalTile::Ready(_) | LocalTile::Pending | LocalTile::Unavailable => return None,
        LocalTile::Absent(nearest) => {
            *nearest = nearest.min(dist);
            return None;
        }
    };
    let grown = tile.grown(loc.now);
    let morph = (grown < 1.0).then(|| Morph {
        grown,
        // What a frame drew here before this tile arrived.
        from: (0..level)
            .rev()
            .find_map(|level| dem_tile_at(loc, level, (u, v), dist))
            .map(|below| below.index),
    });
    let placed = DemTile {
        grid: Grid {
            index: loc.dem.len(),
            n,
            tx,
            ty,
            size: tile.elevation().map_or(0, Elevation::size) as f64,
        },
        morph,
    };
    loc.dem.push(tile);
    loc.dem_placed.push(placed);
    loc.dem_index.insert(key, placed.index);
    Some(placed)
}

/// Web Mercator texture coordinates of a surface normal, as `pixel::surface` computes them.
fn mercator_uv(normal: DVec3) -> (f64, f64) {
    let lon = normal.y.atan2(normal.x);
    let max_sine = WEB_MERCATOR_MAX_LATITUDE_DEG.to_radians().sin();
    let s = normal.z.clamp(-max_sine, max_sine);
    // Clamped: at the Mercator limit rounding would otherwise leave the tile range.
    let v = (0.5 - ((1.0 + s) / (1.0 - s)).ln() / (4.0 * PI)).clamp(0.0, 1.0);
    let u = lon / (2.0 * PI) + 0.5;
    (if u >= 1.0 { u - 1.0 } else { u.max(0.0) }, v)
}

/// Where along `origin + direction·t` a ray enters and leaves the surface grown by
/// `height` (world units); `None` when it passes outside.
fn shell_span(
    geometry: SurfaceGeometry,
    origin: DVec3,
    direction: DVec3,
    height: f64,
) -> Option<(f64, f64)> {
    let axes = geometry.axes() + DVec3::splat(height);
    let q = DVec3::ONE / (axes * axes);
    let a = direction.dot(q * direction);
    let b = origin.dot(q * direction);
    let c = origin.dot(q * origin) - 1.0;
    let disc = b * b - a * c;
    if disc < 0.0 || a <= 0.0 {
        return None;
    }
    let root = disc.sqrt();
    let (near, far) = ((-b - root) / a, (-b + root) / a);
    (far > 0.0).then_some((near.max(0.0), far))
}

/// How far below the level horizon the horizon of the ground at `hit` lies (radians):
/// from a height h over the sea it dips by √(2h/R), 2.9° from 8,000 m, so the peaks
/// take the sun minutes before the plain (alpenglow). Real heights, not exaggerated
/// ones; it fades with the relief.
pub(super) fn horizon_dip(
    hit: &rays::RaySample,
    geometry: SurfaceGeometry,
    terrain: TerrainCfg,
) -> f64 {
    let height = height_above(hit.point, geometry.inverse_axes_squared())
        / terrain.exaggeration.max(f64::MIN_POSITIVE);
    (2.0 * height.max(0.0)).sqrt() * f64::from(terrain.fade)
}

/// The ground's height at `hit` above the surface (metres, before exaggeration): what
/// the LiDAR view colours by.
pub(super) fn ground_height_m(
    hit: &rays::RaySample,
    geometry: SurfaceGeometry,
    terrain: TerrainCfg,
) -> f64 {
    height_above(hit.point, geometry.inverse_axes_squared())
        / terrain.exaggeration.max(f64::MIN_POSITIVE)
        * globecraft_core::EARTH_RADIUS_M
}

/// Where a march met the ground.
struct Found {
    t: f64,
    point: DVec3,
    normal: DVec3,
    uv: (f64, f64),
    latitude_cosine: f64,
}

/// The hit at `found` on `tile`: the ground's slope there, as the march shades it.
fn hit_on(
    ray: &rays::RaySample,
    tile: DemTile,
    found: Found,
    terrain: TerrainCfg,
    pixel_angle: f64,
    dist: f32,
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
) -> March {
    let Found {
        t,
        point,
        normal,
        uv,
        latitude_cosine,
    } = found;
    let to_world = terrain.exaggeration / EARTH_RADIUS_M;
    let held = Held::of(loc);
    let mut shade = if !terrain.smooth || tile.morph.is_none() {
        slope(&tile.grid, tile.elevation(held.tiles), uv, normal, to_world)
    } else {
        tile.shade(held, uv, normal, to_world)
    };
    // A finer level steepens the slopes, so the shading darkened at once where the
    // level changed, all over the view as it zoomed (user's recording, 2026-11-17).
    // It comes in with the zoom instead: from the next coarser level's at the change to
    // this level's one level on.
    let level = tile.n.log2().round() as i32;
    let toward = (dem_zoom_exact(t, pixel_angle, latitude_cosine, DEM_TILE_TEXELS)
        - f64::from(level))
    .clamp(0.0, 1.0) as f32;
    if toward < 1.0
        && terrain.smooth
        && level > 0
        && let Some(coarser) = dem_tile(loc, level - 1, uv, dist)
    {
        let held = Held::of(loc);
        let before = coarser.shade(held, uv, normal, to_world);
        shade = before.lerp(shade, f64::from(toward));
    }
    let shade = shade.faded(polar_fade(point) as f32);
    March::Hit(
        rays::RaySample {
            distance: t,
            point,
            normal,
            incidence: (-ray.direction.dot(normal)).max(0.0),
            ..*ray
        },
        shade,
    )
}

/// The hit where the GPU met the ground, `t` along `ray` from `origin`
/// (`gpu::relief`), shaded as the march would shade it, without the march: `None`
/// where the finest tile there is for that distance grows in in a way the GPU's walk does
/// not know, and the march decides.
#[allow(clippy::too_many_arguments)]
pub(super) fn met_at(
    ray: &rays::RaySample,
    t: f64,
    origin: DVec3,
    geometry: SurfaceGeometry,
    terrain: TerrainCfg,
    pixel_angle: f64,
    dist: f32,
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
) -> Option<March> {
    let point = origin + ray.direction * t;
    if polar_fade(point) < 1.0 {
        return None;
    }
    let normal = geometry.normal(point).normalize();
    let latitude_cosine = normal.x.hypot(normal.y);
    let zoom = (dem_zoom_exact(t, pixel_angle, latitude_cosine, DEM_TILE_TEXELS).floor() as i32)
        .clamp(0, terrain.finest);
    let uv = mercator_uv(normal);
    let tile = dem_tile(loc, zoom, uv, dist)?;
    // Growing in out of anything but the next coarser level is not for the GPU's blend.
    if terrain.smooth
        && let Some(morph) = tile.morph
        && morph
            .from
            .is_none_or(|from| loc.dem_placed[from].level() != tile.level() - 1)
    {
        return None;
    }
    let found = Found {
        t,
        point,
        normal,
        uv,
        latitude_cosine,
    };
    Some(hit_on(ray, tile, found, terrain, pixel_angle, dist, loc))
}

/// Elevation tiles end at Web Mercator's limit (85.05°): past it each tile's edge row
/// stood for all the land to the pole, as ridges along the meridians that cast long
/// slabs of shadow (Julien's recording over Antarctica, 2026-11-22). Past the limit
/// the relief eases down to the globe's surface over this much more of the latitude's
/// sine (about 1.5°, 170 km: a slope of a degree under Antarctica's plateau), read from
/// a coarse level (`POLAR_RELIEF_ZOOM`, a texel of about 1.5 km there) whose edge row
/// changes slowly along the parallel; the polar caps' imagery lies there.
const POLAR_RELIEF_FADE_SINE: f64 = 0.001_9;
const POLAR_RELIEF_ZOOM: i32 = 2;

/// How much of its height the relief at `point` stands at (see
/// `POLAR_RELIEF_FADE_SINE`). Lower ground only: the block maxima still hold above it.
fn polar_fade(point: DVec3) -> f64 {
    let limit = WEB_MERCATOR_MAX_LATITUDE_DEG.to_radians().sin();
    let past = (point.z.abs() / point.length() - limit) / POLAR_RELIEF_FADE_SINE;
    if past <= 0.0 {
        return 1.0;
    }
    let past = past.min(1.0);
    // Just past the limit a little less than whole, so the coarse level takes over.
    (1.0 - past * past * (3.0 - 2.0 * past)).min(1.0 - f64::EPSILON)
}

/// Height above the surface (world units) of `point`: the algebraic distance to the
/// ellipsoid scaled to a height, within metres of the geodetic height at every
/// elevation on Earth.
#[inline]
fn height_above(point: DVec3, q: DVec3) -> f64 {
    let g = point.dot(point * q).sqrt();
    point.length() * (1.0 - 1.0 / g)
}

/// Where the ray was last measured exactly: Mercator coordinates and their rate along
/// the ray, so the steps in between move linearly (exact trigonometry per step was
/// most of the cost).
struct Anchor {
    t: f64,
    uv: (f64, f64),
    duv: (f64, f64),
    /// Rate of height gain along the ray (negative while descending).
    climb: f64,
    latitude_cosine: f64,
}

impl Anchor {
    fn at(geometry: SurfaceGeometry, origin: DVec3, direction: DVec3, t: f64) -> Self {
        let point = origin + direction * t;
        let normal = geometry.normal(point).normalize();
        let uv = mercator_uv(normal);
        // The normal turns as the ray moves sideways over the curved surface: its rate
        // is the direction's part across the normal, over the distance from the centre
        // (exact on a sphere; the ellipsoid's flattening changes it by a fraction of a
        // percent). Mercator's derivatives follow from that rate.
        let turn = (direction - normal * direction.dot(normal)) / point.length();
        let across_sq = (normal.x * normal.x + normal.y * normal.y).max(1e-24);
        let dlon = (normal.x * turn.y - normal.y * turn.x) / across_sq;
        let sine = normal.z.clamp(-0.999_999, 0.999_999);
        let dv = -turn.z / ((1.0 - sine * sine) * 2.0 * PI);
        Self {
            t,
            uv,
            duv: (dlon / (2.0 * PI), dv),
            climb: direction.dot(normal),
            latitude_cosine: across_sq.sqrt(),
        }
    }
    #[inline]
    fn uv(&self, t: f64) -> (f64, f64) {
        let dt = t - self.t;
        let mut u = self.uv.0 + self.duv.0 * dt;
        if u < 0.0 {
            u += 1.0;
        } else if u >= 1.0 {
            u -= 1.0;
        }
        (u, (self.uv.1 + self.duv.1 * dt).clamp(0.0, 1.0))
    }
}

/// The elevation level along a ray and how far its own heights stand: 0 where it
/// takes over from the next coarser level, 1 from `HEIGHT_BLEND_LEVELS` levels on.
/// Heights blend between the two levels by it, so they change with the zoom instead of
/// at once where the level changes (user, 2026-11-17). The zoom falls with the
/// logarithm of the distance, so where each level starts, blends and ends is worked
/// out once per level; the march asks at every step.
pub(super) struct ZoomTrack {
    finest: i32,
    level: i32,
    /// A distance and its exact zoom, which the others follow from.
    t0: f64,
    zoom0: f64,
    /// The level holds from `nearest` to `until`, blending from `blend_from` on.
    nearest: f64,
    blend_from: f64,
    until: f64,
}

impl ZoomTrack {
    pub(super) fn new(finest: i32) -> Self {
        Self {
            finest,
            level: 0,
            t0: 0.0,
            zoom0: 0.0,
            nearest: f64::INFINITY,
            blend_from: 0.0,
            until: f64::NEG_INFINITY,
        }
    }
    /// The level for a point `t` away and its weight (see the type).
    pub(super) fn at(&mut self, t: f64, pixel_angle: f64, latitude_cosine: f64) -> (i32, f64) {
        if !(self.nearest..=self.until).contains(&t) {
            let zoom = dem_zoom_exact(t, pixel_angle, latitude_cosine, DEM_TILE_TEXELS);
            let level = (zoom.floor() as i32).clamp(0, self.finest);
            // The distance at which the zoom is `z`.
            let at = |z: f64| t * (zoom - z).exp2();
            *self = Self {
                finest: self.finest,
                level,
                t0: t,
                zoom0: zoom,
                nearest: if level == self.finest {
                    0.0
                } else {
                    at(f64::from(level + 1))
                },
                blend_from: at(f64::from(level) + HEIGHT_BLEND_LEVELS),
                until: if level == 0 {
                    f64::INFINITY
                } else {
                    at(f64::from(level))
                },
            };
        }
        if t < self.blend_from {
            return (self.level, 1.0);
        }
        let zoom = self.zoom0 - (t / self.t0).log2();
        (
            self.level,
            ((zoom - f64::from(self.level)) / HEIGHT_BLEND_LEVELS).clamp(0.0, 1.0),
        )
    }
}

/// How much of a level's zoom range its heights take to grow out of the coarser
/// level's: over the zoom of about 15 % more distance. Blending over the whole level
/// made relief frames twice as slow; 0.3 cost 12–21 % in tilted views, 0.15 4–12 %
/// (`terrain_views`, 2026-11-17).
pub(crate) const HEIGHT_BLEND_LEVELS: f64 = 0.2;

/// The elevation zoom for a point `t` away, before it is rounded down to a level:
/// texels of about `DEM_PIXELS_PER_TEXEL` pixels, given the angle per pixel
/// `pixel_angle`.
fn dem_zoom_exact(t: f64, pixel_angle: f64, latitude_cosine: f64, tile_texels: f64) -> f64 {
    let metres_per_pixel = (t * EARTH_RADIUS_M * pixel_angle).max(0.01);
    let texel_m = metres_per_pixel * DEM_PIXELS_PER_TEXEL;
    (2.0 * PI * EARTH_RADIUS_M * latitude_cosine.max(MIN_LATITUDE_COSINE) / (tile_texels * texel_m))
        .log2()
}

/// Where the rays of each block of pixels in rows `rows` may start their march: for
/// every `BEAM_PX` columns, the distance below which no ray of the block meets the
/// relief (see `beam`). Index with `x / BEAM_PX`.
#[allow(clippy::too_many_arguments)]
pub(super) fn beam_starts(
    rays: &rays::RayCaster,
    w: usize,
    h: usize,
    rows: std::ops::Range<usize>,
    terrain: TerrainCfg,
    pixel_angle: f64,
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
) -> Vec<f64> {
    let (top, bottom) = (rows.start, rows.end.saturating_sub(1));
    (0..w)
        .step_by(beam::BEAM_PX)
        .map(|left| {
            let right = (left + beam::BEAM_PX).min(w) - 1;
            let cone = beam::Cone::around([
                rays.direction(left, top),
                rays.direction(right, top),
                rays.direction(left, bottom),
                rays.direction(right, bottom),
            ]);
            let offset = (
                (left + right) as f32 / 2.0 - w as f32 / 2.0,
                (top + bottom) as f32 / 2.0 - h as f32 / 2.0,
            );
            beam::clear_distance(
                cone,
                rays.camera(),
                rays.model_geometry(),
                terrain,
                pixel_angle,
                offset.0 * offset.0 + offset.1 * offset.1,
                loc,
            )
        })
        .collect()
}

/// Columns per entry of `beam_starts`.
pub(super) const BEAM_COLUMNS: usize = beam::BEAM_PX;

/// Marches `ray` from the camera at `origin` through the relief. `hits_surface` says
/// whether the ray meets the ellipsoid (at `ray.distance`); `pixel_angle` is the view
/// angle per displayed pixel; `dist` the pixel's screen priority for tile requests;
/// `start` a distance the ray is known to stay above the relief until (`beam_starts`).
#[allow(clippy::too_many_arguments)]
pub(super) fn march(
    ray: &rays::RaySample,
    start: f64,
    hits_surface: bool,
    origin: DVec3,
    geometry: SurfaceGeometry,
    terrain: TerrainCfg,
    pixel_angle: f64,
    dist: f32,
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
) -> March {
    march_near(
        ray,
        start,
        hits_surface,
        origin,
        geometry,
        terrain,
        pixel_angle,
        dist,
        loc,
        None,
        REANCHOR_TEXELS,
    )
}

/// `march` measured exactly at every texel (`EXACT_REANCHOR_TEXELS`): slower, for the
/// checks of the grounds the GPU found (`relief_hits` with `HitMarch::Exact`).
#[cfg(feature = "gpu")]
#[allow(clippy::too_many_arguments)]
pub(super) fn march_exact(
    ray: &rays::RaySample,
    start: f64,
    hits_surface: bool,
    origin: DVec3,
    geometry: SurfaceGeometry,
    terrain: TerrainCfg,
    pixel_angle: f64,
    dist: f32,
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
) -> March {
    march_near(
        ray,
        start,
        hits_surface,
        origin,
        geometry,
        terrain,
        pixel_angle,
        dist,
        loc,
        None,
        EXACT_REANCHOR_TEXELS,
    )
}

/// [`march`], noting in `margin` how near the ground the ray passes (the march
/// toward the sun).
#[allow(clippy::too_many_arguments)]
fn march_near(
    ray: &rays::RaySample,
    start: f64,
    hits_surface: bool,
    origin: DVec3,
    geometry: SurfaceGeometry,
    terrain: TerrainCfg,
    pixel_angle: f64,
    dist: f32,
    loc: &mut Local<impl Fn(TileKey) -> Lookup>,
    mut margin: Option<&mut SunMargin>,
    reanchor_texels: f64,
) -> March {
    let direction = ray.direction;
    let to_world = terrain.exaggeration / EARTH_RADIUS_M;
    let ceiling = terrain.ceiling_m * to_world;
    let Some((enter, leave)) = shell_span(geometry, origin, direction, ceiling) else {
        return if hits_surface {
            March::Floor
        } else {
            March::Miss
        };
    };
    // Below the sea's surface (the Seafloor) the march goes on to the deepest floor.
    let floor = terrain.floor_m * to_world;
    let deep_end = (floor < 0.0)
        .then(|| shell_span(geometry, origin, direction, floor))
        .flatten()
        .map(|(near, _)| near);
    let end = match (hits_surface, deep_end) {
        (true, Some(deep)) => deep.min(leave),
        // It goes under the sea's surface and comes up again.
        (true, None) if floor < 0.0 => leave,
        (true, None) => ray.distance.min(leave),
        (false, _) => leave,
    };
    // Where the ground lies deep, a ray may pass over it all though it meets the sea's
    // surface: painted there, that surface stood behind Mars' plains as a flat band
    // (Julien, 26 Dec 2026). Only where no heights are known does it stand for the ground.
    let mut unknown = floor >= 0.0 || deep_end.is_some();
    let q = geometry.inverse_axes_squared();
    let mut t = enter.max(start);
    // The last point known to be above the ground and its clearance, for the hit.
    let mut above: Option<(f64, f64)> = None;
    let mut current: Option<DemTile> = None;
    let mut looked_up: Option<i32> = None;
    let mut anchor = Anchor::at(geometry, origin, direction, t);
    // The next coarser level's tile under the ray, which the heights blend from.
    // Looked up once a blend needs it (`Some(None)`: there is none).
    let mut coarser: Option<Option<DemTile>> = None;
    let mut levels = ZoomTrack::new(terrain.finest);
    // The march may climb one level coarser per step (the classic max-mipmap walk).
    let mut start_level = usize::MAX;
    for _ in 0..MAX_MARCH_STEPS {
        #[cfg(test)]
        COUNTS.with(|c| c.set((c.get().0 + 1, c.get().1)));
        if t >= end {
            break;
        }
        let point = origin + direction * t;
        let height = height_above(point, q);
        if height <= floor.min(0.0) {
            break;
        }
        // Past Web Mercator's limit the global height map stands for the land.
        if cap::past_limit(point, q)
            && let Some(caps) = loc.polar_heights.get()
        {
            match cap::walk(
                caps,
                ray,
                t,
                end,
                start,
                origin,
                geometry,
                terrain,
                margin.as_deref_mut(),
            ) {
                cap::CapWalk::Met(met) => return met,
                cap::CapWalk::Ended => break,
                cap::CapWalk::Left(left) => {
                    t = left;
                    anchor = Anchor::at(geometry, origin, direction, t);
                    current = None;
                    looked_up = None;
                    coarser = None;
                    start_level = usize::MAX;
                    // Clear of the cap's ground, not known to be of the tiles'.
                    above = None;
                    continue;
                }
            }
        }
        let (zoom, weight) = levels.at(t, pixel_angle, anchor.latitude_cosine);
        let weight = if terrain.smooth { weight } else { 1.0 };
        // Past Web Mercator's limit only a coarse level's edge row stands for the land.
        let (zoom, weight) = if polar_fade(point) < 1.0 {
            (zoom.min(POLAR_RELIEF_ZOOM), 1.0)
        } else {
            (zoom, weight)
        };
        let mut uv = anchor.uv(t);
        // Keep the tile while it covers the point and the wanted zoom holds (it may be
        // a coarser stand-in for a missing tile); look again otherwise.
        let reuse = looked_up == Some(zoom)
            && current
                .as_ref()
                .is_some_and(|tile| tile.contains(tile.texel(uv)));
        if !reuse {
            #[cfg(test)]
            COUNTS.with(|c| c.set((c.get().0, c.get().1 + 1)));
            current = dem_tile(loc, zoom, uv, dist);
            looked_up = current.is_some().then_some(zoom);
            start_level = usize::MAX;
            coarser = None;
        }
        // A stand-in for a missing level shows its own heights.
        let blend = if weight < 1.0 && zoom > 0 && current.is_some_and(|tile| tile.level() == zoom)
        {
            *coarser.get_or_insert_with(|| dem_tile(loc, zoom - 1, uv, dist))
        } else {
            None
        };
        let Some(tile) = current.as_ref() else {
            // No elevation here yet: flat at sea level until this zoom's tile area ends
            // (with the Seafloor, the ray stops at the sea's surface there).
            if height <= 0.0 {
                unknown = true;
                break;
            }
            let n = (1u64 << zoom) as f64;
            let (x, y) = (uv.0 * n, uv.1 * n);
            let (vx, vy) = (anchor.duv.0 * n, anchor.duv.1 * n);
            above = Some((t, height));
            t += block_exit(x - (x as u64) as f64, y - (y as u64) as f64, 1.0, vx, vy)
                + (BLOCK_EXIT_TEXELS / ((vx * vx + vy * vy).sqrt() * DEM_TILE_TEXELS).max(1e-12))
                    .min(MAX_NUDGE);
            continue;
        };
        let tile = *tile;
        let held = Held::of(loc);
        // The tile's own heights: all there is to it once it has grown in.
        let elevation = tile.elevation(held.tiles);
        let grown = !terrain.smooth || tile.morph.is_none();
        let (vx, vy) = (
            anchor.duv.0 * tile.n * tile.size,
            anchor.duv.1 * tile.n * tile.size,
        );
        let speed = (vx * vx + vy * vy).sqrt().max(1e-12);
        // Linear texel positions drift on long jumps: measure exactly again.
        if (t - anchor.t) * speed > reanchor_texels {
            anchor = Anchor::at(geometry, origin, direction, t);
            uv = anchor.uv;
        }
        let (x, y) = tile.texel(uv);
        // The coarsest block the ray is above.
        let (ix, iy) = (x as usize, y as usize);
        let mut clear = None;
        for level in (0..=elevation.top_level().min(start_level)).rev() {
            let (bx, by) = (ix >> level, iy >> level);
            let mut top = if grown {
                elevation.block_max_m(level, bx, by)
            } else {
                tile.block_top_m(held, level, bx, by)
            };
            // Blended heights lie under both levels' tops.
            if let Some(coarser) = blend
                && height > f64::from(top) * to_world
            {
                let per_tile = (tile.size as usize) >> level;
                let whole = (
                    tile.tx as usize * per_tile + bx,
                    tile.ty as usize * per_tile + by,
                );
                let coarse = coarser
                    .top_over_finer_m(held, tile.level(), level, whole)
                    .or_else(|| {
                        let block = (1usize << level) as f64;
                        let corner =
                            |bx: usize, by: usize| tile.uv((bx as f64 * block, by as f64 * block));
                        coarser.top_within_m(held, corner(bx, by), corner(bx + 1, by + 1))
                    });
                top = top.max(coarse.unwrap_or(f32::MAX));
            }
            // Past the Mercator limit the faded heights rise toward the surface: ground
            // below the sea's surface may stand above its block's top there.
            let top = if floor < 0.0 && polar_fade(point) < 1.0 {
                top.max(0.0)
            } else {
                top
            };
            let top = f64::from(top) * to_world;
            if height > top {
                clear = Some((level, bx, by, top));
                break;
            }
        }
        match clear {
            Some((level, bx, by, top)) => {
                let block = (1usize << level) as f64;
                let mut step =
                    block_exit(x - bx as f64 * block, y - by as f64 * block, block, vx, vy);
                if anchor.climb < 0.0 {
                    step = step.min((height - top) / -anchor.climb);
                }
                above = Some((t, height - top));
                t += step + (BLOCK_EXIT_TEXELS / speed).min(MAX_NUDGE);
                start_level = level + 1;
            }
            None => {
                let own_m = |uv: (f64, f64)| {
                    if grown {
                        let (x, y) = tile.texel(uv);
                        elevation.height_m(x, y)
                    } else {
                        tile.height_m(held, uv)
                    }
                };
                let ground_m = |uv: (f64, f64)| match blend {
                    Some(coarser) => {
                        let from = coarser.height_m(held, uv);
                        from + (own_m(uv) - from) * weight as f32
                    }
                    None => own_m(uv),
                };
                let ground = f64::from(ground_m(uv)) * to_world * polar_fade(point);
                if height <= ground {
                    // Toward the sun only whether it is hidden counts: no exact hit,
                    // no slope (a fifth of that march's cost).
                    if margin.is_some() {
                        return March::Hit(*ray, Slope::FLAT);
                    }
                    let clearance = |t: f64| {
                        let point = origin + direction * t;
                        height_above(point, q)
                            - f64::from(ground_m(anchor.uv(t))) * to_world * polar_fade(point)
                    };
                    // The last point above may lie in the tile before, where this tile's
                    // heights stand only as its edge row: the ground is looked for from
                    // where the ray enters this tile (the stretch before it was clear).
                    // Refined across the edge, rays met the ground in mid-air before
                    // a seam (found by the GPU's walk, 2026-11-23).
                    let entered = above.map(|(from, clear)| {
                        let share =
                            tile.entry(tile.texel(anchor.uv(from)), tile.texel(anchor.uv(t)));
                        let entry = from + (t - from) * share;
                        if share > 0.0 {
                            (entry, clearance(entry))
                        } else {
                            (from, clear)
                        }
                    });
                    let t = match entered {
                        Some((entry, clear)) if clear <= 0.0 => entry,
                        _ => refine(entered, t, height - ground, clearance),
                    };
                    let point = origin + direction * t;
                    let normal = geometry.normal(point).normalize();
                    let uv = anchor.uv(t);
                    let found = Found {
                        t,
                        point,
                        normal,
                        uv,
                        latitude_cosine: anchor.latitude_cosine,
                    };
                    return hit_on(ray, tile, found, terrain, pixel_angle, dist, loc);
                }
                above = Some((t, height - ground));
                if let Some(margin) = margin.as_deref_mut() {
                    let texel = 2.0 * PI * anchor.latitude_cosine / (tile.n * tile.size);
                    margin.observe(height - ground, t - start, texel, terrain.exaggeration);
                }
                // To the edge of the heights' bilinear cell (and the texel's where the
                // coarser level blends in: its cells end there), or down to the
                // ground's height here when that comes first (a steep ray barely
                // crosses texels); a step that ends below the ground is a hit, refined
                // between the two points. The ground bends at the cells' edges (the
                // texels' middles): steps to the texels' edges passed over ridges
                // thinner than a texel, teeth over steep towers' silhouettes (Julien's
                // recording in the Saxon Switzerland, 2026-12-02).
                let (cx, cy) = (x - 0.5, y - 0.5);
                let mut step = block_exit(cx - cx.floor(), cy - cy.floor(), 1.0, vx, vy);
                if blend.is_some() {
                    step = step.min(block_exit(x - ix as f64, y - iy as f64, 1.0, vx, vy));
                }
                if anchor.climb < 0.0 {
                    step = step.min((height - ground) / -anchor.climb);
                }
                t += step + (BLOCK_EXIT_TEXELS / speed).min(MAX_NUDGE);
                start_level = 1;
            }
        }
    }
    if hits_surface && unknown {
        March::Floor
    } else {
        March::Miss
    }
}

/// Distance along the ray to leave a block `block` texels wide, from `(x, y)` inside
/// it, at texel velocity `(vx, vy)` per unit of distance.
fn block_exit(x: f64, y: f64, block: f64, vx: f64, vy: f64) -> f64 {
    let axis = |position: f64, velocity: f64| {
        if velocity > 0.0 {
            (block - position) / velocity
        } else if velocity < 0.0 {
            -position / velocity
        } else {
            f64::INFINITY
        }
    };
    axis(x, vx).min(axis(y, vy))
}

/// The hit between the last point above the ground and `t` (below it by `-below`),
/// by secant steps on `clearance`, the height above the ground along the ray. The
/// Illinois method, as the GPU's walk: an end kept twice in a row counts half, so the
/// bracket closes from both sides. Plain false position kept the end above on grazing
/// rays and stopped up to a metre past the ground, a lighter patch on a steep slope
/// near the camera (Saxon Switzerland, 2026-12-02).
fn refine(above: Option<(f64, f64)>, t: f64, below: f64, clearance: impl Fn(f64) -> f64) -> f64 {
    let Some((mut t0, mut c0)) = above else {
        return t;
    };
    let (mut t1, mut c1) = (t, below);
    let mut kept = 0;
    for _ in 0..HIT_REFINEMENTS {
        if c0 - c1 <= 0.0 {
            break;
        }
        let tm = t0 + (t1 - t0) * c0 / (c0 - c1);
        let c = clearance(tm);
        if c > 0.0 {
            (t0, c0) = (tm, c);
            if kept == 1 {
                c1 *= 0.5;
            }
            kept = 1;
        } else {
            (t1, c1) = (tm, c);
            if kept == -1 {
                c0 *= 0.5;
            }
            kept = -1;
        }
    }
    t1
}

/// The relief's slope at a point: its rise over run eastward and northward (as
/// exaggerated, capped at `MAX_SLOPE`). The relief normal in the local frame (east,
/// north, up) is (-east, -north, 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Slope {
    east: f64,
    north: f64,
}

impl Slope {
    const FLAT: Self = Self {
        east: 0.0,
        north: 0.0,
    };
    fn lerp(self, to: Self, t: f64) -> Self {
        Self {
            east: self.east + (to.east - self.east) * t,
            north: self.north + (to.north - self.north) * t,
        }
    }
    fn faded(self, fade: f32) -> Self {
        Self::FLAT.lerp(self, f64::from(fade))
    }
    fn length(self) -> f64 {
        (1.0 + self.east * self.east + self.north * self.north).sqrt()
    }
    /// Hill shading without the sun, so ridges and valleys read: a fixed light from
    /// the north-west and above, 1 on the flat globe (flat relief shades darker,
    /// `SHADE_BASE`), faded with the relief.
    pub(crate) fn chart_light(self, fade: f32) -> f32 {
        let shade = (SHADE_BASE + SHADE_GAIN * self.lit_over_flat()).clamp(MIN_SHADE, MAX_SHADE);
        1.0 + (shade as f32 - 1.0) * fade
    }
    /// The LiDAR view's hill shading: as `chart_light`, the slope steepened by
    /// `LIDAR_SLOPE_GAIN` and the shade spread wider.
    pub(crate) fn lidar_light(self, fade: f32) -> f32 {
        let steep = Self {
            east: self.east * LIDAR_SLOPE_GAIN,
            north: self.north * LIDAR_SLOPE_GAIN,
        };
        let shade = (LIDAR_SHADE_BASE + LIDAR_SHADE_GAIN * steep.lit_over_flat())
            .clamp(LIDAR_MIN_SHADE, LIDAR_MAX_SHADE);
        1.0 + (shade as f32 - 1.0) * fade
    }
    /// The fixed light's cosine on this slope less its cosine on flat ground.
    fn lit_over_flat(self) -> f64 {
        let light_length =
            (LIGHT_UP * LIGHT_UP + LIGHT_NORTH * LIGHT_NORTH + LIGHT_WEST * LIGHT_WEST).sqrt();
        let flat = LIGHT_UP / light_length;
        let relief = ((LIGHT_UP + self.east * LIGHT_WEST - self.north * LIGHT_NORTH)
            / (self.length() * light_length))
            .max(0.0);
        relief - flat
    }
    /// The cosine between the relief's normal at `up` (the globe's there) and `sun`.
    pub(crate) fn sun_cosine(self, up: DVec3, sun: DVec3, fade: f32) -> f64 {
        let slope = self.faded(fade);
        let east = DVec3::Z.cross(up).normalize_or(DVec3::X);
        let north = up.cross(east);
        (sun.dot(up) - slope.east * sun.dot(east) - slope.north * sun.dot(north)) / slope.length()
    }
    /// The share of the sky the relief faces (1 on flat ground): the sky's light on a
    /// slope, which keeps the relief readable in shadows and twilight.
    pub(crate) fn sky_share(self, fade: f32) -> f32 {
        (0.5 + 0.5 / self.faded(fade).length()) as f32
    }
}

fn slope(tile: &Grid, elevation: &Elevation, uv: (f64, f64), up: DVec3, to_world: f64) -> Slope {
    let (x, y) = tile.texel(uv);
    let (east, north) = elevation.slopes_m(x, y);
    let latitude_cosine = (up.x * up.x + up.y * up.y).sqrt().max(MIN_LATITUDE_COSINE);
    // One texel on the ground (Mercator is conformal: the same both ways).
    let run_m = 2.0 * PI * EARTH_RADIUS_M * latitude_cosine / (tile.n * elevation.size() as f64);
    let exaggeration = to_world * EARTH_RADIUS_M;
    let slope_east = (f64::from(east) / (2.0 * run_m) * exaggeration).clamp(-MAX_SLOPE, MAX_SLOPE);
    let slope_north =
        (f64::from(north) / (2.0 * run_m) * exaggeration).clamp(-MAX_SLOPE, MAX_SLOPE);
    Slope {
        east: slope_east,
        north: slope_north,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lidar_light_shows_gentle_slopes_more_than_the_chart_light() {
        // A 5 % slope facing the light (north-west) and one facing away.
        let toward = Slope {
            east: 0.035,
            north: -0.035,
        };
        let away = Slope {
            east: -0.035,
            north: 0.035,
        };
        let spread = |light: fn(Slope, f32) -> f32| light(toward, 1.0) - light(away, 1.0);
        assert!(spread(Slope::lidar_light) > 2.0 * spread(Slope::chart_light));
        assert!(Slope::lidar_light(toward, 1.0) > Slope::lidar_light(Slope::FLAT, 1.0));
        // Faded out, it is no light at all.
        assert_eq!(Slope::lidar_light(toward, 0.0), 1.0);
        // The height colours run from the first stop to the last.
        let lidar = crate::LidarRelief {
            low_m: 100.0,
            high_m: 300.0,
            grey: false,
        };
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
        assert!(near(
            crate::lidar_height_colour(lidar.share(50.0)),
            crate::LIDAR_HEIGHT_STOPS[0]
        ));
        assert!(near(
            crate::lidar_height_colour(lidar.share(300.0)),
            crate::LIDAR_HEIGHT_STOPS[5]
        ));
        assert_eq!(lidar.share(200.0), 0.5);
    }

    #[test]
    fn mercator_uv_matches_the_surface_projection() {
        let (u, v) = mercator_uv(DVec3::X);
        assert!((u - 0.5).abs() < 1e-12);
        assert!((v - 0.5).abs() < 1e-12);
        let north = DVec3::new(
            std::f64::consts::FRAC_1_SQRT_2,
            0.0,
            std::f64::consts::FRAC_1_SQRT_2,
        );
        let (_, v) = mercator_uv(north);
        // 45° N in Web Mercator.
        let expected = 0.5 - (45f64.to_radians().tan().asinh()) / (2.0 * PI);
        assert!((v - expected).abs() < 1e-12, "{v} vs {expected}");
        // The poles clamp to the Mercator limit instead of diverging.
        let (_, v) = mercator_uv(DVec3::Z);
        assert!(v.is_finite() && v >= 0.0);
    }

    #[test]
    fn exaggeration_is_clamped() {
        assert_eq!(
            TerrainCfg::new(10.0, 1.0),
            TerrainCfg::new(MAX_EXAGGERATION, 1.0)
        );
        assert_eq!(
            TerrainCfg::new(0.0, 1.0),
            TerrainCfg::new(MIN_EXAGGERATION, 1.0)
        );
        // Relief flattens smoothly toward the altitude it stops at.
        assert_eq!(relief_fade(TERRAIN_FADE_FROM_KM, true), 1.0);
        assert_eq!(relief_fade(TERRAIN_MAX_ALTITUDE_KM, true), 0.0);
        assert_eq!(relief_fade(SHARP_RELIEF_MAX_ALTITUDE_KM, false), 1.0);
        assert_eq!(relief_fade(SHARP_RELIEF_MAX_ALTITUDE_KM + 1.0, false), 0.0);
        let mid = relief_fade((TERRAIN_FADE_FROM_KM + TERRAIN_MAX_ALTITUDE_KM) / 2.0, true);
        assert!((mid - 0.5).abs() < 1e-6);
        assert_eq!(
            TerrainCfg::new(2.0, 0.5).exaggeration,
            TerrainCfg::new(1.0, 1.0).exaggeration
        );
    }

    #[test]
    fn a_block_is_left_through_the_nearer_edge() {
        assert_eq!(block_exit(1.0, 3.0, 4.0, 1.0, 0.0), 3.0);
        assert_eq!(block_exit(1.0, 3.0, 4.0, -0.5, 0.0), 2.0);
        assert_eq!(block_exit(1.0, 3.0, 4.0, 1.0, 1.0), 1.0);
        assert!(block_exit(1.0, 3.0, 4.0, 0.0, 0.0).is_infinite());
    }
}

#[cfg(test)]
mod anchor_tests {
    use super::*;
    use globecraft_core::earth_model::EarthModel;

    #[test]
    fn anchored_mercator_rates_match_finite_differences() {
        let geometry = EarthModel::Wgs84.geometry();
        let origin = geometry.position(30.0, 79.0) * 1.003;
        for direction in [
            DVec3::new(-0.3, 0.6, -0.2),
            DVec3::new(0.5, -0.1, -0.6),
            DVec3::new(0.0, 0.2, 0.9),
        ] {
            let direction = direction.normalize();
            let t = 1e-3;
            let anchor = Anchor::at(geometry, origin, direction, t);
            let delta = 1e-7;
            let ahead = mercator_uv(
                geometry
                    .normal(origin + direction * (t + delta))
                    .normalize(),
            );
            let expected = (
                (ahead.0 - anchor.uv.0) / delta,
                (ahead.1 - anchor.uv.1) / delta,
            );
            for (got, want) in [(anchor.duv.0, expected.0), (anchor.duv.1, expected.1)] {
                assert!(
                    (got - want).abs() <= 0.01 * want.abs().max(1e-3),
                    "{got} vs {want}"
                );
            }
        }
    }
}

#[cfg(test)]
mod march_tests {
    use super::*;
    use crate::{KeyBuild, Local};
    use globecraft_core::earth_model::EarthModel;
    use std::collections::HashMap;

    fn flat_world(metres: f32) -> impl Fn(TileKey) -> Lookup {
        let tile = Arc::new(Tile::from_elevation(Elevation::from_heights(
            512,
            vec![metres; 512 * 512],
        )));
        move |key| {
            if crate::unkey(key).0 == Provider::TerrainDem {
                Lookup::Ready(tile.clone())
            } else {
                Lookup::Absent
            }
        }
    }

    fn ray_from(
        origin: DVec3,
        direction: DVec3,
        geometry: SurfaceGeometry,
    ) -> (rays::RaySample, bool) {
        let hit = geometry.intersect(origin, direction);
        let sample = rays::RaySample {
            direction,
            camera_dot: 0.0,
            discriminant: 0.0,
            distance: hit.map_or(0.0, |p| (p - origin).length()),
            point: hit.unwrap_or_default(),
            normal: hit.map_or(DVec3::ZERO, |p| geometry.normal(p)),
            incidence: 0.0,
        };
        (sample, hit.is_some())
    }

    /// A 2,000 m plateau at level 5 that arrived half a fade ago, over older 400 m
    /// ground at the coarser levels (`with_stand_in`) or over nothing.
    fn growing_world(now: std::time::Instant, with_stand_in: bool) -> impl Fn(TileKey) -> Lookup {
        let flat = |metres: f32| {
            Tile::from_elevation(Elevation::from_heights(512, vec![metres; 512 * 512]))
        };
        let arrived = now - globecraft_data::tiles::ELEVATION_FADE / 2;
        let new = Arc::new(flat(2_000.0).arriving(arrived));
        let old = Arc::new(flat(400.0));
        move |key| match crate::unkey(key) {
            (Provider::TerrainDem, 5, ..) => Lookup::Ready(new.clone()),
            (Provider::TerrainDem, 0..5, ..) if with_stand_in => Lookup::Ready(old.clone()),
            _ => Lookup::Unavailable,
        }
    }

    /// Ground east of longitude 80° stands `metres` high, west of it at sea level, at
    /// every level alike.
    fn cliff_world(metres: f32) -> impl Fn(TileKey) -> Lookup {
        let tiles = std::sync::Mutex::new(HashMap::<TileKey, Arc<Tile>>::new());
        move |key| {
            let (provider, z, tx, _, _) = crate::unkey(key);
            if provider != Provider::TerrainDem {
                return Lookup::Absent;
            }
            let tile = tiles
                .lock()
                .unwrap()
                .entry(key)
                .or_insert_with(|| {
                    let (size, n) = (64, f64::from(1u32 << z));
                    let heights = (0..size * size)
                        .map(|i| {
                            let u = (f64::from(tx) + ((i % size) as f64 + 0.5) / size as f64) / n;
                            if u * 360.0 - 180.0 > 80.0 {
                                metres
                            } else {
                                0.0
                            }
                        })
                        .collect();
                    Arc::new(Tile::from_elevation(Elevation::from_heights(size, heights)))
                })
                .clone();
            Lookup::Ready(tile)
        }
    }

    /// With the Seafloor shown, a ray straight down over sea 2,000 m deep meets the
    /// floor 2,000 m under the sea's surface; without it, the surface stands.
    #[test]
    fn the_seafloor_lies_under_the_sea_only_with_the_seafloor_shown() {
        let geometry = EarthModel::PerfectSphere.geometry();
        let lookup = |key: TileKey| {
            if crate::unkey(key).0 != Provider::TerrainDem {
                return Lookup::Absent;
            }
            Lookup::Ready(Arc::new(Tile::from_elevation(Elevation::from_heights(
                64,
                vec![-2_000.0; 64 * 64],
            ))))
        };
        let km = 1.0 / globecraft_core::EARTH_RADIUS_KM;
        let up = globecraft_core::math::ll_to_v3(40.0, -30.0);
        let origin = geometry.position(40.0, -30.0) + up * 5.0 * km;
        let (ray, hits) = ray_from(origin, -up, geometry);
        let mut loc = Local {
            lookup: &lookup,
            map: HashMap::<_, _, KeyBuild>::default(),
            dem: Vec::new(),
            dem_placed: Vec::new(),
            dem_index: HashMap::default(),
            polar_shift: Default::default(),
            polar_heights: Default::default(),
            now: std::time::Instant::now(),
        };
        let cfg = TerrainCfg::new(1.0, 1.0);
        let marched = |cfg: TerrainCfg, loc: &mut Local<_>| {
            march(&ray, 0.0, hits, origin, geometry, cfg, 1e-3, 0.0, loc)
        };
        assert!(matches!(marched(cfg, &mut loc), March::Floor));
        assert!(cfg.with_seafloor().below_sea() && !cfg.below_sea());
        let March::Hit(hit, _) = marched(cfg.with_seafloor(), &mut loc) else {
            panic!("no floor under the sea");
        };
        let depth_km = (hit.point.length() - geometry.position(40.0, -30.0).length())
            * globecraft_core::EARTH_RADIUS_KM;
        assert!(
            (depth_km + 2.0).abs() < 0.01,
            "met the floor at {depth_km} km"
        );
        // Just over the horizon of ground that deep a ray goes under the sea's surface and
        // comes up again: sky, not a band of that surface. A finer level than there is is
        // never asked for.
        let along = globecraft_core::math::ll_to_v3(40.0, 60.0)
            .cross(up)
            .normalize();
        let at = |down_deg: f64| {
            let direction = along * down_deg.to_radians().cos() - up * down_deg.to_radians().sin();
            ray_from(origin, direction, geometry)
        };
        let world = TerrainCfg {
            finest: 6,
            ..cfg.with_seafloor()
        };
        // The sea's horizon lies 2.27 degrees down, that of the ground 2.68.
        let (ray, hits) = at(2.45);
        assert!(hits);
        let level = |loc: &Local<_>| loc.dem_index.keys().map(|key| crate::unkey(*key).1).max();
        loc.dem_index.clear();
        loc.dem.clear();
        loc.dem_placed.clear();
        let met = march(
            &ray, 0.0, hits, origin, geometry, world, 1e-3, 0.0, &mut loc,
        );
        assert!(matches!(met, March::Miss));
        assert!(level(&loc).is_some_and(|finest| finest <= 6));
        let (ray, hits) = at(2.9);
        let met = march(
            &ray, 0.0, hits, origin, geometry, world, 1e-3, 0.0, &mut loc,
        );
        assert!(matches!(met, March::Hit(..)));
    }

    /// A ray that meets the ground just past a tile's edge meets it there, not in
    /// mid-air over the tile before: east of 90° E (a tile edge at every level) the
    /// ground stands 1,000 m high, west of it at sea level, and the ray crosses the edge
    /// 500 m up. Refined with the second tile's heights, which outside it stand as its
    /// edge row, the hit lay kilometres before the edge (2026-11-23).
    #[test]
    fn a_ray_meets_the_ground_past_a_tile_edge_at_the_edge() {
        let geometry = EarthModel::PerfectSphere.geometry();
        let lookup = |key: TileKey| {
            let (provider, z, tx, _, _) = crate::unkey(key);
            if provider != Provider::TerrainDem {
                return Lookup::Absent;
            }
            let high = f64::from(tx) / f64::from(1u32 << z) >= 0.75;
            Lookup::Ready(Arc::new(Tile::from_elevation(Elevation::from_heights(
                64,
                vec![if high { 1_000.0 } else { 0.0 }; 64 * 64],
            ))))
        };
        let km = 1.0 / globecraft_core::EARTH_RADIUS_KM;
        let (lat, lon) = (30.0, 90.0 - 9.6 / (111.32 * 30f64.to_radians().cos()));
        let up = globecraft_core::math::ll_to_v3(lat, lon);
        let east = DVec3::Z.cross(up).normalize();
        let origin = geometry.position(lat, lon) + up * km;
        let direction = (east * 9.6 - up * 0.5).normalize();
        let mut loc = Local {
            lookup: &lookup,
            map: HashMap::<_, _, KeyBuild>::default(),
            dem: Vec::new(),
            dem_placed: Vec::new(),
            dem_index: HashMap::default(),
            polar_shift: Default::default(),
            polar_heights: Default::default(),
            now: std::time::Instant::now(),
        };
        let (ray, hits) = ray_from(origin, direction, geometry);
        let hit = match march(
            &ray,
            0.0,
            hits,
            origin,
            geometry,
            TerrainCfg::new(1.0, 1.0),
            1e-3,
            0.0,
            &mut loc,
        ) {
            March::Hit(hit, _) => hit,
            _ => panic!("no ground"),
        };
        let (_, hit_lon) = globecraft_core::math::v3_to_ll(hit.point.normalize());
        assert!(
            (hit_lon - 90.0).abs() < 1e-3,
            "met the ground at {hit_lon}° E"
        );
    }

    #[test]
    fn a_cliff_shades_the_ground_before_it_from_a_sun_behind_it() {
        let geometry = EarthModel::PerfectSphere.geometry();
        let lookup = cliff_world(300.0);
        // 200 m west of the cliff's foot, seen from 5 km straight above.
        let (lat, lon) = (30.0, 80.0 - 0.2 / (111.32 * 30f64.to_radians().cos()));
        let up = globecraft_core::math::ll_to_v3(lat, lon);
        let origin = geometry.position(lat, lon) + up * (5.0 / globecraft_core::EARTH_RADIUS_KM);
        let east = DVec3::Z.cross(up).normalize();
        let light = |sun: DVec3| {
            let mut loc = Local {
                lookup: &lookup,
                map: HashMap::<_, _, KeyBuild>::default(),
                dem: Vec::new(),
                dem_placed: Vec::new(),
                dem_index: HashMap::default(),
                polar_shift: Default::default(),
                polar_heights: Default::default(),
                now: std::time::Instant::now(),
            };
            let (ray, hits) = ray_from(origin, -up, geometry);
            let pixel_angle = 1e-3;
            let terrain = TerrainCfg::new(1.0, 1.0);
            let hit = match march(
                &ray,
                0.0,
                hits,
                origin,
                geometry,
                terrain,
                pixel_angle,
                0.0,
                &mut loc,
            ) {
                March::Hit(hit, _) => hit,
                March::Floor => ray,
                March::Miss => panic!("no ground"),
            };
            sun_light(
                &hit,
                sun.normalize(),
                geometry,
                terrain,
                pixel_angle,
                &mut loc,
            )
        };
        let low = 10f64.to_radians();
        // Low in the east, behind the cliff: in its shadow.
        assert_eq!(light(up * low.sin() + east * low.cos()), 0.0);
        // Low in the west, or high: in the sun; below the horizon: left to the night.
        assert_eq!(light(up * low.sin() - east * low.cos()), 1.0);
        assert_eq!(light(up), 1.0);
        assert_eq!(light(-up), 1.0);
        // Rising behind the cliff, its shadow deepens with the sun's height instead of
        // falling at once: it hides the direct light, which comes in as the sun rises.
        let hidden: Vec<f32> = [0.05f64, 0.5, 1.0, 3.0]
            .map(|deg| {
                let rise = deg.to_radians();
                let daylight = crate::pixel::Daylight::at(rise.sin(), 1.0);
                daylight.direct * (1.0 - light(up * rise.sin() + east * rise.cos()))
            })
            .to_vec();
        assert!(hidden[0] < 0.2 * hidden[3], "{hidden:?}");
        assert!(hidden.windows(2).all(|w| w[1] > w[0]), "{hidden:?}");
    }

    #[test]
    fn shading_comes_in_with_the_zoom_instead_of_at_the_level_change() {
        // Level 5 slopes steeply east; the coarser levels are flat.
        let ramp: Vec<f32> = (0..512 * 512).map(|i| (i % 16) as f32 * 400.0).collect();
        let fine = Arc::new(Tile::from_elevation(Elevation::from_heights(512, ramp)));
        let flat = Arc::new(Tile::from_elevation(Elevation::from_heights(
            512,
            vec![0.0; 512 * 512],
        )));
        let lookup = move |key| match crate::unkey(key) {
            (Provider::TerrainDem, 5, ..) => Lookup::Ready(fine.clone()),
            (Provider::TerrainDem, 0..5, ..) => Lookup::Ready(flat.clone()),
            _ => Lookup::Unavailable,
        };
        let geometry = EarthModel::PerfectSphere.geometry();
        let up = globecraft_core::math::ll_to_v3(30.0, 80.0);
        let origin = geometry.position(30.0, 80.0) + up * (60.0 / globecraft_core::EARTH_RADIUS_KM);
        let shade_at = |zoom: f64| {
            let mut loc = Local {
                lookup: &lookup,
                map: HashMap::<_, _, KeyBuild>::default(),
                dem: Vec::new(),
                dem_placed: Vec::new(),
                dem_index: HashMap::default(),
                polar_shift: Default::default(),
                polar_heights: Default::default(),
                now: std::time::Instant::now(),
            };
            let (ray, hits) = ray_from(origin, -up, geometry);
            // The pixel angle that puts the ground at `zoom`.
            let t = 60.0 / globecraft_core::EARTH_RADIUS_KM;
            let latitude_cosine = 30f64.to_radians().cos();
            let pixel_angle = 2.0 * PI * latitude_cosine
                / (DEM_TILE_TEXELS * t * DEM_PIXELS_PER_TEXEL * zoom.exp2());
            let March::Hit(_, shade) = march(
                &ray,
                0.0,
                hits,
                origin,
                geometry,
                TerrainCfg::new(1.0, 1.0),
                pixel_angle,
                0.0,
                &mut loc,
            ) else {
                panic!("no hit");
            };
            shade.chart_light(1.0)
        };
        let flat_shade = SHADE_BASE as f32;
        let full = shade_at(6.5);
        let difference = (full - flat_shade).abs();
        assert!(difference > 0.04, "level 5 shades differently: {full}");
        // Just past the change to level 5: still nearly the flat level's shading
        // (it was level 5's at once).
        let start = shade_at(5.02);
        assert!((start - flat_shade).abs() < 0.2 * difference, "{start}");
        // Half a level on: half of the way to level 5's.
        let half = shade_at(5.5);
        assert!(
            (half - (flat_shade + full) / 2.0).abs() < 0.2 * difference,
            "{half} {full}"
        );
    }

    #[test]
    fn heights_come_in_with_the_zoom_instead_of_at_the_level_change() {
        // Level 5 stands 2,000 m high; the coarser levels lie at sea level.
        let high = Arc::new(Tile::from_elevation(Elevation::from_heights(
            512,
            vec![2000.0; 512 * 512],
        )));
        let flat = Arc::new(Tile::from_elevation(Elevation::from_heights(
            512,
            vec![0.0; 512 * 512],
        )));
        let lookup = move |key| match crate::unkey(key) {
            (Provider::TerrainDem, 5, ..) => Lookup::Ready(high.clone()),
            (Provider::TerrainDem, 0..5, ..) => Lookup::Ready(flat.clone()),
            _ => Lookup::Unavailable,
        };
        let geometry = EarthModel::PerfectSphere.geometry();
        let up = globecraft_core::math::ll_to_v3(30.0, 80.0);
        let origin = geometry.position(30.0, 80.0) + up * (60.0 / globecraft_core::EARTH_RADIUS_KM);
        let ground_at = |zoom: f64, relief: TerrainCfg| {
            let mut loc = Local {
                lookup: &lookup,
                map: HashMap::<_, _, KeyBuild>::default(),
                dem: Vec::new(),
                dem_placed: Vec::new(),
                dem_index: HashMap::default(),
                polar_shift: Default::default(),
                polar_heights: Default::default(),
                now: std::time::Instant::now(),
            };
            let (ray, hits) = ray_from(origin, -up, geometry);
            // The pixel angle that puts the ground (about 60 km away) at `zoom`.
            let t = 60.0 / globecraft_core::EARTH_RADIUS_KM;
            let latitude_cosine = 30f64.to_radians().cos();
            let pixel_angle = 2.0 * PI * latitude_cosine
                / (DEM_TILE_TEXELS * t * DEM_PIXELS_PER_TEXEL * zoom.exp2());
            match march(
                &ray,
                0.0,
                hits,
                origin,
                geometry,
                relief,
                pixel_angle,
                0.0,
                &mut loc,
            ) {
                March::Hit(hit, _) => 60_000.0 - hit.distance * globecraft_core::EARTH_RADIUS_M,
                March::Floor => 0.0,
                March::Miss => panic!("the ray misses the globe"),
            }
        };
        let ground_m_at = |zoom: f64| ground_at(zoom, TerrainCfg::new(1.0, 1.0));
        // Without smoothing, level 5 stands at once.
        let sharp = ground_at(5.01, TerrainCfg::new(1.0, 1.0).without_smoothing());
        assert!((sharp - 2000.0).abs() < 20.0, "{sharp}");
        // Just past the change to level 5: nearly sea level still (it was 2,000 m at
        // once); half way through the blend, half of it; past it, all of it.
        let half = HEIGHT_BLEND_LEVELS / 2.0;
        assert!(ground_m_at(4.98) < 20.0, "{}", ground_m_at(4.98));
        assert!(ground_m_at(5.01) < 150.0, "{}", ground_m_at(5.01));
        let middle = ground_m_at(5.0 + half);
        // Well between: the hit is a little nearer than 60 km, where the zoom is
        // higher, so somewhat over half.
        assert!((500.0..1600.0).contains(&middle), "{middle}");
        assert!(
            (ground_m_at(5.5) - 2000.0).abs() < 20.0,
            "{}",
            ground_m_at(5.5)
        );
    }

    #[test]
    fn arriving_relief_grows_from_what_stood_there() {
        let geometry = EarthModel::PerfectSphere.geometry();
        let now = std::time::Instant::now();
        let up = globecraft_core::math::ll_to_v3(30.0, 80.0);
        let origin = geometry.position(30.0, 80.0) + up * (10.0 / globecraft_core::EARTH_RADIUS_KM);
        // Half grown: halfway from the stand-in's 400 m (or sea level) to 2,000 m.
        for (with_stand_in, ground_km) in [(true, 1.2), (false, 1.0)] {
            let lookup = growing_world(now, with_stand_in);
            let mut loc = Local {
                lookup: &lookup,
                map: HashMap::<_, _, KeyBuild>::default(),
                dem: Vec::new(),
                dem_placed: Vec::new(),
                dem_index: HashMap::default(),
                polar_shift: Default::default(),
                polar_heights: Default::default(),
                now,
            };
            let side = up.cross(DVec3::Z).normalize();
            // Straight down, and grazing (where the blocks' tops decide what is skipped).
            for direction in [-up, (side - up * 0.1).normalize()] {
                let (ray, hits) = ray_from(origin, direction, geometry);
                let March::Hit(ground, _) = march(
                    &ray,
                    0.0,
                    hits,
                    origin,
                    geometry,
                    TerrainCfg::new(1.0, 1.0),
                    1e-3,
                    0.0,
                    &mut loc,
                ) else {
                    panic!("no hit on the growing ground");
                };
                let km = (ground.point.length() - 1.0) * globecraft_core::EARTH_RADIUS_KM;
                assert!((km - ground_km).abs() < 0.01, "{with_stand_in}: {km}");
            }
        }
    }

    /// Past Web Mercator's limit the plateau eases down to the globe's surface instead
    /// of standing on its tiles' edge row; just inside it stands at its height.
    #[test]
    fn relief_eases_down_past_the_mercator_limit() {
        let geometry = EarthModel::Wgs84.geometry();
        let lookup = flat_world(2_000.0);
        let mut loc = Local {
            lookup: &lookup,
            map: HashMap::<_, _, KeyBuild>::default(),
            dem: Vec::new(),
            dem_placed: Vec::new(),
            dem_index: HashMap::default(),
            polar_shift: Default::default(),
            polar_heights: Default::default(),
            now: std::time::Instant::now(),
        };
        let mut down_at = |lat: f64| {
            let up = globecraft_core::math::ll_to_v3(lat, 160.0);
            let origin =
                geometry.position(lat, 160.0) + up * (10.0 / globecraft_core::EARTH_RADIUS_KM);
            let (ray, hits) = ray_from(origin, -up, geometry);
            match march(
                &ray,
                0.0,
                hits,
                origin,
                geometry,
                TerrainCfg::new(1.0, 1.0),
                1e-3,
                0.0,
                &mut loc,
            ) {
                March::Hit(ground, _) => ground.distance * globecraft_core::EARTH_RADIUS_KM,
                March::Floor => ray.distance * globecraft_core::EARTH_RADIUS_KM,
                March::Miss => f64::NAN,
            }
        };
        assert!((down_at(-84.0) - 8.0).abs() < 0.05);
        assert!((down_at(-87.0) - 10.0).abs() < 0.05);
    }

    /// With the global height map, past the limit the ground stands at its heights
    /// (3,500 m south of 86° S, 2,000 m elsewhere, like the tiles): rays straight down
    /// meet it, a grazing ray from outside the cap meets the plateau inside it, and one
    /// leaving the cap goes on over the tiles.
    #[test]
    fn relief_past_the_limit_stands_on_the_global_heights() {
        let geometry = EarthModel::Wgs84.geometry();
        let lookup = flat_world(2_000.0);
        let caps: &'static cap::Caps = Box::leak(Box::new(cap::Caps::from_fn(|lat, _| {
            if lat < -86.0 { 3_500.0 } else { 2_000.0 }
        })));
        let mut loc = Local {
            lookup: &lookup,
            map: HashMap::<_, _, KeyBuild>::default(),
            dem: Vec::new(),
            dem_placed: Vec::new(),
            dem_index: HashMap::default(),
            polar_shift: Default::default(),
            polar_heights: PolarHeights::Known(Some(caps)),
            now: std::time::Instant::now(),
        };
        let km = 1.0 / globecraft_core::EARTH_RADIUS_KM;
        let met = |origin: DVec3, direction: DVec3, loc: &mut Local<_>| {
            let (ray, hits) = ray_from(origin, direction, geometry);
            match march(
                &ray,
                0.0,
                hits,
                origin,
                geometry,
                TerrainCfg::new(1.0, 1.0),
                1e-3,
                0.0,
                loc,
            ) {
                March::Hit(ground, slope) => Some((ground, slope)),
                March::Floor | March::Miss => None,
            }
        };
        let up_at = |lat: f64, lon: f64| geometry.normal(geometry.position(lat, lon)).normalize();
        let above = |lat: f64, lon: f64, height_km: f64| {
            geometry.position(lat, lon) + up_at(lat, lon) * height_km * km
        };
        for (lat, ground_km) in [(-84.0, 2.0), (-85.5, 2.0), (-87.0, 3.5), (-89.9, 3.5)] {
            let (ground, slope) = met(above(lat, 160.0, 10.0), -up_at(lat, 160.0), &mut loc)
                .unwrap_or_else(|| panic!("no ground at {lat}°"));
            let height_km = 10.0 - ground.distance / km;
            assert!(
                (height_km - ground_km).abs() < 0.01,
                "{lat}°: {height_km} km"
            );
            if lat < -85.1 {
                assert!(
                    slope.east.abs() < 1e-3 && slope.north.abs() < 1e-3,
                    "{slope:?}"
                );
            }
        }
        // Level toward the pole, from 2.05 km over the tiles at 84.9° S: the ray rises
        // over the curving ground (to 3.2 km at 86° S) and meets the plateau's edge.
        let level = |origin: DVec3, toward: DVec3, up: DVec3| {
            let toward = toward - origin;
            (toward - up * toward.dot(up)).normalize()
        };
        let origin = above(-84.9, 30.0, 2.05);
        let toward_pole = level(origin, above(-87.0, 30.0, 0.0), up_at(-84.9, 30.0));
        let (ground, _) = met(origin, toward_pole, &mut loc).expect("the plateau");
        let latitude = geometry.coordinates(ground.point).0;
        assert!((-86.2..-85.9).contains(&latitude), "met at {latitude}°");
        // From 2.5 km over 85.3° S toward the equator, 0.9° down: the ray comes down to
        // 2 km 40 km on (at 84.94° S), past the cap, on the tiles' ground.
        let origin = above(-85.3, 30.0, 2.5);
        let up = up_at(-85.3, 30.0);
        let away = (level(origin, above(-80.0, 30.0, 0.0), up) - up * 0.0156).normalize();
        let (ground, _) = met(origin, away, &mut loc).expect("the tiles' ground");
        let latitude = geometry.coordinates(ground.point).0;
        assert!(
            latitude > -WEB_MERCATOR_MAX_LATITUDE_DEG,
            "met at {latitude}°"
        );
        let height_km = (ground.point - geometry.position(latitude, 30.0)).length() / km;
        assert!((height_km - 2.0).abs() < 0.05, "{height_km} km");
    }

    #[test]
    fn a_ray_stops_on_the_ground_and_mountains_hide_the_floor() {
        for model in [EarthModel::PerfectSphere, EarthModel::Wgs84] {
            let geometry = model.geometry();
            let lookup = flat_world(2_000.0);
            let mut loc = Local {
                lookup: &lookup,
                map: HashMap::<_, _, KeyBuild>::default(),
                dem: Vec::new(),
                dem_placed: Vec::new(),
                dem_index: HashMap::default(),
                polar_shift: Default::default(),
                polar_heights: Default::default(),
                now: std::time::Instant::now(),
            };
            let up = globecraft_core::math::ll_to_v3(30.0, 80.0);
            let origin =
                geometry.position(30.0, 80.0) + up * (10.0 / globecraft_core::EARTH_RADIUS_KM);
            let (ray, hits) = ray_from(origin, -up, geometry);
            let March::Hit(ground, _) = march(
                &ray,
                0.0,
                hits,
                origin,
                geometry,
                TerrainCfg::new(1.0, 1.0),
                1e-3,
                0.0,
                &mut loc,
            ) else {
                panic!("no hit on flat 2 km ground");
            };
            // 8 km below a camera 10 km up.
            let km = ground.distance * globecraft_core::EARTH_RADIUS_KM;
            assert!((km - 8.0).abs() < 0.01, "{model:?}: {km}");
            // A grazing ray that would reach the floor far away meets the plateau first.
            let side = up.cross(DVec3::Z).normalize();
            let grazing = (side - up * 0.1).normalize();
            let (ray, hits) = ray_from(origin, grazing, geometry);
            assert!(hits);
            assert!(matches!(
                march(&ray, 0.0, hits, origin, geometry, TerrainCfg::new(1.0, 1.0), 1e-3, 0.0, &mut loc),
                March::Hit(ground, _) if ground.distance < ray.distance * 0.9
            ));
            // One that clears the plateau over the curve sees past it: sky.
            let (ray, hits) = ray_from(origin, (side - up * 0.04).normalize(), geometry);
            assert!(!hits);
            assert!(matches!(
                march(
                    &ray,
                    0.0,
                    hits,
                    origin,
                    geometry,
                    TerrainCfg::new(1.0, 1.0),
                    1e-3,
                    0.0,
                    &mut loc
                ),
                March::Miss
            ));
            // Looking up: sky.
            let (ray, hits) = ray_from(origin, up, geometry);
            assert!(matches!(
                march(
                    &ray,
                    0.0,
                    hits,
                    origin,
                    geometry,
                    TerrainCfg::new(1.0, 1.0),
                    1e-3,
                    0.0,
                    &mut loc
                ),
                March::Miss
            ));
        }
    }
}
