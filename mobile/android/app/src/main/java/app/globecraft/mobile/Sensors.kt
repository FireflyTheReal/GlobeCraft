package app.globecraft.mobile

import android.annotation.SuppressLint
import android.content.Context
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
import android.view.Surface
import android.view.WindowManager
import kotlin.math.abs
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
    /** How the phone is held, without trembling. */
    var onOrientation: ((Held) -> Unit)? = null
    var onMetered: ((Boolean) -> Unit)? = null
    /** The phone has a network, or lost its last one. */
    var onOnline: ((Boolean) -> Unit)? = null

    private var locating = false
    private var orienting = false
    private var last: Held? = null

    private val locationListener = LocationListener { location -> onLocation?.invoke(location) }

    /** Starts position updates; the caller has the location permission. */
    @SuppressLint("MissingPermission")
    fun startLocation() {
        if (locating) return
        locating = true
        for (provider in listOf(LocationManager.FUSED_PROVIDER, LocationManager.GPS_PROVIDER, LocationManager.NETWORK_PROVIDER)) {
            if (!locations.allProviders.contains(provider)) continue
            locations.getLastKnownLocation(provider)?.let { onLocation?.invoke(it) }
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
            val held = held(rotation, context.getSystemService(WindowManager::class.java).defaultDisplay.rotation)
            val eased = last?.let {
                Held(
                    (it.heading + eased(turned(it.heading, held.heading)) + 360f) % 360f,
                    it.pitch + eased(held.pitch - it.pitch),
                    turned(0f, it.roll + eased(turned(it.roll, held.roll))),
                )
            } ?: held
            last = eased
            onOrientation?.invoke(eased)
        }
        override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) {}
        /** The share of a step taken at once: most of a quick one, less of a tremble. */
        private fun eased(step: Float) = step * (STEADY_SHARE + abs(step) / QUICK_DEG).coerceAtMost(1f)
    }

    /**
     * Starts telling how the phone is held; false without the sensor. [north]: by the
     * compass; else only by the gyroscope, which magnets nearby do not pull about, its
     * headings counted from anywhere.
     */
    fun startOrientation(north: Boolean): Boolean {
        stopOrientation()
        val sensor = (if (north) null else sensors.getDefaultSensor(Sensor.TYPE_GAME_ROTATION_VECTOR))
            ?: sensors.getDefaultSensor(Sensor.TYPE_ROTATION_VECTOR) ?: return false
        last = null
        orienting = sensors.registerListener(orientationListener, sensor, SensorManager.SENSOR_DELAY_GAME)
        return orienting
    }

    fun stopOrientation() {
        if (!orienting) return
        orienting = false
        sensors.unregisterListener(orientationListener)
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
        const val LOCATION_INTERVAL_MS = 2_000L
        const val LOCATION_MIN_METRES = 2f
        /** A small step of the phone is taken by this share a reading (50 a second)... */
        const val STEADY_SHARE = 0.35f
        /** ...and one this large at once. */
        const val QUICK_DEG = 5f
    }
}

/**
 * Where the back of the phone points: [heading] in degrees from north, [pitch] 0 straight
 * down, 90 level, 180 up; and its [roll]: tilted sideways, the right side down positive.
 */
class Held(val heading: Float, val pitch: Float, val roll: Float)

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
