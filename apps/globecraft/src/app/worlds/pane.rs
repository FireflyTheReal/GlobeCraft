//! The pane of the world shown: which others there are, the search of its places, what is
//! known of the one picked and of the world itself; and its part of the legend.
use super::names::{LANDED, NAME, PLAIN, flag};
use super::{App, kind_words};
use crate::app::night::{decimal, whole};
use crate::app::ui::theme::{Tokens, semibold};
use eframe::egui::{self, Key, Rect, RichText, Sense, Ui, vec2};
use globecraft_core::EARTH_RADIUS_KM;
use globecraft_core::body::Body;
use globecraft_core::language::Lang;
use globecraft_core::math::ll_to_v3;
use globecraft_data::world_names::{self, Place};
use serde_json::{Value, json};

const MOST_FOUND: usize = 12;
/// What light goes in a second, km.
const LIGHT_KM_PER_SECOND: f64 = 299_792.458;
const EARTH_GRAVITY: f64 = 9.81;

/// How strongly a world pulls on its ground (m/s²), and from noon to noon there (hours).
fn known(body: Body) -> (f64, f64) {
    match body {
        Body::Moon => (1.62, 708.7),
        Body::Mercury => (3.70, 4_222.6),
        Body::Venus => (8.87, 2_802.0),
        Body::Mars => (3.73, 24.66),
        Body::Ceres => (0.28, 9.07),
        Body::Vesta => (0.25, 5.34),
        Body::Jupiter => (24.79, 9.93),
        Body::Io => (1.80, 42.5),
        Body::Europa => (1.31, 85.2),
        Body::Ganymede => (1.43, 171.7),
        Body::Callisto => (1.24, 401.6),
        Body::Saturn => (10.44, 10.7),
        Body::Mimas => (0.064, 22.6),
        Body::Enceladus => (0.113, 32.9),
        Body::Tethys => (0.146, 45.3),
        Body::Dione => (0.232, 65.7),
        Body::Rhea => (0.264, 108.5),
        Body::Titan => (1.35, 382.7),
        Body::Iapetus => (0.223, 1_917.0),
        Body::Uranus => (8.87, 17.24),
        Body::Miranda => (0.079, 33.9),
        Body::Ariel => (0.269, 60.5),
        Body::Umbriel => (0.2, 99.5),
        Body::Titania => (0.367, 208.9),
        Body::Oberon => (0.346, 323.1),
        Body::Neptune => (11.15, 16.11),
        Body::Triton => (0.779, 141.0),
        Body::Pluto | Body::Charon => (if body == Body::Pluto { 0.62 } else { 0.288 }, 153.3),
        Body::Earth | Body::Custom => (EARTH_GRAVITY, 24.0),
    }
}

/// The worlds in their groups, by the texts of their headings.
const GROUPS: [(&str, &[Body]); 6] = [
    (
        "world-group-near",
        &[
            Body::Earth,
            Body::Moon,
            Body::Mars,
            Body::Venus,
            Body::Mercury,
        ],
    ),
    ("world-group-small", &[Body::Vesta, Body::Ceres]),
    (
        "world-group-jupiter",
        &[
            Body::Jupiter,
            Body::Io,
            Body::Europa,
            Body::Ganymede,
            Body::Callisto,
        ],
    ),
    (
        "world-group-saturn",
        &[
            Body::Saturn,
            Body::Mimas,
            Body::Enceladus,
            Body::Tethys,
            Body::Dione,
            Body::Rhea,
            Body::Titan,
            Body::Iapetus,
        ],
    ),
    (
        "world-group-uranus",
        &[
            Body::Uranus,
            Body::Miranda,
            Body::Ariel,
            Body::Umbriel,
            Body::Titania,
            Body::Oberon,
        ],
    ),
    (
        "world-group-far",
        &[Body::Neptune, Body::Triton, Body::Pluto, Body::Charon],
    ),
];

/// The day of a landing as each language writes it.
fn day(written: &str, lang: Lang) -> String {
    let mut parts = written.split('-');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return written.to_owned();
    };
    let short = |part: &str| part.trim_start_matches('0').to_owned();
    match lang {
        Lang::En => written.to_owned(),
        Lang::De => format!("{}.{}.{year}", short(day), short(month)),
        Lang::Es | Lang::Fr | Lang::PtBr => format!("{day}/{month}/{year}"),
        Lang::Ja => format!("{year}年{}月{}日", short(month), short(day)),
    }
}

/// How large something is: in whole kilometres (or miles) from ten of them.
fn across(units: globecraft_core::units::DistanceUnits, km: f64) -> String {
    if km >= 10.0 {
        units.altitude(km.round())
    } else {
        units.distance(km)
    }
}

/// Hours in words: in days from three of them.
fn long(hours: f64, lang: Lang) -> String {
    if hours >= 72.0 {
        let days = hours / 24.0;
        let days = decimal(days, usize::from(days < 100.0), lang);
        lang.format("world-days", &[("days", days.into())])
    } else {
        lang.format("world-hours", &[("hours", decimal(hours, 1, lang).into())])
    }
}

