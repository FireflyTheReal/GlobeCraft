//! Cloud-optimised GeoTIFFs read by HTTP ranges: a file's header once, then only the
//! internal tiles a map tile needs. Single-band float tiles, LERC-compressed (LINZ's
//! elevation) or uncompressed; its full resolution first, then its overviews.
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

/// The first read of a file: LINZ's sheets hold every level's tile table in their
/// first 30 KB.
const FIRST_READ_BYTES: u64 = 64 * 1024;
/// A header that needs more than this is not one we read.
const MAX_HEADER_BYTES: u64 = 4 * 1024 * 1024;
/// One internal tile at most (a 512 × 512 float tile uncompressed is 1 MiB).
const MAX_TILE_BYTES: u64 = 4 * 1024 * 1024;
/// Headers kept in memory (files' tile tables, about 50 KB each).
const MAX_HEADERS: usize = 64;

const TAG_WIDTH: u16 = 256;
const TAG_HEIGHT: u16 = 257;
const TAG_BITS: u16 = 258;
const TAG_COMPRESSION: u16 = 259;
const TAG_TILE_WIDTH: u16 = 322;
const TAG_TILE_HEIGHT: u16 = 323;
const TAG_TILE_OFFSETS: u16 = 324;
const TAG_TILE_BYTES: u16 = 325;
const TAG_SAMPLE_FORMAT: u16 = 339;
const TAG_PIXEL_SCALE: u16 = 33550;
const TAG_TIEPOINT: u16 = 33922;
const TAG_GDAL_NODATA: u16 = 42113;
/// GDAL's LercParameters: the LERC version and what wraps it (0 nothing).
const TAG_LERC_PARAMETERS: u16 = 50674;

const COMPRESSION_NONE: u32 = 1;
const COMPRESSION_LERC: u32 = 34887;
const SAMPLE_FORMAT_FLOAT: u32 = 3;

/// One resolution of a file.
#[derive(Debug)]
pub(super) struct Level {
    pub width: u32,
    pub height: u32,
    pub tile_width: u32,
    pub tile_height: u32,
    /// Map units a pixel spans; the file's west and north edges are the same at
    /// every level.
    pub pixel: f64,
    offsets: Vec<u64>,
    byte_counts: Vec<u64>,
    lerc: bool,
}

impl Level {
    pub fn tiles_across(&self) -> u32 {
        self.width.div_ceil(self.tile_width)
    }
}

/// A file's levels, its full resolution first.
#[derive(Debug)]
pub(super) struct Cog {
    pub levels: Vec<Level>,
    /// The west and north edges (map units).
    pub west: f64,
    pub north: f64,
    pub nodata: Option<f32>,
}

/// What reading a header found.
enum Parsed {
    Cog(Cog),
    /// The header reaches this far into the file.
    NeedsBytes(u64),
}

/// Byte order and the little readers.
#[derive(Clone, Copy)]
struct Bytes<'a> {
    data: &'a [u8],
    little: bool,
}

