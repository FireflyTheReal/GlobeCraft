package app.globecraft.mobile

import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Paint
import android.graphics.RadialGradient
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.asin
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.ln
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

/*
 * The night sky (Julien, 25 Dec 2026: "look around + current location and time (+slider)
 * + accurate star/planet map and faint marked star signs + star descriptions, … but star
 * visibility varies based on light pollution and time of day"): what stands over a place
 * and shows there, worked out by `night_sky.rs`, drawn as one looks up.
 */

/** Something in the sky: a star of the table, a body (0 the Sun, 1 the Moon, then the planets), a constellation, a satellite by its catalogue number (a train by its middle one's), a galaxy, nebula or cluster, a planet's moon, or an asteroid or comet by the number `small_sky.rs` gave it. */
data class InSky(val kind: Kind, val index: Int) {
    enum class Kind { STAR, BODY, FIGURE, CRAFT, OBJECT, MOON, SMALL }
}

/** A satellite or space station in the sky (`GlobeNative.skyCraft`). */
class Craft(told: FloatArray, at: Int) {
    val norad = told[at].toInt()
    val bearing = told[at + 1]
    val up = told[at + 2]
    val over = told[at + 3]
    val magnitude = told[at + 4]
    val km = told[at + 5]
    val lit = told[at + 6] > 0
    val wasBearing = told[at + 7]
    val wasUp = told[at + 8]
    /** What it is picked and named as: itself, or the middle one of its train. */
    val pickedAs = told[at + 9].toInt()
    val seen get() = up > 0 && over > 0

    companion object {
        private const val FIELDS = 10
        fun all(told: FloatArray) = List(told.size / FIELDS) { Craft(told, it * FIELDS) }
    }
}

/** An asteroid or a comet that shows, [over] magnitudes brighter than the faintest seen; its tail points [away]. */
class SeenSmall(val number: Int, val name: String, val comet: Boolean, val at: Stands, val away: Stands, val over: Float, val magnitude: Float)

/** Those that showed at a moment ([at], Unix seconds): they turn on with the sky. */
class SmallNow(val seen: List<SeenSmall>, val at: Double)

/** When a satellite next passes over, and its way over the sky. */
class CraftPass(
    val rise: Double, val set: Double, val highest: Double, val highestAt: Float,
    /** From when to when the eye sees it, if it does. */
    val shows: Pair<Double, Double>?,
    /** Bearing, height, and 1 where it shows. */
    val way: List<Triple<Float, Float, Boolean>>,
)

/**
 * The sky over a place at a moment ([at], Unix seconds), through a glass that adds [gain]
 * magnitudes, as `GlobeNative.nightSky` tells it.
 */
class SkyNow(flat: IntArray, val at: Double, val gain: Float) {
    private var next = 0
    private val told = flat
    private fun whole() = told[next++]
    private fun number() = Float.fromBits(told[next++])
    private fun stands() = Stands(number(), number())

    /** How dark it is straight up, magnitudes a square arcsecond: now, and there without a moon. */
    val darkness = number()
    val darkest = number()
    /** The faintest star the eye sees, without a glass. */
    val faintest = number()

    private val starCount = whole()
    private val bodyCount = whole()
    private val lineCount = whole()
    private val nameCount = whole()
    private val objectCount = whole()
    private val columns = whole()
    private val rows = whole()

    class Star(val index: Int, bearing: Float, up: Float, val over: Float, val colour: Int) : Stands(bearing, up)
    val stars = List(starCount) { Star(whole(), number(), number(), number(), whole()) }

    class Body(
        val kind: Int, bearing: Float, up: Float, val magnitude: Float,
        val over: Float, val lit: Float, val litTowards: Float, val km: Float, val northwards: Stands,
    ) : Stands(bearing, up)
    val bodies = List(bodyCount) { Body(whole(), number(), number(), number(), number(), number(), number(), number(), stands()) }

    class Line(val figure: Int, val from: Stands, val to: Stands)
    val lines = List(lineCount) { Line(whole(), stands(), stands()) }

    /** Where each constellation's name stands. */
    val names = List(nameCount) { stands() }
    val objects = List(objectCount) { SeenObject(whole(), stands(), stands(), number(), number()) }

    /** The sky's colours: a degree a column from north, from the zenith down past the horizon. */
    val picture: Bitmap = Bitmap.createBitmap(told, next, columns, columns, rows, Bitmap.Config.ARGB_8888)

    /** The sky's colour where [aim] points. */
    fun colourAt(aim: Aim): Int {
        val (east, north, high) = aim.axes.drop(6)
        return colourAt(Math.toDegrees(kotlin.math.atan2(east, north)), Math.toDegrees(asin(high.coerceIn(-1.0, 1.0))))
    }

    fun colourAt(bearing: Double, up: Double): Int {
        return picture.getPixel(Math.floorMod(bearing.toInt(), picture.width), (90 - up).toInt().coerceIn(0, picture.height - 1))
    }

    /** The colour low over the horizon, all round. */
    val low: Int = run {
        val row = next + (rows - 8) * columns
        var (red, green, blue) = Triple(0, 0, 0)
        for (at in row until row + columns) { red += told[at] shr 16 and 255; green += told[at] shr 8 and 255; blue += told[at] and 255 }
        android.graphics.Color.rgb(red / columns, green / columns, blue / columns)
    }

    /** How many stars the eye sees, without a glass. */
    val seen = stars.count { it.up > 0 && it.over > gain }
    val sun get() = bodies.firstOrNull()?.up ?: -90f
    val moon get() = bodies.getOrNull(1)

    /** The Bortle scale's class of the place, 1 (the darkest) to 9 (within a great city). */
    val bortle get() = bortleOf(darkest)

}

/** The Bortle scale's least darkness of classes 1 to 8, magnitudes a square arcsecond (`light_pollution.rs`). */
private val BORTLE = listOf(21.85f, 21.6f, 21.3f, 20.8f, 19.7f, 18.9f, 18.3f, 17.8f)
const val WORST_BORTLE = 9
/** The night's own light, and that of magnitude 0, mcd/m² (`light_pollution.rs`). */
private const val NATURAL_MCD = 0.188
private const val ZERO_MCD = 1.08e8

private fun bortleOf(darkest: Float) = BORTLE.indexOfFirst { darkest >= it }.let { if (it < 0) WORST_BORTLE else it + 1 }

/** The class of a place whose cities add [mcd] straight up. */
fun bortleBy(mcd: Double) = bortleOf((-2.5 * kotlin.math.log10((mcd + NATURAL_MCD) / ZERO_MCD)).toFloat())

/** How much light cities add in the middle of a class, mcd/m²; none in the first, the perfect sky. */
fun cityLight(bortle: Int): Double {
    if (bortle <= 1) return 0.0
    val darkness = if (bortle >= WORST_BORTLE) BORTLE.last() - 0.6f else (BORTLE[bortle - 2] + BORTLE[bortle - 1]) / 2
    return ZERO_MCD * 10.0.pow(-0.4 * darkness) - NATURAL_MCD
}

