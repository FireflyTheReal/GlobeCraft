//! The five ribbon tabs and their groups (`docs/plans/2026-11-09-ribbon-organization.md`).
//! Each group shows a few of its tools; the others are in its menu until they are pinned
//! (`tools::MENU_ONLY`, `tools::EXTRAS`). A set of choices is one button.
use super::widgets::{
    Choice, Look, big, big_with, big_with_menu, choice_big, col, group, menu_big, menu_item_with,
    small, small_menu, small_with,
};
use crate::app::App;
use eframe::egui::{self, Ui};
use globecraft_core::{body::Body, layers::MapLayer, units::RulerUnit};
use serde_json::{Value, json};

const BASEMAPS: [(&str, &str, &str); 6] = [
    ("satellite", "basemap", "ribbon-basemap-satellite"),
    ("sentinel2", "basemap", "ribbon-basemap-sentinel2"),
    ("streets", "road", "ribbon-basemap-streets"),
    ("topo", "terrain", "ribbon-basemap-topo"),
    ("wayback", "history", "ribbon-basemap-wayback"),
    ("plain", "peak", "ribbon-basemap-plain"),
];

/// The Hazards group's library sources: code, icon, short label.
const HAZARDS: [(&str, &str, &str); 3] = [
    ("earthquakes", "earthquake", "ribbon-source-earthquakes"),
    ("active_fires", "fire", "ribbon-source-fires"),
    ("gdacs_alerts", "alert", "ribbon-source-gdacs"),
];

impl App {
    pub(super) fn layer_big(&mut self, ui: &mut Ui, layer: MapLayer) {
        if !Self::offers(layer) {
            return;
        }
        let label = short_layer_label(self.lang, layer);
        big_with(
            ui,
            self,
            "layer.show",
            json!({"layer": layer.code()}),
            Look {
                icon: Some(layer.icon()),
                label: Some(label),
                help: Some(self.lang.text(layer.label_key())),
                ..Look::default()
            },
        );
    }

    /// A library source's large button (`data.source`).
    fn source_big(&mut self, ui: &mut Ui, code: &str, icon: &str, label: &str) {
        let Some(preset) = globecraft_data::user_data::presets::find(code) else {
            return;
        };
        let lang = self.lang;
        big_with(
            ui,
            self,
            "data.source",
            super::topics::source_params(code),
            Look {
                icon: Some(icon),
                label: Some(lang.text(label)),
                help: Some(lang.text(preset.help_key)),
                ..Look::default()
            },
        );
    }

    pub(super) fn layer_small(&mut self, ui: &mut Ui, layer: MapLayer) {
        if !Self::offers(layer) {
            return;
        }
        let label = short_layer_label(self.lang, layer);
        small_with(
            ui,
            self,
            "layer.show",
            json!({"layer": layer.code()}),
            Look {
                icon: Some(layer.icon()),
                label: Some(label),
                help: Some(self.lang.text(layer.label_key())),
                ..Look::default()
            },
        );
    }

    /// Go somewhere, mark it, measure it, capture it, ask about it.
    pub(super) fn explore_tab(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        group(
            ui,
            self,
            "explore.navigate",
            lang.text("ribbon-group-navigate"),
            |ui, app| {
                big(ui, app, "search.place", Value::Null);
                col(ui, |ui| {
                    small(ui, app, "camera.globalView", Value::Null);
                    small(ui, app, "camera.resetNorth", Value::Null);
                    small(ui, app, "camera.topDown", Value::Null);
                });
            },
        );
        group(
            ui,
            self,
            "explore.places",
            lang.text("ribbon-group-places"),
            |ui, app| {
                big(ui, app, "places.addAtCenter", Value::Null);
                col(ui, |ui| {
                    small(ui, app, "places.addFolder", Value::Null);
                    small(ui, app, "places.addOverlay", Value::Null);
                    small(ui, app, "places.open", Value::Null);
                });
            },
        );
        group(
            ui,
            self,
            "explore.measure",
            lang.text("ribbon-group-measure"),
            |ui, app| {
                big(ui, app, "ruler.enable", Value::Null);
                col(ui, |ui| {
                    small(ui, app, "ruler.editPoints", Value::Null);
                    small(ui, app, "ruler.clear", Value::Null);
                    app.ruler_unit_menu(ui);
                });
            },
        );
        group(
            ui,
            self,
            "explore.capture",
            lang.text("ribbon-group-capture"),
            |ui, app| {
                app.screenshot_big(ui);
                big(ui, app, "ui.pane.tour", Value::Null);
                // Large screenshots take a while: they can be stopped.
                if app.screenshot_running() {
                    col(ui, |ui| {
                        small(ui, app, "file.cancelScreenshot", Value::Null);
                    });
                }
            },
        );
        group(
            ui,
            self,
            "explore.assistant",
            lang.text("ribbon-group-assistant"),
            |ui, app| {
                big(ui, app, "ui.pane.assistant", Value::Null);
            },
        );
    }

