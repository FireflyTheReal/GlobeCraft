package app.globecraft.mobile

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Rect
import android.view.HapticFeedbackConstants
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.Locale
import kotlin.math.asin
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

/*
 * The Moon, Mars and the others instead of the Earth (crates/globecraft-mobile/src/worlds.rs):
 * the list of them, their cards and places, and what of the controls they have.
 */

/** What is shown instead of the Earth; a small world, in its true shape, and the solar system have no places and layers of the ground. */
class Away(val id: String, /** How long a km of what is drawn is there, km. */ val scale: Double) {
    val small get() = id.startsWith("shape:") || space
    /** The solar system from outside. */
    val space get() = id == SPACE
}

/** The Sun over another world: at [unix] at the zenith over [lat], [lon], going [hourly] degrees eastward an hour. */
data class SunThere(val unix: Double, val lat: Double, val lon: Double, val hourly: Double) {
    constructor(told: JSONArray) : this(told.getDouble(0), told.getDouble(1), told.getDouble(2), told.getDouble(3))

    /** Its height over the horizon of a place at a time, degrees. */
    fun height(at: Double, placeLat: Double, placeLon: Double): Double {
        val apart = Math.toRadians(lon + (at - unix) / 3_600 * hourly - placeLon)
        val (north, over) = Math.toRadians(placeLat) to Math.toRadians(lat)
        return Math.toDegrees(asin(sin(north) * sin(over) + cos(north) * cos(over) * cos(apart)))
    }
}

internal const val EARTH = "earth"
internal const val SPACE = "space"
/** The card of a world, and of one of its places by its number. */
private const val WORLD_CARD = "world"
internal const val PLACE_CARD = "there:"
private const val WORLDS_PAGE = "worlds"
private const val ARTICLE_ASK_MS = 300L
/** An article is waited for this many times. */
private const val ARTICLE_TRIES = 40

internal fun MainActivity.goToWorld(id: String) {
    enterWorld(id)
    ui.rest()
    if (ui.away != null) showWorld()
    wake()
}

/** Shows another world, or the Earth, where one left it, without its card. */
internal fun MainActivity.enterWorld(id: String) {
    if (id == (ui.away?.id ?: EARTH)) return
    letGo()
    if (ui.measured != null) endMeasure()
    if (ui.area != null) setArea(null)
    if (ui.playing) setPlaying(false)
    setLookAround(false)
    following = null
    globe.call("stop_fling")
    globe.call("world", "id" to id)
    tellNote()
}

internal fun MainActivity.leaveWorld() { if (ui.away != null) goToWorld(EARTH) }

private class WorldGroup(val title: String, val worlds: List<Pair<String, String>>)

/** Every world in its group: its id and its name. */
private fun MainActivity.worldList(): List<WorldGroup> {
    val groups = JSONObject(globe.call("worlds") ?: "{}").optJSONArray("groups") ?: JSONArray()
    return (0 until groups.length()).map { n ->
        val group = groups.getJSONObject(n)
        val worlds = group.getJSONArray("worlds")
        WorldGroup(group.getString("title"), (0 until worlds.length()).map { worlds.getJSONObject(it).run { getString("id") to getString("name") } })
    }
}

internal fun MainActivity.worldsPage(): Page {
    val now = ui.away?.id ?: EARTH
    val near = if (now == SPACE) listOf(Line.Heading(getString(R.string.go_to)), Line.Several(spacePlaces(), -1)) else emptyList()
    return Page(WORLDS_PAGE, getString(R.string.other_worlds), near + worldList().flatMap { group ->
        listOf(
            Line.Heading(group.title),
            Line.Several(group.worlds.map { (id, name) -> Act(name) { goToWorld(id) } }, group.worlds.indexOfFirst { it.first == now }),
        )
    })
}

/** Every world by its name, for search. */
internal fun MainActivity.worldCommands(): List<Command> = worldList().flatMap { it.worlds }.map { (id, name) ->
    Command(name, kind = getString(R.string.world)) { goToWorld(id) }
}

// --- What a world shows -------------------------------------------------------------

private fun MainActivity.worldLayersNow() = JSONObject(globe.call("world_layers") ?: "{}")

/** Sets one layer of all worlds, kept for next time. */
private fun MainActivity.setWorldLayer(key: String, on: Boolean) {
    globe.call("world_layers", key to on)?.let { prefs().edit().putString("world_layers", it).apply() }
    layersChanged()
}

/** What the graphics chip draws only once switched on: the other worlds. */
internal const val WORLDS_ON_CHIP = "worlds_gpu"
/** 3D terrain as triangles: on unless switched off (Julien, 29 Dec 2026: "works great … should be default"). */
internal const val TRIANGLES_ON_CHIP = "triangles"

