//! Triangles with soft edges for the host to draw in one call: thousands of lines and
//! symbols each frame took Android longer than the frame itself when it drew them one
//! by one (time zones, 24 Dec 2026). Coordinates go in as points and come out as pixels.
use emath::{Pos2, Rect, Vec2, vec2};

/// Red, green, blue, alpha, not premultiplied.
pub(crate) type Rgba = [u8; 4];

/// Vertices of one part at most: the host's indices are 16 bits.
const MAX_PART_VERTICES: usize = 65_000;
/// Points of a line nearer to the last one than this are left out.
const MIN_STEP_POINTS: f32 = 0.6;
/// Lines are cut this far outside the frame.
const CLIP_MARGIN_POINTS: f32 = 24.0;
const DASH_POINTS: f32 = 7.0;
const GAP_POINTS: f32 = 5.0;
/// Sharp corners of a line stick out no farther than this many half widths.
const MAX_MITER: f32 = 2.0;
const CIRCLE_CORNERS: usize = 20;

/// One draw call: x, y pairs (pixels), a colour (`0xAARRGGBB`) for each, and corners of
/// triangles.
#[derive(Clone, Default)]
pub struct Part {
    pub positions: Vec<f32>,
    pub colours: Vec<i32>,
    pub indices: Vec<i16>,
}

#[derive(Clone, Default)]
pub struct Mesh {
    pub parts: Vec<Part>,
    /// Pixels a point.
    scale: f32,
}

fn argb([r, g, b, a]: Rgba) -> i32 {
    i32::from_be_bytes([a, r, g, b])
}

fn clear(colour: Rgba) -> Rgba {
    [colour[0], colour[1], colour[2], 0]
}

/// `colour` with its alpha times `share`.
pub(crate) fn faded(colour: Rgba, share: f32) -> Rgba {
    let alpha = f32::from(colour[3]) * share.clamp(0.0, 1.0);
    [colour[0], colour[1], colour[2], alpha.round() as u8]
}

/// The normal at a corner between two directions, long enough to keep the width.
fn miter(before: Vec2, after: Vec2) -> Vec2 {
    let normal = |v: Vec2| vec2(-v.y, v.x);
    let sum = normal(before) + normal(after);
    let length_sq = sum.length_sq();
    if length_sq < 1e-3 {
        return normal(after);
    }
    let out = sum * (2.0 / length_sq);
    let length = out.length();
    if length > MAX_MITER {
        out * (MAX_MITER / length)
    } else {
        out
    }
}

/// How far out from `outline` its normals ([`miter`]) point: 1, or -1 if they point in.
fn outwards(outline: &[Pos2]) -> f32 {
    let turn: f32 = (0..outline.len())
        .map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
            a.x * b.y - a.y * b.x
        })
        .sum();
    if turn > 0.0 { -1.0 } else { 1.0 }
}

/// `outline` with every side moved out by `by` points: an edge as wide at a wing's tip
/// as along its body, which the shape drawn larger does not give.
pub(crate) fn grown(outline: &[Pos2], by: f32) -> Vec<Pos2> {
    /// Corners nearer than this are one: they have no direction between them.
    const SAME_POINTS: f32 = 0.05;
    let mut corners: Vec<Pos2> = Vec::with_capacity(outline.len());
    for &corner in outline {
        if corners
            .last()
            .is_none_or(|last| last.distance(corner) > SAME_POINTS)
        {
            corners.push(corner);
        }
    }
    while corners.len() > 1 && corners[0].distance(corners[corners.len() - 1]) <= SAME_POINTS {
        corners.pop();
    }
    let (count, by) = (corners.len(), by * outwards(&corners));
    (0..count)
        .map(|i| {
            let (before, at, after) = (
                corners[(i + count - 1) % count],
                corners[i],
                corners[(i + 1) % count],
            );
            at + miter((at - before).normalized(), (after - at).normalized()) * by
        })
        .collect()
}

