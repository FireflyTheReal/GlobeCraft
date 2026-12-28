// The relief as triangles (`gpu::relief_mesh`), after `relief.wgsl` in one source: pieces of
// the held elevation tiles, 32 texels across, with the heights the walk reads there. How far
// off each pixel meets them (`mesh_t`) is where its ray's own short walk begins (`near`): the
// walk finds the ground, the triangles only spare it the way.
struct Piece {
    // Nine points of the surface from the camera (world units): corners, sides' middles, middle.
    points: array<vec4<f32>, 9>,
    // The tile: level, x, y; its layer.
    tile: vec4<u32>,
    // The first texel across and down, the next coarser tile's layer (NONE: not held), how far
    // this tile has grown in (65,535ths).
    first: vec4<u32>,
}
@group(0) @binding(9) var<storage, read> pieces: array<Piece>;
struct Mesh {
    // From an offset to the camera to clip space's x, y and w (rows).
    across: vec4<f32>, down: vec4<f32>, ahead: vec4<f32>, // across.w: texels between two lines; ahead.w: the near plane's distance
}
@group(0) @binding(10) var<uniform> mesh: Mesh;

const PIECE_TEXELS: f32 = __PIECE_TEXELS__;
// The lines across a piece: one at each of its texels' middles and the ones beside them (it
// overlaps its neighbours by a cell), then a skirt on both sides.
const PIECE_LINES: u32 = __PIECE_LINES__u;
const NONE: u32 = 0xffffffffu;
// The skirts hang this many texels down where levels meet inside a tile; at its edges all
// the way.
const SKIRT_TEXELS: f32 = 4.0;

struct Corner {
    @builtin(position) clip: vec4<f32>,
    @location(0) from_camera: vec3<f32>,
    @location(1) texel: vec2<f32>,
    @location(2) @interpolate(flat) piece: u32,
}
// As the walk's (`walk`): the zoom a point `t` away reads the heights at.
fn wanted_zoom(t: f32, latitude_cosine: f32) -> f32 {
    return log2(2.0 * PI * EARTH_RADIUS_M * max(latitude_cosine, MIN_LATITUDE_COSINE) / (DEM_TEXELS * max(t * EARTH_RADIUS_M * relief.march.y, 0.01) * PIXELS_PER_TEXEL));
}
fn latitude_cosine_of(p: vec3<f32>) -> f32 {
    let normal = normalize(p * relief.q.xyz);
    return length(normal.xy);
}
@vertex
fn mesh_corner(@builtin(vertex_index) corner: u32, @builtin(instance_index) index: u32) -> Corner {
    let tile = pieces[index].tile;
    let first = pieces[index].first;
    let line = vec2<u32>(corner % PIECE_LINES, corner / PIECE_LINES);
    let skirt = any(line == vec2<u32>(0u)) || any(line == vec2<u32>(PIECE_LINES - 1u));
    // The texel whose middle this is; the tile's own edges past its first and last.
    let texel = vec2<i32>(first.xy) + (clamp(vec2<i32>(line), vec2<i32>(1), vec2<i32>(i32(PIECE_LINES) - 2)) - vec2<i32>(2)) * i32(mesh.across.w);
    let at = clamp(vec2<f32>(texel) + vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(DEM_TEXELS));
    // The surface there: the patch through the nine points.
    let s = (at - vec2<f32>(first.xy)) / (PIECE_TEXELS * mesh.across.w);
    let w0 = 2.0 * (s - vec2<f32>(0.5)) * (s - vec2<f32>(1.0));
    let w1 = 4.0 * s * (vec2<f32>(1.0) - s);
    let w2 = 2.0 * s * (s - vec2<f32>(0.5));
    let across = array<f32, 3>(w0.x, w1.x, w2.x);
    let down = array<f32, 3>(w0.y, w1.y, w2.y);
    var on_surface = vec3<f32>(0.0);
    for (var i = 0u; i < 9u; i++) { on_surface += pieces[index].points[i].xyz * (across[i % 3u] * down[i / 3u]); }
    let p = relief.camera.xyz + on_surface;
    let up = normalize(p);
    let scale = scales[tile.w];
    var height = scale.x + steps_of(i32(tile.w), texel) * scale.y;
    let latitude_cosine = latitude_cosine_of(p);
    // Blended with the next coarser level as the walk does.
    if relief.march.w > 0.5 && first.z != NONE {
        let zoom = wanted_zoom(length(on_surface + up * (height * relief.march.x)), latitude_cosine);
        let weight = clamp((zoom - f32(tile.x)) / BLEND_LEVELS, 0.0, 1.0) * f32(first.w) / 65535.0;
        if weight < 1.0 {
            let coarse = bilinear(Place(i32(first.z), (vec2<f32>(tile.yz & vec2<u32>(1u)) * DEM_TEXELS + at) / 2.0, 0, 1.0));
            height = coarse + (height - coarse) * weight;
        }
    }
    var world = height * relief.march.x;
    if skirt {
        world -= SKIRT_TEXELS * 2.0 * PI * latitude_cosine / (DEM_TEXELS * exp2(f32(tile.x)));
        // The ground of the next tile may lie at any depth: a wall down to the floor.
        if any(texel < vec2<i32>(0)) || any(texel >= vec2<i32>(i32(DEM_TEXELS))) { world = min(world, relief.q.w); }
    }
    let from_camera = on_surface + up * world;
    let clip = vec3<f32>(dot(mesh.across.xyz, from_camera), dot(mesh.down.xyz, from_camera), dot(mesh.ahead.xyz, from_camera));
    // Depth from 1 at the near plane to 0 at infinity: f32 keeps it fine all the way.
    return Corner(vec4<f32>(clip.xy, mesh.ahead.w, clip.z), from_camera, at, index);
}
// How far off (world units) the pixel's ray meets the piece; -1 where it looks up at it from
// below, which tells nothing.
@fragment
fn mesh_t(in: Corner, @builtin(front_facing) above: bool) -> @location(0) f32 {
    let tile = pieces[in.piece].tile;
    let t = length(in.from_camera);
    let zoom = clamp(wanted_zoom(t, latitude_cosine_of(relief.camera.xyz + in.from_camera)), 0.0, f32(relief.near.z) + 0.5);
    let own = f32(tile.x);
    // Farther than the level is read.
    if zoom < own - LEVEL_EDGE { discard; }
    if zoom >= own + 1.0 + LEVEL_EDGE {
        // Nearer: only where no finer tile is held.
        let texels = clamp(in.texel, vec2<f32>(0.0), vec2<f32>(DEM_TEXELS - 0.01));
        for (var level = tile.x + 1u; level <= u32(zoom); level++) {
            let shift = level - tile.x;
            let finer = (tile.yz << vec2<u32>(shift)) + vec2<u32>(texels * (exp2(f32(shift)) / DEM_TEXELS));
            if entry_of(level, finer.x, finer.y).layer >= 0 { discard; }
        }
    }
    return select(-1.0, t, above);
}