impl App {
    pub(in crate::app) fn world_pane(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        let mut run: Vec<(&'static str, Value)> = Vec::new();
        self.world_choice(ui, &mut run);
        let Some(world) = self.world() else {
            for (id, params) in run {
                self.run_reporting(id, params);
            }
            return;
        };
        if !world_names::places(world).is_empty() {
            ui.add_space(6.0);
            self.world_search(ui, world, &mut run);
        }
        ui.separator();
        if let Some(place) = self.worlds.place(world) {
            self.place_card(ui, world, place, &mut run);
            ui.separator();
        }
        self.world_card(ui, world);
        ui.add_space(4.0);
        if !world_names::places(world).is_empty() {
            let layers = &self.settings.layers;
            let mut switches = vec![("names", layers.world_names)];
            if world_names::places(world)
                .iter()
                .any(|place| place.kind.is_landing())
            {
                switches.push(("landings", layers.world_landings));
            }
            for (what, mut on) in switches {
                let words = lang.text(&format!("world-show-{what}")).to_owned();
                if ui.checkbox(&mut on, words).changed() {
                    run.push(("world.show", json!({"what": what, "on": on})));
                }
            }
        }
        let mut sunlit = self.worlds.sunlit;
        if ui
            .checkbox(&mut sunlit, lang.text("world-day-and-night"))
            .on_hover_text(lang.text("world-day-and-night-help"))
            .changed()
        {
            run.push((
                "layer.show",
                json!({"layer": "sunlight", "visible": sunlit}),
            ));
        }
        ui.separator();
        ui.weak(lang.text("world-hint"));
        for (id, params) in run {
            self.run_reporting(id, params);
        }
    }

    /// The worlds, each a button of its group.
    pub(in crate::app) fn world_choice(&self, ui: &mut Ui, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        for (title, bodies) in GROUPS {
            ui.add_space(2.0);
            ui.label(RichText::new(lang.text(title)).small().weak());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for body in bodies {
                    let chosen = self.explorer.active == *body;
                    if ui
                        .selectable_label(chosen, self.world_name(*body))
                        .clicked()
                        && !chosen
                    {
                        run.push(("world.body", json!({"body": body.code()})));
                    }
                }
            });
        }
    }

    fn world_search(&mut self, ui: &mut Ui, world: Body, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.worlds.query)
                .hint_text(lang.text("world-find"))
                .desired_width(f32::INFINITY),
        );
        crate::app::ui::widgets::name_widget(&field, lang.text("cmd-world-find"));
        let typed = self.worlds.query.trim().to_owned();
        let found = world_names::search(world, &typed);
        if typed.is_empty() {
            return;
        }
        if found.is_empty() {
            ui.weak(lang.format("night-none-found", &[("name", typed.as_str().into())]));
        }
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        let places = world_names::places(world);
        let mut chosen = None;
        for (row, index) in found.into_iter().take(MOST_FOUND).enumerate() {
            let place = &places[index];
            let clicked = ui.horizontal(|ui| {
                let clicked = ui.selectable_label(false, place.name).clicked();
                ui.weak(kind_words(lang, place.kind));
                clicked
            });
            if clicked.inner || entered && row == 0 {
                chosen = Some(place.name);
            }
        }
        if let Some(name) = chosen {
            self.worlds.query.clear();
            run.push(("world.find", json!({"name": name, "body": world.code()})));
        }
    }

    fn place_card(
        &mut self,
        ui: &mut Ui,
        world: Body,
        place: &'static Place,
        run: &mut Vec<(&'static str, Value)>,
    ) {
        use crate::app::ui::icons;
        let lang = self.lang;
        ui.horizontal(|ui| {
            ui.label(RichText::new(place.name).font(semibold(17.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icons::icon_button(ui, "close", lang.text("cmd-world-select-help")).clicked() {
                    run.push(("world.select", json!({})));
                }
            });
        });
        ui.label(kind_words(lang, place.kind));
        ui.add_space(4.0);
        if place.kind.is_landing() {
            let args = [("day", day(place.origin, lang).into())];
            ui.label(lang.format("world-landed", &args));
        } else {
            let across = across(self.distance_units(), f64::from(place.across_km));
            ui.label(lang.format("world-across", &[("distance", across.into())]));
            if !place.origin.is_empty() {
                // As the IAU has it, in English.
                let args = [("origin", place.origin.into())];
                ui.label(lang.format("world-named-after", &args));
            }
        }
        if let Ok(at) = self
            .settings
            .coordinate_display
            .format(place.lat, place.lon)
        {
            ui.label(at);
        }
        if let Some(sky) = self.world_sky(self.scene_unix()) {
            let up = ll_to_v3(place.lat, place.lon)
                .dot(sky.sun)
                .asin()
                .to_degrees();
            let key = if up > 0.0 {
                "world-sun-up"
            } else {
                "world-sun-down"
            };
            let degrees = whole(up.abs().round(), lang);
            ui.label(lang.format(key, &[("degrees", degrees.into())]));
        }
        ui.add_space(4.0);
        if icons::button(ui, "fly", lang.text("globe-fly-to-action")).clicked() {
            run.push((
                "world.find",
                json!({"name": place.name, "body": world.code()}),
            ));
        }
        if let Some(title) = place.article(lang) {
            self.article_view(ui, title);
        }
    }

    /// What is known of the world itself.
    fn world_card(&mut self, ui: &mut Ui, world: Body) {
        let lang = self.lang;
        ui.label(RichText::new(self.world_name(world)).font(semibold(17.0)));
        let radius = world.radius_km();
        let across = across(self.distance_units(), 2.0 * radius);
        let (pull, hours) = known(world);
        let times = radius / EARTH_RADIUS_KM;
        let args = [
            ("distance", across.into()),
            ("times", decimal(times, 2, lang).into()),
        ];
        ui.label(lang.format("world-size", &args));
        let percent = pull / EARTH_GRAVITY * 100.0;
        let percent = decimal(percent, usize::from(percent < 10.0), lang);
        ui.label(lang.format("world-gravity", &[("percent", percent.into())]));
        ui.label(lang.format("world-noon-to-noon", &[("time", long(hours, lang).into())]));
        if let Some(far) = self
            .world_sky(self.scene_unix())
            .and_then(|sky| Some(sky.earth_km?.length()))
        {
            let secs = far / LIGHT_KM_PER_SECOND;
            let light = if secs < 100.0 {
                lang.format("world-seconds", &[("count", decimal(secs, 1, lang).into())])
            } else {
                lang.format(
                    "world-minutes",
                    &[("count", whole((secs / 60.0).round(), lang).into())],
                )
            };
            let far = if far >= 1e7 {
                let millions = whole((far / 1e6).round(), lang);
                lang.format("night-far-millions", &[("distance", millions.into())])
            } else {
                let far = whole((far / 100.0).round() * 100.0, lang);
                lang.format("night-far-km", &[("distance", far.into())])
            };
            let args = [("far", far.into()), ("light", light.into())];
            ui.label(lang.format("world-far", &args));
        }
        let named = world_names::places(world).len();
        if named > 0 {
            let count = whole(named as f64, lang);
            ui.label(lang.format("world-names-count", &[("count", count.into())]));
        }
        if self.worlds.picked.is_none() {
            let title = world_article(lang, world);
            self.article_view(ui, &title);
        }
    }

    /// The signs of another world's globe, in the legend.
    pub(in crate::app) fn world_legend(&self, ui: &mut Ui) {
        const SYMBOL: f32 = 22.0;
        let lang = self.lang;
        type Paint = fn(&egui::Painter, Rect);
        fn words(painter: &egui::Painter, place: Rect, colour: egui::Color32) {
            let font = crate::app::fonts::map_font(painter.ctx(), 13.0);
            painter.text(
                place.center(),
                egui::Align2::CENTER_CENTER,
                "Aa",
                font,
                colour,
            );
        }
        let signs: [(Paint, &str); 4] = [
            (
                |painter, place| words(painter, place, NAME),
                "world-legend-name",
            ),
            (
                |painter, place| words(painter, place, PLAIN),
                "world-legend-plain",
            ),
            (
                |painter, place| {
                    flag(
                        painter,
                        place.center_bottom() - vec2(5.0, 2.0),
                        15.0,
                        LANDED,
                    )
                },
                "world-legend-landing",
            ),
            (
                |painter, place| {
                    let stroke = egui::Stroke::new(1.6, LANDED);
                    painter.circle_stroke(place.center(), 7.0, stroke);
                },
                "world-legend-picked",
            ),
        ];
        ui.strong(lang.text("world-legend"));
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

/// The title of a world's Wikipedia article.
fn world_article(lang: Lang, body: Body) -> String {
    match body {
        Body::Ceres => lang.text("world-article-ceres").to_owned(),
        Body::Vesta => lang.text("world-article-vesta").to_owned(),
        Body::Pluto => lang.text("world-article-pluto").to_owned(),
        Body::Charon => lang.text("world-article-charon").to_owned(),
        _ => {
            let key = match super::moon_index(body) {
                Some(index) => format!("night-moon-article-{index}"),
                None => format!("night-article-{}", body.code()),
            };
            lang.text(&key).to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_world_is_in_a_group_and_has_its_words() {
        let grouped: Vec<Body> = (GROUPS.iter())
            .flat_map(|(_, bodies)| bodies.iter().copied())
            .collect();
        for body in Body::WORLDS {
            assert_eq!(grouped.iter().filter(|one| **one == body).count(), 1);
            for lang in Lang::ALL {
                assert!(!super::super::world_name(lang, body).contains("world-"));
                if body != Body::Earth {
                    let title = world_article(lang, body);
                    assert!(!title.contains("-article"), "{title}");
                }
            }
        }
    }

    #[test]
    fn days_and_hours_are_written_as_each_language_does() {
        assert_eq!(day("1969-07-20", Lang::De), "20.7.1969");
        assert_eq!(day("1969-07-20", Lang::Ja), "1969年7月20日");
        assert!(long(24.66, Lang::De).starts_with("24,7"));
        assert!(long(708.7, Lang::En).starts_with("29.5"));
    }
}
