package app.globecraft.mobile

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Matrix
import android.graphics.RectF
import android.graphics.SurfaceTexture
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.util.Size
import android.view.Surface
import android.view.TextureView
import android.view.WindowManager
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/** The preview's size at most (a full HD picture fills any phone's screen). */
private const val MOST_WIDE = 1920
private const val MOST_HIGH = 1080
/** At night the camera looks so long at a time, and so sensitively. */
private const val NIGHT_LOOK_NS = 125_000_000L
private const val NIGHT_ISO = 3_200

/** The largest of [sizes] a preview needs, 16:9 if there is one, longest side first. */
fun previewSize(sizes: List<Size>): Size? {
    val fits = sizes.filter { it.width <= MOST_WIDE && it.height <= MOST_HIGH }.ifEmpty { sizes }
    return fits.minWithOrNull(compareBy({ abs(it.width * 9 - it.height * 16) > 16 }, { -it.width * it.height }))
}

/**
 * How many px of a [preview] one radian takes in its middle: the lens's focal length in px
 * of the sensor ([sensorPx] over [sensorMm] wide), of which the preview shows the largest
 * part of [active] with its own shape.
 */
fun previewFocal(focalMm: Float, sensorMm: Float, sensorPx: Int, active: Size, preview: Size): Float {
    val shown = min(active.width.toFloat(), active.height.toFloat() * preview.width / preview.height)
    return focalMm / sensorMm * sensorPx * preview.width / shown
}

/** The preview (its long side across the sensor) fills the screen: this many screen px to one of its own. */
fun previewScale(wide: Int, high: Int, preview: Size): Float {
    val (long, short) = max(wide, high) to min(wide, high)
    return max(long.toFloat() / preview.width, short.toFloat() / preview.height)
}

/**
 * Undoes how a TextureView stretches the preview over itself: upright for a [display]
 * turned any way, filling it, [zoom] times nearer.
 */
fun previewMatrix(wide: Int, high: Int, preview: Size, display: Int, zoom: Float): Matrix {
    val matrix = Matrix()
    val view = RectF(0f, 0f, wide.toFloat(), high.toFloat())
    val scale = previewScale(wide, high, preview)
    val lying = display == Surface.ROTATION_90 || display == Surface.ROTATION_270
    // The picture as it comes stands upright on a phone held upright.
    val picture = RectF(0f, 0f, preview.height * scale, preview.width * scale)
    picture.offset(view.centerX() - picture.centerX(), view.centerY() - picture.centerY())
    matrix.setRectToRect(view, picture, Matrix.ScaleToFit.FILL)
    val turn = when (display) { Surface.ROTATION_90 -> -90f; Surface.ROTATION_180 -> 180f; Surface.ROTATION_270 -> 90f; else -> 0f }
    if (lying || turn != 0f) matrix.postRotate(turn, view.centerX(), view.centerY())
    matrix.postScale(zoom, zoom, view.centerX(), view.centerY())
    return matrix
}

/** The back camera's picture in a view; it is only looked at, never kept. */
class BackCamera(private val context: Context, private val onFocal: (Float) -> Unit, private val onFailure: () -> Unit) {
    private val manager = context.getSystemService(CameraManager::class.java)
    private var device: CameraDevice? = null
    private var view: TextureView? = null
    private var preview: Size? = null
    private var focal = 0f
    /** Opened and closed again before the camera answered. */
    private var wanted = false
    /** It is night: only a long look shows anything. Told before it opens. */
    var dark = false
    var zoom = 1f
        set(value) { if (value != field) { field = value; fit() } }

    /** Shows the picture in [view] once it has a surface. */
    fun open(view: TextureView) {
        if (wanted && this.view === view) return
        close()
        this.view = view
        wanted = true
        view.surfaceTextureListener = object : TextureView.SurfaceTextureListener {
            override fun onSurfaceTextureAvailable(surface: SurfaceTexture, width: Int, height: Int) = start()
            override fun onSurfaceTextureSizeChanged(surface: SurfaceTexture, width: Int, height: Int) = fit()
            override fun onSurfaceTextureDestroyed(surface: SurfaceTexture): Boolean { close(); return true }
            override fun onSurfaceTextureUpdated(surface: SurfaceTexture) {}
        }
        if (view.isAvailable) start()
    }

    fun close() {
        wanted = false
        device?.close()
        device = null
    }

