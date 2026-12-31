struct View {
    clip: mat4x4f,
    // How bright the pictures are (0 to 1).
    shine: vec4f,
}
@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var smoothly: sampler;
// How the picture lies on its surface.
struct Lies {
    // The bearing its middle looks to (radians), and whether it is round.
    middle: vec4f,
    // The part of the round photo it is: its left and top, its width and height.
    part: vec4f,
}
@group(1) @binding(2) var<uniform> lies: Lies;

struct Seen {
    @builtin(position) at: vec4f,
    @location(0) place: vec2f,
    @location(1) stands: vec3f,
}

@vertex
fn picture_corner(@location(0) at: vec3f, @location(1) place: vec2f) -> Seen {
    return Seen(view.clip * vec4f(at, 1.0), place, at);
}

const TURN: f32 = 6.2831853;

@fragment
fn picture_point(seen: Seen) -> @location(0) vec4f {
    var place = seen.place;
    if lies.middle.y > 0.5 {
        // By its direction from where the photo was taken: between a near and a far corner
        // of a surface the corners' own places do not say where a point is in the photo.
        let way = normalize(seen.stands);
        let across = fract((atan2(way.x, -way.z) - lies.middle.x) / TURN + 0.5);
        let down = 0.5 - asin(clamp(way.y, -1.0, 1.0)) / (0.5 * TURN);
        place = (vec2f(across, down) - lies.part.xy) / lies.part.zw;
        // The photo's sides meet behind it: a hair past one of them is the other.
        if lies.part.z < 1.0 {
            place.x -= round((place.x - 0.5) * lies.part.z) / lies.part.z;
        }
    }
    let colour = textureSampleLevel(picture, smoothly, place, 0.0).rgb;
    return vec4f(colour * view.shine.x, 1.0);
}

struct MarkSeen {
    @builtin(position) at: vec4f,
    // -1 to 1 over the mark, its top away from the wearer.
    @location(0) place: vec2f,
    // It is the one meant, and how much of the long look is over.
    @location(1) @interpolate(flat) meant: vec2f,
}

@vertex
fn mark_corner(
    @location(0) at: vec3f,
    @location(1) place: vec2f,
    @location(2) meant: vec2f,
) -> MarkSeen {
    return MarkSeen(view.clip * vec4f(at, 1.0), place, meant);
}

const BLUE: vec3f = vec3f(0.021, 0.242, 1.0);

@fragment
fn mark_point(seen: MarkSeen) -> @location(0) vec4f {
    let away = length(seen.place);
    let soft = max(fwidth(away), 1e-4);
    // A ring with a dot in it, on a dark ground so that it shows on a bright street.
    let ring = 1.0 - smoothstep(0.11 - soft, 0.11 + soft, abs(away - 0.78));
    let dot = 1.0 - smoothstep(0.2 - soft, 0.2 + soft, away);
    let ground = 1.0 - smoothstep(1.0 - 2.0 * soft, 1.0, away);
    let turn = fract(atan2(seen.place.x, seen.place.y) / 6.2831853 + 1.0);
    let chosen = seen.meant.x > 0.5 && (seen.meant.y <= 0.0 || turn <= seen.meant.y);
    var colour = vec3f(1.0);
    if chosen {
        colour = BLUE;
    }
    let mark = max(ring, dot);
    let opacity = max(mark * 0.95, ground * 0.4);
    return vec4f(colour * mark * 0.95, opacity) * view.shine.x;
}
