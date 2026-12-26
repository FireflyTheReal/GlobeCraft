//! Visible map layers, the basemap and terrain exaggeration, kept across launches.
use crate::tiles::Provider;
use crate::webcams::WebcamSource;
use crate::wind::WindHeight;
use globecraft_core::layers::{LayerSet, MapLayer};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub const MIN_TERRAIN_EXAGGERATION: f32 = 0.5;
pub const MAX_TERRAIN_EXAGGERATION: f32 = 3.0;
/// The cloud map's widths to choose from (`layer.cloudResolution`), pixels: finer
/// shows more detail close in, coarser loads and plays faster on the timeline (an
/// 8192 map holds about 42 MB with its smaller levels, a 2048 one under 3 MB).
pub const CLOUD_RESOLUTIONS_PX: [u32; 3] = [2048, 4096, 8192];
pub const DEFAULT_CLOUD_RESOLUTION_PX: u32 = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerPreferences {
    /// Layers other than those stored elsewhere for compatibility (stars, the Milky Way and
    /// grid labels live in `sky` and `grid_numbers`; see `Settings::layer_visible`).
    #[serde(
        serialize_with = "serialize_layers",
        deserialize_with = "deserialize_layers"
    )]
    pub visible: LayerSet,
    #[serde(
        serialize_with = "serialize_basemap",
        deserialize_with = "deserialize_basemap"
    )]
    pub basemap: Provider,
    pub terrain_exaggeration: f32,
    /// Aircraft and satellites drawn on the ground below them, not at their height.
    pub flat_live_objects: bool,
    /// The widest cloud map kept, one of `CLOUD_RESOLUTIONS_PX`.
    pub cloud_resolution_px: u32,
    /// The height the wind shows.
    #[serde(
        serialize_with = "serialize_wind_height",
        deserialize_with = "deserialize_wind_height"
    )]
    pub wind_height: WindHeight,
    /// The opacity of the layers that have one (`MapLayer::WITH_OPACITY`).
    #[serde(
        serialize_with = "serialize_opacity",
        deserialize_with = "deserialize_opacity"
    )]
    pub opacity: LayerOpacity,
    /// The webcam services the user switched from their default (on, or off for the
    /// ones that wait to be turned on).
    #[serde(
        serialize_with = "serialize_webcams",
        deserialize_with = "deserialize_webcams"
    )]
    pub webcams_switched: WebcamSwitches,
    /// The regional terrain models left out (`data.terrain`); all are used at first.
    #[serde(
        serialize_with = "serialize_regional",
        deserialize_with = "deserialize_regional"
    )]
    pub regional_terrain_off: RegionalTerrainOff,
    /// The national 3D building models left out (`data.buildings`); all are used at
    /// first.
    #[serde(
        serialize_with = "serialize_models",
        deserialize_with = "deserialize_models"
    )]
    pub building_models_off: BuildingModelsOff,
    /// The building models' own photographs of walls and roofs, where they have them
    /// (`data.buildingPhotos`).
    pub building_photos: bool,
    /// The regional models' surface (DSM: roofs, trees and bridges as measured)
    /// instead of their bare ground, where they have one (`layer.surface`).
    pub terrain_surface: bool,
    /// The names of places on the other worlds, and where spacecraft landed.
    pub world_names: bool,
    pub world_landings: bool,
    /// The sea's depths as relief under the water's colour (`layer.seafloor`).
    pub seafloor: bool,
    /// The LiDAR view (`layer.lidarView`): shown while 3D Terrain is.
    pub lidar_view: LidarViewPreferences,
}

/// The LiDAR view's settings, kept across launches (Julien, 12 Dec 2026: "remember
/// setting").
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LidarViewPreferences {
    /// Shown whenever 3D Terrain is.
    pub on: bool,
    /// Grey, the hillshade alone, instead of coloured by height.
    pub relief: bool,
    /// Of the Point clouds layer, only the points classed as ground.
    pub ground_only: bool,
    /// Over the whole view instead of beside a split.
    pub full: bool,
    /// Left of the split instead of right of it.
    pub left: bool,
    /// Where the split runs, as a share of the view's width.
    pub split: f32,
}

