//! The blocks painted into a frame's pixels on the CPU, with a depth buffer: what the
//! desktop's depth pass (`buildings_depth.wgsl`) draws, for a frontend that shows the
//! frame as pixels (the phone). Roofs show the frame's own photograph of the ground
//! under them, walls their windows; the LiDAR view is not painted here.
use super::{
    BuildingMesh, BuildingVertex, FACADE_PHOTO, FRAME_PHOTO, LIDAR_POINT, NO_ROOF, WALL_FACE,
};
use super::{WALL_SEEDS, WALL_STOREYS_SHIFT};
use emath::Rect;
use rayon::prelude::*;

/// Rows painted together by one job (each with its own slice of the depth buffer).
const BAND_ROWS: usize = 16;
/// The least depth divided by and the least nearness taken (`MIN_GROUND_DEPTH`,
/// `MIN_NEARNESS` in the shader).
const MIN_GROUND_DEPTH: f32 = 1e-12;
const MIN_NEARNESS: f32 = 1e-6;
/// A roof's photograph gives way to its plain colour over this much of the frame past
/// its edge (shares of the frame).
const PHOTO_EDGE: f32 = 0.01;
/// Storeys and window bays (metres), and the window within each (shares).
const STOREY_M: f32 = 3.2;
const BAY_M: f32 = 3.0;
const WINDOW_LOW: f32 = 0.32;
const WINDOW_HIGH: f32 = 0.78;
const WINDOW_SIDE: f32 = 0.26;
/// Glass by day: the wall's light on a darker, bluer pane.
const GLASS: [f32; 3] = [0.40, 0.45, 0.53];
/// Windows fade out where a bay is this small on screen (bays per pixel).
const WINDOW_FADE: (f32, f32) = (0.12, 0.3);
/// After dark this share of windows is lit warm; dark is a wall lit as the open
/// ground is (`tint`) darker than these.
const LIT_WINDOWS: f32 = 0.42;
const LAMPLIGHT: [f32; 3] = [1.0, 0.80, 0.52];
const DUSK_LIGHT: (f32, f32) = (0.06, 0.28);
/// A wall's storey count's bits above `WALL_STOREYS_SHIFT`.
const WALL_STOREYS: u32 = 0x7F;

/// A frame's pixels: RGBA, row by row, `width` × `height`.
pub struct FramePixels<'a> {
    pub pixels: &'a mut [u8],
    pub width: usize,
    pub height: usize,
}

/// Paints `mesh` (projected for a view `rect` wide, in the mesh's own units) into
/// `frame`. `screen_rows` is the share of the frame's rows the view covers, its upper
/// ones (one unless the frame reaches below the screen, `Basis::extended_below`): the
/// mesh is painted there, and roofs may show the ground in the rows below.
pub fn paint_buildings(mesh: &BuildingMesh, rect: Rect, frame: FramePixels<'_>, screen_rows: f32) {
    let FramePixels {
        pixels,
        width,
        height,
    } = frame;
    if mesh.indices.is_empty() || width == 0 || height == 0 || pixels.len() < width * height * 4 {
        return;
    }
    let view_rows = if screen_rows > 0.0 {
        height as f32 * screen_rows.min(1.0)
    } else {
        height as f32
    };
    let scale = (
        width as f32 / rect.width().max(f32::MIN_POSITIVE),
        view_rows / rect.height().max(f32::MIN_POSITIVE),
    );
    let corners: Vec<Corner> = mesh
        .vertices
        .par_iter()
        .map(|vertex| Corner::of(vertex, rect, scale))
        .collect();
    // The ground the roofs show: the frame as it was before any block covered it.
    let photo = mesh
        .vertices
        .iter()
        .any(|v| v.roof == FRAME_PHOTO)
        .then(|| pixels.to_vec());
    let photo = photo.as_deref().map(|bytes| Photo {
        bytes,
        width,
        height,
        rows: screen_rows,
    });
    // Each band's triangles, in the mesh's order (farthest first).
    let bands = height.div_ceil(BAND_ROWS);
    let mut binned: Vec<Vec<u32>> = vec![Vec::new(); bands];
    for (index, triangle) in mesh.indices.chunks_exact(3).enumerate() {
        let ys = [0, 1, 2].map(|k| corners[triangle[k] as usize].y);
        let (top, bottom) = (ys[0].min(ys[1]).min(ys[2]), ys[0].max(ys[1]).max(ys[2]));
        if bottom < 0.0 || top >= height as f32 || !(top.is_finite() && bottom.is_finite()) {
            continue;
        }
        let first = (top.max(0.0) as usize) / BAND_ROWS;
        let last = ((bottom as usize).min(height - 1)) / BAND_ROWS;
        for band in &mut binned[first..=last] {
            band.push(index as u32);
        }
    }
    pixels[..width * height * 4]
        .par_chunks_mut(width * 4 * BAND_ROWS)
        .zip(binned.par_iter())
        .enumerate()
        .for_each(|(band, (rows, triangles))| {
            let first_row = band * BAND_ROWS;
            let band_rows = rows.len() / (width * 4);
            let mut depth = vec![0.0f32; band_rows * width];
            for &index in triangles {
                let at = index as usize * 3;
                let triangle = [0, 1, 2].map(|k| mesh.indices[at + k] as usize);
                paint_triangle(
                    triangle.map(|i| &corners[i]),
                    &mesh.vertices[triangle[0]],
                    Band {
                        rows: &mut *rows,
                        depth: &mut depth,
                        first_row,
                        band_rows,
                        width,
                    },
                    photo.as_ref(),
                );
            }
        });
}

