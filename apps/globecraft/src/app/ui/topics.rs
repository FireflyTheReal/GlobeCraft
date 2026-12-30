//! The topics GlobeCraft's data is sorted by (Julien, 2026-11-30): each is a ribbon group,
//! whose drop-down lists every source of the topic, and a section of the Data Sources
//! window. A topic's built-in layers that download their data and its library sources.
use globecraft_core::layers::MapLayer;
use globecraft_data::keys;

/// A built-in layer that downloads its data: whom it comes from and the key it takes,
/// if any (optional for street photos: Mapillary).
pub(in crate::app) struct Downloaded {
    pub(in crate::app) layer: MapLayer,
    pub(in crate::app) source: &'static str,
    pub(in crate::app) key: Option<&'static str>,
}

/// One topic.
pub(in crate::app) struct Topic {
    /// Its ribbon group.
    pub(in crate::app) group: &'static str,
    /// Its title (catalog key).
    pub(in crate::app) title: &'static str,
    pub(in crate::app) layers: &'static [Downloaded],
    /// Library sources the group shows as buttons.
    pub(in crate::app) buttons: &'static [&'static str],
    /// Library sources the group's drop-down offers beside its buttons; pinned, they
    /// join the ribbon.
    pub(in crate::app) menu: &'static [&'static str],
}

const fn downloaded(
    layer: MapLayer,
    source: &'static str,
    key: Option<&'static str>,
) -> Downloaded {
    Downloaded { layer, source, key }
}

/// NASA's estimate of the rain from satellites (IMERG), offered with the radar.
pub(in crate::app) const RAIN_FROM_SPACE: &str = "gibs_imerg";

/// The sea's ice of the day (NASA GIBS, GHRSST MUR; F6).
pub(in crate::app) const SEA_ICE: &str = "sea_ice";

/// Earth yesterday from space (NASA GIBS), offered as a basemap.
pub(in crate::app) const YESTERDAY: &str = "gibs_true_colour";

/// The topics, in the order of the Data Sources window.
pub(in crate::app) const TOPICS: &[Topic] = &[
    Topic {
        group: "map.imagery",
        title: "ribbon-group-imagery",
        layers: &[],
        // Offered beside the basemaps in their choice (Julien, 2026-11-30).
        buttons: &[YESTERDAY],
        menu: &[],
    },
    Topic {
        group: "map.nature",
        title: "ribbon-group-earth",
        layers: &[downloaded(MapLayer::Terrain, "Mapterhorn", None)],
        buttons: &[],
        menu: &["forest_loss", "power_plants", "light_pollution"],
    },
    Topic {
        group: "map.ocean",
        title: "ribbon-group-ocean",
        layers: &[],
        buttons: &[SEA_ICE],
        menu: &[
            "gebco",
            "emodnet_bathymetry",
            "eez_boundaries",
            "iho_sea_areas",
            "territorial_seas",
            "contiguous_zones",
            "continental_shelves",
            "marine_ecosystems",
            "fishing_areas",
            "marine_heritage",
        ],
    },
    Topic {
        group: "map.transport",
        title: "ribbon-group-transport-cities",
        layers: &[
            downloaded(MapLayer::Roads, "OpenStreetMap, OpenMapTiles", None),
            downloaded(
                MapLayer::Buildings,
                "Overture Maps: OpenStreetMap, Microsoft, Google",
                None,
            ),
            downloaded(
                MapLayer::StreetPhotos,
                "Panoramax, Mapillary",
                Some(keys::MAPILLARY),
            ),
            downloaded(MapLayer::CommonsPhotos, "Wikimedia Commons", None),
        ],
        buttons: &[],
        menu: &[],
    },
    Topic {
        group: "live.weather",
        title: "sidebar-weather-title",
        layers: &[
            downloaded(MapLayer::Radar, "RainViewer", None),
            downloaded(MapLayer::Clouds, "Matt Eason, EUMETSAT", None),
            downloaded(MapLayer::Wind, "NOAA GFS", None),
            downloaded(MapLayer::Temperature, "NOAA GFS", None),
            downloaded(MapLayer::Pressure, "NOAA GFS", None),
            downloaded(MapLayer::Precipitation, "NOAA GFS", None),
            downloaded(MapLayer::Aurora, "NOAA SWPC", None),
            downloaded(MapLayer::AirQuality, "OpenAQ (with your key)", None),
        ],
        // In the Rain Radar's menu (Julien, 2026-11-30).
        buttons: &[RAIN_FROM_SPACE],
        menu: &[
            "ozone",
            "aerosols",
            "goes_east_live",
            "goes_west_live",
            "himawari_live",
            "meteosat_live",
        ],
    },
    Topic {
        group: "live.hazards",
        title: "ribbon-group-hazards",
        layers: &[
            downloaded(
                MapLayer::Cyclones,
                "GDACS (EC JRC, UN OCHA): JTWC, NHC and regional centres",
                None,
            ),
            downloaded(
                MapLayer::Lightning,
                "NOAA GOES-19 and GOES-18 lightning mappers (GLM), on AWS",
                None,
            ),
        ],
        buttons: &["earthquakes", "active_fires", "gdacs_alerts"],
        menu: &[],
    },
    Topic {
        group: "live.tracking",
        title: "ribbon-group-tracking",
        layers: &[
            downloaded(MapLayer::Flights, "OpenSky Network, ADSB.lol", None),
            downloaded(MapLayer::Vessels, "Open Waters AIS, Digitraffic", None),
            downloaded(MapLayer::Satellites, "CelesTrak", None),
            downloaded(MapLayer::Traffic, "TomTom", Some(keys::TOMTOM)),
            downloaded(
                MapLayer::Webcams,
                "Panomax, Foto-Webcam.eu, Fintraffic, DGT, NZTA, TfL, Caltrans, VDOT, USGS, GeoNet, Windy",
                None,
            ),
        ],
        buttons: &[],
        menu: &[],
    },
];

/// The topic of ribbon group `group`, if it has one.
pub(in crate::app) fn of_group(group: &str) -> Option<&'static Topic> {
    TOPICS.iter().find(|topic| topic.group == group)
}

/// A library source's ribbon tool parameters.
pub(in crate::app) fn source_params(code: &str) -> serde_json::Value {
    serde_json::json!({ "preset": code })
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_data::user_data::presets::PRESETS;

    /// Every library source is in one topic, once.
    #[test]
    fn every_library_source_has_one_topic() {
        for preset in PRESETS {
            let places = TOPICS
                .iter()
                .flat_map(|topic| topic.buttons.iter().chain(topic.menu))
                .filter(|&&code| code == preset.code)
                .count();
            assert_eq!(places, 1, "{}", preset.code);
        }
        let listed = TOPICS
            .iter()
            .map(|topic| topic.buttons.len() + topic.menu.len())
            .sum::<usize>();
        assert_eq!(listed, PRESETS.len());
    }
}
