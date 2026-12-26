//! Looking up from a place: where the directions of the sky land on the screen, and how
//! the view goes along as the sky turns. For frontends that draw [`crate::night_sky`].
use crate::night_sky::Direction;
use emath::{Pos2, Rect, Vec2};
use glam::{DMat3, DVec3};

/// How fast the sky turns, degrees a second.
pub const TURNS_DEG_PER_SEC: f64 = 360.0 / 86_164.090_5;
/// The view up and down, and how wide it may be, degrees.
const MOST_UP_DEG: f64 = 89.5;
pub const FIELD_DEG: std::ops::RangeInclusive<f64> = 0.015..=110.0;
/// At a wider view than this things look no larger than they are.
const TRUE_FIELD_DEG: f64 = 50.0;
/// A glass gathers more light the more it enlarges: this many magnitudes at most.
const MOST_GAIN: f64 = 9.0;
/// Behind the watcher, and too far aside to lie flat, nothing is drawn.
const LEAST_AHEAD: f64 = 0.12;

/// A direction as a vector: east, north and up.
pub fn vector(at: Direction) -> DVec3 {
    let (sin_up, cos_up) = f64::from(at.up).to_radians().sin_cos();
    let (east, north) = f64::from(at.bearing).to_radians().sin_cos();
    DVec3::new(cos_up * east, cos_up * north, sin_up)
}

/// The bearing and height of a vector, degrees.
pub fn angles(vector: DVec3) -> (f64, f64) {
    let bearing = vector.x.atan2(vector.y).to_degrees().rem_euclid(360.0);
    let up = vector.z.atan2(vector.x.hypot(vector.y)).to_degrees();
    (bearing, up)
}

/// Turns what was seen at a latitude `lat` as the sky turns it in `seconds`.
pub fn turned(lat: f64, seconds: f64) -> DMat3 {
    let (sin, cos) = lat.to_radians().sin_cos();
    // About the pole, as high in the north as the latitude.
    DMat3::from_axis_angle(
        DVec3::new(0.0, cos, sin),
        -(seconds * TURNS_DEG_PER_SEC).to_radians(),
    )
}

/// Where one looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub bearing: f64,
    pub up: f64,
    /// From the top of the view to its bottom, degrees.
    pub field: f64,
}

impl Look {
    /// How many times larger than they are things look.
    pub fn larger(&self) -> f64 {
        TRUE_FIELD_DEG / self.field
    }

    /// What a glass that enlarges so much adds, magnitudes.
    pub fn gain(&self) -> f64 {
        if self.larger() <= 1.0 {
            return 0.0;
        }
        (5.0 * self.larger().log10()).min(MOST_GAIN)
    }

    /// Kept within what can be looked at.
    #[must_use]
    pub fn within(self) -> Self {
        Self {
            bearing: self.bearing.rem_euclid(360.0),
            up: self.up.clamp(-MOST_UP_DEG, MOST_UP_DEG),
            field: self.field.clamp(*FIELD_DEG.start(), *FIELD_DEG.end()),
        }
    }

    /// Goes along with the sky for `seconds`.
    #[must_use]
    pub fn along(self, lat: f64, seconds: f64) -> Self {
        let (bearing, up) = angles(turned(lat, seconds) * self.vector());
        Self {
            bearing,
            up,
            ..self
        }
        .within()
    }

    pub fn vector(&self) -> DVec3 {
        let (sin_up, cos_up) = self.up.to_radians().sin_cos();
        let (east, north) = self.bearing.to_radians().sin_cos();
        DVec3::new(cos_up * east, cos_up * north, sin_up)
    }
}

/// The view as it lies on the screen.
#[derive(Clone, Copy, Debug)]
pub struct SkyView {
    right: DVec3,
    down: DVec3,
    ahead: DVec3,
    middle: Pos2,
    /// Points a radian takes in the middle.
    pub focal: f64,
    /// From the middle to the corner.
    pub reach: f32,
}

impl SkyView {
    pub fn new(look: Look, rect: Rect) -> Self {
        let (sin_up, cos_up) = look.up.to_radians().sin_cos();
        let (sin, cos) = look.bearing.to_radians().sin_cos();
        Self {
            right: DVec3::new(cos, -sin, 0.0),
            down: DVec3::new(sin * sin_up, cos * sin_up, -cos_up),
            ahead: look.vector(),
            middle: rect.center(),
            focal: f64::from(rect.height()) / 2.0 / (look.field / 2.0).to_radians().tan(),
            reach: rect.size().length() / 2.0,
        }
    }

    /// The same view for things reckoned some time ago: `turned` tells how the sky has
    /// turned since.
    #[must_use]
    pub fn for_sky(self, turned: DMat3) -> Self {
        let back = turned.transpose();
        Self {
            right: back * self.right,
            down: back * self.down,
            ahead: back * self.ahead,
            ..self
        }
    }

    pub fn points_per_degree(&self) -> f64 {
        self.focal.to_radians()
    }

