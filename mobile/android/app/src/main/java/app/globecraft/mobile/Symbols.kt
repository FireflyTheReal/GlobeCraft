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
    /**
     * Filled shapes and lines, as SVG path data; empty for none. Lines of the ground's
     * own colour are cut out of the shapes (windows, a panel's cells).
     */
    val fill: String,
    val line: String,
)

/** A disc, and a four-pointed star, as path data. */
private fun dot(x: Float, y: Float, r: Float) = "M${x - r} ${y}a$r $r 0 1 0 ${2 * r} 0 $r $r 0 1 0 ${-2 * r} 0z"
private fun spark(x: Float, y: Float, r: Float): String {
    val waist = r * 0.16f
    return "M$x ${y - r}Q${x + waist} ${y - waist} ${x + r} ${y}Q${x + waist} ${y + waist} $x ${y + r}" +
        "Q${x - waist} ${y + waist} ${x - r} ${y}Q${x - waist} ${y - waist} $x ${y - r}z"
}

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
    "M38 7c17 0 27 8 27 19s-12 21-29 21S11 38 11 27 21 7 38 7zM40 16c10 0 16 4 16 10s-8 12-19 12-16-4-16-10 9-12 19-12zM41 24c4 0 6 1 6 3s-3 4-8 4-7-1-7-3 4-4 9-4z",
)
private val OldImagery = Symbol(
    0xFF7A6A4C, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M21 27a17 17 0 1 0 5-12l-5 5M21 11v9h9M38 17v10l7 4",
)
private val PlainRelief = Symbol(
    0xFFA8B79A, 0xFF64805F, 0xFF64805F,
    "M0 40c12-18 22-18 34-6 10-16 28-20 42-4v24H0z",
    "",
)
private val Names = Symbol(
    0xFF3E5D43, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M22.500 37 30.500 16l8 21M25.500 30h10M48 26a5.500 5.500 0 1 0 0 11 5.500 5.500 0 0 0 0-11zM53.500 26v11",
)
private val Borders = Symbol(
    0xFF4E6B52, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M17 17l14-7 11 5 15-3 3 14-7 8 2 9-16 2-9-4-13 2-4-13zM42 15l-5 11 9 7-6 12",
)
private val Relief = Symbol(
    0xFF6E93B4, 0xFF2F4A37, 0xFF2F4A37,
    "M-4 54 22 21l10 12L48 9l32 45z",
    "",
)
private val Buildings = Symbol(
    0xFF5B7A8C, 0xFF5B7A8C, 0xFFFFFFFF,
    "M11 47V27h15v20zM29 47V10h17v37zM49 47V20h16v27z",
    "M35 17h5M35 25h5M35 33h5M55 27h4M55 35h4M16.500 34h4",
)
private val Trees = Symbol(
    0xFFA9C48E, 0xFF3C6B3F, 0xFF3C6B3F,
    "M27 10a11 11 0 1 0 .1 0zM49 17a9 9 0 1 0 .1 0zM25.500 28v18h3V28zM47.500 32v14h3V32z",
    "",
)
private val Sunlight = Symbol(
    0xFF8DB7DA, 0xFFFFF4D6, 0xFF16283A,
    "M38 10a17 17 0 0 0 0 34z",
    "M38 10a17 17 0 1 0 0 34 17 17 0 0 0 0-34z",
)
private val NightLights = Symbol(
    0xFF141B3A, 0xFFFFD98A, 0xFFFFD98A,
    dot(20f, 18f, 2f) + dot(31f, 27f, 3f) + dot(43f, 17f, 2f) + dot(48f, 29f, 3.200f) + dot(24f, 38f, 2f) + dot(39f, 38f, 2.500f) + dot(58f, 20f, 1.600f) + dot(59f, 38f, 1.800f) + dot(38f, 27f, 1.500f),
    "",
)
private val Clouds = Symbol(
    0xFF5F88AD, 0xFFFFFFFF, 0xFFFFFFFF,
    "M24 38a9 9 0 0 1 1-18 14 14 0 0 1 26-2 10 10 0 0 1 2 20z",
    "",
)
private val Stars = Symbol(
    0xFF05080F, 0xFFFFFFFF, 0xFFFFFFFF,
    spark(29f, 24f, 11f) + spark(51f, 34f, 8f) + dot(49f, 13f, 1.600f) + dot(15f, 38f, 1.400f) + dot(34f, 42f, 1.400f) + dot(62f, 19f, 1.400f),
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
    0xFF2E5B86, 0xFF2E5B86, 0xFFFFFFFF,
    "M38 6c6 6 9 12 9 19v20a3 3 0 0 1-3 3H32a3 3 0 0 1-3-3V25c0-7 3-13 9-19z",
    "M35 40h6M35 33h6",
)
private val SpaceStation = Symbol(
    0xFF05080F, 0xFFFFFFFF, 0xFFFFFFFF,
    "M11 9h7v17h-7zM11 28h7v17h-7zM21 9h7v17h-7zM21 28h7v17h-7zM48 9h7v17h-7zM48 28h7v17h-7zM58 9h7v17h-7zM58 28h7v17h-7zM11 25.500h54v3H11zM34 18h8v18h-8z",
    "",
)
private val Satellites = Symbol(
    0xFF05080F, 0xFF05080F, 0xFFFFFFFF,
    "M9 20h19v14H9zM48 20h19v14H48zM28 25.500h20v3H28zM33 19h10v16H33z",
    "",
)
private val Airports = Symbol(
    0xFF4A5560, 0xFF4A5560, 0xFFFFFFFF,
    "M27 11h22l-4 13H31zM34 24h8v19h-8zM25 42h26v4H25z",
    "M33 17h10",
)
private val Webcams = Symbol(
    0xFF3B4C56, 0xFFFFFFFF, 0xFFFFFFFF,
    "M17 16h25a4 4 0 0 1 4 4v14a4 4 0 0 1-4 4H17a4 4 0 0 1-4-4V20a4 4 0 0 1 4-4zM49 25l13-8v20l-13-8z",
    "",
)
private val Traffic = Symbol(
    0xFF39424A, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M14 44 30 10M62 44 46 10M38 11v5M38 24.500v5M38 38v5",
)
private val RainRadar = Symbol(
    0xFF2F5D7A, 0xFFFFFFFF, 0xFFFFFFFF,
    "M38 27V9a18 18 0 0 1 15.600 9z" + dot(31f, 34f, 3f) + dot(44f, 36f, 2.200f) + dot(29f, 23f, 1.800f),
    "M38 9a18 18 0 1 0 0 36 18 18 0 0 0 0-36z",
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
    "M8 19c14-12 22 6 34 0s16-10 26-6M8 31c14-12 22 6 34 0s16-10 26-6M8 43c14-12 22 6 34 0s16-10 26-6",
)
private val Forecast = Symbol(
    0xFF4A6076, 0xFFFFFFFF, 0xFFFFFFFF,
    "M27 31a7.500 7.500 0 0 1 .5-15A12 12 0 0 1 50 14.500 8.300 8.300 0 0 1 50 31z",
    "M29 38l-2.500 7M39 38l-2.500 7M49 38l-2.500 7",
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
    dot(22f, 21f, 3f) + dot(37f, 14f, 2.200f) + dot(52f, 22f, 4f) + dot(30f, 37f, 4.200f) + dot(46f, 39f, 2.600f) + dot(38f, 26f, 2f) + dot(59f, 35f, 1.800f) + dot(17f, 33f, 1.800f),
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
    "M14 17h30M53 17h8M22 27h40M12 27h1M14 37h16M39 37h22",
)
private val Roads = Symbol(
    0xFF56606A, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M10 44C26 40 26 18 44 16s14-6 22-6M28 8c4 14 16 22 30 36",
)
private val Railways = Symbol(
    0xFF40515B, 0xFFFFFFFF, 0xFFFFFFFF,
    dot(30f, 33f, 2.400f) + dot(46f, 33f, 2.400f),
    "M27 9h22a5 5 0 0 1 5 5v21a5 5 0 0 1-5 5H27a5 5 0 0 1-5-5V14a5 5 0 0 1 5-5zM22 26h32M28 40l-5 7M48 40l5 7",
)
private val Sights = Symbol(
    0xFF7A5566, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M38 46c-9-11-13-17-13-23a13 13 0 0 1 26 0c0 6-4 12-13 23zM38 18a5 5 0 1 0 .1 0z",
)
private val Peaks = Symbol(
    0xFF6E93B4, 0xFFFFFFFF, 0xFFFFFFFF,
    "M38 9l9 15.500-5-2-4 4-4-4-5 2z",
    "M38 10 58 44H18z",
)
private val Rivers = Symbol(
    0xFF27577F, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M18 7c14 8-4 17 12 25s14 6 28 15M52 7c2 10-18 12-22 25",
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
    "M38 9a18 18 0 1 0 0 36 18 18 0 0 0 0-36zM38 9c-11 10-11 26 0 36M38 9c11 10 11 26 0 36M20 27h36",
)
private val SeaNames = Symbol(
    0xFF2E5B86, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M22.500 26 30.500 8l8 18M25.300 20h10.400M48 15a5.500 5.500 0 1 0 0 11 5.500 5.500 0 0 0 0-11zM53.500 15v11M9 39q7-7 14.500 0t14.500 0 14.500 0 14.500 0",
)
private val SeaBorders = Symbol(
    0xFF2F6A80, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M10 18c12-8 20 4 30-2s14-8 26-6M11 40l5-2M23 36.500l6 1M36 37l5-2.500M47.500 31l6-1.500M60 28.500l5.500.5",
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
    "M38 7 60 18v2H16v-2z",
    "M23 25v14M33 25v14M43 25v14M53 25v14M17 45h42",
)
private val Yesterday = Symbol(
    0xFF2E5B86, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M38 9a18 18 0 1 0 0 36 18 18 0 0 0 0-36zM21 21c8 5 12-4 18-1s10 4 16 1M21 33c7-4 11 3 17 1s11-5 17-1",
)
private val LiveSatellite = Symbol(
    0xFF33485E, 0xFFFFFFFF, 0xFFFFFFFF,
    dot(31f, 32f, 11f),
    "M35.900 13.600A19 19 0 0 1 49.400 27.100M37.700 6.900A26 26 0 0 1 56.100 25.300",
)
private val Ozone = Symbol(
    0xFF5A4B7A, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M38 11a7 7 0 1 0 .1 0zM25 28a7 7 0 1 0 .1 0zM51 28a7 7 0 1 0 .1 0zM33.600 23.400l-4.200 6M42.400 23.400l4.200 6",
)
private val ForestLoss = Symbol(
    0xFF6B4F38, 0xFFFFFFFF, 0xFFFFFFFF,
    "",
    "M30 19v18c-4 2-8 5-10 8h36c-2-3-6-6-10-8V19M30 19a8 3.500 0 1 0 16 0 8 3.500 0 1 0-16 0",
)
/** A town under the dome of its own light. */
private val LightPollution = Symbol(
    0xFF27304F, 0xFFF2A53C, 0xFF27304F,
    "M9 46a29 29 0 0 1 58 0z",
    "M20 46V37h9v9M33 46V29h10v17M47 46V35h9v11",
)
private val PowerPlants = Symbol(
    0xFF5B5F70, 0xFFFFFFFF, 0xFFFFFFFF,
    "M14 44V28l11 6v-6l11 6v-6l11 6 2-24h7l3 34z",
    "",
)
private val RealHeight = Symbol(
    0xFF3F5C7A, 0xFFFFFFFF, 0xFFFFFFFF,
    "M38 4c1.200 0 1.800 1.700 1.800 3.400v4l9.600 6.200v2.300l-9.600-2.800v4.500l2.800 2.300v1.700L38 24.500l-4.600 1.100v-1.700l2.800-2.300V17.100l-9.600 2.800v-2.300l9.600-6.200v-4C36.200 5.700 36.800 4 38 4z",
    "M38 32v8M22 46h32",
)
private val Landing = Symbol(
    0xFF7A4E3A, 0xFFFFFFFF, 0xFFFFFFFF,
    "M30 11l20 7-20 7z",
    "M30 10v32M20 43c8-4 28-4 36 0",
)
/** A world's edge under two bands of air. */
private val Air = Symbol(
    0xFF2B1B14, 0xFFC9865C, 0xFFE9CFAE,
    "M14 52a30 30 0 0 1 48 0z",
    "M9 42a36 36 0 0 1 58 0M10 32a44 44 0 0 1 56 0",
)
private val Orbits = Symbol(
    0xFF05080F, 0xFF8FA6C4, 0xFFFFE1A0,
    dot(38f, 27f, 4.500f) + dot(60f, 34f, 3f) + dot(24f, 24f, 2f),
    "M38 11c17 0 28 7 28 16s-11 16-28 16S10 36 10 27s11-16 28-16zM38 19c9 0 15 3.500 15 8s-6 8-15 8-15-3.500-15-8 6-8 15-8z",
)
private val Asteroids = Symbol(
    0xFF05080F, 0xFF05080F, 0xFFE2C48F,
    "M28 15l13-3 10 7 3 11-8 11-15 2-11-8-1-11z" + dot(63f, 14f, 1.800f) + dot(12f, 41f, 1.800f) + dot(66f, 42f, 1.400f),
    "M34 23a3 3 0 1 0 .1 0zM43 31a2 2 0 1 0 .1 0z",
)
private val Comets = Symbol(
    0xFF05080F, 0xFF8CECCE, 0xFF8CECCE,
    dot(23f, 36f, 6f),
    "M30 30 62 11M31 35 58 25M26 27 47 9",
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
    "landings" to Landing,
    "orbits" to Orbits,
    "asteroids" to Asteroids,
    "comets" to Comets,
    "atmosphere" to Air,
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
    "commons" to StreetPhotos,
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
    "lib:light_pollution" to LightPollution,
)

fun symbolOf(id: String): Symbol = SYMBOLS[id] ?: Other