impl Default for LidarViewPreferences {
    fn default() -> Self {
        Self {
            on: false,
            relief: false,
            ground_only: false,
            full: false,
            left: false,
            split: 0.5,
        }
    }
}

/// Regional terrain models switched away from their default, one bit per tile source
/// id; saved as their codes. For most that means left out; for an opt-in model
/// (`Source::opt_in`, such as ArcticDEM's surface over Alaska) switched on. The saved
/// name `regional_terrain_off` dates from before opt-in models.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RegionalTerrainOff(u32);

impl RegionalTerrainOff {
    /// Whether `source` is used.
    pub fn on(self, source: Provider) -> bool {
        let switched = self.0 & (1 << source.id()) != 0;
        switched == source.source().opt_in
    }

    pub fn set(&mut self, source: Provider, on: bool) {
        if on == source.source().opt_in {
            self.0 |= 1 << source.id();
        } else {
            self.0 &= !(1 << source.id());
        }
    }
}

fn serialize_regional<S: Serializer>(
    off: &RegionalTerrainOff,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(
        crate::tiles::regional::sources()
            .filter(|source| off.on(*source) == source.source().opt_in)
            .map(Provider::code),
    )
}

fn deserialize_regional<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<RegionalTerrainOff, D::Error> {
    // Unknown or broken entries are passed over: those models keep their default.
    let value = serde_json::Value::deserialize(deserializer)?;
    let mut off = RegionalTerrainOff::default();
    for code in value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c.as_str())
    {
        if let Some(source) = crate::tiles::regional::sources().find(|s| s.code() == code) {
            off.set(source, source.source().opt_in);
        }
    }
    Ok(off)
}

/// National 3D building models left out, one bit each in the order of
/// `building_models::SOURCES`; saved as their codes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BuildingModelsOff(u32);

impl BuildingModelsOff {
    /// Whether model `index` (into `building_models::SOURCES`) is used.
    pub fn on(self, index: usize) -> bool {
        self.0 & (1 << index) == 0
    }

    pub fn set(&mut self, index: usize, on: bool) {
        if on {
            self.0 &= !(1 << index);
        } else {
            self.0 |= 1 << index;
        }
    }

    /// Each model's switch, in the order of `building_models::SOURCES`.
    pub fn switches(self) -> [bool; crate::building_models::SOURCES.len()] {
        std::array::from_fn(|index| self.on(index))
    }
}

fn serialize_models<S: Serializer>(
    off: &BuildingModelsOff,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(
        crate::building_models::SOURCES
            .iter()
            .enumerate()
            .filter(|(index, _)| !off.on(*index))
            .map(|(_, source)| source.code),
    )
}

fn deserialize_models<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BuildingModelsOff, D::Error> {
    // Unknown or broken entries are passed over: those models keep their default.
    let value = serde_json::Value::deserialize(deserializer)?;
    let mut off = BuildingModelsOff::default();
    for code in value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c.as_str())
    {
        if let Some(index) = crate::building_models::SOURCES
            .iter()
            .position(|s| s.code == code)
        {
            off.set(index, false);
        }
    }
    Ok(off)
}

const _: () = assert!(WebcamSource::ALL.len() <= u128::BITS as usize);

/// Webcam services switched from their default, one bit each in the order of
/// [`WebcamSource::ALL`]; saved as their codes, so a service added later starts at
/// its default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WebcamSwitches(u128);

impl WebcamSwitches {
    fn bit(source: WebcamSource) -> u128 {
        let index = WebcamSource::ALL
            .iter()
            .position(|other| *other == source)
            .unwrap_or_default();
        1 << index
    }

    /// Whether `source` is shown.
    pub fn on(self, source: WebcamSource) -> bool {
        source.default_on() != (self.0 & Self::bit(source) != 0)
    }

