//! Pre-rendered tours and movies (E3; Julien, 2026-12-02: "like video but saved in
//! cache", then "real time compression with ffmpeg"). Frames go to ffmpeg as they are
//! made and become H.264: a pre-render, small, in a folder of the cache with a
//! manifest naming the picture each frame shows (a pause repeats one) and the view it
//! shows, so playback can leave the camera where the video was; or a movie file of
//! the best quality. Pre-renders last until the app starts again. Frames are encoded
//! and decoded on threads of their own; the interface only hands them over and takes
//! them back.
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use crate::ffmpeg;
pub use crate::ffmpeg::Quality;

/// Pre-renders kept: starting another removes the oldest beyond these.
const KEPT_PRERENDERS: usize = 3;
/// Pictures waiting to be encoded, and decoded frames waiting to be shown.
const PICTURES_IN_FLIGHT: usize = 4;
const FRAMES_AHEAD: usize = 8;
const MANIFEST: &str = "manifest.json";
const VIDEO: &str = "video.mp4";
const ROOT: &str = "tour_frames";

/// A view as six numbers: latitude, longitude, altitude (km), heading, tilt (degrees)
/// and the scene time (seconds since 1970).
pub type FrameView = [f64; 6];

/// What a pre-render holds.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Manifest {
    pub fps: f64,
    /// Per frame, the picture it shows (pictures are numbered from 0).
    pub frames: Vec<u32>,
    /// Per picture, the view it shows.
    pub views: Vec<FrameView>,
    /// Per picture, the world or the place in the solar system it shows
    /// (`Scene::code`).
    #[serde(default)]
    pub scenes: Vec<String>,
    /// The video's frame size (pixels).
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
}

/// Whether pre-renders and movies can be made here (ffmpeg was found), and why not.
pub fn available() -> Result<(), crate::Error> {
    ffmpeg::program().map(|_| ()).ok_or_else(ffmpeg::missing)
}

/// The folder of the pre-render with identity `key` (`tour_frames/<key>`).
pub fn folder(key: u64) -> PathBuf {
    crate::paths::cache_dir()
        .join(ROOT)
        .join(format!("{key:016x}"))
}

/// The finished pre-render in `folder`, if there is one.
pub fn load(folder: &Path) -> Option<Manifest> {
    let bytes = std::fs::read(folder.join(MANIFEST)).ok()?;
    let manifest: Manifest = serde_json::from_slice(&bytes).ok()?;
    (manifest.fps > 0.0
        && !manifest.frames.is_empty()
        && manifest.width > 0
        && folder.join(VIDEO).is_file())
    .then_some(manifest)
}

/// Removes every pre-render, at the app's start (they last one session): the folder
/// is renamed at once, so a new pre-render cannot meet it, and removed on a thread.
pub fn clear_at_start() {
    let cache = crate::paths::cache_dir();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let root = cache.join(ROOT);
    if root.exists()
        && let Err(error) = std::fs::rename(&root, cache.join(format!("{ROOT}-old-{stamp}")))
    {
        crate::log_line!("Tour frames: could not clear {}: {error}", root.display());
    }
    let started = std::thread::Builder::new()
        .name("globecraft-tour-frames-clear".into())
        .spawn(move || {
            let Ok(entries) = std::fs::read_dir(&cache) else {
                return;
            };
            for old in entries.flatten().map(|entry| entry.path()).filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with(&format!("{ROOT}-old-")))
            }) {
                if let Err(error) = std::fs::remove_dir_all(&old) {
                    crate::log_line!("Tour frames: could not remove {}: {error}", old.display());
                }
            }
        });
    if let Err(error) = started {
        crate::log_line!("Tour frames: could not start clearing: {error}");
    }
}

