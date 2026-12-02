//! Pre-rendered tours (Julien, 2026-12-02: "like video but saved in cache"): a tour's
//! frames as JPEG pictures in a folder of the cache, with a manifest naming the picture
//! each frame shows (a pause repeats one) and the view it shows, so playback can leave
//! the camera where the video was. Pictures are written and read on threads of their
//! own; the interface only hands them over and takes them back.
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

mod movie;
pub use movie::write_movie;

/// Pictures wider than this are scaled down before they are kept (pixels).
pub const MAX_FRAME_WIDTH_PX: u32 = 1920;
/// JPEG quality of the kept pictures (1 to 100).
const JPEG_QUALITY: u8 = 85;
/// Pre-renders kept: starting another removes the oldest beyond these.
const KEPT_PRERENDERS: usize = 3;
/// Pictures waiting to be written, and decoded ones waiting to be shown.
const PICTURES_IN_FLIGHT: usize = 4;
const FRAMES_AHEAD: usize = 8;
const MANIFEST: &str = "manifest.json";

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
}

/// The folder of the pre-render with identity `key` (`tour_frames/<key>`).
pub fn folder(key: u64) -> PathBuf {
    crate::paths::cache_dir()
        .join("tour_frames")
        .join(format!("{key:016x}"))
}

fn picture_path(folder: &Path, picture: u32) -> PathBuf {
    folder.join(format!("{picture:06}.jpg"))
}

/// The finished pre-render in `folder`, if there is one.
pub fn load(folder: &Path) -> Option<Manifest> {
    let bytes = std::fs::read(folder.join(MANIFEST)).ok()?;
    let manifest: Manifest = serde_json::from_slice(&bytes).ok()?;
    (manifest.fps > 0.0 && !manifest.frames.is_empty()).then_some(manifest)
}

