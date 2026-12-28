// The relief march on the GPU (roadmap D1, steps 1 and 2; `gpu::relief`). Each
// pixel's ray walks the blocks of the elevation tiles' maxima (`tops`) while it stays
// above them: the CPU's exact march (`terrain::march`) starts where that ended. It
// reads every level the CPU may read at that distance (the next coarser one where
// heights blend, both near a level's edge), the maxima are widened by two texels for
// the f32 coordinates and the steps' straight lines over the map, and heights get a margin: the ray it hands over has never passed
// through ground the CPU would draw. The walk goes on to the ground's heights and
// from there toward the sun as `terrain::sun_light` does: the share of the sun seen
// there, which the CPU takes where it meets the ground at the same place. Where there is
// no tile of a level the finest one there is stands in for it, as on the CPU; a tile it
// does not hold, though there may be one, ends a walk without an answer.
struct Relief {
    camera: vec4<f32>, // xyz; w: the view's aspect ratio
    right: vec4<f32>, up: vec4<f32>, forward: vec4<f32>, // right.w: tangent of half the field of view
    q: vec4<f32>, // 1 / the surface's semi-axes squared
    axes: vec4<f32>, // the semi-axes (Earth radii); w: the highest summit (world)
    march: vec4<f32>, // world units per metre, view angle per pixel, height margin (world), heights blend (1) or not (0)
    raster: vec4<u32>, // width (and above its 16 bits `band_start`), height, tile table mask, most steps
    sun: vec4<f32>, // toward the sun (unit); w: 1 with a sun
    shade: vec4<f32>, // x: 1 with the triangles (`mesh_met`); y: the relief's fade
    // Near the camera, where an f32 map coordinate is too coarse for the finest levels:
    // the camera's texel at zoom 15 (whole part; fraction in `near_frac.xy`, range of
    // the near map squared in `near_frac.z`) and the zoom-15 texel coordinates' first
    // (`near_grad_*`, per world unit) and second derivatives (`near_hess_*`: xx, yy,
    // zz, xy, then xz, yz) at the camera, for offsets from it.
    near: vec4<u32>,
    near_frac: vec4<f32>,
    near_grad_x: vec4<f32>, near_grad_y: vec4<f32>,
    near_hess_x: vec4<f32>, near_hess_x2: vec4<f32>,
    near_hess_y: vec4<f32>, near_hess_y2: vec4<f32>,
    // The height over the surface the same way (`height_near`): its gradient (xyz)
    // and value (w) at the camera, then its second derivatives (xx, yy, zz, xy; xz, yz).
    near_height: vec4<f32>,
    near_height_hess: vec4<f32>, near_height_hess2: vec4<f32>,
}
@group(0) @binding(0) var<uniform> relief: Relief;
// Per pixel: where the CPU's march starts, then (after all of those) where the ray
// met the ground (-1: nowhere it knows), then the share of the sun seen there (-1:
// not known), then whether the CPU may take that ground as its own (1) or marches (0;
// -1: the walk gave up without an answer), then the ground's slope east and north
// there as the CPU shades it (`terrain::hit_on`; NO_SLOPE where the walk does not
// hold what that needs), for the overview to draw the ground (roadmap D8, G4).
@group(0) @binding(1) var<storage, read_write> starts: array<f32>;
@group(0) @binding(2) var tops: texture_2d_array<f32>;
@group(0) @binding(3) var<storage, read> tiles: array<vec4<u32>>;
// Per tile held: whether a walk read it (1), so it stays held next frame; then, from
// `MISSING_FLAGS`, the same for the tiles there are none of, so they are asked for.
@group(0) @binding(5) var<storage, read_write> read_tiles: array<u32>;
// The tiles' heights in steps, and the most of each texel's 3×3 of them; per tile,
// its lowest height and its step (metres): metres = x + steps × y.
@group(0) @binding(4) var heights: texture_2d_array<u32>;
@group(0) @binding(6) var peaks: texture_2d_array<u32>;
@group(0) @binding(7) var<storage, read> scales: array<vec2<f32>>;
// How far off each pixel's ray meets the relief's triangles (`relief_mesh.wgsl`; 0:
// nowhere, -1: from below).
@group(0) @binding(8) var mesh_met: texture_2d<f32>;

const PI: f32 = 3.141592653589793;
// A table entry's layer; above it how many levels coarser a missing tile's stand-in lies
// (8 bits, 0: held), then how far a held tile has grown in, or a missing one's number (16
// bits).
const LAYER_BITS: u32 = __LAYER_BITS__u;
const MISSING_FLAGS: i32 = __MISSING_FLAGS__;
const EARTH_RADIUS_M: f32 = __RADIUS__;
const MERCATOR_MAX_SINE: f32 = __MERCATOR_SINE__;
const DEM_TEXELS: f32 = __DEM_TEXELS__;
const PIXELS_PER_TEXEL: f32 = __PIXELS_PER_TEXEL__;
const MAX_ZOOM: i32 = __MAX_ZOOM__;
const MIN_LATITUDE_COSINE: f32 = __MIN_LATITUDE_COSINE__;
const BLEND_LEVELS: f32 = __BLEND_LEVELS__;
// Within this much of a level's edge the f32 zoom may fall on the other side of the
// CPU's: both levels count.
const LEVEL_EDGE: f32 = 0.02;
// The coarsest block walked: half a tile (the next finer level's whole tile).
const TOP_MIP: i32 = 7;
// Past a block's edge by this share of a texel, as the CPU (`BLOCK_EXIT_TEXELS`), or
// by two steps of an f32 map coordinate where those are longer: a smaller nudge left
// the point where it was, and the walk crept a thousandth of a texel a step.
const EXIT_NUDGE_TEXELS: f32 = 0.001;
const UV_STEP: f32 = 1.2e-7;
// Near the camera the near map holds the texel exactly: the nudge needs to pass only
// two f32 steps of the distance. Two texels there (3 m at level 15) passed over thin
// crests: rays through steep sandstone towers met the ground behind them, drawn as
// teeth over the silhouettes (Julien's recording in the Saxon Switzerland, 2026-12-02).
const NEAR_T_STEP: f32 = 2.4e-7;
// A nudge drops the ray at most this far (metres), well within the heights' margin:
// along a ray straight down, half a texel across the map is kilometres of ray.
const NUDGE_DROP_M: f32 = 1.0;
// From this level on an f32 map coordinate is a quarter texel or coarser: points
// there take their texel from the camera's (`near`), and outside the near map's range
// the walk ends without an answer.
const NEAR_LEVEL: i32 = 13;
const COARSE_COORDINATE_LEVEL: i32 = 14;
const NEAR_ZOOM: i32 = MAX_ZOOM;
// The exact piece's root is bracketed this closely (share of the way along the piece)
// for the refinement, which measures the ground there itself.
const ROOT_BRACKET: f32 = 0.01;
// A level not held yet is stood in for by one at most this many levels coarser, over
// the open air only and this much higher for each level it stands in for (metres): far
// more than a level's maxima rise over the next coarser one's.
const FALLBACK_LEVELS: i32 = 6;
const FALLBACK_CLEARANCE_M: f32 = 250.0;
// Texels the CPU walks again before the ground the GPU found.
const BACK_TEXELS: f32 = 1.0;
// As `terrain::sun_light` and `SunMargin`.
const SUN_RADIUS_RAD: f32 = __SUN_RADIUS__;
const SHADOW_SOFT_TEXEL_SHARE: f32 = __SHADOW_SOFT__;
const SHADOW_LIFT_M: f32 = __SHADOW_LIFT_M__;
const SHADOW_LIFT_TEXELS: f32 = __SHADOW_LIFT_TEXELS__;
const SHADOW_DETAIL_COARSER: f32 = __SHADOW_COARSER__;
const SUN_RISE_START_COSINE: f32 = __SUN_RISE_START__;
const HIT_REFINEMENTS: i32 = 2;
// The refinement stops once its bracket is this share of the distance (f32's own).
const HIT_CLOSE_SHARE: f32 = 2e-7;
const MAX_SLOPE: f32 = __MAX_SLOPE__;
const NO_SLOPE: f32 = 3.4e38;
// In the slope's plane: the ray surely meets no ground (it misses the relief's shell,
// or stays over the maxima to where it leaves it, never reaching the ellipsoid).
const SKY: f32 = -3.4e38;
// A tile not held.
const NOT_HELD: f32 = -1.0;

