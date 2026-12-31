//! What came with a KML file and what could not be taken over, by name: shown after
//! taking over Google Earth's places, and after opening any file that holds more than
//! GlobeCraft reads.
use super::surface::{Surface, Width};
use super::theme::semibold;
use crate::app::App;
use eframe::egui::{self, RichText};
use globecraft_core::placemark::{PlaceItem, Places};
use globecraft_data::kml::{LeftOut, Why};
use std::path::{Path, PathBuf};

/// Names listed of each kind; the rest is counted.
const MAX_NAMES: usize = 200;
const LIST_HEIGHT_POINTS: f32 = 260.0;

/// What a file gave.
pub(in crate::app) struct TakenOver {
    path: PathBuf,
    /// How many of each: a translation key and a count.
    came: Vec<(&'static str, usize)>,
    left_out: Vec<LeftOut>,
}

/// How many of each kind of place `places` holds.
fn counts(places: &Places) -> Vec<(&'static str, usize)> {
    let mut counts = [
        ("kml-came-places", 0),
        ("kml-came-paths", 0),
        ("kml-came-pictures", 0),
        ("kml-came-tours", 0),
        ("kml-came-links", 0),
        ("kml-came-folders", 0),
        ("kml-came-models", 0),
        ("kml-came-photos", 0),
        ("kml-came-screen", 0),
    ];
    places.walk(|_, node| {
        let kind = match &node.item {
            PlaceItem::Marker(pm) if pm.photo.is_some() => 7,
            PlaceItem::Marker(_) => 0,
            PlaceItem::Path(_) => 1,
            PlaceItem::Overlay(_) => 2,
            PlaceItem::Screen(_) => 8,
            PlaceItem::Model(_) => 6,
            PlaceItem::Tour(_) => 3,
            PlaceItem::Folder { link: Some(_), .. } => 4,
            PlaceItem::Folder { .. } => 5,
        };
        counts[kind].1 += 1;
    });
    counts.into_iter().filter(|(_, count)| *count > 0).collect()
}

impl App {
    /// `places.googleEarth`: opens a copy of the places Google Earth Pro keeps on this
    /// computer.
    pub(in crate::app) fn take_over_google_earth(&mut self) -> Result<serde_json::Value, String> {
        let from = globecraft_data::google_earth::my_places()
            .ok_or_else(|| self.lang.text("kml-google-earth-none").to_owned())?;
        self.take_over(&from)
    }

    /// Opens a copy of the places in `from`, and tells what came once they are here.
    pub(in crate::app) fn take_over(&mut self, from: &Path) -> Result<serde_json::Value, String> {
        let folder = PathBuf::from(&self.settings.kml_dir);
        let copy = globecraft_data::google_earth::copy_into(from, &folder)
            .map_err(|error| error.to_string())?;
        self.load_kml_from(&copy);
        self.places.tell_of = Some(copy.clone());
        Ok(serde_json::json!({"from": from, "copy": copy}))
    }

    /// `places` of the file at `path` are here: tells what came when that was asked
    /// for, or when not everything did.
    pub(in crate::app) fn tell_taken_over(
        &mut self,
        path: &Path,
        places: &Places,
        left_out: Vec<LeftOut>,
    ) {
        let asked = self.places.tell_of.take_if(|asked| asked == path).is_some();
        if asked || !left_out.is_empty() {
            self.windows.taken_over = Some(TakenOver {
                path: path.to_owned(),
                came: counts(places),
                left_out,
            });
        }
    }

    pub(in crate::app) fn taken_over_window(&mut self, ctx: &egui::Context) {
        let Some(told) = &self.windows.taken_over else {
            return;
        };
        let lang = self.lang;
        let title = lang.text("kml-taken-title");
        let (open, _) =
            Surface::dialog("kml-taken-over", title, Width::Medium).show(ctx, lang, |ui| {
                ui.weak(told.path.display().to_string());
                ui.add_space(6.0);
                for (key, count) in &told.came {
                    ui.label(lang.format(key, &[("count", (*count).into())]));
                }
                if told.left_out.is_empty() {
                    ui.add_space(6.0);
                    ui.label(lang.text("kml-taken-all"));
                    return;
                }
                ui.add_space(8.0);
                let heading =
                    lang.format("kml-left-heading", &[("count", told.left_out.len().into())]);
                ui.label(RichText::new(heading).font(semibold(13.0)));
                ui.label(lang.text("kml-left-help"));
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .max_height(LIST_HEIGHT_POINTS)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for why in Why::ALL {
                            let names: Vec<&str> = (told.left_out.iter())
                                .filter(|entry| entry.why == why)
                                .map(|entry| entry.name.as_str())
                                .collect();
                            if names.is_empty() {
                                continue;
                            }
                            let count = names.len();
                            egui::CollapsingHeader::new(
                                lang.format(why.name_key(), &[("count", count.into())]),
                            )
                            .default_open(count <= 12)
                            .show(ui, |ui| {
                                for name in names.iter().take(MAX_NAMES) {
                                    ui.label(if name.is_empty() {
                                        lang.text("kml-left-unnamed")
                                    } else {
                                        name
                                    });
                                }
                                if count > MAX_NAMES {
                                    ui.weak(lang.format(
                                        "kml-left-more",
                                        &[("count", (count - MAX_NAMES).into())],
                                    ));
                                }
                            });
                        }
                    });
            });
        if !open {
            self.windows.taken_over = None;
        }
    }
}
