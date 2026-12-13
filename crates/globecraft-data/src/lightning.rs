//! Live lightning (F9): every flash NOAA's Geostationary Lightning Mappers saw in the
//! last minutes, from GOES-19 (East: the Americas and the Atlantic) and GOES-18 (West:
//! the Pacific). NOAA's open data on AWS (NODD, no key, no terms beyond attribution):
//! one NetCDF-4 file of flashes every 20 s per satellite (~350 KB), read with a pure-Rust
//! HDF5 reader. Each refresh reads only the files not read yet; flashes older than
//! [`WINDOW_SECS`] are let go. Europe, Africa and Asia have no open lightning mapper
//! (Meteosat's needs an EUMETSAT account).
use globecraft_core::math::now_unix;
use std::{sync::Arc, time::Duration};

/// Flashes are kept this long (and fade out over it).
pub const WINDOW_SECS: f64 = 300.0;
/// A new file comes every 20 s per satellite.
mod mtg;
pub use mtg::read_lfl;

const REFRESH: Duration = Duration::from_secs(20);
/// Meteosat's product comes every ten minutes.
const MTG_REFRESH: Duration = Duration::from_secs(150);
const RETRY: Duration = Duration::from_secs(60);
/// NOAA's buckets of the satellites with a lightning mapper.
const BUCKETS: [&str; 2] = ["noaa-goes19", "noaa-goes18"];
const PRODUCT: &str = "GLM-L2-LCFA";
/// A day's hour's folder: year, day of the year, hour.
const HOUR_FOLDER: &str = "%Y/%j/%H";
const MAX_LIST_BYTES: u64 = 2 << 20;
const MAX_FILE_BYTES: u64 = 8 << 20;
/// Far more than a busy 20 s holds (a few thousand).
const MAX_FLASHES_PER_FILE: usize = 50_000;
/// GOES counts time in seconds from 2000-01-01 12:00 UTC.
const GOES_EPOCH_UNIX: f64 = 946_728_000.0;

/// One flash: where, when, and its optical energy (femtojoules).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flash {
    pub lat: f32,
    pub lon: f32,
    pub unix: f64,
    pub energy_fj: f32,
    /// How long it is shown, fading (its source's window: GOES's or Meteosat's).
    pub window_secs: f32,
}

/// The flashes of the last [`WINDOW_SECS`] and the files they came from.
#[derive(Clone, Debug, Default)]
pub struct Flashes {
    pub flashes: Vec<Flash>,
    /// The files read and their start times, so a refresh skips them.
    files: Vec<(String, f64)>,
    pub read_unix: f64,
}

/// The start time a GLM file's name gives (`…_s20263421900000_e…`: year, day of the
/// year, hour, minute, second, tenth).
fn file_start_unix(key: &str) -> Option<f64> {
    let start = key.split('_').find_map(|part| part.strip_prefix('s'))?;
    if start.len() != 14 || !start.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = |range: std::ops::Range<usize>| start[range].parse::<u32>().ok();
    let year = i32::try_from(number(0..4)?).ok()?;
    let day = chrono::NaiveDate::from_yo_opt(year, number(4..7)?)?;
    let at = day.and_hms_opt(number(7..9)?, number(9..11)?, number(11..13)?)?;
    Some(at.and_utc().timestamp() as f64 + f64::from(number(13..14)?) / 10.0)
}

/// The keys of an S3 listing (`<Key>…</Key>`).
fn listed(xml: &str) -> Vec<&str> {
    xml.split("<Key>")
        .skip(1)
        .filter_map(|rest| rest.split_once("</Key>").map(|(key, _)| key))
        .collect()
}

/// The hourly folders that may hold files of the window before `now`.
fn folders(now: f64) -> Vec<String> {
    let mut hours: Vec<String> = [now - WINDOW_SECS, now]
        .into_iter()
        .filter_map(|unix| chrono::DateTime::from_timestamp(unix as i64, 0))
        .map(|at| format!("{PRODUCT}/{}/", at.format(HOUR_FOLDER)))
        .collect();
    hours.dedup();
    hours
}

