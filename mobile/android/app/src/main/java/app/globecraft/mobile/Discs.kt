package app.globecraft.mobile

import android.graphics.Bitmap
import android.graphics.BlendMode
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffColorFilter
import android.graphics.RectF
import android.os.Handler
import android.os.Looper
import java.util.concurrent.Executors
import kotlin.math.abs
import kotlin.math.asin
import kotlin.math.cos
import kotlin.math.sin

/*
 * The discs of the Sun, the Moon and the planets as a glass shows them, and the planets'
 * larger moons (Julien, 26 Dec 2026: "next, also maybe eg. Jupiter's moons"): worked out
 * by `close_up.rs`, laid on the sky here.
 */

/** Half as wide as each body is, km, in the order of `sky_bodies`. */
private val RADII_KM = floatArrayOf(695_700f, 1_737.4f, 2_440.5f, 6_051.8f, 3_396.2f, 71_492f, 60_268f, 25_559f, 24_764f)
const val JUPITER = 5
const val SATURN = 6
private const val NEPTUNE = 8
/** Saturn's rings reach this many times as far as itself. */
private const val RINGS_REACH = 2.27f

/** Half as wide as a body [km] away looks, minutes of arc. */
fun halfArcmin(body: Int, km: Float) = Math.toDegrees(asin((RADII_KM[body] / km).toDouble())).toFloat() * 60

/** The planet a moon of the table (`planets.rs`) goes round, as in `sky_bodies`. */
fun planetOf(moon: Int) = when { moon < 4 -> JUPITER; moon < 11 -> SATURN; moon < 16 -> 7; moon == 16 -> NEPTUNE; moon < 19 -> 4; else -> SATURN }

/** How far each moon of the table gets from its planet at most, minutes of arc. */
val MOON_REACH = floatArrayOf(2.3f, 3.7f, 6f, 10.5f, 0.5f, 0.6f, 0.75f, 1f, 1.4f, 3.3f, 9.6f, 0.17f, 0.25f, 0.34f, 0.56f, 0.75f, 0.28f, 0.58f, 1.45f, 4.5f, 41f, 0.36f, 0.37f, 0.37f, 0.38f, 0.39f, 0.41f, 0.41f, 0.8f, 0.8f, 1.02f)

/** A body's disc, north up, and its moons, as they were [at] (Unix seconds). */
class Disc(told: IntArray, val at: Double) {
    /** From the picture's middle to its side, seconds of arc. */
    val half = Float.fromBits(told[0])
    val side = told[1]

    class Moon(val index: Int, val east: Float, val north: Float, val radius: Float, val magnitude: Float, private val stands: Int) {
        val inFront get() = stands == 1
        val behind get() = stands == 2
        val inShadow get() = stands == 3
    }
    val moons = List(told[2]) { n ->
        val from = HEAD + n * FIELDS
        fun number(field: Int) = Float.fromBits(told[from + field])
        Moon(told[from], number(1), number(2), number(3), number(4), told[from + 5])
    }
    val picture: Bitmap = Bitmap.createBitmap(told, HEAD + moons.size * FIELDS, side, side, side, Bitmap.Config.ARGB_8888)

    private companion object {
        const val HEAD = 3
        const val FIELDS = 6
    }
}

/** The discs as they are needed, one worked out at a time; [came] hears when one is there. */
class Discs(private val place: () -> Pair<Double, Double>, private val came: () -> Unit) {
    private val main = Handler(Looper.getMainLooper())
    private val worker = Executors.newSingleThreadExecutor()
    private val kept = arrayOfNulls<Disc>(RADII_KM.size)
    private var working = false

    /** The disc of a body whose picture is [wide] px wide, as it is at [clock]; null while the first is worked out. */
    fun of(body: Int, wide: Float, clock: Double): Disc? {
        val known = kept[body]
        val side = SIDES.firstOrNull { it >= wide * 0.9f } ?: SIDES.last()
        // It turns, and its moons move on: anew once that shows.
        val lasts = if (body <= 1) 600.0 else (8_000.0 / wide.coerceAtLeast(1f)).coerceIn(8.0, 120.0)
        if (!working && (known == null || known.side < side || known.side > side * 4 || abs(clock - known.at) > lasts)) ask(body, side, clock)
        return known
    }

