//! The street in a 360° photo: the arrows lying on it toward the photos around, and the
//! ring where a click would go.
use super::Look;
use emath::{Pos2, Rect};
use glam::DVec3;

/// A camera's height over the street, on a car or in a hand (metres).
pub(super) const CAMERA_HEIGHT_M: f64 = 2.2;
/// Arrows lie on the ground this far away (metres), and are drawn this large.
const ARROW_AT_M: f64 = 4.6;
const ARROW_HALF_WIDTH_M: f64 = 0.62;
const ARROW_LENGTH_M: f64 = 0.95;
const ARROW_THICK_M: f64 = 0.42;
/// In a flat photo they stand round a point this share of the way from the horizon down to
/// its lower edge; so far from it (shares of the way there) they begin, and so long are they.
const ROUND_DOWN_SHARE: f64 = 0.62;
const ROUND_TAIL_SHARE: f64 = 0.09;
const ROUND_LENGTH_SHARE: f64 = 0.17;
/// What a flat photo takes in along its longer side when nobody says: a phone's or a
/// dashboard camera's (degrees).
const USUAL_FIELD_DEG: f32 = 72.0;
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

/// An arrow on the ground pointing away along `yaw_deg`, begun `tail` metres from the point
/// `from` ahead and drawn `scale` times its size; `None` when part of it is behind the
/// camera.
fn laid(
    look: Look,
    rect: Rect,
    from: DVec3,
    yaw_deg: f64,
    tail: f64,
    scale: f64,
) -> Option<Corners> {
    let (thick, half) = (ARROW_THICK_M * scale, ARROW_HALF_WIDTH_M * scale);
    let tip = tail + ARROW_LENGTH_M * scale;
    let corners = [
        (tip, 0.0),
        (tail + thick, half),
        (tail, half),
        (tip - thick, 0.0),
        (tail, -half),
        (tail + thick, -half),
    ];
    let mut screen = [Pos2::ZERO; 6];
    for (at, (ahead, aside)) in screen.iter_mut().zip(corners) {
        *at = look.project(rect, from + on_the_ground(yaw_deg, ahead, aside))?;
    }
    Some(screen)
}

/// An arrow of a 360° photo: on the ground around the camera, pointing away along
/// `yaw_deg`.
pub fn arrow(look: Look, rect: Rect, yaw_deg: f64) -> Option<Corners> {
    laid(look, rect, DVec3::ZERO, yaw_deg, ARROW_AT_M, 1.0)
}

/// How a flat photo of `size` pixels, drawn whole in `rect`, looked: straight ahead, taking
/// in `field_deg` along its longer side (`None`: as most cameras do).
pub fn flat_look(size: emath::Vec2, field_deg: Option<f32>) -> Look {
    let longer = f64::from(size.x.max(size.y).max(1.0));
    let half = f64::from(field_deg.unwrap_or(USUAL_FIELD_DEG)).to_radians() / 2.0;
    let half_height = (half.tan() * f64::from(size.y.max(1.0)) / longer).atan();
    Look {
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        field_deg: 2.0 * half_height.to_degrees(),
    }
}

/// An arrow of a flat photo, which cannot be turned to the ways aside and behind: all its
/// arrows stand round one point of the street ahead, each pointing its way.
pub fn flat_arrow(look: Look, rect: Rect, yaw_deg: f64) -> Option<Corners> {
    let down = (look.field_deg.to_radians() / 2.0).tan() * ROUND_DOWN_SHARE;
    let ahead = CAMERA_HEIGHT_M / down.max(1e-3);
    let from = on_the_ground(0.0, ahead, 0.0) + DVec3::Y * CAMERA_HEIGHT_M;
    laid(
        look,
        rect,
        from,
        yaw_deg,
        ahead * ROUND_TAIL_SHARE,
        ahead * ROUND_LENGTH_SHARE / ARROW_LENGTH_M,
    )
}

/// The arrow of `arrows` a click `at` means: the nearest of those within `reach` points.
pub fn meant<'a>(
    arrows: impl IntoIterator<Item = &'a Corners>,
    at: Pos2,
    reach: f32,
) -> Option<usize> {
    (arrows.into_iter().enumerate())
        .map(|(index, corners)| (index, Rect::from_points(corners)))
        .filter(|(_, bounds)| bounds.expand(reach).contains(at))
        .min_by(|a, b| {
            let away = |bounds: &Rect| bounds.center().distance_sq(at);
            away(&a.1).total_cmp(&away(&b.1))
        })
        .map(|(index, _)| index)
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
    fn a_flat_photo_has_its_arrows_on_the_street_in_it() {
        for (size, field) in [
            (emath::vec2(2048.0, 1536.0), None),
            (emath::vec2(1536.0, 2048.0), Some(60.0)),
            (emath::vec2(2048.0, 1152.0), Some(120.0)),
        ] {
            let look = flat_look(size, field);
            let rect = Rect::from_min_size(Pos2::ZERO, size / 2.0);
            let arrows = [0.0, 90.0, 180.0, 270.0].map(|yaw| flat_arrow(look, rect, yaw).unwrap());
            for at in arrows.iter().flatten() {
                assert!(
                    rect.contains(*at) && at.y > rect.center().y,
                    "{at:?} in {rect:?}"
                );
            }
            let [ahead, right, back, left] = arrows.map(|corners| corners[0]);
            assert!(ahead.y < right.y && right.y < back.y && left.x < right.x);
            // A click on each means it, though they stand close together.
            for (index, corners) in arrows.iter().enumerate() {
                let middle = Rect::from_points(corners).center();
                assert_eq!(meant(&arrows, middle, 20.0), Some(index));
            }
            assert_eq!(meant(&arrows, rect.min, 20.0), None);
        }
    }

    #[test]
    fn a_point_on_the_street_is_as_far_as_it_looks() {
        assert!((street(-45.0).unwrap() - CAMERA_HEIGHT_M).abs() < 1e-9);
        assert_eq!(street(-0.5), Some(FARTHEST_M));
        assert_eq!(street(5.0), Some(FARTHEST_M));
        assert_eq!(street(40.0), None);
    }
}
