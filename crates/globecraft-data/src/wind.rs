//! Wind (D6, roadmap 4 E and `WTH-10`): the 10 m wind of NOAA's Global Forecast
//! System on a 1° grid, from NOAA's open data on AWS (public domain, U.S. Government
//! work). Only the two GRIB2 messages of the wind are read, by range, as the file's
//! index names their bytes (about 160 KB of a 40 MB file). The newest run published
//! at the app's time is read at the two forecast hours around it (every three hours;
//! hour 0 is the analysis), and the wind between them is blended, so it follows the
//! timeline smoothly as far back as the archive goes.
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const BUCKET: &str = "https://noaa-gfs-bdp-pds.s3.amazonaws.com";
/// GFS runs four times a day.
pub const CYCLE_SECS: f64 = 6.0 * 3600.0;
/// Its 1° files come every three forecast hours.
const FORECAST_STEP_HOURS: u32 = 3;
const SECS_PER_HOUR: f64 = 3600.0;
/// The last forecast hour of GFS's 1° files (16 days).
const LAST_FORECAST_HOUR: u32 = 384;
/// A blend is made again when the time moved this share of the forecast step (one
/// minute of three hours).
const BLEND_STEPS: f64 = 180.0;
/// While an older run stands in for the newest, the newest is looked for again this
/// often (it is published about four hours after its time).
const NEWER_RUN_RETRY: Duration = Duration::from_secs(15 * 60);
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
/// The index lines of the two messages read: `UGRD` and `VGRD` 10 m above the ground,
/// at the forecast hour (`anl` at hour 0, else `{hour} hour fcst`).
const EAST_WIND: &str = ":UGRD:10 m above ground:";
const NORTH_WIND: &str = ":VGRD:10 m above ground:";

/// One forecast hour of one run: the wind toward the east and the north (m/s) at every
/// grid node.
#[derive(Clone, Debug, PartialEq)]
pub struct WindField {
    /// When this wind blows (seconds since 1970).
    pub time: f64,
    /// The run (cycle) it comes from.
    pub run: f64,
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
            run: time,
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

    /// This wind `share` of the way toward `later` (0 this, 1 `later`), node by node.
    pub fn toward(&self, later: &WindField, share: f64) -> WindField {
        let share = share.clamp(0.0, 1.0);
        let weight = share as f32;
        let blend = |from: &[f32], to: &[f32]| -> Box<[f32]> {
            from.iter()
                .zip(to)
                .map(|(from, to)| from + (to - from) * weight)
                .collect()
        };
        WindField {
            time: self.time + (later.time - self.time) * share,
            run: self.run,
            east: blend(&self.east, &later.east),
            north: blend(&self.north, &later.north),
        }
    }

    /// Reads the two GRIB2 messages (the east wind, then the north wind) of `run`'s
    /// forecast `hour`.
    pub fn decode(run: f64, hour: u32, bytes: &[u8]) -> Result<Self, crate::Error> {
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
            (Some(east), Some(north)) => Ok(Self {
                run,
                ..Self::new(run + f64::from(hour) * SECS_PER_HOUR, east, north)?
            }),
            _ => Err(crate::Error::msg("wind GRIB2 without two messages")),
        }
    }
}

/// The cycle at or before `unix` (seconds since 1970).
pub fn cycle_before(unix: f64) -> f64 {
    (unix / CYCLE_SECS).floor() * CYCLE_SECS
}

/// The three-hour step at or before `unix`: the wind is asked for again when it changes.
fn step_before(unix: f64) -> f64 {
    let step = f64::from(FORECAST_STEP_HOURS) * SECS_PER_HOUR;
    (unix / step).floor() * step
}

/// The forecast hours of `run` around `unix`: the step at or before it and the next.
fn forecast_hours(run: f64, unix: f64) -> (u32, u32) {
    let hours = ((unix - run) / SECS_PER_HOUR).max(0.0) as u32;
    let earlier = hours / FORECAST_STEP_HOURS * FORECAST_STEP_HOURS;
    (earlier, earlier + FORECAST_STEP_HOURS)
}

