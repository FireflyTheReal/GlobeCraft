//! The desktop's data layers on the phone: the live feeds (satellites, ships, storms,
//! lightning, airports, webcams, air quality, the aurora) and the whole Data Sources
//! library (web maps and point/line layers from `user_data::presets`). Each is one
//! switch in a catalogue the hosts list as they are; markers, lines and pictures on
//! the ground come out as plain data for the hosts to draw.

use crate::scene::ZoneLines;
use globecraft_core::{camera::Cam, language::Lang};
use globecraft_data::{
    air_quality::LiveAirQuality,
    airports::{AirportKind, LiveAirports},
    aurora::LiveAurora,
    cyclones::LiveCyclones,
    lightning::LiveLightning,
    runtime::ServiceRuntime,
    satellites::{LiveSatellites, Satellite},
    surface_weather::{
        LivePrecipitation, LivePressure, LiveTemperature, Precipitation, Pressure, Temperature,
    },
    user_data::{
        FeatureSet, RasterSnapshot, RasterTiles, UserSource, VectorLayer,
        presets::{Category, PRESETS, Preset},
    },
    vessels::{LiveVessels, Vessel},
    webcams::{LiveWebcams, WebcamQuery, WebcamSource},
};
use globecraft_render::screen_raster::{RasterData, Sample};
use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

/// A point to draw: where, how and what a tap on it shows.
pub(crate) struct Mark {
    pub(crate) lat: f64,
    pub(crate) lon: f64,
    pub(crate) colour: [u8; 3],
    /// Radius, points.
    pub(crate) size: f32,
    pub(crate) label: Option<String>,
    /// What a tap shows: a title, lines, and a web address to open.
    pub(crate) info: Info,
}

#[derive(Clone, Default)]
pub(crate) struct Info {
    pub(crate) title: String,
    pub(crate) lines: Vec<String>,
    pub(crate) url: Option<String>,
    /// What Follow rides with (`sat:<norad>`), and the satellite whose passes can be
    /// asked for.
    pub(crate) follow: Option<String>,
    pub(crate) norad: Option<String>,
    /// An airport's code: its board of flights can be asked for.
    pub(crate) board: Option<String>,
    /// A ship's MMSI: it can be selected, and then has a card of its own.
    pub(crate) ship: Option<String>,
    /// A street-level photo's id: street view opens at it.
    pub(crate) photo: Option<String>,
}

/// A line on the ground.
pub(crate) struct Path {
    pub(crate) points: Vec<(f64, f64)>,
    pub(crate) colour: [u8; 3],
    /// Width, points.
    pub(crate) width: f32,
    pub(crate) dashed: bool,
}

/// The weather fields' strengths over the ground (the desktop's).
const TEMPERATURE_ALPHA: f32 = 0.5;
const PRESSURE_ALPHA: f32 = 0.45;
const PRECIPITATION_ALPHA: f32 = 1.0;
/// Sea names shown: at least this share of the camera's altitude across, at most so many.
const MARINE_MIN_SHARE: f64 = 0.05;
const MAX_MARINE_NAMES: usize = 300;
/// Passes listed at most.
const MAX_PASSES: usize = 5;
/// Points of one layer drawn at most (the biggest values first).
const MAX_POINTS_PER_LAYER: usize = 2_000;
/// Satellites, ships and lightning drawn at most.
const MAX_LIVE_POINTS: usize = 3_000;
const MAX_SHIPS: usize = 3_000;
/// Airports show below this altitude (large ones below the second).
const AIRPORTS_SMALL_KM: f64 = 300.0;
const AIRPORTS_LARGE_KM: f64 = 3_000.0;

/// The satellites loaded, and those drawn of them.
type LoadedAndDrawn = (Arc<[Satellite]>, Arc<[Satellite]>);

/// The live feeds and library layers, and which are on.
#[derive(Default)]
pub(crate) struct Extras {
    /// A road is being chosen for street view: those with photos show.
    choosing_street: bool,
    pub(crate) on: BTreeSet<String>,
    pub(crate) satellites: LiveSatellites,
    pub(crate) vessels: LiveVessels,
    /// The ship picked on the globe (`ships`).
    pub(crate) ship: globecraft_data::vessels::voyage::ShipSelection,
    cyclones: LiveCyclones,
    lightning: LiveLightning,
    airports: LiveAirports,
    webcams: LiveWebcams,
    air_quality: LiveAirQuality,
    aurora: LiveAurora,
    temperature: LiveTemperature,
    pressure: LivePressure,
    precipitation: LivePrecipitation,
    wind: globecraft_data::wind::LiveWind,
    /// TomTom's congestion, with the user's key (desktop D10).
    traffic: globecraft_data::traffic::LiveTraffic,
    /// The weather fields of the app's time, taken at the last update.
    fields: Fields,
    library: HashMap<&'static str, Stream>,
    vectors: crate::vectors::Vectors,
    marine: globecraft_data::marine_names::LiveMarineNames,
    /// Time zones: their outlines while the layer shows, and the local time of a
    /// picked place (loaded at the first pick).
    time_zones: globecraft_data::timezones::LiveTimeZones,
    zones_wanted: bool,
    /// What is drawn of the zones and the satellites, made once from what is loaded.
    zones_drawn: Option<(Arc<globecraft_data::timezones::TimeZones>, Arc<ZoneLines>)>,
    satellites_drawn: Option<LoadedAndDrawn>,
}

