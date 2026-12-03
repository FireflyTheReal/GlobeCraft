//! ffmpeg, found on the computer, encodes frames to H.264 as they come (raw RGB in
//! through a pipe), decodes a pre-render back to RGBA frames for playback, and
//! encodes screenshots as lossless WebP.
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};

/// Folders searched besides `PATH`: apps started from the Finder or a desktop menu get
/// a short `PATH` without Homebrew's or MacPorts' folders.
const EXTRA_DIRS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"];

/// libwebp's effort for lossless screenshots (0–6). On GlobeCraft screenshots (2 Dec
/// 2026) 4 took a fifth of 6's time for files 0–15 % larger, still 37–42 % under PNG.
const WEBP_EFFORT: &str = "4";

/// How a stream is encoded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Quality {
    /// A pre-render kept in the cache: small, played back in the app.
    Prerender,
    /// A movie to keep: visually lossless.
    Movie,
}

impl Quality {
    /// Pictures wider than this are scaled down (pixels).
    fn max_width_px(self) -> u32 {
        match self {
            Quality::Prerender => 1280,
            Quality::Movie => 3840,
        }
    }
    /// x264's constant rate factor (lower is better; 17 looks lossless) and preset.
    fn crf_and_preset(self) -> (&'static str, &'static str) {
        match self {
            Quality::Prerender => ("26", "veryfast"),
            Quality::Movie => ("17", "slow"),
        }
    }
}

/// The ffmpeg program, if the computer has one.
pub fn program() -> Option<PathBuf> {
    static FOUND: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    FOUND
        .get_or_init(|| {
            let name = if cfg!(windows) {
                "ffmpeg.exe"
            } else {
                "ffmpeg"
            };
            let path = std::env::var_os("PATH").unwrap_or_default();
            std::env::split_paths(&path)
                .chain(EXTRA_DIRS.iter().map(PathBuf::from))
                .map(|dir| dir.join(name))
                .find(|candidate| candidate.is_file())
        })
        .clone()
}

/// Whether the ffmpeg found can write WebP (libwebp), asked once.
pub fn has_webp() -> bool {
    static FOUND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| {
        let Some(program) = program() else {
            return false;
        };
        command(&program)
            .arg("-encoders")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains("libwebp"))
    })
}

/// Why pre-renders and movies cannot be made here.
pub fn missing() -> crate::Error {
    crate::Error::msg(
        "Pre-renders and movies need ffmpeg, which was not found. Install it \
         (Mac: brew install ffmpeg; Windows: winget install ffmpeg; Linux: your \
         package manager) and start GlobeCraft again.",
    )
}

fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        /// No console window for the child.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// The size a `width` × `height` picture is encoded at: within the quality's width,
/// both sides even (H.264's 4:2:0 colour needs it).
pub fn encoded_size(width: u32, height: u32, quality: Quality) -> (u32, u32) {
    let even = |value: u32| (value / 2 * 2).max(2);
    let out_width = width.min(quality.max_width_px());
    let out_height = (u64::from(height) * u64::from(out_width) / u64::from(width.max(1))) as u32;
    (even(out_width), even(out_height))
}

/// An encoder fed raw pixels through a pipe: H.264 frames, or one WebP picture.
pub struct Encoder {
    child: Child,
    input: Option<ChildStdin>,
    pub width: u32,
    pub height: u32,
}

impl Encoder {
    pub fn start(
        out: &Path,
        (width, height): (u32, u32),
        fps: f64,
        quality: Quality,
    ) -> Result<Self, crate::Error> {
        let program = program().ok_or_else(missing)?;
        let (out_width, out_height) = encoded_size(width, height, quality);
        let (crf, preset) = quality.crf_and_preset();
        let mut command = command(&program);
        command
            .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-s"])
            .arg(format!("{width}x{height}"))
            .arg("-r")
            .arg(format!("{fps}"))
            .args(["-i", "-", "-vf"])
            .arg(format!("scale={out_width}:{out_height}:flags=lanczos"))
            .args(["-c:v", "libx264", "-crf", crf, "-preset", preset])
            .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"])
            .args(["-f", "mp4", "-y"])
            .arg(out);
        Self::spawn(command, (out_width, out_height))
    }

    /// A lossless WebP of one `width` × `height` RGBA picture, its rows written in
    /// order with `frame`.
    pub fn webp(out: &Path, (width, height): (u32, u32)) -> Result<Self, crate::Error> {
        let program = program().ok_or_else(missing)?;
        let mut command = command(&program);
        command
            .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
            .arg(format!("{width}x{height}"))
            .args([
                "-i",
                "-",
                "-frames:v",
                "1",
                "-c:v",
                "libwebp",
                "-lossless",
                "1",
            ])
            .args(["-compression_level", WEBP_EFFORT, "-quality", "100"])
            .args(["-f", "webp", "-y"])
            .arg(out);
        Self::spawn(command, (width, height))
    }

    fn spawn(mut command: Command, (width, height): (u32, u32)) -> Result<Self, crate::Error> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let input = child.stdin.take();
        Ok(Self {
            child,
            input,
            width,
            height,
        })
    }

    /// Writes pixels: a whole frame of RGB rows, or a WebP picture's RGBA rows.
    pub fn frame(&mut self, rgb: &[u8]) -> Result<(), crate::Error> {
        let input = self
            .input
            .as_mut()
            .ok_or_else(|| crate::Error::msg("the encoder is closed"))?;
        if input.write_all(rgb).is_err() {
            return Err(self.failure());
        }
        Ok(())
    }

    /// Closes the stream and waits for the file.
    pub fn finish(mut self) -> Result<(), crate::Error> {
        drop(self.input.take());
        let status = self.child.wait()?;
        if status.success() {
            Ok(())
        } else {
            Err(self.failure())
        }
    }

    /// What ffmpeg said when it stopped.
    fn failure(&mut self) -> crate::Error {
        drop(self.input.take());
        let _ = self.child.wait();
        let mut said = String::new();
        if let Some(mut errors) = self.child.stderr.take() {
            let _ = errors.read_to_string(&mut said);
        }
        crate::Error::msg(format!("ffmpeg stopped: {}", said.trim()))
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        if self.input.is_some() {
            // Dropped before finishing (stopped): the file is not wanted.
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// An H.264 decoder giving `width` × `height` RGBA frames.
pub struct Decoder {
    child: Child,
    frame_bytes: usize,
}

impl Decoder {
    pub fn start(file: &Path, (width, height): (u32, u32)) -> Result<Self, crate::Error> {
        let program = program().ok_or_else(missing)?;
        let child = command(&program)
            .arg("-i")
            .arg(file)
            .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self {
            child,
            frame_bytes: width as usize * height as usize * 4,
        })
    }

    /// The next frame, or `None` at the end.
    pub fn frame(&mut self) -> Option<Vec<u8>> {
        let output = self.child.stdout.as_mut()?;
        let mut rgba = vec![0; self.frame_bytes];
        output.read_exact(&mut rgba).ok()?;
        Some(rgba)
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
