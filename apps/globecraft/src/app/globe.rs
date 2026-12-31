use super::App;
use super::render_wake;
use super::render_wake::WakeOutcome;
use super::rendering::RenderSize;
use super::{OVERVIEW_WARMUP_ALTITUDE_KM, PAN_SPEED_POINTS_PER_SECOND};
use eframe::egui::{self, Align2, Color32, FontId, Key, PointerButton, Pos2, Rect, Sense, Stroke};
use globecraft_core::camera::{Basis, Cam};
use globecraft_core::layers::MapLayer;
use globecraft_core::math::{now_unix, wrap_lon};
use globecraft_data::tiles::Provider;
use globecraft_render::overlays::LabelSpace;
use std::time::{Duration, Instant};
pub(super) mod drop_bin;
mod place_input;
mod ruler_input;

/// A new frame of the view on screen fades in over the old one for this long
/// (roadmap 1.6: arriving tiles and the sharp frame after motion no longer pop in).
/// Relief growing in is drawn again this often.
const RELIEF_FADE_STEP: Duration = Duration::from_millis(40);
/// A window resize is over once the size has held still this long: then one frame of
/// the new size is rendered.
const WINDOW_RESIZE_SETTLE: Duration = Duration::from_millis(120);
/// While the window is resized, without the screen's size: frames this many times as
/// wide as the globe's area.
const RESIZE_RENDER_WIDTH: f32 = 2.0;
/// The shown frame covers the globe's area when it falls short by no more than this.
const COVERED_SLACK_POINTS: f32 = 0.5;
pub(super) const FRAME_FADE: Duration = Duration::from_millis(250);
const DRAG_HEADING_DEG_PER_POINT: f64 = 0.3;
/// Right-drag or Shift+drag up and down tilts the view.
const DRAG_TILT_DEG_PER_POINT: f64 = 0.25;
/// A turn-or-tilt drag is one or the other once it has gone this far.
const TURN_DRAG_DECIDED_POINTS: f32 = 6.0;
/// Shift+scroll (a laptop's two-finger scroll) tilts the view.
const SCROLL_TILT_DEG_PER_POINT: f64 = 0.15;
/// Shift+Up and Shift+Down tilt the view.
const KEY_TILT_DEG_PER_SECOND: f64 = 40.0;
const SCROLL_ZOOM_RATE_PER_POINT: f64 = 0.0025;
/// Holding + or - changes the altitude by e^1.2 (about 3.3×) per second.
const KEY_ZOOM_RATE_PER_SECOND: f64 = 1.2;
/// A pinch smaller than this (relative change of the zoom factor) is ignored.
const PINCH_ZOOM_DEADBAND: f64 = 1e-4;
const POINT_FLY_ALTITUDE_RATIO: f64 = 0.35;
const MIN_POINT_FLY_ALTITUDE_KM: f64 = 0.3;
const AUTO_ROTATE_DEG_PER_SECOND: f64 = 6.0;
// Lower resolution while interacting; recover full resolution after the idle delay.
// A drag held still keeps the lower resolution (`dragged`): the delay covers the gap
// after a release, a scroll step or a key. 250 ms put the sharp frame half a second
// after a turn over the Alps stopped on an M1 (250 + 230 ms to draw it); 150
// (2026-11-26).
const IDLE_RENDER_DELAY: Duration = Duration::from_millis(150);
/// Relief growing in renders at the lighter size this long after the view last moved
/// (the tiles of a new view), at full size after.
const LIGHT_RELIEF_GROWTH_AFTER_MOVE: Duration = Duration::from_secs(2);
const OVERVIEW_WARMUP_POLL_INTERVAL: Duration = Duration::from_millis(100);

impl App {
    /// The imagery source a tile warmup loads, with the releases on screen: the shown
    /// Wayback release (0 for other sources) and the swipe compare's, if any.
    fn warmup_releases(&self) -> (Provider, Vec<u16>) {
        let provider = self.effective_provider();
        let mut releases = vec![self.imagery_source().1];
        if let Some(compare) = self.active_compare() {
            releases.push(compare.index as u16);
        }
        (provider, releases)
    }

    pub(super) fn globe_view(&mut self, ui: &mut egui::Ui) {
        // A pre-rendered tour playing takes the globe's place: nothing is drawn under it.
        if self.draw_tour_video(ui) {
            return;
        }
        let lg = self.lang;
        let viewport = ui.available_rect_before_wrap();
        let rect = shown_rect(self.frame.renderer.displayed_rect(), viewport);
        let resp = ui.allocate_rect(viewport, Sense::click_and_drag());
        let ppp = ui.pixels_per_point();
        let aspect = (rect.width() / rect.height()) as f64;

        // A ruler handle first, then a placemark, then the selected picture on the
        // ground: each holds the pointer.
        let ruler_captured = self.edit_ruler(ui, &resp, rect, aspect)
            || self.drag_placemark(ui, &resp, rect, aspect)
            || self.drag_overlay(ui, &resp, rect, aspect);
        if !ruler_captured {
            self.delete_hovered_place(ui, &resp, rect, aspect);
        }

        // ── input
        // Press and hold opens "What's here?"; once it has, the press neither pans nor
        // clicks.
        let press = {
            let (down, pos, now) =
                ui.input(|i| (i.pointer.primary_down(), i.pointer.interact_pos(), i.time));
            let on_globe = down && resp.is_pointer_button_down_on() && !ruler_captured;
            self.pointer.long_press.update(on_globe, pos, now)
        };
        if let Some(secs) = press.wake_in_secs {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(secs));
        }
        let interacting = if self.walks() {
            self.walk_input(ui, &resp, rect)
        } else if self.flies() {
            self.fly_input(ui, &resp, rect)
        } else {
            self.navigation_input(ui, &resp, rect, ruler_captured, press.swallow)
        };
        // While the side pane slides or its edge is dragged the globe renders at the
        // width it has with the pane shut, centred: the view's vertical angle is
        // fixed, so that one frame is exact for every narrower width, and the slide
        // or the drag needs no new frame (user, 2026-11-21: a new frame came too late
        // for a 0.2 s slide, and black bars showed until it did).
        let window_resized =
            viewport.size() != self.frame.last_globe_size && !self.frame.pane_moving;
        self.frame.last_globe_size = viewport.size();
        if window_resized && self.frame.texture.is_some() {
            self.frame.window_resized_at = Some(Instant::now());
        }
        // While the window is being resized the last frame is shown scaled to the new
        // size (`shown_rect`), and one frame of the new size follows once the size
        // holds still. A frame for every step of the resize (each a new size, read
        // back from the graphics card and uploaded again) made the resize lag (user,
        // 2026-11-21). A window growing wider then showed black at the sides until
        // that frame came (Julien, 2026-11-26: laggy "mostly when expanding"): a frame
        // as wide as the screen is drawn when the shown one no longer covers the
        // globe, and the window grows into it as into the pane's.
        let window_resizing = self
            .frame
            .window_resized_at
            .map(|at| at.elapsed())
            .filter(|&since| since < WINDOW_RESIZE_SETTLE);
        if window_resizing.is_none() {
            self.frame.window_resized_at = None;
        }
        let render_rect = if self.frame.pane_moving {
            let full = ui.ctx().content_rect().width().max(viewport.width());
            Rect::from_center_size(viewport.center(), egui::vec2(full, viewport.height()))
        } else if window_resizing.is_some() {
            let screen = ui
                .ctx()
                .input(|input| input.viewport().monitor_size)
                .map_or(viewport.width() * RESIZE_RENDER_WIDTH, |size| size.x);
            let wide = screen.max(viewport.width());
            Rect::from_center_size(viewport.center(), egui::vec2(wide, viewport.height()))
        } else {
            viewport
        };
        let resized = render_rect.size() != self.frame.last_viewport;
        self.frame.last_viewport = render_rect.size();
        if interacting || resp.dragged() {
            self.touch_by_user();
        } else if resized {
            self.touch();
        }
        // The shown frame covers the globe's area across: a resize waits for the size
        // to hold still.
        let covered = rect.min.x <= viewport.min.x + COVERED_SLACK_POINTS
            && rect.max.x >= viewport.max.x - COVERED_SLACK_POINTS;

