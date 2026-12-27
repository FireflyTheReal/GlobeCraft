//! The layers the user added (Add Data): their tile streams and feature loads, kept in
//! step with `settings.user_layers`, and drawn over the imagery: web maps as one
//! projected image under the borders, features (points with names, lines and outlines)
//! over them.
use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, Vec2};
use globecraft_core::camera::Basis;
use globecraft_core::commands::DataCommand;
use globecraft_data::tiles::regional;
use globecraft_data::user_data::{
    FeatureSet, RasterSnapshot, RasterTiles, UserLayer, UserSource, VectorLayer,
};
use globecraft_render::overlays::{LabelSpace, LabelSpaceKey, PlacedLabels};
use std::collections::HashMap;
use std::sync::Arc;
mod arcgis;
mod legend;
pub(in crate::app) use legend::{LegendImage, legend_entries, legend_picture};
mod points;
pub(in crate::app) use points::{DEPTH_BANDS_KM, EARTHQUAKES_PRESET, depth_colour};

/// Point markers and their names (points).
const MARKER_POINTS: f32 = 4.0;
const LINE_POINTS: f32 = 2.0;
const LABEL_POINTS: f32 = 11.0;
/// The most names one layer writes in a view.
const MAX_NAMES: usize = 150;
const NAME_SEPARATION_POINTS: f32 = 70.0;
/// Free room kept around each marker and name, map points. Less than half the gap
/// between a marker and its name (4 points), so a name never touches its own marker.
const LABEL_PADDING_POINTS: f32 = 1.5;

enum Stream {
    Raster {
        tiles: RasterTiles,
        snapshot: Option<Arc<RasterSnapshot>>,
    },
    Vector(VectorLayer),
}

struct Loaded {
    source: UserSource,
    stream: Stream,
}

/// What a layer's feature shapes were built from.
#[derive(PartialEq)]
struct FeatureKey {
    id: u64,
    basis: Basis,
    rect: Rect,
    revision: u64,
    opacity: u32,
    color: [u8; 3],
    scale: u32,
    /// For layers with timed points: the scene minute and the window (bits).
    time: Option<(i64, Option<u64>)>,
}

#[derive(Default)]
pub(super) struct UserLayers {
    loaded: HashMap<u64, Loaded>,
    /// ArcGIS services being asked how they are drawn, to become layers.
    pub(super) arcgis: arcgis::Adding,
    /// The services' legends, for the Layers pane and the Legend.
    pub(super) legends: legend::Legends,
    /// The visible feature layers' lines and markers for the view.
    features: Option<BuiltFeatures>,
    /// Counts feature rebuilds.
    generation: u64,
    /// The room the markers take.
    markers: PlacedLabels,
    /// The point names, and the feature build and room they were placed for.
    names: Option<((u64, LabelSpaceKey), Vec<Shape>)>,
    /// The room the names take.
    placed: PlacedLabels,
}

/// A layer's state for the Layers pane.
pub(super) enum LayerStatus {
    Ready,
    Loading,
    Failed(String),
}

impl UserLayers {
    /// The point names are laid out again (fonts changed).
    pub(super) fn forget_names(&mut self) {
        self.names = None;
    }

