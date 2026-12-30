//! A 360° photo seen from inside (D4, Julien 2026-11-29: "look around for 360 ones"):
//! its equirectangular picture laid on a sphere around the camera, as a mesh of
//! screen points with their place in the picture. The app draws the mesh with the
//! picture as its texture.
use emath::{Pos2, Rect};
use glam::DVec3;
use globecraft_data::street_photos::{Grid, Piece};

pub mod around;
pub mod eyes;
pub mod ground;
pub mod measure;
pub mod names;
pub mod step;
pub mod still;
pub mod tone;

/// The narrowest and widest views (degrees, from top to bottom of the view).
pub const MIN_FIELD_DEG: f64 = 25.0;
pub const MAX_FIELD_DEG: f64 = 100.0;
/// Looking up or down stops this far short of straight up or down (degrees).
const MAX_PITCH_DEG: f64 = 89.0;
/// The sphere's cells across the picture and down it: small enough that drawing each
/// straight on screen does not bend the picture.
const COLUMNS: usize = 128;
const ROWS: usize = 64;
/// Cells reaching nearer than this to the side of the camera (the cosine of their
/// angle to the view's axis) are left out: they lie far outside the view.
const MIN_FORWARD: f64 = 0.05;

/// Where the camera looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Turned right from the picture's middle (degrees).
    pub yaw_deg: f64,
    /// Up from the horizon (degrees).
    pub pitch_deg: f64,
    /// The view's height (degrees).
    pub field_deg: f64,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            field_deg: 75.0,
        }
    }
}

impl Look {
    /// Turned by a drag of `dx`, `dy` points in a view `height` points tall: the
    /// picture follows the pointer.
    pub fn dragged(self, dx: f32, dy: f32, height: f32) -> Self {
        let degrees_per_point = self.field_deg / f64::from(height.max(1.0));
        Self {
            yaw_deg: (self.yaw_deg - f64::from(dx) * degrees_per_point).rem_euclid(360.0),
            pitch_deg: (self.pitch_deg + f64::from(dy) * degrees_per_point)
                .clamp(-MAX_PITCH_DEG, MAX_PITCH_DEG),
            ..self
        }
    }

    /// The look toward the same bearing in another photo, taken facing `to_deg` instead
    /// of `from_deg` (degrees clockwise from north).
    pub fn in_photo_facing(self, from_deg: f64, to_deg: f64) -> Self {
        Self {
            yaw_deg: (self.yaw_deg + from_deg - to_deg).rem_euclid(360.0),
            ..self
        }
    }

    /// Zoomed in by `factor` (above one) or out (below one).
    pub fn zoomed(self, factor: f64) -> Self {
        Self {
            field_deg: (self.field_deg / factor.max(1e-3)).clamp(MIN_FIELD_DEG, MAX_FIELD_DEG),
            ..self
        }
    }

    /// Where a direction in the sphere's frame (x right of the picture's middle, y up, z
    /// toward the middle) shows in `rect`; `None` behind the camera or far aside.
    pub fn project(self, rect: Rect, toward: DVec3) -> Option<Pos2> {
        let (right, up, forward) = self.axes();
        let toward = toward.normalize_or_zero();
        let depth = toward.dot(forward);
        (depth >= MIN_FORWARD).then(|| {
            let scale = self.focal(rect) / depth;
            Pos2::new(
                rect.center().x + (toward.dot(right) * scale) as f32,
                rect.center().y - (toward.dot(up) * scale) as f32,
            )
        })
    }

    /// Where what lies `yaw_deg` right of the picture's middle and `pitch_deg` over the
    /// horizon shows in `rect`; `None` behind the camera or far aside.
    pub fn spot(self, rect: Rect, yaw_deg: f64, pitch_deg: f64) -> Option<Pos2> {
        self.project(
            rect,
            direction(yaw_deg / 360.0 + 0.5, 0.5 - pitch_deg / 180.0),
        )
    }

    /// The direction under `at`: degrees right of the picture's middle, and up from the
    /// horizon.
    pub fn toward(self, rect: Rect, at: Pos2) -> (f64, f64) {
        let (right, up, forward) = self.axes();
        let from_centre = at - rect.center();
        let toward = (forward * self.focal(rect) + right * f64::from(from_centre.x)
            - up * f64::from(from_centre.y))
        .normalize();
        (
            toward.x.atan2(toward.z).to_degrees(),
            toward.y.clamp(-1.0, 1.0).asin().to_degrees(),
        )
    }

    /// The distance of the picture plane from the eye, in points.
    fn focal(self, rect: Rect) -> f64 {
        f64::from(rect.height()) / 2.0 / (self.field_deg.to_radians() / 2.0).tan()
    }

    /// The view's axes in the sphere's frame (x east of the picture's middle, y up,
    /// z toward the middle): right, up, forward.
    fn axes(self) -> (DVec3, DVec3, DVec3) {
        let (yaw, pitch) = (self.yaw_deg.to_radians(), self.pitch_deg.to_radians());
        let forward = DVec3::new(
            pitch.cos() * yaw.sin(),
            pitch.sin(),
            pitch.cos() * yaw.cos(),
        );
        let right = DVec3::new(yaw.cos(), 0.0, -yaw.sin());
        (right, forward.cross(right), forward)
    }
}

