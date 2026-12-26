//! The solar system's tab of the side pane, the words over the view and its legend.
use super::painter::{ASTEROID, COMET, PICKED, comets_now};
use super::things::{EARTH, Heavens, PLANETS, Thing, search};
use super::{App, scale_of};
use crate::app::night::{decimal, whole};
use crate::app::ui::icons;
use crate::app::ui::theme::{Tokens, semibold};
use eframe::egui::{self, Align2, Color32, Key, Rect, RichText, Sense, Stroke, Ui, vec2};
use globecraft_core::language::Lang;
use globecraft_core::orbits::{day_of_unix, unix_of_day};
use globecraft_core::time::DAY_SECS;
use globecraft_data::small_bodies::{LUNAR_DISTANCE_AU, SmallBody};
use globecraft_render::space_view::{KM_PER_AU, SpaceView};
use serde_json::{Value, json};

const MOST_FOUND: usize = 12;
const COMETS_LISTED: usize = 6;
const PASSES_LISTED: usize = 8;
/// Fainter comets are for large telescopes.
const COMET_LISTED_TO: f64 = 15.0;
const LIGHT_KM_PER_SECOND: f64 = 299_792.458;
/// GM of the Sun, km³/s².
const SUN_PULL_KM: f64 = 1.327_124_4e11;
/// The rates the time can run at, hours a second, and their texts.
const RATES: [(f64, &str); 4] = [
    (1.0, "space-rate-hour"),
    (24.0, "space-rate-day"),
    (24.0 * 7.0, "space-rate-week"),
    (24.0 * 60.0, "space-rate-months"),
];
/// Views of the whole: how far from the Sun, au.
const WHOLES: [(f64, &str); 2] = [(5.2, "space-inner"), (82.0, "space-all")];

/// A distance: in km near by, in millions of km, and in au with it.
fn far(au: f64, lang: Lang) -> String {
    let km = au * KM_PER_AU;
    if km < 1e7 {
        if km < 10.0 {
            let metres = whole((km * 1_000.0).round(), lang);
            return lang.format("space-metres", &[("count", metres.into())]);
        }
        let rounded = if km < 1e4 {
            km.round()
        } else {
            (km / 100.0).round() * 100.0
        };
        return lang.format("space-km", &[("count", whole(rounded, lang).into())]);
    }
    let millions = km / 1e6;
    let millions = if millions < 100.0 {
        decimal(millions, 1, lang)
    } else {
        whole(millions.round(), lang)
    };
    let args = [
        ("count", millions.into()),
        (
            "au",
            decimal(au, if au < 10.0 { 2 } else { 1 }, lang).into(),
        ),
    ];
    lang.format("space-million-km", &args)
}

fn light_time(au: f64, lang: Lang) -> String {
    let secs = au * KM_PER_AU / LIGHT_KM_PER_SECOND;
    if secs < 100.0 {
        lang.format("world-seconds", &[("count", decimal(secs, 1, lang).into())])
    } else if secs < 5_400.0 {
        lang.format(
            "world-minutes",
            &[("count", whole((secs / 60.0).round(), lang).into())],
        )
    } else {
        lang.format(
            "world-hours",
            &[("hours", decimal(secs / 3_600.0, 1, lang).into())],
        )
    }
}

fn period(days: f64, lang: Lang) -> String {
    if days < 730.0 {
        let digits = usize::from(days < 100.0);
        lang.format(
            "world-days",
            &[("days", decimal(days, digits, lang).into())],
        )
    } else {
        let years = days / 365.25;
        let digits = usize::from(years < 100.0);
        lang.format(
            "space-years",
            &[("years", decimal(years, digits, lang).into())],
        )
    }
}

/// Metres to two figures: more is not known.
fn metres(km: f64, lang: Lang) -> String {
    let metres = (km * 1_000.0).max(1.0);
    let step = 10_f64.powf(metres.log10().floor() - 1.0).max(1.0);
    whole((metres / step).round() * step, lang)
}

