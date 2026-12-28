//! The LiDAR view: right of a split across the globe (as Wayback's compare), the
//! ground without imagery, coloured by its height round what is looked at and lit by a
//! steep fixed hillshade (`RenderCfg::lidar`, a second frame as the compare's), and the
//! Point clouds layer's points over it in the same colours, shaded by eye-dome
//! lighting on the GPU (`lidar_shading.wgsl`): how LiDAR surveys are read. Other worlds
//! with known heights have it too, without points. Relief
//! draws the ground and the points grey, the shading alone; Ground only keeps the
//! points classed as ground, the bare earth under trees and houses.
use super::App;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use globecraft_core::layers::MapLayer;
use globecraft_data::settings::layers::LidarViewPreferences;

/// How the LiDAR view colours the ground and its points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LidarColours {
    /// Blue low to red high (`LIDAR_HEIGHT_STOPS`), lit by the hillshade.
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
    /// Where the split runs, as a share of the view's width.
    pub(super) split: f32,
    pub(super) colours: LidarColours,
    pub(super) ground_only: bool,
    /// Over the whole view: no split.
    pub(super) full: bool,
    /// Left of the split instead of right of it.
    pub(super) left: bool,
}

impl Default for LidarView {
    fn default() -> Self {
        Self::from_preferences(LidarViewPreferences::default())
    }
}

impl LidarView {
    fn from_preferences(p: LidarViewPreferences) -> Self {
        Self {
            split: p.split,
            colours: if p.relief {
                LidarColours::Relief
            } else {
                LidarColours::Height
            },
            ground_only: p.ground_only,
            full: p.full,
            left: p.left,
        }
    }

    /// Where it is drawn in `rect`: the whole of it, or one side of the split.
    pub(super) fn side(&self, rect: Rect) -> Rect {
        let x = rect.left() + rect.width() * self.split;
        if self.full {
            rect
        } else if self.left {
            Rect::from_min_max(rect.min, Pos2::new(x, rect.bottom()))
        } else {
            Rect::from_min_max(Pos2::new(x, rect.top()), rect.max)
        }
    }

    /// The split in `width_px` pixels, and whether the LiDAR view is left of it, as
    /// the GPU passes test a pixel (`buildings_depth.wgsl`, `lidar_shading.wgsl`).
    pub(super) fn split_px(&self, width_px: f32) -> (f32, bool) {
        if self.full {
            (f32::MIN, false)
        } else {
            (width_px * self.split, self.left)
        }
    }
}

/// The basemap the LiDAR view's frame asks for: no imagery to download.
pub(super) const PLAIN_BASEMAP_CODE: &str = "plain";

/// The heights the colours span: the camera's height over the looked-at ground times
/// this, within these (metres), from below that ground to above it by these shares.
/// From 300 m up a village's banks and roofs take the whole scale; from 3 km a valley.
/// At one time the camera's height, Brittany's farmland from 400 m took one green
/// (2026-12-09).
const SPAN_PER_ALTITUDE: f64 = 0.5;
const MIN_SPAN_M: f64 = 10.0;
const MAX_SPAN_M: f64 = 4_000.0;
const SPAN_BELOW_SHARE: f64 = 0.35;
const SPAN_ABOVE_SHARE: f64 = 0.65;
/// Above the relief the view shows the whole globe's heights (`terrain::far`): from the
/// sea (deep blue) to the high mountains (red).
const FAR_SPAN_HIGH_M: f32 = 5_000.0;

/// The heights the colours span over another world, whose ground lies between `floor` and
/// `ceiling`: `span` round the looked-at ground, moved so that it stays between them.
fn span_within(ground_m: f64, span: f64, (floor, ceiling): (f64, f64)) -> (f32, f32) {
    let span = span.clamp(MIN_SPAN_M, ceiling - floor);
    // Not `clamp`, which panics where rounding puts the highest start under the floor.
    let low = (ground_m - span * SPAN_BELOW_SHARE)
        .min(ceiling - span)
        .max(floor);
    (low as f32, (low + span) as f32)
}

/// Width of the grab area round a split, and its knob (points).
const SPLIT_GRAB_POINTS: f32 = 24.0;
pub(super) const SPLIT_KNOB_RADIUS_POINTS: f32 = 13.0;
/// The LiDAR side's title, right of the split's top.
const TITLE_GAP_POINTS: f32 = 14.0;
const TITLE_MARGIN_POINTS: f32 = 8.0;

/// What a swipe split was asked: where it was dragged to, and whether its knob was
/// clicked (exchange the sides).
pub(super) struct SplitInput {
    pub(super) split: f32,
    pub(super) swap: bool,
}