impl<'a> Bytes<'a> {
    fn get<const N: usize>(&self, at: u64) -> Option<[u8; N]> {
        let at = usize::try_from(at).ok()?;
        self.data.get(at..at.checked_add(N)?)?.try_into().ok()
    }
    fn u16(&self, at: u64) -> Option<u16> {
        let b = self.get::<2>(at)?;
        Some(if self.little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    }
    fn u32(&self, at: u64) -> Option<u32> {
        let b = self.get::<4>(at)?;
        Some(if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    }
    fn f64(&self, at: u64) -> Option<f64> {
        let b = self.get::<8>(at)?;
        Some(if self.little {
            f64::from_le_bytes(b)
        } else {
            f64::from_be_bytes(b)
        })
    }
}

/// A directory entry: its type, count and where its values are (inline or not).
#[derive(Clone, Copy)]
struct Entry {
    kind: u16,
    count: u64,
    at: u64,
}

const TYPE_ASCII: u16 = 2;
const TYPE_SHORT: u16 = 3;
const TYPE_LONG: u16 = 4;
const TYPE_DOUBLE: u16 = 12;

fn type_size(kind: u16) -> u64 {
    match kind {
        TYPE_SHORT => 2,
        TYPE_LONG => 4,
        TYPE_DOUBLE => 8,
        _ => 1,
    }
}

fn parse(data: &[u8]) -> Result<Parsed, crate::Error> {
    let bad = |what: &str| crate::Error::msg(format!("COG: {what}"));
    let little = match data.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return Err(bad("not a TIFF")),
    };
    let bytes = Bytes { data, little };
    if bytes.u16(2) != Some(42) {
        return Err(bad("only classic TIFF is read"));
    }
    let mut next = u64::from(bytes.u32(4).ok_or_else(|| bad("cut short"))?);
    let mut needed = 0u64;
    let mut levels = Vec::new();
    let (mut west, mut north, mut base_pixel, mut nodata) = (None, None, None, None);
    while next != 0 {
        let Some(count) = bytes.u16(next) else {
            return Ok(Parsed::NeedsBytes(next + 2));
        };
        let end = next + 2 + u64::from(count) * 12 + 4;
        if end > data.len() as u64 {
            return Ok(Parsed::NeedsBytes(end));
        }
        let mut entries: HashMap<u16, Entry> = HashMap::new();
        for i in 0..u64::from(count) {
            let at = next + 2 + i * 12;
            let (Some(tag), Some(kind), Some(n)) =
                (bytes.u16(at), bytes.u16(at + 2), bytes.u32(at + 4))
            else {
                return Err(bad("cut short"));
            };
            let n = u64::from(n);
            let inline = type_size(kind) * n <= 4;
            let values_at = if inline {
                at + 8
            } else {
                u64::from(bytes.u32(at + 8).ok_or_else(|| bad("cut short"))?)
            };
            needed = needed.max(values_at + type_size(kind) * n);
            entries.insert(
                tag,
                Entry {
                    kind,
                    count: n,
                    at: values_at,
                },
            );
        }
        next = u64::from(bytes.u32(end - 4).unwrap_or(0));
        if needed > data.len() as u64 {
            return Ok(Parsed::NeedsBytes(needed));
        }
        let number = |tag: u16, index: u64| -> Option<u64> {
            let entry = entries.get(&tag)?;
            (index < entry.count).then_some(())?;
            match entry.kind {
                TYPE_SHORT => bytes.u16(entry.at + 2 * index).map(u64::from),
                TYPE_LONG => bytes.u32(entry.at + 4 * index).map(u64::from),
                _ => None,
            }
        };
        let numbers = |tag: u16| -> Option<Vec<u64>> {
            let entry = entries.get(&tag)?;
            (0..entry.count).map(|i| number(tag, i)).collect()
        };
        let (Some(width), Some(height), Some(tile_width), Some(tile_height)) = (
            number(TAG_WIDTH, 0),
            number(TAG_HEIGHT, 0),
            number(TAG_TILE_WIDTH, 0),
            number(TAG_TILE_HEIGHT, 0),
        ) else {
            return Err(bad("not tiled"));
        };
        if number(TAG_BITS, 0) != Some(32)
            || number(TAG_SAMPLE_FORMAT, 0) != Some(u64::from(SAMPLE_FORMAT_FLOAT))
        {
            return Err(bad("not 32-bit float"));
        }
        let lerc = match number(TAG_COMPRESSION, 0).map(|c| c as u32) {
            Some(COMPRESSION_LERC) => {
                // Version, then what wraps it: only bare LERC is read.
                if number(TAG_LERC_PARAMETERS, 1).is_some_and(|wrap| wrap != 0) {
                    return Err(bad("LERC wrapped in Deflate or Zstd"));
                }
                true
            }
            Some(COMPRESSION_NONE) | None => false,
            Some(other) => return Err(bad(&format!("compression {other}"))),
        };
        let (Some(offsets), Some(byte_counts)) =
            (numbers(TAG_TILE_OFFSETS), numbers(TAG_TILE_BYTES))
        else {
            return Err(bad("no tile table"));
        };
        if levels.is_empty() {
            let scale = entries
                .get(&TAG_PIXEL_SCALE)
                .ok_or_else(|| bad("no scale"))?;
            let tie = entries
                .get(&TAG_TIEPOINT)
                .ok_or_else(|| bad("no tiepoint"))?;
            if scale.kind != TYPE_DOUBLE || tie.kind != TYPE_DOUBLE || tie.count < 6 {
                return Err(bad("odd georeferencing"));
            }
            let (Some(pixel), Some(i), Some(j), Some(x), Some(y)) = (
                bytes.f64(scale.at),
                bytes.f64(tie.at),
                bytes.f64(tie.at + 8),
                bytes.f64(tie.at + 24),
                bytes.f64(tie.at + 32),
            ) else {
                return Err(bad("cut short"));
            };
            base_pixel = Some(pixel);
            west = Some(x - i * pixel);
            north = Some(y + j * pixel);
            nodata = entries
                .get(&TAG_GDAL_NODATA)
                .filter(|e| e.kind == TYPE_ASCII)
                .and_then(|e| {
                    let start = usize::try_from(e.at).ok()?;
                    let text = data.get(start..start + e.count as usize)?;
                    std::str::from_utf8(text)
                        .ok()?
                        .trim_end_matches('\0')
                        .trim()
                        .parse::<f32>()
                        .ok()
                });
        }
        let base_width = levels.first().map_or(width, |l: &Level| u64::from(l.width));
        let pixel = base_pixel.unwrap_or(1.0) * base_width as f64 / width as f64;
        levels.push(Level {
            width: width as u32,
            height: height as u32,
            tile_width: tile_width as u32,
            tile_height: tile_height as u32,
            pixel,
            offsets,
            byte_counts,
            lerc,
        });
    }
    match (west, north) {
        (Some(west), Some(north)) if !levels.is_empty() => Ok(Parsed::Cog(Cog {
            levels,
            west,
            north,
            nodata,
        })),
        _ => Err(bad("no levels")),
    }
}

/// Files' headers read this session; `None` for a file that is not there.
static HEADERS: LazyLock<Mutex<HashMap<String, Option<Arc<Cog>>>>> =
    LazyLock::new(Default::default);

/// Bytes `range` of `url`; `None` when the file is not there (404, or 403 as S3 says
/// for a missing key in a bucket that cannot be listed).
async fn read(
    client: &reqwest::Client,
    url: &str,
    range: std::ops::Range<u64>,
    limit: u64,
) -> Result<Option<Vec<u8>>, crate::Error> {
    let response = client
        .get(url)
        .header(
            reqwest::header::RANGE,
            format!("bytes={}-{}", range.start, range.end.saturating_sub(1)),
        )
        .send()
        .await?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::FORBIDDEN {
        return Ok(None);
    }
    let response = response.error_for_status()?;
    crate::http::read_limited(response, limit).await.map(Some)
}

/// The header of the file at `url`, read once a session; `None` when there is no file.
pub(super) async fn header(
    client: &reqwest::Client,
    url: &str,
) -> Result<Option<Arc<Cog>>, crate::Error> {
    if let Some(known) = HEADERS.lock().ok().and_then(|h| h.get(url).cloned()) {
        return Ok(known);
    }
    let mut length = FIRST_READ_BYTES;
    let cog = loop {
        let Some(bytes) = read(client, url, 0..length, length).await? else {
            break None;
        };
        let read_whole = (bytes.len() as u64) < length;
        let parsed = crate::cpu::run(crate::cpu::Service::Tiles, move || parse(&bytes)).await?;
        match parsed {
            Parsed::Cog(cog) => break Some(Arc::new(cog)),
            Parsed::NeedsBytes(needed) if !read_whole && needed <= MAX_HEADER_BYTES => {
                length = needed.max(length * 2).min(MAX_HEADER_BYTES);
            }
            Parsed::NeedsBytes(_) => return Err(crate::Error::msg("COG: header cut short")),
        }
    };
    if let Ok(mut headers) = HEADERS.lock() {
        if headers.len() >= MAX_HEADERS {
            headers.clear();
        }
        headers.insert(url.to_owned(), cog.clone());
    }
    Ok(cog)
}

/// Internal tile `index` of `level` as `tile_width` × `tile_height` heights, NaN where
/// it has none (its nodata, LERC's invalid pixels, a tile left out of a sparse file).
pub(super) async fn tile(
    client: &reqwest::Client,
    url: &str,
    cog: &Arc<Cog>,
    level: usize,
    index: usize,
) -> Result<Vec<f32>, crate::Error> {
    let at = &cog.levels[level];
    let size = (at.tile_width * at.tile_height) as usize;
    let (Some(&offset), Some(&count)) = (at.offsets.get(index), at.byte_counts.get(index)) else {
        return Err(crate::Error::msg("COG: no such tile"));
    };
    if count == 0 {
        return Ok(vec![f32::NAN; size]);
    }
    if count > MAX_TILE_BYTES {
        return Err(crate::Error::TooLarge {
            limit: MAX_TILE_BYTES,
        });
    }
    let Some(bytes) = read(client, url, offset..offset + count, count).await? else {
        return Err(crate::Error::msg("COG: the file went away"));
    };
    let (lerc, nodata) = (at.lerc, cog.nodata);
    crate::cpu::run(crate::cpu::Service::Tiles, move || {
        decode(&bytes, lerc, size, nodata)
    })
    .await
}

fn decode(
    bytes: &[u8],
    lerc: bool,
    size: usize,
    nodata: Option<f32>,
) -> Result<Vec<f32>, crate::Error> {
    let mut heights = vec![f32::NAN; size];
    if lerc {
        lerc::decode_into_with_nodata(bytes, &mut heights, f32::NAN)
            .map_err(|error| crate::Error::msg(format!("LERC: {error}")))?;
    } else {
        if bytes.len() != size * 4 {
            return Err(crate::Error::msg("COG: a tile of the wrong size"));
        }
        // Little-endian, as GDAL writes them on every machine we read from.
        for (height, b) in heights.iter_mut().zip(bytes.chunks_exact(4)) {
            *height = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        }
    }
    if let Some(nodata) = nodata {
        for height in &mut heights {
            if *height == nodata {
                *height = f32::NAN;
            }
        }
    }
    Ok(heights)
}

/// A level of `pixel`-wide pixels, one 512-pixel tile, for tests elsewhere.
#[cfg(test)]
pub(super) fn test_level(pixel: f64) -> Level {
    Level {
        width: 512,
        height: 512,
        tile_width: 512,
        tile_height: 512,
        pixel,
        offsets: vec![0],
        byte_counts: vec![0],
        lerc: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A little-endian classic TIFF: two levels (64 × 32 in 32 × 32 tiles, then
    /// 32 × 16), georeferenced at (1000, 5000) with 2-unit pixels, nodata -9999.
    fn two_level_header() -> Vec<u8> {
        let mut out = vec![0u8; 8];
        out[..4].copy_from_slice(b"II\x2a\x00");
        // Values out of line go after both directories.
        let mut extra: Vec<u8> = Vec::new();
        let extra_at = 8 + 2 * (2 + 14 * 12 + 4) as u32;
        let mut put = |bytes: &[u8]| {
            let at = extra_at + extra.len() as u32;
            extra.extend_from_slice(bytes);
            at
        };
        let scale = put(&[2.0f64, 2.0, 0.0].map(f64::to_le_bytes).concat());
        let tie = put(&[0.0f64, 0.0, 0.0, 1000.0, 5000.0, 0.0]
            .map(f64::to_le_bytes)
            .concat());
        let nodata = put(b"-9999\0");
        let offsets0 = put(&[100u32, 200].map(u32::to_le_bytes).concat());
        let counts0 = put(&[50u32, 0].map(u32::to_le_bytes).concat());
        let directory = |width: u32,
                         height: u32,
                         offsets: (u32, u32),
                         counts: (u32, u32),
                         first: bool,
                         next: u32| {
            let mut entries: Vec<(u16, u16, u32, u32)> = vec![
                (TAG_WIDTH, TYPE_LONG, 1, width),
                (TAG_HEIGHT, TYPE_LONG, 1, height),
                (TAG_BITS, TYPE_SHORT, 1, 32),
                (TAG_COMPRESSION, TYPE_SHORT, 1, COMPRESSION_LERC),
                (TAG_TILE_WIDTH, TYPE_SHORT, 1, 32),
                (TAG_TILE_HEIGHT, TYPE_SHORT, 1, 32),
                (TAG_TILE_OFFSETS, TYPE_LONG, offsets.0, offsets.1),
                (TAG_TILE_BYTES, TYPE_LONG, counts.0, counts.1),
                (TAG_SAMPLE_FORMAT, TYPE_SHORT, 1, SAMPLE_FORMAT_FLOAT),
            ];
            if first {
                entries.push((TAG_PIXEL_SCALE, TYPE_DOUBLE, 3, scale));
                entries.push((TAG_TIEPOINT, TYPE_DOUBLE, 6, tie));
                entries.push((TAG_GDAL_NODATA, TYPE_ASCII, 6, nodata));
            }
            while entries.len() < 14 {
                // Unused padding entries keep both directories one size.
                entries.push((65000, TYPE_SHORT, 1, 0));
            }
            let mut d = (entries.len() as u16).to_le_bytes().to_vec();
            for (tag, kind, count, value) in entries {
                d.extend_from_slice(&tag.to_le_bytes());
                d.extend_from_slice(&kind.to_le_bytes());
                d.extend_from_slice(&count.to_le_bytes());
                d.extend_from_slice(&value.to_le_bytes());
            }
            d.extend_from_slice(&next.to_le_bytes());
            d
        };
        let size = (2 + 14 * 12 + 4) as u32;
        let first = directory(64, 32, (2, offsets0), (2, counts0), true, 8 + size);
        // The overview's single tile: inline offset and count.
        let second = directory(32, 16, (1, 300), (1, 40), false, 0);
        out[4..8].copy_from_slice(&8u32.to_le_bytes());
        out.extend(first);
        out.extend(second);
        out.extend(extra);
        out
    }

    #[test]
    fn a_header_s_levels_and_georeference_are_read() {
        let bytes = two_level_header();
        let Ok(Parsed::Cog(cog)) = parse(&bytes) else {
            panic!("parsed");
        };
        assert_eq!(cog.levels.len(), 2);
        assert_eq!(
            (cog.west, cog.north, cog.nodata),
            (1000.0, 5000.0, Some(-9999.0))
        );
        let (full, overview) = (&cog.levels[0], &cog.levels[1]);
        assert_eq!((full.width, full.tiles_across(), full.pixel), (64, 2, 2.0));
        assert_eq!(full.offsets, [100, 200]);
        assert_eq!(full.byte_counts, [50, 0]);
        assert_eq!((overview.width, overview.pixel), (32, 4.0));
        assert_eq!(
            (overview.offsets.as_slice(), overview.byte_counts.as_slice()),
            ([300].as_slice(), [40].as_slice())
        );
        assert!(full.lerc);
    }

    #[test]
    fn a_header_cut_short_asks_for_more() {
        let bytes = two_level_header();
        for cut in [20, 300, bytes.len() - 10] {
            match parse(&bytes[..cut]) {
                Ok(Parsed::NeedsBytes(needed)) => assert!(needed > cut as u64, "{cut}"),
                Ok(Parsed::Cog(_)) => panic!("{cut}: read whole"),
                Err(error) => panic!("{cut}: {error}"),
            }
        }
    }

    #[test]
    fn plain_tiles_and_nodata_become_heights_and_nan() {
        let bytes: Vec<u8> = [1.5f32, -9999.0, 7.0, f32::NAN]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let heights = decode(&bytes, false, 4, Some(-9999.0)).unwrap();
        assert_eq!(heights[0], 1.5);
        assert!(heights[1].is_nan() && heights[3].is_nan());
        assert_eq!(heights[2], 7.0);
        assert!(decode(&bytes[..12], false, 4, None).is_err());
    }
}
