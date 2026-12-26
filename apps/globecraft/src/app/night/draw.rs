//! What the night sky is drawn with: light that is added, pictures that lie turned in the
//! sky, nets over it, stars, outlines and words.
use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Shape, Stroke, TextureId, Vec2, pos2, vec2,
};
use glam::DVec3;
use globecraft_data::deep_sky::ObjectKind;
use globecraft_render::night_sky::Direction;
use globecraft_render::sky_view::{SkyView, vector};

/// The shade behind words.
pub(in crate::app) const SHADE: Color32 = Color32::from_rgba_premultiplied(5, 9, 13, 0x90);

/// White that lets a texture show by `share`.
pub(super) fn tint(share: f32) -> Color32 {
    Color32::from_white_alpha((255.0 * share.clamp(0.0, 1.0)) as u8)
}

/// Light that is added to what is under it.
pub(super) fn light([red, green, blue]: [u8; 3], share: f32) -> Color32 {
    let part = |channel: u8| (f32::from(channel) * share.clamp(0.0, 1.0)) as u8;
    Color32::from_rgba_premultiplied(part(red), part(green), part(blue), 0)
}

pub(super) fn rgb(colour: Color32) -> [u8; 3] {
    [colour.r(), colour.g(), colour.b()]
}

/// A direction on the screen, `turn` radians clockwise from up.
pub(super) fn towards(turn: f32) -> Vec2 {
    vec2(turn.sin(), -turn.cos())
}