    /// Starts, keeps or drops each layer's loading to match `layers`, and requests what
    /// the visible ones need for the view.
    pub(super) fn update(
        &mut self,
        ctx: &egui::Context,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        layers: &[UserLayer],
        view: globecraft_data::ViewQuery,
        earth: bool,
        scene_unix: f64,
    ) {
        let date = globecraft_data::user_data::day_before(scene_unix);
        let slot =
            globecraft_data::user_data::live_slot(scene_unix, globecraft_core::math::now_unix());
        self.loaded.retain(|id, loaded| {
            layers
                .iter()
                .any(|l| l.id == *id && l.source == loaded.source)
        });
        self.legends.retain(layers);
        for layer in layers {
            let loaded = self.loaded.entry(layer.id).or_insert_with(|| Loaded {
                source: layer.source.clone(),
                stream: match &layer.source {
                    UserSource::Tiles {
                        template,
                        min_zoom,
                        max_zoom,
                        tile_px,
                    } => Stream::Raster {
                        tiles: RasterTiles::new(template, *min_zoom, *max_zoom, *tile_px),
                        snapshot: None,
                    },
                    UserSource::Features {
                        location,
                        format,
                        refresh_minutes,
                        value_field,
                    } => Stream::Vector(VectorLayer::new(
                        location,
                        *format,
                        *refresh_minutes,
                        value_field.as_deref(),
                    )),
                },
            });
            if !layer.visible || !earth {
                continue;
            }
            let repaint = {
                let ctx = ctx.clone();
                move || ctx.request_repaint()
            };
            match &mut loaded.stream {
                Stream::Raster { tiles, snapshot } => {
                    // A live satellite's ten-minute picture, or the day before.
                    let live = matches!(
                        &loaded.source,
                        UserSource::Tiles { template, .. } if template.contains("{slot}")
                    );
                    tiles.set_date(if live { slot.clone() } else { date.clone() });
                    *snapshot = tiles.update(runtime, view, repaint);
                }
                Stream::Vector(vector) => vector.update(runtime, repaint),
            }
        }
    }

    pub(super) fn status(&self, id: u64) -> LayerStatus {
        let Some(loaded) = self.loaded.get(&id) else {
            return LayerStatus::Loading;
        };
        let (loading, error) = match &loaded.stream {
            Stream::Raster { tiles, .. } => (tiles.loading(), tiles.error()),
            Stream::Vector(vector) => (vector.loading(), vector.error()),
        };
        match (error, loading) {
            (Some(error), _) => LayerStatus::Failed(error),
            (None, true) => LayerStatus::Loading,
            (None, false) => LayerStatus::Ready,
        }
    }

    /// The area a feature layer covers: south, west, north, east.
    pub(super) fn bounds(&self, id: u64) -> Option<[f64; 4]> {
        match &self.loaded.get(&id)?.stream {
            Stream::Vector(vector) => vector.features()?.0.bounds,
            Stream::Raster { .. } => None,
        }
    }

    /// The visible web maps, bottom to top, as one picture's data and colouring
    /// (`screen_rasters`), while any shows.
    pub(super) fn raster_sample(
        &self,
        layers: &[UserLayer],
    ) -> Option<(
        globecraft_render::screen_raster::RasterData,
        globecraft_render::screen_raster::Sample,
    )> {
        let shown: Vec<(&UserLayer, Arc<RasterSnapshot>)> = layers
            .iter()
            .filter(|layer| layer.visible && layer.opacity > 0.0)
            .filter_map(|layer| match &self.loaded.get(&layer.id)?.stream {
                Stream::Raster {
                    snapshot: Some(snapshot),
                    ..
                } if !snapshot.is_empty() => Some((layer, Arc::clone(snapshot))),
                _ => None,
            })
            .collect();
        if shown.is_empty() {
            return None;
        }
        let data = shown.iter().fold(
            globecraft_render::screen_raster::RasterData::default(),
            |data, (layer, snapshot)| {
                data.hold(snapshot.clone())
                    .setting(layer.id)
                    .setting(layer.opacity.to_bits().into())
            },
        );
        let sample = globecraft_render::weather::user_raster_sample(
            shown
                .into_iter()
                .map(|(layer, snapshot)| (snapshot, layer.opacity))
                .collect(),
        );
        Some((data, sample))
    }

