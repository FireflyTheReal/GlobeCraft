package app.globecraft.mobile

import android.content.Intent
import android.content.pm.ActivityInfo
import android.graphics.Bitmap
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.view.HapticFeedbackConstants
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.unit.IntSize
import org.json.JSONObject
import java.util.Locale
import kotlin.math.abs

/** Runs street view: asks the globe for photos, and tells it where one looks. */
class StreetMode(private val app: MainActivity, private val sensors: Sensors) : StreetHost {
    private val main = Handler(Looper.getMainLooper())
    private var state: StreetState? = null
    private var revision = 0
    /** The photo one came in by: walked away from, the map goes along. */
    private var first: String? = null
    /** Where a photo was looked for. */
    private var asked = 0.0 to 0.0
    val open get() = state != null
    /** The map shows beside the photo: the globe goes on. */
    val mapped get() = state?.map == true || placed
    private var placed = false
    /** Which photos are wanted, and how they show: kept for next time. */
    var choice = StreetChoice()
        private set
    /** What is done with the picture being made. */
    private var made: ((Bitmap, String) -> Unit)? = null
    /** Which photo of another day is here. */
    private var otherRevision = 0
    /** One came to look at a place, or through a link, not to stand somewhere. */
    private var wanted = false

    /** As it was chosen last time. */
    fun restore() {
        val kept = app.prefs()
        choose(StreetChoice(kept.getBoolean("photos_round", false), kept.getInt("photos_since", 0), kept.getBoolean("photo_names", true), kept.getBoolean("photo_even", true), kept.getInt("photo_speed", 2)))
    }

    fun choose(choice: StreetChoice) {
        this.choice = choice
        app.prefs().edit().putBoolean("photos_round", choice.round).putInt("photos_since", choice.since)
            .putBoolean("photo_names", choice.names).putBoolean("photo_even", choice.even).putInt("photo_speed", choice.speed).apply()
        app.globe.call("street_filter", "round" to choice.round, "since" to choice.since)
        app.globe.call("street_dress", "names" to choice.names, "even" to choice.even)
        app.globe.call("street_speed", "speed" to choice.speed)
        state?.let { it.revision++ }
        app.wake()
    }

    /** Opens at the photo nearest to a place, or at the one the map shows there ([id]). */
    fun begin(lat: Double, lon: Double, id: String? = null) {
        if (!open) enter(lat, lon, false, app.globe.call("street", "lat" to lat, "lon" to lon, "id" to id))
    }

    /** Opens at the best photo of a house or a sight, turned towards it. */
    fun lookAt(lat: Double, lon: Double, name: String) {
        if (!open) enter(lat, lon, true, app.globe.call("street_look_at", "lat" to lat, "lon" to lon, "name" to name))
    }

    /** Opens at the photo a GlobeCraft link names, if it names one. */
    fun beginLink(link: String) {
        if (open) endStreet()
        enter(app.ui.lat, app.ui.lon, true, app.globe.call("street_link_open", "text" to link))
    }

    /** Drives along the line measured on the map. */
    fun driveLine() {
        if (!open) enter(app.ui.lat, app.ui.lon, true, app.globe.call("street_drive_line"))
    }

    private fun enter(lat: Double, lon: Double, wanted: Boolean, answer: String?) {
        if (answer?.let { JSONObject(it).optBoolean("ok") } != true) return
        this.wanted = wanted
        otherRevision = 0
        made = null
        state = StreetState().also { it.note = app.getString(R.string.street_looking) }
        revision = 0
        first = null
        asked = lat to lon
        app.ui.rest()
        app.ui.street = state
        app.keepAwake(true)
        go()
    }

    override fun endStreet() {
        val state = state ?: return
        if (state.viewer) viewer(false)
        if (mapped) { showMap(false); placeMap(null) }
        followPhone(false)
        halt()
        this.state = null
        app.ui.street = null
        app.globe.call("street_end")
        app.keepAwake(false)
        state.photo?.takeIf { it.page != first }?.let { app.goTo(it.lat, it.lon, minOf(app.ui.height, WALKED_TO_KM), pin = false) }
        app.wake()
    }

