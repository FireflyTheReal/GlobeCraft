//! The solar system's tab of the side pane, the words over the view and its legend.
use super::painter::{ASTEROID, COMET, PICKED};
use super::{App, icon, scale_of};
use crate::app::night::{decimal, whole};
use crate::app::ui::icons;
use crate::app::ui::theme::{Tokens, semibold};
use eframe::egui::{self, Align2, Color32, Key, Rect, RichText, Sense, Stroke, Ui, vec2};
use globecraft_core::language::Lang;
use globecraft_core::numbers::metres;
use globecraft_core::time::DAY_SECS;
use globecraft_data::small_bodies::LUNAR_DISTANCE_AU;
use globecraft_render::solar_system::{EARTH, Heavens, PLANETS, Thing, comets_now, facts, search};
use globecraft_render::space_view::{KM_PER_AU, SpaceView};
use serde_json::{Value, json};

const MOST_FOUND: usize = 12;
const COMETS_LISTED: usize = 6;
const PASSES_LISTED: usize = 8;
/// Fainter comets are for large telescopes.
const COMET_LISTED_TO: f64 = 15.0;
/// The rates the time can run at, hours a second, and their texts.
const RATES: [(f64, &str); 4] = [
    (1.0, "space-rate-hour"),
    (24.0, "space-rate-day"),
    (24.0 * 7.0, "space-rate-week"),
    (24.0 * 60.0, "space-rate-months"),
];
/// Views of the whole: how far from the Sun, au.
const WHOLES: [(f64, &str); 2] = [(5.2, "space-inner"), (82.0, "space-all")];

impl App {
    /// A moment's day as the timeline writes it.
    fn day_words(&self, unix: f64) -> String {
        let zoned = crate::app::time::format_zoned(unix, self.time_zone_secs(unix));
        zoned.chars().take(10).collect()
    }

    pub(super) fn space_words(&self, ui: &Ui, rect: Rect, view: &SpaceView, unix: f64) {
        let lang = self.lang;
        let painter = ui.painter_at(rect);
        let space = &self.space;
        let at = rect.min + vec2(18.0, 14.0);
        let write = |offset: f32, words: &str, size: f32, colour: Color32| {
            crate::app::night::draw::words(&painter, at + vec2(0.0, offset), words, size, colour);
        };
        write(
            0.0,
            &space.focus.name(lang, &space.extra),
            20.0,
            Color32::WHITE,
        );
        let light = Color32::from_white_alpha(215);
        let time = crate::app::time::format_zoned(unix, self.time_zone_secs(unix));
        write(27.0, &time, 13.5, light);
        if let Some((width, au)) = scale_of(view, space.distance, rect) {
            let left = rect.left_bottom() + vec2(18.0, -28.0);
            let ends = [left, left + vec2(width, 0.0)];
            painter.line_segment(ends, Stroke::new(3.0, Color32::BLACK));
            painter.line_segment(ends, Stroke::new(1.5, Color32::WHITE));
            let words = if au >= 0.02 {
                let digits = usize::from(au < 1.0) + usize::from(au < 0.1);
                lang.format("space-au", &[("au", decimal(au, digits, lang).into())])
            } else {
                let km = au * KM_PER_AU;
                let (key, count) = if km < 0.999 {
                    ("space-metres", km * 1_000.0)
                } else {
                    ("space-km", km)
                };
                lang.format(key, &[("count", whole(count.round(), lang).into())])
            };
            let font = crate::app::fonts::map_font(painter.ctx(), 12.0);
            let at = left - vec2(0.0, 6.0);
            painter.text(at, Align2::LEFT_BOTTOM, words, font, Color32::WHITE);
        }
    }

