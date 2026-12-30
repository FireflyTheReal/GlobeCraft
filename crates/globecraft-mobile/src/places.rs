//! The user's places on the globe: their position, search, KML files, the space
//! station's passes, offline areas, picking, markers, sharing and links.

use crate::{FLIGHT_SECS, Globe, LOCATE_ALTITUDE_KM, jobs, scene::Hit};
use emath::pos2;
use globecraft_core::body::Body;
use globecraft_core::placemark::{PlaceItem, PlaceNode, Placemark, Places};
use globecraft_core::{earth_model::EarthModel, flight::Flight};
use std::sync::Arc;

/// The user's places, in the app's folder.
const MY_PLACES_FILE: &str = "my-places.kml";

/// The placemarks of `places`, each with the world it is on.
pub(crate) fn markers(places: &Places) -> Vec<(Body, Placemark)> {
    placed(&places.roots, &|item| match item {
        PlaceItem::Marker(place) => Some(place.clone()),
        _ => None,
    })
}

/// What `pick` takes of `nodes` and their folders, hidden or not, each with its world.
pub(crate) fn placed<T>(
    nodes: &[PlaceNode],
    pick: &impl Fn(&PlaceItem) -> Option<T>,
) -> Vec<(Body, T)> {
    let mut taken = Vec::new();
    for node in nodes {
        if let PlaceItem::Folder { children, .. } = &node.item {
            taken.extend(placed(children, pick));
        }
        taken.extend(pick(&node.item).map(|one| (node.world, one)));
    }
    taken
}

/// The user's saved places, or none when the file is missing or unreadable (logged).
pub(crate) fn read_my_places(app_dir: &std::path::Path) -> Vec<(Body, Placemark)> {
    let path = app_dir.join(MY_PLACES_FILE);
    if !path.exists() {
        return Vec::new();
    }
    match globecraft_data::kml::load_kml(
        &path.to_string_lossy(),
        globecraft_core::language::Lang::En,
    ) {
        Ok(places) => markers(&places),
        Err(error) => {
            globecraft_data::log_line!("Mobile: my places could not be read: {error}");
            Vec::new()
        }
    }
}

/// A place is looked at from this high, km; where the maps are coarser, from higher.
const PLACE_ALTITUDE_KM: f64 = 3.0;
/// Heights sampled along the ruler, and what picks their elevation level.
const PROFILE_SAMPLES: usize = 120;
const DEM_TILE_SAMPLES: f64 = 256.0;
/// The finest elevation level a marked point's height is read at.
const MARK_ZOOM: u8 = 14;
const EARTH_CIRCUMFERENCE_KM: f64 = 40_075.0;
/// The Antarctic claims' names show while the camera is south of this latitude.
const ANTARCTIC_NAMES_NORTH_OF_DEG: f64 = -35.0;
/// The eye of a line of sight or viewshed stands this high over the ground.
const EYE_ABOVE_GROUND_M: f64 = 2.0;
/// A viewshed reaches this far (the desktop's default).
const VIEWSHED_RADIUS_KM: f64 = 20.0;
/// A viewshed is swept again at most this often as elevation arrives.
const MAX_VIEWSHED_SWEEPS: u8 = 4;
/// Points a line of sight is judged at.
const SIGHT_SAMPLES: usize = 400;

/// A colour as `#rrggbb`.
impl Globe {
    /// The user's position from the device, with its accuracy in metres; NaN clears it.
    pub fn set_location(&mut self, lat: f64, lon: f64, accuracy_m: f64) {
        self.location =
            (lat.is_finite() && lon.is_finite()).then(|| (lat, lon, accuracy_m.max(0.0)));
    }

    /// Flies to the user's position, if known.
    pub fn locate(&mut self) -> bool {
        let Some((lat, lon, _)) = self.location else {
            return false;
        };
        self.go_to_world(globecraft_core::body::Body::Earth.code());
        let alt = self.cam.alt.min(LOCATE_ALTITUDE_KM);
        self.fly_to(lat, lon, alt);
        self.pin = None;
        true
    }

