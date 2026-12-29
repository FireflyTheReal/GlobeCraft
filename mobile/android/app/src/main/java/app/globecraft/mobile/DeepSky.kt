package app.globecraft.mobile

import android.content.res.AssetManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BlendMode
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.RadialGradient
import android.graphics.RectF
import android.graphics.Shader
import android.os.Handler
import android.os.Looper
import org.json.JSONArray
import java.util.concurrent.Executors
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.asin
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.ln
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

/*
 * What appears as the sky is drawn nearer (Julien, 25 Dec 2026: "The fainter stars are
 * next and galaxies are also important to have", "And nebula"): stars only a glass shows,
 * and galaxies, nebulae and clusters, first as the eye sees them, a soft light, then
 * their pictures, lying in the sky as they do.
 */

/** Where something stands, in degrees and as a direction: east, north and up. */
open class Stands(val bearing: Float, val up: Float) {
    val north: Double
    val east: Double
    val high: Double

    init {
        val (round, height) = Math.toRadians(bearing.toDouble()) to Math.toRadians(up.toDouble())
        east = cos(height) * sin(round)
        north = cos(height) * cos(round)
        high = sin(height)
    }
}

/** Where something seen at [bearing] and [up] is seen [seconds] later at the latitude [lat], the sky having turned with it. */
fun later(bearing: Double, up: Double, lat: Double, seconds: Double): Pair<Double, Double> {
    val turned = -Math.toRadians(seconds * TURNS_DEG_S % 360)
    val (sine, cosine) = sin(turned) to cos(turned)
    val (poleNorth, poleHigh) = Math.toRadians(lat).let { cos(it) to sin(it) }
    val (round, height) = Math.toRadians(bearing) to Math.toRadians(up)
    val (east, north, high) = Triple(cos(height) * sin(round), cos(height) * cos(round), sin(height))
    val along = (north * poleNorth + high * poleHigh) * (1 - cosine)
    val nowEast = east * cosine + (poleNorth * high - poleHigh * north) * sine
    val nowNorth = north * cosine + poleHigh * east * sine + poleNorth * along
    val nowHigh = high * cosine - poleNorth * east * sine + poleHigh * along
    return Math.toDegrees(atan2(nowEast, nowNorth)).mod(360.0) to Math.toDegrees(asin(nowHigh.coerceIn(-1.0, 1.0)))
}

/** Degrees the sky turns in a second. */
const val TURNS_DEG_S = 360 / 86_164.0905

/** Where the sky's directions land on the screen [seconds] after they were reckoned, at the latitude [lat]. */
class SkyAim(aim: Aim, lat: Double, seconds: Double) {
    /** The screen's right, its down and the way into it, turned back with the sky. */
    private val axes = DoubleArray(9)
    private val focal = aim.focal
    var x = 0f
        private set
    var y = 0f
        private set

    init {
        val turned = Math.toRadians(seconds * TURNS_DEG_S % 360)
        val (sine, cosine) = sin(turned) to cos(turned)
        // About the pole, as high in the north as the latitude.
        val (poleNorth, poleHigh) = Math.toRadians(lat).let { cos(it) to sin(it) }
        val from = aim.axes
        for (n in 0 until 3) {
            val (east, north, high) = List(3) { from[3 * n + it] }
            val along = (north * poleNorth + high * poleHigh) * (1 - cosine)
            axes[3 * n] = east * cosine + (poleNorth * high - poleHigh * north) * sine
            axes[3 * n + 1] = north * cosine + poleHigh * east * sine + poleNorth * along
            axes[3 * n + 2] = high * cosine - poleNorth * east * sine + poleHigh * along
        }
    }

    /** False behind. */
    fun find(it: Stands): Boolean {
        val deep = axes[6] * it.east + axes[7] * it.north + axes[8] * it.high
        if (deep < 0.15) return false
        x = ((axes[0] * it.east + axes[1] * it.north + axes[2] * it.high) / deep * focal).toFloat()
        y = ((axes[3] * it.east + axes[4] * it.north + axes[5] * it.high) / deep * focal).toFloat()
        return true
    }

