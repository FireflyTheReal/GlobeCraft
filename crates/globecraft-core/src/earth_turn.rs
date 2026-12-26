//! Clocks and the turning Earth: how far the Earth's own time (UT1) is behind the even time
//! of the ephemerides (TT), and what a clock (UTC) shows.
use std::f64::consts::TAU;

const UNIX_EPOCH_JULIAN_DATE: f64 = 2_440_587.5;
const DAY_SECS: f64 = 86_400.0;
/// J2000, 1 January 2000 noon TT, on the clock's count without leap seconds.
const J2000_UNIX: f64 = 946_728_000.0;
/// From here on UTC has whole leap seconds.
const LEAP_SECONDS_FROM_UNIX: f64 = 63_072_000.0;

/// TT less UT1 (ΔT) at the beginning of each year from 1900, hundredths of a second:
/// measured to 2026, foretold to 2033 (US Naval Observatory, `historic_deltat.data`,
/// `deltat.data`, `deltat.preds` of December 2026; public domain).
const BY_YEAR: [i16; 134] = [
    -270, -148, -8, 126, 259, 392, 520, 629, 768, 913, 1038, 1164, 1323, 1469, 1600, 1719, 1819,
    1913, 2014, 2086, 2141, 2206, 2251, 2301, 2346, 2363, 2395, 2439, 2434, 2410, 2402, 2398, 2389,
    2393, 2388, 2391, 2376, 2391, 2396, 2404, 2435, 2482, 2530, 2577, 2627, 2676, 2727, 2777, 2825,
    2870, 2915, 2957, 2997, 3036, 3072, 3107, 3135, 3168, 3217, 3267, 3315, 3358, 3399, 3447, 3503,
    3574, 3655, 3743, 3829, 3920, 4018, 4117, 4223, 4337, 4449, 4548, 4646, 4752, 4854, 4959, 5054,
    5138, 5217, 5296, 5379, 5434, 5487, 5532, 5582, 5630, 5686, 5757, 5831, 5912, 5998, 6079, 6163,
    6230, 6297, 6347, 6383, 6409, 6430, 6447, 6457, 6469, 6485, 6515, 6546, 6578, 6607, 6632, 6660,
    6691, 6728, 6764, 6810, 6859, 6897, 6922, 6936, 6936, 6929, 6920, 6918, 6914, 6911, 6920, 6935,
    6963, 6997, 7032, 7062, 7098,
];
const FIRST_YEAR: f64 = 1_900.0;
/// Beyond the forecast: the Earth slows down as the tides make it, on the whole, by some
/// 30 s to 2100. Nobody knows: half a minute more or less is as likely.
const LATER: [(f64, f64); 2] = [(2_050.0, 77.5), (2_100.0, 100.0)];

/// ΔT, seconds, in a year and its part.
pub fn delta_t(year: f64) -> f64 {
    let last = FIRST_YEAR + (BY_YEAR.len() - 1) as f64;
    let of = |index: usize| f64::from(BY_YEAR[index]) / 100.0;
    if year < last {
        let at = (year - FIRST_YEAR).max(0.0);
        let index = at as usize;
        return of(index) + (of(index + 1) - of(index)) * at.fract();
    }
    let mut before = (last, of(BY_YEAR.len() - 1));
    for next in LATER {
        if year < next.0 {
            return before.1 + (next.1 - before.1) * (year - before.0) / (next.0 - before.0);
        }
        before = next;
    }
    // The tides' share grows with the square of the time.
    let on = (year - before.0) / 100.0;
    before.1 + 60.0 * on + 31.0 * on * on
}

fn year(unix: f64) -> f64 {
    2_000.0 + (unix - J2000_UNIX) / DAY_SECS / 365.25
}

/// A moment as the ephemerides and the Earth count it, both in days after J2000.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// Terrestrial Time.
    pub tt: f64,
    /// Universal Time, by which the Earth turns (UT1).
    pub ut: f64,
}

impl Moment {
    /// What the clocks showed, or will if no further leap second comes, at `unix`.
    pub fn at_unix(unix: f64) -> Option<Self> {
        if !unix.is_finite() {
            return None;
        }
        let days = (unix - J2000_UNIX) / DAY_SECS;
        let slow = delta_t(year(unix));
        let ahead = if unix < LEAP_SECONDS_FROM_UNIX {
            // Clocks went by the Earth.
            slow
        } else {
            let (tai1, tai2) = sofars::ts::utctai(UNIX_EPOCH_JULIAN_DATE, unix / DAY_SECS).ok()?;
            let (tt1, tt2) = sofars::ts::taitt(tai1, tai2).ok()?;
            // The two parts apart, or the seconds would be lost.
            let behind = (tt1 - UNIX_EPOCH_JULIAN_DATE) + (tt2 - unix / DAY_SECS);
            (behind * DAY_SECS * 1_000.0).round() / 1_000.0
        };
        let tt = days + ahead / DAY_SECS;
        Some(Self {
            tt,
            ut: tt - slow / DAY_SECS,
        })
    }

    /// The clock's time at `tt` days after J2000.
    pub fn unix_of(tt: f64) -> f64 {
        let about = J2000_UNIX + tt * DAY_SECS;
        let ahead = Self::at_unix(about - 60.0).map_or(0.0, |moment| {
            (moment.tt * DAY_SECS + J2000_UNIX) - (about - 60.0)
        });
        about - ahead
    }

    /// How far the Earth has turned, radians (its rotation angle, IAU 2000).
    pub fn turned(self) -> f64 {
        (TAU * (0.779_057_273_264 + self.ut * 1.002_737_811_911_354_6)).rem_euclid(TAU)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clocks_and_the_earth_are_as_far_apart_as_published() {
        // USNO: 69.18 s on 1 September 2026; 29.15 s in 1950; none since is lost.
        assert!((delta_t(2_026.67) - 69.15).abs() < 0.1);
        assert!((delta_t(1_950.0) - 29.15).abs() < 0.01);
        assert!((delta_t(1_900.0) + 2.70).abs() < 0.01);
        assert!((90.0..115.0).contains(&delta_t(2_100.0)));
        let mut before = delta_t(1_990.0);
        for step in 1..=1_200 {
            let now = delta_t(1_990.0 + f64::from(step) / 10.0);
            assert!((now - before).abs() < 0.15, "leaps in {step}");
            before = now;
        }
        // 12 August 2026: TT is 32.184 and 37 seconds ahead of the clock.
        let unix = 1_786_556_751.0;
        let moment = Moment::at_unix(unix).unwrap();
        let ahead = moment.tt * DAY_SECS + J2000_UNIX - unix;
        assert!((ahead - 69.184).abs() < 0.002, "{ahead}");
        for unix in [unix, -1.0e9, 3.9e9, 5.0e8] {
            let moment = Moment::at_unix(unix).unwrap();
            assert!((Moment::unix_of(moment.tt) - unix).abs() < 0.01);
        }
        assert!(Moment::at_unix(f64::NAN).is_none());
    }

    #[test]
    fn the_earth_is_turned_as_sofa_has_it() {
        let moment = Moment::at_unix(1_786_556_751.0).unwrap();
        let sofa = sofars::erst::era00(2_451_545.0, moment.ut);
        assert!((moment.turned() - sofa).abs() < 1e-9);
    }
}
