//! The night sky over a place (desktop plan, step 1): the globe's area looks up at the
//! stars, planets, galaxies and satellites as they stand at the app's time, with the
//! land's outline round them. Drag looks around, the wheel looks closer; what is clicked
//! is told in a tab of the side pane, which also holds the search and the sky's darkness.
//! The sky itself is reckoned by `globecraft_render::night_sky`.
pub(super) mod draw;
mod facts;
mod labels;
mod names;
mod pane;
mod reckon;
mod sky_painter;

use super::App;
use eframe::egui::{self, Color32, Key, Pos2, Rect, Sense, Vec2};
use globecraft_core::commands::SkyCommand;
pub(super) use globecraft_core::numbers::{decimal, whole};
use globecraft_data::{light_pollution, settings::workspace::PaneTab};
use globecraft_render::night_sky::{Direction, Wanted, Watcher, wanderer_direction, whereabouts};
use globecraft_render::sky_view::{Look, SkyView, angles};
use names::{InSky, planet_of};
use serde_json::{Value, json};
use std::time::Instant;

/// The view at first: towards the south, its foot on the horizon.
const FIRST_LOOK: Look = Look {
    bearing: 180.0,
    up: 28.0,
    field: 62.0,
};
/// Looked at closer than this (degrees), the view goes along with the sky, or what is
/// looked at would leave it within minutes.
const GOES_ALONG_DEG: f64 = 30.0;
/// A wide view looks up at least this share of its height at what was found.
const LOW_THINGS: f64 = 0.33;
const FIELD_EXPONENT_PER_POINT: f64 = 0.002;
const KEY_ZOOM: f64 = 1.25;
/// An arrow key turns the view by this share of its height.
const KEY_TURN: f64 = 0.12;
const GLIDE_SECS: f64 = 0.8;
/// Let go in motion the view glides on: how much of its speed is left after a second.
const GLIDES_ON: f64 = 0.02;
const LEAST_SPEED_POINTS: f32 = 20.0;
/// Something found is drawn this much of the view's height.
const FILLS: f64 = 0.3;
const CLICK_POINTS: f32 = 22.0;
/// The view is drawn anew when the sky has turned by half a point, but this often at
/// least, for its satellites and its clock.
const REDRAW_SECS: std::ops::RangeInclusive<f64> = 0.05..=1.0;

/// A place this near gives the sky its name.
const NEAR_PLACE_KM: f64 = 25.0;

/// The view on its way to something, or to another width.
#[derive(Clone, Copy, Debug)]
struct Glide {
    began: Instant,
    from: Look,
    /// Turns to what is picked, too.
    turns: bool,
    field: f64,
}

/// Looking up at the night sky.
#[derive(Default)]
pub(super) struct SkyMode {
    pub(super) open: bool,
    /// The constellations' figures are not drawn.
    plain: bool,
    /// The ground hides what is under the horizon; else one looks through it.
    solid: bool,
    /// Where one stands.
    lat: f64,
    lon: f64,
    place: String,
    look: Option<Look>,
    /// The class of the Bortle scale shown; `None`: as it is here.
    bortle: Option<u8>,
    picked: Option<InSky>,
    /// The view stays on what is picked until it is dragged.
    follows: bool,
    glide: Option<Glide>,
    speed: Vec2,
    /// The sky's time when the view was last drawn, to go along with it.
    drawn_at: Option<f64>,
    query: String,
    reckoner: reckon::Reckoner,
    painter: sky_painter::SkyPainter,
}

impl SkyMode {
    pub(super) fn close(&mut self) {
        // The settings of the view are kept for the next time, its data is not.
        *self = Self {
            plain: self.plain,
            solid: self.solid,
            bortle: self.bortle,
            ..Self::default()
        };
    }

    /// The constellations' figures and names are drawn.
    pub(super) fn figures(&self) -> bool {
        !self.plain
    }

    fn look(&self) -> Look {
        self.look.unwrap_or(FIRST_LOOK)
    }

    /// Whether one looks through the ground at what is under the horizon.
    pub(super) fn through_ground(&self) -> bool {
        !self.solid
    }

    /// How much light cities add to the sky shown.
    fn city_mcd(&self) -> f64 {
        match self.bortle {
            Some(class) => city_light(class),
            None => self.reckoner.city_mcd.unwrap_or_default(),
        }
    }

