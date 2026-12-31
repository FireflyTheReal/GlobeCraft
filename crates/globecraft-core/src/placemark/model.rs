//! 3D models standing on the globe (KML `Model`): where the model's file is, where its
//! own zero point stands, and how it is turned and scaled.

/// What a height counts from (KML `altitudeMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeightFrom {
    /// On the ground: the height given does not count.
    #[default]
    OnGround,
    /// Metres over the ground.
    Ground,
    /// Metres over the sea.
    Sea,
}

impl HeightFrom {
    /// KML's word for it.
    pub fn code(self) -> &'static str {
        match self {
            Self::OnGround => "clampToGround",
            Self::Ground => "relativeToGround",
            Self::Sea => "absolute",
        }
    }
    /// KML's word read; its default for any other.
    pub fn from_code(code: &str) -> Self {
        match code.trim() {
            "relativeToGround" => Self::Ground,
            "absolute" => Self::Sea,
            _ => Self::OnGround,
        }
    }
}

/// A 3D model on the globe.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceModel {
    pub name: String,
    pub desc: String,
    /// Where the model is, as a picture on the ground's `href`: a COLLADA (`.dae`) or
    /// binary glTF (`.glb`) file, or a `.kmz` holding one.
    pub href: String,
    pub lat: f64,
    pub lon: f64,
    pub height_m: f64,
    pub from: HeightFrom,
    /// Clockwise from north seen from above; then round the axes east and north.
    pub heading_deg: f64,
    pub tilt_deg: f64,
    pub roll_deg: f64,
    /// Along its own east, north and up.
    pub scale: [f64; 3],
    /// Its pictures where they are not beside it: the name in the model, and the place
    /// (KML `ResourceMap`).
    pub pictures: Vec<(String, String)>,
}

impl Default for PlaceModel {
    fn default() -> Self {
        Self {
            name: String::new(),
            desc: String::new(),
            href: String::new(),
            lat: 0.0,
            lon: 0.0,
            height_m: 0.0,
            from: HeightFrom::OnGround,
            heading_deg: 0.0,
            tilt_deg: 0.0,
            roll_deg: 0.0,
            scale: [1.0; 3],
            pictures: Vec::new(),
        }
    }
}

impl PlaceModel {
    /// A model is scaled within this, whatever a file asks.
    pub const MAX_SCALE: f64 = 100_000.0;

    /// Its point (east, north, up in its own measure) in metres east, north and up of
    /// where it stands: scaled, then rolled round north, tilted round east and turned to
    /// its heading, each clockwise seen from the axis' far end.
    pub fn turned(&self, point: glam::DVec3) -> glam::DVec3 {
        let limit = Self::MAX_SCALE;
        let scale = glam::DVec3::from_array(self.scale.map(|s| s.clamp(-limit, limit)));
        self.turn() * (point * scale)
    }

    fn turn(&self) -> glam::DQuat {
        use glam::{DQuat, DVec3};
        let round = |axis: DVec3, degrees: f64| DQuat::from_axis_angle(axis, -degrees.to_radians());
        round(DVec3::Z, self.heading_deg)
            * round(DVec3::X, self.tilt_deg)
            * round(DVec3::Y, self.roll_deg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    #[test]
    fn a_model_is_scaled_then_turned_clockwise() {
        let at = |model: &PlaceModel, point: DVec3| (model.turned(point) * 1000.0).round() / 1000.0;
        let model = PlaceModel {
            heading_deg: 90.0,
            scale: [1.0, 2.0, 1.0],
            ..Default::default()
        };
        // Its front (north) points east.
        assert_eq!(at(&model, DVec3::Y), DVec3::new(2.0, 0.0, 0.0));
        let tilted = PlaceModel {
            tilt_deg: 90.0,
            ..Default::default()
        };
        // Seen from the east, up turns to the north.
        assert_eq!(at(&tilted, DVec3::Z), DVec3::Y);
        let rolled = PlaceModel {
            roll_deg: 90.0,
            ..Default::default()
        };
        assert_eq!(at(&rolled, DVec3::Z), -DVec3::X);
    }

    #[test]
    fn altitude_modes_go_there_and_back() {
        for from in [HeightFrom::OnGround, HeightFrom::Ground, HeightFrom::Sea] {
            assert_eq!(HeightFrom::from_code(from.code()), from);
        }
        assert_eq!(
            HeightFrom::from_code("clampToSeaFloor"),
            HeightFrom::OnGround
        );
    }
}
