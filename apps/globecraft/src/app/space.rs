//! The solar system (desktop plan, steps 3 and 4): the globe's area shows the Sun, the
//! planets and their moons, asteroids and comets as they stand at the app's time. Drag
//! turns the view round what it looks at, the wheel goes nearer or farther, a double click
//! flies to something, and going down to a world with maps lands on its globe.
mod painter;
mod pane;
pub(super) mod rings;

use super::App;
use super::articles::Job;
use eframe::egui::{self, Color32, Key, Rect, Sense};
use glam::DVec3;
use globecraft_core::body::Body;
use globecraft_core::commands::SpaceCommand;
use globecraft_core::math::ll_to_v3;
use globecraft_core::tour::SpaceCam;
use globecraft_data::settings::workspace::PaneTab;
use globecraft_data::small_bodies::{self, Pass, SmallBody};
use globecraft_render::solar_system::{EARTH, Extra, Heavens, PLUTO, SATURN, Thing, search};
use globecraft_render::space_view::{KM_PER_AU, SpaceView};
use painter::{Scene, Shows, SpacePainter};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const TURN_DEG_PER_POINT: f64 = 0.28;
const ZOOM_PER_POINT: f64 = 0.0032;
const KEY_ZOOM: f64 = 1.3;
const KEY_TURN_DEG: f64 = 8.0;
const FARTHEST_AU: f64 = 220.0;
const MOST_OVER_DEG: f64 = 89.0;
const FLIGHT_SECS: f64 = 1.8;
/// Something with a disc is seen from so many times its radius when flown to.
const FROM_RADII: f64 = 7.0;
/// Going nearer than so many radii lands on the globe of a world.
const LAND_AT_RADII: f64 = 3.0;
/// The view opened from a globe goes out to here: the Moon's way round the Earth fits.
const EARTH_AND_MOON_AU: f64 = 0.009;
const CLICK_POINTS: f32 = 14.0;
/// The time shown is drawn anew this often while it runs as the clock does.
const REDRAW: Duration = Duration::from_secs(1);
const ASK_AGAIN: Duration = Duration::from_secs(6 * 3_600);

/// On the way from one thing, or distance, to another.
#[derive(Clone, Debug)]
struct Flight {
    began: Instant,
    from: Thing,
    from_distance: f64,
    to_distance: f64,
    /// Round and over the ecliptic, from and to.
    turns: Option<[(f64, f64); 2]>,
}

type Asked = (
    Result<Vec<SmallBody>, globecraft_data::Error>,
    Result<Vec<Pass>, globecraft_data::Error>,
);

pub(super) struct Space {
    pub(super) open: bool,
    /// What the view turns round.
    focus: Thing,
    picked: Option<Thing>,
    /// Where the eye is from there: degrees round the ecliptic and over it, au away.
    along: f64,
    over: f64,
    distance: f64,
    flight: Option<Flight>,
    /// A tour's way from one thing to another: what it leaves, and how far it has come.
    leaving: Option<(Thing, f64)>,
    shows: Shows,
    query: String,
    extra: Extra,
    passes: Vec<Pass>,
    asked: Option<Instant>,
    failed: bool,
    job: Job<Asked>,
    /// The orbit of a passing asteroid being asked for.
    one: Job<Result<Option<SmallBody>, globecraft_data::Error>>,
    painter: SpacePainter,
    /// Where the Sun's family stood when it was drawn last.
    heavens: Option<(f64, Heavens)>,
}

impl Default for Space {
    fn default() -> Self {
        Self {
            open: false,
            focus: Thing::Sun,
            picked: None,
            along: 0.0,
            over: 25.0,
            distance: 3.0,
            flight: None,
            leaving: None,
            shows: Shows {
                orbits: true,
                names: true,
                asteroids: true,
                comets: true,
            },
            query: String::new(),
            extra: Extra::default(),
            passes: Vec::new(),
            asked: None,
            failed: false,
            job: Job::default(),
            one: Job::default(),
            painter: SpacePainter::default(),
            heavens: None,
        }
    }
}

impl Space {
    pub(super) fn close(&mut self) {
        self.open = false;
        self.flight = None;
        self.query.clear();
    }

    /// The next asteroid to pass: its designation, when, and how far away, au.
    #[cfg(test)]
    pub(super) fn next_pass(&self) -> Option<(String, f64, f64)> {
        let now = globecraft_core::math::now_unix();
        let pass = self.passes.iter().find(|pass| pass.unix > now)?;
        Some((pass.designation.clone(), pass.unix, pass.distance_au))
    }

