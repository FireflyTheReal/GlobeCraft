use super::{LiveGeometry, LiveInput, LivePreparer};
use crate::latest_worker::LatestWorker;
use globecraft_data::tiles::TileCache;
use std::sync::Arc;

/// Projects the live layers for a view whose data changed, on a thread of its own.
pub struct LiveWorker {
    worker: LatestWorker<LiveInput, Arc<LiveGeometry>>,
}
impl LiveWorker {
    pub fn new(repaint: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        Self::with_elevation(None, repaint)
    }
    /// A worker whose layers can be raised onto the relief from `elevation`, whose
    /// imagery also colours the blocks.
    pub fn with_elevation(
        elevation: Option<Arc<TileCache>>,
        repaint: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        let mut preparer = LivePreparer {
            tiles: elevation,
            ..LivePreparer::default()
        };
        Ok(Self {
            worker: LatestWorker::new(
                "globecraft-live-layers",
                move |input| preparer.prepare(input),
                repaint,
            )?,
        })
    }
    pub fn submit(&self, input: LiveInput) {
        self.worker.submit(input);
    }
    pub fn take_completed(&self) -> Option<Arc<LiveGeometry>> {
        self.worker.take_completed()
    }
}
