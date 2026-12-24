package app.globecraft.mobile

/**
 * The layers' symbols, drawn on a tile 76 by 54: in colour while the layer is on, an
 * outline while it is off (the design's rule: colour belongs to the map).
 */
class Symbol(
    /** The tile's colour, and of its lines and shapes, while on. */
    val ground: Long,
    val stroke: Long,
    val ink: Long,
    /** Filled shapes and lines, as SVG path data; empty for none. */
    val fill: String,
    val line: String,
)

private val Satellite = Symbol(
    0xFF4E6B52, 0xFF2E5B86, 0xFF2E5B86,
    "M0 36c14-10 20 4 34-6s22-14 42-8v22a9 9 0 0 1-9 9H9a9 9 0 0 1-9-9z",
    "",
)
private val OpenSatellite = Symbol(
    0xFF5D7D52, 0xFF3F7396, 0xFF3F7396,
    "M0 20c20 8 26-8 44-2s18 14 32 8v19a9 9 0 0 1-9 9H9a9 9 0 0 1-9-9z",
    "",
)
private val Topographic = Symbol(
    0xFFB9C39B, 0xFF6E7B52, 0xFFFFFFFF,
    "",
    "M10 40c10-22 22-28 30-22s14 8 26 0M18 44c8-16 16-20 22-16s12 6 20 2",
)
private val OldImagery = Symbol(
    0xFF7A6A4C, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M38 9a18 18 0 1 0 .1 0zM38 17v11l7 4",
)
private val PlainRelief = Symbol(
    0xFF6E93B4, 0xFF2F4A37, 0xFF2F4A37,
    "M4 48 24 20l10 14 14-24 24 38z",
    "",
)
private val Names = Symbol(
    0xFF3E5D43, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M24 37 32 16l8 21M27 30h10M54 25.500a6 6 0 1 0 0 8M54 23v14",
)
private val Borders = Symbol(
    0xFF4E6B52, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M10 40 24 26l12 6 10-14 20-4",
)
private val Relief = Symbol(
    0xFF6E93B4, 0xFF2F4A37, 0xFF2F4A37,
    "M4 48 24 20l10 14 14-24 24 38z",
    "",
)
private val Buildings = Symbol(
    0xFF5B7A8C, 0xFFFFFFFF, 0xFFFFFFFF,
    "M14 44V24l12-7 12 7v20zM40 44V16l9-6 9 6v28z",
    "",
)
private val Trees = Symbol(
    0xFFA9C48E, 0xFF3C6B3F, 0xFF3C6B3F,
    "M27 12a11 11 0 1 0 .1 0zM49 19a9 9 0 1 0 .1 0zM25.500 33h3v11h-3zM47.500 36h3v8h-3z",
    "",
)
private val Sunlight = Symbol(
    0xFF8DB7DA, 0xFFFFE9A8, 0xFF0B141B,
    "M38 1.500H10a8.500 8.500 0 0 0-8.500 8.500v34a8.500 8.500 0 0 0 8.500 8.500h28z",
    "M38 17a10 10 0 1 0 .1 0z",
)
private val NightLights = Symbol(
    0xFF141B3A, 0xFFFFD98A, 0xFFFFD98A,
    "M20 18h3v3h-3zM30 26h4v4h-4zM42 16h3v3h-3zM50 28h4v4h-4zM24 36h3v3h-3zM40 36h4v4h-4zM58 20h3v3h-3z",
    "",
)
private val Clouds = Symbol(
    0xFF5F88AD, 0xFFFFFFFF, 0xFFFFFFFF,
    "M24 38a9 9 0 0 1 1-18 14 14 0 0 1 26-2 10 10 0 0 1 2 20z",
    "",
)
private val Stars = Symbol(
    0xFF05080F, 0xFFFFFFFF, 0xFFFFFFFF,
    "M18 16h2v2h-2zM34 10h2v2h-2zM52 18h3v3h-3zM26 32h3v3h-3zM44 38h2v2h-2zM60 36h2v2h-2z",
    "",
)
private val Aurora = Symbol(
    0xFF0F2433, 0xFF8DF0B4, 0xFF8DF0B4,
    "",
    "M14 40c0-14 6-10 6-28M28 44c0-16 8-14 8-34M44 42c0-14 6-12 6-28M56 38c0-10 4-10 4-20",
)
private val SunGlint = Symbol(
    0xFF27577F, 0xFFFFE1A0, 0xFFFFE1A0,
    "",
    "M38 10a8 8 0 1 0 .1 0zM22 34h32M27 40h22M33 46h10",
)
private val Aircraft = Symbol(
    0xFF325272, 0xFFFFFFFF, 0xFFFFFFFF,
    "M38 8c2 0 3 3 3 6v7l17 11v4l-17-5v8l5 4v3l-8-2-8 2v-3l5-4v-8l-17 5v-4l17-11v-7c0-3 1-6 3-6z",
    "",
)
private val Ships = Symbol(
    0xFF2E5B86, 0xFFFFFFFF, 0xFFFFFFFF,
    "M38 7c6 6 8 12 8 18v21H30V25c0-6 2-12 8-18z",
    "",
)
private val SpaceStation = Symbol(
    0xFF05080F, 0xFFFFFFFF, 0xFFFFFFFF,
    "M34 22h8v10h-8zM22 25h12v4H22zM42 25h12v4H42zM14 14h6v26h-6zM56 14h6v26h-6z",
    "",
)
private val Satellites = Symbol(
    0xFF05080F, 0xFFFFFFFF, 0xFFFFFFFF,
    "M32 21h12v12H32zM12 23h16v8H12zM48 23h16v8H48z",
    "",
)
private val Airports = Symbol(
    0xFF4A5560, 0xFFFFFFFF, 0xFFFFFFFF,
    "M29 12h18l-4 11H33zM35 25h6v18h-6zM24 43h28v3H24z",
    "",
)
private val Webcams = Symbol(
    0xFF3B4C56, 0xFFFFFFFF, 0xFFFFFFFF,
    "M16 17h30v20H16zM49 24l12-6v18l-12-6z",
    "",
)
private val Traffic = Symbol(
    0xFF39424A, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M14 44 30 10M62 44 46 10M38 12v6M38 26v6M38 40v5",
)
private val RainRadar = Symbol(
    0xFF2F5D7A, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M38 37a3 3 0 1 0 .1 0zM26 31a16 16 0 0 1 24 0M18 22a27 27 0 0 1 40 0",
)
private val Wind = Symbol(
    0xFF3C5F6B, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M10 20h34a6 6 0 1 0-6-6M10 29h46a6 6 0 1 1-6 6M10 38h24",
)
private val Temperature = Symbol(
    0xFFB5673C, 0xFFFFFFFF, 0xFFFFFFFF,
    "M34 10a4 4 0 0 1 8 0v20a9 9 0 1 1-8 0z",
    "",
)
private val Pressure = Symbol(
    0xFF55627A, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M10 40c12-16 20-2 30-14s16-14 26-12M12 26c10-10 16-2 24-10s14-6 20-8M20 48c12-8 20-2 30-10s10-6 16-8",
)
private val Forecast = Symbol(
    0xFF4A6076, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M24 12l-4 10M38 12l-4 10M52 12l-4 10M30 30l-4 10M44 30l-4 10M58 30l-4 10",
)
private val Lightning = Symbol(
    0xFF2B2F55, 0xFFFFE27A, 0xFFFFE27A,
    "M42 6 24 30h12l-4 18 20-26H39z",
    "",
)
private val Storms = Symbol(
    0xFF37506A, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M38 27m-5 0a5 5 0 1 0 10 0 5 5 0 1 0-10 0M20 24c4-14 20-18 32-10M56 30c-4 14-20 18-32 10",
)
private val AirQuality = Symbol(
    0xFF6D7F63, 0xFFFFFFFF, 0xFFFFFFFF,
    "M20 20h5v5h-5zM36 14h4v4h-4zM50 22h6v6h-6zM28 34h6v6h-6zM44 36h4v4h-4z",
    "",
)
private val Earthquakes = Symbol(
    0xFF4A3B3B, 0xFFFF9A8A, 0xFFFF9A8A,
    "",
    "M8 28h14l5-14 8 28 7-20 4 6h22",
)
private val Fires = Symbol(
    0xFF3A2A22, 0xFFFF9A4D, 0xFFFF9A4D,
    "M38 8c8 9 13 15 13 23a13 13 0 0 1-26 0c0-5 3-8 6-11 1 4 3 5 5 5 1-6 0-11 2-17z",
    "",
)
private val Alerts = Symbol(
    0xFF7A4A2E, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M38 10 58 43H18zM38 22v10M38 37v.5",
)
private val Smoke = Symbol(
    0xFF6B6257, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M14 40c6-10 14-2 18-10s12-4 14-12 12-4 16-8M20 47c8-8 16-2 22-10s14-4 20-12",
)
private val Roads = Symbol(
    0xFF56606A, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M10 44C26 40 26 18 44 16s14-6 22-6M28 8c4 14 16 22 30 36",
)
private val Railways = Symbol(
    0xFF40515B, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M26 46 32 8M50 46 44 8M29 18h18M27 28h22M25 38h26",
)
private val Sights = Symbol(
    0xFF7A5566, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M38 46c-9-11-13-17-13-23a13 13 0 0 1 26 0c0 6-4 12-13 23zM38 18a5 5 0 1 0 .1 0z",
)
private val Peaks = Symbol(
    0xFF6E93B4, 0xFFFFFFFF, 0xFFFFFFFF,
    "M38 11 57 43H19z",
    "",
)
private val Rivers = Symbol(
    0xFF27577F, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M20 8c14 8-6 16 10 24s8 10 26 14M46 8c2 6-8 8-6 16",
)
private val Parks = Symbol(
    0xFF3E6B45, 0xFFFFFFFF, 0xFFFFFFFF,
    "M38 7 50 24H26zM38 17 54 38H22zM36 38h4v9h-4z",
    "",
)
private val StreetPhotos = Symbol(
    0xFF3B4C56, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M18 18h10l4-6h12l4 6h10v24H18zM38 22a7 7 0 1 0 .1 0z",
)
private val TimeZones = Symbol(
    0xFF4A4F78, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M38 10a17 17 0 1 0 .1 0zM38 18v10l7 4",
)
private val SeaNames = Symbol(
    0xFF2E5B86, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M24 26 32 8l8 18M27 20h10M52 14.500a6 6 0 1 0 0 8M52 12v14M9 38q7-7 14.500 0t14.500 0 14.500 0 14.500 0",
)
private val SeaBorders = Symbol(
    0xFF2F6A80, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M10 20c10-8 18-2 26-10M12 42l6-4M24 34l6-3M36 30l7-1M49 27l6-3M60 21l5-4",
)
private val Seafloor = Symbol(
    0xFF1F4565, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M10 11h56M8 20c12 0 12 22 24 22s10-14 18-14 8 14 18 14",
)
private val SeaIce = Symbol(
    0xFF3C6F90, 0xFFFFFFFF, 0xFFFFFFFF,
    "M12 18l16-6 10 8-8 10H16zM42 12l18 4 4 12-14 4-10-8zM20 36l14-4 8 10-12 6zM48 36l12-2 4 8-12 6z",
    "",
)
private val FishingAreas = Symbol(
    0xFF2E6470, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M16 27c8-12 26-12 34 0-8 12-26 12-34 0zM50 27l10-8v16zM25 25v.5",
)
private val HeritageSites = Symbol(
    0xFF6B6247, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M18 18 38 9l20 9zM22 22v18M32 22v18M44 22v18M54 22v18M16 44h44",
)
private val Yesterday = Symbol(
    0xFF2E5B86, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M38 9a18 18 0 1 0 .1 0zM22 22c8 4 12-2 18 2s10 0 14-2M24 36c6-4 12 2 20-2",
)
private val LiveSatellite = Symbol(
    0xFF33485E, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M38 9a18 18 0 1 0 .1 0zM32 27a6 6 0 1 0 6-6c-6 0-10 3-11 8",
)
private val Ozone = Symbol(
    0xFF5A4B7A, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M38 9a18 18 0 1 0 .1 0zM38 18a9 9 0 1 0 .1 0z",
)
private val ForestLoss = Symbol(
    0xFF6B4F38, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M30 19v18c-4 2-8 5-10 8h36c-2-3-6-6-10-8V19M30 19a8 3.500 0 1 0 16 0 8 3.500 0 1 0-16 0",
)
private val PowerPlants = Symbol(
    0xFF5B5F70, 0xFFFFFFFF, 0xFFFFFFFF,
    "M14 44V28l11 6v-6l11 6v-6l11 6 2-24h7l3 34z",
    "",
)
private val RealHeight = Symbol(
    0xFF3F5C7A, 0xFFFFFFFF, 0xFFFFFFFF,
    "M38 7l3 7h12l-12 4-3 4-3-4-12-4h12z",
    "M12 44h52M38 39V27M33 32l5-5 5 5",
)
/** A layer without a symbol of its own: the globe. */
private val Other = Yesterday