/** Switches them as last time, but off again what the phone hung over. */
internal fun MainActivity.restoreChip() {
    for ((what, hungText) in listOf(WORLDS_ON_CHIP to R.string.worlds_gpu_hung, TRIANGLES_ON_CHIP to R.string.triangles_hung)) {
        val wanted = onChip(what)
        val hung = JSONObject(globe.call(what, "on" to wanted) ?: "{}").optBoolean("hung")
        if (wanted && hung) {
            setOnChip(what, false)
            toast(getString(hungText))
        }
    }
}

internal fun MainActivity.onChip(what: String) = prefs().getBoolean(what, what == TRIANGLES_ON_CHIP)

internal fun MainActivity.setOnChip(what: String, on: Boolean) {
    prefs().edit().putBoolean(what, on).apply()
    globe.call(what, "on" to on)
    wake()
}

internal fun MainActivity.restoreWorldLayers() {
    prefs().getString("space_layers", null)?.let { GlobeNative.call(globe.handle, "space_layers", it) }
    prefs().getString("world_layers", null)?.let { GlobeNative.call(globe.handle, "world_layers", it) }
}

internal fun MainActivity.worldLayers(away: Away): List<LayerGroup> {
    if (away.space) return listOf(spaceLayers())
    val now = worldLayersNow()
    fun layer(id: String, key: String, name: Int, help: Int? = null) =
        Layer(id, getString(name), help?.let(::getString), now.optBoolean(key)) { setWorldLayer(key, it) }
    return listOf(LayerGroup("globe", ui.place, listOfNotNull(
        if (now.optBoolean("has_relief")) layer("relief", "relief", R.string.relief) else null,
        layer("sunlight", "sunlight", R.string.day_and_night, R.string.day_and_night_help),
        if (now.optBoolean("has_names")) layer("labels", "names", R.string.names) else null,
        if (now.optBoolean("has_landings")) layer("landings", "landings", R.string.landing_sites) else null,
        if (now.optBoolean("has_air")) layer("atmosphere", "air", R.string.atmosphere, R.string.world_air_help) else null,
        if (away.small) null else layer("stars", "stars", R.string.stars_only),
    )))
}

/** The quick buttons that mean something there. */
internal fun MainActivity.quickThere(away: Away): List<Quick> {
    if (away.space) return quickChoices().filter { it.id == "worlds" }
    val now = worldLayersNow()
    fun flip(quick: Quick, key: String): Quick {
        val on = now.optBoolean(key)
        return Quick(quick.id, quick.name, quick.icon, on) { setWorldLayer(key, !on) }
    }
    return quickChoices().mapNotNull { quick ->
        when (quick.id) {
            "worlds" -> quick
            "look", "measure" -> quick.takeUnless { away.small }
            "light" -> flip(quick, "sunlight")
            "relief" -> if (now.optBoolean("has_relief")) flip(quick, "relief") else null
            "names" -> if (now.optBoolean("has_names")) flip(quick, "names") else null
            "stars" -> if (away.small) null else flip(quick, "stars")
            else -> null
        }
    }
}

// --- Cards ----------------------------------------------------------------------------

/** What is known of the world shown; of the solar system, of what the view turns round. */
private fun MainActivity.showWorld() {
    val world = globe.call("world_card")?.let { JSONObject(it) } ?: return
    val card = Card(WORLD_CARD, world.optString("title"), world.words("sub"), world.optJSONArray("lines").lines(),
        main = if (ui.away?.small == false) Act(getString(R.string.sunset_here)) { sunsetThere() } else null)
    pick(card)
    readUp(card, world.words("article"))
}

/** The next sunset in the middle of the view, seen from near the ground. */
private fun MainActivity.sunsetThere() {
    setWorldLayer("sunlight", true)
    setWorldLayer("air", true)
    val sunset = globe.call("world_sunset")?.let { JSONObject(it) } ?: return toast(getString(R.string.no_sunset))
    setPlaying(false)
    letGo()
    setOffset(sunset.getDouble("secs"), sliding = false)
}

/** A place there by its number: its card, and flown to if [fly]. */
internal fun MainActivity.pickThere(index: Int, fly: Boolean) {
    letGo()
    val place = globe.call("world_place", "index" to index, "fly" to fly)?.let { JSONObject(it) } ?: return
    val card = Card(
        "$PLACE_CARD$index", place.optString("title"), place.words("sub"), place.optJSONArray("lines").lines(),
        main = Act(getString(R.string.closer)) { globe.call("world_place", "index" to index); wake() },
    )
    pick(card)
    readUp(card, place.words("article"))
    refreshMarkers()
    wake()
}

