mod session;
use super::App;
use eframe::egui;
use globecraft_core::language::Lang;
use globecraft_data::files::{
    ExportContent, ExportFormat, ExportPath, FileCompletion, FileKind, FileOutcome,
};
pub(super) use session::KmlSession;
use std::path::PathBuf;
/// The first of several places opened is shown from here.
const SEVERAL_PLACES_ALTITUDE_KM: f64 = 2_000.0;
/// The file type offered by Export and Import Settings.
const SETTINGS_FILTER: (&str, &[&str]) = ("GlobeCraft settings", &["json"]);
/// A file status keeps its full path for hover while the toolbar abbreviates it.
pub(super) struct FileStatus {
    pub(super) message: String,
    pub(super) path: PathBuf,
}
/// Files and links from outside (roadmap 10.2: one of the feature states split out
/// of `App`): the file service's jobs and results, and what the status bar says of
/// the last file.
pub(super) struct FilesState {
    pub(super) jobs: globecraft_data::files::FileJobs,
    pub(super) results: std::sync::mpsc::Receiver<FileCompletion>,
    /// The last file's status, with its full path.
    pub(super) status: Option<FileStatus>,
    /// A `globecraft://view` link from the command line, opened on the first frame.
    pub(super) pending_view_link: Option<String>,
}

impl App {
    pub(super) fn resolve_kml_path(&self, p: &str) -> PathBuf {
        let path = PathBuf::from(p.trim());
        if path.is_absolute() {
            path
        } else {
            PathBuf::from(&self.settings.kml_dir).join(path)
        }
    }

    /// Queues a save of the places to `path`, remembering the tree saved.
    pub(super) fn submit_kml_save(&mut self, path: PathBuf) -> Result<(), globecraft_data::Error> {
        self.files.jobs.save_kml(path, &self.places.items)?;
        self.places.kml_session.submitted();
        self.places
            .pending_saves
            .push_back(self.places.items.clone());
        Ok(())
    }

    pub(super) fn save_kml_to(&mut self, path: PathBuf) {
        match self.submit_kml_save(path) {
            Ok(()) => {}
            Err(error) => {
                self.status =
                    Lang::En.format("kml-save-error", &[("error", error.to_string().into())])
            }
        }
    }

    pub(super) fn load_kml_from(&mut self, path: &std::path::Path) {
        match self.files.jobs.open_kml(path.to_path_buf(), self.lang) {
            Ok(()) => self.places.kml_session.submitted(),
            Err(error) => {
                self.status =
                    Lang::En.format("kml-open-error", &[("error", error.to_string().into())])
            }
        }
    }

    /// What an export holds now: the places tree (the writer leaves out what is not
    /// shown) and the ruler's paths, named in the interface's language.
    pub(super) fn export_content(&self) -> ExportContent {
        let closed = self.measure.paths.closed();
        let paths = self
            .measure
            .paths
            .paths()
            .filter(|points| points.len() >= 2)
            .enumerate()
            .map(|(index, points)| {
                let shape = closed && points.len() >= 3;
                ExportPath {
                    name: self.lang.format(
                        if shape {
                            "places-export-shape-name"
                        } else {
                            "places-export-path-name"
                        },
                        &[("number", (index + 1).into())],
                    ),
                    points: points.to_vec(),
                    closed: shape,
                    ..Default::default()
                }
            })
            .collect();
        ExportContent {
            places: self.places.items.clone(),
            paths,
        }
    }

