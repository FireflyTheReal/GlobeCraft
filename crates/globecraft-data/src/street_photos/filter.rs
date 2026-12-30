//! Which photos one wants to see: only all-round ones, or only those since a year.
use super::Photo;
use super::coverage::CoverageLine;
use serde::{Deserialize, Serialize};

/// The first and last year offered: the oldest photos of the services, and no later than
/// anyone can have taken one.
pub const YEARS: std::ops::RangeInclusive<i32> = 2010..=2100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhotoFilter {
    /// Only 360° photos.
    pub round_only: bool,
    /// Only photos taken in this year or later.
    pub since_year: Option<i32>,
}

impl PhotoFilter {
    /// Whether it leaves anything out.
    pub fn narrows(&self) -> bool {
        *self != Self::default()
    }

    /// With a year that makes sense, or none.
    pub fn sane(self) -> Self {
        Self {
            since_year: self.since_year.filter(|year| YEARS.contains(year)),
            ..self
        }
    }

    fn since_ms(&self) -> Option<i64> {
        let day = chrono::NaiveDate::from_ymd_opt(self.since_year?, 1, 1)?;
        Some(day.and_hms_opt(0, 0, 0)?.and_utc().timestamp_millis())
    }

    /// Whether `photo` is wanted; one that does not tell its day is not since any year.
    pub fn takes(&self, photo: &Photo) -> bool {
        (photo.panorama || !self.round_only)
            && self
                .since_ms()
                .is_none_or(|since| photo.taken_ms.is_some_and(|taken| taken >= since))
    }

    /// Whether there are photos along `line` that are wanted.
    pub fn takes_line(&self, line: &CoverageLine) -> bool {
        let newest = if self.round_only {
            line.newest_round_ms
        } else {
            line.newest_ms.max(line.newest_round_ms)
        };
        (line.panorama || !self.round_only)
            && self
                .since_ms()
                .is_none_or(|since| newest.is_some_and(|taken| taken >= since))
    }
}

#[cfg(test)]
mod tests {
    use super::super::PhotoSource;
    use super::*;

    #[test]
    fn only_what_is_wanted_shows() {
        let year = |year: i32| {
            let day = chrono::NaiveDate::from_ymd_opt(year, 6, 1).unwrap();
            Some(
                day.and_hms_opt(0, 0, 0)
                    .unwrap()
                    .and_utc()
                    .timestamp_millis(),
            )
        };
        let photo = |panorama, taken_ms| Photo {
            source: PhotoSource::Panoramax,
            id: "a".into(),
            lat: 0.0,
            lon: 0.0,
            heading_deg: None,
            panorama,
            taken_ms,
        };
        let since = PhotoFilter {
            round_only: false,
            since_year: Some(2024),
        };
        assert!(since.takes(&photo(false, year(2024))) && !since.takes(&photo(true, year(2023))));
        assert!(!since.takes(&photo(true, None)));
        assert!(PhotoFilter::default().takes(&photo(false, None)));
        // A road with old 360° photos and new ordinary ones.
        let line = CoverageLine {
            points: Vec::new(),
            panorama: true,
            newest_ms: year(2025),
            newest_round_ms: year(2020),
        };
        assert!(since.takes_line(&line));
        let round = PhotoFilter {
            round_only: true,
            ..since
        };
        assert!(!round.takes_line(&line));
        let any = PhotoFilter {
            since_year: Some(1800),
            ..round
        };
        assert!(any.sane().takes_line(&line));
    }
}
