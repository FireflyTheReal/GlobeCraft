//! Mapillary's logo on its photos, linked to the photo's page, as its terms ask: their own
//! artwork, unchanged (from mapillary-js 4.1.2), on a dark plate.
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Vec2};
use globecraft_data::street_photos::{Photo, PhotoSource};

const PICTURE: &[u8] = include_bytes!("../../../../../assets/third_party/mapillary-logo.png");
/// The logo's size, the plate's edge around it, and its distance from the photo's corner
/// (points).
const SIZE: Vec2 = Vec2::new(61.0, 14.0);
const PLATE_EDGE: Vec2 = Vec2::new(6.0, 4.0);
const CORNER_POINTS: f32 = 6.0;
const PLATE: Color32 = Color32::from_black_alpha(130);

/// Draws the logo in the lower left corner of a photo of Mapillary's shown in `rect`; a
/// click opens the photo's page there.
pub(super) fn paint(ui: &egui::Ui, rect: Rect, photo: &Photo) {
    if photo.source != PhotoSource::Mapillary {
        return;
    }
    let Some(texture) = texture(ui.ctx()) else {
        return;
    };
    let plate = Rect::from_min_size(
        rect.left_bottom() + Vec2::new(CORNER_POINTS, -CORNER_POINTS - SIZE.y - 2.0 * PLATE_EDGE.y),
        SIZE + 2.0 * PLATE_EDGE,
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(plate, 4.0, PLATE);
    painter.image(
        texture.id(),
        plate.shrink2(PLATE_EDGE),
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
    let id = ui.id().with("mapillary-logo");
    let name = photo.source.name();
    let response = (ui.interact(plate, id, Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(name);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Link, true, name));
    if response.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(photo.page()));
    }
}

/// The logo's texture, made once.
fn texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::new("mapillary-logo-texture");
    if let Some(texture) = ctx.data(|data| data.get_temp(id)) {
        return Some(texture);
    }
    let image = image::load_from_memory(PICTURE).ok()?.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &image);
    let texture = ctx.load_texture("mapillary-logo", pixels, egui::TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    Some(texture)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_logo_is_a_picture_of_its_shape() {
        let image = image::load_from_memory(super::PICTURE).unwrap();
        let shape = image.width() as f32 / image.height() as f32;
        assert!((shape - super::SIZE.x / super::SIZE.y).abs() < 0.01);
    }
}