#[derive(Default)]
struct Fields {
    temperature: Option<Arc<Temperature>>,
    pressure: Option<Arc<Pressure>>,
    precipitation: Option<Arc<Precipitation>>,
}

enum Stream {
    Raster {
        tiles: Box<RasterTiles>,
        snapshot: Option<Arc<RasterSnapshot>>,
    },
    Vector(VectorLayer),
}

/// The built-in live layers: id, label key (the desktop's), group.
const LIVE: [(&str, &str, &str); 24] = [
    ("traffic", "layers-traffic-toggle", "live"),
    ("wind", "layers-wind-toggle", "weather"),
    ("marine", "layers-sea-names-toggle", "map"),
    ("time_zones", "layers-timezones-toggle", "map"),
    ("roads", "layers-roads-toggle", "map"),
    ("transport", "layers-railways-toggle", "map"),
    ("poi", "layers-poi-toggle", "map"),
    ("peaks", "layers-peaks-toggle", "map"),
    ("waters", "layers-waters-toggle", "map"),
    ("parks", "layers-parks-toggle", "map"),
    ("photos", "layers-street-photos-toggle", "map"),
    ("commons", "layers-commons-photos-toggle", "map"),
    ("temperature", "layers-temperature-toggle", "weather"),
    ("pressure", "layers-pressure-toggle", "weather"),
    ("precipitation", "layers-precipitation-toggle", "weather"),
    ("satellites", "layers-satellites-toggle", "live"),
    ("ships", "layers-vessels-toggle", "live"),
    ("cyclones", "layers-cyclones-toggle", "hazards"),
    ("lightning", "layers-lightning-toggle", "hazards"),
    ("air_quality", "layers-air-quality-toggle", "hazards"),
    ("airports", "layers-airports-toggle", "live"),
    ("webcams", "layers-webcams-toggle", "live"),
    ("aurora", "layers-aurora-toggle", "sky"),
    ("glint", "layer-sun-glint", "sky"),
];

impl Extras {
    /// The street-level photos their layer has loaded.
    pub(crate) fn photos(&self) -> Vec<globecraft_data::street_photos::Photo> {
        self.vectors.photos()
    }

    /// Shows the roads with photos, whether or not their layer is on, or no longer.
    pub(crate) fn choose_street(&mut self, on: bool) {
        self.choosing_street = on;
        // What is drawn before the next update has them, or has not, already.
        let photos = on || self.is_on("photos");
        self.vectors.show_photos(photos);
    }

    /// Which photos are wanted.
    pub(crate) fn filter_photos(
        &mut self,
        filter: globecraft_data::street_photos::filter::PhotoFilter,
    ) {
        self.vectors.filter_photos(filter);
    }

    /// The roads with photos that show.
    pub(crate) fn roads_with_photos(
        &self,
    ) -> Vec<globecraft_data::street_photos::coverage::CoverageLine> {
        self.vectors.roads_with_photos()
    }

    pub(crate) fn is_on(&self, id: &str) -> bool {
        self.on.contains(id)
    }

    /// The catalogue: `[{"id","name","group","on","help"?}]`, live layers first, then
    /// the library by category. Names in `lang`, the desktop's own words.
    pub(crate) fn catalogue(&self, lang: Lang) -> serde_json::Value {
        let traffic_key = globecraft_data::keys::get(globecraft_data::keys::TOMTOM).is_some();
        let mut list: Vec<serde_json::Value> = LIVE
            .iter()
            .filter(|(id, _, _)| *id != "traffic" || traffic_key)
            .map(|(id, key, group)| {
                serde_json::json!({
                    "id": id, "name": text_or(lang, key, if *id == "glint" { "Sun glint on water" } else { id }),
                    "group": group,
                    "on": self.is_on(id),
                })
            })
            .collect();
        for preset in library() {
            let id = format!("lib:{}", preset.code);
            list.push(serde_json::json!({
                "id": id,
                "name": text_or(lang, preset.name_key, preset.code),
                "help": text_or(lang, preset.help_key, ""),
                "group": match preset.category {
                    Category::Ocean => "ocean",
                    Category::Earth => "earth",
                    Category::Hazards => "hazards",
                },
                "on": self.is_on(&id),
                "key": preset.key,
            }));
        }
        serde_json::Value::Array(list)
    }