    /// Searches places by name; the answer arrives as a message (`{"query",…}`).
    pub fn search(&mut self, query: &str) {
        let query = query.trim();
        if self.in_space() {
            self.search_space(query);
        } else if self.away().is_some() {
            self.search_world(query);
        } else if !query.is_empty() {
            jobs::search(
                &self.runtime,
                query.to_owned(),
                self.lang,
                self.search_out.clone(),
            );
            self.search_pending = true;
        }
    }

    /// Opens the placemarks of a KML or KMZ file at `path`; an answer arrives as a
    /// message (`{"places":[…]}` or `{"kml_error"}`).
    pub fn open_kml(&mut self, path: &str) {
        jobs::open_kml(
            &self.runtime,
            path.to_owned(),
            self.lang,
            self.kml_out.clone(),
        );
        self.kml_pending = true;
    }

    /// Asks for the space station's passes over the user (or the view's centre);
    /// they arrive as a message (`{"name","passes"}`).
    pub fn station_passes(&mut self) {
        let (lat, lon) = self
            .location
            .map_or((self.cam.lat, self.cam.lon), |(lat, lon, _)| (lat, lon));
        self.station.want_passes(lat, lon);
        self.changed = true;
    }

    /// What lies under the point (`x`, `y`): `{"lat","lon","country","elevation_m"}`,
    /// or None off the globe.
    pub fn pick(&mut self, x: f32, y: f32) -> Option<String> {
        if self.shape().is_some() || self.in_space() {
            return None;
        }
        let (lat, lon) = self.placer()?.pick(pos2(x, y))?;
        if self.world().is_some() {
            return Some(self.world_pick(lat, lon).to_string());
        }
        let country = self.boundaries.data.country_name_at(lat, lon, self.lang);
        let elevation = self.cache.loaded_elevation_m(lat, lon, 14);
        let local_time = self.extras.local_time(lat, lon, self.scene_unix());
        Some(
            serde_json::json!({
                "lat": lat, "lon": lon, "country": country, "elevation_m": elevation,
                "local_time": local_time, "town": self.picked_town(x, y),
            })
            .to_string(),
        )
    }

    // --- Line of sight and viewshed (desktop E8) ---------------------------------

    /// What an eye 2 m over (`lat`, `lon`) sees out to `VIEWSHED_RADIUS_KM`, tinted on
    /// the ground; swept again as more elevation arrives.
    pub fn viewshed(&mut self, lat: f64, lon: f64) {
        self.viewshed_at = Some((lat, lon));
        self.viewshed_sweeps = 0;
        self.sweep_viewshed();
    }

    fn sweep_viewshed(&mut self) {
        let Some(at) = self.viewshed_at else {
            return;
        };
        self.viewshed_sweeps += 1;
        self.viewshed_generation = self.cache.elevation_generation();
        let out = self.viewshed_out.clone();
        globecraft_render::sight::sweep_in_background(
            at,
            EYE_ABOVE_GROUND_M,
            VIEWSHED_RADIUS_KM,
            self.cache.clone(),
            Vec::new(),
            move |viewshed| out.put(viewshed),
        );
    }

    /// Takes a finished sweep; sweeps again (a few times) while elevation arrives.
    pub(crate) fn update_viewshed(&mut self) {
        if let Some(viewshed) = self.viewshed_out.take()
            && self.viewshed_at.is_some()
        {
            self.viewshed_shown = Some(Arc::new(viewshed));
            self.changed = true;
        }
        if self.viewshed_at.is_some()
            && self.viewshed_sweeps < MAX_VIEWSHED_SWEEPS
            && self.cache.elevation_generation() != self.viewshed_generation
        {
            self.sweep_viewshed();
        }
    }

    pub fn clear_viewshed(&mut self) {
        self.viewshed_at = None;
        self.viewshed_shown = None;
        self.changed = true;
    }