// As `overview::tile_hash`.
fn tile_hash(z: u32, x: u32, y: u32) -> u32 {
    return (z * 73856093u) ^ (x * 19349663u) ^ (y * 83492791u);
}
// What the table says of a tile (`relief::Heights`).
struct Entry {
    // -1: none held.
    layer: i32,
    // For a tile there is none of, now or ever: how many levels coarser the finest one
    // there is lies, which the CPU reads in its place (0: held, or not known).
    coarser: i32,
    // How far its heights have grown in out of the next coarser level's, 0 to 1.
    grown: f32,
    // Its place in `read_tiles` (-1: none).
    flag: i32,
}
// Functions, not constants: Metal's compiler refuses a constant that holds a struct in a
// struct ("cannot have global constructors"), and with it the whole walk (Mac, 28 Dec 2026).
fn no_entry() -> Entry { return Entry(-1, 0, 1.0, -1); }
fn entry_of(level: u32, x: u32, y: u32) -> Entry {
    let mask = relief.raster.z;
    var index = tile_hash(level, x, y) & mask;
    for (var probe = 0u; probe <= mask; probe++) {
        let entry = tiles[index];
        if entry.x == 0xffffffffu { break; }
        if entry.x == level && entry.y == x && entry.z == y {
            let coarser = i32((entry.w >> LAYER_BITS) & 0xffu);
            let layer = i32(entry.w & ((1u << LAYER_BITS) - 1u));
            let rest = entry.w >> 16u;
            if coarser > 0 { return Entry(-1, coarser, 1.0, MISSING_FLAGS + i32(rest)); }
            return Entry(layer, 0, f32(rest) / 65535.0, layer);
        }
        index = (index + 1u) & mask;
    }
    return no_entry();
}
// The highest height (metres) in the block of mip `mip` (blocks of 2^(mip+1) texels)
// at `at`, widened by a block; NOT_HELD without the tile.
fn block_top(at: Place, mip: i32) -> f32 {
    if at.layer < 0 { return NOT_HELD; }
    let side = 256 >> u32(mip);
    let block = clamp(vec2<i32>(at.at / f32(2 << u32(mip))), vec2<i32>(0), vec2<i32>(side - 1));
    return textureLoad(tops, block, at.layer, mip).x;
}
// A height of `level`'s tile at texel (x, y), clamped to the tile, in the steps of
// its scale (`scales`: the bilinear blend of steps is scaled once); the tile's layer
// `layer`.
fn steps_of(layer: i32, texel: vec2<i32>) -> f32 {
    let last = i32(DEM_TEXELS) - 1;
    return f32(textureLoad(heights, clamp(texel, vec2<i32>(0), vec2<i32>(last)), layer, 0).x);
}
// Where `uv` falls in `level`'s tile: the tile's layer (or -1) and the position in
// texels; the rest as `Entry`.
struct Place { layer: i32, at: vec2<f32>, coarser: i32, grown: f32 }
const NO_PLACE: Place = Place(-1, vec2<f32>(0.0), 0, 1.0);
// The tile last looked up for one of the walk's levels: the same tile is not looked up
// again (the hash table every step cost more than the walk's own sums).
struct Looked { key: vec3<u32>, entry: Entry }
fn not_looked() -> Looked { return Looked(vec3<u32>(0xffffffffu), no_entry()); }
fn place_kept(level: i32, uv: vec2<f32>, looked: ptr<function, Looked>) -> Place {
    let n = f32(1u << u32(level));
    let tile = min(floor(uv * n), vec2<f32>(n - 1.0));
    return place_held(level, vec2<u32>(tile), (uv * n - tile) * DEM_TEXELS, looked);
}
// Whether the step's tile stands in for finer ones there are none of: a coarse level right
// at the camera.
var<private> standing_in: bool = false;
// Whether a point `d` from the camera takes its texel from the camera's at `level`.
fn is_near(level: i32, d: vec3<f32>) -> bool {
    return (level >= NEAR_LEVEL || standing_in) && dot(d, d) < relief.near_frac.z;
}
// `level`'s tile and texel position for the point `d` from the camera (`is_near`):
// whole texels in integers, so the fraction keeps f32's precision at every level.
fn place_near(level: i32, d: vec3<f32>, looked: ptr<function, Looked>) -> Place {
    let hx = relief.near_hess_x; let hx2 = relief.near_hess_x2;
    let hy = relief.near_hess_y; let hy2 = relief.near_hess_y2;
    let dd = d * d;
    let cross = vec3<f32>(d.x * d.y, d.x * d.z, d.y * d.z);
    let off = relief.near_frac.xy + vec2<f32>(
        dot(relief.near_grad_x.xyz, d) + 0.5 * dot(hx.xyz, dd) + dot(vec3<f32>(hx.w, hx2.x, hx2.y), cross),
        dot(relief.near_grad_y.xyz, d) + 0.5 * dot(hy.xyz, dd) + dot(vec3<f32>(hy.w, hy2.x, hy2.y), cross),
    );
    let whole = floor(off);
    let side = i32(DEM_TEXELS) << u32(NEAR_ZOOM);
    let x = ((i32(relief.near.x) + i32(whole.x)) % side + side) % side;
    let y = clamp(i32(relief.near.y) + i32(whole.y), 0, side - 1);
    let shift = u32(NEAR_ZOOM - level);
    let g = vec2<u32>(u32(x), u32(y));
    let fraction = (vec2<f32>(g & vec2<u32>((1u << shift) - 1u)) + (off - whole)) / f32(1u << shift);
    let texel = g >> vec2<u32>(shift);
    let last = u32(DEM_TEXELS) - 1u;
    return place_held(level, texel / u32(DEM_TEXELS), vec2<f32>(texel & vec2<u32>(last)) + fraction, looked);
}
// The place at `level` of the point `d` from the camera, on the map at `uv`.
fn locate(level: i32, d: vec3<f32>, uv: vec2<f32>, looked: ptr<function, Looked>) -> Place {
    if is_near(level, d) { return place_near(level, d, looked); }
    return place_kept(level, uv, looked);
}
fn place_held(level: i32, tile: vec2<u32>, at: vec2<f32>, looked: ptr<function, Looked>) -> Place {
    let key = vec3<u32>(u32(level), tile.x, tile.y);
    if any(key != (*looked).key) {
        let entry = entry_of(key.x, key.y, key.z);
        let flag = entry.flag;
        // Stored only when not yet: every pixel storing to the same few words made
        // the walk wait on them.
        if flag >= 0 && read_tiles[flag] == 0u { read_tiles[flag] = 1u; }
        *looked = Looked(key, entry);
    }
    let entry = (*looked).entry;
    return Place(entry.layer, at, entry.coarser, entry.grown);
}
// The highest bilinear height (metres) inside the texel at `at` (the most of its 3×3
// heights, `peaks`, as the CPU's finest block maxima); NOT_HELD without the tile.
fn texel_top(at: Place) -> f32 {
    if at.layer < 0 { return NOT_HELD; }
    let last = i32(DEM_TEXELS) - 1;
    let texel = clamp(vec2<i32>(at.at), vec2<i32>(0), vec2<i32>(last));
    let scale = scales[at.layer];
    return scale.x + (f32(textureLoad(peaks, texel, at.layer, 0).x) + 0.5) * scale.y;
}
// The bilinear height (metres) at `at`, as `Elevation::height_m`; NOT_HELD.
fn bilinear(at: Place) -> f32 {
    if at.layer < 0 { return NOT_HELD; }
    let p = at.at - vec2<f32>(0.5);
    let corner = vec2<i32>(floor(p));
    let f = clamp(p - floor(p), vec2<f32>(0.0), vec2<f32>(1.0));
    let a = steps_of(at.layer, corner);
    let b = steps_of(at.layer, corner + vec2<i32>(1, 0));
    let c = steps_of(at.layer, corner + vec2<i32>(0, 1));
    let d = steps_of(at.layer, corner + vec2<i32>(1, 1));
    let top = a + (b - a) * f.x;
    let scale = scales[at.layer];
    return scale.x + (top + (c + (d - c) * f.x - top) * f.y) * scale.y;
}
// The bilinear height (metres) at `at` as it goes on along the map at `rate` (texels
// per unit along the ray), within the same four samples: h0 + h1·s + h2·s² after s.
fn bilinear_along(at: Place, rate: vec2<f32>) -> vec3<f32> {
    let p = at.at - vec2<f32>(0.5);
    let corner = vec2<i32>(floor(p));
    let f = clamp(p - floor(p), vec2<f32>(0.0), vec2<f32>(1.0));
    let a = steps_of(at.layer, corner);
    let b = steps_of(at.layer, corner + vec2<i32>(1, 0));
    let c = steps_of(at.layer, corner + vec2<i32>(0, 1));
    let d = steps_of(at.layer, corner + vec2<i32>(1, 1));
    let top = a + (b - a) * f.x;
    let k = a - b - c + d;
    let scale = scales[at.layer];
    return vec3<f32>(
        scale.x + (top + (c + (d - c) * f.x - top) * f.y) * scale.y,
        ((b - a + k * f.y) * rate.x + (c - a + k * f.x) * rate.y) * scale.y,
        k * rate.x * rate.y * scale.y,
    );
}
// Where the ray enters and leaves the ellipsoid with semi-axes `axes` (x > y: missed).
fn span(camera: vec3<f32>, dir: vec3<f32>, axes: vec3<f32>) -> vec2<f32> {
    let q = 1.0 / (axes * axes);
    let a = dot(dir, q * dir);
    let b = dot(camera, q * dir);
    let c = dot(camera, q * camera) - 1.0;
    let disc = b * b - a * c;
    if disc < 0.0 || a <= 0.0 { return vec2<f32>(1.0, 0.0); }
    let root = sqrt(disc);
    return vec2<f32>((-b - root) / a, (-b + root) / a);
}
// How far past a block's edge a step goes (along the ray): `EXIT_NUDGE_TEXELS`, or two
// steps of an f32 map coordinate where those are longer (`UV_STEP`), but near the
// camera only two of the distance's (`NEAR_T_STEP`).
fn exit_nudge(level: i32, d: vec3<f32>, t: f32, texels: f32, speed: f32) -> f32 {
    if is_near(level, d) { return max(EXIT_NUDGE_TEXELS / speed, t * NEAR_T_STEP); }
    return max(EXIT_NUDGE_TEXELS, UV_STEP * texels) / speed;
}
// Distance along the ray to leave a block `size` wide from `inside` it, at rate `rate`.
fn leave(inside: f32, rate: f32, size: f32) -> f32 {
    if rate > 0.0 { return (size - inside) / rate; }
    if rate < 0.0 { return -inside / rate; }
    return 3.4e38;
}
fn height_above(p: vec3<f32>) -> f32 {
    let g = sqrt(dot(p, p * relief.q.xyz));
    return length(p) * (1.0 - 1.0 / g);
}
// The height over the surface of the point `d` from the camera: within the near map's
// range from the camera's own (`near_height`), where an f32 position (a world unit is
// an Earth radius) holds heights only to most of a metre: rays that met the ground
// that much early or late drew close flat land as spikes (Julien's recording,
// 2026-12-01).
fn height_near(d: vec3<f32>) -> f32 {
    if dot(d, d) >= relief.near_frac.z { return height_above(relief.camera.xyz + d); }
    let g = relief.near_height; let a = relief.near_height_hess; let b = relief.near_height_hess2;
    return g.w + dot(g.xyz, d) + 0.5 * dot(a.xyz, d * d) + a.w * d.x * d.y + b.x * d.x * d.z + b.y * d.y * d.z;
}
// Where a point lies on the map and how the ray moves over it (`terrain::Anchor`).
struct Spot {
    uv: vec2<f32>,
    rate: vec2<f32>,
    latitude_cosine: f32,
    climb: f32,
    past_limit: bool,
}
fn spot(p: vec3<f32>, dir: vec3<f32>) -> Spot {
    let normal = normalize(p * relief.q.xyz);
    let across_sq = max(dot(normal.xy, normal.xy), 1e-24);
    var u = atan2(normal.y, normal.x) / (2.0 * PI) + 0.5;
    if u >= 1.0 { u -= 1.0; }
    let s = clamp(normal.z, -MERCATOR_MAX_SINE, MERCATOR_MAX_SINE);
    let uv = vec2<f32>(max(u, 0.0), clamp(0.5 - log((1.0 + s) / (1.0 - s)) / (4.0 * PI), 0.0, 1.0));
    let turn = (dir - normal * dot(dir, normal)) / length(p);
    let sine = clamp(normal.z, -0.999999, 0.999999);
    let rate = vec2<f32>(
        (normal.x * turn.y - normal.y * turn.x) / across_sq / (2.0 * PI),
        -turn.z / ((1.0 - sine * sine) * 2.0 * PI),
    );
    return Spot(uv, rate, sqrt(across_sq), dot(dir, normal), abs(normal.z) > MERCATOR_MAX_SINE);
}