    pub(crate) fn set(&mut self, id: &str, on: bool) -> bool {
        let known = LIVE.iter().any(|(live, ..)| *live == id)
            || id
                .strip_prefix("lib:")
                .is_some_and(|code| library().any(|p| p.code == code));
        if !known {
            return false;
        }
        if on {
            self.on.insert(id.to_owned());
        } else {
            self.on.remove(id);
            if let Some(code) = id.strip_prefix("lib:") {
                self.library.remove(code);
            }
        }
        true
    }

    /// Starts the downloads due for what is on; `metered` keeps the large ones (ships)
    /// waiting for Wi-Fi.
    pub(crate) fn update(
        &mut self,
        runtime: &ServiceRuntime,
        cam: &Cam,
        unix: f64,
        date: &str,
        metered: bool,
    ) {
        let (temperature, pressure, precipitation) = (
            self.on.contains("temperature"),
            self.on.contains("pressure"),
            self.on.contains("precipitation"),
        );
        self.temperature.update(runtime, temperature, unix, || {});
        self.pressure.update(runtime, pressure, unix, || {});
        self.precipitation
            .update(runtime, precipitation, unix, || {});
        self.wind
            .update(runtime, self.on.contains("wind"), unix, || {});
        self.fields = Fields {
            temperature: temperature.then(|| self.temperature.field(unix)).flatten(),
            pressure: pressure.then(|| self.pressure.field(unix)).flatten(),
            precipitation: precipitation
                .then(|| self.precipitation.field(unix))
                .flatten(),
        };
        let on = |id: &str| self.on.contains(id);
        let (sats, ships, storms, flashes) = (
            on("satellites"),
            on("ships") && !metered,
            on("cyclones"),
            on("lightning"),
        );
        let (airports, cams, air, aurora) = (
            on("airports") && cam.alt < AIRPORTS_LARGE_KM,
            on("webcams"),
            on("air_quality"),
            on("aurora"),
        );
        self.satellites.update(runtime, sats, || {});
        self.vessels.update(
            runtime,
            ships,
            globecraft_data::ViewQuery::from(*cam),
            || {},
        );
        self.cyclones.update(runtime, storms, || {});
        self.lightning.update(runtime, flashes, || {});
        self.airports.update(runtime, airports, || {});
        self.air_quality.update(runtime, air, || {});
        self.aurora.update(runtime, aurora, || {});
        let view = globecraft_data::ViewQuery::from(*cam);
        let key = globecraft_data::keys::get(globecraft_data::keys::TOMTOM).unwrap_or_default();
        self.traffic.update(
            runtime,
            globecraft_data::traffic::TrafficQuery {
                enabled: self.on.contains("traffic") && !metered,
                key: &key,
                view,
            },
            || {},
        );
        let shown = crate::vectors::Shown {
            roads: self.on.contains("roads"),
            transport: self.on.contains("transport"),
            poi: self.on.contains("poi"),
            peaks: self.on.contains("peaks"),
            waters: self.on.contains("waters"),
            parks: self.on.contains("parks"),
            photos: self.choosing_street || self.on.contains("photos"),
            commons: self.on.contains("commons"),
        };
        self.vectors.update(runtime, shown, view);
        self.marine
            .update(runtime, self.on.contains("marine"), || {});
        self.time_zones.update(
            runtime,
            self.zones_wanted || self.on.contains("time_zones"),
            || {},
        );
        self.webcams.update(
            runtime,
            WebcamQuery {
                enabled: cams,
                source_on: &|source| {
                    source != WebcamSource::Windy
                        || globecraft_data::keys::get(globecraft_data::keys::WINDY).is_some()
                },
                view,
            },
            || {},
        );
        for preset in library() {
            if !self.on.contains(&format!("lib:{}", preset.code)) {
                continue;
            }
            let stream = self
                .library
                .entry(preset.code)
                .or_insert_with(|| match preset.source() {
                    UserSource::Tiles {
                        template,
                        min_zoom,
                        max_zoom,
                        tile_px,
                    } => Stream::Raster {
                        tiles: Box::new(RasterTiles::new(&template, min_zoom, max_zoom, tile_px)),
                        snapshot: None,
                    },
                    UserSource::Features {
                        location,
                        format,
                        refresh_minutes,
                        value_field,
                    } => Stream::Vector(VectorLayer::new(
                        &location,
                        format,
                        refresh_minutes,
                        value_field.as_deref(),
                    )),
                });
            match stream {
                Stream::Raster { tiles, snapshot } => {
                    tiles.set_date(date.to_owned());
                    *snapshot = tiles.update(runtime, view, || {});
                }
                Stream::Vector(vector) => vector.update(runtime, || {}),
            }
        }
    }

    /// The library's web maps on, bottom to top, with their opacity.
    pub(crate) fn rasters(&self) -> Vec<(Arc<RasterSnapshot>, f32)> {
        library()
            .filter_map(|preset| match self.library.get(preset.code)? {
                Stream::Raster {
                    snapshot: Some(snapshot),
                    ..
                } if !snapshot.is_empty() => Some((snapshot.clone(), preset.opacity)),
                _ => None,
            })
            .collect()
    }