/// Removes the pre-renders beyond the newest `KEPT_PRERENDERS`, `keep` aside.
fn prune(keep: &Path) {
    let Some(root) = keep.parent() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut others: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && path != keep)
        .map(|path| {
            let changed = std::fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            (changed, path)
        })
        .collect();
    others.sort_by_key(|(changed, _)| std::cmp::Reverse(*changed));
    for (_, path) in others.into_iter().skip(KEPT_PRERENDERS - 1) {
        if let Err(error) = std::fs::remove_dir_all(&path) {
            crate::log_line!("Tour frames: could not remove {}: {error}", path.display());
        }
    }
}

/// A screen picture: RGB rows, `width` × `height`.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// Where the frames go.
pub enum Target {
    /// A pre-render in this cache folder (emptied first).
    Prerender(PathBuf),
    /// A movie file.
    Movie(PathBuf),
}

enum WriterJob {
    /// A picture, and how many frames come before it.
    Picture(usize, Picture),
    Finish(Manifest),
}

/// Encodes frames on its own thread as they come.
pub struct FrameWriter {
    jobs: Option<mpsc::SyncSender<WriterJob>>,
    results: mpsc::Receiver<Result<bool, String>>,
}

impl FrameWriter {
    /// Starts encoding to `target` at `fps` frames a second. `wake` is called after
    /// each picture is taken in and once the file is complete.
    pub fn start(
        target: Target,
        fps: f64,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Self, crate::Error> {
        available()?;
        let (quality, file, done, folder) = match target {
            Target::Prerender(folder) => {
                if folder.exists() {
                    std::fs::remove_dir_all(&folder)?;
                }
                std::fs::create_dir_all(&folder)?;
                prune(&folder);
                let video = folder.join(VIDEO);
                (Quality::Prerender, part(&video), video, Some(folder))
            }
            Target::Movie(path) => (Quality::Movie, part(&path), path, None),
        };
        let (jobs, inbox) = mpsc::sync_channel(PICTURES_IN_FLIGHT);
        let (report, results) = mpsc::channel();
        std::thread::Builder::new()
            .name("globecraft-tour-frames".into())
            .spawn(move || {
                let mut stream = Stream {
                    file,
                    fps,
                    quality,
                    encoder: None,
                    size: (0, 0),
                    written: 0,
                    last: Vec::new(),
                };
                for job in inbox {
                    let result = match job {
                        WriterJob::Picture(before, picture) => {
                            stream.picture(before, picture).map(|()| false)
                        }
                        WriterJob::Finish(manifest) => stream
                            .finish(manifest, &done, folder.as_deref())
                            .map(|()| true),
                    };
                    let failed = result.is_err();
                    let _ = report.send(result.map_err(|error| error.to_string()));
                    wake();
                    if failed {
                        return;
                    }
                }
            })
            .map_err(|error| crate::Error::msg(error.to_string()))?;
        Ok(Self {
            jobs: Some(jobs),
            results,
        })
    }

    /// Hands the picture over, with the number of frames before it (a pause before it
    /// repeats the picture before); gives it back while the encoder is still busy.
    pub fn offer(&self, frames_before: usize, picture: Picture) -> Result<(), Picture> {
        let Some(jobs) = &self.jobs else {
            return Err(picture);
        };
        match jobs.try_send(WriterJob::Picture(frames_before, picture)) {
            Ok(()) => Ok(()),
            Err(
                mpsc::TrySendError::Full(WriterJob::Picture(_, picture))
                | mpsc::TrySendError::Disconnected(WriterJob::Picture(_, picture)),
            ) => Err(picture),
            Err(_) => unreachable!("only pictures are offered"),
        }
    }

    /// Ends the stream after `manifest.frames` frames; a pre-render keeps the manifest
    /// beside its video and is then complete.
    pub fn finish(&mut self, manifest: Manifest) -> Result<(), String> {
        let jobs = self.jobs.take().ok_or("the frames are already finished")?;
        jobs.send(WriterJob::Finish(manifest))
            .map_err(|_| "the frame writer stopped".to_string())
    }

    /// What was written since last asked: an error, or whether the file is complete.
    pub fn poll(&self) -> Result<bool, String> {
        let mut finished = false;
        while let Ok(result) = self.results.try_recv() {
            finished |= result?;
        }
        Ok(finished)
    }
}

/// `path` with `.part` added: written there, renamed when complete.
fn part(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

/// The encoder's side of a `FrameWriter`.
struct Stream {
    file: PathBuf,
    fps: f64,
    quality: Quality,
    encoder: Option<ffmpeg::Encoder>,
    /// The size frames are handed to the encoder at: the first picture's.
    size: (u32, u32),
    written: usize,
    /// The last frame, repeated through pauses.
    last: Vec<u8>,
}

impl Stream {
    fn picture(&mut self, before: usize, picture: Picture) -> Result<(), crate::Error> {
        if self.encoder.is_none() {
            self.size = (picture.width, picture.height);
            self.encoder = Some(ffmpeg::Encoder::start(
                &self.file,
                self.size,
                self.fps,
                self.quality,
            )?);
        }
        self.repeat_until(before)?;
        let rgb = if (picture.width, picture.height) == self.size {
            picture.rgb
        } else {
            // The window changed size meanwhile: the stream keeps its first size.
            let image = image::RgbImage::from_raw(picture.width, picture.height, picture.rgb)
                .ok_or_else(|| crate::Error::msg("picture size does not match its pixels"))?;
            image::imageops::resize(
                &image,
                self.size.0,
                self.size.1,
                image::imageops::FilterType::Triangle,
            )
            .into_raw()
        };
        self.last = rgb;
        self.repeat_until(self.written + 1)
    }

    /// Writes the last frame again until `frames` are written.
    fn repeat_until(&mut self, frames: usize) -> Result<(), crate::Error> {
        let Some(encoder) = self.encoder.as_mut() else {
            return Ok(());
        };
        while self.written < frames {
            encoder.frame(&self.last)?;
            self.written += 1;
        }
        Ok(())
    }

    fn finish(
        &mut self,
        mut manifest: Manifest,
        done: &Path,
        folder: Option<&Path>,
    ) -> Result<(), crate::Error> {
        self.repeat_until(manifest.frames.len())?;
        let encoder = self
            .encoder
            .take()
            .ok_or_else(|| crate::Error::msg("no frames were made"))?;
        (manifest.width, manifest.height) = (encoder.width, encoder.height);
        encoder.finish()?;
        std::fs::rename(&self.file, done)?;
        if let Some(folder) = folder {
            let bytes = serde_json::to_vec(&manifest)
                .map_err(|error| crate::Error::msg(error.to_string()))?;
            let temporary = folder.join(format!("{MANIFEST}.part"));
            std::fs::write(&temporary, bytes)?;
            std::fs::rename(temporary, folder.join(MANIFEST))?;
        }
        Ok(())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // Stopped before the end: the encoder goes, and its unfinished file.
        if let Some(encoder) = self.encoder.take() {
            drop(encoder);
            let _ = std::fs::remove_file(&self.file);
        }
    }
}

/// A decoded frame: RGBA rows.
pub struct Decoded {
    pub frame: usize,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Decodes a pre-render's frames ahead of playback on its own thread.
pub struct FrameReader {
    frames: mpsc::Receiver<Decoded>,
}

impl FrameReader {
    /// Decodes the pre-render in `folder` from its first frame.
    pub fn start(folder: &Path, manifest: &Manifest, wake: impl Fn() + Send + 'static) -> Self {
        let (send, frames) = mpsc::sync_channel(FRAMES_AHEAD);
        let size = (manifest.width, manifest.height);
        let video = folder.join(VIDEO);
        let started = std::thread::Builder::new()
            .name("globecraft-tour-video".into())
            .spawn(move || {
                let mut decoder = match ffmpeg::Decoder::start(&video, size) {
                    Ok(decoder) => decoder,
                    Err(error) => {
                        crate::log_line!("Tour frames: could not play: {error}");
                        return;
                    }
                };
                let mut frame = 0;
                while let Some(rgba) = decoder.frame() {
                    let decoded = Decoded {
                        frame,
                        width: size.0 as usize,
                        height: size.1 as usize,
                        rgba,
                    };
                    // The reader was dropped: playback stopped (the decoder goes too).
                    if send.send(decoded).is_err() {
                        return;
                    }
                    wake();
                    frame += 1;
                }
            });
        if let Err(error) = started {
            crate::log_line!("Tour frames: could not start reading: {error}");
        }
        Self { frames }
    }

    /// The next decoded frame, if one is ready.
    pub fn next(&self) -> Option<Decoded> {
        self.frames.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_for(writer: &FrameWriter) -> bool {
        for _ in 0..1000 {
            match writer.poll() {
                Ok(true) => return true,
                Ok(false) => std::thread::sleep(std::time::Duration::from_millis(10)),
                Err(error) => panic!("{error}"),
            }
        }
        false
    }

    fn offer(writer: &FrameWriter, before: usize, mut picture: Picture) {
        while let Err(back) = writer.offer(before, picture) {
            picture = back;
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn frames_are_encoded_scaled_with_pauses_and_read_back_in_order() {
        if available().is_err() {
            println!("skipped: no ffmpeg here");
            return;
        }
        let folder = std::env::temp_dir()
            .join(format!("globecraft-tour-frames-{}", std::process::id()))
            .join("0000000000000001");
        let mut writer =
            FrameWriter::start(Target::Prerender(folder.clone()), 30.0, || {}).unwrap();
        // Wider than a pre-render keeps, and an odd height.
        let (wide, high) = (1400u32, 101u32);
        for (before, shade) in [(0usize, 0u8), (3, 200)] {
            let picture = Picture {
                width: wide,
                height: high,
                rgb: vec![shade; (wide * high * 3) as usize],
            };
            offer(&writer, before, picture);
        }
        let manifest = Manifest {
            fps: 30.0,
            frames: vec![0, 0, 0, 1, 1],
            views: vec![
                [1.0, 2.0, 3.0, 0.0, 45.0, 0.0],
                [1.5, 2.0, 3.0, 0.0, 45.0, 0.0],
            ],
            ..Manifest::default()
        };
        assert!(load(&folder).is_none(), "not complete before its manifest");
        writer.finish(manifest.clone()).unwrap();
        assert!(wait_for(&writer));
        let loaded = load(&folder).expect("complete");
        assert_eq!((loaded.width, loaded.height), (1280, 92));
        assert_eq!(loaded.frames, manifest.frames);
        let reader = FrameReader::start(&folder, &loaded, || {});
        let mut read = Vec::new();
        for _ in 0..1000 {
            if let Some(decoded) = reader.next() {
                read.push(decoded);
            } else if read.len() == 5 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(read.len(), 5, "every frame, pauses included");
        assert_eq!((read[0].width, read[0].height), (1280, 92));
        let shade = |decoded: &Decoded| decoded.rgba[decoded.rgba.len() / 2];
        assert!(
            shade(&read[2]) < 16 && shade(&read[3]) > 184,
            "{} {}",
            shade(&read[2]),
            shade(&read[3])
        );
        let _ = std::fs::remove_dir_all(folder.parent().unwrap());
    }

    #[test]
    fn a_movie_is_an_mp4_at_full_size() {
        if available().is_err() {
            println!("skipped: no ffmpeg here");
            return;
        }
        let dir = std::env::temp_dir().join(format!("globecraft-movie-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("tour.mp4");
        let mut writer = FrameWriter::start(Target::Movie(out.clone()), 30.0, || {}).unwrap();
        offer(
            &writer,
            0,
            Picture {
                width: 1400,
                height: 100,
                rgb: vec![90; 1400 * 100 * 3],
            },
        );
        writer
            .finish(Manifest {
                fps: 30.0,
                frames: vec![0; 30],
                ..Manifest::default()
            })
            .unwrap();
        assert!(wait_for(&writer));
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(&bytes[4..8], b"ftyp");
        assert!(!part(&out).exists());
        assert_eq!(
            ffmpeg::encoded_size(1400, 100, Quality::Movie),
            (1400, 100),
            "movies keep their size"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