    /** See [wayOf]. */
    fun way(from: Stands, to: Stands, reach: Float, short: Float) = wayOf(axes, focal, from, to, reach, short)

    /** How many px a degree takes in the middle. */
    val perDegree get() = (PI / 180).toFloat() * focal
}

/**
 * What shows of the straight way across the sky from one direction to another, however far
 * off its ends are: both ends' x and y from the middle of the screen, inside a square that
 * [reach]es so far; null where none of it does. It is drawn [short] of its ends, but by no
 * more than a quarter of it each. [axes] are the screen's right, its down and the way into
 * it, [focal] px a radian. (`SkyView::way` of the desktop.)
 */
fun wayOf(axes: DoubleArray, focal: Float, from: Stands, to: Stands, reach: Float, short: Float): FloatArray? {
    // As near to straight aside as a way is followed.
    val least = 0.02
    fun own(at: Stands) = DoubleArray(3) { axes[3 * it] * at.east + axes[3 * it + 1] * at.north + axes[3 * it + 2] * at.high }
    val one = own(from)
    val other = own(to)
    if (one[2] < least && other[2] < least) return null
    fun flat(at: DoubleArray, beside: DoubleArray): Pair<Double, Double> {
        val share = if (at[2] >= least) 0.0 else (least - at[2]) / (beside[2] - at[2])
        val deep = at[2] + (beside[2] - at[2]) * share
        return (at[0] + (beside[0] - at[0]) * share) / deep * focal to (at[1] + (beside[1] - at[1]) * share) / deep * focal
    }
    var (x, y) = flat(one, other)
    val (endX, endY) = flat(other, one)
    var acrossX = endX - x
    var acrossY = endY - y
    val step = min(short / max(hypot(acrossX, acrossY), 1e-9), 0.25)
    x += acrossX * step
    y += acrossY * step
    acrossX *= 1 - 2 * step
    acrossY *= 1 - 2 * step
    var first = 0.0
    var last = 1.0
    for ((at, by) in listOf(x to acrossX, y to acrossY)) {
        if (abs(by) < 1e-9) {
            if (abs(at) > reach) return null
            continue
        }
        val (a, b) = (-reach - at) / by to (reach - at) / by
        first = max(first, min(a, b))
        last = min(last, max(a, b))
    }
    if (first >= last) return null
    return floatArrayOf(
        (x + acrossX * first).toFloat(), (y + acrossY * first).toFloat(),
        (x + acrossX * last).toFloat(), (y + acrossY * last).toFloat(),
    )
}

/** A galaxy, nebula or cluster of the table (`deep_sky.rs`). */
class SkyObject(told: JSONArray) {
    val name: String = told.getString(0)
    /** "M31", "NGC 7000". */
    val designation: String = told.getString(1)
    val common: String = told.getString(2)
    val kind: String = told.getString(3)
    /** Its length and breadth, minutes of arc, and which way it lies, degrees from north to east. */
    val long = max(told.getDouble(4).toFloat(), LEAST_ARCMIN)
    val broad = told.getDouble(5).toFloat().let { if (it > 0) it else long }
    val turned = told.getDouble(6).toFloat()
    private val magnitude = if (told.isNull(7)) null else told.getDouble(7).toFloat()
    val key: String = told.getString(8)
    /** How wide its picture is, minutes of arc; 0 without one. */
    val picture = told.getDouble(9).toFloat()

    /** Named from this rank on: its magnitude, the famous ones of Messier's list and those with a name or a picture sooner. */
    val rank = (magnitude ?: 10.5f) + when {
        designation.matches(MESSIER) -> -0.8f
        name != designation -> 0f
        else -> 1.4f
    } - (if (picture > 0) 0.4f else 0f)

    private companion object {
        val MESSIER = Regex("M\\d+")
        const val LEAST_ARCMIN = 0.2f
    }
}

