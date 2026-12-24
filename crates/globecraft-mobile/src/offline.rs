//! The startup overview (mobile plan, Phase 1): the whole globe's coarse satellite
//! picture, fetched through the tile cache's bounded warmup. It waits while the network
//! is metered.
use globecraft_data::tiles::{TileCache, TileWarmup};

#[derive(Default)]
pub(crate) struct Overview {
    /// z0–4 satellite, pumped only on an unmetered network.
    warmup: Option<TileWarmup>,
    done: bool,
}

impl Overview {
    /// Requests more tiles while the network allows.
    pub(crate) fn pump(&mut self, cache: &TileCache, metered: bool) {
        if metered || self.done {
            return;
        }
        let warmup = self
            .warmup
            .get_or_insert_with(TileWarmup::startup_satellite);
        self.done = !warmup.pump(cache);
    }
}
