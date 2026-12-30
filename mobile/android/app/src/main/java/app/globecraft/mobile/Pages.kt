package app.globecraft.mobile

import android.app.AlertDialog
import android.view.HapticFeedbackConstants
import android.widget.EditText
import android.widget.FrameLayout
import org.json.JSONArray
import org.json.JSONObject
import java.text.DateFormat
import java.util.Date
import kotlin.math.roundToInt

/*
 * The trays' pages: settings, keys and terrain models, the user's places, a file's
 * places, passes and an airport's board. Each is plain lines the pill's tray draws.
 */

internal fun MainActivity.open(page: Page) {
    ui.rest()
    ui.page = page
}

/** Shows [page] again if it is the one open (its switches have moved). */
private fun MainActivity.renew(key: String, page: () -> Page) {
    if (ui.page?.key == key) ui.page = page()
}

/** Which street-level photos show: a page of its own, from the card where a road is chosen. */
internal fun MainActivity.photosPage(): Page {
    val choice = street.choice
    val again = { renew(PHOTOS_PAGE) { photosPage() } }
    val years = listOf(0) + (java.time.LocalDate.now().year downTo FIRST_PHOTO_YEAR)
    return Page(PHOTOS_PAGE, getString(R.string.which_photos), listOf(
        Line.Toggle(getString(R.string.only_round), choice.round) { street.choose(choice.copy(round = it)); again() },
        Line.Heading(getString(R.string.photos_since)),
        Line.Several(years.map { year -> Act(if (year == 0) getString(R.string.any_year) else "$year") { street.choose(choice.copy(since = year)); again() } }, years.indexOf(choice.since)),
        Line.Go(Act(getString(R.string.own_photos), Icons.ADD) { showOwnPhotos() }, further = true),
    ))
}

private const val PHOTOS_PAGE = "photos"
private const val FIRST_PHOTO_YEAR = 2014

/** The words of a switch by its option's key. */
private val GLOBE_OPTIONS = listOf(
    "atmosphere" to R.string.atmosphere, "coastlines" to R.string.coastlines,
    "municipal" to R.string.municipal, "grid" to R.string.grid,
)
private val TERRAIN_OPTIONS = listOf("seafloor" to R.string.seafloor, "surface" to R.string.surface_models)

internal const val SETTINGS_PAGE = "settings"

/** How much the view may take in from top to bottom: 20 to 100 degrees, as on the desktop. */
private const val LEAST_VIEW_DEG = 20
private const val VIEW_STEP_DEG = 5
private const val VIEW_STEPS = 16

internal fun MainActivity.showSettings() = open(settings())

