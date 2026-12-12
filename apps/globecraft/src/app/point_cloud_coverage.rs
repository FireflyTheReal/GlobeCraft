//! The Point clouds layer's coverage: the outline of where points can be loaded (IGN
//! LiDAR HD's blocks), so the user knows where to zoom in (Julien, 12 Dec 2026).
use super::App;
use eframe::egui::{self, Rect};
use globecraft_core::{camera::Basis, layers::MapLayer};
use globecraft_data::settings::map_style::{DashStyle, LineStyle, Rgba};

/// The outline's line: a light cyan dash with a dark casing.
const OUTLINE_RGBA: [u8; 4] = [120, 230, 255, 230];
const CASING_RGBA: [u8; 4] = [10, 20, 30, 150];
const OUTLINE_POINTS: f32 = 1.6;
const CASING_POINTS: f32 = 1.5;
/// An edge is drawn in pieces this short (degrees), following the globe's curve.
const STEP_DEG: f64 = 0.05;

impl App {
    /// The outline, while the Point clouds layer is on and the index is read.
    pub(super) fn paint_point_cloud_coverage(
        &self,
        painter: &egui::Painter,
        basis: &Basis,
        rect: Rect,
    ) {
        if !self.layer(MapLayer::PointClouds) {
            return;
        }
        let Some(outline) = self.live.point_clouds.outline() else {
            return;
        };
        let scale = self.settings.map_scale;
        let line = LineStyle {
            color: Rgba(OUTLINE_RGBA),
            width_points: OUTLINE_POINTS,
            dash: DashStyle::Dashed,
        };
        let casing = LineStyle {
            color: Rgba(CASING_RGBA),
            width_points: OUTLINE_POINTS + CASING_POINTS,
            dash: DashStyle::Solid,
        };
        let mut shapes = Vec::new();
        for [(lon0, lat0), (lon1, lat1)] in outline.iter().copied() {
            let steps = ((lon1 - lon0).abs().max((lat1 - lat0).abs()) / STEP_DEG)
                .ceil()
                .max(1.0) as usize;
            let points = (0..=steps).map(|i| {
                let t = i as f64 / steps as f64;
                (lat0 + (lat1 - lat0) * t, lon0 + (lon1 - lon0) * t)
            });
            for run in super::selected_flight::screen_runs(basis, rect, points) {
                super::live_layers::styled_line(&mut shapes, &run, &casing, scale, 1.0);
                super::live_layers::styled_line(&mut shapes, &run, &line, scale, 1.0);
            }
        }
        painter.extend(shapes);
    }
}