    /// The visible feature layers: lines, then points and their names.
    /// Lines, outlines and point markers of the visible feature layers. Markers are
    /// always drawn, so they take their room before any name is placed
    /// (`markers`); `prepare_names` places the points' names afterwards.
    pub(super) fn prepare_features(
        &mut self,
        painter: &egui::Painter,
        basis: &Basis,
        rect: Rect,
        layers: &[UserLayer],
        scale: f32,
        time: &FeatureTime,
    ) {
        let visible: Vec<(&UserLayer, Arc<FeatureSet>, FeatureKey)> = layers
            .iter()
            .filter(|l| l.visible && l.opacity > 0.0)
            .filter_map(|layer| {
                let Some(Loaded {
                    stream: Stream::Vector(vector),
                    ..
                }) = self.loaded.get(&layer.id)
                else {
                    return None;
                };
                let (features, revision) = vector.features()?;
                let key = FeatureKey {
                    id: layer.id,
                    basis: *basis,
                    rect,
                    revision,
                    opacity: layer.opacity.to_bits(),
                    color: layer.rgb(),
                    scale: scale.to_bits(),
                    time: features
                        .points
                        .iter()
                        .any(|p| p.time_ms.is_some())
                        .then(|| {
                            (
                                (time.time.now(time.wall) / 60.0).floor() as i64,
                                time.time.window_secs().map(f64::to_bits),
                            )
                        }),
                };
                Some((layer, features, key))
            })
            .collect();
        if self
            .features
            .as_ref()
            .is_some_and(|built| built.keys.iter().eq(visible.iter().map(|(_, _, key)| key)))
        {
            return;
        }
        let mut shapes = Vec::new();
        let mut markers = Vec::new();
        let mut named = Vec::new();
        let mut counts = Vec::new();
        let mut hits = Vec::new();
        let mut pulses = Vec::new();
        // Bottom layer first; names and hover are placed top layer first.
        for (layer, features, _) in &visible {
            let built = feature_geometry(painter, basis, rect, features, layer, scale, time);
            shapes.extend(built.shapes);
            markers.extend(built.markers);
            named.push(built.named);
            counts.extend(built.counts);
            pulses.extend(built.pulses);
            hits.push((features.clone(), built.hits));
        }
        named.reverse();
        hits.reverse();
        self.markers.replace(markers);
        self.generation += 1;
        self.features = Some(BuiltFeatures {
            keys: visible.into_iter().map(|(_, _, key)| key).collect(),
            shapes,
            counts,
            pulses,
            scale,
            hits,
            named,
            generation: self.generation,
        });
    }

    /// The room the markers of `prepare_features` take.
    pub(super) fn markers(&self) -> &PlacedLabels {
        &self.markers
    }

    /// Names of the points, where `taken` (place names and every marker) is free.
    pub(super) fn prepare_names(
        &mut self,
        painter: &egui::Painter,
        scale: f32,
        taken: &LabelSpace,
    ) {
        let Some(built) = &self.features else {
            self.names = None;
            self.placed.clear();
            return;
        };
        let key = (built.generation, taken.key());
        if self.names.as_ref().is_some_and(|(done, _)| *done == key) {
            return;
        }
        let font = crate::app::fonts::map_font(painter.ctx(), LABEL_POINTS * scale);
        let separation = NAME_SEPARATION_POINTS * scale;
        let padding = LABEL_PADDING_POINTS * scale;
        let mut placed = Vec::new();
        let mut texts = Vec::new();
        for layer in &built.named {
            let mut written: Vec<Pos2> = Vec::new();
            for point in layer {
                if written.len() >= MAX_NAMES
                    || written
                        .iter()
                        .any(|other| other.distance(point.at) < separation)
                {
                    continue;
                }
                let position = point.at + Vec2::new(point.offset, 0.0);
                let galley =
                    painter.layout_no_wrap(point.name.clone(), font.clone(), Color32::WHITE);
                let top_left = egui::Align2::LEFT_CENTER
                    .anchor_size(position, galley.size())
                    .min;
                let area = Rect::from_min_size(top_left, galley.size()).expand(padding);
                if !taken.is_free(area) || placed.iter().any(|other: &Rect| other.intersects(area))
                {
                    continue;
                }
                written.push(point.at);
                placed.push(area);
                let shadow =
                    painter.layout_no_wrap(point.name.clone(), font.clone(), Color32::BLACK);
                texts.push(Shape::Text(
                    egui::epaint::TextShape::new(
                        top_left + Vec2::splat(1.0),
                        shadow,
                        Color32::BLACK,
                    )
                    .with_opacity_factor(point.opacity),
                ));
                texts.push(Shape::Text(
                    egui::epaint::TextShape::new(top_left, galley, Color32::WHITE)
                        .with_opacity_factor(point.opacity),
                ));
            }
        }
        self.placed.replace(placed);
        self.names = Some((key, texts));
    }