/** The night sky while it is open. */
class NightState {
    var sky by mutableStateOf<SkyNow?>(null)
    /** Whose sky it is: a place's name or its coordinates, and what is missing. */
    var where by mutableStateOf("")
    var note by mutableStateOf<String?>(null)
    var lat by mutableStateOf(0.0)
    var lon by mutableStateOf(0.0)

    /** The view follows the phone; dragged, it stays where the finger left it. */
    var following by mutableStateOf(false)
    var held by mutableStateOf(Held(0f, 90f, 0f))
    var heading by mutableDoubleStateOf(180.0)
    var up by mutableDoubleStateOf(35.0)
    var zoom by mutableFloatStateOf(1f)
    /** A radian in the middle of the screen, px, at zoom 1: of our own view, and through the camera's lens. */
    var plain by mutableFloatStateOf(0f)
    var lens by mutableFloatStateOf(0f)
    val focal get() = if (camera && lens > 0) lens else plain
    /** The camera's picture shows behind the stars; dragged then, they are lined up with it. */
    var camera by mutableStateOf(false)
    var aside by mutableFloatStateOf(0f)
    var raised by mutableFloatStateOf(0f)
    val aim get() = if (following) Aim(held.heading + aside, held.pitch - 90 + raised, held.roll, focal * zoom) else Aim(heading, up, 0f, focal * zoom)
    val zooms get() = if (camera) 1f..MOST_CAMERA_ZOOM else LEAST_ZOOM..MOST_SKY_ZOOM

    /** The sky shown as in this class of the Bortle scale; null: as it is here. */
    var bortle by mutableStateOf<Int?>(null)
    /** The class of the place itself, once it is known. */
    var here by mutableStateOf<Int?>(null)
    /** The panel to choose it is open. */
    var choosing by mutableStateOf(false)
    /** The panel for distance and field of view is open. */
    var sizing by mutableStateOf(false)
    var high by mutableFloatStateOf(0f)
    /** From the middle of the screen to its corner, px. */
    var reach = 0f
    /** Everything in red, for eyes used to the dark. */
    var red by mutableStateOf(false)

    /** What time it is in the sky, Unix seconds, and for which time it is drawn. */
    var clock: () -> Double = { 0.0 }
    var drawnAt by mutableDoubleStateOf(0.0)
    /** Counts the pictures that came. */
    var came by mutableIntStateOf(0)
    /** How many times larger than in reality it looks, and what a glass that does this adds, magnitudes. */
    var larger by mutableFloatStateOf(1f)
    val gain get() = glassGain(larger)
    /** The stars only the glass shows, about where one looks. */
    var faint by mutableStateOf<FaintStars?>(null)
    /** The galaxies, nebulae and clusters. */
    var objects: List<SkyObject> = emptyList()
    var pictures: SkyPictures? = null
    var discs: Discs? = null
    /** The names of the planets' moons, as in `planets.rs`. */
    var moonNames: List<String> = emptyList()
    /** The zoom to glide to. */
    var zoomTo by mutableStateOf<Float?>(null)

    /** The figures of the constellations show. */
    var figures by mutableStateOf(true)
    /** The ground is of glass: what stands under the horizon shows, too. */
    var through by mutableStateOf(true)
    /** The names of the stars that have one, and of the constellations with their rank. */
    var starNames: Map<Int, String> = emptyMap()
    /** The same stars by their international names: "Vega" finds Wega, too. */
    var otherNames: Map<Int, String> = emptyMap()
    /** The bright satellites now, their names, and which are space stations. */
    var craft by mutableStateOf<List<Craft>>(emptyList())
    var craftNames by mutableStateOf<Map<Int, String>>(emptyMap())
    var stations: Set<Int> = emptySet()
    var trains: Set<Int> = emptySet()
    /** The asteroids and comets that show. */
    var small by mutableStateOf(SmallNow(emptyList(), 0.0))
    /** The pass of the one picked. */
    var pass by mutableStateOf<CraftPass?>(null)
    var figureNames: List<Pair<String, Int>> = emptyList()
    var bodyNames: List<String> = emptyList()

    /** The land round the place: how high it stands every quarter degree from north. */
    var land by mutableStateOf(FloatArray(LAND_STEPS))
    var picked by mutableStateOf<InSky?>(null)
    var card by mutableStateOf<SkyCard?>(null)
    /** Where what is picked stands: bearing and height, seen or not. */
    var target by mutableStateOf<Pair<Float, Float>?>(null)
    /** Something is looked for by its name. */
    var finding by mutableStateOf(false)
    var query by mutableStateOf("")

    /** Everything that can be found by its name. */
    val all get() = fixed + craftNames.map { (norad, name) -> InSky(InSky.Kind.CRAFT, norad) to name } + small.seen.map { InSky(InSky.Kind.SMALL, it.number) to it.name }
    private val fixed: List<Pair<InSky, String>> by lazy {
        bodyNames.mapIndexed { index, name -> InSky(InSky.Kind.BODY, index) to name } +
            figureNames.mapIndexed { index, (name, _) -> InSky(InSky.Kind.FIGURE, index) to name } +
            starNames.toSortedMap().map { (index, name) -> InSky(InSky.Kind.STAR, index) to name } +
            moonNames.mapIndexed { index, name -> InSky(InSky.Kind.MOON, index) to name } +
            objects.mapIndexed { index, one -> InSky(InSky.Kind.OBJECT, index) to one.name }
    }

    /** The other names something is found by: "Vega", "M31", "Andromeda Galaxy". */
    fun others(what: InSky): List<String> = when (what.kind) {
        InSky.Kind.STAR -> listOfNotNull(otherNames[what.index])
        InSky.Kind.OBJECT -> objects[what.index].let { listOf(it.designation, if (" " in it.designation) it.designation.replace(" ", "") else it.designation.replaceFirst("M", "M "), it.common) }
        else -> emptyList()
    }

    /** How well known an object found is; others come before. */
    fun rank(what: InSky) = if (what.kind == InSky.Kind.OBJECT) objects[what.index].rank else -99f

    /** The zoom at which an object fills a good part of the screen. */
    fun zoomFor(one: SkyObject): Float = zoomFor(one.long)
    private fun zoomFor(arcmin: Float) = (high * FILLS / (arcmin / 60 * Math.toRadians(1.0).toFloat() * focal)).coerceIn(1f, zooms.endInclusive)

    /** The same for anything; null for what has no size. */
    fun zoomFor(what: InSky): Float? = when (what.kind) {
        InSky.Kind.OBJECT -> zoomFor(objects[what.index])
        InSky.Kind.BODY -> sky?.bodies?.find { it.kind == what.index }?.let { zoomFor(2 * halfArcmin(it.kind, it.km) * DiscPainter.reach(it.kind)) }
        // Its way round the planet.
        InSky.Kind.MOON -> zoomFor(2 * MOON_REACH[what.index])
        else -> null
    }

