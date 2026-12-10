//! A fragmented MP4 segment's H.264 video (ISO/IEC 14496-12 and -15), as HLS serves
//! it beside an initialization section (`#EXT-X-MAP`): the initialization names the
//! track's time scale and its parameter sets (`avcC`), and each segment's movie
//! fragments (`moof`) say where in their `mdat` each sample lies. Samples' NAL units
//! are length-prefixed; they are handed on with start codes, as the decoder reads
//! them from a transport stream.
use super::ts::AccessUnit;

/// The presentation clock access units are timed in, as a transport stream's.
const PTS_PER_SEC: u64 = 90_000;
/// A start code before each NAL unit (Annex B).
const START_CODE: [u8; 4] = [0, 0, 0, 1];
/// Most samples a fragment is read for (a camera's two-second fragment has about 60).
const MAX_SAMPLES: u32 = 10_000;

/// What a segment's samples are read with: the video track's time scale (ticks per
/// second), how many bytes give each NAL unit's length, and its sequence and picture
/// parameter sets with start codes.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Init {
    timescale: u32,
    length_bytes: usize,
    parameter_sets: Vec<u8>,
}

/// One box: its type and contents.
struct Mp4Box<'a> {
    kind: [u8; 4],
    body: &'a [u8],
    /// Where the box starts within the bytes it was read from.
    at: usize,
}

/// The boxes in `bytes`, in order; a box running past the end ends the list.
fn boxes(bytes: &[u8]) -> impl Iterator<Item = Mp4Box<'_>> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let header = bytes.get(at..at + 8)?;
        let mut size = u32::from_be_bytes(header[..4].try_into().ok()?) as usize;
        let kind: [u8; 4] = header[4..8].try_into().ok()?;
        let mut start = at + 8;
        if size == 1 {
            size = usize::try_from(u64::from_be_bytes(
                bytes.get(at + 8..at + 16)?.try_into().ok()?,
            ))
            .ok()?;
            start = at + 16;
        } else if size == 0 {
            size = bytes.len() - at;
        }
        let end = at.checked_add(size)?;
        let body = bytes.get(start..end)?;
        let found = Mp4Box { kind, body, at };
        at = end;
        Some(found)
    })
}

/// The first box of `kind` in `bytes`.
fn find<'a>(bytes: &'a [u8], kind: &[u8; 4]) -> Option<Mp4Box<'a>> {
    boxes(bytes).find(|found| &found.kind == kind)
}

/// The box at the end of `path`, each step inside the one before.
fn descend<'a>(bytes: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(bytes, |inside, kind| {
        find(inside, kind).map(|found| found.body)
    })
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

/// The initialization section's H.264 track; an error when it has none.
pub(super) fn init(bytes: &[u8]) -> Result<Init, crate::Error> {
    let not_h264 = || crate::Error::msg("the stream's initialization has no H.264 video");
    let moov = find(bytes, b"moov").ok_or_else(not_h264)?.body;
    boxes(moov)
        .filter(|found| &found.kind == b"trak")
        .find_map(|trak| track(trak.body))
        .ok_or_else(not_h264)
}

/// A track's time scale and `avcC`, when it is H.264 video.
fn track(trak: &[u8]) -> Option<Init> {
    let mdia = descend(trak, &[b"mdia"])?;
    let mdhd = descend(mdia, &[b"mdhd"])?;
    // Version 1 has 64-bit creation and modification times before the time scale.
    let timescale = if mdhd.first()? == &1 {
        u32_at(mdhd, 20)?
    } else {
        u32_at(mdhd, 12)?
    };
    let stsd = descend(mdia, &[b"minf", b"stbl", b"stsd"])?;
    // Full box header and entry count, then the sample entries.
    let entry = boxes(stsd.get(8..)?).find(|found| matches!(&found.kind, b"avc1" | b"avc3"))?;
    // A visual sample entry's fixed fields take 78 bytes before its boxes.
    let avcc = find(entry.body.get(78..)?, b"avcC")?.body;
    parameter_sets(avcc).map(|(length_bytes, parameter_sets)| Init {
        timescale: timescale.max(1),
        length_bytes,
        parameter_sets,
    })
}

