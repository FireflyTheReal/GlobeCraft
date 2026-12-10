//! The picked camera in the side pane: its current picture (fetched again as often as
//! the camera takes one), its views, the other cameras in its place, its credit and
//! links; and the polling that keeps the pictures, the sharper one and the archive
//! coming.
use super::{SECONDS_PER_MINUTE, SelectedWebcam};
use crate::app::App;
use eframe::egui::{self, Rect, Sense, vec2};
use globecraft_data::webcams::{ArchiveKind, PictureAsk};
use serde_json::json;

/// A whole picture, as the part of it drawn.
const WHOLE: Rect = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));

impl App {
    /// Takes the pictures that arrived and asks for the next ones: the current
    /// picture again once the camera has taken a new one, the sharper one and the
    /// archive while the large view is open. Called every frame.
    pub(in crate::app) fn poll_webcam(&mut self, ctx: &egui::Context) {
        let Some(selected) = &mut self.live.webcams.selected else {
            return;
        };
        selected.current.receive(ctx, "webcam");
        selected.sharper.receive(ctx, "webcam-sharp");
        selected.archive.receive(ctx);
        if let Some(video) = &mut selected.video {
            video.receive(ctx);
        }
        let camera = &selected.camera;
        let refresh = camera.refresh();
        if let Some(asked) = selected.current.asked
            && !selected.current.loading()
        {
            let age = asked.elapsed();
            if age >= refresh {
                let view = PictureAsk::Current(selected.view);
                selected.current.ask(&self.runtime, ctx, camera, view);
                if selected.sharper.asked.is_some() {
                    let view = PictureAsk::Sharper(selected.view);
                    selected.sharper.ask(&self.runtime, ctx, camera, view);
                }
            } else {
                ctx.request_repaint_after(refresh - age);
            }
        }
        if selected.large {
            if selected.sharper.asked.is_none() && super::has_sharper(camera) {
                let view = PictureAsk::Sharper(selected.view);
                selected.sharper.ask(&self.runtime, ctx, camera, view);
            }
            selected
                .archive
                .list_when_needed(&self.runtime, ctx, camera, selected.view);
        }
    }

    /// The picked camera in the side pane.
    pub(in crate::app) fn webcam_details(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let Some(selected) = &self.live.webcams.selected else {
            return;
        };
        let camera = selected.camera.clone();
        let view = selected.view;
        ui.strong(&*camera.name);
        let mut open_large = false;
        let mut reload = None;
        let mut play = None;
        if let Some(video) = &selected.video {
            if let Some(shown) = &video.shown {
                let width = ui.available_width().min(shown.size.x.max(1.0));
                let size = vec2(width, width * shown.size.y / shown.size.x.max(1.0));
                let (rect, picture) = ui.allocate_exact_size(size, Sense::click());
                shown.paint(ui.painter(), rect, WHOLE);
                if picture.on_hover_cursor(egui::CursorIcon::ZoomIn).clicked() {
                    open_large = true;
                }
                ui.weak(lang.text("webcam-video-live"));
            } else if let Some(error) = video.error() {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    lang.format("webcam-video-error", &[("error", error.into())]),
                );
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(lang.text("webcam-video-starting"));
                });
            }
        }
        let playing = selected.video.is_some();
        match &selected.current.shown {
            _ if playing => {}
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
                let width = ui.available_width().min(shown.size.x);
                let size = vec2(width, width * shown.size.y / shown.size.x.max(1.0));
                let (rect, picture) = ui.allocate_exact_size(size, Sense::click());
                shown.paint(ui.painter(), rect, WHOLE);
                let picture = picture.on_hover_cursor(egui::CursorIcon::ZoomIn);
                let label = if camera.wide() {
                    "webcam-look-along"
                } else {
                    "webcam-open-large"
                };
                if picture.clicked() || ui.button(lang.text(label)).clicked() {
                    open_large = true;
                }
                let minutes = shown.at.elapsed().as_secs() / SECONDS_PER_MINUTE;
                ui.horizontal(|ui| {
                    ui.weak(lang.format("webcam-loaded-ago", &[("minutes", minutes.into())]));
                    if selected.current.loading() {
                        ui.spinner();
                    }
                });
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
        if ArchiveKind::of(&camera) != ArchiveKind::None {
            ui.weak(lang.text(match ArchiveKind::of(&camera) {
                ArchiveKind::Days => "webcam-archive-days",
                _ => "webcam-archive-recent",
            }));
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
        ui.horizontal_wrapped(|ui| {
            if let Some(stream) = &camera.stream {
                let label = if playing {
                    "webcam-video-stop"
                } else {
                    "webcam-video-play"
                };
                if ui
                    .button(lang.text(label))
                    .on_hover_text(lang.text("cmd-webcam-video-help"))
                    .clicked()
                {
                    play = Some(!playing);
                }
                if ui
                    .button(lang.text("webcam-watch-live"))
                    .on_hover_text(lang.text("webcam-watch-live-help"))
                    .clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(&**stream));
                }
            }
            if let Some(page) = &camera.page
                && ui.button(lang.text("webcam-open-page")).clicked()
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(&**page));
            }
        });
        let timelapses = camera.timelapses();
        if !timelapses.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(lang.text("webcam-timelapse"))
                    .on_hover_text(lang.text("webcam-timelapse-help"));
                for (span, address) in timelapses {
                    if ui.link(lang.text(span.label_key())).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(address));
                    }
                }
            });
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
        if let Some(on) = play {
            self.run_reporting("webcam.video", json!({"on": on}));
        }
        if open_large {
            self.run_reporting("webcam.large", json!({"on": true}));
        }
    }

    /// The picked camera's picture large over the globe.
    pub(in crate::app) fn webcam_window(&mut self, ctx: &egui::Context) {
        self.poll_webcam(ctx);
        let lang = self.lang;
        let Some(selected) = &mut self.live.webcams.selected else {
            return;
        };
        if !selected.large {
            return;
        }
        let SelectedWebcam {
            camera,
            current,
            sharper,
            archive,
            look,
            video,
            ..
        } = selected;
        // The past picture picked on the timeline, else the live video, else the
        // sharpest present picture.
        let shown = archive
            .past_picture()
            .or_else(|| video.as_ref()?.shown.as_ref())
            .or_else(|| sharper.picture())
            .or_else(|| current.picture());
        let Some(shown) = shown else {
            return;
        };
        let timeline = archive.timeline(camera);
        let outcome = look.show(ctx, lang, camera, shown, timeline);
        if let Some(step) = outcome.day_step {
            archive.step_day(step);
        }
        if let Some(at) = outcome.frame {
            archive.pick(&self.runtime, ctx, camera, at);
        }
        if let Some(on) = outcome.play {
            archive.set_playing(on);
        }
        if !outcome.open {
            selected.large = false;
        }
    }
}
