//! One displayed view; tile generation and unrelated panels do not invalidate it.
use super::galleys::LabelGalleys;
use super::meshes::PreparedOverlay;
use super::place_memory::PlaceNameMemory;
use super::projected;
use eframe::egui::{self, Rect, Shape, emath::TSTransform};
use globecraft_core::held::Held;
use globecraft_core::{camera::Basis, language::Lang};
use globecraft_data::boundaries::BoundaryData;
use globecraft_data::settings::map_style::MapStyle;
use globecraft_render::overlays::{LabelSpace, LabelSpaceKey, OverlayWorker, PlacedLabels};
use std::sync::Arc;
use std::time::Instant;

pub(super) use globecraft_render::overlays::OverlayLayers;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct OverlayStyle {
    pub layers: OverlayLayers,
    pub map_scale: f32,
    pub lang: Lang,
    pub arrival: ArrivalFade,
    pub map_style: MapStyle,
}

/// How far each streamed layer has faded in since its data arrived, in
/// `ARRIVAL_FADE_STEPS` steps. Data that lands while the camera is already inside
/// its altitude band fades in over a short time instead of popping. Part of the
/// style, so the cached shapes rebuild once per step during a fade and never after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ArrivalFade {
    pub states: u8,
    pub states_big: u8,
    pub municipal: u8,
    /// Progress of the exchange of a new border set for the one before it: its lines
    /// fade in over the old ones, then the old ones fade out (so lines both sets share
    /// stay solid, and lines a new tile level adds or drops do not pop).
    pub exchange: u8,
}
pub(super) const ARRIVAL_FADE_STEPS: u8 = 16;
impl ArrivalFade {
    pub(super) const SETTLED: Self = Self {
        states: ARRIVAL_FADE_STEPS,
        states_big: ARRIVAL_FADE_STEPS,
        municipal: ARRIVAL_FADE_STEPS,
        exchange: ARRIVAL_FADE_STEPS,
    };
    pub(super) fn is_settled(self) -> bool {
        self == Self::SETTLED
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct OverlayView {
    pub basis: Basis,
    pub rect: Rect,
    pub altitude_km: f64,
    pub state_max_km: f64,
    pub grid_step_deg: Option<f64>,
    pub pixels_per_point: f32,
    /// Relief under the lines and names, when terrain is drawn.
    pub ground: Option<globecraft_render::overlays::OverlayGround>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct DrawKey {
    view: OverlayView,
    style: OverlayStyle,
}

/// What the remembered names were placed for: the geometry, the style, the room
/// taken, the place memory's revision and whether new names may come.
type RememberedKey = (
    Option<Held<globecraft_render::overlays::OverlayGeometry>>,
    OverlayStyle,
    LabelSpaceKey,
    u64,
    bool,
);

pub(in crate::app) struct OverlayCache {
    key: Option<DrawKey>,
    shapes: Vec<Shape>,
    /// Key the current `shapes` were drawn for; kept when a boundary patch
    /// replaces the dataset so the previous dataset can keep painting until
    /// the replacement geometry is ready.
    stale: Option<DrawKey>,
    geometry: Option<PreparedOverlay>,
    /// The border set being exchanged out, prepared with the same frame as `geometry`.
    fading_out: Option<PreparedOverlay>,
    requested: Option<(globecraft_render::overlays::OverlayView, Held<BoundaryData>)>,
    worker: OverlayWorker<PreparedOverlay>,
    galleys: LabelGalleys,
    /// The current shapes lack names that had no layout budget left.
    labels_pending: bool,
    /// The room the names of `shapes` take on screen.
    placed: PlacedLabels,
    /// The place names on screen and for a moment after they leave.
    place_memory: PlaceNameMemory,
    /// The room the remembered place names take before the places of interest are
    /// placed, for the current view, style and room already taken.
    remembered: PlacedLabels,
    remembered_key: Option<RememberedKey>,
    /// `prepare` decided `shapes` belong on screen this frame.
    show: bool,
    /// The room taken before these names when `shapes` were built.
    taken: LabelSpaceKey,
}

impl OverlayCache {
    /// The outgoing border set of the frame whose geometry `accept` received.
    pub(in crate::app) fn accept_fading_out(&mut self, prepared: Option<PreparedOverlay>) {
        if prepared.is_some() || self.fading_out.is_some() {
            self.key = None;
        }
        self.fading_out = prepared;
    }

    pub(in crate::app) fn accept(&mut self, prepared: PreparedOverlay) {
        let geometry = &prepared.geometry;
        if self
            .geometry
            .as_ref()
            .is_none_or(|old| !old.geometry.matches(geometry.view, &geometry.data))
        {
            self.key = None;
            self.geometry = Some(prepared);
        }
    }

    #[cfg(test)]
    pub(super) fn is_ready(&self, view: OverlayView, style: OverlayStyle) -> bool {
        self.key == Some(DrawKey { view, style })
    }
    pub(in crate::app) fn new(
        ctx: egui::Context,
        elevation: Option<Arc<globecraft_data::tiles::TileCache>>,
    ) -> Self {
        Self {
            key: None,
            stale: None,
            shapes: Vec::new(),
            geometry: None,
            fading_out: None,
            requested: None,
            galleys: LabelGalleys::default(),
            labels_pending: false,
            placed: PlacedLabels::default(),
            place_memory: PlaceNameMemory::default(),
            remembered: PlacedLabels::default(),
            remembered_key: None,
            show: false,
            taken: LabelSpaceKey::default(),
            worker: OverlayWorker::with_finish(
                {
                    let ctx = ctx.clone();
                    move || ctx.request_repaint()
                },
                elevation,
                move |geometry| PreparedOverlay::new(geometry, &ctx),
            )
            .expect("start overlay preparation"),
        }
    }

    /// egui recreated its font atlas: the kept label shapes point at glyphs that are
    /// gone, so the names are laid out again.
    pub(in crate::app) fn font_atlas_reset(&mut self) {
        self.galleys.clear();
        self.key = None;
        self.remembered_key = None;
    }

    pub(super) fn invalidate(&mut self) {
        self.key = None;
        self.stale = None;
        self.shapes = Vec::new();
        self.geometry = None;
        self.fading_out = None;
        self.requested = None;
        self.galleys.clear();
        self.placed.clear();
        self.remembered.clear();
        self.remembered_key = None;
        self.show = false;
    }

    /// The boundary dataset was replaced but the displayed camera, layers and
    /// fonts did not change. Drop nothing the eye can see: keep painting the
    /// previous dataset until the worker publishes geometry for the new one,
    /// so a detail swap never flashes the borders away first.
    pub(super) fn merge_boundaries(&mut self) {
        self.key = None;
        self.requested = None;
        // At rest no frame brings the outgoing set: the geometry on screen is it.
        if self.geometry.is_some() {
            self.fading_out = self.geometry.clone();
        }
    }

    /// Brings the shapes up to date for this view and decides whether they are shown;
    /// `paint` draws them. Split so the name layers placed after these names know
    /// their room before anything is painted.
    pub(super) fn prepare(
        &mut self,
        painter: &egui::Painter,
        view: OverlayView,
        boundaries: &Arc<BoundaryData>,
        style: OverlayStyle,
        taken: &LabelSpace,
    ) {
        let space = taken.key();
        if space != self.taken {
            // Same view, other room: lay the names out again.
            self.taken = space;
            self.key = None;
        }
        self.show = self.prepare_shapes(painter, view, boundaries, style, taken);
    }

    #[cfg(test)]
    pub(super) fn draw(
        &mut self,
        painter: &egui::Painter,
        view: OverlayView,
        boundaries: &Arc<BoundaryData>,
        style: OverlayStyle,
    ) {
        self.draw_with(painter, view, boundaries, style, &LabelSpace::default());
    }

    #[cfg(test)]
    pub(super) fn draw_with(
        &mut self,
        painter: &egui::Painter,
        view: OverlayView,
        boundaries: &Arc<BoundaryData>,
        style: OverlayStyle,
        taken: &LabelSpace,
    ) {
        self.prepare(painter, view, boundaries, style, taken);
        self.paint(painter);
    }

    /// The shapes `prepare` kept for this frame.
    pub(super) fn paint(&self, painter: &egui::Painter) {
        if self.show {
            painter.extend(self.shapes.iter().cloned());
        }
    }

    /// The room the names on screen take; empty when nothing is shown.
    pub(in crate::app) fn placed(&self) -> PlacedLabels {
        if self.show {
            self.placed.clone()
        } else {
            PlacedLabels::default()
        }
    }

    /// The room the place names already on screen take, for the places of interest
    /// to leave free before the other place names are placed. Only the user's own
    /// markers are taken into account, so a lower layer that arrived first cannot
    /// keep a remembered name hidden. With `include_new`, every place name on the
    /// view reserves its room (a jump that brought both layers in together).
    pub(super) fn remembered_placed(
        &mut self,
        painter: &egui::Painter,
        view: OverlayView,
        style: OverlayStyle,
        taken: &LabelSpace,
        include_new: bool,
    ) -> PlacedLabels {
        if !style.layers.labels {
            return PlacedLabels::default();
        }
        if !include_new && self.place_memory.is_empty() {
            self.remembered.clear();
            self.remembered_key = None;
            return PlacedLabels::default();
        }
        let projected_view = projected_view(view, style);
        let revision = self.place_memory.revision();
        let key = (
            self.geometry
                .as_ref()
                .map(|prepared| Held::of(&prepared.geometry)),
            style,
            taken.key(),
            revision,
            include_new,
        );
        if self.remembered_key.as_ref() == Some(&key) {
            return self.remembered.clone();
        }
        let rects = {
            let Self {
                geometry,
                galleys,
                place_memory,
                ..
            } = self;
            geometry
                .as_ref()
                .filter(|prepared| prepared.geometry.view == projected_view)
                .map_or_else(Vec::new, |prepared| {
                    projected::remembered_rects(
                        painter,
                        prepared,
                        galleys,
                        style,
                        taken,
                        place_memory,
                        include_new,
                    )
                })
        };
        self.remembered.replace(rects);
        self.remembered_key = Some(key);
        self.remembered.clone()
    }

    /// Returns whether `shapes` belong on screen.
    fn prepare_shapes(
        &mut self,
        painter: &egui::Painter,
        view: OverlayView,
        boundaries: &Arc<BoundaryData>,
        style: OverlayStyle,
        taken: &LabelSpace,
    ) -> bool {
        let current = DrawKey { view, style };
        if std::mem::take(&mut self.labels_pending) && self.key == Some(current) {
            // Same view and geometry: rebuild in place to add the remaining names.
            self.key = None;
        }
        if self.key != Some(current) {
            let geometry_view = projected_view(view, style);
            if let Some(completed) = self.worker.take_completed()
                && completed.geometry.view == geometry_view
            {
                self.geometry = Some(completed);
            }
            // The displayed frame's own geometry, moved and scaled with its picture
            // while a pane slides or the window is resized (user, 2026-11-20/21).
            let moved = self.geometry.as_ref().and_then(|prepared| {
                moved_between(prepared.geometry.view, geometry_view).map(|by| (prepared, by))
            });
            let this_view = moved.map(|(prepared, _)| prepared);
            let moved = moved.map_or(TSTransform::IDENTITY, |(_, by)| by);
            let current_data = this_view.is_some_and(|prepared| {
                prepared
                    .geometry
                    .matches(prepared.geometry.view, boundaries)
            });
            if let Some(prepared) = this_view {
                // Geometry for exactly this view. When it was projected from the
                // previous dataset (a patch arrived while the camera moved), paint it
                // anyway rather than a blank frame: it is a complete, consistent set of
                // lines, one patch old, and the replacement is requested below.
                #[cfg(feature = "profiling")]
                let _profile = globecraft_data::profiling::Span::new("ui.overlay_shapes");
                let outgoing = self
                    .fading_out
                    .as_ref()
                    .filter(|_| style.arrival.exchange < ARRIVAL_FADE_STEPS)
                    .filter(|old| old.geometry.view == prepared.geometry.view);
                let built = projected::build_prepared(
                    painter,
                    prepared,
                    outgoing,
                    &mut self.galleys,
                    style,
                    taken,
                    &self.place_memory,
                );
                self.shapes = built.shapes;
                let mut label_rects = built.label_rects;
                if moved != TSTransform::IDENTITY {
                    self.shapes
                        .iter_mut()
                        .for_each(|shape| shape.transform(moved));
                    label_rects
                        .iter_mut()
                        .for_each(|rect| *rect = moved.mul_rect(*rect));
                }
                self.placed.replace(label_rects);
                self.place_memory.finish(Instant::now(), built.drawn);
                if built.labels_pending {
                    // Rebuild next frame to lay out the names left over (cheap: the
                    // rest of the view is cached).
                    self.labels_pending = true;
                    painter.ctx().request_repaint();
                }
                self.stale = Some(current);
                if current_data {
                    self.key = Some(current);
                    return true;
                }
                self.key = None;
                let request = (geometry_view, Held::of(boundaries));
                if self.requested.as_ref() != Some(&request) {
                    self.worker.submit(geometry_view, boundaries.clone());
                    self.requested = Some(request);
                }
                // The worker wakes the window when the shapes are ready; this only
                // covers a job folded into a newer one (roadmap 14.6: an immediate
                // repaint here spun at the display rate while borders streamed in).
                painter
                    .ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100));
                return true;
            } else {
                let request = (geometry_view, Held::of(boundaries));
                if self.requested.as_ref() != Some(&request) {
                    self.worker.submit(geometry_view, boundaries.clone());
                    self.requested = Some(request);
                }
                // Hold the previous shapes while the worker prepares the
                // replacement, but only when they were projected for exactly this
                // camera; a moved camera must never paint geometry from another
                // view. Another layer set keeps them too: a layer turned on or off
                // blanked every border for a moment (user 2026-11-19).
                return self.stale.is_some_and(|stale| stale.view == current.view);
            }
        }
        // Never paint shapes projected for a different displayed camera or layer set.
        self.key == Some(current)
    }
}

/// How `to` lies on screen from `from` when it is the same view moved or scaled: the
/// same camera, its rectangle elsewhere or larger in the same proportions (a frame's
/// picture shown while the globe's size changes, `globe::shown_rect`).
fn moved_between(
    from: globecraft_render::overlays::OverlayView,
    to: globecraft_render::overlays::OverlayView,
) -> Option<TSTransform> {
    let same_camera = globecraft_render::overlays::OverlayView {
        rect: to.rect,
        ..from
    } == to;
    let (a, b) = (from.rect.size(), to.rect.size());
    let same_shape = a.y > 0.0 && (a.x * b.y - b.x * a.y).abs() <= 1e-3 * a.x * b.y;
    (same_camera && same_shape).then(|| {
        let scaling = b.y / a.y;
        TSTransform::new(to.rect.center() - from.rect.center() * scaling, scaling)
    })
}

fn projected_view(
    view: OverlayView,
    style: OverlayStyle,
) -> globecraft_render::overlays::OverlayView {
    globecraft_render::overlays::OverlayView {
        basis: view.basis,
        rect: view.rect,
        altitude_km: view.altitude_km,
        state_visible_max_km: view.state_max_km,
        grid_step_deg: view.grid_step_deg,
        layers: style.layers,
        dashes: globecraft_render::overlays::BorderDashes::of(&style.map_style),
        ground: view.ground,
    }
}

#[cfg(test)]
mod tests;
