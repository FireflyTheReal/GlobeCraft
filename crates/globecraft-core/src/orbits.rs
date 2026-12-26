//! The ways of planets, asteroids and comets round the Sun, as the conics they are now.
//!
//! Places are in au from the Sun on the axes of the ecliptic of J2000; days are counted
//! from J2000 (TT).
use crate::time::DAY_SECS;
use glam::{DMat3, DVec3};
use std::f64::consts::{PI, TAU};

/// The Sun's pull, au³ a day² (Gauss's constant squared).
const SUN_PULL: f64 = 0.017_202_098_95 * 0.017_202_098_95;
/// The Earth's and the Moon's together, au³ a day².
const EARTH_AND_MOON_PULL: f64 = 8.997_011_39e-10;
/// The Earth's equator leans this much from its way round the Sun, radians (J2000).
const OBLIQUITY: f64 = 0.409_092_804_222_329;

/// The turn from the celestial (J2000 equator) axes to those of the ecliptic.
pub fn ecliptic_from_celestial() -> DMat3 {
    DMat3::from_rotation_x(-OBLIQUITY)
}

/// Days from J2000 (TT) of a moment, and back.
pub fn day_of_unix(unix: f64) -> f64 {
    (unix + TT_AHEAD_SECS - J2000_UNIX) / DAY_SECS
}

pub fn unix_of_day(day: f64) -> f64 {
    day * DAY_SECS + J2000_UNIX - TT_AHEAD_SECS
}

/// J2000 as if it were UTC.
const J2000_UNIX: f64 = 946_728_000.0;
/// TT is ahead of UTC by this much since 2017.
const TT_AHEAD_SECS: f64 = 69.184;

/// An orbit: an ellipse, a parabola or a hyperbola.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Conic {
    /// The nearest it comes to the Sun, au.
    pub perihelion_au: f64,
    pub eccentricity: f64,
    /// When it is there.
    pub perihelion_day: f64,
    /// The turn from the orbit's own axes: x to the perihelion, z the way it is gone round.
    turned: DMat3,
    pull: f64,
}

impl Conic {
    /// From an orbit's elements: the angles in degrees.
    pub fn new(
        perihelion_au: f64,
        eccentricity: f64,
        inclination: f64,
        node: f64,
        perihelion: f64,
        perihelion_day: f64,
    ) -> Self {
        Self {
            perihelion_au,
            eccentricity,
            perihelion_day,
            turned: DMat3::from_rotation_z(node.to_radians())
                * DMat3::from_rotation_x(inclination.to_radians())
                * DMat3::from_rotation_z(perihelion.to_radians()),
            pull: SUN_PULL,
        }
    }

    /// The orbit something is on that stands at `place` and goes `speed` (au a day).
    pub fn through(place: DVec3, speed: DVec3, day: f64) -> Self {
        Self::round(SUN_PULL, place, speed, day)
    }

    /// The same round the Earth, from its middle: the Moon's.
    pub fn round_the_earth(place: DVec3, speed: DVec3, day: f64) -> Self {
        Self::round(EARTH_AND_MOON_PULL, place, speed, day)
    }

    fn round(pull: f64, place: DVec3, speed: DVec3, day: f64) -> Self {
        let turns = place.cross(speed);
        let far = place.length();
        let towards = speed.cross(turns) / pull - place / far;
        let eccentricity = towards.length();
        let first = if eccentricity > 1e-9 {
            towards / eccentricity
        } else {
            place / far
        };
        let pole = turns.normalize();
        let turned = DMat3::from_cols(first, pole.cross(first), pole);
        let perihelion_au = turns.length_squared() / pull / (1.0 + eccentricity);
        let mut conic = Self {
            perihelion_au,
            eccentricity,
            perihelion_day: day,
            turned,
            pull,
        };
        // How long ago it was at its perihelion, by the way gone since.
        let own = turned.transpose() * place;
        let angle = own.y.atan2(own.x);
        conic.perihelion_day = day - conic.days_to(angle);
        conic
    }