/// A run's file of forecast `hour` in the bucket.
fn file(run: f64, hour: u32) -> String {
    use chrono::{Datelike, Timelike};
    let time = chrono::DateTime::from_timestamp(run as i64, 0).unwrap_or_default();
    let (year, month, day, cycle) = (time.year(), time.month(), time.day(), time.hour());
    format!(
        "{BUCKET}/gfs.{year:04}{month:02}{day:02}/{cycle:02}/atmos/gfs.t{cycle:02}z.pgrb2.1p00.f{hour:03}"
    )
}

/// From a GRIB2 index (`number:offset:date:variable:level:forecast:`), the bytes of
/// the east and north wind messages of forecast `hour`, which follow each other: from
/// the first one's offset to the byte before the message after the second.
fn wind_bytes(index: &str, hour: u32) -> Option<(u64, u64)> {
    let lines: Vec<&str> = index.lines().collect();
    let offset = |line: &str| line.split(':').nth(1)?.parse::<u64>().ok();
    let forecast = if hour == 0 {
        "anl:".to_owned()
    } else {
        format!("{hour} hour fcst:")
    };
    let find = |variable: &str| {
        lines
            .iter()
            .position(|line| line.contains(&format!("{variable}{forecast}")))
    };
    let east = find(EAST_WIND)?;
    let north = find(NORTH_WIND)?;
    if north != east + 1 {
        return None;
    }
    let start = offset(lines[east])?;
    let end = offset(lines.get(north + 1)?)?.checked_sub(1)?;
    (end > start).then_some((start, end))
}

/// The two forecast hours around the app's time (the later one missing when it is
/// not out), as a download finds them.
type Pair = (Arc<WindField>, Option<Arc<WindField>>);

/// The wind for the app's time, kept while the Wind layer is on.
#[derive(Default)]
pub struct LiveWind {
    pair: Option<Pair>,
    /// The last blend: its step between the pair's hours, and the field.
    blend: Option<(i64, Arc<WindField>)>,
    /// The three-hour step asked for when the last download started, and when.
    asked: Option<(f64, Instant)>,
    failed: Option<Instant>,
    error: Option<crate::Error>,
    rx: Option<mpsc::Receiver<Result<Pair, crate::Error>>>,
}

impl LiveWind {
    /// Keeps the wind around `unix` (the app's time) while `enabled`.
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        unix: f64,
        repaint: impl Fn() + Send + Sync + 'static,
    ) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Ok(pair)) => {
                    self.pair = Some(pair);
                    self.blend = None;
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
        let wanted = step_before(unix);
        let fresh = match self.asked {
            Some((step, at)) if step == wanted => {
                if self.error.is_some() {
                    self.failed.is_some_and(|t| t.elapsed() < RETRY)
                } else {
                    // An older run standing in for the newest is looked for again.
                    let newest = self
                        .pair
                        .as_ref()
                        .is_some_and(|(earlier, _)| earlier.run >= newest_run(unix));
                    newest || at.elapsed() < NEWER_RUN_RETRY
                }
            }
            _ => false,
        };
        if crate::live::ENABLED && enabled && self.rx.is_none() && !fresh {
            let (tx, rx) = mpsc::channel();
            self.rx = Some(rx);
            self.asked = Some((wanted, Instant::now()));
            let have = self.pair.clone();
            runtime.spawn(async move {
                let _ = tx.send(download(unix, have).await);
                repaint();
            });
        }
    }

    /// Replaces the wind, as a finished download does (screenshots and tests).
    pub fn set_field(&mut self, field: WindField) {
        self.asked = Some((step_before(field.time), Instant::now()));
        self.pair = Some((Arc::new(field), None));
        self.blend = None;
        self.error = None;
    }

    pub fn has_field(&self) -> bool {
        self.pair.is_some()
    }

    /// The wind at `unix`: the two forecast hours around it blended (kept while the
    /// time stays within a minute of the step).
    pub fn field(&mut self, unix: f64) -> Option<Arc<WindField>> {
        let (earlier, later) = self.pair.as_ref()?;
        let Some(later) = later else {
            return Some(earlier.clone());
        };
        let share = ((unix - earlier.time) / (later.time - earlier.time)).clamp(0.0, 1.0);
        let step = (share * BLEND_STEPS).round() as i64;
        if let Some((kept, field)) = &self.blend
            && *kept == step
        {
            return Some(field.clone());
        }
        let field = Arc::new(earlier.toward(later, step as f64 / BLEND_STEPS));
        self.blend = Some((step, field.clone()));
        Some(field)
    }

    pub fn loading(&self) -> bool {
        self.rx.is_some()
    }

    pub fn status(&self, lang: globecraft_core::language::Lang) -> String {
        if let Some(error) = &self.error {
            return format!("NOAA GFS: {error}");
        }
        match &self.pair {
            Some((earlier, later)) => {
                let hour = |field: &WindField| ((field.time - field.run) / SECS_PER_HOUR).round();
                let to = later.as_deref().unwrap_or(earlier);
                lang.format(
                    "wind-loaded-status",
                    &[
                        ("run", globecraft_core::time::format_utc(earlier.run).into()),
                        ("from", hour(earlier).to_string().into()),
                        ("to", hour(to).to_string().into()),
                    ],
                )
            }
            None => lang.text("wind-loading-status").into(),
        }
    }
}

