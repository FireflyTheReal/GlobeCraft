//! `info.data`: what the shown layers hold in the view now, for the assistant's questions
//! about it ("how many ships are here", "which quake was the strongest").
use crate::app::App;
use globecraft_core::layers::MapLayer;
use globecraft_core::time::iso_utc;
use globecraft_data::user_data::UserSource;
use serde_json::{Value, json};

/// Entries of each layer when none is named, and of the one named.
const FEW: usize = 10;
const MANY: usize = 60;
const MOST: usize = 200;

/// What a layer has in the view: how many, and the first of them.
struct Found {
    layer: String,
    count: usize,
    first: Vec<Value>,
}

fn found(layer: &str, all: impl Iterator<Item = Value>, most: usize) -> Found {
    let mut first = Vec::new();
    let mut count = 0;
    for one in all {
        count += 1;
        if first.len() < most {
            first.push(one);
        }
    }
    Found {
        layer: layer.to_owned(),
        count,
        first,
    }
}

/// Whether a place is in a box (west, south, east, north; east past 180° over the date
/// line).
fn inside([west, south, east, north]: [f64; 4], lat: f64, lon: f64) -> bool {
    let round = (lon - west).rem_euclid(360.0);
    (south..=north).contains(&lat) && round <= east - west
}

impl App {
    /// The box of the ground in view: west, south, east, north.
    pub(in crate::app) fn view_box(&self) -> Option<[f64; 4]> {
        let (_, basis) = self.frame.renderer.displayed_view()?;
        basis.view_box(self.frame.renderer.displayed_rect()?)
    }

    pub(super) fn data_in_view(&self, layer: Option<&str>, limit: Option<u64>) -> Value {
        let wanted = layer.map(|name| name.trim().to_lowercase());
        let wanted = wanted.filter(|name| !name.is_empty());
        let is_wanted = |name: &str| {
            let name = name.to_lowercase();
            wanted
                .as_ref()
                .is_none_or(|wanted| name.contains(wanted.as_str()))
        };
        let usual = if wanted.is_some() { MANY } else { FEW };
        let most = limit.map_or(usual, |limit| (limit as usize).clamp(1, MOST));
        let Some(view) = self.view_box().filter(|_| self.explorer.on_earth()) else {
            return json!({"layers": [], "note": "the Earth's ground is not in view"});
        };
        let mut layers: Vec<Found> = Vec::new();
        if self.layer(MapLayer::Flights) && is_wanted("aircraft") {
            let feed = self.live.aircraft.snapshot();
            let all = feed.aircraft.iter();
            let all = all.filter(|one| inside(view, one.latitude, one.longitude));
            layers.push(found(
                "aircraft",
                all.map(|one| {
                    let details = one.details.as_ref();
                    json!({"callsign": &*one.callsign, "hex": &*one.hex,
                        "type": details.and_then(|known| known.type_code.clone()),
                        "lat": one.latitude, "lon": one.longitude,
                        "altitude_feet": one.altitude_feet, "speed_knots": one.speed_knots,
                        "heading_deg": one.heading_deg})
                }),
                most,
            ));
        }
        if self.layer(MapLayer::Vessels) && is_wanted("vessels") {
            let all = self.live.vessels.snapshot().iter();
            let all = all.filter(|one| inside(view, one.lat, one.lon));
            layers.push(found(
                "vessels",
                all.map(|one| {
                    json!({"name": one.name, "mmsi": one.mmsi, "lat": one.lat, "lon": one.lon,
                        "ais_type": one.ship_type, "speed_knots": one.speed_knots,
                        "destination": one.destination, "length_m": one.length_m})
                }),
                most,
            ));
        }
        let unix = self.scene_unix();
        if self.layer(MapLayer::Satellites) && is_wanted("satellites") {
            let all = self.live.satellites.snapshot().iter();
            let all = all.filter_map(|one| {
                let at = one.position(unix)?;
                inside(view, at.lat, at.lon).then(|| {
                    json!({"name": one.name, "norad": one.norad, "lat": at.lat, "lon": at.lon,
                        "altitude_km": at.altitude_km.round()})
                })
            });
            layers.push(found("satellites", all, most));
        }
        if self.layer(MapLayer::Cyclones) && is_wanted("cyclones") {
            let known = self.live.cyclones.storms();
            let all = known.iter().flat_map(|known| &known.storms);
            let all = all.filter_map(|storm| {
                let at = storm.at(unix)?;
                inside(view, at.lat, at.lon).then(|| {
                    json!({"name": storm.name, "lat": at.lat, "lon": at.lon,
                        "wind_kmh": at.wind_kmh, "forecast": at.forecast})
                })
            });
            layers.push(found("cyclones", all, most));
        }
        for layer in &self.settings.user_layers {
            let features = matches!(layer.source, UserSource::Features { .. });
            if !layer.visible || !features || !is_wanted(&layer.name) {
                continue;
            }
            let Some(set) = self.user_layers.feature_set(layer.id) else {
                continue;
            };
            let mut points: Vec<_> = (set.points.iter())
                .filter(|point| inside(view, point.lat, point.lon))
                .collect();
            // The largest first, as they are drawn.
            points.sort_by(|a, b| {
                let value = |value: Option<f64>| value.unwrap_or(f64::NEG_INFINITY);
                value(b.value).total_cmp(&value(a.value))
            });
            layers.push(found(
                &layer.name,
                points.into_iter().map(|point| {
                    json!({"name": point.name, "lat": point.lat, "lon": point.lon,
                        "value": point.value, "details": point.details,
                        "time": point.time_ms.map(|ms| iso_utc(ms as f64 / 1_000.0))})
                }),
                most,
            ));
        }
        let [west, south, east, north] = view;
        let layers: Vec<Value> = (layers.into_iter())
            .map(
                |found| json!({"layer": found.layer, "in_view": found.count, "first": found.first}),
            )
            .collect();
        json!({"view": {"west": west, "south": south, "east": east, "north": north},
            "layers": layers})
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_view_over_the_date_line_holds_both_its_sides() {
        let view = [170.0, -20.0, 190.0, 5.0];
        assert!(super::inside(view, 0.0, 175.0) && super::inside(view, 0.0, -175.0));
        assert!(!super::inside(view, 0.0, 165.0) && !super::inside(view, 6.0, 175.0));
        assert!(super::inside([-180.0, -90.0, 180.0, 90.0], 10.0, 33.0));
    }
}
