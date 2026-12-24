//! Looking around with the phone in hand: the eye stands still over one spot, and the
//! view goes where the back of the phone points: turned as far as the phone turned,
//! and as far up or down as it is held, from straight down to the zenith.
use crate::Globe;
use globecraft_core::camera::{Cam, StandingEye};
use globecraft_core::earth_model::EarthModel;
use std::time::{Duration, Instant};

/// The view swings from where it looked to where the phone points in this time.
const SWING_SECS: f64 = 0.6;
/// A hand holding still trembles by less than this; after `STILL` the view rests, so
/// that its sharp frame can come.
const TREMBLE_DEG: f64 = 0.2;
const STILL: Duration = Duration::from_millis(400);
/// The eye keeps this far over the ground below it.
const CLEARANCE_KM: f64 = 0.01;

/// Where the eye stands, and how the phone was held as it began.
pub(crate) struct Look {
    eye: StandingEye,
    turn_deg: f64,
    from_pitch_deg: f64,
    began: Instant,
    /// The last way the phone pointed for longer than a tremble (turn, pitch), and
    /// since when.
    held: (f64, f64),
    held_since: Instant,
    /// A finger moved the globe: the eye is found again.
    pub(crate) moved: bool,
}

impl Look {
    fn new((eye, from_pitch_deg): (StandingEye, f64), to: (f64, f64), now: Instant) -> Self {
        Self {
            eye,
            turn_deg: to.0,
            from_pitch_deg,
            began: now,
            held: to,
            held_since: now,
            moved: false,
        }
    }

    /// The way the phone points, without the tremble of a hand that holds it still.
    fn steady(&mut self, (turn, pitch): (f64, f64), now: Instant) -> (f64, f64) {
        if (turn - self.held.0).hypot(pitch - self.held.1) > TREMBLE_DEG {
            self.held = (turn, pitch);
            self.held_since = now;
        }
        if now.duration_since(self.held_since) > STILL {
            self.held
        } else {
            (turn, pitch)
        }
    }

    fn view(&self, (turn, pitch): (f64, f64), now: Instant) -> Cam {
        let gone = (now.duration_since(self.began).as_secs_f64() / SWING_SECS).min(1.0);
        let gone = gone * gone * (3.0 - 2.0 * gone);
        let pitch = self.from_pitch_deg + (pitch - self.from_pitch_deg) * gone;
        self.eye
            .view(turn - self.turn_deg, pitch, EarthModel::default())
    }
}

impl Globe {
    /// Looks where the phone points: `turn_deg` as it has turned (to the right) since
    /// looking around began, `pitch_deg` as it is held (0: its back faces the ground, 90:
    /// the horizon, 180: the sky). A flight, a tour or a followed craft goes first.
    pub fn look_around(&mut self, turn_deg: f64, pitch_deg: f64) {
        if !(turn_deg.is_finite() && pitch_deg.is_finite()) {
            return;
        }
        if self.flight.is_some() || self.tour.is_some() || self.following.is_some() {
            self.looking = None;
            return;
        }
        let now = Instant::now();
        let to = (turn_deg, pitch_deg.clamp(0.0, 180.0));
        let standing = self.looking.take().filter(|look| !look.moved);
        let mut look = standing.unwrap_or_else(|| {
            let under = |lat, lon| self.ground_under(lat, lon);
            let eye = StandingEye::of(&self.cam, self.ground.km, EarthModel::default(), under);
            Look::new(eye, to, now)
        });
        // Finer relief may rise over the eye.
        let (lat, lon) = look.eye.place();
        if let Some(km) = self.ground_under(lat, lon) {
            look.eye.keep_over(km, CLEARANCE_KM);
        }
        let to = look.steady(to, now);
        self.show_look(look, to, now);
    }

    fn show_look(&mut self, look: Look, to: (f64, f64), now: Instant) {
        let (cam, ground_km) = (look.view(to, now), look.eye.ground_km());
        self.looking = Some(look);
        if cam != self.cam || ground_km != self.ground.km {
            self.cam = cam;
            self.ground.km = ground_km;
            self.last_gesture = Some(now);
            self.changed = true;
        }
    }

    /// The phone is put down: the view stays as it is.
    pub fn stop_looking(&mut self) {
        self.looking = None;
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
    fn ground_under(&self, lat: f64, lon: f64) -> Option<f64> {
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

    fn look(tilt: f64, to: (f64, f64), now: Instant) -> Look {
        let cam = Cam {
            lat: 47.0,
            lon: 11.0,
            heading: 0.0,
            alt: 2.0,
            tilt,
            look_up: 0.0,
        };
        let eye = StandingEye::of(&cam, 0.0, EarthModel::default(), |_, _| None);
        Look::new(eye, to, now)
    }

    #[test]
    fn the_view_swings_to_where_the_phone_points() {
        let now = Instant::now();
        let look = look(20.0, (300.0, 80.0), now);
        let pitch = |ms| {
            look.view((300.0, 80.0), now + Duration::from_millis(ms))
                .view_tilt()
        };
        assert!((pitch(0) - 20.0).abs() < 0.1);
        assert!((pitch(300) - 50.0).abs() < 0.1);
        assert!((pitch(600) - 80.0).abs() < 0.1 && (pitch(5_000) - 80.0).abs() < 0.1);
        // Turned on by a quarter, held level.
        let cam = look.view((390.0, 90.0), now + Duration::from_secs(1));
        assert!((cam.heading - 90.0).abs() < 0.1, "{}", cam.heading);
    }

    #[test]
    fn a_hand_that_holds_still_lets_the_view_rest() {
        let now = Instant::now();
        let mut look = look(0.0, (0.0, 60.0), now);
        let at = |ms| now + Duration::from_millis(ms);
        assert_eq!(look.steady((0.05, 60.1), at(100)), (0.05, 60.1));
        assert_eq!(look.steady((0.1, 60.05), at(500)), (0.0, 60.0));
        // Moved on, it follows at once and as finely as it is told.
        assert_eq!(look.steady((0.4, 60.0), at(520)), (0.4, 60.0));
        assert_eq!(look.steady((0.45, 60.0), at(540)), (0.45, 60.0));
    }
}
