//! The wind (D6): particles carried by NOAA GFS's wind over the globe, as
//! earth.nullschool.net draws it (Julien, 12 Dec 2026): thin light trails over the
//! wind's speed in colour on the ground (`screen_rasters`; `globecraft_render::wind`
//! moves them; this draws).
use super::App;
use eframe::egui::{self, Color32, Rect};
use globecraft_core::layers::MapLayer;
use globecraft_data::wind::WindHeight;
use globecraft_render::wind::{WindParticles, WindStroke, WindView};
use std::time::{Duration, Instant};

/// How often the particles move while the wind shows: thirty times a second.
const STEP_INTERVAL: Duration = Duration::from_millis(33);
/// A trail's width (points), its colour and its most opacity.
const TRAIL_WIDTH_POINTS: f32 = 1.2;
const TRAIL_RGB: [u8; 3] = [255, 255, 255];
const TRAIL_ALPHA: f32 = 0.8;
/// The speed's colours on the ground under the trails.
pub(super) const SPEED_MAP_ALPHA: f32 = 0.55;
/// The colour scale: calm to storm (m/s and colour), as the legend shows it.
pub(super) const WIND_SCALE: [(f32, [u8; 3]); 5] = [
    (0.0, [120, 175, 255]),
    (5.0, [110, 220, 170]),
    (10.0, [245, 232, 120]),
    (17.0, [255, 150, 60]),
    (25.0, [235, 60, 95]),
];

/// The particles and when they last moved.
#[derive(Default)]
pub(super) struct WindOverlay {
    particles: WindParticles,
    stepped: Option<Instant>,
}

/// The colour of a wind of `speed_mps`, between the scale's steps.
pub(super) fn wind_colour(speed_mps: f32) -> [u8; 3] {
    let upper = WIND_SCALE
        .iter()
        .position(|&(speed, _)| speed > speed_mps)
        .unwrap_or(WIND_SCALE.len() - 1)
        .max(1);
    let ((low, from), (high, to)) = (WIND_SCALE[upper - 1], WIND_SCALE[upper]);
    let share = ((speed_mps - low) / (high - low)).clamp(0.0, 1.0);
    std::array::from_fn(|channel| {
        (f32::from(from[channel]) + (f32::from(to[channel]) - f32::from(from[channel])) * share)
            .round() as u8
    })
}

/// The trails as one mesh: a thin quad each.
fn trails(strokes: &[WindStroke], width: f32) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    mesh.reserve_triangles(strokes.len() * 2);
    mesh.reserve_vertices(strokes.len() * 4);
    for stroke in strokes {
        let along = stroke.to - stroke.from;
        let length = along.length();
        if length < f32::EPSILON {
            continue;
        }
        let side = egui::vec2(-along.y, along.x) / length * (width / 2.0);
        let [r, g, b] = TRAIL_RGB;
        let alpha = (stroke.fade * TRAIL_ALPHA * 255.0).round() as u8;
        let colour = Color32::from_rgba_unmultiplied(r, g, b, alpha);
        let first = mesh.vertices.len() as u32;
        for corner in [
            stroke.from + side,
            stroke.from - side,
            stroke.to - side,
            stroke.to + side,
        ] {
            mesh.colored_vertex(corner, colour);
        }
        mesh.add_triangle(first, first + 1, first + 2);
        mesh.add_triangle(first, first + 2, first + 3);
    }
    mesh
}

impl App {
    /// The wind's particles over the globe, moved on and drawn, while the layer shows:
    /// on the relief when it is drawn, and hidden where it stands in front of them.
    pub(super) fn paint_wind(
        &mut self,
        painter: &egui::Painter,
        basis: &globecraft_core::camera::Basis,
        rect: Rect,
    ) {
        let shown = self.layer(MapLayer::Wind) && self.explorer.on_earth() && !self.flat_earth.open;
        let unix = self.scene_unix();
        let field = if shown {
            self.live.wind.field(unix)
        } else {
            None
        };
        let Some(field) = field else {
            self.live.wind_overlay.stepped = None;
            return;
        };
        let source = self.ground_source();
        let heights = source.heights();
        let ground = heights
            .as_ref()
            .map(|heights| heights as &dyn globecraft_render::overlays::Ground);
        let depth = self.frame.renderer.depth_for(basis, rect);
        let visibility = globecraft_render::overlays::TerrainVisibility::new(basis, ground)
            .map(|visibility| visibility.with_depth(depth.as_deref(), rect));
        let view = WindView {
            basis,
            rect,
            ground,
            visibility: visibility.as_ref(),
        };
        let overlay = &mut self.live.wind_overlay;
        let now = Instant::now();
        let elapsed = overlay
            .stepped
            .map_or(0.0, |then| now.duration_since(then).as_secs_f32());
        overlay.stepped = Some(now);
        let strokes = overlay.particles.step(&field, &view, elapsed);
        // Nothing of the wind in view (only sky): no steps until the view changes.
        if strokes.is_empty() && !overlay.particles.any_alive() {
            overlay.stepped = None;
            return;
        }
        let mesh = trails(&strokes, TRAIL_WIDTH_POINTS * self.settings.map_scale);
        painter.add(egui::Shape::mesh(mesh));
        painter.ctx().request_repaint_after(STEP_INTERVAL);
    }
}

/// The catalog key of a height's name.
pub(super) fn height_key(height: WindHeight) -> &'static str {
    match height {
        WindHeight::Ground => "wind-height-10m",
        WindHeight::Metres100 => "wind-height-100m",
        WindHeight::Hpa850 => "wind-height-850hpa",
        WindHeight::Hpa700 => "wind-height-700hpa",
        WindHeight::Hpa500 => "wind-height-500hpa",
        WindHeight::Hpa250 => "wind-height-250hpa",
    }
}

/// The legend's marks for a height: its place on the bar and the wind there (m/s).
pub(super) fn legend_marks(height: WindHeight) -> [(f32, String); 3] {
    let top = WIND_SCALE[WIND_SCALE.len() - 1].0 * height.strength();
    [
        (0.0, "0".into()),
        (0.4, format!("{:.0}", 0.4 * top)),
        (1.0, format!("{top:.0}+ m/s")),
    ]
}

/// A point on the colour scale, for the legend's bar.
pub(super) fn legend_colour(share: f32) -> Color32 {
    let top = WIND_SCALE[WIND_SCALE.len() - 1].0;
    let [r, g, b] = wind_colour(share * top);
    Color32::from_rgb(r, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Pos2;

    #[test]
    fn the_scale_runs_from_calm_to_storm() {
        assert_eq!(wind_colour(0.0), WIND_SCALE[0].1);
        assert_eq!(wind_colour(10.0), WIND_SCALE[2].1);
        assert_eq!(wind_colour(60.0), WIND_SCALE[4].1);
        assert_eq!(wind_colour(-1.0), WIND_SCALE[0].1);
        // Halfway between 0 and 5 m/s.
        let half = wind_colour(2.5);
        assert_eq!(half, [115, 198, 213]);
        let strokes = [WindStroke {
            from: Pos2::new(0.0, 0.0),
            to: Pos2::new(10.0, 0.0),
            speed_mps: 10.0,
            fade: 1.0,
        }];
        let mesh = trails(&strokes, 2.0);
        assert_eq!((mesh.vertices.len(), mesh.indices.len()), (4, 6));
        assert_eq!(mesh.vertices[0].pos, Pos2::new(0.0, 1.0));
    }
}