    pub(super) fn paint_features(&self, painter: &egui::Painter) {
        if let Some(built) = &self.features {
            let now = painter.ctx().input(|i| i.time);
            points::paint_pulses(painter, &built.pulses, built.scale, now);
            painter.extend(built.shapes.iter().cloned());
            points::paint_counts(painter, &built.counts, built.scale);
        }
        if let Some((_, texts)) = &self.names {
            painter.extend(texts.iter().cloned());
        }
    }

    /// The room the point names drawn last take.
    pub(super) fn placed(&self) -> &PlacedLabels {
        &self.placed
    }

    /// The busiest cluster on screen, for the hover screenshot.
    #[cfg(test)]
    pub(super) fn busiest_cluster(&self) -> Option<Pos2> {
        let built = self.features.as_ref()?;
        built
            .hits
            .iter()
            .flat_map(|(_, hits)| hits)
            .max_by_key(|hit| hit.members.len())
            .map(|hit| hit.at)
    }

    /// A loaded feature layer's features, for its legend.
    pub(super) fn feature_set(&self, id: u64) -> Option<Arc<FeatureSet>> {
        match &self.loaded.get(&id)?.stream {
            Stream::Vector(vector) => Some(vector.features()?.0),
            Stream::Raster { .. } => None,
        }
    }

    /// The hover card of the point or cluster under the pointer, top layer first.
    pub(super) fn hover(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        lang: globecraft_core::language::Lang,
    ) {
        let (Some(pointer), Some(built)) = (painter.ctx().pointer_hover_pos(), &self.features)
        else {
            return;
        };
        if !rect.contains(pointer) {
            return;
        }
        for (features, hits) in &built.hits {
            if let Some(hit) = points::hit_at(hits, pointer, built.scale) {
                let text = points::hover_text(lang, features, hit);
                super::live_layers::hover_label(painter, rect, hit.at, &text, built.scale);
                return;
            }
        }
    }
}

/// The app's time and the real time, for timed points.
pub(super) struct FeatureTime {
    pub time: globecraft_core::time::AppTime,
    pub wall: f64,
}

/// The day/night line (F6): points around it, width, dashes and colour.
const DAY_NIGHT_SAMPLES: usize = 360;
const DAY_NIGHT_POINTS: f32 = 1.5;
const DAY_NIGHT_DASH_POINTS: f32 = 10.0;
const DAY_NIGHT_GAP_POINTS: f32 = 6.0;
const DAY_NIGHT_COLOUR: Color32 = Color32::from_rgba_premultiplied(230, 200, 120, 210);

/// A point on screen that has a name to place.
struct NamedPoint {
    at: Pos2,
    /// From the point to the start of its name, points.
    offset: f32,
    name: String,
    opacity: f32,
}

/// The visible feature layers, drawn for one view.
struct BuiltFeatures {
    keys: Vec<FeatureKey>,
    /// Lines, outlines and markers, bottom layer first.
    shapes: Vec<Shape>,
    /// Cluster badge counts, laid out when drawn.
    counts: Vec<(Pos2, String, f32)>,
    /// Markers of recent timed points, their rings drawn every frame.
    pulses: Vec<points::Pulse>,
    scale: f32,
    /// Each layer's features and what the pointer can find on it, top layer first.
    hits: Vec<(Arc<FeatureSet>, Vec<points::Hit>)>,
    /// Each layer's named points, top layer first.
    named: Vec<Vec<NamedPoint>>,
    /// Changes with every rebuild, so the names know to follow.
    generation: u64,
}

