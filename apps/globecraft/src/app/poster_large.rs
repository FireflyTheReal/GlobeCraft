//! Posters at Plus and Pro size (E10): the globe rendered off screen as a Plus or Pro
//! screenshot is, with the poster's layout (title band, north arrow, legend, scale
//! bar, credits) painted by egui in a context of its own at the picture's scale and
//! drawn over each strip on the CPU: the same layout as on screen, sharp at any size.
use super::App;
use super::poster::PosterSpec;
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::collections::HashMap;

/// Frames run to lay the layout out: the first sizes the legend's area and fills
/// the font atlas.
const LAYOUT_FRAMES: usize = 2;

/// A texture the layout's meshes read (the font atlas).
#[derive(Default)]
struct Texture {
    size: [usize; 2],
    pixels: Vec<Color32>,
}

impl Texture {
    fn apply(&mut self, delta: &egui::epaint::ImageDelta) {
        let egui::ImageData::Color(image) = &delta.image;
        match delta.pos {
            None => {
                self.size = image.size;
                self.pixels = image.pixels.clone();
            }
            Some([x0, y0]) => {
                for y in 0..image.size[1] {
                    for x in 0..image.size[0] {
                        let (tx, ty) = (x0 + x, y0 + y);
                        if tx < self.size[0] && ty < self.size[1] {
                            self.pixels[ty * self.size[0] + tx] =
                                image.pixels[y * image.size[0] + x];
                        }
                    }
                }
            }
        }
    }

    /// The texel at `uv` (0 … 1), nearest, premultiplied (0 … 1).
    fn at(&self, u: f32, v: f32) -> [f32; 4] {
        if self.pixels.is_empty() {
            return [1.0; 4];
        }
        let x = ((u * self.size[0] as f32) as usize).min(self.size[0] - 1);
        let y = ((v * self.size[1] as f32) as usize).min(self.size[1] - 1);
        unit(self.pixels[y * self.size[0] + x])
    }
}

fn unit(c: Color32) -> [f32; 4] {
    [c.r(), c.g(), c.b(), c.a()].map(|channel| f32::from(channel) / 255.0)
}

/// The poster's layout, tessellated at the picture's scale, ready to draw over it.
pub(super) struct PosterLayer {
    primitives: Vec<egui::ClippedPrimitive>,
    textures: HashMap<egui::TextureId, Texture>,
    pixels_per_point: f32,
}

impl PosterLayer {
    /// Draws the layout over `strip`: whole rows of `width` RGB pixels starting at
    /// the picture's row `first_row`.
    pub(super) fn draw(&self, strip: &mut [u8], width: usize, first_row: usize) {
        const CHANNELS: usize = 3;
        let rows = strip.len() / (width * CHANNELS).max(1);
        let strip_rect = Rect::from_min_size(
            Pos2::new(0.0, first_row as f32),
            Vec2::new(width as f32, rows as f32),
        );
        for primitive in &self.primitives {
            let egui::epaint::Primitive::Mesh(mesh) = &primitive.primitive else {
                continue;
            };
            let texture = self.textures.get(&mesh.texture_id);
            let clip = (primitive.clip_rect * self.pixels_per_point).intersect(strip_rect);
            for triangle in mesh.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| &mesh.vertices[triangle[i] as usize]);
                let [pa, pb, pc] =
                    [a, b, c].map(|vertex| vertex.pos.to_vec2() * self.pixels_per_point);
                let area = (pb - pa).x * (pc - pa).y - (pb - pa).y * (pc - pa).x;
                if area.abs() < f32::EPSILON {
                    continue;
                }
                let bounds =
                    Rect::from_points(&[pa.to_pos2(), pb.to_pos2(), pc.to_pos2()]).intersect(clip);
                if !bounds.is_positive() {
                    continue;
                }
                let [ca, cb, cc] = [a, b, c].map(|vertex| unit(vertex.color));
                for y in bounds.min.y.floor() as usize..bounds.max.y.ceil() as usize {
                    for x in bounds.min.x.floor() as usize..bounds.max.x.ceil() as usize {
                        let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                        let wa = ((pb - p).x * (pc - p).y - (pb - p).y * (pc - p).x) / area;
                        let wb = ((pc - p).x * (pa - p).y - (pc - p).y * (pa - p).x) / area;
                        let wc = 1.0 - wa - wb;
                        if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                            continue;
                        }
                        let texel = texture.map_or([1.0; 4], |texture| {
                            texture.at(
                                wa * a.uv.x + wb * b.uv.x + wc * c.uv.x,
                                wa * a.uv.y + wb * b.uv.y + wc * c.uv.y,
                            )
                        });
                        let source: [f32; 4] = std::array::from_fn(|i| {
                            (wa * ca[i] + wb * cb[i] + wc * cc[i]) * texel[i]
                        });
                        let at = ((y - first_row) * width + x) * CHANNELS;
                        for i in 0..CHANNELS {
                            let blended =
                                source[i] * 255.0 + f32::from(strip[at + i]) * (1.0 - source[3]);
                            strip[at + i] = blended.round().clamp(0.0, 255.0) as u8;
                        }
                    }
                }
            }
        }
    }
}