    /// What the map shows: imagery, borders and names, nature, transport, reference
    /// lines and the user's own data.
    pub(super) fn map_tab(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        group(
            ui,
            self,
            "map.imagery",
            lang.text("ribbon-group-imagery"),
            |ui, app| {
                let mut choices: Vec<Choice> = BASEMAPS
                    .iter()
                    .map(|&(code, icon, key)| Choice {
                        id: "layer.basemap",
                        params: json!({"basemap": code}),
                        icon,
                        label: lang.text(key),
                    })
                    .collect();
                // Earth yesterday, over whichever basemap (`layer.basemap` hides it).
                choices.push(Choice {
                    id: "data.source",
                    params: json!({"preset": super::topics::YESTERDAY, "visible": true}),
                    icon: "basemap",
                    label: lang.text("ribbon-basemap-yesterday"),
                });
                choice_big(ui, app, lang.text("cmd-layer-basemap-help"), &choices);
                // Earth Yesterday covers the basemap: its day, not Wayback's release.
                let yesterday = app
                    .command_state("data.source", &json!({"preset": super::topics::YESTERDAY}))
                    .checked;
                if yesterday {
                    col(ui, |ui| app.yesterday_stepper(ui));
                } else if app.settings.layers.basemap == globecraft_data::tiles::Provider::Wayback {
                    col(ui, |ui| app.wayback_stepper(ui));
                }
            },
        );
        group(
            ui,
            self,
            "map.borders",
            lang.text("ribbon-group-borders-names"),
            |ui, app| {
                col(ui, |ui| {
                    app.layer_small(ui, MapLayer::CountryBorders);
                    app.layer_small(ui, MapLayer::StateBorders);
                    app.layer_small(ui, MapLayer::PlaceLabels);
                });
                col(ui, |ui| {
                    app.layer_small(ui, MapLayer::MunicipalBorders);
                    app.layer_small(ui, MapLayer::PointsOfInterest);
                    app.layer_small(ui, MapLayer::Coastlines);
                });
            },
        );
        // Its id stays "map.nature", which the user's pinned tools name.
        group(
            ui,
            self,
            "map.nature",
            lang.text("ribbon-group-earth"),
            |ui, app| {
                app.terrain_big(ui);
                if cfg!(feature = "live") {
                    app.layer_big(ui, MapLayer::PointClouds);
                }
                col(ui, |ui| {
                    app.layer_small(ui, MapLayer::Waters);
                    app.layer_small(ui, MapLayer::Peaks);
                    app.layer_small(ui, MapLayer::Parks);
                });
            },
        );
        group(
            ui,
            self,
            "map.ocean",
            lang.text("ribbon-group-ocean"),
            |ui, app| {
                app.layer_big(ui, MapLayer::SeaNames);
                app.source_big(ui, super::topics::SEA_ICE, "ice", "ribbon-source-sea-ice");
            },
        );
        group(
            ui,
            self,
            "map.transport",
            lang.text("ribbon-group-transport-cities"),
            |ui, app| {
                col(ui, |ui| {
                    app.layer_small(ui, MapLayer::Buildings);
                    app.layer_small(ui, MapLayer::Roads);
                    app.layer_small(ui, MapLayer::StreetPhotos);
                });
                col(ui, |ui| {
                    app.layer_small(ui, MapLayer::Railways);
                    app.layer_small(ui, MapLayer::Airports);
                    app.layer_small(ui, MapLayer::Ferries);
                });
            },
        );
        group(
            ui,
            self,
            "map.reference",
            lang.text("ribbon-group-reference"),
            |ui, app| {
                col(ui, |ui| {
                    app.layer_small(ui, MapLayer::Grid);
                    app.layer_small(ui, MapLayer::TimeZones);
                    app.layer_small(ui, MapLayer::GridLabels);
                });
            },
        );
        group(
            ui,
            self,
            "map.data",
            lang.text("layers-user-title"),
            |ui, app| {
                big(ui, app, "ui.addData", Value::Null);
                col(ui, |ui| {
                    small(ui, app, "ui.pane.layers", Value::Null);
                });
            },
        );
    }

