//! NOAA's Global Forecast System on a 1° grid, from NOAA's open data on AWS (public
//! domain, U.S. Government work): the 10 m wind (`wind`), the 2 m temperature and the
//! pressure at sea level (`surface_weather`). Only a quantity's GRIB2 messages are
//! read, by range, as the file's index names their bytes (a few hundred KB of a 40 MB
//! file). The newest run published at the app's time is read at the two forecast hours
//! around it (every three hours; hour 0 is the analysis), and the field between them
//! is blended, so it follows the timeline smoothly as far back as the archive goes.
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const BUCKET: &str = "https://noaa-gfs-bdp-pds.s3.amazonaws.com";
/// GFS runs four times a day.
pub const CYCLE_SECS: f64 = 6.0 * 3600.0;
/// Its 1° files come every three forecast hours.
const FORECAST_STEP_HOURS: u32 = 3;
pub(crate) const SECS_PER_HOUR: f64 = 3600.0;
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
/// The index is about 30 KB, a message about 80 KB.
const MAX_INDEX_BYTES: u64 = 256 * 1024;
const MAX_MESSAGE_BYTES: u64 = 2 * 1024 * 1024;
const RETRY: Duration = Duration::from_secs(5 * 60);
/// The grid: every whole degree, longitude 0–359 east, latitude 90 down to −90.
pub const LONGITUDES: usize = 360;
pub const LATITUDES: usize = 181;

/// A quantity GFS forecasts: one forecast hour of one run, on the grid.
pub trait GfsField: Sized + Send + Sync + 'static {
    /// The variable and level of the messages read, in order, as the index names them
    /// (`:UGRD:10 m above ground:`).
    const MESSAGES: &'static [&'static str];
    /// What it is, for messages (English).
    const NAME: &'static str;
    /// The catalog keys of the status while it loads and once loaded (with `$run`,
    /// `$from` and `$to`).
    const LOADING_KEY: &'static str;
    const LOADED_KEY: &'static str;
    /// The field from its messages' values (row by row from 90° north, each from 0° east).
    fn from_messages(run: f64, time: f64, messages: Vec<Vec<f32>>) -> Result<Self, crate::Error>;
    /// When it holds (seconds since 1970).
    fn time(&self) -> f64;
    /// The run (cycle) it comes from.
    fn run(&self) -> f64;
    /// This field `share` of the way toward `later` (0 this, 1 `later`), node by node.
    fn toward(&self, later: &Self, share: f64) -> Self;
}

/// Values on the grid between its nodes: row by row from 90° north, each from 0° east.
pub(crate) fn between_nodes(values: &[f32], lat: f64, lon: f64) -> f32 {
    let row = (90.0 - lat.clamp(-90.0, 90.0)).min(180.0 - 1e-9);
    let column = lon.rem_euclid(360.0);
    let (row0, column0) = (row.floor() as usize, column.floor() as usize);
    let (down, across) = ((row - row0 as f64) as f32, (column - column0 as f64) as f32);
    let (row1, column1) = (row0 + 1, (column0 + 1) % LONGITUDES);
    let node = |row: usize, column: usize| row * LONGITUDES + column;
    let top = values[node(row0, column0)] * (1.0 - across) + values[node(row0, column1)] * across;
    let bottom =
        values[node(row1, column0)] * (1.0 - across) + values[node(row1, column1)] * across;
    top * (1.0 - down) + bottom * down
}

/// `from` `weight` of the way toward `to`, node by node.
pub(crate) fn blend_nodes(from: &[f32], to: &[f32], weight: f32) -> Box<[f32]> {
    from.iter()
        .zip(to)
        .map(|(from, to)| from + (to - from) * weight)
        .collect()
}

/// Checks that each of `messages` covers the grid.
pub(crate) fn check_nodes(name: &str, messages: &[Vec<f32>]) -> Result<(), crate::Error> {
    let nodes = LONGITUDES * LATITUDES;
    match messages.iter().find(|values| values.len() != nodes) {
        Some(values) => Err(crate::Error::msg(format!(
            "a {name} field has {nodes} nodes, not {}",
            values.len()
        ))),
        None => Ok(()),
    }
}

