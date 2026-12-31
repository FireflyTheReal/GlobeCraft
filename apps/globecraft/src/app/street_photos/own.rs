//! One's own street photos (`photo.own`): the window that lists them, adding files, and
//! sending them to Panoramax with an account of one's own.
use crate::app::App;
use crate::app::ui::icons;
use crate::app::ui::surface::{Surface, Width};
use eframe::egui;
use globecraft_core::commands::params::PlaceOwnPhoto;
use globecraft_core::placemark::PlaceItem;
use globecraft_data::street_photos::own::{self, Added};
use globecraft_data::street_photos::standing;
use globecraft_data::street_photos::upload::{Account, INSTANCE, LICENCE, Uploader};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

/// The list is this high at most (points); longer it scrolls.
const LIST_POINTS: f32 = 260.0;
const PICTURES: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

/// The window, and what is under way in it.
#[derive(Default)]
pub(in crate::app) struct OwnPhotos {
    open: bool,
    uploader: Uploader,
    /// The account was asked about since the window opened.
    asked: bool,
    /// The user says the photos are theirs to publish.
    agreed: bool,
    adding: Option<Receiver<Result<Added, String>>>,
    /// What became of the last files added.
    added: Option<Added>,
}

/// What was pressed in the window.
enum Pressed {
    Run(&'static str, Value),
    Open(String),
    Connect,
    Check,
    Disconnect,
    Send,
}

impl App {
    /// `photo.own`: opens or closes the window.
    pub(super) fn own_photos_shown(&mut self, on: Option<bool>) -> Value {
        let own = &mut self.map_data.photos.own;
        own.open = on.unwrap_or(!own.open);
        own.asked = false;
        own.agreed = false;
        json!({"on": own.open})
    }

    /// `photo.addOwn`: reads the files in the background.
    pub(super) fn add_own_photos(&mut self, path: Option<String>) -> Result<Value, String> {
        let files: Vec<PathBuf> = match path.filter(|path| !path.is_empty()) {
            Some(path) => vec![path.into()],
            None => rfd::FileDialog::new()
                .add_filter("JPEG, PNG, WebP", &PICTURES)
                .set_title(self.lang.text("cmd-photo-add-own"))
                .pick_files()
                .unwrap_or_default(),
        };
        if files.is_empty() {
            return Ok(json!({"adding": 0}));
        }
        if !self.explorer.on_earth() {
            return Err("street-level photos show on the Earth".into());
        }
        let count = files.len();
        let at = (self.cam.lat, self.cam.lon);
        let (sender, receiver) = channel();
        let ctx = self.ctx.clone();
        self.runtime.handle().spawn_blocking(move || {
            let _ = sender.send(own::add(&files, at).map_err(|error| error.to_string()));
            ctx.request_repaint();
        });
        self.map_data.photos.own.adding = Some(receiver);
        Ok(json!({"adding": count}))
    }

    /// Takes the files once they are read; a single one is shown.
    pub(super) fn poll_own_photos(&mut self) {
        let Some(result) =
            (self.map_data.photos.own.adding.as_ref()).and_then(|adding| adding.try_recv().ok())
        else {
            return;
        };
        self.map_data.photos.own.adding = None;
        match result {
            Ok(added) => {
                if !added.photos.is_empty() {
                    self.settings
                        .set_layer_visible(globecraft_core::layers::MapLayer::StreetPhotos, true);
                }
                let count = added.photos.len();
                self.status = (self.lang).format("own-photos-added", &[("count", count.into())]);
                self.map_data.photos.own.open = true;
                if let [photo] = added.photos.as_slice() {
                    let place = json!({"lat": photo.lat, "lon": photo.lon, "altitude_km": 0.6});
                    self.run_reporting("camera.flyTo", place);
                }
                self.map_data.photos.own.added = Some(added);
            }
            Err(error) => {
                self.status = (self.lang).format("photo-error", &[("error", error.into())]);
            }
        }
    }

    /// `photo.placeOwn`
    pub(super) fn place_own_photo(&mut self, asked: &PlaceOwnPhoto) -> Result<Value, String> {
        globecraft_core::coordinates::validate_coordinates(asked.lat, asked.lon)
            .map_err(|error| error.to_string())?;
        let heading = asked.heading_deg.map(|deg| deg as f32);
        let placed = own::place_at(&asked.id, (asked.lat, asked.lon), heading);
        let photo = (placed.map_err(|error| error.to_string())?).ok_or("no such photo")?;
        self.map_data.photos.own_changed();
        Ok(json!({"id": photo.id, "lat": photo.lat, "lon": photo.lon}))
    }

