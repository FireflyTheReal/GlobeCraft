//! A camera's live video, played inside the app: its HLS playlist is read again as
//! the stream goes on, each new MPEG-TS segment fetched from the service's stream
//! hosts, and its H.264 pictures decoded (OpenH264) one at a time on the CPU workers,
//! each shown at its presentation time. Only the picked camera plays; dropping the
//! [`WebcamVideo`] stops it.
use super::{Webcam, on_hosts};
use crate::street_photos::Picture;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod playlist;
mod ts;

/// The largest playlist read.
const MAX_PLAYLIST_BYTES: u64 = 256 * 1024;
/// The largest segment read: a 10 s segment of a 1080p camera is about 5 MB.
const MAX_SEGMENT_BYTES: u64 = 24 * 1024 * 1024;
/// The sharpest variant played (bits per second); the lightest when none is this light.
const MAX_BANDWIDTH_BPS: u64 = 4_000_000;
/// The largest picture decoded (4K).
const MAX_PIXELS: usize = 3840 * 2160;
/// Segments fetched ahead of the one playing.
const SEGMENTS_AHEAD: usize = 2;
/// The shortest wait before a live playlist is read again.
const MIN_PLAYLIST_WAIT: Duration = Duration::from_secs(1);
/// Presentation-time ticks per second (MPEG's 90 kHz clock).
const PTS_PER_SEC: f64 = 90_000.0;
/// A picture this much later than its time restarts the clock rather than hurrying
/// (the network or the CPU fell behind).
const MAX_LATE: Duration = Duration::from_secs(2);
/// The longest time a picture stays before the next (a camera showing one picture a
/// second is slow; longer is a bad timestamp).
const MAX_FRAME_SECS: f64 = 5.0;

/// The picked camera's live video, playing in the background.
pub struct WebcamVideo {
    shared: Arc<Mutex<Shared>>,
    tasks: [tokio::task::JoinHandle<()>; 2],
}

#[derive(Default)]
struct Shared {
    frame: Option<Picture>,
    error: Option<String>,
}

/// A fetched segment and how long it plays.
struct Fetched {
    bytes: Vec<u8>,
    duration_secs: f64,
}

