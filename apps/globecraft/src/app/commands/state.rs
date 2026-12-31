//! Whether each command can run now and whether it is on, for buttons and menus.
use super::CommandState;
use crate::app::App;
use globecraft_core::layers::MapLayer;
use globecraft_data::settings::{UnitPreference, appearance::ThemePreference, workspace::PaneTab};
use serde_json::Value;

/// A choice's text parameter, as the buttons and menus pass it.
fn str_param<'a>(params: &'a Value, key: &str) -> Option<&'a str> {
    params.get(key).and_then(Value::as_str).map(str::trim)
}

impl App {
    /// Whether a command is available and checked, for buttons and menus.
    pub(in crate::app) fn command_state(
        &self,
        id: &str,
        params: &Value,
    ) -> crate::app::commands::CommandState {
        let on = |checked| CommandState {
            enabled: true,
            checked,
        };
        let earth = self.explorer.on_earth();
        // A tour goes over every world and through the solar system, not through the sky.
        let tourable = self.explorer.on_globe() && !self.night.open && !self.flat_earth.open;
        match id {
            "camera.autoRotate" => on(self.motion.auto_rotate),
            "camera.lookAround" => CommandState {
                enabled: earth,
                checked: self.motion.look_mode && params.as_object().is_none_or(|p| p.is_empty()),
            },
            "camera.walk" => CommandState {
                enabled: self.can_walk(),
                checked: self.walks() && params.as_object().is_none_or(|p| p.is_empty()),
            },
            "camera.fly" => CommandState {
                enabled: self.can_walk(),
                checked: self.flies() && params.as_object().is_none_or(|p| p.is_empty()),
            },
            "ruler.enable" => on(self.measure.on),
            "ruler.closeShape" => on(self.measure.paths.closed()),
            "ruler.volume" => on(self.measure.volume.on()),
            "ruler.lineOfSight" => on(self.measure.sight.is_some()),
            "camera.follow" => CommandState {
                enabled: self.following()
                    || self.picked.flight.selected().is_some()
                    || self.picked.vessel.selected().is_some()
                    || self.picked.satellite.selected().is_some(),
                checked: self.following(),
            },
            "places.viewshed" => on(self.places.selection.is_some_and(|id| self.viewshed_of(id))),
            // A path from the ruler's line (two points), a polygon from its shape (three).
            "places.addPath" | "places.addPolygon" => {
                let fewest = if id == "places.addPath" { 2 } else { 3 };
                CommandState {
                    enabled: self.measure.paths.paths().any(|path| path.len() >= fewest),
                    checked: false,
                }
            }
            "places.editPoints" => CommandState {
                enabled: self.places.editing.is_some()
                    || self.selected_path().is_some()
                    || self.places.selection.is_some_and(|id| {
                        self.places
                            .items
                            .overlays(false)
                            .any(|(overlay, _)| overlay == id)
                    }),
                checked: self.places.editing.is_some(),
            },
            "tour.record" => CommandState {
                enabled: tourable,
                checked: self.places.recording.is_some(),
            },
            "tour.new" => CommandState {
                enabled: true,
                checked: false,
            },
            "tour.resume" => CommandState {
                enabled: self.places.playing.is_none() && self.resume_stop().is_some(),
                checked: false,
            },
            "tour.play" => CommandState {
                enabled: self
                    .selected_tour()
                    .is_some_and(|tour| !tour.stops.is_empty()),
                // Checked while the selected tour is the one playing.
                checked: self
                    .places
                    .playing
                    .as_ref()
                    .is_some_and(|playing| Some(playing.id) == self.places.selection),
            },
            "tour.exportMovie" => CommandState {
                enabled: self.places.prerender.is_none()
                    && self
                        .selected_tour()
                        .is_some_and(|tour| !tour.stops.is_empty()),
                checked: false,
            },
            "time.exportMovie" => CommandState {
                enabled: earth
                    && self.places.prerender.is_none()
                    && self.time.loop_range().is_some()
                    && self.timeline.speed != 0.0,
                checked: false,
            },
            "tour.stop" => CommandState {
                enabled: self.places.playing.is_some(),
                checked: false,
            },
            "places.style" => CommandState {
                enabled: self.selected_path().is_some(),
                checked: false,
            },
            "edit.undo" => CommandState {
                enabled: self.can_undo(),
                checked: false,
            },
            "edit.redo" => CommandState {
                enabled: self.can_redo(),
                checked: false,
            },
            "file.screenshot" => CommandState {
                enabled: self.frame.image.is_some() && !self.screenshot_running(),
                checked: false,
            },
            "satellite.clear" => CommandState {
                enabled: self.picked.satellite.selected().is_some(),
                checked: false,
            },
            "satellite.select" => CommandState {
                enabled: earth && self.layer(MapLayer::Satellites),
                checked: false,
            },
            "vessel.clear" => CommandState {
                enabled: self.picked.vessel.selected().is_some(),
                checked: false,
            },
            "vessel.select" => CommandState {
                enabled: earth,
                checked: false,
            },
            "flight.clear" => CommandState {
                enabled: self.picked.flight.selected().is_some(),
                checked: false,
            },
            "flight.select" => CommandState {
                enabled: earth,
                checked: false,
            },
            "file.cancelScreenshot" => CommandState {
                enabled: self.screenshot_running(),
                checked: false,
            },
            "assistant.stop" => CommandState {
                #[cfg(feature = "assistant")]
                enabled: self.assistant.busy(),
                #[cfg(not(feature = "assistant"))]
                enabled: false,
                checked: false,
            },
            "layer.basemap" => CommandState {
                enabled: earth,
                checked: str_param(params, "basemap")
                    .is_some_and(|b| b == self.settings.layers.basemap.code()),
            },
            "layer.show" => {
                let layer = str_param(params, "layer").and_then(MapLayer::from_code);
                CommandState {
                    enabled: (earth
                        || self.world().is_some()
                            && layer.is_some_and(|layer| {
                                crate::app::worlds::shows(self.explorer.active, layer)
                                    || layer == MapLayer::PlaceLabels
                            }))
                        && layer.is_none_or(Self::offers)
                        && layer
                            .and_then(MapLayer::parent)
                            .is_none_or(|parent| self.layer(parent)),
                    checked: match layer {
                        Some(MapLayer::PlaceLabels) if !earth => self.settings.layers.world_names,
                        layer => layer.is_some_and(|l| self.layer(l)),
                    },
                }
            }
            "data.show" => on(params
                .get("id")
                .and_then(Value::as_u64)
                .and_then(|id| {
                    self.settings
                        .user_layers
                        .iter()
                        .find(|layer| layer.id == id)
                })
                .is_some_and(|layer| layer.visible)),
            "data.source" => on(str_param(params, "preset")
                .and_then(|code| self.preset_layer(code))
                .is_some_and(|index| self.settings.user_layers[index].visible)),
            "layer.solo" => CommandState {
                enabled: earth,
                checked: self.solo.is_some(),
            },
            "layer.waybackRelease" => CommandState {
                enabled: !self.wayback.releases.is_empty(),
                checked: false,
            },
            "layer.lidarView" => CommandState {
                // Drawn from the relief: only with 3D Terrain on (Julien, 12 Dec 2026).
                enabled: self.lidar_view_possible() && self.layer(MapLayer::Terrain),
                checked: self.active_lidar_view().is_some(),
            },
            "layer.waybackCompare" => CommandState {
                enabled: self.wayback.releases.len() > 1,
                checked: self.active_compare().is_some(),
            },
            "layer.terrainExaggeration" => CommandState {
                enabled: self.layer(MapLayer::Terrain),
                checked: false,
            },
            "layer.flatLiveObjects" => CommandState {
                enabled: self.layer(MapLayer::Flights) || self.layer(MapLayer::Satellites),
                checked: self.settings.layers.flat_live_objects,
            },
            "layer.stateAltitude" => CommandState {
                enabled: self.layer(MapLayer::StateBorders),
                checked: false,
            },
            "world.earthModel" => {
                on(str_param(params, "model")
                    .is_some_and(|m| m == self.settings.earth_model.code()))
            }
            "world.body" => {
                on(str_param(params, "body")
                    .is_some_and(|body| body == self.explorer.active.code()))
            }
            "world.solarSystem" => on(self.space.open),
            "world.sun" => on(self.settings.workspace.right_is_open(PaneTab::Sun)),
            "space.show" => CommandState {
                enabled: self.space.open,
                checked: str_param(params, "what").is_some_and(|what| self.space.is_shown(what)),
            },
            "space.find" => CommandState {
                enabled: true,
                checked: self.space.open
                    && str_param(params, "name").is_some_and(|name| self.space.is_picked(name)),
            },
            "space.select" | "space.look" => CommandState {
                enabled: self.space.open,
                checked: false,
            },
            "world.show" => CommandState {
                enabled: self.world().is_some(),
                checked: match str_param(params, "what") {
                    Some("landings") => self.settings.layers.world_landings,
                    _ => self.settings.layers.world_names,
                },
            },
            "sun.large" => on(self.sun.large_is_open()),
            "world.select" => CommandState {
                enabled: self.world().is_some(),
                checked: false,
            },
            "world.sky" => CommandState {
                enabled: earth,
                checked: self.night.open,
            },
            "sky.find" => CommandState {
                enabled: earth,
                checked: false,
            },
            "sky.select" | "sky.look" | "sky.lightPollution" => CommandState {
                enabled: self.night.open,
                checked: false,
            },
            "sky.constellations" => CommandState {
                enabled: self.night.open,
                checked: self.night.figures(),
            },
            "sky.ground" => CommandState {
                enabled: self.night.open,
                checked: self.night.through_ground(),
            },
            "ui.explorer" => on(self.settings.workspace.right_pane == Some(PaneTab::Explorer)),
            "ui.pane.layers" => on(self.settings.workspace.right_pane == Some(PaneTab::Layers)),
            "ui.pane.places" => on(self.settings.workspace.right_pane == Some(PaneTab::Places)),
            "ui.pane.side" => on(str_param(params, "side")
                .is_some_and(|side| side == self.settings.workspace.pane_side.code())),
            "ui.pane.assistant" => CommandState {
                enabled: cfg!(feature = "assistant"),
                checked: self.settings.workspace.right_pane == Some(PaneTab::Assistant),
            },
            "ui.pane.measure" => on(self.settings.workspace.right_pane == Some(PaneTab::Measure)),
            "ui.pane.tour" => on(self.settings.workspace.right_pane == Some(PaneTab::Tour)),
            "ui.leftPane" => on(self.settings.workspace.right_pane.is_some()),
            "ui.navigationControls" => on(!self.settings.hide_navigation_controls),
            "app.workOffline" => on(self.settings.offline),
            "ui.tileDiagnostics" => on(self.frame.diagnostics),
            "ui.timeline" => on(self.timeline.open),
            "ui.legend" => on(self.legend_open()),
            "time.play" => on(self.time.speed() != 0.0),
            "time.loop" => on(self.time.loop_range().is_some()),
            "time.pause" => CommandState {
                enabled: self.time.speed() != 0.0,
                checked: false,
            },
            "ui.navigatorStyle" => on(str_param(params, "style")
                .is_some_and(|style| style == self.settings.navigation.navigator.code())),
            "ui.ribbon" => on(self.settings.workspace.ribbon_minimized),
            "ui.ribbonCompact" => on(self.settings.workspace.ribbon_compact),
            "ui.ribbon.pin" => on(str_param(params, "group")
                .zip(str_param(params, "tool"))
                .is_some_and(|(g, t)| self.tool_pinned(g, t))),
            "ui.quickTools.pin" => on(str_param(params, "tool")
                .is_some_and(|t| self.settings.workspace.quick_tools.iter().any(|k| k == t))),
            "ui.theme" => on(match str_param(params, "theme") {
                Some("system") => self.settings.appearance.theme == ThemePreference::System,
                Some("dark") => self.settings.appearance.theme == ThemePreference::Dark,
                Some("light") => self.settings.appearance.theme == ThemePreference::Light,
                _ => false,
            }),
            "ui.fullscreen" => on(self.ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))),
            "ui.settings" => on(self.windows.settings),
            "settings.units" => on(match str_param(params, "units") {
                Some("system") => self.settings.distance_units == UnitPreference::System,
                Some("metric") => self.settings.distance_units == UnitPreference::Metric,
                Some("imperial") => self.settings.distance_units == UnitPreference::Imperial,
                _ => false,
            }),
            "settings.experience" => on(str_param(params, "level")
                .is_some_and(|level| level == self.settings.experience.code())),
            "settings.coordinateFormat" => on(str_param(params, "format")
                .is_some_and(|f| f == self.settings.coordinate_display.format.code())),
            "settings.language" => {
                on(str_param(params, "language")
                    .is_some_and(|l| l == self.locale.preference.code()))
            }
            "layer.windHeight" => on(str_param(params, "height")
                .is_some_and(|height| height == self.settings.layers.wind_height.code())),
            "layer.cloudResolution" => on(params
                .get("pixels")
                .and_then(Value::as_u64)
                .is_some_and(|px| px == u64::from(self.settings.layers.cloud_resolution_px))),
            "ruler.unit" => {
                on(str_param(params, "unit").is_some_and(|u| u == self.settings.ruler_unit.code()))
            }
            "style.reset" => CommandState {
                enabled: self.settings.map_style != Default::default(),
                checked: false,
            },
            "camera.zoomIn" | "camera.zoomOut" | "camera.resetNorth" | "camera.globalView"
            | "search.place" | "camera.flyTo" | "camera.set" => CommandState {
                enabled: !self.flat_earth.open && !self.night.open && !self.space.open,
                checked: false,
            },
            _ => on(false),
        }
    }
}

#[cfg(test)]
mod tests {
    /// Every command this file answers for is in the catalog: a renamed command left
    /// its state behind, always available and never checked.
    #[test]
    fn every_command_with_a_state_is_in_the_catalog() {
        let source = include_str!("state.rs");
        let body = &source[..source.find("#[cfg(test)]").unwrap_or(source.len())];
        let mut checked = 0;
        for line in body.lines() {
            let line = line.trim_start();
            let Some(rest) = line.strip_prefix('"') else {
                continue;
            };
            let Some((ids, _)) = rest.split_once("\" =>") else {
                continue;
            };
            for id in ids.split(['|', '"', ' ']).filter(|part| !part.is_empty()) {
                assert!(
                    globecraft_core::commands::find(id).is_some(),
                    "'{id}' has a state but no command"
                );
                checked += 1;
            }
        }
        assert!(checked > 20, "found only {checked} commands");
    }
}