    /// What is happening now, and when.
    pub(super) fn live_tab(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        // The feeds' groups, in a build that has them.
        if cfg!(feature = "live") {
            group(
                ui,
                self,
                "live.weather",
                lang.text("sidebar-weather-title"),
                |ui, app| {
                    app.rain_big(ui);
                    app.clouds_big(ui);
                    app.layer_big(ui, MapLayer::Aurora);
                    app.wind_big(ui);
                    app.layer_big(ui, MapLayer::Temperature);
                    app.layer_big(ui, MapLayer::Pressure);
                    app.layer_big(ui, MapLayer::AirQuality);
                },
            );
            group(
                ui,
                self,
                "live.tracking",
                lang.text("ribbon-group-tracking"),
                |ui, app| {
                    app.layer_big(ui, MapLayer::Flights);
                    app.layer_big(ui, MapLayer::Vessels);
                    app.layer_big(ui, MapLayer::Satellites);
                    app.layer_big(ui, MapLayer::Traffic);
                    app.layer_big(ui, MapLayer::Webcams);
                },
            );
        }
        group(
            ui,
            self,
            "live.hazards",
            lang.text("ribbon-group-hazards"),
            |ui, app| {
                if cfg!(feature = "live") {
                    app.layer_big(ui, MapLayer::Cyclones);
                    app.lightning_big(ui);
                }
                for (code, icon, label) in HAZARDS {
                    app.source_big(ui, code, icon, label);
                }
            },
        );
        group(
            ui,
            self,
            "live.time",
            lang.text("ribbon-group-time"),
            |ui, app| {
                big(ui, app, "ui.timeline", Value::Null);
                col(ui, |ui| {
                    small_with(
                        ui,
                        app,
                        "time.set",
                        json!({"time": "now"}),
                        Look {
                            label: Some(lang.text("timeline-now-action")),
                            help: Some(lang.text("timeline-now-help")),
                            checked: Some(false),
                            ..Look::default()
                        },
                    );
                    small(ui, app, "time.play", Value::Null);
                    small(ui, app, "time.pause", Value::Null);
                });
            },
        );
    }