    /// The viewshed's share seen, once swept: `{"seen_share"}` or nothing.
    pub fn viewshed_json(&self) -> Option<String> {
        let shown = self.viewshed_shown.as_ref()?;
        Some(serde_json::json!({ "seen_share": shown.seen_share() }).to_string())
    }

    /// The ruler's first line as seen from an eye 2 m over its first point: green
    /// where the ground is seen, red where hidden.
    fn sight_paths(&self) -> Vec<crate::layers::Path> {
        let points: Vec<(f64, f64)> = self.ruler.points().copied().collect();
        if !self.sight || points.len() < 2 {
            return Vec::new();
        }
        let distance_km = globecraft_core::math::haversine_km(points[0], points[1]);
        let zoom = globecraft_render::sight::elevation_zoom(
            distance_km * 1000.0 / SIGHT_SAMPLES as f64,
            points[0].0,
        );
        let heights = globecraft_data::tiles::LoadedElevation::new(&self.cache, zoom);
        let line = globecraft_render::sight::line_of_sight(
            points[0],
            points[1],
            EYE_ABOVE_GROUND_M,
            SIGHT_SAMPLES,
            &|lat, lon| heights.height_m(lat, lon),
        );
        // Runs of the same verdict, each its own line.
        let mut paths: Vec<crate::layers::Path> = Vec::new();
        let mut last = points[0];
        for (at, seen) in line {
            let colour = if seen { [60, 220, 90] } else { [210, 40, 40] };
            match paths.last_mut() {
                Some(path) if path.colour == colour => path.points.push(at),
                _ => paths.push(crate::layers::Path {
                    points: vec![last, at],
                    colour,
                    width: 4.0,
                    dashed: false,
                }),
            }
            last = at;
        }
        paths
    }

    /// Line of sight along the ruler's first line on or off.
    pub fn set_sight(&mut self, on: bool) {
        self.sight = on;
    }

    /// The live feeds' and the library's points.
    pub(crate) fn marks(&self) -> Vec<crate::layers::Mark> {
        let unix = self.scene_unix();
        let mut marks = self
            .extras
            .marks(&self.cam, unix, Self::now_unix(), self.lang);
        marks.extend(self.extras.ship_marks(self.lang));
        if let Some(flight) = self.picked_flight.selected() {
            marks.extend(crate::flights::marks(flight));
        }
        // The Antarctic claims' names go with the place names, as on the desktop.
        if self.layers.labels && self.cam.lat < ANTARCTIC_NAMES_NORTH_OF_DEG {
            marks.extend(
                globecraft_data::antarctic_claims::CLAIMS
                    .iter()
                    .map(|claim| {
                        let name = self.lang.text(claim.name_key).to_owned();
                        crate::layers::Mark {
                            lat: claim.label_lat_deg,
                            lon: claim.middle_lon_deg(),
                            colour: [255, 170, 120],
                            size: 0.0,
                            label: Some(name.clone()),
                            info: crate::layers::Info {
                                title: name,
                                ..crate::layers::Info::default()
                            },
                        }
                    }),
            );
        }
        marks
    }

    /// Lines on the ground: storm tracks, the library's lines, a ship's voyage, the
    /// measuring ruler.
    pub(crate) fn paths(&self) -> Vec<crate::layers::Path> {
        let mut paths = self.extras.paths(self.scene_unix());
        paths.extend(self.extras.ship_paths(self.scene_unix(), Self::now_unix()));
        paths.extend(self.sight_paths());
        if self.layers.borders {
            for side in globecraft_data::antarctic_claims::boundaries() {
                paths.push(crate::layers::Path {
                    points: (0..=30)
                        .map(|n| {
                            let lat = globecraft_data::antarctic_claims::NORTH_LIMIT_DEG
                                - f64::from(n)
                                    * (90.0 + globecraft_data::antarctic_claims::NORTH_LIMIT_DEG)
                                    / 30.0;
                            (lat, side)
                        })
                        .collect(),
                    colour: [255, 170, 120],
                    width: 1.2,
                    dashed: true,
                });
            }
        }
        paths.extend(self.own_paths());
        paths
    }

