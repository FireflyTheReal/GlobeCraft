package app.globecraft.mobile

import android.Manifest
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.location.Location
import android.os.Handler
import android.os.Looper
import android.view.TextureView
import org.json.JSONObject
import java.util.Locale
import kotlin.math.roundToInt

/** Runs the mountain view: where one stands, the camera, and what the globe knows of the ground. */
class MountainsMode(private val app: MainActivity, private val sensors: Sensors) : MountainsHost {
    private val main = Handler(Looper.getMainLooper())
    private var state: MountainsState? = null
    /** The place the outlines are for, and whether the phone is there. */
    private var at: Pair<Double, Double>? = null
    private var here = false
    private var revision = -1
    private var view: TextureView? = null
    private val camera = BackCamera(app, onFocal = { state?.focal = it }, onFailure = { showCamera(false) })
    val open get() = state != null

    private fun may(permission: String) = app.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    /** Opens the view; the first time the camera and the position are asked for. */
    fun begin() {
        if (open) return
        if (!app.prefs().getBoolean(ASKED, false)) {
            app.prefs().edit().putBoolean(ASKED, true).apply()
            return app.requestPermissions(
                arrayOf(Manifest.permission.CAMERA, Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION),
                REQUEST_MOUNTAINS,
            )
        }
        val state = MountainsState().also { this.state = it }
        state.camera = may(Manifest.permission.CAMERA)
        // Until the phone knows its place: what the globe looks at.
        here = false
        stand(app.ui.lat, app.ui.lon)
        if (may(Manifest.permission.ACCESS_FINE_LOCATION) || may(Manifest.permission.ACCESS_COARSE_LOCATION)) sensors.startLocation()
        sensors.place?.let(::moved)
        app.ui.rest()
        app.ui.mountains = state
        app.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_LOCKED
        app.keepAwake(true)
        go()
    }

    override fun endMountains() {
        if (!open) return
        halt()
        state = null
        view = null
        app.ui.mountains = null
        app.globe.call("mountains_end")
        app.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        app.keepAwake(false)
        app.wake()
    }

    /** On again after the app was away. */
    fun go() {
        if (!open) return
        if (may(Manifest.permission.ACCESS_FINE_LOCATION) || may(Manifest.permission.ACCESS_COARSE_LOCATION)) sensors.startLocation()
        sensors.startOrientation()
        if (state?.camera == true) view?.let(camera::open)
        main.removeCallbacks(watch)
        main.post(watch)
    }

    fun halt() {
        main.removeCallbacks(watch)
        camera.close()
        sensors.stopOrientation()
    }

    fun held(held: Held) {
        val state = state ?: return
        sensors.closer = state.zoom
        sensors.beside = state.camera
        state.held = held
    }

    /** The phone's own place: the view is from there. */
    fun moved(to: Location) {
        if (!open) return
        val far = FloatArray(1)
        at?.let { (lat, lon) -> Location.distanceBetween(lat, lon, to.latitude, to.longitude, far) }
        if (here && far[0] < MOVED_METRES) return
        here = true
        stand(to.latitude, to.longitude)
    }

    private fun stand(lat: Double, lon: Double) {
        at = lat to lon
        state?.where = String.format(Locale.ROOT, "%.4f, %.4f", lat, lon)
        app.globe.call("mountains", "lat" to lat, "lon" to lon)
    }

    /** Asks how far the outlines are: often while they come, then now and then. */
    private val watch = object : Runnable {
        override fun run() {
            val state = state ?: return
            val answer = app.globe.call("mountains_state")?.let { JSONObject(it) }
            val loading = answer?.optBoolean("loading") ?: false
            if (answer != null && answer.optInt("revision") != revision) {
                revision = answer.optInt("revision")
                show(state, answer)
            }
            state.note = when {
                loading -> app.getString(R.string.mountains_loading)
                !here -> app.getString(R.string.mountains_elsewhere)
                else -> null
            }
            main.postDelayed(this, if (loading) LOADING_MS else RESTING_MS)
        }
    }

    private fun show(state: MountainsState, answer: JSONObject) {
        val ground = answer.optDouble("ground_m")
        if (!ground.isNaN()) {
            state.ground = ground.toFloat()
            state.place = "%,d m".format(ground.roundToInt())
        }
        state.outlines = outlinesOf(GlobeNative.outlines(app.globe.handle) ?: FloatArray(0))
        val tops = answer.getJSONArray("summits")
        state.tops = (0 until tops.length()).map { n ->
            val top = tops.getJSONObject(n)
            Top(
                top.getString("name"), if (top.isNull("m")) null else top.getInt("m"), top.getDouble("km").toFloat(),
                top.getDouble("bearing").toFloat(), top.getDouble("up").toFloat(), top.getDouble("lat"), top.getDouble("lon"),
            )
        }
        // The same summit, told anew.
        state.picked = state.picked?.let { was -> state.tops.find { it.name == was.name && it.lat == was.lat } }
    }

    override fun showCamera(on: Boolean) {
        val state = state ?: return
        if (on && !may(Manifest.permission.CAMERA)) return app.requestPermissions(arrayOf(Manifest.permission.CAMERA), REQUEST_MOUNTAINS)
        state.camera = on
        if (!on) {
            camera.close()
            view = null
            // The plain view's own width again.
            state.focal = 0f
        }
    }

    override fun cameraReady(view: TextureView) {
        this.view = view
        camera.open(view)
    }

    override fun zoomCamera(zoom: Float) { camera.zoom = zoom }

    /** Asked for the camera or the position: on with what was allowed. */
    fun answered() { if (open) showCamera(may(Manifest.permission.CAMERA)) else begin() }

    override fun showOnMap(top: Top) {
        endMountains()
        app.goTo(top.lat, top.lon, SUMMIT_KM)
        app.pickPlace(top.name, top.metres?.let { "%,d m".format(it) }, top.lat, top.lon)
    }

    companion object {
        const val REQUEST_MOUNTAINS = 3
        private const val ASKED = "mountains_asked"
        /** The outlines are worked out anew this far on. */
        private const val MOVED_METRES = 40f
        private const val LOADING_MS = 300L
        private const val RESTING_MS = 2_000L
        /** A summit is flown to at this height, km. */
        private const val SUMMIT_KM = 9.0
    }
}
