//! Whether the phone's graphics chip draws the other worlds: only if the user switches it
//! on. A Pixel 10 Pro (PowerVR DXT-48-1536, driver 26.1) froze as a whole on the way from
//! the Earth to Mars and Venus (2026-12-27), and no test off that phone shows it. Switched
//! on, their frames go to the chip in small pieces (`backend::draw_in_bands`), and a file
//! stands while it draws them: found at the next start, the phone did not come back from
//! it, and the switch is off again. 3D terrain as triangles (`relief_mesh`) has the same
//! guard, but is on unless switched off: smooth on that same phone, where the rays alone show
//! flashing tiles (Julien, 2026-12-29).
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const WORLDS_FILE: &str = "worlds-on-gpu.txt";
const TRIANGLES_FILE: &str = "triangles-on-gpu.txt";

#[derive(Clone)]
pub(crate) struct ChipSwitch {
    /// What it switches, for the log.
    what: &'static str,
    on: Arc<AtomicBool>,
    /// The file stands.
    drawing: Arc<AtomicBool>,
    marker: PathBuf,
    /// The last run ended while the chip drew it.
    pub(crate) hung: bool,
}

impl ChipSwitch {
    pub(crate) fn worlds(app_dir: &std::path::Path) -> Self {
        Self::new("Worlds on the GPU", app_dir.join(WORLDS_FILE))
    }
    pub(crate) fn triangles(app_dir: &std::path::Path) -> Self {
        Self::new("3D terrain as triangles", app_dir.join(TRIANGLES_FILE))
    }
    fn new(what: &'static str, marker: PathBuf) -> Self {
        let hung = marker.exists();
        if hung {
            globecraft_data::log_line!("{what}: the last run did not end well, off");
            std::fs::remove_file(&marker).ok();
        }
        Self {
            what,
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

    /// Before a frame, `with_relief` of the Earth or without: draws its 3D terrain as
    /// triangles where that is switched on.
    pub(crate) fn draw(&self, with_relief: bool) {
        globecraft_render::backend::draw_triangles(self.is_on());
        if with_relief && self.is_on() {
            self.begin();
        } else {
            self.rest();
        }
    }

    /// The file is on the disk before the chip gets the first frame.
    fn begin(&self) {
        if self.drawing.swap(true, Ordering::AcqRel) {
            return;
        }
        let written = std::fs::File::create(&self.marker).and_then(|file| file.sync_all());
        if let Err(error) = written {
            globecraft_data::log_line!("{}: {error}", self.what);
        }
    }

    /// Nothing of it is being drawn: the app rests or shows something else.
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
        let first = ChipSwitch::worlds(&dir);
        assert!(!first.hung && !first.is_on());
        // Off: the Earth is the chip's, the worlds are not.
        assert!(first.may_draw(false) && !first.may_draw(true));
        first.switch(true);
        assert!(first.may_draw(true) && dir.join(WORLDS_FILE).exists());
        // Back to the Earth or put away, all is well.
        assert!(first.may_draw(false) && !ChipSwitch::worlds(&dir).hung);
        assert!(first.may_draw(true));
        assert!(ChipSwitch::worlds(&dir).hung);
        assert!(!ChipSwitch::worlds(&dir).hung, "told once");
        globecraft_render::backend::draw_in_bands(false);
        // The triangles' switch has a file of its own.
        let triangles = ChipSwitch::triangles(&dir);
        triangles.draw(true);
        assert!(!triangles.hung && !dir.join(TRIANGLES_FILE).exists());
        triangles.switch(true);
        triangles.draw(true);
        assert!(ChipSwitch::triangles(&dir).hung && !ChipSwitch::worlds(&dir).hung);
        triangles.draw(false);
        globecraft_render::backend::draw_triangles(false);
        std::fs::remove_dir_all(&dir).ok();
    }
}
