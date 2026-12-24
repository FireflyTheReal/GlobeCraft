package app.globecraft.mobile

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.SurfaceTexture
import android.view.Choreographer
import android.view.MotionEvent
import android.view.Surface
import android.view.TextureView
import android.view.VelocityTracker
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.exp
import kotlin.math.hypot
import kotlin.math.ln

/**
 * The globe, drawn by Rust into this view's Surface, moved by the gestures below
 * (Google Maps' model). Frames are asked for once per display refresh, and only while
 * the globe has work (a gesture, momentum, a frame, downloads).
 *
 * A TextureView, not a SurfaceView: it is drawn with the other views, so the borders
 * and names over it (`OverlayView`) reach the screen in the same refresh as the frame
 * they belong to. A SurfaceView's frames went to the screen a refresh or two ahead of
 * them, and the names dragged behind the globe while it moved.
 */
@SuppressLint("ViewConstructor")
class GlobeView(context: Context, private val handle: Long) :
    TextureView(context), TextureView.SurfaceTextureListener, Choreographer.FrameCallback {

    var onStats: ((String) -> Unit)? = null
    /** A new frame is on screen: its borders, names and markers changed. */
    var onFrame: (() -> Unit)? = null
    /** A single tap on the globe, at (x, y) dp (a marker under it opens). */
    var onTap: ((Float, Float) -> Unit)? = null
    /** A finger held still on the globe, at (x, y) dp. */
    var onLongPress: ((Float, Float) -> Unit)? = null
    /** Every display refresh while ticking (to collect the Rust side's answers). */
    var onTick: (() -> Unit)? = null
    /** Any gesture moved the globe (the compass and markers follow). */
    var onMoved: (() -> Unit)? = null

    private val density = resources.displayMetrics.density
    private var ticking = false
    private var paused = false
    private var touching = false
    private var lastStats = 0L

    private enum class Mode { NONE, ONE, QUICK_ZOOM, TWO_UNDECIDED, TWO_ZOOM, TWO_TILT }
    private var mode = Mode.NONE
    private var lastX = 0f
    private var lastY = 0f
    private var downX = 0f
    private var downY = 0f
    private var downTime = 0L
    private var lastTapTime = 0L
    private var lastTapX = 0f
    private var lastTapY = 0f
    private var lastSpan = 0f
    private var lastAngle = 0f
    private var lastCx = 0f
    private var lastCy = 0f
    private var startSpan = 0f
    private var startAngle = 0f
    private var startCx = 0f
    private var startCy = 0f
    private var startY0 = 0f
    private var startY1 = 0f
    private var twoDownTime = 0L

    private val longPress = Runnable {
        if (mode == Mode.ONE && downTime != 0L) {
            downTime = 0 // not a tap any more
            mode = Mode.NONE
            onLongPress?.invoke(dp(downX), dp(downY))
        }
    }

    private var surface: Surface? = null

    init {
        surfaceTextureListener = this
        isOpaque = true
        contentDescription = context.getString(R.string.globe_description)
    }

    // --- Surface ---------------------------------------------------------------------

    override fun onSurfaceTextureAvailable(texture: SurfaceTexture, width: Int, height: Int) {
        val made = Surface(texture)
        surface = made
        GlobeNative.setSurface(handle, made)
        GlobeNative.setSize(handle, width, height, density)
        startTicking()
    }

    override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, width: Int, height: Int) {
        GlobeNative.setSize(handle, width, height, density)
        startTicking()
    }

    override fun onSurfaceTextureDestroyed(texture: SurfaceTexture): Boolean {
        GlobeNative.setSurface(handle, null)
        surface?.release()
        surface = null
        return true
    }

    override fun onSurfaceTextureUpdated(texture: SurfaceTexture) {}

    // --- Ticking ---------------------------------------------------------------------

    fun pause() {
        paused = true
    }

    fun resume() {
        paused = false
        startTicking()
    }

    private fun startTicking() {
        if (!ticking && !paused) {
            ticking = true
            Choreographer.getInstance().postFrameCallback(this)
        }
    }

    override fun doFrame(frameTimeNanos: Long) {
        if (paused) {
            ticking = false
            return
        }
        val answer = GlobeNative.tick(handle)
        val busy = answer and GlobeNative.TICK_BUSY != 0
        // The frame's buffer reaches this view by a message the texture posts to this
        // thread; the overlays follow it there, so both are drawn in the same refresh.
        if (answer and GlobeNative.TICK_NEW_FRAME != 0) post { onFrame?.invoke() }
        onTick?.invoke()
        val now = System.currentTimeMillis()
        if (now - lastStats > 500) {
            lastStats = now
            GlobeNative.stats(handle)?.let { onStats?.invoke(it) }
        }
        if (busy || touching) {
            Choreographer.getInstance().postFrameCallback(this)
        } else {
            ticking = false
        }
    }

    // --- Gestures (all distances in dp) -----------------------------------------------
    //
    // As Google Maps: one finger drags, two pinch (turning only once they have twisted
    // past ROTATE_START_DEG), or drag up and down together to tilt. Double-tap zooms
    // in, a two-finger tap out; double-tap, hold and drag zooms (down in, up out). A
    // drag let go while moving carries on and slows, and so does a pinch's zoom (the
    // Rust side coasts). A pinch zooms about the fingers without moving the map with
    // them, and the finger left after it does nothing until it is lifted (Julien,
    // 11 Dec: "no moving while zooming, zooming needs momentum too").

    private fun dp(px: Float) = px / density

    private fun twoFinger(event: MotionEvent): FloatArray {
        val x0 = event.getX(0); val y0 = event.getY(0)
        val x1 = event.getX(1); val y1 = event.getY(1)
        val angle = Math.toDegrees(atan2((y1 - y0).toDouble(), (x1 - x0).toDouble())).toFloat()
        return floatArrayOf(hypot(x1 - x0, y1 - y0), angle, (x0 + x1) / 2, (y0 + y1) / 2)
    }

    private fun turn(from: Float, to: Float): Float {
        var d = to - from
        while (d > 180) d -= 360
        while (d < -180) d += 360
        return d
    }

    private var velocity: VelocityTracker? = null
    private var rotating = false
    private var quickMoved = false

    /**
     * Recent two-finger samples (ms since the gesture began, ln of the zoom so far,
     * centre x, y in px, degrees turned and tilted so far). The times count from the gesture's start: event times count from the
     * phone's start, and as a Float they are whole 32 or 64 ms apart once it has run a
     * few days, so a pinch's last moments measured no time and no speed (preview12 on
     * Julien's phone: "still no zoom momentum", 11 Dec).
     */
    private val zoomSamples = ArrayDeque<FloatArray>()
    private var zoomLog = 0f
    private var turnSum = 0f
    private var tiltSum = 0f
    private var zoomStart = 0L

    private fun sampleZoom(time: Long, cx: Float, cy: Float) {
        if (zoomSamples.isEmpty()) zoomStart = time
        val at = (time - zoomStart).toFloat()
        zoomSamples.addLast(floatArrayOf(at, zoomLog, cx, cy, turnSum, tiltSum))
        while (zoomSamples.size > 2 && at - zoomSamples.first()[0] > VELOCITY_WINDOW_MS) zoomSamples.removeFirst()
    }

    /** Carries on the zoom, the turn and the tilt at the rate of the last moment. */
    private fun flingZoom(time: Long) {
        val first = zoomSamples.firstOrNull() ?: return
        val last = zoomSamples.last()
        val at = (time - zoomStart).toFloat()
        val seconds = (at - first[0]) / 1000f
        zoomSamples.clear()
        if (seconds <= 0f || at - last[0] > VELOCITY_WINDOW_MS) return
        fling(
            0f, 0f, (last[1] - first[1]) / seconds, dp(last[2]), dp(last[3]),
            (last[4] - first[4]) / seconds, (last[5] - first[5]) / seconds,
        )
    }

    private fun fling(vx: Float, vy: Float, zoom: Float, x: Float, y: Float, turn: Float = 0f, tilt: Float = 0f) {
        GlobeNative.call(handle, "fling", "{\"vx\":$vx,\"vy\":$vy,\"zoom\":$zoom,\"x\":$x,\"y\":$y,\"turn\":$turn,\"tilt\":$tilt}")
        startTicking()
    }

    private fun zoomBy(scale: Float, x: Float, y: Float) {
        GlobeNative.pinch(handle, scale, x, y)
        zoomLog += ln(scale)
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                GlobeNative.call(handle, "stop_fling", "{}")
                touching = true
                velocity?.recycle()
                velocity = VelocityTracker.obtain().also { it.addMovement(event) }
                lastX = event.x; lastY = event.y
                downX = event.x; downY = event.y
                downTime = event.eventTime
                zoomSamples.clear(); zoomLog = 0f; turnSum = 0f; tiltSum = 0f
                val again = event.eventTime - lastTapTime < DOUBLE_TAP_MS &&
                    dp(hypot(event.x - lastTapX, event.y - lastTapY)) < DOUBLE_TAP_SLOP_DP
                if (again) {
                    mode = Mode.QUICK_ZOOM
                    quickMoved = false
                } else {
                    mode = Mode.ONE
                    postDelayed(longPress, LONG_PRESS_MS)
                }
                startTicking()
            }
            MotionEvent.ACTION_POINTER_DOWN -> if (event.pointerCount == 2) {
                removeCallbacks(longPress)
                val (span, angle, cx, cy) = twoFinger(event)
                mode = Mode.TWO_UNDECIDED
                rotating = false
                lastSpan = span; startSpan = span
                lastAngle = angle; startAngle = angle
                lastCx = cx; lastCy = cy; startCx = cx; startCy = cy
                startY0 = event.getY(0); startY1 = event.getY(1)
                twoDownTime = event.eventTime
                zoomSamples.clear(); zoomLog = 0f; turnSum = 0f; tiltSum = 0f
            }
            MotionEvent.ACTION_MOVE -> {
                velocity?.addMovement(event)
                when (mode) {
                    Mode.ONE -> {
                        if (dp(hypot(event.x - downX, event.y - downY)) > TOUCH_SLOP_DP) {
                            removeCallbacks(longPress)
                        }
                        GlobeNative.pan(handle, dp(event.x - lastX), dp(event.y - lastY))
                        lastX = event.x; lastY = event.y
                        onMoved?.invoke()
                    }
                    Mode.QUICK_ZOOM -> {
                        if (dp(abs(event.y - downY)) > TOUCH_SLOP_DP) quickMoved = true
                        if (quickMoved) {
                            // Down zooms in, up zooms out, around where the finger came down.
                            zoomBy(exp(dp(event.y - lastY) * QUICK_ZOOM_PER_DP), dp(downX), dp(downY))
                            sampleZoom(event.eventTime, downX, downY)
                            onMoved?.invoke()
                        }
                        lastX = event.x; lastY = event.y
                    }
                    Mode.TWO_UNDECIDED, Mode.TWO_ZOOM, Mode.TWO_TILT -> if (event.pointerCount >= 2) {
                        val (span, angle, cx, cy) = twoFinger(event)
                        if (mode == Mode.TWO_UNDECIDED) {
                            // Until the gesture is decided nothing is applied; once it is,
                            // everything since the fingers came down is (nothing is lost).
                            lastSpan = startSpan; lastAngle = startAngle; lastCx = startCx; lastCy = startCy
                            // Both fingers up or down together, about as far, tilt; spread,
                            // pinched or twisted, zoom. Two fingers sliding together do
                            // nothing until one of those shows: a moving centre counted as
                            // a pinch, and it was always past 16 dp before a tilt's 20 dp
                            // rise (Julien, 11 Dec: "2 finger tilt is often read as zoom").
                            val dy0 = dp(event.getY(0) - startY0)
                            val dy1 = dp(event.getY(1) - startY1)
                            val rise = dp(abs(cy - startCy))
                            val across = dp(abs(cx - startCx))
                            val stretch = dp(abs(span - startSpan))
                            val twist = abs(turn(startAngle, angle))
                            val together = dy0 * dy1 > 0 &&
                                minOf(abs(dy0), abs(dy1)) > maxOf(abs(dy0), abs(dy1)) * TILT_EVEN_SHARE
                            mode = when {
                                together && rise > TILT_START_DP && across < rise &&
                                    stretch < rise * 0.5f && twist < 10 -> Mode.TWO_TILT
                                stretch > PINCH_START_DP || twist > 8 -> Mode.TWO_ZOOM
                                else -> Mode.TWO_UNDECIDED
                            }
                        }
                        when (mode) {
                            Mode.TWO_ZOOM -> {
                                if (lastSpan > 0) zoomBy(span / lastSpan, dp(cx), dp(cy))
                                // No turning while pinching, until the fingers clearly twist.
                                if (!rotating && abs(turn(startAngle, angle)) > ROTATE_START_DEG) {
                                    rotating = true
                                    lastAngle = angle
                                }
                                if (rotating) {
                                    GlobeNative.rotate(handle, turn(lastAngle, angle))
                                    turnSum += turn(lastAngle, angle)
                                }
                                sampleZoom(event.eventTime, cx, cy)
                            }
                            // Fingers moving up lean the view toward the horizon.
                            Mode.TWO_TILT -> {
                                val lean = -dp(cy - lastCy) * TILT_DEG_PER_DP
                                GlobeNative.tilt(handle, lean)
                                tiltSum += lean
                                sampleZoom(event.eventTime, cx, cy)
                            }
                            else -> {}
                        }
                        onMoved?.invoke()
                        lastSpan = span; lastAngle = angle; lastCx = cx; lastCy = cy
                    }
                    Mode.NONE -> {}
                }
            }
            MotionEvent.ACTION_POINTER_UP -> {
                // A two-finger tap zooms out; two fingers slid and let go quickly do not.
                if (mode == Mode.TWO_UNDECIDED && event.eventTime - twoDownTime < 250 &&
                    dp(hypot(lastCx - startCx, lastCy - startCy)) < TOUCH_SLOP_DP
                ) {
                    GlobeNative.pinch(handle, 0.5f, dp(lastCx), dp(lastCy))
                } else if (mode == Mode.TWO_ZOOM || mode == Mode.TWO_TILT) {
                    flingZoom(event.eventTime)
                }
                // The finger that stays does nothing until it is lifted: it would drag
                // the map after the pinch, and its fling replaced the zoom's glide.
                if (event.pointerCount == 2) {
                    mode = Mode.NONE
                    downTime = 0
                    velocity?.clear()
                }
            }
            MotionEvent.ACTION_UP -> {
                removeCallbacks(longPress)
                touching = false
                velocity?.addMovement(event)
                when (mode) {
                    Mode.QUICK_ZOOM -> {
                        if (quickMoved) {
                            flingZoom(event.eventTime)
                        } else {
                            // A double tap: closer, around it.
                            GlobeNative.pinch(handle, 2f, dp(event.x), dp(event.y))
                            onMoved?.invoke()
                        }
                        lastTapTime = 0
                    }
                    Mode.ONE -> {
                        val tap = downTime != 0L && event.eventTime - downTime < 250 &&
                            dp(hypot(event.x - downX, event.y - downY)) < TOUCH_SLOP_DP
                        if (tap) {
                            lastTapTime = event.eventTime; lastTapX = event.x; lastTapY = event.y
                            onTap?.invoke(dp(event.x), dp(event.y))
                        } else {
                            velocity?.let { tracker ->
                                tracker.computeCurrentVelocity(1000)
                                val vx = dp(tracker.xVelocity)
                                val vy = dp(tracker.yVelocity)
                                if (hypot(vx, vy) > FLING_MIN_DP_S) fling(vx, vy, 0f, 0f, 0f)
                            }
                        }
                    }
                    else -> {}
                }
                velocity?.recycle(); velocity = null
                mode = Mode.NONE
                startTicking()
            }
            MotionEvent.ACTION_CANCEL -> {
                removeCallbacks(longPress)
                touching = false
                velocity?.recycle(); velocity = null
                mode = Mode.NONE
            }
        }
        return true
    }

    private companion object {
        /** A finger held this long without moving picks the place under it. */
        const val LONG_PRESS_MS = 450L
        /** A finger that moved less than this is still a tap or a long press. */
        const val TOUCH_SLOP_DP = 8f
        /** A second tap this soon and this near is a double tap (or the start of a drag zoom). */
        const val DOUBLE_TAP_MS = 300L
        const val DOUBLE_TAP_SLOP_DP = 30f
        /** Two fingers turn the map only once they have twisted this far. */
        const val ROTATE_START_DEG = 15f
        /** A one-finger drag zoom: e times closer per this many dp down (1/120). */
        const val QUICK_ZOOM_PER_DP = 1f / 120f
        /** Two fingers moved up or down together this far, as evenly as this, tilt. */
        const val TILT_START_DP = 12f
        const val TILT_DEG_PER_DP = 0.3f
        const val TILT_EVEN_SHARE = 0.4f
        /** Two fingers spread or pinched this far zoom. */
        const val PINCH_START_DP = 14f
        /** Speeds measured over this last stretch of a gesture. */
        const val VELOCITY_WINDOW_MS = 100L
        /** A drag let go slower than this stops where it is. */
        const val FLING_MIN_DP_S = 150f
    }
}