/// An `avcC` record's NAL length size and its parameter sets with start codes.
fn parameter_sets(avcc: &[u8]) -> Option<(usize, Vec<u8>)> {
    let length_bytes = usize::from(avcc.get(4)? & 0x03) + 1;
    let mut at = 5;
    let mut sets = Vec::new();
    // Sequence parameter sets (five bits of count), then picture parameter sets.
    for mask in [0x1F, 0xFF] {
        let count = avcc.get(at)? & mask;
        at += 1;
        for _ in 0..count {
            let length = usize::from(u16_at(avcc, at)?);
            sets.extend_from_slice(&START_CODE);
            sets.extend_from_slice(avcc.get(at + 2..at + 2 + length)?);
            at += 2 + length;
        }
    }
    (!sets.is_empty()).then_some((length_bytes, sets))
}

/// What a track fragment's header gives.
#[derive(Default)]
struct FragmentDefaults {
    base_offset: Option<u64>,
    duration: u32,
    size: u32,
}

/// The H.264 access units in a segment, in order, read with `init`. The parameter
/// sets go before the first, so a segment decodes on its own.
pub(super) fn access_units(init: &Init, segment: &[u8]) -> Result<Vec<AccessUnit>, crate::Error> {
    let mut units = Vec::new();
    for moof in boxes(segment).filter(|found| &found.kind == b"moof") {
        let traf = descend(moof.body, &[b"traf"])
            .ok_or_else(|| crate::Error::msg("a stream fragment without its track"))?;
        fragment(init, segment, moof.at, traf, &mut units)
            .ok_or_else(|| crate::Error::msg("a stream fragment did not read"))?;
    }
    if units.is_empty() {
        return Err(crate::Error::msg(
            "the stream's segment has no fragmented MP4 video",
        ));
    }
    if let Some(first) = units.first_mut() {
        let mut nal = init.parameter_sets.clone();
        nal.append(&mut first.nal);
        first.nal = nal;
    }
    Ok(units)
}

/// A track fragment's samples, added to `units`.
fn fragment(
    init: &Init,
    segment: &[u8],
    moof_at: usize,
    traf: &[u8],
    units: &mut Vec<AccessUnit>,
) -> Option<()> {
    let tfhd = descend(traf, &[b"tfhd"])?;
    let defaults = fragment_defaults(tfhd)?;
    let mut decode_time = match descend(traf, &[b"tfdt"]) {
        Some(tfdt) if tfdt.first()? == &1 => u64_at(tfdt, 4)?,
        Some(tfdt) => u64::from(u32_at(tfdt, 4)?),
        None => 0,
    };
    // Samples' places count from the fragment's base: the `moof` itself unless the
    // header names one.
    let base = defaults
        .base_offset
        .and_then(|offset| usize::try_from(offset).ok())
        .unwrap_or(moof_at);
    for trun in boxes(traf).filter(|found| &found.kind == b"trun") {
        let trun = trun.body;
        let version = *trun.first()?;
        let flags = u32_at(trun, 0)? & 0x00FF_FFFF;
        let count = u32_at(trun, 4)?.min(MAX_SAMPLES);
        let mut at = 8;
        let mut data = base;
        if flags & 0x1 != 0 {
            data = base.checked_add_signed(i32::from_be_bytes(
                trun.get(at..at + 4)?.try_into().ok()?,
            ) as isize)?;
            at += 4;
        }
        if flags & 0x4 != 0 {
            at += 4;
        }
        for _ in 0..count {
            let mut duration = defaults.duration;
            let mut size = defaults.size;
            let mut offset: i64 = 0;
            if flags & 0x100 != 0 {
                duration = u32_at(trun, at)?;
                at += 4;
            }
            if flags & 0x200 != 0 {
                size = u32_at(trun, at)?;
                at += 4;
            }
            if flags & 0x400 != 0 {
                at += 4;
            }
            if flags & 0x800 != 0 {
                let raw = u32_at(trun, at)?;
                // Signed in version 1, unsigned in version 0.
                offset = if version == 1 {
                    i64::from(raw as i32)
                } else {
                    i64::from(raw)
                };
                at += 4;
            }
            let sample = segment.get(data..data.checked_add(size as usize)?)?;
            let presentation = (decode_time as i64).saturating_add(offset).max(0) as u64;
            units.push(AccessUnit {
                pts: Some(presentation.saturating_mul(PTS_PER_SEC) / u64::from(init.timescale)),
                nal: annex_b(sample, init.length_bytes)?,
            });
            data += size as usize;
            decode_time = decode_time.saturating_add(u64::from(duration));
        }
    }
    Some(())
}

