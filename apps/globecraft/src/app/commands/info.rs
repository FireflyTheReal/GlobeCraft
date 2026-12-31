//! Read-only views of the application (`info.*`), for the interface and the assistant.
use super::position;
use crate::app::App;
use globecraft_core::{
    body::Body,
    commands::InfoCommand,
    earth_model::EarthModel,
    language::Lang,
    layers::MapLayer,
    placemark::{PlaceItem, PlaceNode},
};
use serde_json::{Value, json};

impl App {
    /// Runs an `info.*` command, or `ui.here`.
    pub(super) fn run_info(&mut self, command: InfoCommand) -> Result<Value, String> {
        Ok(match command {
            InfoCommand::View => self.view_json(),
            InfoCommand::Places => {
                let model = self.settings.earth_model;
                let mut places = Vec::new();
                self.places
                    .items
                    .walk(|depth, node| places.push(place_json(depth, node, model)));
                json!({"count": self.places.items.len(), "items": places})
            }
            InfoCommand::Ruler => self.ruler_json(),
            InfoCommand::Here(p) => {
                let (lat, lon) = position(p.lat, p.lon)?;
                self.here_json(lat, lon)
            }
            InfoCommand::Data(p) => self.data_in_view(p.layer.as_deref(), p.limit),
            InfoCommand::ShowHere(p) => {
                let (lat, lon) = position(p.lat, p.lon)?;
                self.close_other_cards(crate::app::here::Card::Here);
                self.pointer.here_card = Some(crate::app::here::HereCard { lat, lon });
                json!({"lat": lat, "lon": lon})
            }
        })
    }

    pub(in crate::app) fn ruler_json(&self) -> Value {
        let model = self.active_earth_model();
        let scale = self.world_scale();
        let total_km = self.measure.paths.distance_km(model) * scale;
        let paths: Vec<Vec<[f64; 2]>> = self
            .measure
            .paths
            .paths()
            .map(|path| path.iter().map(|(lat, lon)| [*lat, *lon]).collect())
            .collect();
        let bearing = self
            .measure
            .paths
            .last_leg()
            .and_then(|pair| model.initial_bearing(pair[0], pair[1]));
        json!({
            "enabled": self.measure.on,
            "closed_shapes": self.measure.paths.closed(),
            "area_km2": self.measure.paths.area_km2(model).map(|km2| km2 * scale * scale),
            "points": self.measure.paths.point_count(),
            "paths_lat_lon": paths,
            "total_km": total_km,
            "total_display": self.settings.ruler_unit.format_with_angle(
                total_km,
                self.measure.paths.angular_distance_degrees(model),
                self.distance_units(),
                Lang::En,
            ),
            "last_bearing_deg": bearing,
        })
    }

    /// What is on screen, for `info.view` and the assistant's context.
    pub(in crate::app) fn view_json(&self) -> Value {
        let body = self.explorer.active.code();
        let layers: Vec<&str> = self
            .settings
            .visible_layers()
            .iter()
            .map(MapLayer::code)
            .collect();
        let results: Vec<Value> = self
            .search
            .results
            .iter()
            .take(5)
            .map(|r| json!({"name": r.name, "lat": r.lat, "lon": r.lon}))
            .collect();
        let center = self
            .settings
            .coordinate_display
            .format(self.cam.lat, self.cam.lon)
            .ok();
        json!({
            "camera": self.camera_json(),
            "camera_display": center,
            "world": body,
            "earth_model": self.settings.earth_model.code(),
            "basemap": self.settings.layers.basemap.code(),
            "wayback_release": (self.settings.layers.basemap == globecraft_data::tiles::Provider::Wayback)
                .then(|| self.wayback.releases.get(self.wayback.index).map(|r| r.date.clone())).flatten(),
            "visible_layers": layers,
            "user_layers": self.user_layers_json(),
            "units": match self.distance_units() {
                globecraft_core::units::DistanceUnits::Metric => "metric",
                globecraft_core::units::DistanceUnits::Imperial => "imperial",
            },
            "places": self.places.items.len(),
            "ruler_points": self.measure.paths.point_count(),
            "search_query": (!self.search.query.trim().is_empty()).then(|| self.search.query.trim().to_string()),
            "search_results": results,
            "time": self.time_json(),
            "status": self.status,
        })
    }
}

