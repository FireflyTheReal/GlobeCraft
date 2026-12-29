use super::MAX_UI_SLIDER_SCALE;
use crate::app::App;
use crate::app::fonts::{DEFAULT_FAMILY, SYSTEM_FONT};
use eframe::egui;
use globecraft_core::language::{Lang, LanguagePreference};
use globecraft_data::settings::experience::ExperienceLevel;
use globecraft_data::settings::map_style::Rgba;
use globecraft_data::settings::{MAX_MAP_SCALE, MIN_MAP_SCALE, MIN_UI_SCALE, UnitPreference};

impl App {
    /// The interface's language, in Settings and the welcome.
    pub(in crate::app) fn language_row(
        &self,
        ui: &mut egui::Ui,
        language_preference: &mut LanguagePreference,
    ) {
        let lg = self.lang;
        ui.horizontal(|ui| {
            let label = ui.label(lg.text("settings-language-label"));
            let choices = LanguagePreference::ALL
                .map(|choice| (choice, choice.label(lg, &self.locale.system)));
            let combo = egui::ComboBox::from_id_salt("settings_language")
                .selected_text((*language_preference).label(lg, &self.locale.system))
                .show_ui(ui, |ui| {
                    super::super::selection::size_menu(
                        ui,
                        choices.iter().map(|(_, label)| label.as_str()),
                    );
                    for (choice, label) in &choices {
                        super::super::selection::full_width_value(
                            ui,
                            language_preference,
                            *choice,
                            label.as_str(),
                        );
                    }
                });
            // Read out with its label, which egui does not tie to it by itself.
            combo.response.labelled_by(label.id);
        });
    }
    pub(super) fn settings_general(
        &mut self,
        ui: &mut egui::Ui,
        language_preference: &mut LanguagePreference,
    ) {
        let lg = self.lang;
        self.language_row(ui, language_preference);
        ui.horizontal(|ui| {
            let label = ui.label(lg.text("settings-experience-label"));
            let levels = ExperienceLevel::ALL;
            let combo = egui::ComboBox::from_id_salt("settings_experience")
                .selected_text(lg.text(self.settings.experience.label_id()))
                .show_ui(ui, |ui| {
                    super::super::selection::size_menu(
                        ui,
                        levels.map(|level| lg.text(level.label_id())),
                    );
                    for level in levels {
                        super::super::selection::full_width_value(
                            ui,
                            &mut self.settings.experience,
                            level,
                            lg.text(level.label_id()),
                        );
                    }
                });
            // Read out with its label, which egui does not tie to it by itself.
            combo.response.labelled_by(label.id);
        });
        ui.weak(lg.text("cmd-settings-experience-help"));
    }
    pub(super) fn settings_appearance(&mut self, ui: &mut egui::Ui) {
        let lg = self.lang;
        ui.horizontal(|ui| {
            let label = ui.label(lg.text("settings-theme-label"));
            let choices = globecraft_data::settings::appearance::ThemePreference::ALL;
            let name = |theme| {
                lg.text(match theme {
                    globecraft_data::settings::appearance::ThemePreference::System => {
                        "settings-theme-system"
                    }
                    globecraft_data::settings::appearance::ThemePreference::Dark => {
                        "settings-theme-dark"
                    }
                    globecraft_data::settings::appearance::ThemePreference::Light => {
                        "settings-theme-light"
                    }
                })
            };
            let combo = egui::ComboBox::from_id_salt("theme")
                .selected_text(name(self.settings.appearance.theme))
                .show_ui(ui, |ui| {
                    super::super::selection::size_menu(ui, choices.map(name));
                    for choice in choices {
                        super::super::selection::full_width_value(
                            ui,
                            &mut self.settings.appearance.theme,
                            choice,
                            name(choice),
                        );
                    }
                });
            // Read out with its label, which egui does not tie to it by itself.
            combo.response.labelled_by(label.id);
        });
        ui.checkbox(
            &mut self.settings.appearance.reduce_motion,
            lg.text("settings-reduce-motion-label"),
        );
        ui.weak(lg.text("settings-reduce-motion-help"));
        ui.checkbox(
            &mut self.settings.appearance.high_contrast,
            lg.text("settings-high-contrast-label"),
        );
        ui.weak(lg.text("settings-high-contrast-help"));
        ui.checkbox(
            &mut self.settings.appearance.mono_icons,
            lg.text("settings-mono-icons-label"),
        );
        ui.weak(lg.text("settings-mono-icons-help"));
        if self.settings.appearance.mono_icons {
            mono_icon_color(ui, lg, &mut self.settings.appearance.mono_icon_color);
        }
        for (id, label, selected) in [
            (
                "ui-font",
                "settings-ui-font-label",
                &mut self.settings.appearance.ui_font,
            ),
            (
                "map-font",
                "settings-map-font-label",
                &mut self.settings.appearance.map_font,
            ),
        ] {
            ui.horizontal(|ui| {
                let label = ui.label(lg.text(label));
                let system = lg.text("settings-font-system");
                let shown = match selected.as_str() {
                    "" => DEFAULT_FAMILY,
                    SYSTEM_FONT => system,
                    family => family,
                };
                let combo = egui::ComboBox::from_id_salt(id)
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(selected, String::new(), DEFAULT_FAMILY);
                        ui.selectable_value(selected, SYSTEM_FONT.to_owned(), system);
                        let others = self.fonts.families.iter();
                        for family in others.filter(|family| *family != DEFAULT_FAMILY) {
                            ui.selectable_value(selected, family.clone(), family);
                        }
                    });
                // Read out with its label, which egui does not tie to it by itself.
                combo.response.labelled_by(label.id);
            });
        }
        if self.fonts.discovering {
            ui.spinner();
            ui.weak(lg.text("settings-fonts-loading"));
        }
        if let Some(error) = &self.fonts.error {
            ui.label(error);
        }
        ui.strong(lg.text("settings-text-section-title"));
        egui::Grid::new("settings_text")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label(lg.text("settings-ui-scale-label"));
                // The window auto-sizes to its (scaled) content, so changing the scale while dragging
                // moves the slider under the cursor and feeds back into itself (shaking).
                // Fix: only commit the new scale when the drag ends.
                let r = super::super::scale_slider::relative_scale_slider(
                    ui,
                    &mut self.windows.ui_scale_edit,
                    MIN_UI_SCALE,
                    MAX_UI_SLIDER_SCALE,
                );
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    self.settings.ui_scale = self.windows.ui_scale_edit;
                }
                ui.end_row();
                ui.label(lg.text("settings-map-scale-label"));
                super::super::scale_slider::relative_scale_slider(
                    ui,
                    &mut self.settings.map_scale,
                    MIN_MAP_SCALE,
                    MAX_MAP_SCALE,
                );
                ui.end_row();
            });
    }
    /// Distance units and the coordinate format.
    pub(super) fn settings_units(&mut self, ui: &mut egui::Ui) {
        let lg = self.lang;
        ui.horizontal(|ui| {
            let caption = ui.label(lg.text("settings-distance-units-label"));
            let label = |units| match units {
                UnitPreference::System => lg.format(
                    "settings-units-system",
                    &[(
                        "unit",
                        match self.locale.system_units {
                            globecraft_core::units::DistanceUnits::Metric => "km",
                            globecraft_core::units::DistanceUnits::Imperial => "mi",
                        }
                        .into(),
                    )],
                ),
                UnitPreference::Metric => lg.text("settings-units-metric").to_owned(),
                UnitPreference::Imperial => lg.text("settings-units-imperial").to_owned(),
            };
            let choices = [
                UnitPreference::System,
                UnitPreference::Metric,
                UnitPreference::Imperial,
            ]
            .map(|units| (units, label(units)));
            let combo = egui::ComboBox::from_id_salt("distance_units")
                .selected_text(label(self.settings.distance_units))
                .show_ui(ui, |ui| {
                    super::super::selection::size_menu(
                        ui,
                        choices.iter().map(|(_, label)| label.as_str()),
                    );
                    for (units, label) in &choices {
                        super::super::selection::full_width_value(
                            ui,
                            &mut self.settings.distance_units,
                            *units,
                            label.as_str(),
                        );
                    }
                });
            // Read out with its label, which egui does not tie to it by itself.
            combo.response.labelled_by(caption.id);
        });
        super::super::coordinate_display::controls(ui, &mut self.settings.coordinate_display, lg);
        ui.checkbox(
            &mut self.settings.utc_times,
            lg.text("settings-utc-times-label"),
        );
        ui.weak(lg.text("settings-utc-times-help"));
    }
    pub(super) fn settings_earth_model(&mut self, ui: &mut egui::Ui) {
        let lg = self.lang;
        ui.horizontal(|ui| {
            let label = ui.label(lg.text("settings-earth-model-label"));
            let models = globecraft_core::earth_model::EarthModel::ALL;
            let combo = egui::ComboBox::from_id_salt("earth_model")
                .selected_text(lg.text(self.settings.earth_model.name_id()))
                .show_ui(ui, |ui| {
                    super::super::selection::size_menu(
                        ui,
                        models.into_iter().map(|model| lg.text(model.name_id())),
                    );
                    for model in models {
                        super::super::selection::full_width_value(
                            ui,
                            &mut self.settings.earth_model,
                            model,
                            lg.text(model.name_id()),
                        )
                        .on_hover_text(lg.text(model.help_id()));
                    }
                });
            // Read out with its label, which egui does not tie to it by itself.
            combo.response.labelled_by(label.id);
        });
    }
    pub(super) fn settings_graphics(&mut self, ui: &mut egui::Ui) {
        let lg = self.lang;
        ui.checkbox(
            &mut self.settings.uncap_fps,
            lg.text("settings-uncap-fps-toggle"),
        );
        ui.weak(lg.text("settings-frame-sync-help"));
        ui.add_space(8.0);
        render_quality(ui, lg, &mut self.settings.render_quality);
        motion_resolution(
            ui,
            lg,
            &mut self.settings.motion_resolution,
            "settings-motion-resolution",
        );
        motion_resolution(
            ui,
            lg,
            &mut self.settings.motion_resolution_relief,
            "settings-motion-resolution-relief",
        );
        ui.checkbox(
            &mut self.settings.smooth_relief,
            lg.text("settings-smooth-relief-toggle"),
        )
        .on_hover_text(lg.text("settings-smooth-relief-help"));
        if globecraft_render::backend::GPU_BY_DEFAULT {
            let toggle = ui
                .checkbox(
                    &mut self.settings.gpu_globe,
                    lg.text("settings-gpu-globe-toggle"),
                )
                .on_hover_text(lg.text("settings-gpu-globe-help"));
            // Asking again clears the marker a crashed start left (see `FrameRenderer`).
            if toggle.changed()
                && self.settings.gpu_globe
                && let Err(error) = std::fs::remove_file(globecraft_data::gpu_start_marker())
                && error.kind() != std::io::ErrorKind::NotFound
            {
                self.status = format!("Unable to clear the GPU start marker: {error}");
            }
            let status = globecraft_render::backend::status();
            if let Some(adapter) = &status.adapter {
                ui.weak(lg.format(
                    "settings-gpu-globe-running",
                    &[("adapter", adapter.as_str().into())],
                ));
            } else if let Some(note) = &status.note {
                // The reason is a diagnostic, in English.
                ui.weak(format!(
                    "{} {note}",
                    lg.text("settings-gpu-globe-not-running")
                ));
            }
        }
    }
    pub(super) fn settings_files(&mut self, ui: &mut egui::Ui) {
        let lg = self.lang;
        let folder_row = |ui: &mut egui::Ui, label: &str, value: &mut String, title: &str| {
            ui.label(label);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(value).desired_width(300.0));
                if super::super::icons::button(
                    ui,
                    "catalog",
                    lg.text("settings-folder-browse-action"),
                )
                .clicked()
                {
                    let mut dlg = rfd::FileDialog::new().set_title(title);
                    if std::path::Path::new(value.as_str()).is_dir() {
                        dlg = dlg.set_directory(value.as_str());
                    }
                    if let Some(dir) = dlg.pick_folder() {
                        *value = dir.to_string_lossy().into_owned();
                    }
                }
            });
        };
        folder_row(
            ui,
            lg.text("settings-screenshot-folder-label"),
            &mut self.settings.screenshot_dir,
            lg.text("settings-screenshot-folder-dialog-title"),
        );
        folder_row(
            ui,
            lg.text("settings-kml-folder-label"),
            &mut self.settings.kml_dir,
            lg.text("settings-kml-folder-dialog-title"),
        );
        ui.weak(lg.text("settings-folder-creation-help"));
    }
    pub(super) fn settings_cache(&mut self, ui: &mut egui::Ui, confirm_cache: &mut bool) {
        let lg = self.lang;
        let ctx = ui.ctx().clone();
        ui.label(lg.text("settings-cache-budgets-label"));
        for (label, value, max) in [
            (
                "settings-cache-decoded-label",
                &mut self.settings.cache.decoded_mib,
                globecraft_data::settings::cache::MAX_DECODED_CACHE_MIB,
            ),
            (
                "settings-cache-disk-label",
                &mut self.settings.cache.disk_mib,
                globecraft_data::settings::cache::MAX_DISK_CACHE_MIB,
            ),
        ] {
            ui.horizontal(|ui| {
                ui.label(lg.text(label));
                ui.add(
                    egui::DragValue::new(value)
                        .range(globecraft_data::settings::cache::MIN_CACHE_MIB..=max)
                        .suffix(" MiB"),
                );
            });
        }
        ui.weak(lg.text("settings-cache-restart-help"));
        ui.horizontal(|ui| {
            ui.label(lg.text("settings-cache-borders-label"));
            ui.add(
                egui::DragValue::new(&mut self.settings.cache.borders_mib)
                    .range(
                        globecraft_data::settings::cache::MIN_BORDER_CACHE_MIB
                            ..=globecraft_data::settings::cache::MAX_BORDER_CACHE_MIB,
                    )
                    .suffix(" MiB"),
            );
        });
        ui.weak(
            lg.format(
                "settings-cache-borders-usage",
                &[
                    (
                        "size",
                        crate::app::cache::cache_size_text(
                            self.borders.loader.border_cache_usage(),
                        )
                        .into(),
                    ),
                    (
                        "vector_size",
                        crate::app::cache::cache_size_text(
                            globecraft_data::vector_tiles::disk_cache_usage(),
                        )
                        .into(),
                    ),
                ],
            ),
        );
        {
            use globecraft_data::download_stats::{DownloadKind, totals};
            let size = crate::app::cache::cache_size_text;
            let mut args = Vec::new();
            for (kind, bytes, tiles) in [
                (DownloadKind::Imagery, "imagery", "imagery_tiles"),
                (DownloadKind::ImageryAhead, "ahead", "ahead_tiles"),
                (DownloadKind::BorderTiles, "borders", "border_tiles"),
                (DownloadKind::ImageryFromDisk, "disk", "disk_tiles"),
            ] {
                let total = totals(kind);
                args.push((bytes, size(total.bytes).into()));
                args.push((tiles, total.responses.to_string().into()));
            }
            ui.weak(lg.format("settings-cache-downloads", &args));
        }
        ui.label(lg.format(
            "settings-cache-resident-label",
            &[(
                "size",
                crate::app::cache::cache_size_text(self.tiles.cache.resident_bytes() as u64).into(),
            )],
        ));
        ui.separator();
        ui.weak(lg.text("settings-cache-clear-help"));
        let clearing = self.tiles.controls.clearing();
        ui.horizontal(|ui| {
            let label = lg.text(if clearing {
                "settings-cache-clearing-label"
            } else {
                "settings-cache-clear-action"
            });
            if ui
                .add_enabled(!clearing, egui::Button::new(label))
                .clicked()
            {
                *confirm_cache = true;
            }
            if clearing {
                ui.spinner();
            }
            match &self.tiles.controls.usage {
                Some(Ok(bytes)) => {
                    ui.label(lg.format(
                        "settings-cache-disk-usage",
                        &[("size", crate::app::cache::cache_size_text(*bytes).into())],
                    ));
                }
                Some(Err(error)) => {
                    ui.label(Lang::En.text("settings-cache-usage-unavailable"))
                        .on_hover_text(error);
                }
                None => {
                    ui.weak(lg.text("settings-cache-measuring-label"));
                }
            }
        });
        if *confirm_cache {
            ui.label(lg.text("settings-cache-confirm"));
            ui.horizontal(|ui| {
                if ui.button(lg.text("settings-confirm-action")).clicked() {
                    self.clear_disk_cache(&ctx);
                    *confirm_cache = false;
                }
                if ui.button(lg.text("settings-cancel-action")).clicked() {
                    *confirm_cache = false;
                }
            });
        }
    }
    pub(super) fn settings_navigation(&mut self, ui: &mut egui::Ui) {
        let lg = self.lang;
        ui.checkbox(
            &mut self.settings.hide_navigation_controls,
            lg.text("settings-hide-navigation-controls-toggle"),
        );
        ui.horizontal(|ui| {
            use globecraft_data::settings::navigation::NavigatorStyle;
            ui.label(lg.text("settings-navigator-style-label"));
            for (style, label) in [
                (NavigatorStyle::Globe, "settings-navigator-globe"),
                (NavigatorStyle::Classic, "settings-navigator-classic"),
            ] {
                if ui
                    .radio(self.settings.navigation.navigator == style, lg.text(label))
                    .clicked()
                {
                    self.run_reporting(
                        "ui.navigatorStyle",
                        serde_json::json!({ "style": style.code() }),
                    );
                }
            }
        });
        egui::Grid::new("navigation-sensitivity")
            .num_columns(2)
            .show(ui, |ui| {
                for (label, value) in [
                    (
                        "settings-pan-sensitivity",
                        &mut self.settings.navigation.pan_sensitivity,
                    ),
                    (
                        "settings-rotation-sensitivity",
                        &mut self.settings.navigation.rotation_sensitivity,
                    ),
                    (
                        "settings-zoom-sensitivity",
                        &mut self.settings.navigation.zoom_sensitivity,
                    ),
                ] {
                    ui.label(lg.text(label));
                    ui.add(
                        egui::Slider::new(
                            value,
                            globecraft_data::settings::navigation::MIN_SENSITIVITY
                                ..=globecraft_data::settings::navigation::MAX_SENSITIVITY,
                        )
                        .suffix("×"),
                    );
                    ui.end_row();
                }
                ui.label(lg.text("settings-field-of-view"));
                ui.add(
                    egui::Slider::new(
                        &mut self.settings.navigation.field_of_view_deg,
                        globecraft_core::fov::MIN_DEG..=globecraft_core::fov::MAX_DEG,
                    )
                    .step_by(1.0)
                    .max_decimals(0)
                    .suffix("°"),
                );
                ui.end_row();
            });
        ui.weak(lg.text("cmd-camera-field-of-view-help"));
        ui.checkbox(
            &mut self.settings.navigation.invert_scroll,
            lg.text("settings-invert-scroll"),
        );
    }
    /// Where GlobeCraft opens.
    pub(super) fn settings_startup(&mut self, ui: &mut egui::Ui) {
        let lg = self.lang;
        let camera = self.settings.navigation.startup.camera();
        match self
            .settings
            .coordinate_display
            .format(camera.lat, camera.lon)
        {
            Ok(position) => {
                ui.label(position);
            }
            Err(error) => {
                ui.label(error.to_string());
            }
        }
        ui.horizontal(|ui| {
            if ui
                .button(lg.text("settings-startup-current-action"))
                .clicked()
            {
                self.settings.navigation.startup =
                    globecraft_data::settings::navigation::StartupView::from_camera(self.cam);
            }
            if ui
                .button(lg.text("settings-startup-default-action"))
                .clicked()
            {
                self.settings.navigation.startup =
                    globecraft_data::settings::navigation::StartupView::default();
            }
        });
        ui.weak(lg.text("settings-startup-help"));
    }
}

