//! One active raster job, one replaceable pending view, and one completed frame.
use crate::RenderCfg;
use globecraft_core::camera::{Basis, Cam};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};

pub struct RenderRequest {
    pub width: usize,
    pub height: usize,
    pub cam: Cam,
    pub basis: Basis,
    pub cfg: RenderCfg,
    pub overlays: Option<crate::overlays::OverlayInput>,
    pub aircraft: Option<crate::aircraft::ProjectionInput>,
    pub live_layers: Option<crate::live_layers::LiveInput>,
    /// Pictures laid over the frame (radar, weather, web maps), projected for its view
    /// by the frontend's prepare step so they arrive with it.
    pub rasters: Vec<crate::screen_raster::RasterJob>,
    /// A second frame of the same view (Wayback swipe compare, or the LiDAR view),
    /// rendered in the same job by the frontend's render step so both images arrive
    /// together.
    pub compare: Option<CompareRelease>,
    // Camera motion may lag by one job; provider/style/size changes must not.
    pub presentation: u64,
}

/// The second frame of a swipe compare and the raster scale it renders at: another
/// imagery release, or the LiDAR view (`lidar`: its colours and relief; `rel` is then
/// `LIDAR_REL`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompareRelease {
    pub rel: u16,
    /// Raster size relative to the main frame's (lower while the camera moves).
    pub scale: f32,
    pub lidar: Option<(crate::LidarRelief, crate::TerrainCfg)>,
}

impl CompareRelease {
    /// The `rel` that names the LiDAR view's frame (no imagery release is this one).
    pub const LIDAR_REL: u16 = u16::MAX;
}

pub struct RenderedFrame<T = ()> {
    pub prepared: T,
    #[cfg(feature = "profiling")]
    pub submitted: std::time::Instant,
    pub request: RenderRequest,
    pub pixels: Vec<u8>,
    pub waiting: Vec<globecraft_data::tiles::TileKey>,
    pub required: Vec<globecraft_data::tiles::TileKey>,
}

struct PendingRequest {
    request: RenderRequest,
    #[cfg(feature = "profiling")]
    submitted: std::time::Instant,
}

struct Mailbox<T> {
    pending: Option<PendingRequest>,
    completed: Option<RenderedFrame<T>>,
    active: bool,
    /// The active job's flag (`cancel`): `submit_preempting` abandons it.
    cancel: Option<Arc<AtomicBool>>,
    stopped: bool,
    spare: Option<Vec<u8>>,
}

struct Shared<T> {
    mailbox: Mutex<Mailbox<T>>,
    wake: Condvar,
}

pub struct RenderWorker<T = ()> {
    shared: Arc<Shared<T>>,
}

impl RenderWorker {
    pub fn new(
        render: impl FnMut(&RenderRequest, Vec<u8>) -> crate::RenderedView + Send + 'static,
        repaint: impl Fn() + Send + 'static,
        admit: impl Fn(&crate::RenderedView) + Send + 'static,
    ) -> std::io::Result<Self> {
        Self::with_prepare(render, repaint, admit, |_, _| ())
    }
}