/// A track fragment header's base data offset and default sample duration and size.
fn fragment_defaults(tfhd: &[u8]) -> Option<FragmentDefaults> {
    let flags = u32_at(tfhd, 0)? & 0x00FF_FFFF;
    // Flags, then the track id.
    let mut at = 8;
    let mut defaults = FragmentDefaults::default();
    if flags & 0x1 != 0 {
        defaults.base_offset = Some(u64_at(tfhd, at)?);
        at += 8;
    }
    if flags & 0x2 != 0 {
        at += 4;
    }
    if flags & 0x8 != 0 {
        defaults.duration = u32_at(tfhd, at)?;
        at += 4;
    }
    if flags & 0x10 != 0 {
        defaults.size = u32_at(tfhd, at)?;
    }
    Some(defaults)
}

/// A sample's length-prefixed NAL units with start codes instead.
fn annex_b(sample: &[u8], length_bytes: usize) -> Option<Vec<u8>> {
    let mut nal = Vec::with_capacity(sample.len() + START_CODE.len());
    let mut at = 0;
    while at < sample.len() {
        let length = sample
            .get(at..at + length_bytes)?
            .iter()
            .fold(0usize, |length, byte| length << 8 | usize::from(*byte));
        at += length_bytes;
        nal.extend_from_slice(&START_CODE);
        nal.extend_from_slice(sample.get(at..at.checked_add(length)?)?);
        at += length;
    }
    Some(nal)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INIT: &[u8] = include_bytes!("../../../tests/fixtures/webcam-video-64x48-init.mp4");
    const SEGMENT: &[u8] = include_bytes!("../../../tests/fixtures/webcam-video-64x48.m4s");

    #[test]
    fn the_initialization_names_the_parameter_sets() {
        let init = init(INIT).unwrap();
        assert_eq!(init.timescale, 10_240);
        assert_eq!(init.length_bytes, 4);
        // A sequence parameter set (type 7), then a picture parameter set (type 8).
        assert_eq!(&init.parameter_sets[..5], &[0, 0, 0, 1, 0x67]);
        assert!(
            init.parameter_sets
                .windows(5)
                .any(|w| w == [0, 0, 0, 1, 0x68])
        );
        assert!(super::init(b"not an mp4").is_err());
    }

    #[test]
    fn a_segment_has_its_samples_in_decode_order_with_their_times() {
        let init = init(INIT).unwrap();
        let units = access_units(&init, SEGMENT).unwrap();
        assert_eq!(units.len(), 5);
        assert!(units.iter().all(|unit| unit.nal.starts_with(&START_CODE)));
        // Five pictures a second: 18,000 ticks apart once in presentation order.
        let mut times: Vec<u64> = units.iter().filter_map(|unit| unit.pts).collect();
        times.sort_unstable();
        assert!(times.windows(2).all(|pair| pair[1] - pair[0] == 18_000));
        assert!(access_units(&init, b"\0\0\0\x08free").is_err());
    }

    #[test]
    fn length_prefixed_units_get_start_codes() {
        assert_eq!(
            annex_b(&[0, 2, 0x65, 0xAA, 0, 1, 0x06], 2).unwrap(),
            [0, 0, 0, 1, 0x65, 0xAA, 0, 0, 0, 1, 0x06]
        );
        assert!(annex_b(&[0, 9, 0x65], 2).is_none());
    }
}
