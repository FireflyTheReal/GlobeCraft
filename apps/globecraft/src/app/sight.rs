//! Line of sight and viewshed (E8). The line of sight runs along the ruler's first
//! line, from its first point to its last: green where that ground is seen from an eye
//! over the first point, red where it is hidden. The viewshed tints what an eye over a
//! placemark sees, green, and what it does not, red, out to a radius; it is swept on
//! a CPU worker from the elevation it asks for, and again as more arrives.
use super::App;
use eframe::egui::{self, Color32, Painter, Rect, Stroke};
use globecraft_core::camera::Basis;
use globecraft_core::commands::params::{LineOfSight, ViewshedParams};
use globecraft_core::placemark::PlaceItem;
use globecraft_render::overlays::Ground;
use globecraft_render::screen_raster::{RasterData, Sample};
use globecraft_render::sight::Viewshed;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The eye's height over the ground unless asked otherwise (metres).
const DEFAULT_EYE_M: f64 = 2.0;
const MAX_EYE_M: f64 = 10_000.0;
/// A viewshed's reach unless asked otherwise, and its limits (kilometres).
const DEFAULT_RADIUS_KM: f64 = 20.0;
const MIN_RADIUS_KM: f64 = 0.5;
const MAX_RADIUS_KM: f64 = 100.0;
/// A viewshed is swept again at most this often while elevation arrives.
const VIEWSHED_RESWEEP: Duration = Duration::from_millis(700);
/// Points along a line of sight.
const SIGHT_SAMPLES: usize = 400;
const SEEN_COLOUR: Color32 = Color32::from_rgb(60, 220, 90);
/// Darker than the ruler's own red, which it is drawn over.
const HIDDEN_COLOUR: Color32 = Color32::from_rgb(140, 0, 30);
const SIGHT_EDGE: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 160);
const SIGHT_WIDTH_POINTS: f32 = 5.0;
const SIGHT_EDGE_POINTS: f32 = 1.5;

/// A placemark's viewshed being shown.
pub(super) struct ViewshedState {
    observer: u64,
    eye_m: f64,
    radius_km: f64,
    shown: Option<Arc<Viewshed>>,
    /// Where, and with which elevation and how many building tiles, the last sweep
    /// began.
    swept: Option<(f64, f64, u64, usize)>,
    started: Option<Instant>,
    arrived: Arc<Mutex<Option<Arc<Viewshed>>>>,
    running: bool,
    /// What the status last said: `Some(true)` still refining as heights arrive,
    /// `Some(false)` done; `None` before the first sweep.
    told: Option<bool>,
}

impl App {
    /// The building tiles shown: they block sight.
    fn building_tiles(&self) -> Vec<Arc<globecraft_data::buildings::BuildingTile>> {
        self.map_data
            .buildings
            .current
            .as_ref()
            .map_or_else(Vec::new, |snapshot| snapshot.tiles.clone())
    }

    /// The observer placemark's place, or `None` when it is gone.
    fn observer(&self, id: u64) -> Option<(f64, f64)> {
        match &self.places.items.find(id)?.item {
            PlaceItem::Marker(pm) => Some((pm.lat, pm.lon)),
            _ => None,
        }
    }