// How a walk ended.
struct Walk {
    // The last point found above the maxima (with the margin), and a texel there.
    above: f32,
    texel_t: f32,
    // Where it met the heights (-1: it did not).
    hit: f32,
    // Whether it ended without an answer (a tile not held, past the map's limit).
    unknown: bool,
    // Toward the sun: the least clearance over the margin (`SunMargin`).
    least: f32,
}

// Where a walk met the ground: the last point above it and the first under it (their
// clearances), at `level` (blended from the next coarser one by `weight`; -1: not met).
struct Met { t0: f32, c0: f32, t1: f32, c1: f32, level: i32, blends: bool, weight: f32 }

// Walks the ray from `rel` (from the camera) along `dir` from `from` to `end`, at levels by distance
// for `angle` (view angle per pixel). `safe`: maxima with the margin and the levels
// on both sides of an edge, for a start the CPU can trust. `lift`: toward the sun, the
// height it started above the ground (0: the view's ray).
// `top_mip`: the coarsest blocks tried first (`TOP_MIP`; 0 close to the ground).
fn walk(rel: vec3<f32>, dir: vec3<f32>, start: f32, end: f32, angle: f32, safe: bool, lift: f32, top_mip: i32) -> Walk {
    let to_world = relief.march.x;
    let margin = select(0.0, relief.march.z, safe);
    let exaggeration = to_world * EARTH_RADIUS_M;
    var result = Walk(start, 0.0, -1.0, false, 3.4e38);
    var t = start;
    var last = vec2<f32>(-1.0, 0.0); // the last point above the heights and its clearance
    // Whether the walk went under the maxima since `above` (it may have passed a ridge
    // the CPU's steps meet).
    var loose = false;
    var next_mip = top_mip;
    // The tiles last looked up for the step's own level and the ones on either side.
    var own_looked = not_looked();
    var coarse_looked = own_looked;
    var fine_looked = own_looked;
    var fallback_looked = own_looked;
    var met = Met(0.0, 0.0, 0.0, 0.0, -1, false, 1.0);
    // Where the view's ray met the ground inside a cell: the clearance's c1 and c2 there.
    var piece = vec2<f32>(3.4e38);
    for (var step = 0u; step < relief.raster.w; step++) {
        let d = rel + dir * t;
        let p = relief.camera.xyz + d;
        let h = height_near(d);
        // The floor: the sea's surface, or with the Seafloor 11 km under it (`q.w`).
        if t >= end || h <= relief.q.w {
            if !loose { result.above = t; }
            return result;
        }
        let at = spot(p, dir);
        if at.past_limit { result.unknown = true; return result; }
        let zoom = log2(2.0 * PI * EARTH_RADIUS_M * max(at.latitude_cosine, MIN_LATITUDE_COSINE) / (DEM_TEXELS * max(t * EARTH_RADIUS_M * angle, 0.01) * PIXELS_PER_TEXEL));
        let wanted = clamp(i32(floor(zoom)), 0, i32(relief.near.z));
        if wanted >= COARSE_COORDINATE_LEVEL && !is_near(wanted, d) { result.unknown = true; return result; }
        // The tiles under the point, looked up once a step.
        var level = wanted;
        standing_in = false;
        var own = locate(level, d, at.uv, &own_looked);
        // A level not held yet (a tile the view has not needed before: round a camera
        // that moved, the finest levels) is stood in for by the finest held one under
        // it, as the CPU's march does (`terrain::dem_tile`), but only over the open
        // air: its maxima count `FALLBACK_CLEARANCE_M` higher, and the walk ends without
        // an answer where it would go under them.
        var fallback = false;
        // A level there is no tile of: the finest one there is, read as its own level
        // (the CPU's `terrain::dem_tile`).
        standing_in = own.coarser > 0;
        if standing_in {
            level = wanted - own.coarser;
            own = locate(level, d, at.uv, &fallback_looked);
        }
        if own.layer < 0 && !standing_in {
            for (var below = wanted - 1; below >= max(wanted - FALLBACK_LEVELS, 0); below--) {
                let stand_in = locate(below, d, at.uv, &fallback_looked);
                if stand_in.layer >= 0 {
                    own = stand_in;
                    level = below;
                    fallback = true;
                    break;
                }
            }
        }
        let fraction = zoom - f32(level);
        // Heights still growing in blend with the next coarser level's, as those in the
        // level's own band do (a stand-in is past its band: `fraction` is over 1). That
        // one counts as grown: the finest two often come together, and waiting for them
        // left every picture of those moments to the CPU.
        let growing = !fallback && own.grown < 1.0;
        var blends = !fallback && relief.march.w > 0.5 && level > 0 && (fraction < BLEND_LEVELS || growing);
        var weight = select(1.0, clamp(fraction / BLEND_LEVELS, 0.0, 1.0) * own.grown, blends);
        var finer = !fallback && !standing_in && safe && level < i32(relief.near.z) && fraction > 1.0 - LEVEL_EDGE;
        var coarser = !fallback && level > 0 && (growing || (safe && fraction < LEVEL_EDGE) || (relief.march.w > 0.5 && fraction < BLEND_LEVELS + select(0.0, LEVEL_EDGE, safe)));
        var clearance = margin + select(0.0, FALLBACK_CLEARANCE_M * to_world * f32(wanted - level), fallback);
        let texels = DEM_TEXELS * exp2(f32(level));
        let speed = max(length(at.rate) * texels, 1e-12);
        var nudge = exit_nudge(level, d, t, texels, speed);
        if at.climb < 0.0 { nudge = min(nudge, NUDGE_DROP_M * to_world / -at.climb); }
        result.texel_t = 1.0 / speed;
        // Toward the sun, the soft edge's width past the sun's own (`SunMargin`).
        let soft_base = min(2.0 * PI * at.latitude_cosine / texels * SHADOW_SOFT_TEXEL_SHARE * exaggeration, lift / 2.0);
        // Exits come from the map's rate here, but the ray's path over the map bends
        // (meridians converge, Mercator stretches north): a step stays short enough
        // that it strays less than a texel, within the maxima's widening of two.
        let texel_world = 2.0 * PI * max(at.latitude_cosine, MIN_LATITUDE_COSINE) / texels;
        let tangent = sqrt(max(1.0 - at.latitude_cosine * at.latitude_cosine, 0.0)) / max(at.latitude_cosine, MIN_LATITUDE_COSINE);
        let longest = sqrt(2.0 / (texel_world * (1.0 + tangent))) / speed;
        var coarse_at = NO_PLACE;
        var fine_at = NO_PLACE;
        if coarser {
            coarse_at = locate(level - 1, d, at.uv, &coarse_looked);
            // None there (it comes later than the finer one sometimes): nothing to blend with.
            if coarse_at.layer < 0 && coarse_at.coarser > 0 {
                coarser = false;
                blends = false;
                weight = 1.0;
            }
        }
        if finer {
            fine_at = locate(level + 1, d, at.uv, &fine_looked);
            // None there: this level stands in for it. Not held yet: the same, over the
            // open air only.
            if fine_at.coarser > 0 {
                finer = false;
            } else if fine_at.layer < 0 {
                finer = false;
                clearance += FALLBACK_CLEARANCE_M * to_world;
                fallback = true;
            }
        }
        if own.layer < 0 || (coarser && coarse_at.layer < 0) {
            result.unknown = true;
            return result;
        }
        var moved = false;
        // One level coarser than the last block cleared at most (the max-mipmap walk).
        for (var mip = min(next_mip, TOP_MIP); mip >= 1; mip--) {
            var top = block_top(own, mip);
            if coarser { top = max(top, block_top(coarse_at, mip - 1)); }
            if finer { top = max(top, block_top(fine_at, mip + 1)); }
            let top_world = top * to_world + clearance;
            if h > top_world {
                let size = exp2(f32(mip + 1));
                let inside = own.at - floor(own.at / size) * size;
                let rate = at.rate * texels;
                var exit = min(min(leave(inside.x, rate.x, size), leave(inside.y, rate.y, size)), longest);
                if at.climb < 0.0 { exit = min(exit, (h - top_world) / -at.climb); }
                last = vec2<f32>(t, h - top_world);
                t += max(exit, 0.0) + nudge;
                // Past a stretch under the maxima the open air no longer counts.
                if !loose { result.above = t; }
                next_mip = mip + 1;
                moved = true;
                break;
            }
        }
        if moved { continue; }
        if fallback { result.unknown = true; return result; }
        // Within a block of the ground: texel by texel.
        next_mip = 1;
        var top = texel_top(own);
        if coarser { top = max(top, texel_top(coarse_at)); }
        // The finer level's texels are half as wide: its blocks of two (widened by
        // two of its texels) cover the whole texel this step may cross.
        if finer { top = max(top, block_top(fine_at, 0)); }
        var ground_world = top * to_world + margin;
        let over_top = h > ground_world;
        let rate = at.rate * texels;
        let inside = own.at - floor(own.at);
        var exit = min(leave(inside.x, rate.x, 1.0), leave(inside.y, rate.y, 1.0));
        // Under the texel's highest point: the ground along the ray to the next of the
        // heights' bilinear cells, exactly (the coarser level's cells end at this
        // level's texel edges), in place of quarter-texel samples.
        var along = vec3<f32>(0.0);
        if !over_top {
            // The heights themselves, as the CPU's.
            along = bilinear_along(own, rate);
            if blends {
                let coarse = bilinear_along(coarse_at, rate * 0.5);
                along = coarse + (along - coarse) * weight;
            }
            let ground = along.x;
            ground_world = ground * to_world;
            if h <= ground_world {
                met = Met(last.x, last.y, t, h - ground_world, level, blends, weight);
                break;
            }
            if lift > 0.0 {
                let soft = (t - start) * SUN_RADIUS_RAD + soft_base;
                if soft > 0.0 { result.least = min(result.least, (h - ground_world) / soft); }
            }
        }
        last = vec2<f32>(t, h - ground_world);
        if !over_top {
            let cell = own.at - vec2<f32>(0.5) - floor(own.at - vec2<f32>(0.5));
            // Within a cell the clearance is exact, so a piece runs to the cell's edge
            // only, not also to the texel's inside it: about half the pieces (M1 at
            // 1920 × 1200: view pass 47.2 → 44.7 ms top-down, 73.2 → 67.3 tilted,
            // 2026-11-26). Not where the coarser level is blended in: its cells end at
            // this level's texel edges.
            if !blends { exit = 3.4e38; }
            exit = min(min(exit, longest), min(leave(cell.x, rate.x, 1.0), leave(cell.y, rate.y, 1.0)));
            // A ray going down ends the piece where it would reach the ground's height
            // here: a ray straight down crosses no cell.
            if at.climb < 0.0 { exit = min(exit, 2.0 * (h - ground_world) / -at.climb); }
            // The clearance over the piece: c0 + c1·s + c2·s² (the ray rises at `climb`).
            let c0 = h - ground_world;
            let c1 = at.climb - along.y * to_world;
            let c2 = -along.z * to_world;
            var low_s = max(exit, 0.0);
            var low = c0 + low_s * (c1 + low_s * c2);
            if c2 > 0.0 {
                let s = -c1 / (2.0 * c2);
                let there = c0 + s * (c1 + s * c2);
                if s > 0.0 && s < low_s && there < low { low_s = s; low = there; }
            }
            if low <= 0.0 {
                // The view's root is found after the loop (fewer values live in it);
                // toward the sun only meeting the ground counts.
                met = Met(t, c0, t + low_s, low, level, blends, weight);
                if lift <= 0.0 { piece = vec2<f32>(c1, c2); }
                break;
            }
            // Toward the sun: the least clearance over the piece for the soft edge.

        } else if at.climb < 0.0 {
            exit = min(exit, (h - ground_world) / -at.climb);
        }
        t += max(exit, 0.0) + nudge;
        if over_top && !loose { result.above = t; }
        loose = loose || !over_top;
    }
    if met.level < 0 {
        result.unknown = true;
        return result;
    }
    if piece.x < 3.0e38 {
        // The first root of the clearance in the cell, bracketed closely for the
        // refinement.
        let c0 = met.c0; let c1 = piece.x; let c2 = piece.y;
        let low_s = met.t1 - met.t0;
        var root = low_s;
        if abs(c2) * low_s <= 1e-6 * abs(c1) {
            if c1 < 0.0 { root = min(-c0 / c1, low_s); }
        } else {
            let disc = max(c1 * c1 - 4.0 * c2 * c0, 0.0);
            let q = -0.5 * (c1 + select(-1.0, 1.0, c1 >= 0.0) * sqrt(disc));
            let r1 = q / c2;
            let r2 = c0 / q;
            root = min(min(select(3.4e38, r1, r1 > 0.0), select(3.4e38, r2, r2 > 0.0)), low_s);
        }
        let before = root * (1.0 - ROOT_BRACKET);
        let after = min(root * (1.0 + ROOT_BRACKET), low_s);
        let t = met.t0;
        met.t0 = t + before;
        met.c0 = c0 + before * (c1 + before * c2);
        met.t1 = t + after;
        met.c1 = min(c0 + after * (c1 + after * c2), 0.0);
    }
    // Met the ground: refined between the last point above and this one. Here, after
    // the loop, a group of threads refines once; inside it, once for every step any of
    // its threads met the ground on. Toward the sun only meeting it counts.
    // The Illinois method: an end kept twice in a row counts half, so the bracket
    // closes from both sides. Plain false position kept one end and stopped metres
    // short on grazing rays: the CPU took ground up to 7 m past the first it meets
    // (Julien's close view over Bremen, 2026-12-01). Two steps and the last
    // interpolation hold it as close as more steps do, at less cost per pixel.
    var t0 = met.t0; var c0 = met.c0;
    var t1 = met.t1; var c1 = met.c1;
    var kept = 0;
    if t0 >= 0.0 && lift <= 0.0 {
        for (var i = 0; i < HIT_REFINEMENTS; i++) {
            if c0 - c1 <= 0.0 || t1 - t0 <= t1 * HIT_CLOSE_SHARE { break; }
            let tm = t0 + (t1 - t0) * c0 / (c0 - c1);
            let dm = rel + dir * tm;
            // The map position only where a level takes it (not from the near map):
            // close in, the refinement needs no atan2 and log.
            var uv = vec2<f32>(0.0);
            if !is_near(met.level - select(0, 1, met.blends), dm) {
                uv = spot(relief.camera.xyz + dm, dir).uv;
            }
            var gm = bilinear(locate(met.level, dm, uv, &own_looked));
            if met.blends {
                let cm = bilinear(locate(met.level - 1, dm, uv, &coarse_looked));
                gm = cm + (gm - cm) * met.weight;
            }
            let c = height_near(dm) - gm * to_world;
            if c > 0.0 {
                t0 = tm; c0 = c;
                if kept == 1 { c1 *= 0.5; }
                kept = 1;
            } else {
                t1 = tm; c1 = c;
                if kept == -1 { c0 *= 0.5; }
                kept = -1;
            }
        }
    }
    // The ground between the bracket's ends, as its last interpolation puts it.
    result.hit = select(t1, t0 + (t1 - t0) * c0 / (c0 - c1), t0 >= 0.0 && c0 - c1 > 0.0);
    return result;
}

