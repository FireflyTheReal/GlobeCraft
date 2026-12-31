//! Map services and persistence. Background loaders report values to the desktop app.
#![forbid(unsafe_code)]
pub mod addresses;
pub mod air_quality;
pub mod aircraft;
pub mod airports;
pub mod antarctic_claims;
pub mod aurora;
pub mod base64;
pub mod boundaries;
mod bounded;
pub mod building_models;
pub mod buildings;
mod cpu;
pub mod cyclones;
pub mod deep_sky;
pub mod download_stats;
pub mod encyclopedia;
mod error;
mod features;
mod ffmpeg;
pub mod files;
#[cfg(feature = "fuzzing")]
pub mod fuzzing;
pub mod gfs;
pub mod google_earth;
mod http;
mod json_fields;
pub mod keys;
pub mod kml;
pub mod light_pollution;
pub mod lightning;
pub mod links;
pub mod live;
pub mod live_maps;
mod map_data;
pub mod map_names;
pub mod marine_names;
pub mod model_http;
mod mvt;
pub mod network;
pub mod night_sky;
mod paths;
pub mod place_models;
pub mod planet;
mod pmtiles;
pub mod poi;
pub mod point_clouds;
#[cfg(feature = "profiling")]
pub mod profiling;
pub mod roads;
pub mod run_log;
pub mod runtime;
pub mod satellites;
pub mod search;
pub mod secret_store;
pub mod settings;
pub mod shapes;
pub mod sky;
pub mod small_bodies;
pub mod solar;
pub mod street_photos;
pub mod summits;
pub mod surface_weather;
#[cfg(test)]
mod test_inputs;
mod tile_grid;
pub mod tiles;
pub mod timezones;
pub mod tour_frames;
pub mod traffic;
pub mod transport;
pub mod trees;
pub mod updater;
pub mod user_data;
pub mod vector_tiles;
pub mod vessels;
pub mod view_query;
pub mod wayback;
pub mod webcams;
pub mod wind;
pub mod world_names;
pub use error::Error;
pub use paths::{
    gpu_start_marker, isolate_unless_named, migrate_cache, migrate_config, migrate_legacy_data,
    remove_retired_caches, use_app_dir,
};
pub use view_query::ViewQuery;
