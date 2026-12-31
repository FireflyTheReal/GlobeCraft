//! A model content's photographs of its buildings' walls and roofs (PLATEAU's flights):
//! one picture for the content, kept as the GPU reads it (BC1: half a byte a pixel, an
//! eighth of RGBA), with its smaller levels down to one block.
use crate::Error;
use rayon::prelude::*;
use std::sync::atomic::{AtomicU64, Ordering};

/// A picture's longer side at most, and its shorter side at least (pixels, powers of
/// two): PLATEAU has a few of 8192. Central Tokyo's at up to 4096 took 420 MB.
pub const MAX_SIDE: u32 = 2048;
pub const MIN_SIDE: u32 = 32;
/// A BC1 block: this many pixels a side, and its bytes.
pub const BLOCK_PIXELS: u32 = 4;
pub const BLOCK_BYTES: u32 = 8;
/// Decoding takes at most this much memory for one picture (bytes).
const MAX_DECODE_BYTES: u64 = 256 * 1024 * 1024;
/// Pictures larger than this (pixels) are decoded one at a time: 8192 × 8192 takes
/// 200 MB while it is.
const LARGE_PIXELS: u64 = 4096 * 4096;
static LARGE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A content's photographs.
pub struct Facade {
    /// Its own among all loaded.
    pub id: u64,
    pub width: u32,
    pub height: u32,
    /// BC1 blocks, row by row; each level half the one before.
    pub levels: Vec<Vec<u8>>,
    /// Past its sides it begins again, as bricks are laid on a wall.
    pub repeats: bool,
}

impl std::fmt::Debug for Facade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Facade({}: {}×{})", self.id, self.width, self.height)
    }
}

impl Facade {
    /// Reads a WebP, JPEG or PNG picture.
    pub(crate) fn read(bytes: &[u8]) -> Result<Self, Error> {
        let bad = |error: image::ImageError| Error::Unsupported(format!("façade: {error}"));
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(MAX_DECODE_BYTES);
        let reader = || {
            let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes));
            reader.limits(limits.clone());
            reader.with_guessed_format()
        };
        let (width, height) = reader()?.into_dimensions().map_err(bad)?;
        let large = u64::from(width) * u64::from(height) > LARGE_PIXELS;
        let _one = large.then(|| {
            LARGE
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
        });
        Ok(Self::of(reader()?.decode().map_err(bad)?.into_rgb8()))
    }

    /// A picture at the powers of two nearest its size.
    pub fn of(mut picture: image::RgbImage) -> Self {
        let side = |length: u32| {
            let above = length.next_power_of_two();
            let nearest = if above - length > length - above / 2 {
                above / 2
            } else {
                above
            };
            nearest.max(MIN_SIDE)
        };
        while picture.width().max(picture.height()) >= 2 * MAX_SIDE {
            picture = halved(&picture);
        }
        let (width, height) = (side(picture.width()), side(picture.height()));
        let (width, height) = (width.min(MAX_SIDE), height.min(MAX_SIDE));
        if (width, height) != picture.dimensions() {
            picture = image::imageops::resize(
                &picture,
                width,
                height,
                image::imageops::FilterType::Triangle,
            );
        }
        let mut levels = vec![compressed(&picture)];
        while picture.width().min(picture.height()) > BLOCK_PIXELS {
            picture = halved(&picture);
            levels.push(compressed(&picture));
        }
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            width,
            height,
            levels,
            repeats: false,
        }
    }

    pub(crate) fn repeating(mut self) -> Self {
        self.repeats = true;
        self
    }

    pub(super) fn bytes(&self) -> usize {
        self.levels.iter().map(Vec::len).sum()
    }
}

/// Each two by two pixels as one.
fn halved(picture: &image::RgbImage) -> image::RgbImage {
    let (width, height) = ((picture.width() / 2).max(1), (picture.height() / 2).max(1));
    let row = picture.width() as usize * 3;
    let bytes = picture.as_raw();
    let mut half = vec![0u8; width as usize * height as usize * 3];
    half.par_chunks_mut(width as usize * 3)
        .enumerate()
        .for_each(|(y, out)| {
            let above = &bytes[2 * y * row..][..row];
            let below = bytes
                .get((2 * y + 1) * row..)
                .map_or(above, |rest| &rest[..row]);
            for (x, pixel) in out.chunks_exact_mut(3).enumerate() {
                let (left, right) = (6 * x, (6 * x + 3).min(row - 3));
                for channel in 0..3 {
                    let sum = u16::from(above[left + channel])
                        + u16::from(above[right + channel])
                        + u16::from(below[left + channel])
                        + u16::from(below[right + channel]);
                    pixel[channel] = ((sum + 2) / 4) as u8;
                }
            }
        });
    image::RgbImage::from_raw(width, height, half).expect("as many pixels as its size")
}

/// A picture whose sides are whole blocks, as BC1.
fn compressed(picture: &image::RgbImage) -> Vec<u8> {
    let across = (picture.width() / BLOCK_PIXELS) as usize;
    let down = (picture.height() / BLOCK_PIXELS) as usize;
    let row = picture.width() as usize * 3;
    let bytes = picture.as_raw();
    let mut blocks = vec![0u8; across * down * BLOCK_BYTES as usize];
    blocks
        .par_chunks_mut(across * BLOCK_BYTES as usize)
        .enumerate()
        .for_each(|(block_row, out)| {
            for (block, out) in out.chunks_exact_mut(BLOCK_BYTES as usize).enumerate() {
                let mut pixels = [[0i32; 3]; 16];
                for (i, pixel) in pixels.iter_mut().enumerate() {
                    let at = (block_row * 4 + i / 4) * row + (block * 4 + i % 4) * 3;
                    *pixel = [0, 1, 2].map(|channel| i32::from(bytes[at + channel]));
                }
                out.copy_from_slice(&encoded(&pixels));
            }
        });
    blocks
}