    pub fn set(&mut self, source: WebcamSource, on: bool) {
        if on == source.default_on() {
            self.0 &= !Self::bit(source);
        } else {
            self.0 |= Self::bit(source);
        }
    }

    fn codes(self) -> Vec<&'static str> {
        WebcamSource::ALL
            .into_iter()
            .filter(|source| self.0 & Self::bit(*source) != 0)
            .map(WebcamSource::code)
            .collect()
    }
}

fn serialize_webcams<S: Serializer>(
    switched: &WebcamSwitches,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(switched.codes())
}

fn deserialize_webcams<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<WebcamSwitches, D::Error> {
    // A broken entry is passed over: the services stay at their defaults.
    let value = serde_json::Value::deserialize(deserializer)?;
    let mut switched = WebcamSwitches::default();
    for code in value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c.as_str())
    {
        if let Some(source) = WebcamSource::from_code(code) {
            switched.0 |= WebcamSwitches::bit(source);
        }
    }
    Ok(switched)
}

/// Opacities from 0 (hidden) to 1, one for each of `MapLayer::WITH_OPACITY`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerOpacity([f32; MapLayer::WITH_OPACITY.len()]);

impl Default for LayerOpacity {
    fn default() -> Self {
        Self([1.0; MapLayer::WITH_OPACITY.len()])
    }
}

impl LayerOpacity {
    /// The layer's opacity; 1 for layers without one.
    pub fn get(&self, layer: MapLayer) -> f32 {
        Self::index(layer).map_or(1.0, |index| self.0[index])
    }
    /// Sets it, clamped to 0..=1; `false` for a layer without an opacity.
    pub fn set(&mut self, layer: MapLayer, opacity: f32) -> bool {
        match Self::index(layer) {
            Some(index) if opacity.is_finite() => {
                self.0[index] = opacity.clamp(0.0, 1.0);
                true
            }
            _ => false,
        }
    }
    /// A saved table of layer code to opacity: entries that name a layer and hold a
    /// number are taken.
    fn apply(&mut self, value: &serde_json::Value) {
        for (code, value) in value.as_object().into_iter().flatten() {
            if let (Some(layer), Some(value)) = (MapLayer::from_code(code), value.as_f64()) {
                self.set(layer, value as f32);
            }
        }
    }
    fn index(layer: MapLayer) -> Option<usize> {
        MapLayer::WITH_OPACITY
            .iter()
            .position(|other| *other == layer)
    }
}

fn serialize_opacity<S: Serializer>(
    opacity: &LayerOpacity,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_map(
        MapLayer::WITH_OPACITY
            .iter()
            .map(|layer| (layer.code(), opacity.get(*layer))),
    )
}

impl Default for LayerPreferences {
    fn default() -> Self {
        Self {
            visible: LayerSet::default(),
            basemap: Provider::Satellite,
            terrain_exaggeration: 1.0,
            flat_live_objects: false,
            cloud_resolution_px: DEFAULT_CLOUD_RESOLUTION_PX,
            wind_height: WindHeight::default(),
            opacity: LayerOpacity::default(),
            webcams_switched: WebcamSwitches::default(),
            regional_terrain_off: RegionalTerrainOff::default(),
            building_models_off: BuildingModelsOff::default(),
            building_photos: true,
            terrain_surface: false,
            world_names: true,
            world_landings: true,
            seafloor: false,
            lidar_view: LidarViewPreferences::default(),
        }
    }
}

fn serialize_layers<S: Serializer>(layers: &LayerSet, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(layers.codes())
}

fn deserialize_layers<'de, D: Deserializer<'de>>(deserializer: D) -> Result<LayerSet, D::Error> {
    let codes = Vec::<String>::deserialize(deserializer)?;
    Ok(LayerSet::from_codes(codes.iter().map(String::as_str)))
}

fn deserialize_basemap<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Provider, D::Error> {
    super::lenient::coded(deserializer, Provider::from_code)
}

fn serialize_wind_height<S: Serializer>(
    height: &WindHeight,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(height.code())
}