/// Runs `paint` in a context of its own sized `size` points at `pixels_per_point`
/// with `fonts` and `style`, and tessellates what it painted.
fn lay_out(
    size: Vec2,
    pixels_per_point: f32,
    fonts: egui::FontDefinitions,
    style: std::sync::Arc<egui::Style>,
    mut paint: impl FnMut(&mut egui::Ui),
) -> PosterLayer {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts);
    // The app's style whichever theme the new context takes.
    ctx.options_mut(|options| {
        options.dark_style = style.clone();
        options.light_style = style;
    });
    let mut input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        ..Default::default()
    };
    input
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .native_pixels_per_point = Some(pixels_per_point);
    let mut textures: HashMap<egui::TextureId, Texture> = HashMap::new();
    let mut shapes = Vec::new();
    for _ in 0..LAYOUT_FRAMES {
        let mut output = ctx.run_ui(input.clone(), |ui| paint(ui));
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                textures.entry(*id).or_default().apply(delta);
            }
        }
        output.textures_delta.clear();
        shapes = std::mem::take(&mut output.shapes);
    }
    PosterLayer {
        primitives: ctx.tessellate(shapes, pixels_per_point),
        textures,
        pixels_per_point,
    }
}

impl App {
    /// The poster's layout for the globe in `viewport` (points) taken `width` pixels
    /// wide.
    pub(super) fn poster_layer(
        &mut self,
        viewport: Rect,
        width: usize,
        spec: &PosterSpec,
    ) -> PosterLayer {
        let size = viewport.size();
        let area = Rect::from_min_size(Pos2::ZERO, size);
        let (display_cam, display_basis) =
            self.frame.renderer.displayed_view().unwrap_or_else(|| {
                (
                    self.cam,
                    self.view_basis(f64::from(size.x / size.y.max(1.0))),
                )
            });
        let credits = self.map_credits(self.lang, &display_basis, area);
        let fonts = self.ctx.fonts(|fonts| fonts.definitions().clone());
        let style = self.ctx.global_style();
        lay_out(size, width as f32 / size.x.max(1.0), fonts, style, |ui| {
            let controls = ui.painter_at(area);
            self.paint_scale_bar(&controls, area, area, &display_basis, display_cam);
            self.paint_credits(&controls, area, &credits);
            self.paint_poster_layout(ui, area, spec);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_painted_rectangle_lands_on_its_pixels_at_the_pictures_scale_in_each_strip() {
        let red = Color32::from_rgb(255, 0, 0);
        let layer = lay_out(
            Vec2::splat(20.0),
            2.0,
            egui::FontDefinitions::default(),
            Default::default(),
            |ui| {
                ui.painter().rect_filled(
                    Rect::from_min_max(Pos2::new(5.0, 5.0), Pos2::new(10.0, 10.0)),
                    0.0,
                    red,
                );
            },
        );
        // Two strips of 20 rows each: the rectangle spans rows 10 … 19 of the first.
        let mut top = vec![0u8; 40 * 20 * 3];
        let mut bottom = vec![0u8; 40 * 20 * 3];
        layer.draw(&mut top, 40, 0);
        layer.draw(&mut bottom, 40, 20);
        let pixel = |strip: &[u8], x: usize, y: usize| {
            strip[(y * 40 + x) * 3..(y * 40 + x) * 3 + 3].to_vec()
        };
        assert_eq!(pixel(&top, 15, 15), [255, 0, 0]);
        assert_eq!(pixel(&top, 5, 5), [0, 0, 0]);
        assert_eq!(pixel(&top, 25, 15), [0, 0, 0]);
        assert!(bottom.iter().all(|&byte| byte == 0));
    }
}
