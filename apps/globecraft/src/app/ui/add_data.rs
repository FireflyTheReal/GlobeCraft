//! The Add Data window (roadmap 2.1–2.3): the library of checked sources, a form for a
//! web map (XYZ or WMTS REST tiles, a WMS with its layer list, or a PMTiles or MBTiles
//! archive of images), and a form for
//! points and lines (GeoJSON, GPX, CSV, Shapefile, GeoPackage) from a file or a URL. Each form can fetch a
//! sample first ("Test") so a broken address shows before it becomes a layer.
use crate::app::App;
use eframe::egui;
use globecraft_core::language::Lang;
use globecraft_data::user_data::{
    ArchiveInfo, FeatureFormat, MBTILES_PREFIX, PMTILES_PREFIX, UserLayer, UserSource, WmsLayer,
    is_url, wms_template,
};
use std::sync::{Arc, Mutex};

/// The dialog's height: the same for every tab.
const DIALOG_HEIGHT_POINTS: f32 = 520.0;
/// The KML row under the page.
const KML_ROW_HEIGHT_POINTS: f32 = 40.0;
/// The level a web map's test tile is fetched at.
const TEST_ZOOM: u8 = 2;
const DEFAULT_COLOR: egui::Color32 = egui::Color32::from_rgb(255, 176, 0);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    /// Every source, with a switch each (`data_sources`).
    #[default]
    Sources,
    /// The search of ArcGIS Living Atlas (`atlas`).
    Atlas,
    /// Open services and data portals by their address (`services_page`).
    Services,
    /// The keys of the services that need one.
    Keys,
    WebMap,
    Features,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum WebKind {
    #[default]
    Xyz,
    Wms,
    /// A PMTiles archive on the web or an MBTiles file.
    Archive,
}

/// The template an archive's address or path names: a `.pmtiles` file on the web or
/// on this computer, or an `.mbtiles` file on this computer.
pub(in crate::app) fn archive_template(location: &str) -> Option<String> {
    let location = location.trim();
    // A web address may carry a query; a file's name is taken whole.
    let path = if is_url(location) {
        location.split(['?', '#']).next().unwrap_or(location)
    } else {
        location
    };
    let extension = |name: &str| path.to_ascii_lowercase().ends_with(name);
    if extension(".pmtiles") {
        Some(format!("{PMTILES_PREFIX}{location}"))
    } else if !is_url(location) && extension(".mbtiles") {
        Some(format!("{MBTILES_PREFIX}{location}"))
    } else {
        None
    }
}

/// Where a background request leaves its answer.
type Slot<T> = Arc<Mutex<Option<Result<T, String>>>>;

/// A background request and, once it answered, its result.
pub(super) struct Pending<T> {
    slot: Option<Slot<T>>,
    pub(super) result: Option<Result<T, String>>,
}

impl<T> Default for Pending<T> {
    fn default() -> Self {
        Self {
            slot: None,
            result: None,
        }
    }
}

impl<T: Send + 'static> Pending<T> {
    pub(super) fn start(
        &mut self,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        ctx: &egui::Context,
        work: impl Future<Output = Result<T, String>> + Send + 'static,
    ) {
        let slot = Arc::new(Mutex::new(None));
        self.slot = Some(slot.clone());
        self.result = None;
        let ctx = ctx.clone();
        runtime.spawn(async move {
            let result = work.await;
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(result);
            }
            ctx.request_repaint();
        });
    }
    /// Takes the answer when it has come.
    pub(super) fn poll(&mut self) {
        let done = self
            .slot
            .as_ref()
            .and_then(|slot| slot.lock().ok().and_then(|mut s| s.take()));
        if let Some(result) = done {
            self.result = Some(result);
            self.slot = None;
        }
    }
}

impl<T> Pending<T> {
    pub(super) fn running(&self) -> bool {
        self.slot.is_some()
    }
    fn clear(&mut self) {
        *self = Self::default();
    }
}