        let basis = self.view_basis(aspect);
        // ── rendering
        let relief = self.terrain_active();
        // Relief that just arrived grows in: the view is drawn again for each step
        // of it, also at rest.
        let relief_step = if relief && self.settings.smooth_relief {
            self.tiles.cache.elevation_fade_step(RELIEF_FADE_STEP)
        } else {
            0
        };
        if relief_step != 0 {
            ui.ctx().request_repaint_after(RELIEF_FADE_STEP);
        }
        // Growing relief renders like a moving camera, at the lighter size: at
        // full size a frame took as long as the whole growth, which then showed as
        // one late jump (seen on a probe and reported by the user, 2026-11-16).
        // A playing time moves the sun every frame: it too renders like a moving
        // camera.
        // Only soon after the view moved, though: in a view left still, tile after
        // tile growing in made every other frame the lighter one, and the relief
        // flashed coarse and sharp for as long as tiles came (Julien's recording of
        // 12 Dec 2026, Greenland): there they grow in at full size.
        let still_for = self.frame.last_interact.elapsed();
        let idle = still_for > IDLE_RENDER_DELAY
            && !resp.dragged()
            && self.time.speed() == 0.0
            && (relief_step == 0 || still_for > LIGHT_RELIEF_GROWTH_AFTER_MOVE);
        let render_aspect = (render_rect.width() / render_rect.height()) as f64;
        // Without a setting, moving relief frames shrink while slow, as on the phone.
        let motion_scale = if relief {
            self.settings.motion_resolution_relief.or_else(|| {
                Some(globecraft_render::view::relief_motion_scale(
                    self.frame.renderer.motion_step,
                ))
            })
        } else {
            self.settings.motion_resolution
        };
        // The quality setting draws the frame with fewer pixels than the screen's.
        let raster_ppp = globecraft_render::view::quality_pixels_per_point(
            render_rect.size(),
            ppp,
            self.settings.render_quality.max_height_px(),
        );
        let (w, h) = globecraft_render::view::raster_size(
            render_rect.size(),
            raster_ppp,
            idle,
            relief,
            motion_scale,
        );
        self.frame.raster_scale = (w as f32 / (render_rect.width() * ppp).max(1.0)).min(1.0);
        let keys = globecraft_render::view::RasterView {
            camera: self.cam,
            model: self.active_earth_model(),
            width: w,
            height: h,
            aspect: render_aspect,
            provider: self.effective_provider(),
            release_index: usize::from(self.imagery_source().1).max(self.wayback.index),
            compare: self.active_compare().map(|compare| compare.index),
            lidar: self.lidar_relief().map(|lidar| lidar.grey),
            grid: self.layer(MapLayer::Grid),
            atmosphere: self.layer(MapLayer::Atmosphere),
            terrain: relief,
            // The setting, not the height relief is drawn at: that one changes with the
            // altitude (`relief_fade`), and this key is also the presentation key, so
            // every frame finished while zooming through the fade was thrown away as
            // out of date and the view froze there (user, 2026-11-17). The altitude is
            // in the key already.
            terrain_exaggeration: self.settings.layers.terrain_exaggeration,
            smooth_relief: self.settings.smooth_relief,
            ground_km: self.motion.ground_km,
            sunlight: self.layer(MapLayer::Sunlight),
            night_lights: self
                .layer(MapLayer::NightLights)
                .then(|| self.night_lights_edition()),
            sky: self.sky_ready(),
            stars: self.layer(MapLayer::Stars),
            // A new map raises the live maps' generation (so does the radar's).
            clouds: self
                .frame_clouds()
                .map(|clouds| (clouds.opacity.to_bits(), self.live.maps.generation())),
            glint: (self.layer(MapLayer::Sunlight) && self.live.maps.water_map().is_some())
                .then(|| self.live.maps.generation()),
            aurora: self
                .frame_aurora()
                .map(|aurora| (aurora.opacity.to_bits(), aurora.grid.forecast.to_bits())),
            polar_day: self.polar_day(),
        }
        // The app's time, not the clock's: moved on the timeline or played, the sun,
        // the night and the clouds change with it while the camera holds (they changed
        // only while it moved, user 2026-11-19).
        .keys(self.frame_time());
        let state = keys.state.wrapping_add(relief_step);
        let generation = self.tiles.cache.generation();
        let presentation = keys.presentation;
        self.frame.view_key = presentation;
        self.poll_render(presentation, ui);
        let rect = shown_rect(self.frame.renderer.displayed_rect(), viewport);

        let pick_basis = self.frame.renderer.picking_basis(basis);
        let ground = self.ground_source();
        let pick = |p: egui::Pos2| ground.pick(&pick_basis, rect, p);
        self.pointer.cursor = resp
            .hover_pos()
            .filter(|p| rect.contains(*p))
            .and_then(pick);