    /// The other worlds, the night sky, the solar system and the Sun.
    pub(super) fn space_tab(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        // A switch with words of its own.
        let switch = |ui: &mut Ui, app: &mut Self, id, params: Value, icon: &str, key: &str| {
            let look = Look {
                icon: Some(icon),
                label: Some(lang.text(key)),
                ..Look::default()
            };
            small_with(ui, app, id, params, look);
        };
        group(
            ui,
            self,
            "space.worlds",
            lang.text("ribbon-group-worlds"),
            |ui, app| {
                let worlds = Body::WORLDS_BY_NEARNESS.into_iter().chain([Body::Custom]);
                let worlds: Vec<(Body, String)> = worlds
                    .map(|body| (body, globecraft_core::world_facts::name(lang, body)))
                    .collect();
                let choices: Vec<Choice> = (worlds.iter())
                    .map(|(body, name)| Choice {
                        id: "world.body",
                        params: json!({"body": body.code()}),
                        icon: crate::app::worlds::icon(*body),
                        label: name,
                    })
                    .collect();
                choice_big(ui, app, lang.text("cmd-world-body-help"), &choices);
                col(ui, |ui| {
                    for code in ["moon", "mars", "earth"] {
                        let body = Body::from_code(code).unwrap_or_default();
                        let name = globecraft_core::world_facts::name(lang, body);
                        let look = Look {
                            icon: Some(crate::app::worlds::icon(body)),
                            label: Some(&name),
                            ..Look::default()
                        };
                        small_with(ui, app, "world.body", json!({"body": code}), look);
                    }
                });
                col(ui, |ui| {
                    let names = json!({"what": "names"});
                    switch(ui, app, "world.show", names, "label", "world-show-names");
                    let landings = json!({"what": "landings"});
                    switch(
                        ui,
                        app,
                        "world.show",
                        landings,
                        "poi",
                        "world-show-landings",
                    );
                    small(ui, app, "world.sunset", Value::Null);
                });
                col(ui, |ui| {
                    let view = Value::Null;
                    switch(
                        ui,
                        app,
                        "layer.lidarView",
                        view,
                        "terrain",
                        "lidar-view-label",
                    );
                });
            },
        );
        group(
            ui,
            self,
            "space.sky",
            lang.text("night-title"),
            |ui, app| {
                big(ui, app, "world.sky", json!({}));
                col(ui, |ui| {
                    switch(
                        ui,
                        app,
                        "sky.constellations",
                        Value::Null,
                        "constellation",
                        "cmd-sky-constellations",
                    );
                    switch(
                        ui,
                        app,
                        "sky.ground",
                        Value::Null,
                        "below",
                        "cmd-sky-ground",
                    );
                });
            },
        );
        group(
            ui,
            self,
            "space.system",
            lang.text("space-title"),
            |ui, app| {
                big(ui, app, "world.solarSystem", json!({}));
                let small = app.small_worlds();
                let choices: Vec<Choice> = (small.iter())
                    .map(|(id, name, icon)| Choice {
                        id: "space.find",
                        params: json!({"name": id}),
                        icon,
                        label: name,
                    })
                    .collect();
                let look = ("asteroid", lang.text("ribbon-small-worlds"));
                menu_big(ui, app, look, lang.text("space-true-shapes"), &choices);
                for pair in [
                    [("orbits", "orbit"), ("names", "label")],
                    [("asteroids", "asteroid"), ("comets", "comet")],
                ] {
                    col(ui, |ui| {
                        for (what, icon) in pair {
                            let params = json!({"what": what});
                            let key = format!("space-{what}");
                            switch(ui, app, "space.show", params, icon, &key);
                        }
                    });
                }
            },
        );
        group(ui, self, "space.sun", lang.text("sun-title"), |ui, app| {
            big(ui, app, "world.sun", json!({}));
            col(ui, |ui| {
                small(ui, app, "sun.large", Value::Null);
                let next = json!({"date": "next", "of": "sun"});
                switch(
                    ui,
                    app,
                    "sun.eclipse",
                    next,
                    "dark",
                    "ribbon-next-sun-eclipse",
                );
                let next = json!({"date": "next", "of": "moon"});
                switch(
                    ui,
                    app,
                    "sun.eclipse",
                    next,
                    "moon",
                    "ribbon-next-moon-eclipse",
                );
            });
            if cfg!(feature = "live") {
                col(ui, |ui| app.layer_small(ui, MapLayer::Aurora));
            }
        });
    }

    /// How the globe, the sky and the window look.
    pub(super) fn view_tab(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        group(
            ui,
            self,
            "view.sky",
            lang.text("ribbon-group-sky"),
            |ui, app| {
                col(ui, |ui| {
                    app.layer_small(ui, MapLayer::Atmosphere);
                    app.layer_small(ui, MapLayer::Sunlight);
                    app.layer_small(ui, MapLayer::NightLights);
                });
                col(ui, |ui| {
                    app.layer_small(ui, MapLayer::Stars);
                    app.layer_small(ui, MapLayer::MilkyWay);
                });
            },
        );
        group(
            ui,
            self,
            "view.panes",
            lang.text("ribbon-group-panes"),
            |ui, app| {
                col(ui, |ui| {
                    small(ui, app, "ui.leftPane", Value::Null);
                    small(ui, app, "ui.legend", Value::Null);
                    small(ui, app, "ui.pane.measure", Value::Null);
                });
                col(ui, |ui| {
                    small(ui, app, "ui.pane.assistant", Value::Null);
                    small(ui, app, "ui.ribbonCompact", Value::Null);
                });
            },
        );
        group(
            ui,
            self,
            "view.window",
            lang.text("ribbon-group-window"),
            |ui, app| {
                // No full screen or minimize here: the window's own buttons do
                // that, and the ribbon's copies misbehaved (user 2026-11-19).
                big(ui, app, "ui.navigationControls", Value::Null);
            },
        );
    }

