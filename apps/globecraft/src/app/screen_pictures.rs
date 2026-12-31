//! The pictures that stay on the screen while the globe moves (KML `ScreenOverlay`):
//! read on the file service as the pictures on the ground are, and drawn over the globe.
use super::App;
use eframe::egui::{self, Color32, Painter, Pos2, Rect};
use globecraft_data::files::OverlayPicture;
use std::collections::HashMap;

enum Picture {
    Asked,
    Ready(egui::TextureHandle),
    Failed,
}

/// The pictures of those shown, by their `href`.
#[derive(Default)]
pub(super) struct ScreenPictures {
    by_href: HashMap<String, Picture>,
}

impl App {
    /// Asks for the pictures shown, and lets go of the others.
    pub(super) fn ask_for_screen_pictures(&mut self) {
        let pictures = &mut self.places.screen.by_href;
        let shown: Vec<&String> = (self.places.items.screen_pictures(self.explorer.active))
            .map(|picture| &picture.href)
            .collect();
        pictures.retain(|href, _| shown.contains(&href));
        for href in shown {
            // A full file queue asks again on a later frame.
            if !pictures.contains_key(href) && self.files.jobs.load_overlay(href.clone()).is_ok() {
                pictures.insert(href.clone(), Picture::Asked);
            }
        }
    }

    /// Takes the picture read for `href` when one on the screen asked for it.
    pub(super) fn screen_picture_loaded(&mut self, href: &str, read: &OverlayPicture) {
        let Some(picture @ Picture::Asked) = self.places.screen.by_href.get_mut(href) else {
            return;
        };
        *picture = match read {
            Ok(read) => {
                let size = [read.width() as usize, read.height() as usize];
                let pixels = egui::ColorImage::from_rgba_unmultiplied(size, read.as_raw());
                let options = egui::TextureOptions::LINEAR;
                Picture::Ready(self.ctx.load_texture("screen-picture", pixels, options))
            }
            Err(error) => {
                globecraft_data::log_line!("Screen picture {href} could not be read: {error}");
                self.status = (self.lang).format(
                    "places-overlay-picture-error",
                    &[("error", error.to_string().into())],
                );
                Picture::Failed
            }
        };
    }

    /// Draws them over the globe in `rect`, the first in the list lowest.
    pub(super) fn paint_screen_pictures(&self, painter: &Painter, rect: Rect) {
        let screen = (f64::from(rect.width()), f64::from(rect.height()));
        for picture in self.places.items.screen_pictures(self.explorer.active) {
            let Some(Picture::Ready(texture)) = self.places.screen.by_href.get(&picture.href)
            else {
                continue;
            };
            let [width, height] = texture.size();
            // One of its pixels is a point: on a fine screen it would be tiny else.
            let corners = picture.corners((width as f64, height as f64), screen);
            let tint = Color32::WHITE.gamma_multiply(picture.opacity.clamp(0.0, 1.0));
            let mut mesh = egui::Mesh::with_texture(texture.id());
            let places = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
            for ((x, y), (u, v)) in corners.into_iter().zip(places) {
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: rect.min + egui::vec2(x as f32, y as f32),
                    uv: Pos2::new(u, v),
                    color: tint,
                });
            }
            mesh.indices = vec![0, 1, 2, 0, 2, 3];
            painter.with_clip_rect(rect).add(egui::Shape::mesh(mesh));
        }
    }
}