    /// `photo.removeOwn`
    pub(super) fn remove_own_photo(&mut self, id: &str) -> Result<Value, String> {
        if !own::remove(id).map_err(|error| error.to_string())? {
            return Err("no such photo".into());
        }
        let photos = &mut self.map_data.photos;
        photos.own_changed();
        if (photos.selected.as_ref()).is_some_and(|selected| *selected.photo.id == *id) {
            photos.selected = None;
        }
        Ok(Value::Null)
    }

    /// `places.photo`: a photo standing in the landscape (KML) in the photo viewer.
    pub(in crate::app) fn show_place_photo(&mut self, name: Option<&str>) -> Result<Value, String> {
        let standing =
            |item: &PlaceItem| matches!(item, PlaceItem::Marker(pm) if pm.photo.is_some());
        let id =
            (self.named_or_selected(name, standing)).ok_or("select a photo in Places first")?;
        let node = self.places.items.find(id).ok_or("the place is gone")?;
        if node.world != globecraft_core::body::Body::Earth {
            return Err("photos are shown on the Earth".into());
        }
        let PlaceItem::Marker(place) = &node.item else {
            return Err("select a photo in Places first".into());
        };
        let photo = standing::photo(place).ok_or("the place has no photo")?;
        self.go_to_world(globecraft_core::body::Body::Earth);
        Ok(self.land_on(photo))
    }

    /// Shows one of the user's photos large.
    fn show_own_photo(&mut self, id: &str) {
        let photo = (own::snapshot().iter())
            .flat_map(|snapshot| &snapshot.tiles)
            .flat_map(|tile| &tile.photos)
            .find(|photo| *photo.id == *id)
            .cloned();
        if let Some(photo) = photo {
            self.land_on(photo);
        }
    }

    pub(in crate::app) fn own_photos_window(&mut self, ctx: &egui::Context) {
        self.poll_own_photos();
        if !self.map_data.photos.own.open {
            return;
        }
        let lang = self.lang;
        let wake = {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        };
        let state = &mut self.map_data.photos.own;
        if !std::mem::replace(&mut state.asked, true) {
            state.uploader.look(&self.runtime, wake.clone());
        }
        let (lat, lon, heading) = (self.cam.lat, self.cam.lon, self.cam.heading);
        let photos = own::list();
        let mut pressed: Option<Pressed> = None;
        let mut shown = None;
        let (open, _) = Surface::dialog("own-photos", lang.text("own-photos-title"), Width::Medium)
            .show(ctx, lang, |ui| {
                if photos.is_empty() {
                    ui.label(lang.text("own-photos-none"));
                }
                egui::ScrollArea::vertical()
                    .max_height(LIST_POINTS)
                    .show(ui, |ui| {
                        for photo in &photos {
                            ui.horizontal(|ui| {
                                if icons::icon_button(ui, "eye", lang.text("own-photos-show"))
                                    .clicked()
                                {
                                    shown = Some(photo.id.clone());
                                }
                                let here = lang.text("own-photos-here");
                                if icons::icon_button(ui, "pin", here).clicked() {
                                    let place = json!({"id": photo.id, "lat": lat, "lon": lon,
                                            "heading_deg": heading});
                                    pressed = Some(Pressed::Run("photo.placeOwn", place));
                                }
                                let away = lang.text("cmd-photo-remove-own-help");
                                if icons::icon_button(ui, "delete", away).clicked() {
                                    let id = json!({"id": photo.id});
                                    pressed = Some(Pressed::Run("photo.removeOwn", id));
                                }
                                let mut says = Vec::new();
                                if photo.panorama {
                                    says.push("360°".to_owned());
                                }
                                says.extend(photo.taken_ms.and_then(|ms| {
                                    let time = chrono::DateTime::from_timestamp_millis(ms)?;
                                    Some(time.date_naive().to_string())
                                }));
                                if photo.placed {
                                    says.push(lang.text("own-photos-by-hand").to_owned());
                                }
                                ui.add(egui::Label::new(photo.title()).truncate());
                                ui.weak(says.join(" · "));
                                if let Some(page) = &photo.sent {
                                    ui.hyperlink_to(lang.text("own-photos-sent"), page);
                                }
                            });
                        }
                    });
                if state.adding.is_some() {
                    ui.spinner();
                } else if ui.button(lang.text("own-photos-add")).clicked() {
                    pressed = Some(Pressed::Run("photo.addOwn", json!({})));
                }
                if let Some(added) = &state.added {
                    if added.placed > 0 {
                        let count = added.placed;
                        ui.label(lang.format("own-photos-placed", &[("count", count.into())]));
                    }
                    for (file, error) in &added.refused {
                        let file = file.file_name().unwrap_or_default().to_string_lossy();
                        let says = [
                            ("file", file.into_owned().into()),
                            ("error", error.clone().into()),
                        ];
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            lang.format("own-photos-refused", &says),
                        );
                    }
                }
                ui.separator();
                ui.strong(lang.text("own-photos-panoramax"));
                ui.label(lang.text("own-photos-panoramax-help"));
                let unsent = photos.iter().filter(|photo| photo.sent.is_none()).count();
                if let Some(there) = panoramax(ui, lang, state, unsent) {
                    pressed = Some(there);
                }
            });
        state.open = open;
        match pressed {
            None => {}
            Some(Pressed::Run(id, params)) => self.run_reporting(id, params),
            Some(Pressed::Open(page)) => ctx.open_url(egui::OpenUrl::new_tab(page)),
            Some(Pressed::Connect) => state.uploader.connect(&self.runtime, wake),
            Some(Pressed::Check) => state.uploader.look(&self.runtime, wake),
            Some(Pressed::Disconnect) => {
                if let Err(error) = state.uploader.disconnect() {
                    self.status = error.to_string();
                }
            }
            Some(Pressed::Send) => {
                let unsent = photos
                    .into_iter()
                    .filter(|photo| photo.sent.is_none())
                    .collect();
                let date = chrono::Local::now().date_naive().to_string();
                let title = lang.format("own-photos-set-name", &[("date", date.into())]);
                state.uploader.send(&self.runtime, title, unsent, wake);
                state.agreed = false;
            }
        }
        if let Some(id) = shown {
            self.show_own_photo(&id);
        }
    }
}