/// The values of every GRIB2 message in `bytes`, in order.
fn decode(name: &str, bytes: &[u8]) -> Result<Vec<Vec<f32>>, crate::Error> {
    let failed =
        |error: &dyn std::fmt::Display| crate::Error::msg(format!("{name} GRIB2: {error}"));
    let grib = grib::from_bytes(bytes).map_err(|error| failed(&error))?;
    let mut messages = Vec::new();
    for (_, message) in grib.iter() {
        let decoder =
            grib::Grib2SubmessageDecoder::from(message).map_err(|error| failed(&error))?;
        messages.push(
            decoder
                .dispatch()
                .map_err(|error| failed(&error))?
                .map(|value| if value.is_finite() { value } else { 0.0 })
                .collect(),
        );
    }
    Ok(messages)
}

/// The cycle at or before `unix` (seconds since 1970).
pub fn cycle_before(unix: f64) -> f64 {
    (unix / CYCLE_SECS).floor() * CYCLE_SECS
}

/// The three-hour step at or before `unix`: the field is asked for again when it changes.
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
/// `messages` of forecast `hour`, in their order: each from its offset to the byte
/// before the message after it, those that follow each other in one range.
fn message_ranges(index: &str, hour: u32, messages: &[&str]) -> Option<Vec<(u64, u64)>> {
    let lines: Vec<&str> = index.lines().collect();
    let offset = |line: &str| line.split(':').nth(1)?.parse::<u64>().ok();
    let forecast = if hour == 0 {
        "anl:".to_owned()
    } else {
        format!("{hour} hour fcst:")
    };
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    for message in messages {
        let at = lines
            .iter()
            .position(|line| line.contains(&format!("{message}{forecast}")))?;
        let start = offset(lines[at])?;
        let end = offset(lines.get(at + 1)?)?.checked_sub(1)?;
        if end <= start {
            return None;
        }
        match ranges.last_mut() {
            Some(last) if last.1 + 1 == start => last.1 = end,
            _ => ranges.push((start, end)),
        }
    }
    Some(ranges)
}

/// The two forecast hours around the app's time (the later one missing when it is
/// not out), as a download finds them.
pub type Pair<F> = (Arc<F>, Option<Arc<F>>);

/// A quantity for the app's time, kept while its layer is on.
pub struct LiveGfs<F: GfsField> {
    pair: Option<Pair<F>>,
    /// The last blend: its step between the pair's hours, and the field.
    blend: Option<(i64, Arc<F>)>,
    /// The three-hour step asked for when the last download started, and when.
    asked: Option<(f64, Instant)>,
    failed: Option<Instant>,
    error: Option<crate::Error>,
    rx: Option<mpsc::Receiver<Result<Pair<F>, crate::Error>>>,
    /// The messages read (`GfsField::MESSAGES` unless `read_messages` chose others).
    messages: &'static [&'static str],
    /// The messages the pair held was read from.
    held: &'static [&'static str],
}

impl<F: GfsField> Default for LiveGfs<F> {
    fn default() -> Self {
        Self {
            pair: None,
            blend: None,
            asked: None,
            failed: None,
            error: None,
            rx: None,
            messages: F::MESSAGES,
            held: F::MESSAGES,
        }
    }
}

