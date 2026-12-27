//! Pre-rendered tours and movies (Julien, 2026-12-02: "like video but saved in cache").
//! Pre-render (`tour.prerender`) steps a tour at a fixed rate; for each new view it
//! waits for the view's tiles and its still frame, then captures the globe as a Normal
//! screenshot does (with the buildings, borders, names and places drawn over it) and
//! hands the picture to the data crate's writer (`tour_frames`), which encodes it with
//! ffmpeg as it comes; a pause repeats the picture before. `tour.play` then plays the
//! video while it still matches the tour, and the globe is not drawn meanwhile;
//! stopping it leaves the camera and the time where the video was. A movie
//! (`tour_movie`) is the same run into a movie file.
use super::App;
use super::tours::SAME_TIME_SECS;
use eframe::egui;
use globecraft_core::body::Body;
use globecraft_core::camera::Cam;
use globecraft_core::tour::{Scene, Shown, Tour, TourPlayer};
use globecraft_data::tour_frames::{
    self, FrameReader, FrameView, FrameWriter, Manifest, Picture, Target,
};
use serde_json::{Value, json};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Bytes in a megabyte, as the movie's size is shown.
const BYTES_PER_MEGABYTE: f64 = 1_048_576.0;
/// Frames a second unless asked otherwise, and the rates taken.
const PRERENDER_FPS: f64 = 30.0;
const MIN_PRERENDER_FPS: f64 = 10.0;
const MAX_PRERENDER_FPS: f64 = 60.0;
/// A timeline loop's movie lasts at most this long.
const MAX_LOOP_MOVIE_SECS: f64 = 600.0;
/// A frame waits at most this long for its tiles and still frame; then it is kept as
/// it shows.
const FRAME_WAIT: Duration = Duration::from_secs(10);
/// A view of the solar system has been painted after this.
const SPACE_SETTLES: Duration = Duration::from_millis(30);

enum Phase {
    /// The view is set; its tiles and still frame are awaited since then.
    Waiting(Instant),
    /// The screen was asked for.
    Asked,
    /// Every picture is handed over; the file is being finished.
    Finishing,
}

/// What moves the view and the time from frame to frame.
pub(super) enum Drive {
    Tour(Box<TourPlayer>),
    /// A timeline loop at one view: `frames` more frames, each `step` seconds of
    /// scene time after the one before.
    Loop {
        cam: Cam,
        step: f64,
        frames: usize,
    },
}

impl Drive {
    fn advance(&mut self, dt: f64, view: (Cam, Scene), time: f64) -> Option<Shown> {
        match self {
            Drive::Tour(player) => player.advance(dt, view, time),
            Drive::Loop {
                cam: view,
                step,
                frames,
            } => {
                *frames = frames.checked_sub(1)?;
                Some(still(*view, time + *step))
            }
        }
    }
}

/// The node id a timeline loop's movie stands under: no tour's.
pub(super) const LOOP_PRERENDER_ID: u64 = u64::MAX;

/// A tour, or a timeline loop, being pre-rendered or made into a movie.
pub(super) struct Prerender {
    pub(super) id: u64,
    name: String,
    /// The movie file it makes; none for a pre-render.
    movie: Option<PathBuf>,
    drive: Drive,
    fps: f64,
    manifest: Manifest,
    /// Frames the tour lasts, for the progress shown.
    total: usize,
    /// The view set for the picture being made and when, and the frames still to
    /// repeat it (the first stop's pause).
    view: Shown,
    view_set: Instant,
    hold: usize,
    phase: Phase,
    writer: FrameWriter,
    /// A picture the writer had no room for yet.
    waiting_picture: Option<Picture>,
}

/// A pre-rendered tour playing as a video.
pub(super) struct Video {
    manifest: Manifest,
    reader: FrameReader,
    started: Instant,
    texture: Option<egui::TextureHandle>,
    /// The frame on the texture.
    shown: Option<usize>,
}

