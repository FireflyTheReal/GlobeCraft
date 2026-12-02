//! A pre-render as a movie file (E3): QuickTime with Photo-JPEG pictures, the kept
//! JPEGs copied in as they are, so nothing is decoded or compressed again. A pause is
//! one picture shown longer (its sample's duration), not a picture per frame.
//! QuickTime Player, VLC and video editors open it.
use super::{Manifest, picture_path};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;

/// Ticks of the movie's own clock a second (`mvhd`).
const MOVIE_TICKS_PER_SEC: u32 = 1000;
/// Ticks a second of the track's clock per frame a second: frame lengths stay whole.
const TRACK_TICKS_PER_FRAME: u32 = 100;
/// QuickTime's identity matrix (16.16 and 2.30 fixed point).
const MATRIX: [u32; 9] = [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];
/// 72 dots per inch, 16.16 fixed point.
const DPI_72: u32 = 72 << 16;

/// One sample: a picture and the frames it is shown for.
struct Sample {
    picture: u32,
    frames: u32,
}

/// Runs of frames showing one picture, in order.
fn samples(frames: &[u32]) -> Vec<Sample> {
    let mut samples: Vec<Sample> = Vec::new();
    for &picture in frames {
        match samples.last_mut() {
            Some(last) if last.picture == picture => last.frames += 1,
            _ => samples.push(Sample { picture, frames: 1 }),
        }
    }
    samples
}

/// Writes the pre-render in `folder` with `manifest` as a QuickTime movie at `out`
/// (through a `.part` file, so a stopped export leaves no broken movie). The bytes
/// written.
pub fn write_movie(folder: &Path, manifest: &Manifest, out: &Path) -> Result<u64, crate::Error> {
    let samples = samples(&manifest.frames);
    let first = samples
        .first()
        .ok_or_else(|| crate::Error::msg("the pre-render has no frames"))?;
    let (width, height) = image::ImageReader::open(picture_path(folder, first.picture))?
        .with_guessed_format()?
        .into_dimensions()
        .map_err(|error| crate::Error::msg(error.to_string()))?;
    let fps = manifest.fps.round().clamp(1.0, f64::from(u16::MAX)) as u32;
    let track_ticks = fps * TRACK_TICKS_PER_FRAME;

    let mut part = out.as_os_str().to_owned();
    part.push(".part");
    let part = std::path::PathBuf::from(part);
    let mut file = std::io::BufWriter::new(std::fs::File::create(&part)?);
    file.write_all(&atom(
        b"ftyp",
        &[b"qt  ".as_slice(), &[0, 0, 2, 0], b"qt  "].concat(),
    ))?;
    // The pictures, each once, under a 64-bit size filled in after them.
    let mdat_at = file.stream_position()?;
    file.write_all(&1u32.to_be_bytes())?;
    file.write_all(b"mdat")?;
    file.write_all(&0u64.to_be_bytes())?;
    let mut stored: std::collections::HashMap<u32, (u64, u32)> = Default::default();
    for sample in &samples {
        if stored.contains_key(&sample.picture) {
            continue;
        }
        let offset = file.stream_position()?;
        let bytes = std::fs::read(picture_path(folder, sample.picture))?;
        file.write_all(&bytes)?;
        let size = u32::try_from(bytes.len())
            .map_err(|_| crate::Error::msg("a picture is larger than 4 GB"))?;
        stored.insert(sample.picture, (offset, size));
    }
    let end = file.stream_position()?;
    file.seek(SeekFrom::Start(mdat_at + 8))?;
    file.write_all(&(end - mdat_at).to_be_bytes())?;
    file.seek(SeekFrom::Start(end))?;

    let frames: u64 = samples.iter().map(|sample| u64::from(sample.frames)).sum();
    let track_duration = frames * u64::from(TRACK_TICKS_PER_FRAME);
    let movie_duration = frames * u64::from(MOVIE_TICKS_PER_SEC) / u64::from(fps);
    let placed: Vec<(u64, u32)> = samples
        .iter()
        .map(|sample| stored[&sample.picture])
        .collect();
    let moov = atom(
        b"moov",
        &[
            mvhd(movie_duration),
            trak(
                (width, height),
                track_ticks,
                track_duration,
                movie_duration,
                &samples,
                &placed,
            ),
        ]
        .concat(),
    );
    file.write_all(&moov)?;
    file.flush()?;
    drop(file);
    std::fs::rename(&part, out)?;
    Ok(end + moov.len() as u64)
}

