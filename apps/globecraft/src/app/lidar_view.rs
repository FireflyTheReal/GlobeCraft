//! The LiDAR view: right of a split across the globe (as Wayback's compare), the Point
//! clouds layer's points alone on a dark ground, without imagery, relief or blocks,
//! coloured by their height in the cloud and lit by a hillshade of the points
//! (`globecraft_data::point_clouds` `relief`), or that hillshade alone in grey, with
//! eye-dome lighting on the GPU for edges (`lidar_shading.wgsl`): how LiDAR surveys
//! are read. "Ground only" keeps the
//! points classed as ground: the bare earth under trees and houses.
use super::App;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use globecraft_core::layers::MapLayer;

/// How the LiDAR view colours its points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LidarColours {
    /// Blue low to red high, over the cloud's heights.
    Height,
    /// The hillshade alone, in grey: the relief as surveys show it.
    Relief,
}

impl LidarColours {
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::Height => "height",
            Self::Relief => "relief",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "height" => Some(Self::Height),
            "relief" => Some(Self::Relief),
            _ => None,
        }
    }

    pub(super) fn label_key(self) -> &'static str {
        match self {
            Self::Height => "lidar-view-colours-height",
            Self::Relief => "lidar-view-colours-relief",
        }
    }
}

/// The LiDAR view's split and how it draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LidarView {
    /// Where the split runs, as a share of the view's width: the LiDAR view is right
    /// of it.
    pub(super) split: f32,
    pub(super) colours: LidarColours,
    pub(super) ground_only: bool,
}

impl Default for LidarView {
    fn default() -> Self {
        Self {
            split: 0.5,
            colours: LidarColours::Height,
            ground_only: false,
        }
    }
}

/// The LiDAR side's ground: almost black, as LiDAR viewers show their points.
pub(super) const LIDAR_BACKGROUND: Color32 = Color32::from_rgb(10, 12, 16);

/// Width of the grab area round a split, and its knob (points).
const SPLIT_GRAB_POINTS: f32 = 24.0;
pub(super) const SPLIT_KNOB_RADIUS_POINTS: f32 = 13.0;
/// The LiDAR side's title, right of the split's top.
const TITLE_GAP_POINTS: f32 = 14.0;
const TITLE_MARGIN_POINTS: f32 = 8.0;

/// A swipe split across `rect` at `split` (share of its width): a vertical line with
/// a knob that drags left and right. The split where it was dragged to. Registered
/// after the globe's own input, so a drag that starts on it moves it, not the globe.
pub(super) fn split_handle(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    split: f32,
    id: &str,
) -> f32 {
    let x = rect.left() + rect.width() * split;
    let grab = Rect::from_x_y_ranges(
        (x - SPLIT_GRAB_POINTS / 2.0)..=(x + SPLIT_GRAB_POINTS / 2.0),
        rect.y_range(),
    );
    let handle = ui.interact(grab, ui.id().with(id), Sense::drag());
    if handle.hovered() || handle.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    let mut split = split;
    if handle.dragged()
        && let Some(pointer) = handle.interact_pointer_pos()
    {
        split = ((pointer.x - rect.left()) / rect.width())
            .clamp(super::wayback::MIN_SPLIT, 1.0 - super::wayback::MIN_SPLIT);
        ui.ctx().request_repaint();
    }
    let x = rect.left() + rect.width() * split;
    let line = Stroke::new(2.0, Color32::WHITE);
    painter.line_segment(
        [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
        line,
    );
    let knob = Pos2::new(x, rect.center().y);
    painter.circle(
        knob,
        SPLIT_KNOB_RADIUS_POINTS,
        Color32::from_rgba_unmultiplied(20, 28, 40, 220),
        line,
    );
    painter.text(
        knob,
        egui::Align2::CENTER_CENTER,
        "◀▶",
        egui::FontId::proportional(10.0),
        Color32::WHITE,
    );
    split
}

impl App {
    /// The LiDAR view, while the Point clouds layer shows on Earth.
    pub(super) fn active_lidar_view(&self) -> Option<LidarView> {
        self.live
            .lidar_view
            .filter(|_| self.layer(MapLayer::PointClouds) && self.explorer.on_earth())
    }

    /// `layer.lidarView`: turns the view on or off (a toggle without `enabled`; any
    /// other setting turns it on), its colours, ground only and split. Turning it on
    /// shows the Point clouds layer and ends Wayback's compare, whose split it would
    /// share.
    pub(super) fn set_lidar_view(
        &mut self,
        p: &globecraft_core::commands::params::LidarView,
    ) -> Result<serde_json::Value, String> {
        let colours = match p.colours.as_deref() {
            Some(code) => Some(
                LidarColours::from_code(code)
                    .ok_or_else(|| format!("Unknown colours \"{code}\": height or relief."))?,
            ),
            None => None,
        };
        let changes = colours.is_some() || p.ground_only.is_some() || p.split.is_some();
        let enabled = p
            .enabled
            .unwrap_or(changes || self.active_lidar_view().is_none());
        if !enabled {
            self.live.lidar_view = None;
            return Ok(serde_json::json!({"lidar_view": false}));
        }
        let mut view = self.live.lidar_view.unwrap_or_default();
        if let Some(colours) = colours {
            view.colours = colours;
        }
        if let Some(ground_only) = p.ground_only {
            view.ground_only = ground_only;
        }
        if let Some(split) = p.split {
            view.split =
                (split as f32).clamp(super::wayback::MIN_SPLIT, 1.0 - super::wayback::MIN_SPLIT);
        }
        self.live.lidar_view = Some(view);
        if !self.layer(MapLayer::PointClouds) {
            self.settings.set_layer_visible(MapLayer::PointClouds, true);
        }
        if self.wayback.compare.is_some() {
            self.set_wayback_compare(false);
        }
        Ok(serde_json::json!({
            "lidar_view": true,
            "colours": view.colours.code(),
            "ground_only": view.ground_only,
            "split": view.split,
        }))
    }

    /// The LiDAR view's split, and its title right of the split's top.
    pub(super) fn lidar_split(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, rect: Rect) {
        let Some(mut view) = self.active_lidar_view() else {
            return;
        };
        let split = split_handle(ui, painter, rect, view.split, "lidar_view_split");
        if split != view.split {
            view.split = split;
            self.live.lidar_view = Some(view);
        }
        let lang = self.lang;
        let key = if view.ground_only {
            "lidar-view-title-ground"
        } else {
            "lidar-view-title"
        };
        let text = lang.format(
            key,
            &[("colours", lang.text(view.colours.label_key()).into())],
        );
        let at = Pos2::new(
            rect.left() + rect.width() * view.split + TITLE_GAP_POINTS,
            rect.top() + TITLE_MARGIN_POINTS,
        );
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(13.0), Color32::WHITE);
        let back = Rect::from_min_size(at, galley.size()).expand2(Vec2::new(6.0, 3.0));
        painter.rect_filled(back, 4.0, Color32::from_rgba_unmultiplied(20, 28, 40, 200));
        painter.galley(at, galley, Color32::WHITE);
    }
}
