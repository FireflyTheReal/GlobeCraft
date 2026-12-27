//! A selected picture on the ground's handles (E5): drag inside it to move it, a corner
//! to make it larger or smaller keeping its shape, the round handle above it to turn
//! it. Each step runs `places.transformOverlay`; stretching one corner alone is Edit
//! Path Points. A press on any shown picture selects it; dragged onto the bin, it is
//! removed.
use super::App;
use eframe::egui::{self, Color32, Painter, Pos2, Rect, Stroke};
use globecraft_core::camera::Basis;
use globecraft_core::placemark::{GroundOverlay, PlaceItem};
use globecraft_render::overlays::Ground;
use serde_json::json;

/// A handle is pressed within this distance (points).
const HANDLE_HIT_RADIUS_POINTS: f32 = 10.0;
/// The turning handle stands this far beyond the middle of the picture's top edge.
const ROTATE_HANDLE_OFFSET_POINTS: f32 = 28.0;
/// A corner's and the turning handle's drawn size (points).
const HANDLE_SIZE_POINTS: f32 = 5.0;
/// The smallest a drag makes a picture, against its size when the drag began.
const MIN_DRAG_SCALE: f64 = 0.01;
const HANDLE_COLOUR: Color32 = Color32::from_rgb(255, 196, 0);

/// What a drag on a picture does, with what it began from.
pub(super) enum OverlayDrag {
    /// The centre follows the pointer, kept where it was against the pressed ground.
    Move {
        press: (f64, f64),
        centre: (f64, f64),
    },
    /// Larger or smaller with the pointer's distance from the centre (km at the start).
    Scale { start_km: f64, applied: f64 },
    /// Turned with the pointer's direction from the centre (degrees at the start).
    Rotate { start_deg: f64, applied_deg: f64 },
}

/// The selected picture's handles on screen.
struct Handles {
    corners: [Pos2; 4],
    top_middle: Pos2,
    rotate: Pos2,
}

impl Handles {
    fn inside(&self, at: Pos2) -> bool {
        // Crossings of a ray to the right with the outline.
        let mut inside = false;
        for i in 0..4 {
            let (a, b) = (self.corners[i], self.corners[(i + 1) % 4]);
            if (a.y > at.y) != (b.y > at.y) && at.x < a.x + (at.y - a.y) / (b.y - a.y) * (b.x - a.x)
            {
                inside = !inside;
            }
        }
        inside
    }
}

impl App {
    /// The selected picture, unless its corners are being stretched in the ruler.
    fn selected_overlay(&self) -> Option<(u64, &GroundOverlay)> {
        let id = self
            .places
            .selection
            .filter(|id| self.places.editing != Some(*id))?;
        match &self.places.items.find(id)?.item {
            PlaceItem::Overlay(overlay) => Some((id, overlay)),
            _ => None,
        }
    }

    fn overlay_handles(
        &self,
        overlay: &GroundOverlay,
        basis: &Basis,
        rect: Rect,
        ground: Option<&dyn Ground>,
    ) -> Option<Handles> {
        let on_screen = |(lat, lon): (f64, f64)| {
            basis.project(
                globecraft_render::overlays::ground_position(basis, ground, lat, lon),
                rect,
            )
        };
        let [a, b, c, d] = overlay.corners.map(on_screen);
        let corners = [a?, b?, c?, d?];
        let centre = on_screen(overlay.centre())?;
        let top_middle = corners[2].lerp(corners[3], 0.5);
        let outward = (top_middle - centre).normalized();
        let outward = if outward.is_finite() {
            outward
        } else {
            -egui::Vec2::Y
        };
        Some(Handles {
            corners,
            top_middle,
            rotate: top_middle + outward * ROTATE_HANDLE_OFFSET_POINTS,
        })
    }