impl<T: Send + 'static> RenderWorker<T> {
    /// Prepare backend-specific CPU resources on the coordinator, before publication.
    pub fn with_prepare(
        mut render: impl FnMut(&RenderRequest, Vec<u8>) -> crate::RenderedView + Send + 'static,
        repaint: impl Fn() + Send + 'static,
        admit: impl Fn(&crate::RenderedView) + Send + 'static,
        mut prepare: impl FnMut(&RenderRequest, &[u8]) -> T + Send + 'static,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            mailbox: Mutex::new(Mailbox {
                pending: None,
                completed: None,
                active: false,
                cancel: None,
                stopped: false,
                spare: None,
            }),
            wake: Condvar::new(),
        });
        let worker = shared.clone();
        std::thread::Builder::new()
            .name("globecraft-frame".into())
            .spawn(move || {
                loop {
                    let (pending, buffer) = {
                        let mut mailbox = worker
                            .mailbox
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        while !mailbox.stopped && mailbox.pending.is_none() {
                            mailbox = worker
                                .wake
                                .wait(mailbox)
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                        }
                        if mailbox.stopped {
                            return;
                        }
                        mailbox.active = true;
                        mailbox.cancel = Some(Arc::new(AtomicBool::new(false)));
                        (
                            mailbox.pending.take().unwrap(),
                            mailbox.spare.take().unwrap_or_default(),
                        )
                    };
                    #[cfg(feature = "profiling")]
                    globecraft_data::profiling::Span::elapsed(
                        "frame.queue",
                        pending.submitted,
                        Default::default(),
                    );
                    let request = pending.request;
                    let cancel = worker
                        .mailbox
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .cancel
                        .clone()
                        .unwrap_or_default();
                    // Rasterization holds no mailbox lock. Admission is synchronized below.
                    let frame = crate::cancel::with_flag(&cancel, || render(&request, buffer));
                    if cancel.load(Ordering::Relaxed) {
                        // Abandoned for a newer request (`submit_preempting`): its pixels
                        // are partly undrawn and nobody waits for them.
                        let mut mailbox = worker
                            .mailbox
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        (mailbox.active, mailbox.cancel) = (false, None);
                        if mailbox.stopped {
                            return;
                        }
                        mailbox.spare = Some(frame.pixels);
                        continue;
                    }
                    let prepared = prepare(&request, &frame.pixels);
                    let mut mailbox = worker
                        .mailbox
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    (mailbox.active, mailbox.cancel) = (false, None);
                    if mailbox.stopped {
                        return;
                    }
                    let obsolete = mailbox
                        .pending
                        .as_ref()
                        .is_some_and(|next| next.request.presentation != request.presentation);
                    if !obsolete {
                        // Admission is short and bounded; synchronize it with pending
                        // presentation changes so incompatible rasters cannot fetch tiles.
                        admit(&frame);
                        if let Some(previous) = mailbox.completed.take() {
                            mailbox.spare = Some(previous.pixels);
                        }
                        let required = frame.required_tiles();
                        mailbox.completed = Some(RenderedFrame {
                            prepared,
                            #[cfg(feature = "profiling")]
                            submitted: pending.submitted,
                            request,
                            pixels: frame.pixels,
                            waiting: frame.waiting,
                            required,
                        });
                    } else {
                        mailbox.spare = Some(frame.pixels);
                    }
                    drop(mailbox);
                    repaint();
                }
            })?;
        Ok(Self { shared })
    }

    pub fn recycle(&self, buffer: Vec<u8>) {
        self.shared
            .mailbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .spare = Some(buffer);
    }

    pub fn submit(&self, request: RenderRequest) {
        self.shared
            .mailbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pending = Some(PendingRequest {
            request,
            #[cfg(feature = "profiling")]
            submitted: std::time::Instant::now(),
        });
        self.shared.wake.notify_one();
    }

    /// Submits `request` and abandons the frame being drawn, if any: for the first
    /// frame of a gesture, which must not wait for a still frame of the view before it.
    pub fn submit_preempting(&self, request: RenderRequest) {
        let mut mailbox = self
            .shared
            .mailbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(cancel) = &mailbox.cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        mailbox.pending = Some(PendingRequest {
            request,
            #[cfg(feature = "profiling")]
            submitted: std::time::Instant::now(),
        });
        drop(mailbox);
        self.shared.wake.notify_one();
    }

    pub fn take_completed(&self, presentation: u64) -> Option<RenderedFrame<T>> {
        self.shared
            .mailbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .completed
            .take()
            .filter(|frame| frame.request.presentation == presentation)
    }

    pub fn is_idle(&self) -> bool {
        let mailbox = self
            .shared
            .mailbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        !mailbox.active && mailbox.pending.is_none()
    }
}

impl<T> Drop for RenderWorker<T> {
    fn drop(&mut self) {
        let mut mailbox = self
            .shared
            .mailbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        mailbox.stopped = true;
        mailbox.pending = None;
        mailbox.completed = None;
        drop(mailbox);
        self.shared.wake.notify_one();
        // Closing the window never waits for a raster job. The coordinator exits
        // after the current job, releasing its cache and repaint callback.
    }
}

#[cfg(test)]
mod tests;
