// Blocks with a depth buffer: positions arrive in clip space, colours as egui's
// premultiplied gamma bytes, which egui reads back unchanged from the picture.
// A roof's corner on an imagery basemap also carries its block of 2×2 imagery tiles
// and where in the block it lies; the roof is drawn as those tiles (each cell's own
// or a coarser stand-in), its colour the light on it (`BuildingVertex::roof`,
// `roof_at`, `tint`).

// A wall's corner carries `WALL_FACE` and its block's seed, and its place on the
// wall in centimetres (along its edge, up from the ground): windows are drawn on it.
//
// `NO_ROOF` in `live_layers::roof_imagery`, `WALL_FACE` in `live_layers::buildings`,
// `NO_TILE` in `app::buildings`.
const NO_ROOF: u32 = 0xffffffffu;
const WALL_FACE: u32 = 0x80000000u;
// Below `WALL_FACE`: the block's storeys (0: no limit) and its seed
// (`WALL_STOREYS_SHIFT`, `WALL_SEEDS`).
const WALL_STOREYS_SHIFT: u32 = 24u;
const WALL_STOREYS: u32 = 0x7fu;
const WALL_SEEDS: u32 = 0x00ffffffu;
// `roof_at` on a wall reads 0 to 1 for 0 to this many metres.
const WALL_SPAN_M: f32 = 655.35;
// Storeys and window bays (metres), and the window within each (shares).
const STOREY_M: f32 = 3.2;
const BAY_M: f32 = 3.0;
const WINDOW_LOW: f32 = 0.32;
const WINDOW_HIGH: f32 = 0.78;
const WINDOW_SIDE: f32 = 0.26;
// Glass by day: the wall's light on a darker, bluer pane.
const GLASS: vec3<f32> = vec3<f32>(0.40, 0.45, 0.53);
// Windows fade out where a bay is this small on screen (bays per pixel).
const WINDOW_FADE: vec2<f32> = vec2<f32>(0.12, 0.3);
// After dark, this share of windows is lit warm; dark is a wall darker than these.
const LIT_WINDOWS: f32 = 0.42;
const LAMPLIGHT: vec3<f32> = vec3<f32>(1.0, 0.80, 0.52);
const DUSK_LIGHT: vec2<f32> = vec2<f32>(0.06, 0.28);
const NO_TILE: u32 = 0xffffffffu;
// A cell without a tile (none loaded, or no room in the atlas): a plain roof grey,
// `ROOF` in `live_layers::buildings`.
const ROOF_GREY: vec3<f32> = vec3<f32>(0.74, 0.72, 0.70);

// A block: its first tile at its zoom, and its cells (x, y), (x + 1, y),
// (x, y + 1), (x + 1, y + 1), each an atlas layer and the levels its tile is coarser.
struct Block {
    x: u32,
    y: u32,
    cells: array<u32, 4>,
}

@group(0) @binding(0) var roof_tiles: texture_2d_array<f32>;
@group(0) @binding(1) var roof_sampler: sampler;
@group(0) @binding(2) var<storage, read> blocks: array<Block>;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) colour: vec4<f32>,
    // 0 to 1 across the block's two tiles.
    @location(1) roof_at: vec2<f32>,
    @location(2) @interpolate(flat) roof: u32,
}

@vertex
fn vertex(
    @location(0) at: vec2<f32>,
    @location(1) nearness: f32,
    @location(2) colour: vec4<f32>,
    @location(3) roof_at: vec2<f32>,
    @location(4) roof: u32,
) -> Corner {
    // `nearness` is the inverse of the corner's depth along the view (times one
    // number for the whole mesh): as `w`, its depth makes the tiles and windows follow
    // the faces in perspective (with `w` one they slid along long faces, straight on
    // screen), and its depth stays `nearness`.
    let w = 1.0 / max(nearness, MIN_NEARNESS);
    return Corner(vec4<f32>(at * w, nearness * w, w), colour, roof_at, roof);
}

// The least nearness taken for a corner's depth (all are above zero).
const MIN_NEARNESS: f32 = 1e-6;

// A small integer hash (PCG): which windows are lit.
fn hash(value: u32) -> u32 {
    let state = value * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

// A wall with its windows: storeys and bays in metres from its foot and its corner
// (stretched on the CPU so each wall holds whole bays and storeys).
fn windowed(corner: Corner, metres: vec2<f32>, detail: f32) -> vec4<f32> {
    let cell = metres / vec2<f32>(BAY_M, STOREY_M);
    let within = fract(cell);
    let index = vec2<u32>(floor(cell));
    // No windows above the eaves' storeys (in a gable).
    let storeys = (corner.roof >> WALL_STOREYS_SHIFT) & WALL_STOREYS;
    let under_eaves = f32(storeys == 0u || index.y < storeys);
    let pane = step(WINDOW_SIDE, within.x) * step(within.x, 1.0 - WINDOW_SIDE)
        * step(WINDOW_LOW, within.y) * step(within.y, WINDOW_HIGH) * detail * under_eaves;
    // The colour is premultiplied: its light is the colour over its alpha.
    let alpha = max(corner.colour.a, 1e-3);
    let light = corner.colour.rgb / alpha;
    let dark = 1.0 - smoothstep(DUSK_LIGHT.x, DUSK_LIGHT.y, dot(light, vec3<f32>(0.3, 0.5, 0.2)));
    let seed = corner.roof & WALL_SEEDS;
    let lit = f32(f32(hash(seed ^ hash(index.x ^ hash(index.y)))) / 4294967295.0 < LIT_WINDOWS);
    let glass = mix(light * GLASS, LAMPLIGHT, dark * lit);
    return vec4<f32>(mix(light, glass, pane) * alpha, corner.colour.a);
}

@fragment
fn fragment(corner: Corner) -> @location(0) vec4<f32> {
    // Derivatives only in uniform control flow: taken before any branch.
    let metres = corner.roof_at * WALL_SPAN_M;
    let bays = fwidth(metres / vec2<f32>(BAY_M, STOREY_M));
    let detail = 1.0 - smoothstep(WINDOW_FADE.x, WINDOW_FADE.y, max(bays.x, bays.y));
    if (corner.roof == NO_ROOF) {
        return corner.colour;
    }
    if (corner.roof >= WALL_FACE) {
        return windowed(corner, metres, detail);
    }
    let block = blocks[corner.roof];
    let place = clamp(corner.roof_at * 2.0, vec2<f32>(0.0), vec2<f32>(1.999999));
    let cell = vec2<u32>(floor(place));
    let entry = block.cells[cell.y * 2u + cell.x];
    // The tint is premultiplied: its alpha already scales its light.
    if (entry == NO_TILE) {
        return vec4<f32>(ROOF_GREY * corner.colour.rgb, corner.colour.a);
    }
    // The cell's part of its tile, which is `coarser` levels up.
    let coarser = entry >> 16u;
    let span = 1u << coarser;
    let tile = vec2<u32>(block.x, block.y) + cell;
    let within = (vec2<f32>(tile & vec2<u32>(span - 1u)) + fract(place)) / f32(span);
    let texel = textureSampleLevel(roof_tiles, roof_sampler, within, i32(entry & 0xffffu), 0.0);
    return vec4<f32>(texel.rgb * corner.colour.rgb, corner.colour.a);
}
