//! Whether the phone's graphics chip draws the other worlds: only if the user switches it
//! on. A Pixel 10 Pro (PowerVR DXT-48-1536, driver 26.1) froze as a whole on the way from
//! the Earth to Mars and Venus (2026-12-27), and no test off that phone shows it. Switched
//! on, their frames go to the chip in small pieces (`backend::draw_in_bands`), and a file
//! stands while it draws them: found at the next start, the phone did not come back from
//! it, and the switch is off again.
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const MARKER_FILE: &str = "worlds-on-gpu.txt";

#[derive(Clone)]
pub(crate) struct WorldsGpu {
    on: Arc<AtomicBool>,
    /// The file stands.
    drawing: Arc<AtomicBool>,
    marker: PathBuf,
    /// The last run ended while the chip drew another world.
    pub(crate) hung: bool,
}

impl WorldsGpu {
    pub(crate) fn new(app_dir: &std::path::Path) -> Self {
        let marker = app_dir.join(MARKER_FILE);
        let hung = marker.exists();
        if hung {
            globecraft_data::log_line!("Worlds on the GPU: the last run did not end well, off");
            std::fs::remove_file(&marker).ok();
        }
        Self {
            on: Arc::default(),
            drawing: Arc::default(),
            marker,
            hung,
        }
    }

    pub(crate) fn is_on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    pub(crate) fn switch(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
    }

    /// Before a frame: whether the chip may draw it, `of_world` or of the Earth.
    pub(crate) fn may_draw(&self, of_world: bool) -> bool {
        let on = of_world && self.is_on();
        globecraft_render::backend::draw_in_bands(on);
        if on {
            self.begin();
        } else {
            self.rest();
        }
        on || !of_world
    }

    /// The file is on the disk before the chip gets the first frame.
    fn begin(&self) {
        if self.drawing.swap(true, Ordering::AcqRel) {
            return;
        }
        let written = std::fs::File::create(&self.marker).and_then(|file| file.sync_all());
        if let Err(error) = written {
            globecraft_data::log_line!("Worlds on the GPU: {error}");
        }
    }

    /// Nothing is being drawn: the app rests or shows the Earth.
    pub(crate) fn rest(&self) {
        if self.drawing.swap(false, Ordering::AcqRel) {
            std::fs::remove_file(&self.marker).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_that_did_not_come_back_is_known_at_the_next_start() {
        let dir =
            std::env::temp_dir().join(format!("globecraft-worlds-gpu-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = WorldsGpu::new(&dir);
        assert!(!first.hung && !first.is_on());
        // Off: the Earth is the chip's, the worlds are not.
        assert!(first.may_draw(false) && !first.may_draw(true));
        first.switch(true);
        assert!(first.may_draw(true) && dir.join(MARKER_FILE).exists());
        // Back to the Earth or put away, all is well.
        assert!(first.may_draw(false) && !WorldsGpu::new(&dir).hung);
        assert!(first.may_draw(true));
        assert!(WorldsGpu::new(&dir).hung);
        assert!(!WorldsGpu::new(&dir).hung, "told once");
        globecraft_render::backend::draw_in_bands(false);
        std::fs::remove_dir_all(&dir).ok();
    }
}