fn deserialize_wind_height<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<WindHeight, D::Error> {
    super::lenient::coded(deserializer, WindHeight::from_code)
}

fn deserialize_opacity<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<LayerOpacity, D::Error> {
    super::lenient::applied(deserializer, LayerOpacity::apply)
}

fn serialize_basemap<S: Serializer>(basemap: &Provider, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(basemap.code())
}

impl LayerPreferences {
    pub(super) fn apply(&mut self, value: &serde_json::Value) {
        super::lenient::apply(self, value, &["visible"]);
        self.terrain_exaggeration = self
            .terrain_exaggeration
            .clamp(MIN_TERRAIN_EXAGGERATION, MAX_TERRAIN_EXAGGERATION);
        if !CLOUD_RESOLUTIONS_PX.contains(&self.cloud_resolution_px) {
            self.cloud_resolution_px = DEFAULT_CLOUD_RESOLUTION_PX;
        }
        // Unknown layer names are passed over, and the live layers start hidden.
        if let Some(codes) = value.get("visible").and_then(|v| v.as_array()) {
            self.visible = LayerSet::from_codes(codes.iter().filter_map(|c| c.as_str()))
                .iter()
                .filter(|layer| !layer.starts_hidden())
                .collect();
        }
        if let Some(opacity) = value.get("opacity") {
            self.opacity.apply(opacity);
        }
        if let Some(view) = value.get("lidar_view") {
            super::lenient::apply(&mut self.lidar_view, view, &[]);
            self.lidar_view.split = self.lidar_view.split.clamp(0.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_opt_in_terrain_model_is_off_until_switched_on_and_kept_on_by_code() {
        let alaska = crate::tiles::regional::sources()
            .find(|s| s.code() == "regional_arcticdem_alaska")
            .unwrap();
        let mut prefs = LayerPreferences::default();
        assert!(!prefs.regional_terrain_off.on(alaska), "off at first");
        assert!(
            serde_json::to_value(prefs).unwrap()["regional_terrain_off"]
                .as_array()
                .unwrap()
                .is_empty(),
            "nothing switched yet"
        );
        prefs.regional_terrain_off.set(alaska, true);
        assert!(prefs.regional_terrain_off.on(alaska));
        let json = serde_json::to_value(prefs).unwrap();
        assert_eq!(
            json["regional_terrain_off"],
            serde_json::json!(["regional_arcticdem_alaska"])
        );
        let mut back = LayerPreferences::default();
        back.apply(&json);
        assert!(back.regional_terrain_off.on(alaska));
        // Settings saved before it existed leave it off.
        let mut old = LayerPreferences::default();
        old.apply(&serde_json::json!({"regional_terrain_off": ["regional_ahn"]}));
        assert!(!old.regional_terrain_off.on(alaska));
    }

    #[test]
    fn regional_terrain_left_out_is_kept_by_code() {
        let ahn = crate::tiles::regional::sources()
            .find(|s| s.code() == "regional_ahn")
            .unwrap();
        let mut prefs = LayerPreferences::default();
        assert!(prefs.regional_terrain_off.on(ahn));
        prefs.regional_terrain_off.set(ahn, false);
        let json = serde_json::to_value(prefs).unwrap();
        assert_eq!(
            json["regional_terrain_off"],
            serde_json::json!(["regional_ahn"])
        );
        let mut loaded = LayerPreferences::default();
        loaded.apply(&serde_json::json!({"regional_terrain_off": ["regional_ahn", "gone", 7]}));
        let mut models = LayerPreferences::default();
        assert!(models.building_models_off.on(1));
        models.building_models_off.set(1, false);
        let json = serde_json::to_value(models).unwrap();
        assert_eq!(
            json["building_models_off"],
            serde_json::json!(["models_basemap_de"])
        );
        let mut back = LayerPreferences::default();
        back.apply(&json);
        assert_eq!(
            back.building_models_off.switches(),
            [true, false, true, true, true]
        );
        assert!(!loaded.regional_terrain_off.on(ahn));
        assert_eq!(
            crate::tiles::regional::sources()
                .filter(|s| !s.source().opt_in && !loaded.regional_terrain_off.on(*s))
                .count(),
            1
        );
    }

    #[test]
    fn webcam_services_keep_their_switch_and_new_ones_start_at_their_default() {
        let mut prefs = LayerPreferences::default();
        assert!(prefs.webcams_switched.on(WebcamSource::Panomax));
        assert!(!prefs.webcams_switched.on(WebcamSource::Lithuania));
        prefs.webcams_switched.set(WebcamSource::Panomax, false);
        prefs.webcams_switched.set(WebcamSource::Lithuania, true);
        let json = serde_json::to_value(prefs).unwrap();
        assert_eq!(
            json["webcams_switched"],
            serde_json::json!(["panomax", "lithuania"])
        );
        let mut loaded = LayerPreferences::default();
        loaded.apply(&serde_json::json!({"webcams_switched": ["panomax", "nope", 3]}));
        assert!(!loaded.webcams_switched.on(WebcamSource::Panomax));
        assert!(loaded.webcams_switched.on(WebcamSource::Dgt));
        assert!(!loaded.webcams_switched.on(WebcamSource::Lithuania));
        // Back at its default, a service is not saved.
        prefs.webcams_switched.set(WebcamSource::Panomax, true);
        assert!(prefs.webcams_switched.on(WebcamSource::Panomax));
        assert_eq!(prefs.webcams_switched.codes(), ["lithuania"]);
    }

    #[test]
    fn opacities_roundtrip_clamped_and_only_for_layers_that_have_one() {
        let mut prefs = LayerPreferences::default();
        assert!(prefs.opacity.set(MapLayer::Clouds, 0.4));
        assert!(prefs.opacity.set(MapLayer::Radar, 7.0));
        assert!(!prefs.opacity.set(MapLayer::CountryBorders, 0.5));
        assert_eq!(prefs.opacity.get(MapLayer::Radar), 1.0);
        assert_eq!(prefs.opacity.get(MapLayer::CountryBorders), 1.0);
        let json = serde_json::to_value(prefs).unwrap();
        assert!((json["opacity"]["clouds"].as_f64().unwrap() - 0.4).abs() < 1e-6);
        let mut loaded = LayerPreferences::default();
        loaded.apply(&json);
        assert_eq!(loaded.opacity, prefs.opacity);
        loaded.apply(&serde_json::json!({"opacity": {"clouds": "x", "nope": 0.1}}));
        assert_eq!(loaded.opacity, prefs.opacity);
    }

    #[test]
    fn layers_roundtrip_and_ignore_invalid_fields() {
        let mut prefs = LayerPreferences::default();
        prefs.visible.set(MapLayer::Terrain, true);
        prefs.basemap = Provider::Topo;
        prefs.terrain_exaggeration = 2.0;
        let json = serde_json::to_value(prefs).unwrap();
        let mut restored = LayerPreferences::default();
        restored.apply(&json);
        assert_eq!(restored, prefs);
        restored.apply(
            &serde_json::json!({"visible": 3, "basemap": "mars", "terrain_exaggeration": 99}),
        );
        assert_eq!(restored.visible, prefs.visible);
        assert_eq!(restored.basemap, Provider::Topo);
        assert_eq!(restored.terrain_exaggeration, MAX_TERRAIN_EXAGGERATION);
    }

    #[test]
    fn live_feeds_start_hidden_on_launch() {
        let mut prefs = LayerPreferences::default();
        for layer in [MapLayer::Flights, MapLayer::Radar, MapLayer::Terrain] {
            prefs.visible.set(layer, true);
        }
        let mut restored = LayerPreferences::default();
        restored.apply(&serde_json::to_value(prefs).unwrap());
        assert!(!restored.visible.contains(MapLayer::Flights));
        assert!(!restored.visible.contains(MapLayer::Radar));
        assert!(restored.visible.contains(MapLayer::Terrain));
    }
}
