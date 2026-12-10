//! An MPEG transport stream segment's H.264 video (ISO/IEC 13818-1): the program
//! table names the video's packet id, whose PES packets each carry one picture's NAL
//! units (Annex B) and its presentation time.

/// A transport stream packet's size.
const PACKET_BYTES: usize = 188;
const SYNC_BYTE: u8 = 0x47;
/// The packet id of the program association table.
const PAT_PID: u16 = 0;
/// The stream type of H.264 video in a program map table.
const H264_STREAM_TYPE: u8 = 0x1B;
/// The PES start code prefix.
const PES_START: [u8; 3] = [0, 0, 1];

/// One picture's NAL units, with its presentation time (90 kHz ticks) when given.
#[derive(Debug, PartialEq)]
pub(super) struct AccessUnit {
    pub(super) pts: Option<u64>,
    pub(super) nal: Vec<u8>,
}

/// The H.264 access units in a segment, in order; an error when it is not a transport
/// stream or carries no H.264 video.
pub(super) fn access_units(segment: &[u8]) -> Result<Vec<AccessUnit>, crate::Error> {
    if segment.len() < PACKET_BYTES || segment[0] != SYNC_BYTE {
        return Err(crate::Error::msg(
            "the stream's segment is not an MPEG transport stream",
        ));
    }
    let mut pmt_pid = None;
    let mut video_pid = None;
    let mut units = Vec::new();
    let mut pes: Option<Vec<u8>> = None;
    for packet in segment.chunks_exact(PACKET_BYTES) {
        if packet[0] != SYNC_BYTE {
            continue;
        }
        let start = packet[1] & 0x40 != 0;
        let pid = u16::from(packet[1] & 0x1F) << 8 | u16::from(packet[2]);
        let Some(payload) = payload(packet) else {
            continue;
        };
        if pid == PAT_PID && start {
            pmt_pid = pmt_pid.or_else(|| program_map_pid(section(payload)?));
        } else if Some(pid) == pmt_pid && start {
            video_pid = video_pid.or_else(|| h264_pid(section(payload)?));
        } else if Some(pid) == video_pid {
            if start {
                if let Some(done) = pes.take().and_then(|bytes| unit(&bytes)) {
                    units.push(done);
                }
                pes = Some(payload.to_vec());
            } else if let Some(bytes) = &mut pes {
                bytes.extend_from_slice(payload);
            }
        }
    }
    if let Some(done) = pes.and_then(|bytes| unit(&bytes)) {
        units.push(done);
    }
    if video_pid.is_none() {
        return Err(crate::Error::msg("the stream's segment has no H.264 video"));
    }
    Ok(units)
}

/// A packet's payload, after its adaptation field.
fn payload(packet: &[u8]) -> Option<&[u8]> {
    let control = (packet[3] >> 4) & 0b11;
    let mut at = 4;
    if control & 0b10 != 0 {
        at += 1 + usize::from(packet[4]);
    }
    (control & 0b01 != 0 && at < PACKET_BYTES).then(|| &packet[at..])
}

/// A table section, after its pointer field, up to its CRC.
fn section(payload: &[u8]) -> Option<&[u8]> {
    let at = 1 + usize::from(*payload.first()?);
    let header = payload.get(at..at + 3)?;
    let length = usize::from(header[1] & 0x0F) << 8 | usize::from(header[2]);
    // The section without its 4-byte CRC.
    payload.get(at..at + 3 + length.checked_sub(4)?)
}

/// The program association table's first program's map pid.
fn program_map_pid(section: &[u8]) -> Option<u16> {
    // After the 8-byte header: program number (2) and pid (2) per program.
    section.get(8..)?.chunks_exact(4).find_map(|entry| {
        let program = u16::from_be_bytes([entry[0], entry[1]]);
        (program != 0).then(|| u16::from(entry[2] & 0x1F) << 8 | u16::from(entry[3]))
    })
}

/// The program map table's H.264 stream pid.
fn h264_pid(section: &[u8]) -> Option<u16> {
    let info = usize::from(*section.get(10)? & 0x0F) << 8 | usize::from(*section.get(11)?);
    let mut streams = section.get(12 + info..)?;
    while streams.len() >= 5 {
        let pid = u16::from(streams[1] & 0x1F) << 8 | u16::from(streams[2]);
        let es_info = usize::from(streams[3] & 0x0F) << 8 | usize::from(streams[4]);
        if streams[0] == H264_STREAM_TYPE {
            return Some(pid);
        }
        streams = streams.get(5 + es_info..)?;
    }
    None
}

/// A PES packet's NAL units and presentation time.
fn unit(pes: &[u8]) -> Option<AccessUnit> {
    if pes.get(..3)? != PES_START {
        return None;
    }
    let flags = *pes.get(7)?;
    let header = usize::from(*pes.get(8)?);
    let pts = (flags & 0x80 != 0)
        .then(|| timestamp(pes.get(9..14)?))
        .flatten();
    let nal = pes.get(9 + header..)?.to_vec();
    (!nal.is_empty()).then_some(AccessUnit { pts, nal })
}

/// A 33-bit PES timestamp from its five bytes.
fn timestamp(bytes: &[u8]) -> Option<u64> {
    let byte = |index: usize| u64::from(bytes[index]);
    (bytes.len() == 5).then(|| {
        (byte(0) >> 1 & 0x07) << 30
            | byte(1) << 22
            | (byte(2) >> 1) << 15
            | byte(3) << 7
            | byte(4) >> 1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEGMENT: &[u8] = include_bytes!("../../../tests/fixtures/webcam-video-64x48.ts");

    #[test]
    fn a_segment_gives_one_access_unit_per_picture_with_its_time() {
        let units = access_units(SEGMENT).unwrap();
        assert_eq!(units.len(), 5);
        assert!(units.iter().all(|unit| unit.nal.starts_with(&[0, 0, 0, 1])
            || unit.nal.starts_with(&[0, 0, 1])));
        // Five pictures a second: 18,000 ticks of 90 kHz apart (in display order; the
        // stream sends them in decoding order).
        let mut times: Vec<u64> = units.iter().map(|unit| unit.pts.unwrap()).collect();
        times.sort_unstable();
        assert!(
            times.windows(2).all(|pair| pair[1] - pair[0] == 18_000),
            "{times:?}"
        );
    }

    #[test]
    fn other_bytes_are_refused_and_damage_does_not_panic() {
        assert!(access_units(b"<html>Not found</html>").is_err());
        assert!(access_units(&[SYNC_BYTE; PACKET_BYTES]).is_err());
        let mut inputs = crate::test_inputs::Inputs::new(7);
        for _ in 0..200 {
            let damaged = inputs.mutate(SEGMENT);
            let _ = access_units(&damaged);
        }
    }
}
