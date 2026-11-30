//! Wind (D6, roadmap 4 E and `WTH-10`): the 10 m wind of NOAA's Global Forecast
//! System, its analysis on a 1° grid every six hours, from NOAA's open data on AWS
//! (public domain, U.S. Government work). Only the two GRIB2 messages of the wind are
//! read, by range, as the file's index names their bytes (about 160 KB of a 40 MB
//! file); the cycle nearest before the app's time is shown, so the wind follows the
//! timeline as far back as the archive goes.
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const BUCKET: &str = "https://noaa-gfs-bdp-pds.s3.amazonaws.com";
/// GFS runs four times a day.
pub const CYCLE_SECS: f64 = 6.0 * 3600.0;
/// How many cycles back from the wanted one are tried: the newest is published about
/// four hours after its time.
const CYCLES_TRIED: usize = 4;
/// The index is about 30 KB, the two messages about 160 KB.
const MAX_INDEX_BYTES: u64 = 256 * 1024;
const MAX_WIND_BYTES: u64 = 2 * 1024 * 1024;
const RETRY: Duration = Duration::from_secs(5 * 60);
/// The grid: every whole degree, longitude 0–359 east, latitude 90 down to −90.
pub const LONGITUDES: usize = 360;
pub const LATITUDES: usize = 181;
/// The index lines of the two messages read.
const EAST_WIND: &str = ":UGRD:10 m above ground:anl:";
const NORTH_WIND: &str = ":VGRD:10 m above ground:anl:";

/// One analysis: the wind toward the east and the north (m/s) at every grid node.
#[derive(Clone, Debug, PartialEq)]
pub struct WindField {
    /// The cycle (seconds since 1970).
    pub time: f64,
    east: Box<[f32]>,
    north: Box<[f32]>,
}

impl WindField {
    /// A field of its own (tests and screenshots), row by row from 90° north, each
    /// from 0° east.
    pub fn new(time: f64, east: Vec<f32>, north: Vec<f32>) -> Result<Self, crate::Error> {
        let nodes = LONGITUDES * LATITUDES;
        if east.len() != nodes || north.len() != nodes {
            return Err(crate::Error::msg(format!(
                "a wind field has {nodes} nodes, not {} and {}",
                east.len(),
                north.len()
            )));
        }
        Ok(Self {
            time,
            east: east.into_boxed_slice(),
            north: north.into_boxed_slice(),
        })
    }

    /// The wind at a place (m/s toward the east and the north), between the nodes
    /// around it.
    pub fn at(&self, lat: f64, lon: f64) -> (f32, f32) {
        let row = (90.0 - lat.clamp(-90.0, 90.0)).min(180.0 - 1e-9);
        let column = lon.rem_euclid(360.0);
        let (row0, column0) = (row.floor() as usize, column.floor() as usize);
        let (down, across) = ((row - row0 as f64) as f32, (column - column0 as f64) as f32);
        let (row1, column1) = (row0 + 1, (column0 + 1) % LONGITUDES);
        let node = |row: usize, column: usize| row * LONGITUDES + column;
        let blend = |values: &[f32]| {
            let top =
                values[node(row0, column0)] * (1.0 - across) + values[node(row0, column1)] * across;
            let bottom =
                values[node(row1, column0)] * (1.0 - across) + values[node(row1, column1)] * across;
            top * (1.0 - down) + bottom * down
        };
        (blend(&self.east), blend(&self.north))
    }

    /// Reads the two GRIB2 messages (the east wind, then the north wind).
    pub fn decode(time: f64, bytes: &[u8]) -> Result<Self, crate::Error> {
        let grib = grib::from_bytes(bytes)
            .map_err(|error| crate::Error::msg(format!("wind GRIB2: {error}")))?;
        let mut fields = Vec::new();
        for (_, message) in grib.iter() {
            let decoder = grib::Grib2SubmessageDecoder::from(message)
                .map_err(|error| crate::Error::msg(format!("wind GRIB2: {error}")))?;
            let values: Vec<f32> = decoder
                .dispatch()
                .map_err(|error| crate::Error::msg(format!("wind GRIB2: {error}")))?
                .map(|value| if value.is_finite() { value } else { 0.0 })
                .collect();
            fields.push(values);
        }
        let mut fields = fields.into_iter();
        match (fields.next(), fields.next()) {
            (Some(east), Some(north)) => Self::new(time, east, north),
            _ => Err(crate::Error::msg("wind GRIB2 without two messages")),
        }
    }
}