        let start_ruler_path = self.measure.on && ruler_input::starts_new_path(&resp);
        if let Some((lat, lon)) = press.fire_at.filter(|p| rect.contains(*p)).and_then(pick) {
            self.run_reporting("ui.here", serde_json::json!({"lat": lat, "lon": lon}));
        }
        if press.swallow {
            // The long press's own release is not a click.
        } else if self.flies() {
            // Nothing is picked from the cockpit.
        } else if self.walks()
            && resp.clicked()
            && let Some(at) = resp.interact_pointer_pos().filter(|p| rect.contains(*p))
            && self.street_photo_at(at).is_none()
        {
            if let Some(place) = pick(at) {
                self.walk_to(place);
            }
        } else if !ruler_captured && !start_ruler_path && resp.double_clicked() {
            if let Some((la, lo)) = resp
                .interact_pointer_pos()
                .filter(|p| rect.contains(*p))
                .and_then(pick)
            {
                self.fly_to(
                    la,
                    lo,
                    (self.cam.alt * POINT_FLY_ALTITUDE_RATIO).max(MIN_POINT_FLY_ALTITUDE_KM),
                );
            }
        } else if !ruler_captured
            && resp.clicked()
            && !self.measure.on
            && self.layer(MapLayer::Satellites)
            && let Some(norad) = resp
                .interact_pointer_pos()
                .filter(|p| rect.contains(*p))
                .and_then(|p| self.picked.satellite.at(p, self.settings.map_scale))
                .map(str::to_owned)
        {
            self.run_reporting("satellite.select", serde_json::json!({"norad": norad}));
        } else if !ruler_captured
            && resp.clicked()
            && !self.measure.on
            && let Some(world) = self.world()
        {
            if let Some(at) = resp.interact_pointer_pos().filter(|p| rect.contains(*p)) {
                self.click_world(world, at);
            }
        } else if !ruler_captured
            && resp.clicked()
            && !self.measure.on
            && self.layer(MapLayer::Vessels)
            && let Some(mmsi) = resp
                .interact_pointer_pos()
                .filter(|p| rect.contains(*p))
                .and_then(|p| self.picked.vessel.at(p, self.settings.map_scale))
                .map(str::to_owned)
        {
            self.run_reporting("vessel.select", serde_json::json!({"mmsi": mmsi}));
        } else if !ruler_captured
            && resp.clicked()
            && !self.measure.on
            && self.layer(MapLayer::Flights)
            && let Some(plane) = resp
                .interact_pointer_pos()
                .filter(|p| rect.contains(*p))
                .and_then(|p| self.live.aircraft_overlay.flight_at(p))
        {
            self.run_reporting(
                "flight.select",
                serde_json::json!({"hex": &*plane.hex, "callsign": plane.callsign.trim()}),
            );
        } else if !ruler_captured
            && resp.clicked()
            && !self.measure.on
            && let Some(photo) = resp
                .interact_pointer_pos()
                .filter(|p| rect.contains(*p))
                .and_then(|p| self.street_photo_at(p))
        {
            let params = serde_json::json!({
                "source": super::street_photos::source_code(photo.source),
                "id": &*photo.id,
            });
            self.run_reporting("photo.select", params);
        } else if !ruler_captured
            && resp.clicked()
            && !self.measure.on
            && let Some((lat, lon)) = resp
                .interact_pointer_pos()
                .filter(|p| rect.contains(*p) && self.street_road_at(*p))
                .and_then(pick)
        {
            // A road with photos, from higher than the photos themselves are known.
            let params = serde_json::json!({"lat": lat, "lon": lon});
            self.run_reporting("photo.near", params);
        } else if !ruler_captured
            && resp.clicked()
            && !self.measure.on
            && let Some(click) = resp
                .interact_pointer_pos()
                .filter(|p| rect.contains(*p))
                .and_then(|p| self.webcam_click(p))
        {
            match click {
                super::webcams::WebcamClick::Camera(source, id) => {
                    let params = serde_json::json!({"source": source, "id": &*id});
                    self.run_reporting("webcam.select", params);
                }
                super::webcams::WebcamClick::Group {
                    lat,
                    lon,
                    altitude_km,
                } => {
                    let params =
                        serde_json::json!({"lat": lat, "lon": lon, "altitude_km": altitude_km});
                    self.run_reporting("camera.flyTo", params);
                }
            }
        } else if !ruler_captured
            && resp.clicked()
            && (!self.measure.on || self.places.editing.is_some())
            && resp
                .interact_pointer_pos()
                .filter(|p| rect.contains(*p))
                .is_some_and(|at| self.click_places(rect, aspect, at))
        {
            // A path or polygon was picked: its points are being edited.
        } else if !ruler_captured
            && resp.clicked()
            && !self.measure.on
            && let Some(code) = resp
                .interact_pointer_pos()
                .filter(|p| rect.contains(*p))
                .and_then(|p| self.airport_at(&basis, rect, p))
        {
            // Last of the things on the map: an airport's board (F8).
            self.run_reporting("airport.board", serde_json::json!({"code": code}));
        } else if !ruler_captured && resp.clicked() && !self.measure.on {
            // A click beside the planes, ships and satellites closes what was selected
            // (the places' selection was cleared above).
            if self.picked.flight.selected().is_some() {
                self.run_reporting("flight.clear", serde_json::json!({}));
            }
            if self.picked.satellite.selected().is_some() {
                self.run_reporting("satellite.clear", serde_json::json!({}));
            }
            if self.picked.vessel.selected().is_some() {
                self.run_reporting("vessel.clear", serde_json::json!({}));
            }
        } else if !ruler_captured
            && resp.clicked()
            && self.measure.on
            && let Some(pt) = resp
                .interact_pointer_pos()
                .filter(|p| rect.contains(*p))
                .and_then(pick)
        {
            self.measure.paths.add_point(pt, start_ruler_path);
        }
        // On touch screens egui opens the context menu on its own, longer, long touch:
        // the card has opened by then.
        let menu_suppressed = press.swallow && resp.secondary_clicked();
        if resp.secondary_clicked() && !menu_suppressed {
            self.pointer.menu_pick = resp
                .interact_pointer_pos()
                .filter(|p| rect.contains(*p))
                .and_then(pick);
        }

        // What this pass owes the frame pipeline: a render now, a scheduled
        // wake-up for tiles arriving inside the redraw horizon, or nothing.
        // `changed_before` preserves the pre-decision marker for tile request
        // prioritization, which runs after the pass consumed its own result.
        let changed_before = self.frame.wake.changed(generation);
        let outcome = self.frame.wake.decide(
            render_wake::RenderPass {
                state,
                generation,
                tiles_changed: self.frame.renderer.tiles_changed(&self.tiles.cache),
                has_texture: self.frame.texture.is_some(),
                needs_first_frame: self.frame.texture.is_none() && self.frame.renderer.is_idle(),
                // The panes do not animate, so the view is always at rest.
                at_rest: true,
            },
            self.frame.last_state,
            Some(self.frame.last_render.elapsed()),
        );
        let outcome = match (outcome, window_resizing) {
            (WakeOutcome::Submit, Some(since)) if covered => {
                WakeOutcome::Defer(WINDOW_RESIZE_SETTLE - since)
            }
            (outcome, _) => outcome,
        };
        match outcome {
            WakeOutcome::Submit => {
                let lod_scale = globecraft_render::view::render_scale(
                    render_rect.size(),
                    raster_ppp,
                    idle,
                    relief,
                    motion_scale,
                );
                self.request_render(
                    RenderSize {
                        width: w,
                        height: h,
                        lod_scale,
                    },
                    render_aspect,
                    presentation,
                    render_rect,
                    ppp,
                );
                self.frame.last_state = state;
                self.frame.last_render = Instant::now();
            }
            WakeOutcome::Defer(remaining) => ui.request_repaint_after(remaining),
            WakeOutcome::Pause | WakeOutcome::Settled => {}
        }
        if state == self.frame.last_state && self.frame.renderer.is_idle() {
            let refill = changed_before && !matches!(outcome, WakeOutcome::Submit);
            self.frame
                .renderer
                .refill_requests(&self.tiles.cache, refill, ui);
        }
        if !idle {
            ui.request_repaint();
        }
        self.pump_warmups(ui, idle, state, h, render_aspect);