/// The good flashes of one GLM file.
pub fn read_glm(bytes: &[u8]) -> Result<Vec<Flash>, crate::Error> {
    let fail = |what: &str, error: hdf5_reader::error::Error| {
        crate::Error::msg(format!("GLM file: {what}: {error}"))
    };
    let file = hdf5_reader::Hdf5File::from_bytes(bytes).map_err(|e| fail("not HDF5", e))?;
    let get = |name: &str| file.dataset(name).map_err(|e| fail(name, e));
    let floats = |name: &str| -> Result<Vec<f32>, crate::Error> {
        Ok(get(name)?
            .read_array::<f32>()
            .map_err(|e| fail(name, e))?
            .into_iter()
            .collect())
    };
    // Packed values: 16-bit integers (NetCDF's `_Unsigned` read as such), scaled.
    let packed = |name: &str| -> Result<Vec<f64>, crate::Error> {
        let dataset = get(name)?;
        let attribute = |key: &str| {
            dataset
                .attributes()
                .into_iter()
                .find(|attribute| attribute.name == key)
        };
        let number = |key: &str| attribute(key).and_then(|a| a.read_as_f64().ok());
        let (scale, offset) = (
            number("scale_factor").unwrap_or(1.0),
            number("add_offset").unwrap_or(0.0),
        );
        let unsigned = attribute("_Unsigned")
            .and_then(|a| a.read_string().ok())
            .is_some_and(|text| text.trim_end_matches('\0') == "true");
        let raw = dataset.read_array::<i16>().map_err(|e| fail(name, e))?;
        Ok(raw
            .into_iter()
            .map(|value| {
                let value = if unsigned {
                    f64::from(value as u16)
                } else {
                    f64::from(value)
                };
                value * scale + offset
            })
            .collect())
    };
    let lat = floats("flash_lat")?;
    if lat.len() > MAX_FLASHES_PER_FILE {
        return Err(crate::Error::msg(format!(
            "GLM file: {} flashes",
            lat.len()
        )));
    }
    let lon = floats("flash_lon")?;
    let offset = packed("flash_time_offset_of_first_event")?;
    let energy = packed("flash_energy")?;
    let quality = get("flash_quality_flag")?
        .read_array::<i16>()
        .map_err(|e| fail("flash_quality_flag", e))?
        .into_iter()
        .collect::<Vec<_>>();
    let product = get("product_time")?
        .read_array::<f64>()
        .map_err(|e| fail("product_time", e))?
        .into_iter()
        .next()
        .ok_or_else(|| crate::Error::msg("GLM file: no product time"))?;
    let product_unix = GOES_EPOCH_UNIX + product;
    let n = lat.len();
    if [lon.len(), offset.len(), energy.len(), quality.len()] != [n; 4] {
        return Err(crate::Error::msg("GLM file: flash fields differ in length"));
    }
    Ok((0..n)
        .filter(|&i| quality[i] == 0)
        .filter(|&i| (-90.0..=90.0).contains(&lat[i]) && (-180.0..=180.0).contains(&lon[i]))
        .map(|i| Flash {
            lat: lat[i],
            lon: lon[i],
            unix: product_unix + offset[i],
            energy_fj: (energy[i] * 1e15) as f32,
            window_secs: WINDOW_SECS as f32,
        })
        .collect())
}

/// Reads the files of the window not in `previous` and keeps the window's flashes.
async fn download(previous: Option<Arc<Flashes>>) -> Result<Flashes, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Lightning)?;
    let now = now_unix();
    let since = now - WINDOW_SECS;
    let previous = previous.as_deref().cloned().unwrap_or_default();
    let mut files: Vec<(String, f64)> = previous
        .files
        .into_iter()
        .filter(|(_, start)| *start >= since)
        .collect();
    let mut flashes: Vec<Flash> = previous
        .flashes
        .into_iter()
        .filter(|flash| flash.unix >= since)
        .collect();
    let mut last_error = None;
    let mut listed_any = false;
    for bucket in BUCKETS {
        for folder in folders(now) {
            let url = format!("https://{bucket}.s3.amazonaws.com/?list-type=2&prefix={folder}");
            let xml = match crate::http::body(client.get(url.as_str()), MAX_LIST_BYTES).await {
                Ok(xml) => String::from_utf8_lossy(&xml).into_owned(),
                Err(error) => {
                    crate::log_line!("Lightning: {bucket} not listed: {error}");
                    last_error = Some(error);
                    continue;
                }
            };
            listed_any = true;
            for key in listed(&xml) {
                let Some(start) = file_start_unix(key) else {
                    continue;
                };
                if start < since || files.iter().any(|(read, _)| read == key) {
                    continue;
                }
                let url = format!("https://{bucket}.s3.amazonaws.com/{key}");
                let bytes = match crate::http::body(client.get(url.as_str()), MAX_FILE_BYTES).await
                {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        crate::log_line!("Lightning: {key} not read: {error}");
                        continue;
                    }
                };
                match crate::cpu::run(crate::cpu::Service::Features, move || read_glm(&bytes)).await
                {
                    Ok(read) => flashes.extend(read.into_iter().filter(|f| f.unix >= since)),
                    Err(error) => crate::log_line!("Lightning: {key}: {error}"),
                }
                files.push((key.to_owned(), start));
            }
        }
    }
    if let Some(error) = last_error.filter(|_| !listed_any) {
        return Err(error);
    }
    Ok(Flashes {
        flashes,
        files,
        read_unix: now,
    })
}

/// The live lightning layer's flashes, read again every 20 s while it is on.
#[derive(Default)]
pub struct LiveLightning {
    flashes: Option<Arc<Flashes>>,
    fetch: crate::live::Fetch<Flashes>,
    /// Meteosat's, with a EUMETSAT key: read every `MTG_REFRESH`.
    mtg: mtg::MtgFlashes,
    mtg_fetch: crate::live::Fetch<mtg::MtgFlashes>,
    /// GOES's and Meteosat's together, as drawn.
    shown: Option<Arc<Flashes>>,
}

