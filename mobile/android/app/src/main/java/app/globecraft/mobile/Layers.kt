package app.globecraft.mobile

import org.json.JSONArray
import org.json.JSONObject

/*
 * The side pane's layers: the base maps, the globe's own, and the desktop's live feeds
 * and Data Sources library, gathered into groups; each kept for the next start.
 */

/** The globe's own layers (the layer's key and its name) in the pane's groups. */
private val GLOBE_LAYERS = listOf(
    "labels" to R.string.names, "borders" to R.string.borders, "relief" to R.string.relief,
    "buildings" to R.string.buildings, "trees" to R.string.trees, "sunlight" to R.string.sunlight,
    "night_lights" to R.string.night_lights, "clouds" to R.string.clouds, "stars" to R.string.stars,
)
private val LIVE_LAYERS = listOf("aircraft" to R.string.aircraft, "station" to R.string.station)
/** Aircraft and satellites at their real height, or on the ground below them. */
internal const val HEIGHTS = "heights"
private val WEATHER_LAYERS = listOf("radar" to R.string.radar)

/** The catalogue's groups in the pane's; storms, flashes and air are weather here. */
private fun paneGroup(id: String, group: String) = when {
    id in listOf("cyclones", "lightning", "air_quality", "lib:gibs_imerg") -> "weather"
    id == "marine" -> "sea"
    id == "lib:aerosols" -> "hazards"
    group == "sky" -> "globe"
    group == "map" -> "details"
    group == "ocean" -> "sea"
    else -> group
}

internal fun MainActivity.layersNow() = globe.call("layers")?.let { JSONObject(it) } ?: JSONObject()

internal fun MainActivity.layerGroups(): List<LayerGroup> {
    ui.away?.let { return worldLayers(it) }
    val now = layersNow()
    fun own(list: List<Pair<String, Int>>) = list.map { (key, label) ->
        val help = if (key == "aircraft" && now.optBoolean(key)) now.words("aircraft_error") else null
        Layer(key, getString(label), help, now.optBoolean(key)) { setLayer(key, it) }
    }
    val maps = JSONArray(globe.call("basemaps") ?: "[]").let { list ->
        (0 until list.length()).map { n ->
            val map = list.getJSONObject(n)
            val code = map.getString("code")
            Layer("map:$code", map.getString("name"), null, code == now.optString("basemap")) { setLayer("basemap", code) }
        }
    }
    val catalogue = JSONArray(globe.call("catalogue") ?: "[]").let { list ->
        (0 until list.length()).map { list.getJSONObject(it) }
    }.groupBy({ paneGroup(it.getString("id"), it.optString("group")) }) { entry ->
        val id = entry.getString("id")
        Layer(id, entry.optString("name"), entry.words("help"), entry.optBoolean("on")) { setExtra(id, it) }
    }
    fun more(key: String) = catalogue[key].orEmpty()
    return listOf(
        LayerGroup(MAPS, getString(R.string.basemap), maps),
        LayerGroup("globe", getString(R.string.globe_section), own(GLOBE_LAYERS) + more("globe")),
        LayerGroup("live", getString(R.string.group_live), own(LIVE_LAYERS) + more("live") + realHeight()),
        LayerGroup("weather", getString(R.string.group_weather), own(WEATHER_LAYERS) + more("weather")),
        LayerGroup("hazards", getString(R.string.group_hazards), more("hazards")),
        LayerGroup("details", getString(R.string.group_map), more("details")),
        LayerGroup("sea", getString(R.string.group_ocean), more("sea")),
        LayerGroup("earth", getString(R.string.group_earth), more("earth")),
    )
}

private fun MainActivity.realHeight(): Layer {
    val options = JSONObject(globe.call("globe_options") ?: "{}")
    return Layer(HEIGHTS, getString(R.string.real_height), getString(R.string.real_height_help), options.optBoolean(HEIGHTS, true)) {
        setGlobeOption(HEIGHTS, it)
        layersChanged()
    }
}