    /// How large the ellipse is: half its length, au; infinite for the open ones.
    pub fn half_length_au(&self) -> f64 {
        if self.eccentricity < 1.0 {
            self.perihelion_au / (1.0 - self.eccentricity)
        } else {
            f64::INFINITY
        }
    }

    /// How long it goes round, days; none for what does not come back.
    pub fn period_days(&self) -> Option<f64> {
        let half = self.half_length_au();
        half.is_finite()
            .then(|| TAU * (half.powi(3) / self.pull).sqrt())
    }

    /// The farthest it goes, au.
    pub fn aphelion_au(&self) -> f64 {
        self.half_length_au() * (1.0 + self.eccentricity)
    }

    /// From the perihelion to a true anomaly (radians, −π to π), days; an ellipse only
    /// needs to be exact.
    fn days_to(&self, angle: f64) -> f64 {
        let e = self.eccentricity;
        let half = angle / 2.0;
        if e < 1.0 {
            let around = 2.0 * (((1.0 - e) / (1.0 + e)).sqrt() * half.tan()).atan();
            (around - e * around.sin()) * (self.half_length_au().powi(3) / self.pull).sqrt()
        } else {
            let a = self.perihelion_au / (e - 1.0).max(1e-9);
            let along = 2.0 * (((e - 1.0) / (e + 1.0)).sqrt() * half.tan()).atanh();
            (e * along.sinh() - along) * (a.powi(3) / self.pull).sqrt()
        }
    }

    /// Where it is on a day.
    pub fn position_au(&self, day: f64) -> DVec3 {
        let mut since = day - self.perihelion_day;
        if let Some(period) = self.period_days() {
            since -= period * (since / period).round();
        }
        let (q, e) = (self.perihelion_au, self.eccentricity);
        let alpha = (1.0 - e) / q;
        let goal = since.abs() * self.pull.sqrt();
        // Universal variables: one equation for all conics. From above, Newton's steps go
        // down to the answer without passing it.
        let mut s = goal / q;
        if alpha > 0.0 {
            s = s.min(PI / alpha.sqrt());
        }
        for _ in 0..40 {
            let (c2, c3) = stumpff(alpha * s * s);
            let reached = q * s + e * s.powi(3) * c3;
            let step = (reached - goal) / (q + e * s * s * c2);
            s -= step;
            if step.abs() < 1e-12 * (1.0 + s) {
                break;
            }
        }
        self.at(if since < 0.0 { -s } else { s })
    }

    fn at(&self, s: f64) -> DVec3 {
        let (q, e) = (self.perihelion_au, self.eccentricity);
        let alpha = (1.0 - e) / q;
        let (c2, c3) = stumpff(alpha * s * s);
        let x = q - s * s * c2;
        let y = (q * (1.0 + e)).sqrt() * (s - alpha * s.powi(3) * c3);
        self.turned * DVec3::new(x, y, 0.0)
    }