    fn watcher(&self, unix: f64) -> Watcher {
        // A glass gathers light in steps, or the sky would be reckoned at every one of
        // the wheel's.
        const STEPS: f64 = 8.0;
        Watcher {
            lat: self.lat,
            lon: self.lon,
            height_m: self.reckoner.ground_m.unwrap_or_default().max(0.0),
            unix,
            city_mcd: self.city_mcd(),
            gain: (self.look().gain() * STEPS).round() / STEPS,
            through_ground: self.through_ground(),
        }
    }

    /// Where something stands now, seen or not.
    fn stands(&self, what: &InSky, unix: f64) -> Option<Direction> {
        let wanted = match what {
            InSky::Craft(norad) => {
                let craft = self.reckoner.craft.iter().find(|one| one.norad == *norad);
                return craft.map(|craft| craft.seen.at);
            }
            // Beside its planet by less than the view shows.
            InSky::Moon(moon) => Wanted::Body(Some(planet_of(*moon))),
            InSky::Body(body) => Wanted::Body(names::BODIES[*body].1),
            // Among the stars it moves on within hours, not within a night.
            InSky::Small(designation) => {
                let body = globecraft_data::small_bodies::known(designation)?;
                Wanted::Fixed(wanderer_direction(&body.orbit, unix)?)
            }
            InSky::Star(_) | InSky::Object(_) | InSky::Figure(_) => Wanted::Fixed(what.fixed()?),
        };
        whereabouts(self.lat, self.lon, unix, wanted)
    }

    /// Picks something and turns to it, near enough to see it if it is small.
    fn go_to(&mut self, what: InSky, unix: f64) {
        let look = self.look();
        let near = self.field_for(&what, unix).filter(|_| what.is_small());
        let up = self.stands(&what, unix).map(|at| at.up);
        self.picked = Some(what);
        // Under the horizon there is only ground to look at, unless one looks through it: the
        // pane tells when it rises.
        if up.is_none_or(|up| up < 0.0 && self.solid) {
            return;
        }
        self.glide_to(true, near.map_or(look.field, |near| look.field.min(near)));
    }

    fn glide_to(&mut self, turns: bool, field: f64) {
        self.speed = Vec2::ZERO;
        self.follows |= turns;
        self.glide = Some(Glide {
            began: Instant::now(),
            from: self.look(),
            turns,
            field,
        });
    }

    /// The view's height, degrees, that shows something with a size well.
    fn field_for(&self, what: &InSky, unix: f64) -> Option<f64> {
        let size = facts::size_deg(what, &self.reckoner, unix)?;
        Some((size / FILLS).clamp(0.02, FIRST_LOOK.field))
    }

    /// When the pass of the satellite picked begins, and where it is highest (screenshots).
    #[cfg(test)]
    pub(super) fn pass_begins(&self) -> Option<(f64, f32)> {
        let Some(InSky::Craft(norad)) = &self.picked else {
            return None;
        };
        let pass = self.reckoner.pass_of(norad)??;
        Some((
            pass.shows.map_or(pass.rise, |(from, _)| from),
            pass.highest.bearing,
        ))
    }

    /// The middle of the time the pass of the satellite picked shows, and where it is
    /// highest (screenshots).
    #[cfg(test)]
    pub(super) fn pass_shows(&self) -> Option<(f64, Direction)> {
        let Some(InSky::Craft(norad)) = &self.picked else {
            return None;
        };
        let pass = self.reckoner.pass_of(norad)??;
        let (from, to) = pass.shows?;
        Some((f64::midpoint(from, to), pass.highest))
    }

    /// The brightest asteroids and comets that show (screenshots).
    #[cfg(test)]
    pub(super) fn brightest_wanderers(&self) -> String {
        let wanderers = self.reckoner.sky.iter().flat_map(|sky| &sky.wanderers);
        let told = wanderers.map(|one| format!("{} {:.1}", one.name, one.magnitude));
        told.take(12).collect::<Vec<_>>().join(", ")
    }

    /// Looks so close that what is picked fills the view (screenshots).
    #[cfg(test)]
    pub(super) fn fill_the_view(&mut self, unix: f64) {
        let field = (self.picked.as_ref()).and_then(|picked| self.field_for(picked, unix));
        if let Some(field) = field {
            self.glide_to(true, field * 0.7);
        }
    }