/// How large something small is.
fn size(km: f64, measured: bool, lang: Lang) -> String {
    let (key, value) = if km < 1.0 {
        ("space-metres", metres(km, lang))
    } else if km < 20.0 {
        ("space-km", decimal(km, 1, lang))
    } else {
        ("space-km", whole(km.round(), lang))
    };
    let value = lang.format(key, &[("count", value.into())]);
    let key = if measured {
        "space-size"
    } else {
        "space-size-about"
    };
    lang.format(key, &[("size", value.into())])
}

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
                if ui.selectable_label(chosen, name).clicked() {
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
                    if ui.selectable_label(chosen, name).clicked() {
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
                self.thing_card(ui, heavens, unix, &mut run);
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
                let clicked = ui.selectable_label(false, name).clicked();
                ui.weak(self.thing_kind(&thing));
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

    /// A word for what something is.
    fn thing_kind(&self, thing: &Thing) -> String {
        let lang = self.lang;
        match thing {
            Thing::Sun => lang.text("night-star").to_owned(),
            Thing::Planet(_) => lang.text("night-planet").to_owned(),
            Thing::Moon | Thing::MoonOf(_) | Thing::Companion(_) => {
                let host = thing.goes_round().map(|(host, _)| host).unwrap_or_default();
                let planet = host.name(lang, &self.space.extra);
                lang.format("night-moon-of", &[("planet", planet.into())])
            }
            Thing::Small(designation) => {
                let Some(body) = self.space.extra.small(designation) else {
                    return lang.text("space-asteroid").to_owned();
                };
                lang.text(small_kind(body)).to_owned()
            }
        }
    }

    fn thing_card(
        &mut self,
        ui: &mut Ui,
        heavens: &Heavens,
        unix: f64,
        run: &mut Vec<(&'static str, Value)>,
    ) {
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
        ui.label(self.thing_kind(&thing));
        let small = match &thing {
            Thing::Small(designation) => match self.space.extra.small(designation) {
                Some(body) => Some(body.clone()),
                None => {
                    // Its orbit is on its way.
                    ui.spinner();
                    return;
                }
            },
            _ => None,
        };
        ui.add_space(4.0);
        for line in self.thing_lines(&thing, small.as_ref(), heavens, unix) {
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

    /// What is known of something at the time shown.
    fn thing_lines(
        &self,
        thing: &Thing,
        small: Option<&SmallBody>,
        heavens: &Heavens,
        unix: f64,
    ) -> Vec<String> {
        let lang = self.lang;
        let extra = &self.space.extra;
        let place = heavens.place(thing, extra);
        let mut lines = Vec::new();
        match small {
            Some(body) => {
                if let Some((km, measured)) = body.size_km() {
                    lines.push(size(km, measured, lang));
                }
            }
            None => lines.push(size(2.0 * thing.radius_km(extra), true, lang)),
        }
        let from_sun = place.length();
        let from_earth = place.distance(heavens.planets[EARTH]);
        if *thing != Thing::Sun {
            let args = [("far", far(from_sun, lang).into())];
            lines.push(lang.format("space-from-sun", &args));
        }
        if *thing != Thing::Planet(EARTH) {
            let args = [
                ("far", far(from_earth, lang).into()),
                ("light", light_time(from_earth, lang).into()),
            ];
            lines.push(lang.format("space-from-earth", &args));
        }
        let round = match thing {
            Thing::Planet(planet) => {
                let orbits = super::things::planet_orbits(heavens.day);
                orbits.map(|(planets, _)| planets[*planet])
            }
            _ => small.map(|body| body.orbit),
        };
        if let Some(orbit) = round {
            let half = orbit.half_length_au();
            let inverse = if half.is_finite() {
                1.0 / half
            } else {
                (orbit.eccentricity - 1.0) / -orbit.perihelion_au
            };
            let speed = (SUN_PULL_KM / KM_PER_AU * (2.0 / from_sun - inverse))
                .max(0.0)
                .sqrt();
            let args = [("speed", decimal(speed, 1, lang).into())];
            lines.push(lang.format("space-speed", &args));
            lines.push(match orbit.period_days() {
                Some(days) => {
                    lang.format("space-round-sun", &[("time", period(days, lang).into())])
                }
                None => lang.text("space-never-back").to_owned(),
            });
        }
        if let Some((host, days)) = thing.goes_round() {
            let away = place.distance(heavens.place(&host, extra));
            let args = [
                ("planet", host.name(lang, extra).into()),
                ("far", far(away, lang).into()),
                ("time", period(days, lang).into()),
            ];
            lines.push(lang.format("space-round-planet", &args));
        }
        if let Some(body) = small.filter(|body| body.comet) {
            if let Some(magnitude) = body.magnitude(from_sun, from_earth) {
                let args = [
                    ("magnitude", decimal(magnitude, 1, lang).into()),
                    ("how", lang.text(seen_with(magnitude)).into()),
                ];
                lines.push(lang.format("space-magnitude", &args));
            }
            // The perihelion nearest to the time shown.
            let mut day = body.orbit.perihelion_day;
            if let Some(period) = body.orbit.period_days() {
                day += period * ((day_of_unix(unix) - day) / period).round();
            }
            let args = [
                ("day", self.day_words(unix_of_day(day)).into()),
                ("far", far(body.orbit.perihelion_au, lang).into()),
            ];
            lines.push(lang.format("space-perihelion", &args));
        }
        if let Thing::Small(designation) = thing
            && let Some(pass) =
                (self.space.passes.iter()).find(|pass| pass.designation == *designation)
        {
            let args = [
                ("day", self.day_words(pass.unix).into()),
                ("far", far(pass.distance_au, lang).into()),
            ];
            lines.push(lang.format("space-passes", &args));
        }
        lines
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
                if ui.selectable_label(false, body.title()).clicked() {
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
                let row = ui.selectable_label(false, &pass.designation);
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

/// What sort of thing a small body is, by JPL's sort of its orbit.
fn small_kind(body: &SmallBody) -> &'static str {
    const DWARF_PLANETS: [&str; 5] = ["1", "134340", "136199", "136108", "136472"];
    if DWARF_PLANETS.contains(&body.designation.as_str()) {
        return "space-dwarf-planet";
    }
    if body.orbit.eccentricity > 1.1 {
        return "space-interstellar";
    }
    match body.class.as_str() {
        _ if body.comet => "space-comet",
        "APO" | "ATE" | "AMO" | "IEO" => "space-near-earth",
        "TJN" => "space-trojan",
        "TNO" | "CEN" => "space-far-out",
        "MBA" | "IMB" | "OMB" => "space-main-belt",
        _ => "space-asteroid",
    }
}

/// What one needs to see something of a magnitude.
fn seen_with(magnitude: f64) -> &'static str {
    match magnitude {
        ..5.5 => "space-by-eye",
        ..9.5 => "space-by-binoculars",
        ..14.0 => "space-by-telescope",
        _ => "space-by-large-telescope",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_and_sizes_are_told_in_fitting_units() {
        assert!(far(0.002_57, Lang::En).starts_with("384,500 km"));
        assert!(far(1.0, Lang::De).contains("150"), "{}", far(1.0, Lang::De));
        assert!(light_time(1.0, Lang::En).starts_with("8 "));
        assert!(period(365.25 * 11.86, Lang::De).starts_with("11,9"));
        assert!(size(0.34, true, Lang::En).contains("340"));
        assert_eq!(metres(0.004_3, Lang::En), "4");
        assert_eq!(metres(0.127, Lang::En), "130");
        for (magnitude, key) in [(2.0, "eye"), (8.0, "binoculars"), (12.0, "telescope")] {
            assert!(seen_with(magnitude).ends_with(key));
        }
    }

    #[test]
    fn small_bodies_have_their_sorts() {
        let extra = super::super::things::Extra::default();
        let kind = |designation: &str| small_kind(extra.small(designation).unwrap());
        assert_eq!(kind("134340"), "space-dwarf-planet");
        assert_eq!(kind("4"), "space-main-belt");
        assert_eq!(kind("99942"), "space-near-earth");
        assert_eq!(kind("1P"), "space-comet");
        assert_eq!(kind("2025 N1"), "space-interstellar");
        assert_eq!(kind("617"), "space-trojan");
    }
}
