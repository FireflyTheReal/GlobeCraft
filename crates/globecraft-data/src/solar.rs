//! The Sun as it is now: NASA's Solar Dynamics Observatory's newest pictures, and NOAA's
//! Space Weather Prediction Center's sunspots, flares and forecast of the magnetic storms
//! that bring aurora. Both are U.S. Government works, asked for while the Sun is shown.
use crate::http::Policy;
use globecraft_core::time::parse_iso;

const PICTURES: &str = "https://sdo.gsfc.nasa.gov/assets/img/latest/latest_";
const REGIONS: &str = "https://services.swpc.noaa.gov/json/solar_regions.json";
const FLARE: &str = "https://services.swpc.noaa.gov/json/goes/primary/xray-flares-latest.json";
const STORMS: &str = "https://services.swpc.noaa.gov/products/noaa-planetary-k-index-forecast.json";
const MAX_PICTURE_BYTES: u64 = 4_000_000;
const MAX_LARGE_PICTURE_BYTES: u64 = 24_000_000;
const MAX_ANSWER_BYTES: u64 = 2_000_000;
/// Half as wide as the Sun is in the picture of its surface, of the picture's side.
pub const DISC_SHARE: f64 = 0.471;

/// In which light the Sun is seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Light {
    /// As the eye sees it: the surface with its spots.
    #[default]
    Surface,
    /// Where magnetic fields come out of it (white) and go in (black).
    Magnetic,
    /// Loops of a million degrees.
    Loops,
    /// The corona, dark where the solar wind streams out.
    Corona,
    /// Its lower air, with eruptions at the edge.
    LowerAir,
    /// Flares, ten million degrees.
    Flares,
}

impl Light {
    pub const ALL: [Self; 6] = [
        Self::Surface,
        Self::Magnetic,
        Self::Loops,
        Self::Corona,
        Self::LowerAir,
        Self::Flares,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Surface => "surface",
            Self::Magnetic => "magnetic",
            Self::Loops => "loops",
            Self::Corona => "corona",
            Self::LowerAir => "lower_air",
            Self::Flares => "flares",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|light| light.code() == code)
    }

    /// The observatory's name for it.
    fn channel(self) -> &'static str {
        match self {
            Self::Surface => "HMIIC",
            Self::Magnetic => "HMIB",
            Self::Loops => "0171",
            Self::Corona => "0193",
            Self::LowerAir => "0304",
            Self::Flares => "0131",
        }
    }
}

/// The newest picture in a light, 1,024 pixels wide.
pub async fn picture(light: Light) -> Result<image::RgbImage, crate::Error> {
    fetch(light, 1_024, MAX_PICTURE_BYTES).await
}

/// The same as large as the telescope takes it: 4,096 pixels.
pub async fn large_picture(light: Light) -> Result<image::RgbImage, crate::Error> {
    fetch(light, 4_096, MAX_LARGE_PICTURE_BYTES).await
}

async fn fetch(light: Light, side: u32, most: u64) -> Result<image::RgbImage, crate::Error> {
    let client = crate::http::client(Policy::Space)?;
    let address = format!("{PICTURES}{side}_{}.jpg", light.channel());
    let bytes = crate::http::body(client.get(address), most).await?;
    crate::cpu::run(crate::cpu::Service::Tiles, move || {
        let picture = crate::bounded::image(&bytes, crate::bounded::ImageLimit::TILE)?;
        Ok(picture.into_rgb8())
    })
    .await
}

/// A group of sunspots, or where one was.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    /// NOAA's number.
    pub number: u32,
    pub spots: u32,
    /// The chance of a strong flare (class M) in a day, percent.
    pub strong_flare: u32,
}

/// The magnetic storms' index Kp for three hours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Storm {
    pub unix: f64,
    pub kp: f64,
    /// Measured, not foretold.
    pub measured: bool,
}

/// What the Sun does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Weather {
    pub regions: Vec<Region>,
    /// The class of the last flare ("M1.4") and when it was strongest.
    pub flare: Option<(String, f64)>,
    pub storms: Vec<Storm>,
}

impl Weather {
    /// Wolf's sunspot number: ten for each group and one for each spot.
    pub fn sunspot_number(&self) -> u32 {
        let groups = self.regions.iter().filter(|region| region.spots > 0);
        groups.map(|region| 10 + region.spots).sum()
    }

    /// The index at a time.
    pub fn kp_at(&self, unix: f64) -> Option<f64> {
        const HOURS_3: f64 = 3.0 * 3_600.0;
        let mut storms = self.storms.iter();
        let storm = storms.find(|storm| (storm.unix..storm.unix + HOURS_3).contains(&unix))?;
        Some(storm.kp)
    }

