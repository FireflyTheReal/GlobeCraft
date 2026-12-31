//! The flight simulator (`camera.fly`): an aeroplane (`globecraft_core::aeroplane`) flown
//! with keys or a controller over the relief, the camera in its cockpit, with the
//! instruments over the globe (`dials`). Escape leaves, and so does whatever else takes
//! the camera.
mod dials;

use super::App;
use eframe::egui::{self, Align2, Key, Modifiers, PointerButton, Rect, Vec2};
use glam::DVec3;
use globecraft_core::METERS_PER_KM;
use globecraft_core::aeroplane::{Aeroplane, Controls, KINDS, Kind, LIGHT, State, Under};
use globecraft_core::camera::{Cam, StandingEye};
use globecraft_core::commands::params::Fly;
use globecraft_core::layers::MapLayer;
use globecraft_data::transport::runways;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// In the air it starts at least so high over the ground, and at most so high (m).
const START_LEAST_M: f64 = 600.0;
const START_MOST_M: f64 = 6_000.0;
/// The runways around are being loaded: at least so long, and at most so long, looked at
/// so often.
const RUNWAY_FIRST_WAIT: Duration = Duration::from_millis(500);
const RUNWAY_LONGEST_WAIT: Duration = Duration::from_secs(20);
const RUNWAY_POLL: Duration = Duration::from_millis(100);
/// The relief's finest level is read for the ground under the wheels, and its slope over
/// so many metres.
const GROUND_ZOOM: u8 = 17;
const SLOPE_OVER_M: f64 = 15.0;
/// The throttle goes from nothing to all in this time while its key is held (seconds).
const THROTTLE_SECS: f64 = 2.5;
/// How far the keys move the stick, and that it comes and goes within about this time
/// (seconds).
const KEY_STICK: f64 = 0.6;
const STICK_SECS: f64 = 0.18;
/// A controller's stick this near its middle is let go.
const STICK_REST: f64 = 0.12;
/// Looking aside with the pointer: back to the front within about this time once let go
/// (seconds), and how far (degrees).
const LOOK_BACK_SECS: f64 = 0.4;
const LOOK_MOST_DEG: f64 = 150.0;
/// Left again, the camera goes up to this height over the ground at least (km).
const LEAVE_ALTITUDE_KM: f64 = 1.0;
const BAR_MARGIN_POINTS: f32 = 12.0;
/// The view is never closer than this to straight down or up (degrees).
const PITCH_MARGIN_DEG: f64 = 5.0;
/// With the relief switched off the ground is the sea's level.
const NO_RELIEF: Under = Under {
    ground_m: 0.0,
    slope: (0.0, 0.0),
    house_m: 0.0,
};

/// Somebody who wants to take off from a runway around here, once those are loaded.
pub(super) struct TakeOff {
    kind: Kind,
    around: (f64, f64),
    since: Instant,
}

/// Someone flying, and the camera as it was.
pub(super) struct Flying {
    plane: Aeroplane,
    /// Where it began: it starts there again after a crash.
    began: Aeroplane,
    /// The ground under it when last known (m), as drawn.
    ground_m: f64,
    controls: Controls,
    /// Set by `camera.fly` for a while, in place of the keys.
    told: Option<Controls>,
    looking: Vec2,
    paused: bool,
    help: bool,
    was: Cam,
    set: Cam,
}

impl App {
    pub(super) fn flies(&self) -> bool {
        self.motion.flying.is_some()
    }

    /// The ground at a place, as drawn. `None` until it is loaded.
    fn under(&self, lat: f64, lon: f64) -> Option<Under> {
        let house_m = if self.layer(MapLayer::Buildings) {
            let houses = self.map_data.buildings.current.as_ref();
            houses
                .and_then(|houses| {
                    houses
                        .tiles
                        .iter()
                        .find_map(|tile| tile.heights.at(lat, lon))
                })
                .map_or(0.0, f64::from)
        } else {
            0.0
        };
        if !self.layer(MapLayer::Terrain) {
            return Some(Under {
                house_m,
                ..NO_RELIEF
            });
        }
        let drawn = f64::from(self.settings.layers.terrain_exaggeration.clamp(
            globecraft_render::MIN_EXAGGERATION,
            globecraft_render::MAX_EXAGGERATION,
        ));
        let cache = &self.tiles.cache;
        let height = |lat: f64, lon: f64| {
            let metres = cache.elevation_m(lat, lon, GROUND_ZOOM)?;
            Some(f64::from(metres) * drawn)
        };
        let ground_m = height(lat, lon)?;
        let north = SLOPE_OVER_M / globecraft_core::METERS_PER_DEGREE;
        let east = north / lat.to_radians().cos().max(0.01);
        let rise = |a: Option<f64>, b: Option<f64>| {
            a.zip(b)
                .map_or(0.0, |(a, b)| (b - a) / (2.0 * SLOPE_OVER_M))
        };
        Some(Under {
            ground_m,
            slope: (
                rise(height(lat, lon - east), height(lat, lon + east)),
                rise(height(lat - north, lon), height(lat + north, lon)),
            ),
            house_m,
        })
    }