/** A finger held on another world: the place it is in, or the bare ground. */
internal fun MainActivity.holdThere(spot: JSONObject) {
    if (!spot.isNull("place")) return pickThere(spot.getInt("place"), fly = false)
    val (lat, lon) = spot.getDouble("lat") to spot.getDouble("lon")
    val metres = if (spot.isNull("elevation_m")) null else "%,d m".format(spot.getDouble("elevation_m").roundToInt())
    letGo()
    globe.call("set_pin", "lat" to lat, "lon" to lon)
    pickPlace(getString(R.string.place), metres ?: ui.place, lat, lon)
    refreshMarkers()
}

// --- The solar system from outside ------------------------------------------------------

private const val THING_CARD = "space:"

private fun MainActivity.spaceLayers(): LayerGroup {
    val now = JSONObject(globe.call("space_layers") ?: "{}")
    fun layer(id: String, key: String, name: Int) = Layer(id, getString(name), null, now.optBoolean(key)) {
        globe.call("space_layers", key to it)?.let { kept -> prefs().edit().putString("space_layers", kept).apply() }
        layersChanged()
    }
    return LayerGroup("globe", ui.place, listOf(
        layer("orbits", "orbits", R.string.orbits), layer("labels", "names", R.string.names),
        layer("asteroids", "asteroids", R.string.asteroids), layer("comets", "comets", R.string.comets),
    ))
}

/** The views of the whole, the Sun and the planets, to fly to. */
private fun MainActivity.spacePlaces(): List<Act> {
    val places = JSONArray(globe.call("space_places") ?: "[]")
    return (0 until places.length()).map { places.getJSONObject(it) }.map { place ->
        Act(place.getString("name")) { goToThing(place.getString("id")) }
    }
}

/** Flies to something of the solar system, or to a view of the whole: that has no card. */
internal fun MainActivity.goToThing(id: String) {
    ui.rest()
    letGo()
    val thing = globe.call("space_go", "id" to id, "fly" to true)?.let { JSONObject(it) }
    if (thing != null) showThing(thing)
    wake()
}

/** Something touched among the planets. */
internal fun MainActivity.pickThing(id: String) {
    letGo()
    showThing(JSONObject(globe.call("space_go", "id" to id, "fly" to false) ?: return))
    refreshMarkers()
    wake()
}

private fun MainActivity.showThing(thing: JSONObject) {
    val id = thing.getString("id")
    val card = Card(
        "$THING_CARD$id", thing.optString("title"), thing.words("sub"), thing.optJSONArray("lines").lines(),
        main = Act(getString(R.string.closer)) { goToThing(id) },
        acts = listOfNotNull(thing.words("world")?.let { world -> Act(getString(R.string.fly_over), Icons.WORLD) { goToWorld(world) } }),
    )
    pick(card)
    readUp(card, thing.words("article"))
}

/** Whether [card] is of something in the solar system. */
internal fun ofSpace(card: Card) = card.id.startsWith(THING_CARD)

/** Adds the beginning of the Wikipedia article [title] to [card] once it is there, if the card still is. */
private fun MainActivity.readUp(card: Card, title: String?, tries: Int = ARTICLE_TRIES) {
    if (title == null || tries == 0 || ui.card?.id != card.id) return
    val answer = globe.call("article", "title" to title)?.let { JSONObject(it) }
        ?: return later(ARTICLE_ASK_MS) { readUp(card, title, tries - 1) }
    ui.card = Card(
        card.id, card.title, card.sub, card.lines + listOfNotNull(answer.words("text")), card.main,
        // The words are Wikipedia's (CC BY-SA 4.0): its name leads to the article.
        acts = card.acts + listOfNotNull(link(answer.words("url"), "Wikipedia, CC BY-SA 4.0")),
    )
}

/** The picture of another world with what lies over it: a small world is nothing but that. */
internal fun saveWorldPicture(file: File, overlay: OverlayView, globe: Bitmap?): Boolean {
    if (overlay.width == 0 || overlay.height == 0) return false
    val picture = Bitmap.createBitmap(overlay.width, overlay.height, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(picture)
    canvas.drawColor(android.graphics.Color.BLACK)
    globe?.let { canvas.drawBitmap(it, null, Rect(0, 0, overlay.width, overlay.height), android.graphics.Paint(android.graphics.Paint.FILTER_BITMAP_FLAG)) }
    overlay.draw(canvas)
    return file.outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
}

internal fun readPicture(file: File): Bitmap? = BitmapFactory.decodeFile(file.absolutePath)