    /// The Rain Radar's button: a click shows or hides the radar, its label opens the
    /// other sources of rain (Julien, 2026-11-30): the forecast model's, worldwide,
    /// and NASA's satellite estimate.
    fn rain_big(&mut self, ui: &mut Ui) {
        let layer = MapLayer::Radar;
        if !Self::offers(layer) {
            return;
        }
        let lang = self.lang;
        big_with_menu(
            ui,
            self,
            "layer.show",
            json!({"layer": layer.code()}),
            Look {
                // The rain cloud stands for all rain sources (Julien, 2 Dec 2026).
                icon: Some("rain"),
                label: Some(short_layer_label(lang, layer)),
                help: Some(lang.text(layer.label_key())),
                ..Look::default()
            },
            |ui, app| {
                ui.set_min_width(220.0);
                for layer in [MapLayer::Radar, MapLayer::Precipitation] {
                    menu_item_with(
                        ui,
                        app,
                        "layer.show",
                        json!({"layer": layer.code()}),
                        // Words only: the button above carries the icon (Julien,
                        // 2 Dec 2026).
                        Look {
                            icon: Some(""),
                            label: Some(lang.text(layer.label_key())),
                            ..Look::default()
                        },
                    );
                }
                menu_item_with(
                    ui,
                    app,
                    "data.source",
                    super::topics::source_params(super::topics::RAIN_FROM_SPACE),
                    Look {
                        icon: Some(""),
                        label: Some(lang.text("preset-imerg")),
                        ..Look::default()
                    },
                );
            },
        );
    }

    /// The 3D Terrain layer's button: a click shows or hides the relief, its label
    /// opens the LiDAR view, which only the relief can show (Julien, 12 Dec 2026: "drop
    /// down like for clouds").
    fn terrain_big(&mut self, ui: &mut Ui) {
        let layer = MapLayer::Terrain;
        if !Self::offers(layer) {
            return;
        }
        let lang = self.lang;
        big_with_menu(
            ui,
            self,
            "layer.show",
            json!({"layer": layer.code()}),
            Look {
                icon: Some(layer.icon()),
                label: Some(short_layer_label(lang, layer)),
                help: Some(lang.text(layer.label_key())),
                ..Look::default()
            },
            |ui, app| app.lidar_view_menu(ui),
        );
    }

    /// The LiDAR view's settings in a menu: on, colours, ground only, whole view; off
    /// while 3D Terrain is.
    pub(super) fn lidar_view_menu(&mut self, ui: &mut Ui) {
        use crate::app::lidar_view::LidarColours;
        let lang = self.lang;
        let enabled = self.command_state("layer.lidarView", &Value::Null).enabled;
        let prefs = self.settings.layers.lidar_view;
        ui.add_enabled_ui(enabled, |ui| {
            let mut on = prefs.on;
            if ui
                .checkbox(&mut on, lang.text("lidar-view-label"))
                .on_hover_text(lang.text("lidar-view-tooltip"))
                .on_disabled_hover_text(lang.text("lidar-view-needs-terrain"))
                .changed()
            {
                self.run_reporting("layer.lidarView", json!({"enabled": on}));
            }
            ui.separator();
            ui.label(egui::RichText::new(lang.text("lidar-view-colours-label")).strong());
            for colours in [LidarColours::Height, LidarColours::Relief] {
                let checked = (colours == LidarColours::Relief) == prefs.relief;
                if ui.radio(checked, lang.text(colours.label_key())).clicked() {
                    self.run_reporting("layer.lidarView", json!({"colours": colours.code()}));
                }
            }
            ui.separator();
            let mut ground = prefs.ground_only;
            if ui
                .checkbox(&mut ground, lang.text("lidar-view-ground-only"))
                .on_hover_text(lang.text("lidar-view-ground-only-tooltip"))
                .changed()
            {
                self.run_reporting("layer.lidarView", json!({"ground_only": ground}));
            }
            let mut full = prefs.full;
            if ui
                .checkbox(&mut full, lang.text("lidar-view-full"))
                .on_hover_text(lang.text("lidar-view-full-tooltip"))
                .changed()
            {
                self.run_reporting("layer.lidarView", json!({"full": full}));
            }
        });
    }

