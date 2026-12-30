//! The photos shown last and the one likely next, kept so a step to them is at once.
use super::{Photo, PhotoDetails, details};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The photos kept: a 2,048 × 1,024 picture is 8 MB.
const KEPT: usize = 6;
/// A connection that broke before an answer came is tried again after this.
const AGAIN_AFTER: std::time::Duration = std::time::Duration::from_millis(400);

#[derive(Default)]
struct Recent {
    /// The newest last.
    kept: VecDeque<Arc<PhotoDetails>>,
    /// Being fetched ahead.
    coming: Vec<Photo>,
}

static RECENT: Mutex<Option<Recent>> = Mutex::new(None);

fn recent() -> MutexGuard<'static, Option<Recent>> {
    RECENT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn same(a: &Photo, b: &Photo) -> bool {
    a.source == b.source && a.id == b.id
}

impl Recent {
    fn get(&self, photo: &Photo) -> Option<Arc<PhotoDetails>> {
        self.kept
            .iter()
            .find(|held| same(&held.photo, photo))
            .cloned()
    }

    fn keep(&mut self, details: Arc<PhotoDetails>) {
        self.kept.retain(|held| !same(&held.photo, &details.photo));
        self.kept.push_back(details);
        while self.kept.len() > KEPT {
            self.kept.pop_front();
        }
    }
}

/// `photo`'s details: kept, or fetched and kept.
pub(super) async fn or_fetch(photo: Photo) -> Result<Arc<PhotoDetails>, crate::Error> {
    if let Some(held) = recent().as_ref().and_then(|recent| recent.get(&photo)) {
        return Ok(held);
    }
    let found = match details(photo.clone()).await {
        // Nothing was answered: underway one more try mostly succeeds.
        Err(crate::Error::Http(error)) if error.is_connect() || error.is_request() => {
            tokio::time::sleep(AGAIN_AFTER).await;
            details(photo).await?
        }
        answer => answer?,
    };
    let found = Arc::new(found);
    recent().get_or_insert_default().keep(Arc::clone(&found));
    Ok(found)
}

/// Fetches `photo` ahead of a step to it, unless it is here or on its way.
pub fn prefetch(runtime: &crate::runtime::ServiceRuntime, photo: &Photo) {
    {
        let mut recent = recent();
        let recent = recent.get_or_insert_default();
        if recent.get(photo).is_some() || recent.coming.iter().any(|ahead| same(ahead, photo)) {
            return;
        }
        recent.coming.push(photo.clone());
    }
    let photo = photo.clone();
    runtime.spawn(async move {
        // A failure shows when the photo is stepped to.
        let _ = or_fetch(photo.clone()).await;
        if let Some(recent) = recent().as_mut() {
            recent.coming.retain(|ahead| !same(ahead, &photo));
        }
    });
}

/// Lets go of the kept photos (the view of them closed).
pub fn forget_recent() {
    *recent() = None;
}

#[cfg(test)]
mod tests {
    use super::super::{PhotoSource, Picture};
    use super::*;

    fn photo(id: &str) -> Photo {
        Photo {
            source: PhotoSource::Panoramax,
            id: id.into(),
            lat: 0.0,
            lon: 0.0,
            heading_deg: None,
            panorama: true,
            taken_ms: None,
        }
    }

    #[test]
    fn the_last_photos_are_kept() {
        let mut recent = Recent::default();
        for index in 0..KEPT + 2 {
            recent.keep(Arc::new(PhotoDetails {
                picture: Picture {
                    width: 0,
                    height: 0,
                    rgba: Vec::new(),
                },
                sharp: None,
                author: None,
                licence: String::new(),
                field_deg: None,
                photo: photo(&index.to_string()),
                previous: None,
                next: None,
                near: Vec::new(),
            }));
        }
        assert_eq!(recent.kept.len(), KEPT);
        assert!(recent.get(&photo("1")).is_none());
        assert!(recent.get(&photo("2")).is_some());
    }
}
