use super::App;
use eframe::egui::{Pos2, Rect};
use globecraft_core::flight::Flight;
use globecraft_core::language::LanguagePreference;
use globecraft_core::layers::MapLayer;
use globecraft_core::{MAX_CAMERA_ALTITUDE_KM, MIN_CAMERA_ALTITUDE_KM};
use std::time::Instant;

/// The navigator's drags and eased turns (roadmap 10.2: one of the feature states
/// split out of `App`).
#[derive(Default)]
pub(super) struct NavState {
    /// The heading ring is being dragged.
    pub(super) ring_drag: bool,
    /// The navigator's tilt thumb is being dragged.
    pub(super) tilt_drag: bool,
    /// Where the navigator leaves room for the street figure, and its scale.
    pub(super) figure_at: Option<(eframe::egui::Pos2, f32)>,
    /// The tilt arc's centre and radius as last drawn, for tests to aim at.
    #[cfg(test)]
    pub(super) tilt_arc: Option<(eframe::egui::Pos2, f32)>,
    /// A navigator cardinal button turns the view to this heading, easing in.
    pub(super) snap_heading: Option<f64>,
}

/// Times the camera distance is corrected toward a wanted height.
const EYE_HEIGHT_REFINEMENTS: usize = 4;

impl App {
    pub(super) fn active_earth_model(&self) -> globecraft_core::earth_model::EarthModel {
        if self.explorer.on_earth() {
            self.settings.earth_model
        } else {
            globecraft_core::earth_model::EarthModel::PerfectSphere
        }
    }
    pub(super) fn set_language_preference(&mut self, preference: LanguagePreference) {
        self.locale.preference = preference;
        self.locale.system = sys_locale::get_locale().unwrap_or_default();
        self.lang = preference.resolve(&self.locale.system);
        globecraft_data::map_names::set_language(self.lang);
        self.saved.writer.language(preference);
        self.status = self.lang.text("app-ready-status").into();
        // No private Explorer field access: keep user state intact on language changes.
    }

    pub(super) fn touch(&mut self) {
        self.frame.last_interact = Instant::now();
    }
    /// A move the user made (a drag, the controls, a camera command, the timeline):
    /// besides drawing motion frames, it stops a tour playing or being pre-rendered.
    pub(super) fn touch_by_user(&mut self) {
        self.touch();
        self.frame.last_input = self.frame.last_interact;
    }

    pub(super) fn fly_to(&mut self, lat: f64, lon: f64, alt: f64) {
        self.fly_to_with_orientation(lat, lon, alt, None, None);
    }

    /// Starts a flight that ends at the requested heading and tilt when given.
    pub(super) fn fly_to_with_orientation(
        &mut self,
        lat: f64,
        lon: f64,
        alt: f64,
        heading_deg: Option<f64>,
        tilt_deg: Option<f64>,
    ) {
        let mut flight = Flight::new_for_model(self.cam, lat, lon, alt, self.active_earth_model())
            .with_orientation(heading_deg, tilt_deg);
        if self.reduce_motion() {
            // Arrive at once instead of flying (HIG: Accessibility, Reduce Motion).
            self.cam = flight.advance(f64::INFINITY);
            self.motion.fly = None;
            self.touch();
        } else {
            self.motion.fly = Some(flight);
        }
    }

    /// Whether to leave out motion people did not drive themselves: the setting, or the
    /// system's Reduce Motion.
    pub(super) fn reduce_motion(&self) -> bool {
        self.settings.appearance.reduce_motion || self.chrome.access.reduce_motion
    }

    pub(super) fn step_fly(&mut self, dt: f64) {
        if let Some(mut flight) = self.motion.fly.take() {
            self.cam = flight.advance(dt);
            self.touch();
            if !flight.is_finished() {
                self.motion.fly = Some(flight);
            }
        }
    }

    pub(super) fn pan(&mut self, dx: f64, dy: f64, height_pts: f32) {
        self.cam
            .pan_for_model(dx, dy, height_pts, self.active_earth_model());
    }
    pub(super) fn zoom(&mut self, factor: f64) {
        self.cam.zoom(factor);
        self.zoom_beyond(factor);
    }