fn atom(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(&(body.len() as u32 + 8).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out
}

/// Big-endian fields one after another.
#[derive(Default)]
struct Fields(Vec<u8>);

impl Fields {
    fn u16(mut self, value: u16) -> Self {
        self.0.extend_from_slice(&value.to_be_bytes());
        self
    }
    fn u32(mut self, value: u32) -> Self {
        self.0.extend_from_slice(&value.to_be_bytes());
        self
    }
    fn bytes(mut self, value: &[u8]) -> Self {
        self.0.extend_from_slice(value);
        self
    }
    fn matrix(self) -> Self {
        MATRIX.iter().fold(self, |fields, value| fields.u32(*value))
    }
}

/// A duration in a 32-bit field (`movie` lasts at most ~49 days at 1000 ticks).
fn short(duration: u64) -> u32 {
    u32::try_from(duration).unwrap_or(u32::MAX)
}

fn mvhd(duration: u64) -> Vec<u8> {
    let body = Fields::default()
        .u32(0) // version, flags
        .u32(0)
        .u32(0) // created, changed
        .u32(MOVIE_TICKS_PER_SEC)
        .u32(short(duration))
        .u32(0x0001_0000) // rate 1.0
        .u16(0x0100) // volume 1.0
        .bytes(&[0; 10])
        .matrix()
        .bytes(&[0; 24]) // preview, poster, selection, current time
        .u32(2); // next track
    atom(b"mvhd", &body.0)
}

fn trak(
    (width, height): (u32, u32),
    ticks: u32,
    duration: u64,
    movie_duration: u64,
    samples: &[Sample],
    placed: &[(u64, u32)],
) -> Vec<u8> {
    let tkhd = Fields::default()
        .u32(0x0000_0003) // version 0; enabled, in the movie
        .u32(0)
        .u32(0)
        .u32(1) // track 1
        .u32(0)
        .u32(short(movie_duration))
        .bytes(&[0; 8])
        .u16(0) // layer
        .u16(0) // alternate group
        .u16(0) // volume
        .u16(0)
        .matrix()
        .u32(width << 16)
        .u32(height << 16);
    let mdhd = Fields::default()
        .u32(0)
        .u32(0)
        .u32(0)
        .u32(ticks)
        .u32(short(duration))
        .u16(0x7FFF) // language: unspecified
        .u16(0); // quality
    let media_handler = handler(b"mhlr", b"vide");
    let vmhd = Fields::default()
        .u32(0x0000_0001)
        .u16(0x0040) // graphics mode: copy with dither
        .bytes(&[0x80, 0, 0x80, 0, 0x80, 0]);
    let dref = Fields::default()
        .u32(0)
        .u32(1)
        .bytes(&atom(b"alis", &1u32.to_be_bytes())); // the data is in this file
    let minf = [
        atom(b"vmhd", &vmhd.0),
        handler(b"dhlr", b"alis"),
        atom(b"dinf", &atom(b"dref", &dref.0)),
        stbl((width, height), samples, placed),
    ]
    .concat();
    let mdia = [atom(b"mdhd", &mdhd.0), media_handler, atom(b"minf", &minf)].concat();
    atom(
        b"trak",
        &[atom(b"tkhd", &tkhd.0), atom(b"mdia", &mdia)].concat(),
    )
}

fn handler(kind: &[u8; 4], subtype: &[u8; 4]) -> Vec<u8> {
    let body = Fields::default()
        .u32(0)
        .bytes(kind)
        .bytes(subtype)
        .bytes(&[0; 12]) // manufacturer, flags, mask
        .bytes(&[0]); // empty name
    atom(b"hdlr", &body.0)
}

fn stbl((width, height): (u32, u32), samples: &[Sample], placed: &[(u64, u32)]) -> Vec<u8> {
    let mut compressor = [0u8; 32];
    let name = b"Photo - JPEG";
    compressor[0] = name.len() as u8;
    compressor[1..=name.len()].copy_from_slice(name);
    let entry = Fields::default()
        .bytes(&[0; 6])
        .u16(1) // data reference
        .u16(0) // version, revision
        .u16(0)
        .u32(0) // vendor
        .u32(0) // temporal quality
        .u32(0x0000_0200) // spatial quality: normal
        .u16(width.min(u32::from(u16::MAX)) as u16)
        .u16(height.min(u32::from(u16::MAX)) as u16)
        .u32(DPI_72)
        .u32(DPI_72)
        .u32(0) // data size
        .u16(1) // frames per sample
        .bytes(&compressor)
        .u16(24) // depth
        .u16(0xFFFF); // no colour table
    let stsd = Fields::default()
        .u32(0)
        .u32(1)
        .bytes(&atom(b"jpeg", &entry.0));
    // Durations: runs of equal lengths.
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for sample in samples {
        let ticks = sample.frames * TRACK_TICKS_PER_FRAME;
        match runs.last_mut() {
            Some((count, length)) if *length == ticks => *count += 1,
            _ => runs.push((1, ticks)),
        }
    }
    let stts = runs.iter().fold(
        Fields::default().u32(0).u32(runs.len() as u32),
        |fields, (count, ticks)| fields.u32(*count).u32(*ticks),
    );
    let stsc = Fields::default().u32(0).u32(1).u32(1).u32(1).u32(1);
    let stsz = placed.iter().fold(
        Fields::default().u32(0).u32(0).u32(placed.len() as u32),
        |fields, (_, size)| fields.u32(*size),
    );
    // Each sample is a chunk of its own; a picture shown twice is stored once.
    let wide = placed
        .iter()
        .any(|(offset, _)| *offset > u64::from(u32::MAX));
    let offsets = Fields::default().u32(0).u32(placed.len() as u32);
    let chunks = if wide {
        let fields = placed.iter().fold(offsets, |fields, (offset, _)| {
            fields.u32((offset >> 32) as u32).u32(*offset as u32)
        });
        atom(b"co64", &fields.0)
    } else {
        let fields = placed
            .iter()
            .fold(offsets, |fields, (offset, _)| fields.u32(*offset as u32));
        atom(b"stco", &fields.0)
    };
    let body = [
        atom(b"stsd", &stsd.0),
        atom(b"stts", &stts.0),
        atom(b"stsc", &stsc.0),
        atom(b"stsz", &stsz.0),
        chunks,
    ]
    .concat();
    atom(b"stbl", &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The atoms at the top of `bytes`, with their bodies.
    fn atoms(bytes: &[u8]) -> Vec<(String, &[u8])> {
        let mut found = Vec::new();
        let mut at = 0;
        while at + 8 <= bytes.len() {
            let mut size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
            let kind = String::from_utf8_lossy(&bytes[at + 4..at + 8]).into_owned();
            let mut head = 8;
            if size == 1 {
                size = u64::from_be_bytes(bytes[at + 8..at + 16].try_into().unwrap()) as usize;
                head = 16;
            }
            found.push((kind, &bytes[at + head..at + size]));
            at += size;
        }
        found
    }

    fn child<'a>(bytes: &'a [u8], path: &[&str]) -> &'a [u8] {
        path.iter().fold(bytes, |bytes, name| {
            atoms(bytes)
                .into_iter()
                .find(|(kind, _)| kind == name)
                .unwrap_or_else(|| panic!("no {name}"))
                .1
        })
    }

    fn u32_at(bytes: &[u8], at: usize) -> u32 {
        u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn a_prerender_becomes_a_movie_with_pauses_as_long_pictures() {
        let folder = std::env::temp_dir().join(format!("globecraft-movie-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        for picture in 0..3u32 {
            let image = image::RgbImage::from_pixel(64, 48, image::Rgb([picture as u8 * 90; 3]));
            image.save(picture_path(&folder, picture)).unwrap();
        }
        // Picture 0 held for 3 frames, 1 for 1, 2 for 2, then 1 again for 1.
        let manifest = Manifest {
            fps: 30.0,
            frames: vec![0, 0, 0, 1, 2, 2, 1],
            views: vec![[0.0; 6]; 3],
        };
        let out = folder.join("tour.mov");
        let written = write_movie(&folder, &manifest, &out).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(written, bytes.len() as u64);
        assert!(!folder.join("tour.mov.part").exists());

        let top: Vec<String> = atoms(&bytes).into_iter().map(|(kind, _)| kind).collect();
        assert_eq!(top, ["ftyp", "mdat", "moov"]);
        let mvhd = child(&bytes, &["moov", "mvhd"]);
        assert_eq!(u32_at(mvhd, 12), MOVIE_TICKS_PER_SEC);
        assert_eq!(u32_at(mvhd, 16), 7 * 1000 / 30, "7 frames at 30 a second");
        let stbl = child(&bytes, &["moov", "trak", "mdia", "minf", "stbl"]);
        let stsd = child(stbl, &["stsd"]);
        assert_eq!(&stsd[12..16], b"jpeg");
        let entry = &stsd[16..];
        assert_eq!(
            (
                u16::from_be_bytes([entry[24], entry[25]]),
                u16::from_be_bytes([entry[26], entry[27]])
            ),
            (64, 48)
        );
        let stts = child(stbl, &["stts"]);
        let runs: Vec<(u32, u32)> = (0..u32_at(stts, 4) as usize)
            .map(|run| (u32_at(stts, 8 + run * 8), u32_at(stts, 12 + run * 8)))
            .collect();
        assert_eq!(runs, [(1, 300), (1, 100), (1, 200), (1, 100)]);
        // Each sample's offset and size point at its JPEG, stored once.
        let stsz = child(stbl, &["stsz"]);
        let stco = child(stbl, &["stco"]);
        assert_eq!(u32_at(stsz, 8), 4);
        for (sample, picture) in [0u32, 1, 2, 1].into_iter().enumerate() {
            let offset = u32_at(stco, 8 + sample * 4) as usize;
            let size = u32_at(stsz, 12 + sample * 4) as usize;
            let jpeg = std::fs::read(picture_path(&folder, picture)).unwrap();
            assert_eq!(&bytes[offset..offset + size], jpeg.as_slice());
        }
        assert_eq!(
            u32_at(stco, 8 + 4),
            u32_at(stco, 8 + 12),
            "picture 1 stored once"
        );
        let _ = std::fs::remove_dir_all(&folder);
    }
}
