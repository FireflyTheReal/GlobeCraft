//! Data Sources (Julien 2026-11-29: adding data is not needed, have it ready): every
//! source GlobeCraft can show, the built-in layers that download theirs and the
//! library, by topic as the ribbon has them (`topics`), each with a switch and, where
//! one is needed, its key. A library source's switch is `data.source` (which adds its
//! layer the first time); a built-in one is its layer's switch (`layer.show`).
use super::theme::Tokens;
use crate::app::App;
use eframe::egui::{self, Sense, Ui, vec2};
use globecraft_core::layers::MapLayer;
use globecraft_data::keys;
use globecraft_data::tiles::regional;
use globecraft_data::user_data::presets::{self, Longevity};
use serde_json::json;

/// The switch's size (points).
const SWITCH_SIZE: egui::Vec2 = vec2(34.0, 18.0);
/// Room for the switch and the key field beside a row's text (points).
const SWITCH_COLUMN_POINTS: f32 = 48.0;
const KEY_FIELD_POINTS: f32 = 260.0;
/// How far the regional terrain models' rows sit in, under Terrain's (points).
const REGIONAL_INDENT_POINTS: f32 = 24.0;
/// The size of a row's small print.
const SMALL_PRINT_POINTS: f32 = 11.0;
/// The colour of a note that a key is missing.
const KEY_NEEDED: egui::Color32 = egui::Color32::from_rgb(230, 170, 60);