    /// Drawn out on where the globe goes no farther, the view leaves for the solar system
    /// (Julien, 26 Dec 2026); going down to a world lands on its globe again (`space`).
    fn zoom_beyond(&mut self, factor: f64) {
        /// So many times farther, without a pause as long as this.
        const LEAVES_AT: f64 = 1.5;
        const PAUSE_SECS: f32 = 1.0;
        let at_the_end = self.cam.alt >= MAX_CAMERA_ALTITUDE_KM * 0.999;
        let globe = self.explorer.on_globe() && !self.flat_earth.open && !self.space.open;
        if !at_the_end || !globe || factor <= 1.0 {
            self.motion.beyond = None;
            return;
        }
        let before = (self.motion.beyond)
            .filter(|(at, _)| at.elapsed().as_secs_f32() < PAUSE_SECS)
            .map_or(1.0, |(_, times)| times);
        let times = before * factor;
        self.motion.beyond = Some((std::time::Instant::now(), times));
        if times > LEAVES_AT {
            self.motion.beyond = None;
            self.run_reporting("world.solarSystem", serde_json::json!({"on": true}));
        }
    }

    pub(super) fn zoom_at(&mut self, factor: f64, cursor: Option<Pos2>, rect: Rect, aspect: f64) {
        self.cam.zoom_at_over_ground(
            factor,
            cursor,
            rect,
            aspect,
            self.active_earth_model(),
            self.motion.ground_km,
        );
        self.zoom_beyond(factor);
    }

    /// Turns the view about the eye (`Cam::look_around`) over the relief as drawn. A
    /// raise that would miss the ground still turns. Whether the view moved.
    pub(super) fn look_around(&mut self, turn_deg: f64, raise_deg: f64) -> bool {
        let (model, ground_km) = (self.active_earth_model(), self.motion.ground_km);
        self.motion.glide = None;
        self.cam.look_around(turn_deg, raise_deg, model, ground_km)
            || (raise_deg != 0.0
                && turn_deg != 0.0
                && self.cam.look_around(turn_deg, 0.0, model, ground_km))
    }

    /// Looks around so that what was under `from` on the screen is under `to`.
    pub(super) fn look_drag(&mut self, from: Pos2, to: Pos2, rect: Rect) -> bool {
        let basis = self.view_basis((rect.width() / rect.height()) as f64);
        let (model, ground_km) = (self.active_earth_model(), self.motion.ground_km);
        self.motion.glide = None;
        self.cam
            .look_drag(basis.ray(rect, from), basis.ray(rect, to), model, ground_km)
    }

    /// The clouds for the frame to draw from below, while the layer is shown.
    pub(super) fn frame_clouds(&self) -> Option<globecraft_render::clouds::CloudsCfg> {
        if !self.layer(MapLayer::Clouds) || !self.explorer.on_earth() {
            return None;
        }
        Some(globecraft_render::clouds::CloudsCfg {
            map: self.live.maps.cloud_map()?,
            opacity: self.settings.layers.opacity.get(MapLayer::Clouds),
            light: self.cloud_light(),
        })
    }

    /// The moment frames are drawn for (`globecraft_render::view::frame_time`); exact
    /// in a scripted tour that sets the time itself (its time-lapses step by less than
    /// a minute a frame), to the minute while the clock runs live.
    pub(super) fn frame_time(&self) -> f64 {
        globecraft_render::view::frame_time(
            self.scene_unix(),
            self.time.speed() != 0.0 || (self.motion.scripted && !self.time.is_live()),
        )
    }

    /// How the cloud layer is lit: as the globe is (`RenderCfg::sun`, night everywhere
    /// with the night lights and no sun).
    pub(super) fn cloud_light(&self) -> globecraft_render::clouds::CloudLight {
        use globecraft_render::clouds::CloudLight;
        if self.layer(MapLayer::Sunlight) {
            // The sun of the frame's moment, so that a still view keeps its cloud
            // mesh (`LiveMaps::draw_clouds`).
            let (lat, lon) = globecraft_core::math::subsolar(self.frame_time());
            CloudLight::Sun(globecraft_core::math::ll_to_v3(lat, lon))
        } else if self.layer(MapLayer::NightLights) {
            CloudLight::Night
        } else {
            CloudLight::Even
        }
    }

    /// The view as drawn: the camera around the ground point raised to the terrain.
    pub(super) fn view_basis(&self, aspect: f64) -> globecraft_core::camera::Basis {
        self.cam
            .basis_over_ground(aspect, self.active_earth_model(), self.motion.ground_km)
    }

    /// How high the camera is above sea level (km): what the status bar shows. The
    /// camera's `alt` is its distance from the point it looks at, which changes as
    /// it tilts and looks around while the camera stays (user, 2026-11-19).
    pub(super) fn eye_height_km(&self) -> f64 {
        globecraft_render::clouds::eye_height_km(&self.view_basis(1.0))
    }