/// The frame rate asked for, within the rates taken.
fn prerender_fps(fps: Option<f64>) -> f64 {
    fps.unwrap_or(PRERENDER_FPS)
        .clamp(MIN_PRERENDER_FPS, MAX_PRERENDER_FPS)
}

/// A view and time as stored (`FrameView`), and back.
fn stored(view: &Shown) -> FrameView {
    let cam = view.cam;
    [cam.lat, cam.lon, cam.alt, cam.heading, cam.tilt, view.time]
}
fn view_of(stored: &FrameView, scene: Option<&String>) -> Shown {
    let [lat, lon, alt, heading, tilt, time] = *stored;
    let cam = Cam {
        lat,
        lon,
        alt,
        heading,
        tilt,
        look_up: 0.0,
    };
    Shown {
        scene: (scene.and_then(|code| Scene::from_code(code))).unwrap_or_default(),
        ..still(cam, time)
    }
}

/// A view of the Earth's globe at a time.
fn still(cam: Cam, time: f64) -> Shown {
    Shown {
        cam,
        scene: Scene::World(Body::Earth),
        time,
        leaving: None,
        dark: 0.0,
    }
}

impl App {
    /// What a pre-render of `tour` shows besides the tour itself: the basemap, the
    /// layers and the relief's height. A change makes the pre-render out of date.
    fn prerender_key(&self, tour: &Tour) -> u64 {
        self.prerender_key_of(&format!("{:?}", tour.stops))
    }

    /// `prerender_key` of what moves the view (`motion`, as text).
    fn prerender_key_of(&self, motion: &str) -> u64 {
        let mut hash = std::hash::DefaultHasher::new();
        motion.hash(&mut hash);
        self.effective_provider().code().hash(&mut hash);
        format!("{:?}", self.settings.layers.visible).hash(&mut hash);
        self.settings
            .layers
            .terrain_exaggeration
            .to_bits()
            .hash(&mut hash);
        hash.finish()
    }

    /// The finished pre-render of the named or selected tour that still matches it.
    pub(super) fn prerendered(&self, name: Option<&str>) -> Option<(u64, PathBuf, Manifest)> {
        let (id, tour) = self.tour_named(name).ok()?;
        let folder = tour_frames::folder(self.prerender_key(tour));
        let manifest = tour_frames::load(&folder)?;
        Some((id, folder, manifest))
    }

    /// Whether the selected tour has an up-to-date pre-render; the answer is kept until
    /// the tour, the basemap or the layers change, so the panel reads no file per frame.
    pub(super) fn selected_tour_prerendered(&mut self) -> bool {
        let Some(key) = self
            .tour_named(None)
            .ok()
            .map(|(_, tour)| self.prerender_key(tour))
        else {
            return false;
        };
        if let Some((known, answer)) = self.places.prerender_known
            && known == key
        {
            return answer;
        }
        let answer = tour_frames::load(&tour_frames::folder(key)).is_some();
        self.places.prerender_known = Some((key, answer));
        answer
    }

    /// The pre-render or movie running: its tour, how far it is (0 to 1) and whether
    /// it is a movie.
    pub(super) fn prerender_progress(&self) -> Option<(u64, f32, bool)> {
        let job = self.places.prerender.as_ref()?;
        let done = job.manifest.frames.len() as f32 / job.total.max(1) as f32;
        Some((job.id, done.min(1.0), job.movie.is_some()))
    }

    /// `tour.prerender`: renders the named or selected tour frame by frame into the
    /// cache, from its first stop, at `fps` frames a second.
    pub(super) fn prerender_tour(
        &mut self,
        name: Option<&str>,
        fps: Option<f64>,
    ) -> Result<Value, String> {
        self.render_tour(name, fps, None)
    }