    /** On again after the app was away. */
    fun go() {
        val state = state ?: return
        if (state.following) sensors.startOrientation(state.bearing)
        main.removeCallbacks(watch)
        main.post(watch)
    }

    fun halt() {
        main.removeCallbacks(watch)
        sensors.stopOrientation()
    }

    /** How the phone is held: where one looks. */
    fun held(held: Held) {
        val state = state ?: return
        if (!state.following) return
        sensors.closer = 1f
        state.head = held.heading
        val middle = if (state.viewer) state.front else state.photo?.heading ?: return
        state.roll = held.roll
        state.look = state.look.copy(yaw = (held.heading - middle).mod(360f).toDouble(), pitch = (held.pitch - 90).coerceIn(-89f, 89f).toDouble())
    }

    override fun followPhone(on: Boolean) {
        val state = state ?: return
        if (on == state.following) return
        // Without a sensor for it the finger goes on turning the view.
        if (on && !sensors.startOrientation(state.bearing)) return
        if (!on) sensors.stopOrientation()
        state.following = on
        // Held up and turned about, the screen stays as it is.
        app.requestedOrientation = if (on) ActivityInfo.SCREEN_ORIENTATION_LOCKED else ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
    }

    /** Asks what has come. */
    private val watch = object : Runnable {
        override fun run() {
            val state = state ?: return
            app.globe.call("street_state")?.let { read(state, JSONObject(it)) }
            if (!open) return
            sharpen(state)
            if (state.days?.isEmpty() == true) askDays()
            main.postDelayed(this, ASK_MS)
        }
    }

    private fun read(state: StreetState, answer: JSONObject) {
        state.busy = answer.optBoolean("busy")
        val told = answer.optJSONObject("photo")
        val aim = answer.optJSONObject("aim")
        val toward = answer.optJSONObject("drive")?.optDouble("toward")?.toFloat()
        state.driving = toward != null
        if (told != null && answer.optInt("revision") != revision) {
            revision = answer.optInt("revision")
            show(state, told, answer.optBoolean("steps"))
            if (aim != null) aim(state, aim) else if (toward != null) turn(state, toward)
            if (toward != null) state.driven = toward
        }
        val surroundings = answer.optInt("names")
        if (surroundings != state.surroundings) { state.surroundings = surroundings; state.revision++ }
        readOther(state, answer.optJSONObject("compare"))
        if (!answer.isNull("still")) finish(state, answer.optBoolean("still"))
        // What came after the photo: the ways on, and the plan.
        val ways = answer.optInt("ways")
        if (ways != state.ways) { state.ways = ways; state.revision++ }
        state.street = answer.words("street")
        val drawn = answer.optInt("plan")
        if (drawn != state.planned) { state.planned = drawn; state.plan = GlobeNative.streetPlan(app.globe.handle) }
        val trouble = answer.words("trouble")
        // Nobody took a photo there: the model of the streets is what there is.
        if (trouble == "none" && state.photo == null) {
            endStreet()
            return if (wanted) app.toast(app.getString(R.string.photo_look_none)) else app.walkAt(asked.first, asked.second)
        }
        state.note = when {
            trouble == "none" -> app.getString(R.string.street_none)
            trouble != null -> app.getString(R.string.street_failed)
            state.photo == null -> app.getString(R.string.street_looking)
            answer.optBoolean("ended") -> app.getString(R.string.drive_end)
            else -> null
        }
    }

    /** Looks where one wanted to: at a house, along the line, as the link says. */
    private fun aim(state: StreetState, aim: JSONObject) {
        val middle = state.photo?.takeIf { it.round }?.heading ?: return
        val field = if (aim.isNull("field")) state.look.field else aim.getDouble("field").coerceIn(LEAST_FIELD, MOST_FIELD)
        state.look = StreetLook((aim.getDouble("bearing") - middle).mod(360.0), aim.getDouble("pitch"), field)
    }

