//! The user's pictures on the ground (E5) as a screen picture's sample: each point of
//! the ground takes the pixel of every picture over it, the later over the earlier.
use crate::screen_raster::Sample;
use crate::weather::over;
use globecraft_core::placemark::GroundOverlay;
use image::RgbaImage;
use std::sync::Arc;

/// A picture on the ground with its pixels and its bounds, for a quick refusal.
struct Laid {
    overlay: GroundOverlay,
    picture: Arc<RgbaImage>,
    /// South, north, west and east (the west and east unwrapped from the first
    /// corner's longitude, as [`GroundOverlay::bounds`]).
    bounds: (f64, f64, f64, f64),
}

impl Laid {
    fn pixel(&self, lat: f64, lon: f64) -> Option<[u8; 4]> {
        let (south, north, west, east) = self.bounds;
        let lon0 = self.overlay.corners[0].1;
        let unwrapped = lon0 + (lon - lon0 + 180.0).rem_euclid(360.0) - 180.0;
        if lat < south || lat > north || unwrapped < west || unwrapped > east {
            return None;
        }
        let (u, v) = self.overlay.picture_at(lat, lon)?;
        let (width, height) = self.picture.dimensions();
        let x = ((u * f64::from(width)) as u32).min(width - 1);
        let y = ((v * f64::from(height)) as u32).min(height - 1);
        let [r, g, b, a] = self.picture.get_pixel(x, y).0;
        Some([
            r,
            g,
            b,
            (f32::from(a) * self.overlay.opacity.clamp(0.0, 1.0)) as u8,
        ])
    }
}

/// The sample of `overlays` (bottom first), each with its picture.
pub fn ground_overlay_sample(overlays: Vec<(GroundOverlay, Arc<RgbaImage>)>) -> Sample {
    let laid: Vec<Laid> = overlays
        .into_iter()
        .filter(|(_, picture)| picture.width() > 0 && picture.height() > 0)
        .map(|(overlay, picture)| Laid {
            bounds: overlay.bounds(),
            overlay,
            picture,
        })
        .collect();
    Arc::new(move |lat, lon, pixel| {
        for one in &laid {
            if let Some(colour) = one.pixel(lat, lon) {
                over(pixel, colour);
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ground_under_a_picture_takes_its_pixel_and_its_opacity() {
        let mut picture = RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 255, 255]));
        // The top left quarter red.
        picture.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        let overlay = GroundOverlay {
            name: String::new(),
            desc: String::new(),
            href: String::new(),
            corners: GroundOverlay::box_corners(10.0, 0.0, 10.0, 0.0, 0.0),
            opacity: 0.5,
        };
        let sample = ground_overlay_sample(vec![(overlay, Arc::new(picture))]);
        let at = |lat, lon| {
            let mut pixel = [0; 4];
            sample(lat, lon, &mut pixel);
            pixel
        };
        assert_eq!(at(9.0, 1.0), [255, 0, 0, 127]);
        assert_eq!(at(1.0, 9.0), [0, 0, 255, 127]);
        assert_eq!(at(11.0, 5.0), [0; 4]);
        assert_eq!(at(5.0, -175.0), [0; 4]);
    }
}
