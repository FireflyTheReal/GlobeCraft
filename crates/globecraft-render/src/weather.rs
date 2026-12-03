//! Georeferenced cloud/radar sampling and compositing without GUI types.
use crate::screen_raster::{Sample, project_screen_raster};
use emath::Rect;
use globecraft_core::camera::Basis;
use image::RgbaImage;
use std::sync::Arc;
const RADAR_OPACITY: f32 = 0.88;
const RADAR_LATITUDE_LIMIT_DEG: f64 = 85.0;
/// How much of the traffic tiles' own opacity shows.
const TRAFFIC_OPACITY: f32 = 0.90;
/// The rain radar at its `opacity` over the ground (`screen_raster`). (The clouds are
/// a layer above the ground of their own: `clouds`.)
pub fn radar_sample(radar: Arc<RgbaImage>, opacity: f32) -> Sample {
    Arc::new(move |lat, lon, pixel| {
        // At the user's opacity (roadmap 6.1), times its own.
        if lat.abs() < RADAR_LATITUDE_LIMIT_DEG {
            let r = mercator_pixel(&radar, lat, lon);
            over(
                pixel,
                [
                    r[0],
                    r[1],
                    r[2],
                    (r[3] as f32 * RADAR_OPACITY * opacity) as u8,
                ],
            );
        }
    })
}
/// The user's web map layers (Add Data) over the ground, bottom to top, each at its
/// opacity (`screen_raster`).
pub fn user_raster_sample(
    layers: Vec<(Arc<globecraft_data::user_data::RasterSnapshot>, f32)>,
) -> Sample {
    Arc::new(move |lat, lon, pixel| {
        for (layer, opacity) in &layers {
            if let Some(c) = layer.sample(lat, lon) {
                over(pixel, [c[0], c[1], c[2], (f32::from(c[3]) * opacity) as u8]);
            }
        }
    })
}

fn mercator_pixel(img: &RgbaImage, lat: f64, lon: f64) -> [u8; 4] {
    let x = (((lon + 180.0) / 360.0 * img.width() as f64) as u32).min(img.width() - 1);
    let radians = lat.to_radians();
    let y = ((1.0 - radians.tan().asinh() / std::f64::consts::PI) / 2.0 * img.height() as f64)
        .clamp(0.0, (img.height() - 1) as f64) as u32;
    img.get_pixel(x, y).0
}
pub(crate) fn over(dst: &mut [u8], src: [u8; 4]) {
    let a = src[3] as f32 / 255.0;
    if a == 0.0 {
        return;
    }
    let previous = dst[3] as f32 / 255.0;
    let total = a + previous * (1.0 - a);
    if total == 0.0 {
        return;
    }
    for i in 0..3 {
        dst[i] = ((src[i] as f32 * a + dst[i] as f32 * previous * (1.0 - a)) / total) as u8;
    }
    dst[3] = (total * 255.0) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alpha_blend() {
        let mut pixel = [0u8; 4];
        over(&mut pixel, [0, 200, 0, 128]);
        assert!(pixel[1] > 190 && pixel[3] > 120);
    }
}

#[cfg(test)]
mod projection_tests {
    use super::*;
    use emath::{Pos2, Vec2};
    use globecraft_core::camera::Cam;
    #[test]
    fn radar_raster_keeps_its_opacity_and_leaves_space_clear() {
        let rect = Rect::from_min_size(Pos2::new(30.0, 50.0), Vec2::splat(800.0));
        let basis = Cam {
            lat: 0.0,
            lon: 0.0,
            alt: 14_000.0,
            heading: 0.0,
            tilt: 0.0,
            look_up: 0.0,
        }
        .basis(1.0);
        let radar = Arc::new(RgbaImage::from_pixel(4, 4, image::Rgba([123, 45, 67, 255])));
        let pixels = project_screen_raster(&basis, rect, 9, 9, &*radar_sample(radar, 1.0));
        assert_eq!(
            &pixels[(4 * 9 + 4) * 4..(4 * 9 + 5) * 4],
            &[123, 45, 67, 224]
        );
        assert_eq!(&pixels[..4], &[0, 0, 0, 0]);
    }
}

/// Project provider's transparent 3x3 congestion raster onto the curved globe.
pub fn project_traffic_tiles(
    basis: &Basis,
    rect: Rect,
    width: usize,
    height: usize,
    tiles: &globecraft_data::traffic::TrafficTiles,
) -> Vec<u8> {
    project_screen_raster(basis, rect, width, height, &|lat, lon, pixel: &mut [u8]| {
        if let Some(mut rgba) = tiles.sample(lat, lon) {
            rgba[3] = (rgba[3] as f32 * TRAFFIC_OPACITY) as u8;
            pixel.copy_from_slice(&rgba);
        }
    })
}