    /** Turns with the way a drive takes, from where it went before. */
    private fun turn(state: StreetState, toward: Float) {
        val before = state.driven ?: return
        if (state.following) return
        state.turn += turned(before, toward)
        state.turns++
    }

    private fun readOther(state: StreetState, told: JSONObject?) {
        if (told == null) { state.other = null; return }
        if (told.optBoolean("failed")) {
            app.toast(app.getString(R.string.street_failed))
            return compare(null)
        }
        val revision = told.optInt("revision")
        if (told.isNull("day") && !told.optBoolean("round") || revision == otherRevision) return
        otherRevision = revision
        val picture = GlobeNative.streetPicture(app.globe.handle, OTHER_DAY_PICTURE)?.let(::bitmap) ?: return
        state.other = OtherDay(StreetPicture(picture), told.optBoolean("round"), told.words("day"))
    }

    private fun show(state: StreetState, told: JSONObject, steps: Boolean) {
        val picture = GlobeNative.streetPicture(app.globe.handle, WHOLE_PICTURE)?.let(::bitmap) ?: return
        val photo = StreetPhoto(
            told.optString("source"), told.optString("page"), told.getDouble("lat"), told.getDouble("lon"),
            if (told.isNull("heading")) null else told.getDouble("heading").toFloat(), told.optBoolean("round"), told.words("day"),
            if (told.optBoolean("own")) app.getString(R.string.own_photo) else listOfNotNull(told.words("author"), told.words("licence"), told.words("source")).joinToString(" · "),
            told.optBoolean("previous"), told.optBoolean("next"), told.optBoolean("own"),
        )
        val before = state.photo
        if (first == null) first = photo.page
        val (was, from) = (state.picture to state.look)
        state.leaving = if (was != null && before != null && before.round == photo.round) was to before.round else null
        state.left = state.centre to state.zoom
        state.steps = steps
        state.gone = 0f
        // A photo that is not all round looks where its camera did.
        val yaw = if (before?.round == true) from.yaw else 0.0
        // The same way on: only the photo's own middle looks elsewhere.
        state.look = when {
            before?.heading != null && photo.heading != null -> from.copy(yaw = (yaw + before.heading - photo.heading).mod(360.0))
            else -> from.copy(yaw = 0.0)
        }
        state.pieces.clear()
        state.days = state.days?.takeIf { days -> photo.day in days }
        state.photo = photo
        if (state.viewer) face(state)
        if (state.map) app.goTo(photo.lat, photo.lon, app.ui.height, pin = false)
        state.picture = StreetPicture(picture)
        state.fill()
        state.revision++
    }

    /** The sharper pieces of what is looked at. */
    private fun sharpen(state: StreetState) {
        if (state.photo?.round != true) return
        val look = state.look
        val told = GlobeNative.streetPieces(app.globe.handle, look.yaw, look.pitch, look.field, state.wide, state.high) ?: return
        val held = HashSet<Int>()
        for (n in told.indices step 2) {
            held += told[n]
            if (told[n + 1] == 0) continue
            GlobeNative.streetPicture(app.globe.handle, told[n])?.let(::bitmap)?.let { state.pieces[told[n]] = StreetPicture(it); state.revision++ }
        }
        if (state.pieces.keys.retainAll(held)) state.revision++
    }

    /** What `streetPicture` tells: its width, its height and its pixels. */
    private fun bitmap(told: IntArray): Bitmap? =
        if (told.size < 3) null else Bitmap.createBitmap(told, 2, told[0], told[0], told[1], Bitmap.Config.ARGB_8888)

    override fun mesh(piece: Int, look: StreetLook, gone: Float): FloatArray? {
        val state = state ?: return null
        return GlobeNative.streetMesh(app.globe.handle, piece, look.yaw, look.pitch, look.field, state.wide, state.high, gone.toDouble())
    }

    override fun arrows(look: StreetLook): FloatArray? {
        val state = state ?: return null
        return GlobeNative.streetArrows(app.globe.handle, look.yaw, look.pitch, look.field, state.wide, state.high)
    }

