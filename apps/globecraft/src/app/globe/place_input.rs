//! Placemarks dragged on the globe: a press on a shown placemark selects it, and a drag
//! moves it over the ground (`places.move`) until the button is let go; let go over the
//! bin (`drop_bin`), it goes back where the drag began and is removed (`places.remove`),
//! so Undo brings it back there.
use super::App;
use eframe::egui::{self, Pos2, Rect};
use serde_json::json;

/// A placemark is pressed within this distance of its dot (points).
const PLACE_HIT_RADIUS_POINTS: f32 = 10.0;

impl App {
    /// Whether a placemark drag holds the pointer this frame (the globe then neither
    /// pans nor adds ruler points).
    pub(super) fn drag_placemark(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        rect: Rect,
        aspect: f64,
    ) -> bool {
        if !self.explorer.on_earth() {
            self.places.dragging = None;
            return false;
        }
        let basis = self.frame.renderer.picking_basis(self.view_basis(aspect));
        let pointer = ui.input(|i| i.pointer.interact_pos());
        if ui.input(|i| i.pointer.primary_pressed())
            && response.is_pointer_button_down_on()
            && let Some(press) = pointer.filter(|p| rect.contains(*p))
        {
            self.places.dragging =
                self.placemark_at(&basis, rect, press).and_then(|id| {
                    match self.places.items.find(id).map(|node| &node.item) {
                        Some(globecraft_core::placemark::PlaceItem::Marker(pm)) => {
                            Some((id, (pm.lat, pm.lon)))
                        }
                        _ => None,
                    }
                });
            if let Some((id, _)) = self.places.dragging {
                self.places.selection = Some(id);
                self.motion.fly = None;
            }
        }
        let Some((_, from)) = self.places.dragging else {
            if pointer
                .filter(|p| response.hovered() && rect.contains(*p))
                .and_then(|p| self.placemark_at(&basis, rect, p))
                .is_some()
            {
                ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::Grab);
            }
            return false;
        };
        let moved = response.dragged_by(egui::PointerButton::Primary);
        let in_bin = moved && super::drop_bin::over(rect, pointer);
        let picked = pointer
            .filter(|p| moved && !in_bin && rect.contains(*p))
            .and_then(|p| self.ground_source().pick(&basis, rect, p));
        if let Some((lat, lon)) = picked {
            self.run_reporting("places.move", json!({"lat": lat, "lon": lon}));
        }
        ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::Grabbing);
        if moved {
            super::drop_bin::paint(ui.ctx(), rect, in_bin, self.lang.text("globe-drop-delete"));
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            if response.drag_stopped_by(egui::PointerButton::Primary)
                && super::drop_bin::over(rect, pointer)
            {
                let (lat, lon) = from;
                self.run_reporting("places.move", json!({"lat": lat, "lon": lon}));
                self.run_reporting("places.remove", serde_json::Value::Null);
            }
            self.places.dragging = None;
        }
        true
    }

    /// The shown placemark whose dot is nearest `at`, within the hit radius.
    fn placemark_at(
        &self,
        basis: &globecraft_core::camera::Basis,
        rect: Rect,
        at: Pos2,
    ) -> Option<u64> {
        let source = self.ground_source();
        let heights = source.heights();
        let ground = heights
            .as_ref()
            .map(|heights| heights as &dyn globecraft_render::overlays::Ground);
        let wall = globecraft_core::math::now_unix();
        self.places
            .items
            .marker_nodes(true)
            .filter(|(_, pm)| pm.time.is_none_or(|when| self.time.shows_place(when, wall)))
            .filter_map(|(id, pm)| {
                let screen = basis.project(
                    globecraft_render::overlays::ground_position(basis, ground, pm.lat, pm.lon),
                    rect,
                )?;
                let distance = screen.distance(at);
                (rect.contains(screen) && distance <= PLACE_HIT_RADIUS_POINTS)
                    .then_some((id, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }
}
