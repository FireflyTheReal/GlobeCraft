//! Globe geometry, camera operations, language selection, and placemark values.
//! No network, filesystem, windowing, or widget dependencies.
#![forbid(unsafe_code)]
pub mod aeroplane;
pub mod bank;
pub mod body;
pub mod camera;
pub mod celestial;
pub mod commands;
pub mod compass;
pub mod controller;
pub mod coordinates;
pub mod earth_model;
pub mod earth_turn;
pub mod ecef;
pub mod eclipses;
pub mod flight;
pub mod fov;
pub mod held;
pub mod language;
pub mod layers;
mod localization;
pub mod math;
pub mod numbers;
pub mod orbit;
pub mod orbits;
pub mod placemark;
pub mod planets;
pub mod polar;
pub mod profile;
pub mod rings;
pub mod ruler;
pub mod sunset;
#[cfg(test)]
mod test_inputs;
pub mod time;
pub mod tour;
pub mod units;
pub mod view_link;
pub mod volume;
pub mod web_address;
pub mod world_facts;

/// Mean Earth radius used by the globe model, in kilometers.
pub const EARTH_RADIUS_KM: f64 = 6371.0088;
pub const METERS_PER_KM: f64 = 1000.0;
pub const EARTH_RADIUS_M: f64 = EARTH_RADIUS_KM * METERS_PER_KM;
/// A degree of a great circle on the mean sphere (111.195 km). Each module had its own,
/// 111.32 or 111.195, and its own radius (audit 2026-12-01).
pub const KM_PER_DEGREE: f64 = EARTH_RADIUS_KM * std::f64::consts::PI / 180.0;
pub const METERS_PER_DEGREE: f64 = KM_PER_DEGREE * METERS_PER_KM;
/// Tangent of half the 45-degree vertical field of view: tan(22.5 degrees).
pub const VERTICAL_FOV_HALF_TAN: f64 = 0.414_213_562_373_095_1;
/// Close enough to stand among the buildings (150 m until 2026-11-16).
pub const MIN_CAMERA_ALTITUDE_KM: f64 = 0.03;
/// Far enough to see the navigation satellites (about 20,000 km up) all round the globe.
pub const MAX_CAMERA_ALTITUDE_KM: f64 = 50_000.0;
/// Approximation used for screen/grid distances; keep separate from search's 111.2 km/degree.
pub const METERS_PER_LATITUDE_DEGREE: f64 = 111_195.0;
/// Stop short of the poles so camera orientation remains well-defined.
pub const MAX_CAMERA_LATITUDE_DEG: f64 = 89.9;