        // ── drawing
        let backdrop = ui.painter_at(viewport);
        backdrop.rect_filled(viewport, 0.0, Color32::BLACK);
        // Where the shown frame leaves part of the view open (the window made wider,
        // the pane shut at once with Reduce Motion on), the same frame enlarged to
        // cover it fills the gap until the frame of the new size comes, instead of
        // black bars.
        if let Some(tex) = &self.frame.texture
            && !rect.contains_rect(viewport)
            && rect.width() > 0.0
            && rect.height() > 0.0
        {
            let cover = (viewport.width() / rect.width()).max(viewport.height() / rect.height());
            backdrop.image(
                tex.id(),
                Rect::from_center_size(viewport.center(), rect.size() * cover),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, self.frame.texture_screen)),
                Color32::WHITE,
            );
        }
        // Until a matching frame arrives, clip the previous view at its original
        // size rather than stretching its texture and projected overlays.
        let painter = ui.painter_at(rect);
        let fade = self
            .frame
            .fade_started
            .map(|started| {
                started.elapsed().as_secs_f32() / self.frame.fade_length.as_secs_f32().max(1e-3)
            })
            .filter(|&progress| progress < 1.0);
        if fade.is_none() {
            self.frame.fade_started = None;
        }
        if let Some(sky) = &self.frame.renderer.displayed_sky_behind {
            self.frame.sky_layer.draw(ui.ctx(), &painter, rect, sky);
        }
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        // The screen's part of a frame: its upper rows, where it reaches below the
        // screen (`roofs_below`).
        let screen_of = |share: f32| Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, share));
        let (shown, faded) = (
            screen_of(self.frame.texture_screen),
            screen_of(self.frame.fade_from_screen),
        );
        if let (Some(progress), Some(from)) = (fade, &self.frame.fade_from) {
            ui.ctx().request_repaint();
            if let Some(tex) = &self.frame.texture {
                // Eased, so the change starts and ends gently.
                let alpha = progress * progress * (3.0 - 2.0 * progress);
                // old × (1 − alpha) + new × alpha, with the sky behind seen through
                // what the two leave open. Drawn one over the other, both frames'
                // glow over the sky layer added up and the air flashed at every
                // fade (user, 2026-11-17).
                let (old, new) = ((255.0 * (1.0 - alpha)) as u8, (255.0 * alpha) as u8);
                painter.image(
                    from.id(),
                    rect,
                    faded,
                    Color32::from_rgba_premultiplied(old, old, old, 255),
                );
                // Alpha 0: added on top, it hides nothing.
                painter.image(
                    tex.id(),
                    rect,
                    shown,
                    Color32::from_rgba_premultiplied(new, new, new, 0),
                );
            } else {
                painter.image(from.id(), rect, faded, Color32::WHITE);
            }
        } else if let Some(tex) = &self.frame.texture {
            painter.image(tex.id(), rect, shown, Color32::WHITE);
        }
        // The swipe compare: the compare release's frame right of the split, or the
        // LiDAR view's on its side.
        if let (Some(side), Some((texture, _))) = (
            self.second_frame_side(rect),
            self.wayback
                .compare_texture
                .as_ref()
                .filter(|(_, shown)| *shown == compare_release(self)),
        ) {
            let right = painter.with_clip_rect(side);
            // Its sky is left to the sky layer too: drawn straight over the main
            // frame, the air's glow of both added up right of the split.
            if let Some(sky) = &self.frame.renderer.displayed_sky_behind {
                right.rect_filled(rect, 0.0, Color32::BLACK);
                self.frame.sky_layer.draw(ui.ctx(), &right, rect, sky);
            }
            right.image(texture.id(), rect, whole, Color32::WHITE);
        }
        if !self.explorer.on_globe() {
            painter.rect_filled(rect, 0.0, Color32::BLACK);
            if let Some(sky) = &self.explorer.sky {
                painter.image(sky.id(), rect, whole, Color32::WHITE);
            }
            if let Some(body) = self.explorer.active_texture() {
                draw_planet(
                    &painter,
                    rect,
                    body,
                    self.cam.lat,
                    self.cam.lon,
                    self.cam.alt,
                );
            }
        }
        // Keep projected borders and labels aligned with the displayed raster
        // while the coordinator works on the latest camera position.
        let (display_cam, display_basis) = self
            .frame
            .renderer
            .displayed_view()
            .unwrap_or((self.cam, basis));
        if let Some(world) = self.world() {
            self.paint_world_layers(&painter, rect, display_basis, display_cam, world);
        } else if self.explorer.on_earth() {
            self.paint_map_layers(&painter, rect, display_basis, display_cam);
        }

        // Google Earth style navigation controls (rotate / move / zoom)
        let dt_nav = super::frame_timing::navigation_delta_secs(ui);
        // From a cockpit nothing is moved with them.
        let controls = !self.capturing_globe() && !self.flies();
        if controls && self.nav_controls(ui, viewport, dt_nav) {
            self.touch_by_user();
            ui.request_repaint();
        }
        if controls && let Some((centre, scale)) = self.nav.figure_at {
            self.street_figure(ui, viewport, centre, scale);
        }
        if !self.capturing_globe() {
            self.walk_bar(ui, viewport);
            self.flight_overlay(ui, viewport);
        }
        // The controls on the globe (timeline, scale bar, note, credits, navigator)
        // stand in the globe's area on screen, not on the frame's picture: a frame of
        // another size (shown while the pane slides or the window is resized) reaches
        // under the pane or past the window's edge, and the navigator vanished under
        // the pane until the next frame came (user's recording, 2026-11-21).
        let timeline = if self.capturing_globe() {
            None
        } else {
            self.timeline_bar(&ui.ctx().clone(), viewport)
        };
        self.legend_watch();
        super::ui::surface::remember_globe_rect(ui.ctx(), viewport);

        // The scale bar, the note and the credits sit above the open timeline, which
        // would cover them (the credits must stay in sight, HIG: Maps).
        let above = timeline.map_or(viewport, |bar| {
            Rect::from_min_max(
                viewport.min,
                Pos2::new(viewport.max.x, bar.top().min(viewport.max.y)),
            )
        });
        let controls = ui.painter_at(viewport);
        self.paint_scale_bar(&controls, rect, above, &display_basis, display_cam);
        self.paint_present_only_note(&controls, above);
        self.compare_split(ui, &painter, rect);
        self.lidar_split(ui, &painter, rect);
        let credits = self.map_credits(lg, &display_basis, rect);
        self.paint_tour_dark(&controls, viewport);
        let credited = self.paint_credits(&controls, above, &credits);
        self.frame.margins.replace(vec![
            credited,
            globecraft_render::scale_bar::room(above, self.settings.map_scale),
        ]);
        self.paint_poster(ui, viewport);

        self.globe_context_menu(ui, &resp, menu_suppressed);

        // auto-rotate (keeps repainting)
        if self.motion.auto_rotate && self.motion.fly.is_none() && !ruler_captured {
            let dt = super::frame_timing::animation_delta_secs(ui);
            self.cam.lon = wrap_lon(self.cam.lon + AUTO_ROTATE_DEG_PER_SECOND * dt);
            self.touch();
            ui.request_repaint();
        }
    }
}

