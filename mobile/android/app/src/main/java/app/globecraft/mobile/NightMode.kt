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
    private var view: android.view.TextureView? = null
    private val camera = BackCamera(app, onFocal = { state?.lens = it }, onFailure = { showCamera(false) })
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
        state.through = app.prefs().getBoolean(THROUGH, true)
        state.red = app.prefs().getBoolean(RED, false)
        darkenBars(state.red)
        state.bodyNames = app.resources.getStringArray(R.array.sky_bodies).toList()
        app.globe.call("sky_names")?.let { JSONObject(it) }?.let { names ->
            val stars = names.getJSONArray("stars")
            state.starNames = (0 until stars.length()).associate { stars.getJSONArray(it).run { getInt(0) to getString(1) } }
            state.otherNames = (0 until stars.length()).associate { stars.getJSONArray(it).run { getInt(0) to getString(2) } }
            val figures = names.getJSONArray("constellations")
            state.figureNames = (0 until figures.length()).map { figures.getJSONArray(it).run { getString(0) to getInt(1) } }
            val objects = names.getJSONArray("objects")
            state.objects = (0 until objects.length()).map { SkyObject(objects.getJSONArray(it)) }
        }
        state.clock = ::skyTime
        state.pictures = SkyPictures(app.assets) { state.came++ }
        state.discs = Discs({ state.lat to state.lon }) { state.came++ }
        state.moonNames = app.resources.getStringArray(R.array.moon_names).toList()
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
        state?.pictures?.end()
        state?.discs?.end()
        view = null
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
        if (state.camera) view?.let(camera::open)
        main.removeCallbacks(watch)
        main.post(watch)
        main.removeCallbacks(fly)
        main.post(fly)
    }

    fun halt() {
        main.removeCallbacks(watch)
        main.removeCallbacks(fly)
        camera.close()
        sensors.stopOrientation()
    }

    fun held(held: Held) {
        val state = state ?: return
        sensors.closer = state.zoom
        sensors.beside = state.camera
        state.held = held
    }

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
                state.land = GlobeNative.landEdge(app.globe.handle)?.takeIf { it.size == LAND_STEPS } ?: FloatArray(LAND_STEPS)
                turnSky()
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

    private val glowMcd get() = state?.bortle?.let(::cityLight) ?: city ?: 0.0
    private fun skyTime() = System.currentTimeMillis() / 1000.0 + app.ui.offset

    /** Moves the satellites: often while one shows, else now and then. */
    private val fly = object : Runnable {
        override fun run() {
            val state = state ?: return
            val told = GlobeNative.skyCraft(app.globe.handle, state.lat, state.lon, ground, skyTime(), glowMcd)
            state.craft = told?.let(Craft::all) ?: emptyList()
            if (state.craft.any { it.pickedAs !in state.craftNames }) nameCraft(state)
            val picked = state.picked?.takeIf { it.kind == InSky.Kind.CRAFT }
            if (picked != null) {
                state.target = craftNow(picked.index)?.let { it.bearing to it.up }
                if (++flown % CARD_EVERY == 0) state.card = card(picked, state.card)
            }
            main.postDelayed(this, if (picked != null || state.craft.any { it.seen }) FLYING_MS else RESTING_MS)
        }
    }
    private var flown = 0

    private fun craftNow(norad: Int) = state?.craft?.find { it.norad == norad }

    /** The asteroids and comets that show: nothing new while the last ones hold. */
    private fun lookForSmall(state: NightState, at: Double) {
        val told = app.globe.call(
            "sky_small", "lat" to state.lat, "lon" to state.lon, "height_m" to ground, "unix" to at,
            "city_mcd" to glowMcd, "gain" to state.gain.toDouble(), "through" to state.through,
        )?.let { org.json.JSONArray(it) } ?: return
        state.small = SmallNow((0 until told.length()).map { n ->
            told.getJSONObject(n).run {
                val tail = getJSONArray("tail")
                SeenSmall(
                    getInt("n"), getString("name"), getBoolean("comet"),
                    Stands(getDouble("bearing").toFloat(), getDouble("up").toFloat()), Stands(tail.getDouble(0).toFloat(), tail.getDouble(1).toFloat()),
                    getDouble("over").toFloat(), getDouble("magnitude").toFloat(),
                )
            }
        }, at)
    }

    private fun nameCraft(state: NightState) {
        val names = app.globe.call("craft_names")?.let { org.json.JSONArray(it) } ?: return
        val all = (0 until names.length()).map { names.getJSONArray(it) }
        fun of(kind: String) = all.filter { it.getString(2) == kind }.map { it.getInt(0) }.toSet()
        state.stations = of("station")
        state.trains = of("train")
        state.craftNames = all.associate { it.getInt(0) to it.getString(1) }
    }

    override fun turnSky() {
        val state = state ?: return
        if (working) { again = true; return }
        working = true
        again = false
        turned = System.currentTimeMillis()
        val at = turned / 1000.0 + app.ui.offset
        val (lat, lon) = state.lat to state.lon
        val (high, glow) = ground to glowMcd
        val gain = state.gain
        val (through, land) = state.through to state.land
        lookForSmall(state, at)
        worker.execute {
            val sky = GlobeNative.nightSky(lat, lon, high, at, glow, gain.toDouble(), through, land)?.takeIf { it.isNotEmpty() }?.let { SkyNow(it, at, gain, land) }
            main.post {
                working = false
                val now = this.state ?: return@post
                if (sky != null) {
                    now.turn()
                    val before = now.whereabouts()
                    now.sky = sky
                    now.keep(before)
                }
                deepen()
                now.picked?.let { if (awaited == null) now.card = card(it, now.card) }
                if (again) turnSky()
            }
        }
    }

    private var deepening = false

    override fun deepen() {
        val state = state ?: return
        val gain = state.gain
        if (gain <= 0 || state.focal <= 0) { state.faint = null; return }
        if (deepening) return
        val aim = state.aim
        // From the middle of the screen to its corner.
        val needed = Math.toDegrees(kotlin.math.atan(state.reach / aim.focal).toDouble()).toFloat()
        val (east, north, up) = aim.axes.drop(6)
        val at = skyTime()
        val known = state.faint?.asked
        if (known != null && known.gain == gain && known.through == state.through && known.land === state.land && known.glow == glowMcd && known.lat == state.lat && known.lon == state.lon && abs(at - known.at) < FAINT_KEPT_S) {
            val apart = Math.toDegrees(kotlin.math.acos((east * known.about.east + north * known.about.north + up * known.about.high).coerceIn(-1.0, 1.0)))
            if (apart + needed < known.radius) return
        }
        val about = Stands(Math.toDegrees(kotlin.math.atan2(east, north)).toFloat().mod(360f), Math.toDegrees(kotlin.math.asin(up.coerceIn(-1.0, 1.0))).toFloat())
        val asked = FaintStars.Asked(about, (needed * FAINT_FURTHER).coerceAtMost(90f), gain, glowMcd, at, state.lat, state.lon, state.through, state.land)
        val high = ground
        deepening = true
        worker.execute {
            val told = GlobeNative.faintStars(asked.lat, asked.lon, high, at, asked.glow, gain.toDouble(), asked.through, asked.land, about.bearing, about.up, asked.radius.toDouble())
            val faint = told?.let { FaintStars(it, asked) }
            main.post {
                deepening = false
                val now = this.state ?: return@post
                now.faint = faint
                // It may have moved on meanwhile.
                if (faint != null) deepen()
            }
        }
    }

    override fun followPhone(on: Boolean) {
        val state = state ?: return
        if (!on) {
            // The camera only sees what the phone points at.
            showCamera(false)
            state.take()
            return sensors.stopOrientation()
        }
        // Without a sensor the finger looks around.
        state.following = sensors.startOrientation(without = state.heading.toFloat())
    }

    override fun showCamera(on: Boolean) {
        val state = state ?: return
        if (on == state.camera) return
        if (on && !may(Manifest.permission.CAMERA)) return app.requestPermissions(arrayOf(Manifest.permission.CAMERA), REQUEST_NIGHT_CAMERA)
        if (on) {
            if (!state.following) followPhone(true)
            // Without a sensor nobody knows what it sees.
            if (!state.following) return
        }
        state.aside = 0f
        state.raised = 0f
        state.zoom = 1f
        state.camera = on
        if (!on) {
            camera.close()
            view = null
            state.lens = 0f
        }
    }

    override fun cameraReady(view: android.view.TextureView) {
        this.view = view
        camera.dark = (state?.sky?.sun ?: 0f) < NIGHT_SUN_DEG
        camera.open(view)
    }

    override fun zoomCamera(zoom: Float) { camera.zoom = zoom }

    /** Asked for the camera: on if it may be. */
    fun cameraAnswered() { if (may(Manifest.permission.CAMERA)) showCamera(true) }

    override fun showFigures(on: Boolean) {
        state?.figures = on
        app.prefs().edit().putBoolean(FIGURES, on).apply()
    }

    override fun lookThrough(on: Boolean) {
        state?.through = on
        app.prefs().edit().putBoolean(THROUGH, on).apply()
        turnSky()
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
        // The phone is turned by hand, an arrow shows where; under the horizon there is only ground, unless one looks through it.
        return !state.following && state.target?.let { it.second > 0 || state.through } == true
    }

    override fun pickInSky(what: InSky?) {
        val state = state ?: return
        awaited = null
        crossing = null
        state.pass = null
        passAsked = 0.0
        if (what == null) state.target = null
        state.picked = what
        state.card = what?.let { card(it, null) }
        if (what == null) return
        awaited = when (what.kind) {
            InSky.Kind.STAR -> app.globe.call("star", "index" to what.index)
            InSky.Kind.FIGURE -> app.globe.call("constellation", "index" to what.index)
            InSky.Kind.OBJECT -> app.globe.call("object", "index" to what.index)
            InSky.Kind.SMALL -> app.globe.call("sky_small_card", "index" to what.index, "unix" to skyTime())
            InSky.Kind.BODY, InSky.Kind.CRAFT, InSky.Kind.MOON -> null
        }?.let { JSONObject(it).words("article") }
        if (what.kind == InSky.Kind.MOON) awaited = app.resources.getStringArray(R.array.moon_articles)[what.index]
        if (what.kind == InSky.Kind.BODY) awaited = app.resources.getStringArray(R.array.sky_articles)[what.index]
        if (what.kind == InSky.Kind.CRAFT) craftArticle(what.index)?.let { awaited = it }
        main.removeCallbacks(watch)
        main.post(watch)
        main.removeCallbacks(fly)
        main.post(fly)
    }

    /** The article's beginning, once it is there. */
    private fun tellArticle() {
        val title = awaited ?: return
        val answer = app.globe.call("article", "title" to title)?.let { JSONObject(it) } ?: return
        awaited = null
        val card = state?.card ?: return
        state?.card = SkyCard(card.title, card.sub, card.lines, answer.words("text"), answer.words("url"), card.act, card.picture)
    }

    /** When what is picked next passes the horizon (Unix seconds, 0 if it does not), reckoned at [at]. */
    private class Crossing(val at: Double, val next: Double, val rising: Boolean)
    private var crossing: Crossing? = null

    /** Where [what] stands now, seen or not; keeps when it rises or sets. */
    private fun place(what: InSky): Pair<Float, Float> {
        val state = state ?: return 0f to 0f
        // As the sky drawn: the ring turns with it.
        val at = state.sky?.at ?: skyTime()
        // Reckoned anew once the time has moved some way, or passed it.
        val known = crossing?.takeIf { abs(it.at - at) < CROSSING_KEPT_S && (it.next == 0.0 || at < it.next) }
        val answer = JSONObject(app.globe.call(
            // A moon rises and sets with its planet.
            "sky_place", "kind" to (if (what.kind == InSky.Kind.MOON) "body" else what.kind.name.lowercase(Locale.ROOT)),
            "index" to (if (what.kind == InSky.Kind.MOON) planetOf(what.index) else what.index),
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
        if (what.kind == InSky.Kind.CRAFT) return craftCard(state, what.index, before)
        val place = place(what)
        val (bearing, up) = place
        state.target = place
        val stands = listOfNotNull(
            if (up < 0) app.getString(R.string.sky_below) else app.getString(R.string.sky_stands, up.roundToInt(), way(bearing, points)),
            crossing?.takeIf { it.next > 0 }?.let { app.getString(if (it.rising) R.string.sky_rises else R.string.sky_sets, clock(it.next)) },
        ).joinToString(" · ")
        fun told(title: String, sub: String?, vararg lines: String?) = SkyCard(title, sub?.let(::begun), lines.filterNotNull().map(::begun), before?.article, before?.url, nearer(what))
        return when (what.kind) {
            InSky.Kind.CRAFT -> null
            InSky.Kind.MOON -> {
                val planet = state.bodyNames[planetOf(what.index)]
                val moon = state.discs?.of(planetOf(what.index), 1f, skyTime())?.moons?.find { it.index == what.index }
                val stood = when {
                    moon == null -> null
                    moon.inFront -> app.getString(R.string.moon_in_front, planet)
                    moon.behind -> app.getString(R.string.moon_behind, planet)
                    moon.inShadow -> app.getString(R.string.moon_in_shadow, planet)
                    else -> null
                }
                told(state.moonNames[what.index], app.getString(R.string.moon_of, planet), moon?.let { app.getString(R.string.star_magnitude, "%.1f".format(it.magnitude)) }, stood, stands)
            }
            InSky.Kind.OBJECT -> objectCard(state, sky, what.index, stands, before)
            InSky.Kind.SMALL -> {
                val one = JSONObject(app.globe.call("sky_small_card", "index" to what.index, "unix" to skyTime()) ?: return null)
                val seen = state.small.seen.find { it.number == what.index }
                told(
                    one.getString("title"), one.words("sub"),
                    seen?.let { app.getString(R.string.star_magnitude, "%.1f".format(it.magnitude)) } ?: app.getString(R.string.sky_hidden).takeIf { up > 0 },
                    *one.optJSONArray("lines").lines().toTypedArray(), stands,
                )
            }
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
                val size = app.getString(R.string.object_wide, angle(2 * halfArcmin(body.kind, body.km)))
                told(state.bodyNames[what.index], listOfNotNull(lit, far).joinToString(" · "), size, faint, stands)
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

    /** The way nearer to what is picked, or back; none for what has no size. */
    private fun nearer(what: InSky): Act? {
        val state = state ?: return null
        val fits = state.zoomFor(what)?.takeIf { it >= 1.5f } ?: return null
        val near = state.zoom > fits * 0.6f
        return Act(app.getString(if (near) R.string.zoom_out else R.string.zoom_in), if (near) Icons.BACK else Icons.NEAR) { state.zoomTo = if (near) 1f else fits }
    }

    /** What is known of a galaxy, nebula or cluster, whether it shows here now and through what, and its picture. */
    private fun objectCard(state: NightState, sky: SkyNow, index: Int, stands: String, before: SkyCard?): SkyCard? {
        val one = state.objects.getOrNull(index) ?: return null
        val told = JSONObject(app.globe.call("object", "index" to index) ?: return null)
        val kinds = app.resources.getStringArray(R.array.object_kinds)
        val seen = sky.objects.find { it.index == index }
        val shows = seen?.let {
            val needs = it.needs(sky.gain)
            app.getString(
                when {
                    it.lost -> R.string.object_lost
                    needs <= 0 -> R.string.object_eye
                    needs <= BINOCULARS_GAIN -> R.string.object_binoculars
                    else -> R.string.object_telescope
                },
            )
        }
        val moons = one.long / MOON_ARCMIN
        val size = app.getString(R.string.object_wide, if (one.broad < one.long * 0.9f) "${angle(one.long)} × ${angle(one.broad)}" else angle(one.long))
        val far = told.number("light_years")?.let {
            if (it >= 1e6) app.getString(R.string.object_far_millions, short((it / 1e6).toFloat())) else app.getString(R.string.star_far, figures(it))
        }
        return SkyCard(
            one.name, listOfNotNull(kinds[KINDS.indexOf(one.kind).coerceAtLeast(0)], one.designation.takeIf { it != one.name }).joinToString(" · "),
            listOfNotNull(far, size + if (moons >= 1.5f) " · " + app.getString(R.string.object_moons, short(moons)) else "", shows, stands).map(::begun),
            before?.article, before?.url, nearer(InSky(InSky.Kind.OBJECT, index)),
            told.words("credit")?.let { it to (told.words("credit_url") ?: "") },
        )
    }

    /** Hubble and the stations have articles in every language under these names. */
    private fun craftArticle(norad: Int) = CRAFT_ARTICLES.indexOf(norad).takeIf { it >= 0 }?.let { app.resources.getStringArray(R.array.craft_articles)[it] }

    private var passAsked = 0.0

    /** Where a satellite is, when it next passes, and a way to that time. */
    private fun craftCard(state: NightState, norad: Int, before: SkyCard?): SkyCard {
        val points = app.resources.getStringArray(R.array.compass_points)
        val now = skyTime()
        // Asked anew once it is over, or the time has moved.
        val known = state.pass
        if (passAsked == 0.0 || abs(now - passAsked) > PASS_KEPT_S || known != null && now > known.set) {
            passAsked = now
            state.pass = nextPass(state, norad, now)
        }
        val pass = state.pass
        val craft = craftNow(norad)
        val here = craft?.takeIf { it.up > 0 }?.let {
            listOfNotNull(
                app.getString(R.string.sky_stands, it.up.roundToInt(), way(it.bearing, points)),
                app.getString(R.string.sky_far_km, "%,d".format((it.km / 10).roundToInt() * 10)),
                if (!it.lit) app.getString(R.string.craft_shadow) else if (it.over > 0) app.getString(R.string.star_magnitude, "%.0f".format(it.magnitude)) else app.getString(R.string.sky_hidden),
            ).joinToString(" · ")
        }
        val next = when {
            pass == null -> app.getString(R.string.craft_no_pass)
            else -> {
                val (from, to) = pass.shows ?: (pass.rise to pass.set)
                app.getString(if (pass.shows != null) R.string.craft_pass_seen else R.string.craft_pass_unseen, day(from) + clock(from), clock(to), pass.highest.roundToInt(), way(pass.highestAt, points))
            }
        }
        val show = pass?.let {
            val from = (it.shows?.first ?: it.rise)
            // Under way there is nothing to go to.
            if (now >= from) null else Act(app.getString(R.string.craft_show), Icons.ORBIT) { showPass(it, from) }
        }
        return SkyCard(
            state.craftNames[norad] ?: "$norad", app.getString(if (norad in state.stations) R.string.space_station else if (norad in state.trains) R.string.starlink_train else R.string.satellite),
            listOfNotNull(here, next).map(::begun), before?.article, before?.url, show,
        )
    }

    private fun nextPass(state: NightState, norad: Int, now: Double): CraftPass? {
        val told = JSONObject(app.globe.call(
            "craft_pass", "norad" to norad.toString(), "lat" to state.lat, "lon" to state.lon,
            "height_m" to ground, "unix" to now, "city_mcd" to glowMcd,
        ) ?: return null)
        if (told.has("none")) return null
        val points = told.getJSONArray("points")
        return CraftPass(
            told.getDouble("rise"), told.getDouble("set"), told.getDouble("peak_deg"), (told.number("peak_bearing") ?: 0.0).toFloat(),
            told.number("from")?.let { from -> told.number("to")?.let { from to it } },
            (0 until points.length()).map { points.getJSONArray(it).run { Triple(getDouble(0).toFloat(), getDouble(1).toFloat(), getInt(2) == 1) } },
        )
    }

    /** Goes to the time of a pass and looks where it is highest. */
    private fun showPass(pass: CraftPass, from: Double) {
        val state = state ?: return
        app.setPlaying(false)
        app.setOffset(from - System.currentTimeMillis() / 1000.0, false)
        passAsked = from
        if (!state.following) {
            state.heading = pass.highestAt.toDouble()
            state.up = pass.highest.coerceAtMost(60.0)
        }
        main.removeCallbacks(fly)
        main.post(fly)
    }

    /** The day before a time that is not today's: "Sat ". */
    private fun day(unix: Double): String {
        val zone = java.time.ZoneId.systemDefault()
        val at = java.time.Instant.ofEpochSecond(unix.toLong()).atZone(zone)
        val today = java.time.Instant.ofEpochSecond(skyTime().toLong()).atZone(zone).toLocalDate()
        return if (at.toLocalDate() == today) "" else at.format(java.time.format.DateTimeFormatter.ofPattern("EEE ", Locale.getDefault()))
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
        const val REQUEST_NIGHT_CAMERA = 5
        /** The Sun this low, only a long look shows stars. */
        private const val NIGHT_SUN_DEG = -8f
        private const val FIGURES = "night_figures"
        private const val THROUGH = "night_through_ground"
        private const val RED = "night_red"
        /** The sky is another this far on. */
        private const val MOVED_METRES = 500f
        /** Now, it turns this often: a fiftieth of a degree. */
        private const val TURN_MS = 5_000L
        private const val CROSSING_KEPT_S = 600.0
        /** Meanwhile faint stars rise and set. */
        private const val FAINT_KEPT_S = 120.0
        /** They are asked for further round than the screen shows. */
        private const val FAINT_FURTHER = 1.6f
        private const val MOON_ARCMIN = 31f
        /** The kinds of objects in the order of `object_kinds`. */
        private val KINDS = listOf("galaxy", "cluster", "globular", "planetary", "nebula", "remnant", "dark")
        private const val PASS_KEPT_S = 1_800.0
        /** Satellites cross the sky in minutes: ten pictures a second. */
        private const val FLYING_MS = 100L
        /** The card of one is written anew at every so many of them. */
        private const val CARD_EVERY = 10
        /** The ISS, Tiangong and Hubble, in the order of `craft_articles`. */
        private val CRAFT_ARTICLES = listOf(25544, 48274, 20580)
        private const val LOADING_MS = 300L
        private const val RESTING_MS = 1_000L
    }
}