impl WebcamVideo {
    /// Starts playing `camera`'s stream; `repaint` is called for each new picture and
    /// when the video stops with an error. An error when it has no stream on its
    /// service's stream hosts.
    pub fn start(
        runtime: &crate::runtime::ServiceRuntime,
        camera: &Webcam,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, crate::Error> {
        let stream = camera
            .stream
            .as_deref()
            .filter(|stream| on_hosts(camera.source.stream_hosts(), stream))
            .ok_or_else(|| crate::Error::msg("the camera has no live video"))?;
        let hosts = camera.source.stream_hosts();
        let shared: Arc<Mutex<Shared>> = Arc::default();
        let repaint = Arc::new(repaint);
        let (sender, receiver) = tokio::sync::mpsc::channel(SEGMENTS_AHEAD);
        let fail = {
            let (shared, repaint) = (Arc::clone(&shared), Arc::clone(&repaint));
            move |error: crate::Error| {
                crate::log_line!("A webcam's live video stopped: {error}");
                if let Ok(mut shared) = shared.lock() {
                    shared.error.get_or_insert_with(|| error.to_string());
                }
                repaint();
            }
        };
        let fetching = {
            let (fail, stream) = (fail.clone(), stream.to_owned());
            runtime.spawn(async move {
                if let Err(error) = fetch(&stream, hosts, sender).await {
                    fail(error);
                }
            })
        };
        let playing = {
            let shared = Arc::clone(&shared);
            runtime.spawn(async move {
                let show = |picture| {
                    if let Ok(mut shared) = shared.lock() {
                        shared.frame = Some(picture);
                    }
                    repaint();
                };
                if let Err(error) = play(receiver, show).await {
                    fail(error);
                }
            })
        };
        Ok(Self {
            shared,
            tasks: [fetching, playing],
        })
    }

    /// The newest picture, once, when one came since the last call.
    pub fn take_frame(&self) -> Option<Picture> {
        self.shared.lock().ok()?.frame.take()
    }

    /// Why the video stopped, when it did.
    pub fn error(&self) -> Option<String> {
        self.shared.lock().ok()?.error.clone()
    }
}

impl Drop for WebcamVideo {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

/// Reads the playlist again and again, sending each new segment; returns when the
/// stream ends or the player stopped.
async fn fetch(
    stream: &str,
    hosts: &'static [&'static str],
    segments: tokio::sync::mpsc::Sender<Fetched>,
) -> Result<(), crate::Error> {
    let client = crate::http::client(crate::http::Policy::Webcams)?;
    let media_address = media_playlist(&client, stream, hosts).await?;
    let mut next = None;
    loop {
        let playlist::Playlist::Media(media) = read_playlist(&client, &media_address).await? else {
            return Err(crate::Error::msg(
                "the stream's playlist lists variants again",
            ));
        };
        let newest = media.segments.last().map(|segment| segment.sequence);
        // Live: begin with the newest segment; after a restart, again.
        if next.is_none() || newest.is_some_and(|newest| newest + 1 < next.unwrap_or(0)) {
            next = newest;
        }
        for segment in &media.segments {
            if next.is_some_and(|next| segment.sequence < next) {
                continue;
            }
            let address = within(
                hosts,
                media_address.join(&segment.uri).map_err(bad_address)?,
            )?;
            let bytes = crate::http::body(client.get(address), MAX_SEGMENT_BYTES).await?;
            let fetched = Fetched {
                bytes,
                duration_secs: segment.duration_secs,
            };
            if segments.send(fetched).await.is_err() {
                return Ok(());
            }
            next = Some(segment.sequence + 1);
        }
        if media.ended {
            return Ok(());
        }
        let wait = Duration::from_secs_f64(media.target_secs.max(0.0) / 2.0);
        tokio::time::sleep(wait.max(MIN_PLAYLIST_WAIT)).await;
    }
}

/// The media playlist of `stream`: itself, or the variant played when it lists them.
async fn media_playlist(
    client: &reqwest::Client,
    stream: &str,
    hosts: &[&str],
) -> Result<reqwest::Url, crate::Error> {
    let address = within(hosts, reqwest::Url::parse(stream).map_err(bad_address)?)?;
    Ok(match read_playlist(client, &address).await? {
        playlist::Playlist::Variants(variants) => {
            let variant = playlist::pick(&variants, MAX_BANDWIDTH_BPS)
                .ok_or_else(|| crate::Error::msg("the stream lists no variant"))?;
            within(hosts, address.join(&variant.uri).map_err(bad_address)?)?
        }
        playlist::Playlist::Media(_) => address,
    })
}

/// A still of a camera that has only a live stream: the first picture of its newest
/// segment (segments start with a key frame).
pub(super) async fn still(stream: &str, hosts: &[&str]) -> Result<Picture, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Webcams)?;
    let media_address = media_playlist(&client, stream, hosts).await?;
    let playlist::Playlist::Media(media) = read_playlist(&client, &media_address).await? else {
        return Err(crate::Error::msg(
            "the stream's playlist lists variants again",
        ));
    };
    let newest = media
        .segments
        .last()
        .ok_or_else(|| crate::Error::msg("the stream has no segment yet"))?;
    let address = within(hosts, media_address.join(&newest.uri).map_err(bad_address)?)?;
    let bytes = crate::http::body(client.get(address), MAX_SEGMENT_BYTES).await?;
    crate::cpu::run(crate::cpu::Service::Features, move || {
        let mut decoder = openh264::decoder::Decoder::new().map_err(decoder_error)?;
        for unit in ts::access_units(&bytes)? {
            if let Ok(Some(picture)) = decode(&mut decoder, &unit.nal) {
                return Ok(picture);
            }
        }
        Err(crate::Error::msg(
            "the stream's newest segment showed no picture",
        ))
    })
    .await
}

async fn read_playlist(
    client: &reqwest::Client,
    address: &reqwest::Url,
) -> Result<playlist::Playlist, crate::Error> {
    let bytes = crate::http::body(client.get(address.clone()), MAX_PLAYLIST_BYTES).await?;
    playlist::parse(&String::from_utf8_lossy(&bytes))
}

/// `address`, when it is HTTPS on one of `hosts`.
fn within(hosts: &[&str], address: reqwest::Url) -> Result<reqwest::Url, crate::Error> {
    if on_hosts(hosts, address.as_str()) {
        Ok(address)
    } else {
        Err(crate::Error::msg(
            "a part of the stream outside its service's stream hosts was refused",
        ))
    }
}

