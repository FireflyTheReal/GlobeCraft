//! The weather at the ground (`WTH-11`): NOAA GFS's temperature 2 m above the ground
//! and its pressure reduced to sea level (`gfs`), each one value per grid node.
use crate::gfs::{GfsField, LiveGfs, between_nodes, blend_nodes, check_nodes};

/// One forecast hour of one run of one quantity: a value per grid node.
#[derive(Clone, Debug, PartialEq)]
pub struct ScalarField {
    /// When it holds (seconds since 1970).
    pub time: f64,
    /// The run (cycle) it comes from.
    pub run: f64,
    values: Box<[f32]>,
}

impl ScalarField {
    /// A field of its own (tests and screenshots), row by row from 90° north, each
    /// from 0° east.
    pub fn new(time: f64, values: Vec<f32>) -> Result<Self, crate::Error> {
        Self::read("field", time, time, vec![values])
    }
    /// The value at a place, between the nodes around it.
    pub fn at(&self, lat: f64, lon: f64) -> f32 {
        between_nodes(&self.values, lat, lon)
    }
    /// The value at grid node (`row` from 90° north, `column` from 0° east).
    pub fn node(&self, row: usize, column: usize) -> f32 {
        self.values[row * crate::gfs::LONGITUDES + column]
    }
    fn read(
        name: &str,
        run: f64,
        time: f64,
        messages: Vec<Vec<f32>>,
    ) -> Result<Self, crate::Error> {
        check_nodes(name, &messages)?;
        let values = messages
            .into_iter()
            .next()
            .ok_or_else(|| crate::Error::msg(format!("a {name} field has one message")))?;
        Ok(Self {
            time,
            run,
            values: values.into_boxed_slice(),
        })
    }
    fn toward(&self, later: &Self, share: f64) -> Self {
        let share = share.clamp(0.0, 1.0);
        Self {
            time: self.time + (later.time - self.time) * share,
            run: self.run,
            values: blend_nodes(&self.values, &later.values, share as f32),
        }
    }
}

/// The air's temperature 2 m above the ground (kelvin).
#[derive(Clone, Debug, PartialEq)]
pub struct Temperature(pub ScalarField);

/// The air's pressure reduced to mean sea level (pascal).
#[derive(Clone, Debug, PartialEq)]
pub struct Pressure(pub ScalarField);

/// The rain, snow and hail falling at the ground as the model has it (kg/m²/s, a
/// millimetre of water per second).
#[derive(Clone, Debug, PartialEq)]
pub struct Precipitation(pub ScalarField);

/// The temperature for the app's time, kept while its layer is on.
pub type LiveTemperature = LiveGfs<Temperature>;
/// The pressure for the app's time, kept while its layer is on.
pub type LivePressure = LiveGfs<Pressure>;
/// The precipitation for the app's time, kept while its layer is on.
pub type LivePrecipitation = LiveGfs<Precipitation>;

macro_rules! scalar_quantity {
    ($quantity:ident, $message:literal, $name:literal, $loading:literal, $loaded:literal) => {
        impl GfsField for $quantity {
            const MESSAGES: &'static [&'static str] = &[$message];
            const NAME: &'static str = $name;
            const LOADING_KEY: &'static str = $loading;
            const LOADED_KEY: &'static str = $loaded;
            fn from_messages(
                run: f64,
                time: f64,
                messages: Vec<Vec<f32>>,
            ) -> Result<Self, crate::Error> {
                ScalarField::read($name, run, time, messages).map(Self)
            }
            fn time(&self) -> f64 {
                self.0.time
            }
            fn run(&self) -> f64 {
                self.0.run
            }
            fn toward(&self, later: &Self, share: f64) -> Self {
                Self(self.0.toward(&later.0, share))
            }
        }
    };
}

scalar_quantity!(
    Temperature,
    ":TMP:2 m above ground:",
    "temperature",
    "temperature-loading-status",
    "temperature-loaded-status"
);
scalar_quantity!(
    Precipitation,
    ":PRATE:surface:",
    "precipitation",
    "precipitation-loading-status",
    "precipitation-loaded-status"
);
scalar_quantity!(
    Pressure,
    ":PRMSL:mean sea level:",
    "pressure",
    "pressure-loading-status",
    "pressure-loaded-status"
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfs::{LATITUDES, LONGITUDES};

    #[test]
    fn a_field_blends_toward_the_later_hour() {
        let nodes = LONGITUDES * LATITUDES;
        let earlier = Temperature(ScalarField::new(0.0, vec![270.0; nodes]).unwrap());
        let later = Temperature(ScalarField::new(10_800.0, vec![280.0; nodes]).unwrap());
        let between = earlier.toward(&later, 0.25);
        assert_eq!(between.0.at(10.0, 20.0), 272.5);
        assert_eq!((between.time(), between.run()), (2_700.0, 0.0));
        assert_eq!(between.0.node(0, 0), 272.5);
        assert!(ScalarField::new(0.0, vec![0.0; 3]).is_err());
    }

    /// NOAA's bucket answers with the newest cycle's temperature and pressure. Run
    /// with the Mac checks.
    #[tokio::test]
    #[ignore = "network: downloads NOAA GFS's temperature and pressure"]
    async fn the_live_fields_decode() {
        let now = globecraft_core::math::now_unix();
        let (temperature, _) = crate::gfs::download::<Temperature>(now, None)
            .await
            .expect("GFS temperature");
        let (pressure, _) = crate::gfs::download::<Pressure>(now, None)
            .await
            .expect("GFS pressure");
        let range = |field: &ScalarField| {
            field
                .values
                .iter()
                .fold((f32::MAX, f32::MIN), |(low, high), &v| {
                    (low.min(v), high.max(v))
                })
        };
        let (cold, hot) = range(&temperature.0);
        let (low, high) = range(&pressure.0);
        println!("TEMPERATURE {cold:.1}–{hot:.1} K, PRESSURE {low:.0}–{high:.0} Pa");
        assert!((180.0..260.0).contains(&cold) && (290.0..340.0).contains(&hot));
        assert!((90_000.0..100_500.0).contains(&low) && (102_000.0..108_000.0).contains(&high));
    }
}