    /// The nearest the eye may come to something, au.
    /// What it looks at and from where, while it is open.
    pub(super) fn cam(&self) -> Option<SpaceCam> {
        self.open.then(|| SpaceCam {
            center: self.focus.id(),
            along: self.along,
            over: self.over,
            distance_au: self.distance,
        })
    }

    pub(super) fn name_of(&self, id: &str, lang: globecraft_core::language::Lang) -> String {
        Thing::from_id(id).map_or_else(|| id.to_owned(), |thing| thing.name(lang, &self.extra))
    }

    /// Opens on a tour's view, between two things as far as it has come from the one
    /// it leaves.
    pub(super) fn show_view(&mut self, cam: &SpaceCam, leaving: Option<(String, f64)>) {
        self.open = true;
        self.flight = None;
        self.focus = Thing::from_id(&cam.center).unwrap_or(Thing::Sun);
        (self.along, self.over) = (cam.along, cam.over);
        self.distance = (cam.distance_au).clamp(self.nearest(&self.focus), FARTHEST_AU);
        self.leaving = leaving.and_then(|(from, u)| Some((Thing::from_id(&from)?, u)));
    }

    fn nearest(&self, thing: &Thing) -> f64 {
        let radius = thing.radius_km(&self.extra) / KM_PER_AU;
        let least = if thing.shape().is_some() { 0.0 } else { 2e-8 };
        (radius * 1.6).max(least)
    }

    /// From how far something is seen well, au.
    fn fits(&self, thing: &Thing) -> f64 {
        match thing {
            // Its dot would tell nothing: some of the way round it does.
            Thing::Small(_) if thing.world().is_none() && thing.shape().is_none() => 0.6,
            _ => thing.radius_km(&self.extra) / KM_PER_AU * FROM_RADII,
        }
    }

    fn fly_to(&mut self, thing: Thing, distance: f64) {
        let from = std::mem::replace(&mut self.focus, thing);
        let nearest = self.nearest(&self.focus);
        self.flight = Some(Flight {
            began: Instant::now(),
            from,
            from_distance: self.distance,
            to_distance: distance.clamp(nearest, FARTHEST_AU),
            turns: None,
        });
    }

    /// Whether what is picked has this name in commands.
    pub(super) fn is_picked(&self, id: &str) -> bool {
        self.picked.as_ref().is_some_and(|thing| thing.id() == id)
    }

    /// Whether something is drawn beside the planets (`space.show`'s words).
    pub(super) fn is_shown(&self, what: &str) -> bool {
        match what {
            "orbits" => self.shows.orbits,
            "names" => self.shows.names,
            "asteroids" => self.shows.asteroids,
            "comets" => self.shows.comets,
            _ => false,
        }
    }

    /// Flies to something to see it well: a globe from the side the Sun lights.
    fn visit(&mut self, thing: Thing) {
        const BESIDE_SUN_DEG: f64 = 38.0;
        const OVER_DEG: f64 = 14.0;
        let distance = self.fits(&thing);
        let place = (self.heavens.as_ref()).map(|(_, heavens)| heavens.place(&thing, &self.extra));
        let shown_near = thing.world().is_some() || thing.shape().is_some();
        let globe = thing != Thing::Sun && (shown_near || !matches!(thing, Thing::Small(_)));
        let unix = self.heavens.as_ref().map_or(0.0, |(unix, _)| *unix);
        let north = thing.fixed_from_ecliptic(unix).transpose().z_axis;
        let saturn = thing == Thing::Planet(SATURN);
        self.fly_to(thing, distance);
        if let (Some(place), true, Some(flight)) = (place, globe, &mut self.flight) {
            let sun = (-place.y).atan2(-place.x).to_degrees();
            // The shorter way round.
            let round = (sun - BESIDE_SUN_DEG - self.along + 540.0).rem_euclid(360.0) - 180.0;
            let from = (self.along, self.over);
            let along = self.along + round;
            // Saturn from where its rings are lit, and not from their edge.
            let shows = |over: &f64| {
                const LEAST: f64 = 0.22;
                let ((sin, cos), (up, flat)) =
                    (along.to_radians().sin_cos(), over.to_radians().sin_cos());
                let eye = DVec3::new(cos * flat, sin * flat, up).dot(north);
                !saturn || eye * north.dot(-place).signum() > LEAST
            };
            let over = [OVER_DEG, -OVER_DEG, 26.0, -26.0, 40.0, -40.0, 55.0, -55.0];
            let over = over.into_iter().find(shows).unwrap_or(OVER_DEG);
            flight.turns = Some([from, (along, over)]);
        }
    }

