//! "View from here": the eye goes to a place, a man's height or a tower's over its ground,
//! and looks level over the land as if one stood there. A finger turns the view, two raise
//! the eye; the phone in hand may turn it, too (`look`). Left again, the globe is seen as
//! before.
use crate::look::{Held, Look};
use crate::{Globe, Layers};
use globecraft_core::camera::{Cam, StandingEye};
use globecraft_core::earth_model::EarthModel;
use globecraft_core::flight::Flight;
use globecraft_core::math::wrap_lon;
use globecraft_render::stroll::Stroll;
use std::time::{Duration, Instant};

/// How high the eye stands at first, km: a little over what the elevation has no detail for.
const EYE_KM: f64 = 0.03;
/// It may be raised so far, km.
const HIGHEST_KM: f64 = 20.0;
/// Up from straight down: a little under level, so that land fills the lower half.
const FIRST_PITCH_DEG: f64 = 87.0;
const LEAST_PITCH_DEG: f64 = 5.0;
const MOST_PITCH_DEG: f64 = 175.0;
/// A finger does not turn the view while the phone does, and this long after.
const PHONE_TURNS: Duration = Duration::from_millis(400);
const BACK_SECS: f64 = 1.6;

pub(crate) struct Stand {
    /// The view and the relief as they were before.
    was: Cam,
    relief: bool,
    buildings: bool,
    /// Who stands there walks on (`walk`).
    pub(crate) walk: Option<Stroll>,
    /// When the phone in hand last told where it points.
    by_phone: Option<Instant>,
}

impl Globe {
    /// Stands at (`lat`, `lon`) and looks around; false on another world or for no place.
    pub fn stand_at(&mut self, lat: f64, lon: f64) -> bool {
        if !(lat.abs() <= 85.0 && lon.is_finite()) || self.away().is_some() || self.in_space() {
            return false;
        }
        let before = self.begin_stand();
        // Picked right beside a summit: on it.
        let (lat, lon) = globecraft_render::horizon::standing_place(&self.cache, (lat, lon));
        self.set_layers(Layers {
            relief: true,
            ..self.layers
        });
        let place = Cam {
            lat,
            lon: wrap_lon(lon),
            alt: EYE_KM,
            tilt: 0.0,
            look_up: 0.0,
            ..self.cam
        };
        let ground = |lat, lon| self.ground_under(lat, lon);
        let ground_km = ground(lat, lon).unwrap_or_default();
        let (eye, _) = StandingEye::of(&place, ground_km, EarthModel::default(), ground);
        let held = Held {
            heading: eye.bearing(),
            pitch: FIRST_PITCH_DEG,
            roll: 0.0,
        };
        let now = Instant::now();
        self.show_look(Look::at_rest(eye, held, now), held, now);
        self.stand = Some(before);
        self.changed = true;
        true
    }

    /// The camera is taken over to stand somewhere: what it was before.
    pub(crate) fn begin_stand(&mut self) -> Stand {
        let (was, relief, buildings) = match self.stand.take() {
            Some(before) => (before.was, before.relief, before.buildings),
            None => (self.cam, self.layers.relief, self.layers.buildings),
        };
        self.moved();
        (self.momentum, self.looking) = (None, None);
        Stand {
            was,
            relief,
            buildings,
            walk: None,
            by_phone: None,
        }
    }

    /// Whether the view is one from a place stood on.
    pub fn stands(&self) -> bool {
        self.stand.is_some()
    }

    /// Back to the globe as it was before.
    pub fn end_stand(&mut self) {
        let Some(stand) = self.leave_stand() else {
            return;
        };
        self.looking = None;
        let was = stand.was;
        let back =
            Flight::new_for_model(self.cam, was.lat, was.lon, was.alt, EarthModel::default())
                .with_orientation(Some(was.heading), Some(was.tilt))
                .with_duration(BACK_SECS);
        self.set_out(back);
    }

    /// The place is stood on no longer: the relief shows as before.
    fn leave_stand(&mut self) -> Option<Stand> {
        let stand = self.stand.take()?;
        // What was off before, on for the view from there.
        self.set_layers(Layers {
            relief: self.layers.relief && stand.relief,
            buildings: self.layers.buildings && stand.buildings,
            ..self.layers
        });
        Some(stand)
    }

    /// Called every tick: something else took the camera (a search, a tour, another world).
    pub(crate) fn tend_stand(&mut self, secs: f64) {
        if self.stand.is_none() {
            return;
        }
        let taken = self.flight.is_some() || self.tour.is_some() || self.following.is_some();
        if taken || self.looking.as_ref().is_none_or(|look| look.moved) {
            self.leave_stand();
            return;
        }
        if self.walk_on(secs) {
            return;
        }
        // The ground under the eye may come, or come finer, while nobody moves.
        self.turn_stand(0.0, 0.0);
    }

    /// The phone in hand turns the view.
    pub(crate) fn stand_by_phone(&mut self, now: Instant) {
        if let Some(stand) = &mut self.stand {
            stand.by_phone = Some(now);
        }
    }

    /// A drag by (`dx`, `dy`) points over the view from a place: the land follows the
    /// finger. False when nobody stands anywhere.
    pub(crate) fn drag_stand(&mut self, dx: f32, dy: f32) -> bool {
        let Some(stand) = &self.stand else {
            return false;
        };
        let by_phone = (stand.by_phone).is_some_and(|told| told.elapsed() < PHONE_TURNS);
        if !by_phone {
            let across = f64::from(self.rect().height()).max(1.0);
            let deg_a_point = 2.0 * globecraft_core::fov::half_tan().atan().to_degrees() / across;
            self.turn_stand(-f64::from(dx) * deg_a_point, f64::from(dy) * deg_a_point);
        }
        true
    }

    /// Turns the view from a place by so many degrees to the right and up; false when
    /// nobody stands anywhere.
    pub(crate) fn turn_stand(&mut self, right_deg: f64, up_deg: f64) -> bool {
        if self.stand.is_none() || !(right_deg.is_finite() && up_deg.is_finite()) {
            return self.stand.is_some();
        }
        let Some(mut look) = self.looking.take().filter(|look| !look.moved) else {
            return false;
        };
        self.keep_eye_over_ground(&mut look);
        let held = look.held;
        let to = Held {
            heading: wrap_lon(held.heading + right_deg),
            pitch: (held.pitch + up_deg).clamp(LEAST_PITCH_DEG, MOST_PITCH_DEG),
            roll: held.roll,
        };
        look.held = to;
        self.show_look(look, to, Instant::now());
        true
    }

    /// Raises the eye, or lowers it, by a pinch of `scale`; false when nobody stands
    /// anywhere.
    pub(crate) fn pinch_stand(&mut self, scale: f32) -> bool {
        let Some(height) = self.stand.as_ref().and(self.looking_from_km()) else {
            return false;
        };
        // Who walks stays on the ground.
        if self.walks() {
            return true;
        }
        let to = height / f64::from(scale);
        self.lift_look(to.clamp(EYE_KM.min(height), HIGHEST_KM));
        true
    }
}