    /// Renders the named or selected tour into the cache, or into the `movie` file.
    pub(super) fn render_tour(
        &mut self,
        name: Option<&str>,
        fps: Option<f64>,
        movie: Option<PathBuf>,
    ) -> Result<Value, String> {
        let fps = prerender_fps(fps);
        let (id, tour) = self.tour_named(name)?;
        let Some(first) = tour.stops.first().cloned() else {
            return Err(format!("'{}' has no stops", tour.name));
        };
        let tour = tour.clone();
        let time = first.time.unwrap_or_else(|| self.scene_unix());
        // The video starts at the first stop: its flight there is not in it.
        let total = ((tour.duration_secs() - first.fly_secs).max(0.0) * fps).ceil() as usize + 1;
        let target = match &movie {
            Some(path) => Target::Movie(path.clone()),
            None => Target::Prerender(tour_frames::folder(self.prerender_key(&tour))),
        };
        let writer = self.frame_writer(target, fps)?;
        self.start_prerender(Prerender {
            id,
            name: tour.name.clone(),
            movie,
            drive: Drive::Tour(Box::new(TourPlayer::from_stop(
                &tour,
                self.settings.earth_model,
                1,
            ))),
            fps,
            manifest: Manifest::default(),
            total,
            view: Shown {
                scene: first.scene,
                ..still(first.cam, time)
            },
            view_set: Instant::now(),
            hold: (first.wait_secs * fps).round() as usize,
            phase: Phase::Waiting(Instant::now()),
            writer,
            waiting_picture: None,
        });
        self.places.selection = Some(id);
        Ok(json!({"rendering": tour.name, "fps": fps, "frames": total}))
    }

    /// Renders the timeline's loop at the view now into the `movie` file, at `fps`
    /// frames a second (it lasts as long as the loop takes to play at the timeline's
    /// speed). The last frame is one step before the loop's end, so it loops seamlessly.
    pub(super) fn render_time_loop(
        &mut self,
        fps: Option<f64>,
        movie: PathBuf,
    ) -> Result<Value, String> {
        let fps = prerender_fps(fps);
        let (from, to) = self
            .time
            .loop_range()
            .ok_or("Set a loop on the timeline first.")?;
        let speed = self.timeline.speed.abs();
        if speed <= 0.0 {
            return Err("The timeline's speed is 0.".into());
        }
        let seconds = ((to - from) / speed).min(MAX_LOOP_MOVIE_SECS);
        let frames = ((seconds * fps).round() as usize).max(2);
        let step = (to - from) / frames as f64;
        let cam = self.cam;
        let writer = self.frame_writer(Target::Movie(movie.clone()), fps)?;
        self.start_prerender(Prerender {
            id: LOOP_PRERENDER_ID,
            name: self.lang.text("time-loop-movie-name").into(),
            movie: Some(movie),
            drive: Drive::Loop {
                cam,
                step,
                frames: frames - 1,
            },
            fps,
            manifest: Manifest::default(),
            total: frames,
            view: still(cam, from),
            view_set: Instant::now(),
            hold: 0,
            phase: Phase::Waiting(Instant::now()),
            writer,
            waiting_picture: None,
        });
        Ok(json!({"rendering": "time loop", "fps": fps, "frames": frames}))
    }

    fn frame_writer(&self, target: Target, fps: f64) -> Result<FrameWriter, String> {
        if self.screenshot_running() {
            return Err("A screenshot is still being made.".into());
        }
        let ctx = self.ctx.clone();
        FrameWriter::start(target, fps, move || ctx.request_repaint())
            .map_err(|error| error.to_string())
    }