    /// What the view looks at now and from how far; moves a flight on.
    fn stand(&mut self, heavens: &Heavens, reduce_motion: bool) -> (DVec3, f64) {
        let to = heavens.place(&self.focus, &self.extra);
        let Some(flight) = &self.flight else {
            let Some((from, eased)) = &self.leaving else {
                return (to, self.distance);
            };
            let from = heavens.place(from, &self.extra);
            return (
                from.lerp(to, *eased),
                self.distance + draws_back(from.distance(to), *eased),
            );
        };
        let part = (flight.began.elapsed().as_secs_f64() / FLIGHT_SECS).min(1.0);
        let turned = |eased: f64| {
            let [(along, over), (to_along, to_over)] = flight.turns?;
            let mix = |from: f64, to: f64| from + (to - from) * eased;
            Some((mix(along, to_along), mix(over, to_over)))
        };
        let done = part >= 1.0 || reduce_motion;
        let eased = if done {
            1.0
        } else {
            part * part * part * (part * (part * 6.0 - 15.0) + 10.0)
        };
        if let Some((along, over)) = turned(eased) {
            (self.along, self.over) = (along.rem_euclid(360.0), over);
        }
        if done {
            self.distance = flight.to_distance;
            self.flight = None;
            return (to, self.distance);
        }
        let from = heavens.place(&flight.from, &self.extra);
        let distance =
            flight.from_distance * (flight.to_distance / flight.from_distance).powf(eased);
        self.distance = distance + draws_back(from.distance(to), eased);
        (from.lerp(to, eased), self.distance)
    }

    /// Drag, wheel, pinch and keys. Whether the user went nearer.
    fn input(&mut self, ui: &egui::Ui, response: &egui::Response) -> bool {
        let mut nearer = false;
        let mut zoom = |space: &mut Self, times: f64| {
            // A wheel still turning takes nothing from a flight that draws back.
            let draws_back = |flight: &Flight| flight.to_distance > flight.from_distance;
            if times < 1.0 && space.flight.as_ref().is_some_and(draws_back) {
                return;
            }
            if let Some(flight) = space.flight.take() {
                space.distance = flight.to_distance;
            }
            let nearest = space.nearest(&space.focus);
            space.distance = (space.distance / times).clamp(nearest, FARTHEST_AU);
            nearer |= times > 1.0;
        };
        if response.dragged() {
            // The hand has it now.
            if let Some(flight) = &mut self.flight {
                flight.turns = None;
            }
            let delta = response.drag_delta();
            self.along -= f64::from(delta.x) * TURN_DEG_PER_POINT;
            self.over += f64::from(delta.y) * TURN_DEG_PER_POINT;
        }
        if response.hovered() {
            let (scroll, pinch) =
                ui.input(|input| (input.smooth_scroll_delta.y, input.zoom_delta()));
            let times = (f64::from(scroll) * ZOOM_PER_POINT).exp() * f64::from(pinch);
            if (times - 1.0).abs() > 1e-6 {
                zoom(self, times);
            }
        }
        if !ui.ctx().egui_wants_keyboard_input() && !egui::Popup::is_any_open(ui.ctx()) {
            let pressed =
                |key| ui.input(|input| input.modifiers.is_none() && input.key_pressed(key));
            for (key, along, over) in [
                (Key::ArrowLeft, -KEY_TURN_DEG, 0.0),
                (Key::ArrowRight, KEY_TURN_DEG, 0.0),
                (Key::ArrowUp, 0.0, KEY_TURN_DEG),
                (Key::ArrowDown, 0.0, -KEY_TURN_DEG),
            ] {
                if pressed(key) {
                    self.along += along;
                    self.over += over;
                }
            }
            for (keys, times) in [
                ([Key::Plus, Key::Equals], KEY_ZOOM),
                ([Key::Minus, Key::Minus], 1.0 / KEY_ZOOM),
            ] {
                if keys.into_iter().any(pressed) {
                    zoom(self, times);
                }
            }
        }
        self.along = self.along.rem_euclid(360.0);
        self.over = self.over.clamp(-MOST_OVER_DEG, MOST_OVER_DEG);
        nearer
    }

