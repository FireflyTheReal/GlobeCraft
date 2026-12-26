use super::App;
use eframe::egui::{self, Align2, Color32, Rect, Stroke, Vec2};
use globecraft_core::camera::Basis;
use globecraft_core::layers::MapLayer;
use globecraft_data::boundaries::BoundarySnapshot;
#[cfg(test)]
mod benchmarks;
mod cache;
mod galleys;
mod meshes;
mod place_memory;
mod projected;
pub(super) use cache::OverlayCache;
use cache::{ARRIVAL_FADE_STEPS, ArrivalFade, OverlayLayers, OverlayStyle, OverlayView};
use globecraft_data::boundaries::BoundaryData;
pub(super) use meshes::PreparedOverlay;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// One frame's camera and overlay style, shared by the border names and the layers
/// that place their names around them.
#[derive(Clone, Copy)]
pub(super) struct OverlayFrame {
    view: OverlayView,
    style: OverlayStyle,
}

/// How long a streamed boundary layer takes to fade in once its data arrives.
const ARRIVAL_FADE: Duration = Duration::from_millis(600);
/// How long a new border set takes to replace the one before it (fade in, then the
/// old set's leftover lines fade out).
const EXCHANGE_FADE: Duration = Duration::from_millis(500);

/// When each streamed boundary layer last went from empty to loaded.
#[derive(Default)]
pub(super) struct LayerArrivals {
    states: Option<Instant>,
    states_big: Option<Instant>,
    municipal: Option<Instant>,
    /// The border set shown before the current one, and when it was replaced: a new
    /// tile level adds and drops lines (coarser OpenMapTiles levels leave out short
    /// borders), which popped in and out without this exchange.
    exchanged: Option<(Arc<BoundaryData>, Instant)>,
}
impl LayerArrivals {
    fn observe(&mut self, old: &BoundaryData, new: &BoundaryData, now: Instant) {
        let arrived = |old: bool, new: bool| old && !new;
        let states = |data: &BoundaryData| data.osm_borders.state.is_empty();
        let states_big = |data: &BoundaryData| data.osm_borders.state_big.is_empty();
        if arrived(states(old), states(new)) {
            self.states = Some(now);
        }
        if arrived(states_big(old), states_big(new)) {
            self.states_big = Some(now);
        }
        let municipal = |data: &BoundaryData| data.osm_borders.municipal.is_empty();
        if arrived(municipal(old), municipal(new)) {
            self.municipal = Some(now);
        }
        let lines = |data: &BoundaryData| {
            let osm = &data.osm_borders;
            !(osm.country.is_empty() && osm.state.is_empty() && osm.state_big.is_empty())
        };
        if lines(old) && !Arc::ptr_eq(&old.osm_borders, &new.osm_borders) {
            self.exchanged = Some((Arc::new(old.clone()), now));
        }
    }
    /// The border set fading out, while it does.
    pub(super) fn fading_out(&mut self, now: Instant) -> Option<Arc<BoundaryData>> {
        if self
            .exchanged
            .as_ref()
            .is_some_and(|(_, at)| now.duration_since(*at) >= EXCHANGE_FADE)
        {
            self.exchanged = None;
        }
        self.exchanged.as_ref().map(|(data, _)| data.clone())
    }
    fn fade(&self, now: Instant) -> ArrivalFade {
        let step = |arrived: Option<Instant>| {
            arrived.map_or(ARRIVAL_FADE_STEPS, |at| {
                let progress = now.duration_since(at).as_secs_f32() / ARRIVAL_FADE.as_secs_f32();
                (progress.min(1.0) * f32::from(ARRIVAL_FADE_STEPS)).round() as u8
            })
        };
        let exchange = self
            .exchanged
            .as_ref()
            .map_or(ARRIVAL_FADE_STEPS, |(_, at)| {
                let progress = now.duration_since(*at).as_secs_f32() / EXCHANGE_FADE.as_secs_f32();
                (progress.min(1.0) * f32::from(ARRIVAL_FADE_STEPS)).round() as u8
            });
        ArrivalFade {
            states: step(self.states),
            states_big: step(self.states_big),
            municipal: step(self.municipal),
            exchange,
        }
    }
}

impl App {
    pub(super) fn invalidate_font_layout(&mut self) {
        self.borders.overlay_cache.invalidate();
        self.forget_laid_out_text();
    }