    /// The strongest storm foretold after a time.
    pub fn strongest_after(&self, unix: f64) -> Option<Storm> {
        let ahead = self.storms.iter().filter(|storm| storm.unix > unix);
        ahead.copied().max_by(|a, b| a.kp.total_cmp(&b.kp))
    }
}

/// Down to which magnetic latitude aurora stands overhead at an index Kp, degrees (NOAA).
pub fn aurora_reaches(kp: f64) -> f64 {
    66.5 - 2.05 * kp.clamp(0.0, 9.0)
}

fn read_regions(answer: &serde_json::Value) -> Vec<Region> {
    let rows = || answer.as_array().into_iter().flatten();
    // A month of days; the last one counts.
    let day = |row: &serde_json::Value| row["observed_date"].as_str().map(str::to_owned);
    let last = rows().filter_map(day).max();
    let number = |row: &serde_json::Value, name: &str| row[name].as_u64().unwrap_or(0) as u32;
    rows()
        .filter(|row| day(row) == last)
        .map(|row| Region {
            number: number(row, "region"),
            spots: number(row, "number_spots"),
            strong_flare: number(row, "m_flare_probability"),
        })
        .collect()
}

fn read_storms(answer: &serde_json::Value) -> Vec<Storm> {
    let rows = answer.as_array().into_iter().flatten();
    rows.filter_map(|row| {
        let kp = &row["kp"];
        Some(Storm {
            unix: parse_iso(row["time_tag"].as_str()?)?,
            kp: kp.as_f64().or_else(|| kp.as_str()?.parse().ok())?,
            measured: row["observed"].as_str() != Some("predicted"),
        })
    })
    .collect()
}

fn read_flare(answer: &serde_json::Value) -> Option<(String, f64)> {
    let last = answer.as_array()?.first()?;
    let when = parse_iso(last["max_time"].as_str()?)?;
    Some((last["max_class"].as_str()?.to_owned(), when))
}

/// What the Sun does now. What does not come is left out; an error if nothing does.
pub async fn weather() -> Result<Weather, crate::Error> {
    let client = crate::http::client(Policy::Aurora)?;
    let ask = |address: &'static str| {
        let request = client.get(address);
        async move { crate::http::parse_json(crate::http::body(request, MAX_ANSWER_BYTES).await?).await }
    };
    let (regions, flare, storms) =
        futures_util::future::join3(ask(REGIONS), ask(FLARE), ask(STORMS)).await;
    if regions.is_err() && storms.is_err() {
        return Err(storms.err().unwrap_or(crate::Error::Offline));
    }
    Ok(Weather {
        regions: regions
            .map(|answer| read_regions(&answer))
            .unwrap_or_default(),
        flare: flare.ok().and_then(|answer| read_flare(&answer)),
        storms: storms
            .map(|answer| read_storms(&answer))
            .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_centers_answers_are_read() {
        let regions = read_regions(&json!([
            {"observed_date": "2026-12-24", "region": 4590, "number_spots": 9},
            {"observed_date": "2026-12-25", "region": 4593, "number_spots": 2, "m_flare_probability": 5},
            {"observed_date": "2026-12-25", "region": 4594, "number_spots": null},
        ]));
        let storms = read_storms(&json!([
            {"time_tag": "2026-12-26T00:00:00", "kp": 1.0, "observed": "observed"},
            {"time_tag": "2026-12-26T03:00:00", "kp": 3.0, "observed": "estimated"},
            {"time_tag": "2026-12-27T00:00:00", "kp": 5.33, "observed": "predicted"},
        ]));
        let flare = read_flare(&json!([{"max_time": "2026-12-25T21:39:00Z", "max_class": "B7.2"}]));
        let weather = Weather {
            regions,
            flare,
            storms,
        };
        assert_eq!(weather.regions.len(), 2);
        assert_eq!(weather.sunspot_number(), 12);
        assert_eq!(weather.flare.as_ref().unwrap().0, "B7.2");
        // 26 December, 04:00.
        let now = 1_798_257_600.0;
        assert_eq!(weather.kp_at(now), Some(3.0));
        let strongest = weather.strongest_after(now).unwrap();
        assert!(!strongest.measured && strongest.kp == 5.33);
        assert!((aurora_reaches(5.0) - 56.3).abs() < 0.1);
    }

    #[test]
    fn lights_are_told_by_their_codes() {
        for light in Light::ALL {
            assert_eq!(Light::from_code(light.code()), Some(light));
        }
    }
}
