//! Walking through the model of the streets where nobody took a photo (`camera.walk`):
//! the camera at a person's height among the 3D buildings on the aerial picture
//! (`globecraft_render::stroll`). Escape leaves, and so does whatever else takes the camera.
use super::App;
use eframe::egui::{self, Align2, Key, Modifiers, PointerButton, Rect, Vec2};
use globecraft_core::METERS_PER_KM;
use globecraft_core::camera::Cam;
use globecraft_core::commands::params::Walk;
use globecraft_core::layers::MapLayer;
use globecraft_data::buildings::BuildingTile;
use globecraft_render::stroll::{Steps, Stroll};
use serde_json::{Value, json};
use std::sync::Arc;

/// The keys turn this many degrees a second.
const KEY_TURN_DEG_S: f64 = 80.0;
/// A scroll of this many points is a metre.
const SCROLL_POINTS_PER_M: f64 = 8.0;
/// The relief's finest level is read for the ground under the feet.
const GROUND_ZOOM: u8 = 17;
/// The bar with what to do and the way out, from the globe's top edge (points).
const BAR_MARGIN_POINTS: f32 = 12.0;
/// Left again, the camera goes back up to this height at least (km).
const LEAVE_ALTITUDE_KM: f64 = 0.4;

/// Someone walking, and the camera as it was.
pub(super) struct Walking {
    stroll: Stroll,
    was: Cam,
    /// The camera as last set: anything else took it when it is another one.
    set: Cam,
}

impl App {
    /// Whether the camera walks.
    pub(super) fn walks(&self) -> bool {
        self.motion.walk.is_some()
    }

    /// Whether one can walk on the globe shown.
    pub(super) fn can_walk(&self) -> bool {
        self.explorer.on_earth() && !self.flat_earth.open && !self.night.open && !self.space.open
    }

    /// `camera.walk`: starts at a place, walks on, turns, or leaves.
    pub(super) fn walk_command(&mut self, p: Walk) -> Result<Value, String> {
        if p.on == Some(false) {
            self.leave_walk();
            return Ok(json!({"walking": false}));
        }
        let place = match (p.lat, p.lon) {
            (Some(lat), Some(lon)) => Some((lat, lon)),
            (None, None) => None,
            _ => return Err("give both lat and lon, or neither".into()),
        };
        let moves = p.ahead_m.is_some() || p.right_m.is_some() || p.turn_deg.is_some();
        if place.is_some() || !self.walks() {
            let place = place.unwrap_or((self.cam.lat, self.cam.lon));
            let heading = p.heading_deg.unwrap_or(self.cam.heading);
            self.start_walk(place, heading)?;
        } else if !moves && p.heading_deg.is_none() {
            // The command by itself switches it, like the menu's tick.
            self.leave_walk();
            return Ok(json!({"walking": false}));
        }
        let Some(walking) = &mut self.motion.walk else {
            return Err("nobody walks".into());
        };
        let stroll = &mut walking.stroll;
        let turn = p.heading_deg.map_or(0.0, |to| to - stroll.heading_deg());
        stroll.turn(turn + p.turn_deg.unwrap_or(0.0), 0.0);
        if p.ahead_m.is_some() || p.right_m.is_some() {
            stroll.walk(p.ahead_m.unwrap_or(0.0), p.right_m.unwrap_or(0.0));
        }
        let (lat, lon) = stroll.place();
        let heading_deg = stroll.heading_deg();
        self.touch_by_user();
        Ok(json!({"walking": true, "lat": lat, "lon": lon, "heading_deg": heading_deg}))
    }

    /// Puts the camera down at a place, where it walks from.
    pub(super) fn start_walk(&mut self, place: (f64, f64), heading: f64) -> Result<(), String> {
        globecraft_core::coordinates::validate_coordinates(place.0, place.1)
            .map_err(|error| error.to_string())?;
        if !self.can_walk() {
            return Err("one can walk on the Earth's globe only".into());
        }
        let was = (self.motion.walk.take()).map_or(self.cam, |walking| walking.was);
        (self.motion.fly, self.motion.follow, self.motion.glide) = (None, None, None);
        self.motion.auto_rotate = false;
        self.motion.walk = Some(Walking {
            stroll: Stroll::new(place, heading),
            was,
            set: self.cam,
        });
        self.step_walk(0.0);
        self.touch_by_user();
        Ok(())
    }

    /// Back up over the place walked to, looking as before.
    fn leave_walk(&mut self) {
        let Some(walking) = self.motion.walk.take() else {
            return;
        };
        let (lat, lon) = walking.stroll.place();
        let was = walking.was;
        self.status.clear();
        self.fly_to_with_orientation(
            lat,
            lon,
            was.alt.max(LEAVE_ALTITUDE_KM),
            Some(was.heading),
            Some(was.tilt),
        );
    }

    /// The blocks around, which stop a walker.
    fn houses(&self) -> Vec<Arc<BuildingTile>> {
        (self.map_data.buildings.current.as_ref())
            .map(|houses| houses.tiles.clone())
            .unwrap_or_default()
    }

