//! The picked camera in the side pane, and its picture large over the globe.
use super::{SECONDS_PER_MINUTE, Shown};
use crate::app::App;
use eframe::egui::{self, Sense, vec2};
use serde_json::json;
use std::time::Instant;

impl App {
    /// The picked camera in the side pane.
    pub(in crate::app) fn webcam_details(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let Some(selected) = &mut self.live.webcams.selected else {
            return;
        };
        if let Some(arrived) = selected.pick.take() {
            selected.shown = Some(arrived.map_err(|error| error.to_string()).map(|picture| {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [picture.width as usize, picture.height as usize],
                    &picture.rgba,
                );
                Shown {
                    texture: ui
                        .ctx()
                        .load_texture("webcam", image, egui::TextureOptions::LINEAR),
                    at: Instant::now(),
                }
            }));
        }
        let camera = selected.camera.clone();
        let view = selected.view;
        ui.strong(&*camera.name);
        let mut open_large = false;
        let mut reload = None;
        match &selected.shown {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(lang.text("webcam-loading"));
                });
            }
            Some(Err(error)) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    lang.format("webcam-error", &[("error", error.clone().into())]),
                );
            }
            Some(Ok(shown)) => {
                let size = shown.texture.size_vec2();
                let width = ui.available_width().min(size.x);
                let picture = ui
                    .add(
                        egui::Image::new(&shown.texture)
                            .fit_to_exact_size(vec2(width, width * size.y / size.x.max(1.0)))
                            .sense(Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::ZoomIn);
                let label = if camera.wide() {
                    "webcam-look-along"
                } else {
                    "webcam-open-large"
                };
                if picture.clicked() || ui.button(lang.text(label)).clicked() {
                    open_large = true;
                }
                let minutes = shown.at.elapsed().as_secs() / SECONDS_PER_MINUTE;
                ui.weak(lang.format("webcam-loaded-ago", &[("minutes", minutes.into())]));
            }
        }
        ui.horizontal(|ui| {
            if camera.views.len() > 1 {
                if ui
                    .add_enabled(view > 0, egui::Button::new("◀"))
                    .on_hover_text(lang.text("webcam-previous-view"))
                    .clicked()
                {
                    reload = Some(view - 1);
                }
                ui.label(lang.format(
                    "webcam-view",
                    &[
                        ("view", (view + 1).into()),
                        ("views", camera.views.len().into()),
                    ],
                ));
                if ui
                    .add_enabled(view + 1 < camera.views.len(), egui::Button::new("▶"))
                    .on_hover_text(lang.text("webcam-next-view"))
                    .clicked()
                {
                    reload = Some(view + 1);
                }
            }
            if ui.button(lang.text("webcam-reload")).clicked() {
                reload = Some(view);
            }
        });
        if camera.panorama() {
            ui.label(lang.text("webcam-panorama"));
        } else if let Some(heading) = camera.heading_deg {
            let bearing = (heading.round() as u32 % 360).into();
            ui.label(match camera.fov_deg {
                Some(width) => lang.format(
                    "webcam-direction",
                    &[
                        ("bearing", bearing),
                        ("width", (width.round() as u32).into()),
                    ],
                ),
                None => lang.format("webcam-direction-only", &[("bearing", bearing)]),
            });
        }
        ui.label(lang.format(
            "webcam-credit",
            &[
                ("credit", camera.source.credit().into()),
                ("source", camera.source.name().into()),
            ],
        ));
        let mut other = None;
        if !selected.beside.is_empty() {
            ui.separator();
            ui.label(lang.format("webcams-beside", &[("count", selected.beside.len().into())]));
            for beside in &selected.beside {
                if ui.link(&*beside.name).clicked() {
                    other = Some((beside.source.code(), beside.id.clone()));
                }
            }
        }
        if let Some(page) = &camera.page
            && ui.button(lang.text("webcam-open-page")).clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(&**page));
        }
        if let Some((source, id)) = other {
            self.run_reporting("webcam.select", json!({"source": source, "id": &*id}));
        }
        if let Some(view) = reload {
            self.run_reporting(
                "webcam.select",
                json!({"source": camera.source.code(), "id": &*camera.id, "view": view}),
            );
        }
        if open_large {
            self.run_reporting("webcam.large", json!({"on": true}));
        }
    }

    /// The picked camera's picture large over the globe.
    pub(in crate::app) fn webcam_window(&mut self, ctx: &egui::Context) {
        let lang = self.lang;
        let Some(selected) = &mut self.live.webcams.selected else {
            return;
        };
        if !selected.large {
            return;
        }
        let Some(Ok(shown)) = &selected.shown else {
            return;
        };
        let open = selected
            .look
            .show(ctx, lang, &selected.camera, &shown.texture);
        if !open {
            selected.large = false;
        }
    }
}
