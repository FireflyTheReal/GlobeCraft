//! While a placemark or a ruler point is dragged, a bin shows at the top of the globe:
//! let go over it and what was dragged is deleted (Edit › Undo brings it back where it
//! stood before the drag). Over the bin, the dragged thing stays where it was last on
//! the ground (Julien, 2026-12-02).
use crate::app::ui::{icons, theme::Tokens};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};

/// The bin's circle (points), its centre below the globe's top (the timeline covers
/// the bottom), and how near its centre the pointer is over it.
const BIN_RADIUS_POINTS: f32 = 24.0;
const BIN_TOP_POINTS: f32 = 56.0;
const BIN_REACH_POINTS: f32 = 40.0;
/// The bin's icon inside its circle (points across).
const BIN_ICON_POINTS: f32 = 24.0;
/// The label's distance below the circle and its pill's padding (points).
const LABEL_GAP_POINTS: f32 = 6.0;
const LABEL_PAD_POINTS: f32 = 8.0;
/// The bin's fill while the pointer is away from it (alpha of the pane's colour).
const BIN_IDLE_ALPHA: u8 = 200;

fn centre(globe: Rect) -> Pos2 {
    Pos2::new(globe.center().x, globe.top() + BIN_TOP_POINTS)
}

/// Whether `pointer` is over the bin of the globe at `globe`.
pub(in crate::app) fn over(globe: Rect, pointer: Option<Pos2>) -> bool {
    pointer.is_some_and(|at| at.distance(centre(globe)) <= BIN_REACH_POINTS)
}

/// Draws the bin over everything on the globe; `hot` while the pointer is over it.
pub(in crate::app) fn paint(ctx: &egui::Context, globe: Rect, hot: bool, label: &str) {
    let t = Tokens::get(ctx);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("globe_drop_bin"),
    ));
    let at = centre(globe);
    let (fill, ink) = if hot {
        (t.red, Color32::WHITE)
    } else {
        (t.pane.gamma_multiply_u8(BIN_IDLE_ALPHA), t.red)
    };
    let radius = if hot {
        BIN_RADIUS_POINTS * 1.2
    } else {
        BIN_RADIUS_POINTS
    };
    painter.circle(at, radius, fill, Stroke::new(1.5, t.red));
    let icon = Rect::from_center_size(at, egui::Vec2::splat(BIN_ICON_POINTS));
    icons::paint(&painter, icon, "delete", ink, ink);
    // The label on a pill of the pane's colour, readable over any map.
    let text = if hot { t.red } else { t.text };
    let galley = painter.layout_no_wrap(label.to_owned(), egui::FontId::proportional(12.0), text);
    let pill = Rect::from_center_size(
        Pos2::new(
            at.x,
            at.y + radius + LABEL_GAP_POINTS + galley.size().y / 2.0,
        ),
        galley.size() + egui::vec2(2.0 * LABEL_PAD_POINTS, LABEL_PAD_POINTS),
    );
    painter.rect_filled(pill, pill.height() / 2.0, t.pane);
    painter.galley(pill.center() - galley.size() / 2.0, galley, text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bin_is_at_the_top_middle_of_the_globe() {
        let globe = Rect::from_min_size(Pos2::new(100.0, 50.0), egui::vec2(800.0, 600.0));
        assert!(over(globe, Some(Pos2::new(500.0, 106.0))));
        assert!(over(globe, Some(Pos2::new(530.0, 120.0))));
        assert!(!over(globe, Some(Pos2::new(500.0, 400.0))));
        assert!(!over(globe, None));
    }
}