pub(in crate::app) struct AddDataDialog {
    tab: Tab,
    atlas: super::atlas::AtlasSearch,
    services: super::services_page::ServiceSearch,
    web_kind: WebKind,
    url: String,
    tile_512: bool,
    max_zoom: u8,
    wms_layers: Pending<Vec<WmsLayer>>,
    wms_choice: usize,
    name: String,
    attribution: String,
    web_test: Pending<(u32, u32)>,
    /// An archive's zoom levels and a tile's size.
    archive_test: Pending<(ArchiveInfo, (u32, u32))>,
    location: String,
    /// `None`: from the file name.
    format: Option<FeatureFormat>,
    refresh_minutes: u32,
    /// The property points are sized by; empty finds the usual ones.
    size_by: String,
    color: egui::Color32,
    feature_test: Pending<(usize, usize)>,
}

impl Default for AddDataDialog {
    fn default() -> Self {
        Self {
            tab: Tab::default(),
            atlas: Default::default(),
            services: Default::default(),
            web_kind: WebKind::default(),
            url: String::new(),
            tile_512: false,
            max_zoom: 18,
            wms_layers: Pending::default(),
            wms_choice: 0,
            name: String::new(),
            attribution: String::new(),
            web_test: Pending::default(),
            archive_test: Pending::default(),
            location: String::new(),
            format: None,
            refresh_minutes: 0,
            size_by: String::new(),
            color: DEFAULT_COLOR,
            feature_test: Pending::default(),
        }
    }
}

/// What the window asks the application to do.
enum Action {
    None,
    Close,
    Add(UserLayer),
    OpenKml,
}

fn format_name(format: Option<FeatureFormat>) -> &'static str {
    match format {
        None => "add-data-format-auto",
        Some(FeatureFormat::GeoJson) => "add-data-format-geojson",
        Some(FeatureFormat::Gpx) => "add-data-format-gpx",
        Some(FeatureFormat::Csv) => "add-data-format-csv",
        Some(FeatureFormat::Shapefile) => "add-data-format-shapefile",
        Some(FeatureFormat::GeoPackage) => "add-data-format-geopackage",
    }
}

fn result_line<T>(ui: &mut egui::Ui, pending: &Pending<T>, lang: Lang, ok: impl Fn(&T) -> String) {
    if pending.running() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.weak(lang.text("add-data-testing-status"));
        });
    }
    match &pending.result {
        Some(Ok(value)) => {
            ui.colored_label(egui::Color32::from_rgb(90, 190, 110), ok(value));
        }
        Some(Err(error)) => {
            ui.colored_label(
                egui::Color32::from_rgb(235, 100, 90),
                lang.format("add-data-test-failed", &[("error", error.as_str().into())]),
            );
        }
        None => {}
    }
}

impl AddDataDialog {
    /// The window at the Living Atlas, searching for `query`.
    pub(in crate::app) fn atlas(query: &str) -> Self {
        Self {
            tab: Tab::Atlas,
            atlas: super::atlas::AtlasSearch::about(query),
            ..Self::default()
        }
    }

    /// The window at the Services tab, looking at `address` for `words`.
    pub(in crate::app) fn services(address: &str, words: &str) -> Self {
        Self {
            tab: Tab::Services,
            services: super::services_page::ServiceSearch::at(address, words),
            ..Self::default()
        }
    }

