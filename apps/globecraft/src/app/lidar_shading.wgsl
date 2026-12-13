// Eye-dome lighting for the LiDAR view (right of its split): each pixel of a point
// is darkened by how far its neighbours stand in front of it, on a log scale of
// depth, so edges, steps and the shape of the ground stand out without any light
// or normals (Boucheny, 2009; as CloudCompare and Potree shade point clouds).
// Drawn over the blocks' resolved picture with multiplying blend: the picture
// times the shade this returns.

// The blocks' depth: nearness (greater nearer, zero where nothing was drawn).
@group(0) @binding(0) var depth: texture_depth_multisampled_2d;
// x: the split (pixels from the picture's left; shaded right of it), y: strength,
// z: the neighbours' distance (pixels), w: 1 to shade left of the split instead.
@group(0) @binding(1) var<uniform> shading: vec4<f32>;

// The neighbours looked at: eight round the pixel.
const NEIGHBOURS: array<vec2<f32>, 8> = array<vec2<f32>, 8>(
    vec2<f32>(1.0, 0.0), vec2<f32>(0.7071, 0.7071), vec2<f32>(0.0, 1.0),
    vec2<f32>(-0.7071, 0.7071), vec2<f32>(-1.0, 0.0), vec2<f32>(-0.7071, -0.7071),
    vec2<f32>(0.0, -1.0), vec2<f32>(0.7071, -0.7071),
);

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    // One triangle over the whole picture.
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fragment(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let unchanged = vec4<f32>(1.0);
    let left_of_split = shading.x >= at.x;
    let right_of_split = at.x >= shading.x;
    let outside = select(left_of_split, right_of_split, shading.w > 0.5);
    if (outside) {
        return unchanged;
    }
    let size = vec2<i32>(textureDimensions(depth)) - vec2<i32>(1);
    let pixel = vec2<i32>(at.xy);
    let here = textureLoad(depth, pixel, 0);
    if (here <= 0.0) {
        return unchanged;
    }
    // log2 of a neighbour's nearness over this pixel's: how many times nearer it is.
    var response = 0.0;
    for (var i = 0; i < 8; i++) {
        let other = clamp(pixel + vec2<i32>(round(NEIGHBOURS[i] * shading.z)), vec2<i32>(0), size);
        let there = textureLoad(depth, other, 0);
        if (there > 0.0) {
            response += max(0.0, log2(there) - log2(here));
        }
    }
    let shade = exp(-response / 8.0 * shading.y);
    return vec4<f32>(shade, shade, shade, 1.0);
}