    /// The nearest runway around that is loaded: the end one takes off from, and which way.
    fn runway(&self, from: (f64, f64)) -> Option<((f64, f64), f64)> {
        let model = self.active_earth_model();
        let tiles = self.map_data.runways.shared_snapshot()?;
        let [first, last] = runways::nearest(&tiles, from, model)?;
        let heading = model.initial_bearing(first, last)?;
        // Towards where one looks, as far as a runway does.
        let turned = (heading - self.cam.heading).to_radians().cos() < 0.0;
        Some(if turned {
            (last, (heading + 180.0).rem_euclid(360.0))
        } else {
            (first, heading)
        })
    }

    /// Where somebody waits to take off.
    pub(super) fn runway_wanted(&self) -> Option<(f64, f64)> {
        self.motion.take_off.as_ref().map(|wish| wish.around)
    }

    /// Which way the aeroplane points, while one flies.
    pub(super) fn flown_heading(&self) -> Option<f64> {
        (self.motion.flying.as_ref()).map(|flying| flying.plane.angles_deg().0)
    }

    /// Puts the aeroplane on the runway once those around are loaded.
    fn step_take_off(&mut self) {
        let Some(wish) = &self.motion.take_off else {
            return;
        };
        let waited = wish.since.elapsed();
        let loading = self.map_data.runways.loading() || waited < RUNWAY_FIRST_WAIT;
        if loading && waited < RUNWAY_LONGEST_WAIT {
            self.ctx.request_repaint_after(RUNWAY_POLL);
            return;
        }
        let place = wish.around;
        let runway = self.runway(place);
        let Some(TakeOff { kind, .. }) = self.motion.take_off.take() else {
            return;
        };
        match runway {
            Some((end, heading)) => {
                let ground = self.under(end.0, end.1).unwrap_or_default().ground_m;
                self.status.clear();
                self.board(Aeroplane::on_ground(kind, end, ground, heading), ground);
            }
            None => self.status = self.lang.text("fly-no-runway").to_owned(),
        }
    }

    /// `camera.fly`: starts, tells the aeroplane what to do, or leaves.
    pub(super) fn fly_command(&mut self, p: Fly) -> Result<Value, String> {
        if p.on == Some(false) {
            self.motion.take_off = None;
            self.leave_flight();
            return Ok(json!({"flying": false}));
        }
        let starts = p.aircraft.is_some() || p.start.is_some() || p.lat.is_some();
        let bare = !starts && p.throttle.is_none() && p.back.is_none() && p.right.is_none();
        if self.flies() && bare {
            self.leave_flight();
            return Ok(json!({"flying": false}));
        }
        if starts || !self.flies() {
            self.start_flight(&p)?;
            if self.motion.take_off.is_some() {
                self.touch_by_user();
                let mut told = self.flying_json();
                told["looks_for_a_runway"] = true.into();
                return Ok(told);
            }
        }
        let Some(flying) = &mut self.motion.flying else {
            return Err("nobody flies".into());
        };
        if let Some(throttle) = p.throttle {
            flying.plane.throttle = throttle.clamp(0.0, 1.0);
        }
        if p.back.is_some() || p.right.is_some() {
            let told = |value: Option<f64>| value.unwrap_or(0.0).clamp(-1.0, 1.0);
            let controls = Controls {
                back: told(p.back),
                right: told(p.right),
                ..Default::default()
            };
            flying.told = Some(controls).filter(|controls| *controls != Controls::default());
        }
        self.touch_by_user();
        Ok(self.flying_json())
    }