    /// The camera's height as it is told: over the sea on the Earth; on another world, of
    /// which half may lie under its zero level, over the ground below it, km there.
    pub(super) fn told_height_km(&self) -> f64 {
        (self.eye_height_km() - self.ground_under_eye_km()) * self.world_scale()
    }

    /// The camera distance at which `told_height_km` is `height_km`.
    pub(super) fn alt_for_told_height(&self, height_km: f64) -> f64 {
        self.alt_for_eye_height(height_km / self.world_scale() + self.ground_under_eye_km())
    }

    /// How high another world's ground is under the camera, as drawn; 0 on the Earth.
    fn ground_under_eye_km(&self) -> f64 {
        const ZOOM: u8 = 14;
        if self.world().is_none() || !self.terrain_active() {
            return 0.0;
        }
        let (lat, lon) = self
            .active_earth_model()
            .geometry()
            .coordinates(self.view_basis(1.0).c);
        let metres = self.tiles.cache.loaded_elevation_m(lat, lon, ZOOM);
        f64::from(metres.unwrap_or_default()) / METERS_PER_KM
            * f64::from(self.relief_exaggeration())
    }

    /// The camera distance that puts the camera `height_km` above sea level, along
    /// its line of sight to the point it looks at.
    pub(super) fn alt_for_eye_height(&self, height_km: f64) -> f64 {
        let ground = self.motion.ground_km;
        let mut cam = self.cam;
        // Near the ground the height grows with the distance; the Earth's curve
        // bends that a little far up, so the rule of three is applied a few times.
        for _ in 0..EYE_HEIGHT_REFINEMENTS {
            let height = globecraft_render::clouds::eye_height_km(&cam.basis_over_ground(
                1.0,
                self.active_earth_model(),
                ground,
            ));
            let above = height - ground;
            if above <= 0.0 || (height - height_km).abs() < 1e-6 {
                break;
            }
            cam.alt = (cam.alt * (height_km - ground).max(0.0) / above)
                .clamp(MIN_CAMERA_ALTITUDE_KM, MAX_CAMERA_ALTITUDE_KM);
        }
        cam.alt
    }

    /// Relief under the overlays, when terrain is drawn.
    pub(super) fn overlay_ground(&self) -> Option<globecraft_render::overlays::OverlayGround> {
        self.terrain_active()
            .then(|| globecraft_render::overlays::OverlayGround {
                exaggeration: self.relief_exaggeration(),
                generation: self.tiles.cache.elevation_generation(),
            })
    }

    /// What the displayed frame's relief needs to raise points onto the ground: the
    /// tile cache, the relief setting of that frame, and the camera altitude. `None`
    /// setting while relief is off. Owned, so callers can still change the app.
    pub(super) fn ground_source(&self) -> GroundSource {
        GroundSource {
            cache: self.tiles.cache.clone(),
            ground: self.frame.renderer.displayed_ground(self.overlay_ground()),
            altitude_km: self.cam.alt,
        }
    }

    /// The vertical exaggeration relief is drawn with: the setting's, flattened as
    /// the camera rises toward `TERRAIN_MAX_ALTITUDE_KM`.
    pub(super) fn relief_exaggeration(&self) -> f32 {
        self.settings.layers.terrain_exaggeration.clamp(
            globecraft_render::MIN_EXAGGERATION,
            globecraft_render::MAX_EXAGGERATION,
        ) * globecraft_render::relief_fade(self.cam.alt, self.settings.smooth_relief)
    }

    /// Whether relief is drawn for the current view: by the same altitude as the frame
    /// fades it (`lidar_terrain`). Counted twice for how far another world's mountains
    /// reach, the names and the view stood on Mars' volcanoes from 1,800 km up, where the
    /// picture had been flat from 480 km (Ascraeus Mons, Julien, 28 Dec 2026).
    pub(super) fn terrain_active(&self) -> bool {
        self.layer(MapLayer::Terrain)
            && self.cam.alt
                <= globecraft_render::relief_max_altitude_km(self.settings.smooth_relief)
            && (self.explorer.on_earth()
                || (self.world()).is_some_and(globecraft_data::tiles::worlds::has_heights))
            && !self.flat_earth.open
            && !self.night.open
            && !self.space.open
    }

