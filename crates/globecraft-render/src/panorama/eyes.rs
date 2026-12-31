//! A 360° photo for a cardboard viewer: one picture for each eye, each drawn from where
//! the eye is and bent against its lens, by Google's published numbers of the 2015
//! Cardboard viewer.
use super::around::Around;
use super::step::Moved;
use super::{COLUMNS, Corner, Look, ROWS, WHOLE, direction};
use emath::{Pos2, Rect, Vec2};
use glam::DVec3;

/// Between the eyes, and between the lenses (metres, millimetres).
const EYES_M: f64 = 0.063;
const LENSES_MM: f32 = 64.0;
/// From the screen to the lens (millimetres), and how the lens bends.
const TO_LENS_MM: f64 = 39.3;
const BENDS: (f64, f64) = (0.34, 0.55);
/// A lens shows this far to every side (degrees).
const HALF_FIELD_DEG: f64 = 60.0;

/// An ordinary photo stands this far ahead (metres), drawn in so many cells to each side.
const FLAT_AHEAD_M: f64 = 6.0;
pub const FLAT_CELLS: usize = 24;

/// Where the points of an ordinary photo stand (metres, in its own frame), row after row,
/// [`FLAT_CELLS`] + 1 to each side, with their places in the picture (0 to 1).
pub fn flat_grid(photo: Look, size: Vec2) -> impl Iterator<Item = (DVec3, [f32; 2])> {
    let rect = Rect::from_min_size(Pos2::ZERO, size.max(Vec2::splat(1.0)));
    (0..=FLAT_CELLS).flat_map(move |row| {
        (0..=FLAT_CELLS).map(move |column| {
            let place = [column, row].map(|at| at as f32 / FLAT_CELLS as f32);
            let at = rect.lerp_inside(Vec2::from(place));
            let (yaw, pitch) = photo.toward(rect, at);
            let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
            let ahead = DVec3::new(yaw.tan(), pitch.tan() / yaw.cos(), 1.0);
            (ahead * FLAT_AHEAD_M, place)
        })
    })
}

/// Where the points of a `part` of a 360° photo (0 to 1 across and down) stand around it
/// (metres, in its own frame), row after row, with their places in the part; and how many
/// cells there are across and down.
pub fn round_grid(
    around: &Around,
    facing_deg: f64,
    part: Rect,
) -> (Vec<(DVec3, [f32; 2])>, [usize; 2]) {
    let cells = |all: usize, share: f32| ((all as f32 * share).ceil() as usize).max(1);
    let (columns, rows) = (cells(COLUMNS, part.width()), cells(ROWS, part.height()));
    let points = (0..=rows).flat_map(|row| {
        (0..=columns).map(move |column| {
            let place = [column as f32 / columns as f32, row as f32 / rows as f32];
            let at = part.lerp_inside(Vec2::from(place));
            let toward = direction(f64::from(at.x), f64::from(at.y));
            (around.place(facing_deg, toward), place)
        })
    });
    (points.collect(), [columns, rows])
}

/// Which eye.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eye {
    Left,
    Right,
}

/// The screen in the viewer, lying: its size, and how many of its units are a millimetre.
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub size: Vec2,
    pub per_mm: f32,
}

impl Screen {
    /// The half of it an eye sees.
    pub fn half(self, eye: Eye) -> Rect {
        let half = Vec2::new(self.size.x / 2.0, self.size.y);
        let left = if eye == Eye::Left { 0.0 } else { half.x };
        Rect::from_min_size(Pos2::new(left, 0.0), half)
    }

    /// The point right before an eye's lens; on a small screen the middle of its half.
    pub fn lens(self, eye: Eye) -> Pos2 {
        let aside = (LENSES_MM / 2.0 * self.per_mm).min(self.size.x / 4.0);
        let side = if eye == Eye::Left { -1.0 } else { 1.0 };
        Pos2::new(self.size.x / 2.0 + side * aside, self.size.y / 2.0)
    }

    /// Where on the screen a point must be drawn that the eye is to see `right` and `up` of
    /// straight ahead (tangents of the angles).
    fn bent(self, eye: Eye, right: f64, up: f64) -> Pos2 {
        let away = right.hypot(up);
        let share = if away < 1e-9 {
            1.0
        } else {
            unbent(away) / away
        };
        let scale = share * TO_LENS_MM * f64::from(self.per_mm);
        self.lens(eye) + Vec2::new((right * scale) as f32, (-up * scale) as f32)
    }
}

/// The distance from the lens's middle (in distances to the lens) that it shows at `seen`.
fn unbent(seen: f64) -> f64 {
    let shown = |r: f64| r * (1.0 + r * r * (BENDS.0 + BENDS.1 * r * r));
    // It only grows: halving finds it.
    let (mut low, mut high) = (0.0, seen);
    for _ in 0..40 {
        let middle = 0.5 * (low + high);
        if shown(middle) < seen {
            low = middle;
        } else {
            high = middle;
        }
    }
    0.5 * (low + high)
}