/// A swipe split across `rect` at `split` (share of its width): a vertical line that
/// drags left and right anywhere along it, with a knob that also exchanges the sides
/// when clicked (Julien, 12 Dec 2026). Registered after the globe's own input, so a
/// drag that starts on it moves it, not the globe.
pub(super) fn split_handle(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    split: f32,
    id: &str,
    swap_help: &str,
) -> SplitInput {
    let x = rect.left() + rect.width() * split;
    let grab = Rect::from_x_y_ranges(
        (x - SPLIT_GRAB_POINTS / 2.0)..=(x + SPLIT_GRAB_POINTS / 2.0),
        rect.y_range(),
    );
    let handle = ui.interact(grab, ui.id().with(id), Sense::drag());
    let knob_at = Pos2::new(x, rect.center().y);
    let knob_hit = ui.interact(
        Rect::from_center_size(knob_at, Vec2::splat(SPLIT_KNOB_RADIUS_POINTS * 2.0)),
        ui.id().with(id).with("knob"),
        Sense::click_and_drag(),
    );
    if handle.hovered() || handle.dragged() || knob_hit.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if knob_hit.hovered() && !knob_hit.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let knob_hit = knob_hit.on_hover_text(swap_help);
    let swap = knob_hit.clicked();
    let mut split = split;
    let dragged = [&handle, &knob_hit]
        .into_iter()
        .find(|r| r.dragged())
        .and_then(|r| r.interact_pointer_pos());
    if let Some(pointer) = dragged {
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
        "⇄",
        egui::FontId::proportional(14.0),
        Color32::WHITE,
    );
    SplitInput { split, swap }
}

impl App {
    /// Where the second frame shows in `rect`: the LiDAR view's side, or right of
    /// Wayback's compare's split.
    pub(super) fn second_frame_side(&self, rect: Rect) -> Option<Rect> {
        self.active_lidar_view()
            .map(|view| view.side(rect))
            .or_else(|| {
                self.active_compare().map(|compare| {
                    let x = rect.left() + rect.width() * compare.split;
                    Rect::from_min_max(Pos2::new(x, rect.top()), rect.max)
                })
            })
    }

    /// Whether the LiDAR view can show what is on screen: the Earth, or another world
    /// whose heights are known.
    pub(super) fn lidar_view_possible(&self) -> bool {
        let heights = globecraft_data::tiles::worlds::has_heights;
        self.earth_shown()
            || (!self.space.open && !self.night.open && self.world().is_some_and(heights))
    }

    /// The LiDAR view, while it is on and 3D Terrain shows (it is drawn from the
    /// relief: off with it, back with it).
    pub(super) fn active_lidar_view(&self) -> Option<LidarView> {
        let prefs = self.settings.layers.lidar_view;
        (prefs.on && self.layer(MapLayer::Terrain) && self.lidar_view_possible())
            .then(|| LidarView::from_preferences(prefs))
    }

    /// The relief as the LiDAR view draws it: the frame's (`lidar_terrain`). Over another
    /// world it stands at its full height from any distance, for there is no height map
    /// of the whole globe beside its tiles.
    pub(super) fn lidar_view_terrain(&self) -> globecraft_render::TerrainCfg {
        let relief = self.lidar_terrain();
        if self.world().is_none() {
            return relief;
        }
        let whole = globecraft_render::TerrainCfg::new(
            self.settings.layers.terrain_exaggeration,
            globecraft_render::FULL_RELIEF,
        );
        if self.settings.smooth_relief {
            whole
        } else {
            whole.without_smoothing()
        }
    }

    /// The relief as the frame draws it (exaggeration, fade, seafloor, smoothing):
    /// the main frame's with 3D Terrain on, and the Earth's LiDAR view's always.
    pub(super) fn lidar_terrain(&self) -> globecraft_render::TerrainCfg {
        let smooth = self.settings.smooth_relief;
        let relief = globecraft_render::TerrainCfg::new(
            self.settings.layers.terrain_exaggeration,
            globecraft_render::relief_fade(self.cam.alt, smooth),
        );
        let relief = if self.settings.layers.seafloor {
            relief.with_seafloor()
        } else {
            relief
        };
        if smooth {
            relief
        } else {
            relief.without_smoothing()
        }
    }

    /// The heights the LiDAR view's colours span now (metres above the sea, in the
    /// globe's measure), round the looked-at ground (`motion.ground_km`, exaggerated) by
    /// the camera's height; over another world up to all its heights.
    pub(super) fn lidar_relief(&self) -> Option<globecraft_render::LidarRelief> {
        self.active_lidar_view()?;
        let exaggeration =
            f64::from(self.settings.layers.terrain_exaggeration).max(f64::MIN_POSITIVE);
        let ground_m = self.motion.ground_km * 1000.0 / exaggeration;
        let span = self.cam.alt * 1000.0 * SPAN_PER_ALTITUDE;
        let whole = self.world().and_then(|world| {
            let (floor, ceiling) = world.relief_m()?;
            Some((floor / world.scale(), ceiling / world.scale()))
        });
        let (low_m, high_m) = if let Some(whole) = whole {
            span_within(ground_m, span, whole)
        } else if self.lidar_terrain().faded_out() {
            (0.0, FAR_SPAN_HIGH_M)
        } else {
            let span = span.clamp(MIN_SPAN_M, MAX_SPAN_M);
            (
                (ground_m - span * SPAN_BELOW_SHARE) as f32,
                (ground_m + span * SPAN_ABOVE_SHARE) as f32,
            )
        };
        Some(globecraft_render::LidarRelief {
            low_m,
            high_m,
            grey: self
                .active_lidar_view()
                .is_some_and(|view| view.colours == LidarColours::Relief),
        })
    }