    /// Moves the looked-at point onto the terrain under the view centre, and keeps a
    /// tilted camera above the terrain beneath it.
    pub(super) fn follow_ground(&mut self, ctx: &eframe::egui::Context) {
        if self.motion.scripted {
            return;
        }
        let exaggeration = f64::from(self.relief_exaggeration());
        let ground_km = |app: &Self, lat: f64, lon: f64, zoom: u8| {
            app.tiles
                .cache
                .elevation_m(lat, lon, zoom)
                .map(|metres| f64::from(metres) / METERS_PER_KM * exaggeration)
        };
        // About a tile across the view: the height of what is looked at, not of
        // single rocks.
        let zoom = (EARTH_CIRCUMFERENCE_KM / self.cam.alt.max(0.05))
            .log2()
            .clamp(0.0, 15.0) as u8;
        // The looked-at point moves along the line of sight onto the first ground
        // the line meets, so the picture stays still; off relief, back to sea level.
        let rise = if self.terrain_active() {
            // Asks for the elevation tile under the point; the search only reads
            // what is loaded, so it does not request tiles all along the line.
            let under_point = ground_km(self, self.cam.lat, self.cam.lon, zoom);
            let cache = &self.tiles.cache;
            let hit = self.cam.sight_hit(self.motion.ground_km, |lat, lon| {
                cache
                    .loaded_elevation_m(lat, lon, zoom)
                    .map(|metres| f64::from(metres) / METERS_PER_KM * exaggeration)
            });
            // The point inside the ground where it stands, by more than a finer tile
            // changes it: a jump to a mountain (search, a flight, a link) leaves it
            // at sea level and the camera inside the rock, where the view stayed
            // black; finer tiles arriving there raise the ground under it again. It
            // goes straight up onto the ground, the camera with it.
            let off_by = BURIED_KM + self.cam.alt * BURIED_PER_KM;
            // While the line of sight meets ground the point slides along it (the
            // picture stays still), unless it is buried deeper than the camera is far:
            // only a jump leaves it that deep. Snapped straight up whenever it lay a
            // few tens of metres in the ground, a point beside a cliff jumped up and
            // down frame after frame as finer terrain came in, and the view with it
            // (Julien's Grand Canyon recording, 8 Dec 21:59).
            let buried = under_point.filter(|ground| {
                *ground > self.motion.ground_km + off_by
                    && (hit.is_none() || *ground > self.motion.ground_km + self.cam.alt)
            });
            // Likewise a jump from mountains to lowland left it in the air at the
            // mountains' height, where the line of sight meets no ground, and the
            // camera that far too high (Bremen at 0.4 km after the Alps showed 3.2 km,
            // 2026-12-02): it goes straight down onto the ground.
            let floating = under_point.filter(|ground| *ground < self.motion.ground_km - off_by);
            match (buried, hit, floating) {
                (Some(ground), _, _) | (None, None, Some(ground)) => {
                    self.motion.ground_km = ground;
                    ctx.request_repaint();
                    0.0
                }
                (None, Some(rise), _) => rise,
                (None, None, None) => 0.0,
            }
        } else {
            -self.motion.ground_km
        };
        // While the heading or tilt changes the view turns about the looked-at point:
        // moving it onto a ridge that came between swung the camera about (user's
        // recording, 2026-11-17). It is placed again once they hold.
        let orbit = (self.cam.heading, self.cam.tilt);
        if orbit != self.motion.orbit_seen {
            self.motion.orbit_seen = orbit;
            self.motion.orbit_changed = Some(Instant::now());
        }
        let orbiting = self
            .motion
            .orbit_changed
            .is_some_and(|changed| changed.elapsed() < ORBIT_HOLD)
            && self.terrain_active();
        if orbiting {
            ctx.request_repaint_after(ORBIT_HOLD);
        } else if rise.abs() > GROUND_SETTLED_KM {
            self.motion.ground_km += self.cam.slide_target(rise);
            ctx.request_repaint();
        } else if !self.terrain_active() {
            self.motion.ground_km = 0.0;
        }
        if !self.terrain_active() || self.cam.tilt <= 0.0 {
            return;
        }
        // The camera's own position and the terrain under it.
        let basis = self.view_basis(1.0);
        let geometry = self.active_earth_model().geometry();
        let (lat, lon) = geometry.coordinates(basis.c);
        let surface = geometry.position(lat, lon);
        let camera_km = (basis.c - surface).length() * globecraft_core::EARTH_RADIUS_KM;
        // The ground under the camera and round it, at the relief's finest level: a
        // steep wall beside it counts too. Read a tile across the view, a cliff the
        // relief draws from 1 m terrain let the camera into the rock, where the
        // picture filled with a blur (Julien's Grand Canyon recording, 8 Dec 21:59).
        let metres_per_degree_lon = METERS_PER_DEGREE_LAT * lat.to_radians().cos().max(0.01);
        let Some(below_km) = CLEARANCE_AROUND
            .iter()
            .filter_map(|(east, north)| {
                let (east_m, north_m) = (east * CLEARANCE_RADIUS_M, north * CLEARANCE_RADIUS_M);
                ground_km(
                    self,
                    lat + north_m / METERS_PER_DEGREE_LAT,
                    lon + east_m / metres_per_degree_lon,
                    CLEARANCE_ZOOM,
                )
            })
            .reduce(f64::max)
        else {
            return;
        };
        let lacking = below_km + MIN_GROUND_CLEARANCE_KM - camera_km;
        if lacking > 0.0 {
            // Back away along the view line until the camera clears the ground.
            let rise_per_km = self.cam.tilt.to_radians().cos().max(MIN_RISE_PER_KM);
            self.cam.alt += lacking / rise_per_km;
            ctx.request_repaint();
        }
    }
}