    /// TomTom's congestion tiles while the layer shows and they are fresh.
    fn traffic(&self) -> Option<Arc<globecraft_data::traffic::TrafficTiles>> {
        self.is_on("traffic")
            .then(|| self.traffic.shared_tiles())
            .flatten()
    }

    /// The weather fields on, as pictures on the ground (the desktop's colours and
    /// strengths), bottom to top; TomTom's congestion over them.
    pub(crate) fn weather(&self) -> Vec<(RasterData, Sample)> {
        use globecraft_render::surface_weather::{
            ZERO_CELSIUS_K, field_sample, opaque, precipitation_colour, pressure_colour,
            temperature_colour,
        };
        let mut out = Vec::new();
        if let Some(field) = &self.fields.temperature {
            out.push((
                RasterData::default().hold(field.clone()),
                field_sample(
                    field.clone(),
                    |field| &field.0,
                    |kelvin| opaque(temperature_colour(kelvin - ZERO_CELSIUS_K)),
                    TEMPERATURE_ALPHA,
                ),
            ));
        }
        if let Some(field) = &self.fields.pressure {
            out.push((
                RasterData::default().hold(field.clone()),
                field_sample(
                    field.clone(),
                    |field| &field.0,
                    |pa| opaque(pressure_colour(pa)),
                    PRESSURE_ALPHA,
                ),
            ));
        }
        if let Some(field) = &self.fields.precipitation {
            out.push((
                RasterData::default().hold(field.clone()),
                field_sample(
                    field.clone(),
                    |field| &field.0,
                    precipitation_colour,
                    PRECIPITATION_ALPHA,
                ),
            ));
        }
        if let Some(tiles) = self.traffic() {
            let sampled = tiles.clone();
            let sample: Sample = Arc::new(move |lat, lon, pixel: &mut [u8]| {
                if let Some(colour) = sampled.sample(lat, lon) {
                    pixel.copy_from_slice(&colour);
                }
            });
            out.push((RasterData::default().hold(tiles), sample));
        }
        out
    }

    /// Changes when something drawn into the frame changed (the library's web maps,
    /// the weather, the aurora): a new frame is then asked for.
    pub(crate) fn frame_revision(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        for (snapshot, _) in self.rasters() {
            Arc::as_ptr(&snapshot).hash(&mut hash);
        }
        self.fields
            .temperature
            .as_ref()
            .map(Arc::as_ptr)
            .hash(&mut hash);
        self.fields
            .pressure
            .as_ref()
            .map(Arc::as_ptr)
            .hash(&mut hash);
        self.fields
            .precipitation
            .as_ref()
            .map(Arc::as_ptr)
            .hash(&mut hash);
        self.aurora().as_ref().map(Arc::as_ptr).hash(&mut hash);
        self.traffic().as_ref().map(Arc::as_ptr).hash(&mut hash);
        hash.finish()
    }

    /// The local time at (`lat`, `lon`) at `unix` (`14:05 UTC+1 CET · Europe/Berlin`),
    /// once the zones are loaded; asking starts their download.
    pub(crate) fn local_time(&mut self, lat: f64, lon: f64, unix: f64) -> Option<String> {
        self.zones_wanted = true;
        let zones = self.time_zones.zones()?;
        let zone = zones.zone_at(lat, lon)?;
        let time = zone.local_time(unix)?;
        let abbreviation = time
            .abbreviation
            .map(|a| format!(" {a}"))
            .unwrap_or_default();
        Some(format!(
            "{} {}{abbreviation} · {}",
            time.time, time.offset, zone.tzid
        ))
    }

    pub(crate) fn satellite(&self, norad: &str) -> Option<&Satellite> {
        let sats = self
            .is_on("satellites")
            .then(|| self.satellites.snapshot())?;
        sats.iter().find(|sat| sat.norad == norad)
    }

    /// Where the satellite `norad` is over the ground at `unix`.
    pub(crate) fn satellite_position(&self, norad: &str, unix: f64) -> Option<(f64, f64)> {
        self.satellites
            .snapshot()
            .iter()
            .find(|sat| sat.norad == norad)?
            .ground_position(unix)
    }

    /// The next passes of the satellite `norad` over (`lat`, `lon`), as JSON.
    pub(crate) fn passes(&self, norad: &str, lat: f64, lon: f64, now: f64) -> Option<String> {
        let sat = self
            .satellites
            .snapshot()
            .iter()
            .find(|sat| sat.norad == norad)?;
        let passes: Vec<_> = sat
            .passes(lat, lon, now, MAX_PASSES)
            .iter()
            .map(|pass| {
                serde_json::json!({
                    "rise": pass.rise_unix, "peak": pass.peak_unix, "set": pass.set_unix,
                    "peak_deg": pass.peak_deg, "visible": pass.visible,
                })
            })
            .collect();
        Some(serde_json::json!({ "name": sat.name, "passes": passes }).to_string())
    }

    /// The aurora forecast while its layer is on.
    pub(crate) fn aurora(&self) -> Option<Arc<globecraft_data::aurora::AuroraGrid>> {
        self.is_on("aurora").then(|| self.aurora.grid()).flatten()
    }

