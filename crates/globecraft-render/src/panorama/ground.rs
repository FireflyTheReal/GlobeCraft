//! The street in a 360° photo: the arrows lying on it toward the photos around, and the
//! ring where a click would go.
use super::Look;
use emath::{Pos2, Rect};
use glam::DVec3;

/// A camera's height over the street, on a car or in a hand (metres).
const CAMERA_HEIGHT_M: f64 = 2.2;
/// Arrows lie on the ground this far away (metres), and are drawn this large.
const ARROW_AT_M: f64 = 4.6;
const ARROW_HALF_WIDTH_M: f64 = 0.62;
const ARROW_LENGTH_M: f64 = 0.95;
const ARROW_THICK_M: f64 = 0.42;
/// A point on the street farther than this is taken as this far, and so is one up to
/// this high over the horizon (metres, degrees).
const FARTHEST_M: f64 = 30.0;
const HIGHEST_DEG: f64 = 12.0;
/// The ring under the pointer on the street: its radius (metres) and corners.
const RING_M: f64 = 0.55;
const RING_CORNERS: usize = 32;
/// The ring shows nearer than this (metres); farther it would be a line.
pub const RING_WITHIN_M: f64 = 18.0;

/// The direction to a point on the ground: `ahead` metres along the bearing `yaw_deg`
/// (degrees right of the picture's middle) and `aside` metres right of that line.
fn on_the_ground(yaw_deg: f64, ahead: f64, aside: f64) -> DVec3 {
    let (sine, cosine) = yaw_deg.to_radians().sin_cos();
    DVec3::new(
        sine * ahead + cosine * aside,
        -CAMERA_HEIGHT_M,
        cosine * ahead - sine * aside,
    )
}

/// An arrow's corners on screen, around it: its tip, the right arm's end, the hollow,
/// the left arm's end.
pub type Corners = [Pos2; 6];
/// The arrow's triangles over them.
pub const ARROW_TRIANGLES: [u32; 12] = [0, 1, 2, 0, 2, 3, 0, 3, 4, 0, 4, 5];

/// An arrow on the ground pointing away along `yaw_deg`; `None` when part of it is
/// behind the camera.
pub fn arrow(look: Look, rect: Rect, yaw_deg: f64) -> Option<Corners> {
    let (tail, tip) = (ARROW_AT_M, ARROW_AT_M + ARROW_LENGTH_M);
    let corners = [
        (tip, 0.0),
        (tail + ARROW_THICK_M, ARROW_HALF_WIDTH_M),
        (tail, ARROW_HALF_WIDTH_M),
        (tip - ARROW_THICK_M, 0.0),
        (tail, -ARROW_HALF_WIDTH_M),
        (tail + ARROW_THICK_M, -ARROW_HALF_WIDTH_M),
    ];
    let mut screen = [Pos2::ZERO; 6];
    for (at, (ahead, aside)) in screen.iter_mut().zip(corners) {
        *at = look.project(rect, on_the_ground(yaw_deg, ahead, aside))?;
    }
    Some(screen)
}

/// The street under a direction: how far away (metres), or `None` when it points up.
pub fn street(pitch_deg: f64) -> Option<f64> {
    if pitch_deg > HIGHEST_DEG {
        return None;
    }
    let down = (-pitch_deg).to_radians().tan();
    Some(if down <= CAMERA_HEIGHT_M / FARTHEST_M {
        FARTHEST_M
    } else {
        CAMERA_HEIGHT_M / down
    })
}

/// Whether a click `at` means the arrow with `corners`: within `reach` points of it.
pub fn means(corners: &Corners, at: Pos2, reach: f32) -> bool {
    Rect::from_points(corners).expand(reach).contains(at)
}

/// The ring around a point on the street, `metres` away along `yaw_deg`.
pub fn ring(look: Look, rect: Rect, yaw_deg: f64, metres: f64) -> Option<Vec<Pos2>> {
    (0..RING_CORNERS)
        .map(|corner| {
            let angle = corner as f64 / RING_CORNERS as f64 * std::f64::consts::TAU;
            let (aside, ahead) = angle.sin_cos();
            look.project(
                rect,
                on_the_ground(yaw_deg, metres + ahead * RING_M, aside * RING_M),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arrow_lies_on_the_street_where_its_way_goes() {
        let rect = Rect::from_min_size(Pos2::ZERO, emath::vec2(900.0, 600.0));
        let look = Look {
            yaw_deg: 30.0,
            ..Look::default()
        };
        // Straight ahead: centred, under the horizon, its tip farther up than its tail.
        let [tip, _, right, hollow, left, _] = arrow(look, rect, 30.0).unwrap();
        assert!((tip.x - 450.0).abs() < 0.1 && tip.y > 300.0);
        assert!(left.x < 450.0 && right.x > 450.0);
        assert!(tip.y < hollow.y && hollow.y < left.y && left.y < 600.0);
        // One to the right is on the right, one behind is not drawn.
        assert!(arrow(look, rect, 55.0).unwrap()[0].x > 500.0);
        assert!(arrow(look, rect, 210.0).is_none());
    }

    #[test]
    fn a_point_on_the_street_is_as_far_as_it_looks() {
        assert!((street(-45.0).unwrap() - CAMERA_HEIGHT_M).abs() < 1e-9);
        assert_eq!(street(-0.5), Some(FARTHEST_M));
        assert_eq!(street(5.0), Some(FARTHEST_M));
        assert_eq!(street(40.0), None);
    }
}
