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
import kotlin.math.atan2

/**
 * The phone's own senses for the globe: its position (GPS or network), which way it
 * points (rotation vector: compass heading and how far it is raised), and whether the
 * network is metered (prefetching and offline downloads wait for Wi-Fi).
 */
class Sensors(private val context: Context) {
    private val locations = context.getSystemService(LocationManager::class.java)
    private val sensors = context.getSystemService(SensorManager::class.java)
    private val network = context.getSystemService(ConnectivityManager::class.java)

    var onLocation: ((Location) -> Unit)? = null
    /**
     * Heading (degrees from north), pitch (0 looking down, 90 at the horizon) and roll
     * (degrees, the phone tilted sideways: right side down positive), all smoothed.
     */
    var onOrientation: ((Float, Float, Float) -> Unit)? = null
    var onMetered: ((Boolean) -> Unit)? = null
    /** The phone has a network, or lost its last one. */
    var onOnline: ((Boolean) -> Unit)? = null

    private var locating = false
    private var orienting = false
    private var smoothedHeading = Float.NaN
    private var smoothedPitch = Float.NaN
    private var smoothedRoll = Float.NaN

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
        private val remapped = FloatArray(9)
        private val angles = FloatArray(3)
        override fun onSensorChanged(event: SensorEvent) {
            SensorManager.getRotationMatrixFromVector(rotation, event.values)
            // The phone held upright like a window: the camera looks out of its back.
            @Suppress("DEPRECATION")
            val turn = context.getSystemService(WindowManager::class.java).defaultDisplay.rotation
            val (x, y) = when (turn) {
                Surface.ROTATION_90 -> SensorManager.AXIS_Z to SensorManager.AXIS_MINUS_X
                Surface.ROTATION_180 -> SensorManager.AXIS_MINUS_X to SensorManager.AXIS_MINUS_Z
                Surface.ROTATION_270 -> SensorManager.AXIS_MINUS_Z to SensorManager.AXIS_X
                else -> SensorManager.AXIS_X to SensorManager.AXIS_Z
            }
            SensorManager.remapCoordinateSystem(rotation, x, y, remapped)
            SensorManager.getOrientation(remapped, angles)
            val upright = (Math.toDegrees(angles[0].toDouble()).toFloat() + 360f) % 360f
            // Pitch: lying flat is 0 (looking down at the map), upright is 90.
            val pitch = (90f + Math.toDegrees(angles[1].toDouble()).toFloat()).coerceIn(0f, 90f)
            // Held flat, the upright frame's heading is unstable: take the screen's top.
            SensorManager.getOrientation(rotation, angles)
            val flat = (Math.toDegrees(angles[0].toDouble()).toFloat() + turnDegrees(turn) + 360f) % 360f
            // Sideways tilt (right side down positive), from how high the screen's right
            // and top edges point: about the axis out of the screen held upright, about
            // the screen's up axis held flat.
            val (right, up) = when (turn) {
                Surface.ROTATION_90 -> rotation[7] to -rotation[6]
                Surface.ROTATION_180 -> -rotation[6] to -rotation[7]
                Surface.ROTATION_270 -> -rotation[7] to rotation[6]
                else -> rotation[6] to rotation[7]
            }
            val uprightRoll = Math.toDegrees(atan2(-right.toDouble(), up.toDouble())).toFloat()
            val flatRoll = Math.toDegrees(atan2(-right.toDouble(), rotation[8].toDouble())).toFloat()
            val heading = if (pitch < UPRIGHT_FROM_DEG) flat else upright
            val roll = (if (pitch < UPRIGHT_FROM_DEG) flatRoll else uprightRoll).coerceIn(-90f, 90f)
            smoothedPitch = if (smoothedPitch.isNaN()) pitch else smoothedPitch + (pitch - smoothedPitch) * TILT_SMOOTHING
            smoothedRoll = if (smoothedRoll.isNaN()) roll else smoothedRoll + (roll - smoothedRoll) * TILT_SMOOTHING
            smoothedHeading = if (smoothedHeading.isNaN()) heading else {
                var d = heading - smoothedHeading
                if (d > 180) d -= 360
                if (d < -180) d += 360
                (smoothedHeading + d * HEADING_SMOOTHING + 360f) % 360f
            }
            onOrientation?.invoke(smoothedHeading, smoothedPitch, smoothedRoll)
        }
        override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) {}
        private fun turnDegrees(turn: Int) = when (turn) {
            Surface.ROTATION_90 -> 90f
            Surface.ROTATION_180 -> 180f
            Surface.ROTATION_270 -> 270f
            else -> 0f
        }
    }

    /** Starts compass and tilt updates; false without a rotation sensor. */
    fun startOrientation(): Boolean {
        if (orienting) return true
        val sensor = sensors.getDefaultSensor(Sensor.TYPE_ROTATION_VECTOR) ?: return false
        orienting = sensors.registerListener(orientationListener, sensor, SensorManager.SENSOR_DELAY_GAME)
        smoothedHeading = Float.NaN
        smoothedPitch = Float.NaN
        smoothedRoll = Float.NaN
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
        /** Each sensor reading moves the heading this share of the way. */
        const val HEADING_SMOOTHING = 0.2f
        /** Pitch and roll move this share of the way each reading (about 50 a second). */
        const val TILT_SMOOTHING = 0.25f
        /** Raised past this, the phone counts as held upright (looking out of its back). */
        const val UPRIGHT_FROM_DEG = 45f
    }
}