impl Mesh {
    pub(crate) fn new(scale: f32) -> Self {
        Self {
            parts: Vec::new(),
            scale,
        }
    }

    /// The part with room for `vertices` more, and the index its next vertex gets.
    fn part(&mut self, vertices: usize) -> (&mut Part, usize) {
        let full = self
            .parts
            .last()
            .is_none_or(|part| part.colours.len() + vertices > MAX_PART_VERTICES);
        if full {
            self.parts.push(Part::default());
        }
        let part = self.parts.last_mut().expect("just made");
        let next = part.colours.len();
        (part, next)
    }

    /// Triangles over shared corners, each corner in its own colour and without soft edges
    /// (they lie side by side).
    pub(crate) fn shaded(&mut self, corners: &[(Pos2, Rgba)], triangles: &[[u16; 3]]) {
        if corners.is_empty() || corners.len() > MAX_PART_VERTICES {
            return;
        }
        let scale = self.scale;
        let (part, base) = self.part(corners.len());
        for (at, colour) in corners {
            part.positions.extend([at.x * scale, at.y * scale]);
            part.colours.push(argb(*colour));
        }
        let indices = triangles.iter().flatten();
        part.indices
            .extend(indices.map(|corner| (base + usize::from(*corner)) as u16 as i16));
    }

    /// Half the soft edge's width, points: one pixel in all.
    fn feather(&self) -> f32 {
        0.5 / self.scale.max(0.1)
    }

    /// A filled outline whose every point sees its middle (any convex one does).
    pub(crate) fn fill(&mut self, outline: &[Pos2], colour: Rgba) {
        let count = outline.len();
        if count < 3 || colour[3] == 0 || count * 2 + 1 > MAX_PART_VERTICES {
            return;
        }
        let (scale, feather) = (self.scale, self.feather());
        let middle = outline.iter().fold(Vec2::ZERO, |sum, p| sum + p.to_vec2()) / count as f32;
        let outwards = outwards(outline) * feather;
        let (part, base) = self.part(count * 2 + 1);
        let mut vertex = |at: Vec2, colour: Rgba| {
            part.positions.extend([at.x * scale, at.y * scale]);
            part.colours.push(argb(colour));
        };
        vertex(middle, colour);
        for i in 0..count {
            let (before, at, after) = (
                outline[(i + count - 1) % count],
                outline[i],
                outline[(i + 1) % count],
            );
            let out = miter((at - before).normalized(), (after - at).normalized()) * outwards;
            vertex(at.to_vec2() - out, colour);
            vertex(at.to_vec2() + out, clear(colour));
        }
        for i in 0..count {
            let inner = base + 1 + i * 2;
            let next = base + 1 + (i + 1) % count * 2;
            for corner in [
                base,
                inner,
                next,
                inner,
                inner + 1,
                next,
                next,
                inner + 1,
                next + 1,
            ] {
                part.indices.push(corner as u16 as i16);
            }
        }
    }

    pub(crate) fn disc(&mut self, centre: Pos2, radius: f32, colour: Rgba) {
        let ring: [Pos2; CIRCLE_CORNERS] = std::array::from_fn(|i| {
            centre + Vec2::angled(i as f32 / CIRCLE_CORNERS as f32 * std::f32::consts::TAU) * radius
        });
        self.fill(&ring, colour);
    }

    /// A line through `points`, cut to `view`.
    pub(crate) fn line(
        &mut self,
        points: &[Pos2],
        view: Rect,
        width: f32,
        colour: Rgba,
        dashed: bool,
    ) {
        for run in cut(points, view.expand(CLIP_MARGIN_POINTS)) {
            if dashed {
                for dash in dashes(&run) {
                    self.stroke(&dash, width, colour);
                }
            } else {
                self.stroke(&run, width, colour);
            }
        }
    }

