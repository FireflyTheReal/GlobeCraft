//! Air quality stations (roadmap F10): the newest fine-particle (PM2.5) reading of
//! every OpenAQ station that reported in the last three hours, about 9,000 worldwide.
//! OpenAQ's API needs the user's free key (Settings › Keys), sent in its `X-API-Key`
//! header to `api.openaq.org` only. The readings keep their providers' licences (most
//! CC BY 4.0); OpenAQ is credited.
use globecraft_core::math::now_unix;
use std::{sync::Arc, time::Duration};

/// The newest value of every PM2.5 sensor (OpenAQ parameter 2), a page at a time.
const LATEST_URL: &str = "https://api.openaq.org/v3/parameters/2/latest";
const PAGE_SIZE: usize = 1000;
/// Pages read at most (OpenAQ allows 60 requests a minute).
const MAX_PAGES: usize = 20;
/// Only stations that reported this recently.
const FRESH_SECS: i64 = 3 * 3600;
const REFRESH: Duration = Duration::from_secs(30 * 60);
const RETRY: Duration = Duration::from_secs(5 * 60);
const MAX_PAGE_BYTES: u64 = 4 << 20;
/// Higher readings are sensor faults (the worst smoke reads a few hundred µg/m³).
const MAX_PLAUSIBLE_UG_M3: f64 = 2_000.0;

/// One station's newest PM2.5 reading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub lat: f64,
    pub lon: f64,
    /// Micrograms per cubic metre.
    pub ug_m3: f32,
    pub unix: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Readings {
    pub readings: Vec<Reading>,
    pub read_unix: f64,
}

/// The readings of one page of `latest`, and how many there are in all.
fn parse_page(json: &serde_json::Value) -> (Vec<Reading>, usize) {
    let found = json
        .pointer("/meta/found")
        .and_then(|found| {
            found
                .as_u64()
                .or_else(|| found.as_str()?.trim_start_matches('>').parse().ok())
        })
        .unwrap_or(0) as usize;
    let readings = json
        .get("results")
        .and_then(|results| results.as_array())
        .into_iter()
        .flatten()
        .filter_map(|result| {
            let lat = result.pointer("/coordinates/latitude")?.as_f64()?;
            let lon = result.pointer("/coordinates/longitude")?.as_f64()?;
            let value = result.get("value")?.as_f64()?;
            let time = result.pointer("/datetime/utc")?.as_str()?;
            let unix = chrono::DateTime::parse_from_rfc3339(time).ok()?.timestamp() as f64;
            ((-90.0..=90.0).contains(&lat)
                && (-180.0..=180.0).contains(&lon)
                && (0.0..MAX_PLAUSIBLE_UG_M3).contains(&value))
            .then_some(Reading {
                lat,
                lon,
                ug_m3: value as f32,
                unix,
            })
        })
        .collect();
    (readings, found)
}

async fn download() -> Result<Readings, crate::Error> {
    let key = crate::keys::get(crate::keys::OPENAQ)
        .ok_or_else(|| crate::Error::msg("no OpenAQ key (Settings › Keys)"))?;
    let client = crate::http::client(crate::http::Policy::AirQuality)?;
    let since = chrono::DateTime::from_timestamp(now_unix() as i64 - FRESH_SECS, 0)
        .unwrap_or_default()
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let mut readings = Vec::new();
    for page in 1..=MAX_PAGES {
        let request = client.get(LATEST_URL).header("X-API-Key", &key).query(&[
            ("limit", PAGE_SIZE.to_string()),
            ("page", page.to_string()),
            ("datetime_min", since.clone()),
        ]);
        let bytes = crate::http::body(request, MAX_PAGE_BYTES).await?;
        let json = crate::http::parse_json(bytes).await?;
        let (read, found) = parse_page(&json);
        let full = read.len() >= PAGE_SIZE;
        readings.extend(read);
        if !full || page * PAGE_SIZE >= found {
            break;
        }
    }
    Ok(Readings {
        readings,
        read_unix: now_unix(),
    })
}

/// The Air quality layer's readings, read again every 30 minutes while it is on and
/// a key is set.
#[derive(Default)]
pub struct LiveAirQuality {
    readings: Option<Arc<Readings>>,
    fetch: crate::live::Fetch<Readings>,
}

impl LiveAirQuality {
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        repaint: impl Fn() + Send + Sync + 'static,
    ) {
        if let Some(value) = self.fetch.receive("OpenAQ") {
            self.readings = Some(Arc::new(value));
        }
        let keyed = crate::keys::get(crate::keys::OPENAQ).is_some();
        self.fetch.start_when_due(
            runtime,
            crate::live::ENABLED && enabled && keyed,
            (Some(REFRESH), RETRY),
            repaint,
            download,
        );
    }

    /// Replaces the readings, as a finished download does (screenshots and tests).
    pub fn set_readings(&mut self, readings: Vec<Reading>) {
        self.readings = Some(Arc::new(Readings {
            readings,
            read_unix: now_unix(),
        }));
        self.fetch.loaded();
    }

    pub fn readings(&self) -> Option<Arc<Readings>> {
        self.readings.clone()
    }

    pub fn status(&self, lang: globecraft_core::language::Lang) -> String {
        if crate::keys::get(crate::keys::OPENAQ).is_none() {
            return lang.text("air-quality-no-key-status").into();
        }
        if let Some(error) = self.fetch.error() {
            return format!("OpenAQ: {error}");
        }
        let Some(readings) = &self.readings else {
            return lang.text("air-quality-loading-status").into();
        };
        lang.format(
            "air-quality-loaded-status",
            &[("count", (readings.readings.len() as i64).into())],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_gives_its_plausible_readings_and_the_count() {
        let json = serde_json::json!({
            "meta": {"page": 1, "limit": 1000, "found": 8949},
            "results": [
                {"datetime": {"utc": "2026-12-08T19:00:00Z"}, "value": 4.3,
                 "coordinates": {"latitude": 40.431667, "longitude": -86.8525}},
                {"datetime": {"utc": "2026-12-08T19:00:00Z"}, "value": -999.0,
                 "coordinates": {"latitude": 1.0, "longitude": 2.0}},
                {"datetime": {"utc": "2026-12-08T19:00:00Z"}, "value": 12.0,
                 "coordinates": {"latitude": null, "longitude": 2.0}},
            ]
        });
        let (readings, found) = parse_page(&json);
        assert_eq!(found, 8949);
        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0].ug_m3, 4.3);
        assert_eq!(readings[0].unix, 1_796_756_400.0);
        // OpenAQ writes ">1000" when it stops counting.
        let more = serde_json::json!({"meta": {"found": ">1000"}, "results": []});
        assert_eq!(parse_page(&more).1, 1000);
    }

    /// The live list with the key from `GLOBECRAFT_OPENAQ_KEY`.
    #[test]
    #[ignore = "live: needs GLOBECRAFT_OPENAQ_KEY and reads OpenAQ"]
    fn live_air_quality_reads_thousands_of_stations() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let readings = runtime.block_on(download()).expect("readings");
        println!("{} stations", readings.readings.len());
        assert!(readings.readings.len() > 1000);
    }
}