    /// The lines of one's own on the world shown: those of files, and what is measured.
    pub(crate) fn own_paths(&self) -> Vec<crate::layers::Path> {
        let world = self.world_shown();
        let mut paths = Vec::new();
        for (_, place) in (self.kml_paths.iter()).filter(|(on, _)| *on == world) {
            let [r, g, b, _] = place.style.line;
            let mut points = place.points.clone();
            if place.closed
                && let Some(&first) = points.first()
            {
                points.push(first);
            }
            paths.push(crate::layers::Path {
                points,
                colour: [r, g, b],
                width: place.style.width_points.clamp(1.0, 6.0),
                dashed: false,
            });
        }
        for path in self
            .ruler
            .measured_paths()
            .into_iter()
            .filter(|_| !self.sight)
        {
            // Points between its ends, so the line lies on the relief.
            let between = globecraft_core::profile::sample(
                std::iter::once(path.as_slice()),
                EarthModel::default(),
                PROFILE_SAMPLES,
            );
            let points = match between.len() {
                0 | 1 => path,
                _ => between.iter().map(|point| (point.lat, point.lon)).collect(),
            };
            paths.push(crate::layers::Path {
                points,
                colour: [255, 255, 255],
                width: 2.5,
                dashed: false,
            });
        }
        paths
    }

    // --- Measure -------------------------------------------------------------------

    /// Adds the point under (`x`, `y`) to the ruler; false off the globe.
    pub fn measure_add(&mut self, x: f32, y: f32) -> bool {
        let Some(at) = self.placer().and_then(|placer| placer.pick(pos2(x, y))) else {
            return false;
        };
        self.profile_mark = None;
        self.ruler.add_point(at, false);
        true
    }

    /// Starts the ruler anew at a known place.
    pub fn measure_from(&mut self, lat: f64, lon: f64) {
        self.measure_clear();
        self.ruler.add_point((lat, lon), false);
    }

    pub fn measure_undo(&mut self) {
        self.profile_mark = None;
        self.ruler.undo();
    }

    pub fn measure_clear(&mut self) {
        self.profile_mark = None;
        self.ruler.clear();
    }

    /// Closes the ruler's path into an area (three points or more) or opens it.
    pub fn measure_close(&mut self, closed: bool) {
        self.ruler.set_closed(closed);
    }

    /// Marks the point at `share` (0 to 1) of the height profile on the globe:
    /// `{"m","km"}`, its height (null until loaded) and how far along it is.
    pub fn measure_mark(&mut self, share: f64) -> Option<String> {
        let paths = self.ruler.measured_paths();
        let points = globecraft_core::profile::sample(
            paths.iter().map(Vec::as_slice),
            EarthModel::default(),
            PROFILE_SAMPLES,
        );
        let last = points.len().checked_sub(1)?;
        let point = &points[(share.clamp(0.0, 1.0) * last as f64).round() as usize];
        self.profile_mark = Some((point.lat, point.lon));
        let scale = self.scale_there();
        let metres = self
            .cache
            .loaded_elevation_m(point.lat, point.lon, MARK_ZOOM)
            .map(|metres| (f64::from(metres) * scale).round());
        Some(serde_json::json!({ "m": metres, "km": point.distance_km * scale }).to_string())
    }

    /// `{"points","km","area_km2"?,"closed"}`.
    pub fn measure_json(&self) -> String {
        let model = EarthModel::default();
        // Other worlds are drawn at the Earth's size.
        let scale = self.scale_there();
        let area = self.ruler.area_km2(model);
        serde_json::json!({
            "points": self.ruler.point_count(),
            "km": self.ruler.distance_km(model) * scale,
            "area_km2": area.map(|km2| km2 * scale * scale),
            "closed": self.ruler.closed(),
            "profile": self.profile_json(model),
        })
        .to_string()
    }