/// A corner in the frame's pixels, its attributes as the shader takes them (colours
/// premultiplied, 0–1).
struct Corner {
    x: f32,
    y: f32,
    nearness: f32,
    colour: [f32; 4],
    tint: [f32; 4],
    roof_at: [f32; 3],
}

impl Corner {
    fn of(vertex: &BuildingVertex, rect: Rect, (sx, sy): (f32, f32)) -> Self {
        let premultiplied = |[r, g, b, a]: [u8; 4]| {
            let a = f32::from(a) / 255.0;
            [
                f32::from(r) / 255.0 * a,
                f32::from(g) / 255.0 * a,
                f32::from(b) / 255.0 * a,
                a,
            ]
        };
        Self {
            x: (vertex.at.x - rect.min.x) * sx,
            y: (vertex.at.y - rect.min.y) * sy,
            nearness: vertex.nearness.max(MIN_NEARNESS),
            colour: premultiplied(vertex.colour),
            tint: premultiplied(vertex.tint),
            roof_at: vertex.roof_at,
        }
    }
}

/// The frame's photograph of the ground, for roofs.
struct Photo<'a> {
    bytes: &'a [u8],
    width: usize,
    height: usize,
    rows: f32,
}

impl Photo<'_> {
    /// Bilinear, at shares of the frame (clamped to it).
    fn sample(&self, (u, v): (f32, f32)) -> [f32; 3] {
        let fx = (u.clamp(0.0, 1.0) * self.width as f32 - 0.5).max(0.0);
        let fy = (v.clamp(0.0, 1.0) * self.height as f32 - 0.5).max(0.0);
        let (x0, y0) = (fx as usize, fy as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let at = |x: usize, y: usize, c: usize| {
            f32::from(self.bytes[(y * self.width + x) * 4 + c]) / 255.0
        };
        std::array::from_fn(|c| {
            let top = at(x0, y0, c) + (at(x1, y0, c) - at(x0, y0, c)) * tx;
            let bottom = at(x0, y1, c) + (at(x1, y1, c) - at(x0, y1, c)) * tx;
            top + (bottom - top) * ty
        })
    }
}

/// The rows of the frame one job paints, and their depths.
struct Band<'a> {
    rows: &'a mut [u8],
    depth: &'a mut [f32],
    first_row: usize,
    band_rows: usize,
    width: usize,
}

fn edge(a: (f32, f32), b: (f32, f32), p: (f32, f32)) -> f32 {
    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
}

