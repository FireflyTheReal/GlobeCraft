//! The same spot at other times: the photos taken there on other days, asked for when
//! the user opens the list.
use super::{METRES_PER_DEGREE, Photo, PhotoSource, heading, panoramax_time, place, valid_id};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Photos this near stand on the same spot (metres).
const SPOT_M: f64 = 12.0;
/// Photos asked for at most, and the most their descriptions may hold.
const MAX_PHOTOS: usize = 200;
const MAX_BYTES: u64 = 4 * 1024 * 1024;
/// A flat photo stands for its day only when no 360° one is this much farther (metres).
const FLAT_M: f64 = 20.0;

type Found = Option<Result<Vec<Photo>, crate::Error>>;

/// The photos of a spot, on their way or here.
pub struct Dates {
    found: Arc<Mutex<Found>>,
}

impl Dates {
    /// Starts looking around `photo`; `repaint` is called when it is done, either way.
    pub fn start(
        runtime: &crate::runtime::ServiceRuntime,
        photo: Photo,
        repaint: impl Fn() + Send + 'static,
    ) -> Self {
        let found: Arc<Mutex<Found>> = Arc::default();
        let slot = Arc::clone(&found);
        runtime.spawn(async move {
            let result = look(&photo).await;
            if let Err(error) = &result {
                crate::log_line!("Photos of other days did not load: {error}");
            }
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(result);
            }
            repaint();
        });
        Self { found }
    }

    /// One photo for each day, the newest first; `None` while they are looked for, and
    /// an error's text when they could not be.
    pub fn get(&self) -> Option<Result<Vec<Photo>, String>> {
        match self.found.lock().ok()?.as_ref()? {
            Ok(photos) => Some(Ok(photos.clone())),
            Err(error) => Some(Err(error.to_string())),
        }
    }
}

/// The day (UTC) a photo was taken, as `2026-10-02`.
pub fn day(photo: &Photo) -> Option<String> {
    let taken = chrono::DateTime::from_timestamp_millis(photo.taken_ms?)?;
    Some(taken.date_naive().to_string())
}

/// What is asked of Mapillary about a photo's place.
pub(super) const MAPILLARY_FIELDS: &str =
    "id,captured_at,computed_geometry,geometry,computed_compass_angle,compass_angle,is_pano";

/// The address of Mapillary's photos in a box (west, south, east, north).
pub(super) fn mapillary_images([west, south, east, north]: [f64; 4], limit: usize) -> String {
    format!(
        "https://graph.mapillary.com/images?bbox={west:.6},{south:.6},{east:.6},{north:.6}&fields={MAPILLARY_FIELDS}&limit={limit}&access_token={{key:mapillary}}"
    )
}

async fn look(photo: &Photo) -> Result<Vec<Photo>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::StreetPhotos)?;
    let address = match photo.source {
        PhotoSource::Panoramax => format!(
            "https://api.panoramax.xyz/api/search?place_position={:.6},{:.6}&place_distance=0-{SPOT_M:.0}&limit={MAX_PHOTOS}",
            photo.lon, photo.lat
        ),
        PhotoSource::Mapillary => {
            let up = SPOT_M / METRES_PER_DEGREE;
            let aside = up / photo.lat.to_radians().cos().max(0.01);
            mapillary_images(
                [
                    photo.lon - aside,
                    photo.lat - up,
                    photo.lon + aside,
                    photo.lat + up,
                ],
                MAX_PHOTOS,
            )
        }
        // Photos of places are not taken again from the same spot.
        PhotoSource::Commons | PhotoSource::Own => return Ok(vec![photo.clone()]),
    };
    let address = crate::keys::fill(&address)?;
    let bytes = crate::http::body(client.get(&address), MAX_BYTES)
        .await
        .map_err(crate::keys::redact_error)?;
    let answer = crate::http::parse_json(bytes).await?;
    let photos = match photo.source {
        PhotoSource::Panoramax => panoramax(&answer),
        PhotoSource::Mapillary => mapillary(&answer),
        PhotoSource::Commons | PhotoSource::Own => Vec::new(),
    };
    Ok(one_a_day(photo, photos))
}

