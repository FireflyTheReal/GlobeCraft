//! The marks of placemarks: a dot, or the icon their KML names, read on the file
//! service like a picture on the ground; with the place's name beside it.
use super::App;
use eframe::egui::{self, Align2, Color32, Painter, Pos2, Rect, Stroke, Vec2};
use globecraft_core::placemark::MarkerStyle;
use globecraft_data::files::OverlayPicture;
use std::collections::HashMap;

/// A dot's radius and an icon's larger side at scale 1 (points).
const DOT_RADIUS_POINTS: f32 = 6.0;
const ICON_SIZE_POINTS: f32 = 28.0;
/// The name's size at scale 1, before the map's text scale (points).
const NAME_SIZE_POINTS: f32 = 13.0;
/// An icon is kept no larger than this (pixels a side): sharp at twice its size on a
/// fine screen.
const ICON_KEPT_PX: u32 = 128;

enum Icon {
    Asked,
    Ready(egui::TextureHandle),
    /// Not asked for again; its place is a dot.
    Failed,
}

/// The icons of the placemarks shown, by their `href`.
#[derive(Default)]
pub(super) struct PlaceIcons {
    by_href: HashMap<String, Icon>,
}

fn tint([r, g, b, a]: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

impl PlaceIcons {
    /// A placemark's mark at `at` and its name beside it.
    pub(super) fn paint(
        &self,
        painter: &Painter,
        at: Pos2,
        name: &str,
        style: &MarkerStyle,
        map_scale: f32,
    ) {
        let icon = style.icon.as_ref().and_then(|href| self.by_href.get(href));
        let half = if let Some(Icon::Ready(texture)) = icon {
            let size = texture.size_vec2();
            let size = size * (ICON_SIZE_POINTS * style.scale / size.max_elem().max(1.0));
            let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            let tint = style.color.map_or(Color32::WHITE, tint);
            painter.image(texture.id(), Rect::from_center_size(at, size), whole, tint);
            size / 2.0
        } else {
            let radius = DOT_RADIUS_POINTS * style.scale;
            if radius > 0.0 {
                let fill = tint(style.color.unwrap_or(MarkerStyle::DOT_RGBA));
                let edge = Color32::BLACK.gamma_multiply(f32::from(fill.a()) / 255.0);
                painter.circle_filled(at, radius, fill);
                painter.circle_stroke(at, radius, Stroke::new(1.5_f32, edge));
            }
            Vec2::splat(radius)
        };
        let size = NAME_SIZE_POINTS * map_scale * style.label_scale;
        if size <= 0.0 || name.is_empty() {
            return;
        }
        let font = crate::app::fonts::map_font(painter.ctx(), size);
        let place = at + Vec2::new(half.x + 3.0, -(half.y.min(DOT_RADIUS_POINTS) + 3.0));
        let colour = tint(style.label);
        let shade = Color32::BLACK.gamma_multiply(f32::from(colour.a()) / 255.0);
        let under = place + Vec2::splat(1.0);
        painter.text(under, Align2::LEFT_BOTTOM, name, font.clone(), shade);
        painter.text(place, Align2::LEFT_BOTTOM, name, font, colour);
    }
}

impl App {
    /// Asks for the icons of the placemarks shown, and lets go of the others.
    pub(super) fn ask_for_place_icons(&mut self) {
        let shown: Vec<&String> = (self.places.items.markers_on(self.explorer.active))
            .filter_map(|(_, pm)| pm.style.icon.as_ref())
            .collect();
        let icons = &mut self.places.icons.by_href;
        if shown.is_empty() {
            icons.clear();
            return;
        }
        icons.retain(|href, _| shown.contains(&href));
        for href in shown {
            // A full file queue asks again on a later frame.
            if !icons.contains_key(href) && self.files.jobs.load_overlay(href.clone()).is_ok() {
                icons.insert(href.clone(), Icon::Asked);
            }
        }
    }

    /// Takes a picture read for `href` when a placemark asked for it.
    pub(super) fn place_icon_loaded(&mut self, href: &str, picture: &OverlayPicture) {
        let Some(icon @ Icon::Asked) = self.places.icons.by_href.get_mut(href) else {
            return;
        };
        *icon = match picture {
            Ok(picture) => {
                let (width, height) = picture.dimensions();
                let small;
                let picture = if width.max(height) > ICON_KEPT_PX {
                    small = image::imageops::thumbnail(
                        picture.as_ref(),
                        (width * ICON_KEPT_PX / width.max(height)).max(1),
                        (height * ICON_KEPT_PX / width.max(height)).max(1),
                    );
                    &small
                } else {
                    picture.as_ref()
                };
                let size = [picture.width() as usize, picture.height() as usize];
                let pixels = egui::ColorImage::from_rgba_unmultiplied(size, picture.as_raw());
                let options = egui::TextureOptions::LINEAR;
                Icon::Ready(self.ctx.load_texture("place-icon", pixels, options))
            }
            Err(error) => {
                globecraft_data::log_line!("Place icon {href} could not be read: {error}");
                Icon::Failed
            }
        };
    }
}