    /// `places.export`: writes the places shown and the ruler's paths as GeoJSON or
    /// GPX, to `path` or to a file the user picks. The open KML file stays as it is.
    pub(super) fn export_places(
        &mut self,
        path: Option<&str>,
        format: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        let content = self.export_content();
        if content.is_empty() {
            return Err(Lang::En.text("places-export-empty").into());
        }
        let named = match format.filter(|code| !code.is_empty()) {
            Some(code) => Some(
                ExportFormat::from_code(code)
                    .ok_or_else(|| format!("format must be geojson or gpx, not '{code}'"))?,
            ),
            None => None,
        };
        let chosen = match path.filter(|path| !path.is_empty()) {
            Some(path) => Some(self.resolve_kml_path(path)),
            None => self.choose_export_path(named),
        };
        let Some(mut path) = chosen else {
            return Ok(serde_json::json!({"exporting": false, "cancelled": true}));
        };
        // The file's ending decides; a name without one gets the format's.
        let format = match (ExportFormat::from_path(&path), named) {
            (Some(by_name), _) => by_name,
            (None, format) => {
                let format = format.unwrap_or(ExportFormat::GeoJson);
                let mut name = path.file_name().unwrap_or_default().to_os_string();
                name.push(format!(".{}", format.extension()));
                path.set_file_name(name);
                format
            }
        };
        let (places, paths) = content.counts();
        self.files
            .jobs
            .export(path.clone(), format, content)
            .map_err(|error| error.to_string())?;
        Ok(serde_json::json!({
            "exporting": path,
            "format": format.code(),
            "places": places,
            "ruler_paths": paths,
        }))
    }

    /// The save dialog of an export: GeoJSON and GPX, `preferred` listed first.
    fn choose_export_path(&self, preferred: Option<ExportFormat>) -> Option<PathBuf> {
        let dir = PathBuf::from(&self.settings.kml_dir);
        let first = preferred.unwrap_or(ExportFormat::GeoJson);
        let stem = std::path::Path::new(&self.places.kml_path)
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("placemarks")
            .to_string();
        let mut dialog = rfd::FileDialog::new()
            .set_file_name(format!("{stem}.{}", first.extension()))
            .set_title(self.lang.text("places-export-dialog-title"));
        for format in std::iter::once(first).chain(
            ExportFormat::ALL
                .into_iter()
                .filter(|format| *format != first),
        ) {
            dialog = dialog.add_filter(format.title(), &[format.extension()]);
        }
        if dir.is_dir() {
            dialog = dialog.set_directory(&dir);
        }
        dialog.save_file()
    }

    pub(super) fn restore_kml_session(&mut self) {
        match self.files.jobs.restore_kml(self.lang) {
            Ok(()) => self.places.kml_session.submitted(),
            Err(error) => self.status = format!("Unable to restore open KML files: {error}"),
        }
    }

    pub(super) fn clear_places(&mut self) {
        self.places.items = Default::default();
        self.places.selection = None;
        self.places.reveal_requested = false;
        self.places.kml_path = "placemarks.kml".into();
        self.places.kml_session.clear();
        self.places.saved = Default::default();
        self.places.pending_saves.clear();
        self.saved.writer.kml_paths(&self.places.kml_session.paths);
    }

