package app.globecraft.mobile

import android.content.Intent
import android.net.Uri
import android.view.HapticFeedbackConstants
import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale
import kotlin.math.roundToInt

/*
 * What is picked on the globe, as the pill's card: a place, a ship or an aircraft (kept
 * up to date, its trip on the ruler), a point of a feed; and the measured line.
 */

/** A JSON text, or null when it is missing, null or empty. */
internal fun JSONObject.words(key: String): String? = if (isNull(key)) null else optString(key).takeIf { it.isNotEmpty() }

internal fun JSONArray?.lines(): List<String> = this?.let { list -> (0 until list.length()).map { list.optString(it) } } ?: emptyList()

/**
 * A tap on the globe: a point of the measured line, or what stands there. On open
 * ground it closes what is open: a tray, a page or the pane first, then the card.
 */
internal fun MainActivity.tapGlobe(x: Float, y: Float) {
    if (street.open) return street.tapMap(x, y)
    if (ui.area != null) return
    keepPicked()
    if (ui.measured != null) {
        if (ui.pane != Pane.CLOSED || ui.page != null) return ui.rest()
        globe.call("measure_add", "x" to x, "y" to y)
        feel(HapticFeedbackConstants.CLOCK_TICK)
        refreshMeasure()
        return
    }
    val choosing = ui.card?.id == STREET_CARD
    val marker = globe.call("marker_at", "x" to x, "y" to y)?.let { JSONObject(it) }
    // Who walks goes there, unless into a photo.
    if (marker?.words("photo") == null && globe.call("walk_to", "x" to x, "y" to y)?.let { JSONObject(it).optBoolean("ok") } == true) {
        feel(HapticFeedbackConstants.CLOCK_TICK)
        return wake()
    }
    // Choosing where to stand: a road with photos, else what is touched.
    if (marker == null || choosing && marker.words("photo") == null) {
        val place = blueRoad(x, y, ROAD_REACH_DP) ?: if (choosing) globe.call("pick", "x" to x, "y" to y)?.let { JSONObject(it) } else null
        if (place != null) return unlessTappedAgain { standOnStreet(place.getDouble("lat"), place.getDouble("lon")) }
        if (choosing) return
    }
    if (marker == null) return if (ui.opened) ui.rest() else letGoUnlessTappedAgain()
    feel(HapticFeedbackConstants.CLOCK_TICK)
    when (marker.optString("k")) {
        "plane" -> pickPlane(marker.optString("hex"))
        "info" -> marker.words("photo")?.let { street.begin(marker.optDouble("lat"), marker.optDouble("lon"), it) } ?: marker.words("ship")?.let { pickShip(it, marker) } ?: pickInfo(marker)
        "station" -> askPasses()
        "world" -> pickThere(marker.optInt("index"), fly = false)
        "space" -> pickThing(marker.optString("id"))
        "place" -> pickPlace(marker.optString("name"), marker.words("desc"), marker.optDouble("lat"), marker.optDouble("lon"),
            kept = if (marker.isNull("mine")) null else marker.optInt("mine"))
    }
}

/** A card takes the place of the one before, whose trip and pin go. */
internal fun MainActivity.pick(card: Card, open: Boolean = false) {
    ui.rest()
    if (ui.card?.id == STREET_CARD) showStreets(false)
    ui.card = card
    if (open) ui.tray = Tray.FACTS
}

internal fun MainActivity.link(url: String?, says: String = getString(R.string.open_link)): Act? = url?.takeIf { it.startsWith("http") }?.let {
    Act(says, Icons.OUT) { runCatching { startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(it))) } }
}

// --- Places -------------------------------------------------------------------------

/** The place under a finger held on the globe. */
internal fun MainActivity.holdGlobe(x: Float, y: Float) {
    if (street.open || ui.area != null || ui.measured != null) return
    val place = globe.call("pick", "x" to x, "y" to y)?.let { JSONObject(it) } ?: return
    feel(HapticFeedbackConstants.LONG_PRESS)
    if (place.optBoolean("world")) return holdThere(place)
    val country = place.words("country")
    val town = place.words("town")
    val metres = if (place.isNull("elevation_m")) null else "%,d m".format(place.getDouble("elevation_m").roundToInt())
    val (lat, lon) = place.getDouble("lat") to place.getDouble("lon")
    letGo()
    globe.call("set_pin", "lat" to lat, "lon" to lon)
    pickPlace(
        town ?: country ?: getString(R.string.place),
        listOfNotNull(country.takeIf { town != null }, metres, place.words("local_time")).joinToString(", ").ifEmpty { null },
        lat, lon, open = true,
    )
    refreshMarkers()
}