    /// Every point to draw now (the app's time `unix` for satellites and storms).
    pub(crate) fn marks(&self, cam: &Cam, unix: f64, now: f64, lang: Lang) -> Vec<Mark> {
        let mut marks = Vec::new();
        if self.is_on("cyclones")
            && let Some(storms) = self.cyclones.storms()
        {
            for storm in &storms.storms {
                let Some(at) = storm.at(unix) else {
                    continue;
                };
                let category = globecraft_data::cyclones::category(at.wind_kmh);
                marks.push(Mark {
                    lat: at.lat,
                    lon: at.lon,
                    colour: storm_colour(category),
                    size: 7.0,
                    label: Some(storm.name.clone()),
                    info: Info {
                        title: storm.name.clone(),
                        lines: vec![format!("{:.0} km/h", at.wind_kmh)],
                        url: Some("https://www.gdacs.org/".to_owned()),
                        ..Info::default()
                    },
                });
            }
        }
        if self.is_on("lightning")
            && let Some(flashes) = self.lightning.flashes()
        {
            for flash in flashes.flashes.iter().rev().take(MAX_LIVE_POINTS) {
                let age = (now - flash.unix).max(0.0);
                marks.push(Mark {
                    lat: f64::from(flash.lat),
                    lon: f64::from(flash.lon),
                    colour: if age < 60.0 {
                        [255, 255, 255]
                    } else {
                        [255, 80, 60]
                    },
                    size: 2.0,
                    label: None,
                    info: Info {
                        title: lang.text("layers-lightning-toggle").to_owned(),
                        lines: vec![format!("{:.0} s", age)],
                        url: None,
                        ..Info::default()
                    },
                });
            }
        }
        if self.is_on("airports")
            && cam.alt < AIRPORTS_LARGE_KM
            && let Some(airports) = self.airports.airports()
        {
            for airport in airports.iter() {
                let shown = match airport.kind {
                    AirportKind::Large => true,
                    AirportKind::Medium => cam.alt < AIRPORTS_SMALL_KM * 3.0,
                    AirportKind::Small => cam.alt < AIRPORTS_SMALL_KM / 3.0,
                };
                if !shown || !near(cam, airport.lat, airport.lon) {
                    continue;
                }
                marks.push(Mark {
                    lat: airport.lat,
                    lon: airport.lon,
                    colour: [200, 200, 210],
                    size: if airport.kind == AirportKind::Large {
                        4.0
                    } else {
                        3.0
                    },
                    label: (airport.kind != AirportKind::Small).then(|| airport.code().to_owned()),
                    info: Info {
                        title: airport.name.to_string(),
                        lines: vec![format!("{} · {}", airport.code(), airport.municipality)],
                        url: None,
                        board: (airport.kind != AirportKind::Small)
                            .then(|| airport.code().to_owned()),
                        ..Info::default()
                    },
                });
            }
        }
        if self.is_on("webcams") {
            for camera in self.webcams.shared_snapshot().iter() {
                if !near(cam, camera.lat, camera.lon) {
                    continue;
                }
                marks.push(Mark {
                    lat: camera.lat,
                    lon: camera.lon,
                    colour: [255, 140, 0],
                    size: 3.5,
                    label: None,
                    info: Info {
                        title: camera.name.to_string(),
                        lines: Vec::new(),
                        url: camera
                            .views
                            .first()
                            .map(|view| view.to_string())
                            .or_else(|| camera.page.as_ref().map(|page| page.to_string())),
                        ..Info::default()
                    },
                });
            }
        }
        if self.is_on("air_quality")
            && let Some(readings) = self.air_quality.readings()
        {
            for reading in readings.readings.iter().take(MAX_LIVE_POINTS) {
                marks.push(Mark {
                    lat: reading.lat,
                    lon: reading.lon,
                    colour: pm25_colour(reading.ug_m3),
                    size: 3.0,
                    label: None,
                    info: Info {
                        title: "PM2.5".to_owned(),
                        lines: vec![format!("{:.0} µg/m³", reading.ug_m3)],
                        url: None,
                        ..Info::default()
                    },
                });
            }
        }
        for preset in library() {
            let Some(Stream::Vector(vector)) = self.library.get(preset.code) else {
                continue;
            };
            let Some((features, _)) = vector.features() else {
                continue;
            };
            marks.extend(feature_marks(&features, preset));
        }
        marks.extend(self.vectors.marks());
        if self.is_on("marine")
            && let Some(names) = self.marine.names()
        {
            // Names the size of a good part of the view, largest first.
            let smallest_km = cam.alt * MARINE_MIN_SHARE;
            for name in names
                .names
                .iter()
                .filter(|n| n.size_km >= smallest_km)
                .take(MAX_MARINE_NAMES)
            {
                if !near(cam, name.lat, name.lon) {
                    continue;
                }
                marks.push(Mark {
                    lat: name.lat,
                    lon: name.lon,
                    colour: [140, 200, 255],
                    size: 0.0,
                    label: Some(name.name.clone()),
                    info: Info {
                        title: name.name.clone(),
                        ..Info::default()
                    },
                });
            }
        }
        marks
    }

