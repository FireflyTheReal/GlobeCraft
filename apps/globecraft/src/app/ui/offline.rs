//! Offline regions: the window that downloads the open imagery and the terrain round the
//! view, and lists what is kept (`globecraft_data::tiles::packs`). Its buttons are the
//! `offline.*` commands.
use super::surface::{Surface, Width};
use crate::app::App;
use crate::app::cache::cache_size_text;
use eframe::egui::{self, RichText, Ui};
use globecraft_core::body::Body;
use globecraft_core::commands::OfflineCommand;
use globecraft_data::tiles::packs::{self, PackInfo, PackState, RADIUS_KM, Region, packs};
use serde_json::{Value, json};

const SMALL_PRINT_POINTS: f32 = 11.0;
const LIST_MAX_HEIGHT_POINTS: f32 = 280.0;
const PROGRESS_WIDTH_POINTS: f32 = 220.0;
/// A region is offered this wide at most to begin with (km from its middle).
const FIRST_RADIUS_MAX_KM: f64 = 200.0;
/// Shown at this many of its half widths' altitude, a region about fills the view.
const SHOWN_ALTITUDE_RADII: f64 = 3.0;

pub(in crate::app) struct OfflineDialog {
    name: String,
    radius_km: f64,
    buildings: bool,
    models: bool,
    /// The region the plan was made for, and the plan.
    planned: Option<(Region, packs::Plan)>,
    /// The region whose Remove was clicked once.
    removing: Option<u64>,
}

/// A place's name when none is given: its coordinates.
fn place_text(lat: f64, lon: f64) -> String {
    format!("{lat:.3}, {lon:.3}")
}

impl App {
    /// The square round the view's centre that the view shows, about.
    fn view_region(&self, radius_km: Option<f64>, buildings: bool, models: bool) -> Region {
        let radius_km = radius_km.unwrap_or_else(|| {
            // Straight down the screen shows this much either side of its middle.
            let altitude_km = self.cam.alt * self.world_scale();
            let shown = altitude_km * globecraft_core::fov::half_tan() * 1.5;
            shown.clamp(2.0, FIRST_RADIUS_MAX_KM)
        });
        Region {
            lat: self.cam.lat,
            lon: self.cam.lon,
            radius_km,
            across_km: None,
            buildings,
            models,
            world: self.explorer.active,
        }
    }

