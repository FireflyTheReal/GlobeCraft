//! The pane of the world shown: which others there are, the search of its places, what is
//! known of the one picked and of the world itself; and its part of the legend.
use super::names::{LANDED, NAME, PLAIN, flag};
use super::{App, kind_words};
use crate::app::night::whole;
use crate::app::ui::icons;
use crate::app::ui::theme::{Tokens, semibold};
use eframe::egui::{self, Key, Rect, RichText, Sense, Ui, vec2};
use globecraft_core::body::Body;
use globecraft_core::layers::MapLayer;
use globecraft_core::math::ll_to_v3;
use globecraft_core::world_facts;
use globecraft_data::world_names::{self, Place};
use serde_json::{Value, json};

const MOST_FOUND: usize = 12;
/// The air and the ground in the legend: Mars'.
const AIR: egui::Color32 = egui::Color32::from_rgb(222, 200, 172);
const GROUND: egui::Color32 = egui::Color32::from_rgb(168, 98, 62);
/// How large something is: in whole kilometres (or miles) from ten of them.
fn across(units: globecraft_core::units::DistanceUnits, km: f64) -> String {
    if km >= 10.0 {
        units.altitude(km.round())
    } else {
        units.distance(km)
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
        if globecraft_data::tiles::worlds::has_heights(world) {
            self.world_relief(ui, &mut run);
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
        if world.has_air() {
            let mut air = self.layer(MapLayer::Atmosphere);
            if ui
                .checkbox(&mut air, lang.text("ribbon-layer-atmosphere"))
                .on_hover_text(lang.text("world-air-help"))
                .changed()
            {
                run.push(("layer.show", json!({"layer": "atmosphere", "visible": air})));
            }
        }
        if ui
            .button(lang.text("cmd-world-sunset"))
            .on_hover_text(lang.text("cmd-world-sunset-help"))
            .clicked()
        {
            run.push(("world.sunset", json!({})));
        }
        ui.separator();
        ui.weak(lang.text("world-hint"));
        for (id, params) in run {
            self.run_reporting(id, params);
        }
    }

    /// The relief's switches: 3D Terrain, and the LiDAR view with its colours.
    fn world_relief(&self, ui: &mut Ui, run: &mut Vec<(&'static str, Value)>) {
        use crate::app::lidar_view::LidarColours;
        let lang = self.lang;
        let mut relief = self.layer(MapLayer::Terrain);
        if ui
            .checkbox(&mut relief, lang.text("ribbon-layer-terrain"))
            .changed()
        {
            run.push(("layer.show", json!({"layer": "terrain", "visible": relief})));
        }
        let view = self.active_lidar_view();
        let mut on = view.is_some();
        ui.add_enabled_ui(relief, |ui| {
            if ui
                .checkbox(&mut on, lang.text("lidar-view-label"))
                .on_hover_text(lang.text("world-lidar-help"))
                .on_disabled_hover_text(lang.text("lidar-view-needs-terrain"))
                .changed()
            {
                run.push(("layer.lidarView", json!({"enabled": on})));
            }
        });
        let Some(view) = view else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.add_space(24.0);
            for colours in [LidarColours::Height, LidarColours::Relief] {
                let chosen = view.colours == colours;
                let row = ui.selectable_label(chosen, lang.text(colours.label_key()));
                if row.clicked() {
                    run.push(("layer.lidarView", json!({"colours": colours.code()})));
                }
            }
            let mut full = view.full;
            if ui
                .checkbox(&mut full, lang.text("lidar-view-full"))
                .on_hover_text(lang.text("lidar-view-full-tooltip"))
                .changed()
            {
                run.push(("layer.lidarView", json!({"full": full})));
            }
        });
    }

    /// The worlds, each a button of its group.
    pub(in crate::app) fn world_choice(&self, ui: &mut Ui, run: &mut Vec<(&'static str, Value)>) {
        let lang = self.lang;
        for (title, bodies) in world_facts::GROUPS {
            ui.add_space(2.0);
            ui.label(RichText::new(lang.text(title)).small().weak());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for body in bodies {
                    let chosen = self.explorer.active == *body;
                    let icon = super::icon(*body);
                    if icons::selectable(ui, chosen, icon, self.world_name(*body)).clicked()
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
            let args = [("day", world_facts::day(place.origin, lang).into())];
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
        let across = across(self.distance_units(), 2.0 * world.radius_km());
        for line in world_facts::lines(lang, world, across, self.scene_unix()) {
            ui.label(line);
        }
        let named = world_names::places(world).len();
        if named > 0 {
            let count = whole(named as f64, lang);
            ui.label(lang.format("world-names-count", &[("count", count.into())]));
        }
        if self.worlds.picked.is_none() {
            let title = world_facts::article(lang, world);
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
        let signs: [(Paint, &str); 5] = [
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
            (
                |painter, place| {
                    // A piece of the globe's edge with its glow.
                    let middle = place.center_bottom() + vec2(0.0, 10.0);
                    for (radius, light) in [(23.0, 0.2), (21.0, 0.45), (19.0, 1.0)] {
                        painter.circle_filled(middle, radius, AIR.gamma_multiply(light));
                    }
                    painter.circle_filled(middle, 17.0, GROUND);
                },
                "world-legend-air",
            ),
        ];
        if self.active_lidar_view().is_some() {
            self.lidar_legend(ui);
            ui.separator();
        }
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
