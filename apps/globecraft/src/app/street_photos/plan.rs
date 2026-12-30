//! The small plan in the large view's corner (`globecraft_render::street_plan`): where one
//! stands and looks, the roads with photos in blue; a click on it goes there.
use super::ROAD_COLOUR;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use globecraft_core::held::Held;
use globecraft_data::buildings::BuildingTile;
use globecraft_data::street_photos::Photo;
use globecraft_data::street_photos::coverage::{Coverage, Network};
use globecraft_render::street_plan::{PlanFrame, StreetPlan, street_plan};
use std::sync::Arc;

/// The plan's size, and its distance from the photo's corner (points).
const SIZE: Vec2 = Vec2::new(210.0, 160.0);
const CORNER_POINTS: f32 = 10.0;
/// In a view smaller than this many plans it has no room.
const LEAST_VIEWS: f32 = 2.4;
/// Metres from its middle to its nearer edge.
const REACH_M: f32 = 110.0;
/// The view's cone: its length (points) and half its angle (degrees).
const CONE_POINTS: f32 = 30.0;
const CONE_HALF_DEG: f32 = 32.0;
const GROUND: Color32 = Color32::from_rgb(38, 44, 52);
const ROAD: Color32 = Color32::from_rgb(112, 120, 132);
const HOUSE: Color32 = Color32::from_rgb(84, 92, 104);

/// What a plan was made for.
#[derive(PartialEq)]
struct Made {
    photo: Arc<str>,
    network: Option<Held<Network>>,
    houses: usize,
}

/// The plan, made again when the photo or what is around it changes.
#[derive(Default)]
pub(super) struct Plan {
    made: Option<Made>,
    plan: StreetPlan,
}

impl Plan {
    /// Draws the plan in the corner of the photo in `rect`, one looking `bearing_deg`;
    /// the place clicked on it.
    pub(super) fn show(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        photo: &Photo,
        bearing_deg: Option<f64>,
        coverage: &Coverage,
        houses: &[Arc<BuildingTile>],
    ) -> Option<(f64, f64)> {
        if rect.width() < LEAST_VIEWS * SIZE.x || rect.height() < LEAST_VIEWS * SIZE.y {
            return None;
        }
        let made = Made {
            photo: photo.id.clone(),
            network: coverage.network().as_ref().map(Held::of),
            houses: houses.len(),
        };
        if self.made.as_ref() != Some(&made) {
            let reach = REACH_M * SIZE.x / SIZE.y;
            self.plan = street_plan((photo.lat, photo.lon), reach, coverage, houses);
            self.made = Some(made);
        }
        let plan = &self.plan;
        // Without its roads there is nothing to read from it.
        if plan.roads.is_empty() {
            return None;
        }
        let corner = rect.right_bottom() - Vec2::splat(CORNER_POINTS);
        let place = Rect::from_min_max(corner - SIZE, corner);
        let response = ui
            .interact(place, ui.id().with("street-plan"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let painter = ui.painter_at(place);
        painter.rect_filled(place, 6.0, GROUND.gamma_multiply(0.94));
        let scale = SIZE.y / 2.0 / REACH_M;
        let middle = place.center();
        let on_screen = |at: &Pos2| middle + at.to_vec2() * scale;
        let line = |points: &[Pos2], stroke: Stroke| {
            painter.add(Shape::line(points.iter().map(on_screen).collect(), stroke));
        };
        for house in &plan.houses {
            let ring = house.iter().map(on_screen).collect();
            painter.add(Shape::closed_line(ring, Stroke::new(1.0, HOUSE)));
        }
        for road in &plan.roads {
            line(
                &road.points,
                Stroke::new((road.width_m * scale).max(1.5), ROAD),
            );
        }
        for (road, round) in &plan.covered {
            let opacity = if *round { 1.0 } else { 0.6 };
            line(road, Stroke::new(2.0, ROAD_COLOUR.gamma_multiply(opacity)));
        }
        if let Some(bearing_deg) = bearing_deg {
            let toward = |aside: f32| {
                let angle = (bearing_deg as f32 + aside).to_radians();
                middle + Vec2::new(angle.sin(), -angle.cos()) * CONE_POINTS
            };
            let cone = [
                middle,
                toward(-CONE_HALF_DEG),
                toward(0.0),
                toward(CONE_HALF_DEG),
            ];
            painter.add(Shape::convex_polygon(
                cone.to_vec(),
                Color32::from_white_alpha(90),
                Stroke::NONE,
            ));
        }
        painter.circle(middle, 5.0, ROAD_COLOUR, Stroke::new(2.0, Color32::WHITE));
        let edge = Stroke::new(
            1.0,
            Color32::from_white_alpha(if response.hovered() { 150 } else { 60 }),
        );
        painter.rect_stroke(place, 6.0, edge, egui::StrokeKind::Inside);
        let clicked = response
            .clicked()
            .then(|| response.interact_pointer_pos())??;
        let there = plan.meant(((clicked - middle) / scale).to_pos2())?;
        Some(PlanFrame::at((photo.lat, photo.lon)).place(there))
    }
}