    /// The ruler's height profile (desktop's Measure pane): `PROFILE_SAMPLES` heights
    /// in metres (null until their tile arrives; asking requests it) and their
    /// summary, or null under two points.
    fn profile_json(&self, model: EarthModel) -> serde_json::Value {
        let paths = self.ruler.measured_paths();
        let points = globecraft_core::profile::sample(
            paths.iter().map(Vec::as_slice),
            model,
            PROFILE_SAMPLES,
        );
        let Some(total_km) = points.last().map(|point| point.distance_km) else {
            return serde_json::Value::Null;
        };
        if points.len() < 2 || total_km <= 0.0 {
            return serde_json::Value::Null;
        }
        let spacing_km = (total_km / PROFILE_SAMPLES as f64).max(1e-3);
        let zoom = (EARTH_CIRCUMFERENCE_KM / (spacing_km * DEM_TILE_SAMPLES))
            .log2()
            .clamp(
                0.0,
                f64::from(globecraft_data::tiles::Provider::TerrainDem.max_zoom()),
            ) as u8;
        let scale = self.scale_there() as f32;
        let heights: Vec<Option<f32>> = points
            .iter()
            .map(|point| self.cache.elevation_m(point.lat, point.lon, zoom))
            .map(|metres| metres.map(|metres| metres * scale))
            .collect();
        let stats = globecraft_core::profile::stats(&points, &heights);
        serde_json::json!({
            "h": heights.iter().map(|h| h.map(f32::round)).collect::<Vec<_>>(),
            "lowest_m": stats.map(|s| s.min_m.round()),
            "highest_m": stats.map(|s| s.max_m.round()),
            "ascent_m": stats.map(|s| s.ascent_m.round()),
            "descent_m": stats.map(|s| s.descent_m.round()),
        })
    }

    /// The world whose globe is shown, the Earth too.
    pub(crate) fn world_shown(&self) -> Body {
        self.world().unwrap_or(Body::Earth)
    }

    /// Keeps the place (`lat`, `lon`) of the world shown as `name` in the user's places;
    /// their list.
    pub fn save_place(&mut self, name: &str, lat: f64, lon: f64) -> String {
        if lat.is_finite() && lon.is_finite() {
            let name = name.trim();
            let place = Placemark {
                name: if name.is_empty() {
                    format!("{lat:.4}, {lon:.4}")
                } else {
                    name.to_owned()
                },
                lat,
                lon,
                ..Default::default()
            };
            self.my_places.push((self.world_shown(), place));
            self.write_my_places();
        }
        self.my_places_json()
    }

    /// Removes the user's place at `index`; their list.
    pub fn remove_place(&mut self, index: usize) -> String {
        if index < self.my_places.len() {
            self.my_places.remove(index);
            self.write_my_places();
        }
        self.my_places_json()
    }

    /// The user's places: `[{"name","lat","lon","alt","world","there"}]`: how high they
    /// are looked at from, km there; `there` names a world that is not the Earth.
    pub fn my_places_json(&self) -> String {
        self.placed_json(&self.my_places).to_string()
    }

    /// Places with their worlds, as the host's lists have them.
    pub(crate) fn placed_json(&self, places: &[(Body, Placemark)]) -> serde_json::Value {
        let told = |(world, place): &(Body, Placemark)| {
            let there = (*world != Body::Earth)
                .then(|| globecraft_core::world_facts::name(self.lang, *world));
            serde_json::json!({
                "name": place.name, "lat": place.lat, "lon": place.lon,
                "alt": crate::worlds::near_km(*world).max(PLACE_ALTITUDE_KM),
                "world": world.code(), "there": there,
            })
        };
        places.iter().map(told).collect()
    }

