//! Walking through the model of the streets where nobody took a photo
//! (`globecraft_render::stroll`): a view from a place (`stand`) at a person's height,
//! which a touch on the ground takes on. Houses stop it.
use crate::look::{Held, Look};
use crate::{Globe, Layers};
use globecraft_core::METERS_PER_KM;
use globecraft_core::camera::StandingEye;
use globecraft_core::earth_model::EarthModel;
use globecraft_core::math::wrap_lon;
use globecraft_render::stroll::{Steps, Stroll};
use std::time::Instant;

/// The eyes of someone who walks (metres), and looking level (degrees up from straight
/// down).
const EYE_M: f64 = 1.7;
const LEVEL_DEG: f64 = 90.0;
/// The relief's finest level is read for the ground under the feet.
const GROUND_ZOOM: u8 = 17;

impl Globe {
    /// Puts the eye down among the 3D buildings at (`lat`, `lon`); false on another world
    /// or for no place.
    pub fn walk_at(&mut self, lat: f64, lon: f64) -> bool {
        if !(lat.abs() <= 85.0 && lon.is_finite()) || self.away().is_some() || self.in_space() {
            return false;
        }
        let mut stand = self.begin_stand();
        let place = (lat, wrap_lon(lon));
        let heading = self.cam.heading;
        self.set_layers(Layers {
            buildings: true,
            ..self.layers
        });
        stand.walk = Some(Stroll::new(place, heading));
        let ground_km = self.floor_km(place).unwrap_or_default();
        let eye = StandingEye::at(place, EYE_M / METERS_PER_KM, ground_km, heading);
        let held = Held {
            heading,
            pitch: LEVEL_DEG,
            roll: 0.0,
        };
        let now = Instant::now();
        self.stand = Some(stand);
        self.show_look(Look::at_rest(eye, held, now), held, now);
        self.changed = true;
        true
    }

    /// Whether someone walks.
    pub(crate) fn walks(&self) -> bool {
        (self.stand.as_ref()).is_some_and(|stand| stand.walk.is_some())
    }

    /// Walks to the ground under the point (`x`, `y`); false when nobody walks or no
    /// ground is there.
    pub fn walk_to(&mut self, x: f32, y: f32) -> bool {
        if !self.walks() {
            return false;
        }
        let Some(place) = (self.placer()).and_then(|placer| placer.pick(emath::pos2(x, y))) else {
            return false;
        };
        let Some(stroll) = self.stand.as_mut().and_then(|stand| stand.walk.as_mut()) else {
            return false;
        };
        stroll.walk_to(place);
        self.changed = true;
        true
    }

    /// `secs` go by for who walks: on towards the place touched, over the ground there.
    /// False when nobody walks.
    pub(crate) fn walk_on(&mut self, secs: f64) -> bool {
        let Some(mut stroll) = self.stand.as_mut().and_then(|stand| stand.walk.take()) else {
            return false;
        };
        stroll.step(secs, Steps::default(), &self.buildings.houses());
        let under = |lat, lon| self.floor_km((lat, lon));
        let (_, ground_km) = stroll.view(secs, EarthModel::default(), under);
        if let Some(mut look) = self.looking.take() {
            let bearing = look.eye.bearing();
            let height_km = EYE_M / METERS_PER_KM;
            look.eye = StandingEye::at(stroll.place(), height_km, ground_km, bearing);
            let held = look.held;
            self.show_look(look, held, Instant::now());
        }
        if let Some(stand) = &mut self.stand {
            stand.walk = Some(stroll);
        }
        true
    }

    /// The relief's height as drawn at a place (km), once loaded; none drawn, zero.
    fn floor_km(&self, (lat, lon): (f64, f64)) -> Option<f64> {
        if !self.layers.relief {
            return Some(0.0);
        }
        let metres = self.cache.elevation_m(lat, lon, GROUND_ZOOM)?;
        Some(f64::from(metres) / METERS_PER_KM * f64::from(self.exaggeration))
    }
}