    /// The selected picture's outline and handles.
    pub(super) fn draw_overlay_handles(
        &self,
        painter: &Painter,
        basis: &Basis,
        rect: Rect,
        ground: Option<&dyn Ground>,
    ) {
        let Some(handles) = self
            .selected_overlay()
            .and_then(|(_, overlay)| self.overlay_handles(overlay, basis, rect, ground))
        else {
            return;
        };
        let stroke = Stroke::new(1.5, HANDLE_COLOUR);
        let mut outline = handles.corners.to_vec();
        outline.push(handles.corners[0]);
        painter.add(egui::Shape::line(outline, stroke));
        painter.line_segment([handles.top_middle, handles.rotate], stroke);
        for corner in handles.corners {
            painter.rect_filled(
                Rect::from_center_size(corner, egui::Vec2::splat(2.0 * HANDLE_SIZE_POINTS)),
                1.0,
                HANDLE_COLOUR,
            );
        }
        painter.circle(
            handles.rotate,
            HANDLE_SIZE_POINTS + 1.0,
            HANDLE_COLOUR,
            Stroke::new(1.0, Color32::BLACK),
        );
    }

    /// The shown picture on top at `at`, but one whose corners are being stretched.
    pub(super) fn overlay_at(
        &self,
        basis: &Basis,
        rect: Rect,
        ground: Option<&dyn Ground>,
        at: Pos2,
    ) -> Option<u64> {
        self.places
            .items
            .overlays_on(self.explorer.active)
            .filter(|(id, _)| self.places.editing != Some(*id))
            .filter(|(_, overlay)| {
                self.overlay_handles(overlay, basis, rect, ground)
                    .is_some_and(|handles| handles.inside(at))
            })
            .map(|(id, _)| id)
            .last()
    }