/** An object over the horizon, as `GlobeNative.nightSky` tells it. */
class SeenObject(val index: Int, val at: Stands, val north: Stands, private val bright: Float, private val standsOut: Float) {
    val over get() = min(bright, standsOut)
    /** Lost in the light of the sky, whatever the glass. */
    val lost get() = standsOut <= 0
    /** How many magnitudes a glass must add to show it, [gain] being added now. */
    fun needs(gain: Float) = gain - bright
}

/** The stars only a glass shows, about where one looks (`GlobeNative.faintStars`). */
class FaintStars(told: IntArray, val asked: Asked) {
    /** What was asked for: about where, how far round, through which glass, in which light, when, before which land. */
    class Asked(val about: Stands, val radius: Float, val gain: Float, val glow: Double, val at: Double, val lat: Double, val lon: Double, val through: Boolean, val land: FloatArray)

    val count = told.size / FIELDS
    val places = Array(count) { Stands(Float.fromBits(told[it * FIELDS]), Float.fromBits(told[it * FIELDS + 1])) }
    val over = FloatArray(count) { Float.fromBits(told[it * FIELDS + 2]) }
    val colours = IntArray(count) { told[it * FIELDS + 3] }

    private companion object {
        const val FIELDS = 4
    }
}

/** What glass makes things look [larger]: so much light it gathers, magnitudes, its eyepiece as wide as the eye. */
fun glassGain(larger: Float) = if (larger <= 1.03f) 0f else (5 * log10(larger)).coerceAtMost(MOST_GAIN)
private const val MOST_GAIN = 9f
/** What binoculars (10×50) and a small telescope (20 cm) add. */
const val BINOCULARS_GAIN = 4.3f

/** The pictures of the sky's objects, read as they are needed; [came] hears when one is there. */
class SkyPictures(private val assets: AssetManager, private val came: () -> Unit) {
    private val main = Handler(Looper.getMainLooper())
    private val reader = Executors.newSingleThreadExecutor()
    private val kept = object : LinkedHashMap<String, Bitmap?>(KEPT, 0.75f, true) {
        override fun removeEldestEntry(eldest: Map.Entry<String, Bitmap?>) = size > KEPT
    }

    /** The picture, or null while it is read. */
    fun of(key: String): Bitmap? {
        if (key in kept) return kept[key]
        kept[key] = null
        reader.execute {
            val read = runCatching { assets.open("sky/$key.webp").use(BitmapFactory::decodeStream) }.getOrNull()
            main.post { if (read != null) { kept[key] = read; came() } }
        }
        return null
    }

    fun end() = reader.shutdown()

    private companion object {
        const val KEPT = 12
    }
}