/// Decodes the segments as they come and shows each picture at its time.
async fn play(
    mut segments: tokio::sync::mpsc::Receiver<Fetched>,
    show: impl Fn(Picture),
) -> Result<(), crate::Error> {
    let mut decoder = Some(openh264::decoder::Decoder::new().map_err(decoder_error)?);
    // When the next picture is due; the decoder hands pictures over in display order,
    // so they are timed by the segment's picture rate, not each one's own time.
    let mut due: Option<Instant> = None;
    while let Some(fetched) = segments.recv().await {
        let units = crate::cpu::run(crate::cpu::Service::Features, move || {
            ts::access_units(&fetched.bytes)
        })
        .await?;
        let step = frame_step(&units, fetched.duration_secs);
        for unit in units {
            let taken = decoder
                .take()
                .ok_or_else(|| crate::Error::msg("no decoder"))?;
            let nal = unit.nal;
            let (back, picture) = crate::cpu::run(crate::cpu::Service::Features, move || {
                let mut taken = taken;
                let picture = decode(&mut taken, &nal);
                Ok((taken, picture))
            })
            .await?;
            decoder = Some(back);
            let picture = match picture {
                Ok(Some(picture)) => picture,
                Ok(None) => continue,
                Err(error) => {
                    // A damaged picture: the next key frame mends the stream.
                    crate::log_line!("A webcam video picture did not decode: {error}");
                    continue;
                }
            };
            let now = Instant::now();
            match due {
                Some(at) if at > now => tokio::time::sleep_until(at.into()).await,
                Some(at) if now - at <= MAX_LATE => {}
                _ => due = Some(now),
            }
            show(picture);
            due = due.map(|at| at + step);
        }
    }
    Ok(())
}

/// The time between a segment's pictures: the smallest gap between their
/// presentation times, else its length shared out.
fn frame_step(units: &[ts::AccessUnit], duration_secs: f64) -> Duration {
    let mut times: Vec<u64> = units.iter().filter_map(|unit| unit.pts).collect();
    times.sort_unstable();
    let gap = times
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .filter(|gap| *gap > 0)
        .min()
        .map(|ticks| ticks as f64 / PTS_PER_SEC);
    let shared = duration_secs.max(0.0) / units.len().max(1) as f64;
    Duration::from_secs_f64(gap.unwrap_or(shared).clamp(0.0, MAX_FRAME_SECS))
}

/// One access unit's picture, when it completes one.
fn decode(
    decoder: &mut openh264::decoder::Decoder,
    nal: &[u8],
) -> Result<Option<Picture>, crate::Error> {
    use openh264::formats::YUVSource;
    let mut newest = None;
    for packet in openh264::nal_units(nal) {
        if let Some(yuv) = decoder.decode(packet).map_err(decoder_error)? {
            let (width, height) = yuv.dimensions();
            if width == 0 || height == 0 || width * height > MAX_PIXELS {
                return Err(crate::Error::msg(format!(
                    "a {width} × {height} video picture is too large"
                )));
            }
            let mut rgba = vec![0; width * height * 4];
            yuv.write_rgba8(&mut rgba);
            newest = Some(Picture {
                width: width as u32,
                height: height as u32,
                rgba,
            });
        }
    }
    Ok(newest)
}

fn bad_address(error: impl std::fmt::Display) -> crate::Error {
    crate::Error::msg(format!("the stream names a bad address: {error}"))
}

fn decoder_error(error: openh264::Error) -> crate::Error {
    crate::Error::msg(format!("H.264: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_segment_decodes_to_its_pictures() {
        let segment = include_bytes!("../../tests/fixtures/webcam-video-64x48.ts");
        let mut decoder = openh264::decoder::Decoder::new().unwrap();
        let mut pictures = Vec::new();
        for unit in ts::access_units(segment).unwrap() {
            if let Some(picture) = decode(&mut decoder, &unit.nal).unwrap() {
                pictures.push(picture);
            }
        }
        assert_eq!(pictures.len(), 5);
        let first = &pictures[0];
        assert_eq!((first.width, first.height), (64, 48));
        assert_eq!(first.rgba.len(), 64 * 48 * 4);
        // `testsrc` is colourful, not one flat colour.
        assert!(
            first
                .rgba
                .chunks_exact(4)
                .any(|pixel| pixel != &first.rgba[..4])
        );
    }

    #[test]
    fn pictures_are_timed_by_the_segments_picture_rate() {
        let segment = include_bytes!("../../tests/fixtures/webcam-video-64x48.ts");
        let units = ts::access_units(segment).unwrap();
        assert_eq!(frame_step(&units, 1.0), Duration::from_millis(200));
        let untimed: Vec<_> = units
            .into_iter()
            .map(|unit| ts::AccessUnit { pts: None, ..unit })
            .collect();
        assert_eq!(frame_step(&untimed, 1.0), Duration::from_millis(200));
    }

    #[test]
    fn stream_parts_stay_on_the_services_stream_hosts() {
        let hosts = super::super::WebcamSource::Vdot.stream_hosts();
        let ok = reqwest::Url::parse("https://media-sfs7.vdotcameras.com/rtplive/x/playlist.m3u8")
            .unwrap();
        assert!(within(hosts, ok).is_ok());
        for refused in [
            "http://media-sfs7.vdotcameras.com/x.ts",
            "https://media-sfs7.vdotcameras.com:8443/x.ts",
            "https://example.com/x.ts",
        ] {
            assert!(
                within(hosts, reqwest::Url::parse(refused).unwrap()).is_err(),
                "{refused}"
            );
        }
    }
}