    /// Every line to draw: storms' tracks, the library's lines.
    pub(crate) fn paths(&self, unix: f64) -> Vec<Path> {
        let mut paths = self.vectors.paths();
        if self.is_on("cyclones")
            && let Some(storms) = self.cyclones.storms()
        {
            for storm in &storms.storms {
                let colour = storm.at(unix).map_or([255, 255, 255], |at| {
                    storm_colour(globecraft_data::cyclones::category(at.wind_kmh))
                });
                let (seen, ahead): (Vec<_>, Vec<_>) = storm.track.iter().partition(|p| !p.forecast);
                let line = |points: Vec<&globecraft_data::cyclones::TrackPoint>, dashed| Path {
                    points: points.iter().map(|p| (p.lat, p.lon)).collect(),
                    colour,
                    width: 2.0,
                    dashed,
                };
                paths.push(line(seen, false));
                paths.push(line(ahead, true));
                for ring in &storm.cone {
                    paths.push(Path {
                        points: ring.clone(),
                        colour: [255, 255, 255],
                        width: 1.0,
                        dashed: true,
                    });
                }
            }
        }
        for preset in library() {
            let Some(Stream::Vector(vector)) = self.library.get(preset.code) else {
                continue;
            };
            let Some((features, _)) = vector.features() else {
                continue;
            };
            let colour = hex_colour(preset.color);
            for line in &features.lines {
                paths.push(Path {
                    points: line.clone(),
                    colour,
                    width: 1.5,
                    dashed: false,
                });
            }
        }
        paths
    }

    /// The credits of what is on, one per line.
    pub(crate) fn credits(&self, lang: Lang) -> Vec<String> {
        let mut lines = Vec::new();
        let live_credit = [
            ("satellites", "Orbits: CelesTrak"),
            ("ships", "Ships: AIS"),
            ("cyclones", "Storms: GDACS"),
            ("lightning", "Lightning: NOAA GOES GLM"),
            ("air_quality", "Air quality: OpenAQ"),
            ("airports", "Airports: OurAirports"),
            ("aurora", "Aurora: NOAA SWPC"),
            ("temperature", "Weather: NOAA GFS"),
            ("pressure", "Weather: NOAA GFS"),
            ("precipitation", "Weather: NOAA GFS"),
            ("roads", "© OpenStreetMap contributors"),
            ("transport", "© OpenStreetMap contributors"),
            ("poi", "© OpenStreetMap contributors"),
            ("peaks", "© OpenStreetMap contributors"),
            ("waters", "© OpenStreetMap contributors"),
            ("parks", "© OpenStreetMap contributors"),
            (
                "photos",
                "Photos: Panoramax (CC BY-SA), Mapillary; roads © OpenStreetMap contributors",
            ),
            ("commons", "Photos: Wikimedia Commons"),
            ("marine", "Sea names: Marine Regions"),
            ("wind", "Wind: NOAA GFS"),
            ("time_zones", "Time zones: timezone-boundary-builder"),
        ];
        for (id, credit) in live_credit {
            if self.is_on(id) || self.choosing_street && id == "photos" {
                lines.push(credit.to_owned());
            }
        }
        if self.is_on("webcams") {
            lines.push(lang.text("layers-webcams-toggle").to_owned());
        }
        for preset in library() {
            if self.is_on(&format!("lib:{}", preset.code)) {
                lines.push(preset.attribution.to_owned());
            }
        }
        let mut seen = BTreeSet::new();
        lines.retain(|line| seen.insert(line.clone()));
        lines
    }

    /// Whether anything on moves or loads by itself (the hosts look again on a timer).
    /// The airports' list, once loaded.
    pub(crate) fn airports(&self) -> Option<Arc<globecraft_data::airports::Airports>> {
        self.airports.airports()
    }

    /// The wind at `unix` while its layer shows and it has arrived.
    pub(crate) fn wind(&mut self, unix: f64) -> Option<Arc<globecraft_data::wind::WindField>> {
        if !self.on.contains("wind") {
            return None;
        }
        self.wind.field(unix)
    }

    pub(crate) fn ships_loading(&self) -> bool {
        self.is_on("ships") && self.vessels.loading()
    }

    pub(crate) fn live(&self) -> bool {
        self.choosing_street || !self.on.is_empty()
    }

    /// Whether ships or satellites show, which move on by themselves, or a road is being
    /// chosen, whose lines come in bit by bit.
    pub(crate) fn craft(&self) -> bool {
        self.choosing_street || self.is_on("ships") || self.is_on("satellites")
    }
}

/// The library's entries the phone offers: all but those whose key it has not got.
fn library() -> impl Iterator<Item = &'static Preset> {
    PRESETS.iter().filter(|preset| {
        preset
            .key
            .is_none_or(|key| globecraft_data::keys::get(key).is_some())
    })
}