    fn stroke(&mut self, points: &[Pos2], width: f32, colour: Rgba) {
        // Longer than one part: in pieces that share their ends.
        const PIECE: usize = 10_000;
        if points.len() > PIECE {
            self.stroke(&points[..PIECE], width, colour);
            return self.stroke(&points[PIECE - 1..], width, colour);
        }
        let count = points.len();
        if count < 2 || colour[3] == 0 {
            return;
        }
        let (scale, feather) = (self.scale, self.feather());
        // Thinner than a pixel: a pixel wide and fainter.
        let colour = faded(colour, width / (2.0 * feather));
        let half = (width / 2.0).max(feather);
        let (inner, outer) = (half - feather, half + feather);
        let (part, base) = self.part(count * 4);
        for i in 0..count {
            let before = (points[i] - points[i.max(1) - 1]).normalized();
            let after = (points[(i + 1).min(count - 1)] - points[i]).normalized();
            let out = match i {
                0 => miter(after, after),
                _ if i + 1 == count => miter(before, before),
                _ => miter(before, after),
            };
            for (off, colour) in [
                (outer, clear(colour)),
                (inner, colour),
                (-inner, colour),
                (-outer, clear(colour)),
            ] {
                let at = points[i] + out * off;
                part.positions.extend([at.x * scale, at.y * scale]);
                part.colours.push(argb(colour));
            }
        }
        for i in 0..count - 1 {
            let (a, b) = (base + i * 4, base + i * 4 + 4);
            for side in 0..3 {
                for corner in [
                    a + side,
                    a + side + 1,
                    b + side,
                    b + side,
                    a + side + 1,
                    b + side + 1,
                ] {
                    part.indices.push(corner as u16 as i16);
                }
            }
        }
    }
}

/// The parts of a line inside `view`, without points that hardly move.
fn cut(points: &[Pos2], view: Rect) -> Vec<Vec<Pos2>> {
    let mut runs: Vec<Vec<Pos2>> = Vec::new();
    let mut open = false;
    let Some(mut from) = points.first().copied() else {
        return runs;
    };
    for (i, &to) in points.iter().enumerate().skip(1) {
        let last = i + 1 == points.len();
        if (to - from).length_sq() < MIN_STEP_POINTS * MIN_STEP_POINTS && !(last && open) {
            continue;
        }
        match inside(from, to, view) {
            Some((a, b)) => {
                if !open || a != from {
                    runs.push(vec![a]);
                }
                if let Some(run) = runs.last_mut() {
                    run.push(b);
                }
                open = b == to;
            }
            None => open = false,
        }
        from = to;
    }
    runs.retain(|run| run.len() > 1);
    runs
}

/// The piece of the line from `a` to `b` inside `view` (Liang and Barsky).
fn inside(a: Pos2, b: Pos2, view: Rect) -> Option<(Pos2, Pos2)> {
    if view.contains(a) && view.contains(b) {
        return Some((a, b));
    }
    let along = b - a;
    let (mut enter, mut leave) = (0.0_f32, 1.0_f32);
    for (step, room) in [
        (-along.x, a.x - view.min.x),
        (along.x, view.max.x - a.x),
        (-along.y, a.y - view.min.y),
        (along.y, view.max.y - a.y),
    ] {
        if step == 0.0 {
            if room < 0.0 {
                return None;
            }
        } else if step < 0.0 {
            enter = enter.max(room / step);
        } else {
            leave = leave.min(room / step);
        }
    }
    (enter < leave).then(|| {
        (
            if enter > 0.0 { a + along * enter } else { a },
            if leave < 1.0 { a + along * leave } else { b },
        )
    })
}

