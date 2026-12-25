package app.globecraft.mobile

import android.annotation.SuppressLint
import android.content.Context
import android.hardware.GeomagneticField
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Looper
import android.view.Choreographer
import android.view.Surface
import android.view.WindowManager
import kotlin.math.acos
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.sin
import kotlin.math.sqrt

/**
 * The phone's own senses for the globe: its position (GPS or network), which way it
 * points and how it is tilted ([Held]), and whether the
 * network is metered (prefetching and offline downloads wait for Wi-Fi).
 */
class Sensors(private val context: Context) {
    private val locations = context.getSystemService(LocationManager::class.java)
    private val sensors = context.getSystemService(SensorManager::class.java)
    private val network = context.getSystemService(ConnectivityManager::class.java)

    var onLocation: ((Location) -> Unit)? = null
    /** How the phone is held, as smoothly as chosen ([Smoothness]). */
    var onOrientation: ((Held) -> Unit)? = null
    var onMetered: ((Boolean) -> Unit)? = null
    /** The phone has a network, or lost its last one. */
    var onOnline: ((Boolean) -> Unit)? = null

    private var locating = false
    private var orienting = false
    /** How the phone is held as its sensors say, and what follows it. */
    private var goal: Held? = null
    private val follower = Follower()
    private val north = North()
    /** Where the phone last was; for how far its compass is off there, too. */
    var place: Location? = null
        private set

    private val locationListener = LocationListener { location -> place = location; onLocation?.invoke(location) }

    /** Starts position updates; the caller has the location permission. */
    @SuppressLint("MissingPermission")
    fun startLocation() {
        if (locating) return
        locating = true
        for (provider in PROVIDERS) {
            if (!locations.allProviders.contains(provider)) continue
            locations.getLastKnownLocation(provider)?.let(locationListener::onLocationChanged)
            locations.requestLocationUpdates(provider, LOCATION_INTERVAL_MS, LOCATION_MIN_METRES, locationListener, Looper.getMainLooper())
            if (provider == LocationManager.FUSED_PROVIDER) break
        }
    }

    fun stopLocation() {
        if (!locating) return
        locating = false
        locations.removeUpdates(locationListener)
    }

    private val orientationListener = object : SensorEventListener {
        private val rotation = FloatArray(9)
        override fun onSensorChanged(event: SensorEvent) {
            SensorManager.getRotationMatrixFromVector(rotation, event.values)
            @Suppress("DEPRECATION")
            val told = held(rotation, context.getSystemService(WindowManager::class.java).defaultDisplay.rotation)
            // By the compass, or by the gyroscope once the compass has told it north.
            val compass = event.sensor.type == Sensor.TYPE_ROTATION_VECTOR
            if (compass && turning) {
                north.compass(told.heading + declination)
                if (north.told) sensors.unregisterListener(this, event.sensor)
                return
            }
            if (!compass) north.gyroscope(told.heading)
            val off = if (compass) declination else north.off(event.timestamp) ?: return
            goal = Held((told.heading + off + 360f) % 360f, told.pitch, told.roll)
        }
        override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) {}
    }

    /** Tells how the phone is held once a picture, however often its sensors speak. */
    private val steps = object : Choreographer.FrameCallback {
        private var before = 0L
        fun begin() {
            before = 0L
            Choreographer.getInstance().postFrameCallback(this)
        }
        override fun doFrame(time: Long) {
            if (!orienting) return
            Choreographer.getInstance().postFrameCallback(this)
            val seconds = if (before == 0L) 0f else ((time - before) / 1e9f).coerceIn(0f, LONGEST_STEP_S)
            before = time
            val smooth = Smoothness.of(context).let { if (beside) it.coerceAtMost(Smoothness.AT_FIRST) else it }
            goal?.let { follower.follow(it, seconds, smooth, closer) }?.let { onOrientation?.invoke(it) }
        }
    }

    /** What is looked at is drawn this much nearer than in its overview: the steadier it is held. */
    var closer = 1f
    /** It lies over the camera's picture, which is never late: not too far behind it. */
    var beside = false

    /** Whether the gyroscope tells the turns, and how far the compass is off true north. */
    private var turning = false
    private var declination = 0f

    /**
     * Starts telling how the phone is held; false without a sensor for it. The compass
     * only tells where north is as it starts, then the gyroscope how the phone turns:
     * magnets nearby pull the compass about. Without a compass the first heading is
     * [without].
     */
    fun startOrientation(without: Float = 0f): Boolean {
        stopOrientation()
        val compass = sensors.getDefaultSensor(Sensor.TYPE_ROTATION_VECTOR)
        val gyroscope = sensors.getDefaultSensor(Sensor.TYPE_GAME_ROTATION_VECTOR)
        goal = null
        follower.begin()
        closer = 1f
        beside = false
        turning = gyroscope != null
        declination = declinationHere()
        north.begin(without, compass != null)
        orienting = true
        val heard = listOfNotNull(compass, gyroscope).count {
            sensors.registerListener(orientationListener, it, READING_US)
        }
        if (heard == 0) stopOrientation() else steps.begin()
        return heard > 0
    }

    /** How far magnetic north lies east of true north where the phone is, if known (degrees). */
    @SuppressLint("MissingPermission")
    private fun declinationHere(): Float {
        val here = place ?: runCatching {
            PROVIDERS.filter { it in locations.allProviders }.firstNotNullOfOrNull { locations.getLastKnownLocation(it) }
        }.getOrNull() ?: return 0f
        return GeomagneticField(
            here.latitude.toFloat(), here.longitude.toFloat(), here.altitude.toFloat(), System.currentTimeMillis(),
        ).declination
    }

    fun stopOrientation() {
        if (!orienting) return
        orienting = false
        sensors.unregisterListener(orientationListener)
        Choreographer.getInstance().removeFrameCallback(steps)
    }

    private val networkCallback = object : ConnectivityManager.NetworkCallback() {
        override fun onCapabilitiesChanged(net: Network, caps: NetworkCapabilities) {
            onMetered?.invoke(!caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED))
            onOnline?.invoke(true)
        }
        override fun onLost(net: Network) {
            onMetered?.invoke(true)
            onOnline?.invoke(false)
        }
    }

    fun startNetwork() {
        network.registerDefaultNetworkCallback(networkCallback)
        // Started without any network, nothing calls.
        if (network.activeNetwork == null) onOnline?.invoke(false)
    }

    fun stopNetwork() {
        runCatching { network.unregisterNetworkCallback(networkCallback) }
    }

    private companion object {
        val PROVIDERS = listOf(LocationManager.FUSED_PROVIDER, LocationManager.GPS_PROVIDER, LocationManager.NETWORK_PROVIDER)
        const val LOCATION_INTERVAL_MS = 2_000L
        const val LOCATION_MIN_METRES = 2f
        /** A hundred readings a second. */
        const val READING_US = 10_000
        const val LONGEST_STEP_S = 0.1f
    }
}