fn paint_triangle(
    [a, b, c]: [&Corner; 3],
    first: &BuildingVertex,
    band: Band<'_>,
    photo: Option<&Photo<'_>>,
) {
    let (pa, pb, pc) = ((a.x, a.y), (b.x, b.y), (c.x, c.y));
    let area = edge(pa, pb, pc);
    if area.abs() < 1e-9 {
        return;
    }
    let top = band.first_row as f32;
    let bottom = (band.first_row + band.band_rows) as f32;
    let min_y = a.y.min(b.y).min(c.y).max(top);
    let max_y = a.y.max(b.y).max(c.y).min(bottom);
    let min_x = a.x.min(b.x).min(c.x).max(0.0);
    let max_x = a.x.max(b.x).max(c.x).min(band.width as f32);
    if min_y >= max_y || min_x >= max_x {
        return;
    }
    // Screen weights at a point, and the perspective-correct ones (`nearness` is the
    // inverse depth, as the shader's 1/w).
    let weights = |p: (f32, f32)| {
        let l = [
            edge(pb, pc, p) / area,
            edge(pc, pa, p) / area,
            edge(pa, pb, p) / area,
        ];
        let n = [l[0] * a.nearness, l[1] * b.nearness, l[2] * c.nearness];
        let sum = (n[0] + n[1] + n[2]).max(f32::MIN_POSITIVE);
        (l, [n[0] / sum, n[1] / sum, n[2] / sum])
    };
    let mix3 = |w: [f32; 3], f: &dyn Fn(&Corner) -> f32| w[0] * f(a) + w[1] * f(b) + w[2] * f(c);
    let kind = first.roof;
    for y in (min_y.floor() as usize)..(max_y.ceil() as usize).min(band.first_row + band.band_rows)
    {
        if y < band.first_row {
            continue;
        }
        let row = y - band.first_row;
        for x in (min_x.floor() as usize)..(max_x.ceil() as usize).min(band.width) {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let (l, w) = weights(p);
            // Inside, with ties to the triangle whose edge it is on one side only.
            if l.iter().any(|&v| v < 0.0) {
                continue;
            }
            let nearness = l[0] * a.nearness + l[1] * b.nearness + l[2] * c.nearness;
            let slot = row * band.width + x;
            if nearness <= band.depth[slot] {
                continue;
            }
            let colour: [f32; 4] = std::array::from_fn(|k| mix3(w, &|v| v.colour[k]));
            // The models' own photographs are not painted here: their plain colours.
            let plain =
                kind == NO_ROOF || kind == LIDAR_POINT || (FACADE_PHOTO..WALL_FACE).contains(&kind);
            let shown = if plain {
                colour
            } else if kind >= WALL_FACE {
                let metres = |w: [f32; 3]| (mix3(w, &|v| v.roof_at[0]), mix3(w, &|v| v.roof_at[1]));
                let here = metres(w);
                let right = metres(weights((p.0 + 1.0, p.1)).1);
                let down = metres(weights((p.0, p.1 + 1.0)).1);
                let bays = (
                    ((right.0 - here.0).abs() + (down.0 - here.0).abs()) / BAY_M,
                    ((right.1 - here.1).abs() + (down.1 - here.1).abs()) / STOREY_M,
                );
                let detail = 1.0 - smoothstep(WINDOW_FADE.0, WINDOW_FADE.1, bays.0.max(bays.1));
                let tint: [f32; 4] = std::array::from_fn(|k| mix3(w, &|v| v.tint[k]));
                windowed(kind, colour, tint, here, detail)
            } else {
                match photo {
                    Some(photo) => {
                        let at: [f32; 3] = std::array::from_fn(|k| mix3(w, &|v| v.roof_at[k]));
                        let tint: [f32; 4] = std::array::from_fn(|k| mix3(w, &|v| v.tint[k]));
                        photographed(colour, tint, at, photo)
                    }
                    None => colour,
                }
            };
            band.depth[slot] = nearness;
            let pixel = &mut band.rows[slot * 4..slot * 4 + 4];
            let alpha = shown[3].clamp(0.0, 1.0);
            for k in 0..3 {
                let under = f32::from(pixel[k]) / 255.0;
                let over = shown[k] + under * (1.0 - alpha);
                pixel[k] = (over.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
}

fn smoothstep(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The shader's PCG hash: which windows are lit.
fn hash(value: u32) -> u32 {
    let state = value.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

/// A wall with its windows (`windowed` in the shader).
fn windowed(
    kind: u32,
    colour: [f32; 4],
    tint: [f32; 4],
    metres: (f32, f32),
    detail: f32,
) -> [f32; 4] {
    let cell = (metres.0 / BAY_M, metres.1 / STOREY_M);
    let within = (cell.0 - cell.0.floor(), cell.1 - cell.1.floor());
    let index = (
        cell.0.floor().max(0.0) as u32,
        cell.1.floor().max(0.0) as u32,
    );
    let storeys = (kind >> WALL_STOREYS_SHIFT) & WALL_STOREYS;
    let under_eaves = storeys == 0 || index.1 < storeys;
    let pane = within.0 >= WINDOW_SIDE
        && within.0 <= 1.0 - WINDOW_SIDE
        && within.1 >= WINDOW_LOW
        && within.1 <= WINDOW_HIGH
        && under_eaves;
    let pane = if pane { detail } else { 0.0 };
    let alpha = colour[3].max(1e-3);
    let light: [f32; 3] = std::array::from_fn(|k| colour[k] / alpha);
    let day_alpha = tint[3].max(1e-3);
    let day = tint[0] / day_alpha * 0.3 + tint[1] / day_alpha * 0.5 + tint[2] / day_alpha * 0.2;
    let dark = 1.0 - smoothstep(DUSK_LIGHT.0, DUSK_LIGHT.1, day);
    let seed = kind & WALL_SEEDS;
    let lit = if (hash(seed ^ hash(index.0 ^ hash(index.1))) as f32 / 4_294_967_295.0) < LIT_WINDOWS
    {
        1.0
    } else {
        0.0
    };
    let mut out = [0.0; 4];
    for k in 0..3 {
        let glass = light[k] * GLASS[k] + (LAMPLIGHT[k] - light[k] * GLASS[k]) * dark * lit;
        out[k] = (light[k] + (glass - light[k]) * pane) * alpha;
    }
    out[3] = colour[3];
    out
}

/// A photographed roof: the frame where it shows the ground under the roof, its plain
/// colour where it does not.
fn photographed(colour: [f32; 4], tint: [f32; 4], at: [f32; 3], photo: &Photo<'_>) -> [f32; 4] {
    let depth = at[2];
    let share = (
        at[0] / depth.max(MIN_GROUND_DEPTH),
        at[1] / depth.max(MIN_GROUND_DEPTH) * photo.rows,
    );
    let past = (-share.0)
        .max(share.0 - 1.0)
        .max((-share.1).max(share.1 - 1.0));
    let shown = if depth > 0.0 && photo.rows > 0.0 {
        1.0 - smoothstep(0.0, PHOTO_EDGE, past)
    } else {
        0.0
    };
    if shown <= 0.0 {
        return colour;
    }
    let ground = photo.sample(share);
    let mut out = colour;
    for k in 0..3 {
        out[k] = colour[k] + (ground[k] * tint[k] - colour[k]) * shown;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use emath::{Pos2, pos2};

    fn vertex(at: Pos2, nearness: f32, colour: [u8; 4]) -> BuildingVertex {
        BuildingVertex {
            at,
            nearness,
            colour,
            roof: NO_ROOF,
            roof_at: [0.0; 3],
            tint: [255; 4],
        }
    }

    fn square(
        mesh: &mut BuildingMesh,
        (x0, y0, x1, y1): (f32, f32, f32, f32),
        nearness: f32,
        colour: [u8; 4],
        roof: u32,
        roof_at: [[f32; 3]; 4],
    ) {
        let first = mesh.vertices.len() as u32;
        for (k, at) in [pos2(x0, y0), pos2(x1, y0), pos2(x1, y1), pos2(x0, y1)]
            .into_iter()
            .enumerate()
        {
            mesh.vertices.push(BuildingVertex {
                roof,
                roof_at: roof_at[k],
                ..vertex(at, nearness, colour)
            });
        }
        mesh.indices
            .extend([first, first + 1, first + 2, first, first + 2, first + 3]);
    }

    fn frame(width: usize, height: usize, rgb: [u8; 3]) -> Vec<u8> {
        (0..width * height)
            .flat_map(|_| [rgb[0], rgb[1], rgb[2], 255])
            .collect()
    }

    fn at(pixels: &[u8], width: usize, x: usize, y: usize) -> [u8; 3] {
        let i = (y * width + x) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    }

    #[test]
    fn the_nearer_face_hides_the_farther_whatever_their_order() {
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(40.0, 40.0));
        let mut mesh = BuildingMesh::default();
        // Near and red first, then far and blue over the same place: red stays.
        square(
            &mut mesh,
            (5.0, 5.0, 30.0, 30.0),
            0.9,
            [255, 0, 0, 255],
            NO_ROOF,
            [[0.0; 3]; 4],
        );
        square(
            &mut mesh,
            (10.0, 10.0, 35.0, 35.0),
            0.2,
            [0, 0, 255, 255],
            NO_ROOF,
            [[0.0; 3]; 4],
        );
        let mut pixels = frame(40, 40, [0, 255, 0]);
        paint_buildings(
            &mesh,
            rect,
            FramePixels {
                pixels: &mut pixels,
                width: 40,
                height: 40,
            },
            1.0,
        );
        assert_eq!(at(&pixels, 40, 20, 20), [255, 0, 0]);
        assert_eq!(at(&pixels, 40, 33, 33), [0, 0, 255]);
        assert_eq!(at(&pixels, 40, 2, 2), [0, 255, 0], "the ground stays");
    }

    #[test]
    fn a_frame_twice_the_mesh_units_is_painted_at_its_own_scale() {
        // A mesh in points (20 × 20) over a frame of 40 × 40 pixels.
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(20.0, 20.0));
        let mut mesh = BuildingMesh::default();
        square(
            &mut mesh,
            (0.0, 0.0, 10.0, 10.0),
            0.5,
            [255, 255, 255, 255],
            NO_ROOF,
            [[0.0; 3]; 4],
        );
        let mut pixels = frame(40, 40, [0, 0, 0]);
        paint_buildings(
            &mesh,
            rect,
            FramePixels {
                pixels: &mut pixels,
                width: 40,
                height: 40,
            },
            1.0,
        );
        assert_eq!(at(&pixels, 40, 18, 18), [255, 255, 255]);
        assert_eq!(at(&pixels, 40, 22, 22), [0, 0, 0]);
    }

    #[test]
    fn a_frame_reaching_below_the_screen_is_painted_in_its_upper_rows() {
        // The view covers the upper half of a 20 × 40 frame.
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(20.0, 20.0));
        let mut mesh = BuildingMesh::default();
        square(
            &mut mesh,
            (0.0, 10.0, 20.0, 20.0),
            0.5,
            [255, 255, 255, 255],
            NO_ROOF,
            [[0.0; 3]; 4],
        );
        let mut pixels = frame(20, 40, [0, 0, 0]);
        paint_buildings(
            &mesh,
            rect,
            FramePixels {
                pixels: &mut pixels,
                width: 20,
                height: 40,
            },
            0.5,
        );
        assert_eq!(at(&pixels, 20, 10, 15), [255, 255, 255]);
        assert_eq!(at(&pixels, 20, 10, 25), [0, 0, 0]);
    }

    #[test]
    fn a_photographed_roof_shows_the_ground_under_it_and_its_colour_past_the_frame() {
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(40.0, 40.0));
        let mut pixels = frame(40, 40, [10, 10, 10]);
        // The ground in the frame's right half is bright.
        for y in 0..40 {
            for x in 20..40 {
                pixels[(y * 40 + x) * 4..(y * 40 + x) * 4 + 3].copy_from_slice(&[200, 150, 100]);
            }
        }
        let mut mesh = BuildingMesh::default();
        // A roof drawn on the left showing the ground at the frame's right (shares
        // 0.6–0.9, depth 2), and one whose ground is past the frame.
        let shares = |u0: f32, u1: f32| {
            [
                [u0 * 2.0, 0.1 * 2.0, 2.0],
                [u1 * 2.0, 0.1 * 2.0, 2.0],
                [u1 * 2.0, 0.4 * 2.0, 2.0],
                [u0 * 2.0, 0.4 * 2.0, 2.0],
            ]
        };
        square(
            &mut mesh,
            (2.0, 2.0, 12.0, 12.0),
            0.5,
            [90, 90, 90, 255],
            FRAME_PHOTO,
            shares(0.6, 0.9),
        );
        square(
            &mut mesh,
            (2.0, 22.0, 12.0, 32.0),
            0.5,
            [90, 90, 90, 255],
            FRAME_PHOTO,
            shares(1.5, 1.8),
        );
        paint_buildings(
            &mesh,
            rect,
            FramePixels {
                pixels: &mut pixels,
                width: 40,
                height: 40,
            },
            1.0,
        );
        assert_eq!(
            at(&pixels, 40, 7, 7),
            [200, 150, 100],
            "the photograph, tint white"
        );
        assert_eq!(
            at(&pixels, 40, 7, 27),
            [90, 90, 90],
            "past the frame: its colour"
        );
    }

    #[test]
    fn walls_show_windows_where_bays_are_large_enough() {
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(120.0, 120.0));
        let mut mesh = BuildingMesh::default();
        // A wall 12 m along and 12.8 m up over 120 pixels: about 10 pixels a metre.
        let place = [
            [0.0, 12.8, 0.0],
            [12.0, 12.8, 0.0],
            [12.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
        ];
        square(
            &mut mesh,
            (0.0, 0.0, 120.0, 120.0),
            0.5,
            [220, 210, 200, 255],
            WALL_FACE | 1234,
            place,
        );
        let mut pixels = frame(120, 120, [0, 0, 0]);
        paint_buildings(
            &mesh,
            rect,
            FramePixels {
                pixels: &mut pixels,
                width: 120,
                height: 120,
            },
            1.0,
        );
        let wall = at(&pixels, 120, 2, 2);
        assert_eq!(wall, [220, 210, 200], "between windows: the wall");
        // The middle of the first bay of the lowest storey is glass, darker and bluer.
        let pane = at(&pixels, 120, 15, 120 - 17);
        assert!(pane[0] < wall[0] && pane[2] > pane[0], "{pane:?}");
    }
}