    /** The caller has the camera permission. */
    @SuppressLint("MissingPermission")
    private fun start() {
        if (!wanted || device != null) return
        try {
            val id = manager.cameraIdList.firstOrNull {
                manager.getCameraCharacteristics(it)[CameraCharacteristics.LENS_FACING] == CameraCharacteristics.LENS_FACING_BACK
            } ?: return onFailure()
            val about = manager.getCameraCharacteristics(id)
            val sizes = about[CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP]?.getOutputSizes(SurfaceTexture::class.java)
            preview = previewSize(sizes.orEmpty().toList()) ?: return onFailure()
            focal = focalOf(about, preview!!)
            fit()
            manager.openCamera(id, context.mainExecutor, object : CameraDevice.StateCallback() {
                override fun onOpened(camera: CameraDevice) { if (wanted) show(camera) else camera.close() }
                override fun onDisconnected(camera: CameraDevice) = lost(camera)
                override fun onError(camera: CameraDevice, error: Int) { lost(camera); onFailure() }
            })
        } catch (_: Exception) {
            // Switched off by a policy, or in use by another app.
            onFailure()
        }
    }

    private fun lost(camera: CameraDevice) {
        camera.close()
        if (device === camera) device = null
    }

    private fun focalOf(about: CameraCharacteristics, preview: Size): Float {
        val lens = about[CameraCharacteristics.LENS_INFO_AVAILABLE_FOCAL_LENGTHS]?.firstOrNull() ?: return 0f
        val sensor = about[CameraCharacteristics.SENSOR_INFO_PHYSICAL_SIZE] ?: return 0f
        val pixels = about[CameraCharacteristics.SENSOR_INFO_PIXEL_ARRAY_SIZE] ?: return 0f
        val active = about[CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE] ?: return 0f
        return previewFocal(lens, sensor.width, pixels.width, Size(active.width(), active.height()), preview)
    }

    private fun show(camera: CameraDevice) {
        device = camera
        val size = preview ?: return
        val texture = view?.surfaceTexture ?: return close()
        texture.setDefaultBufferSize(size.width, size.height)
        val surface = Surface(texture)
        try {
            val request = camera.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
                addTarget(surface)
                set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE)
                // It would move the picture away from where the phone points.
                set(CaptureRequest.CONTROL_VIDEO_STABILIZATION_MODE, CaptureRequest.CONTROL_VIDEO_STABILIZATION_MODE_OFF)
                if (dark) lookLong(this, camera.id)
            }
            camera.createCaptureSession(SessionConfiguration(
                SessionConfiguration.SESSION_REGULAR, listOf(OutputConfiguration(surface)), context.mainExecutor,
                object : CameraCaptureSession.StateCallback() {
                    override fun onConfigured(session: CameraCaptureSession) {
                        runCatching { session.setRepeatingRequest(request.build(), null, null) }
                    }
                    override fun onConfigureFailed(session: CameraCaptureSession) = onFailure()
                },
            ))
        } catch (_: Exception) {
            onFailure()
        }
    }

    /** Looks an eighth of a second at a time, as sensitive as it gets, far away: bright stars show. Where the lens cannot be told so, as it likes. */
    private fun lookLong(request: CaptureRequest.Builder, id: String) {
        val about = manager.getCameraCharacteristics(id)
        val may = about[CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES] ?: return
        if (CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_MANUAL_SENSOR !in may) return
        val times = about[CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE] ?: return
        val senses = about[CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE] ?: return
        request.set(CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_MODE_OFF)
        request.set(CaptureRequest.SENSOR_EXPOSURE_TIME, times.clamp(NIGHT_LOOK_NS))
        request.set(CaptureRequest.SENSOR_FRAME_DURATION, NIGHT_LOOK_NS)
        request.set(CaptureRequest.SENSOR_SENSITIVITY, senses.clamp(NIGHT_ISO))
        request.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_OFF)
        request.set(CaptureRequest.LENS_FOCUS_DISTANCE, 0f)
    }

    private fun fit() {
        val (view, size) = (view ?: return) to (preview ?: return)
        if (view.width == 0) return
        @Suppress("DEPRECATION")
        val display = context.getSystemService(WindowManager::class.java).defaultDisplay.rotation
        view.setTransform(previewMatrix(view.width, view.height, size, display, zoom))
        if (focal > 0) onFocal(focal * previewScale(view.width, view.height, size))
    }
}
