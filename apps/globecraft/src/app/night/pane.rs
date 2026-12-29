//! The night sky's tab of the side pane: the search, what is known of what is picked, how
//! dark the sky is and how near one looks; and the words at the view's top left.
use super::draw::{outline, words};
use super::facts::{Card, Told};
use super::names::{BODIES, InSky, SUN, search};
use super::sky_painter::{CRAFT, OBJECT, PICKED, WANDERER, comet_sign};
use super::whole;
use super::{FIRST_LOOK, SkyMode};
use crate::app::App;
use crate::app::ui::icons;
use crate::app::ui::theme::{Tokens, semibold};
use eframe::egui::{self, Color32, Key, Rect, RichText, Sense, Ui, vec2};
use globecraft_core::language::Lang;
use globecraft_data::deep_sky::ObjectKind;
use globecraft_data::light_pollution;
use globecraft_data::night_sky::STARS;
use globecraft_render::sky_view::{FIELD_DEG, angles};
use serde_json::{Value, json};

const MOST_FOUND: usize = 10;
const STANDS_OUT: usize = 6;
/// The shade under the words at the top.
const SHADE_HEIGHT: f32 = 120.0;
/// The narrowest view the slider goes to, degrees: a planet's disc.
const SLIDER_FIELD_DEG: f64 = 0.05;

/// What sort of sky a class of the Bortle scale is.
fn sky_kind(class: u8) -> &'static str {
    match class {
        1 | 2 => "night-kind-0",
        3 | 4 => "night-kind-1",
        5 | 6 => "night-kind-2",
        7 | 8 => "night-kind-3",
        _ => "night-kind-4",
    }
}

/// The class of the place itself, once it is known.
fn class_here(night: &SkyMode) -> Option<u8> {
    let added = night.reckoner.city_mcd?;
    let sky = added + light_pollution::NATURAL_MCD;
    let magnitudes = 2.5 * (light_pollution::luminance(0.0) / sky).log10();
    Some(light_pollution::bortle(magnitudes))
}

/// The icon of a world in the sky; none of stars and the like.
fn sky_icon(what: &InSky) -> Option<&'static str> {
    match what {
        InSky::Body(body) => Some(BODIES[*body].0),
        InSky::Moon(_) => Some("moon"),
        InSky::Small(designation) => {
            let body = globecraft_data::small_bodies::known(designation);
            Some(crate::app::space::small_icon(body.as_ref()))
        }
        _ => None,
    }
}

impl App {
    /// How many stars show, what sort of sky it is, and from where it is seen.
    pub(super) fn sky_words(&self, ui: &Ui, rect: Rect) {
        let lang = self.lang;
        let Some(sky) = &self.night.reckoner.sky else {
            return;
        };
        let count = |step: usize| (sky.seen as f64 / step as f64).round() * step as f64;
        let stars = match sky.seen {
            0 => lang.text("night-no-stars").to_owned(),
            seen => {
                let seen = count(match seen {
                    1_000.. => 100,
                    100.. => 10,
                    _ => 1,
                });
                let args = [("count", whole(seen, lang).into())];
                lang.format("night-stars-seen", &args)
            }
        };
        let class = light_pollution::bortle(sky.darkest);
        let args = [
            ("kind", lang.text(sky_kind(class)).into()),
            ("class", class.to_string().into()),
        ];
        let mut kind = vec![lang.format("night-class", &args)];
        if let Some(here) = class_here(&self.night).filter(|_| self.night.bortle.is_some()) {
            let args = [("class", here.to_string().into())];
            kind.push(lang.format("night-here-is", &args));
        }
        if sky.darkest - sky.darkness > 0.5 {
            let sun = sky.body(SUN).map_or(-90.0, |sun| sun.body.at.up);
            kind.push(
                lang.text(if sun > -0.8 {
                    "night-day"
                } else if sun > -18.0 {
                    "night-twilight"
                } else {
                    "night-moonlight"
                })
                .to_owned(),
            );
        }
        let painter = ui.painter_at(rect);
        // Bright skies and stars run under the words.
        let mut shade = egui::Mesh::default();
        let dark = Color32::from_black_alpha(150);
        for (at, colour) in [
            (rect.left_top(), dark),
            (rect.right_top(), dark),
            (
                rect.left_top() + vec2(0.0, SHADE_HEIGHT),
                Color32::TRANSPARENT,
            ),
            (
                rect.right_top() + vec2(0.0, SHADE_HEIGHT),
                Color32::TRANSPARENT,
            ),
        ] {
            shade.colored_vertex(at, colour);
        }
        shade.add_triangle(0, 1, 2);
        shade.add_triangle(1, 2, 3);
        painter.add(egui::Shape::mesh(shade));
        let at = rect.min + vec2(18.0, 14.0);
        words(&painter, at, &stars, 20.0, Color32::WHITE);
        let light = Color32::from_white_alpha(215);
        words(
            &painter,
            at + vec2(0.0, 27.0),
            &kind.join(" · "),
            13.5,
            light,
        );
        words(
            &painter,
            at + vec2(0.0, 46.0),
            &self.night.place,
            13.5,
            light,
        );
    }