/// A switch: a pill with a knob, on to the right.
fn switch(ui: &mut Ui, on: bool, label: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(SWITCH_SIZE, Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, label));
    let t = Tokens::get(ui.ctx());
    let moved = ui.ctx().animate_bool_responsive(response.id, on);
    let radius = rect.height() / 2.0;
    let fill = if on { t.accent } else { t.border };
    ui.painter().rect_filled(rect, radius, fill);
    let knob = egui::pos2(
        egui::lerp((rect.left() + radius)..=(rect.right() - radius), moved),
        rect.center().y,
    );
    ui.painter()
        .circle_filled(knob, radius - 3.0, egui::Color32::WHITE);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl App {
    /// The Sources tab of the Data Sources window.
    pub(in crate::app) fn data_sources(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        ui.weak(lang.text("data-sources-intro"));
        ui.add_space(6.0);
        for topic in super::topics::TOPICS {
            let layers: Vec<_> = topic
                .layers
                .iter()
                .filter(|downloaded| Self::offers(downloaded.layer))
                .collect();
            if layers.is_empty() && topic.buttons.is_empty() && topic.menu.is_empty() {
                continue;
            }
            ui.add_space(10.0);
            ui.label(egui::RichText::new(lang.text(topic.title)).strong());
            ui.separator();
            for downloaded in layers {
                self.built_in_row(ui, downloaded);
                if downloaded.layer == MapLayer::Terrain {
                    self.regional_terrain_rows(ui);
                }
                if downloaded.layer == MapLayer::Buildings {
                    self.building_model_rows(ui);
                }
            }
            for code in topic.buttons.iter().chain(topic.menu) {
                if let Some(preset) = presets::find(code) {
                    self.library_row(ui, preset);
                }
            }
        }
    }

    /// A built-in layer's row: its switch, whom its data comes from and its key.
    fn built_in_row(&mut self, ui: &mut Ui, downloaded: &super::topics::Downloaded) {
        let lang = self.lang;
        let layer = downloaded.layer;
        let on = self.layer(layer);
        let name = lang.text(layer.label_key());
        let mut clicked = false;
        ui.horizontal(|ui| {
            clicked = switch(ui, on, name).clicked();
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(name).strong());
                ui.label(
                    egui::RichText::new(downloaded.source)
                        .size(SMALL_PRINT_POINTS)
                        .weak(),
                );
                if let Some(id) = downloaded.key {
                    self.key_row(ui, id);
                }
            });
        });
        if clicked {
            self.run_reporting("layer.show", json!({"layer": layer.code(), "visible": !on}));
        }
        ui.add_space(4.0);
    }

    /// The regional terrain models under Terrain, each with its switch and credit
    /// (`data.terrain`).
    fn regional_terrain_rows(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        ui.horizontal(|ui| {
            ui.add_space(REGIONAL_INDENT_POINTS);
            ui.label(
                egui::RichText::new(lang.text("data-sources-regional-terrain"))
                    .size(SMALL_PRINT_POINTS)
                    .weak(),
            );
        });
        let surface = self.settings.layers.terrain_surface;
        let mut clicked = false;
        ui.horizontal(|ui| {
            ui.add_space(REGIONAL_INDENT_POINTS);
            let name = lang.text("layers-terrain-surface");
            clicked = switch(ui, surface, name).clicked();
            ui.vertical(|ui| {
                ui.label(name);
                ui.label(
                    egui::RichText::new(lang.text("layers-terrain-surface-help"))
                        .size(SMALL_PRINT_POINTS)
                        .weak(),
                );
            });
        });
        if clicked {
            self.run_reporting("layer.surface", json!({"on": !surface}));
        }
        let seafloor = self.settings.layers.seafloor;
        let mut clicked = false;
        ui.horizontal(|ui| {
            ui.add_space(REGIONAL_INDENT_POINTS);
            let name = lang.text("layers-terrain-seafloor");
            clicked = switch(ui, seafloor, name).clicked();
            ui.vertical(|ui| {
                ui.label(name);
                ui.label(
                    egui::RichText::new("© Open Waters (CC BY 4.0)")
                        .size(SMALL_PRINT_POINTS)
                        .weak(),
                );
            });
        });
        if clicked {
            self.run_reporting("layer.seafloor", json!({"on": !seafloor}));
        }
        for source in regional::sources() {
            let on = self.settings.layers.regional_terrain_off.on(source);
            let mut clicked = false;
            ui.horizontal(|ui| {
                ui.add_space(REGIONAL_INDENT_POINTS);
                clicked = switch(ui, on, source.name(lang)).clicked();
                ui.vertical(|ui| {
                    ui.label(source.name(lang));
                    ui.label(
                        egui::RichText::new(source.attribution(lang))
                            .size(SMALL_PRINT_POINTS)
                            .weak(),
                    );
                });
            });
            if clicked {
                self.run_reporting("data.terrain", json!({"source": source.code(), "on": !on}));
            }
        }
        ui.add_space(4.0);
    }

    /// The national 3D building models under Buildings, each with its switch and
    /// credit (`data.buildings`).
    fn building_model_rows(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        ui.horizontal(|ui| {
            ui.add_space(REGIONAL_INDENT_POINTS);
            ui.label(
                egui::RichText::new(lang.text("data-sources-building-models"))
                    .size(SMALL_PRINT_POINTS)
                    .weak(),
            );
        });
        for (index, source) in globecraft_data::building_models::SOURCES.iter().enumerate() {
            let on = self.settings.layers.building_models_off.on(index);
            let mut clicked = false;
            ui.horizontal(|ui| {
                ui.add_space(REGIONAL_INDENT_POINTS);
                let name = lang.text(source.name_key);
                clicked = switch(ui, on, name).clicked();
                ui.vertical(|ui| {
                    ui.label(name);
                    ui.label(
                        egui::RichText::new(source.credit)
                            .size(SMALL_PRINT_POINTS)
                            .weak(),
                    );
                });
            });
            if clicked {
                self.run_reporting("data.buildings", json!({"source": source.code, "on": !on}));
            }
        }
        // Not where the interface's GPU cannot draw them.
        if self.map_data.buildings.photographs() {
            let on = self.settings.layers.building_photos;
            let name = lang.text("buildings-model-photos");
            let mut clicked = false;
            ui.horizontal(|ui| {
                ui.add_space(REGIONAL_INDENT_POINTS);
                clicked = switch(ui, on, name).clicked();
                ui.vertical(|ui| {
                    ui.label(name);
                    ui.label(
                        egui::RichText::new(lang.text("buildings-model-photos-help"))
                            .size(SMALL_PRINT_POINTS)
                            .weak(),
                    );
                });
            });
            if clicked {
                self.run_reporting("data.buildingPhotos", json!({"on": !on}));
            }
        }
        ui.add_space(4.0);
    }

    /// A library source's row: its switch, what it shows, its licence and its key.
    fn library_row(&mut self, ui: &mut Ui, preset: &presets::Preset) {
        let lang = self.lang;
        let on = self
            .preset_layer(preset.code)
            .is_some_and(|index| self.settings.user_layers[index].visible);
        let name = lang.text(preset.name_key);
        let mut clicked = false;
        ui.horizontal(|ui| {
            clicked = switch(ui, on, name).clicked();
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - SWITCH_COLUMN_POINTS).max(120.0));
                ui.label(egui::RichText::new(name).strong());
                ui.label(lang.text(preset.help_key));
                let commercial = if preset.commercial_use {
                    "add-data-commercial-yes"
                } else {
                    "add-data-commercial-no"
                };
                let longevity = match preset.longevity {
                    Longevity::Institutional => "add-data-longevity-institutional",
                    Longevity::Goodwill => "add-data-longevity-goodwill",
                };
                ui.label(
                    egui::RichText::new(format!(
                        "{} · {} · {}",
                        preset.licence,
                        lang.text(commercial),
                        lang.text(longevity)
                    ))
                    .size(SMALL_PRINT_POINTS)
                    .weak(),
                );
                if let Some(id) = preset.key {
                    self.key_row(ui, id);
                }
            });
        });
        if clicked {
            self.run_reporting(
                "data.source",
                json!({"preset": preset.code, "visible": !on}),
            );
        }
        ui.add_space(4.0);
    }

    /// A source's key: a note when none is set, and the field to type it in.
    fn key_row(&mut self, ui: &mut Ui, id: &'static str) {
        let lang = self.lang;
        let Some(service) = keys::SERVICES.iter().find(|service| service.id == id) else {
            return;
        };
        if keys::from_environment(id) {
            return;
        }
        ui.horizontal(|ui| {
            let changed = ui
                .add(
                    egui::TextEdit::singleline(self.key_buffer(id))
                        .password(true)
                        .hint_text(lang.format(
                            "data-sources-key-hint",
                            &[("service", lang.text(service.name_key).into())],
                        ))
                        .desired_width(KEY_FIELD_POINTS),
                )
                .changed();
            if changed {
                self.store_key(id);
            }
            if keys::get(id).is_none() {
                ui.hyperlink_to(
                    egui::RichText::new(lang.text("settings-keys-get-one")).color(KEY_NEEDED),
                    service.signup_url,
                );
            }
        });
    }
}