    /// Asks for the comets of now and the passing asteroids, and takes what came.
    fn update(&mut self, ctx: &egui::Context, app: &globecraft_data::runtime::ServiceRuntime) {
        if let Some((comets, passes)) = self.job.take() {
            self.failed = false;
            match comets {
                Ok(comets) => self.extra.add(comets),
                Err(error) => {
                    globecraft_data::log_line!("comets: {error}");
                    self.failed = true;
                }
            }
            match passes {
                Ok(passes) => self.passes = passes,
                Err(error) => {
                    globecraft_data::log_line!("asteroids passing the Earth: {error}");
                    self.failed = true;
                }
            }
        }
        match self.one.take() {
            Some(Ok(Some(body))) => self.extra.add(vec![body]),
            Some(Err(error)) => globecraft_data::log_line!("an asteroid's orbit: {error}"),
            _ => {}
        }
        if self.asked.is_none_or(|asked| asked.elapsed() > ASK_AGAIN) && self.job.idle() {
            self.asked = Some(Instant::now());
            let done = self.job.begin(ctx);
            let now = globecraft_core::math::now_unix();
            app.spawn(async move {
                let (comets, passes) = (
                    small_bodies::comets(now).await,
                    small_bodies::passes().await,
                );
                done((comets, passes));
            });
        }
        // What is picked may be an asteroid only the list of passes knows.
        if let Some(Thing::Small(designation)) = &self.picked
            && self.extra.small(designation).is_none()
            && self.one.idle()
        {
            let done = self.one.begin(ctx);
            let designation = designation.clone();
            app.spawn(async move { done(small_bodies::body(&designation).await) });
        }
    }
}

impl App {
    /// The bodies whose true shapes are known: their names in commands and in words.
    pub(super) fn small_worlds(&self) -> Vec<(String, String, &'static str)> {
        Thing::with_shapes()
            .map(|thing| {
                let extra = &self.space.extra;
                (
                    thing.id(),
                    thing.name(self.lang, extra),
                    icon(&thing, extra),
                )
            })
            .collect()
    }

    /// Opens the solar system from the world shown, as it is seen now, and draws back.
    fn open_space(&mut self) {
        self.flat_earth.open = false;
        self.night.close();
        self.motion.fly = None;
        self.motion.glide = None;
        let world = self.world().unwrap_or(Body::Earth);
        let thing = Thing::of_world(world);
        let unix = self.scene_unix();
        let space = &mut self.space;
        // The eye stays over the point it is over.
        let turned = thing.fixed_from_ecliptic(unix).transpose();
        let out = turned * ll_to_v3(self.cam.lat, self.cam.lon);
        space.along = out.y.atan2(out.x).to_degrees().rem_euclid(360.0);
        space.over = out.z.asin().to_degrees().clamp(-60.0, 60.0);
        let radii = 1.0 + self.cam.alt / globecraft_core::EARTH_RADIUS_KM;
        space.distance = thing.radius_km(&space.extra) / KM_PER_AU * radii.max(2.0);
        let away = match &thing {
            Thing::Planet(EARTH) | Thing::Moon => EARTH_AND_MOON_AU,
            Thing::MoonOf(_) | Thing::Companion(_) => {
                // What it goes round comes into view.
                let host = thing.goes_round().map(|(host, _)| host).unwrap_or_default();
                host.radius_km(&space.extra) / KM_PER_AU * 14.0
            }
            Thing::Planet(_) => space.distance * 9.0,
            _ => space.distance * 4.0,
        };
        space.focus = thing.clone();
        space.picked = Some(thing.clone());
        space.fly_to(thing, away);
        space.open = true;
        self.settings.workspace.open_right(PaneTab::Space);
        self.touch();
    }

    /// Leaves for the globe of a world, over the point the eye is over.
    fn land(&mut self, world: Body) {
        let unix = self.scene_unix();
        let space = &self.space;
        let (sin, cos) = space.along.to_radians().sin_cos();
        let (up, flat) = space.over.to_radians().sin_cos();
        let out = DVec3::new(cos * flat, sin * flat, up);
        let over = Thing::of_world(world).fixed_from_ecliptic(unix) * out;
        self.space.close();
        self.settings.workspace.close_right(PaneTab::Space);
        self.go_to_world(world);
        self.cam.lat = over.z.clamp(-1.0, 1.0).asin().to_degrees().clamp(
            -globecraft_core::MAX_CAMERA_LATITUDE_DEG,
            globecraft_core::MAX_CAMERA_LATITUDE_DEG,
        );
        self.cam.lon = over.y.atan2(over.x).to_degrees();
        (self.cam.heading, self.cam.tilt, self.cam.look_up) = (0.0, 0.0, 0.0);
        self.cam.alt = LANDED_ALTITUDE_KM;
        self.touch_by_user();
    }

