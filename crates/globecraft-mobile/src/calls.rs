//! One string interface for everything but gestures and frames, so both hosts reach
//! the same calls through a single JNI or C function: `call(name, args)` with `args`
//! a JSON object, answered with JSON (or nothing). Unknown names answer nothing.

use crate::{Globe, Layers};
use serde_json::{Value, json};

fn number(args: &Value, key: &str) -> Option<f64> {
    args.get(key).and_then(Value::as_f64)
}

fn flag(args: &Value, key: &str, default: bool) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn text<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Calls that change nothing (or only the camera), some of them made at every refresh.
const ONLY_ASK: [&str; 53] = [
    "article",
    "camera",
    "city_light",
    "constellation",
    "craft_names",
    "craft_pass",
    "download_status",
    "fling",
    "labels",
    "layers",
    "live",
    "look",
    "look_around",
    "look_end",
    "marker_at",
    "markers",
    "message",
    "mountains",
    "mountains_end",
    "mountains_state",
    "names",
    "object",
    "refresh",
    "sky_names",
    "sky_place",
    "sky_small",
    "sky_small_card",
    "star",
    "stop_fling",
    "street",
    "street_at",
    "street_compare",
    "street_dates",
    "street_dress",
    "street_drive",
    "street_end",
    "street_eye_marks",
    "street_go",
    "street_go_ahead",
    "street_labels",
    "street_link",
    "street_link_open",
    "street_look_at",
    "street_measure",
    "street_on_map",
    "street_speed",
    "street_state",
    "street_step",
    "street_still",
    "street_tap",
    "view",
    "world_card",
    "worlds",
];

/// Who looks at the sky, from where and when.
fn watcher(args: &Value) -> Option<globecraft_render::night_sky::Watcher> {
    Some(globecraft_render::night_sky::Watcher {
        through_ground: flag(args, "through", false),
        lat: number(args, "lat")?,
        lon: number(args, "lon")?,
        height_m: number(args, "height_m")?,
        unix: number(args, "unix")?,
        city_mcd: number(args, "city_mcd")?,
        gain: number(args, "gain").unwrap_or_default(),
    })
}

/// Where street view looks, and how large it shows.
fn seen(args: &Value) -> Option<crate::Seen> {
    Some(crate::Seen {
        yaw_deg: number(args, "yaw")?,
        pitch_deg: number(args, "pitch")?,
        field_deg: number(args, "field")?,
        width: number(args, "w")? as f32,
        height: number(args, "h")? as f32,
    })
}

impl Layers {
    fn to_json(self) -> Value {
        json!({
            "basemap": self.basemap.code(),
            "relief": self.relief,
            "borders": self.borders,
            "labels": self.labels,
            "sunlight": self.sunlight,
            "night_lights": self.night_lights,
            "station": self.station,
            "aircraft": self.aircraft,
            "stars": self.stars,
            "clouds": self.clouds,
            "radar": self.radar,
            "buildings": self.buildings,
            "trees": self.trees,
        })
    }
}

/// The part of the frame `args` names by its corners (points), if it does.
fn part(args: &Value) -> Option<emath::Rect> {
    let at = |key: &str| number(args, key).map(|value| value as f32);
    Some(emath::Rect::from_two_pos(
        emath::pos2(at("x0")?, at("y0")?),
        emath::pos2(at("x1")?, at("y1")?),
    ))
}