    /// Starts `job` at its first view: anything moving the view stops, and the time
    /// holds still between frames (a live or running clock would move the sun under
    /// every frame).
    fn start_prerender(&mut self, mut job: Prerender) {
        self.places.prerender_known = None;
        self.stop_tour();
        self.stop_tour_video();
        self.places.recording = None;
        self.places.resume = None;
        self.motion.fly = None;
        let wall = globecraft_core::math::now_unix();
        self.time.play(0.0, wall);
        self.show_of_tour(job.view.clone());
        job.manifest = Manifest {
            fps: job.fps,
            frames: vec![0],
            views: vec![stored(&job.view)],
            scenes: vec![job.view.scene.code()],
            ..Manifest::default()
        };
        job.view_set = Instant::now();
        job.phase = Phase::Waiting(Instant::now());
        self.places.prerender = Some(job);
        self.ctx.request_repaint();
    }

    /// Whether a pre-render waits for the screen (the harness hands it one).
    #[cfg(test)]
    pub(super) fn prerender_asks_screen(&self) -> bool {
        self.places
            .prerender
            .as_ref()
            .is_some_and(|job| matches!(job.phase, Phase::Asked))
    }

    /// Whether a pre-render or a pre-rendered video holds the globe: its controls are
    /// left out meanwhile, as for a screenshot.
    pub(super) fn tour_video_running(&self) -> bool {
        self.places.prerender.is_some() || self.places.video.is_some()
    }

    /// Stops a pre-render or movie (its unfinished file goes) or a video, leaving the
    /// view where the video was. Whether one ran.
    pub(super) fn stop_tour_video(&mut self) -> bool {
        if self.places.prerender.take().is_some() {
            self.places.dark = 0.0;
            self.status = self.lang.text("tour-prerender-stopped-status").into();
            return true;
        }
        let Some(video) = self.places.video.take() else {
            return false;
        };
        let frame = video.shown.unwrap_or(0);
        let picture = video.manifest.frames.get(frame).copied().unwrap_or(0) as usize;
        if let Some(view) = video.manifest.views.get(picture) {
            let shown = view_of(view, video.manifest.scenes.get(picture));
            self.show_of_tour(shown);
        }
        true
    }

    /// Each pass: a pre-render keeps the frame on screen once it is still and its tiles
    /// are in, then sets the next view.
    pub(super) fn poll_prerender(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.places.prerender else {
            return;
        };
        match job.writer.poll() {
            Ok(false) => {}
            Ok(true) => {
                let name = job.name.clone();
                let seconds = job.manifest.frames.len() as f64 / job.fps;
                let movie = job.movie.clone();
                self.places.prerender = None;
                self.places.prerender_known = None;
                self.places.dark = 0.0;
                self.status = match movie {
                    Some(path) => {
                        let bytes = std::fs::metadata(&path).map_or(0, |meta| meta.len());
                        globecraft_data::log_line!("Movie: {} ({bytes} bytes)", path.display());
                        self.lang.format(
                            "tour-movie-done-status",
                            &[
                                ("path", path.display().to_string().into()),
                                (
                                    "megabytes",
                                    format!("{:.1}", bytes as f64 / BYTES_PER_MEGABYTE).into(),
                                ),
                            ],
                        )
                    }
                    None => self.lang.format(
                        "tour-prerender-done-status",
                        &[
                            ("name", name.into()),
                            ("seconds", format!("{seconds:.0}").into()),
                        ],
                    ),
                };
                return;
            }
            Err(error) => {
                globecraft_data::log_line!("Tour frames: {error}");
                self.places.prerender = None;
                self.status = globecraft_core::language::Lang::En
                    .format("tour-prerender-error", &[("error", error.into())]);
                return;
            }
        }
        let Some(job) = &mut self.places.prerender else {
            return;
        };
        // A picture the writer could not take yet goes first.
        if let Some(picture) = job.waiting_picture.take() {
            let before = job.manifest.frames.len() - 1;
            if let Err(picture) = job.writer.offer(before, picture) {
                job.waiting_picture = Some(picture);
                ctx.request_repaint_after(Duration::from_millis(20));
                return;
            }
            self.next_tour_frame();
            return;
        }
        // The user moved the view: the frames would not be the tour's. Their input
        // counts, not the camera: following the relief nudges it under each view.
        if self.frame.last_input > job.view_set && !matches!(job.phase, Phase::Finishing) {
            self.stop_tour_video();
            return;
        }
        match job.phase {
            Phase::Finishing => {}
            Phase::Waiting(since) => {
                // The solar system is drawn at once, with the picture before it.
                let in_space = self.space.open && since.elapsed() >= SPACE_SETTLES;
                let settled = in_space
                    || self.tiles.cache.inflight() == 0
                        && self.frame.renderer.is_idle()
                        && !self.frame.renderer.waits_for_tiles()
                        && !self.borders.loader.is_loading()
                        && self.frame.renderer.shows_still(self.frame.view_key)
                        && !self.space.open;
                if settled || since.elapsed() >= FRAME_WAIT {
                    job.phase = Phase::Asked;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                }
                ctx.request_repaint_after(Duration::from_millis(50));
            }
            Phase::Asked => {
                let image = ctx.input(|input| {
                    input.raw.events.iter().find_map(|event| match event {
                        egui::Event::Screenshot { image, .. } => Some(image.clone()),
                        _ => None,
                    })
                });
                let Some(image) = image else {
                    ctx.request_repaint();
                    return;
                };
                let Some(rect) = super::ui::surface::globe_rect(ctx) else {
                    self.stop_tour_video();
                    return;
                };
                let picture = globe_picture(&image, rect, ctx.pixels_per_point());
                let Some(job) = &mut self.places.prerender else {
                    return;
                };
                let before = job.manifest.frames.len() - 1;
                match job.writer.offer(before, picture) {
                    Ok(()) => self.next_tour_frame(),
                    Err(picture) => {
                        job.waiting_picture = Some(picture);
                        ctx.request_repaint_after(Duration::from_millis(20));
                    }
                }
            }
        }
    }