/// One layer's lines and markers, the room the markers take, the named points (most
/// important first), the cluster counts and what the pointer can find.
struct LayerGeometry {
    shapes: Vec<Shape>,
    markers: Vec<Rect>,
    named: Vec<NamedPoint>,
    counts: Vec<(Pos2, String, f32)>,
    hits: Vec<points::Hit>,
    pulses: Vec<points::Pulse>,
}

fn feature_geometry(
    painter: &egui::Painter,
    basis: &Basis,
    rect: Rect,
    features: &FeatureSet,
    layer: &UserLayer,
    scale: f32,
    time: &FeatureTime,
) -> LayerGeometry {
    let [r, g, b] = layer.rgb();
    let color = Color32::from_rgb(r, g, b).gamma_multiply(layer.opacity);
    let clip = rect.expand(globecraft_render::overlays::SEGMENT_CLIP_MARGIN_POINTS);
    let mut lines = Vec::new();
    for line in &features.lines {
        let mut run: Vec<Pos2> = Vec::new();
        let mut previous = None;
        for &(lat, lon) in line {
            let current =
                globecraft_render::overlays::project_unhidden(basis, rect, None, None, lat, lon);
            match previous
                .zip(current)
                .and_then(|(a, b)| globecraft_render::overlays::clip_segment([a, b], clip))
            {
                Some([a, b]) if run.last() == Some(&a) => run.push(b),
                Some([a, b]) => {
                    if run.len() >= 2 {
                        for part in super::live_layers::stroke_runs(&std::mem::take(&mut run)) {
                            lines.push(Shape::line(part, Stroke::new(LINE_POINTS * scale, color)));
                        }
                    }
                    run = vec![a, b];
                }
                None if run.len() >= 2 => {
                    for part in super::live_layers::stroke_runs(&std::mem::take(&mut run)) {
                        lines.push(Shape::line(part, Stroke::new(LINE_POINTS * scale, color)));
                    }
                }
                None => run.clear(),
            }
            previous = current;
        }
        if run.len() >= 2 {
            for part in super::live_layers::stroke_runs(&run) {
                lines.push(Shape::line(part, Stroke::new(LINE_POINTS * scale, color)));
            }
        }
    }
    let mut shapes = super::live_geometry::mesh_shapes(painter, lines);
    let points = points::layer_points(basis, rect, features, layer, scale, time);
    shapes.extend(super::live_geometry::mesh_shapes(painter, points.markers));
    LayerGeometry {
        shapes,
        markers: points.rooms,
        named: points.named,
        counts: points.counts,
        hits: points.hits,
        pulses: points.pulses,
    }
}

/// The highest altitude a fly to a layer's area ends at, and the lowest.
const ZOOM_TO_MAX_KM: f64 = 12_000.0;
const ZOOM_TO_MIN_KM: f64 = 2.0;

impl super::App {
    /// The line between day and night, while the sea's ice shows (F6): where the
    /// polar night begins over the caps. The sun's own place, so it follows the
    /// timeline.
    pub(super) fn paint_day_night_line(&self, painter: &egui::Painter, basis: &Basis, rect: Rect) {
        let shown = self
            .preset_layer(super::ui::topics::SEA_ICE)
            .is_some_and(|index| self.settings.user_layers[index].visible);
        if !shown || !self.explorer.on_earth() {
            return;
        }
        let (sun_lat, sun_lon) = globecraft_core::math::subsolar(self.scene_unix());
        let quarter_km = std::f64::consts::FRAC_PI_2 * globecraft_core::EARTH_RADIUS_KM;
        let points = (0..=DAY_NIGHT_SAMPLES).map(|i| {
            let bearing = i as f64 * 360.0 / DAY_NIGHT_SAMPLES as f64;
            let (lat, lon) =
                globecraft_core::math::destination(sun_lat, sun_lon, bearing, quarter_km);
            basis.project(basis.surface_position(lat, lon), rect)
        });
        let scale = self.settings.map_scale;
        let stroke = Stroke::new(DAY_NIGHT_POINTS * scale, DAY_NIGHT_COLOUR);
        let mut run: Vec<Pos2> = Vec::new();
        for point in points.chain(std::iter::once(None)) {
            match point {
                Some(at) => run.push(at),
                None => {
                    if run.len() > 1 {
                        painter.extend(Shape::dashed_line(
                            &run,
                            stroke,
                            DAY_NIGHT_DASH_POINTS * scale,
                            DAY_NIGHT_GAP_POINTS * scale,
                        ));
                    }
                    run.clear();
                }
            }
        }
    }

