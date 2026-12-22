//! Wind (D6, roadmap 4 E and `WTH-10`): the wind of NOAA's Global Forecast System
//! (`gfs`), toward the east and the north, near the ground or at a height
//! ([`WindHeight`]).
use crate::gfs::{GfsField, LiveGfs, between_nodes, blend_nodes, check_nodes};
pub use crate::gfs::{LATITUDES, LONGITUDES};

/// The heights the wind can be shown at (`layer.windHeight`): over the ground, or at a
/// pressure, whose height is about the same everywhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindHeight {
    #[default]
    Ground,
    Metres100,
    Hpa850,
    Hpa700,
    Hpa500,
    Hpa250,
}

impl WindHeight {
    pub const ALL: [Self; 6] = [
        Self::Ground,
        Self::Metres100,
        Self::Hpa850,
        Self::Hpa700,
        Self::Hpa500,
        Self::Hpa250,
    ];

    /// Its name in settings and commands.
    pub fn code(self) -> &'static str {
        match self {
            Self::Ground => "10m",
            Self::Metres100 => "100m",
            Self::Hpa850 => "850hpa",
            Self::Hpa700 => "700hpa",
            Self::Hpa500 => "500hpa",
            Self::Hpa250 => "250hpa",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|height| height.code() == code)
    }

    /// GFS's messages of the wind there (east, north).
    pub fn messages(self) -> &'static [&'static str] {
        match self {
            Self::Ground => WindField::MESSAGES,
            Self::Metres100 => &[":UGRD:100 m above ground:", ":VGRD:100 m above ground:"],
            Self::Hpa850 => &[":UGRD:850 mb:", ":VGRD:850 mb:"],
            Self::Hpa700 => &[":UGRD:700 mb:", ":VGRD:700 mb:"],
            Self::Hpa500 => &[":UGRD:500 mb:", ":VGRD:500 mb:"],
            Self::Hpa250 => &[":UGRD:250 mb:", ":VGRD:250 mb:"],
        }
    }

    /// How many times faster than near the ground a strong wind blows there: the
    /// colour scale is stretched by it (the jet stream passes 80 m/s).
    pub fn strength(self) -> f32 {
        match self {
            Self::Ground => 1.0,
            Self::Metres100 | Self::Hpa850 => 1.4,
            Self::Hpa700 => 1.6,
            Self::Hpa500 => 2.4,
            Self::Hpa250 => 3.2,
        }
    }
}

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

/// The wind for the app's time, kept while the Wind layer is on.
pub type LiveWind = LiveGfs<WindField>;

impl WindField {
    /// A field of its own (tests and screenshots), row by row from 90° north, each
    /// from 0° east.
    pub fn new(time: f64, east: Vec<f32>, north: Vec<f32>) -> Result<Self, crate::Error> {
        Self::from_messages(time, time, vec![east, north])
    }

    /// The wind at a place (m/s toward the east and the north), between the nodes
    /// around it.
    pub fn at(&self, lat: f64, lon: f64) -> (f32, f32) {
        (
            between_nodes(&self.east, lat, lon),
            between_nodes(&self.north, lat, lon),
        )
    }
}