pub(super) fn panoramax(answer: &serde_json::Value) -> Vec<Photo> {
    let features = answer.get("features").and_then(serde_json::Value::as_array);
    features
        .into_iter()
        .flatten()
        .filter_map(|feature| {
            let property = |name: &str| feature.get("properties")?.get(name);
            let (lat, lon) = place(feature.get("geometry"))?;
            let id = feature.get("id")?.as_str().filter(|id| valid_id(id))?;
            Some(Photo {
                source: PhotoSource::Panoramax,
                id: id.into(),
                lat,
                lon,
                heading_deg: heading(property("view:azimuth").and_then(serde_json::Value::as_f64)),
                panorama: property("pers:interior_orientation")
                    .and_then(|lens| lens.get("field_of_view")?.as_f64())
                    .is_some_and(|field| field >= 360.0),
                taken_ms: property("datetime")
                    .and_then(serde_json::Value::as_str)
                    .and_then(panoramax_time),
            })
        })
        .collect()
}

pub(super) fn mapillary(answer: &serde_json::Value) -> Vec<Photo> {
    let images = answer.get("data").and_then(serde_json::Value::as_array);
    (images.into_iter().flatten())
        .filter_map(mapillary_photo)
        .collect()
}

/// One of Mapillary's photos, asked for with [`MAPILLARY_FIELDS`].
pub(super) fn mapillary_photo(image: &serde_json::Value) -> Option<Photo> {
    let number = |name: &str| image.get(name).and_then(serde_json::Value::as_f64);
    let (lat, lon) =
        place(image.get("computed_geometry")).or_else(|| place(image.get("geometry")))?;
    let id = image.get("id")?.as_str().filter(|id| valid_id(id))?;
    Some(Photo {
        source: PhotoSource::Mapillary,
        id: id.into(),
        lat,
        lon,
        heading_deg: heading(number("computed_compass_angle").or(number("compass_angle"))),
        panorama: image.get("is_pano").and_then(serde_json::Value::as_bool) == Some(true),
        taken_ms: image.get("captured_at").and_then(serde_json::Value::as_i64),
    })
}

/// For each day the photo nearest to `here` (`here` itself for its own day), a 360° one
/// first when `here` is one; the newest day first.
fn one_a_day(here: &Photo, photos: Vec<Photo>) -> Vec<Photo> {
    let rating = |photo: &Photo| {
        if photo.id == here.id {
            return -1.0;
        }
        let east = (photo.lon - here.lon) * here.lat.to_radians().cos();
        let metres = east.hypot(photo.lat - here.lat) * METRES_PER_DEGREE;
        metres
            + if photo.panorama == here.panorama {
                0.0
            } else {
                FLAT_M
            }
    };
    let mut days: BTreeMap<String, Photo> = BTreeMap::new();
    for photo in photos.into_iter().chain([here.clone()]) {
        let Some(day) = day(&photo) else {
            continue;
        };
        let better = days
            .get(&day)
            .is_none_or(|held| rating(&photo) < rating(held));
        if better {
            days.insert(day, photo);
        }
    }
    days.into_values().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spot_has_one_photo_a_day_the_newest_first() {
        let item = |id: &str, day: &str, lat: f64, field: f64| {
            serde_json::json!({
                "id": id,
                "geometry": {"type": "Point", "coordinates": [7.75, lat]},
                "properties": {
                    "datetime": format!("{day}T10:00:00+00:00"),
                    "view:azimuth": 90,
                    "pers:interior_orientation": {"field_of_view": field},
                },
            })
        };
        let answer = serde_json::json!({"features": [
            item("far", "2024-06-13", 48.58005, 360.0),
            item("near", "2024-06-13", 48.58001, 360.0),
            item("flat", "2024-06-13", 48.58, 70.0),
            item("old", "2016-05-26", 48.58, 70.0),
            item("other", "2026-10-02", 48.58, 360.0),
            item("../bad", "2020-01-01", 48.58, 360.0),
        ]});
        let photos = panoramax(&answer);
        assert_eq!(photos.len(), 5);
        let mut here = photos[4].clone();
        here.id = "here".into();
        let days = one_a_day(&here, photos);
        let ids: Vec<_> = days.iter().map(|photo| &*photo.id).collect();
        assert_eq!(ids, ["here", "near", "old"]);
        assert_eq!(day(&days[1]).as_deref(), Some("2024-06-13"));
    }

    #[test]
    fn mapillary_images_are_read() {
        let answer = serde_json::json!({"data": [{
            "id": "498763468214164",
            "captured_at": 1_700_000_000_000_i64,
            "geometry": {"type": "Point", "coordinates": [7.75, 48.58]},
            "compass_angle": 12.5,
            "is_pano": true,
        }]});
        let photos = mapillary(&answer);
        assert!(photos[0].panorama);
        assert_eq!(photos[0].heading_deg, Some(12.5));
        assert_eq!(day(&photos[0]).as_deref(), Some("2023-11-14"));
    }
}