    /// Hands the regional terrain models' switches to the tile service; elevation
    /// tiles made with a model now left out (or without one now used) are made again.
    pub(super) fn apply_regional_terrain(&mut self) {
        let switches = self.settings.layers.regional_terrain_off;
        let surface = regional::set_surface(self.settings.layers.terrain_surface)
            | regional::set_seafloor(self.settings.layers.seafloor);
        let changed = regional::sources().fold(surface, |changed, source| {
            regional::set_on(source, switches.on(source)) | changed
        });
        if changed {
            self.tiles.cache.forget_elevation();
        }
    }

    /// Adds a layer on top of the user's layers; returns its id.
    pub(super) fn add_user_layer(&mut self, mut layer: UserLayer) -> u64 {
        layer.id = self
            .settings
            .user_layers
            .iter()
            .map(|l| l.id)
            .max()
            .map_or(1, |id| id + 1);
        let id = layer.id;
        self.settings.saved_sources.remember(&layer);
        self.settings.user_layers.push(layer);
        id
    }

    fn user_layer_index(&self, id: u64) -> Result<usize, String> {
        self.settings
            .user_layers
            .iter()
            .position(|layer| layer.id == id)
            .ok_or_else(|| format!("there is no user layer {id}"))
    }

    /// Where the user layer added from library source `code` is, if it was.
    pub(in crate::app) fn preset_layer(&self, code: &str) -> Option<usize> {
        self.settings
            .user_layers
            .iter()
            .position(|layer| layer.preset.as_deref() == Some(code))
    }