    /// The tab.
    pub(in crate::app) fn sky_pane(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        let mut run: Vec<(&'static str, Value)> = Vec::new();
        ui.horizontal(|ui| {
            if icons::button(ui, "globe_view", lang.text("night-close")).clicked() {
                run.push(("world.sky", json!({"on": false})));
            }
        });
        ui.add_space(6.0);
        self.sky_search(ui, &mut run);
        if let Some(card) = self.sky_card() {
            ui.separator();
            self.sky_card_view(ui, &card, &mut run);
        }
        ui.separator();
        self.sky_controls(ui, &mut run);
        ui.separator();
        ui.weak(lang.text("night-hint"));
        for (id, params) in run {
            self.run_reporting(id, params);
        }
    }

    fn sky_search(&mut self, ui: &mut Ui, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        let satellites = self.live.satellites.snapshot();
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.night.query)
                .hint_text(lang.text("night-find"))
                .desired_width(f32::INFINITY),
        );
        crate::app::ui::widgets::name_widget(&field, lang.text("cmd-sky-find"));
        let typed = self.night.query.trim().to_owned();
        let found = if typed.is_empty() {
            if self.night.picked.is_none() {
                ui.add_space(4.0);
                ui.weak(lang.text("night-outstanding"));
            }
            outstanding(&self.night, lang)
        } else {
            search(&typed, lang, satellites)
        };
        if typed.is_empty() && self.night.picked.is_some() {
            return;
        }
        if found.is_empty() && !typed.is_empty() {
            ui.weak(lang.format("night-none-found", &[("name", typed.as_str().into())]));
        }
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        let most = if typed.is_empty() {
            STANDS_OUT
        } else {
            MOST_FOUND
        };
        let mut chosen = None;
        for (index, (what, name)) in found.into_iter().take(most).enumerate() {
            let row = ui.horizontal(|ui| {
                let row = match sky_icon(&what) {
                    Some(icon) => icons::selectable(ui, false, icon, name.as_str()),
                    None => ui.selectable_label(false, &name),
                };
                ui.weak(self.sky_kind_of(&what));
                row
            });
            if row.inner.clicked() || entered && index == 0 {
                chosen = Some(what);
            }
        }
        if let Some(what) = chosen {
            self.night.query.clear();
            let unix = self.scene_unix();
            run.push(("sky.select", json!({"id": what.id()})));
            self.night.go_to(what, unix);
        }
    }

    /// A word for what something found is.
    fn sky_kind_of(&self, what: &InSky) -> String {
        let lang = self.lang;
        match what {
            InSky::Star(_) => lang.text("night-star").to_owned(),
            InSky::Body(body) if *body > 1 => lang.text("night-planet").to_owned(),
            InSky::Body(_) => String::new(),
            InSky::Moon(moon) => {
                let planet = super::names::body_index(Some(super::names::planet_of(*moon)));
                let key = format!("night-body-{}", BODIES[planet].0);
                let planet = lang.text(&key);
                lang.format("night-moon-of", &[("planet", planet.into())])
            }
            InSky::Figure(_) => lang.text("night-constellation").to_owned(),
            InSky::Object(object) => {
                let one = &globecraft_data::deep_sky::OBJECTS[*object];
                lang.text(super::facts::kind_key(one.kind)).to_owned()
            }
            InSky::Craft(_) => lang.text("night-satellite").to_owned(),
            InSky::Small(designation) => globecraft_data::small_bodies::known(designation)
                .map_or_else(String::new, |body| lang.text(body.sort()).to_owned()),
        }
    }

    fn sky_card(&self) -> Option<Card> {
        let unix = self.scene_unix();
        self.night.card(&Told {
            lang: self.lang,
            unix,
            zone_secs: self.time_zone_secs(unix),
            satellites: self.live.satellites.snapshot(),
        })
    }

    fn sky_card_view(&mut self, ui: &mut Ui, card: &Card, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        ui.horizontal(|ui| {
            ui.label(RichText::new(&card.title).font(semibold(17.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icons::icon_button(ui, "close", lang.text("cmd-sky-select-help")).clicked() {
                    run.push(("sky.select", json!({})));
                }
            });
        });
        if !card.under.is_empty() {
            ui.label(&card.under);
        }
        ui.add_space(4.0);
        for line in &card.lines {
            ui.label(line);
        }
        ui.add_space(4.0);
        let unix = self.scene_unix();
        let look = self.night.look();
        let fits = (self.night.picked.as_ref())
            .and_then(|picked| self.night.field_for(picked, unix))
            .filter(|field| *field < FIRST_LOOK.field / 1.5);
        ui.horizontal_wrapped(|ui| {
            if let Some(fits) = fits {
                let near = look.field < fits * 1.7;
                let (icon, key, field) = if near {
                    ("zoom_out", "night-zoom-out", FIRST_LOOK.field)
                } else {
                    ("zoom_in", "night-zoom-in", fits)
                };
                if icons::button(ui, icon, lang.text(key)).clicked() {
                    self.night.glide_to(!near, field);
                }
            }
            if let Some((begins, at)) = card.pass
                && icons::button(ui, "time_slider", lang.text("night-go-to-pass")).clicked()
            {
                run.push(("time.set", json!({ "time": begins })));
                run.push((
                    "sky.look",
                    json!({"bearing": at.bearing, "up": at.up.min(60.0), "field": FIRST_LOOK.field}),
                ));
            }
        });
        if let Some(title) = &card.article {
            self.article_view(ui, title);
        }
        if let Some((credit, page)) = card.credit {
            let words = lang.format("night-picture-credit", &[("credit", credit.into())]);
            ui.hyperlink_to(RichText::new(words).small(), page);
        }
    }

    fn sky_controls(&mut self, ui: &mut Ui, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        let mut figures = self.night.figures();
        let help = lang.text("cmd-sky-constellations-help");
        if ui
            .checkbox(&mut figures, lang.text("night-constellations"))
            .on_hover_text(help)
            .changed()
        {
            run.push(("sky.constellations", json!({"on": figures})));
        }
        let mut through = !self.night.solid;
        if ui
            .checkbox(&mut through, lang.text("night-through-ground"))
            .on_hover_text(lang.text("cmd-sky-ground-help"))
            .changed()
        {
            run.push(("sky.ground", json!({"on": through})));
        }
        ui.add_space(8.0);
        // From the perfect sky to a great city's, and back to what it is here.
        ui.label(RichText::new(lang.text("night-light-pollution")).font(semibold(13.0)));
        let here = class_here(&self.night);
        ui.horizontal_wrapped(|ui| {
            let words = here.map_or_else(
                || lang.text("night-here").to_owned(),
                |class| {
                    let class = class.to_string();
                    lang.format("night-here-is", &[("class", class.into())])
                },
            );
            for (class, words) in [(None, words), (Some(1), lang.text("night-perfect").into())] {
                if ui
                    .selectable_label(self.night.bortle == class, words)
                    .clicked()
                {
                    let class = class.unwrap_or(0);
                    run.push(("sky.lightPollution", json!({ "bortle": class })));
                }
            }
        });
        let mut class = self.night.bortle.or(here).unwrap_or(1);
        let slider = egui::Slider::new(&mut class, 1..=9).prefix("Bortle ");
        if ui.add(slider).changed() {
            run.push(("sky.lightPollution", json!({ "bortle": class })));
        }
        if here.is_none() && self.night.bortle.is_none() {
            ui.weak(lang.text("night-light-unknown"));
        }
        ui.add_space(8.0);
        ui.label(RichText::new(lang.text("night-field")).font(semibold(13.0)));
        let look = self.night.look();
        let mut field = look.field;
        // Wide on the left, near on the right.
        let slider = egui::Slider::new(&mut field, *FIELD_DEG.end()..=SLIDER_FIELD_DEG)
            .logarithmic(true)
            .smallest_positive(SLIDER_FIELD_DEG)
            .custom_formatter(|field, _| super::facts::angle((field * 60.0) as f32, lang));
        if ui.add(slider).changed() {
            run.push(("sky.look", json!({ "field": field })));
        }
        if look.larger() >= 1.5 {
            let times = whole(look.larger(), lang);
            ui.weak(lang.format("night-times", &[("times", times.into())]));
        }
    }

    /// The colours and signs of the night sky, in the legend.
    pub(in crate::app) fn sky_legend(&self, ui: &mut Ui) {
        const SYMBOL: f32 = 22.0;
        let lang = self.lang;
        ui.strong(lang.text("night-legend"));
        type Paint = fn(&egui::Painter, Rect);
        let signs: [(Paint, &str); 9] = [
            (
                |painter, place| {
                    let at = place.center();
                    let blue = Color32::from_rgb(0xBF, 0xD2, 0xFF);
                    let orange = Color32::from_rgb(0xFF, 0xC8, 0x8E);
                    painter.circle_filled(at - vec2(5.0, 0.0), 3.6, blue);
                    painter.circle_filled(at + vec2(5.0, 0.0), 2.0, orange);
                },
                "night-legend-star",
            ),
            (
                |painter, place| {
                    painter.circle_filled(place.center(), 2.6, CRAFT);
                },
                "night-legend-craft",
            ),
            (
                |painter, place| {
                    painter.circle_filled(place.center(), 2.6, WANDERER);
                },
                "night-legend-asteroid",
            ),
            (
                |painter, place| comet_sign(painter, place.center() + vec2(-6.0, 4.0)),
                "night-legend-comet",
            ),
            (
                |painter, place| {
                    let half = vec2(4.0, 8.0);
                    painter.extend(outline(
                        ObjectKind::Galaxy,
                        place.center(),
                        half,
                        0.8,
                        OBJECT,
                    ));
                },
                "night-legend-galaxy",
            ),
            (
                |painter, place| {
                    let half = vec2(7.0, 7.0);
                    painter.extend(outline(
                        ObjectKind::Cluster,
                        place.center(),
                        half,
                        0.0,
                        OBJECT,
                    ));
                },
                "night-legend-cluster",
            ),
            (
                |painter, place| {
                    let half = vec2(7.0, 7.0);
                    painter.extend(outline(
                        ObjectKind::Nebula,
                        place.center(),
                        half,
                        0.0,
                        OBJECT,
                    ));
                },
                "night-legend-nebula",
            ),
            (
                |painter, place| {
                    let stroke = egui::Stroke::new(2.0, PICKED);
                    painter.line_segment([place.left_center(), place.right_center()], stroke);
                },
                "night-legend-pass",
            ),
            (
                |painter, place| {
                    let stroke = egui::Stroke::new(1.0, Color32::from_gray(150));
                    painter.line_segment([place.left_center(), place.right_center()], stroke);
                },
                "night-legend-land",
            ),
        ];
        for (paint, key) in signs {
            ui.horizontal(|ui| {
                let (place, _) = ui.allocate_exact_size(vec2(SYMBOL, SYMBOL), Sense::hover());
                // On the night they are drawn on, in the light theme, too.
                let night = Tokens::dark().canvas;
                ui.painter().rect_filled(place, 4.0, night);
                paint(&ui.painter_at(place), place.shrink(2.0));
                ui.add(egui::Label::new(lang.text(key)).wrap());
            });
        }
    }
}