private fun MainActivity.settings(): Page {
    val options = JSONObject(globe.call("globe_options") ?: "{}")
    val again = { renew(SETTINGS_PAGE) { settings() } }
    val lines = mutableListOf<Line>()
    lines += Line.Go(Act(getString(R.string.language), Icons.LANGUAGE) { open(languages()) }, further = true, value = languageName())
    lines += Line.Go(Act(getString(R.string.quick_buttons), Icons.QUICK) { open(quickPage()) }, further = true)
    lines += Line.Heading(getString(R.string.moving_section))
    lines += Line.Slide(
        getString(R.string.motion_quality), getString(R.string.smoother), getString(R.string.sharper),
        // A quarter to the whole, in quarters.
        (prefs().getFloat("motion", 0.5f) * 4 - 1) / 3, steps = 2,
    ) { value ->
        val share = ((value * 3).roundToInt() + 1) / 4f
        globe.call("motion_quality", "share" to share.toDouble())
        prefs().edit().putFloat("motion", share).apply()
    }
    val degrees = { share: Float -> LEAST_VIEW_DEG + (share * VIEW_STEPS).roundToInt() * VIEW_STEP_DEG }
    lines += Line.Slide(
        getString(R.string.field_of_view), "$LEAST_VIEW_DEG°", "${degrees(1f)}°",
        (globe.call("field_of_view")?.let { JSONObject(it).optDouble("deg") } ?: 45.0).toFloat().minus(LEAST_VIEW_DEG) / (degrees(1f) - LEAST_VIEW_DEG),
        steps = VIEW_STEPS - 1, say = { "${degrees(it)}°" },
    ) { value ->
        globe.call("field_of_view", "deg" to degrees(value))
        prefs().edit().putInt("field_of_view", degrees(value)).apply()
        refreshMarkers()
        wake()
    }
    lines += Line.Slide(
        getString(R.string.follow_smooth), "0 %", "100 %", Smoothness.of(this), steps = 19, say = ::percent,
    ) { value -> Smoothness.set(this, value) }
    lines += Line.Toggle(getString(R.string.look_around), looksAround()) { setLookAround(it); again() }
    lines += Line.Toggle(getString(R.string.less_motion), prefs().getBoolean(LESS_MOTION, false)) {
        prefs().edit().putBoolean(LESS_MOTION, it).apply()
        moveLess()
        again()
    }
    lines += Line.Heading(getString(R.string.globe_section))
    lines += Line.Slide(
        getString(R.string.exaggeration), "0.5×", "5×",
        ((options.optDouble("exaggeration", 1.0) - 0.5) / 4.5).toFloat(), steps = 8, say = { "${0.5 + (it * 9).roundToInt() / 2.0}×" },
    ) { value -> setGlobeOption("exaggeration", 0.5 + (value * 9).roundToInt() / 2.0) }
    for ((key, label) in GLOBE_OPTIONS) {
        lines += Line.Toggle(getString(label), options.optBoolean(key, key == "atmosphere")) { setGlobeOption(key, it); again() }
    }
    for ((code, label) in TERRAIN_OPTIONS) {
        lines += Line.Toggle(getString(label), options.optBoolean(code)) { setTerrain(code, it); again() }
    }
    lines += Line.Go(Act(getString(R.string.terrain_models)) { open(terrainModels()) }, further = true)
    lines += Line.Toggle(getString(R.string.triangles), onChip(TRIANGLES_ON_CHIP)) { setOnChip(TRIANGLES_ON_CHIP, it); again() }
    lines += Line.Note(getString(R.string.triangles_help))
    lines += Line.Toggle(getString(R.string.worlds_gpu), onChip(WORLDS_ON_CHIP)) { setOnChip(WORLDS_ON_CHIP, it); again() }
    lines += Line.Note(getString(R.string.worlds_gpu_help))
    lines += Line.Go(Act(getString(R.string.keys)) { open(keys()) }, further = true)
    lines += Line.Heading(getString(R.string.app_icon))
    lines += Line.Choice(
        listOf(R.string.icon_globe, R.string.icon_flower, R.string.icon_mac).map(::getString),
        LAUNCHER_ICONS.indexOf(currentIcon()),
    ) { setIcon(LAUNCHER_ICONS[it]); again() }
    lines += Line.Heading(getString(R.string.share_section))
    lines += Line.Go(Act(getString(R.string.share_picture), Icons.SHARE) { sharePicture() })
    lines += Line.Go(Act(getString(R.string.share_log), Icons.FILE) { shareLog() })
    lines += Line.Toggle(getString(R.string.statistics), showsStatistics()) { showStatistics(it); again() }
    lines += Line.Go(Act(getString(R.string.welcome_again)) { ui.rest(); ui.welcome = true })
    lines += Line.Go(Act(getString(R.string.credits)) { open(credits(::showSettings)) }, further = true)
    return Page(SETTINGS_PAGE, getString(R.string.settings), lines)
}

private const val LESS_MOTION = "less_motion"