    /// Points along the orbit, `2 * count + 1` of them, close together round where it is
    /// on `day` and wide apart on the far side; the open ones to `far_au` from the Sun.
    pub fn line(&self, day: f64, count: usize, far_au: f64) -> Vec<DVec3> {
        let here = self.turned.transpose() * self.position_au(day);
        // The universal variable where it is, and how far the line goes to either side.
        let (q, e) = (self.perihelion_au, self.eccentricity);
        let alpha = (1.0 - e) / q;
        let now = if alpha > 1e-9 {
            let a = 1.0 / alpha;
            let cos = here.x / a + e;
            let sin = here.y / (a * (1.0 - e * e).max(0.0).sqrt());
            sin.atan2(cos) / alpha.sqrt()
        } else {
            // x = q − s² c2, which grows with s.
            let (mut low, mut high) = (0.0, 200.0);
            for _ in 0..60 {
                let middle = (low + high) / 2.0;
                let x = q - middle * middle * stumpff(alpha * middle * middle).0;
                if x > here.x {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            low.copysign(here.y)
        };
        let ends = if alpha > 1e-9 && self.aphelion_au() <= far_au {
            (now - PI / alpha.sqrt(), now + PI / alpha.sqrt())
        } else {
            let mut far = 0.1;
            while self.at(far).length() < far_au && far < 200.0 {
                far *= 1.05;
            }
            (-far.max(now.abs()), far.max(now.abs()))
        };
        let count = count as i32;
        let place = |index: i32| {
            let share = f64::from(index) / f64::from(count);
            let near = share.abs().powi(4) * 0.8 + share.abs() * 0.2;
            let end = if share < 0.0 { ends.0 } else { ends.1 };
            self.at(now + (end - now) * near)
        };
        (-count..=count).map(place).collect()
    }

    /// The angle its plane makes with the ecliptic, degrees.
    pub fn inclination_deg(&self) -> f64 {
        self.turned.z_axis.z.clamp(-1.0, 1.0).acos().to_degrees()
    }
}

/// Stumpff's c2 and c3.
fn stumpff(z: f64) -> (f64, f64) {
    if z.abs() < 1e-3 {
        return (
            1.0 / 2.0 - z / 24.0 + z * z / 720.0,
            1.0 / 6.0 - z / 120.0 + z * z / 5_040.0,
        );
    }
    let root = z.abs().sqrt();
    if z > 0.0 {
        ((1.0 - root.cos()) / z, (root - root.sin()) / (z * root))
    } else {
        ((1.0 - root.cosh()) / z, (root.sinh() - root) / (-z * root))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sort_of_orbit_goes_where_it_should() {
        // A circle of 1 au takes a year.
        let earth = Conic::new(1.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        assert!((earth.period_days().unwrap() - 365.2569).abs() < 1e-3);
        let quarter = earth.position_au(365.2569 / 4.0);
        assert!(quarter.distance(DVec3::Y) < 1e-4, "{quarter}");
        // The conics meet at the parabola: 1 au from the Sun at 90 degrees, 109.6 days
        // after the perihelion for q = 1 (Barker).
        for e in [0.999_999, 1.0, 1.000_001] {
            let there = Conic::new(1.0, e, 0.0, 0.0, 0.0, 0.0).position_au(109.615);
            assert!(
                there.distance(DVec3::new(0.0, 2.0, 0.0)) < 2e-3,
                "{e} {there}"
            );
        }
    }

    #[test]
    fn an_orbit_is_found_again_by_a_place_and_a_speed_on_it() {
        for (e, day) in [(0.2, 300.0), (0.9, -40.0), (1.4, 220.0)] {
            let orbit = Conic::new(0.9, e, 20.0, 80.0, 130.0, 12.0);
            let step = 1e-3;
            let speed =
                (orbit.position_au(day + step) - orbit.position_au(day - step)) / step / 2.0;
            let again = Conic::through(orbit.position_au(day), speed, day);
            assert!((again.eccentricity - e).abs() < 1e-5, "{again:?}");
            let (then, there) = (orbit.position_au(day + 90.0), again.position_au(day + 90.0));
            assert!(then.distance(there) < 1e-4, "{then} {there}");
            // Its line goes through where it is.
            let line = again.line(day, 60, 40.0);
            assert_eq!(line.len(), 121);
            assert!(
                line[60].distance(again.position_au(day)) < 1e-6,
                "{e}: {}",
                line[60]
            );
            if e < 1.0 {
                assert!(line[0].distance(line[120]) < 1e-6);
            }
        }
    }

    #[test]
    fn days_and_moments_go_both_ways() {
        assert!((day_of_unix(1_798_243_200.0) - 9_855.5).abs() < 1e-3);
        assert!((unix_of_day(day_of_unix(1.8e9)) - 1.8e9).abs() < 1e-3);
    }
}
