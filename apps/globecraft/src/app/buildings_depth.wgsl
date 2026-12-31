// Blocks with a depth buffer: positions arrive in clip space, colours as egui's
// premultiplied gamma bytes, which egui reads back unchanged from the picture.
// A roof's corner on an imagery basemap also carries where the frame's picture
// shows the ground under it, as shares of the frame times the ground's depth, and
// that depth (`BuildingVertex::roof` `FRAME_PHOTO`, `roof_at`): divided per pixel it
// is exact across the roof. The roof shows that photograph times its light (`tint`),
// and its plain colour where its ground lies outside the frame or behind the camera.

// A wall's corner carries `WALL_FACE` and its block's seed, and its place on the
// wall in metres (along its edge, up from the ground): windows are drawn on it.
//
// A LiDAR point's corner carries `LIDAR_POINT`, its height (metres above the sea) and
// its ASPRS class: right of the LiDAR view's split only points are drawn, in the
// colours of `lidar_colour`, as the LiDAR view's ground (`RenderCfg::lidar`).
//
// `NO_ROOF`, `WALL_FACE` and `LIDAR_POINT` in `live_layers::buildings`.
const NO_ROOF: u32 = 0xffffffffu;
const LIDAR_POINT: u32 = 1u;
// ASPRS class 2: ground.
const GROUND_CLASS: u32 = 2u;
// The LiDAR view's height colours, low to high (sRGB, as egui reads the picture):
// deep blue, cyan, green, yellow, orange, red (`LIDAR_HEIGHT_STOPS`).
const HEIGHT_STOPS: array<vec3<f32>, 6> = array<vec3<f32>, 6>(
    vec3<f32>(0.12, 0.16, 0.62), vec3<f32>(0.05, 0.62, 0.86), vec3<f32>(0.22, 0.78, 0.30),
    vec3<f32>(0.96, 0.90, 0.22), vec3<f32>(0.98, 0.55, 0.12), vec3<f32>(0.86, 0.12, 0.12),
);
// The hillshade (`tint`: red the surface's, green the bare earth's) lights the height
// colours from this much in full shadow to this much facing the sun (flat ground,
// half lit, about 0.8).
const RELIEF_SHADOW: f32 = 0.35;
const RELIEF_LIGHT: f32 = 1.3;
// Relief: the ground's grey (`LIDAR_GREY`) lit by the hillshade as the colours are.
const LIDAR_GREY: f32 = 0.72;
const WALL_FACE: u32 = 0x80000000u;
// Below `WALL_FACE`: the block's storeys (0: no limit) and its seed
// (`WALL_STOREYS_SHIFT`, `WALL_SEEDS`).
const WALL_STOREYS_SHIFT: u32 = 24u;
const WALL_STOREYS: u32 = 0x7fu;
const WALL_SEEDS: u32 = 0x00ffffffu;
// A roof's photograph gives way to its plain colour over this much of the frame
// past the frame's edge (shares of the frame).
const PHOTO_EDGE: f32 = 0.01;
// The least depth divided by (Earth radii; ground a metre away is 1.6e-7).
const MIN_GROUND_DEPTH: f32 = 1e-12;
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
// After dark, this share of windows is lit warm; dark is a wall lit as the open
// ground is (`tint`) darker than these.
const LIT_WINDOWS: f32 = 0.42;
const LAMPLIGHT: vec3<f32> = vec3<f32>(1.0, 0.80, 0.52);
const DUSK_LIGHT: vec2<f32> = vec2<f32>(0.06, 0.28);

@group(0) @binding(0) var photograph: texture_2d<f32>;
@group(0) @binding(1) var photograph_sampler: sampler;
// `frame.x`: the share of the frame's rows the screen covers: a frame reaching below
// the screen (`Basis::extended_below`) shows the ground under near roofs in the rest;
// zero while the frame's picture is not on the GPU: roofs in their colours.
// `frame.y`: the LiDAR view's split (pixels from the picture's left; past its right
// edge while off). z: its colours (0 height, 1 relief, grey). w: 1 for ground points
// only. `span.xy`: the heights its colours span (metres); z: 1 when the LiDAR view is
// left of the split, not right of it.
struct Settings {
    frame: vec4<f32>,
    span: vec4<f32>,
}
@group(0) @binding(2) var<uniform> settings: Settings;

// The 3D models' own photographs (`FACADE_PHOTO` and the picture's place in the list):
// `roof_at.xy` is the corner's place on its picture. Each picture's corner and size as
// shares of its layer, then its layer, its size in pixels (none: not there) and whether
// it begins again past its sides.
const FACADE_PHOTO: u32 = 0x40000000u;
const FACADE_INDEX: u32 = 0x0fffffffu;
struct Facade {
    place: vec4<f32>,
    layer: vec4<f32>,
}
@group(1) @binding(0) var facades: texture_2d_array<f32>;
@group(1) @binding(1) var facades_sampler: sampler;
@group(1) @binding(2) var<uniform> facade_list: array<Facade, 160>;