/** [kept]: which of my places it is, if it is one. */
internal fun MainActivity.pickPlace(name: String, about: String?, lat: Double, lon: Double, open: Boolean = false, kept: Int? = null) {
    val spot = String.format(Locale.ROOT, "%.5f, %.5f", lat, lon)
    lateinit var card: (Boolean) -> Card
    card = { saved ->
        Card(
            id = "place", title = name, sub = about ?: spot, lines = listOfNotNull(about?.let { spot }),
            main = when {
                kept != null -> Act(getString(R.string.remove)) { removePlace(kept, name) }
                saved -> Act(getString(R.string.saved)) {}
                else -> Act(getString(R.string.save)) { askPlaceName(name, lat, lon) { if (ui.card?.title == name) ui.card = card(true) } }
            },
            mainOn = saved && kept == null,
            acts = listOf(
                Act(getString(R.string.closer), Icons.NEAR) { goTo(lat, lon, maxOf(ui.height / 4, 0.3), ui.away?.id ?: EARTH) },
                Act(getString(R.string.measure), Icons.RULER) { startMeasure(lat to lon) },
            ) + if (ui.away != null) emptyList() else listOf(
                Act(getString(R.string.street_view), Icons.FIGURE) { chooseStreet(lat to lon) },
                Act(getString(R.string.photo_look), Icons.CAMERA) { street.lookAt(lat, lon, name) },
                Act(getString(R.string.view_from_here), Icons.EYE) { standAt(lat, lon, name, about) },
                Act(getString(R.string.night_sky), Icons.DIPPER) { night.begin(lat, lon, name) },
                Act(getString(R.string.seen_from_here), Icons.MOUNTAINS) {
                    globe.call("viewshed", "lat" to lat, "lon" to lon)
                    wake()
                    showViewshed()
                },
                Act(getString(R.string.share), Icons.SHARE) {
                    shareText("$spot\nhttps://www.openstreetmap.org/?mlat=%.5f&mlon=%.5f".format(Locale.ROOT, lat, lon), name)
                },
            ),
        )
    }
    pick(card(false), open)
}

/** Goes to a place and looks over the land from there; letting its card go leads back. */
internal fun MainActivity.standAt(lat: Double, lon: Double, name: String, about: String?) {
    letGo()
    if (globe.call("stand", "lat" to lat, "lon" to lon)?.let { JSONObject(it).optBoolean("ok") } != true) return
    pick(Card(
        id = STAND_CARD, title = name, sub = getString(R.string.stand_help), lines = listOfNotNull(about),
        main = Act(getString(R.string.back)) { letGo() },
        acts = listOf(Act(getString(R.string.look_around), Icons.LOOK) { setLookAround(!looksAround()) }),
    ))
    wake()
}

/**
 * Street view begins on the map: the roads with photos show in blue, and a touch on one
 * stands there. [near]: a place to look for them at.
 */
internal fun MainActivity.chooseStreet(near: Pair<Double, Double>? = null) {
    letGo()
    showStreets(true)
    // Without a place the map stays as it is: where to look is the user's to choose (Julien, 30 Dec 2026).
    near?.let { goTo(it.first, it.second, minOf(ui.height, NEAR_PLACE_KM)) }
    pick(streetCard())
    wake()
}

/** Tells what to do next as the camera comes near enough for roads to show, or leaves. */
internal fun MainActivity.tellStreets() {
    if (ui.card?.id == STREET_CARD && ui.card?.sub != streetsSay()) ui.card = streetCard()
}

private fun MainActivity.streetsSay() = getString(if (ui.height > ROADS_BELOW_KM) R.string.street_closer else R.string.street_choose)

private fun MainActivity.streetCard() = Card(
    id = STREET_CARD, title = getString(R.string.street_view), sub = streetsSay(), lines = listOf(getString(R.string.street_about)),
    main = Act(getString(R.string.done)) { letGo() },
    acts = listOf(
        Act(getString(R.string.which_photos), Icons.CAMERA) { open(photosPage()) },
        Act(getString(R.string.own_photos), Icons.ADD) { showOwnPhotos() },
    ),
)

/** The place on a blue road by a point of the screen (dp), and where it is on it. */
internal fun MainActivity.blueRoad(x: Float, y: Float, reach: Float) =
    globe.call("street_at", "x" to x, "y" to y, "reach" to reach)?.let { JSONObject(it) }

