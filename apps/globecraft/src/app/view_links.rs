//! View links (roadmap 2.6): "Copy View Link" puts the camera, the basemap, the
//! layers shown and the user's web data on the clipboard as a `globecraft://` link;
//! opening one (search box, Command Search, `view.openLink`, or the link given on
//! the command line, as Linux hands it over from a browser) brings that view back.
use super::App;
use eframe::egui;
use globecraft_core::layers::MapLayer;
use globecraft_core::view_link::{PRESET_PREFIX, ViewLink};
use globecraft_data::user_data::UserSource;
use serde_json::{Value, json};

impl App {
    /// The view now, as a link.
    pub(super) fn view_link(&self) -> ViewLink {
        let data = self
            .settings
            .user_layers
            .iter()
            .filter(|layer| layer.visible)
            .filter_map(|layer| match (&layer.preset, &layer.source) {
                // A library source by its name, so it opens with its own settings.
                (Some(preset), _) => Some(format!("{PRESET_PREFIX}{preset}")),
                // Files on this computer (feature files, MBTiles and PMTiles archives)
                // mean nothing elsewhere, and their paths are nobody else's business.
                (None, _) if layer.is_local() => None,
                (None, UserSource::Tiles { template, .. }) => Some(template.clone()),
                (None, UserSource::Features { location, .. }) => Some(location.clone()),
            })
            .collect();
        ViewLink {
            lat: self.cam.lat,
            lon: self.cam.lon,
            altitude_km: Some(self.cam.alt * self.world_scale()),
            world: self.world().map(|world| world.code().to_owned()),
            heading_deg: Some(self.cam.heading),
            tilt_deg: Some(self.cam.tilt),
            basemap: Some(self.settings.layers.basemap.code().to_owned()),
            layers: Some(
                MapLayer::ALL
                    .into_iter()
                    .filter(|layer| layer.soloable() && self.layer(*layer))
                    .map(|layer| layer.code().to_owned())
                    .collect(),
            ),
            data,
            photo: self.photo_link(),
        }
    }

    /// `view.googleMaps`: Google's Street View of a place, in the browser. Its terms
    /// forbid showing it beside our map, so nothing of it is asked for or shown here.
    pub(super) fn open_google_maps(
        &self,
        ctx: &egui::Context,
        place: &globecraft_core::commands::params::GoogleMapsPlace,
    ) -> Result<Value, String> {
        if !self.explorer.on_earth() {
            return Err("Google Maps shows the Earth alone".into());
        }
        let (lat, lon, heading) = match (place.lat, place.lon) {
            (Some(lat), Some(lon)) => (lat, lon, None),
            (None, None) => self
                .photo_place()
                .unwrap_or((self.cam.lat, self.cam.lon, None)),
            _ => return Err("lat and lon: both, or neither".into()),
        };
        let link = google_maps_link(lat, lon, place.heading_deg.or(heading))
            .ok_or("lat: -90 to 90, lon: -180 to 180")?;
        ctx.open_url(egui::OpenUrl::new_tab(&link));
        Ok(json!({"opened": link}))
    }

    /// `view.copyLink`: the link to the clipboard, and in the answer unless it holds
    /// the addresses of the user's own web data: those can carry API keys and are kept
    /// from the assistant (`user_layers_json` hides them too; audit 2026-12-01).
    pub(super) fn copy_view_link(&mut self, ctx: &eframe::egui::Context) -> Value {
        let view = self.view_link();
        let link = view.to_link();
        ctx.copy_text(link.clone());
        self.status = self.lang.text("view-link-copied-status").to_owned();
        if view.web_addresses().next().is_some() {
            json!({"copied": true, "holds_web_data": true})
        } else {
            json!({"link": link})
        }
    }

