//! The street-level photo nearest to a place, asked of the services: for a place
//! whose tiles are not in memory (the figure dropped from high up, `photo.near`).
use super::{METRES_PER_DEGREE, Photo, dates};
use std::sync::{Arc, Mutex};

/// Looked for this near first, then this near (metres): where photos are dense a wide
/// search answers with any of them, not the nearest.
const REACHES_M: [f64; 2] = [30.0, 400.0];
const MAX_PHOTOS: usize = 100;
const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// A flat photo counts as this much farther than a 360° one (metres).
const FLAT_M: f64 = 60.0;

type Found = Option<Result<Option<Photo>, crate::Error>>;

/// A search for the photo nearest to a place, in the background.
pub struct NearPick {
    found: Arc<Mutex<Found>>,
    place: (f64, f64),
}

impl NearPick {
    /// Starts looking; `repaint` is called when it is done, either way.
    pub fn start(
        runtime: &crate::runtime::ServiceRuntime,
        (lat, lon): (f64, f64),
        repaint: impl Fn() + Send + 'static,
    ) -> Self {
        let found: Arc<Mutex<Found>> = Arc::default();
        let slot = Arc::clone(&found);
        runtime.spawn(async move {
            let result = nearest(lat, lon).await;
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(result);
            }
            repaint();
        });
        Self {
            found,
            place: (lat, lon),
        }
    }

    /// The place looked around.
    pub fn place(&self) -> (f64, f64) {
        self.place
    }

    /// The photo, or that there is none, once known; handed over once.
    pub fn take(&self) -> Found {
        self.found.lock().ok()?.take()
    }
}

async fn nearest(lat: f64, lon: f64) -> Result<Option<Photo>, crate::Error> {
    let mapillary = crate::keys::get(crate::keys::MAPILLARY).is_some();
    let mut failed = None;
    for reach in REACHES_M {
        let mut photos = Vec::new();
        match ask(&panoramax_address(lat, lon, reach)).await {
            Ok(answer) => photos.extend(dates::panoramax(&answer)),
            Err(error) => failed = Some(error),
        }
        if mapillary {
            match ask(&mapillary_address(lat, lon, reach)).await {
                Ok(answer) => photos.extend(dates::mapillary(&answer)),
                Err(error) => failed = Some(error),
            }
        }
        if let Some(photo) = best((lat, lon), photos) {
            return Ok(Some(photo));
        }
    }
    failed.map_or(Ok(None), Err)
}

fn panoramax_address(lat: f64, lon: f64, reach_m: f64) -> String {
    format!(
        "https://api.panoramax.xyz/api/search?place_position={lon:.6},{lat:.6}&place_distance=0-{reach_m:.0}&limit={MAX_PHOTOS}"
    )
}

fn mapillary_address(lat: f64, lon: f64, reach_m: f64) -> String {
    let up = reach_m / METRES_PER_DEGREE;
    let aside = up / lat.to_radians().cos().max(0.01);
    dates::mapillary_images([lon - aside, lat - up, lon + aside, lat + up], MAX_PHOTOS)
}

async fn ask(address: &str) -> Result<serde_json::Value, crate::Error> {
    let client = crate::http::client(crate::http::Policy::StreetPhotos)?;
    let address = crate::keys::fill(address)?;
    let bytes = crate::http::body(client.get(&address), MAX_BYTES)
        .await
        .map_err(crate::keys::redact_error)?;
    crate::http::parse_json(bytes).await
}

/// The photo nearest to a place, a 360° one before a flat one a little nearer.
pub fn best(at: (f64, f64), photos: impl IntoIterator<Item = Photo>) -> Option<Photo> {
    let rating = |photo: &Photo| {
        let east = (photo.lon - at.1) * at.0.to_radians().cos();
        let metres = east.hypot(photo.lat - at.0) * METRES_PER_DEGREE;
        metres + if photo.panorama { 0.0 } else { FLAT_M }
    };
    photos
        .into_iter()
        .map(|photo| (rating(&photo), photo))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, photo)| photo)
}

#[cfg(test)]
mod tests {
    use super::super::PhotoSource;
    use super::*;

    #[test]
    fn a_360_degree_photo_goes_before_a_flat_one_a_little_nearer() {
        let photo = |id: &str, north_m: f64, panorama: bool| Photo {
            source: PhotoSource::Panoramax,
            id: id.into(),
            lat: 50.0 + north_m / METRES_PER_DEGREE,
            lon: 11.0,
            heading_deg: None,
            panorama,
            taken_ms: None,
        };
        let id = |photos: Vec<Photo>| best((50.0, 11.0), photos).map(|photo| photo.id.to_string());
        let near_flat = photo("flat", 5.0, false);
        assert_eq!(
            id(vec![near_flat.clone(), photo("round", 30.0, true)]).as_deref(),
            Some("round")
        );
        assert_eq!(
            id(vec![near_flat, photo("round", 90.0, true)]).as_deref(),
            Some("flat")
        );
        assert_eq!(id(Vec::new()), None);
    }
}