/** Draws one object after the other: its light, its picture, its outline. */
class ObjectPainter(private val density: Float) {
    private val light = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        isDither = true
        shader = RadialGradient(
            0f, 0f, 1f, intArrayOf(LIGHT, faded(0.62f), faded(0.24f), faded(0.07f), faded(0f)), floatArrayOf(0f, 0.18f, 0.45f, 0.72f, 1f), Shader.TileMode.CLAMP,
        )
    }
    private val picture = Paint(Paint.FILTER_BITMAP_FLAG).apply { blendMode = BlendMode.SCREEN }
    private val outline = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; color = OBJECT }
    private val dashes = DashPathEffect(floatArrayOf(3 * density, 3.5f * density), 0f)
    private val box = RectF()

    /**
     * Draws [one] at ([x], [y]), north [north] degrees right of the screen's top, a degree
     * [perDegree] px wide; [over] the faintest seen by so many magnitudes, looking [larger]
     * than in reality, [marked] with its outline.
     */
    fun draw(canvas: Canvas, one: SkyObject, x: Float, y: Float, north: Float, perDegree: Float, over: Float, larger: Float, marked: Boolean, pictures: SkyPictures) {
        val (long, broad) = one.long / 60 * perDegree to one.broad / 60 * perDegree
        val side = one.picture / 60 * perDegree
        // The picture comes as it grows, and only when things are drawn larger than they are.
        val grown = if (side <= 0) 0f else ((long.coerceAtMost(side) / density - PICTURE_FROM) / PICTURE_GROWS).coerceIn(0f, 1f) * ((larger - 1) / 1.2f).coerceIn(0f, 1f)
        val shown = if (grown > 0) pictures.of(one.key) else null
        val strength = if (shown == null) 0f else grown
        canvas.save()
        canvas.translate(x, y)
        canvas.rotate(north)
        if (shown != null) {
            picture.alpha = (255 * strength).toInt()
            box.set(-side / 2, -side / 2, side / 2, side / 2)
            canvas.drawBitmap(shown, null, box, picture)
        }
        canvas.rotate(-one.turned)
        val seen = ((over + 0.4f) / 3.4f).coerceIn(0f, 1f) * (1 - strength)
        // Its middle is what shows; a cluster's stars shine for themselves.
        if (seen > 0 && one.kind != "dark") {
            val least = 2.6f * density
            canvas.save()
            canvas.scale(max(broad * GLOW, least), max(long * GLOW, least))
            light.alpha = (255 * seen * if (one.kind == "cluster") 0.3f else 0.85f).toInt()
            canvas.drawCircle(0f, 0f, 1f, light)
            canvas.restore()
        }
        val line = (1 - strength) * (1 - (long / density - 260) / 200).coerceIn(0f, 1f)
        if (marked && line > 0) {
            val least = 5.5f * density
            outline.strokeWidth = 1.3f * density
            outline.alpha = (190 * line).toInt()
            outline.pathEffect = if (one.kind == "cluster" || one.kind == "globular") dashes else null
            box.set(-max(broad / 2, if (one.kind == "galaxy") least * 0.55f else least), -max(long / 2, least), max(broad / 2, if (one.kind == "galaxy") least * 0.55f else least), max(long / 2, least))
            // Nebulae have corners.
            if (one.kind in SQUARE) canvas.drawRoundRect(box, min(box.width(), box.height()) * 0.28f, min(box.width(), box.height()) * 0.28f, outline) else canvas.drawOval(box, outline)
        }
        canvas.restore()
    }

    companion object {
        /** Objects are told from stars and satellites by this colour. */
        const val OBJECT = 0xFFCFC2F2.toInt()
        private const val LIGHT = 0xFFE9EAE4.toInt()
        private val SQUARE = setOf("nebula", "remnant", "dark")
        /** Its light fades out this share of its length from its middle. */
        private const val GLOW = 0.42f
        /** The picture begins to show when the object is this long, dp, and shows whole so much further. */
        private const val PICTURE_FROM = 26f
        private const val PICTURE_GROWS = 60f
        private fun faded(share: Float) = (LIGHT and 0xFFFFFF) or ((255 * share).toInt() shl 24)

        /** The rank up to which objects are named, the sky drawn [zoom] times nearer. */
        fun named(zoom: Float) = 3.6f + 2.1f * ln(zoom.coerceAtLeast(1f))

        /** Which way north is on the screen: degrees right of its top. */
        fun northOn(aim: SkyAim, at: Stands, north: Stands): Float {
            if (!aim.find(at)) return 0f
            val (x, y) = aim.x to aim.y
            if (!aim.find(north)) return 0f
            return Math.toDegrees(atan2(aim.x - x, y - aim.y).toDouble()).toFloat()
        }
    }
}

/** "3°", "12'", "50\"": an angle of [arcmin]; the typeface has no primes. */
fun angle(arcmin: Float): String = when {
    arcmin >= 60 -> "${short(arcmin / 60)}°"
    arcmin >= 1 -> "${short(arcmin)}'"
    else -> "${short(arcmin * 60)}\""
}

/** 12, 3.4, 3. */
fun short(value: Float): String = if (value >= 9.95f || (value * 10).roundToInt() % 10 == 0) "%.0f".format(value) else "%.1f".format(value)