    fn flying_json(&self) -> Value {
        let Some(flying) = &self.motion.flying else {
            return json!({"flying": false});
        };
        let plane = &flying.plane;
        let (heading, nose, bank) = plane.angles_deg();
        let (lat, lon) = plane.place();
        let state = match plane.state() {
            State::Flying => "flying",
            State::OnGround => "on_ground",
            State::Crashed => "crashed",
        };
        json!({"flying": true, "aircraft": plane.kind.code, "state": state, "lat": lat,
            "lon": lon, "height_m": plane.height_m().round(),
            "over_ground_m": (plane.height_m() - flying.ground_m).round(),
            "speed_m_s": plane.speed_m_s().round(), "climb_m_s": plane.climb_m_s(),
            "heading_deg": heading.round(), "nose_deg": nose, "bank_deg": bank,
            "throttle": plane.throttle, "stalled": plane.stalled()})
    }

    fn start_flight(&mut self, p: &Fly) -> Result<(), String> {
        if !self.can_walk() {
            return Err("one can fly over the Earth's globe only".into());
        }
        let kind: Kind = match p.aircraft.as_deref() {
            None => (self.motion.flying.as_ref()).map_or(LIGHT, |flying| flying.plane.kind),
            Some(code) => (KINDS.into_iter())
                .find(|kind| kind.code == code)
                .ok_or_else(|| format!("unknown aircraft '{code}'"))?,
        };
        let place = match (p.lat, p.lon) {
            (Some(lat), Some(lon)) => globecraft_core::coordinates::validate_coordinates(lat, lon)
                .map_err(|error| error.to_string())?,
            (None, None) => (self.cam.lat, self.cam.lon),
            _ => return Err("give both lat and lon, or neither".into()),
        };
        let heading = p.heading_deg.unwrap_or(self.cam.heading).rem_euclid(360.0);
        match p.start.as_deref() {
            None | Some("air") => self.motion.take_off = None,
            Some("runway") => {
                self.motion.take_off = Some(TakeOff {
                    kind,
                    around: place,
                    since: Instant::now(),
                });
                self.status = self.lang.text("fly-looks-for-runway").to_owned();
                return Ok(());
            }
            Some(other) => return Err(format!("unknown start '{other}'")),
        }
        let ground = (self.under(place.0, place.1).unwrap_or_default()).ground_m;
        let high = p.height_m.unwrap_or_else(|| {
            (self.cam.alt * METERS_PER_KM * 0.5).clamp(START_LEAST_M, START_MOST_M)
        });
        if !(high.is_finite() && (0.0..=20_000.0).contains(&high)) {
            return Err("height_m must be between 0 and 20,000".into());
        }
        let plane = Aeroplane::in_air(kind, place, ground + high, heading);
        self.board(plane, ground);
        Ok(())
    }

    /// Takes the seat in an aeroplane over ground of this height.
    fn board(&mut self, plane: Aeroplane, ground: f64) {
        let was = (self.motion.flying.take()).map_or(self.cam, |flying| flying.was);
        (self.motion.fly, self.motion.follow, self.motion.glide) = (None, None, None);
        (self.motion.walk, self.motion.auto_rotate) = (None, false);
        self.motion.flying = Some(Flying {
            began: plane.clone(),
            plane,
            ground_m: ground,
            controls: Controls::default(),
            told: None,
            looking: Vec2::ZERO,
            paused: false,
            help: true,
            was,
            set: self.cam,
        });
        self.step_flight(0.0);
    }

    /// Back up over the place flown to, looking as before.
    fn leave_flight(&mut self) {
        let Some(flying) = self.motion.flying.take() else {
            return;
        };
        globecraft_core::bank::set(0.0);
        let (lat, lon) = flying.plane.place();
        let high = (flying.plane.height_m() - flying.ground_m) / METERS_PER_KM;
        let heading = flying.plane.angles_deg().0;
        self.status.clear();
        let altitude = high.max(LEAVE_ALTITUDE_KM);
        self.fly_to_with_orientation(lat, lon, altitude, Some(heading), Some(flying.was.tilt));
    }