/// The desktop's words for `key`, or `fallback` when the catalogue has none.
fn text_or(lang: Lang, key: &str, fallback: &str) -> String {
    let text = lang.text(key);
    if text == key || text.is_empty() {
        fallback.to_owned()
    } else {
        text.to_owned()
    }
}

/// Whether a place is near enough to the view to be worth drawing (within about
/// three view widths): cheap culling before projection.
fn near(cam: &Cam, lat: f64, lon: f64) -> bool {
    let reach_km = (cam.alt * 3.0).max(50.0);
    globecraft_core::math::haversine_km((cam.lat, cam.lon), (lat, lon)) < reach_km
}

/// A storm's colour by its Saffir-Simpson category (−1 depression, 0 storm).
fn storm_colour(category: i8) -> [u8; 3] {
    match category {
        i8::MIN..=-1 => [94, 186, 255],
        0 => [0, 250, 244],
        1 => [255, 255, 204],
        2 => [255, 231, 117],
        3 => [255, 193, 64],
        4 => [255, 143, 32],
        _ => [255, 96, 96],
    }
}

/// PM2.5 in the EPA's colours.
fn pm25_colour(ug_m3: f32) -> [u8; 3] {
    match ug_m3 {
        v if v < 9.0 => [0, 228, 0],
        v if v < 35.4 => [255, 255, 0],
        v if v < 55.4 => [255, 126, 0],
        v if v < 125.4 => [255, 0, 0],
        v if v < 225.4 => [143, 63, 151],
        _ => [126, 0, 35],
    }
}

fn hex_colour(hex: &str) -> [u8; 3] {
    let hex = hex.trim_start_matches('#');
    let channel = |i: usize| {
        hex.get(i..i + 2)
            .and_then(|c| u8::from_str_radix(c, 16).ok())
    };
    match (channel(0), channel(2), channel(4)) {
        (Some(r), Some(g), Some(b)) => [r, g, b],
        _ => [255, 176, 0],
    }
}

/// A library layer's points: sized by their value, the biggest first.
fn feature_marks(features: &FeatureSet, preset: &Preset) -> Vec<Mark> {
    let colour = hex_colour(preset.color);
    let (low, high) = features.value_range.unwrap_or((0.0, 1.0));
    let mut points: Vec<_> = features.points.iter().collect();
    points.sort_by(|a, b| b.value.unwrap_or(0.0).total_cmp(&a.value.unwrap_or(0.0)));
    points
        .into_iter()
        .take(MAX_POINTS_PER_LAYER)
        .map(|point| {
            let share = point.value.map_or(0.3, |v| {
                ((v - low) / (high - low).max(f64::EPSILON)).clamp(0.0, 1.0)
            });
            let mut lines: Vec<String> = point.details.lines().map(str::to_owned).collect();
            if let Some(value) = point.value {
                lines.insert(0, format!("{value}"));
            }
            Mark {
                lat: point.lat,
                lon: point.lon,
                colour,
                size: 2.5 + 5.5 * share as f32,
                label: None,
                info: Info {
                    title: if point.name.is_empty() {
                        preset.code.to_owned()
                    } else {
                        point.name.clone()
                    },
                    lines,
                    url: None,
                    ..Info::default()
                },
            }
        })
        .collect()
}

/// The ships drawn, by index: of the world's, those nearest the view.
fn nearest_ships(ships: &[Vessel], cam: &Cam) -> Vec<u32> {
    let mut nearest: Vec<u32> = (0..ships.len() as u32).collect();
    if nearest.len() > MAX_SHIPS {
        let (sin, cos) = cam.lat.to_radians().sin_cos();
        // The cosine of the angle between the two places.
        let near = |index: &u32| {
            let ship = &ships[*index as usize];
            let lat = ship.lat.to_radians();
            sin * lat.sin() + cos * lat.cos() * (ship.lon - cam.lon).to_radians().cos()
        };
        nearest.select_nth_unstable_by(MAX_SHIPS, |a, b| near(b).total_cmp(&near(a)));
        nearest.truncate(MAX_SHIPS);
    }
    nearest
}

impl Extras {
    /// The ships loaded, and those to draw.
    pub(crate) fn drawn_ships(&self, cam: &Cam) -> Option<(Arc<[Vessel]>, Vec<u32>)> {
        let ships = self
            .is_on("ships")
            .then(|| self.vessels.shared_snapshot())
            .flatten()?;
        let chosen = nearest_ships(&ships, cam);
        Some((ships, chosen))
    }