impl App {
    /// Pointer, trackpad, controller and keyboard navigation of the globe: whether the
    /// view moved. `swallow`: a press held for "What's here?" neither pans nor turns.
    fn navigation_input(
        &mut self,
        ui: &mut egui::Ui,
        resp: &egui::Response,
        rect: Rect,
        ruler_captured: bool,
        swallow: bool,
    ) -> bool {
        let aspect = (rect.width() / rect.height()) as f64;
        let shift = ui.input(|i| i.modifiers.shift);
        // Ctrl (⌘ on a Mac) + drag looks around from the eye (`camera.lookAround`).
        let look = (self.motion.look_mode || ui.input(|i| i.modifiers.command))
            && self.explorer.on_globe();
        let mut interacting = self.controller_input(ui, rect.height());
        if swallow {
            // The held press stays put.
        } else if !ruler_captured && resp.dragged_by(PointerButton::Primary) && look {
            // The picture stays under the pointer, as a pan holds the ground.
            let d = ui.input(|i| i.pointer.delta());
            if let Some(to) = resp.interact_pointer_pos() {
                self.motion.fly = None;
                self.motion.last_drag = None;
                self.look_drag(to - d, to, rect);
            }
            interacting = true;
        } else if !ruler_captured && resp.dragged_by(PointerButton::Primary) && !shift {
            let d =
                ui.input(|i| i.pointer.delta()) * self.settings.navigation.pan_sensitivity as f32;
            self.motion.fly = None;
            self.motion.glide = None;
            self.motion.last_drag = Some(super::motion::DragKind::Pan);
            if self.explorer.on_globe() {
                self.pan(d.x as f64, d.y as f64, rect.height());
            } else {
                self.cam.orbit_body(d.x as f64, d.y as f64, rect.height());
            }
            interacting = true;
        } else if !ruler_captured
            && (resp.dragged_by(PointerButton::Secondary)
                || (resp.dragged_by(PointerButton::Primary) && shift))
        {
            let mut drag = ui.input(|i| i.pointer.delta());
            let sensitivity = self.settings.navigation.rotation_sensitivity;
            // Sideways turns, up and down tilts (up leans the view toward the
            // horizon): the drag does the one it set out to do.
            let state = self.motion.turn_drag.get_or_insert_default();
            let tilts = match state.tilts {
                Some(tilts) => Some(tilts),
                None => {
                    state.travelled += drag;
                    (state.travelled.length() >= TURN_DRAG_DECIDED_POINTS).then(|| {
                        // What it did while undecided is done now.
                        drag = state.travelled;
                        let tilts = self.explorer.on_globe()
                            && state.travelled.y.abs() > state.travelled.x.abs();
                        state.tilts = Some(tilts);
                        tilts
                    })
                }
            };
            self.motion.glide = None;
            self.motion.last_drag = tilts.map(|tilts| {
                if tilts {
                    super::motion::DragKind::Tilt
                } else {
                    super::motion::DragKind::Turn
                }
            });
            match tilts {
                Some(true) => self.cam.tilt_view(
                    self.cam.view_tilt() - drag.y as f64 * DRAG_TILT_DEG_PER_POINT * sensitivity,
                ),
                Some(false) => {
                    self.cam.heading = wrap_lon(
                        self.cam.heading - drag.x as f64 * DRAG_HEADING_DEG_PER_POINT * sensitivity,
                    );
                }
                None => {}
            }
            interacting = true;
        } else {
            self.motion.turn_drag = None;
            interacting |= self.glide(ui, resp, rect);
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta);
            // Shift+scroll tilts (the system may turn it into a sideways scroll).
            let tilt_scroll = shift && self.explorer.on_globe();
            let sc = if tilt_scroll { 0.0 } else { scroll.y as f64 };
            if tilt_scroll {
                let amount = if scroll.y != 0.0 { scroll.y } else { scroll.x } as f64;
                if amount != 0.0 {
                    self.motion.fly = None;
                    self.cam
                        .tilt_view(self.cam.view_tilt() + amount * SCROLL_TILT_DEG_PER_POINT);
                    interacting = true;
                }
            }
            let zd = ui.input(|i| i.zoom_delta()) as f64;
            let cur = resp.hover_pos();
            if sc != 0.0 {
                self.motion.fly = None;
                let direction = if self.settings.navigation.invert_scroll {
                    -1.0
                } else {
                    1.0
                };
                let factor = (-sc
                    * SCROLL_ZOOM_RATE_PER_POINT
                    * self.settings.navigation.zoom_sensitivity
                    * direction)
                    .exp();
                if self.explorer.on_globe() {
                    self.zoom_at(factor, cur, rect, aspect);
                } else {
                    self.zoom(factor);
                }
                interacting = true;
            }
            // Trackpad two-finger rotation turns the map with the fingers, as the
            // navigator's ring does.
            let turn = f64::from(ui.input(|i| i.rotation_delta()));
            if turn != 0.0 {
                self.motion.fly = None;
                self.cam.heading = wrap_lon(
                    self.cam.heading
                        - turn.to_degrees() * self.settings.navigation.rotation_sensitivity,
                );
                interacting = true;
            }
            if (zd - 1.0).abs() > PINCH_ZOOM_DEADBAND {
                self.motion.fly = None;
                if self.explorer.on_globe() {
                    self.zoom_at(1.0 / zd, cur, rect, aspect);
                } else {
                    self.zoom(1.0 / zd);
                }
                interacting = true;
            }
        }
        // The arrow keys move the globe unless they move the focus between controls.
        if !ui.egui_wants_keyboard_input() && ui.memory(|m| m.focused().is_none()) {
            let dt = super::frame_timing::animation_delta_secs(ui);
            let sp = PAN_SPEED_POINTS_PER_SECOND * dt;
            let (mut dx, mut dy) = (0.0, 0.0);
            // Shift+Up/Down tilt instead of moving.
            let tilt_keys = ui.input(|i| i.modifiers.shift) && self.explorer.on_globe();
            if tilt_keys {
                let tilt = ui.input(|i| {
                    f64::from(u8::from(i.key_down(Key::ArrowUp)))
                        - f64::from(u8::from(i.key_down(Key::ArrowDown)))
                });
                if tilt != 0.0 {
                    self.motion.fly = None;
                    self.cam
                        .tilt_view(self.cam.view_tilt() + tilt * KEY_TILT_DEG_PER_SECOND * dt);
                    interacting = true;
                }
            }
            ui.input(|i| {
                if tilt_keys {
                    return;
                }
                if i.key_down(Key::ArrowLeft) {
                    dx += sp;
                }
                if i.key_down(Key::ArrowRight) {
                    dx -= sp;
                }
                if i.key_down(Key::ArrowUp) {
                    dy += sp;
                }
                if i.key_down(Key::ArrowDown) {
                    dy -= sp;
                }
            });
            if dx != 0.0 || dy != 0.0 {
                self.motion.fly = None;
                if self.explorer.on_globe() {
                    self.pan(dx, dy, rect.height());
                } else {
                    self.cam.orbit_body(dx, dy, rect.height());
                }
                interacting = true;
            }
            let (zin, zout, north, top_down) = ui.input(|i| {
                // Plain keys only: with Cmd or Ctrl, + and - zoom the interface itself, and
                // letters belong to shortcuts. Shift stays allowed for + on keyboards
                // that need it.
                let m = i.modifiers;
                let plain = !(m.command || m.ctrl || m.mac_cmd || m.alt);
                let letter = plain && !m.shift;
                (
                    plain
                        && (i.key_down(Key::Plus)
                            || i.key_down(Key::Equals)
                            || i.key_down(Key::PageUp)),
                    plain && (i.key_down(Key::Minus) || i.key_down(Key::PageDown)),
                    letter && i.key_pressed(Key::N),
                    letter && i.key_pressed(Key::U),
                )
            });
            if top_down {
                self.run_reporting("camera.topDown", serde_json::json!({}));
                interacting = true;
            }
            if zin {
                self.zoom((-KEY_ZOOM_RATE_PER_SECOND * dt).exp());
                interacting = true;
            }
            if zout {
                self.zoom((KEY_ZOOM_RATE_PER_SECOND * dt).exp());
                interacting = true;
            }
            if north {
                self.run_reporting("camera.resetNorth", serde_json::json!({}));
            }
        }
        interacting
    }

    /// Imagery loaded ahead of need: the overview, a flight's destination and what a zoom
    /// out will show (see `globecraft_render::zoom_out`).
    fn pump_warmups(
        &mut self,
        ui: &mut egui::Ui,
        idle: bool,
        state: u64,
        h: usize,
        render_aspect: f64,
    ) {
        // The frame worker admits visible tiles before becoming idle. Speculative
        // work waits for it, and pauses during interaction/closer zoom/other layers.
        if idle
            && self.frame.renderer.is_idle()
            && self.settings.layers.basemap == Provider::Satellite
            && self.explorer.on_earth()
            && self.cam.alt >= OVERVIEW_WARMUP_ALTITUDE_KM
            && self.tiles.warmup.pump(&self.tiles.cache)
        {
            ui.request_repaint_after(OVERVIEW_WARMUP_POLL_INTERVAL);
        }
        // A flight's destination imagery loads while it flies.
        match &self.motion.fly {
            Some(flight) => {
                let destination = flight.destination();
                let listed_for = [
                    destination.lat,
                    destination.lon,
                    destination.alt,
                    destination.heading,
                    destination.tilt,
                ]
                .map(f64::to_bits);
                if self
                    .tiles
                    .arrival_warmup
                    .as_ref()
                    .is_none_or(|(listed, _)| *listed != listed_for)
                {
                    let (provider, releases) = self.warmup_releases();
                    let keys = globecraft_render::zoom_out::arrival_tiles(
                        destination,
                        h,
                        render_aspect,
                        provider,
                        &releases,
                    );
                    self.tiles.arrival_warmup = Some((
                        listed_for,
                        globecraft_data::tiles::TileWarmup::of_keys(keys),
                    ));
                }
                if let Some((_, warmup)) = &mut self.tiles.arrival_warmup {
                    warmup.pump(&self.tiles.cache);
                }
            }
            None => self.tiles.arrival_warmup = None,
        }
        // The coarser imagery a zoom out will show, loaded once the view rests (see
        // `globecraft_render::zoom_out`); a new view starts a new list.
        if idle && self.frame.renderer.is_idle() {
            if self
                .tiles
                .zoom_out_warmup
                .as_ref()
                .is_none_or(|(view, _)| *view != state)
            {
                let (provider, releases) = self.warmup_releases();
                let keys = globecraft_render::zoom_out::zoom_out_tiles(
                    self.cam,
                    h,
                    render_aspect,
                    provider,
                    &releases,
                );
                self.tiles.zoom_out_warmup =
                    Some((state, globecraft_data::tiles::TileWarmup::of_keys(keys)));
            }
            if let Some((_, warmup)) = &mut self.tiles.zoom_out_warmup
                && warmup.pump(&self.tiles.cache)
            {
                ui.request_repaint_after(OVERVIEW_WARMUP_POLL_INTERVAL);
            }
        }
    }

    /// The map's layers over the imagery, in drawing order, with their names placed so
    /// none overlaps another.
    fn paint_map_layers(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        display_basis: Basis,
        display_cam: Cam,
    ) {
        // Layers with an opacity (roadmap 6.1) draw through a faded painter.
        let opacity = self.settings.layers.opacity;
        // Traffic has only the present: dimmed while another time is shown.
        let traffic_dim = self.time_dim(MapLayer::Traffic);
        let faded = |layer: MapLayer| {
            let mut faded = painter.clone();
            let dim = if layer == MapLayer::Traffic {
                traffic_dim
            } else {
                1.0
            };
            faded.multiply_opacity(opacity.get(layer) * dim);
            faded
        };
        self.live.maps.draw(
            painter,
            &display_basis,
            rect,
            self.layer(MapLayer::Clouds)
                .then(|| opacity.get(MapLayer::Clouds)),
            self.cloud_light(),
            self.frame.raster_scale,
        );
        self.paint_screen_rasters(painter, &display_basis, rect);
        // The blocks' mesh also carries the LiDAR points and one's own 3D models.
        self.update_placed_models();
        let meshed = self.layer(MapLayer::Buildings)
            || self.layer(MapLayer::PointClouds)
            || !self.places.models.is_empty();
        let live_geometry = if self.layer(MapLayer::Roads)
            || meshed
            || self.layer(MapLayer::Traffic)
            || self.layer(MapLayer::Vessels)
            || self.layer(MapLayer::Satellites)
            || self.map_data_shown()
        {
            let input = self.live_layer_input(
                display_basis,
                rect,
                display_cam,
                painter.ctx().pixels_per_point(),
            );
            self.live.geometry.update(input)
        } else {
            None
        };
        self.paint_eclipse(painter, &display_basis, rect);
        self.paint_time_zones(&faded(MapLayer::TimeZones), &display_basis, rect);
        self.paint_antarctic_claims(painter, &display_basis, rect);
        self.paint_point_cloud_coverage(painter, &display_basis, rect);
        // All map names share one screen, placed in priority order, each layer
        // where the ones before it left room (painting keeps its own order):
        // the markers of the user's data (always drawn), the room of place
        // names already on screen, places of interest already on screen (a
        // name once drawn stays while the view zooms), place names, the
        // user's point names, street names, airports, then new places of
        // interest.
        self.user_layers.prepare_features(
            painter,
            &display_basis,
            rect,
            &self.settings.user_layers,
            self.settings.map_scale,
            &super::user_layers::FeatureTime {
                time: self.time,
                wall: now_unix(),
            },
        );
        let frame = self.overlay_frame(painter, &display_basis, rect, display_cam.alt);
        let mut taken = LabelSpace::default();
        taken.add(&self.frame.margins);
        taken.add(self.user_layers.markers());
        if let Some(geometry) = &live_geometry {
            // Place names keep their room even when the places of interest
            // were projected first, as after a jump. When places of interest
            // are on screen but none has settled yet, every place name
            // reserves: this is the first view after the jump, and a
            // district or city name that was never drawn must still be able
            // to claim its room.
            let include_new = self.map_data.poi_shapes.has_shown_name()
                && !self.map_data.poi_shapes.has_settled_name();
            let remembered = self.reserve_place_names(painter, frame, &taken, include_new);
            self.map_data
                .poi_shapes
                .prepare_shown(painter, geometry, &taken.with(&remembered));
            taken.add(self.map_data.poi_shapes.shown_placed());
        }
        self.prepare_overlays(painter, frame, &taken);
        taken.add(&self.borders.overlay_cache.placed());
        self.user_layers
            .prepare_names(painter, self.settings.map_scale, &taken);
        taken.add(self.user_layers.placed());
        // Sea and undersea names where the land's names left room.
        self.paint_marine_names(painter, &display_basis, rect, &taken);
        taken.add(&self.live.marine_placed);
        if self.layer(MapLayer::Roads)
            && let Some(geometry) = &live_geometry
        {
            self.map_data.roads.draw(
                painter,
                geometry,
                self.settings.map_scale,
                &self.settings.map_style,
                &taken,
            );
            taken.add(self.map_data.roads.placed());
        }
        // Blocks (and LiDAR points) over the roads they stand beside.
        if meshed && let Some(geometry) = &live_geometry {
            // The frame on screen, whose photograph the roofs show.
            let frame = self
                .frame
                .texture
                .as_ref()
                .zip(self.frame.image.as_ref())
                .map(|(texture, image)| super::buildings::ShownFrame {
                    texture: texture.id(),
                    pixels: image.pixels.clone(),
                    size: [image.width as u32, image.height as u32],
                    screen_rows: image.screen,
                });
            let lidar = self.active_lidar_view().zip(self.lidar_relief());
            self.map_data.buildings.draw(
                painter,
                &geometry.buildings,
                &geometry.input.view,
                frame,
                lidar,
            );
        } else if !meshed || !self.explorer.on_earth() {
            self.map_data.buildings.release();
        }
        if self.layer(MapLayer::Traffic)
            && let Some(geometry) = &live_geometry
        {
            self.live.traffic.draw(&faded(MapLayer::Traffic), geometry);
        }
        if let Some(geometry) = &live_geometry {
            let style = self.settings.map_style;
            self.map_data
                .transport_shapes
                .prepare(painter, geometry, &style, &taken);
            taken.add(self.map_data.transport_shapes.placed());
            self.map_data
                .poi_shapes
                .prepare(painter, geometry, &style, &taken);
            self.map_data.poi_shapes.draw_lines(painter);
            self.map_data.transport_shapes.draw_lines(painter);
        }
        self.draw_overlays(painter, &display_basis, rect);
        // No hover card on airports, as on places and peaks (user 2026-11-19).
        if live_geometry.is_some() {
            self.map_data.poi_shapes.draw_labels(painter);
            self.map_data.transport_shapes.draw_airports(painter);
        }
        self.user_layers.paint_features(painter);
        self.paint_cyclones(painter, &display_basis, rect);
        self.paint_air_quality(painter, &display_basis, rect);
        self.paint_lightning(painter, &display_basis, rect);
        self.user_layers.hover(painter, rect, self.lang);
        self.paint_pressure(painter, &display_basis, rect);
        self.paint_wind(painter, &display_basis, rect);
        self.paint_street_photos(painter, &display_basis, rect);
        self.paint_webcams(painter, &display_basis, rect);
        self.draw_live_layers(
            painter,
            &display_basis,
            rect,
            display_cam.alt,
            live_geometry.as_deref(),
        );
        self.paint_screen_pictures(painter, rect);
        self.draw_tile_diagnostics(painter, &display_basis, rect);
    }

    /// The grid's numbers, the names and the measured lines on another world's globe.
    fn paint_world_layers(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        display_basis: Basis,
        display_cam: Cam,
        world: globecraft_core::body::Body,
    ) {
        let frame = self.overlay_frame(painter, &display_basis, rect, display_cam.alt);
        let mut taken = LabelSpace::default();
        taken.add(&self.frame.margins);
        self.prepare_overlays(painter, frame, &taken);
        self.paint_world(painter, &display_basis, rect, world);
        self.draw_overlays(painter, &display_basis, rect);
        self.paint_screen_pictures(painter, rect);
        self.draw_tile_diagnostics(painter, &display_basis, rect);
    }

    /// While another time is shown, which of the visible layers do not have it and are
    /// dimmed for it, above the scale bar.
    fn paint_present_only_note(&self, painter: &egui::Painter, rect: Rect) {
        if !self.away_from_now() {
            return;
        }
        let names: Vec<&str> = MapLayer::ALL
            .into_iter()
            .filter(|&layer| self.layer(layer) && self.time_dim(layer) < 1.0)
            .map(|layer| super::ui::short_layer_label(self.lang, layer))
            .collect();
        if names.is_empty() {
            return;
        }
        let text = self.lang.format(
            "present-only-dimmed",
            &[("layers", names.join(" · ").into())],
        );
        let scale = self.settings.map_scale;
        let galley = painter.layout_no_wrap(
            text,
            FontId::proportional(12.0 * scale),
            Color32::from_gray(225),
        );
        let x = rect.left() + globecraft_render::scale_bar::SCALE_LEFT_INSET_POINTS;
        let at = Pos2::new(x, rect.bottom() - 52.0 * scale - galley.size().y);
        let back = Rect::from_min_size(at, galley.size()).expand2(egui::vec2(8.0, 4.0) * scale);
        painter.rect_filled(back, 6.0 * scale, Color32::from_black_alpha(150));
        painter.galley(at, galley, Color32::from_gray(225));
    }

    /// The scale bar at the bottom left of `area`, measured on the frame shown in
    /// `rect`.
    pub(super) fn paint_scale_bar(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        area: Rect,
        display_basis: &Basis,
        display_cam: Cam,
    ) {
        // Level over the ground no one length fits what is seen.
        if self.walks() || self.flies() {
            return;
        }
        if let Some(scale_bar) = self.frame.scale_bar.for_view(
            display_basis,
            rect,
            display_cam.alt,
            self.distance_units(),
            self.world_scale(),
        ) {
            let len = scale_bar.width_points;
            let y = area.bottom() - scale_bar.bottom_inset_points;
            let x0 = area.left() + globecraft_render::scale_bar::SCALE_LEFT_INSET_POINTS;
            painter.line_segment(
                [Pos2::new(x0, y), Pos2::new(x0 + len, y)],
                Stroke::new(3.0_f32, Color32::BLACK),
            );
            painter.line_segment(
                [Pos2::new(x0, y), Pos2::new(x0 + len, y)],
                Stroke::new(1.5_f32, Color32::WHITE),
            );
            let label = self.distance_units().scale_label(scale_bar.distance_m);
            painter.text(
                Pos2::new(x0, y - 6.0),
                Align2::LEFT_BOTTOM,
                label,
                FontId::proportional(12.0 * self.settings.map_scale),
                Color32::WHITE,
            );
        }
    }

    /// The place under a point of the globe's area `viewport`.
    pub(super) fn place_under(&self, viewport: Rect, at: egui::Pos2) -> Option<(f64, f64)> {
        let aspect = f64::from(viewport.width() / viewport.height().max(1.0));
        let rect = shown_rect(self.frame.renderer.displayed_rect(), viewport);
        let basis = self.frame.renderer.picking_basis(self.view_basis(aspect));
        self.ground_source().pick(&basis, rect, at)
    }

    /// The right-click menu: every entry is a command at the picked position.
    fn globe_context_menu(
        &mut self,
        ui: &mut egui::Ui,
        resp: &egui::Response,
        menu_suppressed: bool,
    ) {
        let lg = self.lang;
        let pick = self.pointer.menu_pick;
        let mut chosen: Option<(&str, serde_json::Value)> = None;
        let show_menu = |ui: &mut egui::Ui| match pick {
            Some((la, lo)) => {
                match self.settings.coordinate_display.format(la, lo) {
                    Ok(text) => {
                        ui.label(text);
                    }
                    Err(error) => {
                        ui.label(error.to_string());
                    }
                }
                ui.separator();
                let at = serde_json::json!({"lat": la, "lon": lo});
                let up = serde_json::json!({"on": true, "lat": la, "lon": lo});
                let fly = serde_json::json!({"lat": la, "lon": lo,
                    "altitude_km": (self.cam.alt * self.world_scale() * POINT_FLY_ALTITUDE_RATIO)
                        .max(MIN_POINT_FLY_ALTITUDE_KM)});
                for (icon, key, id, params) in [
                    ("places", "globe-placemark-action", "places.add", at.clone()),
                    ("fly", "globe-fly-to-action", "camera.flyTo", fly),
                    (
                        "measure",
                        "globe-ruler-point-action",
                        "ruler.addPoint",
                        at.clone(),
                    ),
                    ("copy", "globe-copy-coordinates-action", "copy", at.clone()),
                    ("identify", "globe-whats-here-action", "ui.here", at.clone()),
                    ("camera", "street-view-here", "photo.near", at.clone()),
                    ("eye", "cmd-photo-look-at", "photo.lookAt", at.clone()),
                    ("walk", "walk-here", "camera.walk", at),
                    ("stars", "night-from-here", "world.sky", up),
                ] {
                    if matches!(id, "photo.near" | "photo.lookAt" | "camera.walk")
                        && !self.explorer.on_earth()
                    {
                        continue;
                    }
                    if super::ui::icons::button(ui, icon, lg.text(key)).clicked() {
                        chosen = Some((id, params));
                        ui.close();
                    }
                }
            }
            None => {
                ui.label(lg.text("globe-context-menu-hint"));
            }
        };
        if !menu_suppressed {
            resp.context_menu(show_menu);
        }
        match (chosen, pick) {
            (Some(("copy", _)), Some((la, lo))) => {
                match self.settings.coordinate_display.format(la, lo) {
                    Ok(text) => ui.copy_text(text),
                    Err(error) => self.status = error.to_string(),
                }
            }
            (Some((id, params)), _) => self.run_reporting(id, params),
            _ => {}
        }
    }
}