/// The newest run there can be for `unix`: its cycle, or now's for a time ahead
/// (forecast up to 16 days).
fn newest_run(unix: f64) -> f64 {
    cycle_before(unix.min(globecraft_core::math::now_unix()))
}

/// The newest run published for `unix`, read at the two forecast hours around it;
/// hours already in `have` are not downloaded again.
async fn download(unix: f64, have: Option<Pair>) -> Result<Pair, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Wind)?;
    let kept = |run: f64, hour: u32| {
        let time = run + f64::from(hour) * SECS_PER_HOUR;
        have.iter()
            .flat_map(|(earlier, later)| std::iter::once(earlier).chain(later))
            .find(|field| field.run == run && field.time == time)
            .cloned()
    };
    let mut last = crate::Error::msg("no GFS run found");
    for back in 0..CYCLES_TRIED {
        let run = newest_run(unix) - back as f64 * CYCLE_SECS;
        let (from, to) = forecast_hours(run, unix);
        if from > LAST_FORECAST_HOUR {
            return Err(crate::Error::msg("the time is past GFS's forecast"));
        }
        let earlier = match kept(run, from) {
            Some(field) => field,
            None => match read(&client, run, from).await {
                Ok(field) => Arc::new(field),
                // Not published yet (or not kept): the run before.
                Err(error) => {
                    last = error;
                    continue;
                }
            },
        };
        let later = match kept(run, to) {
            Some(field) => Some(field),
            None if to > LAST_FORECAST_HOUR => None,
            // The later hour may still be on its way: the earlier alone.
            None => read(&client, run, to).await.ok().map(Arc::new),
        };
        return Ok((earlier, later));
    }
    Err(last)
}