    /// Runs `world.solarSystem` and the `space.*` commands.
    pub(super) fn run_space(&mut self, command: SpaceCommand) -> Result<Value, String> {
        Ok(match command {
            SpaceCommand::Open(p) => {
                let on = p.on.unwrap_or(!self.space.open);
                if on && !self.space.open {
                    self.open_space();
                } else if !on && self.space.open {
                    self.space.close();
                    self.settings.workspace.close_right(PaneTab::Space);
                    self.touch();
                }
                json!({"on": self.space.open})
            }
            SpaceCommand::Find(p) => {
                if !self.space.open {
                    self.open_space();
                }
                let known = Thing::from_id(&p.name).filter(|thing| match thing {
                    Thing::Small(designation) => self.space.extra.small(designation).is_some(),
                    _ => true,
                });
                let found = search(&p.name, self.lang, &self.space.extra);
                let thing = known
                    .or_else(|| found.into_iter().next())
                    .or_else(|| self.pass_named(&p.name))
                    .ok_or_else(|| format!("nothing in the solar system is called {}", p.name))?;
                self.space.picked = Some(thing.clone());
                self.space.visit(thing.clone());
                self.settings.workspace.open_right(PaneTab::Space);
                json!({"id": thing.id(), "name": thing.name(self.lang, &self.space.extra)})
            }
            SpaceCommand::Select(p) => {
                self.space.picked = match p.id {
                    Some(id) => Some(Thing::from_id(&id).ok_or("no such id")?),
                    None => None,
                };
                if self.space.picked.is_some() {
                    self.settings.workspace.open_right(PaneTab::Space);
                }
                json!({"id": self.space.picked.as_ref().map(Thing::id)})
            }
            SpaceCommand::Look(p) => {
                let space = &mut self.space;
                if let Some(center) = p.center {
                    space.focus = Thing::from_id(&center).ok_or("no such id")?;
                }
                space.flight = None;
                space.along = p.along.unwrap_or(space.along).rem_euclid(360.0);
                space.over = (p.over.unwrap_or(space.over)).clamp(-MOST_OVER_DEG, MOST_OVER_DEG);
                let nearest = space.nearest(&space.focus);
                space.distance =
                    (p.distance_au.unwrap_or(space.distance)).clamp(nearest, FARTHEST_AU);
                json!({"center": space.focus.id(), "along": space.along, "over": space.over,
                    "distance_au": space.distance})
            }
            SpaceCommand::Show(p) => {
                let shows = &mut self.space.shows;
                let shown = match p.what.as_str() {
                    "orbits" => &mut shows.orbits,
                    "names" => &mut shows.names,
                    "asteroids" => &mut shows.asteroids,
                    "comets" => &mut shows.comets,
                    _ => return Err("what is orbits, names, asteroids or comets".into()),
                };
                *shown = p.on.unwrap_or(!*shown);
                json!({"what": p.what, "on": *shown})
            }
        })
    }

    /// A passing asteroid by its designation.
    fn pass_named(&self, name: &str) -> Option<Thing> {
        let fold = globecraft_core::language::fold_name;
        let mut passes = self.space.passes.iter();
        let pass = passes.find(|pass| fold(&pass.designation) == fold(name))?;
        Some(Thing::Small(pass.designation.clone()))
    }