/// One block: its two colours at the ends of the channels' box, along the diagonal the
/// colours follow, and each pixel's nearest of the four on the line between them.
fn encoded(pixels: &[[i32; 3]; 16]) -> [u8; 8] {
    let (mut low, mut high) = ([255; 3], [0; 3]);
    let mut mean = [0; 3];
    for pixel in pixels {
        for channel in 0..3 {
            low[channel] = low[channel].min(pixel[channel]);
            high[channel] = high[channel].max(pixel[channel]);
            mean[channel] += pixel[channel];
        }
    }
    // A channel that falls as the widest one rises has its ends swapped.
    let widest = (0..3).max_by_key(|&c| high[c] - low[c]).unwrap_or(0);
    for channel in 0..3 {
        let together: i32 = pixels
            .iter()
            .map(|p| (16 * p[widest] - mean[widest]) * (16 * p[channel] - mean[channel]) / 256)
            .sum();
        // The ends a sixteenth inward: the pixels between fall nearer the four colours.
        let inset = (high[channel] - low[channel]) / 16;
        (low[channel], high[channel]) = (low[channel] + inset, high[channel] - inset);
        if together < 0 {
            std::mem::swap(&mut low[channel], &mut high[channel]);
        }
    }
    let packed = |c: [i32; 3]| {
        let [r, g, b] = [(c[0], 31), (c[1], 63), (c[2], 31)].map(|(v, top)| (v * top + 127) / 255);
        ((r << 11) | (g << 5) | b) as u16
    };
    let (mut first, mut second) = (packed(high), packed(low));
    // The first greater than the second: four colours and no transparent one.
    if first < second {
        std::mem::swap(&mut first, &mut second);
    }
    let mut indices = 0u32;
    if first != second {
        let palette = palette(first, second);
        for (i, pixel) in pixels.iter().enumerate() {
            let apart =
                |colour: &[i32; 3]| -> i32 { (0..3).map(|c| (colour[c] - pixel[c]).pow(2)).sum() };
            let nearest = (0..4).min_by_key(|&k| apart(&palette[k])).unwrap_or(0);
            indices |= (nearest as u32) << (2 * i);
        }
    }
    let mut out = [0; 8];
    out[..2].copy_from_slice(&first.to_le_bytes());
    out[2..4].copy_from_slice(&second.to_le_bytes());
    out[4..].copy_from_slice(&indices.to_le_bytes());
    out
}

/// A block's four colours (the first greater than the second).
fn palette(first: u16, second: u16) -> [[i32; 3]; 4] {
    let open = |packed: u16| {
        let packed = i32::from(packed);
        [
            (packed >> 11) * 255 / 31,
            ((packed >> 5) & 63) * 255 / 63,
            (packed & 31) * 255 / 31,
        ]
    };
    let (a, b) = (open(first), open(second));
    let between = |x: i32, y: i32| std::array::from_fn(|c| (x * a[c] + y * b[c]) / 3);
    [a, b, between(2, 1), between(1, 2)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(facade: &Facade, level: usize, x: u32, y: u32) -> [i32; 3] {
        let across = (facade.width >> level) / 4;
        let at = ((y / 4 * across + x / 4) * 8) as usize;
        let block = &facade.levels[level][at..at + 8];
        let word = |i: usize| u16::from_le_bytes([block[i], block[i + 1]]);
        let indices = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
        palette(word(0), word(2))[(indices >> (2 * (y % 4 * 4 + x % 4)) & 3) as usize]
    }

    #[test]
    fn a_picture_keeps_its_colours_at_every_level() {
        // Red falls as blue rises: the diagonal of the box has to be the right one.
        let colour = |x: u32| [255 - (x * 2) as u8, 90, (x * 2) as u8];
        let picture = image::RgbImage::from_fn(128, 128, |x, _| image::Rgb(colour(x)));
        let facade = Facade::of(picture);
        assert_eq!((facade.width, facade.height), (128, 128));
        assert_eq!(facade.levels.len(), 6, "128 to 4 pixels");
        assert_eq!(
            facade.bytes(),
            (128 * 128 + 64 * 64 + 32 * 32 + 16 * 16 + 64 + 16) / 2
        );
        for (level, x, y) in [(0, 5, 9), (0, 77, 100), (0, 127, 0), (1, 20, 40), (3, 9, 3)] {
            let middle = ((1 << level) - 1) / 2;
            let expected = colour((x << level) + middle);
            let found = opened(&facade, level, x, y);
            for channel in 0..3 {
                let apart = (found[channel] - i32::from(expected[channel])).abs();
                assert!(apart <= 16, "level {level}: {found:?} {expected:?}");
            }
        }
    }

    #[test]
    fn sides_become_powers_of_two_within_the_limits() {
        for ((width, height), sides) in [
            ((100, 40), (128, 32)),
            ((8192, 4096), (2048, 1024)),
            ((9, 700), (32, 512)),
        ] {
            let facade = Facade::of(image::RgbImage::new(width, height));
            assert_eq!((facade.width, facade.height), sides);
        }
    }

    #[test]
    fn a_broken_picture_is_an_error() {
        assert!(Facade::read(b"RIFF\0\0\0\0WEBPVP8 ").is_err());
    }
}