/// The account and the sending; `unsent` photos are left to send.
fn panoramax(
    ui: &mut egui::Ui,
    lang: globecraft_core::language::Lang,
    state: &mut OwnPhotos,
    unsent: usize,
) -> Option<Pressed> {
    let mut pressed = None;
    let uploader = &state.uploader;
    if let Some(error) = uploader.error() {
        ui.colored_label(
            ui.visuals().error_fg_color,
            lang.format("photo-error", &[("error", error.into())]),
        );
    }
    let asking = uploader.asking();
    match uploader.account() {
        _ if asking => {
            ui.spinner();
        }
        None | Some(Account::None) => {
            if ui.button(lang.text("own-photos-connect")).clicked() {
                pressed = Some(Pressed::Connect);
            }
        }
        Some(Account::Asked(page)) => {
            ui.label(lang.text("own-photos-allow-help"));
            ui.horizontal(|ui| {
                if ui.button(lang.text("own-photos-allow")).clicked() {
                    pressed = Some(Pressed::Open(page));
                }
                if ui.button(lang.text("own-photos-check")).clicked() {
                    pressed = Some(Pressed::Check);
                }
            });
        }
        Some(Account::Connected(name)) => {
            ui.horizontal(|ui| {
                ui.label(lang.format("own-photos-connected", &[("name", name.into())]));
                if ui.button(lang.text("own-photos-disconnect")).clicked() {
                    pressed = Some(Pressed::Disconnect);
                }
                ui.hyperlink(INSTANCE);
            });
            let progress = uploader.progress();
            let running = progress.as_ref().is_some_and(|progress| !progress.finished);
            if unsent > 0 && !running {
                let agree = lang.format("own-photos-agree", &[("licence", LICENCE.into())]);
                ui.checkbox(&mut state.agreed, agree);
                let count = unsent;
                let send = lang.format("own-photos-send", &[("count", count.into())]);
                if ui
                    .add_enabled(state.agreed, egui::Button::new(send))
                    .clicked()
                {
                    pressed = Some(Pressed::Send);
                }
            }
            if let Some(progress) = progress {
                let id = if progress.finished {
                    "own-photos-done"
                } else {
                    "own-photos-sending"
                };
                let says = [("done", progress.done.into()), ("all", progress.all.into())];
                ui.horizontal(|ui| {
                    if running {
                        ui.spinner();
                    }
                    ui.label(lang.format(id, &says));
                });
                for (file, error) in progress.refused {
                    let says = [("file", file.into()), ("error", error.into())];
                    ui.label(lang.format("own-photos-refused", &says));
                }
                if let Some(error) = progress.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
            }
        }
    }
    pressed
}