    /// The Lightning layer's button: a click shows or hides the flashes, its label
    /// opens its sources (Julien, 12 Dec 2026: "drop down under lightning"): GOES's
    /// mappers, and Meteosat's imager with a EUMETSAT key.
    fn lightning_big(&mut self, ui: &mut Ui) {
        let layer = MapLayer::Lightning;
        if !Self::offers(layer) {
            return;
        }
        let lang = self.lang;
        big_with_menu(
            ui,
            self,
            "layer.show",
            json!({"layer": layer.code()}),
            Look {
                icon: Some(layer.icon()),
                label: Some(short_layer_label(lang, layer)),
                help: Some(lang.text(layer.label_key())),
                ..Look::default()
            },
            |ui, app| {
                let keyed = globecraft_data::keys::get(globecraft_data::keys::EUMETSAT).is_some();
                ui.label(egui::RichText::new(lang.text("lightning-sources-label")).strong());
                ui.add_enabled(
                    false,
                    egui::Checkbox::new(&mut true, lang.text("lightning-source-goes")),
                );
                let mut mtg = keyed;
                ui.add_enabled(
                    false,
                    egui::Checkbox::new(&mut mtg, lang.text("lightning-source-mtg")),
                );
                if !keyed && ui.button(lang.text("key-enter-action")).clicked() {
                    app.run_reporting(
                        "ui.key",
                        json!({"service": globecraft_data::keys::EUMETSAT}),
                    );
                    ui.close();
                }
            },
        );
    }

    /// The Clouds layer's button: a click shows or hides them, its label opens the
    /// cloud map's detail (user, 2026-11-19).
    fn clouds_big(&mut self, ui: &mut Ui) {
        let layer = MapLayer::Clouds;
        if !Self::offers(layer) {
            return;
        }
        let lang = self.lang;
        big_with_menu(
            ui,
            self,
            "layer.show",
            json!({"layer": layer.code()}),
            Look {
                icon: Some(layer.icon()),
                label: Some(short_layer_label(lang, layer)),
                help: Some(lang.text(layer.label_key())),
                ..Look::default()
            },
            |ui, app| {
                ui.label(egui::RichText::new(lang.text("cmd-layer-cloud-resolution")).strong())
                    .on_hover_text(lang.text("cmd-layer-cloud-resolution-help"));
                for pixels in globecraft_data::settings::layers::CLOUD_RESOLUTIONS_PX {
                    let params = json!({ "pixels": pixels });
                    let on = app.command_state("layer.cloudResolution", &params).checked;
                    let label = lang.format(
                        "cloud-resolution-option",
                        &[("pixels", pixels.into()), ("height", (pixels / 2).into())],
                    );
                    if ui.radio(on, label).clicked() {
                        app.run_reporting("layer.cloudResolution", params);
                        ui.close();
                    }
                }
            },
        );
    }

    /// The Wind layer's button: a click shows or hides it, its label opens the height of
    /// the wind shown.
    fn wind_big(&mut self, ui: &mut Ui) {
        let layer = MapLayer::Wind;
        if !Self::offers(layer) {
            return;
        }
        let lang = self.lang;
        big_with_menu(
            ui,
            self,
            "layer.show",
            json!({"layer": layer.code()}),
            Look {
                icon: Some(layer.icon()),
                label: Some(short_layer_label(lang, layer)),
                help: Some(lang.text(layer.label_key())),
                ..Look::default()
            },
            |ui, app| {
                ui.label(egui::RichText::new(lang.text("cmd-layer-wind-height")).strong())
                    .on_hover_text(lang.text("cmd-layer-wind-height-help"));
                for height in globecraft_data::wind::WindHeight::ALL {
                    let params = json!({ "height": height.code() });
                    let on = app.command_state("layer.windHeight", &params).checked;
                    let label = lang.text(crate::app::wind::height_key(height));
                    if ui.radio(on, label).clicked() {
                        app.run_reporting("layer.windHeight", params);
                        ui.close();
                    }
                }
            },
        );
    }

    /// The Screenshot button: a click saves one, its label opens the resolution
    /// (Julien, 2 Dec 2026: "like for the clouds").
    fn screenshot_big(&mut self, ui: &mut Ui) {
        use globecraft_data::settings::screenshot::ScreenshotQuality;
        let lang = self.lang;
        big_with_menu(
            ui,
            self,
            "file.screenshot",
            Value::Null,
            Look::default(),
            |ui, app| {
                ui.label(egui::RichText::new(lang.text("cmd-file-screenshot-quality")).strong())
                    .on_hover_text(lang.text("cmd-file-screenshot-quality-help"));
                for quality in ScreenshotQuality::ALL {
                    let on = quality == app.settings.screenshot_quality;
                    if ui
                        .radio(on, app.screenshot_quality_label(quality))
                        .clicked()
                    {
                        app.run_reporting(
                            "file.screenshotQuality",
                            json!({"quality": quality.code()}),
                        );
                        ui.close();
                    }
                }
                ui.separator();
                super::widgets::menu_item(ui, app, "file.poster", Value::Null);
            },
        );
    }