const METERS_PER_KM: f64 = 1000.0;
const EARTH_CIRCUMFERENCE_KM: f64 = 40_075.0;
/// The looked-at point lies this far inside the ground (km, plus `BURIED_PER_KM`
/// of the camera's distance) before it is lifted straight out rather than slid
/// along the line of sight: more than a finer elevation tile changes it.
const BURIED_KM: f64 = 0.02;
const BURIED_PER_KM: f64 = 0.02;
/// After the heading or tilt last changed, the looked-at point stays put this long: a
/// turning drag that pauses for a frame is still turning.
const ORBIT_HOLD: std::time::Duration = std::time::Duration::from_millis(250);
/// The looked-at point moves only when it is off the ground by more than this.
const GROUND_SETTLED_KM: f64 = 0.0005;
/// A tilted camera stays at least this high above the terrain beneath it: enough
/// not to look through a slope (150 m until 2026-11-16, which kept the camera out
/// of valleys).
const MIN_GROUND_CLEARANCE_KM: f64 = 0.01;
/// The camera keeps its clearance from the ground this far round it too (metres)...
const CLEARANCE_RADIUS_M: f64 = 30.0;
/// ...at these points (unit offsets east and north): under it and eight round it.
const CLEARANCE_AROUND: [(f64, f64); 9] = [
    (0.0, 0.0),
    (1.0, 0.0),
    (-1.0, 0.0),
    (0.0, 1.0),
    (0.0, -1.0),
    (0.7, 0.7),
    (0.7, -0.7),
    (-0.7, 0.7),
    (-0.7, -0.7),
];
/// The level the clearance reads: the relief's finest (`DEM_MAX_ZOOM`, ~0.4 m a texel).
const CLEARANCE_ZOOM: u8 = 17;
const METERS_PER_DEGREE_LAT: f64 = 111_320.0;
/// Steepest tilt considered when backing away (cos 85°, `MAX_TILT_DEG`), so the step
/// stays finite.
const MIN_RISE_PER_KM: f64 = 0.087;

/// See [`App::ground_source`].
pub(super) struct GroundSource {
    cache: std::sync::Arc<globecraft_data::tiles::TileCache>,
    ground: Option<globecraft_render::overlays::OverlayGround>,
    altitude_km: f64,
}
impl GroundSource {
    /// The relief the heights are for (its exaggeration and elevation generation).
    pub(super) fn ground(&self) -> Option<globecraft_render::overlays::OverlayGround> {
        self.ground
    }
    pub(super) fn heights(&self) -> Option<globecraft_render::overlays::GroundHeights<'_>> {
        globecraft_render::overlays::GroundHeights::new(
            Some(&self.cache),
            self.ground,
            self.altitude_km,
        )
    }
    /// The ground under screen point `pos`: on the relief when it is drawn (roadmap
    /// 1.10), else on the surface.
    pub(super) fn pick(
        &self,
        basis: &globecraft_core::camera::Basis,
        rect: eframe::egui::Rect,
        pos: eframe::egui::Pos2,
    ) -> Option<(f64, f64)> {
        match self.heights() {
            Some(heights) => globecraft_render::overlays::pick_on_ground(
                basis,
                rect,
                pos,
                &heights,
                globecraft_render::overlays::Ground::max_height(&heights),
            ),
            None => basis.pick(rect, pos),
        }
    }
}
