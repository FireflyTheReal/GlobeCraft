//! Pictures laid over the screen from the ground under each pixel: the rain radar,
//! the weather's colours, the user's web maps and traffic. One projection serves
//! them all. The app asks for them with each frame, so they are projected on the
//! frame worker for the frame's own view and arrive with it; only their data
//! changing in a view at rest projects them on a thread of their own
//! (`RasterWorker`). Nothing of them runs on the interface's thread.
use crate::latest_worker::LatestWorker;
use emath::{Pos2, Rect};
use globecraft_core::camera::Basis;
use std::any::Any;
use std::sync::Arc;

/// Colours the pixel over a point of the ground (latitude, longitude, degrees):
/// straight-alpha RGBA, clear at first.
pub type Sample = Arc<dyn Fn(f64, f64, &mut [u8]) + Send + Sync>;

/// What a picture is made from: its data, compared by identity (the data is held,
/// so no other can take its place in memory and pass for it), and the settings it
/// is drawn with (opacities and the like, as bits).
#[derive(Clone, Default)]
pub struct RasterData {
    held: Vec<Arc<dyn Any + Send + Sync>>,
    settings: Vec<u64>,
}

impl RasterData {
    #[must_use]
    pub fn hold<T: Any + Send + Sync>(mut self, data: Arc<T>) -> Self {
        self.held.push(data);
        self
    }

    #[must_use]
    pub fn setting(mut self, bits: u64) -> Self {
        self.settings.push(bits);
        self
    }
}

impl PartialEq for RasterData {
    fn eq(&self, other: &Self) -> bool {
        self.settings == other.settings
            && self.held.len() == other.held.len()
            && self
                .held
                .iter()
                .zip(&other.held)
                .all(|(a, b)| Arc::ptr_eq(a, b))
    }
}

/// A picture to lay over `rect`, `width` × `height` pixels.
#[derive(Clone)]
pub struct RasterJob {
    /// Which picture this is (its texture's name).
    pub name: &'static str,
    pub rect: Rect,
    pub width: usize,
    pub height: usize,
    pub data: RasterData,
    pub sample: Sample,
}

impl RasterJob {
    /// Whether `raster` shows this job's data over the same view, at whatever size
    /// and on whatever area of the screen: it is drawn as the frame of its view is
    /// (stretched while the window is resized), and a frame of another size brings
    /// its own.
    pub fn shown_by(&self, raster: &ScreenRaster, basis: &Basis) -> bool {
        raster.name == self.name && raster.basis == *basis && raster.data == self.data
    }

    /// Whether `raster` is this job's very picture: the same view, data and size.
    pub fn made(&self, raster: &ScreenRaster, basis: &Basis) -> bool {
        self.shown_by(raster, basis) && raster.width == self.width && raster.height == self.height
    }

    pub fn project(&self, basis: &Basis) -> ScreenRaster {
        ScreenRaster {
            name: self.name,
            basis: *basis,
            rect: self.rect,
            width: self.width,
            height: self.height,
            data: self.data.clone(),
            rgba: project_screen_raster(basis, self.rect, self.width, self.height, &*self.sample),
        }
    }
}

/// A projected picture and what it was projected for.
pub struct ScreenRaster {
    pub name: &'static str,
    pub basis: Basis,
    pub rect: Rect,
    pub width: usize,
    pub height: usize,
    pub data: RasterData,
    /// Straight-alpha RGBA, rows top down.
    pub rgba: Vec<u8>,
}

/// Each job's picture of the view `basis`.
pub fn project_all(jobs: &[RasterJob], basis: &Basis) -> Vec<ScreenRaster> {
    jobs.iter().map(|job| job.project(basis)).collect()
}

/// The ground under `rect` seen from `basis`, as `sample` colours it, as a `width` ×
/// `height` straight-alpha RGBA image (clear where no ground is under a pixel).
pub fn project_screen_raster(
    basis: &Basis,
    rect: Rect,
    width: usize,
    height: usize,
    sample: &(dyn Fn(f64, f64, &mut [u8]) + Send + Sync),
) -> Vec<u8> {
    use rayon::prelude::*;
    let mut rgba = vec![0u8; width * height * 4];
    let size = rect.size();
    rgba.par_chunks_mut(width * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let sy = rect.top() + (y as f32 + 0.5) / height as f32 * size.y;
            for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
                let sx = rect.left() + (x as f32 + 0.5) / width as f32 * size.x;
                if let Some((lat, lon)) = basis.pick(rect, Pos2::new(sx, sy)) {
                    sample(lat, lon, pixel);
                }
            }
        });
    rgba
}

/// Projects pictures whose data changed in a view at rest, on a thread of its own;
/// a newer set replaces one not yet started.
pub struct RasterWorker {
    worker: LatestWorker<(Vec<RasterJob>, Basis), Vec<ScreenRaster>>,
}

impl RasterWorker {
    pub fn new(done: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        Ok(Self {
            worker: LatestWorker::new(
                "globecraft-screen-rasters",
                |(jobs, basis): (Vec<RasterJob>, Basis)| project_all(&jobs, &basis),
                done,
            )?,
        })
    }

    pub fn submit(&self, jobs: Vec<RasterJob>, basis: Basis) {
        self.worker.submit((jobs, basis));
    }

    pub fn take_completed(&self) -> Option<Vec<ScreenRaster>> {
        self.worker.take_completed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_core::camera::Cam;

    fn globe() -> (Basis, Rect) {
        let basis = Cam {
            lat: 0.0,
            lon: 0.0,
            alt: 14_000.0,
            heading: 0.0,
            tilt: 0.0,
            look_up: 0.0,
        }
        .basis(1.0);
        (
            basis,
            Rect::from_min_size(Pos2::ZERO, emath::Vec2::splat(400.0)),
        )
    }

    #[test]
    fn the_ground_is_coloured_and_space_left_clear() {
        let (basis, rect) = globe();
        let pixels = project_screen_raster(&basis, rect, 9, 9, &|_, _, pixel: &mut [u8]| {
            pixel.copy_from_slice(&[1, 2, 3, 4]);
        });
        assert_eq!(&pixels[(4 * 9 + 4) * 4..(4 * 9 + 5) * 4], &[1, 2, 3, 4]);
        assert_eq!(&pixels[..4], &[0, 0, 0, 0]);
    }

    #[test]
    fn a_picture_shows_its_data_by_identity_not_by_equal_contents() {
        let (basis, rect) = globe();
        let data = Arc::new(vec![1u8]);
        let job = |held: &Arc<Vec<u8>>, opacity: f32| RasterJob {
            name: "test",
            rect,
            width: 4,
            height: 4,
            data: RasterData::default()
                .hold(held.clone())
                .setting(opacity.to_bits().into()),
            sample: Arc::new(|_, _, _: &mut [u8]| {}),
        };
        let raster = job(&data, 1.0).project(&basis);
        assert!(job(&data, 1.0).shown_by(&raster, &basis));
        assert!(!job(&data, 0.5).shown_by(&raster, &basis));
        assert!(!job(&Arc::new(vec![1u8]), 1.0).shown_by(&raster, &basis));
        // Another size is still the same picture: the frame brings its own.
        let larger = RasterJob {
            width: 8,
            ..job(&data, 1.0)
        };
        assert!(larger.shown_by(&raster, &basis));
        assert!(!larger.made(&raster, &basis));
        assert!(job(&data, 1.0).made(&raster, &basis));
    }
}