    /** What stands out now: the Moon and the planets that show, and the brightest stars. */
    fun outstanding(): List<Pair<InSky, String>> {
        val sky = sky ?: return emptyList()
        val bodies = sky.bodies.filter { it.kind != SUN && it.up > 0 && it.over > 0 }.map { InSky(InSky.Kind.BODY, it.kind) to bodyNames[it.kind] }
        val stars = sky.stars.filter { it.up > 0 && it.over > 0 && it.index in starNames }.sortedByDescending { it.over }
        val flying = craft.filter { it.seen && it.norad == it.pickedAs && (it.norad in stations || it.norad in trains) }.map { InSky(InSky.Kind.CRAFT, it.norad) to (craftNames[it.norad] ?: "") }
        val shining = stars.map { InSky(InSky.Kind.STAR, it.index) to starNames.getValue(it.index) }
        // The most famous galaxies and nebulae that are up, seen or not.
        val soft = sky.objects.filter { it.at.up > 10 }.mapNotNull { seen -> objects.getOrNull(seen.index)?.takeIf { it.picture > 0 }?.let { seen.index to it } }
            .sortedBy { it.second.rank }.take(3).map { (index, one) -> InSky(InSky.Kind.OBJECT, index) to one.name }
        val comets = small.seen.filter { it.comet && it.at.up > 0 }.take(2).map { InSky(InSky.Kind.SMALL, it.number) to it.name }
        return flying + bodies.take(3) + comets + soft + shining + bodies.drop(3)
    }

    /** The finger takes the view from the phone. */
    fun take() {
        if (!following) return
        heading = (held.heading + aside).toDouble()
        up = (held.pitch - 90.0 + raised).coerceIn(-MOST_UP, MOST_UP)
        following = false
    }

    /**
     * The sky is drawn as it is now. Drawn nearer than it is, the view goes along with it,
     * as a telescope does: or what one looks at would run out of it.
     */
    fun turn() {
        val now = clock()
        val seconds = now - drawnAt
        if (!following && larger > 1 && drawnAt > 0 && kotlin.math.abs(seconds) < GOES_ALONG_S) {
            val (bearing, high) = later(heading, up, lat, seconds)
            heading = bearing
            up = high.coerceIn(-MOST_UP, MOST_UP)
        }
        drawnAt = now
    }

    /** Where what is picked stands now, as the sky known tells it; null when nothing is, or it has no fixed place. */
    fun whereabouts(): Pair<Double, Double>? {
        val sky = sky ?: return null
        val picked = picked ?: return null
        val at = when (picked.kind) {
            InSky.Kind.BODY -> sky.bodies.find { it.kind == picked.index }
            InSky.Kind.MOON -> sky.bodies.find { it.kind == planetOf(picked.index) }
            InSky.Kind.OBJECT -> sky.objects.find { it.index == picked.index }?.at
            else -> null
        } ?: return null
        return later(at.bearing.toDouble(), at.up.toDouble(), lat, drawnAt - sky.at)
    }

    /** Where what is picked stands now, seen or not. */
    fun targetNow(): Pair<Double, Double>? {
        whereabouts()?.let { return it }
        val (bearing, up) = target ?: return null
        // A satellite's place is told anew all the time; the others turn with the sky.
        if (picked?.kind == InSky.Kind.CRAFT) return bearing.toDouble() to up.toDouble()
        return later(bearing.toDouble(), up.toDouble(), lat, drawnAt - (sky?.at ?: drawnAt))
    }

    /** A sky reckoned anew puts things a hair beside: looked at from near, what is picked stays where it was on the screen. */
    fun keep(before: Pair<Double, Double>?) {
        if (following || larger <= 1 || before == null) return
        val after = whereabouts() ?: return
        val aside = (after.first - before.first + 540).mod(360.0) - 180
        val raised = after.second - before.second
        // Another time: it has moved on.
        if (kotlin.math.hypot(aside, raised) > HAIR_DEG) return
        heading = (heading + aside).mod(360.0)
        up = (up + raised).coerceIn(-MOST_UP, MOST_UP)
    }

    /** How often it is worth drawing the turning sky anew, milliseconds: as it moves by a third of a pixel. */
    val turnsEvery: Long
        get() {
            if (!following && larger > 1) return 1_000
            val speed = Math.toRadians(TURNS_DEG_S) * focal * zoom
            return (330 / speed.coerceAtLeast(0.1)).toLong().coerceIn(16, 2_000)
        }

    /** Turned by a finger moved ([x], [y]) px. */
    fun drag(x: Float, y: Float) {
        val degree = Math.toRadians(1.0) * focal * zoom
        if (camera && following) {
            aside -= (x / degree).toFloat()
            raised = (raised + y / degree).toFloat().coerceIn(-MOST_RAISED, MOST_RAISED)
            return
        }
        take()
        // Near the zenith a step to the side turns further.
        val narrow = cos(Math.toRadians(up)).coerceAtLeast(0.2)
        heading = (heading - x / degree / narrow).mod(360.0)
        up = (up + y / degree).coerceIn(-MOST_UP, MOST_UP)
    }
}

/** What is told of the thing picked. */
class SkyCard(
    val title: String, val sub: String?, val lines: List<String>, val article: String?, val url: String? = null, val act: Act? = null,
    /** Who took its picture, and the picture's page. */
    val picture: Pair<String, String>? = null,
)

/** The view goes along with the sky while the time runs by itself, not when it is moved on. */
private const val GOES_ALONG_S = 5.0
private const val HAIR_DEG = 0.02
/** An object found fills this share of the screen's height. */
private const val FILLS = 0.3f
private const val MOST_UP = 89.5
/** The compass is not off by more, degrees. */
private const val MOST_RAISED = 20f
private const val LEAST_ZOOM = 0.7f
/** So near the discs of Uranus and Neptune show. */
const val MOST_SKY_ZOOM = 3_000f
private const val MOST_CAMERA_ZOOM = 30f
const val LAND_STEPS = 1440

/** How high the land stands all round, from the mountains' outlines. */
fun landOf(outlines: List<Outline>): FloatArray {
    val land = FloatArray(LAND_STEPS)
    for (line in outlines) for (n in 1 until line.bearing.size) {
        val step = LAND_STEPS / (2 * PI.toFloat())
        val from = line.bearing[n - 1] * step
        // The shorter way round.
        val span = (line.bearing[n] * step - from).let { if (it > LAND_STEPS / 2) it - LAND_STEPS else if (it < -LAND_STEPS / 2) it + LAND_STEPS else it }
        val (low, high) = degrees(line.up[n - 1]) to degrees(line.up[n])
        val steps = max(1, kotlin.math.abs(span).toInt() + 1)
        for (part in 0..steps) {
            val at = Math.floorMod(Math.round(from + span * part / steps), LAND_STEPS)
            land[at] = max(land[at], low + (high - low) * part / steps)
        }
    }
    return land
}