// The share of the sun seen at the relief's ground `p` met `distance` along the view
// (`terrain::sun_light`); -1 when not known.
fn sun_seen(rel: vec3<f32>, distance: f32) -> f32 {
    let p = relief.camera.xyz + rel;
    let sun = relief.sun.xyz;
    let up = normalize(p * relief.q.xyz);
    let to_world = relief.march.x;
    let exaggeration = to_world * EARTH_RADIUS_M;
    let fade = relief.shade.y;
    let dip = sqrt(2.0 * max(height_above(p) / max(exaggeration, 1e-30), 0.0)) * fade;
    if fade <= 0.0 || dot(sun, up) + dip <= SUN_RISE_START_COSINE { return 1.0; }
    let angle = relief.march.y * SHADOW_DETAIL_COARSER;
    let texel = distance * angle * PIXELS_PER_TEXEL;
    let lift = max(SHADOW_LIFT_M * to_world, texel * SHADOW_LIFT_TEXELS * exaggeration);
    let start_rel = rel + up * lift - sun * distance;
    let shell = span(relief.camera.xyz + start_rel, sun, relief.axes.xyz + vec3<f32>(relief.axes.w));
    if shell.x > shell.y { return 1.0; }
    let toward = walk(start_rel, sun, max(shell.x, distance), shell.y, angle, false, lift, TOP_MIP);
    if toward.hit >= 0.0 { return 1.0 - fade; }
    if toward.unknown { return -1.0; }
    let x = clamp(toward.least, 0.0, 1.0);
    return 1.0 - fade * (1.0 - x * x * (3.0 - 2.0 * x));
}

