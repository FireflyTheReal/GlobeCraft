//! What an eye sees of the surroundings, and which mark is meant. No headset is needed
//! for this.
use crate::{Head, Mark};
use glam::{Mat4, Quat, Vec3};

/// Nearer than this nothing is drawn (metres).
const NEAR_M: f32 = 0.05;
/// Looked at this near for so long, a mark is meant (degrees, seconds): as on the phone.
const MEANT_WITHIN_DEG: f64 = 7.0;
const MEANT_AFTER_S: f64 = 1.6;
/// A button goes to the mark nearest to where one points, within this (degrees).
const POINTED_WITHIN_DEG: f64 = 50.0;
/// A turn by the stick (degrees), once it leans so far; it must come back before the next.
const TURN_DEG: f64 = 30.0;
const TURN_FROM: f32 = 0.7;
const TURN_AGAIN_BELOW: f32 = 0.4;

/// An eye: where it is in the room, how it is turned, and how far it sees to the left,
/// right, up and down (tangents; left and down are negative).
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub at: Vec3,
    pub turned: Quat,
    pub sees: [f32; 4],
}

/// How the surroundings stand in the room the headset is in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stand {
    /// Where the pictures' middle is in the room.
    pub middle: Vec3,
    /// The bearing of the room's own straight ahead (degrees).
    pub ahead_deg: f64,
}

impl Stand {
    /// The wearer, who looks along `turned`, sees `bearing_deg` straight ahead.
    pub fn facing(at: Vec3, turned: Quat, bearing_deg: f64) -> Self {
        let room = Self::default().head(turned);
        Self {
            middle: at,
            ahead_deg: bearing_deg - room.bearing_deg,
        }
    }

    /// Which way a head turned like this looks.
    pub fn head(&self, turned: Quat) -> Head {
        self.toward(turned * Vec3::NEG_Z)
    }

    /// What a hand at `at`, turned like this, points at: the ground `below_m` under the
    /// pictures' middle, or a direction, as seen from that middle.
    pub fn pointed(&self, at: Vec3, turned: Quat, below_m: f32) -> Head {
        let way = turned * Vec3::NEG_Z;
        let over = at.y - (self.middle.y - below_m);
        if way.y < -0.02 && over > 0.0 {
            return self.toward(at + way * (over / -way.y) - self.middle);
        }
        self.toward(way)
    }

    fn toward(&self, way: Vec3) -> Head {
        let way = way.normalize_or(Vec3::NEG_Z).as_dvec3();
        Head {
            bearing_deg: (way.x.atan2(-way.z).to_degrees() + self.ahead_deg).rem_euclid(360.0),
            pitch_deg: way.y.clamp(-1.0, 1.0).asin().to_degrees(),
        }
    }

    /// Takes the surroundings to where `eye` has them in its picture.
    pub fn seen_by(&self, eye: &Eye) -> Mat4 {
        let room = Mat4::from_rotation_translation(
            Quat::from_rotation_y(self.ahead_deg.to_radians() as f32),
            self.middle,
        );
        let from_eye = Mat4::from_rotation_translation(eye.turned, eye.at);
        projection(eye.sees) * from_eye.inverse() * room
    }
}

/// A picture without a far end, whose sides are at these tangents.
fn projection([left, right, up, down]: [f32; 4]) -> Mat4 {
    let (wide, high) = (right - left, up - down);
    Mat4::from_cols_array(&[
        2.0 / wide,
        0.0,
        0.0,
        0.0,
        0.0,
        2.0 / high,
        0.0,
        0.0,
        (right + left) / wide,
        (up + down) / high,
        -1.0,
        -1.0,
        0.0,
        0.0,
        -NEAR_M,
        0.0,
    ])
}

impl Mark {
    /// Where it lies.
    pub fn at(&self) -> Vec3 {
        let (east, north) = self.bearing_deg.to_radians().sin_cos();
        let metres = self.metres;
        Vec3::new(
            (east * metres) as f32,
            -self.below_m as f32,
            (-north * metres) as f32,
        )
    }

    /// The angle between it and where one looks (degrees).
    fn off(&self, head: Head) -> f64 {
        let (east, north) = head.bearing_deg.to_radians().sin_cos();
        let (up, level) = head.pitch_deg.to_radians().sin_cos();
        let way = glam::DVec3::new(east * level, up, -north * level);
        let at = self.at().as_dvec3().normalize_or_zero();
        way.dot(at).clamp(-1.0, 1.0).acos().to_degrees()
    }
}