    /// Where a direction lands, on the screen or beside it; none behind.
    pub fn find(&self, vector: DVec3) -> Option<Pos2> {
        let deep = vector.dot(self.ahead);
        if deep < LEAST_AHEAD {
            return None;
        }
        let scale = self.focal / deep;
        Some(
            self.middle
                + Vec2::new(
                    (vector.dot(self.right) * scale) as f32,
                    (vector.dot(self.down) * scale) as f32,
                ),
        )
    }

    /// The same for a corner of something flat with another corner at `other`: one behind
    /// gives the point towards the other as far aside as things are drawn, and how far
    /// along that is.
    pub fn find_towards(&self, corner: DVec3, other: DVec3) -> Option<(Pos2, f32)> {
        if let Some(at) = self.find(corner) {
            return Some((at, 0.0));
        }
        // A hair further, or rounding would put it behind again.
        let least = LEAST_AHEAD * 1.001;
        let (from, to) = (corner.dot(self.ahead), other.dot(self.ahead));
        if to <= least {
            return None;
        }
        let along = (least - from) / (to - from);
        let at = self.find(corner + (other - corner) * along)?;
        Some((at, along as f32))
    }

    /// The same, only where it shows or nearly (`beside`: this many points off).
    pub fn see(&self, vector: DVec3, beside: f32) -> Option<Pos2> {
        self.find(vector).filter(|at| {
            let off = *at - self.middle;
            off.x.abs().max(off.y.abs()) < self.reach + beside
        })
    }

    /// What shows of the straight way across the sky from one direction to another (or
    /// nearly, `beside` points off), however far off its ends are. Before that it is
    /// drawn `short` of its ends, but by no more than a quarter of it each.
    pub fn way(&self, from: DVec3, to: DVec3, beside: f32, short: f32) -> Option<[Pos2; 2]> {
        // As near to straight aside as a way is followed.
        const LEAST: f64 = 0.02;
        let own = |at: DVec3| DVec3::new(at.dot(self.right), at.dot(self.down), at.dot(self.ahead));
        let (from, to) = (own(from), own(to));
        if from.z < LEAST && to.z < LEAST {
            return None;
        }
        let ahead = |at: DVec3, other: DVec3| {
            if at.z >= LEAST {
                return at;
            }
            at + (other - at) * ((LEAST - at.z) / (other.z - at.z))
        };
        let flat = |at: DVec3| at.truncate() * (self.focal / at.z);
        let (a, b) = (flat(ahead(from, to)), flat(ahead(to, from)));
        let step = (b - a) * (f64::from(short) / (b - a).length().max(1e-9)).min(0.25);
        let (a, b) = (a + step, b - step);
        // The part inside the square about the view.
        let most = f64::from(self.reach + beside);
        let (mut first, mut last) = (0.0_f64, 1.0_f64);
        for (at, by) in [(a.x, b.x - a.x), (a.y, b.y - a.y)] {
            if by.abs() < 1e-9 {
                if at.abs() > most {
                    return None;
                }
                continue;
            }
            let (one, other) = ((-most - at) / by, (most - at) / by);
            first = first.max(one.min(other));
            last = last.min(one.max(other));
        }
        let on = |share: f64| {
            let at = a + (b - a) * share;
            self.middle + Vec2::new(at.x as f32, at.y as f32)
        };
        (first < last).then(|| [on(first), on(last)])
    }

    /// The direction a point of the screen shows.
    pub fn direction(&self, at: Pos2) -> DVec3 {
        let off = at - self.middle;
        (self.ahead * self.focal + self.right * f64::from(off.x) + self.down * f64::from(off.y))
            .normalize()
    }

    /// Which way to go on the screen for something beside it or behind: a unit vector.
    pub fn towards(&self, vector: DVec3) -> Vec2 {
        let way = Vec2::new(vector.dot(self.right) as f32, vector.dot(self.down) as f32);
        if way.length() < 1e-4 {
            return Vec2::X;
        }
        way.normalized()
    }