    private fun ask(body: Int, side: Int, clock: Double) {
        working = true
        val (lat, lon) = place()
        worker.execute {
            val disc = GlobeNative.closeUp(lat, lon, clock, body, side)?.takeIf { it.isNotEmpty() }?.let { Disc(it, clock) }
            main.post {
                working = false
                if (disc != null) { kept[body] = disc; came() }
            }
        }
    }

    fun end() {
        worker.execute { GlobeNative.forgetMaps() }
        worker.shutdown()
    }

    private companion object {
        val SIDES = intArrayOf(64, 128, 256, 400, 640, 1_024, 1_536)
    }
}

/** Lays discs and moons on the sky. */
class DiscPainter(private val density: Float) {
    private val hides = Paint(Paint.FILTER_BITMAP_FLAG)
    private val light = Paint(Paint.FILTER_BITMAP_FLAG).apply { blendMode = BlendMode.SCREEN }
    private val dot = Paint(Paint.ANTI_ALIAS_FLAG)
    private val box = RectF()
    private var hidesFor = 0

    /**
     * Lays [disc] at ([x], [y]), north [north] degrees right of the screen's top, its
     * picture [half] px from middle to side. It hides what is behind with the colour of
     * the [sky] before it, null: nothing does.
     */
    fun lay(canvas: Canvas, disc: Disc, x: Float, y: Float, north: Float, half: Float, sky: Int?, strength: Float) {
        canvas.save()
        canvas.translate(x, y)
        canvas.rotate(north)
        box.set(-half, -half, half, half)
        if (sky != null) {
            if (hidesFor != sky) {
                hidesFor = sky
                hides.colorFilter = PorterDuffColorFilter(sky, PorterDuff.Mode.SRC_IN)
            }
            hides.alpha = (255 * strength).toInt()
            canvas.drawBitmap(disc.picture, null, box, hides)
        }
        light.alpha = (255 * strength).toInt()
        canvas.drawBitmap(disc.picture, null, box, light)
        canvas.restore()
    }

    /**
     * Draws the moons of a planet at ([x], [y]) that show: as bright as [limit] and not
     * hidden, a second of arc being [perArcsec] px wide; [each] hears where, and how large.
     */
    fun moons(canvas: Canvas, disc: Disc, x: Float, y: Float, north: Float, perArcsec: Float, limit: Float, discPx: Float, each: (Disc.Moon, Float, Float, Float) -> Unit) {
        val turn = Math.toRadians(north.toDouble())
        val (sine, cosine) = sin(turn).toFloat() to cos(turn).toFloat()
        for (moon in disc.moons) {
            val over = limit - moon.magnitude
            if (moon.behind || moon.inShadow || over < -0.4f) continue
            // East is to the left of north.
            val (right, down) = -moon.east * perArcsec to -moon.north * perArcsec
            val (atX, atY) = x + right * cosine - down * sine to y + right * sine + down * cosine
            val real = moon.radius * perArcsec
            // Before the disc only what is large enough stands out.
            if (moon.inFront && real < 1.2f * density) continue
            if (!moon.inFront && kotlin.math.hypot(right, down) < discPx + density) continue
            val radius = maxOf(real, (0.9f + 0.3f * over.coerceIn(0f, 6f)) * density * (if (moon.inFront) 0f else 1f))
            dot.color = COLOURS.getOrElse(moon.index) { PALE }
            dot.alpha = (255 * ((over + 0.4f) / 1.6f).coerceIn(0f, 1f)).toInt()
            canvas.drawCircle(atX, atY, radius, dot)
            each(moon, atX, atY, radius)
        }
    }

    companion object {
        /** Io is yellow, Titan orange; the others are ice and rock. */
        private val COLOURS = intArrayOf(0xFFF6E7A6.toInt(), 0xFFEDE6D8.toInt(), 0xFFD8CFC2.toInt(), 0xFFBDB4A8.toInt())
        private const val PALE = 0xFFE3E1DC.toInt()

        /** How far the picture of a body reaches, against its own radius. */
        fun reach(body: Int) = if (body == SATURN) RINGS_REACH else 1f
    }
}