    /// The satellites to draw: craft docked to each other once, as the station they are
    /// at, `ISS (ZARYA) +7`.
    pub(crate) fn drawn_satellites(&mut self, unix: f64) -> Option<Arc<[Satellite]>> {
        if !self.is_on("satellites") {
            return None;
        }
        let loaded = self.satellites.shared_snapshot()?;
        if let Some((from, drawn)) = &self.satellites_drawn
            && Arc::ptr_eq(from, &loaded)
        {
            return Some(drawn.clone());
        }
        let at: Vec<_> = loaded
            .iter()
            .filter_map(|sat| Some((sat, sat.position(unix)?)))
            .collect();
        let positions: Vec<_> = at.iter().map(|(_, at)| *at).collect();
        let norads: Vec<&str> = at.iter().map(|(sat, _)| sat.norad.as_str()).collect();
        let leaders = globecraft_data::satellites::together(&positions, &norads);
        let drawn: Arc<[Satellite]> = at
            .iter()
            .enumerate()
            .filter(|(index, _)| leaders[*index] == *index)
            .map(|(index, (sat, _))| {
                let others = leaders.iter().filter(|leader| **leader == index).count() - 1;
                let mut sat = (*sat).clone();
                if others > 0 {
                    sat.name = format!("{} +{others}", sat.name);
                }
                sat
            })
            .collect();
        self.satellites_drawn = Some((loaded, drawn.clone()));
        Some(drawn)
    }

    /// What a tap on a satellite shows.
    pub(crate) fn satellite_info(
        &self,
        sat: &Satellite,
        unix: f64,
        lang: Lang,
    ) -> serde_json::Value {
        let units = globecraft_core::units::DistanceUnits::Metric;
        let height = sat.position(unix).map(|at| at.altitude_km);
        let speed = height.and_then(|km| sat.speed_km_s(km));
        let how = [
            height.map(|km| units.altitude(km)),
            speed.map(|km_s| format!("{km_s:.2} km/s")),
        ];
        let how: Vec<String> = how.into_iter().flatten().collect();
        let mut lines = vec![lang.text(sat.group.label_key()).to_owned(), how.join(" · ")];
        if let Some(minutes) = sat.orbit.period_minutes() {
            lines.push(lang.format(
                "satellite-card-orbit",
                &[
                    ("period", format!("{minutes:.1}").into()),
                    (
                        "inclination",
                        format!("{:.1}", sat.orbit.inclination_deg).into(),
                    ),
                ],
            ));
        }
        lines.push(format!("NORAD {}", sat.norad));
        serde_json::json!({
            "k": "info", "title": sat.name, "lines": lines,
            "url": format!("https://celestrak.org/satcat/table-satcat.php?CATNR={}", sat.norad),
            "follow": format!("sat:{}", sat.norad), "norad": sat.norad,
        })
    }

    /// The lines where the time changes, while the layer shows.
    pub(crate) fn zone_lines(&mut self) -> Option<Arc<ZoneLines>> {
        let zones = self
            .is_on("time_zones")
            .then(|| self.time_zones.zones())
            .flatten()?;
        if let Some((from, lines)) = &self.zones_drawn
            && Arc::ptr_eq(from, &zones)
        {
            return Some(lines.clone());
        }
        let lines = Arc::new(ZoneLines::of(&zones));
        self.zones_drawn = Some((zones, lines.clone()));
        Some(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_too_many_ships_those_nearest_the_view_are_drawn() {
        let ships: Vec<Vessel> = (0..MAX_LIVE_POINTS + 500)
            .map(|k| Vessel {
                mmsi: k.to_string(),
                name: String::new(),
                lat: 0.0,
                // From 179° west eastward: the view is just past the date line.
                lon: -179.0 + k as f64 * 0.1,
                course: 0.0,
                speed_knots: None,
                ship_type: None,
                destination: None,
                eta: None,
                draught_m: None,
                length_m: None,
                beam_m: None,
                observed_unix: 0.0,
            })
            .collect();
        let cam = Cam {
            lat: 0.0,
            lon: 179.0,
            heading: 0.0,
            alt: 1_000.0,
            tilt: 0.0,
            look_up: 0.0,
        };
        let drawn = nearest_ships(&ships, &cam);
        assert_eq!(drawn.len(), MAX_LIVE_POINTS);
        assert!(drawn.contains(&0));
        assert!(nearest_ships(&ships[..5], &cam).len() == 5);
    }

    #[test]
    fn the_catalogue_lists_live_layers_and_the_library_and_switches_known_ones() {
        let mut extras = Extras::default();
        let list = extras.catalogue(Lang::En);
        let ids: Vec<&str> = list
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["id"].as_str())
            .collect();
        assert!(
            ids.contains(&"satellites") && ids.contains(&"lib:earthquakes"),
            "{ids:?}"
        );
        assert!(extras.set("lib:earthquakes", true));
        assert!(extras.set("ships", true));
        assert!(!extras.set("lib:nothing", true));
        assert!(!extras.set("nonsense", true));
        assert!(extras.is_on("lib:earthquakes"));
        extras.set("lib:earthquakes", false);
        assert!(!extras.is_on("lib:earthquakes"));
        assert_eq!(hex_colour("#ff5a3c"), [255, 90, 60]);
        assert_eq!(storm_colour(5), [255, 96, 96]);
    }
}