/// The wind of `run`'s forecast `hour`.
async fn read(client: &reqwest::Client, run: f64, hour: u32) -> Result<WindField, crate::Error> {
    let address = file(run, hour);
    let index = crate::http::body(client.get(format!("{address}.idx")), MAX_INDEX_BYTES).await?;
    let index = String::from_utf8_lossy(&index).into_owned();
    let (start, end) = wind_bytes(&index, hour)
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
    crate::cpu::run(crate::cpu::Service::Features, move || {
        WindField::decode(run, hour, &bytes)
    })
    .await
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
        assert_eq!(wind_bytes(index, 0), Some((35_042_316, 35_198_979)));
        // Another hour's messages are not these.
        assert_eq!(wind_bytes(index, 3), None);
        let forecast = "585:35042316:d=2026113000:UGRD:10 m above ground:3 hour fcst:\n\
                        586:35120124:d=2026113000:VGRD:10 m above ground:3 hour fcst:\n\
                        587:35198980:d=2026113000:UGRD:10 m above ground:0-3 hour ave fcst:\n";
        assert_eq!(wind_bytes(forecast, 3), Some((35_042_316, 35_198_979)));
        assert_eq!(wind_bytes(forecast, 0), None);
        // Without the message after them, or apart, they are not read.
        assert_eq!(wind_bytes(&index.replace("587:35198980", "587:x"), 0), None);
        let apart = index.replace(
            "586:35120124:d=2026113000:VGRD",
            "586:35120124:d=2026113000:TMP:2 m above ground:anl:\n588:35120200:d=2026113000:VGRD",
        );
        assert_eq!(wind_bytes(&apart, 0), None);
    }

    #[test]
    fn cycles_and_their_files() {
        // 2026-11-30 05:59 UTC: the 00 cycle.
        let unix = 1_796_018_340.0;
        let cycle = cycle_before(unix);
        assert_eq!(cycle % CYCLE_SECS, 0.0);
        assert!(unix - cycle < CYCLE_SECS);
        assert_eq!(
            file(cycle, 0),
            "https://noaa-gfs-bdp-pds.s3.amazonaws.com/gfs.20261130/00/atmos/gfs.t00z.pgrb2.1p00.f000"
        );
        assert!(file(cycle, 105).ends_with("gfs.t00z.pgrb2.1p00.f105"));
        // 05:59 lies between the run's hours 3 and 6; the run before's 9 and 12.
        assert_eq!(forecast_hours(cycle, unix), (3, 6));
        assert_eq!(forecast_hours(cycle - CYCLE_SECS, unix), (9, 12));
        assert_eq!(forecast_hours(cycle, cycle), (0, 3));
        assert_eq!(step_before(unix), cycle + 3.0 * SECS_PER_HOUR);
    }

    #[test]
    fn the_wind_between_two_hours_is_blended() {
        let nodes = LONGITUDES * LATITUDES;
        let earlier = WindField::new(0.0, vec![2.0; nodes], vec![-4.0; nodes]).unwrap();
        let later = WindField::new(10_800.0, vec![6.0; nodes], vec![4.0; nodes]).unwrap();
        let between = earlier.toward(&later, 0.25);
        assert_eq!(between.at(10.0, 20.0), (3.0, -2.0));
        assert_eq!((between.time, between.run), (2_700.0, 0.0));
        assert_eq!(earlier.toward(&later, 2.0).at(0.0, 0.0), (6.0, 4.0));
    }

    #[test]
    fn a_blend_is_kept_within_a_minute_and_the_later_hour_may_be_missing() {
        let nodes = LONGITUDES * LATITUDES;
        let mut wind = LiveWind::default();
        assert!(wind.field(0.0).is_none());
        wind.set_field(WindField::new(0.0, vec![1.0; nodes], vec![0.0; nodes]).unwrap());
        assert_eq!(wind.field(5_000.0).unwrap().at(0.0, 0.0), (1.0, 0.0));
        let later = Arc::new(WindField::new(10_800.0, vec![3.0; nodes], vec![0.0; nodes]).unwrap());
        let earlier = wind.pair.take().unwrap().0;
        wind.pair = Some((earlier, Some(later)));
        let half = wind.field(5_400.0).unwrap();
        assert_eq!(half.at(0.0, 0.0), (2.0, 0.0));
        assert!(Arc::ptr_eq(&half, &wind.field(5_420.0).unwrap()));
        assert!(!Arc::ptr_eq(&half, &wind.field(5_500.0).unwrap()));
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
        let (field, later) = download(globecraft_core::math::now_unix(), None)
            .await
            .expect("GFS wind");
        assert!(later.is_some(), "the later forecast hour");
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