    /// The angle on the screen of what is `north` of `at`: clockwise from up, radians.
    pub fn north_of(&self, at: DVec3, north: DVec3) -> f32 {
        let (Some(at), Some(north)) = (self.find(at), self.find(north)) else {
            return 0.0;
        };
        let way = north - at;
        way.x.atan2(-way.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: Rect = Rect {
        min: Pos2::ZERO,
        max: Pos2::new(1_000.0, 800.0),
    };

    fn at(bearing: f32, up: f32) -> DVec3 {
        vector(Direction { bearing, up })
    }

    #[test]
    fn what_is_looked_at_is_in_the_middle_and_the_rest_the_right_way_round() {
        let look = Look {
            bearing: 180.0,
            up: 40.0,
            field: 60.0,
        };
        let view = SkyView::new(look, RECT);
        let middle = view.find(at(180.0, 40.0)).unwrap();
        assert!((middle - RECT.center()).length() < 0.01, "{middle:?}");
        // Looking south the west is to the right, and higher is above.
        assert!(view.find(at(200.0, 40.0)).unwrap().x > 500.0);
        assert!(view.find(at(180.0, 60.0)).unwrap().y < 400.0);
        // The top of the view is half its field above its middle.
        assert!(view.find(at(180.0, 70.0)).unwrap().y.abs() < 0.1);
        assert_eq!(view.find(at(0.0, -40.0)), None);
        // And back.
        let (bearing, up) = angles(view.direction(Pos2::new(700.0, 200.0)));
        let there = view.find(at(bearing as f32, up as f32)).unwrap();
        assert!(
            (there - Pos2::new(700.0, 200.0)).length() < 0.05,
            "{there:?}"
        );
    }

    #[test]
    fn the_sky_turns_about_the_pole_and_a_view_goes_along() {
        // In the south stars go to the west, and the pole stays.
        let later = turned(50.0, 3_600.0);
        let (bearing, _) = angles(later * at(180.0, 40.0));
        assert!((190.0..205.0).contains(&bearing), "{bearing}");
        assert!((later * at(0.0, 50.0)).angle_between(at(0.0, 50.0)) < 1e-6);
        // Reckoned an hour ago and drawn turned, it lands where it now is.
        let look = Look {
            bearing: 180.0,
            up: 40.0,
            field: 60.0,
        };
        let star = at(170.0, 45.0);
        let now = SkyView::new(look, RECT);
        let (drawn, is) = (now.for_sky(later).find(star), now.find(later * star));
        assert!((drawn.unwrap() - is.unwrap()).length() < 0.01);
        // A view that goes along keeps it where it was.
        let along = SkyView::new(look.along(50.0, 3_600.0), RECT).for_sky(later);
        let (was, still) = (now.find(at(180.0, 40.0)), along.find(at(180.0, 40.0)));
        assert!((was.unwrap() - still.unwrap()).length() < 0.05);
    }

    #[test]
    fn a_corner_behind_is_cut_off_where_things_end() {
        let look = Look {
            bearing: 0.0,
            up: 0.0,
            field: 110.0,
        };
        let view = SkyView::new(look, RECT);
        let (seen, behind) = (at(10.0, -30.0), at(100.0, -30.0));
        assert_eq!(view.find(behind), None);
        let (cut, along) = view.find_towards(behind, seen).unwrap();
        assert!((0.0..1.0).contains(&along), "{along}");
        // Off the screen, on the right.
        assert!(cut.x > RECT.max.x && cut.y > RECT.center().y, "{cut:?}");
        assert_eq!(
            view.find_towards(seen, behind),
            Some((view.find(seen).unwrap(), 0.0))
        );
        assert_eq!(view.find_towards(behind, at(180.0, 0.0)), None);
    }

    #[test]
    fn a_way_shows_though_both_its_ends_are_far_off() {
        let look = |field: f64| Look {
            bearing: 180.0,
            up: 40.0,
            field,
        };
        // Drawn near, half way between two stars ten degrees apart.
        let (from, to) = (at(174.0, 38.0), at(186.0, 42.0));
        let middle = ((from + to) / 2.0).normalize();
        let (bearing, up) = angles(middle);
        let near = SkyView::new(
            Look {
                bearing,
                up,
                field: 1.0,
            },
            RECT,
        );
        assert!(near.see(from, 60.0).is_none() && near.see(to, 60.0).is_none());
        let [a, b] = near.way(from, to, 60.0, 5.0).unwrap();
        // It goes through the middle of the view, from edge to edge.
        assert!(((a + b.to_vec2()).to_vec2() / 2.0 - RECT.center().to_vec2()).length() < 1.0);
        assert!((a - b).length() > 1_300.0 && (a - b).length() < 2_200.0);
        // Seen whole it goes from star to star, a little short of them.
        let wide = SkyView::new(look(60.0), RECT);
        let [a, b] = wide.way(from, to, 60.0, 5.0).unwrap();
        for (end, star) in [(a, from), (b, to)] {
            let off = (end - wide.find(star).unwrap()).length();
            assert!((off - 5.0).abs() < 0.01, "{off}");
        }
        // One that passes beside the view, and one behind, do not show.
        assert!(
            near.way(at(174.0, 45.0), at(186.0, 49.0), 60.0, 0.0)
                .is_none()
        );
        assert!(
            wide.way(at(0.0, 10.0), at(10.0, -20.0), 60.0, 0.0)
                .is_none()
        );
        // One that begins behind the watcher shows where it comes into view.
        assert!(
            wide.way(at(180.0, 40.0), at(300.0, 10.0), 0.0, 0.0)
                .is_some()
        );
    }

    #[test]
    fn a_narrow_view_gathers_light_as_a_glass_does() {
        let with = |field: f64| Look {
            bearing: 0.0,
            up: 45.0,
            field,
        };
        assert_eq!(with(60.0).gain(), 0.0);
        assert!((with(5.0).gain() - 5.0).abs() < 1e-9);
        assert_eq!(with(0.1).gain(), MOST_GAIN);
    }
}