    /// Drops every text laid out against the font atlas outside the border cache: after
    /// the atlas is rebuilt their glyphs point at others. Only the border names were
    /// laid out again before; point names and ship, satellite and aircraft labels
    /// showed wrong glyphs (audit 2026-12-01).
    pub(super) fn forget_laid_out_text(&mut self) {
        self.user_layers.forget_names();
        self.live.aircraft_overlay.invalidate_text();
        self.live.world_shapes = super::live_layers::WorldShapes::default();
        self.map_data.roads.invalidate_text();
        self.map_data.transport_shapes.invalidate();
        self.map_data.poi_shapes.invalidate();
    }
    pub(super) fn overlay_layers(&self) -> globecraft_render::overlays::OverlayLayers {
        OverlayLayers {
            countries: self.layer(MapLayer::CountryBorders),
            states: self.layer(MapLayer::StateBorders),
            cities: self.layer(MapLayer::MunicipalBorders),
            labels: self.layer(MapLayer::PlaceLabels),
            sun: self.layer(MapLayer::Sunlight).then(|| {
                let interval = globecraft_render::view::SCENE_TIME_UPDATE_INTERVAL_SECS;
                let time = (self.scene_unix() / interval).floor() * interval;
                self.subsolar(time)
            }),
            coastlines: self.layer(MapLayer::Coastlines),
        }
    }

    pub(super) fn merge_snapshot(&mut self, snapshot: BoundarySnapshot) {
        self.borders
            .arrivals
            .observe(&self.borders.source, &snapshot.data, Instant::now());
        self.borders.source = snapshot.data;
        self.borders.shown = self.with_place_names();
        if let Err(error) = self.search.local.update_shared(snapshot.names) {
            self.status = format!("Local prefix index failed: {error}");
        }
        // Data-only change: hold the previous overlay on screen until the
        // replacement is prepared instead of flashing the borders away.
        self.borders.overlay_cache.merge_boundaries();
    }

    /// The loader's boundaries with the close-up place names on show.
    fn with_place_names(&mut self) -> Arc<BoundaryData> {
        let places = self.borders.place_names.shared_snapshot();
        self.borders.place_names_shown = places.clone();
        match places {
            Some(places) => Arc::new(self.borders.source.with_place_names(Some(&places))),
            None => self.borders.source.clone(),
        }
    }

    /// Rebuilds the drawn boundaries when the close-up place names change.
    pub(super) fn refresh_place_names(&mut self) {
        let current = self.borders.place_names.shared_snapshot();
        let unchanged = match (&current, &self.borders.place_names_shown) {
            (Some(current), Some(shown)) => Arc::ptr_eq(current, shown),
            (None, None) => true,
            _ => false,
        };
        if !unchanged {
            self.borders.shown = self.with_place_names();
            self.borders.overlay_cache.merge_boundaries();
        }
    }

    /// The camera, layers, style and fades the border and place-name pass uses this
    /// frame. Built once so the places of interest and the names agree on it.
    pub(super) fn overlay_frame(
        &self,
        painter: &egui::Painter,
        basis: &Basis,
        rect: Rect,
        altitude_km: f64,
    ) -> OverlayFrame {
        let arrival = self.borders.arrivals.fade(Instant::now());
        OverlayFrame {
            view: OverlayView {
                basis: *basis,
                rect,
                altitude_km,
                state_max_km: self.settings.state_max_altitude_km,
                grid_step_deg: if self.layer(MapLayer::GridLabels) {
                    self.frame.renderer.displayed_grid_step()
                } else {
                    None
                },
                pixels_per_point: painter.ctx().pixels_per_point(),
                ground: self.frame.renderer.displayed_ground(self.overlay_ground()),
            },
            style: OverlayStyle {
                layers: self.overlay_layers(),
                map_scale: self.settings.map_scale,
                lang: self.lang,
                arrival,
                map_style: self.settings.map_style,
            },
        }
    }

    /// The room the place names already on screen take, before the places of
    /// interest place theirs. `frame` must be the one `prepare_overlays` will use.
    /// With `include_new`, every place name on the view reserves its room, not only
    /// the names remembered from earlier frames.
    pub(super) fn reserve_place_names(
        &mut self,
        painter: &egui::Painter,
        frame: OverlayFrame,
        taken: &globecraft_render::overlays::LabelSpace,
        include_new: bool,
    ) -> globecraft_render::overlays::PlacedLabels {
        self.borders.overlay_cache.remembered_placed(
            painter,
            frame.view,
            frame.style,
            taken,
            include_new,
        )
    }

    /// Brings the borders and place names up to date for the displayed view, before
    /// the other name layers place theirs around these names.
    pub(super) fn prepare_overlays(
        &mut self,
        painter: &egui::Painter,
        frame: OverlayFrame,
        taken: &globecraft_render::overlays::LabelSpace,
    ) {
        if !frame.style.arrival.is_settled() {
            painter.ctx().request_repaint();
        }
        meshes::BorderWidths::of(&frame.style.map_style).publish(painter.ctx());
        self.borders.overlay_cache.prepare(
            painter,
            frame.view,
            &self.borders.shown,
            frame.style,
            taken,
        );
    }