fn place_json(depth: usize, node: &PlaceNode, model: EarthModel) -> Value {
    // Another world is measured on a sphere of its size.
    let scale = node.world.scale();
    let model = if node.world == Body::Earth {
        model
    } else {
        EarthModel::PerfectSphere
    };
    match &node.item {
        PlaceItem::Folder {
            name, description, ..
        } => json!({"type": "folder", "name": name, "description": description,
            "visible": node.visible, "depth": depth}),
        PlaceItem::Marker(pm) => json!({"type": "placemark", "name": pm.name,
            "description": pm.desc, "lat": pm.lat, "lon": pm.lon,
            "photo": pm.photo.as_ref().map(|photo| &photo.href),
            "visible": node.visible, "world": node.world.code(), "depth": depth}),
        PlaceItem::Path(path) => json!({
            "type": if path.is_polygon() { "polygon" } else { "path" },
            "name": path.name, "description": path.desc,
            "points": path.points.iter().map(|&(lat, lon)| [lat, lon]).collect::<Vec<_>>(),
            "length_km": path.length_km(model) * scale,
            "area_km2": path.area_km2(model).map(|km2| km2 * scale * scale),
            "visible": node.visible, "world": node.world.code(), "depth": depth}),
        PlaceItem::Tour(tour) => json!({"type": "tour", "name": tour.name,
            "description": tour.desc, "stops": tour.stops.len(),
            "seconds": tour.duration_secs(), "depth": depth}),
        PlaceItem::Overlay(overlay) => json!({"type": "overlay", "name": overlay.name,
            "description": overlay.desc, "picture": overlay.href,
            "corners": overlay.corners.iter().map(|&(lat, lon)| [lat, lon]).collect::<Vec<_>>(),
            "opacity": overlay.opacity, "visible": node.visible, "world": node.world.code(), "depth": depth}),
        PlaceItem::Model(model) => {
            let mut told = crate::app::placed_models::model_json(model);
            told["type"] = json!("model");
            told["description"] = json!(model.desc);
            told["visible"] = json!(node.visible);
            told["depth"] = json!(depth);
            told
        }
        PlaceItem::Screen(picture) => json!({"type": "screen_picture", "name": picture.name,
            "description": picture.desc, "picture": picture.href, "visible": node.visible,
            "depth": depth}),
    }
}

/// A compact description of the view, sent with the user's message when it changed.
#[cfg(feature = "assistant")]
pub(in crate::app) fn context_text(app: &App) -> String {
    let v = app.view_json();
    let mut lines = vec![format!(
        "Camera: lat {:.4}, lon {:.4}, altitude {:.1} km, heading {:.0}°, tilt {:.0}° \
         (0° = straight down)",
        app.cam.lat,
        app.cam.lon,
        app.cam.alt * app.world_scale(),
        app.cam.heading,
        app.cam.view_tilt()
    )];
    // Only a time set by the user: the clock's would make every message's view new.
    lines.push(if app.away_from_now() {
        format!(
            "Time shown: {}",
            globecraft_core::time::format_utc(app.scene_unix())
        )
    } else {
        "Time shown: now".into()
    });
    lines.push(format!(
        "World: {} · Basemap: {} · Units: {}",
        v["world"].as_str().unwrap_or_default(),
        v["basemap"].as_str().unwrap_or_default(),
        v["units"].as_str().unwrap_or_default()
    ));
    let layers: Vec<&str> = v["visible_layers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    lines.push(format!("Visible layers: {}", layers.join(", ")));
    lines.push(format!(
        "Places: {} · Ruler points: {}",
        app.places.items.len(),
        app.measure.paths.point_count()
    ));
    if let Some(results) = v["search_results"].as_array().filter(|r| !r.is_empty()) {
        let names: Vec<String> = results
            .iter()
            .map(|r| {
                r["name"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .take(60)
                    .collect()
            })
            .collect();
        lines.push(format!("Search results: {}", names.join(" | ")));
    }
    lines.join("\n")
}