    override fun tapStreet(x: Float, y: Float) {
        val state = state ?: return
        val look = state.seen
        val went = app.globe.call(
            "street_tap", "yaw" to look.yaw, "pitch" to look.pitch, "field" to look.field, "w" to state.wide.toDouble(), "h" to state.high.toDouble(),
            "x" to x.toDouble(), "y" to y.toDouble(), "reach" to (TAP_REACH_DP * app.resources.displayMetrics.density).toDouble(),
        )
        felt(went)
        if (state.measuring) { state.revision++; tellMeasuring(state) }
    }

    override fun labels(look: StreetLook): StreetLabels? {
        val state = state ?: return null
        if (!choice.names && !state.measuring && !wanted) return null
        val told = app.globe.call("street_labels", *seen(state, look), "scale" to (app.resources.displayMetrics.density * LABEL_SCALE).toDouble()) ?: return null
        return StreetLabels.of(JSONObject(told)) { metres, within, upright ->
            fun length(of: Double) = if (of < 10) "%.1f m".format(of) else "%.0f m".format(of)
            app.getString(if (upright) R.string.photo_height else R.string.photo_length, length(metres), length(within))
        }
    }

    private fun seen(state: StreetState, look: StreetLook) =
        arrayOf<Pair<String, Any?>>("yaw" to look.yaw, "pitch" to look.pitch, "field" to look.field, "w" to state.wide.toDouble(), "h" to state.high.toDouble())

    override fun drive(on: Boolean) {
        val state = state ?: return
        state.driven = state.bearing
        felt(app.globe.call("street_drive", "on" to on, *seen(state, state.seen)))
        state.driving = on
    }

    override fun compare(day: String?) {
        val state = state ?: return
        if (day == null) { state.other = null; state.besides = false } else state.split = 0.5f
        felt(app.globe.call("street_compare", "day" to day))
    }

    override fun measure(on: Boolean) {
        val state = state ?: return
        app.globe.call("street_measure", "on" to on)
        state.measuring = on
        state.revision++
        if (on) tellMeasuring(state) else state.hint = null
    }

    /** What to touch next. */
    private fun tellMeasuring(state: StreetState) {
        val told = app.globe.call("street_labels", *seen(state, state.seen))?.let { JSONObject(it).optJSONObject("measure") }
        state.hint = app.getString(when {
            told?.optBoolean("missed") == true -> R.string.photo_measure_unknown
            told?.optBoolean("begun") != true -> R.string.photo_measure_first
            told.isNull("metres") -> R.string.photo_measure_second
            else -> R.string.photo_measure_again
        })
    }

    override fun showMore() {
        val state = state ?: return
        if (state.more != null) { state.more = null; return }
        val photo = state.photo ?: return
        /** Something to do, which closes the list. */
        fun go(says: Int, icon: String, run: () -> Unit) = Line.Go(Act(app.getString(says), icon) { state.more = null; run() })
        fun set(to: StreetChoice) { choose(to); state.more = null; showMore() }
        state.more = listOfNotNull(
            go(R.string.share_photo, Icons.SHARE) { picture(state) { picture, credit -> app.sharePhoto(picture, credit, words(state)) } },
            go(R.string.save_photo, Icons.DOWN) { picture(state) { picture, credit -> app.savePhoto(picture, credit) } },
            go(R.string.share_photo_link, Icons.SHARE) { app.shareText(words(state), title(state)) },
            go(R.string.keep_photo, Icons.MARK) { app.askPlaceName(title(state), photo.lat, photo.lon) { app.toast(app.getString(R.string.saved)) } },
            if (photo.heading != null) go(R.string.photo_measure, Icons.RULER) { compare(null); drive(false); measure(true) } else null,
            go(R.string.viewer, Icons.VIEWER) { viewer(true) },
            Line.Toggle(app.getString(R.string.photo_names), choice.names) { set(choice.copy(names = it)) },
            Line.Toggle(app.getString(R.string.photo_even), choice.even) { set(choice.copy(even = it)) },
            Line.Heading(app.getString(R.string.drive_along)),
            Line.Several(listOf(R.string.drive_slow, R.string.drive_usual, R.string.drive_fast).mapIndexed { n, says -> Act(app.getString(says)) { set(choice.copy(speed = n + 1)) } }, choice.speed - 1),
            go(R.string.google_maps, Icons.PIN) { openGoogleMaps() },
            if (photo.own) null else go(R.string.photo_page, Icons.OUT) { openPage() },
            go(R.string.own_photos, Icons.ADD) { endStreet(); app.showOwnPhotos() },
        )
    }