/** Street view from there; from high up the map comes closer first. */
internal fun MainActivity.standOnStreet(lat: Double, lon: Double) {
    feel(HapticFeedbackConstants.CLOCK_TICK)
    if (ui.height > STAND_FROM_KM) goTo(lat, lon, CHOOSE_AT_KM, pin = false) else street.begin(lat, lon)
}

/** The roads with photos, which come in bit by bit. */
internal fun MainActivity.showStreets(on: Boolean) {
    globe.call("street_choose", "on" to on)
    ui.streets = on
    ui.man = null
    refreshQuick()
    keepLiveMoving(layersNow())
    ui.credits = shortCredits()
    wake()
}

internal const val STREET_CARD = "street"
/** A road is meant by a touch this near. */
internal const val ROAD_REACH_DP = 24f
/** Higher than this a touch comes closer first: a finger covers a whole district. */
private const val STAND_FROM_KM = 6.0
private const val CHOOSE_AT_KM = 1.5
private const val NEAR_PLACE_KM = 0.7
private const val ROADS_BELOW_KM = 290.0

/** Down into the streets' model, where nobody took a photo: a touch on the ground walks there. */
internal fun MainActivity.walkAt(lat: Double, lon: Double) {
    letGo()
    if (globe.call("walk", "lat" to lat, "lon" to lon)?.let { JSONObject(it).optBoolean("ok") } != true) return
    pick(Card(
        id = STAND_CARD, title = getString(R.string.walk), sub = getString(R.string.walk_help), lines = listOf(getString(R.string.walk_about)),
        main = Act(getString(R.string.back)) { letGo() },
        acts = listOf(Act(getString(R.string.look_around), Icons.LOOK) { setLookAround(!looksAround()) }),
    ))
    wake()
}

internal const val STAND_CARD = "stand"

/** What is seen from a place: the share once swept; letting it go clears it. */
internal fun MainActivity.showViewshed() {
    val state = globe.call("viewshed_state")?.let { JSONObject(it) }
    val share = state?.optDouble("seen_share")
    val card = Card(
        id = "viewshed", title = getString(R.string.seen_from_here),
        sub = if (share == null) getString(R.string.viewshed_working) else getString(R.string.viewshed_seen, (share * 100).roundToInt()),
        lines = emptyList(), main = null,
    )
    // Told again while it works: what was opened meanwhile stays open.
    if (ui.card?.id == card.id) ui.card = card else pick(card)
    if (share == null) later(VIEWSHED_ASK_MS) { if (ui.card?.id == "viewshed") showViewshed() }
}

private const val VIEWSHED_ASK_MS = 1_000L

// --- Craft --------------------------------------------------------------------------

/** Rides with a craft until a finger moves the globe. */
internal fun MainActivity.follow(id: String) {
    val ok = globe.call("follow", "id" to id)?.let { JSONObject(it).optBoolean("ok") } == true
    if (!ok) return
    feel(HapticFeedbackConstants.CONFIRM)
    following = id
    refreshPicked()
    wake()
}

private fun MainActivity.followAct(id: String?): Act? = id?.let {
    Act(getString(if (following == it) R.string.following else R.string.follow)) { follow(it) }
}

internal fun MainActivity.pickPlane(hex: String) {
    letGo()
    val card = globe.call("select_plane", "hex" to hex)?.let { JSONObject(it) } ?: return
    pick(craftCard("plane:$hex", card, null))
    refreshPicked()
}

internal fun MainActivity.pickShip(mmsi: String, marker: JSONObject) {
    letGo()
    val card = globe.call("select_ship", "mmsi" to mmsi)?.let { JSONObject(it) } ?: return pickInfo(marker)
    pickedLink = marker.words("url")
    pick(craftCard("ship:$mmsi", card, pickedLink))
    refreshPicked()
}

private fun MainActivity.craftCard(id: String, card: JSONObject, url: String?): Card {
    val lines = card.optJSONArray("lines").lines()
    // An aircraft tells its height and speed under its name, a ship its first line.
    val sub = card.words("sub")
    val follow = card.words("follow")
    return Card(
        id, card.optString("title"), sub ?: lines.firstOrNull(), if (sub == null) lines.drop(1) else lines,
        main = followAct(follow), mainOn = follow != null && following == follow, acts = listOfNotNull(link(url)),
    )
}