    /// `layer.lidarView`: turns the view on or off (a toggle without `enabled`; any
    /// other setting turns it on), its colours, ground only and split. Turning it on
    /// shows the relief (3D Terrain), which it is drawn from, and ends Wayback's
    /// compare, whose split and second frame it would share.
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
        let changes = colours.is_some()
            || p.ground_only.is_some()
            || p.split.is_some()
            || p.full.is_some()
            || p.swap.is_some();
        let enabled = p
            .enabled
            .unwrap_or(changes || self.active_lidar_view().is_none());
        let prefs = &mut self.settings.layers.lidar_view;
        if !enabled {
            prefs.on = false;
            return Ok(serde_json::json!({"lidar_view": false}));
        }
        prefs.on = true;
        if let Some(colours) = colours {
            prefs.relief = colours == LidarColours::Relief;
        }
        if let Some(ground_only) = p.ground_only {
            prefs.ground_only = ground_only;
        }
        if let Some(split) = p.split {
            prefs.split =
                (split as f32).clamp(super::wayback::MIN_SPLIT, 1.0 - super::wayback::MIN_SPLIT);
        }
        if let Some(full) = p.full {
            prefs.full = full;
        }
        if p.swap == Some(true) {
            prefs.left = !prefs.left;
        }
        let view = LidarView::from_preferences(*prefs);
        if !self.layer(MapLayer::Terrain) {
            self.settings.set_layer_visible(MapLayer::Terrain, true);
        }
        if self.wayback.compare.is_some() {
            self.set_wayback_compare(false);
        }
        Ok(serde_json::json!({
            "lidar_view": true,
            "colours": view.colours.code(),
            "ground_only": view.ground_only,
            "split": view.split,
            "full": view.full,
            "left": view.left,
        }))
    }

    /// The LiDAR view's split (none over the whole view), and its title at the top of
    /// its side.
    pub(super) fn lidar_split(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, rect: Rect) {
        let Some(mut view) = self.active_lidar_view() else {
            return;
        };
        if !view.full {
            let help = self.lang.text("lidar-view-swap-tooltip");
            let input = split_handle(ui, painter, rect, view.split, "lidar_view_split", help);
            if input.split != view.split {
                // Only the cut moves: kept as it is dragged, saved with the settings.
                view.split = input.split;
                self.settings.layers.lidar_view.split = input.split;
            }
            if input.swap {
                self.run_reporting("layer.lidarView", serde_json::json!({"swap": true}));
                view.left = !view.left;
            }
        }
        let lang = self.lang;
        let key = if view.ground_only && self.world().is_none() {
            "lidar-view-title-ground"
        } else {
            "lidar-view-title"
        };
        let text = lang.format(
            key,
            &[("colours", lang.text(view.colours.label_key()).into())],
        );
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(13.0), Color32::WHITE);
        let side = view.side(rect);
        let x = if view.full {
            side.left() + TITLE_MARGIN_POINTS
        } else if view.left {
            side.right() - TITLE_GAP_POINTS - galley.size().x
        } else {
            side.left() + TITLE_GAP_POINTS
        };
        let at = Pos2::new(x, rect.top() + TITLE_MARGIN_POINTS);
        let back = Rect::from_min_size(at, galley.size()).expand2(Vec2::new(6.0, 3.0));
        painter.rect_filled(back, 4.0, Color32::from_rgba_unmultiplied(20, 28, 40, 200));
        painter.galley(at, galley, Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_worlds_colours_stay_within_its_heights() {
        let mars = (-15_000.0, 40_000.0);
        // Near the ground: a third below it, the rest above.
        assert_eq!(span_within(1_000.0, 2_000.0, mars), (300.0, 2_300.0));
        // By the highest summit and the deepest basin: moved to end there.
        assert_eq!(span_within(39_900.0, 2_000.0, mars), (38_000.0, 40_000.0));
        assert_eq!(
            span_within(-14_900.0, 2_000.0, mars),
            (-15_000.0, -13_000.0)
        );
        // From afar: all of it, and never none.
        assert_eq!(span_within(0.0, 1e9, mars), (-15_000.0, 40_000.0));
        let (low, high) = span_within(0.0, 0.0, mars);
        assert_eq!(high - low, MIN_SPAN_M as f32);
        // Every world's own heights, whose span does not come out even (the Moon's).
        for world in globecraft_core::body::Body::WORLDS {
            if let Some((floor, ceiling)) = world.relief_m() {
                let whole = (floor / world.scale(), ceiling / world.scale());
                let (low, high) = span_within(0.0, 1e9, whole);
                assert!(low < 0.0 && high > 0.0, "{world:?}");
            }
        }
    }
}