    /// Writes the user's places off the host's thread (failures go to the log).
    fn write_my_places(&self) {
        let nodes = self.my_places.iter();
        let nodes = nodes.map(|(world, place)| PlaceNode::marker(place.clone()).on(*world));
        let places = Places {
            roots: nodes.collect(),
        };
        let path = self
            .app_dir
            .join(MY_PLACES_FILE)
            .to_string_lossy()
            .into_owned();
        // Writes may finish in any order: one at a time, and only the newest.
        static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        // Counted in each globe: two of them (the tests) keep two files.
        let newest = self.places_written.clone();
        let this = newest.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
        self.runtime.handle().spawn_blocking(move || {
            let _one_at_a_time = WRITING
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if newest.load(std::sync::atomic::Ordering::Acquire) != this {
                return;
            }
            if let Err(error) = globecraft_data::kml::save_kml(&path, &places) {
                globecraft_data::log_line!("Mobile: my places could not be saved: {error}");
            }
        });
    }

    /// What is under the point (`x`, `y`) within a finger's reach: a plane (its
    /// details), the station, a place or the pin; None for the bare globe.
    pub fn marker_at(&mut self, x: f32, y: f32) -> Option<String> {
        let scene = self.drawn.scene.clone();
        let ship = |mmsi: &str, name: &str| {
            serde_json::json!({
                "k": "info", "title": name, "lines": [], "ship": mmsi,
                "url": crate::ships::page(mmsi),
            })
        };
        let value = match self.drawn.at(x, y)? {
            Hit::Plane(index) => {
                let (planes, _) = scene.planes.as_ref()?;
                let mut details = crate::planes::details(planes.get(index)?);
                details["k"] = "plane".into();
                details
            }
            Hit::PickedPlane => {
                serde_json::json!({ "k": "plane", "hex": scene.picked_plane.as_ref()?.id })
            }
            Hit::Ship(index) => {
                let (ships, _) = scene.ships.as_ref()?;
                let picked = ships.get(index)?;
                ship(&picked.mmsi, &picked.name)
            }
            Hit::PickedShip => {
                let picked = scene.picked_ship.as_ref()?;
                ship(&picked.id, &picked.name)
            }
            Hit::Satellite(index) => {
                let satellite = scene.satellites.as_ref()?.get(index)?;
                self.extras
                    .satellite_info(satellite, self.scene_unix(), self.lang)
            }
            Hit::Station => {
                let (lat, lon) = self.station.position(Self::now_unix())?;
                serde_json::json!({ "k": "station", "lat": lat, "lon": lon })
            }
            Hit::Mark(index) => {
                let mark = scene.marks.get(index)?;
                serde_json::json!({
                    "k": "info", "title": mark.info.title, "lines": mark.info.lines,
                    "url": mark.info.url, "lat": mark.lat, "lon": mark.lon,
                    "follow": mark.info.follow, "norad": mark.info.norad,
                    "board": mark.info.board, "ship": mark.info.ship,
                    "photo": mark.info.photo,
                })
            }
            Hit::Place(index) => {
                let place = scene.places.get(index)?;
                serde_json::json!({
                    "k": "place", "name": place.name, "desc": place.about,
                    "lat": place.lat, "lon": place.lon, "mine": place.mine,
                })
            }
            Hit::There(index) => self.world_place(index)?,
            Hit::Thing(index) => {
                let thing = self.space_thing(index)?.clone();
                self.space_card(&thing, self.scene_unix())?
            }
            Hit::Pin | Hit::Me => return None,
        };
        Some(value.to_string())
    }

