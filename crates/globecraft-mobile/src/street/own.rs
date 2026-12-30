//! One's own photos on the phone's map, and sending them to Panoramax.
use crate::Globe;
use globecraft_data::street_photos::dates::day;
use globecraft_data::street_photos::own::{self, Added};
use globecraft_data::street_photos::upload::{Account, LICENCE, Uploader};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub(crate) struct OwnPhotos {
    uploader: Uploader,
    /// Files are being read.
    adding: bool,
    read: Arc<Mutex<Option<Result<Added, String>>>>,
    /// What became of the last ones.
    added: Option<Result<Added, String>>,
}

impl Globe {
    /// The user's own photos, and how the sending stands.
    pub fn own_photos(&mut self) -> Value {
        let state = &mut self.own_photos;
        if let Some(added) = state.read.lock().ok().and_then(|mut read| read.take()) {
            state.adding = false;
            state.added = Some(added);
            self.changed = true;
        }
        let on_map = own::snapshot();
        let days = (on_map.iter())
            .flat_map(|snapshot| &snapshot.tiles)
            .flat_map(|tile| tile.photos.iter().map(day));
        let photos: Vec<Value> = (own::list().iter())
            .zip(days)
            .map(|(photo, day)| {
                json!({
                    "id": photo.id, "title": photo.title(), "lat": photo.lat, "lon": photo.lon,
                    "round": photo.panorama, "placed": photo.placed, "sent": photo.sent,
                    "day": day,
                })
            })
            .collect();
        let refused = |list: &[(String, String)]| {
            (list.iter())
                .map(|(file, error)| json!({"file": file, "error": error}))
                .collect::<Vec<_>>()
        };
        let added = state.added.as_ref().map(|added| match added {
            Ok(added) => {
                let files: Vec<(String, String)> = (added.refused.iter())
                    .map(|(path, error)| {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        (name.into_owned(), error.clone())
                    })
                    .collect();
                json!({
                    "count": added.photos.len(), "placed": added.placed,
                    "refused": refused(&files),
                    "first": added.photos.first().map(|photo| [photo.lat, photo.lon]),
                })
            }
            Err(error) => json!({"count": 0, "placed": 0, "error": error}),
        });
        let uploader = &state.uploader;
        let account = match uploader.account() {
            None | Some(Account::None) => json!({}),
            Some(Account::Asked(page)) => json!({"page": page}),
            Some(Account::Connected(name)) => json!({"name": name}),
        };
        let progress = uploader.progress().map(|progress| {
            json!({
                "done": progress.done, "all": progress.all, "finished": progress.finished,
                "refused": refused(&progress.refused), "error": progress.error,
            })
        });
        json!({
            "photos": photos, "adding": state.adding, "added": added, "account": account,
            "asking": uploader.asking(), "error": uploader.error(), "progress": progress,
            "licence": LICENCE,
        })
    }

    /// Reads the picture files `paths` in the background; those that do not know their
    /// place stand where one looks at the map.
    pub fn add_own_photos(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() || self.own_photos.adding {
            return;
        }
        let at = (self.cam.lat, self.cam.lon);
        let read = Arc::clone(&self.own_photos.read);
        self.own_photos.adding = true;
        self.own_photos.added = None;
        self.runtime.handle().spawn_blocking(move || {
            let added = own::add(&paths, at).map_err(|error| error.to_string());
            if let Ok(mut read) = read.lock() {
                *read = Some(added);
            }
        });
    }

    /// Puts one where one looks at the map, turned as the map is.
    pub fn place_own_photo(&mut self, id: &str) -> bool {
        self.changed = true;
        let (at, heading) = ((self.cam.lat, self.cam.lon), self.cam.heading as f32);
        matches!(own::place_at(id, at, Some(heading)), Ok(Some(_)))
    }

    /// Takes one off the map: the path of its file.
    pub fn remove_own_photo(&mut self, id: &str) -> Option<String> {
        let path = own::get(id)?.path;
        self.changed = true;
        own::remove(id).ok()?;
        Some(path.to_string_lossy().into_owned())
    }

    /// Looks which Panoramax account is connected (`look`), asks for a page to connect one
    /// (`connect`), or forgets it (`disconnect`).
    pub fn own_account(&mut self, what: &str) {
        let uploader = &self.own_photos.uploader;
        match what {
            "look" => uploader.look(&self.runtime, || {}),
            "connect" => uploader.connect(&self.runtime, || {}),
            _ => {
                if let Err(error) = uploader.disconnect() {
                    globecraft_data::log_line!("Panoramax account: {error}");
                }
            }
        }
    }

    /// Sends those not sent yet as one set called `title`. Only after the user has said
    /// that they are theirs and may be published.
    pub fn send_own_photos(&mut self, title: &str) -> bool {
        let unsent = (own::list().into_iter())
            .filter(|photo| photo.sent.is_none())
            .collect();
        let uploader = &self.own_photos.uploader;
        uploader.send(&self.runtime, title.to_owned(), unsent, || {})
    }
}