    /// The camera follows the walker's eye, `secs` after it last did. Ends the walk when
    /// something else took the camera: a search, a tour, another view.
    pub(super) fn step_walk(&mut self, secs: f64) {
        let Some(mut walking) = self.motion.walk.take() else {
            return;
        };
        // The compass and the north button turn the walker.
        let turned = self.cam.heading - walking.set.heading;
        walking.stroll.turn(turned, 0.0);
        walking.set.heading = self.cam.heading;
        let taken = self.cam != walking.set
            || self.motion.fly.is_some()
            || self.motion.follow.is_some()
            || !self.can_walk();
        if taken {
            self.status.clear();
            return;
        }
        let relief = self.layer(MapLayer::Terrain);
        // As far down as the relief is drawn at its full height.
        let exaggeration = f64::from(self.settings.layers.terrain_exaggeration.clamp(
            globecraft_render::MIN_EXAGGERATION,
            globecraft_render::MAX_EXAGGERATION,
        ));
        let cache = &self.tiles.cache;
        let under = |lat: f64, lon: f64| {
            if !relief {
                return Some(0.0);
            }
            let metres = cache.elevation_m(lat, lon, GROUND_ZOOM)?;
            Some(f64::from(metres) / METERS_PER_KM * exaggeration)
        };
        let (cam, ground_km) = walking.stroll.view(secs, self.active_earth_model(), under);
        if cam != self.cam || (ground_km - self.motion.ground_km).abs() > 1e-7 {
            self.ctx.request_repaint();
        }
        (self.cam, self.motion.ground_km, walking.set) = (cam, ground_km, cam);
        self.motion.walk = Some(walking);
    }

    /// The keys, the wheel and the pointer while one walks over the globe in `rect`.
    /// Whether the view moves.
    pub(super) fn walk_input(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect) -> bool {
        let houses = self.houses();
        let secs = super::frame_timing::animation_delta_secs(ui);
        let free = !ui.egui_wants_keyboard_input() && ui.memory(|m| m.focused().is_none());
        if free && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            self.leave_walk();
            return true;
        }
        let Some(walking) = &mut self.motion.walk else {
            return false;
        };
        let stroll = &mut walking.stroll;
        let mut moves = false;
        if resp.dragged_by(PointerButton::Primary) || resp.dragged_by(PointerButton::Secondary) {
            // The picture stays under the pointer.
            let field = 2.0 * globecraft_core::fov::half_tan().atan().to_degrees();
            let deg_a_point = field / f64::from(rect.height().max(1.0));
            let drag = ui.input(|input| input.pointer.delta());
            stroll.turn(
                -f64::from(drag.x) * deg_a_point,
                f64::from(drag.y) * deg_a_point,
            );
            moves = true;
        }
        if resp.hovered() {
            let scroll = f64::from(ui.input(|input| input.smooth_scroll_delta).y);
            if scroll != 0.0 {
                stroll.walk(scroll / SCROLL_POINTS_PER_M, 0.0);
                moves = true;
            }
        }
        let mut steps = Steps::default();
        if free {
            let (turn, asked) = ui.input(|input| {
                let command = input.modifiers.command || input.modifiers.alt;
                let held = |key: Key| f64::from(u8::from(!command && input.key_down(key)));
                let either = |a, b| f64::max(held(a), held(b));
                let steps = Steps {
                    ahead: either(Key::ArrowUp, Key::W) - either(Key::ArrowDown, Key::S),
                    right: held(Key::D) - held(Key::A),
                    hurry: input.modifiers.shift,
                };
                (held(Key::ArrowRight) - held(Key::ArrowLeft), steps)
            });
            steps = asked;
            if turn != 0.0 {
                stroll.turn(turn * KEY_TURN_DEG_S * secs, 0.0);
                moves = true;
            }
        }
        moves |= stroll.step(secs, steps, &houses);
        if moves {
            ui.ctx().request_repaint();
        }
        moves
    }

    /// Walks to the place on the ground at `at`.
    pub(super) fn walk_to(&mut self, place: (f64, f64)) {
        if let Some(walking) = &mut self.motion.walk {
            walking.stroll.walk_to(place);
            self.touch_by_user();
        }
    }

    /// What this is and how to go on, over the globe in `viewport`, with the way out.
    pub(super) fn walk_bar(&mut self, ui: &egui::Ui, viewport: Rect) {
        if !self.walks() {
            return;
        }
        let mut leave = false;
        let at = viewport.center_top() + Vec2::new(0.0, BAR_MARGIN_POINTS);
        egui::Area::new(egui::Id::new("walk-bar"))
            .order(egui::Order::Middle)
            .pivot(Align2::CENTER_TOP)
            .fixed_pos(at)
            .show(ui.ctx(), |ui| {
                ui.set_max_width((viewport.width() - 2.0 * BAR_MARGIN_POINTS).max(120.0));
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(self.lang.text("walk-help"));
                        leave = ui.button(self.lang.text("walk-leave")).clicked();
                    });
                });
            });
        if leave {
            self.leave_walk();
        }
    }
}