private fun degrees(sine: Float) = Math.toDegrees(asin(sine.toDouble())).toFloat()

/** Draws the sky, and knows afterwards what stands where, to be touched. */
class SkyPainter(typeface: Typeface, private val points: Array<String>, private val density: Float) {
    private val text = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.typeface = typeface }
    private val halo = Paint(text).apply { style = Paint.Style.STROKE; strokeWidth = 3f * density; strokeJoin = Paint.Join.ROUND; color = 0x900A1118.toInt() }
    private val dot = Paint(Paint.ANTI_ALIAS_FLAG)
    private val glow = Paint(Paint.ANTI_ALIAS_FLAG).apply { isDither = true }
    private val air = Paint().apply { isFilterBitmap = true; isDither = true }
    private var airOf: SkyNow? = null
    private val ground = Paint()

    /** What was drawn where; the higher its weight, the easier it is touched. */
    private class Drawn(val what: InSky, val at: Offset, val weight: Float)
    private val drawn = ArrayList<Drawn>()
    private val taken = ArrayList<RectF>()
    /** Where the screen's title and its buttons stand: no names under them. */
    val title = RectF()
    val buttons = RectF()
    /** Where the panel at the bottom begins, px. */
    var panel = Float.MAX_VALUE
    private val painter = ObjectPainter(density)
    private val discs = DiscPainter(density)
    /** Where the planets' moons were drawn, and how large. */
    private val moons = ArrayList<Triple<Int, Offset, Float>>()
    /** The sky as it has turned since it was reckoned. */
    private var turned = SkyAim(Aim(0f, 0f, 0f, 1f), 0.0, 0.0)
    private var middle = Offset.Zero
    private var reach = 0f

    /** What a finger at [at] means. */
    fun at(at: Offset): InSky? = drawn
        .map { it.what to (it.at - at).getDistance() / density - it.weight }
        .minByOrNull { it.second }?.takeIf { it.second < TOUCH_DP }?.first
        ?: areas.filter { (it.at - at).getDistance() < it.weight }.minByOrNull { it.weight }?.what

    /** The objects, as far as they reach (px): touched anywhere where nothing else is. */
    private val areas = ArrayList<Drawn>()

    private fun Aim.see(bearing: Float, up: Float): Offset? {
        if (!find(bearing, up) || kotlin.math.abs(x) > reach || kotlin.math.abs(y) > reach) return null
        return Offset(middle.x + x, middle.y + y)
    }

    private fun SkyAim.see(it: Stands): Offset? {
        if (!find(it) || kotlin.math.abs(x) > reach || kotlin.math.abs(y) > reach) return null
        return Offset(middle.x + x, middle.y + y)
    }

    fun draw(scope: DrawScope, state: NightState): Unit = with(scope) {
        val aim = state.aim
        val sky = state.sky ?: return
        middle = Offset(size.width / 2, size.height / 2)
        reach = hypot(size.width, size.height) / 2 + 60 * density
        state.came
        val clock = state.drawnAt
        turned = SkyAim(aim, state.lat, clock - sky.at)
        drawn.clear()
        areas.clear()
        taken.clear()
        taken += title
        taken += buttons
        val canvas = drawContext.canvas.nativeCanvas
        moons.clear()
        // Before the camera's picture there is no sky of ours.
        if (!state.camera) drawAir(canvas, aim, sky)
        // Looked through, the land lies behind what stands in the sky.
        if (state.through) drawLand(canvas, aim, state)
        if (state.figures) drawFigures(state, sky)
        drawObjects(canvas, state, sky)
        state.faint?.let { faint ->
            val then = SkyAim(aim, state.lat, clock - faint.asked.at)
            for (n in 0 until faint.count) drawStar(canvas, then.see(faint.places[n]) ?: continue, faint.over[n], faint.colours[n], state.zoom)
        }
        for (star in sky.stars) {
            val at = turned.see(star) ?: continue
            drawStar(canvas, at, star.over, star.colour, state.zoom)
            if (star.over > 0) drawn += Drawn(InSky(InSky.Kind.STAR, star.index), at, star.over * 2)
        }
        for (body in sky.bodies.reversed()) drawBody(canvas, aim, body, sky, state)
        val small = SkyAim(aim, state.lat, clock - state.small.at)
        for (one in state.small.seen) drawSmall(canvas, small, one, state)
        for (one in state.craft) drawCraft(canvas, aim, one, state)
        state.pass?.let { drawPass(aim, it) }
        // What stands behind the land does not show.
        if (!state.through) drawLand(canvas, aim, state)
        name(canvas, aim, state, sky)
        ring(aim, state)
        arrow(canvas, aim, state)
    }

    /** Corners [across] by [down] and the triangles between them, kept from frame to frame. */
    private class Net(val across: Int, val down: Int) {
        val corners = FloatArray(across * down * 2)
        val behind = BooleanArray(across * down)
        private val triangles = ShortArray((across - 1) * (down - 1) * 6)

        /** Puts each corner where [find] looks for it: by its column and row. */
        inline fun place(aim: Aim, middle: Offset, find: (Int, Int) -> Boolean) {
            var n = 0
            for (row in 0 until down) for (column in 0 until across) {
                behind[n] = !find(column, row)
                corners[2 * n] = middle.x + aim.x
                corners[2 * n + 1] = middle.y + aim.y
                n++
            }
        }

        fun draw(canvas: android.graphics.Canvas, on: FloatArray?, colours: IntArray?, paint: Paint) {
            var used = 0
            for (row in 0 until down - 1) for (column in 0 until across - 1) {
                val a = row * across + column
                val b = a + across
                if (behind[a] || behind[a + 1] || behind[b] || behind[b + 1]) continue
                triangles[used] = a.toShort()
                triangles[used + 1] = (a + 1).toShort()
                triangles[used + 2] = b.toShort()
                triangles[used + 3] = (a + 1).toShort()
                triangles[used + 4] = (b + 1).toShort()
                triangles[used + 5] = b.toShort()
                used += 6
            }
            if (used == 0) return
            canvas.drawVertices(
                android.graphics.Canvas.VertexMode.TRIANGLES, corners.size, corners, 0, on, 0, colours, 0, triangles, 0, used, paint,
            )
        }
    }

    private val airNet = Net(NET_ACROSS + 1, NET_DOWN + 1)
    private val airOn = FloatArray(airNet.corners.size)
    private val edgeNet = Net(LAND_STEPS + 1, 2)
    private val edgeColours = IntArray(edgeNet.behind.size)
    private val footNet = Net(NET_ACROSS + 1, FOOT_DOWN + 1)
    private val footColours = IntArray(footNet.behind.size)

    /** A net over the whole sky, the picture stretched over it. */
    private fun drawAir(canvas: android.graphics.Canvas, aim: Aim, sky: SkyNow) {
        if (airOf !== sky) {
            airOf = sky
            air.shader = BitmapShader(sky.picture, Shader.TileMode.REPEAT, Shader.TileMode.CLAMP)
            for (n in airNet.behind.indices) {
                airOn[2 * n] = sky.picture.width * (n % airNet.across).toFloat() / NET_ACROSS
                airOn[2 * n + 1] = sky.picture.height * (n / airNet.across).toFloat() / NET_DOWN
            }
            val (edge, low) = landColour(sky, 0.2f) to landColour(sky, 0.13f)
            edgeColours.fill(edge, 0, edgeNet.across)
            edgeColours.fill(low, edgeNet.across)
            footColours.fill(low)
        }
        // Drawn so near, the sky before one is of one colour.
        if (aim.perDegree > FLAT_FROM * density) return canvas.drawColor(sky.colourAt(aim))
        airNet.place(aim, middle) { column, row -> aim.find(360f * column / NET_ACROSS, 90 - (90 - LOWEST) * row / NET_DOWN) }
        canvas.drawColor(sky.low)
        airNet.draw(canvas, airOn, null, air)
    }

    /** Draws a way ([wayOf]) on from where the last one ended, if it begins there. */
    private fun Path.follow(way: FloatArray, last: FloatArray? = null) {
        val on = last != null && hypot(last[2] - way[0], last[3] - way[1]) < 0.2f
        if (!on) moveTo(middle.x + way[0], middle.y + way[1])
        lineTo(middle.x + way[2], middle.y + way[3])
    }

    private fun DrawScope.drawFigures(state: NightState, sky: SkyNow) {
        val chosen = when (state.picked?.kind) {
            InSky.Kind.FIGURE -> state.picked?.index
            else -> null
        }
        val faint = Path()
        val bold = Path()
        // The lines stop short of the stars, where stars show.
        val short = 5 * density * ((sky.faintest - 3) / 2.5f).coerceIn(0f, 1f)
        for (line in sky.lines) {
            val way = turned.way(line.from, line.to, reach, short) ?: continue
            (if (line.figure == chosen) bold else faint).follow(way)
        }
        // Over a bright sky a little stronger, or they would be lost.
        val bright = ((20 - sky.darkness) / 14).coerceIn(0f, 1f)
        drawPath(faint, Color(0xFFBFD4E4).copy(alpha = 0.26f + 0.2f * bright), style = Stroke(1.2.dp.toPx(), cap = StrokeCap.Round))
        drawPath(bold, Amber.copy(alpha = 0.8f), style = Stroke(1.6.dp.toPx(), cap = StrokeCap.Round))
    }

    /** A star as large as it is brighter than the faintest seen. */
    private fun drawStar(canvas: android.graphics.Canvas, at: Offset, brighter: Float, colour: Int, zoom: Float) {
        // Through a glass the bright ones would be blinding.
        val over = brighter.coerceIn(0f, 9f)
        val radius = (0.8f + 0.42f * over + 0.012f * over * over) * density * zoom.coerceAtMost(6f).pow(0.25f)
        val shows = ((brighter + 0.4f) / 1.9f).coerceIn(0f, 1f)
        dot.color = colour
        if (over > 2.5f) {
            // The bright ones shine about them.
            dot.alpha = 26
            canvas.drawCircle(at.x, at.y, radius * 2.7f, dot)
            dot.alpha = 46
            canvas.drawCircle(at.x, at.y, radius * 1.7f, dot)
        }
        dot.alpha = (255 * shows).toInt()
        canvas.drawCircle(at.x, at.y, radius, dot)
    }

    /** The galaxies, nebulae and clusters that show, that have a picture here, or are named. */
    private fun drawObjects(canvas: android.graphics.Canvas, state: NightState, sky: SkyNow) {
        val pictures = state.pictures ?: return
        val named = ObjectPainter.named(state.zoom)
        for (seen in sky.objects) {
            val one = state.objects.getOrNull(seen.index) ?: continue
            if (!turned.find(seen.at)) continue
            val half = max(one.long, one.picture) / 120 * turned.perDegree
            if (kotlin.math.abs(turned.x) > reach + half || kotlin.math.abs(turned.y) > reach + half) continue
            val at = Offset(middle.x + turned.x, middle.y + turned.y)
            val what = InSky(InSky.Kind.OBJECT, seen.index)
            val marked = state.picked == what || state.figures && one.rank <= named
            if (!marked && seen.over < -0.4f && half < 12 * density) continue
            val north = ObjectPainter.northOn(turned, seen.at, seen.north)
            painter.draw(canvas, one, at.x, at.y, north, turned.perDegree, seen.over, state.larger, marked, pictures)
            if (marked || seen.over > 0.5f) {
                drawn += Drawn(what, at, 5f)
                areas += Drawn(what, at, one.long / 120 * turned.perDegree)
            }
        }
    }

    /** A satellite: a star that moves, its last seconds behind it. */
    private fun DrawScope.drawCraft(canvas: android.graphics.Canvas, aim: Aim, craft: Craft, state: NightState) {
        val picked = state.picked == InSky(InSky.Kind.CRAFT, craft.pickedAs)
        if (!craft.seen && !(picked && craft.up > 0)) return
        val at = aim.see(craft.bearing, craft.up) ?: return
        val radius = (1.1f + 0.36f * craft.over.coerceAtLeast(0f)) * density
        wayOf(aim.axes, aim.focal, Stands(craft.wasBearing, craft.wasUp), Stands(craft.bearing, craft.up), reach, 0f)?.let { way ->
            val was = Offset(middle.x + way[0], middle.y + way[1])
            drawLine(Brush.linearGradient(listOf(Color.Transparent, CRAFT.copy(alpha = if (craft.seen) 0.8f else 0.3f)), was, at), was, at, radius * 1.2f, StrokeCap.Round)
        }
        dot.color = CRAFT.toArgb()
        dot.alpha = if (craft.seen) 255 else 90
        canvas.drawCircle(at.x, at.y, radius, dot)
        drawn += Drawn(InSky(InSky.Kind.CRAFT, craft.pickedAs), at, 10f)
    }

    /** An asteroid is a point like a star, a comet has its tail from the Sun. */
    private fun DrawScope.drawSmall(canvas: android.graphics.Canvas, sky: SkyAim, one: SeenSmall, state: NightState) {
        val at = sky.see(one.at) ?: return
        val what = InSky(InSky.Kind.SMALL, one.number)
        val colour = if (one.comet) COMET else ASTEROID
        if (one.comet && sky.find(one.away)) {
            val way = Offset(middle.x + sky.x, middle.y + sky.y) - at
            val long = way.getDistance().coerceAtLeast(1f)
            val tail = at + way * ((16 + 5 * one.over.coerceIn(0f, 6f)) * density / long)
            drawLine(Brush.linearGradient(listOf(colour.copy(alpha = 0.7f), Color.Transparent), at, tail), at, tail, 3 * density, StrokeCap.Round)
        }
        drawStar(canvas, at, one.over, colour.toArgb(), state.zoom)
        drawn += Drawn(what, at, 6f + one.over)
    }

    /** The way of a pass: strong where the satellite shows, faint in the shadow or by day. */
    private fun DrawScope.drawPass(aim: Aim, pass: CraftPass) {
        val bright = Path()
        val faint = Path()
        val axes = aim.axes
        for ((from, to) in pass.way.zipWithNext()) {
            val way = wayOf(axes, aim.focal, Stands(from.first, from.second), Stands(to.first, to.second), reach, 0f) ?: continue
            (if (from.third && to.third) bright else faint).follow(way)
        }
        drawPath(faint, Amber.copy(alpha = 0.3f), style = Stroke(1.6.dp.toPx(), cap = StrokeCap.Round))
        drawPath(bright, Amber.copy(alpha = 0.85f), style = Stroke(2.dp.toPx(), cap = StrokeCap.Round))
    }

    /** Half as wide as a body is, px. */
    private fun realRadius(aim: Aim, body: SkyNow.Body) = halfArcmin(body.kind, body.km) / 60 * aim.perDegree

    private fun drawBody(canvas: android.graphics.Canvas, aim: Aim, body: SkyNow.Body, sky: SkyNow, state: NightState) {
        val real = realRadius(aim, body)
        // However near it is drawn, a part of it may show.
        if (!turned.find(body) || max(kotlin.math.abs(turned.x), kotlin.math.abs(turned.y)) > reach + real * 3) return
        val at = Offset(middle.x + turned.x, middle.y + turned.y)
        val clock = state.drawnAt
        val picked = state.picked == InSky(InSky.Kind.BODY, body.kind)
        fun lay(radius: Float, strength: Float): Boolean {
            val reach = DiscPainter.reach(body.kind)
            val disc = state.discs?.of(body.kind, 2 * radius * reach, clock) ?: return false
            val north = ObjectPainter.northOn(turned, body, body.northwards)
            val half = disc.half / 3600 * aim.perDegree * radius / real
            val before = if (state.camera) android.graphics.Color.BLACK else if (body.up < 0) landColour(sky, 0.13f) else sky.colourAt(body.bearing.toDouble(), body.up.toDouble())
            discs.lay(canvas, disc, at.x, at.y, north, half, before, strength)
            return true
        }
        // As large as it is, but never too small to know it.
        when (body.kind) {
            SUN -> {
                val radius = max(real, 11 * density)
                shine(canvas, at, radius, radius * 7, 0xFFFFF4D6.toInt(), 0.7f)
                dot.color = 0xFFFFF4D6.toInt()
                if (real < radius || !lay(real, 1f)) canvas.drawCircle(at.x, at.y, radius, dot)
            }
            MOON -> {
                val radius = max(real, 12 * density)
                val night = ((sky.darkness - 8) / 8).coerceIn(0f, 1f)
                shine(canvas, at, radius, radius + min(radius * 3.5f, 90 * density), 0xFFE9EDF0.toInt(), 0.4f * body.lit * night)
                if (!lay(radius, 1f)) drawMoon(canvas, at, body, radius, sky)
            }
            else -> {
                if (body.over <= 0) return
                val radius = (1.6f + 0.36f * body.over.coerceAtMost(9f)) * density
                // The disc comes as it grows, the light about it goes.
                val grown = ((real / density - 1.2f) / 2.6f).coerceIn(0f, 1f)
                dot.color = BODY_COLOURS[body.kind]
                dot.alpha = (40 * (1 - grown)).toInt()
                canvas.drawCircle(at.x, at.y, radius * 2.2f, dot)
                if (grown < 1 || !lay(real, 1f)) {
                    dot.alpha = 255
                    canvas.drawCircle(at.x, at.y, radius * (1 - grown) + real * grown, dot)
                    if (grown > 0) lay(real, grown)
                }
                drawMoons(canvas, aim, body, at, real, state)
            }
        }
        drawn += Drawn(InSky(InSky.Kind.BODY, body.kind), at, 14f)
        if (real > 14 * density || picked) areas += Drawn(InSky(InSky.Kind.BODY, body.kind), at, real)
    }

    /** A planet's moons, once they stand apart from it. */
    private fun drawMoons(canvas: android.graphics.Canvas, aim: Aim, body: SkyNow.Body, at: Offset, real: Float, state: NightState) {
        if (body.kind < JUPITER || aim.perDegree / 60 * MOONS_REACH_ARCMIN < 6 * density) return
        val disc = state.discs?.of(body.kind, 2 * real * DiscPainter.reach(body.kind), state.drawnAt) ?: return
        val north = ObjectPainter.northOn(turned, body, body.northwards)
        val rings = real * DiscPainter.reach(body.kind)
        discs.moons(canvas, disc, at.x, at.y, north, aim.perDegree / 3600, body.over + body.magnitude, max(real, 2 * density)) { moon, x, y, radius ->
            val where = Offset(x, y)
            val apart = (where - at).getDistance() > rings + 10 * density
            if (apart || moon.inFront || state.picked == InSky(InSky.Kind.MOON, moon.index)) moons += Triple(moon.index, where, radius)
            // Beside its planet's bright dot it cannot be touched for itself.
            if ((where - at).getDistance() > rings + 8 * density || moon.inFront) drawn += Drawn(InSky(InSky.Kind.MOON, moon.index), where, 11f)
        }
    }

    /** Light about a disc [radius] wide, fading out to [far]. */
    private fun shine(canvas: android.graphics.Canvas, at: Offset, radius: Float, far: Float, colour: Int, strength: Float) {
        fun faded(share: Float) = (colour and 0xFFFFFF) or ((255 * strength * share).toInt() shl 24)
        val edge = radius / far
        glow.shader = RadialGradient(
            at.x, at.y, far, intArrayOf(faded(1f), faded(1f), faded(0.34f), faded(0.09f), faded(0f)),
            floatArrayOf(0f, edge, edge + (1 - edge) * 0.25f, edge + (1 - edge) * 0.6f, 1f), Shader.TileMode.CLAMP,
        )
        canvas.drawCircle(at.x, at.y, far, glow)
    }

    /** The Moon as it is lit, its bright side towards the Sun. */
    private fun drawMoon(canvas: android.graphics.Canvas, at: Offset, moon: SkyNow.Body, radius: Float, sky: SkyNow) {
        val night = ((sky.darkness - 8) / 8).coerceIn(0f, 1f)
        shine(canvas, at, radius, radius * 4.5f, 0xFFE9EDF0.toInt(), 0.4f * moon.lit * night)
        // The dark side: a little earthshine at night, by day the sky.
        dot.color = 0xFF3A4754.toInt()
        dot.alpha = (255 * night).toInt()
        canvas.drawCircle(at.x, at.y, radius, dot)
        // Which way the light comes from on the screen: a step that way in the sky.
        val towards = Math.toRadians(moon.litTowards.toDouble())
        val narrow = cos(Math.toRadians(moon.up.toDouble())).coerceAtLeast(0.02)
        val ahead = turned.find(Stands(moon.bearing + (sin(towards) / narrow).toFloat() * 0.2f, moon.up + cos(towards).toFloat() * 0.2f))
        val turn = if (ahead) Math.toDegrees(kotlin.math.atan2((middle.y + turned.y - at.y).toDouble(), (middle.x + turned.x - at.x).toDouble())).toFloat() else 0f
        val lit = android.graphics.Path().apply {
            // The outer half, then the edge of the light back: a half ellipse.
            arcTo(RectF(-radius, -radius, radius, radius), -90f, 180f)
            val wide = radius * (2 * moon.lit - 1)
            val edge = RectF(-kotlin.math.abs(wide), -radius, kotlin.math.abs(wide), radius)
            arcTo(edge, 90f, if (wide > 0) 180f else -180f)
            close()
        }
        dot.color = 0xFFF3F1E7.toInt()
        dot.alpha = (255 * (0.7f + 0.3f * night)).toInt()
        canvas.save()
        canvas.translate(at.x, at.y)
        canvas.rotate(turn)
        canvas.drawPath(lit, dot)
        canvas.restore()
    }

    private fun landColour(sky: SkyNow, share: Float): Int {
        fun part(shift: Int, base: Int) = (base + (sky.low shr shift and 255) * share).toInt().coerceAtMost(255)
        return android.graphics.Color.rgb(part(16, 5), part(8, 8), part(0, 11))
    }

    /** The land: from its edge against the sky down to one's feet. */
    private fun DrawScope.drawLand(canvas: android.graphics.Canvas, aim: Aim, state: NightState) {
        val land = state.land
        edgeNet.place(aim, middle) { step, row -> aim.find(360f * step / LAND_STEPS, if (row == 0) land[step % LAND_STEPS] else LAND_FOOT) }
        if (!state.camera) edgeNet.draw(canvas, null, edgeColours, ground)
        // Under it wide steps are enough.
        footNet.place(aim, middle) { column, row -> aim.find(360f * column / NET_ACROSS, LAND_FOOT + (-90 - LAND_FOOT) * row / FOOT_DOWN) }
        if (!state.camera) footNet.draw(canvas, null, footColours, ground)
        val rim = Path()
        val axes = aim.axes
        var last: FloatArray? = null
        var from = Stands(0f, land[0])
        for (step in 1..LAND_STEPS) {
            val to = Stands(360f * step / LAND_STEPS, land[step % LAND_STEPS])
            val way = wayOf(axes, aim.focal, from, to, reach, 0f)
            way?.let { rim.follow(it, last) }
            last = way
            from = to
        }
        drawPath(rim, Light.copy(alpha = 0.3f), style = Stroke(1.2.dp.toPx(), cap = StrokeCap.Round))
    }

    /** Whether something [up] high at [bearing] stands over the land, or shows through it. */
    private fun NightState.clear(bearing: Float, up: Float) = through || up > land[Math.floorMod((bearing * LAND_STEPS / 360).toInt(), LAND_STEPS)]

    private fun DrawScope.name(canvas: android.graphics.Canvas, aim: Aim, state: NightState, sky: SkyNow) {
        fun write(words: String, x: Float, y: Float, sizeSp: Float, colour: Int, centred: Boolean): Offset? {
            text.textSize = sizeSp * density
            val wide = text.measureText(words)
            val left = if (centred) x - wide / 2 else x
            val box = RectF(left, y - text.textSize * 0.8f, left + wide, y + text.textSize * 0.3f)
            if (taken.any { RectF.intersects(it, box) }) return null
            taken += box
            halo.textSize = text.textSize
            text.color = colour
            canvas.drawText(words, left, y, halo)
            canvas.drawText(words, left, y, text)
            return Offset(box.centerX(), box.centerY())
        }
        // The directions along the horizon, upright.
        for (eighth in 0 until 8) {
            val at = aim.see(eighth * 45f, -2.5f) ?: continue
            write(way(eighth * 45f, points), at.x, at.y + 6 * density, if (eighth % 2 == 0) 20f else 15f, (if (eighth % 2 == 0) Light else Quiet).toArgb(), true)
        }
        for (body in sky.bodies) {
            if (!state.clear(body.bearing, body.up) || body.kind > MOON && body.over <= 0) continue
            val at = turned.see(body) ?: continue
            // Beside the disc, however large it is drawn.
            val real = realRadius(aim, body) * DiscPainter.reach(body.kind) / density
            val aside = if (body.kind <= MOON) max(22f, real + 8) else max(9f, real + 6)
            // Larger than the screen has room beside: under it.
            if (real > 70) write(state.bodyNames[body.kind], at.x, at.y + (realRadius(aim, body) / density + 22) * density, 16f, Light.toArgb(), true)
            else write(state.bodyNames[body.kind], at.x + aside * density, at.y + 5 * density, 16f, Light.toArgb(), false)
        }
        for ((index, at, radius) in moons) {
            val picked = state.picked == InSky(InSky.Kind.MOON, index)
            write(state.moonNames.getOrNull(index) ?: continue, at.x, at.y + radius + (if (picked) 24 else 16) * density, 13f, (if (picked) Amber else Quiet).toArgb(), true)
        }
        for (craft in state.craft) {
            val picked = state.picked == InSky(InSky.Kind.CRAFT, craft.norad)
            // The stations and trains always, others zoomed in; of a train only its middle one.
            if (craft.norad != craft.pickedAs) continue
            if (!picked && !(craft.seen && (craft.norad in state.stations || craft.norad in state.trains || state.zoom > 1.6f))) continue
            if (!state.clear(craft.bearing, craft.up)) continue
            val at = aim.see(craft.bearing, craft.up) ?: continue
            write(state.craftNames[craft.norad] ?: continue, at.x + 10 * density, at.y + 5 * density, 15f, (if (picked) Amber else CRAFT).toArgb(), false)
        }
        val smallSky = SkyAim(aim, state.lat, state.drawnAt - state.small.at)
        for (one in state.small.seen) {
            val picked = state.picked == InSky(InSky.Kind.SMALL, one.number)
            // Asteroids look like any star: named once one looks closer.
            if (!picked && (one.over < 0 || !one.comet && state.zoom < 2.5f) || !state.clear(one.at.bearing, one.at.up)) continue
            val at = smallSky.see(one.at) ?: continue
            write(one.name, at.x + 9 * density, at.y + 5 * density, 14f, (if (picked) Amber else if (one.comet) COMET else ASTEROID).toArgb(), false)
        }
        // The objects: the table has the brightest first.
        val ranked = ObjectPainter.named(state.zoom)
        for (seen in sky.objects) {
            val one = state.objects.getOrNull(seen.index) ?: continue
            val picked = state.picked == InSky(InSky.Kind.OBJECT, seen.index)
            if (!picked && !(state.figures && one.rank <= ranked) || !state.clear(seen.at.bearing, seen.at.up)) continue
            val at = turned.see(seen.at) ?: continue
            val half = max(one.long / 120 * turned.perDegree, 5.5f * density)
            val colour = if (picked) Amber.toArgb() else ObjectPainter.OBJECT
            // Beside a small one, under a large one.
            if (half < 14 * density) write(one.name, at.x + half + 5 * density, at.y + 5 * density, 14f, colour, false)
            else write(one.name, at.x, at.y + min(half, 150 * density) + 16 * density, 14f, colour, true)
        }
        // Zoomed in, the names of fainter ones.
        val faintestNamed = 1.7f + 2.2f * ln(state.zoom.coerceAtLeast(1f))
        for (star in sky.stars) {
            val name = state.starNames[star.index] ?: continue
            val picked = state.picked == InSky(InSky.Kind.STAR, star.index)
            // The brighter the star, the more it stands over the faintest.
            if (!picked && (star.over < 0.5f || sky.faintest + sky.gain - star.over > faintestNamed)) continue
            if (!state.clear(star.bearing, star.up)) continue
            val at = turned.see(star) ?: continue
            write(name, at.x + 8 * density, at.y + 5 * density, 14f, (if (picked) Amber else Quiet).toArgb(), false)
        }
        if (state.figures) state.figureNames.forEachIndexed { index, (name, rank) ->
            val stood = sky.names.getOrNull(index) ?: return@forEachIndexed
            val picked = state.picked == InSky(InSky.Kind.FIGURE, index)
            if (!picked && rank > (if (state.zoom > 1.6f) 3 else 2) || !state.clear(stood.bearing, stood.up)) return@forEachIndexed
            val at = turned.see(stood) ?: return@forEachIndexed
            val stands = write(name, at.x, at.y, 15f, if (picked) Amber.toArgb() else FIGURE_NAME, true) ?: return@forEachIndexed
            drawn += Drawn(InSky(InSky.Kind.FIGURE, index), stands, 6f)
        }
    }

    /** A ring about the star or body picked. */
    private fun DrawScope.ring(aim: Aim, state: NightState) {
        val picked = state.picked ?: return
        if (picked.kind == InSky.Kind.FIGURE) return
        // Too faint to be drawn, it is still there.
        val (bearing, up) = state.target ?: return
        if (!state.clear(bearing, up)) return
        // A satellite's place is told anew all the time; the others turn with the sky.
        val at = when (picked.kind) {
            InSky.Kind.CRAFT -> aim.see(bearing, up)
            InSky.Kind.MOON -> moons.find { it.first == picked.index }?.second
            else -> turned.see(Stands(bearing, up))
        } ?: return
        // Once it is large its outline tells enough.
        if (picked.kind == InSky.Kind.OBJECT && (state.objects.getOrNull(picked.index)?.long ?: 0f) / 120 * turned.perDegree > 11.dp.toPx()) return
        val body = state.sky?.bodies?.find { picked.kind == InSky.Kind.BODY && it.kind == picked.index }
        val real = body?.let { realRadius(aim, it) } ?: 0f
        // A disc this large needs no ring.
        if (real > 20.dp.toPx()) return
        val wide = max((if (picked.kind == InSky.Kind.BODY && picked.index <= MOON) 19 else 11).dp.toPx(), real + 5.dp.toPx())
        drawCircle(Amber, wide, at, style = Stroke(1.8.dp.toPx()))
    }

    /** The way to what is picked, while it stands beside the screen or under the panel. */
    private fun DrawScope.arrow(canvas: android.graphics.Canvas, aim: Aim, state: NightState) {
        val (bearing, up) = state.targetNow()?.let { (bearing, up) -> bearing.toFloat() to up.toFloat() } ?: return
        if (up < 0 && !state.through) return
        val low = min(panel, size.height)
        val seen = aim.see(bearing, up)
        if (seen != null && seen.x in 0f..size.width && seen.y in 0f..low) return
        aim.towards(bearing, up)
        val long = hypot(aim.x, aim.y)
        // Right behind one, either way round is as near.
        val way = if (long < 1e-3f) Offset(1f, 0f) else Offset(aim.x, aim.y) / long
        val centre = Offset(size.width / 2, (title.bottom + low) / 2)
        val out = (min(size.width, low - title.bottom) / 2 - 34 * density).coerceAtLeast(20 * density)
        val at = centre + way * out
        canvas.save()
        canvas.translate(at.x, at.y)
        canvas.rotate(Math.toDegrees(kotlin.math.atan2(way.y, way.x).toDouble()).toFloat())
        val head = android.graphics.Path().apply {
            moveTo(17 * density, 0f); lineTo(-9 * density, -13 * density); lineTo(-3 * density, 0f); lineTo(-9 * density, 13 * density); close()
        }
        dot.color = 0x900A1118.toInt()
        canvas.drawCircle(0f, 0f, 24 * density, dot)
        dot.color = Amber.toArgb()
        canvas.drawPath(head, dot)
        canvas.restore()
    }

    private companion object {
        const val TOUCH_DP = 26f
        /** Jupiter's moons get this far from it. */
        const val MOONS_REACH_ARCMIN = 5f
        /** A degree this wide, dp, leaves no room for shades of the sky. */
        const val FLAT_FROM = 400f
        const val NET_ACROSS = 72
        const val NET_DOWN = 24
        /** Cells that reach behind one are left out: larger ones left holes in the ground of a wide view. */
        const val FOOT_DOWN = 10
        /** The picture reaches this far under the horizon, degrees (`AIR_HEIGHTS`). */
        const val LOWEST = -2f
        /** The land's edge is drawn finely down to here, degrees. */
        const val LAND_FOOT = -4f
        const val FIGURE_NAME = 0xC09DB9CE.toInt()
        val BODY_COLOURS = intArrayOf(0, 0, 0xFFE3D9CC.toInt(), 0xFFFFF8E4.toInt(), 0xFFFFB487.toInt(), 0xFFFFEBCB.toInt(), 0xFFF7DFA8.toInt(), 0xFFC4EDF4.toInt(), 0xFF9EC4FF.toInt())
        /** Satellites are told from stars by their colour. */
        val CRAFT = Color(0xFFA6F2D4)
        val COMET = Color(0xFF8CECCE)
        val ASTEROID = Color(0xFFE2C48F)
    }
}

const val SUN = 0
const val MOON = 1

/** The bearing in words: N, NE, E … */
fun way(bearing: Float, points: Array<String>): String {
    val eighth = Math.floorMod(Math.round(bearing / 45f), 8)
    // Between two: both, that of north and south first.
    return if (eighth % 2 == 0) points[eighth / 2] else points[if (eighth in 3..5) 2 else 0] + points[if (eighth < 4) 1 else 3]
}
