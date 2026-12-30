package app.globecraft.mobile

import android.content.Intent
import android.content.pm.ActivityInfo
import android.graphics.Bitmap
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.view.HapticFeedbackConstants
import androidx.compose.ui.geometry.Offset
import org.json.JSONObject
import java.util.Locale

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

    /** Opens at the photo nearest to a place, or at the one the map shows there ([id]). */
    fun begin(lat: Double, lon: Double, id: String? = null) {
        if (open || app.globe.call("street", "lat" to lat, "lon" to lon, "id" to id)?.let { JSONObject(it).optBoolean("ok") } != true) return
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
        followPhone(false)
        halt()
        this.state = null
        app.ui.street = null
        app.globe.call("street_end")
        app.keepAwake(false)
        state.photo?.takeIf { it.page != first }?.let { app.goTo(it.lat, it.lon, minOf(app.ui.height, WALKED_TO_KM)) }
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
        val middle = state.photo?.heading ?: return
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
        if (told != null && answer.optInt("revision") != revision) {
            revision = answer.optInt("revision")
            show(state, told, answer.optBoolean("steps"))
        }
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
            return app.walkAt(asked.first, asked.second)
        }
        state.note = when {
            trouble == "none" -> app.getString(R.string.street_none)
            trouble != null -> app.getString(R.string.street_failed)
            state.photo == null -> app.getString(R.string.street_looking)
            else -> null
        }
    }

    private fun show(state: StreetState, told: JSONObject, steps: Boolean) {
        val picture = GlobeNative.streetPicture(app.globe.handle, WHOLE_PICTURE)?.let(::bitmap) ?: return
        val photo = StreetPhoto(
            told.optString("source"), told.optString("page"), told.getDouble("lat"), told.getDouble("lon"),
            if (told.isNull("heading")) null else told.getDouble("heading").toFloat(), told.optBoolean("round"), told.words("day"),
            listOfNotNull(told.words("author"), told.words("licence"), told.words("source")).joinToString(" · "),
            told.optBoolean("previous"), told.optBoolean("next"),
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
    }

    override fun goOnPlan(east: Float, south: Float) = felt(app.globe.call("street_go", "east" to east, "south" to south))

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

    override fun openGoogleMaps() {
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
        /** Walked on, the map comes down to where one was, this high at most. */
        const val WALKED_TO_KM = 0.6
    }
}