    /// The web map form's layer, when its fields make one.
    fn web_layer(&self, lang: Lang) -> Option<UserLayer> {
        let url = self.url.trim();
        if self.web_kind == WebKind::Archive {
            return self.archive_layer(lang);
        }
        if !is_url(url) {
            return None;
        }
        let template = match self.web_kind {
            WebKind::Archive => return None,
            WebKind::Xyz => {
                let tiled = ["{z}", "{x}"].iter().all(|p| url.contains(p))
                    && (url.contains("{y}") || url.contains("{-y}"));
                (tiled || url.contains("{bbox}")).then(|| url.to_owned())?
            }
            WebKind::Wms => {
                let layers = self.wms_layers.result.as_ref()?.as_ref().ok()?;
                wms_template(url, &layers.get(self.wms_choice)?.name)
            }
        };
        let fallback = match self.web_kind {
            WebKind::Wms => self
                .wms_layers
                .result
                .as_ref()
                .and_then(|r| r.as_ref().ok())
                .and_then(|layers| layers.get(self.wms_choice))
                .map(|layer| layer.title.clone()),
            WebKind::Xyz | WebKind::Archive => None,
        };
        Some(UserLayer {
            id: 0,
            name: Some(self.name.trim().to_owned())
                .filter(|n| !n.is_empty())
                .or(fallback)
                .unwrap_or_else(|| lang.text("add-data-web-default-name").to_owned()),
            source: UserSource::Tiles {
                template,
                min_zoom: 0,
                max_zoom: self.max_zoom,
                tile_px: if self.tile_512 { 512 } else { 256 },
            },
            visible: true,
            opacity: 1.0,
            attribution: self.attribution.trim().to_owned(),
            color: "#ffb000".into(),
            preset: None,
        })
    }

    /// The archive form's layer: the zoom levels and tile size from its test, when it
    /// ran (else every level, as the archive answers).
    fn archive_layer(&self, lang: Lang) -> Option<UserLayer> {
        let template = archive_template(&self.url)?;
        let tested = self
            .archive_test
            .result
            .as_ref()
            .and_then(|r| r.as_ref().ok());
        let (min_zoom, max_zoom, tile_px) = tested.map_or((0, 22, 256), |(info, (width, _))| {
            (
                info.min_zoom,
                info.max_zoom,
                if *width >= 512 { 512 } else { 256 },
            )
        });
        let file_name = self
            .url
            .trim()
            .split(['?', '#'])
            .next()
            .and_then(|path| path.rsplit(['/', '\\']).next())
            .and_then(|name| name.rsplit_once('.').map(|(stem, _)| stem.to_owned()));
        Some(UserLayer {
            id: 0,
            name: Some(self.name.trim().to_owned())
                .filter(|n| !n.is_empty())
                .or(file_name)
                .unwrap_or_else(|| lang.text("add-data-web-default-name").to_owned()),
            source: UserSource::Tiles {
                template,
                min_zoom,
                max_zoom,
                tile_px,
            },
            visible: true,
            opacity: 1.0,
            attribution: self.attribution.trim().to_owned(),
            color: "#ffb000".into(),
            preset: None,
        })
    }

    fn feature_format(&self) -> Option<FeatureFormat> {
        self.format
            .or_else(|| FeatureFormat::guess(self.location.trim()))
    }

    /// The features form's layer, when its fields make one.
    fn feature_layer(&self) -> Option<UserLayer> {
        let location = self.location.trim();
        if location.is_empty() {
            return None;
        }
        let format = self.feature_format()?;
        let stem = location
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(location)
            .split(['?', '#'])
            .next()
            .unwrap_or(location);
        let stem = stem.rsplit_once('.').map_or(stem, |(stem, _)| stem);
        let [r, g, b, _] = self.color.to_array();
        Some(UserLayer {
            id: 0,
            name: Some(self.name.trim().to_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| stem.to_owned()),
            source: UserSource::Features {
                location: location.to_owned(),
                format,
                refresh_minutes: if is_url(location) {
                    self.refresh_minutes
                } else {
                    0
                },
                value_field: Some(self.size_by.trim().to_owned()).filter(|f| !f.is_empty()),
            },
            visible: true,
            opacity: 1.0,
            attribution: self.attribution.trim().to_owned(),
            color: format!("#{r:02x}{g:02x}{b:02x}"),
            preset: None,
        })
    }

    /// Takes in the answers of the tests running.
    fn poll(&mut self) {
        self.wms_layers.poll();
        self.web_test.poll();
        self.archive_test.poll();
        self.feature_test.poll();
    }