fn draw_planet(
    painter: &egui::Painter,
    rect: Rect,
    tex: &egui::TextureHandle,
    lat: f64,
    lon: f64,
    altitude_km: f64,
) {
    let geometry = globecraft_render::planet::planet_mesh(rect, lat, lon, altitude_km);
    let mut mesh = egui::Mesh::with_texture(tex.id());
    mesh.vertices = geometry
        .vertices
        .into_iter()
        .map(|vertex| egui::epaint::Vertex {
            pos: vertex.pos,
            uv: vertex.uv,
            color: Color32::WHITE,
        })
        .collect();
    mesh.indices = geometry.indices;
    painter.add(egui::Shape::mesh(mesh));
}

/// The frame the swipe compare shows right of the split: a release's index, or the
/// LiDAR view's (`CompareRelease::LIDAR_REL`).
fn compare_release(app: &App) -> u16 {
    if app.active_lidar_view().is_some() {
        return globecraft_render::worker::CompareRelease::LIDAR_REL;
    }
    app.active_compare()
        .map_or(0, |compare| compare.index as u16)
}

/// The date drop-downs at the top of the split.
const SPLIT_MENU_WIDTH_POINTS: f32 = 170.0;
const SPLIT_MENU_HEIGHT_POINTS: f32 = 24.0;
const SPLIT_MENU_GAP_POINTS: f32 = 14.0;
const SPLIT_MENU_MARGIN_POINTS: f32 = 6.0;