impl LiveLightning {
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        repaint: impl Fn() + Clone + Send + Sync + 'static,
    ) {
        let mut changed = false;
        if let Some(value) = self.fetch.receive("NOAA GLM") {
            self.flashes = Some(Arc::new(value));
            changed = true;
        }
        if let Some(value) = self.mtg_fetch.receive("EUMETSAT MTG") {
            self.mtg = value;
            changed = true;
        }
        if changed {
            self.shown = self.flashes.as_ref().map(|goes| {
                let mut both = (**goes).clone();
                both.flashes.extend_from_slice(&self.mtg.flashes);
                Arc::new(both)
            });
        }
        let previous = self.flashes.clone();
        let enabled = crate::live::ENABLED && enabled;
        let key = crate::keys::get(crate::keys::EUMETSAT);
        let mtg_previous = self.mtg.clone();
        self.mtg_fetch.start_when_due(
            runtime,
            enabled && key.is_some(),
            (Some(MTG_REFRESH), RETRY),
            repaint.clone(),
            move || mtg::download(key.unwrap_or_default(), mtg_previous),
        );
        self.fetch
            .start_when_due(runtime, enabled, (Some(REFRESH), RETRY), repaint, || {
                download(previous)
            });
    }

    /// Replaces the flashes, as a finished download does (screenshots and tests).
    pub fn set_flashes(&mut self, flashes: Vec<Flash>) {
        self.flashes = Some(Arc::new(Flashes {
            flashes,
            files: Vec::new(),
            read_unix: now_unix(),
        }));
        self.shown = self.flashes.clone();
        self.fetch.loaded();
    }

    /// GOES's flashes and, with a EUMETSAT key, Meteosat's.
    pub fn flashes(&self) -> Option<Arc<Flashes>> {
        self.shown.clone()
    }

    pub fn status(&self, lang: globecraft_core::language::Lang) -> String {
        if let Some(error) = self.fetch.error() {
            return format!("NOAA GLM: {error}");
        }
        if let Some(error) = self.mtg_fetch.error() {
            return format!("EUMETSAT MTG: {error}");
        }
        let Some(flashes) = &self.flashes else {
            return lang.text("lightning-loading-status").into();
        };
        lang.format(
            "lightning-loaded-status",
            &[("count", (flashes.flashes.len() as i64).into())],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_give_their_start_and_listings_their_keys() {
        let key = "GLM-L2-LCFA/2026/342/19/OR_GLM-L2-LCFA_G19_s20263421900200_e20263421900400_c20263421900423.nc";
        // Day 342 of 2026 is 8 December.
        let expected = chrono::NaiveDate::from_ymd_opt(2026, 12, 8)
            .unwrap()
            .and_hms_opt(19, 0, 20)
            .unwrap()
            .and_utc()
            .timestamp() as f64;
        assert_eq!(file_start_unix(key), Some(expected));
        assert_eq!(file_start_unix("GLM-L2-LCFA/2026/342/19/"), None);
        let xml = format!(
            "<ListBucketResult><Contents><Key>{key}</Key><Size>1</Size></Contents><Contents><Key>b</Key></Contents></ListBucketResult>"
        );
        assert_eq!(listed(&xml), [key, "b"]);
        // Two folders across the hour, one within it.
        assert_eq!(
            folders(expected),
            ["GLM-L2-LCFA/2026/342/18/", "GLM-L2-LCFA/2026/342/19/"]
        );
        assert_eq!(folders(expected + 600.0), ["GLM-L2-LCFA/2026/342/19/"]);
    }

    /// A quiet GLM file (GOES-18, 8 Dec 2026 12:42:20 UTC, 165 KB) from NOAA's bucket.
    #[test]
    fn a_glm_file_gives_its_flashes() {
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/glm-goes18-20263421242.nc"
        ))
        .expect("test file");
        let flashes = read_glm(&bytes).expect("flashes");
        assert!(!flashes.is_empty());
        let start = file_start_unix("OR_GLM-L2-LCFA_G18_s20263421242200_e").unwrap();
        for flash in &flashes {
            // Within the file's 20 s (a flash may begin a little before it).
            let after = flash.unix - start;
            assert!((-10.0..25.0).contains(&after), "{after}");
            assert!(flash.energy_fj > 0.0);
            // GOES-18 sees the Pacific and the Americas' west.
            assert!(flash.lon >= 100.0 || flash.lon <= -60.0, "{}", flash.lon);
        }
        assert!(read_glm(b"not hdf5").is_err());
    }

    /// The last five minutes from NOAA's buckets, then a refresh reading only new files.
    #[test]
    #[ignore = "live: reads NOAA's GOES buckets"]
    fn live_lightning_reads_the_last_minutes() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let first = runtime.block_on(download(None)).expect("lightning");
        println!(
            "{} flashes from {} files",
            first.flashes.len(),
            first.files.len()
        );
        assert!(first.files.len() >= 20, "{}", first.files.len());
        assert!(!first.flashes.is_empty());
        let again = runtime
            .block_on(download(Some(Arc::new(first.clone()))))
            .expect("again");
        println!(
            "{} flashes from {} files",
            again.flashes.len(),
            again.files.len()
        );
        assert!(again.files.len() <= first.files.len() + 4);
    }
}