// The relief's slope (rise over run east and north, exaggerated, capped) at `at` of
// `level`, as `terrain::slope` reads `Elevation::slopes_m`.
fn slope_of(at: Place, level: i32, latitude_cosine: f32) -> vec2<f32> {
    let p = at.at - vec2<f32>(0.5);
    let corner = vec2<i32>(floor(p));
    let f = p - floor(p);
    let layer = at.layer;
    var sample = array<f32, 4>(0.0, 0.0, 0.0, 0.0);
    let offsets = array<vec2<i32>, 4>(vec2<i32>(1, 0), vec2<i32>(-1, 0), vec2<i32>(0, -1), vec2<i32>(0, 1));
    for (var k = 0; k < 4; k++) {
        let c = corner + offsets[k];
        let a = steps_of(layer, c);
        let b = steps_of(layer, c + vec2<i32>(1, 0));
        let cc = steps_of(layer, c + vec2<i32>(0, 1));
        let d = steps_of(layer, c + vec2<i32>(1, 1));
        let top = a + (b - a) * f.x;
        sample[k] = top + (cc + (d - cc) * f.x - top) * f.y;
    }
    let run_m = 2.0 * PI * EARTH_RADIUS_M * max(latitude_cosine, MIN_LATITUDE_COSINE) / (exp2(f32(level)) * DEM_TEXELS);
    let exaggeration = relief.march.x * EARTH_RADIUS_M;
    // Differences of steps: the tile's base cancels, its step stays.
    let rise = vec2<f32>(sample[0] - sample[1], sample[2] - sample[3]) * scales[layer].y;
    return clamp(rise / (2.0 * run_m) * exaggeration, vec2<f32>(-MAX_SLOPE), vec2<f32>(MAX_SLOPE));
}
// The slope at the ground `t` along `dir`, as `terrain::met_at` and `hit_on` shade it:
// the level for that distance held as itself, blended from the next coarser one's
// slope over the level's band where the heights blend; NO_SLOPE where a tile that
// needs is not held (or past the map's limit), and the CPU shades it.
fn hit_slope(dir: vec3<f32>, t: f32) -> vec2<f32> {
    let d = dir * t;
    let p = relief.camera.xyz + d;
    if abs(p.z) / length(p) > MERCATOR_MAX_SINE { return vec2<f32>(NO_SLOPE); }
    let at = spot(p, dir);
    let zoom = log2(2.0 * PI * EARTH_RADIUS_M * max(at.latitude_cosine, MIN_LATITUDE_COSINE) / (DEM_TEXELS * max(t * EARTH_RADIUS_M * relief.march.y, 0.01) * PIXELS_PER_TEXEL));
    var level = clamp(i32(floor(zoom)), 0, i32(relief.near.z));
    if level >= COARSE_COORDINATE_LEVEL && !is_near(level, d) { return vec2<f32>(NO_SLOPE); }
    var looked = not_looked();
    standing_in = false;
    var own = locate(level, d, at.uv, &looked);
    if own.coarser > 0 {
        standing_in = true;
        level -= own.coarser;
        own = locate(level, d, at.uv, &looked);
    }
    if own.layer < 0 { return vec2<f32>(NO_SLOPE); }
    var slope = slope_of(own, level, at.latitude_cosine);
    let toward = clamp(zoom - f32(level), 0.0, 1.0) * own.grown;
    if toward < 1.0 && relief.march.w > 0.5 && level > 0 {
        var coarse_looked = not_looked();
        let coarse = locate(level - 1, d, at.uv, &coarse_looked);
        // None there: its own slope, as the walk takes its own height.
        if coarse.layer < 0 { return select(vec2<f32>(NO_SLOPE), slope, coarse.coarser > 0); }
        let before = slope_of(coarse, level - 1, at.latitude_cosine);
        slope = before + (slope - before) * toward;
    }
    return slope;
}

// The view's ray for pixel `i` of `width` (unit).
fn ray(i: u32, width: u32, height: u32) -> vec3<f32> {
    let x = i % width; let y = i / width;
    return ray_through(vec2<f32>(f32(x) + 0.5, f32(y) + 0.5), width, height);
}
// The view's ray through the point `at` (in pixels, from the top left corner).
fn ray_through(at: vec2<f32>, width: u32, height: u32) -> vec3<f32> {
    let nx = at.x / f32(width) * 2.0 - 1.0;
    let ny = 1.0 - at.y / f32(height) * 2.0;
    return normalize(relief.right.xyz * (nx * relief.camera.w * relief.right.w) + relief.up.xyz * (ny * relief.right.w) - relief.forward.xyz);
}

// Square blocks of pixels whose rays a cone walks first (`cone`): their own walks
// start where it ended. Up there the rays of a block walk alike, the open air was
// four in ten of their steps (2026-11-24), and one walk for 64 rays costs little.
const CONE_SIDE: u32 = 8u;
// The planes per pixel before the cones' starts (`relief::PLANES`).
const PLANES: u32 = 6u;
// A cone's rays stay within this share of a block of its middle ray's: the block and
// the eight around it hold them all.
const CONE_SHARE: f32 = 0.9;
// Not held, or no answer: a height no ray clears.
const UNCLEARED: f32 = 3.4e38;