/// Finds out where the wearer wants to go.
#[derive(Debug, Default)]
pub struct Choice {
    /// The mark meant, by its number, and how much of the long look is over (0 to 1).
    pub meant: Option<(usize, f32)>,
    pressed: bool,
    turned: bool,
}

impl Choice {
    /// `secs` later: the wearer looks as `head` says, points as `hand` (when a controller
    /// is there) and holds its button (`pressed`). The mark chosen, if one is now.
    pub fn next(
        &mut self,
        marks: &[Mark],
        head: Head,
        hand: Option<Head>,
        pressed: bool,
        secs: f64,
    ) -> Option<usize> {
        let clicked = pressed && !self.pressed;
        self.pressed = pressed;
        let nearest = |way: Head| {
            (marks.iter().enumerate())
                .map(|(index, mark)| (index, mark, mark.off(way)))
                .min_by(|a, b| a.2.total_cmp(&b.2))
        };
        if let Some(hand) = hand {
            let aside = |mark: &Mark| {
                let turn = mark.bearing_deg - hand.bearing_deg;
                ((turn + 180.0).rem_euclid(360.0) - 180.0).abs()
            };
            let pointed = nearest(hand).filter(|(_, mark, _)| aside(mark) <= POINTED_WITHIN_DEG);
            let pointed = pointed.map(|(index, ..)| index);
            self.meant = pointed.map(|index| (index, 0.0));
            return pointed.filter(|_| clicked);
        }
        let looked = nearest(head).filter(|(.., off)| *off <= MEANT_WITHIN_DEG);
        let Some((index, ..)) = looked else {
            self.meant = None;
            return None;
        };
        let before =
            (self.meant).map_or(0.0, |(meant, gone)| if meant == index { gone } else { 0.0 });
        let gone = before + (secs / MEANT_AFTER_S) as f32;
        let chosen = gone >= 1.0;
        // Going on from there takes another long look.
        self.meant = (!chosen).then_some((index, gone));
        chosen.then_some(index)
    }

    /// How far to turn when the stick leans so far to the right (-1 to 1), in degrees.
    pub fn turn(&mut self, stick: f32) -> f64 {
        if stick.abs() < TURN_AGAIN_BELOW {
            self.turned = false;
        }
        if self.turned || stick.abs() < TURN_FROM {
            return 0.0;
        }
        self.turned = true;
        TURN_DEG * f64::from(stick.signum())
    }