    /// Moves the view on: a glide, the way it was let go, the sky's own turning.
    fn move_on(&mut self, unix: f64, elapsed: f64) -> bool {
        let was = self.drawn_at.replace(unix).unwrap_or(unix);
        let mut look = self.look();
        let target = (self.picked.as_ref())
            .and_then(|picked| self.stands(picked, unix))
            .map(|at| (f64::from(at.bearing), f64::from(at.up)));
        let mut moving = true;
        if let Some(glide) = self.glide {
            let part = (glide.began.elapsed().as_secs_f64() / GLIDE_SECS).min(1.0);
            let eased = part * part * (3.0 - 2.0 * part);
            // Even steps of time are even steps of size.
            look.field = glide.from.field * (glide.field / glide.from.field).powf(eased);
            if let (true, Some((bearing, up))) = (glide.turns, target) {
                // The shorter way round.
                let round = (bearing - glide.from.bearing + 540.0).rem_euclid(360.0) - 180.0;
                look.bearing = glide.from.bearing + round * eased;
                // In a wide view what is low stands under the middle, not in the ground's.
                let wide = glide.field > GOES_ALONG_DEG;
                let least = if wide { glide.field * LOW_THINGS } else { 0.0 };
                let up = if up < 0.0 && !self.solid {
                    up
                } else {
                    up.max(least)
                };
                look.up = glide.from.up + (up - glide.from.up) * eased;
            }
            if part >= 1.0 {
                self.glide = None;
            }
        } else if self.speed.length() > LEAST_SPEED_POINTS {
            look = dragged(look, self.speed * elapsed as f32, self.painter.height);
            self.speed *= GLIDES_ON.powf(elapsed) as f32;
        } else if look.field < GOES_ALONG_DEG {
            match target.filter(|_| self.follows) {
                Some((bearing, up)) => (look.bearing, look.up) = (bearing, up),
                None => look = look.along(self.lat, unix - was),
            }
            moving = false;
        } else {
            moving = false;
        }
        self.look = Some(look.within());
        moving
    }

    /// Drag, wheel, pinch and keys.
    fn input(&mut self, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
        if response.drag_started() {
            (self.glide, self.follows, self.speed) = (None, false, Vec2::ZERO);
        }
        if response.dragged() {
            let look = dragged(self.look(), response.drag_delta(), rect.height());
            self.look = Some(look.within());
        }
        if response.drag_stopped() {
            self.speed = ui.input(|input| input.pointer.velocity());
        }
        if let Some(at) = response.hover_pos() {
            let (scroll, pinch) =
                ui.input(|input| (input.smooth_scroll_delta.y, input.zoom_delta()));
            let larger = (f64::from(scroll) * FIELD_EXPONENT_PER_POINT).exp() * f64::from(pinch);
            if (larger - 1.0).abs() > 1e-6 {
                self.closer(larger, at, rect);
            }
        }
        let typing = ui.ctx().egui_wants_keyboard_input();
        if typing || egui::Popup::is_any_open(ui.ctx()) {
            return;
        }
        let pressed = |key| ui.input(|input| input.modifiers.is_none() && input.key_pressed(key));
        let step = self.look().field * KEY_TURN;
        for (key, right, up) in [
            (Key::ArrowLeft, -1.0, 0.0),
            (Key::ArrowRight, 1.0, 0.0),
            (Key::ArrowUp, 0.0, 1.0),
            (Key::ArrowDown, 0.0, -1.0),
        ] {
            if pressed(key) {
                self.follows = false;
                let mut look = self.look();
                look.bearing += right * step / look.up.to_radians().cos().max(0.2);
                look.up += up * step;
                self.look = Some(look.within());
            }
        }
        for (keys, larger) in [
            ([Key::Plus, Key::Equals], KEY_ZOOM),
            ([Key::Minus, Key::Minus], 1.0 / KEY_ZOOM),
        ] {
            if keys.into_iter().any(pressed) {
                self.closer(larger, rect.center(), rect);
            }
        }
    }

    /// Looks closer, what is under `at` staying there.
    fn closer(&mut self, larger: f64, at: Pos2, rect: Rect) {
        self.glide = None;
        let look = self.look();
        let mut closer = Look {
            field: look.field / larger,
            ..look
        }
        .within();
        if !self.follows {
            let there = angles(SkyView::new(look, rect).direction(at));
            let now = angles(SkyView::new(closer, rect).direction(at));
            let round = (there.0 - now.0 + 540.0).rem_euclid(360.0) - 180.0;
            // Near the zenith a point aside is a long way round.
            if look.up.abs() < 75.0 {
                closer.bearing += round;
            }
            closer.up += there.1 - now.1;
        }
        self.look = Some(closer.within());
    }
}