    pub(super) fn poll_files(&mut self, ctx: &egui::Context) {
        while let Ok(FileCompletion { kind, result }) = self.files.results.try_recv() {
            if matches!(
                kind,
                FileKind::OpenKml | FileKind::SaveKml | FileKind::RestoreKml
            ) && !self.places.kml_session.completed()
            {
                continue;
            }
            self.updates.restart.file_completed(kind, &result);
            match result {
                Ok(FileOutcome::KmlRestored { files }) => {
                    for file in files {
                        self.places.kml_session.remember(file.path.clone());
                        match file.result {
                            Ok(places) => {
                                self.places.kml_path = file.path.to_string_lossy().into_owned();
                                self.places.saved.extend(places.clone());
                                self.places.items.extend(places);
                            }
                            Err(error) => {
                                self.status =
                                    format!("Unable to reopen {}: {error}", file.path.display())
                            }
                        }
                    }
                    self.saved.writer.kml_paths(&self.places.kml_session.paths);
                }
                Ok(FileOutcome::ImageLoaded {
                    target: globecraft_data::files::ImageTarget::FlatEarth,
                    image,
                }) => {
                    self.flat_earth.image_loaded(ctx, image);
                }
                Ok(FileOutcome::ImageLoaded { target, image }) => {
                    self.explorer.image_loaded(target, image, ctx, self.lang);
                }
                Ok(FileOutcome::LinkLoaded { href, places }) => {
                    self.network_link_loaded(href, places);
                }
                Ok(FileOutcome::ModelLoaded { place, shape }) => {
                    self.placed_model_loaded(&place, shape);
                }
                Ok(FileOutcome::OverlayLoaded { href, picture }) => {
                    self.screen_picture_loaded(&href, &picture);
                    self.place_icon_loaded(&href, &picture);
                    self.overlay_picture_loaded(href, picture);
                }
                Ok(FileOutcome::PlanetLoaded { planet }) => {
                    self.explorer.planet_loaded(planet, ctx, self.lang);
                }
                Ok(FileOutcome::PlanetSaved { path }) => {
                    self.explorer.planet_saved(path, self.lang);
                }
                Ok(FileOutcome::KmlSaved { path }) => {
                    if let Some(saved) = self.places.pending_saves.pop_front() {
                        self.places.saved = saved;
                    }
                    self.quit_save_landed(Ok(()));
                    // A save contains the whole tree, so reopen that snapshot only.
                    self.places.kml_session.paths = vec![path.clone()];
                    self.saved.writer.kml_paths(&self.places.kml_session.paths);
                    self.places.kml_path = path.to_string_lossy().into_owned();
                    self.status = self.lang.format(
                        "kml-save-success",
                        &[("path", path.display().to_string().into())],
                    );
                    self.files.status = Some(FileStatus {
                        message: self.status.clone(),
                        path,
                    });
                }
                Ok(FileOutcome::KmlLoaded {
                    path,
                    placemarks,
                    left_out,
                }) => {
                    self.tell_taken_over(&path, &placemarks, left_out);
                    self.places.kml_session.remember(path.clone());
                    self.saved.writer.kml_paths(&self.places.kml_session.paths);
                    self.status = self.lang.format(
                        "kml-import-success",
                        &[
                            ("count", placemarks.count().into()),
                            ("path", path.display().to_string().into()),
                        ],
                    );
                    self.files.status = Some(FileStatus {
                        message: self.status.clone(),
                        path: path.clone(),
                    });
                    self.places.kml_path = path.to_string_lossy().into_owned();
                    // One place from near, the first of several from afar; without any
                    // the first path or 3D model. A photo in the landscape is not opened.
                    let several = placemarks.len() > 1;
                    let photo = |photo: bool| {
                        let mut marked = placemarks.marker_nodes(false);
                        let found = marked.find(|(_, pm)| pm.photo.is_some() == photo);
                        found.map(|(id, _)| id)
                    };
                    let path = || placemarks.paths(false).next().map(|(id, _)| id);
                    let model = || placemarks.models().next().map(|(id, _)| id);
                    let first = photo(false).or_else(path).or_else(model);
                    let (first, from_afar) = match first {
                        Some(first) => (Some(first), several),
                        None => (photo(true), true),
                    };
                    self.places.saved.extend(placemarks.clone());
                    self.places.items.extend(placemarks);
                    if let Some(first) = first {
                        let _ = self
                            .fly_to_place(first, from_afar.then_some(SEVERAL_PLACES_ALTITUDE_KM));
                    }
                }
                Ok(FileOutcome::SourcesSaved { path, count }) => {
                    self.status = self.lang.format(
                        "data-pane-export-success",
                        &[
                            ("count", count.into()),
                            ("path", path.display().to_string().into()),
                        ],
                    );
                    self.files.status = Some(FileStatus {
                        message: self.status.clone(),
                        path,
                    });
                }
                Ok(FileOutcome::Exported {
                    path,
                    places,
                    paths,
                }) => {
                    self.status = self.lang.format(
                        "places-export-success",
                        &[
                            ("places", places.into()),
                            ("paths", paths.into()),
                            ("path", path.display().to_string().into()),
                        ],
                    );
                    self.files.status = Some(FileStatus {
                        message: self.status.clone(),
                        path,
                    });
                }
                Ok(FileOutcome::SourcesLoaded { path, sources }) => {
                    let mut added = 0;
                    for source in &sources {
                        if !self.settings.saved_sources.is_favorite(&source.source) {
                            self.settings.saved_sources.toggle_favorite(source);
                            added += 1;
                        }
                    }
                    self.status = self.lang.format(
                        "data-pane-import-success",
                        &[
                            ("count", added.into()),
                            ("path", path.display().to_string().into()),
                        ],
                    );
                }
                Ok(FileOutcome::SettingsSaved { path }) => {
                    self.status = self.lang.format(
                        "settings-export-success",
                        &[("path", path.display().to_string().into())],
                    );
                    self.files.status = Some(FileStatus {
                        message: self.status.clone(),
                        path,
                    });
                }
                Ok(FileOutcome::SettingsLoaded { path, settings }) => {
                    // Saved by the next frame's comparison; offline follows there too.
                    self.replace_settings(*settings);
                    self.status = self.lang.format(
                        "settings-import-success",
                        &[("path", path.display().to_string().into())],
                    );
                }
                Err(error) => {
                    if matches!(kind, FileKind::SaveKml) {
                        self.places.pending_saves.pop_front();
                        self.quit_save_landed(Err(error.to_string()));
                    }
                    let id = match kind {
                        FileKind::OpenKml | FileKind::RestoreKml => "kml-open-error",
                        FileKind::SaveKml => "kml-save-error",
                        FileKind::OpenSources => "kml-open-error",
                        FileKind::SaveSources => "kml-save-error",
                        FileKind::OpenSettings => "settings-import-error",
                        FileKind::SaveSettings => "settings-export-error",
                        FileKind::Export => "places-export-error",
                        // A model that cannot be read says so itself.
                        FileKind::Overlay | FileKind::Model => "places-overlay-picture-error",
                        FileKind::Link => "places-link-error",
                        FileKind::Image(globecraft_data::files::ImageTarget::FlatEarth) => {
                            self.flat_earth.image_failed = true;
                            self.status = format!("Flat Earth artwork failed: {error}");
                            continue;
                        }
                        FileKind::Image(_) | FileKind::OpenPlanet | FileKind::SavePlanet => {
                            self.explorer.file_failed(error);
                            continue;
                        }
                    };
                    self.status = Lang::En.format(id, &[("error", error.to_string().into())]);
                }
            }
        }
    }

