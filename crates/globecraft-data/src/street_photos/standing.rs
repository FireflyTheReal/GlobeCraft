//! Photos standing in the landscape (KML `PhotoOverlay`) in the photo viewer: a flat one
//! as an ordinary photo, one on a cylinder or a sphere laid out as a 360° one.
use super::{MAX_PICTURE_SIDE, Photo, PhotoDetails, PhotoSource, within};
use globecraft_core::placemark::{PhotoShape, Placemark, StandingPhoto};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A picture's file at most (bytes).
const MAX_BYTES: u64 = 256 * 1024 * 1024;

/// The ones shown since the start: the viewer asks for them by their ids.
static SHOWN: Mutex<Option<HashMap<String, (String, StandingPhoto)>>> = Mutex::new(None);

fn shown() -> MutexGuard<'static, Option<HashMap<String, (String, StandingPhoto)>>> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The photo standing at `place`, for the viewer.
pub fn photo(place: &Placemark) -> Option<Photo> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let standing = place.photo.as_ref()?;
    let mut hasher = DefaultHasher::new();
    format!("{standing:?}").hash(&mut hasher);
    let id = format!("place-{:016x}", hasher.finish());
    (shown().get_or_insert_default()).insert(id.clone(), (place.name.clone(), standing.clone()));
    Some(Photo {
        source: PhotoSource::Own,
        id: id.as_str().into(),
        lat: place.lat,
        lon: place.lon,
        heading_deg: Some(standing.heading_deg.rem_euclid(360.0) as f32),
        panorama: standing.round(),
        taken_ms: None,
    })
}

pub(super) fn known(id: &str) -> Option<(String, StandingPhoto)> {
    shown().as_ref()?.get(id).cloned()
}

pub(super) async fn details(
    photo: Photo,
    (name, standing): (String, StandingPhoto),
) -> Result<PhotoDetails, crate::Error> {
    let bytes = crate::files::bytes_at(standing.href.clone(), MAX_BYTES).await?;
    let field_deg = (standing.width_deg()).filter(|_| !standing.round());
    let picture = crate::cpu::run(crate::cpu::Service::Files, move || {
        let picture = crate::bounded::image(&bytes, crate::bounded::ImageLimit::WORLD)?;
        let picture = within(picture, MAX_PICTURE_SIDE).to_rgba8();
        Ok(if standing.round() {
            all_round(&picture, &standing).into()
        } else {
            picture.into()
        })
    })
    .await?;
    Ok(PhotoDetails {
        picture,
        sharp: None,
        // Whose it is the file does not say: what it is called there.
        author: Some(name),
        licence: String::new(),
        field_deg: field_deg.map(|degrees| degrees as f32),
        photo,
        previous: None,
        next: None,
        near: Vec::new(),
    })
}

/// The picture's edges as angles: left, right, lower and upper.
fn edges(picture: &image::RgbaImage, standing: &StandingPhoto) -> [f64; 4] {
    let [left, right, low, high] = standing.field_deg;
    let level = (-90.0..=90.0).contains(&low) && (-90.0..=90.0).contains(&high);
    if standing.width_deg().is_some() && level && high > low {
        return [left, right, low, high];
    }
    // Not told: all round, as high as the picture's shape says.
    let ratio = f64::from(picture.height()) / f64::from(picture.width().max(1));
    let half = (180.0 * ratio).min(90.0);
    [-180.0, 180.0, -half, half]
}

/// The picture as a 360° one, twice as wide as high: black where it shows nothing.
fn all_round(picture: &image::RgbaImage, standing: &StandingPhoto) -> image::RgbaImage {
    let [left, right, low, high] = edges(picture, standing);
    let across = right - left;
    let whole = f64::from(picture.width()) * 360.0 / across;
    let width = (whole.round() as u32).clamp(2, MAX_PICTURE_SIDE) & !1;
    let height = width / 2;
    // A cylinder's rows rise with the tangent; straight up it has none.
    let up = |degrees: f64| match standing.shape {
        PhotoShape::Cylinder => degrees.clamp(-89.0, 89.0).to_radians().tan(),
        PhotoShape::Sphere | PhotoShape::Rectangle => degrees,
    };
    let (bottom, top) = (up(low), up(high));
    let (own_width, own_height) = (f64::from(picture.width()), f64::from(picture.height()));
    image::RgbaImage::from_fn(width, height, |x, y| {
        let degrees = (f64::from(x) + 0.5) / f64::from(width) * 360.0 - 180.0;
        let rise = 90.0 - (f64::from(y) + 0.5) / f64::from(height) * 180.0;
        // From its left edge round: a picture may begin anywhere.
        let along = (degrees - left).rem_euclid(360.0) / across;
        let down = (top - up(rise)) / (top - bottom);
        if along >= 1.0 || !(0.0..1.0).contains(&down) || rise < low || rise > high {
            return image::Rgba([0, 0, 0, 255]);
        }
        *picture.get_pixel((along * own_width) as u32, (down * own_height) as u32)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn standing(shape: PhotoShape, field_deg: [f64; 4]) -> StandingPhoto {
        StandingPhoto {
            shape,
            field_deg,
            ..Default::default()
        }
    }

    #[test]
    fn a_part_of_the_horizon_lies_where_it_was_taken() {
        // A quarter to the right of the middle, red above green.
        let picture = RgbaImage::from_fn(100, 40, |_, y| {
            if y < 20 {
                Rgba([255, 0, 0, 255])
            } else {
                Rgba([0, 255, 0, 255])
            }
        });
        for shape in [PhotoShape::Sphere, PhotoShape::Cylinder] {
            let round = all_round(&picture, &standing(shape, [0.0, 90.0, -30.0, 30.0]));
            assert_eq!(round.dimensions(), (400, 200));
            let at = |degrees: f64, rise: f64| {
                let x = (degrees + 180.0) / 360.0 * 400.0;
                round
                    .get_pixel(x as u32, ((90.0 - rise) / 180.0 * 200.0) as u32)
                    .0
            };
            assert_eq!(at(45.0, 10.0), [255, 0, 0, 255]);
            assert_eq!(at(45.0, -10.0), [0, 255, 0, 255]);
            assert_eq!(at(-45.0, 10.0), [0, 0, 0, 255]);
            assert_eq!(at(45.0, 50.0), [0, 0, 0, 255]);
        }
    }

    #[test]
    fn without_angles_a_panorama_goes_all_round() {
        let picture = RgbaImage::from_pixel(400, 100, Rgba([9, 9, 9, 255]));
        let round = all_round(&picture, &standing(PhotoShape::Cylinder, [0.0; 4]));
        assert_eq!(round.dimensions(), (400, 200));
        assert_eq!(round.get_pixel(0, 100).0, [9, 9, 9, 255]);
        assert_eq!(round.get_pixel(0, 10).0, [0, 0, 0, 255]);
    }
}