/// The view after its sky was dragged by `by` points in a view `height` points high.
fn dragged(look: Look, by: Vec2, height: f32) -> Look {
    let degrees = look.field / f64::from(height.max(1.0));
    Look {
        bearing: look.bearing
            - f64::from(by.x) * degrees / look.up.to_radians().cos().abs().max(0.15),
        up: look.up + f64::from(by.y) * degrees,
        ..look
    }
}

/// How much light cities add in the middle of a class of the Bortle scale, mcd/m²; none
/// in the first, the perfect sky.
fn city_light(class: u8) -> f64 {
    let least = light_pollution::BORTLE_DARKNESS;
    let class = usize::from(class);
    let darkness = match class {
        0 | 1 => return 0.0,
        2..=8 => f64::midpoint(least[class - 2], least[class - 1]),
        _ => least[7] - 0.6,
    };
    light_pollution::luminance(darkness) - light_pollution::NATURAL_MCD
}

impl App {
    /// Runs `world.sky` or a `sky.*` command.
    pub(super) fn run_sky(&mut self, command: SkyCommand) -> Result<Value, String> {
        let unix = self.scene_unix();
        Ok(match command {
            SkyCommand::Open(p) => {
                if p.on.unwrap_or(!self.night.open) {
                    let at = match (p.lat, p.lon) {
                        (Some(lat), Some(lon)) => {
                            globecraft_core::coordinates::validate_coordinates(lat, lon)
                                .map_err(|error| error.to_string())?
                        }
                        (None, None) => (self.cam.lat, self.cam.lon),
                        _ => return Err("lat and lon go together".into()),
                    };
                    self.open_sky(at)?;
                } else {
                    self.night.close();
                    self.settings.workspace.close_right(PaneTab::Sky);
                    self.touch();
                }
                json!({"on": self.night.open, "lat": self.night.lat, "lon": self.night.lon})
            }
            SkyCommand::Find(p) => {
                if !self.night.open {
                    self.open_sky((self.cam.lat, self.cam.lon))?;
                }
                let found = names::search(&p.name, self.lang, self.live.satellites.snapshot());
                let Some((what, name)) = found.into_iter().next() else {
                    return Err(format!("nothing in the sky is called {}", p.name));
                };
                self.night.go_to(what.clone(), unix);
                let at = self.night.stands(&what, unix);
                json!({"id": what.id(), "name": name,
                    "bearing": at.map(|at| at.bearing), "up": at.map(|at| at.up)})
            }
            SkyCommand::Select(p) => {
                self.night.picked = match p.id {
                    Some(id) => Some(InSky::from_id(&id).ok_or("no such id in the sky")?),
                    None => None,
                };
                self.night.follows = false;
                if self.night.picked.is_some() {
                    self.settings.workspace.open_right(PaneTab::Sky);
                }
                json!({"id": self.night.picked.as_ref().map(InSky::id)})
            }
            SkyCommand::Look(p) => {
                let look = self.night.look();
                if p.bearing.is_some() || p.up.is_some() {
                    self.night.follows = false;
                }
                (self.night.glide, self.night.speed) = (None, Vec2::ZERO);
                let look = Look {
                    bearing: p.bearing.unwrap_or(look.bearing),
                    up: p.up.unwrap_or(look.up),
                    field: p.field.unwrap_or(look.field),
                }
                .within();
                self.night.look = Some(look);
                json!({"bearing": look.bearing, "up": look.up, "field": look.field})
            }
            SkyCommand::LightPollution(p) => {
                self.night.bortle = match p.bortle {
                    0 => None,
                    class @ 1..=9 => Some(class as u8),
                    _ => return Err("the Bortle scale goes from 1 to 9".into()),
                };
                json!({"bortle": p.bortle})
            }
            SkyCommand::Constellations(p) => {
                self.night.plain = !p.on.unwrap_or(self.night.plain);
                json!({"on": self.night.figures()})
            }
            SkyCommand::Ground(p) => {
                self.night.solid = !p.on.unwrap_or(self.night.solid);
                json!({"on": !self.night.solid})
            }
        })
    }

    fn open_sky(&mut self, (lat, lon): (f64, f64)) -> Result<(), String> {
        if !self.explorer.on_earth() {
            return Err("the night sky is seen from the Earth".into());
        }
        self.flat_earth.open = false;
        self.space.close();
        self.motion.fly = None;
        let look = self.night.look;
        self.night.close();
        let near = self.here_info(lat, lon, self.borders.loader.admin_areas_at(lat, lon));
        let coordinates = self.settings.coordinate_display.format(lat, lon);
        self.night.place = (near.nearest)
            .filter(|(_, km, _)| *km < NEAR_PLACE_KM)
            .map(|(name, ..)| name)
            .into_iter()
            .chain(coordinates)
            .collect::<Vec<_>>()
            .join(" · ");
        (self.night.lat, self.night.lon) = (lat, lon);
        self.night.look = look;
        self.night.open = true;
        self.settings.workspace.open_right(PaneTab::Sky);
        Ok(())
    }

