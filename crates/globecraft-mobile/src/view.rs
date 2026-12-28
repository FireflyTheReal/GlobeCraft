//! What the phone's controls ask about the view, and set in it: the height scale, the
//! name of the place looked at, and what is still loading.
use crate::Globe;
use globecraft_core::earth_model::EarthModel;
use std::time::Instant;

/// Farther out than this the whole Earth is looked at, not a country.
const WHOLE_EARTH_KM: f64 = 7_000.0;
/// Nearer than this a town names the view.
const TOWN_KM: f64 = 200.0;
/// A town names it within this share of the frame's shorter side from the middle.
const TOWN_REACH_SHARE: f32 = 0.3;
/// A town this near a finger names the place picked (points).
const PICKED_TOWN_POINTS: f32 = 60.0;
/// The kind of a town among the frame's names (`overlays::Label`).
const TOWN_KIND: u8 = 2;

impl Globe {
    /// The camera at `km` over what it looks at, held to the camera's own limits.
    pub fn set_altitude(&mut self, km: f64) {
        if !(km.is_finite() && km > 0.0) {
            return;
        }
        if self.lift_look(km) {
            return;
        }
        let (rect, aspect) = (self.rect(), self.aspect());
        self.cam.zoom_at_over_ground(
            km / self.cam.alt,
            None,
            rect,
            aspect,
            EarthModel::default(),
            self.ground.km,
        );
        self.moved();
    }

    /// The time offset while a finger slides it: frames stay at motion size meanwhile.
    pub fn slide_time(&mut self, secs: f64) {
        self.set_time_offset(secs);
        self.last_gesture = Some(Instant::now());
    }

    /// The first (the most important) town's name within `reach` points of (`x`, `y`).
    pub(crate) fn town_near(&self, x: f32, y: f32, reach: f32) -> Option<&str> {
        self.overlay_frame
            .labels
            .iter()
            .find(|label| label.kind == TOWN_KIND && (label.x - x).hypot(label.y - y) < reach)
            .map(|label| label.text.as_str())
    }

    pub(crate) fn picked_town(&self, x: f32, y: f32) -> Option<&str> {
        self.town_near(x, y, PICKED_TOWN_POINTS)
    }

    /// `{"name","earth","buildings"}`: what the view shows (a town near, a country
    /// farther out, nothing over the sea; `earth` for the whole globe), and whether 3D
    /// buildings are loading. Over another world `{"name","world","scale","sun"}`
    /// (`Globe::sun_there`).
    pub fn view_json(&self) -> String {
        if let Some(name) = self.world_name() {
            let world = self.world_of_link();
            return serde_json::json!({
                "name": name, "world": world, "scale": self.scale_there(),
                "sun": self.sun_there(),
            })
            .to_string();
        }
        let earth = self.cam.alt > WHOLE_EARTH_KM;
        let middle = self.rect().center();
        let reach = self.rect().size().min_elem() * TOWN_REACH_SHARE;
        let town = (self.cam.alt < TOWN_KM)
            .then(|| self.town_near(middle.x, middle.y, reach))
            .flatten()
            .map(str::to_owned);
        let name = town.or_else(|| {
            (!earth)
                .then(|| {
                    self.boundaries
                        .data
                        .country_name_at(self.cam.lat, self.cam.lon, self.lang)
                })
                .flatten()
                .map(|name| name.to_string())
        });
        serde_json::json!({
            "name": name, "earth": earth,
            "buildings": self.layers.buildings && self.buildings.loading(),
        })
        .to_string()
    }
}
