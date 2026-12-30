//! Looking around with the phone in hand: the eye stands still over one spot, and the
//! view goes where the back of the phone points: north when it points north, and as
//! far up or down as it is held, from straight down to the zenith. Tilted sideways, the
//! phone turns about the picture: the horizon stays level.
use crate::Globe;
use emath::{Vec2, vec2};
use globecraft_core::camera::{Cam, StandingEye};
use globecraft_core::earth_model::EarthModel;
use globecraft_core::math::wrap_lon;
use std::time::{Duration, Instant};

/// The view swings from where it looked to where the phone points in this time.
const SWING_SECS: f64 = 0.6;
/// A hand holding still trembles by less than this; after `STILL` the view rests, so
/// that its sharp frame can come.
const TREMBLE_DEG: f64 = 0.2;
const STILL: Duration = Duration::from_millis(400);
/// Looking around over, the view turns level again: this much nearer in this time.
const LEVEL_E_FOLD_SECS: f64 = 0.1;
const LEVEL_DEG: f64 = 0.05;
/// The eye keeps this far over the ground below it; who walks stands on it.
const CLEARANCE_KM: f64 = 0.01;
const WALKER_CLEARANCE_KM: f64 = 0.0015;

/// How the phone is held, degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Held {
    /// The bearing its back points to.
    pub heading: f64,
    /// 0 with its back to the ground, 90 to the horizon, 180 to the sky.
    pub pitch: f64,
    /// Tilted sideways, its right side down positive.
    pub roll: f64,
}

/// Where the eye stands, and how the phone was held as it began.
pub(crate) struct Look {
    pub(crate) eye: StandingEye,
    /// How far to the right of the phone the view looked as it began.
    aside_deg: f64,
    from_pitch_deg: f64,
    from_roll_deg: f64,
    began: Instant,
    /// How the phone was last held for longer than a tremble, and since when.
    pub(crate) held: Held,
    held_since: Instant,
    /// A finger moved the globe: the eye is found again.
    pub(crate) moved: bool,
}

impl Look {
    fn new(
        (eye, from_pitch_deg): (StandingEye, f64),
        from_roll_deg: f64,
        to: Held,
        now: Instant,
    ) -> Self {
        Self {
            aside_deg: wrap_lon(eye.bearing() - to.heading),
            eye,
            from_pitch_deg,
            from_roll_deg,
            began: now,
            held: to,
            held_since: now,
            moved: false,
        }
    }

    /// Looking `to` from the first, without a swing there.
    pub(crate) fn at_rest(eye: StandingEye, to: Held, now: Instant) -> Self {
        let swung = now.checked_sub(Duration::from_secs_f64(SWING_SECS));
        Self::new((eye, to.pitch), to.roll, to, swung.unwrap_or(now))
    }

    /// How the phone is held, without the tremble of a hand that holds it still.
    fn steady(&mut self, to: Held, now: Instant) -> Held {
        let turned = wrap_lon(to.heading - self.held.heading).hypot(to.pitch - self.held.pitch);
        if turned.hypot(wrap_lon(to.roll - self.held.roll)) > TREMBLE_DEG {
            self.held = to;
            self.held_since = now;
        }
        if now.duration_since(self.held_since) > STILL {
            self.held
        } else {
            to
        }
    }

    /// The view and its roll.
    fn view(&self, to: Held, now: Instant) -> (Cam, f64) {
        let gone = (now.duration_since(self.began).as_secs_f64() / SWING_SECS).min(1.0);
        let gone = gone * gone * (3.0 - 2.0 * gone);
        let pitch = self.from_pitch_deg + (to.pitch - self.from_pitch_deg) * gone;
        let roll = self.from_roll_deg + wrap_lon(to.roll - self.from_roll_deg) * gone;
        let bearing = to.heading + self.aside_deg * (1.0 - gone);
        let turn = bearing - self.eye.bearing();
        let cam = self.eye.view(turn, pitch, EarthModel::default());
        (cam, wrap_lon(roll))
    }
}