/// The direction of a point of an equirectangular picture (`u` 0 to 1 left to right,
/// from 180° left of its middle; `v` 0 to 1 top to bottom).
fn direction(u: f64, v: f64) -> DVec3 {
    let longitude = (u - 0.5) * std::f64::consts::TAU;
    let latitude = (0.5 - v) * std::f64::consts::PI;
    DVec3::new(
        latitude.cos() * longitude.sin(),
        latitude.sin(),
        latitude.cos() * longitude.cos(),
    )
}

/// The whole picture, for [`mesh`]; a part of it is a smaller rectangle within.
pub const WHOLE: Rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

/// The pieces of a sharp photo, row after row.
pub fn pieces(grid: Grid) -> impl Iterator<Item = Piece> {
    (0..grid.rows).flat_map(move |row| (0..grid.columns).map(move |column| (column, row)))
}

/// Where a piece lies in the picture (0 to 1 across and down).
pub fn part(grid: Grid, (column, row): Piece) -> Rect {
    let share = emath::vec2(1.0 / grid.columns as f32, 1.0 / grid.rows as f32);
    Rect::from_min_size(
        Pos2::new(column as f32 * share.x, row as f32 * share.y),
        share,
    )
}

/// The `part` of the picture (0 to 1 across and down) on the sphere as seen with `look`
/// in `rect`: corners (screen point, place in the part) and triangles over them. Only
/// cells in front of the camera and in view are kept.
pub fn mesh(look: Look, rect: Rect, part: Rect) -> (Vec<(Pos2, [f32; 2])>, Vec<u32>) {
    let (corners, triangles) = mesh_from(look, rect, part, None);
    let corners = corners.into_iter().map(|(at, uv, _)| (at, uv)).collect();
    (corners, triangles)
}

/// A corner of a picture's mesh: its screen point, its place in the picture's part, and how
/// much of the picture shows there (0 to 1).
pub type Corner = (Pos2, [f32; 2], f32);