/// Removes the pre-render in `folder` (a timeline loop's, once its movie is written).
pub fn discard(folder: &Path) {
    if let Err(error) = std::fs::remove_dir_all(folder) {
        crate::log_line!(
            "Tour frames: could not remove {}: {error}",
            folder.display()
        );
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

/// A screen picture to keep: RGB rows, `width` × `height`.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

enum WriterJob {
    Picture(u32, Picture),
    Finish(Manifest),
}

/// Writes a pre-render's pictures on its own thread.
pub struct FrameWriter {
    folder: PathBuf,
    jobs: Option<mpsc::SyncSender<WriterJob>>,
    results: mpsc::Receiver<Result<bool, String>>,
}

impl FrameWriter {
    /// Starts writing into `folder`, emptied first; older pre-renders beyond the kept
    /// number go. `wake` is called after each picture is written.
    pub fn start(folder: PathBuf, wake: impl Fn() + Send + 'static) -> Result<Self, crate::Error> {
        if folder.exists() {
            std::fs::remove_dir_all(&folder)?;
        }
        std::fs::create_dir_all(&folder)?;
        prune(&folder);
        let (jobs, inbox) = mpsc::sync_channel(PICTURES_IN_FLIGHT);
        let (report, results) = mpsc::channel();
        let into = folder.clone();
        std::thread::Builder::new()
            .name("globecraft-tour-frames".into())
            .spawn(move || {
                for job in inbox {
                    let result = match job {
                        WriterJob::Picture(index, picture) => {
                            write_picture(&picture_path(&into, index), picture).map(|()| false)
                        }
                        WriterJob::Finish(manifest) => {
                            write_manifest(&into, &manifest).map(|()| true)
                        }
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
            folder,
            jobs: Some(jobs),
            results,
        })
    }

    /// The folder the pictures go into.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Hands picture `index` over; gives it back while the writer is still busy.
    pub fn offer(&self, index: u32, picture: Picture) -> Result<(), Picture> {
        let Some(jobs) = &self.jobs else {
            return Err(picture);
        };
        match jobs.try_send(WriterJob::Picture(index, picture)) {
            Ok(()) => Ok(()),
            Err(
                mpsc::TrySendError::Full(WriterJob::Picture(_, picture))
                | mpsc::TrySendError::Disconnected(WriterJob::Picture(_, picture)),
            ) => Err(picture),
            Err(_) => unreachable!("only pictures are offered"),
        }
    }

    /// Writes the manifest after the pictures: the pre-render is then complete.
    pub fn finish(&mut self, manifest: Manifest) -> Result<(), String> {
        let jobs = self.jobs.take().ok_or("the frames are already finished")?;
        jobs.send(WriterJob::Finish(manifest))
            .map_err(|_| "the frame writer stopped".to_string())
    }

    /// What was written since last asked: an error, or whether the manifest is in.
    pub fn poll(&self) -> Result<bool, String> {
        let mut finished = false;
        while let Ok(result) = self.results.try_recv() {
            finished |= result?;
        }
        Ok(finished)
    }
}

fn write_picture(path: &Path, picture: Picture) -> Result<(), crate::Error> {
    let Picture { width, height, rgb } = picture;
    let image = image::RgbImage::from_raw(width, height, rgb)
        .ok_or_else(|| crate::Error::msg("picture size does not match its pixels"))?;
    let image = if width > MAX_FRAME_WIDTH_PX {
        let scaled_height =
            (u64::from(height) * u64::from(MAX_FRAME_WIDTH_PX) / u64::from(width)).max(1) as u32;
        image::imageops::resize(
            &image,
            MAX_FRAME_WIDTH_PX,
            scaled_height,
            image::imageops::FilterType::Triangle,
        )
    } else {
        image
    };
    let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, JPEG_QUALITY)
        .encode_image(&image)
        .map_err(|error| crate::Error::msg(error.to_string()))?;
    file.flush()?;
    Ok(())
}

fn write_manifest(folder: &Path, manifest: &Manifest) -> Result<(), crate::Error> {
    let bytes =
        serde_json::to_vec(manifest).map_err(|error| crate::Error::msg(error.to_string()))?;
    let temporary = folder.join(format!("{MANIFEST}.part"));
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(temporary, folder.join(MANIFEST))?;
    Ok(())
}

/// A decoded picture: RGBA rows.
pub struct Decoded {
    pub picture: u32,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Reads a pre-render's pictures ahead of playback on its own thread.
pub struct FrameReader {
    pictures: mpsc::Receiver<Result<Decoded, String>>,
    _stop: mpsc::Sender<()>,
}

impl FrameReader {
    /// Decodes `pictures` from `folder` in order, a few ahead of the one shown.
    pub fn start(folder: PathBuf, pictures: Vec<u32>, wake: impl Fn() + Send + 'static) -> Self {
        let (send, receive) = mpsc::sync_channel(FRAMES_AHEAD);
        let (stop, stopped) = mpsc::channel::<()>();
        let started = std::thread::Builder::new()
            .name("globecraft-tour-video".into())
            .spawn(move || {
                for picture in pictures {
                    if !matches!(stopped.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                        return;
                    }
                    let decoded = image::open(picture_path(&folder, picture))
                        .map(|image| {
                            let image = image.into_rgba8();
                            Decoded {
                                picture,
                                width: image.width() as usize,
                                height: image.height() as usize,
                                rgba: image.into_raw(),
                            }
                        })
                        .map_err(|error| error.to_string());
                    let failed = decoded.is_err();
                    if send.send(decoded).is_err() || failed {
                        return;
                    }
                    wake();
                }
            });
        if let Err(error) = started {
            crate::log_line!("Tour frames: could not start reading: {error}");
        }
        Self {
            pictures: receive,
            _stop: stop,
        }
    }

    /// The next decoded picture, if one is ready.
    pub fn next(&self) -> Option<Result<Decoded, String>> {
        self.pictures.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_for(writer: &FrameWriter) -> bool {
        for _ in 0..500 {
            match writer.poll() {
                Ok(true) => return true,
                Ok(false) => std::thread::sleep(std::time::Duration::from_millis(10)),
                Err(error) => panic!("{error}"),
            }
        }
        false
    }

    #[test]
    fn pictures_are_kept_scaled_and_read_back_in_order() {
        let folder = std::env::temp_dir()
            .join(format!("globecraft-tour-frames-{}", std::process::id()))
            .join("0000000000000001");
        let mut writer = FrameWriter::start(folder.clone(), || {}).unwrap();
        let wide = MAX_FRAME_WIDTH_PX + 80;
        for index in 0..2u32 {
            let mut picture = Picture {
                width: wide,
                height: 100,
                rgb: vec![(index * 200) as u8; wide as usize * 100 * 3],
            };
            while let Err(back) = writer.offer(index, picture) {
                picture = back;
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        let manifest = Manifest {
            fps: 30.0,
            frames: vec![0, 0, 0, 1],
            views: vec![
                [1.0, 2.0, 3.0, 0.0, 45.0, 0.0],
                [1.5, 2.0, 3.0, 0.0, 45.0, 0.0],
            ],
        };
        assert!(load(&folder).is_none(), "not complete before its manifest");
        writer.finish(manifest.clone()).unwrap();
        assert!(wait_for(&writer));
        assert_eq!(load(&folder), Some(manifest));
        let reader = FrameReader::start(folder.clone(), vec![0, 1], || {});
        let mut read = Vec::new();
        for _ in 0..500 {
            if let Some(decoded) = reader.next() {
                read.push(decoded.unwrap());
                if read.len() == 2 {
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(read.len(), 2);
        assert_eq!((read[0].width, read[0].height), (1920, 96));
        assert!(
            read[0].rgba[0] < 8 && read[1].rgba[0] > 192,
            "{} {}",
            read[0].rgba[0],
            read[1].rgba[0]
        );
        let _ = std::fs::remove_dir_all(folder.parent().unwrap());
    }
}
