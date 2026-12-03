//! Screenshots saved under a free name, never overwriting, streamed strip by strip
//! from where they are rendered.
use std::{
    fs::{File, OpenOptions},
    io::{BufWriter, ErrorKind, Write},
    path::{Path, PathBuf},
};

/// Creates `path`, or `path` with `_1`, `_2`… before the extension when it exists:
/// a screenshot never overwrites another.
fn create_unique(path: &Path) -> Result<(File, PathBuf), crate::Error> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut candidate = path.to_path_buf();
    let mut suffix = 0_u64;
    loop {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((file, candidate)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                suffix += 1;
                let mut name = path
                    .file_stem()
                    .ok_or_else(|| crate::Error::msg("Screenshot path has no filename"))?
                    .to_os_string();
                name.push(format!("_{suffix}"));
                if let Some(extension) = path.extension() {
                    name.push(".");
                    name.push(extension);
                }
                candidate = path.with_file_name(name);
            }
            Err(error) => return Err(error.into()),
        }
    }
}

/// Screenshots up to this many pixels are lossless WebP (Normal, Plus and Pro of a
/// big window); larger ones stay PNG, written strip by strip: ffmpeg holds the whole
/// picture, and WebP's sides end at `MAX_WEBP_SIDE_PX`.
const MAX_WEBP_PIXELS: u64 = 40_000_000;
const MAX_WEBP_SIDE_PX: u32 = 16_383;

enum Sink {
    Png(Box<png::StreamWriter<'static, BufWriter<File>>>),
    Webp(crate::ffmpeg::Encoder),
}

/// A screenshot written strip by strip, top to bottom: pictures larger than memory
/// should hold at once (a Pro Max screenshot is 8× the view). Lossless WebP through
/// ffmpeg where it can (about 40 % smaller; Julien, 2 Dec 2026), else PNG. Dropped
/// before `finish`, the partial file is deleted.
pub struct ScreenshotStrips {
    sink: Option<Sink>,
    path: PathBuf,
    credits: String,
}

impl ScreenshotStrips {
    /// Starts `width`×`height` RGBA at a free name next to `path` (its ending becomes
    /// `.webp` when it is one), with `credits` as the image's source text.
    pub fn create(
        path: &Path,
        width: u32,
        height: u32,
        credits: &str,
    ) -> Result<Self, crate::Error> {
        let webp = crate::ffmpeg::has_webp()
            && u64::from(width) * u64::from(height) <= MAX_WEBP_PIXELS
            && width.max(height) <= MAX_WEBP_SIDE_PX;
        Self::create_as(path, width, height, credits, webp)
    }