// The highest top (metres) of mip `mip` at `offset` (texels) from `at`, a place in
// the tile `key` (level, x, y): in the neighbouring tile past its edge. UNCLEARED where
// that tile is not held or past the map.
fn corner_top(key: vec3<u32>, at: Place, offset: vec2<f32>, mip: i32) -> f32 {
    let corner = at.at + offset;
    let shift = floor(corner / DEM_TEXELS);
    var layer = at.layer;
    if any(shift != vec2<f32>(0.0)) {
        let n = i32(1u << key.x);
        let x = ((i32(key.y) + i32(shift.x)) % n + n) % n;
        let y = i32(key.z) + i32(shift.y);
        if y < 0 || y >= n { return UNCLEARED; }
        let entry = entry_of(key.x, u32(x), u32(y));
        // Growing in, it may still stand as high as the coarser level.
        if entry.grown < 1.0 { return UNCLEARED; }
        layer = entry.layer;
        if layer >= 0 && read_tiles[layer] == 0u { read_tiles[layer] = 1u; }
    }
    if layer < 0 { return UNCLEARED; }
    return block_top(Place(layer, corner - shift * DEM_TEXELS, 0, 1.0), mip);
}
// The highest top (metres) of mip `mip` (blocks `size` texels wide) over the blocks a
// cone sweeps: from `at`, `path` texels on, `radius` texels around (at most three
// blocks across: the path stays within a block, the cone narrower than one).
fn swept_top(key: vec3<u32>, at: Place, path: vec2<f32>, radius: f32, size: f32, mip: i32) -> f32 {
    let low = floor((min(at.at, at.at + path) - vec2<f32>(radius)) / size);
    let high = floor((max(at.at, at.at + path) + vec2<f32>(radius)) / size);
    let origin = Place(at.layer, vec2<f32>(0.0), 0, 1.0);
    var top = 0.0;
    for (var y = low.y; y <= high.y; y += 1.0) {
        for (var x = low.x; x <= high.x; x += 1.0) {
            top = max(top, corner_top(key, origin, (vec2<f32>(x, y) + vec2<f32>(0.5)) * size, mip));
        }
    }
    return top;
}

// How far along `dir` (from the camera, from `start` to `end`) every ray within
// `spread` of it (world units per unit along the ray) stays over the maxima, with
// the margin and the levels either side of an edge as the view's `walk`: the
// max-mipmap walk over the blocks around the ray's, while the cone is narrower than
// a block.
fn cone_walk(dir: vec3<f32>, start: f32, end: f32, spread: f32) -> f32 {
    let to_world = relief.march.x;
    let margin = relief.march.z;
    var t = start;
    var next_mip = TOP_MIP;
    var own_looked = not_looked();
    var coarse_looked = own_looked;
    var fine_looked = own_looked;
    for (var step = 0u; step < relief.raster.w; step++) {
        let d = dir * t;
        let p = relief.camera.xyz + d;
        let h = height_near(d);
        if t >= end || h <= relief.q.w { return t; }
        let at = spot(p, dir);
        if at.past_limit || at.latitude_cosine < MIN_LATITUDE_COSINE { return t; }
        let zoom = log2(2.0 * PI * EARTH_RADIUS_M * at.latitude_cosine / (DEM_TEXELS * max(t * EARTH_RADIUS_M * relief.march.y, 0.01) * PIXELS_PER_TEXEL));
        var level = clamp(i32(floor(zoom)), 0, i32(relief.near.z));
        if level >= COARSE_COORDINATE_LEVEL && !is_near(level, d) { return t; }
        standing_in = false;
        var own = locate(level, d, at.uv, &own_looked);
        // As `walk`: the finest tile there is for levels there are none of.
        standing_in = own.coarser > 0;
        if standing_in {
            level -= own.coarser;
            own = locate(level, d, at.uv, &own_looked);
        }
        let fraction = zoom - f32(level);
        var finer = !standing_in && level < i32(relief.near.z) && fraction > 1.0 - LEVEL_EDGE;
        let coarser = level > 0 && (own.grown < 1.0 || fraction < LEVEL_EDGE || (relief.march.w > 0.5 && fraction < BLEND_LEVELS + LEVEL_EDGE));
        let texels = DEM_TEXELS * exp2(f32(level));
        let speed = max(length(at.rate) * texels, 1e-12);
        var nudge = exit_nudge(level, d, t, texels, speed);
        if at.climb < 0.0 { nudge = min(nudge, NUDGE_DROP_M * to_world / -at.climb); }
        // A texel's width here (world units): the cone's rays and blocks in texels.
        let texel_world = 2.0 * PI * at.latitude_cosine / texels;
        let tangent = sqrt(max(1.0 - at.latitude_cosine * at.latitude_cosine, 0.0)) / at.latitude_cosine;
        let longest = sqrt(2.0 / (texel_world * (1.0 + tangent))) / speed;
        let sine = sqrt(max(1.0 - at.latitude_cosine * at.latitude_cosine, 0.0));
        var coarse_at = NO_PLACE;
        var fine_at = NO_PLACE;
        if coarser { coarse_at = locate(level - 1, d, at.uv, &coarse_looked); }
        if finer {
            fine_at = locate(level + 1, d, at.uv, &fine_looked);
            finer = fine_at.coarser == 0;
        }
        if own.layer < 0 || (coarser && coarse_at.layer < 0) || (finer && fine_at.layer < 0) { return t; }
        let radius = spread * t;
        var moved = false;
        for (var mip = min(next_mip, TOP_MIP); mip >= 1; mip--) {
            let size = exp2(f32(mip + 1));
            // The nine blocks (world units, middle to corner) within the map's limit
            // and, where the rays need it, the near map's range.
            let reach = 2.13 * size * texel_world;
            if sine + reach > MERCATOR_MAX_SINE { continue; }
            let far = length(d) + reach;
            if level >= COARSE_COORDINATE_LEVEL && far * far >= relief.near_frac.z { continue; }
            let widest = CONE_SHARE * size * texel_world;
            if radius >= widest { continue; }
            // To the block's edge, as the view's walk, while the cone stays narrow enough.
            let inside = own.at - floor(own.at / size) * size;
            let rate = at.rate * texels;
            var exit = min(min(leave(inside.x, rate.x, size), leave(inside.y, rate.y, size)), longest);
            exit = min(exit, (widest - radius) / spread);
            // The blocks the cone sweeps to there, at each level the rays read.
            let path = rate * (exit + nudge);
            let swept = (radius + spread * (exit + nudge)) / texel_world;
            var top = swept_top(own_looked.key, own, path, swept, size, mip);
            if coarser { top = max(top, swept_top(coarse_looked.key, coarse_at, path / 2.0, swept / 2.0, size / 2.0, mip - 1)); }
            if finer { top = max(top, swept_top(fine_looked.key, fine_at, path * 2.0, swept * 2.0, size * 2.0, mip + 1)); }
            let clear = h - radius - (top * to_world + margin);
            if clear <= 0.0 { continue; }
            // The cone's lowest ray nears the maxima at most this fast (a shorter step
            // sweeps less).
            let sink = spread - at.climb;
            if sink > 0.0 { exit = min(exit, clear / sink); }
            if exit <= t * 1e-6 { return t; }
            t += exit + nudge;
            next_mip = mip + 1;
            moved = true;
            break;
        }
        if !moved { return t; }
    }
    return t;
}

// The first row of the band of a pass being walked (`super::band_rows`), in the pass's own
// rows; 0 where a pass is walked as a whole.
fn band_start() -> u32 { return (relief.raster.x >> 16u) * __BAND_UNIT__; }

// One cone a block of `CONE_SIDE` pixels across: where its rays' own walks start
// (after the pixels' planes; 0 where it does not help).
@compute @workgroup_size(8, 8)
fn cone(@builtin(global_invocation_id) at: vec3<u32>) {
    let id = at + vec3<u32>(0u, band_start(), 0u);
    let width = relief.raster.x & 0xffffu; let height = relief.raster.y;
    let across = (width + CONE_SIDE - 1u) / CONE_SIDE;
    if id.x >= across || id.y * CONE_SIDE >= height { return; }
    let slot = PLANES * width * height + id.y * across + id.x;
    starts[slot] = 0.0;
    let low = id.xy * CONE_SIDE;
    let high = min(low + vec2<u32>(CONE_SIDE - 1u), vec2<u32>(width - 1u, height - 1u));
    let dir = ray_through(vec2<f32>(low + high) / 2.0 + vec2<f32>(0.5), width, height);
    // The block's rays are no farther from the middle one than its corners' (the rays
    // within an angle of it fill a cone, whose section with the screen is convex).
    var spread = 0.0;
    for (var corner = 0u; corner < 4u; corner++) {
        let at = vec2<u32>(select(low.x, high.x, (corner & 1u) == 1u), select(low.y, high.y, corner >= 2u));
        spread = max(spread, length(ray_through(vec2<f32>(at) + vec2<f32>(0.5), width, height) - dir));
    }
    spread = spread * 1.01 + 1e-7;
    let camera = relief.camera.xyz;
    let shell = span(camera, dir, relief.axes.xyz + vec3<f32>(relief.axes.w));
    if shell.x > shell.y || shell.y <= 0.0 { return; }
    // Before the shell widened by the cone as wide as where the middle ray enters
    // it, every ray of the block is outside the shell.
    let wide = span(camera, dir, relief.axes.xyz + vec3<f32>(relief.axes.w + spread * max(shell.x, 0.0) * 1.01));
    starts[slot] = cone_walk(dir, max(wide.x, 0.0), shell.y, spread);
}