    /// After a picture: the frames repeating it, then the next view, or the end.
    fn next_tour_frame(&mut self) {
        let scene = self.scene_unix();
        let view = self.viewed();
        let Some(job) = &mut self.places.prerender else {
            return;
        };
        let picture = job.manifest.views.len() as u32 - 1;
        let dt = 1.0 / job.fps;
        loop {
            if job.hold > 0 {
                job.hold -= 1;
                job.manifest.frames.push(picture);
                continue;
            }
            match job.drive.advance(dt, view.clone(), scene) {
                None => {
                    job.phase = Phase::Finishing;
                    let manifest = job.manifest.clone();
                    if let Err(error) = job.writer.finish(manifest) {
                        self.places.prerender = None;
                        self.status = globecraft_core::language::Lang::En
                            .format("tour-prerender-error", &[("error", error.into())]);
                    }
                    return;
                }
                Some(next) => {
                    let same = Shown {
                        time: job.view.time,
                        ..next.clone()
                    } == job.view;
                    if same && (next.time - job.view.time).abs() <= SAME_TIME_SECS {
                        job.manifest.frames.push(picture);
                        continue;
                    }
                    job.manifest.frames.push(picture + 1);
                    job.manifest.views.push(stored(&next));
                    job.manifest.scenes.push(next.scene.code());
                    job.view = next.clone();
                    job.view_set = Instant::now();
                    job.phase = Phase::Waiting(Instant::now());
                    let done = job.manifest.frames.len();
                    let (name, total) = (job.name.clone(), job.total);
                    let message = if job.movie.is_some() {
                        "tour-movie-status"
                    } else {
                        "tour-prerender-status"
                    };
                    self.show_of_tour(next);
                    self.status = self.lang.format(
                        message,
                        &[
                            ("name", name.into()),
                            ("frame", done.to_string().into()),
                            ("frames", total.to_string().into()),
                        ],
                    );
                    return;
                }
            }
        }
    }

