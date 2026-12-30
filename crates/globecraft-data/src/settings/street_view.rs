//! How street view shows its photos, kept across launches.
use crate::street_photos::filter::PhotoFilter;
use serde::{Deserialize, Serialize};

/// The speeds of driving along: 1 slow, 2 usual, 3 fast.
pub const SPEEDS: std::ops::RangeInclusive<u8> = 1..=3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StreetViewPreferences {
    /// Which photos show.
    pub filter: PhotoFilter,
    /// The names of streets, shops and sights in the photo.
    pub names: bool,
    /// Dark photos brightened, glaring ones eased.
    pub even_light: bool,
    pub speed: u8,
}

impl Default for StreetViewPreferences {
    fn default() -> Self {
        Self {
            filter: PhotoFilter::default(),
            names: true,
            even_light: true,
            speed: 2,
        }
    }
}

impl StreetViewPreferences {
    /// Within its limits.
    pub fn sane(self) -> Self {
        Self {
            filter: self.filter.sane(),
            speed: self.speed.clamp(*SPEEDS.start(), *SPEEDS.end()),
            ..self
        }
    }

    /// How long each photo shows (seconds).
    pub fn stay_s(&self) -> f64 {
        crate::street_photos::drive::STAYS_S[usize::from(self.sane().speed) - 1]
    }
}