    /// Another picture came: nothing is meant yet, and a held button does not count again.
    pub fn begin_again(&mut self) {
        self.meant = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: Eye = Eye {
        at: Vec3::ZERO,
        turned: Quat::IDENTITY,
        sees: [-1.0, 1.0, 1.0, -1.0],
    };

    fn mark(bearing_deg: f64) -> Mark {
        Mark {
            bearing_deg,
            metres: 5.0,
            below_m: 2.5,
        }
    }

    fn shown(stand: &Stand, eye: &Eye, at: Vec3) -> glam::Vec2 {
        let clip = stand.seen_by(eye) * at.extend(1.0);
        assert!(clip.w > 0.0, "behind: {clip}");
        glam::vec2(clip.x, clip.y) / clip.w
    }

    #[test]
    fn north_is_ahead_east_to_the_right_and_the_ground_below() {
        let stand = Stand::default();
        assert_eq!(
            shown(&stand, &EYE, Vec3::new(0.0, 0.0, -10.0)),
            glam::Vec2::ZERO
        );
        let east_and_down = shown(&stand, &EYE, Vec3::new(5.0, -2.0, -10.0));
        assert!((east_and_down - glam::vec2(0.5, -0.2)).length() < 1e-6);
        // An eye that sees farther to the right has what is ahead left of its middle.
        let eye = Eye {
            sees: [-0.5, 1.0, 1.0, -1.0],
            ..EYE
        };
        assert!(shown(&stand, &eye, Vec3::new(0.0, 0.0, -10.0)).x < -0.3);
    }

    #[test]
    fn what_is_near_moves_against_the_eye() {
        let at = Vec3::new(0.0, 0.0, -2.0);
        let right_eye = Eye {
            at: Vec3::new(0.03, 0.0, 0.0),
            ..EYE
        };
        assert!(shown(&Stand::default(), &right_eye, at).x < 0.0);
    }

    #[test]
    fn it_begins_with_the_bearing_asked_for_straight_ahead() {
        // Wherever the wearer sits and looks in the room.
        let turned = Quat::from_rotation_y(0.7) * Quat::from_rotation_x(-0.2);
        let at = Vec3::new(1.0, 1.6, -0.5);
        let stand = Stand::facing(at, turned, 90.0);
        let head = stand.head(turned);
        assert!((head.bearing_deg - 90.0).abs() < 1e-3 && head.pitch_deg < -10.0);
        let eye = Eye { at, turned, ..EYE };
        let east = shown(&stand, &eye, Vec3::new(10.0, 0.0, 0.0));
        assert!(east.x.abs() < 1e-4 && east.y > 0.0, "{east}");
        // A turn to the right brings what lies to the right ahead.
        let turned_on = Stand {
            ahead_deg: stand.ahead_deg + 30.0,
            ..stand
        };
        assert!((turned_on.head(turned).bearing_deg - 120.0).abs() < 1e-3);
    }

    #[test]
    fn a_hand_points_at_the_spot_on_the_ground_its_beam_meets() {
        let stand = Stand::default();
        // Held low and to the right, it points down and ahead.
        let at = Vec3::new(1.0, -0.5, 0.0);
        let turned = Quat::from_rotation_x(-45_f32.to_radians());
        let pointed = stand.pointed(at, turned, 2.5);
        // Two metres down is two metres ahead: one to the right of the middle.
        assert!((pointed.bearing_deg - (1.0_f64 / 2.0).atan().to_degrees()).abs() < 1e-3);
        assert!(pointed.pitch_deg < -45.0);
        assert!(stand.pointed(at, Quat::IDENTITY, 2.5).bearing_deg.abs() < 1e-3);
    }

    #[test]
    fn a_long_look_at_a_mark_chooses_it() {
        let marks = [mark(0.0), mark(180.0)];
        let down = -(2.5_f64 / 5.0).atan().to_degrees();
        let at_first = Head {
            bearing_deg: 359.0,
            pitch_deg: down,
        };
        let aside = Head {
            bearing_deg: 60.0,
            ..at_first
        };
        let mut choice = Choice::default();
        for _ in 0..15 {
            assert_eq!(choice.next(&marks, at_first, None, false, 0.1), None);
        }
        assert!(choice.meant.unwrap().1 > 0.9);
        // Looking away begins anew.
        assert_eq!(choice.next(&marks, aside, None, false, 0.1), None);
        assert_eq!(choice.meant, None);
        let after: Vec<_> = (0..17)
            .map(|_| choice.next(&marks, at_first, None, false, 0.1))
            .collect();
        assert_eq!(after.iter().flatten().collect::<Vec<_>>(), [&0]);
    }

    #[test]
    fn a_button_goes_where_the_hand_points_once() {
        let marks = [mark(0.0), mark(180.0)];
        let way = |bearing_deg| Head {
            bearing_deg,
            pitch_deg: 0.0,
        };
        let mut choice = Choice::default();
        let hand = Some(way(170.0));
        // With a hand there, looking alone goes nowhere.
        assert_eq!(choice.next(&marks, way(0.0), hand, false, 9.0), None);
        assert_eq!(choice.meant, Some((1, 0.0)));
        assert_eq!(choice.next(&marks, way(0.0), hand, true, 0.1), Some(1));
        assert_eq!(choice.next(&marks, way(0.0), hand, true, 0.1), None);
        assert_eq!(choice.next(&marks, way(0.0), hand, false, 0.1), None);
        // No way leads about there.
        assert_eq!(
            choice.next(&marks, way(0.0), Some(way(90.0)), true, 0.1),
            None
        );
    }

    #[test]
    fn the_stick_turns_once_until_it_comes_back() {
        let mut choice = Choice::default();
        let turns = [0.0, 0.8, 1.0, 0.6, 0.8, 0.1, -0.9].map(|stick| choice.turn(stick));
        assert_eq!(turns, [0.0, 30.0, 0.0, 0.0, 0.0, 0.0, -30.0]);
    }
}