/** The globe jumps instead of flying and gliding if that is set here, or animations are off for the whole phone. */
internal fun MainActivity.moveLess() {
    val still = android.provider.Settings.Global.getFloat(contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    globe.call(LESS_MOTION, "on" to (still || prefs().getBoolean(LESS_MOTION, false)))
}

private fun MainActivity.terrainModels(): Page {
    val list = JSONArray(globe.call("terrain_sources") ?: "[]")
    return Page("terrain", getString(R.string.terrain_models), (0 until list.length()).map { n ->
        val source = list.getJSONObject(n)
        Line.Toggle(source.optString("name"), source.optBoolean("on")) { on ->
            setTerrain(source.getString("code"), on)
            renew("terrain") { terrainModels() }
        }
    }, back = ::showSettings)
}

private fun MainActivity.keys() = Page(
    "keys", getString(R.string.keys),
    listOf(Line.Note(getString(R.string.keys_help))) +
        listOf("openaq" to "OpenAQ", "windy" to "Windy Webcams", "mapillary" to "Mapillary").map { (id, name) ->
            Line.Go(Act(name) { askKey(id, name) }, further = true)
        },
    back = ::showSettings,
)

private fun MainActivity.askKey(id: String, name: String) = ask(name, "") { key ->
    globe.call("set_key", "id" to id, "key" to key.trim())
    ui.revision++
}

internal fun MainActivity.credits(back: (() -> Unit)? = null) =
    Page("credits", getString(R.string.credits), listOf(Line.Note(layersNow().optString("credits")), Line.Note("${getString(R.string.night_sky)}: $NIGHT_CREDITS")), back)

/** Whose work the night sky is drawn from (`assets/stars/README.md`). */
private const val NIGHT_CREDITS = "HYG and AT-HYG Databases, David Nash (CC BY-SA 4.0); OpenNGC, Mattia Verga (CC BY-SA 4.0); ESO, ESA/Hubble, NOIRLab (CC BY 4.0, turned and cut); Moon: NASA SVS, LRO; Mars: USGS; Jupiter: NASA/JPL/Space Science Institute; Saturn: Solar System Scope (CC BY 4.0); JPL Horizons; d3-celestial, © 2015 Olaf Frohn (BSD-3-Clause); VIIRS, EOG, Hengl et al. (CC BY 4.0); NASA SVS; Wikipedia (CC BY-SA 4.0)"

/** A line of text asked for in a dialog. */
private fun MainActivity.ask(title: String, suggested: String, done: (String) -> Unit) {
    val field = EditText(this).apply {
        setText(suggested)
        setSelectAllOnFocus(true)
        isSingleLine = true
    }
    AlertDialog.Builder(this)
        .setTitle(title)
        .setView(FrameLayout(this).apply { setPadding(dp(20f), dp(8f), dp(20f), 0); addView(field) })
        .setPositiveButton(R.string.save) { _, _ -> done(field.text.toString()) }
        .setNegativeButton(android.R.string.cancel, null)
        .show()
}

// --- My places ----------------------------------------------------------------------

internal fun MainActivity.myPlaces(): Page {
    val places = JSONArray(globe.call("my_places") ?: "[]")
    val lines: List<Line> = if (places.length() == 0) listOf(Line.Note(getString(R.string.my_places_none))) else {
        (0 until places.length()).flatMap { n ->
            val place = places.getJSONObject(n)
            val name = place.optString("name")
            listOf(Line.Go(Act(name, Icons.MARK) {
                ui.rest()
                goTo(place.getDouble("lat"), place.getDouble("lon"), place.getDouble("alt"), place.getString("world"))
                pickPlace(name, place.words("there"), place.getDouble("lat"), place.getDouble("lon"), kept = n)
            }, value = place.words("there")))
        }
    }
    return Page("places", getString(R.string.my_places), lines)
}

internal fun MainActivity.askPlaceName(suggested: String, lat: Double, lon: Double, done: () -> Unit) =
    ask(getString(R.string.save_place), suggested) { name ->
        globe.call("save_place", "name" to name, "lat" to lat, "lon" to lon)
        feel(HapticFeedbackConstants.CONFIRM)
        refreshMarkers()
        done()
    }

/** Removes one of my places once confirmed. */
internal fun MainActivity.removePlace(index: Int, name: String) {
    AlertDialog.Builder(this)
        .setMessage(getString(R.string.remove_place, name))
        .setPositiveButton(R.string.remove) { _, _ ->
            globe.call("remove_place", "index" to index)
            letGo()
            refreshMarkers()
        }
        .setNegativeButton(android.R.string.cancel, null)
        .show()
}

/** A file's places and tours, flown to by their names. */
internal fun MainActivity.showPlaces(places: JSONArray, tours: JSONArray?) {
    val lines = mutableListOf<Line>()
    if (tours != null && tours.length() > 0) {
        lines += Line.Heading(getString(R.string.tours))
        for (n in 0 until tours.length()) {
            lines += Line.Go(Act(tours.optString(n), Icons.ON) { ui.rest(); globe.call("play_tour", "index" to n); wake() })
        }
        lines += Line.Heading(getString(R.string.places))
    }
    for (n in 0 until places.length()) {
        val place = places.getJSONObject(n)
        lines += Line.Go(Act(place.optString("name"), Icons.PIN) {
            goTo(place.getDouble("lat"), place.getDouble("lon"), place.getDouble("alt"), place.getString("world"))
            // Its own dot marks it, and the list stays open: no pin that nothing takes away.
            globe.call("clear_pin")
        })
    }
    places.optJSONObject(0)?.let { first ->
        goTo(first.getDouble("lat"), first.getDouble("lon"), maxOf(first.getDouble("alt"), 50.0), first.getString("world"))
        globe.call("clear_pin")
    }
    open(Page("file", getString(R.string.places), lines))
    refreshMarkers()
}

// --- Passes and boards --------------------------------------------------------------

internal fun MainActivity.askPasses() {
    globe.call("station_passes")
    open(Page("passes", getString(R.string.passes), listOf(Line.Note(getString(R.string.passes_loading)))))
    wake()
}

internal fun MainActivity.showPasses(answer: JSONObject) {
    val passes = answer.getJSONArray("passes")
    val lines = mutableListOf<Line>()
    if (answer.has("error")) lines += Line.Note(answer.getString("error"))
    else if (passes.length() == 0) lines += Line.Note(getString(R.string.passes_none))
    val day = DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT)
    val time = DateFormat.getTimeInstance(DateFormat.SHORT)
    for (n in 0 until passes.length()) {
        val pass = passes.getJSONObject(n)
        val line = getString(
            R.string.pass_line,
            day.format(Date((pass.getDouble("rise") * 1000).toLong())),
            time.format(Date((pass.getDouble("set") * 1000).toLong())),
            pass.getDouble("peak_deg").roundToInt(),
        )
        lines += Line.Note(if (pass.optBoolean("visible")) "$line\n${getString(R.string.pass_visible)}" else line)
    }
    open(Page("passes", "${getString(R.string.passes)}: ${answer.optString("name")}", lines))
}