/// What stands out now: the Moon and the planets that show, stations, the brightest stars.
fn outstanding(night: &SkyMode, lang: Lang) -> Vec<(InSky, String)> {
    let Some(sky) = &night.reckoner.sky else {
        return Vec::new();
    };
    let over_land = |bearing: f32, up: f32| up > night.reckoner.land.up(bearing);
    let in_sky = |at: glam::DVec3| {
        let (bearing, up) = angles(at);
        over_land(bearing as f32, up as f32)
    };
    let bodies = (sky.bodies.iter())
        .filter(|one| one.index != SUN && one.body.over_faintest > 0.0)
        .filter(|one| over_land(one.body.at.bearing, one.body.at.up))
        .map(|one| InSky::Body(one.index));
    let stations = (night.reckoner.craft.iter())
        .filter(|one| one.is_station && one.shows())
        .map(|one| (InSky::Craft(one.norad.clone()), one.name.clone()));
    // The brightest comet and asteroid, if a glass shows them.
    let brightest = |comet: bool| {
        sky.wanderers
            .iter()
            .find(|one| one.comet == comet && in_sky(one.at))
    };
    let small = [true, false].into_iter().filter_map(brightest);
    let small = small.map(|one| (InSky::Small(one.designation.clone()), one.name.clone()));
    let stars = (sky.stars.iter())
        .filter(|one| one.over > 0.0 && in_sky(one.at))
        .filter_map(|one| one.index)
        .filter(|index| !STARS[*index].name.is_empty())
        .map(InSky::Star);
    let named = |what: InSky| {
        let name = what.name(lang, &[]);
        (what, name)
    };
    (stations.chain(small).chain(bodies.map(named)))
        .chain(stars.map(named))
        .take(STANDS_OUT)
        .collect()
}
