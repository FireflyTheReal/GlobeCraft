// Blocks with a depth buffer: positions arrive in clip space, colours as egui's
// premultiplied gamma bytes, which egui reads back unchanged from the picture.
// A roof's corner on an imagery basemap also carries where the frame's picture
// shows the ground under it; the roof then shows that photograph, its colour the
// light on it (`BuildingVertex::roof` `FRAME_PHOTO`, `roof_at`, `tint`).

// A wall's corner carries `WALL_FACE` and its block's seed, and its place on the
// wall in centimetres (along its edge, up from the ground): windows are drawn on it.
//
// `NO_ROOF` and `WALL_FACE` in `live_layers::buildings`.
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

@group(0) @binding(0) var photograph: texture_2d<f32>;
@group(0) @binding(1) var photograph_sampler: sampler;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) colour: vec4<f32>,
    // A roof's place in the frame (0 to 1), or a wall's (`WALL_SPAN_M`).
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
    // A photographed roof: the frame where it shows the ground under it. The tint is
    // premultiplied: its alpha already scales its light.
    let photo = textureSampleLevel(photograph, photograph_sampler, corner.roof_at, 0.0).rgb;
    return vec4<f32>(photo * corner.colour.rgb, corner.colour.a);
}
