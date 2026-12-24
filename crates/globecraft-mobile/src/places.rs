//! The user's places on the globe: their position, search, KML files, the space
//! station's passes, offline areas, picking, markers, sharing and links.

use crate::{FLIGHT_SECS, Globe, LOCATE_ALTITUDE_KM, jobs, offline};
use emath::{Rect, pos2};
use globecraft_core::{earth_model::EarthModel, flight::Flight};
use std::sync::Arc;

/// The user's places, in the app's folder.
const MY_PLACES_FILE: &str = "my-places.kml";

/// The user's saved places, or none when the file is missing or unreadable (logged).
pub(crate) fn read_my_places(
    app_dir: &std::path::Path,
) -> Vec<globecraft_core::placemark::Placemark> {
    let path = app_dir.join(MY_PLACES_FILE);
    if !path.exists() {
        return Vec::new();
    }
    match globecraft_data::kml::load_kml(
        &path.to_string_lossy(),
        globecraft_core::language::Lang::En,
    ) {
        Ok(places) => places.markers(false).cloned().collect(),
        Err(error) => {
            globecraft_data::log_line!("Mobile: my places could not be read: {error}");
            Vec::new()
        }
    }
}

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
fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A finger this close to a marker (points) picks it.
const MARKER_REACH_POINTS: f32 = 24.0;

