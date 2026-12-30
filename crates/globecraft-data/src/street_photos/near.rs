//! The street-level photo nearest to a place, asked of the services: for a place
//! whose tiles are not in memory (the figure dropped from high up, `photo.near`).
use super::filter::PhotoFilter;
use super::walk::apart;
use super::{METRES_PER_DEGREE, Photo, dates};
use std::sync::{Arc, Mutex};

/// Looked for this near first, then this near (metres): where photos are dense a wide
/// search answers with any of them, not the nearest.
const REACHES_M: [f64; 2] = [30.0, 400.0];
const MAX_PHOTOS: usize = 100;
const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// A flat photo counts as this much farther than a 360° one (metres).
const FLAT_M: f64 = 60.0;

/// A place looked at is seen badly from nearer than this (metres), and each metre nearer
/// counts as so many farther.
const TOO_NEAR_M: f64 = 6.0;
const TOO_NEAR_WORTH: f64 = 4.0;
/// A flat photo shows what lies within this angle of the way it looks (degrees).
const FLAT_SHOWS_DEG: f64 = 28.0;

/// What photo one wants.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wish {
    /// The place to stand at, or to look at.
    pub place: (f64, f64),
    /// The place is a house or a sight to look at, not a street to stand in.
    pub look: bool,
    pub filter: PhotoFilter,
    /// No farther than this (metres); `None`: as far as a figure let go is brought.
    pub within_m: Option<f64>,
}

impl Wish {
    /// A photo to stand at a place.
    pub fn stand(place: (f64, f64)) -> Self {
        Self {
            place,
            ..Self::default()
        }
    }
}

type Found = Option<Result<Option<Photo>, crate::Error>>;

/// A search for the photo nearest to a place, in the background.
pub struct NearPick {
    found: Arc<Mutex<Found>>,
    wish: Wish,
}

impl NearPick {
    /// Starts looking; `repaint` is called when it is done, either way.
    pub fn start(
        runtime: &crate::runtime::ServiceRuntime,
        wish: Wish,
        repaint: impl Fn() + Send + 'static,
    ) -> Self {
        let found: Arc<Mutex<Found>> = Arc::default();
        let slot = Arc::clone(&found);
        runtime.spawn(async move {
            let result = nearest(wish).await;
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(result);
            }
            repaint();
        });
        Self { found, wish }
    }

    /// What is looked for.
    pub fn wish(&self) -> Wish {
        self.wish
    }

    /// The photo, or that there is none, once known; handed over once.
    pub fn take(&self) -> Found {
        self.found.lock().ok()?.take()
    }
}

async fn nearest(wish: Wish) -> Result<Option<Photo>, crate::Error> {
    let (lat, lon) = wish.place;
    let mapillary = crate::keys::get(crate::keys::MAPILLARY).is_some();
    let mut failed = None;
    let reaches = match wish.within_m {
        Some(metres) => vec![metres],
        // Around a house its street is a little farther than around a place in one.
        None if wish.look => vec![60.0, REACHES_M[1]],
        None => REACHES_M.to_vec(),
    };
    for reach in reaches {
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
        if let Some(photo) = best(&wish, photos) {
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

/// The photo that is best for `wish`: the nearest, a 360° one before a flat one a little
/// nearer; to look at a place one that shows it.
pub fn best(wish: &Wish, photos: impl IntoIterator<Item = Photo>) -> Option<Photo> {
    let at = wish.place;
    let rating = |photo: &Photo| {
        let east = (at.1 - photo.lon) * at.0.to_radians().cos();
        let north = at.0 - photo.lat;
        let metres = east.hypot(north) * METRES_PER_DEGREE;
        let flat = if photo.panorama { 0.0 } else { FLAT_M };
        let near = if wish.look {
            (TOO_NEAR_M - metres).max(0.0) * TOO_NEAR_WORTH
        } else {
            0.0
        };
        metres + flat + near
    };
    let shows = |photo: &Photo| {
        !wish.look || photo.panorama || {
            let toward = bearing((photo.lat, photo.lon), at);
            (photo.heading_deg)
                .is_some_and(|heading| apart(heading.into(), toward) <= FLAT_SHOWS_DEG)
        }
    };
    photos
        .into_iter()
        .filter(|photo| wish.filter.takes(photo) && shows(photo))
        .map(|photo| (rating(&photo), photo))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, photo)| photo)
}

/// The way from one place to another near by, degrees clockwise from north.
pub fn bearing(from: (f64, f64), to: (f64, f64)) -> f64 {
    let east = globecraft_core::math::wrap_lon(to.1 - from.1) * from.0.to_radians().cos();
    east.atan2(to.0 - from.0).to_degrees().rem_euclid(360.0)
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
        let wish = Wish::stand((50.0, 11.0));
        let id = |photos: Vec<Photo>| best(&wish, photos).map(|photo| photo.id.to_string());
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
        // To look at a house: from across the street, and a flat photo only when it shows it.
        let look = Wish { look: true, ..wish };
        let id = |photos: Vec<Photo>| best(&look, photos).map(|photo| photo.id.to_string());
        let (close, across) = (photo("close", 1.0, true), photo("across", 12.0, true));
        assert_eq!(id(vec![close, across]).as_deref(), Some("across"));
        let turned = |heading: f32| Photo {
            heading_deg: Some(heading),
            ..photo("flat", 15.0, false)
        };
        assert_eq!(id(vec![turned(10.0)]), None);
        assert_eq!(id(vec![turned(170.0)]).as_deref(), Some("flat"));
    }
}