    /// `create`, as WebP or as PNG.
    pub(crate) fn create_as(
        path: &Path,
        width: u32,
        height: u32,
        credits: &str,
        webp: bool,
    ) -> Result<Self, crate::Error> {
        let path = if webp {
            path.with_extension("webp")
        } else {
            path.to_path_buf()
        };
        let (file, path) = create_unique(&path)?;
        let started = (|| -> Result<_, crate::Error> {
            if webp {
                drop(file);
                return Ok(Sink::Webp(crate::ffmpeg::Encoder::webp(
                    &path,
                    (width, height),
                )?));
            }
            let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.add_itxt_chunk("Source".into(), credits.into())?;
            Ok(Sink::Png(Box::new(
                encoder.write_header()?.into_stream_writer()?,
            )))
        })();
        match started {
            Ok(sink) => Ok(Self {
                sink: Some(sink),
                path,
                credits: credits.to_string(),
            }),
            Err(error) => {
                let _ = std::fs::remove_file(&path);
                Err(error)
            }
        }
    }
    /// The file being written.
    pub fn path(&self) -> &Path {
        &self.path
    }
    /// Appends whole rows of RGBA pixels.
    pub fn write_rows(&mut self, rows: &[u8]) -> Result<(), crate::Error> {
        match self.sink.as_mut() {
            Some(Sink::Png(stream)) => stream.write_all(rows)?,
            Some(Sink::Webp(encoder)) => encoder.frame(rows)?,
            None => return Err(crate::Error::msg("Screenshot already finished")),
        }
        Ok(())
    }
    /// Completes the file once every row was written.
    pub fn finish(mut self) -> Result<PathBuf, crate::Error> {
        let sink = self
            .sink
            .take()
            .ok_or_else(|| crate::Error::msg("Screenshot already finished"))?;
        let finished = (|| -> Result<(), crate::Error> {
            match sink {
                Sink::Png(stream) => stream.finish()?,
                Sink::Webp(encoder) => {
                    encoder.finish()?;
                    let picture = std::fs::read(&self.path)?;
                    let with_credits = webp_with_source(&picture, &self.credits)?;
                    let mut name = self.path.as_os_str().to_owned();
                    name.push(".part");
                    let temporary = PathBuf::from(name);
                    std::fs::write(&temporary, with_credits)?;
                    std::fs::rename(&temporary, &self.path)?;
                }
            }
            Ok(())
        })();
        match finished {
            Ok(()) => Ok(std::mem::take(&mut self.path)),
            Err(error) => {
                let _ = std::fs::remove_file(&self.path);
                Err(error)
            }
        }
    }
}

impl Drop for ScreenshotStrips {
    fn drop(&mut self) {
        if let Some(sink) = self.sink.take() {
            // Unfinished (cancelled or failed): the encoder stops and the partial
            // picture goes.
            drop(sink);
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// XMP flag of the extended WebP header (`VP8X`), and its alpha flag.
const VP8X_XMP: u8 = 0x04;
const VP8X_ALPHA: u8 = 0x10;

/// `webp` with `credits` as its XMP `dc:source`, as a PNG's "Source" text holds them:
/// a simple lossless file (`VP8L`) gets the extended header (`VP8X`) metadata needs.
fn webp_with_source(webp: &[u8], credits: &str) -> Result<Vec<u8>, crate::Error> {
    let bad = || crate::Error::msg("ffmpeg wrote an unexpected WebP file");
    if webp.len() < 12 || &webp[..4] != b"RIFF" || &webp[8..12] != b"WEBP" {
        return Err(bad());
    }
    // The chunks after the header: four-letter name, little-endian size, padded data.
    let mut chunks: Vec<([u8; 4], &[u8])> = Vec::new();
    let mut at = 12;
    while at + 8 <= webp.len() {
        let name: [u8; 4] = webp[at..at + 4].try_into().map_err(|_| bad())?;
        let size = u32::from_le_bytes(webp[at + 4..at + 8].try_into().map_err(|_| bad())?) as usize;
        let data = webp.get(at + 8..at + 8 + size).ok_or_else(bad)?;
        chunks.push((name, data));
        at += 8 + size + size % 2;
    }
    let mut header = match chunks.first() {
        Some((name, data)) if name.as_slice() == b"VP8X" => data.to_vec(),
        Some((name, data)) if name == b"VP8L" && data.len() >= 5 => {
            // VP8L: signature, then 14 bits width − 1, 14 bits height − 1, alpha used.
            let bits = u32::from_le_bytes(data[1..5].try_into().map_err(|_| bad())?);
            let width = (bits & 0x3FFF) + 1;
            let height = ((bits >> 14) & 0x3FFF) + 1;
            let alpha = (bits >> 28) & 1 == 1;
            let mut header = vec![if alpha { VP8X_ALPHA } else { 0 }, 0, 0, 0];
            header.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
            header.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
            chunks.insert(0, (*b"VP8X", &[]));
            header
        }
        _ => return Err(bad()),
    };
    header[0] |= VP8X_XMP;
    let xmp = format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF \
         xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:source>{}</dc:source>\
         </rdf:Description></rdf:RDF></x:xmpmeta>",
        escape_xml(credits)
    );
    let mut body = b"WEBP".to_vec();
    let mut chunk = |name: &[u8; 4], data: &[u8]| {
        body.extend_from_slice(name);
        body.extend_from_slice(&(data.len() as u32).to_le_bytes());
        body.extend_from_slice(data);
        if data.len() % 2 == 1 {
            body.push(0);
        }
    };
    for (name, data) in &chunks {
        match name {
            b"VP8X" => chunk(name, &header),
            b"XMP " => {}
            _ => chunk(name, data),
        }
    }
    chunk(b"XMP ", xmp.as_bytes());
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