    fn web_form(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        lang: Lang,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        action: &mut Action,
    ) {
        ui.horizontal(|ui| {
            ui.radio_value(
                &mut self.web_kind,
                WebKind::Xyz,
                lang.text("add-data-web-xyz"),
            );
            ui.radio_value(
                &mut self.web_kind,
                WebKind::Wms,
                lang.text("add-data-web-wms"),
            );
            ui.radio_value(
                &mut self.web_kind,
                WebKind::Archive,
                lang.text("add-data-web-archive"),
            );
        });
        egui::Grid::new("add_data_web_form")
            .num_columns(2)
            .spacing([10.0, 8.0])
            .show(ui, |ui| {
                ui.label(lang.text(match self.web_kind {
                    WebKind::Xyz => "add-data-web-template-label",
                    WebKind::Wms => "add-data-web-service-label",
                    WebKind::Archive => "add-data-web-archive-label",
                }));
                let hint = match self.web_kind {
                    WebKind::Xyz => "https://…/{z}/{x}/{y}.png",
                    WebKind::Wms => "https://…/wms",
                    WebKind::Archive => "https://…/map.pmtiles, …/map.mbtiles",
                };
                ui.horizontal(|ui| {
                    let width = if self.web_kind == WebKind::Archive {
                        300.0
                    } else {
                        380.0
                    };
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.url)
                                .hint_text(hint)
                                .desired_width(width),
                        )
                        .changed()
                    {
                        self.web_test.clear();
                        self.archive_test.clear();
                        self.wms_layers.clear();
                    }
                    if self.web_kind == WebKind::Archive
                        && ui.button(lang.text("add-data-browse-action")).clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("MBTiles, PMTiles", &["mbtiles", "pmtiles"])
                            .pick_file()
                    {
                        self.url = path.to_string_lossy().into_owned();
                        self.archive_test.clear();
                    }
                });
                ui.end_row();
                match self.web_kind {
                    WebKind::Archive => {}
                    WebKind::Xyz => {
                        ui.label(lang.text("add-data-web-tile-size-label"));
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut self.tile_512, false, "256 px");
                            ui.radio_value(&mut self.tile_512, true, "512 px");
                        });
                        ui.end_row();
                        ui.label(lang.text("add-data-web-max-zoom-label"));
                        ui.add(egui::Slider::new(&mut self.max_zoom, 1..=22));
                        ui.end_row();
                    }
                    WebKind::Wms => {
                        ui.label(lang.text("add-data-web-layer-label"));
                        ui.horizontal(|ui| {
                            let layers = self
                                .wms_layers
                                .result
                                .as_ref()
                                .and_then(|r| r.as_ref().ok());
                            match layers {
                                Some(layers) if !layers.is_empty() => {
                                    let selected = layers
                                        .get(self.wms_choice)
                                        .map_or("", |layer| layer.title.as_str());
                                    let combo = egui::ComboBox::from_id_salt("add_data_wms_layer")
                                        .selected_text(selected)
                                        .width(300.0)
                                        .show_ui(ui, |ui| {
                                            for (index, layer) in layers.iter().enumerate() {
                                                ui.selectable_value(
                                                    &mut self.wms_choice,
                                                    index,
                                                    format!("{} ({})", layer.title, layer.name),
                                                );
                                            }
                                        });
                                    super::widgets::name_widget(
                                        &combo.response,
                                        lang.text("add-data-web-layer-name"),
                                    );
                                }
                                _ => {
                                    ui.weak(lang.text("add-data-web-no-layers"));
                                }
                            }
                            if ui
                                .add_enabled(
                                    is_url(self.url.trim()) && !self.wms_layers.running(),
                                    egui::Button::new(lang.text("add-data-web-load-layers")),
                                )
                                .clicked()
                            {
                                let base = self.url.trim().to_owned();
                                self.wms_choice = 0;
                                self.wms_layers.start(runtime, ctx, async move {
                                    globecraft_data::user_data::wms_layers(base)
                                        .await
                                        .map_err(|e| e.to_string())
                                });
                            }
                        });
                        ui.end_row();
                    }
                }
                ui.label(lang.text("add-data-name-label"));
                ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(380.0));
                ui.end_row();
                ui.label(lang.text("add-data-attribution-label"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.attribution)
                        .hint_text(lang.text("add-data-attribution-hint"))
                        .desired_width(380.0),
                );
                ui.end_row();
            });
        if let Some(Err(error)) = &self.wms_layers.result {
            ui.colored_label(
                egui::Color32::from_rgb(235, 100, 90),
                lang.format("add-data-test-failed", &[("error", error.as_str().into())]),
            );
        }
        let layer = self.web_layer(lang);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    layer.is_some() && !self.web_test.running(),
                    egui::Button::new(lang.text("add-data-test-action")),
                )
                .clicked()
                && let Some(UserSource::Tiles {
                    template, max_zoom, ..
                }) = layer.as_ref().map(|l| l.source.clone())
            {
                if self.web_kind == WebKind::Archive {
                    self.archive_test.start(runtime, ctx, async move {
                        globecraft_data::user_data::describe_archive(template)
                            .await
                            .map_err(|e| e.to_string())
                    });
                } else {
                    self.web_test.start(runtime, ctx, async move {
                        globecraft_data::user_data::test_tile(template, TEST_ZOOM.min(max_zoom))
                            .await
                            .map_err(|e| e.to_string())
                    });
                }
            }
            if ui
                .add_enabled(
                    layer.is_some(),
                    egui::Button::new(lang.text("add-data-add-action")),
                )
                .clicked()
                && let Some(layer) = layer.clone()
            {
                *action = Action::Add(layer);
            }
        });
        result_line(ui, &self.web_test, lang, |(w, h)| {
            lang.format(
                "add-data-web-test-ok",
                &[("width", (*w).into()), ("height", (*h).into())],
            )
        });
        result_line(ui, &self.archive_test, lang, |(info, (w, h))| {
            lang.format(
                "add-data-web-archive-test-ok",
                &[
                    ("min", info.min_zoom.into()),
                    ("max", info.max_zoom.into()),
                    ("width", (*w).into()),
                    ("height", (*h).into()),
                ],
            )
        });
        ui.weak(lang.text(if self.web_kind == WebKind::Archive {
            "add-data-web-archive-help"
        } else {
            "add-data-web-help"
        }));
    }

    fn feature_form(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        lang: Lang,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        action: &mut Action,
    ) {
        egui::Grid::new("add_data_feature_form")
            .num_columns(2)
            .spacing([10.0, 8.0])
            .show(ui, |ui| {
                let label = ui.label(lang.text("add-data-location-label"));
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.location)
                                .hint_text(lang.text("add-data-location-hint"))
                                .desired_width(300.0),
                        )
                        .labelled_by(label.id)
                        .changed()
                    {
                        self.feature_test.clear();
                    }
                    if ui.button(lang.text("add-data-browse-action")).clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter(
                                lang.text("add-data-file-filter"),
                                &[
                                    "geojson", "json", "gpx", "csv", "tsv", "txt", "shp", "zip",
                                    "gpkg",
                                ],
                            )
                            .pick_file()
                    {
                        self.location = path.to_string_lossy().into_owned();
                        self.feature_test.clear();
                    }
                });
                ui.end_row();
                let label = ui.label(lang.text("add-data-format-label"));
                let combo = egui::ComboBox::from_id_salt("add_data_format")
                    .selected_text(lang.text(format_name(self.format)))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.format, None, lang.text(format_name(None)));
                        for format in FeatureFormat::ALL {
                            ui.selectable_value(
                                &mut self.format,
                                Some(format),
                                lang.text(format_name(Some(format))),
                            );
                        }
                    });
                // Read out with its label, which egui does not tie to it by itself.
                combo.response.labelled_by(label.id);
                ui.end_row();
                if is_url(self.location.trim()) {
                    let label = ui.label(lang.text("add-data-refresh-label"));
                    ui.add(
                        egui::DragValue::new(&mut self.refresh_minutes)
                            .range(0..=1440)
                            .suffix(" min"),
                    )
                    .on_hover_text(lang.text("add-data-refresh-help"))
                    .labelled_by(label.id);
                    ui.end_row();
                }
                let label = ui.label(lang.text("add-data-size-by-label"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.size_by)
                        .hint_text(lang.text("add-data-size-by-hint"))
                        .desired_width(300.0),
                )
                .labelled_by(label.id);
                ui.end_row();
                let label = ui.label(lang.text("add-data-name-label"));
                ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(300.0))
                    .labelled_by(label.id);
                ui.end_row();
                let label = ui.label(lang.text("add-data-color-label"));
                egui::color_picker::color_edit_button_srgba(
                    ui,
                    &mut self.color,
                    egui::color_picker::Alpha::Opaque,
                )
                .labelled_by(label.id);
                ui.end_row();
                let label = ui.label(lang.text("add-data-attribution-label"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.attribution)
                        .hint_text(lang.text("add-data-attribution-hint"))
                        .desired_width(300.0),
                )
                .labelled_by(label.id);
                ui.end_row();
            });
        if !self.location.trim().is_empty() && self.feature_format().is_none() {
            ui.colored_label(
                egui::Color32::from_rgb(235, 170, 70),
                lang.text("add-data-format-unknown"),
            );
        }
        let layer = self.feature_layer();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    layer.is_some() && !self.feature_test.running(),
                    egui::Button::new(lang.text("add-data-test-action")),
                )
                .clicked()
                && let Some(UserSource::Features {
                    location,
                    format,
                    value_field,
                    ..
                }) = layer.as_ref().map(|l| l.source.clone())
            {
                self.feature_test.start(runtime, ctx, async move {
                    globecraft_data::user_data::load_features(location, format, value_field)
                        .await
                        .map(|set| (set.points.len(), set.lines.len()))
                        .map_err(|e| e.to_string())
                });
            }
            if ui
                .add_enabled(
                    layer.is_some(),
                    egui::Button::new(lang.text("add-data-add-action")),
                )
                .clicked()
                && let Some(layer) = layer.clone()
            {
                *action = Action::Add(layer);
            }
        });
        result_line(ui, &self.feature_test, lang, |(points, lines)| {
            lang.format(
                "add-data-features-test-ok",
                &[("points", (*points).into()), ("lines", (*lines).into())],
            )
        });
    }
}

