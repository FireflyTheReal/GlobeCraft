//! Data Sources (Julien 2026-11-29: adding data is not needed, have it ready): every
//! source GlobeCraft can show, the built-in layers that download theirs and the
//! library, each with a switch and, where one is needed, its key. Switching a library
//! source on adds its layer the first time (`data.add`), then shows or hides it
//! (`data.show`); a built-in one is its layer's switch (`layer.show`).
use super::theme::Tokens;
use crate::app::App;
use eframe::egui::{self, Sense, Ui, vec2};
use globecraft_core::layers::MapLayer;
use globecraft_data::keys;
use globecraft_data::user_data::presets::{self, Category, Longevity};
use serde_json::json;

/// The switch's size (points).
const SWITCH_SIZE: egui::Vec2 = vec2(34.0, 18.0);
/// Room for the switch and the key field beside a row's text (points).
const SWITCH_COLUMN_POINTS: f32 = 48.0;
const KEY_FIELD_POINTS: f32 = 260.0;
/// The size of a row's small print.
const SMALL_PRINT_POINTS: f32 = 11.0;
/// The colour of a note that a key is missing.
const KEY_NEEDED: egui::Color32 = egui::Color32::from_rgb(230, 170, 60);

/// The built-in layers that download their data from a service, with whom it comes
/// from and the key it takes, if any (optional for street photos: Mapillary).
const BUILT_IN: &[(MapLayer, &str, Option<&str>)] = &[
    (MapLayer::Terrain, "Mapterhorn", None),
    (
        MapLayer::Buildings,
        "Overture Maps: OpenStreetMap, Microsoft, Google",
        None,
    ),
    (
        MapLayer::StreetPhotos,
        "Panoramax, Mapillary",
        Some(keys::MAPILLARY),
    ),
    (MapLayer::Roads, "OpenStreetMap, OpenMapTiles", None),
    (MapLayer::Traffic, "TomTom", Some(keys::TOMTOM)),
    (MapLayer::Flights, "OpenSky Network, ADSB.lol", None),
    (MapLayer::Vessels, "OpenSeaFeed, Digitraffic", None),
    (MapLayer::Satellites, "CelesTrak", None),
    (MapLayer::Radar, "RainViewer", None),
    (MapLayer::Clouds, "Matt Eason, EUMETSAT", None),
    (MapLayer::Aurora, "NOAA SWPC", None),
    (MapLayer::Wind, "NOAA GFS", None),
];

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
        ui.label(egui::RichText::new(lang.text("data-sources-built-in")).strong());
        ui.separator();
        for &(layer, source, key) in BUILT_IN {
            if !Self::offers(layer) {
                continue;
            }
            let on = self.layer(layer);
            let name = lang.text(layer.label_key());
            let mut clicked = false;
            ui.horizontal(|ui| {
                clicked = switch(ui, on, name).clicked();
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(name).strong());
                    ui.label(egui::RichText::new(source).size(SMALL_PRINT_POINTS).weak());
                    if let Some(id) = key {
                        self.key_row(ui, id);
                    }
                });
            });
            if clicked {
                self.run_reporting("layer.show", json!({"layer": layer.code(), "visible": !on}));
            }
            ui.add_space(4.0);
        }
        for category in Category::ALL {
            ui.add_space(10.0);
            ui.label(egui::RichText::new(lang.text(category.label_key())).strong());
            ui.separator();
            for preset in presets::PRESETS
                .iter()
                .filter(|preset| preset.category == category)
            {
                let added = self
                    .settings
                    .user_layers
                    .iter()
                    .find(|layer| layer.preset.as_deref() == Some(preset.code))
                    .map(|layer| (layer.id, layer.visible));
                let on = added.is_some_and(|(_, visible)| visible);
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
                    match added {
                        Some((id, visible)) => {
                            self.run_reporting("data.show", json!({"id": id, "visible": !visible}))
                        }
                        None => self.run_reporting("data.add", json!({"preset": preset.code})),
                    }
                }
                ui.add_space(4.0);
            }
        }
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