    /// The `data.*` commands and `ui.addData`.
    pub(super) fn run_user_data(
        &mut self,
        command: DataCommand,
    ) -> Result<serde_json::Value, String> {
        use globecraft_data::user_data::{FeatureFormat, is_url, presets, wms_template};
        use serde_json::json;
        Ok(match command {
            DataCommand::OpenAddData => {
                self.windows.add_data = Some(Default::default());
                json!({})
            }
            DataCommand::Atlas(p) => {
                let query = p.query.unwrap_or_default();
                self.windows.add_data = Some(super::ui::add_data::AddDataDialog::atlas(&query));
                json!({"query": query, "results": "shown in the Data Sources window, each with its terms"})
            }
            DataCommand::Services(p) => {
                use globecraft_data::user_data::services::CATALOGUES;
                let address = p.address.unwrap_or_default();
                // One of the listed by its name, too.
                let listed = CATALOGUES.iter().find(|(name, _)| {
                    !address.trim().is_empty()
                        && name.to_lowercase().contains(&address.trim().to_lowercase())
                });
                let address = listed.map_or(address, |(_, known)| (*known).to_owned());
                let words = p.query.unwrap_or_default();
                let dialog = super::ui::add_data::AddDataDialog::services(&address, &words);
                self.windows.add_data = Some(dialog);
                json!({"address": address, "query": words,
                       "results": "shown in the Data Sources window"})
            }
            DataCommand::Add(p) if p.kind.as_deref() == Some("arcgis") => {
                self.add_arcgis_layer(&p)?
            }
            DataCommand::Add(p) => {
                let layer = if let Some(code) = p.preset.as_deref() {
                    let preset = presets::find(code).ok_or_else(|| {
                        let codes: Vec<&str> = presets::PRESETS.iter().map(|p| p.code).collect();
                        format!("unknown preset; one of {}", codes.join(", "))
                    })?;
                    UserLayer {
                        id: 0,
                        name: self.lang.text(preset.name_key).to_owned(),
                        source: preset.source(),
                        visible: true,
                        opacity: preset.opacity,
                        attribution: preset.attribution.to_owned(),
                        color: preset.color.to_owned(),
                        preset: Some(preset.code.to_owned()),
                    }
                } else {
                    let url = p
                        .url
                        .as_deref()
                        .ok_or("give a preset, or a url and its kind")?;
                    // Files on this computer go through the Add Data window, which
                    // the user drives; commands only take web addresses.
                    if !is_url(url) {
                        return Err("url must start with https:// or http://".into());
                    }
                    let source = match p.kind.as_deref().unwrap_or("tiles") {
                        "tiles" => UserSource::Tiles {
                            template: url.to_owned(),
                            min_zoom: 0,
                            max_zoom: p.max_zoom.map_or(18, |z| z.min(22) as u8),
                            tile_px: 256,
                        },
                        "wms" => UserSource::Tiles {
                            template: wms_template(
                                url,
                                p.layers
                                    .as_deref()
                                    .ok_or("a WMS needs layers (names, comma-separated)")?,
                            ),
                            min_zoom: 0,
                            max_zoom: 18,
                            tile_px: 256,
                        },
                        "features" => UserSource::Features {
                            location: url.to_owned(),
                            format: p
                                .format
                                .as_deref()
                                .and_then(FeatureFormat::from_code)
                                .or_else(|| FeatureFormat::guess(url))
                                .ok_or("format must be geojson, gpx or csv")?,
                            refresh_minutes: p.refresh_minutes.map_or(0, |m| m.min(24 * 60) as u32),
                            value_field: p.size_by.clone(),
                        },
                        _ => return Err("kind must be tiles, wms, arcgis or features".into()),
                    };
                    UserLayer {
                        id: 0,
                        name: p.name.as_deref().unwrap_or(url).to_owned(),
                        source,
                        visible: true,
                        opacity: 1.0,
                        attribution: p.attribution.clone().unwrap_or_default(),
                        color: "#ffb000".into(),
                        preset: None,
                    }
                };
                let name = layer.name.clone();
                let id = self.add_user_layer(layer);
                json!({"id": id, "name": name})
            }
            DataCommand::Search(p) => {
                let words: Vec<String> = p
                    .query
                    .unwrap_or_default()
                    .split_whitespace()
                    .map(str::to_lowercase)
                    .collect();
                let results: Vec<serde_json::Value> = presets::PRESETS
                    .iter()
                    .filter_map(|preset| {
                        let name = self.lang.text(preset.name_key);
                        let help = self.lang.text(preset.help_key);
                        let category = self.lang.text(preset.category.label_key());
                        let haystack = format!(
                            "{} {name} {help} {category} {:?}",
                            preset.code, preset.category
                        )
                        .to_lowercase();
                        words
                            .iter()
                            .all(|word| haystack.contains(word.as_str()))
                            .then(|| {
                                json!({
                                    "preset": preset.code,
                                    "name": name,
                                    "description": help,
                                    "category": category,
                                    "licence": preset.licence,
                                    "commercial_use": preset.commercial_use,
                                    "added": self
                                        .settings
                                        .user_layers
                                        .iter()
                                        .any(|layer| layer.preset.as_deref() == Some(preset.code)),
                                })
                            })
                    })
                    .collect();
                json!({"results": results, "hint": "add one with data.add {\"preset\": …}"})
            }
            DataCommand::Remove(p) => {
                let index = self.user_layer_index(p.id)?;
                let layer = self.settings.user_layers.remove(index);
                json!({"removed": layer.id, "name": layer.name})
            }
            DataCommand::Source(p) => {
                let preset = presets::find(&p.preset).ok_or_else(|| {
                    let codes: Vec<&str> = presets::PRESETS.iter().map(|p| p.code).collect();
                    format!("unknown preset; one of {}", codes.join(", "))
                })?;
                match self.preset_layer(preset.code) {
                    Some(index) => {
                        let layer = &mut self.settings.user_layers[index];
                        layer.visible = p.visible.unwrap_or(!layer.visible);
                        json!({"id": layer.id, "visible": layer.visible})
                    }
                    None if p.visible == Some(false) => {
                        json!({"preset": preset.code, "visible": false})
                    }
                    None => self.run("data.add", json!({"preset": preset.code}))?,
                }
            }
            DataCommand::Terrain(p) => {
                let source = regional::sources()
                    .find(|source| source.code() == p.source)
                    .ok_or(
                        "source: one of the regional terrain models (see the command's schema)",
                    )?;
                let switches = &mut self.settings.layers.regional_terrain_off;
                let on = p.on.unwrap_or(!switches.on(source));
                switches.set(source, on);
                self.apply_regional_terrain();
                json!({"source": source.code(), "on": on})
            }
            DataCommand::Buildings(p) => {
                let models = &globecraft_data::building_models::SOURCES;
                let index = models
                    .iter()
                    .position(|source| source.code == p.source)
                    .ok_or(
                        "source: one of the national 3D building models (see the command's schema)",
                    )?;
                let switches = &mut self.settings.layers.building_models_off;
                let on = p.on.unwrap_or(!switches.on(index));
                switches.set(index, on);
                json!({"source": models[index].code, "on": on})
            }
            DataCommand::BuildingPhotos(p) => {
                let photos = &mut self.settings.layers.building_photos;
                *photos = p.on.unwrap_or(!*photos);
                json!({"on": *photos, "drawn": self.map_data.buildings.photographs()})
            }
            DataCommand::Show(p) => {
                let index = self.user_layer_index(p.id)?;
                let layer = &mut self.settings.user_layers[index];
                layer.visible = p.visible.unwrap_or(!layer.visible);
                json!({"id": layer.id, "visible": layer.visible})
            }
            DataCommand::Opacity(p) => {
                let index = self.user_layer_index(p.id)?;
                let layer = &mut self.settings.user_layers[index];
                layer.opacity = (p.opacity as f32).clamp(0.0, 1.0);
                json!({"id": layer.id, "opacity": layer.opacity})
            }
            DataCommand::Move(p) => {
                let index = self.user_layer_index(p.id)?;
                let up = p.direction.as_deref() != Some("down");
                let layers = &mut self.settings.user_layers;
                // Up is towards the top of the drawing order: the end of the list.
                let target = if up {
                    (index + 1).min(layers.len() - 1)
                } else {
                    index.saturating_sub(1)
                };
                layers.swap(index, target);
                json!({"id": layers[target].id, "position": target})
            }
            DataCommand::ZoomTo(p) => {
                let index = self.user_layer_index(p.id)?;
                let layer_id = self.settings.user_layers[index].id;
                let [south, west, north, east] = self
                    .user_layers
                    .bounds(layer_id)
                    .ok_or("only a loaded feature layer has an area to show")?;
                let lat = (south + north) / 2.0;
                let lon = (west + east) / 2.0;
                let span_km = (north - south).max((east - west) * lat.to_radians().cos()) * 111.0;
                let altitude_km = (span_km * 1.6).clamp(ZOOM_TO_MIN_KM, ZOOM_TO_MAX_KM);
                self.run(
                    "camera.flyTo",
                    json!({"lat": lat, "lon": lon, "altitude_km": altitude_km}),
                )?;
                json!({"lat": lat, "lon": lon, "altitude_km": altitude_km})
            }
        })
    }

    /// The user's layers, for the view description.
    pub(super) fn user_layers_json(&self) -> serde_json::Value {
        self.settings
            .user_layers
            .iter()
            .map(|layer| {
                serde_json::json!({
                    "id": layer.id,
                    "name": layer.name,
                    "visible": layer.visible,
                    "opacity": layer.opacity,
                })
            })
            .collect()
    }
}