// The view's rays (`starts`, hits and trust); the sun's share comes in a pass of its
// own (`sun`): the two walks in one kernel kept fewer pixels in flight.
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) at: vec3<u32>) {
    let id = at + vec3<u32>(0u, band_start(), 0u);
    let width = relief.raster.x & 0xffffu; let height = relief.raster.y;
    if id.x >= width || id.y >= height { return; }
    view_ray(id.y * width + id.x, width, height, 0.0);
}
// The trust of a pixel `near` left to `rest`.
const LEFT: f32 = -2.0;
// Triangles round a pixel lie in one surface where the nearness (1 / distance) of opposite
// neighbours is twice its own, to this share: it runs straight over a plane, however steep.
const ONE_SURFACE: f32 = __ONE_SURFACE__;
// How many pixels' widths before the triangles a ray's walk starts, and how far from them its
// ground may lie at most (`meet`).
const NEAR_PIXELS: f32 = __NEAR_PIXELS__;
// It has met the ground once the next step would be this share of a pixel's width.
const MEET_CLOSE: f32 = 0.05;
// ... or after the last step this share of it.
const MEET_LAST: f32 = 0.25;
fn met_at(x: i32, y: i32) -> f32 { return textureLoad(mesh_met, vec2<i32>(x, y), 0).x; }
// Where the ray along `dir` meets the ground `t` away or shortly before or after, where the
// triangles have it: Newton's way over the heights `walk` reads there. -1: not found.
fn meet(dir: vec3<f32>, t: f32) -> f32 {
    let d = dir * t;
    let at = spot(relief.camera.xyz + d, dir);
    if at.past_limit { return -1.0; }
    let zoom = log2(2.0 * PI * EARTH_RADIUS_M * max(at.latitude_cosine, MIN_LATITUDE_COSINE) / (DEM_TEXELS * max(t * EARTH_RADIUS_M * relief.march.y, 0.01) * PIXELS_PER_TEXEL));
    let wanted = clamp(i32(floor(zoom)), 0, i32(relief.near.z));
    if wanted >= COARSE_COORDINATE_LEVEL && !is_near(wanted, d) { return -1.0; }
    var level = wanted;
    var own_looked = not_looked();
    var coarse_looked = own_looked;
    standing_in = false;
    var own = locate(level, d, at.uv, &own_looked);
    standing_in = own.coarser > 0;
    if standing_in {
        level = wanted - own.coarser;
        own = locate(level, d, at.uv, &own_looked);
    }
    if own.layer < 0 { return -1.0; }
    let fraction = zoom - f32(level);
    let blends = relief.march.w > 0.5 && level > 0 && (fraction < BLEND_LEVELS || own.grown < 1.0);
    let weight = select(1.0, clamp(fraction / BLEND_LEVELS, 0.0, 1.0) * own.grown, blends);
    let rate = at.rate * DEM_TEXELS * exp2(f32(level));
    let farthest = NEAR_PIXELS * relief.march.y * t;
    var met = t;
    var on = 0.0;
    for (var i = 0; i < 4; i++) {
        let dm = dir * met;
        let uv = at.uv + at.rate * (met - t);
        var ground = bilinear_along(locate(level, dm, uv, &own_looked), rate);
        if blends {
            let coarse = locate(level - 1, dm, uv, &coarse_looked);
            if coarse.layer < 0 { return -1.0; }
            let before = bilinear_along(coarse, rate * 0.5);
            ground = before + (ground - before) * weight;
        }
        if own_looked.entry.layer < 0 { return -1.0; }
        let clear = height_near(dm) - ground.x * relief.march.x;
        // How fast the ray nears the ground; along it, or from below, the walk must tell.
        let sink = ground.y * relief.march.x - at.climb;
        if sink <= 1e-4 { return -1.0; }
        on = clear / sink;
        met += on;
        if abs(met - t) > farthest { return -1.0; }
        if abs(on) <= met * relief.march.y * MEET_CLOSE { return met; }
    }
    return select(-1.0, met, abs(on) <= met * relief.march.y * MEET_LAST);
}
// The rays whose pixels lie within one surface of the triangles, met with the ground right
// there; the others, and those that did not meet it so, are left to `rest`.
@compute @workgroup_size(8, 8)
fn near(@builtin(global_invocation_id) id: vec3<u32>) {
    let width = relief.raster.x & 0xffffu; let height = relief.raster.y;
    if id.x >= width || id.y >= height { return; }
    let count = width * height;
    let i = id.y * width + id.x;
    let x = i32(id.x); let y = i32(id.y);
    let t = met_at(x, y);
    var one = t > 0.0 && x > 0 && y > 0 && x + 1 < i32(width) && y + 1 < i32(height);
    if one {
        let left = met_at(x - 1, y); let right = met_at(x + 1, y);
        let above = met_at(x, y - 1); let below = met_at(x, y + 1);
        one = min(min(left, right), min(above, below)) > 0.0
            && abs(t / left + t / right - 2.0) < ONE_SURFACE
            && abs(t / above + t / below - 2.0) < ONE_SURFACE;
    }
    starts[3u * count + i] = LEFT;
    if !one { return; }
    let dir = ray(i, width, height);
    let hit = meet(dir, t);
    if hit <= 0.0 { return; }
    // Its texel is at most four pixels wide, or the finest there is: far enough back.
    starts[i] = hit * (1.0 - NEAR_PIXELS * relief.march.y);
    starts[count + i] = hit;
    starts[2u * count + i] = -1.0;
    starts[3u * count + i] = 1.0;
    let slope = hit_slope(dir, hit);
    starts[4u * count + i] = slope.x;
    starts[5u * count + i] = slope.y;
}
const SKYLINE_PIXELS: i32 = 4;
// Before the nearest triangle round pixel (`x`, `y`): from there a ray left over walks (0: from
// the camera, as it looks at one from below; -1: there are none).
fn before_the_triangles(x: i32, y: i32) -> f32 {
    var nearest = 3.4e38;
    for (var k = 0; k < 9; k++) {
        let t = met_at(x + k % 3 - 1, y + k / 3 - 1);
        if t < 0.0 { return 0.0; }
        if t > 0.0 { nearest = min(nearest, t); }
    }
    // A skyline's tip may stand a pixel or two over its triangles.
    for (var below = 2; below <= SKYLINE_PIXELS && nearest > 3.0e38; below++) {
        let t = met_at(x, y + below);
        if t < 0.0 { return 0.0; }
        if t > 0.0 { nearest = t; }
    }
    return select(nearest * (1.0 - NEAR_PIXELS * relief.march.y), -1.0, nearest > 3.0e38);
}
// The ray of pixel `i`, with no triangles anywhere round it, meets no ground, unless the sea
// (which a tile may be missing for) lies under it.
fn open_sky(i: u32, width: u32, height: u32) -> bool {
    let count = width * height;
    let dir = ray(i, width, height);
    let floor_hit = span(relief.camera.xyz, dir, relief.axes.xyz + vec3<f32>(min(relief.q.w, 0.0)));
    if floor_hit.x <= floor_hit.y && floor_hit.y > 0.0 { return false; }
    let shell = span(relief.camera.xyz, dir, relief.axes.xyz + vec3<f32>(relief.axes.w));
    starts[i] = select(0.0, shell.y, shell.x <= shell.y && shell.y > 0.0);
    starts[count + i] = -1.0;
    starts[2u * count + i] = -1.0;
    starts[3u * count + i] = 0.0;
    starts[4u * count + i] = SKY;
    starts[5u * count + i] = NO_SLOPE;
    return true;
}
// The rays `near` left, walked; gathered in each workgroup first (`pending`).
@compute @workgroup_size(16, 16)
fn rest(@builtin(global_invocation_id) id: vec3<u32>, @builtin(local_invocation_index) local: u32) {
    if local == 0u { atomicStore(&pending_count, 0u); }
    workgroupBarrier();
    let width = relief.raster.x & 0xffffu; let height = relief.raster.y;
    if id.x < width && id.y < height {
        let i = id.y * width + id.x;
        if starts[3u * width * height + i] == LEFT { pending[atomicAdd(&pending_count, 1u)] = i; }
    }
    workgroupBarrier();
    if local < atomicLoad(&pending_count) {
        let i = pending[local];
        let close = before_the_triangles(i32(i % width), i32(i / width));
        if close < 0.0 && open_sky(i, width, height) { return; }
        if !view_ray(i, width, height, max(close, 0.0)) { view_ray(i, width, height, 0.0); }
    }
}
// Walks the view's ray of pixel `i`, from `close` on where that is known to lie over the
// ground (0: from the camera, or where its block's cone ended); whether it is done.
fn view_ray(i: u32, width: u32, height: u32, close: f32) -> bool {
    let count = width * height;
    starts[count + i] = -1.0;
    starts[2u * count + i] = -1.0;
    starts[3u * count + i] = 0.0;
    starts[4u * count + i] = NO_SLOPE;
    starts[5u * count + i] = NO_SLOPE;
    let dir = ray(i, width, height);
    let camera = relief.camera.xyz;
    let shell = span(camera, dir, relief.axes.xyz + vec3<f32>(relief.axes.w));
    if shell.x > shell.y || shell.y <= 0.0 { starts[i] = 0.0; starts[4u * count + i] = SKY; return true; }
    var end = shell.y;
    // As the CPU's march: the Seafloor's deep floor where the ray meets it, else the
    // sea's surface.
    var floor_hit = span(camera, dir, relief.axes.xyz + vec3<f32>(relief.q.w));
    if floor_hit.x > floor_hit.y && relief.q.w >= 0.0 { floor_hit = span(camera, dir, relief.axes.xyz); }
    let floor_met = floor_hit.x <= floor_hit.y && floor_hit.x > 0.0;
    if floor_met { end = min(end, floor_hit.x); }
    var first = close;
    if close <= 0.0 {
        first = max(shell.x, 0.0);
        // Where the block's cone ended (`cone`), every ray of the block is over the maxima.
        // With the triangles none was walked: too few rays go all the way.
        if relief.shade.x < 0.5 {
            let across = (width + CONE_SIDE - 1u) / CONE_SIDE;
            first = max(first, starts[PLANES * count + (i / width / CONE_SIDE) * across + i % width / CONE_SIDE]);
        }
    }
    let view = walk(vec3<f32>(0.0), dir, first, end, relief.march.y, true, 0.0, TOP_MIP);
    // Under the ground from the first: the triangles lay beyond it.
    if close > 0.0 && (view.unknown || (view.hit >= 0.0 && view.hit <= close * 1.0000005)) { return false; }
    // The CPU walks the last texel again: its own steps between exact measurements put
    // the ground up to a texel from where the GPU sees it.
    starts[i] = select(max(view.above - BACK_TEXELS * view.texel_t, 0.0), end, view.above >= end);
    // -1: the walk gave up without an answer (`relief::helps`).
    if view.unknown && view.hit < 0.0 { starts[3u * count + i] = -1.0; }
    if !floor_met && !view.unknown && view.hit < 0.0 && view.above >= end { starts[4u * count + i] = SKY; }
    // The CPU takes every ground the walk met as its own: under the maxima the walk
    // meets the heights exactly in each bilinear cell (on synthetic relief one ray in
    // 8,000 then meets the ground past a ridge tip the CPU's march measured at every
    // texel meets, where the f32 level falls on the other side of a level's edge; the
    // frame's march, measured every 48 texels, differs four times as often).
    if view.hit >= 0.0 {
        starts[count + i] = view.hit;
        starts[3u * count + i] = 1.0;
        let slope = hit_slope(dir, view.hit);
        starts[4u * count + i] = slope.x;
        starts[5u * count + i] = slope.y;
    }
    return true;
}

