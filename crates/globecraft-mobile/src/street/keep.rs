//! The photo of another day beside the one shown, a photo as a picture to share, and as a
//! link.
use super::{Aim, Seen, Shown};
use crate::Globe;
use globecraft_core::view_link::{PhotoLink, ViewLink};
use globecraft_data::street_photos::dates::{Dates, day};
use globecraft_data::street_photos::{Looking, Photo, PhotoPick, PhotoSource, Picture, gather};
use globecraft_render::panorama;
use globecraft_render::panorama::still::{Layer, still, stitched};
use globecraft_render::panorama::tone::Tone;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// A picture to share has about so many pixels from top to bottom of what is seen.
const STILL_HIGH_PX: f32 = 2_000.0;
/// Down from the height a link to a photo looks at the map from (km).
const LINK_ALTITUDE_KM: f64 = 0.12;

/// The same spot on another day.
pub(super) struct Compare {
    pick: PhotoPick,
    pub(super) shown: Option<Shown>,
    failed: bool,
    pub(super) revision: u32,
}

impl Compare {
    pub(super) fn update(&mut self, even_light: bool) {
        match self.pick.take() {
            Some(Ok(details)) => {
                self.shown = Some(Shown::new(details, even_light));
                self.revision += 1;
            }
            Some(Err(_)) => self.failed = true,
            None => {}
        }
    }

    pub(super) fn told(&self) -> Value {
        let photo = self.shown.as_ref().map(Shown::photo);
        json!({
            "revision": self.revision, "failed": self.failed,
            "day": photo.and_then(day), "round": photo.is_some_and(|photo| photo.panorama),
        })
    }
}

/// A picture being made for sharing.
#[derive(Clone, Default)]
pub(super) struct Still(Arc<Mutex<Option<Result<Picture, String>>>>);

impl Still {
    /// Whether it is there to take, or failed.
    pub(super) fn done(&self) -> Option<bool> {
        let slot = self.0.lock().ok()?;
        slot.as_ref().map(Result::is_ok)
    }

    pub(super) fn take(&self) -> Option<Picture> {
        self.0.lock().ok()?.take()?.ok()
    }
}

impl Globe {
    /// Shows the photo of the same spot from `date` beside the one shown; without a date
    /// that ends. Whether it began.
    pub fn compare_street(&mut self, date: Option<&str>) -> bool {
        let Some(street) = &mut self.street else {
            return false;
        };
        let before = street.compare.take().map_or(0, |compare| compare.revision);
        let days = (street.shown.as_ref())
            .and_then(|shown| shown.dates.as_ref().and_then(Dates::get)?.ok())
            .unwrap_or_default();
        let photo = date.and_then(|date| {
            (days.into_iter()).find(|photo| day(photo).is_some_and(|day| day == date))
        });
        let Some(photo) = photo else {
            return false;
        };
        street.compare = Some(Compare {
            pick: PhotoPick::start(&self.runtime, photo, || {}),
            shown: None,
            failed: false,
            revision: before,
        });
        true
    }

    /// Begins to make a picture of what `seen` shows, from the sharpest there is;
    /// `street_state` tells when it can be taken.
    pub fn still_street(&mut self, seen: Seen) -> bool {
        let even_light = self.street_view.even_light;
        let Some(street) = &mut self.street else {
            return false;
        };
        let Some(shown) = &street.shown else {
            return false;
        };
        let details = Arc::clone(&shown.details);
        let made = Still::default();
        street.still = Some(made.clone());
        let look = seen.look();
        let scale = STILL_HIGH_PX / seen.height.max(1.0);
        let size = (
            (seen.width * scale) as u32,
            (seen.height * scale).max(1.0) as u32,
        );
        let round = details.photo.panorama;
        let rect = seen.rect();
        let handle = self.runtime.handle().clone();
        self.runtime.spawn(async move {
            let pieces = match details.sharp.clone() {
                Some(sharp) => gather(sharp, |grid| {
                    let seen = |piece: &_| {
                        !panorama::mesh(look, rect, panorama::part(grid, *piece))
                            .1
                            .is_empty()
                    };
                    (panorama::pieces(grid))
                        .filter(|piece| !round || seen(piece))
                        .collect()
                })
                .await
                .ok(),
                None => None,
            };
            let job = move || {
                let mut picture = if round {
                    let mut layers = vec![Layer::whole(&details.picture)];
                    if let Some((grid, pieces)) = &pieces {
                        layers.extend(pieces.iter().map(|(piece, picture)| Layer {
                            picture,
                            part: panorama::part(*grid, *piece),
                        }));
                    }
                    still(look, size, &layers)
                } else {
                    (pieces.as_ref())
                        .and_then(|(grid, pieces)| stitched(*grid, pieces))
                        .unwrap_or_else(|| details.picture.clone())
                };
                if even_light {
                    Tone::of(&details.picture).apply(&mut picture.rgba);
                }
                picture
            };
            let result = handle.spawn_blocking(job).await;
            if let Ok(mut slot) = made.0.lock() {
                *slot = Some(result.map_err(|error| error.to_string()));
            }
        });
        true
    }

    /// The photo's page at its service, looking as `seen` does, and a link that opens it
    /// in GlobeCraft: `{"page", "link"}`.
    pub fn street_link(&self, seen: Seen) -> Option<Value> {
        let shown = self.street.as_ref()?.shown.as_ref()?;
        let photo = shown.photo();
        let round = photo.panorama;
        let looking = Looking {
            bearing_deg: (shown.facing())
                .map(|facing| (facing + if round { seen.yaw_deg } else { 0.0 }).rem_euclid(360.0)),
            yaw_deg: if round { seen.yaw_deg } else { 0.0 },
            pitch_deg: if round { seen.pitch_deg } else { 0.0 },
            field_deg: if round { seen.field_deg } else { 75.0 },
        };
        let link = ViewLink {
            lat: photo.lat,
            lon: photo.lon,
            altitude_km: Some(LINK_ALTITUDE_KM),
            heading_deg: looking.bearing_deg,
            // A file on this phone means nothing elsewhere: its place does.
            photo: (photo.source != PhotoSource::Own).then(|| PhotoLink {
                source: photo.source.code().to_owned(),
                id: photo.id.to_string(),
                bearing_deg: looking.bearing_deg,
                pitch_deg: looking.pitch_deg,
                field_deg: looking.field_deg,
            }),
            ..ViewLink::default()
        };
        Some(json!({"page": photo.page_looking(looking), "link": link.to_link()}))
    }

    /// Opens street view at the photo a GlobeCraft link names; false when it names none.
    pub fn open_street_link(&mut self, text: &str) -> bool {
        let Some((link, photo)) = ViewLink::parse(text)
            .ok()
            .and_then(|link| link.photo.clone().map(|photo| (link, photo)))
        else {
            return false;
        };
        let named = PhotoSource::from_code(&photo.source)
            .filter(|source| *source != PhotoSource::Own)
            .and_then(|source| Photo::named(source, &photo.id, (link.lat, link.lon)));
        let Some(named) = named else {
            return false;
        };
        let mut street = self.new_street();
        street.show(&self.runtime, named);
        street.next_aim = photo.bearing_deg.map(|bearing_deg| Aim {
            bearing_deg,
            pitch_deg: photo.pitch_deg,
            field_deg: Some(photo.field_deg),
        });
        self.street = Some(street);
        true
    }
}