impl<F: GfsField> LiveGfs<F> {
    /// Reads `messages` from now on (as many as `GfsField::MESSAGES`: the same
    /// quantities at another height). The field held shows until theirs is in.
    pub fn read_messages(&mut self, messages: &'static [&'static str]) {
        if messages != self.messages {
            self.messages = messages;
            self.asked = None;
            self.error = None;
            // One on its way is of the other messages.
            self.rx = None;
        }
    }

    /// Keeps the field around `unix` (the app's time) while `enabled`.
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
                    self.held = self.messages;
                    self.blend = None;
                    self.error = None;
                    self.rx = None;
                }
                Ok(Err(error)) => {
                    crate::log_line!("The {} did not load: {error}", F::NAME);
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
                        .is_some_and(|(earlier, _)| earlier.run() >= newest_run(unix));
                    newest || at.elapsed() < NEWER_RUN_RETRY
                }
            }
            _ => false,
        };
        if crate::live::ENABLED && enabled && self.rx.is_none() && !fresh {
            let (tx, rx) = mpsc::channel();
            self.rx = Some(rx);
            self.asked = Some((wanted, Instant::now()));
            // Hours read from other messages are of no use.
            let have = self.pair.clone().filter(|_| self.held == self.messages);
            let messages = self.messages;
            runtime.spawn(async move {
                let _ = tx.send(download_messages(unix, have, messages).await);
                repaint();
            });
        }
    }

    /// Replaces the field, as a finished download does (screenshots and tests).
    pub fn set_field(&mut self, field: F) {
        self.asked = Some((step_before(field.time()), Instant::now()));
        self.pair = Some((Arc::new(field), None));
        self.blend = None;
        self.error = None;
    }

    pub fn has_field(&self) -> bool {
        self.pair.is_some()
    }

    /// Adds the later forecast hour to the field set (tests).
    #[cfg(test)]
    pub(crate) fn set_later(&mut self, later: F) {
        if let Some((_, slot)) = &mut self.pair {
            *slot = Some(Arc::new(later));
            self.blend = None;
        }
    }

    /// The field at `unix`: the two forecast hours around it blended (kept while the
    /// time stays within a minute of the step).
    pub fn field(&mut self, unix: f64) -> Option<Arc<F>> {
        let (earlier, later) = self.pair.as_ref()?;
        let Some(later) = later else {
            return Some(earlier.clone());
        };
        let share = ((unix - earlier.time()) / (later.time() - earlier.time())).clamp(0.0, 1.0);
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
                let hour = |field: &F| ((field.time() - field.run()) / SECS_PER_HOUR).round();
                let to = later.as_deref().unwrap_or(earlier);
                lang.format(
                    F::LOADED_KEY,
                    &[
                        (
                            "run",
                            globecraft_core::time::format_utc(earlier.run()).into(),
                        ),
                        ("from", hour(earlier).to_string().into()),
                        ("to", hour(to).to_string().into()),
                    ],
                )
            }
            None => lang.text(F::LOADING_KEY).into(),
        }
    }
}

/// The newest run there can be for `unix`: its cycle, or now's for a time ahead
/// (forecast up to 16 days).
fn newest_run(unix: f64) -> f64 {
    cycle_before(unix.min(globecraft_core::math::now_unix()))
}

/// The newest run published for `unix`, read at the two forecast hours around it;
/// hours already in `have` are not downloaded again. (`LiveGfs` downloads; this is
/// public for screenshots of the real weather.)
pub async fn download<F: GfsField>(
    unix: f64,
    have: Option<Pair<F>>,
) -> Result<Pair<F>, crate::Error> {
    download_messages(unix, have, F::MESSAGES).await
}

/// [`download`] of other `messages` than the field's own.
pub(crate) async fn download_messages<F: GfsField>(
    unix: f64,
    have: Option<Pair<F>>,
    messages: &'static [&'static str],
) -> Result<Pair<F>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Wind)?;
    let kept = |run: f64, hour: u32| {
        let time = run + f64::from(hour) * SECS_PER_HOUR;
        have.iter()
            .flat_map(|(earlier, later)| std::iter::once(earlier).chain(later))
            .find(|field| field.run() == run && field.time() == time)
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
            None => match read::<F>(&client, run, from, messages).await {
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
            None => read::<F>(&client, run, to, messages)
                .await
                .ok()
                .map(Arc::new),
        };
        return Ok((earlier, later));
    }
    Err(last)
}