/// `line` in dashes, each following its corners.
fn dashes(line: &[Pos2]) -> Vec<Vec<Pos2>> {
    let mut out = Vec::new();
    let (mut dash, mut on, mut left) = (vec![line[0]], true, DASH_POINTS);
    for pair in line.windows(2) {
        let (mut at, to) = (pair[0], pair[1]);
        loop {
            let length = (to - at).length();
            if length <= left {
                left -= length;
                if on {
                    dash.push(to);
                }
                break;
            }
            at += (to - at) * (left / length);
            if on {
                dash.push(at);
                out.push(std::mem::take(&mut dash));
            } else {
                dash = vec![at];
            }
            on = !on;
            left = if on { DASH_POINTS } else { GAP_POINTS };
        }
    }
    if on && dash.len() > 1 {
        out.push(dash);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use emath::pos2;

    const VIEW: Rect = Rect {
        min: Pos2::ZERO,
        max: Pos2 { x: 100.0, y: 100.0 },
    };

    #[test]
    fn lines_are_cut_where_they_leave_the_view() {
        let line = [
            pos2(50.0, 50.0),
            pos2(150.0, 50.0),
            pos2(150.0, 80.0),
            pos2(50.0, 80.0),
        ];
        let runs = cut(&line, VIEW);
        assert_eq!(
            runs,
            [
                vec![pos2(50.0, 50.0), pos2(100.0, 50.0)],
                vec![pos2(100.0, 80.0), pos2(50.0, 80.0)]
            ]
        );
        assert!(cut(&[pos2(-5.0, 0.0), pos2(-5.0, 90.0)], VIEW).is_empty());
        // Across the view with both ends outside it.
        assert_eq!(cut(&[pos2(-50.0, 50.0), pos2(150.0, 50.0)], VIEW).len(), 1);
    }

    #[test]
    fn dashes_go_round_corners() {
        let dashes = dashes(&[pos2(0.0, 0.0), pos2(4.0, 0.0), pos2(4.0, 40.0)]);
        assert_eq!(dashes[0], [pos2(0.0, 0.0), pos2(4.0, 0.0), pos2(4.0, 3.0)]);
        assert_eq!(dashes[1][0], pos2(4.0, 3.0 + GAP_POINTS));
    }

    #[test]
    fn a_square_is_filled_with_a_soft_edge_in_pixels() {
        let mut mesh = Mesh::new(2.0);
        let square = [
            pos2(10.0, 10.0),
            pos2(20.0, 10.0),
            pos2(20.0, 20.0),
            pos2(10.0, 20.0),
        ];
        mesh.fill(&square, [255, 0, 0, 255]);
        let part = &mesh.parts[0];
        assert_eq!(part.colours.len(), 9);
        assert_eq!(part.indices.len(), 4 * 9);
        assert_eq!(part.colours[0], 0xffff_0000_u32 as i32);
        // Half a pixel in, and half a pixel out and clear.
        assert_eq!(part.positions[2..6], [20.5, 20.5, 19.5, 19.5]);
        assert_eq!(part.colours[2], 0x00ff_0000);
    }

    #[test]
    fn an_edge_is_as_wide_on_every_side() {
        // A long hull, with a corner given twice: every side moves out by the same.
        let hull = [
            pos2(10.0, 10.0),
            pos2(10.0, 10.0),
            pos2(14.0, 10.0),
            pos2(14.0, 40.0),
            pos2(10.0, 40.0),
        ];
        let around = [
            pos2(9.0, 9.0),
            pos2(15.0, 9.0),
            pos2(15.0, 41.0),
            pos2(9.0, 41.0),
        ];
        assert_eq!(grown(&hull, 1.0), around);
        // Whichever way round it is told.
        let mut back = hull;
        back.reverse();
        assert!(grown(&back, 1.0).iter().all(|p| around.contains(p)));
    }

    #[test]
    fn more_vertices_than_a_part_holds_start_another() {
        let mut mesh = Mesh::new(1.0);
        for _ in 0..4_000 {
            mesh.disc(pos2(5.0, 5.0), 3.0, [1, 2, 3, 255]);
        }
        assert!(mesh.parts.len() > 1);
        for part in &mesh.parts {
            assert!(part.colours.len() <= MAX_PART_VERTICES);
            let highest = part.indices.iter().map(|i| *i as u16).max().unwrap();
            assert_eq!(usize::from(highest), part.colours.len() - 1);
        }
    }
}