    pub(in crate::app) fn space_pane(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        let mut run: Vec<(&'static str, Value)> = Vec::new();
        ui.horizontal(|ui| {
            if icons::button(ui, "globe_view", lang.text("night-close")).clicked() {
                run.push(("world.solarSystem", json!({"on": false})));
            }
        });
        ui.add_space(6.0);
        self.space_search(ui, &mut run);
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for (distance, key) in WHOLES {
                if ui.selectable_label(false, lang.text(key)).clicked() {
                    // From above, as maps of it are drawn.
                    self.space.over = self.space.over.max(35.0);
                    self.space.fly_to(Thing::Sun, distance);
                }
            }
            let planets = (0..PLANETS.len()).map(Thing::Planet);
            for thing in std::iter::once(Thing::Sun)
                .chain(planets)
                .chain([Thing::Moon])
            {
                let name = thing.name(lang, &self.space.extra);
                let chosen = self.space.picked.as_ref() == Some(&thing);
                let icon = icon(&thing, &self.space.extra);
                if icons::selectable(ui, chosen, icon, name).clicked() {
                    run.push((
                        "space.find",
                        json!({"name": thing.name(lang, &self.space.extra)}),
                    ));
                }
            }
        });
        ui.add_space(4.0);
        let heading = lang.text("space-true-shapes");
        egui::CollapsingHeader::new(heading).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for thing in Thing::with_shapes() {
                    let name = thing.name(lang, &self.space.extra);
                    let chosen = self.space.picked.as_ref() == Some(&thing);
                    let icon = icon(&thing, &self.space.extra);
                    if icons::selectable(ui, chosen, icon, name).clicked() {
                        run.push(("space.find", json!({"name": thing.id()})));
                    }
                }
            });
        });
        let unix = self.scene_unix();
        let heavens = self.space.heavens.take();
        if let Some((_, heavens)) = &heavens {
            if self.space.picked.is_some() {
                ui.separator();
                self.thing_card(ui, heavens, &mut run);
            }
            ui.separator();
            self.comet_list(ui, heavens, &mut run);
        }
        self.space.heavens = heavens;
        self.pass_list(ui, unix, &mut run);
        ui.separator();
        self.space_controls(ui, &mut run);
        ui.separator();
        ui.weak(lang.text("space-hint"));
        for (id, params) in run {
            self.run_reporting(id, params);
        }
    }

    fn space_search(&mut self, ui: &mut Ui, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.space.query)
                .hint_text(lang.text("space-find"))
                .desired_width(f32::INFINITY),
        );
        crate::app::ui::widgets::name_widget(&field, lang.text("cmd-space-find"));
        let typed = self.space.query.trim().to_owned();
        if typed.is_empty() {
            return;
        }
        let found = search(&typed, lang, &self.space.extra);
        if found.is_empty() {
            ui.weak(lang.format("night-none-found", &[("name", typed.as_str().into())]));
        }
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        let mut chosen = None;
        for (row, thing) in found.into_iter().take(MOST_FOUND).enumerate() {
            let clicked = ui.horizontal(|ui| {
                let name = thing.name(lang, &self.space.extra);
                let icon = icon(&thing, &self.space.extra);
                let clicked = icons::selectable(ui, false, icon, name).clicked();
                ui.weak(facts::kind(&thing, lang, &self.space.extra));
                clicked
            });
            if clicked.inner || entered && row == 0 {
                chosen = Some(thing);
            }
        }
        if let Some(thing) = chosen {
            self.space.query.clear();
            run.push(("space.select", json!({"id": thing.id()})));
            self.space.visit(thing);
        }
    }

    fn thing_card(&mut self, ui: &mut Ui, heavens: &Heavens, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        let Some(thing) = self.space.picked.clone() else {
            return;
        };
        ui.horizontal(|ui| {
            let name = thing.name(lang, &self.space.extra);
            ui.label(RichText::new(name).font(semibold(17.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icons::icon_button(ui, "close", lang.text("cmd-space-select-help")).clicked() {
                    run.push(("space.select", json!({})));
                }
            });
        });
        ui.label(facts::kind(&thing, lang, &self.space.extra));
        if let Thing::Small(designation) = &thing
            && self.space.extra.small(designation).is_none()
        {
            // Its orbit is on its way.
            ui.spinner();
            return;
        }
        ui.add_space(4.0);
        let pass = match &thing {
            Thing::Small(designation) => {
                (self.space.passes.iter()).find(|pass| pass.designation == *designation)
            }
            _ => None,
        };
        let about = (heavens, &self.space.extra);
        for line in facts::lines(&thing, lang, about, pass, |unix| self.day_words(unix)) {
            ui.label(line);
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if icons::button(ui, "fly", lang.text("globe-fly-to-action")).clicked() {
                self.space.visit(thing.clone());
            }
            if let Some(world) = thing.world()
                && icons::button(ui, "globe_view", lang.text("space-land")).clicked()
            {
                run.push(("world.body", json!({"body": world.code()})));
            }
            let in_sky = match &thing {
                Thing::Planet(EARTH) | Thing::Companion(_) | Thing::Small(_) => None,
                _ => Some(thing.name(Lang::En, &self.space.extra)),
            };
            if let Some(name) = in_sky
                && icons::button(ui, "stars", lang.text("space-in-sky")).clicked()
            {
                run.push(("world.body", json!({"body": "earth"})));
                run.push(("sky.find", json!({"name": name})));
            }
        });
        if let Some(title) = thing.article(lang, &self.space.extra) {
            self.article_view(ui, &title);
        }
    }

    fn comet_list(&self, ui: &mut Ui, heavens: &Heavens, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        ui.label(RichText::new(lang.text("space-comets-now")).font(semibold(13.0)));
        let comets = comets_now(heavens, &self.space.extra);
        let bright = (comets.into_iter())
            .filter(|(_, magnitude)| *magnitude < COMET_LISTED_TO)
            .take(COMETS_LISTED);
        let mut any = false;
        for (body, magnitude) in bright {
            any = true;
            ui.horizontal(|ui| {
                if icons::selectable(ui, false, "comet", body.title()).clicked() {
                    let id = Thing::Small(body.designation.clone()).id();
                    run.push(("space.select", json!({ "id": id })));
                }
                let magnitude = decimal(magnitude, 1, lang);
                ui.weak(lang.format("space-mag", &[("magnitude", magnitude.into())]));
            });
        }
        if !any {
            ui.weak(lang.text("space-no-comets"));
        }
    }

    fn pass_list(&self, ui: &mut Ui, unix: f64, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        ui.add_space(8.0);
        ui.label(RichText::new(lang.text("space-passing")).font(semibold(13.0)))
            .on_hover_text(lang.text("space-passing-help"));
        if self.space.passes.is_empty() {
            if self.space.failed {
                ui.weak(lang.text("space-not-loaded"));
            } else {
                ui.spinner();
            }
        }
        // From yesterday on, by the time shown; away from now, from now on.
        let from = if self.away_from_now() {
            globecraft_core::math::now_unix()
        } else {
            unix
        } - DAY_SECS;
        let next = self.space.passes.iter().filter(|pass| pass.unix > from);
        for pass in next.take(PASSES_LISTED) {
            let times = decimal(pass.distance_au / LUNAR_DISTANCE_AU, 1, lang);
            let mut words = format!("{} · ", self.day_words(pass.unix));
            words += &lang.format("space-moon-distances", &[("times", times.into())]);
            if let Some(km) = pass.size_km {
                let metres = metres(km, lang);
                words += " · ";
                words += &lang.format("space-metres", &[("count", metres.into())]);
            }
            ui.horizontal_wrapped(|ui| {
                let row = icons::selectable(ui, false, "asteroid", pass.designation.as_str());
                if row.on_hover_text(lang.text("space-pass-help")).clicked() {
                    let id = Thing::Small(pass.designation.clone()).id();
                    run.push(("space.select", json!({ "id": id })));
                    run.push(("time.set", json!({ "time": pass.unix })));
                    run.push((
                        "space.look",
                        json!({"center": "earth", "distance_au": pass.distance_au * 3.2}),
                    ));
                }
                ui.weak(words);
            });
        }
    }

    fn space_controls(&mut self, ui: &mut Ui, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        ui.label(RichText::new(lang.text("space-time")).font(semibold(13.0)));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let speed = self.time.speed() / 3_600.0;
            if ui
                .selectable_label(self.time.is_live(), lang.text("space-now"))
                .clicked()
            {
                run.push(("time.set", json!({"time": "now"})));
            }
            for (rate, key) in RATES {
                let on = (speed / rate - 1.0).abs() < 0.01;
                if ui.selectable_label(on, lang.text(key)).clicked() {
                    run.push(if on {
                        ("time.pause", json!({}))
                    } else {
                        ("time.play", json!({ "hours_per_second": rate }))
                    });
                }
            }
        });
        ui.add_space(6.0);
        let shows = self.space.shows;
        for (what, on, key) in [
            ("orbits", shows.orbits, "space-orbits"),
            ("names", shows.names, "space-names"),
            ("asteroids", shows.asteroids, "space-asteroids"),
            ("comets", shows.comets, "space-comets"),
        ] {
            let mut on = on;
            if ui.checkbox(&mut on, lang.text(key)).changed() {
                run.push(("space.show", json!({"what": what, "on": on})));
            }
        }
    }

    /// The signs of the solar system, in the legend.
    pub(in crate::app) fn space_legend(&self, ui: &mut Ui) {
        const SYMBOL: f32 = 22.0;
        let lang = self.lang;
        type Paint = fn(&egui::Painter, Rect);
        let signs: [(Paint, &str); 5] = [
            (
                |painter, place| {
                    painter.circle_filled(place.center(), 3.4, Color32::from_rgb(222, 188, 148));
                },
                "space-legend-planet",
            ),
            (
                |painter, place| {
                    let half = place.center();
                    let strong = Stroke::new(1.4, Color32::from_gray(210));
                    let faint = Stroke::new(1.4, Color32::from_gray(90));
                    painter.line_segment([place.left_center(), half], faint);
                    painter.line_segment([half, place.right_center()], strong);
                    painter.circle_filled(place.right_center(), 2.4, Color32::WHITE);
                },
                "space-legend-orbit",
            ),
            (
                |painter, place| {
                    painter.circle_filled(place.center(), 2.2, ASTEROID);
                },
                "space-legend-asteroid",
            ),
            (
                |painter, place| {
                    let at = place.left_center() + vec2(4.0, 0.0);
                    let tail = [at, place.right_center()];
                    painter.line_segment(tail, Stroke::new(1.6, COMET.gamma_multiply(0.45)));
                    painter.circle_filled(at, 2.6, COMET);
                },
                "space-legend-comet",
            ),
            (
                |painter, place| {
                    painter.circle_stroke(place.center(), 6.5, Stroke::new(1.6, PICKED));
                },
                "world-legend-picked",
            ),
        ];
        ui.strong(lang.text("space-title"));
        for (paint, key) in signs {
            ui.horizontal(|ui| {
                let (place, _) = ui.allocate_exact_size(vec2(SYMBOL, SYMBOL), Sense::hover());
                ui.painter().rect_filled(place, 4.0, Tokens::dark().canvas);
                paint(&ui.painter_at(place), place.shrink(2.0));
                ui.add(egui::Label::new(lang.text(key)).wrap());
            });
        }
    }
}