    pub(super) fn pick_settings_export(&mut self) {
        let dialog = rfd::FileDialog::new()
            .add_filter(SETTINGS_FILTER.0, SETTINGS_FILTER.1)
            .set_file_name("globecraft-settings.json")
            .set_title(self.lang.text("settings-export-dialog-title"));
        if let Some(path) = dialog.save_file()
            && let Err(error) = self.files.jobs.save_settings(path, &self.settings)
        {
            self.status = self.lang.format(
                "settings-export-error",
                &[("error", error.to_string().into())],
            );
        }
    }

    pub(super) fn pick_settings_import(&mut self) {
        let dialog = rfd::FileDialog::new()
            .add_filter(SETTINGS_FILTER.0, SETTINGS_FILTER.1)
            .set_title(self.lang.text("settings-import-dialog-title"));
        if let Some(path) = dialog.pick_file()
            && let Err(error) = self.files.jobs.open_settings(path)
        {
            self.status = self.lang.format(
                "settings-import-error",
                &[("error", error.to_string().into())],
            );
        }
    }

    pub(super) fn pick_kml_open(&mut self) {
        let dir = PathBuf::from(&self.settings.kml_dir);
        let mut dlg = rfd::FileDialog::new()
            .add_filter("KML / KMZ", &["kml", "KML", "kmz", "KMZ"])
            .set_title(self.lang.text("kml-open-dialog-title"));
        if dir.is_dir() {
            dlg = dlg.set_directory(&dir);
        }
        if let Some(path) = dlg.pick_file() {
            self.load_kml_from(&path);
        }
    }