    pub(in crate::app) fn run_offline(&mut self, command: OfflineCommand) -> Result<Value, String> {
        let text = |error: globecraft_data::Error| error.to_string();
        Ok(match command {
            OfflineCommand::Open => {
                let radius_km = self.view_region(None, true, true).radius_km;
                self.windows.offline = Some(OfflineDialog {
                    name: String::new(),
                    radius_km: if radius_km < 10.0 {
                        radius_km.ceil()
                    } else {
                        (radius_km / 5.0).ceil() * 5.0
                    },
                    buildings: true,
                    models: true,
                    planned: None,
                    removing: None,
                });
                json!({})
            }
            OfflineCommand::Save(p) => {
                let mut region = self.view_region(
                    p.radius_km,
                    p.buildings.unwrap_or(true),
                    p.models.unwrap_or(true),
                );
                region.lat = p.lat.unwrap_or(region.lat);
                region.lon = p.lon.unwrap_or(region.lon);
                let name = p
                    .name
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| place_text(region.lat, region.lon));
                let ctx = self.ctx.clone();
                let id = packs()
                    .save(&self.runtime, &name, region, move || ctx.request_repaint())
                    .map_err(text)?;
                let plan = packs::plan(&region);
                json!({"id": id, "name": name, "tiles": plan.tiles(),
                       "about_bytes": plan.estimated_bytes(),
                       "buildings": plan.has_buildings(),
                       "models": region.building_models().iter().map(|m| m.code)
                           .collect::<Vec<_>>()})
            }
            OfflineCommand::List => {
                let regions: Vec<Value> = packs()
                    .list()
                    .iter()
                    .map(|pack| {
                        json!({"id": pack.id, "name": pack.name, "lat": pack.region.lat,
                               "lon": pack.region.lon, "world": pack.region.world.code(), "radius_km": pack.region.radius_km,
                               "state": format!("{:?}", pack.state).to_lowercase(),
                               "tiles": pack.tiles, "done": pack.done, "bytes": pack.bytes})
                    })
                    .collect();
                json!({"regions": regions})
            }
            OfflineCommand::Show(p) => {
                let pack = packs()
                    .list()
                    .into_iter()
                    .find(|pack| pack.id == p.id)
                    .ok_or_else(|| format!("there is no offline region {}", p.id))?;
                let world = pack.region.world;
                self.go_to_world(world);
                // What the region holds: the open imagery, over the terrain.
                if world == Body::Earth {
                    self.run("layer.basemap", json!({"basemap": "sentinel2"}))?;
                }
                self.run("layer.show", json!({"layer": "terrain", "visible": true}))?;
                let Region {
                    lat,
                    lon,
                    radius_km,
                    ..
                } = pack.region;
                self.fly_to(lat, lon, radius_km * SHOWN_ALTITUDE_RADII / world.scale());
                json!({"id": pack.id, "name": pack.name})
            }
            OfflineCommand::Stop(p) => {
                packs().stop(p.id).map_err(text)?;
                json!({"id": p.id})
            }
            OfflineCommand::Resume(p) => {
                let ctx = self.ctx.clone();
                packs()
                    .resume(&self.runtime, p.id, move || ctx.request_repaint())
                    .map_err(text)?;
                json!({"id": p.id})
            }
            OfflineCommand::Remove(p) => {
                packs().remove(p.id).map_err(text)?;
                json!({"removed": p.id})
            }
        })
    }

    pub(in crate::app) fn offline_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.windows.offline.take() else {
            return;
        };
        let lang = self.lang;
        let (open, _) = Surface::dialog(
            "offline_regions",
            lang.text("offline-title"),
            Width::Medium,
        )
        .show(ctx, lang, |ui| {
            ui.weak(lang.text(if self.explorer.on_earth() {
                "offline-intro"
            } else {
                "offline-intro-world"
            }));
            ui.add_space(8.0);
            self.offline_form(ui, &mut dialog);
            ui.separator();
            let regions = packs().list();
            if regions.is_empty() {
                ui.weak(lang.text("offline-none"));
            }
            egui::ScrollArea::vertical()
                .id_salt("offline-regions")
                .max_height(LIST_MAX_HEIGHT_POINTS)
                .show(ui, |ui| {
                    for pack in &regions {
                        self.offline_row(ui, pack, &mut dialog.removing);
                    }
                });
        });
        // A command run from the window may have opened it anew.
        if open && self.windows.offline.is_none() {
            self.windows.offline = Some(dialog);
        }
    }

    /// The region round the view: its name, size and what it would take.
    fn offline_form(&mut self, ui: &mut Ui, dialog: &mut OfflineDialog) {
        let lang = self.lang;
        ui.strong(lang.text("offline-new"));
        egui::Grid::new("offline_form")
            .num_columns(2)
            .spacing([10.0, 8.0])
            .show(ui, |ui| {
                let label = ui.label(lang.text("add-data-name-label"));
                ui.add(
                    egui::TextEdit::singleline(&mut dialog.name)
                        .hint_text(place_text(self.cam.lat, self.cam.lon))
                        .desired_width(PROGRESS_WIDTH_POINTS),
                )
                .labelled_by(label.id);
                ui.end_row();
                let label = ui.label(lang.text("offline-radius"));
                ui.add(
                    egui::Slider::new(&mut dialog.radius_km, RADIUS_KM)
                        .logarithmic(true)
                        .max_decimals(0)
                        .suffix(" km"),
                )
                .labelled_by(label.id);
                ui.end_row();
                if self.explorer.on_earth() {
                    ui.label("");
                    ui.checkbox(&mut dialog.buildings, lang.text("offline-buildings"));
                    ui.end_row();
                }
                // Offered where a country has them.
                let models = self
                    .view_region(Some(dialog.radius_km), dialog.buildings, true)
                    .building_models();
                if !models.is_empty() {
                    let names: Vec<_> = models
                        .iter()
                        .map(|model| lang.text(model.name_key).to_string())
                        .collect();
                    ui.label("");
                    ui.checkbox(
                        &mut dialog.models,
                        lang.format("offline-models", &[("names", names.join(", ").into())]),
                    );
                    ui.end_row();
                }
            });
        let region = self.view_region(Some(dialog.radius_km), dialog.buildings, dialog.models);
        if dialog
            .planned
            .as_ref()
            .is_none_or(|(made, _)| *made != region)
        {
            dialog.planned = Some((region, packs::plan(&region)));
        }
        let Some((_, plan)) = &dialog.planned else {
            return;
        };
        ui.label(
            RichText::new(lang.format(
                "offline-plan",
                &[
                    ("tiles", plan.tiles().into()),
                    ("size", cache_size_text(plan.estimated_bytes()).into()),
                    (
                        "metres",
                        format!("{:.0}", plan.imagery_pixel_m(region.lat)).into(),
                    ),
                ],
            ))
            .size(SMALL_PRINT_POINTS)
            .weak(),
        );
        if region.world == Body::Earth && dialog.buildings && !plan.has_buildings() {
            ui.label(
                RichText::new(lang.text("offline-buildings-wide"))
                    .size(SMALL_PRINT_POINTS)
                    .weak(),
            );
        }
        if !region.building_models().is_empty() {
            let size = cache_size_text(packs::MAX_MODEL_BYTES);
            ui.label(
                RichText::new(lang.format("offline-models-size", &[("size", size.into())]))
                    .size(SMALL_PRINT_POINTS)
                    .weak(),
            );
        }
        if ui.button(lang.text("offline-download")).clicked() {
            self.run_reporting(
                "offline.save",
                json!({"name": dialog.name.trim(), "radius_km": dialog.radius_km,
                       "buildings": dialog.buildings, "models": dialog.models}),
            );
            dialog.name.clear();
        }
    }

    fn offline_row(&mut self, ui: &mut Ui, pack: &PackInfo, removing: &mut Option<u64>) {
        let lang = self.lang;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.strong(&pack.name);
            if pack.region.world != Body::Earth {
                let world = globecraft_core::world_facts::name(lang, pack.region.world);
                ui.label(world.to_string());
            }
            ui.label(
                RichText::new(lang.format(
                    "offline-size",
                    &[
                        ("radius", format!("{:.0}", pack.region.radius_km).into()),
                        ("size", cache_size_text(pack.bytes).into()),
                    ],
                ))
                .size(SMALL_PRINT_POINTS)
                .weak(),
            );
        });
        ui.horizontal(|ui| {
            match pack.state {
                PackState::Downloading => {
                    ui.add(
                        egui::ProgressBar::new(pack.done as f32 / pack.tiles.max(1) as f32)
                            .desired_width(PROGRESS_WIDTH_POINTS)
                            .text(format!("{} / {}", pack.done, pack.tiles)),
                    );
                    if ui.button(lang.text("offline-stop")).clicked() {
                        self.run_reporting("offline.stop", json!({"id": pack.id}));
                    }
                    if self.settings.offline {
                        ui.weak(lang.text("offline-waiting"));
                    }
                }
                PackState::Complete => {}
                PackState::Incomplete => {
                    ui.weak(lang.text("offline-incomplete"));
                    if ui.button(lang.text("offline-resume")).clicked() {
                        self.run_reporting("offline.resume", json!({"id": pack.id}));
                    }
                }
            }
            if ui.button(lang.text("offline-show")).clicked() {
                self.run_reporting("offline.show", json!({"id": pack.id}));
            }
            // Asked twice: a region can be a long download.
            if *removing == Some(pack.id) {
                if ui
                    .button(
                        RichText::new(lang.text("offline-remove-sure"))
                            .color(ui.visuals().error_fg_color),
                    )
                    .clicked()
                {
                    *removing = None;
                    self.run_reporting("offline.remove", json!({"id": pack.id}));
                }
                if ui.button(lang.text("offline-keep")).clicked() {
                    *removing = None;
                }
            } else if ui.button(lang.text("offline-remove")).clicked() {
                *removing = Some(pack.id);
            }
        });
    }
}