    /** The photo in a few words: its street, or its day. */
    private fun title(state: StreetState) = listOfNotNull(app.getString(R.string.street_view), state.street ?: state.photo?.day).joinToString(", ")

    /** The links to the photo, looking the same way. */
    private fun words(state: StreetState): String {
        val told = app.globe.call("street_link", *seen(state, state.seen))?.let { JSONObject(it) }
        return listOfNotNull(title(state), told?.words("page"), told?.words("link")).joinToString("\n")
    }

    /** Has a picture made of what one sees, for [then] with whose it is. */
    private fun picture(state: StreetState, then: (Bitmap, String) -> Unit) {
        if (app.globe.call("street_still", *seen(state, state.seen))?.let { JSONObject(it).optBoolean("ok") } != true) return
        made = then
        state.making = true
        app.toast(app.getString(R.string.photo_making))
    }

    private fun finish(state: StreetState, made: Boolean) {
        val picture = GlobeNative.streetPicture(app.globe.handle, STILL_PICTURE)?.let(::bitmap)
        state.making = false
        val then = this.made ?: return
        this.made = null
        val photo = state.photo
        if (!made || picture == null || photo == null) return app.toast(app.getString(R.string.photo_not_saved))
        then(picture, listOfNotNull(photo.credit, photo.day).joinToString(" · "))
    }

    // --- The cardboard viewer ----------------------------------------------------------

    /**
     * Turns the photo so that the head finds it. One all round hangs where it was taken; an
     * ordinary one too, unless one looks past it: then it comes before one's eyes.
     */
    private fun face(state: StreetState) {
        val photo = state.photo ?: return
        val middle = photo.heading
        state.front = if (middle != null && (photo.round || abs(turned(state.head, middle)) < BEFORE_EYES_DEG)) middle else state.head
        state.look = state.look.copy(yaw = (state.head - state.front).mod(360f).toDouble())
    }

    override fun viewer(on: Boolean) {
        val state = state ?: return
        if (on == state.viewer) return
        compare(null)
        if (on) {
            state.head = state.bearing
            face(state)
        }
        if (on) {
            if (!state.following && !sensors.startOrientation(state.bearing)) return app.toast(app.getString(R.string.viewer_no_sensor))
            app.toast(app.getString(R.string.viewer_help))
        } else sensors.stopOrientation()
        state.following = on
        state.viewer = on
        state.revision++
        app.requestedOrientation = if (on) ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE else ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        app.window.insetsController?.let { bars ->
            bars.systemBarsBehavior = android.view.WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            if (on) bars.hide(android.view.WindowInsets.Type.systemBars()) else bars.show(android.view.WindowInsets.Type.systemBars())
        }
    }

    override val perMm get() = app.resources.displayMetrics.xdpi / MM_PER_INCH

    override fun eye(piece: Int, right: Boolean): FloatArray? {
        val state = state ?: return null
        return GlobeNative.streetEye(app.globe.handle, piece, right, state.look.yaw, state.look.pitch, state.roll.toDouble(), state.wide, state.high, perMm)
    }