// A face as its model's photograph shows it, in its light.
fn photographed(corner: Corner, across: vec2<f32>, down: vec2<f32>) -> vec4<f32> {
    let facade = facade_list[min(corner.roof & FACADE_INDEX, 159u)];
    if (facade.layer.y < 1.0) {
        return corner.colour;
    }
    // Half a pixel in from its sides, or its neighbour would shine through.
    let edge = 0.5 / facade.layer.yz;
    let own = select(corner.roof_at.xy, fract(corner.roof_at.xy), facade.layer.w > 0.0);
    let at = clamp(own, edge, 1.0 - edge);
    let photo = textureSampleGrad(
        facades, facades_sampler, facade.place.xy + at * facade.place.zw,
        i32(facade.layer.x), across * facade.place.zw, down * facade.place.zw,
    ).rgb;
    return vec4<f32>(photo * corner.tint.rgb, corner.colour.a);
}

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) colour: vec4<f32>,
    @location(1) tint: vec4<f32>,
    // A roof's place in the frame (shares times depth, depth), or a wall's (metres).
    @location(2) roof_at: vec3<f32>,
    @location(3) @interpolate(flat) roof: u32,
}

@vertex
fn vertex(
    @location(0) at: vec2<f32>,
    @location(1) nearness: f32,
    @location(2) colour: vec4<f32>,
    @location(3) tint: vec4<f32>,
    @location(4) roof_at: vec3<f32>,
    @location(5) roof: u32,
) -> Corner {
    // `nearness` is the inverse of the corner's depth along the view (times one
    // number for the whole mesh): as `w`, its depth makes the tiles and windows follow
    // the faces in perspective (with `w` one they slid along long faces, straight on
    // screen), and its depth stays `nearness`.
    let w = 1.0 / max(nearness, MIN_NEARNESS);
    return Corner(vec4<f32>(at * w, nearness * w, w), colour, tint, roof_at, roof);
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
    // Night is the wall as the open ground is lit (`tint`), so a wall in a shadow
    // keeps its lamps off by day.
    let day = corner.tint.rgb / max(corner.tint.a, 1e-3);
    let dark = 1.0 - smoothstep(DUSK_LIGHT.x, DUSK_LIGHT.y, dot(day, vec3<f32>(0.3, 0.5, 0.2)));
    let seed = corner.roof & WALL_SEEDS;
    let lit = f32(f32(hash(seed ^ hash(index.x ^ hash(index.y)))) / 4294967295.0 < LIT_WINDOWS);
    let glass = mix(light * GLASS, LAMPLIGHT, dark * lit);
    return vec4<f32>(mix(light, glass, pane) * alpha, corner.colour.a);
}

// A LiDAR point's colour in the LiDAR view, from its height and its shade (0 to 1):
// the height's colour, or grey, lit by the relief.
fn lidar_colour(height_m: f32, shade: f32) -> vec3<f32> {
    var colour = vec3<f32>(LIDAR_GREY);
    if (settings.frame.z < 0.5) {
        let span = max(settings.span.y - settings.span.x, 1e-30);
        let at = clamp((height_m - settings.span.x) / span, 0.0, 1.0) * 5.0;
        let low = min(u32(at), 4u);
        colour = mix(HEIGHT_STOPS[low], HEIGHT_STOPS[low + 1u], at - f32(low));
    }
    return min(colour * mix(RELIEF_SHADOW, RELIEF_LIGHT, shade), vec3<f32>(1.0));
}

@fragment
fn fragment(corner: Corner) -> @location(0) vec4<f32> {
    // Derivatives only in uniform control flow: taken before any branch.
    let metres = corner.roof_at.xy;
    let across = dpdx(metres);
    let down = dpdy(metres);
    let bays = fwidth(metres / vec2<f32>(BAY_M, STOREY_M));
    let detail = 1.0 - smoothstep(WINDOW_FADE.x, WINDOW_FADE.y, max(bays.x, bays.y));
    // The LiDAR view: points alone (the ground's only, when asked), opaque.
    let right_of_split = corner.position.x > settings.frame.y;
    let left_of_split = settings.frame.y > corner.position.x;
    let lidar_side = select(right_of_split, left_of_split, settings.span.z > 0.5);
    if (lidar_side) {
        let asprs = u32(corner.roof_at.y + 0.5);
        if (corner.roof != LIDAR_POINT || (settings.frame.w > 0.5 && asprs != GROUND_CLASS)) {
            discard;
        }
        // Ground alone: shaded by the bare earth's relief.
        let shade = select(corner.tint.r, corner.tint.g, settings.frame.w > 0.5);
        return vec4<f32>(lidar_colour(corner.roof_at.x, shade), 1.0);
    }
    if (corner.roof == NO_ROOF || corner.roof == LIDAR_POINT) {
        return corner.colour;
    }
    if (corner.roof >= WALL_FACE) {
        return windowed(corner, metres, detail);
    }
    if (corner.roof >= FACADE_PHOTO) {
        return photographed(corner, across, down);
    }
    // A photographed roof: the frame where it shows the ground under it, its plain
    // colour where the frame does not. Colour and tint are premultiplied.
    let depth = corner.roof_at.z;
    let at = corner.roof_at.xy / max(depth, MIN_GROUND_DEPTH) * vec2<f32>(1.0, settings.frame.x);
    let past = max(max(-at.x, at.x - 1.0), max(-at.y, at.y - 1.0));
    let shown = select(0.0, 1.0 - smoothstep(0.0, PHOTO_EDGE, past), depth > 0.0 && settings.frame.x > 0.0);
    let frame = clamp(at, vec2<f32>(0.0), vec2<f32>(1.0));
    let photo = textureSampleLevel(photograph, photograph_sampler, frame, 0.0).rgb;
    return vec4<f32>(mix(corner.colour.rgb, photo * corner.tint.rgb, shown), corner.colour.a);
}