impl Globe {
    /// Looks where the phone points: to the bearing `heading_deg`, as far up as
    /// `pitch_deg` (0: its back faces the ground, 90: the horizon, 180: the sky) and
    /// `roll_deg` as it is tilted sideways (right side down positive). A flight, a tour
    /// or a followed craft goes first.
    pub fn look_around(&mut self, heading_deg: f64, pitch_deg: f64, roll_deg: f64) {
        if !(heading_deg.is_finite() && pitch_deg.is_finite() && roll_deg.is_finite()) {
            return;
        }
        if self.flight.is_some() || self.tour.is_some() || self.following.is_some() {
            self.looking = None;
            return;
        }
        let now = Instant::now();
        let to = Held {
            heading: heading_deg,
            pitch: pitch_deg.clamp(0.0, 180.0),
            roll: wrap_lon(roll_deg),
        };
        let standing = self.looking.take().filter(|look| !look.moved);
        let mut look = standing.unwrap_or_else(|| {
            let under = |lat, lon| self.ground_under(lat, lon);
            let eye = StandingEye::of(&self.cam, self.ground.km, EarthModel::default(), under);
            Look::new(eye, self.roll_deg, to, now)
        });
        self.stand_by_phone(now);
        self.keep_eye_over_ground(&mut look);
        let to = look.steady(to, now);
        self.show_look(look, to, now);
    }

    /// Finer relief may rise over the eye.
    pub(crate) fn keep_eye_over_ground(&self, look: &mut Look) {
        let (lat, lon) = look.eye.place();
        let clearance_km = if self.walks() {
            WALKER_CLEARANCE_KM
        } else {
            CLEARANCE_KM
        };
        if let Some(km) = self.ground_under(lat, lon) {
            look.eye.keep_over(km, clearance_km);
        }
    }

    pub(crate) fn show_look(&mut self, look: Look, to: Held, now: Instant) {
        let ((cam, roll), ground_km) = (look.view(to, now), look.eye.ground_km());
        self.looking = Some(look);
        if cam != self.cam || roll != self.roll_deg || ground_km != self.ground.km {
            self.cam = cam;
            self.roll_deg = roll;
            self.ground.km = ground_km;
            self.last_gesture = Some(now);
            self.changed = true;
        }
    }

    /// Nobody looks around any more, but the view is not level yet.
    pub(crate) fn levelling(&self) -> bool {
        self.looking.is_none() && self.roll_deg != 0.0
    }

    /// Turns the view level again once nobody looks around.
    pub(crate) fn level_out(&mut self, dt: f64) {
        if self.levelling() {
            self.roll_deg *= (-dt / LEVEL_E_FOLD_SECS).exp();
            if self.roll_deg.abs() < LEVEL_DEG {
                self.roll_deg = 0.0;
            }
            self.last_gesture = Some(Instant::now());
            self.changed = true;
        }
    }

    /// A way across the screen as it runs across the level view: a finger on a phone
    /// tilted sideways drags the ground its own way.
    pub(crate) fn levelled(&self, across: Vec2) -> Vec2 {
        let (sin, cos) = (self.roll_deg.to_radians() as f32).sin_cos();
        vec2(
            across.x * cos - across.y * sin,
            across.x * sin + across.y * cos,
        )
    }

    /// The phone is put down: the view stays as it is, but level.
    /// Where a place is stood on, the finger turns it on.
    pub fn stop_looking(&mut self) {
        if !self.stands() {
            self.looking = None;
        } else if let Some(look) = &mut self.looking {
            // Level again.
            look.held.roll = 0.0;
        }
    }

    /// Ends looking around: the place the eye stood over and its height (km).
    pub(crate) fn take_stand(&mut self) -> Option<(f64, f64, f64)> {
        let look = self.looking.take().filter(|look| !look.moved)?;
        let (lat, lon) = look.eye.place();
        Some((lat, lon, look.eye.height_km()))
    }