    override fun eyeMarks(): List<EyeMark> {
        val state = state ?: return emptyList()
        val told = app.globe.call("street_eye_marks", *seen(state, state.look), "roll" to state.roll.toDouble(), "per_mm" to perMm.toDouble()) ?: return emptyList()
        val marks = JSONObject(told).getJSONArray("marks")
        fun at(of: JSONObject, key: String) = of.getJSONArray(key).let { Offset(it.getDouble(0).toFloat(), it.getDouble(1).toFloat()) }
        return (0 until marks.length()).map { marks.getJSONObject(it) }.map { EyeMark(it.getDouble("bearing"), it.getDouble("off"), at(it, "left"), at(it, "right")) }
    }

    override fun goAhead(bearing: Double?) {
        val state = state ?: return
        val ahead = state.photo?.heading?.let { it + state.look.yaw } ?: state.head.toDouble()
        felt(app.globe.call("street_go_ahead", "bearing" to (bearing ?: ahead)))
    }

    // --- The map beside the photo --------------------------------------------------------

    override fun showMap(on: Boolean) {
        val state = state ?: return
        if (on == state.map) return
        app.feel(HapticFeedbackConstants.CLOCK_TICK)
        app.globe.call("street_choose", "on" to (on || app.ui.streets))
        state.here = null
        state.mapCredits = app.shortCredits()
        state.map = on
        if (on) state.photo?.let { app.goTo(it.lat, it.lon, MAP_FROM_KM, pin = false) }
    }

    override fun placeMap(size: IntSize?) {
        if (size == null && !placed) return
        placed = size != null
        app.placeGlobe(size)
        // What stands over the globe elsewhere keeps no names away here.
        if (placed) app.ui.taken.clear() else app.keepAwake(true)
    }

    /** The globe was drawn: where the photo is on it now. */
    fun mapMoved() {
        val state = state?.takeIf { it.map } ?: return
        val density = app.resources.displayMetrics.density
        state.here = app.globe.call("street_on_map")?.let { JSONObject(it) }?.let { Offset(it.getDouble("x").toFloat() * density, it.getDouble("y").toFloat() * density) }
        state.mapHeading = app.ui.heading
    }

    /** A touch on the map: to the blue road there, or to the photo nearest to it. */
    fun tapMap(x: Float, y: Float) {
        val place = app.blueRoad(x, y, ROAD_REACH_DP) ?: app.globe.call("pick", "x" to x, "y" to y)?.let { JSONObject(it) } ?: return
        felt(app.globe.call("street_go", "lat" to place.getDouble("lat"), "lon" to place.getDouble("lon")))
    }

    override fun stepStreet(forward: Boolean) = felt(app.globe.call("street_step", "forward" to forward))

    private fun felt(went: String?) {
        if (went?.let { JSONObject(it).optBoolean("ok") } == true) app.feel(HapticFeedbackConstants.CLOCK_TICK)
    }

    override fun askDays() {
        val state = state ?: return
        val told = app.globe.call("street_dates")?.let { JSONObject(it) } ?: return
        state.days = if (told.has("error")) null else told.optJSONArray("days").lines()
    }

    override fun goToDay(day: String) = felt(app.globe.call("street_dates", "day" to day))

    override fun openPage() = visit(state?.photo?.page)

    private fun openGoogleMaps() {
        val state = state ?: return
        val photo = state.photo ?: return
        visit("https://www.google.com/maps/@?api=1&map_action=pano&viewpoint=%.6f,%.6f&heading=%.0f".format(Locale.ROOT, photo.lat, photo.lon, state.bearing))
    }

    private fun visit(url: String?) {
        if (url != null) runCatching { app.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }
    }

    private companion object {
        const val ASK_MS = 80L
        /** An arrow is meant by a touch this near. */
        const val TAP_REACH_DP = 20f
        /** The map beside the photo is seen from this high. */
        const val MAP_FROM_KM = 0.45
        /** Labels against those on a desk. */
        const val LABEL_SCALE = 1.15f
        /** An ordinary photo farther aside than this is not seen well in the viewer. */
        const val BEFORE_EYES_DEG = 25f
        const val MM_PER_INCH = 25.4f
        /** Walked on, the map comes down to where one was, this high at most. */
        const val WALKED_TO_KM = 0.6
    }
}