// The share of the sun seen at pixel `i` where `main` met the ground.
fn sun_at(i: u32, width: u32, height: u32) {
    let count = width * height;
    let hit = starts[count + i];
    if hit >= 0.0 { starts[2u * count + i] = sun_seen(ray(i, width, height) * hit, hit); }
}
// The share of the sun seen where `main` met the ground, walked at every other pixel
// of every other row (and at those with no neighbour on one side to share from: a
// last odd column or row); `sun_rows` then the rest of the even columns, from above
// and below, and `sun_shared` the odd columns, from left and right.
@compute @workgroup_size(8, 8)
fn sun(@builtin(global_invocation_id) at: vec3<u32>) {
    let id = at + vec3<u32>(0u, band_start(), 0u);
    let width = relief.raster.x & 0xffffu; let height = relief.raster.y;
    if id.x >= (width + 1u) / 2u || id.y >= (height + 1u) / 2u || relief.sun.w < 0.5 { return; }
    let x = id.x * 2u; let y = id.y * 2u;
    let last_column = x + 2u == width;
    let last_row = y + 2u == height;
    sun_at(y * width + x, width, height);
    if last_column { sun_at(y * width + x + 1u, width, height); }
    if last_row { sun_at((y + 1u) * width + x, width, height); }
    if last_column && last_row { sun_at((y + 1u) * width + x + 1u, width, height); }
}
// Neighbours count as at the same depth within this share of the distance (the CPU's
// `SAME_DEPTH_SHARE`).
const SAME_DEPTH_SHARE: f32 = __SAME_DEPTH_SHARE__;
// Whether pixel `i` between the pixels `a` and `b`, both wholly lit or both wholly in
// shadow at its own depth, takes their share, as the CPU's `SunSeen` (which looks left
// only). A walk toward the sun was half of the relief walk's time on an M1 (2026-11-24).
fn shares(i: u32, a: u32, b: u32, count: u32) -> bool {
    let hit = starts[count + i];
    let before = starts[count + a];
    let after = starts[count + b];
    let seen = starts[2u * count + a];
    let full_shade = 1.0 - relief.shade.y;
    return before >= 0.0 && after >= 0.0 && abs(before - hit) <= hit * SAME_DEPTH_SHARE
        && abs(after - hit) <= hit * SAME_DEPTH_SHARE && seen == starts[2u * count + b]
        && (seen == 1.0 || seen == full_shade);
}
// The pixels still to walk are gathered in each workgroup first and walked by its first
// threads: a group of threads takes as long as its longest walk, so a walk or two among
// shared pixels otherwise cost the group a whole walk.
const SHARED_GROUP: u32 = 256u;
var<workgroup> pending: array<u32, SHARED_GROUP>;
var<workgroup> pending_count: atomic<u32>;
// Takes the share of `a` and `b` at pixel `i` (with a ground), or queues `i` to walk.
fn share_or_queue(i: u32, a: u32, b: u32, count: u32) {
    if starts[count + i] < 0.0 { return; }
    if shares(i, a, b, count) {
        starts[2u * count + i] = starts[2u * count + a];
    } else {
        pending[atomicAdd(&pending_count, 1u)] = i;
    }
}
fn walk_pending(local: u32, width: u32, height: u32) {
    if local < atomicLoad(&pending_count) { sun_at(pending[local], width, height); }
}
// The even columns' odd rows (and a last odd column's), from the rows above and below.
@compute @workgroup_size(16, 16)
fn sun_rows(@builtin(global_invocation_id) at: vec3<u32>, @builtin(local_invocation_index) local: u32) {
    let id = at + vec3<u32>(0u, band_start(), 0u);
    if local == 0u { atomicStore(&pending_count, 0u); }
    workgroupBarrier();
    let width = relief.raster.x & 0xffffu; let height = relief.raster.y;
    let count = width * height;
    let x = id.x;
    let y = id.y * 2u + 1u;
    if relief.sun.w > 0.5 && x < width && y + 1u < height && (x % 2u == 0u || x + 1u == width) {
        let i = y * width + x;
        share_or_queue(i, i - width, i + width, count);
    }
    workgroupBarrier();
    walk_pending(local, width, height);
}
// The odd columns, from the columns on either side.
@compute @workgroup_size(16, 16)
fn sun_shared(@builtin(global_invocation_id) at: vec3<u32>, @builtin(local_invocation_index) local: u32) {
    let id = at + vec3<u32>(0u, band_start(), 0u);
    if local == 0u { atomicStore(&pending_count, 0u); }
    workgroupBarrier();
    let width = relief.raster.x & 0xffffu; let height = relief.raster.y;
    let count = width * height;
    let x = id.x * 2u + 1u;
    if relief.sun.w > 0.5 && id.y < height && x + 1u < width {
        let i = id.y * width + x;
        share_or_queue(i, i - 1u, i + 1u, count);
    }
    workgroupBarrier();
    walk_pending(local, width, height);
}