/// How sharp the globe renders: the screen's pixels, HD or SD.
fn render_quality(
    ui: &mut egui::Ui,
    lg: Lang,
    setting: &mut globecraft_data::settings::render_quality::RenderQuality,
) {
    ui.horizontal(|ui| {
        let label = ui.label(lg.text("settings-render-quality"));
        let combo = egui::ComboBox::from_id_salt("settings-render-quality")
            .selected_text(lg.text(&format!("settings-render-quality-{}", setting.code())))
            .show_ui(ui, |ui| {
                for quality in globecraft_data::settings::render_quality::RenderQuality::ALL {
                    ui.selectable_value(
                        setting,
                        quality,
                        lg.text(&format!("settings-render-quality-{}", quality.code())),
                    );
                }
            });
        combo
            .response
            .on_hover_text(lg.text("settings-render-quality-help"))
            .labelled_by(label.id);
    });
}

/// A share of the full resolution for moving frames: automatic (`None`) or set.
/// `key` names its strings (`…-auto`, `…-help`).
fn motion_resolution(ui: &mut egui::Ui, lg: Lang, setting: &mut Option<f32>, key: &str) {
    let (auto_key, help_key) = (format!("{key}-auto"), format!("{key}-help"));
    let mut automatic = setting.is_none();
    if ui
        .checkbox(&mut automatic, lg.text(&auto_key))
        .on_hover_text(lg.text(&help_key))
        .changed()
    {
        *setting = (!automatic).then_some(1.0);
    }
    if let Some(scale) = setting {
        ui.add(
            egui::Slider::new(scale, globecraft_render::view::MIN_MOTION_SCALE..=1.0)
                .text(lg.text(key))
                .custom_formatter(|value, _| format!("{:.0} %", value * 100.0)),
        )
        .on_hover_text(lg.text(&help_key));
    }
}

/// The monochrome icons' colour: the system accent, or one of the user's own.
fn mono_icon_color(ui: &mut egui::Ui, lg: Lang, color: &mut Option<Rgba>) {
    ui.horizontal(|ui| {
        let mut own = color.is_some();
        if ui
            .checkbox(&mut own, lg.text("settings-mono-icons-own-color-label"))
            .changed()
        {
            let accent = crate::app::ui::theme::Tokens::get(ui.ctx()).accent;
            *color = own.then(|| Rgba(accent.to_srgba_unmultiplied()));
        }
        if let Some(rgba) = color {
            let [r, g, b, _] = rgba.0;
            let mut picked = egui::Color32::from_rgb(r, g, b);
            let button = egui::color_picker::color_edit_button_srgba(
                ui,
                &mut picked,
                egui::color_picker::Alpha::Opaque,
            );
            button.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::ColorButton,
                    true,
                    lg.text("settings-mono-icons-color-label"),
                )
            });
            if button.changed() {
                *rgba = Rgba(picked.to_srgba_unmultiplied());
            }
        }
    });
}
