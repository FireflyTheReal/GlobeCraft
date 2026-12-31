//! Placemarks dragged on the globe: a press on a shown placemark selects it, and a drag
//! moves it over the ground (`places.move`) until the button is let go; let go over the
//! bin (`drop_bin`), it goes back where the drag began and is removed (`places.remove`),
//! so Undo brings it back there. A click on a path or polygon selects it with its
//! points to edit; a click on nothing clears the selection; Backspace or Delete over a
//! placemark, picture or path removes it.
use super::App;
use eframe::egui::{self, Key, Pos2, Rect};
use globecraft_core::camera::Basis;
use serde_json::{Value, json};

/// A placemark is pressed within this distance of its dot (points).
const PLACE_HIT_RADIUS_POINTS: f32 = 10.0;
/// A path is clicked within this distance of its line (points).
const PATH_HIT_RADIUS_POINTS: f32 = 8.0;
/// Pieces each leg of a path is cut into to follow its great circle on screen.
const PATH_HIT_PIECES: usize = 16;

/// The distance from `at` to the segment from `a` to `b`.
fn segment_distance(a: Pos2, b: Pos2, at: Pos2) -> f32 {
    let along = b - a;
    let t = ((at - a).dot(along) / along.length_sq().max(f32::EPSILON)).clamp(0.0, 1.0);
    at.distance(a + along * t)
}

/// Whether `at` is inside the outline `corners` (crossings of a ray to the right).
fn inside(corners: &[Pos2], at: Pos2) -> bool {
    let mut inside = false;
    for (i, &a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        if (a.y > at.y) != (b.y > at.y) && at.x < a.x + (at.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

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
        if self.flat_earth.open {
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
            } else if let Some((id, _)) = self.places.dragging
                && self.places.items.find(id).is_some_and(|node| {
                    matches!(&node.item, globecraft_core::placemark::PlaceItem::Marker(pm)
                        if (pm.lat, pm.lon) != from)
                })
            {
                // A move Undo can take back.
                let steps = self.measure.paths.undo_steps();
                self.places.moved(id, from, steps, false);
            }
            let photo = (self.places.dragging.filter(|_| response.clicked()))
                .and_then(|(id, _)| self.places.items.find(id))
                .is_some_and(|node| {
                    matches!(&node.item, globecraft_core::placemark::PlaceItem::Marker(pm)
                        if pm.photo.is_some())
                });
            self.places.dragging = None;
            if photo {
                self.run_reporting("places.photo", Value::Null);
            }
        }
        true
    }

    /// The shown placemark whose dot is nearest `at`, within the hit radius.
    fn placemark_at(&self, basis: &Basis, rect: Rect, at: Pos2) -> Option<u64> {
        let source = self.ground_source();
        let heights = source.heights();
        let ground = heights
            .as_ref()
            .map(|heights| heights as &dyn globecraft_render::overlays::Ground);
        let wall = globecraft_core::math::now_unix();
        self.places
            .items
            .markers_on(self.explorer.active)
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

    /// The shown path or polygon at `at`: near its line, or inside a polygon; the one
    /// drawn last first. Not the place whose points are being edited.
    fn path_at(&self, basis: &Basis, rect: Rect, at: Pos2) -> Option<u64> {
        let source = self.ground_source();
        let heights = source.heights();
        let ground = heights
            .as_ref()
            .map(|heights| heights as &dyn globecraft_render::overlays::Ground);
        let on_screen = |(lat, lon): (f64, f64)| {
            basis.project(
                globecraft_render::overlays::ground_position(basis, ground, lat, lon),
                rect,
            )
        };
        self.places
            .items
            .paths_on(self.explorer.active)
            .filter(|(id, _)| self.places.editing != Some(*id))
            .filter(|(_, path)| {
                let points = &path.points;
                let legs = if path.closed {
                    points.len()
                } else {
                    points.len().saturating_sub(1)
                };
                let near_line = (0..legs).any(|leg| {
                    let (a, b) = (points[leg], points[(leg + 1) % points.len()]);
                    let line: Vec<Option<Pos2>> =
                        globecraft_core::math::great_circle(a, b, PATH_HIT_PIECES)
                            .into_iter()
                            .map(|p| on_screen(globecraft_core::math::v3_to_ll(p)))
                            .collect();
                    line.windows(2).any(|piece| match piece {
                        [Some(a), Some(b)] => {
                            segment_distance(*a, *b, at) <= PATH_HIT_RADIUS_POINTS
                        }
                        _ => false,
                    })
                });
                near_line
                    || path.is_polygon()
                        && points
                            .iter()
                            .map(|&p| on_screen(p))
                            .collect::<Option<Vec<_>>>()
                            .is_some_and(|corners| inside(&corners, at))
                        && !path.holes.iter().any(|hole| {
                            let corners: Option<Vec<_>> =
                                hole.iter().map(|&p| on_screen(p)).collect();
                            corners.is_some_and(|corners| inside(&corners, at))
                        })
            })
            .map(|(id, _)| id)
            .last()
    }

    /// A click on the globe at `at` for the places: a path or polygon there is selected
    /// with its points to edit; on nothing of the places, the selection is cleared.
    /// Whether the click picked a path.
    pub(super) fn click_places(&mut self, rect: Rect, aspect: f64, at: Pos2) -> bool {
        let basis = self.frame.renderer.picking_basis(self.view_basis(aspect));
        if let Some(id) = self.path_at(&basis, rect, at) {
            if self.places.editing.is_some() {
                self.run_reporting("places.editPoints", Value::Null);
            }
            self.places.selection = Some(id);
            self.run_reporting("places.editPoints", Value::Null);
            return true;
        }
        if !self.measure.on {
            self.places.selection = None;
        }
        false
    }

    /// Backspace or Delete with the pointer over a shown placemark, picture on the
    /// ground or path removes it (`places.remove`; Undo brings it back).
    pub(super) fn delete_hovered_place(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        rect: Rect,
        aspect: f64,
    ) {
        let Some(at) = response.hover_pos().filter(|p| rect.contains(*p)) else {
            return;
        };
        if ui.egui_wants_keyboard_input()
            || !ui.input(|i| i.key_pressed(Key::Backspace) || i.key_pressed(Key::Delete))
            || self.flat_earth.open
        {
            return;
        }
        let basis = self.frame.renderer.picking_basis(self.view_basis(aspect));
        let source = self.ground_source();
        let heights = source.heights();
        let ground = heights
            .as_ref()
            .map(|heights| heights as &dyn globecraft_render::overlays::Ground);
        let Some(id) = self
            .placemark_at(&basis, rect, at)
            .or_else(|| self.overlay_at(&basis, rect, ground, at))
            .or_else(|| self.path_at(&basis, rect, at))
        else {
            return;
        };
        ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, Key::Backspace)
                || i.consume_key(egui::Modifiers::NONE, Key::Delete)
        });
        self.places.selection = Some(id);
        self.run_reporting("places.remove", Value::Null);
    }
}