/** The picked craft's card and trip as they stand now. */
internal fun MainActivity.refreshPicked(draw: Boolean = true) {
    val card = ui.card ?: return
    val now = when {
        card.id.startsWith("plane:") -> globe.call("plane_card")
        card.id.startsWith("ship:") -> globe.call("ship_card")
        else -> return
    }?.let { JSONObject(it) } ?: return
    ui.card = craftCard(card.id, now, pickedLink)
    ui.trip = globe.call("trip")?.let { trip(JSONObject(it)) }
    // Another time than the trip has is no time of its own.
    ui.trip?.let { trip ->
        val at = System.currentTimeMillis() / 1000.0
        if (ui.offset != 0.0 && (at + ui.offset < trip.start || at + ui.offset > trip.end)) setOffset(0.0, sliding = false)
    }
    if (draw) refreshMarkers()
}

private fun trip(json: JSONObject): Trip {
    val bands = json.getJSONArray("bands")
    return Trip(json.getDouble("start"), json.getDouble("end"), (0 until bands.length()).map { n ->
        val band = bands.getJSONArray(n)
        val colour = if (band.isNull(2)) null else android.graphics.Color.parseColor(band.getString(2))
        Trip.Band(band.getDouble(0), band.getDouble(1), colour)
    })
}

/** A point of a live feed or the library: its name, what is known, and its page. */
internal fun MainActivity.pickInfo(info: JSONObject) {
    letGo()
    val lines = info.optJSONArray("lines").lines()
    val acts = mutableListOf<Act>()
    val norad = info.words("norad")
    norad?.let {
        globe.call("select_satellite", "norad" to norad)
        acts += Act(getString(R.string.passes), Icons.ORBIT) {
            globe.call("satellite_passes", "norad" to norad)?.let { showPasses(JSONObject(it)) }
        }
    }
    info.words("board")?.let { code ->
        acts += Act(getString(R.string.flights), Icons.PLANE) {
            if (globe.call("airport_board", "code" to code)?.let { JSONObject(it).optBoolean("ok") } == true) {
                open(Page("board", code, listOf(Line.Note(getString(R.string.board_loading)))))
                wake()
            }
        }
    }
    link(info.words("url"))?.let { acts += it }
    val follow = info.words("follow")
    pick(
        Card(norad?.let { "sat:$it" } ?: "info", info.optString("title"), lines.firstOrNull(), lines.drop(1), main = followAct(follow), acts = acts),
        open = lines.size > 1 || acts.isNotEmpty(),
    )
    refreshMarkers()
}

// --- Measuring ----------------------------------------------------------------------

/** Each tap on the globe adds a point; [from] is the first, if one is known. */
internal fun MainActivity.startMeasure(from: Pair<Double, Double>? = null) {
    letGo()
    ui.rest()
    from?.let { (lat, lon) -> globe.call("measure_from", "lat" to lat, "lon" to lon) }
    ui.profileAt = 0.5f
    ui.profileHeight = null
    ui.measured = Measured(0, "", null, emptyList(), closed = false, sight = false)
    refreshMeasure()
}

/** Reads the line again; its heights, too, until all have loaded. */
internal fun MainActivity.refreshMeasure() {
    val before = ui.measured ?: return
    val state = globe.call("measure")?.let { JSONObject(it) } ?: return
    val km = state.optDouble("km")
    val length = if (km < 1) "${(km * 1000).roundToInt()} m" else "%,.2f km".format(km)
    val area = if (state.isNull("area_km2")) null else state.getDouble("area_km2").let {
        if (it < 1) "${(it * 1e6).roundToInt()} m²" else "%,.2f km²".format(it)
    }
    val profile = state.optJSONObject("profile")
    val list = profile?.optJSONArray("h")
    val heights = list?.let { (0 until it.length()).map { n -> if (it.isNull(n)) null else it.getDouble(n).toFloat() } } ?: emptyList()
    val climbs = profile?.takeIf { !it.isNull("ascent_m") }?.let {
        getString(R.string.up_and_down, it.getDouble("ascent_m").roundToInt(), it.getDouble("descent_m").roundToInt())
    }
    ui.measured = Measured(
        state.optInt("points"), listOfNotNull(length, area).joinToString(", "),
        climbs ?: if (state.optInt("points") > 1) getString(R.string.heights_loading) else null,
        heights, state.optBoolean("closed"), before.sight,
    )
    if (heights.isEmpty()) ui.profileHeight = null else if (heights.any { it == null }) later(HEIGHTS_ASK_MS) { refreshMeasure() }
    refreshMarkers()
}

private const val HEIGHTS_ASK_MS = 1_000L