    /// The ruler's unit, a small menu in the Measure group.
    fn ruler_unit_menu(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        let mut picked = None;
        small_menu(
            ui,
            "ruler_units",
            lang.text("cmd-ruler-unit"),
            lang.text("cmd-ruler-unit-help"),
            |ui| {
                for unit in RulerUnit::ALL {
                    let params = json!({"unit": unit.code()});
                    let on = self.command_state("ruler.unit", &params).checked;
                    if ui
                        .radio(on, unit.selector_label(lang, self.locale.us))
                        .clicked()
                    {
                        picked = Some(params);
                        ui.close();
                    }
                }
            },
        );
        if let Some(params) = picked {
            self.run_reporting("ruler.unit", params);
        }
    }
}

/// The ribbon's short caption of a layer (the Layers pane shows the long one).
pub(in crate::app) fn short_layer_label(
    lang: globecraft_core::language::Lang,
    layer: MapLayer,
) -> &'static str {
    lang.text(match layer {
        MapLayer::CountryBorders => "ribbon-layer-countries",
        MapLayer::StateBorders => "ribbon-layer-states",
        MapLayer::PlaceLabels => "ribbon-layer-labels",
        MapLayer::MunicipalBorders => "ribbon-layer-municipal",
        MapLayer::Terrain => "ribbon-layer-terrain",
        MapLayer::PointClouds => "ribbon-layer-point-clouds",
        MapLayer::Grid => "ribbon-layer-grid",
        MapLayer::GridLabels => "ribbon-layer-grid-labels",
        MapLayer::TimeZones => "ribbon-layer-timezones",
        MapLayer::Atmosphere => "ribbon-layer-atmosphere",
        MapLayer::Sunlight => "ribbon-layer-sunlight",
        MapLayer::Stars => "ribbon-layer-stars",
        MapLayer::MilkyWay => "ribbon-layer-milky-way",
        MapLayer::Radar => "ribbon-layer-radar",
        MapLayer::Clouds => "ribbon-layer-clouds",
        MapLayer::Coastlines => "ribbon-layer-coastlines",
        MapLayer::Aurora => "ribbon-layer-aurora",
        MapLayer::Flights => "ribbon-layer-flights",
        MapLayer::Vessels => "ribbon-layer-vessels",
        MapLayer::Satellites => "ribbon-layer-satellites",
        MapLayer::Roads => "ribbon-layer-roads",
        MapLayer::Buildings => "ribbon-layer-buildings",
        MapLayer::Traffic => "ribbon-layer-traffic",
        MapLayer::NightLights => "ribbon-layer-night-lights",
        MapLayer::Railways => "ribbon-layer-railways",
        MapLayer::Ferries => "ribbon-layer-ferries",
        MapLayer::Airports => "ribbon-layer-airports",
        MapLayer::PointsOfInterest => "ribbon-layer-poi",
        MapLayer::Peaks => "ribbon-layer-peaks",
        MapLayer::Waters => "ribbon-layer-waters",
        MapLayer::SeaNames => "ribbon-layer-sea-names",
        MapLayer::Parks => "ribbon-layer-parks",
        MapLayer::StreetPhotos => "ribbon-layer-street-photos",
        MapLayer::CommonsPhotos => "ribbon-layer-commons-photos",
        MapLayer::Wind => "ribbon-layer-wind",
        MapLayer::Temperature => "ribbon-layer-temperature",
        MapLayer::Pressure => "ribbon-layer-pressure",
        MapLayer::Precipitation => "ribbon-layer-precipitation",
        MapLayer::Webcams => "ribbon-layer-webcams",
        MapLayer::Cyclones => "ribbon-layer-cyclones",
        MapLayer::Lightning => "ribbon-layer-lightning",
        MapLayer::AirQuality => "ribbon-layer-air-quality",
    })
}