    /// `tour.play` of a tour with an up-to-date pre-render, from its start: plays the
    /// pictures. None when it has none.
    pub(super) fn play_tour_video(&mut self, name: Option<&str>) -> Option<Value> {
        let (_, folder, manifest) = self.prerendered(name)?;
        self.stop_tour();
        self.stop_tour_video();
        self.places.recording = None;
        self.places.resume = None;
        self.motion.fly = None;
        // It plays in the globe's place.
        self.space.close();
        self.night.close();
        let ctx = self.ctx.clone();
        let seconds = manifest.frames.len() as f64 / manifest.fps;
        self.places.video = Some(Video {
            reader: FrameReader::start(&folder, &manifest, move || ctx.request_repaint()),
            manifest,
            started: Instant::now(),
            texture: None,
            shown: None,
        });
        self.ctx.request_repaint();
        globecraft_data::log_line!("Tour video: playing {seconds:.1} s");
        Some(json!({"playing": "pre-rendered", "seconds": seconds}))
    }

    /// Draws the video over the globe's area while one plays; a click, a drag or
    /// Escape stops it. Whether it drew (the globe is then not drawn).
    pub(super) fn draw_tour_video(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(video) = &mut self.places.video else {
            return false;
        };
        let viewport = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
        let frame = (video.started.elapsed().as_secs_f64() * video.manifest.fps) as usize;
        if frame >= video.manifest.frames.len() {
            // The end: the view stays where the video ended.
            globecraft_data::log_line!("Tour video: ended after {frame} frames");
            self.stop_tour_video();
            return false;
        }
        // Take decoded frames up to this one; only the last taken is shown.
        let mut newest = None;
        while video.shown.is_none_or(|shown| shown < frame) {
            let Some(decoded) = video.reader.next() else {
                break;
            };
            video.shown = Some(decoded.frame);
            newest = Some(decoded);
        }
        if let Some(decoded) = newest {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [decoded.width, decoded.height],
                &decoded.rgba,
            );
            match &mut video.texture {
                Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                None => {
                    video.texture = Some(ui.ctx().load_texture(
                        "tour-video",
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
            }
        }
        let painter = ui.painter_at(viewport);
        painter.rect_filled(viewport, 0.0, egui::Color32::BLACK);
        if let Some(texture) = &video.texture {
            let size = texture.size_vec2();
            let scale = (viewport.width() / size.x).min(viewport.height() / size.y);
            painter.image(
                texture.id(),
                egui::Rect::from_center_size(viewport.center(), size * scale),
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        ui.ctx().request_repaint();
        let escape = ui.input(|input| input.key_pressed(egui::Key::Escape));
        if response.clicked() || response.drag_started() || escape {
            globecraft_data::log_line!(
                "Tour video: stopped at frame {frame} (click {}, drag {}, Escape {escape})",
                response.clicked(),
                response.drag_started()
            );
            self.stop_tour_video();
        }
        true
    }
}

/// The globe's part of a screen picture, as RGB rows.
pub(super) fn globe_picture(
    image: &egui::ColorImage,
    rect: egui::Rect,
    pixels_per_point: f32,
) -> Picture {
    let [image_w, image_h] = image.size;
    let to =
        |value: f32, most: usize| ((value * pixels_per_point).round().max(0.0) as usize).min(most);
    let (left, right) = (to(rect.left(), image_w), to(rect.right(), image_w));
    let (top, bottom) = (to(rect.top(), image_h), to(rect.bottom(), image_h));
    let (width, height) = (right.saturating_sub(left), bottom.saturating_sub(top));
    let mut rgb = Vec::with_capacity(width * height * 3);
    for row in top..bottom {
        for pixel in &image.pixels[row * image_w + left..row * image_w + right] {
            rgb.extend_from_slice(&[pixel.r(), pixel.g(), pixel.b()]);
        }
    }
    Picture {
        width: width as u32,
        height: height as u32,
        rgb,
    }
}