/// The cycle at or before `unix` (seconds since 1970).
pub fn cycle_before(unix: f64) -> f64 {
    (unix / CYCLE_SECS).floor() * CYCLE_SECS
}

/// A cycle's file in the bucket.
fn file(cycle: f64) -> String {
    use chrono::{Datelike, Timelike};
    let time = chrono::DateTime::from_timestamp(cycle as i64, 0).unwrap_or_default();
    let (year, month, day, hour) = (time.year(), time.month(), time.day(), time.hour());
    format!(
        "{BUCKET}/gfs.{year:04}{month:02}{day:02}/{hour:02}/atmos/gfs.t{hour:02}z.pgrb2.1p00.f000"
    )
}

/// From a GRIB2 index (`number:offset:date:variable:level:forecast:`), the bytes of
/// the east and north wind messages, which follow each other: from the first one's
/// offset to the byte before the message after the second.
fn wind_bytes(index: &str) -> Option<(u64, u64)> {
    let lines: Vec<&str> = index.lines().collect();
    let offset = |line: &str| line.split(':').nth(1)?.parse::<u64>().ok();
    let east = lines.iter().position(|line| line.contains(EAST_WIND))?;
    let north = lines.iter().position(|line| line.contains(NORTH_WIND))?;
    if north != east + 1 {
        return None;
    }
    let start = offset(lines[east])?;
    let end = offset(lines.get(north + 1)?)?.checked_sub(1)?;
    (end > start).then_some((start, end))
}

/// The field for the app's time, kept while the Wind layer is on.
#[derive(Default)]
pub struct LiveWind {
    field: Option<Arc<WindField>>,
    /// The cycle wanted when the last download started, and when it failed.
    asked: Option<f64>,
    failed: Option<Instant>,
    error: Option<crate::Error>,
    rx: Option<mpsc::Receiver<Result<WindField, crate::Error>>>,
}

impl LiveWind {
    /// Keeps the field of the cycle before `unix` (the app's time) while `enabled`.
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        unix: f64,
        repaint: impl Fn() + Send + Sync + 'static,
    ) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Ok(field)) => {
                    self.field = Some(Arc::new(field));
                    self.error = None;
                    self.rx = None;
                }
                Ok(Err(error)) => {
                    crate::log_line!("The wind did not load: {error}");
                    self.error = Some(error);
                    self.failed = Some(Instant::now());
                    self.rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.error = Some(crate::Error::msg("NOAA GFS disconnected"));
                    self.failed = Some(Instant::now());
                    self.rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let wanted = cycle_before(unix);
        let fresh = self.asked == Some(wanted)
            && (self.error.is_none() || self.failed.is_some_and(|t| t.elapsed() < RETRY));
        if crate::live::ENABLED && enabled && self.rx.is_none() && !fresh {
            let (tx, rx) = mpsc::channel();
            self.rx = Some(rx);
            self.asked = Some(wanted);
            runtime.spawn(async move {
                let _ = tx.send(download(wanted).await);
                repaint();
            });
        }
    }

    /// Replaces the field, as a finished download does (screenshots and tests).
    pub fn set_field(&mut self, field: WindField) {
        self.asked = Some(field.time);
        self.field = Some(Arc::new(field));
        self.error = None;
    }

    pub fn field(&self) -> Option<Arc<WindField>> {
        self.field.clone()
    }

    pub fn loading(&self) -> bool {
        self.rx.is_some()
    }

    pub fn status(&self, lang: globecraft_core::language::Lang) -> String {
        if let Some(error) = &self.error {
            return format!("NOAA GFS: {error}");
        }
        match &self.field {
            Some(field) => lang.format(
                "wind-loaded-status",
                &[("time", globecraft_core::time::format_utc(field.time).into())],
            ),
            None => lang.text("wind-loading-status").into(),
        }
    }
}