    /// The aeroplane flies on for `secs`, and the camera in it. Ends the flight when
    /// something else took the camera: a search, a tour, another view.
    pub(super) fn step_flight(&mut self, secs: f64) {
        self.step_take_off();
        let Some(mut flying) = self.motion.flying.take() else {
            return;
        };
        let taken = self.cam != flying.set
            || self.motion.fly.is_some()
            || self.motion.follow.is_some()
            || self.motion.walk.is_some()
            || !self.can_walk();
        if taken {
            globecraft_core::bank::set(0.0);
            self.status.clear();
            return;
        }
        let known = flying.ground_m;
        if !flying.paused {
            let controls = flying.told.unwrap_or(flying.controls);
            let moved = flying.plane.advance(secs, controls, |lat, lon| {
                // Not loaded yet: as high as it was.
                self.under(lat, lon).unwrap_or(Under {
                    ground_m: known,
                    ..Under::default()
                })
            });
            if moved || flying.plane.state() == State::Flying {
                self.ctx.request_repaint();
            }
        }
        let (lat, lon) = flying.plane.place();
        if let Some(under) = self.under(lat, lon) {
            flying.ground_m = under.ground_m;
        }
        let (heading, nose, bank) = flying.plane.angles_deg();
        let over_m = (flying.plane.height_m() - flying.ground_m).max(0.0);
        let eye_km = (over_m + flying.plane.kind.eye_m) / METERS_PER_KM;
        let ground_km = flying.ground_m / METERS_PER_KM;
        let eye = StandingEye::at((lat, lon), eye_km, ground_km, heading);
        let (aside, up) = (f64::from(flying.looking.x), f64::from(flying.looking.y));
        // Looking aside, the bank is no longer in front of one.
        let leans = bank * aside.to_radians().cos();
        let dips = nose * aside.to_radians().cos() - bank * aside.to_radians().sin();
        let pitch = (90.0 + dips + up).clamp(PITCH_MARGIN_DEG, 180.0 - PITCH_MARGIN_DEG);
        let cam = eye.view(aside, pitch, self.active_earth_model());
        globecraft_core::bank::set(leans);
        (self.cam, self.motion.ground_km, flying.set) = (cam, eye.ground_km(), cam);
        self.motion.flying = Some(flying);
    }

