//! The picture Saturn's rings are painted with, made anew when they are seen or lit from
//! elsewhere.
use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{
    self, Color32, ColorImage, Shape, TextureHandle, TextureId, TextureOptions, pos2,
};
use globecraft_render::space_view::{Corner, ring_picture};

#[derive(Default)]
pub(in crate::app) struct RingPicture {
    /// How high the eye and the Sun stood over the rings (steps of their sines).
    kept: Option<((i32, i32, usize), TextureHandle)>,
}

impl RingPicture {
    /// The picture for the eye and the Sun so high over the rings' plane (sines), and the
    /// rings so many points wide on the screen.
    pub(in crate::app) fn of(
        &mut self,
        ctx: &egui::Context,
        (eye, sun): (f64, f64),
        width: f32,
    ) -> TextureId {
        const STEPS: f64 = 200.0;
        // Exactly in their plane counts as over them.
        let step = |sine: f64| (sine * STEPS).floor() as i32;
        // As fine as the screen, or the thin rings would flicker.
        let pixels = (width * ctx.pixels_per_point()).max(1.0) as usize;
        let now = (
            step(eye),
            step(sun),
            pixels.next_power_of_two().clamp(64, 2_048),
        );
        if self.kept.as_ref().is_none_or(|(of, _)| *of != now) {
            let [eye, sun] = [now.0, now.1].map(|step| (f64::from(step) + 0.5) / STEPS);
            let pixels: Vec<Color32> = (ring_picture(eye, sun, now.2).into_iter())
                .map(|[red, green, blue, stops]| {
                    Color32::from_rgba_premultiplied(red, green, blue, stops)
                })
                .collect();
            let picture = ColorImage::new([pixels.len(), 1], pixels);
            let texture = ctx.load_texture("saturn-rings", picture, TextureOptions::LINEAR);
            self.kept = Some((now, texture));
        }
        let (_, texture) = self.kept.as_ref().expect("made above");
        texture.id()
    }
}

/// Triangles of the rings with their picture.
pub(in crate::app) fn ring_mesh(corners: &[Corner], picture: TextureId) -> Shape {
    let mut mesh = Mesh::with_texture(picture);
    mesh.vertices = (corners.iter())
        .map(|corner| Vertex {
            pos: corner.at,
            uv: pos2(corner.on_map[0], corner.on_map[1]),
            color: Color32::from_gray(corner.colour[0]),
        })
        .collect();
    mesh.indices = (0..mesh.vertices.len() as u32).collect();
    Shape::mesh(mesh)
}
