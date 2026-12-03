//! Pictures laid over the globe and replaced as the view moves.

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

/// Shows `image` in `slot`: written into the texture there when it is the same size,
/// else in a new one. A whole `set` made egui allocate a new GPU texture for every
/// frame of a moving view, for the radar, the weather and the web maps alike (audit
/// 2026-12-01).
pub(super) fn show(
    slot: &mut Option<TextureHandle>,
    ctx: &egui::Context,
    name: &str,
    image: ColorImage,
) {
    match slot {
        Some(texture) if texture.size() == image.size => {
            texture.set_partial([0, 0], image, TextureOptions::LINEAR);
        }
        Some(texture) => texture.set(image, TextureOptions::LINEAR),
        None => *slot = Some(ctx.load_texture(name, image, TextureOptions::LINEAR)),
    }
}