    /// Paints what `prepare_overlays` prepared, then the ruler and placemarks.
    pub(super) fn draw_overlays(&mut self, painter: &egui::Painter, basis: &Basis, rect: Rect) {
        self.borders.overlay_cache.paint(painter);
        let ms = self.settings.map_scale;
        // The ruler and placemarks sit on the relief, where they are picked.
        let source = self.ground_source();
        let heights = source.heights();
        let ground = heights
            .as_ref()
            .map(|heights| heights as &dyn globecraft_render::overlays::Ground);
        let visibility = globecraft_render::overlays::TerrainVisibility::new(basis, ground);
        let on_ground = |lat: f64, lon: f64| {
            globecraft_render::overlays::ground_position(basis, ground, lat, lon)
        };
        // Paths and polygons kept as places, under the ruler.
        let earth = self.explorer.on_earth();
        if earth {
            self.draw_place_paths(painter, basis, rect, ground);
            self.draw_overlay_handles(painter, basis, rect, ground);
        }
        // ruler
        let stroke = Stroke::new(2.5_f32, Color32::from_rgb(255, 80, 80));
        for leg in globecraft_render::overlays::ruler::project_ruler(
            basis,
            rect,
            &self.measure.paths,
            ground,
        ) {
            for segment in leg.segments {
                painter.line_segment(segment, stroke);
            }
            if let Some(mid) = leg.label_position {
                let txt = self.settings.ruler_unit.format_with_angle(
                    leg.distance_km * self.world_scale(),
                    leg.angle_degrees,
                    self.distance_units(),
                    self.lang,
                );
                painter.text(
                    mid + Vec2::new(1.0, 1.0),
                    Align2::CENTER_BOTTOM,
                    &txt,
                    crate::app::fonts::map_font(painter.ctx(), 13.0 * ms),
                    Color32::BLACK,
                );
                painter.text(
                    mid,
                    Align2::CENTER_BOTTOM,
                    &txt,
                    crate::app::fonts::map_font(painter.ctx(), 13.0 * ms),
                    Color32::WHITE,
                );
            }
        }
        self.draw_line_of_sight(painter, basis, rect, ground);
        for p in self.measure.paths.points() {
            if let Some(s) = basis.project(on_ground(p.0, p.1), rect) {
                painter.circle_filled(s, 4.0, Color32::WHITE);
                painter.circle_stroke(s, 4.0, Stroke::new(1.5_f32, Color32::from_rgb(255, 80, 80)));
            }
        }
        // The point of the elevation profile under the pointer.
        if let Some((lat, lon)) = self.measure.profile_hover
            && let Some(s) = basis.project(on_ground(lat, lon), rect)
        {
            painter.circle_filled(s, 5.0 * ms, Color32::from_rgb(255, 230, 120));
            painter.circle_stroke(s, 5.0 * ms, Stroke::new(1.5_f32, Color32::BLACK));
        }
        // placemarks; one with a time (KML TimeStamp or TimeSpan) on the timeline
        // then only.
        let wall = globecraft_core::math::now_unix();
        // The user's places are on the Earth.
        for pm in (self.places.items.markers(true)).filter(|_| earth) {
            if pm
                .time
                .is_some_and(|when| !self.time.shows_place(when, wall))
            {
                continue;
            }
            if visibility
                .as_ref()
                .is_some_and(|visibility| !visibility.visible(pm.lat, pm.lon))
            {
                continue;
            }
            if let Some(s) = basis.project(on_ground(pm.lat, pm.lon), rect)
                && rect.contains(s)
            {
                painter.circle_filled(s, 6.0, Color32::from_rgb(255, 200, 0));
                painter.circle_stroke(s, 6.0, Stroke::new(1.5_f32, Color32::BLACK));
                let tp = s + Vec2::new(9.0, -9.0);
                painter.text(
                    tp + Vec2::new(1.0, 1.0),
                    Align2::LEFT_BOTTOM,
                    &pm.name,
                    crate::app::fonts::map_font(painter.ctx(), 13.0 * ms),
                    Color32::BLACK,
                );
                painter.text(
                    tp,
                    Align2::LEFT_BOTTOM,
                    &pm.name,
                    crate::app::fonts::map_font(painter.ctx(), 13.0 * ms),
                    Color32::WHITE,
                );
            }
        }
    }
}