/// What an eye sees of a photo.
#[derive(Clone, Copy)]
pub struct Seen<'a> {
    /// Where the head looks (its field is the lens's own), and how far it leans to the
    /// right (degrees).
    pub look: Look,
    pub roll_deg: f64,
    pub around: &'a Around,
    /// Where the photo's middle looks, degrees clockwise from north.
    pub facing_deg: f64,
}

impl Seen<'_> {
    /// Right, up and forward of the leaning head.
    fn axes(&self) -> (DVec3, DVec3, DVec3) {
        let (right, up, forward) = self.look.axes();
        let (sine, cosine) = self.roll_deg.to_radians().sin_cos();
        (
            right * cosine - up * sine,
            up * cosine + right * sine,
            forward,
        )
    }

    fn eye(&self, eye: Eye, right: DVec3) -> Moved<'_> {
        let side = if eye == Eye::Left { -0.5 } else { 0.5 };
        Moved::beside(self.around, self.facing_deg, right * (side * EYES_M))
    }

    /// The `part` of the photo (0 to 1 across and down) as `eye` is to see it: corners and
    /// triangles as `panorama::mesh_from` gives them.
    pub fn mesh(&self, screen: Screen, eye: Eye, part: Rect) -> (Vec<Corner>, Vec<u32>) {
        let (right, up, forward) = self.axes();
        let moved = self.eye(eye, right);
        let widest = HALF_FIELD_DEG.to_radians().tan();
        let cells = |all: usize, share: f32| ((all as f32 * share).ceil() as usize).max(1);
        let (columns, rows) = (cells(COLUMNS, part.width()), cells(ROWS, part.height()));
        let mut corners = Vec::with_capacity((columns + 1) * (rows + 1));
        let mut shown = Vec::with_capacity(corners.capacity());
        for row in 0..=rows {
            let down = row as f64 / rows as f64;
            let v = f64::from(part.min.y) + down * f64::from(part.height());
            for column in 0..=columns {
                let across = column as f64 / columns as f64;
                let u = f64::from(part.min.x) + across * f64::from(part.width());
                let (toward, shows) = moved.seen(direction(u, v));
                let depth = toward.dot(forward);
                let (x, y) = (
                    toward.dot(right) / depth.max(1e-3),
                    toward.dot(up) / depth.max(1e-3),
                );
                shown.push(depth > 0.1 && x.hypot(y) <= 1.25 * widest);
                let place = [across as f32, down as f32];
                corners.push((screen.bent(eye, x, y), place, shows));
            }
        }
        let mut triangles = Vec::new();
        for row in 0..rows {
            for column in 0..columns {
                let at = row * (columns + 1) + column;
                let cell = [at, at + 1, at + columns + 2, at + columns + 1];
                if cell.iter().all(|&corner| shown[corner]) {
                    let [a, b, c, d] = cell.map(|corner| corner as u32);
                    triangles.extend([a, b, c, a, c, d]);
                }
            }
        }
        (corners, triangles)
    }

    /// The whole photo.
    pub fn whole(&self, screen: Screen, eye: Eye) -> (Vec<Corner>, Vec<u32>) {
        self.mesh(screen, eye, WHOLE)
    }

    /// An ordinary photo of `size`, which looked as `photo` says (`ground::flat_look`): a
    /// picture that stands on the street ahead, as large as what it shows was.
    pub fn flat(
        &self,
        screen: Screen,
        eye: Eye,
        photo: Look,
        size: Vec2,
    ) -> (Vec<Corner>, Vec<u32>) {
        let side = (FLAT_CELLS + 1) as u32;
        let mut seen = Vec::with_capacity((side * side) as usize);
        for (at, place) in flat_grid(photo, size) {
            seen.push((self.point(screen, eye, at), place));
        }
        let mut triangles = Vec::new();
        for row in 0..side - 1 {
            for column in 0..side - 1 {
                let at = row * side + column;
                let cell = [at, at + 1, at + side + 1, at + side];
                if cell.iter().all(|&corner| seen[corner as usize].0.is_some()) {
                    let [a, b, c, d] = cell;
                    triangles.extend([a, b, c, a, c, d]);
                }
            }
        }
        let corners = (seen.into_iter())
            .map(|(at, place)| (at.unwrap_or(Pos2::ZERO), place, 1.0))
            .collect();
        (corners, triangles)
    }

    /// Where `eye` is to see a point `at` metres from the photo's place, in its frame.
    pub fn point(&self, screen: Screen, eye: Eye, at: DVec3) -> Option<Pos2> {
        let (right, up, forward) = self.axes();
        let side = if eye == Eye::Left { -0.5 } else { 0.5 };
        let toward = at - right * (side * EYES_M);
        let depth = toward.dot(forward);
        let (x, y) = (toward.dot(right) / depth, toward.dot(up) / depth);
        let widest = HALF_FIELD_DEG.to_radians().tan();
        (depth > 0.1 && x.hypot(y) <= widest).then(|| screen.bent(eye, x, y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A phone of 150 by 70 mm.
    const SCREEN: Screen = Screen {
        size: Vec2::new(2400.0, 1120.0),
        per_mm: 16.0,
    };

    fn seen(around: &Around) -> Seen<'_> {
        Seen {
            look: Look::default(),
            roll_deg: 0.0,
            around,
            facing_deg: 0.0,
        }
    }

    #[test]
    fn what_is_far_ahead_is_before_each_lens_and_what_is_near_moves_apart() {
        let around = Around::new(&[], (48.0, 11.0), 0.0);
        let seen = seen(&around);
        let gap = |ahead: f64| {
            let at = DVec3::new(0.0, 0.0, ahead);
            let [left, right] =
                [Eye::Left, Eye::Right].map(|eye| seen.point(SCREEN, eye, at).unwrap());
            right.x - left.x
        };
        assert!((gap(1e6) - 64.0 * 16.0).abs() < 0.1);
        // Two metres away each eye looks inward.
        assert!(gap(2.0) < 64.0 * 16.0 - 15.0);
    }

    #[test]
    fn the_lens_undoes_the_bend() {
        for wanted in [0.1, 0.5, 1.0, 1.7] {
            let r = unbent(wanted);
            let shown = r * (1.0 + r * r * (0.34 + 0.55 * r * r));
            assert!((shown - wanted).abs() < 1e-6 && r <= wanted);
        }
    }

    #[test]
    fn an_ordinary_photo_stands_ahead_as_large_as_what_it_shows() {
        let around = Around::new(&[], (48.0, 11.0), 0.0);
        let seen = seen(&around);
        let size = Vec2::new(1600.0, 1200.0);
        let look = super::super::ground::flat_look(size, Some(60.0));
        let grid: Vec<_> = flat_grid(look, size).collect();
        // 60 degrees across, and its middle straight ahead.
        let (left, right) = (grid[0].0, grid[FLAT_CELLS].0);
        assert!((right.x / right.z).atan().to_degrees() - 30.0 < 0.1 && left.x < 0.0);
        assert!(left.y > 0.0 && (left.y + grid[grid.len() - 1].0.y).abs() < 1e-3);
        assert!(grid[grid.len() / 2].0.truncate().length() < 1e-3);
        for eye in [Eye::Left, Eye::Right] {
            let (corners, triangles) = seen.flat(SCREEN, eye, look, size);
            assert_eq!(triangles.len(), FLAT_CELLS * FLAT_CELLS * 6);
            let middle = corners[grid.len() / 2].0 - SCREEN.lens(eye);
            assert!(middle.length() < 12.0, "{middle:?}");
        }
        // Behind one's back there is nothing of it.
        let away = Seen {
            look: Look {
                yaw_deg: 180.0,
                ..Look::default()
            },
            ..seen
        };
        assert!(away.flat(SCREEN, Eye::Left, look, size).1.is_empty());
    }

    #[test]
    fn a_round_photo_stands_on_the_street_all_around() {
        let around = Around::new(&[], (48.0, 11.0), 0.0);
        let (points, [columns, rows]) = round_grid(&around, 0.0, WHOLE);
        assert_eq!(points.len(), (columns + 1) * (rows + 1));
        // Its middle is far ahead along the street, its lowest row right under the camera.
        let (ahead, place) = points[(rows / 2) * (columns + 1) + columns / 2];
        assert!(ahead.z > 100.0 && ahead.x.abs() < 1e-6 && place == [0.5, 0.5]);
        let (below, _) = points[points.len() - 1];
        assert!(below.x.hypot(below.z) < 0.1 && below.y < 0.0);
        // A part of it has the same points where the whole has them.
        let right = Rect::from_min_max(Pos2::new(0.5, 0.5), Pos2::new(1.0, 1.0));
        let (part, _) = round_grid(&around, 0.0, right);
        assert!((part[0].0 - ahead).length() < 1e-6 && part[0].1 == [0.0, 0.0]);
    }

    #[test]
    fn each_eye_has_a_full_picture_on_its_half() {
        let around = Around::new(&[], (48.0, 11.0), 0.0);
        let seen = seen(&around);
        for eye in [Eye::Left, Eye::Right] {
            let (corners, triangles) = seen.whole(SCREEN, eye);
            assert!(!triangles.is_empty());
            // The photo's middle shows before the lens.
            let middle = (ROWS / 2) * (COLUMNS + 1) + COLUMNS / 2;
            let off = corners[middle].0 - SCREEN.lens(eye);
            assert!(off.length() < 3.0, "{off:?}");
            let drawn: Vec<Pos2> = (triangles.iter())
                .map(|&corner| corners[corner as usize].0)
                .collect();
            let bounds = Rect::from_points(&drawn);
            let half = SCREEN.half(eye);
            assert!(bounds.contains(half.center()));
            assert!(bounds.height() > 0.9 * half.height(), "{bounds:?}");
        }
        // Leaning to the right, the right side of the view goes down in the photo's frame.
        let leaning = Seen {
            roll_deg: 90.0,
            ..seen
        };
        let below = DVec3::new(0.0, -1.0, 2.0);
        let at = leaning.point(SCREEN, Eye::Left, below).unwrap();
        assert!(at.x > SCREEN.lens(Eye::Left).x + 50.0);
    }
}