impl GfsField for WindField {
    const MESSAGES: &'static [&'static str] =
        &[":UGRD:10 m above ground:", ":VGRD:10 m above ground:"];
    const NAME: &'static str = "wind";
    const LOADING_KEY: &'static str = "wind-loading-status";
    const LOADED_KEY: &'static str = "wind-loaded-status";

    fn from_messages(run: f64, time: f64, messages: Vec<Vec<f32>>) -> Result<Self, crate::Error> {
        check_nodes(Self::NAME, &messages)?;
        let mut messages = messages.into_iter();
        match (messages.next(), messages.next()) {
            (Some(east), Some(north)) => Ok(Self {
                time,
                run,
                east: east.into_boxed_slice(),
                north: north.into_boxed_slice(),
            }),
            _ => Err(crate::Error::msg("a wind field has two messages")),
        }
    }
    fn time(&self) -> f64 {
        self.time
    }
    fn run(&self) -> f64 {
        self.run
    }
    fn toward(&self, later: &WindField, share: f64) -> WindField {
        let share = share.clamp(0.0, 1.0);
        let weight = share as f32;
        WindField {
            time: self.time + (later.time - self.time) * share,
            run: self.run,
            east: blend_nodes(&self.east, &later.east, weight),
            north: blend_nodes(&self.north, &later.north, weight),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn the_wind_between_two_hours_is_blended() {
        let nodes = LONGITUDES * LATITUDES;
        let earlier = WindField::new(0.0, vec![2.0; nodes], vec![-4.0; nodes]).unwrap();
        let later = WindField::new(10_800.0, vec![6.0; nodes], vec![4.0; nodes]).unwrap();
        let between = earlier.toward(&later, 0.25);
        assert_eq!(between.at(10.0, 20.0), (3.0, -2.0));
        assert_eq!((between.time, between.run), (2_700.0, 0.0));
        assert_eq!(earlier.toward(&later, 2.0).at(0.0, 0.0), (6.0, 4.0));
        assert!(WindField::new(0.0, vec![0.0; 3], vec![0.0; 3]).is_err());
    }

    #[test]
    fn a_blend_is_kept_within_a_minute_and_the_later_hour_may_be_missing() {
        let nodes = LONGITUDES * LATITUDES;
        let mut wind = LiveWind::default();
        assert!(wind.field(0.0).is_none());
        wind.set_field(WindField::new(0.0, vec![1.0; nodes], vec![0.0; nodes]).unwrap());
        assert_eq!(wind.field(5_000.0).unwrap().at(0.0, 0.0), (1.0, 0.0));
        let later = WindField::new(10_800.0, vec![3.0; nodes], vec![0.0; nodes]).unwrap();
        wind.set_later(later);
        let half = wind.field(5_400.0).unwrap();
        assert_eq!(half.at(0.0, 0.0), (2.0, 0.0));
        assert!(Arc::ptr_eq(&half, &wind.field(5_420.0).unwrap()));
        assert!(!Arc::ptr_eq(&half, &wind.field(5_500.0).unwrap()));
    }

    #[test]
    fn the_wind_held_shows_until_another_height_is_in() {
        let nodes = LONGITUDES * LATITUDES;
        let mut wind = LiveWind::default();
        wind.set_field(WindField::new(0.0, vec![1.0; nodes], vec![0.0; nodes]).unwrap());
        wind.read_messages(WindHeight::Hpa250.messages());
        assert!(wind.has_field());
        for height in WindHeight::ALL {
            assert_eq!(WindHeight::from_code(height.code()), Some(height));
            assert_eq!(height.messages().len(), WindField::MESSAGES.len());
        }
        assert_eq!(WindHeight::from_code("moon"), None);
    }

    /// Every height's wind is in NOAA's files, faster aloft.
    #[tokio::test]
    #[ignore = "network: downloads NOAA GFS's wind at six heights"]
    async fn the_live_wind_decodes_at_every_height() {
        for height in WindHeight::ALL {
            let (field, _) = crate::gfs::download_messages::<WindField>(
                globecraft_core::math::now_unix(),
                None,
                height.messages(),
            )
            .await
            .unwrap_or_else(|error| panic!("{}: {error}", height.code()));
            let speeds = field
                .east
                .iter()
                .zip(&field.north)
                .map(|(e, n)| e.hypot(*n));
            println!(
                "WIND {} fastest {:.1} m/s",
                height.code(),
                speeds.fold(0.0, f32::max)
            );
        }
    }

    /// NOAA's bucket answers with the newest cycle's wind. Run with the Mac checks.
    #[tokio::test]
    #[ignore = "network: downloads NOAA GFS's 10 m wind"]
    async fn the_live_wind_decodes() {
        let (field, later) =
            crate::gfs::download::<WindField>(globecraft_core::math::now_unix(), None)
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