    /// Whether a drag on a picture holds the pointer this frame (the globe then neither
    /// pans nor adds ruler points). A press on a picture selects it and moves it; on the
    /// selected one's corners or turning handle it scales or turns it. Let go over the
    /// bin (`drop_bin`), a moved picture goes back where the drag began and is removed
    /// (`places.remove`), so Undo brings it back there.
    pub(super) fn drag_overlay(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        rect: Rect,
        aspect: f64,
    ) -> bool {
        if self.flat_earth.open {
            self.places.overlay_drag = None;
            return false;
        }
        let basis = self.frame.renderer.picking_basis(self.view_basis(aspect));
        let source = self.ground_source();
        let heights = source.heights();
        let ground = heights.as_ref().map(|heights| heights as &dyn Ground);
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let pick = |at: Pos2| source.pick(&basis, rect, at);
        let near = |a: Pos2, b: Pos2| a.distance(b) <= HANDLE_HIT_RADIUS_POINTS;
        // What the selected picture's handles do at a point.
        let handles = self
            .selected_overlay()
            .and_then(|(_, overlay)| self.overlay_handles(overlay, &basis, rect, ground));
        let what = |at: Pos2| -> Option<egui::CursorIcon> {
            let handles = handles.as_ref()?;
            if near(handles.rotate, at) {
                Some(egui::CursorIcon::Alias)
            } else if handles.corners.iter().any(|corner| near(*corner, at)) {
                Some(egui::CursorIcon::ResizeNwSe)
            } else {
                handles.inside(at).then_some(egui::CursorIcon::Grab)
            }
        };
        let hovered = pointer.filter(|p| response.hovered() && rect.contains(*p));
        if ui.input(|i| i.pointer.primary_pressed())
            && response.is_pointer_button_down_on()
            && let Some(press) = pointer.filter(|p| rect.contains(*p))
            && let Some((id, cursor)) = what(press)
                .map(|cursor| (self.places.selection, cursor))
                .or_else(|| {
                    self.overlay_at(&basis, rect, ground, press)
                        .map(|id| (Some(id), egui::CursorIcon::Grab))
                })
            && let Some(id) = id
            && let Some(PlaceItem::Overlay(overlay)) =
                self.places.items.find(id).map(|node| &node.item)
            && let Some(at) = pick(press)
        {
            let (x, y) = overlay.offset_km(at.0, at.1);
            let drag = match cursor {
                egui::CursorIcon::Alias => OverlayDrag::Rotate {
                    start_deg: y.atan2(x).to_degrees(),
                    applied_deg: 0.0,
                },
                egui::CursorIcon::ResizeNwSe => OverlayDrag::Scale {
                    start_km: x.hypot(y).max(f64::EPSILON),
                    applied: 1.0,
                },
                _ => OverlayDrag::Move {
                    press: at,
                    centre: overlay.centre(),
                },
            };
            self.places.selection = Some(id);
            self.places.overlay_drag = Some(drag);
            self.motion.fly = None;
        }
        let overlay = self.selected_overlay().map(|(_, overlay)| overlay.clone());
        let Some(drag) = &mut self.places.overlay_drag else {
            if let Some(cursor) = hovered.and_then(|at| {
                what(at).or_else(|| {
                    self.overlay_at(&basis, rect, ground, at)
                        .map(|_| egui::CursorIcon::Grab)
                })
            }) {
                ui.output_mut(|o| o.cursor_icon = cursor);
            }
            return false;
        };
        let Some(overlay) = overlay else {
            self.places.overlay_drag = None;
            return false;
        };
        let moving = matches!(drag, OverlayDrag::Move { .. });
        let dragged = response.dragged_by(egui::PointerButton::Primary);
        let in_bin = moving && dragged && super::globe::drop_bin::over(rect, pointer);
        let picked = pointer
            .filter(|p| dragged && !in_bin && rect.contains(*p))
            .and_then(pick);
        let step = picked.map(|(lat, lon)| {
            let (x, y) = overlay.offset_km(lat, lon);
            match drag {
                OverlayDrag::Move { press, centre } => {
                    let east = (lon - press.1 + 180.0).rem_euclid(360.0) - 180.0;
                    json!({"lat": centre.0 + lat - press.0, "lon": centre.1 + east})
                }
                OverlayDrag::Scale { start_km, applied } => {
                    let wanted = (x.hypot(y) / *start_km).max(MIN_DRAG_SCALE);
                    let step = wanted / *applied;
                    *applied = wanted;
                    json!({"scale": step})
                }
                OverlayDrag::Rotate {
                    start_deg,
                    applied_deg,
                } => {
                    let wanted = y.atan2(x).to_degrees() - *start_deg;
                    let step = wanted - *applied_deg;
                    *applied_deg = wanted;
                    json!({"rotate_deg": step})
                }
            }
        });
        let (cursor, start) = match drag {
            OverlayDrag::Move { centre, .. } => (egui::CursorIcon::Grabbing, Some(*centre)),
            OverlayDrag::Scale { .. } => (egui::CursorIcon::ResizeNwSe, None),
            OverlayDrag::Rotate { .. } => (egui::CursorIcon::Alias, None),
        };
        if let Some(step) = step {
            self.run_reporting("places.transformOverlay", step);
        }
        ui.output_mut(|o| o.cursor_icon = cursor);
        if moving && dragged {
            super::globe::drop_bin::paint(
                ui.ctx(),
                rect,
                in_bin,
                self.lang.text("globe-drop-delete"),
            );
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            if let Some((lat, lon)) = start
                && response.drag_stopped_by(egui::PointerButton::Primary)
                && super::globe::drop_bin::over(rect, pointer)
            {
                self.run_reporting("places.transformOverlay", json!({"lat": lat, "lon": lon}));
                self.run_reporting("places.remove", serde_json::Value::Null);
            }
            self.places.overlay_drag = None;
        }
        true
    }

    /// The selected picture's corners and turning handle on the globe drawn in `rect`.
    #[cfg(test)]
    pub(super) fn overlay_handle_points(&self, rect: Rect) -> Option<([Pos2; 4], Pos2)> {
        let aspect = f64::from(rect.width() / rect.height());
        let basis = self.frame.renderer.picking_basis(self.view_basis(aspect));
        let (_, overlay) = self.selected_overlay()?;
        let source = self.ground_source();
        let heights = source.heights();
        let ground = heights.as_ref().map(|heights| heights as &dyn Ground);
        self.overlay_handles(overlay, &basis, rect, ground)
            .map(|handles| (handles.corners, handles.rotate))
    }
}
