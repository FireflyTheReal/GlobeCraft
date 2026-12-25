package app.globecraft.mobile

import android.Manifest
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.location.Location
import android.net.Uri
import android.os.Handler
import android.os.Looper
import org.json.JSONObject
import java.util.Locale
import java.util.concurrent.Executors
import kotlin.math.abs
import kotlin.math.roundToInt

/** Runs the night sky: whose sky it is, when, how bright cities make it, and what is picked. */
class NightMode(private val app: MainActivity, private val sensors: Sensors) : NightHost {
    private val main = Handler(Looper.getMainLooper())
    /** The sky is worked out off the screen's thread, one at a time. */
    private val worker = Executors.newSingleThreadExecutor()
    private var working = false
    private var again = false
    private var state: NightState? = null
    /** The place was chosen on the map, not the phone's own. */
    private var chosen: String? = null
    private var here = false
    private var ground = 0.0
    private var city: Double? = null
    private var revision = -1
    private var turned = 0L
    val open get() = state != null

    private fun may(permission: String) = app.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED
    private val mayLocate get() = may(Manifest.permission.ACCESS_FINE_LOCATION) || may(Manifest.permission.ACCESS_COARSE_LOCATION)

    /** Opens the sky over the phone's own place; the first time its position is asked for. */
    fun begin() {
        if (open) return
        if (!mayLocate && !app.prefs().getBoolean(ASKED, false)) {
            app.prefs().edit().putBoolean(ASKED, true).apply()
            return app.requestPermissions(arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION), REQUEST_NIGHT)
        }
        // Until the phone knows its place: what the globe looks at.
        begin(app.ui.lat, app.ui.lon, null)
        if (mayLocate) sensors.startLocation()
        sensors.place?.let(::moved)
    }

    /** Opens the sky over a place, [name]d if it was chosen on the map. */
    fun begin(lat: Double, lon: Double, name: String?) {
        if (open) return
        val state = NightState().also { this.state = it }
        chosen = name
        here = false
        state.figures = app.prefs().getBoolean(FIGURES, true)
        state.red = app.prefs().getBoolean(RED, false)
        darkenBars(state.red)
        state.bodyNames = app.resources.getStringArray(R.array.sky_bodies).toList()
        app.globe.call("sky_names")?.let { JSONObject(it) }?.let { names ->
            val stars = names.getJSONArray("stars")
            state.starNames = (0 until stars.length()).associate { stars.getJSONArray(it).run { getInt(0) to getString(1) } }
            state.otherNames = (0 until stars.length()).associate { stars.getJSONArray(it).run { getInt(0) to getString(2) } }
            val figures = names.getJSONArray("constellations")
            state.figureNames = (0 until figures.length()).map { figures.getJSONArray(it).run { getString(0) to getInt(1) } }
        }
        stand(lat, lon)
        app.ui.rest()
        app.ui.night = state
        app.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_LOCKED
        app.keepAwake(true)
        state.following = true
        go()
    }

    override fun endNight() {
        if (!open) return
        app.setPlaying(false)
        halt()
        state = null
        app.ui.night = null
        darkenBars(false)
        app.ui.rest()
        app.globe.call("mountains_end")
        app.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        app.keepAwake(false)
        app.wake()
    }

    /** On again after the app was away. */
    fun go() {
        val state = state ?: return
        if (chosen == null && mayLocate) sensors.startLocation()
        if (state.following) followPhone(true)
        main.removeCallbacks(watch)
        main.post(watch)
    }

    fun halt() {
        main.removeCallbacks(watch)
        sensors.stopOrientation()
    }

    fun held(held: Held) { state?.held = held }

    fun moved(to: Location) {
        val state = state ?: return
        if (chosen != null) return
        val far = FloatArray(1)
        Location.distanceBetween(state.lat, state.lon, to.latitude, to.longitude, far)
        if (here && far[0] < MOVED_METRES) return
        here = true
        stand(to.latitude, to.longitude)
        turnSky()
    }

    private fun stand(lat: Double, lon: Double) {
        val state = state ?: return
        state.lat = lat
        state.lon = lon
        state.where = chosen ?: if (here) String.format(Locale.ROOT, "%.4f, %.4f", lat, lon) else ""
        city = null
        state.here = null
        revision = -1
        app.globe.call("mountains", "lat" to lat, "lon" to lon)
    }

    /** Asks for the land round the place and the light of cities, and lets the sky turn. */
    private val watch = object : Runnable {
        override fun run() {
            val state = state ?: return
            // Dragged, the view needs no sensors.
            if (!state.following) sensors.stopOrientation()
            val land = app.globe.call("mountains_state")?.let { JSONObject(it) }
            if (land != null && land.optInt("revision") != revision) {
                revision = land.optInt("revision")
                state.land = landOf(outlinesOf(GlobeNative.outlines(app.globe.handle) ?: FloatArray(0)))
                land.optDouble("ground_m").takeIf { !it.isNaN() }?.let { ground = it }
            }
            val light = app.globe.call("city_light", "lat" to state.lat, "lon" to state.lon)?.let { JSONObject(it) }
            val asked = light?.optBoolean("loading") ?: false
            if (city == null && light != null && light.has("mcd")) {
                city = light.getDouble("mcd").also { state.here = bortleBy(it) }
                turnSky()
            }
            state.note = when {
                chosen == null && !here -> app.getString(R.string.mountains_elsewhere)
                city == null && !asked && state.bortle == null -> app.getString(R.string.sky_light_unknown)
                else -> null
            }
            if (System.currentTimeMillis() - turned > TURN_MS) turnSky()
            tellArticle()
            main.postDelayed(this, if (asked || land?.optBoolean("loading") == true || awaited != null) LOADING_MS else RESTING_MS)
        }
    }

    override fun turnSky() {
        val state = state ?: return
        if (working) { again = true; return }
        working = true
        again = false
        turned = System.currentTimeMillis()
        val at = turned / 1000.0 + app.ui.offset
        val (lat, lon) = state.lat to state.lon
        val (high, glow) = ground to (state.bortle?.let(::cityLight) ?: city ?: 0.0)
        worker.execute {
            val sky = GlobeNative.nightSky(lat, lon, high, at, glow)?.takeIf { it.isNotEmpty() }?.let(::SkyNow)
            main.post {
                working = false
                val now = this.state ?: return@post
                if (sky != null) now.sky = sky
                now.picked?.let { if (awaited == null) now.card = card(it, now.card) }
                if (again) turnSky()
            }
        }
    }

    override fun followPhone(on: Boolean) {
        val state = state ?: return
        if (!on) {
            state.take()
            return sensors.stopOrientation()
        }
        // Without a sensor the finger looks around.
        state.following = sensors.startOrientation(steady = true, without = state.heading)
    }

    override fun showFigures(on: Boolean) {
        state?.figures = on
        app.prefs().edit().putBoolean(FIGURES, on).apply()
    }

    override fun showBortle(bortle: Int?) {
        state?.bortle = bortle
        turnSky()
    }

    override fun showRed(on: Boolean) {
        state?.red = on
        app.prefs().edit().putBoolean(RED, on).apply()
        darkenBars(on)
    }

    /** The clock and the battery above are white: away with them while all is red. */
    private fun darkenBars(on: Boolean) {
        val bars = app.window.insetsController ?: return
        bars.systemBarsBehavior = android.view.WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        val kind = android.view.WindowInsets.Type.statusBars()
        if (on) bars.hide(kind) else bars.show(kind)
    }

    /** Asked for the position: on, with it or without. */
    fun answered() { begin() }

    // --- What is picked -----------------------------------------------------------------

    /** The article awaited, by its title. */
    private var awaited: String? = null

    override fun findInSky(what: InSky): Boolean {
        pickInSky(what)
        val state = state ?: return false
        // The phone is turned by hand, an arrow shows where; under the horizon is nothing to see.
        return !state.following && (state.target?.second ?: -1f) > 0
    }

    override fun pickInSky(what: InSky?) {
        val state = state ?: return
        awaited = null
        crossing = null
        if (what == null) state.target = null
        state.picked = what
        state.card = what?.let { card(it, null) }
        if (what == null) return
        awaited = when (what.kind) {
            InSky.Kind.STAR -> app.globe.call("star", "index" to what.index)
            InSky.Kind.FIGURE -> app.globe.call("constellation", "index" to what.index)
            InSky.Kind.BODY -> null
        }?.let { JSONObject(it).words("article") }
        if (what.kind == InSky.Kind.BODY) awaited = app.resources.getStringArray(R.array.sky_articles)[what.index]
        main.removeCallbacks(watch)
        main.post(watch)
    }

    /** The article's beginning, once it is there. */
    private fun tellArticle() {
        val title = awaited ?: return
        val answer = app.globe.call("article", "title" to title)?.let { JSONObject(it) } ?: return
        awaited = null
        val card = state?.card ?: return
        state?.card = SkyCard(card.title, card.sub, card.lines, answer.words("text"), answer.words("url"))
    }

    /** When what is picked next passes the horizon (Unix seconds, 0 if it does not), reckoned at [at]. */
    private class Crossing(val at: Double, val next: Double, val rising: Boolean)
    private var crossing: Crossing? = null

    /** Where [what] stands now, seen or not; keeps when it rises or sets. */
    private fun place(what: InSky): Pair<Float, Float> {
        val state = state ?: return 0f to 0f
        val at = System.currentTimeMillis() / 1000.0 + app.ui.offset
        // Reckoned anew once the time has moved some way, or passed it.
        val known = crossing?.takeIf { abs(it.at - at) < CROSSING_KEPT_S && (it.next == 0.0 || at < it.next) }
        val answer = JSONObject(app.globe.call(
            "sky_place", "kind" to what.kind.name.lowercase(Locale.ROOT), "index" to what.index,
            "lat" to state.lat, "lon" to state.lon, "unix" to at, "crossing" to (known == null),
        ) ?: return 0f to 0f)
        if (known == null) crossing = Crossing(at, answer.number("next") ?: 0.0, answer.optBoolean("rising"))
        return answer.getDouble("bearing").toFloat() to answer.getDouble("up").toFloat()
    }

    private fun clock(unix: Double) = android.text.format.DateFormat.getTimeFormat(app).format(java.util.Date((unix * 1000).toLong()))

    /** What is known of [what], where it stands now; the article is kept from [before]. */
    private fun card(what: InSky, before: SkyCard?): SkyCard? {
        val state = state ?: return null
        val sky = state.sky ?: return before
        val points = app.resources.getStringArray(R.array.compass_points)
        val place = place(what)
        val (bearing, up) = place
        state.target = place
        val stands = listOfNotNull(
            if (up < 0) app.getString(R.string.sky_below) else app.getString(R.string.sky_stands, up.roundToInt(), way(bearing, points)),
            crossing?.takeIf { it.next > 0 }?.let { app.getString(if (it.rising) R.string.sky_rises else R.string.sky_sets, clock(it.next)) },
        ).joinToString(" · ")
        fun told(title: String, sub: String?, vararg lines: String?) = SkyCard(title, sub?.let(::begun), lines.filterNotNull().map(::begun), before?.article, before?.url)
        return when (what.kind) {
            InSky.Kind.FIGURE -> {
                val one = JSONObject(app.globe.call("constellation", "index" to what.index) ?: return null)
                val latin = one.getString("latin").takeIf { it != one.getString("name") }
                told(
                    one.getString("name"), listOfNotNull(app.getString(R.string.constellation), latin).joinToString(" · "),
                    one.words("brightest_name")?.let { app.getString(R.string.brightest_star, it) }, stands,
                )
            }
            InSky.Kind.BODY -> {
                val body = sky.bodies.find { it.kind == what.index } ?: return null
                val far = if (body.km >= 1e6) app.getString(R.string.sky_far_millions, "%,d".format((body.km / 1e6).roundToInt()))
                else app.getString(R.string.sky_far_km, "%,d".format((body.km / 100).roundToInt() * 100))
                val lit = if (what.index == MOON) app.getString(R.string.moon_lit, (body.lit * 100).roundToInt()) else null
                val faint = app.getString(R.string.sky_hidden).takeIf { up > 0 && body.over <= 0 }
                told(state.bodyNames[what.index], listOfNotNull(lit, far).joinToString(" · "), faint, stands)
            }
            InSky.Kind.STAR -> {
                val star = JSONObject(app.globe.call("star", "index" to what.index) ?: return null)
                val seen = sky.stars.any { it.index == what.index && it.over > 0 }
                val name = star.words("name")
                val letter = star.words("letter")?.let { "$it ${star.optString("code")}" }
                told(
                    name ?: letter ?: "HIP ${star.optInt("hipparcos")}",
                    listOfNotNull(kind(star), star.words("constellation")).joinToString(" · "),
                    star.number("light_years")?.let { app.getString(R.string.star_far, figures(it)) },
                    listOfNotNull(
                        star.number("suns")?.let { app.getString(R.string.star_suns, figures(it)) },
                        star.number("kelvins")?.let { app.getString(R.string.star_hot, "%,d".format(((it - 273) / 100).roundToInt() * 100)) },
                    ).joinToString(" · ").ifEmpty { null },
                    listOfNotNull(
                        letter.takeIf { name != null }, app.getString(R.string.star_magnitude, "%.1f".format(star.getDouble("magnitude"))),
                        app.getString(R.string.sky_hidden).takeIf { up > 0 && !seen },
                    ).joinToString(" · "),
                    stands,
                )
            }
        }
    }

    /** A line begins with a capital; a star's Greek letter stays as it is. */
    private fun begun(line: String) = if (line.first() in 'a'..'z' || line.first() == 'à') line.replaceFirstChar { it.uppercase() } else line

    private fun JSONObject.number(key: String) = if (isNull(key)) null else optDouble(key).takeIf { !it.isNaN() }

    /** Two or three figures are enough: 548, 4.2, 88,000, 0.017. */
    private fun figures(value: Double): String {
        if (value == 0.0) return "0"
        val step = Math.pow(10.0, Math.floor(Math.log10(abs(value))) - (if (value >= 100) 2 else 1))
        val round = Math.round(value / step) * step
        return if (round >= 100) "%,d".format(round.roundToInt()) else if (round >= 10) "%.0f".format(round) else if (round >= 1) "%.1f".format(round) else java.math.BigDecimal(round).round(java.math.MathContext(2)).let { String.format("%." + (it.scale().coerceIn(1, 5)) + "f", it.toDouble()) }
    }

    /** Its kind in words: "Red supergiant". */
    private fun kind(star: JSONObject): String {
        val kinds = app.resources.getStringArray(R.array.star_kinds)
        val kind = kinds[listOf("main", "subgiant", "giant", "supergiant").indexOf(star.getString("kind")).coerceAtLeast(0)]
        val colour = app.resources.getStringArray(R.array.star_colours).getOrNull(star.optInt("colour", -1)) ?: return kind.replaceFirstChar { it.uppercase() }
        return app.getString(R.string.star_kind, colour, kind).replaceFirstChar { it.uppercase() }
    }

    override fun openArticle(url: String) { runCatching { app.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) } }

    companion object {
        const val REQUEST_NIGHT = 4
        private const val ASKED = "night_asked"
        private const val FIGURES = "night_figures"
        private const val RED = "night_red"
        /** The sky is another this far on. */
        private const val MOVED_METRES = 500f
        /** Now, it turns this often: a fiftieth of a degree. */
        private const val TURN_MS = 5_000L
        private const val CROSSING_KEPT_S = 600.0
        private const val LOADING_MS = 300L
        private const val RESTING_MS = 1_000L
    }
}