    pub(super) fn choose_kml_save_path(&self) -> Option<PathBuf> {
        let dir = PathBuf::from(&self.settings.kml_dir);
        let name = std::path::Path::new(&self.places.kml_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("placemarks.kml")
            .to_string();
        let mut dlg = rfd::FileDialog::new()
            .add_filter("KML", &["kml"])
            .add_filter("KMZ", &["kmz"])
            .set_file_name(name)
            .set_title(self.lang.text("kml-save-dialog-title"));
        if dir.is_dir() {
            dlg = dlg.set_directory(&dir);
        }
        if let Some(mut path) = dlg.save_file() {
            if path.extension().is_none() {
                path.set_extension("kml");
            }
            Some(path)
        } else {
            None
        }
    }

    pub(super) fn pick_kml_save_as(&mut self) {
        if let Some(path) = self.choose_kml_save_path() {
            self.save_kml_to(path);
        }
    }

    /// Reports a saved screenshot in the status bar, with a link to the file.
    pub(super) fn screenshot_saved(&mut self, path: PathBuf) {
        self.status = self.lang.format(
            "screenshot-save-success",
            &[("path", path.display().to_string().into())],
        );
        self.files.status = Some(FileStatus {
            message: self.status.clone(),
            path,
        });
    }

    pub(super) fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for f in dropped {
            let path = f.path();
            let is_kml = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("kml") || e.eq_ignore_ascii_case("kmz"));
            let format = path
                .to_str()
                .and_then(globecraft_data::user_data::FeatureFormat::guess);
            // An MBTiles or PMTiles file of map images.
            let archive = path
                .to_str()
                .and_then(super::ui::add_data::archive_template);
            let table = format == Some(globecraft_data::user_data::FeatureFormat::Csv);
            if is_kml {
                self.load_kml_from(path);
            } else if table && super::ui::address_table::has_addresses(path) {
                // Addresses in place of coordinates.
                self.run_reporting("places.addAddresses", serde_json::json!({"path": path}));
            } else if let (Some(template), Some(location)) = (archive, path.to_str()) {
                // A tile archive becomes an image layer, as from Add Data → Web map.
                let name = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or(location)
                    .to_owned();
                self.add_user_layer(globecraft_data::user_data::UserLayer {
                    id: 0,
                    name: name.clone(),
                    source: globecraft_data::user_data::UserSource::Tiles {
                        template,
                        min_zoom: 0,
                        max_zoom: 22,
                        tile_px: 256,
                    },
                    visible: true,
                    opacity: 1.0,
                    attribution: String::new(),
                    color: "#ffb000".into(),
                    preset: None,
                });
                self.status = self
                    .lang
                    .format("add-data-added-status", &[("name", name.into())]);
            } else if let (Some(format), Some(location)) = (format, path.to_str()) {
                // GeoJSON, GPX, CSV, Shapefiles and GeoPackages become a layer, as from Add Data → File.
                let name = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or(location)
                    .to_owned();
                self.add_user_layer(globecraft_data::user_data::UserLayer {
                    id: 0,
                    name: name.clone(),
                    source: globecraft_data::user_data::UserSource::Features {
                        location: location.to_owned(),
                        format,
                        refresh_minutes: 0,
                        value_field: None,
                    },
                    visible: true,
                    opacity: 1.0,
                    attribution: String::new(),
                    color: "#ffb000".into(),
                    preset: None,
                });
                self.status = self
                    .lang
                    .format("add-data-added-status", &[("name", name.into())]);
            } else {
                self.status = Lang::En.text("kml-drop-type-error").into();
            }
        }
    }
}