/** Every layer by name, for search. */
internal fun MainActivity.layerCommands(): List<Command> = layerGroups().flatMap { group ->
    group.layers.map { layer ->
        val name = if (group.key == MAPS) getString(R.string.map_named, layer.name) else layer.name
        Command(name, { layer.on }) { on -> layer.set(on) }
    }
}

/** The layers as they were last time. */
internal fun MainActivity.restoreLayers() {
    prefs().getString("layers", null)?.let { saved ->
        // Layers saved before trees had their own switch: trees came with buildings.
        val layers = JSONObject(saved)
        if (!layers.has("trees")) layers.put("trees", layers.optBoolean("buildings"))
        GlobeNative.call(globe.handle, "set_layers", layers.toString())
    }
    restoreWorldLayers()
    restoreWorldsGpu()
    prefs().getStringSet("extras", emptySet())?.forEach { globe.call("set_extra", "id" to it, "on" to true) }
    prefs().getString("wayback", null)?.toIntOrNull()?.let { globe.call("set_wayback", "index" to it) }
    prefs().getInt("field_of_view", 0).takeIf { it > 0 }?.let { globe.call("field_of_view", "deg" to it) }
    prefs().getString("globe", null)?.let { GlobeNative.call(globe.handle, "set_globe_options", it) }
    // Terrain models, the seafloor and surface models as switched last time.
    prefs().getString("terrain", null)?.let { saved ->
        val terrain = JSONObject(saved)
        for (code in terrain.keys()) globe.call("set_terrain", "code" to code, "on" to terrain.getBoolean(code))
    }
}

/** Sets one layer, kept for next time; the live layers' timers follow. */
internal fun MainActivity.setLayer(key: String, value: Any) {
    globe.call("set_layers", key to value)?.let { prefs().edit().putString("layers", it).apply() }
    if (key == "aircraft" && value == false && ui.card?.id?.startsWith("plane:") == true) letGo()
    layersChanged()
}

/** Turns a live feed or library layer on or off, kept for next time. */
internal fun MainActivity.setExtra(id: String, on: Boolean) {
    globe.call("set_extra", "id" to id, "on" to on)
    val kept = prefs().getStringSet("extras", emptySet())!!.toMutableSet()
    if (on) kept.add(id) else kept.remove(id)
    prefs().edit().putStringSet("extras", kept).apply()
    val picked = mapOf("ships" to "ship:", "satellites" to "sat:")[id]
    if (!on && picked != null && ui.card?.id?.startsWith(picked) == true) letGo()
    layersChanged()
}

/** A globe option (grid, air, borders and coasts), kept for next time. */
internal fun MainActivity.setGlobeOption(key: String, value: Any) {
    globe.call("set_globe_options", key to value)?.let { prefs().edit().putString("globe", it).apply() }
    wake()
}

/** A terrain model, the seafloor or surface models on or off, kept for next time. */
internal fun MainActivity.setTerrain(code: String, on: Boolean) {
    globe.call("set_terrain", "code" to code, "on" to on)
    val kept = JSONObject(prefs().getString("terrain", null) ?: "{}").put(code, on)
    prefs().edit().putString("terrain", kept.toString()).apply()
    wake()
}

/** The pane reads its layers again, the timers and the credits follow. */
internal fun MainActivity.layersChanged() {
    keepLiveMoving(layersNow())
    ui.revision++
    refreshQuick()
    ui.credits = shortCredits()
    wake()
}

/** The credits on one line of the map, the base map's and OpenStreetMap's; a touch shows all. */
internal fun MainActivity.shortCredits(): String {
    val all = layersNow().optString("credits")
    val map = all.lines().first().substringAfter("©", "").trim()
    val first = if (map.isEmpty()) all.lines().first().trim() else "© $map"
    val osm = "OpenStreetMap" in all && "OpenStreetMap" !in first
    return if (osm) "$first; © OpenStreetMap" else first
}