impl App {
    /// The Wayback swipe compare's split: a vertical line with a knob that drags left and
    /// right, and each side's date at the top. Registered after the globe's own input,
    /// so a drag that starts on the split moves the split, not the globe.
    fn compare_split(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, rect: Rect) {
        let Some(mut compare) = self.active_compare() else {
            return;
        };
        let help = self.lang.text("wayback-compare-swap-tooltip");
        let input = super::lidar_view::split_handle(
            ui,
            painter,
            rect,
            compare.split,
            "wayback_compare_split",
            help,
        );
        if input.split != compare.split {
            compare.split = input.split;
            // Only the cut between the two finished frames moves: no new raster,
            // and no switch to the lower-resolution frames of a moving camera.
            self.wayback.compare = Some(compare);
        }
        if input.swap {
            self.run_reporting("layer.waybackCompare", serde_json::json!({ "swap": true }));
        }
        let x = rect.left() + rect.width() * compare.split;
        // Each side's date, as a drop-down at the top; the knob exchanges them.
        let top = rect.top() + SPLIT_MENU_MARGIN_POINTS;
        let sides = [
            (
                Rect::from_min_max(
                    Pos2::new(x - SPLIT_MENU_WIDTH_POINTS - SPLIT_MENU_GAP_POINTS, top),
                    Pos2::new(x - SPLIT_MENU_GAP_POINTS, top + SPLIT_MENU_HEIGHT_POINTS),
                ),
                egui::Layout::right_to_left(egui::Align::Center),
                "split_left_date",
                self.wayback.index,
                "left_date",
            ),
            (
                Rect::from_min_max(
                    Pos2::new(x + SPLIT_MENU_GAP_POINTS, top),
                    Pos2::new(
                        x + SPLIT_MENU_GAP_POINTS + SPLIT_MENU_WIDTH_POINTS,
                        top + SPLIT_MENU_HEIGHT_POINTS,
                    ),
                ),
                egui::Layout::left_to_right(egui::Align::Center),
                "split_right_date",
                compare.index,
                "date",
            ),
        ];
        for (area, layout, id, current, param) in sides {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(layout));
            if let Some(index) = self.wayback_date_menu(&mut child, id, current) {
                let date = self.wayback.releases[index].date.clone();
                self.run_reporting("layer.waybackCompare", serde_json::json!({ param: date }));
            }
        }
    }
}