    /// Where the things on the frame are, `[{"x","y","k","i"}]` (tests and the bench).
    pub fn markers_json(&self) -> String {
        let scene = &self.drawn.scene;
        let id = |hit: &Hit| -> Option<String> {
            Some(match *hit {
                Hit::Plane(index) => scene.planes.as_ref()?.0.get(index)?.hex.to_string(),
                Hit::PickedPlane => scene.picked_plane.as_ref()?.id.clone(),
                Hit::Ship(index) => scene.ships.as_ref()?.0.get(index)?.mmsi.clone(),
                Hit::PickedShip => scene.picked_ship.as_ref()?.id.clone(),
                Hit::Satellite(index) => scene.satellites.as_ref()?.get(index)?.norad.clone(),
                Hit::Mark(index) => scene.marks.get(index)?.info.title.clone(),
                Hit::Place(index) => scene.places.get(index)?.name.clone(),
                Hit::There(index) => index.to_string(),
                Hit::Thing(index) => self.space_thing(index)?.id(),
                Hit::Station | Hit::Pin | Hit::Me => return None,
            })
        };
        let list: Vec<_> = self
            .drawn
            .hits
            .iter()
            .map(|(at, hit)| {
                let kind = match hit {
                    Hit::Plane(_) | Hit::PickedPlane => "plane",
                    Hit::Ship(_) | Hit::PickedShip => "ship",
                    Hit::Satellite(_) => "satellite",
                    Hit::Station => "station",
                    Hit::Mark(_) => "dot",
                    Hit::Place(_) => "place",
                    Hit::There(_) => "there",
                    Hit::Thing(_) => "thing",
                    Hit::Pin => "pin",
                    Hit::Me => "me",
                };
                serde_json::json!({ "x": at.x, "y": at.y, "k": kind, "i": id(hit) })
            })
            .collect();
        serde_json::Value::Array(list).to_string()
    }

    /// The next answer for the host (search results, passes, places, errors), oldest
    /// first.
    pub fn take_message(&mut self) -> Option<String> {
        (!self.messages.is_empty()).then(|| self.messages.remove(0))
    }

    /// A link to the view (`globecraft://view?…`) with the place in words, to share.
    pub fn share_text(&self) -> String {
        let world = self.world_of_link();
        let link = globecraft_core::view_link::ViewLink {
            lat: self.cam.lat,
            lon: self.cam.lon,
            altitude_km: Some(self.cam.alt * self.scale_there()),
            heading_deg: Some(self.cam.heading),
            tilt_deg: Some(self.cam.tilt),
            basemap: (world.is_none()).then(|| self.layers.basemap.code().to_owned()),
            world,
            ..Default::default()
        };
        let place = self
            .world_name()
            .or_else(|| {
                let borders = &self.boundaries.data;
                let name = borders.country_name_at(self.cam.lat, self.cam.lon, self.lang)?;
                Some(name.to_string())
            })
            .map(|name| format!("{name} · "))
            .unwrap_or_default();
        format!(
            "{place}{:.5}, {:.5}\n{}",
            self.cam.lat,
            self.cam.lon,
            link.to_link()
        )
    }

    /// Flies to a `globecraft://view` link's view, or is there `at_once`; false if it is
    /// not one.
    pub fn open_link(&mut self, text: &str, at_once: bool) -> bool {
        let Ok(link) = globecraft_core::view_link::ViewLink::parse(text) else {
            return false;
        };
        self.go_to_world(link.world.as_deref().unwrap_or("earth"));
        if let Some(code) = &link.basemap {
            self.set_basemap(code);
        }
        let alt = (link.altitude_km).map_or(self.cam.alt, |km| km / self.scale_there());
        let flight =
            Flight::new_for_model(self.cam, link.lat, link.lon, alt, EarthModel::default())
                .with_orientation(link.heading_deg, link.tilt_deg)
                .with_duration(FLIGHT_SECS);
        if at_once {
            self.cam = flight.destination();
            self.flight = None;
            self.changed = true;
        } else {
            self.set_out(flight);
        }
        true
    }

    /// Writes the frame shown as a PNG (for the share sheet); false if it failed.
    pub fn save_frame_png(&self, path: &str) -> bool {
        let frame = &self.frame;
        if frame.pixels.is_empty() {
            return false;
        }
        // Sky pixels are premultiplied glow over the hosts' black: put it under them.
        let mut opaque = frame.pixels.clone();
        for pixel in opaque.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        let saved = image::RgbaImage::from_raw(frame.width as u32, frame.height as u32, opaque)
            .map(|picture| picture.save_with_format(path, image::ImageFormat::Png));
        match saved {
            Some(Ok(())) => true,
            Some(Err(error)) => {
                globecraft_data::log_line!("Mobile: could not save the frame: {error}");
                false
            }
            None => false,
        }
    }
}