/// A square picture round `at`, `half` points from its middle to its side, its top
/// turned.
pub(super) fn picture(
    painter: &Painter,
    id: TextureId,
    at: Pos2,
    half: f32,
    turn: f32,
    tint: Color32,
) {
    let up = towards(turn) * half;
    let right = vec2(-up.y, up.x);
    let mut mesh = Mesh::with_texture(id);
    for (corner, u, v) in [
        (up - right, 0.0, 0.0),
        (up + right, 1.0, 0.0),
        (-up + right, 1.0, 1.0),
        (-up - right, 0.0, 1.0),
    ] {
        mesh.vertices.push(Vertex {
            pos: at + corner,
            uv: pos2(u, v),
            color: tint,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Light round `at` that fades as `stops` say (how far out, how strong); its axes are
/// `wide` across and `long` along `turn`.
pub(in crate::app) fn glow(
    painter: &Painter,
    at: Pos2,
    (wide, long): (f32, f32),
    turn: f32,
    (colour, strength): ([u8; 3], f32),
    stops: &[(f32, f32)],
) {
    const SPOKES: usize = 32;
    let up = towards(turn);
    let right = vec2(-up.y, up.x);
    let mut mesh = Mesh::default();
    for (out, share) in stops {
        for spoke in 0..SPOKES {
            let (sin, cos) = (std::f32::consts::TAU * spoke as f32 / SPOKES as f32).sin_cos();
            let from = right * (sin * wide * out) + up * (cos * long * out);
            mesh.colored_vertex(at + from, light(colour, strength * share));
        }
    }
    for ring in 1..stops.len() {
        for spoke in 0..SPOKES {
            let next = (spoke + 1) % SPOKES;
            let (inner, outer) = ((ring - 1) * SPOKES, ring * SPOKES);
            let [a, b] = [inner + spoke, inner + next].map(|n| n as u32);
            let [c, d] = [outer + spoke, outer + next].map(|n| n as u32);
            mesh.add_triangle(a, b, c);
            mesh.add_triangle(b, c, d);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// A net over directions, `across` by `down` corners. Cells that reach behind are cut off
/// there: left out, they were holes in the ground of a wide view (Julien, 26 Dec 2026).
pub(super) fn net(
    view: &SkyView,
    (across, down): (usize, usize),
    corner: impl Fn(usize, usize) -> (Direction, Pos2, Color32),
    texture: Option<TextureId>,
) -> Shape {
    let textured = texture.is_some();
    let mut mesh = texture.map_or_else(Mesh::default, Mesh::with_texture);
    let mut corners = Vec::with_capacity(across * down);
    for row in 0..down {
        for column in 0..across {
            let (at, uv, color) = corner(column, row);
            let uv = if textured { uv } else { egui::epaint::WHITE_UV };
            let at = vector(at);
            let pos = view.find(at);
            corners.push((at, uv, color, pos.is_some()));
            mesh.vertices.push(Vertex {
                pos: pos.unwrap_or_default(),
                uv,
                color,
            });
        }
    }
    for row in 0..down - 1 {
        for column in 0..across - 1 {
            let a = row * across + column;
            let (b, c, d) = (a + 1, a + across, a + across + 1);
            for three in [[a, b, c], [b, c, d]] {
                match three.iter().filter(|n| corners[**n].3).count() {
                    0 => {}
                    3 => {
                        let [a, b, c] = three.map(|n| n as u32);
                        mesh.add_triangle(a, b, c);
                    }
                    _ => cut(&mut mesh, view, three.map(|n| corners[n])),
                }
            }
        }
    }
    Shape::mesh(mesh)
}

/// The part of a triangle that is not behind.
fn cut(mesh: &mut Mesh, view: &SkyView, corners: [(DVec3, Pos2, Color32, bool); 3]) {
    let first = mesh.vertices.len() as u32;
    let mut add = |pos: Pos2, uv: Pos2, color: Color32| {
        mesh.vertices.push(Vertex { pos, uv, color });
    };
    for n in 0..3 {
        let (at, uv, color, shown) = corners[n];
        if shown {
            add(view.find(at).unwrap_or_default(), uv, color);
        }
        let next = corners[(n + 1) % 3];
        if shown == next.3 {
            continue;
        }
        // Where the side between the two passes out of what is drawn.
        let (behind, seen) = if shown {
            (next, corners[n])
        } else {
            (corners[n], next)
        };
        if let Some((pos, along)) = view.find_towards(behind.0, seen.0) {
            let uv = behind.1 + (seen.1 - behind.1) * along;
            add(pos, uv, behind.2.lerp_to_gamma(seen.2, along));
        }
    }
    let last = mesh.vertices.len() as u32;
    for n in first + 2..last {
        mesh.add_triangle(first, n - 1, n);
    }
}

/// A star as large as it is brighter than the faintest seen.
pub(super) fn star(painter: &Painter, at: Pos2, over: f32, colour: Color32, larger: f32) {
    // Through a glass the bright ones would be blinding.
    let bright = over.clamp(0.0, 9.0);
    let radius =
        (0.7 + 0.36 * bright + 0.012 * bright * bright) * larger.clamp(0.5, 6.0).powf(0.25);
    if bright > 2.5 {
        // The bright ones shine about them.
        let far = radius * (2.0 + 0.35 * bright);
        let strength = 0.16 + 0.05 * bright;
        let stops = [(0.0, 1.0), (0.3, 0.55), (0.6, 0.15), (1.0, 0.0)];
        glow(
            painter,
            at,
            (far, far),
            0.0,
            (rgb(colour), strength),
            &stops,
        );
    }
    let shows = ((over + 0.4) / 1.9).clamp(0.0, 1.0);
    painter.circle_filled(at, radius, colour.gamma_multiply(shows));
}

/// The outline of an object by its kind: rounded for nebulae, dashed for clusters.
pub(super) fn outline(
    kind: ObjectKind,
    at: Pos2,
    half: Vec2,
    turn: f32,
    colour: Color32,
) -> Vec<Shape> {
    const CORNERS: usize = 48;
    // Nebulae have corners.
    let squarer = match kind {
        ObjectKind::Nebula | ObjectKind::Remnant | ObjectKind::Dark => 0.5,
        _ => 1.0,
    };
    let up = towards(turn);
    let right = vec2(-up.y, up.x);
    let mut points: Vec<Pos2> = (0..CORNERS)
        .map(|n| {
            let (sin, cos) = (std::f32::consts::TAU * n as f32 / CORNERS as f32).sin_cos();
            let bent = |part: f32| part.signum() * part.abs().powf(squarer);
            at + right * (bent(sin) * half.x) + up * (bent(cos) * half.y)
        })
        .collect();
    let stroke = Stroke::new(1.3, colour);
    if matches!(kind, ObjectKind::Cluster | ObjectKind::Globular) {
        points.push(points[0]);
        return Shape::dashed_line(&points, stroke, 3.0, 3.5);
    }
    vec![Shape::closed_line(points, stroke)]
}

/// A line of the view's own words, with a shade so that a bright sky does not hide it.
pub(in crate::app) fn words(painter: &Painter, at: Pos2, text: &str, size: f32, colour: Color32) {
    let font = FontId::proportional(size);
    let place = at + vec2(0.0, 1.0);
    painter.text(place, Align2::LEFT_TOP, text, font.clone(), SHADE);
    painter.text(at, Align2::LEFT_TOP, text, font, colour);
}