/// The field of `run`'s forecast `hour`.
async fn read<F: GfsField>(
    client: &reqwest::Client,
    run: f64,
    hour: u32,
    wanted: &'static [&'static str],
) -> Result<F, crate::Error> {
    let address = file(run, hour);
    let index = crate::http::body(client.get(format!("{address}.idx")), MAX_INDEX_BYTES).await?;
    let index = String::from_utf8_lossy(&index).into_owned();
    let ranges = message_ranges(&index, hour, wanted)
        .ok_or_else(|| crate::Error::msg(format!("GFS index without the {}", F::NAME)))?;
    if ranges
        .iter()
        .map(|(start, end)| end - start + 1)
        .sum::<u64>()
        > MAX_MESSAGE_BYTES
    {
        return Err(crate::Error::msg(format!(
            "GFS {} messages larger than expected",
            F::NAME
        )));
    }
    let mut bytes = Vec::new();
    for (start, end) in ranges {
        bytes.extend(
            crate::http::body(
                client
                    .get(&address)
                    .header(reqwest::header::RANGE, format!("bytes={start}-{end}")),
                MAX_MESSAGE_BYTES,
            )
            .await?,
        );
    }
    crate::cpu::run(crate::cpu::Service::Features, move || {
        let messages = decode(F::NAME, &bytes)?;
        if messages.len() != wanted.len() {
            return Err(crate::Error::msg(format!(
                "GFS {} without its {} messages",
                F::NAME,
                wanted.len()
            )));
        }
        F::from_messages(run, run + f64::from(hour) * SECS_PER_HOUR, messages)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIND: &[&str] = &[":UGRD:10 m above ground:", ":VGRD:10 m above ground:"];

    #[test]
    fn the_index_names_the_messages() {
        let index = "584:34964123:d=2026113000:VRATE:planetary boundary layer:anl:\n\
                     585:35042316:d=2026113000:UGRD:10 m above ground:anl:\n\
                     586:35120124:d=2026113000:VGRD:10 m above ground:anl:\n\
                     587:35198980:d=2026113000:ICEG:10 m above mean sea level:anl:\n";
        // Following each other, the two are one range.
        assert_eq!(
            message_ranges(index, 0, WIND),
            Some(vec![(35_042_316, 35_198_979)])
        );
        // Another hour's messages are not these.
        assert_eq!(message_ranges(index, 3, WIND), None);
        let forecast = "585:35042316:d=2026113000:UGRD:10 m above ground:3 hour fcst:\n\
                        586:35120124:d=2026113000:VGRD:10 m above ground:3 hour fcst:\n\
                        587:35198980:d=2026113000:UGRD:10 m above ground:0-3 hour ave fcst:\n";
        assert_eq!(
            message_ranges(forecast, 3, WIND),
            Some(vec![(35_042_316, 35_198_979)])
        );
        assert_eq!(message_ranges(forecast, 0, WIND), None);
        // Without the message after them they are not read.
        assert_eq!(
            message_ranges(&index.replace("587:35198980", "587:x"), 0, WIND),
            None
        );
        // Apart, each is its own range.
        let apart = index.replace(
            "586:35120124:d=2026113000:VGRD",
            "586:35120124:d=2026113000:TMP:2 m above ground:anl:\n588:35120200:d=2026113000:VGRD",
        );
        assert_eq!(
            message_ranges(&apart, 0, WIND),
            Some(vec![(35_042_316, 35_120_123), (35_120_200, 35_198_979)])
        );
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
    fn values_between_nodes_blend_them() {
        let nodes = LONGITUDES * LATITUDES;
        let mut values = vec![1.0; nodes];
        // 10 at 50° N, 10° E; 20 at 50° N, 11° E.
        let row = 40;
        values[row * LONGITUDES + 10] = 10.0;
        values[row * LONGITUDES + 11] = 20.0;
        assert_eq!(between_nodes(&values, 50.0, 10.0), 10.0);
        assert_eq!(between_nodes(&values, 50.0, 10.5), 15.0);
        assert_eq!(between_nodes(&values, 50.0, 370.5), 15.0);
        assert_eq!(between_nodes(&values, 50.5, 10.0), 5.5);
        // The poles and the date line hold.
        assert_eq!(between_nodes(&values, 90.0, 359.9), 1.0);
        assert_eq!(between_nodes(&values, -90.0, -0.1), 1.0);
        assert!(check_nodes("test", &[vec![0.0; 3]]).is_err());
        assert!(check_nodes("test", &[vec![0.0; nodes]]).is_ok());
    }
}
