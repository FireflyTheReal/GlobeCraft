//! A tour as a movie file (E3, `tour.exportMovie`): its pre-render, made first when it
//! is missing or out of date, written as a QuickTime movie into the screenshots
//! folder (or to the path asked for) on a thread of its own.
use super::App;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

/// A movie being written: where, and the writer's answer (the bytes written).
pub(super) struct MovieJob {
    path: PathBuf,
    done: mpsc::Receiver<Result<u64, String>>,
}

/// Where a movie goes: `asked` (a bare name goes into `folder`; `.mov` is added when
/// it has another ending), or `folder/globecraft_tour_<name>_<seconds>.mov`.
fn movie_path(asked: Option<&str>, folder: &str, tour: &str, now_secs: u64) -> PathBuf {
    let path = match asked.filter(|path| !path.is_empty()) {
        Some(asked) if Path::new(asked).is_absolute() => PathBuf::from(asked),
        Some(asked) => Path::new(folder).join(asked),
        None => {
            let name: String = tour
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { '_' })
                .collect();
            Path::new(folder).join(format!("globecraft_tour_{name}_{now_secs}"))
        }
    };
    let is_movie = path
        .extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case("mov"));
    if is_movie {
        path
    } else {
        let mut name = path.into_os_string();
        name.push(".mov");
        PathBuf::from(name)
    }
}

impl App {
    /// `tour.exportMovie`: the named or selected tour as a movie. Pre-renders it first
    /// (at `fps` frames a second) when its frames are missing or out of date, then
    /// writes the movie.
    pub(super) fn export_tour_movie(
        &mut self,
        name: Option<&str>,
        path: Option<&str>,
        fps: Option<f64>,
    ) -> Result<Value, String> {
        if self.places.movie.is_some() {
            return Err("A movie is still being written.".into());
        }
        let (_, tour) = self.tour_named(name)?;
        let tour_name = tour.name.clone();
        let path = movie_path(
            path,
            &self.settings.screenshot_dir,
            &tour_name,
            globecraft_core::math::now_unix() as u64,
        );
        if self.places.prerender.is_some() {
            return Err("A tour is being pre-rendered; wait for it or stop it first.".into());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("Could not make {}: {error}", parent.display()))?;
        }
        if let Some((_, folder, manifest)) = self.prerendered(name) {
            self.write_tour_movie(folder, manifest, path.clone());
            return Ok(json!({"writing": path, "prerendered": true}));
        }
        self.prerender_tour(name, fps)?;
        self.places.movie_after_prerender = Some(path.clone());
        Ok(json!({"writing": path, "prerendering": tour_name}))
    }

    /// Starts writing the movie of a finished pre-render.
    pub(super) fn write_tour_movie(
        &mut self,
        folder: PathBuf,
        manifest: globecraft_data::tour_frames::Manifest,
        path: PathBuf,
    ) {
        let (answer, done) = mpsc::channel();
        let ctx = self.ctx.clone();
        let out = path.clone();
        let started = std::thread::Builder::new()
            .name("globecraft-tour-movie".into())
            .spawn(move || {
                let written = globecraft_data::tour_frames::write_movie(&folder, &manifest, &out)
                    .map_err(|error| error.to_string());
                let _ = answer.send(written);
                ctx.request_repaint();
            });
        if let Err(error) = started {
            self.status = format!("The movie could not be written: {error}");
            return;
        }
        self.status = self.lang.format(
            "tour-movie-writing-status",
            &[("path", path.display().to_string().into())],
        );
        self.places.movie = Some(MovieJob { path, done });
    }

    /// Each pass: reports a written movie.
    pub(super) fn poll_tour_movie(&mut self) {
        let Some(job) = &self.places.movie else {
            return;
        };
        let answer = match job.done.try_recv() {
            Ok(answer) => answer,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("the movie writer stopped".into()),
        };
        let path = job.path.display().to_string();
        self.places.movie = None;
        match answer {
            Ok(bytes) => {
                globecraft_data::log_line!("Tour movie: {path} ({bytes} bytes)");
                self.status = self.lang.format(
                    "tour-movie-done-status",
                    &[
                        ("path", path.into()),
                        (
                            "megabytes",
                            format!("{:.1}", bytes as f64 / 1_048_576.0).into(),
                        ),
                    ],
                );
            }
            Err(error) => {
                globecraft_data::log_line!("Tour movie: {path} failed: {error}");
                self.status = format!("The movie could not be written: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::movie_path;

    #[test]
    fn movies_go_into_the_screenshots_folder_as_mov() {
        assert_eq!(
            movie_path(None, "/pics", "Alps / Tour 1", 7),
            std::path::Path::new("/pics").join("globecraft_tour_Alps___Tour_1_7.mov")
        );
        assert_eq!(
            movie_path(Some("flight"), "/pics", "x", 7),
            std::path::Path::new("/pics").join("flight.mov")
        );
        let elsewhere = std::env::temp_dir();
        let asked = elsewhere.join("a.MOV");
        assert_eq!(movie_path(asked.to_str(), "/pics", "x", 7), asked);
        assert_eq!(
            movie_path(elsewhere.join("a.mp4").to_str(), "/pics", "x", 7),
            elsewhere.join("a.mp4.mov")
        );
    }
}