impl App {
    /// Adds a layer and says so.
    fn add_layer_told(&mut self, layer: UserLayer) {
        let name = layer.name.clone();
        self.add_user_layer(layer);
        self.status = (self.lang).format("add-data-added-status", &[("name", name.into())]);
    }

    /// The Data Sources window (Julien 2026-11-29: in place of adding data): every
    /// source ready, with a switch, the keys of those that need one, and for advanced
    /// use the forms for a source of one's own.
    pub(in crate::app) fn add_data_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.windows.add_data.take() else {
            return;
        };
        dialog.poll();
        let lang = self.lang;
        let advanced = self.settings.experience.is_advanced();
        let mut action = Action::None;
        let (open, _) = super::surface::Surface::dialog(
            "add_data_window",
            lang.text("add-data-title"),
            super::surface::Width::Large,
        )
        .height(DIALOG_HEIGHT_POINTS)
        .show(ctx, lang, |ui| {
            ui.horizontal(|ui| {
                let mut tabs = vec![
                    (Tab::Sources, "add-data-tab-sources"),
                    (Tab::Atlas, "add-data-tab-atlas"),
                    (Tab::Services, "add-data-tab-services"),
                    (Tab::Keys, "add-data-tab-keys"),
                ];
                // A source of one's own: in advanced use, or when a command opened it.
                if advanced || matches!(dialog.tab, Tab::WebMap | Tab::Features) {
                    tabs.extend([
                        (Tab::WebMap, "add-data-tab-web"),
                        (Tab::Features, "add-data-tab-features"),
                    ]);
                }
                for (tab, key) in tabs {
                    ui.selectable_value(&mut dialog.tab, tab, lang.text(key));
                }
            });
            ui.separator();
            let own = matches!(dialog.tab, Tab::WebMap | Tab::Features);
            // The page scrolls; the dialog keeps its size whichever tab is shown.
            egui::ScrollArea::vertical()
                .id_salt(("add-data-page", dialog.tab as u8))
                .auto_shrink([false, false])
                .max_height(ui.available_height() - if own { KML_ROW_HEIGHT_POINTS } else { 0.0 })
                .show(ui, |ui| match dialog.tab {
                    Tab::Sources => self.data_sources(ui),
                    Tab::Atlas => self.atlas_page(ui, &mut dialog.atlas),
                    Tab::Services => {
                        if let Some(layer) = self.services_page(ui, &mut dialog.services) {
                            // The page stays, for another.
                            self.add_layer_told(layer);
                        }
                    }
                    Tab::Keys => self.settings_keys(ui),
                    Tab::WebMap => dialog.web_form(ui, ctx, lang, &self.runtime, &mut action),
                    Tab::Features => dialog.feature_form(ui, ctx, lang, &self.runtime, &mut action),
                });
            if own {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.weak(lang.text("add-data-kml-help"));
                    if ui.button(lang.text("add-data-kml-action")).clicked() {
                        action = Action::OpenKml;
                    }
                });
            }
        });
        if !open {
            action = Action::Close;
        }
        match action {
            Action::None => self.windows.add_data = Some(dialog),
            Action::Close => {}
            Action::Add(layer) => {
                self.add_layer_told(layer);
                // A form is done.
                self.settings
                    .workspace
                    .open_right(globecraft_data::settings::workspace::PaneTab::Layers);
            }
            Action::OpenKml => self.run_reporting("places.open", serde_json::Value::Null),
        }
    }
}