    /// The keys, a controller's sticks and the pointer while one flies over the globe in
    /// `rect`. Whether the view moves.
    pub(super) fn fly_input(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect) -> bool {
        let secs = super::frame_timing::animation_delta_secs(ui);
        let free = !ui.egui_wants_keyboard_input() && ui.memory(|m| m.focused().is_none());
        if free && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            self.leave_flight();
            return true;
        }
        let pad = self.controllers.sticks();
        let Some(flying) = &mut self.motion.flying else {
            return false;
        };
        let held = |a: Key, b: Key| {
            free && ui.input(|input| {
                let command = input.modifiers.command || input.modifiers.alt;
                !command && (input.key_down(a) || input.key_down(b))
            })
        };
        let pressed =
            |key: Key| free && ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let axis = |on: bool, against: bool| f64::from(u8::from(on)) - f64::from(u8::from(against));
        let stick = |asked: f64, now: f64| now + (asked - now) * (1.0 - (-secs / STICK_SECS).exp());
        // Up pushes the stick forward, as a pilot's hand does.
        let back = axis(held(Key::ArrowDown, Key::S), held(Key::ArrowUp, Key::W));
        let right = axis(
            held(Key::ArrowRight, Key::ArrowRight),
            held(Key::ArrowLeft, Key::ArrowLeft),
        );
        let rudder = axis(held(Key::D, Key::E), held(Key::A, Key::Q));
        let controls = &mut flying.controls;
        let settle = |value: f64| if value.abs() < 0.01 { 0.0 } else { value };
        controls.back = settle(stick(back * KEY_STICK, controls.back));
        controls.right = settle(stick(right * KEY_STICK, controls.right));
        controls.rudder = settle(stick(rudder, controls.rudder));
        controls.brake = held(Key::B, Key::B);
        let mut power = axis(
            held(Key::PageUp, Key::Plus),
            held(Key::PageDown, Key::Minus),
        );
        if let Some([left_x, left_y, right_x, _, less, more]) = pad {
            let past = |value: f64| {
                let beyond = (value.abs() - STICK_REST).max(0.0) / (1.0 - STICK_REST);
                beyond * beyond.sqrt() * value.signum()
            };
            if left_x.hypot(left_y) > STICK_REST {
                (controls.back, controls.right) = (past(-left_y), past(left_x));
            }
            if right_x.abs() > STICK_REST {
                controls.rudder = past(right_x);
            }
            power += more.max(0.0) - less.max(0.0);
        }
        if *controls != Controls::default() {
            flying.told = None;
        }
        let plane = &mut flying.plane;
        plane.throttle = (plane.throttle + power * secs / THROTTLE_SECS).clamp(0.0, 1.0);
        if pressed(Key::F) {
            plane.move_flaps(1);
        }
        if pressed(Key::V) {
            plane.move_flaps(-1);
        }
        if pressed(Key::Space) {
            flying.paused = !flying.paused;
        }
        if pressed(Key::H) {
            flying.help = !flying.help;
        }
        if pressed(Key::R) {
            flying.plane = flying.began.clone();
            flying.told = None;
        }
        // Looking around with the pointer, and back to the front.
        if resp.dragged_by(PointerButton::Primary) || resp.dragged_by(PointerButton::Secondary) {
            let field = 2.0 * globecraft_core::fov::half_tan().atan().to_degrees();
            let deg_a_point = field / f64::from(rect.height().max(1.0));
            let drag = ui.input(|input| input.pointer.delta()) * deg_a_point as f32;
            let most = LOOK_MOST_DEG as f32;
            flying.looking.x = (flying.looking.x - drag.x).clamp(-most, most);
            flying.looking.y = (flying.looking.y + drag.y).clamp(-80.0, 80.0);
        } else {
            flying.looking *= (-secs / LOOK_BACK_SECS).exp() as f32;
            if flying.looking.length() < 0.05 {
                flying.looking = Vec2::ZERO;
            }
        }
        let moves = !flying.paused && flying.plane.state() != State::Crashed;
        if moves || flying.looking != Vec2::ZERO {
            ui.ctx().request_repaint();
        }
        moves
    }

    /// The instruments and what the keys do, over the globe in `viewport`.
    pub(super) fn flight_overlay(&mut self, ui: &egui::Ui, viewport: Rect) {
        let Some(flying) = &self.motion.flying else {
            return;
        };
        let lang = self.lang;
        let seen = dials::Seen {
            plane: &flying.plane,
            // The frame on the screen may be a moment older than the aeroplane.
            horizon: (self.frame.renderer.displayed_view()).map(|(_, basis)| {
                let up = basis.c.normalize_or_zero();
                let from_view = basis.rotation_from_view();
                let along = |axis: DVec3| (from_view * axis).dot(up);
                let nose = along(DVec3::NEG_Z).clamp(-1.0, 1.0).asin();
                let bank = (-along(DVec3::X)).atan2(along(DVec3::Y));
                (nose.to_degrees(), bank.to_degrees())
            }),
            over_ground_m: flying.plane.height_m() - flying.ground_m,
            units: self.distance_units(),
            ahead: flying.looking.length() < 3.0,
        };
        dials::paint(ui, viewport, &seen, lang);
        let crashed = flying.plane.state() == State::Crashed;
        let on_ground = flying.plane.state() == State::OnGround;
        let says = if crashed {
            "fly-crashed"
        } else if flying.paused {
            "fly-paused"
        } else if on_ground && flying.plane.speed_m_s() < 1.0 {
            "fly-help-runway"
        } else {
            "fly-help"
        };
        let help = flying.help || crashed || flying.paused;
        let aircraft = flying.plane.kind;
        let mut run = None;
        egui::Area::new(egui::Id::new("fly-bar"))
            .order(egui::Order::Middle)
            .pivot(Align2::CENTER_TOP)
            .fixed_pos(viewport.center_top() + Vec2::new(0.0, BAR_MARGIN_POINTS))
            .show(ui.ctx(), |ui| {
                ui.set_max_width((viewport.width() - 2.0 * BAR_MARGIN_POINTS).max(120.0));
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    if help {
                        ui.label(lang.text(says));
                    }
                    ui.horizontal_wrapped(|ui| {
                        for kind in KINDS {
                            let label = match kind.code {
                                "jet" => "fly-jet",
                                _ => "fly-light",
                            };
                            let on = kind == aircraft;
                            if ui.selectable_label(on, lang.text(label)).clicked() && !on {
                                run = Some(json!({"aircraft": kind.code}));
                            }
                        }
                        ui.separator();
                        if ui.button(lang.text("fly-from-runway")).clicked() {
                            run = Some(json!({"start": "runway"}));
                        }
                        if ui.button(lang.text("fly-from-air")).clicked() {
                            run = Some(json!({"start": "air"}));
                        }
                        ui.separator();
                        if ui.button(lang.text("walk-leave")).clicked() {
                            run = Some(json!({"on": false}));
                        }
                    });
                });
            });
        if let Some(params) = run {
            // From where it is, not from where one looks.
            self.run_reporting("camera.fly", params);
        }
    }
}