/// As [`mesh`], seen from beside the place the photo was taken at (`moved`), on the way to
/// or from another photo.
pub fn mesh_from(
    look: Look,
    rect: Rect,
    part: Rect,
    moved: Option<step::Moved<'_>>,
) -> (Vec<Corner>, Vec<u32>) {
    let (right, up, forward) = look.axes();
    let focal = look.focal(rect);
    let centre = rect.center();
    let cells = |all: usize, share: f32| ((all as f32 * share).ceil() as usize).max(1);
    let (columns, rows) = (cells(COLUMNS, part.width()), cells(ROWS, part.height()));
    let mut corners = Vec::with_capacity((columns + 1) * (rows + 1));
    let mut ahead = Vec::with_capacity(corners.capacity());
    for row in 0..=rows {
        let down = row as f64 / rows as f64;
        let v = f64::from(part.min.y) + down * f64::from(part.height());
        for column in 0..=columns {
            let across = column as f64 / columns as f64;
            let u = f64::from(part.min.x) + across * f64::from(part.width());
            let toward = direction(u, v);
            let (toward, shows) = moved.map_or((toward, 1.0), |moved| moved.seen(toward));
            let depth = toward.dot(forward);
            ahead.push(depth >= MIN_FORWARD);
            let scale = focal / depth.max(MIN_FORWARD);
            corners.push((
                Pos2::new(
                    centre.x + (toward.dot(right) * scale) as f32,
                    centre.y - (toward.dot(up) * scale) as f32,
                ),
                [across as f32, down as f32],
                shows,
            ));
        }
    }
    let index = |row: usize, column: usize| row * (columns + 1) + column;
    let mut triangles = Vec::new();
    for row in 0..rows {
        for column in 0..columns {
            let cell = [
                index(row, column),
                index(row, column + 1),
                index(row + 1, column + 1),
                index(row + 1, column),
            ];
            if !cell.iter().all(|&corner| ahead[corner]) {
                continue;
            }
            let (mut low, mut high) =
                (Pos2::new(f32::MAX, f32::MAX), Pos2::new(f32::MIN, f32::MIN));
            for &corner in &cell {
                low = low.min(corners[corner].0);
                high = high.max(corners[corner].0);
            }
            if !Rect::from_min_max(low, high).intersects(rect) {
                continue;
            }
            let [a, b, c, d] = cell.map(|corner| corner as u32);
            triangles.extend([a, b, c, a, c, d]);
        }
    }
    (corners, triangles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use emath::Vec2;

    fn rect() -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))
    }

    /// The picture's place shown at `at`: the triangle under it, interpolated.
    fn shown_at(look: Look, at: Pos2) -> Option<[f32; 2]> {
        let (corners, triangles) = mesh(look, rect(), WHOLE);
        triangles.chunks(3).find_map(|triangle| {
            let [a, b, c] = [0, 1, 2].map(|i| corners[triangle[i] as usize]);
            let (v0, v1, v2) = (b.0 - a.0, c.0 - a.0, at - a.0);
            let denominator = v0.x * v1.y - v1.x * v0.y;
            let s = (v2.x * v1.y - v1.x * v2.y) / denominator;
            let t = (v0.x * v2.y - v2.x * v0.y) / denominator;
            (s >= 0.0 && t >= 0.0 && s + t <= 1.0).then(|| {
                [0, 1].map(|axis| {
                    a.1[axis] + s * (b.1[axis] - a.1[axis]) + t * (c.1[axis] - a.1[axis])
                })
            })
        })
    }

    #[test]
    fn a_look_keeps_its_bearing_in_the_next_photo() {
        let look = Look {
            yaw_deg: 30.0,
            ..Look::default()
        };
        // Facing 100° and turned 30° right: 130°. In a photo facing 350° that is 140°.
        assert_eq!(look.in_photo_facing(100.0, 350.0).yaw_deg, 140.0);
    }

    #[test]
    fn the_view_shows_the_picture_where_it_looks() {
        // Straight ahead: the picture's middle in the view's middle.
        let middle = shown_at(Look::default(), rect().center()).unwrap();
        assert!((middle[0] - 0.5).abs() < 1e-3 && (middle[1] - 0.5).abs() < 1e-3);
        // Turned right a quarter: three quarters across; up 30°: a sixth higher.
        let turned = Look {
            yaw_deg: 90.0,
            pitch_deg: 30.0,
            ..Look::default()
        };
        let seen = shown_at(turned, rect().center()).unwrap();
        assert!((seen[0] - 0.75).abs() < 1e-3, "{seen:?}");
        assert!((seen[1] - (0.5 - 30.0 / 180.0)).abs() < 2e-3, "{seen:?}");
        // The view's top edge is half its field above the middle.
        let top = shown_at(Look::default(), Pos2::new(400.0, 0.5)).unwrap();
        assert!((top[1] - (0.5 - 37.5 / 180.0)).abs() < 2e-3, "{top:?}");
        // Behind the camera is left out: few cells, all in front.
        let (corners, triangles) = mesh(Look::default(), rect(), WHOLE);
        assert!(triangles.len() < COLUMNS * ROWS * 6 / 2);
        assert!(triangles.iter().all(|&corner| {
            direction(
                f64::from(corners[corner as usize].1[0]),
                f64::from(corners[corner as usize].1[1]),
            )
            .z >= MIN_FORWARD
        }));
    }

    #[test]
    fn a_direction_shows_where_it_is_read_back() {
        let look = Look {
            yaw_deg: 40.0,
            pitch_deg: -20.0,
            field_deg: 60.0,
        };
        let at = Pos2::new(610.0, 420.0);
        let (yaw, pitch) = look.toward(rect(), at);
        let toward = direction(yaw / 360.0 + 0.5, 0.5 - pitch / 180.0);
        assert!((look.project(rect(), toward).unwrap() - at).length() < 1e-2);
        assert!(look.project(rect(), -toward).is_none());
    }

    #[test]
    fn a_part_lies_where_the_whole_has_it() {
        // The piece right of and below the middle, of 8 across and 4 down.
        let part = Rect::from_min_size(Pos2::new(0.5, 0.5), Vec2::new(0.125, 0.25));
        let (corners, triangles) = mesh(Look::default(), rect(), part);
        assert!(!triangles.is_empty());
        assert_eq!(corners[0].1, [0.0, 0.0]);
        assert!((corners[0].0 - rect().center()).length() < 1e-3);
        // The piece behind the camera is not in view.
        let behind = Rect::from_min_size(Pos2::ZERO, Vec2::new(0.125, 0.25));
        assert!(mesh(Look::default(), rect(), behind).1.is_empty());
    }

    #[test]
    fn pieces_cover_the_picture() {
        let grid = Grid {
            columns: 8,
            rows: 4,
        };
        assert_eq!(pieces(grid).count(), 32);
        assert_eq!(part(grid, (7, 3)).max, Pos2::new(1.0, 1.0));
    }

    #[test]
    fn dragging_and_zooming_turn_the_view_within_its_limits() {
        let look = Look::default();
        // Dragging the picture left turns the view right, by the view's own scale.
        let turned = look.dragged(-300.0, 0.0, 600.0);
        assert!((turned.yaw_deg - 37.5).abs() < 1e-9);
        let around = look.dragged(300.0, 0.0, 600.0);
        assert!((around.yaw_deg - 322.5).abs() < 1e-9);
        assert_eq!(look.dragged(0.0, 1e6, 600.0).pitch_deg, MAX_PITCH_DEG);
        assert_eq!(look.zoomed(100.0).field_deg, MIN_FIELD_DEG);
        assert_eq!(look.zoomed(0.01).field_deg, MAX_FIELD_DEG);
    }
}
