//! A tour or the timeline's loop as a movie file (E3, `tour.exportMovie`,
//! `time.exportMovie`): the frames of a pre-render's run go to ffmpeg as they are
//! made and become an MP4 (H.264, the best quality) in the screenshots folder, or at
//! the path asked for. Nothing is kept in the cache.
use super::App;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Where a movie goes: `asked` (a bare name goes into `folder`; `.mp4` is added when
/// it has another ending), or `folder/globecraft_<stem>_<seconds>.mp4`.
fn movie_path(asked: Option<&str>, folder: &str, stem: &str, now_secs: u64) -> PathBuf {
    let path = match asked.filter(|path| !path.is_empty()) {
        Some(asked) if Path::new(asked).is_absolute() => PathBuf::from(asked),
        Some(asked) => Path::new(folder).join(asked),
        None => {
            let stem: String = stem
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { '_' })
                .collect();
            Path::new(folder).join(format!("globecraft_{stem}_{now_secs}"))
        }
    };
    let is_movie = path
        .extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case("mp4"));
    if is_movie {
        path
    } else {
        let mut name = path.into_os_string();
        name.push(".mp4");
        PathBuf::from(name)
    }
}

impl App {
    /// `tour.exportMovie`: the named or selected tour as a movie, from its first stop,
    /// at `fps` frames a second.
    pub(super) fn export_tour_movie(
        &mut self,
        name: Option<&str>,
        path: Option<&str>,
        fps: Option<f64>,
    ) -> Result<Value, String> {
        let (_, tour) = self.tour_named(name)?;
        let stem = format!("tour {}", tour.name);
        let path = self.movie_target(path, &stem)?;
        self.render_tour(name, fps, Some(path))
    }

    /// `time.exportMovie`: the timeline's loop at the view now as a movie.
    pub(super) fn export_time_loop_movie(
        &mut self,
        path: Option<&str>,
        fps: Option<f64>,
    ) -> Result<Value, String> {
        let path = self.movie_target(path, "loop")?;
        self.render_time_loop(fps, path)
    }

    /// Where the movie asked for goes, its folder made; refused while a pre-render or
    /// movie is under way.
    fn movie_target(&self, asked: Option<&str>, stem: &str) -> Result<PathBuf, String> {
        if self.places.prerender.is_some() {
            return Err("A pre-render or movie is under way; wait for it or stop it first.".into());
        }
        let path = movie_path(
            asked,
            &self.settings.screenshot_dir,
            stem,
            globecraft_core::math::now_unix() as u64,
        );
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("Could not make {}: {error}", parent.display()))?;
        }
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::movie_path;

    #[test]
    fn movies_go_into_the_screenshots_folder_as_mp4() {
        assert_eq!(
            movie_path(None, "/pics", "tour Alps / Tour 1", 7),
            std::path::Path::new("/pics").join("globecraft_tour_Alps___Tour_1_7.mp4")
        );
        assert_eq!(
            movie_path(Some("flight"), "/pics", "x", 7),
            std::path::Path::new("/pics").join("flight.mp4")
        );
        let elsewhere = std::env::temp_dir();
        let asked = elsewhere.join("a.MP4");
        assert_eq!(movie_path(asked.to_str(), "/pics", "x", 7), asked);
        assert_eq!(
            movie_path(elsewhere.join("a.mov").to_str(), "/pics", "x", 7),
            elsewhere.join("a.mov.mp4")
        );
    }
}