#[cfg(test)]
mod archive_tests {
    use super::*;

    #[test]
    fn archives_are_named_by_their_extension() {
        assert_eq!(
            archive_template("https://example.org/maps/relief.pmtiles?key=1").as_deref(),
            Some("pmtiles:https://example.org/maps/relief.pmtiles?key=1")
        );
        assert_eq!(
            archive_template(" /Users/me/Maps/Alps.MBTiles ").as_deref(),
            Some("mbtiles:/Users/me/Maps/Alps.MBTiles")
        );
        // A local PMTiles file and a web MBTiles file cannot be read.
        assert_eq!(
            archive_template("/Users/me/map.pmtiles").as_deref(),
            Some("pmtiles:/Users/me/map.pmtiles")
        );
        assert!(archive_template("https://example.org/map.mbtiles").is_none());
        assert!(archive_template("/Users/me/notes.txt").is_none());
        assert!(archive_template("https://example.org/{z}/{x}/{y}.png").is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_web_form_makes_a_layer_only_from_a_tile_address() {
        let mut dialog = AddDataDialog {
            url: "https://tiles.example/{z}/{x}/{y}.png".into(),
            ..Default::default()
        };
        let layer = dialog.web_layer(Lang::En).unwrap();
        assert!(matches!(
            layer.source,
            UserSource::Tiles { tile_px: 256, .. }
        ));
        dialog.url = "https://tiles.example/map.png".into();
        assert!(dialog.web_layer(Lang::En).is_none());
        dialog.url = "/home/me/{z}/{x}/{y}.png".into();
        assert!(dialog.web_layer(Lang::En).is_none());
    }

    #[test]
    fn the_features_form_names_the_layer_after_the_file() {
        let dialog = AddDataDialog {
            location: "/home/me/Walks/Alps 2026.gpx".into(),
            ..Default::default()
        };
        let layer = dialog.feature_layer().unwrap();
        assert_eq!(layer.name, "Alps 2026");
        assert!(matches!(
            layer.source,
            UserSource::Features {
                format: FeatureFormat::Gpx,
                refresh_minutes: 0,
                ..
            }
        ));
        let unknown = AddDataDialog {
            location: "/home/me/photo.jpeg".into(),
            ..Default::default()
        };
        assert!(unknown.feature_layer().is_none());
    }
}
