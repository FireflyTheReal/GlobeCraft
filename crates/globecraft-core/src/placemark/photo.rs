//! Photos standing in the landscape (KML `PhotoOverlay`), kept with the placemark that
//! marks where they were taken.
use super::HeightFrom;

/// The surface a photo is on, seen from its middle (KML `shape`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PhotoShape {
    #[default]
    Rectangle,
    /// A panorama round the horizon.
    Cylinder,
    /// One that goes up and down as well.
    Sphere,
}

impl PhotoShape {
    /// KML's word for it.
    pub fn code(self) -> &'static str {
        match self {
            Self::Rectangle => "rectangle",
            Self::Cylinder => "cylinder",
            Self::Sphere => "sphere",
        }
    }
    pub fn from_code(code: &str) -> Self {
        match code.trim() {
            "cylinder" => Self::Cylinder,
            "sphere" => Self::Sphere,
            _ => Self::Rectangle,
        }
    }
}

/// A photo and how its camera stood.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StandingPhoto {
    /// Where the picture is, as a picture on the ground's `href`.
    pub href: String,
    pub shape: PhotoShape,
    /// Its left, right, lower and upper edges, degrees from where the camera looked.
    pub field_deg: [f64; 4],
    /// How far before the camera a flat one stands (metres).
    pub near_m: f64,
    pub height_m: f64,
    pub from: HeightFrom,
    pub heading_deg: f64,
    /// 0 looks down, 90 at the horizon.
    pub tilt_deg: f64,
    /// Its own turn, and the camera's.
    pub rotation_deg: f64,
    pub roll_deg: f64,
}

impl StandingPhoto {
    /// Its width as an angle, when that is one.
    pub fn width_deg(&self) -> Option<f64> {
        let [left, right, ..] = self.field_deg;
        Some(right - left).filter(|width| *width > 0.0 && *width <= 360.0)
    }

    /// Whether it is looked at from inside, all round.
    pub fn round(&self) -> bool {
        self.shape != PhotoShape::Rectangle
    }
}