/// The newest cycle at or before `wanted` that is published, its wind read.
async fn download(wanted: f64) -> Result<WindField, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Wind)?;
    let mut last = crate::Error::msg("no GFS cycle found");
    for back in 0..CYCLES_TRIED {
        let cycle = wanted - back as f64 * CYCLE_SECS;
        let address = file(cycle);
        let index =
            match crate::http::body(client.get(format!("{address}.idx")), MAX_INDEX_BYTES).await {
                Ok(index) => index,
                // Not published yet (or not kept): the cycle before.
                Err(error) => {
                    last = error;
                    continue;
                }
            };
        let index = String::from_utf8_lossy(&index).into_owned();
        let (start, end) = wind_bytes(&index)
            .ok_or_else(|| crate::Error::msg("GFS index without the 10 m wind"))?;
        if end - start + 1 > MAX_WIND_BYTES {
            return Err(crate::Error::msg("GFS wind messages larger than expected"));
        }
        let bytes = crate::http::body(
            client
                .get(&address)
                .header(reqwest::header::RANGE, format!("bytes={start}-{end}")),
            MAX_WIND_BYTES,
        )
        .await?;
        return crate::cpu::run(crate::cpu::Service::Features, move || {
            WindField::decode(cycle, &bytes)
        })
        .await;
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_index_names_the_two_wind_messages() {
        let index = "584:34964123:d=2026113000:VRATE:planetary boundary layer:anl:\n\
                     585:35042316:d=2026113000:UGRD:10 m above ground:anl:\n\
                     586:35120124:d=2026113000:VGRD:10 m above ground:anl:\n\
                     587:35198980:d=2026113000:ICEG:10 m above mean sea level:anl:\n";
        assert_eq!(wind_bytes(index), Some((35_042_316, 35_198_979)));
        // Without the message after them, or apart, they are not read.
        assert_eq!(wind_bytes(&index.replace("587:35198980", "587:x")), None);
        let apart = index.replace(
            "586:35120124:d=2026113000:VGRD",
            "586:35120124:d=2026113000:TMP:2 m above ground:anl:\n588:35120200:d=2026113000:VGRD",
        );
        assert_eq!(wind_bytes(&apart), None);
    }

    #[test]
    fn cycles_and_their_files() {
        // 2026-11-30 05:59 UTC: the 00 cycle.
        let unix = 1_796_018_340.0;
        let cycle = cycle_before(unix);
        assert_eq!(cycle % CYCLE_SECS, 0.0);
        assert!(unix - cycle < CYCLE_SECS);
        assert_eq!(
            file(cycle),
            "https://noaa-gfs-bdp-pds.s3.amazonaws.com/gfs.20261130/00/atmos/gfs.t00z.pgrb2.1p00.f000"
        );
    }

    #[test]
    fn the_wind_between_nodes_blends_them() {
        let nodes = LONGITUDES * LATITUDES;
        let mut east = vec![0.0; nodes];
        let north = vec![1.0; nodes];
        // 10 m/s east at 50° N, 10° E; 20 at 50° N, 11° E.
        let row = 40;
        east[row * LONGITUDES + 10] = 10.0;
        east[row * LONGITUDES + 11] = 20.0;
        let field = WindField::new(0.0, east, north).unwrap();
        assert_eq!(field.at(50.0, 10.0), (10.0, 1.0));
        assert_eq!(field.at(50.0, 10.5), (15.0, 1.0));
        assert_eq!(field.at(50.0, 370.5), (15.0, 1.0));
        assert_eq!(field.at(50.5, 10.0), (5.0, 1.0));
        // The poles and the date line hold.
        assert_eq!(field.at(90.0, 359.9).1, 1.0);
        assert_eq!(field.at(-90.0, -0.1).1, 1.0);
        assert!(WindField::new(0.0, vec![0.0; 3], vec![0.0; 3]).is_err());
    }

    /// NOAA's bucket answers with the newest cycle's wind. Run with the Mac checks.
    #[tokio::test]
    #[ignore = "network: downloads NOAA GFS's 10 m wind"]
    async fn the_live_wind_decodes() {
        let field = download(cycle_before(globecraft_core::math::now_unix()))
            .await
            .expect("GFS wind");
        let fastest = field
            .east
            .iter()
            .zip(&field.north)
            .map(|(east, north)| east.hypot(*north))
            .fold(0.0, f32::max);
        println!(
            "WIND cycle {} fastest {fastest:.1} m/s",
            globecraft_core::time::format_utc(field.time)
        );
        assert!((10.0..100.0).contains(&fastest));
    }
}