/** An airport's board: the flights near it, arriving then leaving; a tap picks one. */
internal fun MainActivity.showBoard(board: JSONObject) {
    val lines = mutableListOf<Line>()
    val flights = board.optJSONArray("flights") ?: JSONArray()
    if (board.has("error")) lines += Line.Note(board.getString("error"))
    else if (flights.length() == 0) lines += Line.Note(getString(R.string.board_none))
    for (arriving in listOf(true, false)) {
        val these = (0 until flights.length()).map { flights.getJSONObject(it) }.filter { it.optBoolean("arriving") == arriving }
        if (these.isEmpty()) continue
        lines += Line.Heading(getString(if (arriving) R.string.arrivals else R.string.departures))
        for (flight in these) {
            val height = if (flight.isNull("alt_ft")) getString(R.string.on_ground) else "${(flight.getDouble("alt_ft") * METRES_PER_FOOT).roundToInt()} m"
            lines += Line.Go(Act("${flight.optString("callsign")}, ${flight.optString("other")}, $height") {
                ui.rest()
                pickPlane(flight.optString("hex"))
                follow("plane:" + flight.optString("hex"))
            })
        }
    }
    open(Page("board", board.optString("code"), lines))
}

internal const val METRES_PER_FOOT = 0.3048
/** The manifest's launcher icons, the default first. */
internal val LAUNCHER_ICONS = listOf("IconGlobe", "IconFlower", "IconMac")