    /// The night sky in the globe's place.
    pub(super) fn sky_view(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        self.pointer.cursor = None;
        let unix = self.scene_unix();
        // Worked on beside the app, which its painting reads.
        let mut night = std::mem::take(&mut self.night);
        night.painter.height = rect.height();
        night.input(ui, &response, rect);
        let elapsed = super::frame_timing::animation_delta_secs(ui);
        let moving = night.move_on(unix, elapsed);
        let watcher = night.watcher(unix);
        let view = SkyView::new(night.look(), rect);
        night.reckoner.update(
            &reckon::Tools {
                ctx: ui.ctx(),
                runtime: &self.runtime,
                tiles: &self.tiles.cache,
                satellites: self.live.satellites.snapshot(),
            },
            &watcher,
            night.look(),
            &view,
            night.picked.as_ref(),
        );
        let lang = self.lang;
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::BLACK);
        night.paint(&painter, rect, &view, unix, lang);
        if response.clicked()
            && let Some(at) = response.interact_pointer_pos()
        {
            let hit = night.painter.at(at, CLICK_POINTS);
            // What is clicked again is let go.
            let hit = hit.filter(|hit| Some(hit) != night.picked.as_ref());
            self.night = night;
            self.run_reporting("sky.select", json!({"id": hit.map(|hit| hit.id())}));
            night = std::mem::take(&mut self.night);
        }
        if response.double_clicked()
            && let Some(at) = response.interact_pointer_pos()
            && let Some(hit) = night.painter.at(at, CLICK_POINTS)
        {
            night.go_to(hit, unix);
        }
        if moving {
            ui.ctx().request_repaint();
        } else {
            let turns =
                self.time.speed().abs().max(1.0) * globecraft_render::sky_view::TURNS_DEG_PER_SEC;
            let half_a_point = 0.5 / (view.points_per_degree() * turns);
            let after = half_a_point.clamp(*REDRAW_SECS.start(), *REDRAW_SECS.end());
            let after = if night.reckoner.craft_shows() {
                after.min(0.1)
            } else {
                after
            };
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(after));
        }
        self.night = night;
        self.sky_words(ui, rect);
        let under = rect.min + Vec2::new(18.0, 84.0);
        self.view_buttons(ui, under, PaneTab::Sky, "world.sky");
        super::ui::surface::remember_globe_rect(ui.ctx(), rect);
        self.timeline_bar(&ui.ctx().clone(), rect);
        let escape = ui.input(|input| input.key_pressed(Key::Escape));
        if escape && !ui.ctx().egui_wants_keyboard_input() && !egui::Popup::is_any_open(ui.ctx()) {
            if self.night.picked.is_some() {
                self.run_reporting("sky.select", json!({}));
            } else {
                self.run_reporting("world.sky", json!({"on": false}));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_render::sky_view::vector;

    #[test]
    fn a_bortle_class_is_lit_as_its_scale_says() {
        assert_eq!(city_light(1), 0.0);
        for class in 2..=9 {
            let sky = city_light(class) + light_pollution::NATURAL_MCD;
            let darkness = -2.5 * (sky / 1.08e8).log10();
            assert_eq!(light_pollution::bortle(darkness), class);
        }
    }

    #[test]
    fn the_sky_goes_with_the_hand_and_the_wheel_keeps_what_is_under_the_pointer() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1_200.0, 800.0));
        let look = Look {
            bearing: 180.0,
            up: 30.0,
            field: 40.0,
        };
        let star = vector(Direction {
            bearing: 180.0,
            up: 30.0,
        });
        let after = dragged(look, Vec2::new(60.0, -20.0), rect.height());
        let at = SkyView::new(after, rect).find(star).unwrap() - rect.center();
        assert!((at - Vec2::new(60.0, -20.0)).length() < 3.0, "{at:?}");
        let mut night = SkyMode {
            look: Some(look),
            ..SkyMode::default()
        };
        let pointer = Pos2::new(800.0, 300.0);
        let before = SkyView::new(look, rect).direction(pointer);
        night.closer(4.0, pointer, rect);
        let there = SkyView::new(night.look(), rect).find(before).unwrap();
        assert!((there - pointer).length() < 25.0, "{there:?}");
    }
}