struct PlaneOnScreen {
    x: f32,
    y: f32,
    angle: f32,
    class: globecraft_data::aircraft::AircraftClass,
    hex: String,
    details: serde_json::Value,
    picked: bool,
}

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
        let alt = self.cam.alt.min(LOCATE_ALTITUDE_KM);
        self.fly_to(lat, lon, alt);
        self.pin = None;
        true
    }

    /// Searches places by name; the answer arrives as a message (`{"query",…}`).
    pub fn search(&mut self, query: &str) {
        let query = query.trim();
        if !query.is_empty() {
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

    /// The box of the globe that `part` of the frame shown (points; all of it when
    /// none) covers, and how wide the view is (km); None where it shows no ground.
    fn region_shown(&self, part: Option<Rect>) -> Option<(offline::Region, f64)> {
        let shown = self.shown.as_ref()?;
        let rect = part.map_or(shown.rect, |part| part.intersect(shown.rect));
        let placer = self.placer()?;
        let corners = [
            rect.left_top(),
            rect.right_top(),
            rect.left_bottom(),
            rect.right_bottom(),
            rect.center(),
        ];
        let points: Vec<_> = corners.iter().filter_map(|&at| placer.pick(at)).collect();
        if points.is_empty() {
            return None;
        }
        let (mut south, mut north) = (90.0_f64, -90.0_f64);
        let (mut west, mut east) = (180.0_f64, -180.0_f64);
        for &(lat, lon) in &points {
            south = south.min(lat);
            north = north.max(lat);
            west = west.min(lon);
            east = east.max(lon);
        }
        // A view over the antimeridian: the box runs east from the western points.
        if east - west > 180.0 {
            let lons = points.iter().map(|p| p.1);
            west = lons.clone().filter(|&l| l > 0.0).fold(180.0, f64::min);
            east = lons.filter(|&l| l < 0.0).fold(-180.0, f64::max);
        }
        let view_km = (north - south).max(0.01) * 111.0;
        let region = offline::Region {
            south,
            west,
            north,
            east,
        };
        // A part of the frame is kept as finely as the whole of it would be.
        let across = if part.is_some() {
            view_km
        } else {
            view_km.max(shown.alt_km)
        };
        Some((region, across))
    }

    /// The tiles [`Self::download_region`] would take for `part` of the frame.
    pub fn region_tiles(&self, part: Option<Rect>) -> usize {
        self.region_shown(part).map_or(0, |(region, across)| {
            offline::region_keys(region, across).len()
        })
    }

    /// Fetches the imagery and elevation around the view, or in `part` of its frame, for
    /// use offline; returns the tiles it takes (0 when it shows no ground).
    pub fn download_region(&mut self, part: Option<Rect>) -> usize {
        let Some((region, across)) = self.region_shown(part) else {
            return 0;
        };
        // Shown as it is kept: the open imagery, not the basemap chosen before.
        self.set_basemap(globecraft_data::tiles::Provider::Sentinel2.code());
        self.offline.start(region, across)
    }

    pub fn cancel_download(&mut self) {
        self.offline.cancel();
    }

    /// What lies under the point (`x`, `y`): `{"lat","lon","country","elevation_m"}`,
    /// or None off the globe.
    pub fn pick(&mut self, x: f32, y: f32) -> Option<String> {
        let (lat, lon) = self.placer()?.pick(pos2(x, y))?;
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

    /// Markers on the frame shown, as JSON `[{"x","y","k","t"}]`: `k` is `me` (with
    /// `r`, the accuracy radius in points), `pin`, `place` or `station`.
    pub fn markers_json(&self) -> String {
        let mut out = Vec::new();
        let Some(placer) = self.placer() else {
            return "[]".to_owned();
        };
        if let Some((lat, lon, accuracy)) = self.location
            && let Some((x, y)) = placer.on_frame(lat, lon)
        {
            let points_per_km = self.shown.as_ref().map_or(0.0, |s| {
                f64::from(s.rect.height()) / (s.alt_km.max(0.01) * 1.15)
            });
            let r = accuracy / 1000.0 * points_per_km;
            out.push(serde_json::json!({ "x": x, "y": y, "k": "me", "r": r }));
        }
        if let Some((lat, lon)) = self.pin
            && let Some((x, y)) = placer.on_frame(lat, lon)
        {
            out.push(serde_json::json!({ "x": x, "y": y, "k": "pin" }));
        }
        for place in self.places.iter().chain(&self.my_places) {
            if let Some((x, y)) = placer.on_frame(place.lat, place.lon) {
                out.push(serde_json::json!({ "x": x, "y": y, "k": "place", "t": place.name }));
            }
        }
        if let Some((lat, lon)) = self.station.position(Self::now_unix())
            && let Some((x, y)) = placer.on_frame(lat, lon)
        {
            out.push(serde_json::json!({ "x": x, "y": y, "k": "station", "t": "ISS" }));
        }
        for plane in self.planes_on_screen() {
            out.push(serde_json::json!({
                "x": plane.x, "y": plane.y, "k": "plane", "a": plane.angle,
                "c": crate::planes::kind(plane.class), "i": plane.hex, "s": plane.picked,
            }));
        }
        for (x, y, mark) in self.marks_on_screen() {
            let mut dot = serde_json::json!({
                "x": x, "y": y, "k": "dot", "c": hex(mark.colour), "r": mark.size,
            });
            if let Some(label) = &mark.label {
                dot["t"] = label.clone().into();
            }
            out.push(dot);
        }
        for &(lat, lon) in self.ruler.points() {
            if let Some((x, y)) = placer.on_frame(lat, lon) {
                out.push(
                    serde_json::json!({ "x": x, "y": y, "k": "dot", "c": "#ffffff", "r": 4.0 }),
                );
            }
        }
        if let Some((lat, lon)) = self.profile_mark
            && let Some((x, y)) = placer.on_frame(lat, lon)
        {
            out.push(serde_json::json!({ "x": x, "y": y, "k": "dot", "c": "#ffbe3c", "r": 7.0 }));
        }
        serde_json::Value::Array(out).to_string()
    }

    /// The live feeds' and the library's points on the frame shown.
    fn marks_on_screen(&self) -> Vec<(f32, f32, crate::layers::Mark)> {
        let unix = self.scene_unix();
        let mut marks = self
            .extras
            .marks(&self.cam, unix, Self::now_unix(), self.lang);
        marks.extend(self.extras.ship_marks(unix, Self::now_unix(), self.lang));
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
        let Some(placer) = self.placer() else {
            return Vec::new();
        };
        marks
            .into_iter()
            .filter_map(|mark| {
                let (x, y) = placer.on_frame(mark.lat, mark.lon)?;
                Some((x, y, mark))
            })
            .collect()
    }

    /// Lines on the frame shown, as screen polylines: `[{"c","w","d","p":[x,y,…]}]`
    /// (storm tracks, the library's lines, the measuring ruler). A line is cut where
    /// it goes behind the globe.
    pub fn paths_json(&self) -> String {
        let mut paths = self.extras.paths(self.scene_unix());
        paths.extend(self.extras.ship_paths(self.scene_unix(), Self::now_unix()));
        for place in &self.kml_paths {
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
        let mut out = Vec::new();
        let Some(placer) = self.placer() else {
            return "[]".to_owned();
        };
        for path in &paths {
            let mut run: Vec<f32> = Vec::new();
            let mut flush = |run: &mut Vec<f32>| {
                if run.len() >= 4 {
                    out.push(serde_json::json!({
                        "c": hex(path.colour), "w": path.width, "d": path.dashed, "p": run,
                    }));
                }
                run.clear();
            };
            for &(lat, lon) in &path.points {
                match placer.anywhere(lat, lon) {
                    Some((x, y)) => run.extend_from_slice(&[x, y]),
                    None => flush(&mut run),
                }
            }
            flush(&mut run);
        }
        for path in self.flight_paths() {
            let mut run: Vec<f32> = Vec::new();
            for &(lat, lon, height_km) in &path.points {
                if let Some((x, y)) = placer.in_the_air(lat, lon, height_km) {
                    run.extend_from_slice(&[x, y]);
                }
            }
            if run.len() >= 4 {
                out.push(serde_json::json!({
                    "c": hex(path.colour), "w": path.width, "d": path.dashed, "p": run,
                }));
            }
        }
        serde_json::Value::Array(out).to_string()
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
        let metres = self
            .cache
            .loaded_elevation_m(point.lat, point.lon, MARK_ZOOM);
        Some(
            serde_json::json!({ "m": metres.map(f32::round), "km": point.distance_km }).to_string(),
        )
    }

    /// `{"points","km","area_km2"?,"closed"}`.
    pub fn measure_json(&self) -> String {
        let model = EarthModel::default();
        serde_json::json!({
            "points": self.ruler.point_count(),
            "km": self.ruler.distance_km(model),
            "area_km2": self.ruler.area_km2(model),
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
        let heights: Vec<Option<f32>> = points
            .iter()
            .map(|point| self.cache.elevation_m(point.lat, point.lon, zoom))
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

    /// The planes on the frame shown: where, which way they point on screen (degrees
    /// clockwise from up) and which they are.
    fn planes_on_screen(&self) -> Vec<PlaneOnScreen> {
        if !self.layers.aircraft {
            return Vec::new();
        }
        let (aircraft, placed) = self
            .planes
            .now(Self::now_unix(), self.cam.lat, self.cam.lon);
        let Some(placer) = self.placer() else {
            return Vec::new();
        };
        let picked = self.picked_flight.selected().map(|flight| &*flight.hex);
        // At another time the picked aircraft is where its track had it then.
        let then = self.picked_then();
        let place = |lat: f64, lon: f64, height_km: f64, heading: f64| {
            let at = placer
                .in_the_air(lat, lon, height_km)
                .filter(|&at| placer.contains(at))?;
            // A point a kilometre ahead gives its heading on screen, tilted or not.
            let (ahead_lat, ahead_lon) = globecraft_core::math::destination(lat, lon, heading, 1.0);
            let angle = placer
                .in_the_air(ahead_lat, ahead_lon, height_km)
                .map_or(heading as f32, |(ax, ay)| {
                    (ax - at.0).atan2(-(ay - at.1)).to_degrees()
                });
            Some((at, angle))
        };
        placed
            .iter()
            .filter_map(|at| {
                let plane = &aircraft[at.index];
                let picked = picked == Some(&*plane.hex);
                let ((x, y), angle) = match (picked, &then) {
                    (true, Some(then)) => {
                        place(then.lat, then.lon, then.height_km, then.heading_deg)?
                    }
                    _ => {
                        let feet = plane.altitude_feet.unwrap_or(0.0).max(0.0);
                        let height_km = feet * crate::flights::KM_PER_FOOT;
                        place(at.lat, at.lon, height_km, plane.heading_deg)?
                    }
                };
                Some(PlaneOnScreen {
                    x,
                    y,
                    angle,
                    class: plane.class,
                    hex: plane.hex.to_string(),
                    details: crate::planes::details(plane),
                    picked,
                })
            })
            .collect()
    }

    /// Keeps the place (`lat`, `lon`) as `name` in the user's places; their list.
    pub fn save_place(&mut self, name: &str, lat: f64, lon: f64) -> String {
        if lat.is_finite() && lon.is_finite() {
            let name = name.trim();
            self.my_places.push(globecraft_core::placemark::Placemark {
                name: if name.is_empty() {
                    format!("{lat:.4}, {lon:.4}")
                } else {
                    name.to_owned()
                },
                desc: String::new(),
                lat,
                lon,
                time: None,
            });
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

    /// The user's places: `[{"name","lat","lon"}]`.
    pub fn my_places_json(&self) -> String {
        let list: Vec<_> = self
            .my_places
            .iter()
            .map(|p| serde_json::json!({ "name": p.name, "lat": p.lat, "lon": p.lon }))
            .collect();
        serde_json::Value::Array(list).to_string()
    }

    /// Writes the user's places off the host's thread (failures go to the log).
    fn write_my_places(&self) {
        let mut places = globecraft_core::placemark::Places::default();
        for place in &self.my_places {
            places.push(place.clone());
        }
        let path = self
            .app_dir
            .join(MY_PLACES_FILE)
            .to_string_lossy()
            .into_owned();
        // Writes may finish in any order: one at a time, and only the newest.
        static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        static NEWEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let this = NEWEST.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
        self.runtime.handle().spawn_blocking(move || {
            let _one_at_a_time = WRITING
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if NEWEST.load(std::sync::atomic::Ordering::Acquire) != this {
                return;
            }
            if let Err(error) = globecraft_data::kml::save_kml(&path, &places) {
                globecraft_data::log_line!("Mobile: my places could not be saved: {error}");
            }
        });
    }

    /// What is under the point (`x`, `y`) within a finger's reach: a plane (its
    /// details), the station, a place or the pin; None for the bare globe.
    pub fn marker_at(&self, x: f32, y: f32) -> Option<String> {
        let near = |mx: f32, my: f32| {
            let d = (mx - x).hypot(my - y);
            (d <= MARKER_REACH_POINTS).then_some(d)
        };
        let mut best: Option<(f32, serde_json::Value)> = None;
        let mut offer = |d: Option<f32>, value: serde_json::Value| {
            if let Some(d) = d
                && best.as_ref().is_none_or(|(b, _)| d < *b)
            {
                best = Some((d, value));
            }
        };
        for plane in self.planes_on_screen() {
            let mut details = plane.details;
            details["k"] = "plane".into();
            offer(near(plane.x, plane.y), details);
        }
        for (mx, my, mark) in self.marks_on_screen() {
            offer(
                near(mx, my),
                serde_json::json!({
                    "k": "info", "title": mark.info.title, "lines": mark.info.lines,
                    "url": mark.info.url, "lat": mark.lat, "lon": mark.lon,
                    "follow": mark.info.follow, "norad": mark.info.norad,
                    "board": mark.info.board, "ship": mark.info.ship,
                }),
            );
        }
        if let Some((lat, lon)) = self.station.position(Self::now_unix())
            && let Some((sx, sy)) = self.project(lat, lon)
        {
            offer(
                near(sx, sy),
                serde_json::json!({ "k": "station", "lat": lat, "lon": lon }),
            );
        }
        let files = self.places.iter().map(|place| (place, None));
        let mine = self.my_places.iter().enumerate();
        for (place, mine) in files.chain(mine.map(|(n, place)| (place, Some(n)))) {
            if let Some((px, py)) = self.project(place.lat, place.lon) {
                offer(
                    near(px, py),
                    serde_json::json!({
                        "k": "place", "name": place.name, "desc": place.desc,
                        "lat": place.lat, "lon": place.lon, "mine": mine,
                    }),
                );
            }
        }
        best.map(|(_, value)| value.to_string())
    }

    /// The next answer for the host (search results, passes, places, errors), oldest
    /// first.
    pub fn take_message(&mut self) -> Option<String> {
        (!self.messages.is_empty()).then(|| self.messages.remove(0))
    }

    /// The offline download's progress, while one runs.
    pub fn download_status(&self) -> Option<String> {
        self.offline.status(self.metered)
    }

    /// A link to the view (`globecraft://view?…`) with the place in words, to share.
    pub fn share_text(&self) -> String {
        let link = globecraft_core::view_link::ViewLink {
            lat: self.cam.lat,
            lon: self.cam.lon,
            altitude_km: Some(self.cam.alt),
            heading_deg: Some(self.cam.heading),
            tilt_deg: Some(self.cam.tilt),
            basemap: Some(self.layers.basemap.code().to_owned()),
            ..Default::default()
        };
        let place = self
            .boundaries
            .data
            .country_name_at(self.cam.lat, self.cam.lon, self.lang)
            .map(|name| format!("{name} · "))
            .unwrap_or_default();
        format!(
            "{place}{:.5}, {:.5}\n{}",
            self.cam.lat,
            self.cam.lon,
            link.to_link()
        )
    }

    /// Opens a `globecraft://view` link; false if it is not one.
    pub fn open_link(&mut self, text: &str) -> bool {
        let Ok(link) = globecraft_core::view_link::ViewLink::parse(text) else {
            return false;
        };
        if let Some(code) = &link.basemap {
            self.set_basemap(code);
        }
        let alt = link.altitude_km.unwrap_or(self.cam.alt);
        let flight =
            Flight::new_for_model(self.cam, link.lat, link.lon, alt, EarthModel::default())
                .with_orientation(link.heading_deg, link.tilt_deg)
                .with_duration(FLIGHT_SECS);
        self.flight = Some(flight);
        self.changed = true;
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