    /// The solar system in the globe's place.
    pub(super) fn space_view(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        self.pointer.cursor = None;
        let unix = self.scene_unix();
        let reduce_motion = self.reduce_motion();
        // Worked on beside the app, which its painting reads.
        let mut space = std::mem::take(&mut self.space);
        let before = space.cam();
        let nearer = space.input(ui, &response);
        let moved = space.cam() != before;
        if moved {
            space.leaving = None;
        }
        space.update(ui.ctx(), &self.runtime);
        if space.heavens.as_ref().is_none_or(|(of, _)| *of != unix) {
            space.heavens = Heavens::at(unix).map(|heavens| (unix, heavens));
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::BLACK);
        let Some((_, heavens)) = space.heavens.take() else {
            self.space = space;
            return;
        };
        let (target, distance) = space.stand(&heavens, reduce_motion);
        let view = SpaceView::new(target, distance, space.along, space.over, rect);
        let mut brush = std::mem::take(&mut space.painter);
        brush.paint(&Scene {
            painter: &painter,
            view: &view,
            heavens: &heavens,
            unix,
            extra: &space.extra,
            lang: self.lang,
            shows: space.shows,
            sun: self.sun.surface.as_ref(),
            picked: space.picked.as_ref(),
            distance,
        });
        let hit = (response.interact_pointer_pos()).and_then(|at| brush.at(at, CLICK_POINTS));
        space.painter = brush;
        space.heavens = Some((unix, heavens));
        let flying = space.flight.is_some();
        // Down to a world: its globe takes over.
        let lands = (space.focus.world())
            .filter(|_| nearer && !flying)
            .filter(|_| {
                let radius = space.focus.radius_km(&space.extra) / KM_PER_AU;
                space.distance < radius * LAND_AT_RADII
            });
        self.space = space;
        if moved {
            // A tour stops for the hand.
            self.touch_by_user();
        }
        self.paint_tour_dark(&painter, rect);
        if response.double_clicked()
            && let Some(thing) = hit.clone()
        {
            self.space.picked = Some(thing.clone());
            self.space.visit(thing);
        } else if response.clicked() {
            let id = hit.map(|thing| thing.id());
            self.run_reporting("space.select", json!({ "id": id }));
        }
        super::ui::surface::remember_globe_rect(ui.ctx(), rect);
        if !self.capturing_globe() {
            self.space_words(ui, rect, &view, unix);
            let under = rect.min + egui::vec2(18.0, 64.0);
            self.view_buttons(ui, under, PaneTab::Space, "world.solarSystem");
            self.timeline_bar(&ui.ctx().clone(), rect);
        }
        if flying || self.time.speed() != 0.0 {
            ui.ctx().request_repaint();
        } else {
            ui.ctx().request_repaint_after(REDRAW);
        }
        let escape = ui.input(|input| input.key_pressed(Key::Escape));
        if escape && !ui.ctx().egui_wants_keyboard_input() && !egui::Popup::is_any_open(ui.ctx()) {
            if self.space.picked.is_some() {
                self.run_reporting("space.select", json!({}));
            } else {
                self.run_reporting("world.solarSystem", json!({"on": false}));
            }
        }
        if let Some(world) = lands {
            self.land(world);
        }
    }
}

/// A world is seen from this high when one lands on it, km over a globe of the Earth's
/// size: about as large as it was.
const LANDED_ALTITUDE_KM: f64 = 11_500.0;

/// Between two far things the view first draws back.
fn draws_back(apart: f64, eased: f64) -> f64 {
    apart * 0.7 * (std::f64::consts::PI * eased).sin().powi(2)
}

/// Where a view's scale bar goes, and how much it stands for.
fn scale_of(view: &SpaceView, distance: f64, rect: Rect) -> Option<(f32, f64)> {
    let width = f64::from(rect.width()) * 0.16;
    let au = distance * width / view.focal;
    let (unit, value) = if au < 0.02 {
        (1.0 / KM_PER_AU, au * KM_PER_AU)
    } else {
        (1.0, au)
    };
    let power = 10_f64.powf(value.log10().floor());
    let nice = [5.0, 2.0, 1.0].map(|step| step * power);
    let nice = nice.into_iter().find(|nice| *nice <= value)?;
    Some(((nice * unit / distance * view.focal) as f32, nice * unit))
}
/// The icon of something in the solar system: each planet's own, one for all moons, the
/// asteroids' and the comets'.
fn icon(thing: &Thing, extra: &Extra) -> &'static str {
    match thing {
        Thing::Sun => "sun",
        Thing::Planet(_) => Body::from_code(&thing.id()).map_or("planet", super::worlds::icon),
        Thing::Moon | Thing::MoonOf(_) | Thing::Companion(_) => "moon",
        Thing::Small(designation) if designation == PLUTO => "pluto",
        Thing::Small(designation) => small_icon(extra.small(designation)),
    }
}

/// The icon of an asteroid or a comet.
pub(super) fn small_icon(body: Option<&SmallBody>) -> &'static str {
    if body.is_some_and(|body| body.comet) {
        "comet"
    } else {
        "asteroid"
    }
}
