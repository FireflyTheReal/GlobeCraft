//! HLS playlists (RFC 8216), as far as a camera's live stream needs: a master playlist
//! names its variants, a media playlist its segments.

/// What a playlist lists.
#[derive(Debug, PartialEq)]
pub(super) enum Playlist {
    /// A master playlist: its variants, each with its bandwidth (bits per second).
    Variants(Vec<Variant>),
    /// A media playlist.
    Media(Media),
}

#[derive(Debug, PartialEq)]
pub(super) struct Variant {
    pub(super) bandwidth: u64,
    pub(super) uri: String,
}

#[derive(Debug, PartialEq)]
pub(super) struct Media {
    /// The longest segment's duration (seconds).
    pub(super) target_secs: f64,
    /// The number of its first segment.
    pub(super) first_sequence: u64,
    pub(super) segments: Vec<Segment>,
    /// Whether it is over (a recording rather than a live stream).
    pub(super) ended: bool,
    /// Its initialization section (`#EXT-X-MAP`), when its segments are fragmented MP4.
    pub(super) init: Option<String>,
}

#[derive(Debug, PartialEq)]
pub(super) struct Segment {
    pub(super) sequence: u64,
    pub(super) duration_secs: f64,
    pub(super) uri: String,
}

/// A target duration for a playlist that gives none (seconds).
const DEFAULT_TARGET_SECS: f64 = 6.0;

/// The playlist in `text`, or why it is not one.
pub(super) fn parse(text: &str) -> Result<Playlist, crate::Error> {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    if lines.next() != Some("#EXTM3U") {
        return Err(crate::Error::msg(
            "the stream's playlist is not an HLS playlist",
        ));
    }
    let mut variants = Vec::new();
    let mut variant_bandwidth = None;
    let mut media = Media {
        target_secs: DEFAULT_TARGET_SECS,
        first_sequence: 0,
        segments: Vec::new(),
        ended: false,
        init: None,
    };
    let mut duration = None;
    for line in lines {
        if let Some(attributes) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            variant_bandwidth = Some(attribute(attributes, "BANDWIDTH").unwrap_or(0));
        } else if let Some(value) = line.strip_prefix("#EXT-X-TARGETDURATION:") {
            media.target_secs = value.parse().unwrap_or(DEFAULT_TARGET_SECS);
        } else if let Some(value) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            media.first_sequence = value.parse().unwrap_or(0);
        } else if let Some(value) = line.strip_prefix("#EXTINF:") {
            let seconds = value.split(',').next().unwrap_or_default();
            duration = seconds.trim().parse::<f64>().ok().filter(|d| d.is_finite());
        } else if let Some(attributes) = line.strip_prefix("#EXT-X-MAP:") {
            media.init = quoted(attributes, "URI");
        } else if line == "#EXT-X-ENDLIST" {
            media.ended = true;
        } else if !line.starts_with('#') {
            if let Some(bandwidth) = variant_bandwidth.take() {
                variants.push(Variant {
                    bandwidth,
                    uri: line.to_owned(),
                });
            } else if let Some(duration_secs) = duration.take() {
                media.segments.push(Segment {
                    sequence: media.first_sequence + media.segments.len() as u64,
                    duration_secs,
                    uri: line.to_owned(),
                });
            }
        }
    }
    if !variants.is_empty() {
        Ok(Playlist::Variants(variants))
    } else {
        Ok(Playlist::Media(media))
    }
}

/// A whole-number attribute of an `#EXT-X-STREAM-INF` line.
fn attribute(attributes: &str, name: &str) -> Option<u64> {
    attributes.split(',').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key.trim() == name).then(|| value.trim().parse().ok())?
    })
}

/// A quoted attribute (`URI="init.mp4"`) of a tag.
fn quoted(attributes: &str, name: &str) -> Option<String> {
    let start = attributes.find(&format!("{name}=\""))? + name.len() + 2;
    let rest = &attributes[start..];
    Some(rest[..rest.find('"')?].to_owned())
}

/// The variant to play: the sharpest within `max_bandwidth`, else the lightest.
pub(super) fn pick(variants: &[Variant], max_bandwidth: u64) -> Option<&Variant> {
    variants
        .iter()
        .filter(|variant| variant.bandwidth <= max_bandwidth)
        .max_by_key(|variant| variant.bandwidth)
        .or_else(|| variants.iter().min_by_key(|variant| variant.bandwidth))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_master_playlist_names_its_variants_and_the_best_fitting_one_is_picked() {
        // Caltrans' (wzmedia.dot.ca.gov), with a second variant added.
        let Playlist::Variants(variants) = parse(
            "#EXTM3U\n#EXT-X-VERSION:3\n\
             #EXT-X-STREAM-INF:BANDWIDTH=127075,CODECS=\"avc1.4d001f\",RESOLUTION=1280x720\n\
             chunklist_w1596367295.m3u8\n\
             #EXT-X-STREAM-INF:BANDWIDTH=9000000,RESOLUTION=3840x2160\nuhd.m3u8\n",
        )
        .unwrap() else {
            panic!("a master playlist");
        };
        assert_eq!(variants.len(), 2);
        assert_eq!(
            pick(&variants, 3_000_000).unwrap().uri,
            "chunklist_w1596367295.m3u8"
        );
        assert_eq!(pick(&variants, 1000).unwrap().bandwidth, 127_075);
    }

    #[test]
    fn a_media_playlist_numbers_its_segments() {
        // VDOT's (media-sfs7.vdotcameras.com), 5 Dec 2026.
        let Playlist::Media(media) = parse(
            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:13\n\
             #EXT-X-MEDIA-SEQUENCE:11692\n#EXT-X-DISCONTINUITY-SEQUENCE:0\n\
             #EXTINF:6.4,\nmedia_w1079845799_11692.ts\n\
             #EXTINF:6.4,\nmedia_w1079845799_11693.ts\n\
             #EXTINF:3.2,\nmedia_w1079845799_11694.ts\n",
        )
        .unwrap() else {
            panic!("a media playlist");
        };
        assert_eq!(media.target_secs, 13.0);
        assert!(!media.ended);
        assert_eq!(media.segments.len(), 3);
        assert_eq!(
            media.segments[2],
            Segment {
                sequence: 11694,
                duration_secs: 3.2,
                uri: "media_w1079845799_11694.ts".into()
            }
        );
    }

    #[test]
    fn fragmented_mp4_segments_name_their_initialization() {
        // Iowa DOT's (video.iowadot.gov), 7 Dec 2026.
        let Playlist::Media(media) = parse(
            "#EXTM3U\n#EXT-X-VERSION:10\n#EXT-X-TARGETDURATION:2\n\
             #EXT-X-MEDIA-SEQUENCE:171782\n#EXT-X-MAP:URI=\"2db0dce1be62_init.mp4\"\n\
             #EXTINF:2.20001,\n2db0dce1be62_seg171782.mp4\n",
        )
        .unwrap() else {
            panic!("a media playlist");
        };
        assert_eq!(media.init.as_deref(), Some("2db0dce1be62_init.mp4"));
        assert_eq!(media.segments[0].sequence, 171_782);
    }

    #[test]
    fn anything_else_is_refused() {
        assert!(parse("<html>Not found</html>").is_err());
        let Playlist::Media(empty) = parse("#EXTM3U\n#EXT-X-ENDLIST\n").unwrap() else {
            panic!("a media playlist");
        };
        assert!(empty.ended && empty.segments.is_empty());
    }
}