    /// Sweeps the viewshed again when its placemark moved or elevation arrived.
    pub(super) fn update_viewshed(&mut self, ctx: &egui::Context) {
        let Some(state) = &self.places.viewshed else {
            return;
        };
        let Some((lat, lon)) = self.observer(state.observer) else {
            self.places.viewshed = None;
            return;
        };
        let generation = self.tiles.cache.elevation_generation();
        let downloading = self.tiles.cache.inflight() > 0;
        let buildings = self.building_tiles();
        let cache = self.tiles.cache.clone();
        let Some(state) = &mut self.places.viewshed else {
            return;
        };
        if let Some(swept) = state
            .arrived
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            state.running = false;
            state.shown = Some(swept);
        }
        let Some(state) = &mut self.places.viewshed else {
            return;
        };
        // The status, the first time and while it says refining: refining while
        // heights may still arrive (a sweep runs, or tiles are on their way).
        let refining = state.running
            || state
                .swept
                .is_some_and(|(_, _, swept, _)| swept != generation)
            || downloading;
        if let Some(shown) = &state.shown
            && state.told != Some(false)
        {
            let share = (shown.seen_share() * 100.0).round();
            self.status = self.lang.format(
                if refining {
                    "sight-viewshed-refining-status"
                } else {
                    "sight-viewshed-status"
                },
                &[("share", share.into()), ("radius", state.radius_km.into())],
            );
            state.told = Some(refining);
            if refining {
                ctx.request_repaint_after(VIEWSHED_RESWEEP);
            }
        }
        let due = state
            .started
            .is_none_or(|at| at.elapsed() >= VIEWSHED_RESWEEP);
        if state.running || state.swept == Some((lat, lon, generation, buildings.len())) {
            return;
        }
        if !due {
            ctx.request_repaint_after(VIEWSHED_RESWEEP);
            return;
        }
        state.swept = Some((lat, lon, generation, buildings.len()));
        state.started = Some(Instant::now());
        state.running = true;
        let (eye_m, radius_km, arrived) = (state.eye_m, state.radius_km, state.arrived.clone());
        let ctx = ctx.clone();
        globecraft_render::sight::sweep_in_background(
            (lat, lon),
            eye_m,
            radius_km,
            cache,
            buildings,
            move |swept| {
                *arrived
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Arc::new(swept));
                ctx.request_repaint();
            },
        );
    }

    /// The viewshed's tint as a screen picture's data and sample.
    pub(super) fn viewshed_sample(&self) -> Option<(RasterData, Sample)> {
        let shown = self.places.viewshed.as_ref()?.shown.clone()?;
        Some((
            RasterData::default().hold(shown.clone()),
            globecraft_render::sight::viewshed_sample(shown),
        ))
    }

    /// `places.viewshed`: what an eye over the named or selected placemark sees; run
    /// again without settings, it is put away.
    pub(super) fn toggle_viewshed(&mut self, p: ViewshedParams) -> Result<Value, String> {
        let node = match p.name.as_deref().filter(|name| !name.is_empty()) {
            Some(name) => self.places.items.find_by_name(name),
            None => self
                .places
                .selection
                .and_then(|id| self.places.items.find(id)),
        };
        let Some(observer) = node
            .filter(|node| matches!(node.item, PlaceItem::Marker(_)))
            .map(|node| node.id())
        else {
            return Err("select a placemark in Places first".into());
        };
        let same = self
            .places
            .viewshed
            .as_ref()
            .is_some_and(|state| state.observer == observer);
        if same && p.eye_m.is_none() && p.radius_km.is_none() {
            self.places.viewshed = None;
            return Ok(json!({"viewshed": false}));
        }
        let eye_m = p.eye_m.unwrap_or(DEFAULT_EYE_M);
        let radius_km = p.radius_km.unwrap_or(DEFAULT_RADIUS_KM);
        if !(0.0..=MAX_EYE_M).contains(&eye_m) {
            return Err(format!("eye_m must be 0 to {MAX_EYE_M}"));
        }
        if !(MIN_RADIUS_KM..=MAX_RADIUS_KM).contains(&radius_km) {
            return Err(format!(
                "radius_km must be {MIN_RADIUS_KM} to {MAX_RADIUS_KM}"
            ));
        }
        self.places.viewshed = Some(ViewshedState {
            observer,
            eye_m,
            radius_km,
            shown: None,
            swept: None,
            started: None,
            arrived: Arc::default(),
            running: false,
            told: None,
        });
        Ok(json!({"viewshed": true, "eye_m": eye_m, "radius_km": radius_km}))
    }

    pub(super) fn viewshed_of(&self, id: u64) -> bool {
        self.places
            .viewshed
            .as_ref()
            .is_some_and(|state| state.observer == id)
    }

    /// The ruler's first line from its first point to its last, if it has two.
    fn sight_ends(&self) -> Option<((f64, f64), (f64, f64))> {
        let line = self.measure.paths.paths().next()?;
        Some((*line.first()?, *line.last()?)).filter(|(a, b)| a != b)
    }

    /// The line of sight's points with whether each is seen.
    /// (Read by the screenshot test too.)
    pub(super) fn sight_line(&self) -> Option<Vec<((f64, f64), bool)>> {
        let eye_m = self.measure.sight?;
        let (from, to) = self.sight_ends()?;
        let length_m = globecraft_core::math::haversine_km(from, to) * 1000.0;
        let zoom =
            globecraft_render::sight::elevation_zoom(length_m / SIGHT_SAMPLES as f64, from.0);
        let cache = &self.tiles.cache;
        let buildings = self.building_tiles();
        let buildings = buildings.as_slice();
        Some(globecraft_render::sight::line_of_sight(
            from,
            to,
            eye_m,
            SIGHT_SAMPLES,
            &|lat, lon| {
                globecraft_render::sight::with_buildings(
                    cache.elevation_m(lat, lon, zoom),
                    buildings,
                    lat,
                    lon,
                )
            },
        ))
    }

    /// `ruler.lineOfSight`: switches the line of sight along the ruler's first line.
    pub(super) fn toggle_line_of_sight(&mut self, p: LineOfSight) -> Result<Value, String> {
        if self.measure.sight.is_some() && p.eye_m.is_none() {
            self.measure.sight = None;
            return Ok(json!({"line_of_sight": false}));
        }
        let eye_m = p.eye_m.unwrap_or(DEFAULT_EYE_M);
        if !(0.0..=MAX_EYE_M).contains(&eye_m) {
            return Err(format!("eye_m must be 0 to {MAX_EYE_M}"));
        }
        self.measure.sight = Some(eye_m);
        let seen = self
            .sight_line()
            .and_then(|line| line.last().map(|(_, seen)| *seen));
        Ok(json!({"line_of_sight": true, "eye_m": eye_m, "end_seen": seen}))
    }

    /// The line of sight over the ruler's line, green where seen and red where hidden.
    pub(super) fn draw_line_of_sight(
        &self,
        painter: &Painter,
        basis: &Basis,
        rect: Rect,
        ground: Option<&dyn Ground>,
    ) {
        let (Some(line), Some((from, _))) = (self.sight_line(), self.sight_ends()) else {
            return;
        };
        let on_screen = |(lat, lon): (f64, f64)| {
            basis.project(
                globecraft_render::overlays::ground_position(basis, ground, lat, lon),
                rect,
            )
        };
        let mut previous = on_screen(from);
        for (point, seen) in line {
            let here = on_screen(point);
            if let (Some(a), Some(b)) = (previous, here) {
                let colour = if seen { SEEN_COLOUR } else { HIDDEN_COLOUR };
                painter.line_segment(
                    [a, b],
                    Stroke::new(SIGHT_WIDTH_POINTS + 2.0 * SIGHT_EDGE_POINTS, SIGHT_EDGE),
                );
                painter.line_segment([a, b], Stroke::new(SIGHT_WIDTH_POINTS, colour));
            }
            previous = here;
        }
    }
}