    /// `view.openLink`: the camera, basemap and layers of a link, and its web data
    /// added (unless already there).
    pub(super) fn open_view_link(&mut self, text: &str) -> Result<Value, String> {
        let link = ViewLink::parse(text)?;
        let world = link.world.as_deref().unwrap_or("earth");
        self.run("world.body", json!({"body": world}))?;
        let mut camera = json!({"lat": link.lat, "lon": link.lon});
        for (key, value) in [
            ("altitude_km", link.altitude_km),
            ("heading_deg", link.heading_deg),
            ("tilt_deg", link.tilt_deg),
        ] {
            if let Some(value) = value {
                camera[key] = json!(value);
            }
        }
        self.run("camera.set", camera)?;
        let mut skipped: Vec<String> = Vec::new();
        if let Some(basemap) = &link.basemap
            && self
                .run("layer.basemap", json!({"basemap": basemap}))
                .is_err()
        {
            skipped.push(basemap.clone());
        }
        if let Some(codes) = &link.layers {
            let shown: Vec<MapLayer> = codes
                .iter()
                .filter_map(|code| {
                    let layer = MapLayer::from_code(code).filter(|layer| layer.soloable());
                    if layer.is_none() {
                        skipped.push(code.clone());
                    }
                    layer
                })
                .collect();
            for layer in MapLayer::ALL.into_iter().filter(|layer| layer.soloable()) {
                self.settings
                    .set_layer_visible(layer, shown.contains(&layer));
            }
            self.solo = None;
        }
        let mut added = 0;
        for url in &link.data {
            let preset = url.strip_prefix(PRESET_PREFIX);
            let present = self.settings.user_layers.iter().any(|layer| {
                preset.is_some_and(|preset| layer.preset.as_deref() == Some(preset))
                    || match &layer.source {
                        UserSource::Tiles { template, .. } => template == url,
                        UserSource::Features { location, .. } => location == url,
                    }
            });
            if present {
                continue;
            }
            // A link can come from anywhere (a web page, a message): it never makes
            // GlobeCraft fetch from this computer or the local network.
            if preset.is_none()
                && globecraft_core::web_address::host(url)
                    .is_none_or(|host| globecraft_core::web_address::is_local_host(&host))
            {
                skipped.push(url.clone());
                continue;
            }
            let params = match preset {
                Some(preset) => json!({"preset": preset}),
                None => json!({"url": url}),
            };
            match self.run("data.add", params) {
                Ok(_) => added += 1,
                Err(_) => skipped.push(url.clone()),
            }
        }
        self.status = self.lang.text("view-link-opened-status").to_owned();
        if let Some(photo) = &link.photo
            && self.open_photo_link(photo, (link.lat, link.lon)).is_err()
        {
            skipped.push(format!("{}:{}", photo.source, photo.id));
        }
        Ok(json!({"opened": true, "data_added": added, "not_understood": skipped}))
    }
}

/// A view link given on the command line (`globecraft globecraft://view?…`), as a
/// desktop hands over a link clicked in a browser.
pub(super) fn link_from_args() -> Option<String> {
    std::env::args()
        .skip(1)
        .find(|arg| arg.starts_with(globecraft_core::view_link::PREFIX))
}
/// The address of Google's Street View nearest to a place, looking along `heading_deg`
/// (<https://developers.google.com/maps/documentation/urls/get-started>: no key).
fn google_maps_link(lat: f64, lon: f64, heading_deg: Option<f64>) -> Option<String> {
    globecraft_core::coordinates::validate_coordinates(lat, lon).ok()?;
    let mut link = format!(
        "https://www.google.com/maps/@?api=1&map_action=pano&viewpoint={lat:.6}%2C{lon:.6}"
    );
    if let Some(heading) = heading_deg.filter(|heading| heading.is_finite()) {
        link += &format!("&heading={:.0}", heading.rem_euclid(360.0));
    }
    Some(link)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_google_maps_link_looks_the_same_way() {
        assert_eq!(
            google_maps_link(48.5819, 7.7502, Some(-90.0)).unwrap(),
            "https://www.google.com/maps/@?api=1&map_action=pano&viewpoint=48.581900%2C7.750200&heading=270"
        );
        assert!(google_maps_link(95.0, 0.0, None).is_none());
    }
}
