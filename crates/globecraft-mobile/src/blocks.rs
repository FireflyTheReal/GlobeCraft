//! The blocks painted into each frame. A still frame waits for its own; a moving one
//! shows the newest made from where the camera is now (`BuildingMesh::reprojected`),
//! while a thread of its own makes those round the place the camera has come to.
//! Before, a moving frame had the last still frame's alone: a long drag ended over a
//! flat city, and houses came up only once it stopped (La Plata, Julien, 28 Dec 2026).
use globecraft_core::camera::Cam;
use globecraft_data::tiles::TileCache;
use globecraft_render::live_layers::{BuildingMesh, FramePixels, LiveInput, LivePreparer};
use globecraft_render::worker::RenderRequest;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// A moving frame shows the blocks made while its shape is within this share of
/// theirs (the screen has not turned).
const ASPECT_SLACK: f32 = 0.02;
/// Blocks are made anew once the camera has come this share of its height along the
/// ground, or this much nearer or farther, or has turned or tilted this far: they reach
/// 15 % of the view past its edges (`KEEP_WORLD_MARGIN_SHARE`).
const MOVED_SHARE: f64 = 0.08;
const ZOOMED: f64 = 1.12;
const TURNED_DEG: f64 = 6.0;

/// The blocks made for one view.
struct Made {
    mesh: Arc<BuildingMesh>,
    rect: emath::Rect,
}

/// The blocks as the frame worker has them.
pub(crate) struct Blocks {
    still: LivePreparer,
    newest: Option<Made>,
    /// Where the camera stood for the blocks made or being made last.
    made_at: Option<Cam>,
    /// Views to make blocks for, to the thread; what it made, and whether it is at it.
    ahead: Sender<(u64, LiveInput)>,
    done: Arc<Mutex<Option<(u64, Made)>>>,
    making: Arc<AtomicBool>,
    /// Counts the still frames: what the thread made for a move before one is old.
    round: u64,
}

impl Blocks {
    pub fn new(cache: &Arc<TileCache>) -> Self {
        let preparer = || LivePreparer::with_elevation(cache.clone()).keeping_world();
        let (ahead, views) = channel::<(u64, LiveInput)>();
        let (done, making) = (Arc::default(), Arc::new(AtomicBool::new(false)));
        let mut moving = preparer();
        let (out, at_it) = (Arc::clone(&done), Arc::clone(&making));
        let started = std::thread::Builder::new()
            .name("globecraft-blocks".into())
            .spawn(move || {
                for (round, view) in views {
                    let rect = view.view.rect;
                    let mesh = moving.prepare(view).buildings.clone();
                    *lock(&out) = Some((round, Made { mesh, rect }));
                    at_it.store(false, Ordering::Release);
                }
            });
        if let Err(error) = started {
            // Moving frames then show the last still frame's blocks alone.
            globecraft_data::log_line!("BUILDINGS no thread for moving frames: {error}");
        }
        Self {
            still: preparer(),
            newest: None,
            made_at: None,
            ahead,
            done,
            making,
            round: 0,
        }
    }

    /// Paints the blocks of `request` over the ground in `pixels`, which was `drawn` in
    /// so long.
    pub fn paint(&mut self, request: &RenderRequest, pixels: &mut [u8], drawn: Duration) {
        let Some(input) = &request.live_layers else {
            // Switched off, too high for them, or none loaded.
            (self.newest, self.made_at) = (None, None);
            self.round += 1;
            return;
        };
        let began = Instant::now();
        let reprojected;
        let (mesh, rect) = if request.cfg.moving {
            self.look_ahead(input, &request.cam);
            let (width, height) = (request.width.max(1) as f32, request.height as f32);
            let fits = |made: &&Made| {
                (made.rect.aspect_ratio() * height / width - 1.0).abs() < ASPECT_SLACK
            };
            let Some(made) = self.newest.as_ref().filter(fits) else {
                return;
            };
            reprojected = made.mesh.reprojected(&request.basis, made.rect);
            (&reprojected, made.rect)
        } else {
            let mesh = self.still.prepare(input.clone()).buildings.clone();
            let rect = input.view.rect;
            self.made_at = Some(request.cam);
            self.round += 1;
            let made = self.newest.insert(Made { mesh, rect });
            (&*made.mesh, rect)
        };
        let projected = began.elapsed();
        globecraft_render::live_layers::paint_buildings(
            mesh,
            rect,
            FramePixels {
                pixels,
                width: request.width,
                height: request.height,
            },
            1.0,
        );
        globecraft_data::log_line!(
            "BUILDINGS {}{}x{}: ground in {:.0} ms, {} triangles, projected in {:.0} ms, painted in {:.0} ms",
            if request.cfg.moving { "moving " } else { "" },
            request.width,
            request.height,
            drawn.as_secs_f64() * 1e3,
            mesh.indices.len() / 3,
            projected.as_secs_f64() * 1e3,
            (began.elapsed() - projected).as_secs_f64() * 1e3
        );
    }

    /// Takes what the thread has made, and has it make the blocks round `cam` once that
    /// has come far enough from the last ones.
    fn look_ahead(&mut self, input: &LiveInput, cam: &Cam) {
        if let Some((round, made)) = lock(&self.done).take()
            && round == self.round
        {
            self.newest = Some(made);
        }
        if self.made_at.as_ref().is_some_and(|last| !far(last, cam))
            || self.making.swap(true, Ordering::AcqRel)
        {
            return;
        }
        self.made_at = Some(*cam);
        if self.ahead.send((self.round, input.clone())).is_err() {
            self.making.store(false, Ordering::Release);
        }
    }
}

/// Whether the camera has come far enough from `last` for other blocks.
fn far(last: &Cam, cam: &Cam) -> bool {
    let turned = (cam.heading - last.heading + 180.0).rem_euclid(360.0) - 180.0;
    let zoomed = (cam.alt / last.alt).max(last.alt / cam.alt);
    let along = globecraft_core::math::haversine_km((last.lat, last.lon), (cam.lat, cam.lon));
    along > MOVED_SHARE * cam.alt
        || zoomed > ZOOMED
        || turned.abs().max((cam.tilt - last.tilt).abs()) > TURNED_DEG
}

fn lock<T>(shared: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_made_anew_once_the_camera_has_gone_a_little_way() {
        let last = Cam {
            lat: -34.92,
            lon: -57.95,
            heading: 359.0,
            alt: 0.5,
            tilt: 50.0,
            look_up: 0.0,
        };
        let with = |change: fn(&mut Cam)| {
            let mut cam = last;
            change(&mut cam);
            far(&last, &cam)
        };
        assert!(!with(|_| ()) && !with(|cam| cam.lat += 0.0001));
        assert!(!with(|cam| cam.heading = 2.0) && with(|cam| cam.heading = 20.0));
        assert!(with(|cam| cam.lat += 0.001) && with(|cam| cam.tilt = 60.0));
        assert!(with(|cam| cam.alt = 0.3) && with(|cam| cam.alt = 0.8));
    }
}