impl Globe {
    /// Runs the call `name` with `args` (a JSON object; empty or invalid counts as
    /// `{}`). See the match below for the names and what they answer.
    pub fn call(&mut self, name: &str, args: &str) -> Option<String> {
        let args: Value = serde_json::from_str(args).unwrap_or(Value::Null);
        if !ONLY_ASK.contains(&name) {
            // It may change what lies over the globe: the next frame has it.
            self.gathered = None;
        }
        let answer = match name {
            "layers" => {
                let mut layers = self.earth_layers().to_json();
                layers["credits"] = json!(self.credits());
                layers["aircraft_error"] = json!(self.planes.error());
                layers
            }
            "set_layers" => {
                let now = self.earth_layers();
                if let Some(code) = args.get("basemap").and_then(Value::as_str) {
                    self.set_basemap(code);
                }
                self.set_earth_layers(Layers {
                    relief: flag(&args, "relief", now.relief),
                    borders: flag(&args, "borders", now.borders),
                    labels: flag(&args, "labels", now.labels),
                    sunlight: flag(&args, "sunlight", now.sunlight),
                    night_lights: flag(&args, "night_lights", now.night_lights),
                    station: flag(&args, "station", now.station),
                    aircraft: flag(&args, "aircraft", now.aircraft),
                    stars: flag(&args, "stars", now.stars),
                    clouds: flag(&args, "clouds", now.clouds),
                    radar: flag(&args, "radar", now.radar),
                    buildings: flag(&args, "buildings", now.buildings),
                    trees: flag(&args, "trees", now.trees),
                    ..self.earth_layers()
                });
                let mut layers = self.earth_layers().to_json();
                layers["credits"] = json!(self.credits());
                layers
            }
            "basemaps" => return Some(self.basemaps_json()),
            "search" => {
                self.search(text(&args, "q"));
                return None;
            }
            "fly_to" => {
                let (Some(lat), Some(lon)) = (number(&args, "lat"), number(&args, "lon")) else {
                    return None;
                };
                let alt = number(&args, "alt").map(|km| km / self.scale_there());
                self.fly_to(lat, lon, alt.unwrap_or(self.cam.alt));
                return None;
            }
            "set_pin" => {
                if let (Some(lat), Some(lon)) = (number(&args, "lat"), number(&args, "lon")) {
                    self.pin = Some((lat, lon));
                }
                return None;
            }
            "clear_pin" => {
                self.clear_pin();
                return None;
            }
            "set_location" => {
                self.set_location(
                    number(&args, "lat").unwrap_or(f64::NAN),
                    number(&args, "lon").unwrap_or(f64::NAN),
                    number(&args, "accuracy").unwrap_or(0.0),
                );
                return None;
            }
            "locate" => json!({ "ok": self.locate() }),
            "north_up" => {
                self.north_up();
                return None;
            }
            "camera" => json!({
                "lat": self.cam.lat,
                "lon": self.cam.lon,
                "alt": self.looking_from_km().unwrap_or(self.cam.alt) * self.scale_there(),
                "heading": self.heading(),
                "tilt": self.cam.view_tilt(),
                "stands": self.stands(),
            }),
            "look" => {
                let (Some(heading), Some(pitch)) =
                    (number(&args, "heading"), number(&args, "pitch"))
                else {
                    return None;
                };
                self.look(heading as f32, pitch as f32);
                return None;
            }
            "look_around" => {
                if let (Some(heading), Some(pitch)) =
                    (number(&args, "heading"), number(&args, "pitch"))
                {
                    self.look_around(heading, pitch, number(&args, "roll").unwrap_or(0.0));
                }
                return None;
            }
            "look_end" => {
                self.stop_looking();
                return None;
            }
            "motion_quality" => {
                self.set_motion_quality(number(&args, "share").unwrap_or(0.5) as f32);
                return None;
            }
            "field_of_view" => json!({ "deg": self.set_field_of_view(number(&args, "deg")) }),
            "time_offset" => {
                self.set_time_offset(number(&args, "secs").unwrap_or(0.0));
                return None;
            }
            "less_motion" => {
                self.jumps = flag(&args, "on", true);
                if self.jumps {
                    self.momentum = None;
                }
                return None;
            }
            // Whether the graphics chip draws the other worlds (`worlds_gpu`): `on` switches
            // it, `rest` tells that the app is put away.
            // The same for 3D terrain as triangles (`triangles`).
            "worlds_gpu" | "triangles" => {
                let switch = if name == "triangles" {
                    &self.triangles
                } else {
                    &self.worlds_gpu
                };
                if let Some(on) = args.get("on").and_then(Value::as_bool) {
                    switch.switch(on);
                    self.presentation += 1;
                    self.changed = true;
                }
                if flag(&args, "rest", false) {
                    switch.rest();
                }
                json!({ "on": switch.is_on(), "hung": switch.hung })
            }
            "metered" => {
                self.set_metered(flag(&args, "on", true));
                return None;
            }
            "trim_memory" => {
                self.trim_memory();
                return None;
            }
            "pick" => {
                let (Some(x), Some(y)) = (number(&args, "x"), number(&args, "y")) else {
                    return None;
                };
                return self.pick(x as f32, y as f32);
            }
            "markers" => return Some(self.markers_json()),
            "marker_at" => {
                let (Some(x), Some(y)) = (number(&args, "x"), number(&args, "y")) else {
                    return None;
                };
                return self.marker_at(x as f32, y as f32);
            }
            "labels" => return Some(self.overlays().labels_json()),
            "message" => return self.take_message(),
            "station_passes" => {
                self.station_passes();
                return None;
            }
            "area_plan" => self.area_plan(part(&args), flag(&args, "buildings", true))?,
            "save_area" => {
                let buildings = flag(&args, "buildings", true);
                json!({ "id": self.save_area(part(&args), buildings, text(&args, "name")) })
            }
            "areas" => return Some(self.areas_json()),
            "change_area" => {
                let id = number(&args, "id").filter(|id| *id >= 0.0)?;
                json!({ "ok": self.change_area(id as u64, text(&args, "do")) })
            }
            "download_status" => return self.download_status(),
            "share_text" => return Some(self.share_text()),
            "open_link" => {
                json!({ "ok": self.open_link(text(&args, "text"), args["at_once"] == true) })
            }
            "open_kml" => {
                self.open_kml(text(&args, "path"));
                return None;
            }
            "save_frame" => json!({ "ok": self.save_frame_png(text(&args, "path")) }),
            "save_place" => {
                let (Some(lat), Some(lon)) = (number(&args, "lat"), number(&args, "lon")) else {
                    return None;
                };
                return Some(self.save_place(text(&args, "name"), lat, lon));
            }
            "remove_place" => {
                let index = number(&args, "index").filter(|n| *n >= 0.0);
                return Some(self.remove_place(index.map_or(usize::MAX, |n| n as usize)));
            }
            "my_places" => return Some(self.my_places_json()),
            "names" => return Some(self.names_json()),
            "refresh" => {
                self.refresh();
                return None;
            }
            "catalogue" => return Some(self.catalogue_json()),
            "set_extra" => {
                json!({ "ok": self.set_extra(text(&args, "id"), flag(&args, "on", true)) })
            }
            "wayback" => return Some(self.wayback_json()),
            "set_wayback" => {
                if let Some(index) = number(&args, "index").filter(|n| *n >= 0.0) {
                    self.set_wayback(index as usize);
                }
                return Some(self.wayback_json());
            }
            "globe_options" => return Some(self.globe_options_json()),
            "set_globe_options" => {
                self.set_globe_options(
                    number(&args, "exaggeration").map(|e| e as f32),
                    args.get("grid").and_then(Value::as_bool),
                    args.get("atmosphere").and_then(Value::as_bool),
                );
                if let Some(on) = args.get("municipal").and_then(Value::as_bool) {
                    self.set_lines(Some(on), None);
                }
                if let Some(on) = args.get("heights").and_then(Value::as_bool) {
                    self.set_heights(on);
                }
                if let Some(on) = args.get("coastlines").and_then(Value::as_bool) {
                    self.set_lines(None, Some(on));
                }
                return Some(self.globe_options_json());
            }
            "terrain_sources" => return Some(self.terrain_sources_json()),
            "set_terrain" => {
                json!({ "ok": self.set_terrain(text(&args, "code"), flag(&args, "on", true)) })
            }
            "measure_add" => {
                let (Some(x), Some(y)) = (number(&args, "x"), number(&args, "y")) else {
                    return None;
                };
                self.measure_add(x as f32, y as f32);
                return Some(self.measure_json());
            }
            "measure_from" => {
                if let (Some(lat), Some(lon)) = (number(&args, "lat"), number(&args, "lon")) {
                    self.measure_from(lat, lon);
                }
                return None;
            }
            "measure_undo" => {
                self.measure_undo();
                return Some(self.measure_json());
            }
            "measure_clear" => {
                self.measure_clear();
                return Some(self.measure_json());
            }
            "measure_close" => {
                self.measure_close(flag(&args, "closed", true));
                return Some(self.measure_json());
            }
            "measure" => return Some(self.measure_json()),
            "measure_mark" => return self.measure_mark(number(&args, "share").unwrap_or(0.0)),
            "view" => return Some(self.view_json()),
            "set_alt" => {
                self.set_altitude(number(&args, "km").unwrap_or(0.0) / self.scale_there());
                return None;
            }
            "slide_time" => {
                self.slide_time(number(&args, "secs").unwrap_or(0.0));
                return None;
            }
            "trip" => return self.trip_json(),
            "select_plane" => return self.select_plane(text(&args, "hex")),
            "plane_card" => return self.plane_card(),
            "select_satellite" => {
                self.select_satellite(text(&args, "norad"));
                return None;
            }
            "live" => json!({
                "live": self.live(), "wind": self.wind_on(), "craft": self.extras.craft(),
            }),
            "set_key" => {
                globecraft_data::keys::set(text(&args, "id"), text(&args, "key"));
                json!({ "ok": globecraft_data::keys::save().is_ok() })
            }
            "tours" => return Some(self.tours_json()),
            "play_tour" => {
                let index = number(&args, "index").filter(|n| *n >= 0.0);
                json!({ "ok": index.is_some_and(|i| self.play_tour(i as usize)) })
            }
            "stop_tour" => {
                self.stop_tour();
                return None;
            }
            "follow" => json!({ "ok": self.follow(text(&args, "id")) }),
            "select_ship" => return self.select_ship(text(&args, "mmsi")),
            "ship_card" => return self.ship_card(),
            "satellite_passes" => return self.satellite_passes(text(&args, "norad")),
            "stand" => {
                let place = number(&args, "lat").zip(number(&args, "lon"));
                json!({ "ok": place.is_some_and(|(lat, lon)| self.stand_at(lat, lon)) })
            }
            "walk" => {
                let place = number(&args, "lat").zip(number(&args, "lon"));
                json!({ "ok": place.is_some_and(|(lat, lon)| self.walk_at(lat, lon)) })
            }
            "walk_to" => {
                let at = number(&args, "x").zip(number(&args, "y"));
                json!({ "ok": at.is_some_and(|(x, y)| self.walk_to(x as f32, y as f32)) })
            }
            "stand_end" => {
                self.end_stand();
                return None;
            }
            "viewshed" => {
                let (Some(lat), Some(lon)) = (number(&args, "lat"), number(&args, "lon")) else {
                    return None;
                };
                self.viewshed(lat, lon);
                return None;
            }
            "viewshed_state" => return self.viewshed_json(),
            "fling" => {
                let n = |key: &str| number(&args, key).unwrap_or(0.0) as f32;
                self.fling((n("vx"), n("vy")), n("zoom"), n("x"), n("y"));
                self.fling_turn(n("turn"), n("tilt"));
                return None;
            }
            "stop_fling" => {
                self.stop_fling();
                return None;
            }
            "mountains" => {
                if let (Some(lat), Some(lon)) = (number(&args, "lat"), number(&args, "lon")) {
                    self.show_mountains(lat, lon);
                }
                return None;
            }
            "mountains_state" => self.mountains_state()?,
            "mountains_end" => {
                self.end_mountains();
                return None;
            }
            "street" => {
                let (lat, lon) = (number(&args, "lat")?, number(&args, "lon")?);
                json!({ "ok": self.open_street(lat, lon, text(&args, "id")) })
            }
            "street_choose" => {
                self.choose_street(flag(&args, "on", true));
                return None;
            }
            "street_at" => {
                let at = |key: &str| number(&args, key).map(|value| value as f32);
                let ((lat, lon), on) = self.street_at(at("x")?, at("y")?, at("reach")?)?;
                json!({ "lat": lat, "lon": lon, "x": on.x, "y": on.y })
            }
            "street_go" => {
                json!({ "ok": self.go_to_street(number(&args, "lat")?, number(&args, "lon")?) })
            }
            "street_on_map" => {
                let (x, y) = self.street_on_map()?;
                json!({ "x": x, "y": y })
            }
            "street_state" => self.street_state()?,
            "street_step" => json!({ "ok": self.step_street(flag(&args, "forward", true)) }),
            "street_tap" => {
                let at = |key: &str| number(&args, key).map(|value| value as f32);
                let (x, y, reach) = (at("x")?, at("y")?, at("reach")?);
                json!({ "ok": self.tap_street(seen(&args)?, x, y, reach) })
            }
            "street_look_at" => {
                let (lat, lon) = (number(&args, "lat")?, number(&args, "lon")?);
                json!({ "ok": self.look_at_street(lat, lon, text(&args, "name")) })
            }
            "street_link_open" => json!({ "ok": self.open_street_link(text(&args, "text")) }),
            "street_link" => self.street_link(seen(&args)?)?,
            "street_labels" => {
                let scale = number(&args, "scale").unwrap_or(1.0) as f32;
                self.street_labels(seen(&args)?, scale)?
            }
            "street_dress" => {
                self.dress_street(flag(&args, "names", true), flag(&args, "even", true));
                return None;
            }
            "street_filter" => {
                let year = number(&args, "since").filter(|year| *year > 0.0);
                self.filter_street(flag(&args, "round", false), year.map(|year| year as i32));
                return None;
            }
            "street_speed" => {
                self.street_speed(number(&args, "speed").unwrap_or(2.0) as u8);
                return None;
            }
            "street_drive" => {
                json!({ "ok": self.drive_street(flag(&args, "on", true), seen(&args)?) })
            }
            "street_drive_line" => json!({ "ok": self.drive_line() }),
            "street_measure" => {
                self.measure_street(flag(&args, "on", true));
                return None;
            }
            "street_compare" => {
                json!({ "ok": self.compare_street(args.get("day").and_then(Value::as_str)) })
            }
            "street_still" => json!({ "ok": self.still_street(seen(&args)?) }),
            "street_eye_marks" => {
                let head = crate::Head {
                    seen: seen(&args)?,
                    roll_deg: number(&args, "roll")?,
                    per_mm: number(&args, "per_mm")? as f32,
                };
                self.street_eye_marks(head)
            }
            "street_go_ahead" => json!({ "ok": self.go_ahead(number(&args, "bearing")?) }),
            "own_photos" => self.own_photos(),
            "own_add" => {
                let paths = args.get("paths").and_then(Value::as_array);
                let paths = (paths.into_iter().flatten()).filter_map(Value::as_str);
                self.add_own_photos(paths.map(Into::into).collect());
                return None;
            }
            "own_place" => json!({ "ok": self.place_own_photo(text(&args, "id")) }),
            "own_remove" => json!({ "path": self.remove_own_photo(text(&args, "id")) }),
            "own_account" => {
                self.own_account(text(&args, "do"));
                return None;
            }
            "own_send" => json!({ "ok": self.send_own_photos(text(&args, "title")) }),
            "street_dates" => self.street_dates(args.get("day").and_then(Value::as_str)),
            "street_end" => {
                self.close_street();
                return None;
            }
            "city_light" => {
                let (lat, lon) = (number(&args, "lat")?, number(&args, "lon")?);
                self.city_light(lat, lon)
            }
            "sky_names" => self.sky_names(),
            "craft_names" => self.craft_names(),
            "craft_pass" => self.craft_pass(text(&args, "norad"), &watcher(&args)?)?,
            "sky_place" => self.sky_place(
                (text(&args, "kind"), number(&args, "index")? as usize),
                (number(&args, "lat")?, number(&args, "lon")?),
                number(&args, "unix")?,
                args["crossing"].as_bool().unwrap_or_default(),
            )?,
            "sky_small" => self.sky_small(&watcher(&args)?)?,
            "sky_small_card" => {
                self.sky_small_card(number(&args, "index")? as usize, number(&args, "unix")?)?
            }
            "star" => self.star(number(&args, "index")? as usize)?,
            "constellation" => self.constellation(number(&args, "index")? as usize)?,
            "object" => self.object(number(&args, "index")? as usize)?,
            "article" => self.article(text(&args, "title"))?,
            "airport_board" => json!({ "ok": self.airport_board(text(&args, "code")) }),
            "clear_viewshed" => {
                self.clear_viewshed();
                return None;
            }
            "sight" => {
                self.set_sight(flag(&args, "on", true));
                return None;
            }
            "worlds" => self.worlds_json(),
            "world" => json!({ "ok": self.go_to_world(text(&args, "id")) }),
            "world_layers" => self.world_layers(&args),
            "space_layers" => self.space_layers(&args),
            "space_places" => self.space_places(),
            "space_go" => self.space_go(text(&args, "id"), flag(&args, "fly", true))?,
            "world_card" => self.world_facts()?,
            "world_sunset" => json!({ "secs": self.go_to_sunset()? }),
            "world_place" => {
                let index = number(&args, "index").filter(|n| *n >= 0.0);
                self.go_to_place(index.map(|n| n as usize), flag(&args, "fly", true))?
            }
            "stats" => return Some(self.stats()),
            "log" => return Some(Self::log_tail()),
            _ => return None,
        };
        Some(answer.to_string())
    }
}