/// The credit for the border tiles' sources (names, so never translated).
pub(super) const OSM_TILES_CREDIT: &str = "OpenFreeMap © OpenMapTiles Data from OpenStreetMap";
/// The building layer's sources, as Overture asks (ODbL).
pub(super) const BUILDINGS_CREDIT: &str =
    "Buildings © OpenStreetMap contributors, Overture Maps Foundation (ODbL)";

impl App {
    /// Starts the view coasting when a drag is let go while still moving, and moves
    /// it on while it coasts: whether it moved. A press, a scroll or a flight stops it.
    fn glide(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect) -> bool {
        let turn_deg_per_point =
            DRAG_HEADING_DEG_PER_POINT * self.settings.navigation.rotation_sensitivity;
        if resp.drag_stopped() && !self.reduce_motion() {
            let pan_sensitivity = self.settings.navigation.pan_sensitivity as f32;
            let velocity = ui.input(|i| i.pointer.velocity());
            self.motion.glide = self.motion.last_drag.take().and_then(|kind| {
                let velocity = if kind == super::motion::DragKind::Pan {
                    velocity * pan_sensitivity
                } else {
                    velocity
                };
                super::motion::Glide::after(kind, velocity, turn_deg_per_point)
            });
        }
        let pressed =
            ui.input(|i| i.pointer.any_pressed() || i.smooth_scroll_delta != egui::Vec2::ZERO);
        if pressed || self.motion.fly.is_some() || !self.explorer.on_globe() {
            self.motion.glide = None;
        }
        let Some(glide) = self.motion.glide else {
            return false;
        };
        let dt = super::frame_timing::animation_delta_secs(ui) as f32;
        let (moved, next) = glide.step(dt, turn_deg_per_point);
        match moved {
            super::motion::Glide::Pan(d) => self.pan(d.x as f64, d.y as f64, rect.height()),
            super::motion::Glide::Turn(degrees) => {
                self.cam.heading = wrap_lon(self.cam.heading + degrees);
            }
        }
        self.motion.glide = next;
        ui.ctx().request_repaint();
        true
    }
}

/// Where the displayed frame is drawn: centred on the globe's viewport, in its own
/// proportions, scaled to the viewport's height. The view's vertical angle is fixed,
/// so that is what a frame of the new size will show: while a pane slides or the
/// window is resized the last frame moves (and grows or shrinks) with the view
/// instead of sitting where it was, smaller, inside black bars until a new one comes
/// (user, 2026-11-20/21).
fn shown_rect(displayed: Option<Rect>, viewport: Rect) -> Rect {
    displayed
        .filter(|displayed| displayed.height() > 0.0)
        .map_or(viewport, |displayed| {
            let scale = viewport.height() / displayed.height();
            Rect::from_center_size(viewport.center(), displayed.size() * scale)
        })
}

#[cfg(test)]
mod shown_rect_tests {
    use super::*;

    #[test]
    fn an_old_frame_follows_the_centre_of_a_resized_globe() {
        let viewport = Rect::from_min_size(Pos2::new(0.0, 100.0), egui::vec2(1200.0, 800.0));
        assert_eq!(shown_rect(None, viewport), viewport);
        assert_eq!(shown_rect(Some(viewport), viewport), viewport);
        let narrower = Rect::from_min_size(Pos2::new(0.0, 100.0), egui::vec2(900.0, 800.0));
        let shown = shown_rect(Some(narrower), viewport);
        assert_eq!(shown.center(), viewport.center());
        assert_eq!(shown.size(), narrower.size());
        // The window made taller: the frame grows with it, in its own proportions.
        let smaller = Rect::from_min_size(Pos2::ZERO, egui::vec2(600.0, 400.0));
        let shown = shown_rect(Some(smaller), viewport);
        assert_eq!(shown.center(), viewport.center());
        assert_eq!(shown.size(), egui::vec2(1200.0, 800.0));
    }
}