/** By the layer's key, the catalogue's id, or `map:` and the base map's code. */
private val SYMBOLS = mapOf(
    "map:satellite" to Satellite,
    "map:sentinel2" to OpenSatellite,
    "map:topo" to Topographic,
    "map:wayback" to OldImagery,
    "map:plain" to PlainRelief,
    "labels" to Names,
    "borders" to Borders,
    "relief" to Relief,
    "buildings" to Buildings,
    "trees" to Trees,
    "sunlight" to Sunlight,
    "night_lights" to NightLights,
    "clouds" to Clouds,
    "stars" to Stars,
    "aurora" to Aurora,
    "glint" to SunGlint,
    "aircraft" to Aircraft,
    "ships" to Ships,
    "station" to SpaceStation,
    "satellites" to Satellites,
    HEIGHTS to RealHeight,
    "airports" to Airports,
    "webcams" to Webcams,
    "traffic" to Traffic,
    "radar" to RainRadar,
    "wind" to Wind,
    "temperature" to Temperature,
    "pressure" to Pressure,
    "precipitation" to Forecast,
    "lightning" to Lightning,
    "cyclones" to Storms,
    "air_quality" to AirQuality,
    "lib:gibs_imerg" to Forecast,
    "lib:earthquakes" to Earthquakes,
    "lib:active_fires" to Fires,
    "lib:gdacs_alerts" to Alerts,
    "lib:aerosols" to Smoke,
    "roads" to Roads,
    "transport" to Railways,
    "poi" to Sights,
    "peaks" to Peaks,
    "waters" to Rivers,
    "parks" to Parks,
    "photos" to StreetPhotos,
    "time_zones" to TimeZones,
    "marine" to SeaNames,
    "lib:iho_sea_areas" to SeaNames,
    "lib:eez_boundaries" to SeaBorders,
    "lib:territorial_seas" to SeaBorders,
    "lib:contiguous_zones" to SeaBorders,
    "lib:continental_shelves" to Seafloor,
    "lib:gebco" to Seafloor,
    "lib:emodnet_bathymetry" to Seafloor,
    "lib:sea_ice" to SeaIce,
    "lib:marine_ecosystems" to FishingAreas,
    "lib:fishing_areas" to FishingAreas,
    "lib:marine_heritage" to HeritageSites,
    "lib:gibs_true_colour" to Yesterday,
    "lib:goes_east_live" to LiveSatellite,
    "lib:goes_west_live" to LiveSatellite,
    "lib:himawari_live" to LiveSatellite,
    "lib:meteosat_live" to LiveSatellite,
    "lib:ozone" to Ozone,
    "lib:forest_loss" to ForestLoss,
    "lib:power_plants" to PowerPlants,
)

fun symbolOf(id: String): Symbol = SYMBOLS[id] ?: Other