/**
 * Where the back of the phone points: [heading] in degrees from north, [pitch] 0 straight
 * down, 90 level, 180 up; and its [roll]: tilted sideways, the right side down positive.
 */
class Held(val heading: Float, val pitch: Float, val roll: Float)

/**
 * How far the gyroscope's headings, counted from anywhere, are off true north: told by
 * the compass in the first [SETTLE_NS], what it says last the most, then left alone.
 */
class North {
    private var without = 0f
    /** The compass has had its say. */
    var told = false
        private set
    private var began = 0L
    private var off: Float? = null
    private var gyroscope = Float.NaN

    /** Starts anew; without a [compass] (or a word from it) the first heading is [without]. */
    fun begin(without: Float, compass: Boolean) {
        this.without = without
        told = !compass
        began = 0L
        off = null
        gyroscope = Float.NaN
    }

    fun gyroscope(heading: Float) { gyroscope = heading }

    /** The compass's word on where the phone points now. */
    fun compass(heading: Float) {
        if (gyroscope.isNaN() || told) return
        val now = turned(gyroscope, heading)
        off = off?.let { it + turned(it, now) * NEWEST_SHARE } ?: now
    }

    /** What to add to the gyroscope's heading at [time] (ns); null while the compass is awaited. */
    fun off(time: Long): Float? {
        if (began == 0L) began = time
        if (time - began > SETTLE_NS) told = true
        if (told && off == null) off = turned(gyroscope, without)
        return off
    }

    private companion object {
        const val SETTLE_NS = 1_000_000_000L
        /** Its first words can still be off while the phone's senses wake. */
        const val NEWEST_SHARE = 0.15f
    }
}

private fun degrees(radians: Float) = Math.toDegrees(radians.toDouble()).toFloat()

/** The sine of the pitch (30 degrees) from which the back alone tells the heading. */
private const val RAISED_LEVEL = 0.5f

/** How far it is from one heading to another, degrees, right positive. */
fun turned(from: Float, to: Float): Float = ((to - from) % 360 + 540) % 360 - 180

/**
 * How the phone is held by its [rotation] matrix (rows: east, north and up; columns: the
 * phone's right, top and front), its display turned by [display]. A phone tilted
 * sideways points where it pointed; only its roll changes.
 */
fun held(rotation: FloatArray, display: Int): Held {
    // The screen's top as it is read: the phone's own top, or a side.
    val (axis, sign) = when (display) {
        Surface.ROTATION_90 -> 0 to 1f
        Surface.ROTATION_180 -> 1 to -1f
        Surface.ROTATION_270 -> 0 to -1f
        else -> 1 to 1f
    }
    // How far the front faces up is the cosine of the pitch.
    val down = rotation[8].coerceIn(-1f, 1f)
    val level = sqrt(1 - down * down)
    // Raised, the back alone tells the heading; near flat, where it has none, the
    // screen's top comes in.
    val top = sign * down * (1 - level / RAISED_LEVEL).coerceAtLeast(0f)
    val east = -rotation[2] * level + rotation[axis] * top
    val north = -rotation[5] * level + rotation[3 + axis] * top
    val heading = atan2(east, north)
    // The screen's top, by the right and the top of a screen held straight there.
    val (topEast, topNorth, topUp) = List(3) { sign * rotation[3 * it + axis] }
    val aside = topEast * cos(heading) - topNorth * sin(heading)
    val upright = (topEast * sin(heading) + topNorth * cos(heading)) * down + topUp * level
    return Held((degrees(heading) + 360f) % 360f, degrees(acos(down)), degrees(atan2(aside, upright)))
}