    /// While looking around, how high the eye stands over the ground (km): what it
    /// looks at may be far off.
    pub fn looking_from_km(&self) -> Option<f64> {
        self.looking.as_ref().map(|look| look.eye.height_km())
    }

    /// Lifts or lowers the eye while looking around; false when nobody does.
    pub(crate) fn lift_look(&mut self, km: f64) -> bool {
        let Some(mut look) = self.looking.take().filter(|look| !look.moved) else {
            return false;
        };
        look.eye.set_height_km(km);
        let to = look.held;
        self.show_look(look, to, Instant::now());
        true
    }

    /// The relief's height (km, as drawn) at a place, once loaded.
    pub(crate) fn ground_under(&self, lat: f64, lon: f64) -> Option<f64> {
        const ZOOM: u8 = 14;
        if !self.layers.relief {
            return Some(0.0);
        }
        self.cache
            .elevation_m(lat, lon, ZOOM)
            .map(|metres| f64::from(metres) / 1_000.0 * f64::from(self.exaggeration))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(heading: f64, pitch: f64, roll: f64) -> Held {
        Held {
            heading,
            pitch,
            roll,
        }
    }

    fn look(tilt: f64, to: Held, now: Instant) -> Look {
        let cam = Cam {
            lat: 47.0,
            lon: 11.0,
            heading: 0.0,
            alt: 2.0,
            tilt,
            look_up: 0.0,
        };
        let eye = StandingEye::of(&cam, 0.0, EarthModel::default(), |_, _| None);
        Look::new(eye, 0.0, to, now)
    }

    #[test]
    fn the_view_swings_to_where_the_phone_points() {
        let now = Instant::now();
        let to = held(300.0, 80.0, -30.0);
        let look = look(20.0, to, now);
        let at = |ms| look.view(to, now + Duration::from_millis(ms));
        let pitch = |ms| at(ms).0.view_tilt();
        assert!(at(0).1 == 0.0 && (at(300).1 + 15.0).abs() < 1e-9 && at(600).1 == -30.0);
        assert!((pitch(0) - 20.0).abs() < 0.1);
        assert!((pitch(300) - 50.0).abs() < 0.1);
        assert!((pitch(600) - 80.0).abs() < 0.1 && (pitch(5_000) - 80.0).abs() < 0.1);
        // It looked north; the phone points west-north-west: the short way round.
        assert!(at(0).0.heading.abs() < 0.1 && (at(300).0.heading + 30.0).abs() < 0.1);
        assert!((at(600).0.heading + 60.0).abs() < 0.1);
        // Turned on by a quarter, held level.
        let (cam, _) = look.view(held(390.0, 90.0, 0.0), now + Duration::from_secs(1));
        assert!((cam.heading - 30.0).abs() < 0.1, "{}", cam.heading);
    }

    #[test]
    fn a_hand_that_holds_still_lets_the_view_rest() {
        let now = Instant::now();
        let mut look = look(0.0, held(0.0, 60.0, 10.0), now);
        let at = |ms| now + Duration::from_millis(ms);
        assert_eq!(
            look.steady(held(0.05, 60.1, 10.0), at(100)),
            held(0.05, 60.1, 10.0)
        );
        assert_eq!(
            look.steady(held(0.1, 60.05, 10.0), at(500)),
            held(0.0, 60.0, 10.0)
        );
        // Moved on, it follows at once and as finely as it is told.
        assert_eq!(
            look.steady(held(0.4, 60.0, 10.0), at(520)),
            held(0.4, 60.0, 10.0)
        );
        assert_eq!(
            look.steady(held(0.45, 60.0, 10.0), at(540)),
            held(0.45, 60.0, 10.0)
        );
        // Tilting it sideways alone moves it on, too.
        let tilted = held(0.45, 60.0, 10.5);
        assert_eq!(look.steady(tilted, at(2_000)), tilted);
    }
}
