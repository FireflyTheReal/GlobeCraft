package app.globecraft.mobile

import android.graphics.Paint
import android.graphics.Typeface
import android.view.TextureView
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

/*
 * The mountain view (Julien, 25 Dec 2026: "mountain outlines in camera feed + current
 * location and altitude + mountain top markers with names"): the camera's picture, and
 * over it the outlines of the mountains and the names of the summits that show, worked
 * out from the elevation model (`horizon.rs`). Dragged, the outlines are lined up with
 * the mountains: a phone's compass is often some degrees off.
 */

/** A summit that shows: where from here ([bearing], [up] over the level, degrees), and on the map. */
class Top(val name: String, val metres: Int?, val km: Float, val bearing: Float, val up: Float, val lat: Double, val lon: Double)

/** An outline's points, ready to be turned: the bearing in radians, and the way up. */
class Outline(count: Int) {
    val bearing = FloatArray(count)
    val level = FloatArray(count)
    val up = FloatArray(count)
    /** How far away most of it is, km. */
    var km = 0f
}

/** Reads what `GlobeNative.outlines` tells. */
fun outlinesOf(flat: FloatArray): List<Outline> {
    val lines = ArrayList<Outline>()
    var at = 0
    while (at < flat.size) {
        val count = flat[at++].toInt()
        val line = Outline(count)
        for (n in 0 until count) {
            line.bearing[n] = Math.toRadians(flat[at].toDouble()).toFloat()
            val up = Math.toRadians(flat[at + 1].toDouble())
            line.level[n] = cos(up).toFloat()
            line.up[n] = sin(up).toFloat()
            if (n == count / 2) line.km = flat[at + 2]
            at += 3
        }
        lines += line
    }
    return lines
}

/** The mountain view while it is open. */
class MountainsState {
    /** Where one stands: how high, and its coordinates. */
    var place by mutableStateOf("…")
    var where by mutableStateOf("")
    var note by mutableStateOf<String?>(null)
    var held by mutableStateOf(Held(0f, 90f, 0f))
    var outlines by mutableStateOf<List<Outline>>(emptyList())
    var tops by mutableStateOf<List<Top>>(emptyList())
    var picked by mutableStateOf<Top?>(null)
    /** The height one stands at, metres: a summit counts by how far it stands above. */
    var ground = 0f
    /** The camera's picture shows. */
    var camera by mutableStateOf(false)
    /** The length of one radian in the middle of the picture as the camera takes it (screen px). */
    var focal by mutableFloatStateOf(0f)
    var zoom by mutableFloatStateOf(1f)
    /** How far the user moved the outlines, degrees. */
    var aside by mutableFloatStateOf(0f)
    var raised by mutableFloatStateOf(0f)
    val aim get() = Aim(held.heading + aside, held.pitch - 90 + raised, held.roll, focal * zoom)
}

/**
 * Where directions land on the screen, held with its back to [heading], [up] over the
 * level and [roll] sideways (degrees; the right side down positive), [focal] px a radian
 * in its middle.
 */
class Aim(heading: Double, private val up: Double, private val roll: Float, val focal: Float) {
    constructor(heading: Float, up: Float, roll: Float, focal: Float) : this(heading.toDouble(), up.toDouble(), roll, focal)

    val heading = heading.toFloat()
    private val round = Math.toRadians(heading)
    private val turn = round.toFloat()
    private val upSin = sin(Math.toRadians(up)).toFloat()
    private val upCos = cos(Math.toRadians(up)).toFloat()
    private val rollSin = sin(Math.toRadians(roll.toDouble())).toFloat()
    private val rollCos = cos(Math.toRadians(roll.toDouble())).toFloat()
    /** The screen's right, its down and the way into it, each as east, north and up. */
    val axes: DoubleArray
        get() {
            val (sine, cosine) = sin(round) to cos(round)
            val (upSin, upCos) = Math.toRadians(up).let { sin(it) to cos(it) }
            val (rollSin, rollCos) = Math.toRadians(roll.toDouble()).let { sin(it) to cos(it) }
            val right = doubleArrayOf(cosine, -sine, 0.0)
            val down = doubleArrayOf(sine * upSin, cosine * upSin, -upCos)
            val into = doubleArrayOf(sine * upCos, cosine * upCos, upSin)
            return DoubleArray(9) {
                val n = it % 3
                when (it / 3) {
                    0 -> right[n] * rollCos + down[n] * rollSin
                    1 -> down[n] * rollCos - right[n] * rollSin
                    else -> into[n]
                }
            }
        }
    var x = 0f
        private set
    var y = 0f
        private set

    /** The point [bearing] (radians) round, its height by its cosine and sine; false behind. */
    fun find(bearing: Float, level: Float, height: Float): Boolean {
        val round = bearing - turn
        val right = level * sin(round)
        val ahead = level * cos(round)
        val deep = ahead * upCos + height * upSin
        if (deep < 0.15f) return false
        val across = right / deep * focal
        val down = (ahead * upSin - height * upCos) / deep * focal
        // The phone turned right side down: the world turns the other way on it.
        x = across * rollCos + down * rollSin
        y = down * rollCos - across * rollSin
        return true
    }

    fun find(bearing: Float, up: Float): Boolean {
        val (round, height) = Math.toRadians(bearing.toDouble()).toFloat() to Math.toRadians(up.toDouble())
        return find(round, cos(height).toFloat(), sin(height).toFloat())
    }

    /** Which way on the screen something stands, wherever it is, behind too: a direction in [x] and [y]. */
    fun towards(bearing: Float, up: Float) {
        val (round, height) = Math.toRadians(bearing.toDouble()).toFloat() - turn to Math.toRadians(up.toDouble())
        val level = cos(height).toFloat()
        val across = level * sin(round)
        val down = level * cos(round) * upSin - sin(height).toFloat() * upCos
        x = across * rollCos + down * rollSin
        y = down * rollCos - across * rollSin
    }

    /** How many px a degree takes in the middle. */
    val perDegree get() = Math.toRadians(1.0).toFloat() * focal
}

/** How much a summit counts among its neighbours: by its height above here, and how near it is. */
private fun Top.weight(ground: Float): Float {
    val high = ((metres ?: 0) - ground + 800).coerceAtLeast(50f)
    return high * high / sqrt(km.coerceAtLeast(0.5f))
}

/**
 * The summits to name when names stand [apart] degrees from each other: the great ones
 * first. Chosen all round at once, so that turning the phone never changes them.
 */
fun named(tops: List<Top>, ground: Float, apart: Float): List<Top> {
    val chosen = ArrayList<Top>()
    for (top in tops.sortedByDescending { it.weight(ground) }) {
        if (chosen.none { abs(turned(it.bearing, top.bearing)) < apart }) chosen += top
    }
    return chosen
}

/** What the mountain view asks of the activity. */
interface MountainsHost {
    fun endMountains()
    /** The camera's picture on or off. */
    fun showCamera(on: Boolean)
    fun cameraReady(view: TextureView)
    fun zoomCamera(zoom: Float)
    fun showOnMap(top: Top)
}

private val LABEL_APART = 27.dp
private val LABEL_OVER = 40.dp
private val LABEL_HIGHEST = 110.dp
private const val LABEL_SLANT = -52f
/** Along the slanted names, and across them (down). */
private val ALONG = Math.toRadians(LABEL_SLANT.toDouble()).let { Offset(cos(it).toFloat(), sin(it).toFloat()) }
private val ACROSS = Offset(-ALONG.y, ALONG.x)
/** Without the camera's picture the view is this wide from top to bottom, degrees. */
private const val PLAIN_VIEW_DEG = 60.0
private const val MOST_ZOOM = 8f

@Composable
fun MountainScreen(state: MountainsState, host: MountainsHost) = Box(Modifier.fillMaxSize().background(Ink)) {
    if (state.camera) AndroidView({ context -> TextureView(context).also(host::cameraReady) }, Modifier.fillMaxSize()) { host.zoomCamera(state.zoom) }
    val summits = rememberLabels()
    var high by remember { mutableIntStateOf(0) }
    var sizing by remember { mutableStateOf(false) }
    val window = Window(state.focal, high.toFloat(), 1f..MOST_ZOOM, { state.zoom }) { state.zoom = it }
    // Without the camera's word on its lens: a view of our own.
    LaunchedEffect(high, state.focal) { if (state.focal == 0f && high > 0) state.focal = plainFocal(high) }
    Canvas(
        Modifier
            .fillMaxSize()
            .onSizeChanged { high = it.height }
            .pointerInput(Unit) {
                detectTransformGestures { _, pan, zoom, _ ->
                    state.zoom = (state.zoom * zoom).coerceIn(1f, MOST_ZOOM)
                    val degree = state.aim.perDegree
                    state.aside -= pan.x / degree
                    state.raised = (state.raised + pan.y / degree).coerceIn(-20f, 20f)
                }
            }
            .pointerInput(Unit) {
                detectTapGestures { at ->
                    // A touch beside it all shuts the panel, too.
                    sizing = false
                    state.picked = summits.at(at).takeIf { it != state.picked }
                }
            },
    ) { drawMountains(state, summits) }
    // Bright skies and names run under the title.
    Box(Modifier.fillMaxWidth().height(150.dp).background(Brush.verticalGradient(listOf(Ink.copy(alpha = 0.75f), Color.Transparent))))
    Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
        Column(Modifier.align(Alignment.TopStart).padding(start = 20.dp, top = 12.dp, end = 76.dp)) {
            Words(state.place, 26.sp, weight = FontWeight.SemiBold, shadow = OnMap)
            Words(state.where, 16.sp, weight = FontWeight.Medium, lines = 2, shadow = OnMap, modifier = Modifier.padding(top = 2.dp))
            state.note?.let { Words(it, 16.sp, weight = FontWeight.Medium, lines = 2, shadow = OnMap, modifier = Modifier.padding(top = 2.dp)) }
            TrueSizeLine(window)
        }
        Box(Modifier.align(Alignment.TopEnd).padding(end = 8.dp, top = 8.dp)) {
            TrueSizeButton(window, sizing) { sizing = it }
        }
        val shape = RoundedCornerShape(30.dp)
        Column(
            Modifier
                .align(Alignment.BottomCenter)
                .padding(12.dp)
                .widthIn(max = 420.dp)
                .fillMaxWidth()
                .clip(shape)
                .background(Ink)
                .border(1.dp, Edge, shape),
        ) {
            state.picked?.let { TopCard(it, host) }
            if (sizing) TrueSizePanel(window)
            Row(Modifier.fillMaxWidth().height(60.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(Icons.CLOSE, stringResource(R.string.close), 58.dp, 60.dp, 22.dp) { host.endMountains() }
                HeadingRuler(state, Modifier.weight(1f).height(60.dp))
                val label = stringResource(if (state.camera) R.string.camera_off else R.string.camera_on)
                IconButton(if (state.camera) Icons.CAMERA else Icons.CAMERA_OFF, label, 58.dp, 60.dp) { host.showCamera(!state.camera) }
            }
        }
    }
    BackHandler { if (sizing) sizing = false else if (state.picked != null) state.picked = null else host.endMountains() }
}

fun plainFocal(height: Int) = (height / 2 / kotlin.math.tan(Math.toRadians(PLAIN_VIEW_DEG / 2))).toFloat()

/** The summit touched: its height, how far and where it is. */
@Composable
private fun TopCard(top: Top, host: MountainsHost) = Row(
    Modifier.fillMaxWidth().padding(start = 20.dp, end = 14.dp, top = 12.dp, bottom = 4.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    Column(Modifier.weight(1f)) {
        Words(top.name, 21.sp, Amber, FontWeight.SemiBold, lines = 2)
        Words(topLine(top, stringArrayResource(R.array.compass_points)), 16.sp, Quiet, modifier = Modifier.padding(top = 2.dp))
    }
    MainButton(stringResource(R.string.show_on_map)) { host.showOnMap(top) }
}

fun topLine(top: Top, points: Array<String>): String {
    val far = if (top.km < 10) "%.1f km".format(top.km) else "${top.km.roundToInt()} km"
    return listOfNotNull(top.metres?.let { "%,d m".format(it) }, far, way(top.bearing, points)).joinToString(" · ")
}

/** The directions as a ruler: what the phone points to stands in its middle. */
@Composable
private fun HeadingRuler(state: MountainsState, modifier: Modifier) {
    val measurer = rememberTextMeasurer()
    val points = stringArrayResource(R.array.compass_points)
    Canvas(modifier) {
        val heading = state.held.heading + state.aside
        val degree = 4.dp.toPx()
        val reach = (size.width / 2 / degree).toInt() + 5
        val first = ((heading - reach) / 5).toInt() * 5
        for (mark in first..(heading + reach).toInt() step 5) {
            val x = size.width / 2 + (mark - heading) * degree
            val round = Math.floorMod(mark, 360)
            // Out towards the ends it fades.
            val faded = (1.15f - abs(x / size.width - 0.5f) * 2.3f).coerceIn(0f, 1f)
            val long = round % 45 == 0
            drawLine(
                (if (long) Light else Faint).copy(alpha = faded), Offset(x, 12.dp.toPx()),
                Offset(x, (if (long) 22 else 18).dp.toPx()), 1.5.dp.toPx(), StrokeCap.Round,
            )
            if (!long) continue
            val name = if (round % 90 == 0) points[round / 90] else "$round°"
            val text = measurer.measure(name, words(if (round % 90 == 0) 18.sp else 14.sp, (if (round % 90 == 0) Light else Quiet).copy(alpha = faded), FontWeight.SemiBold))
            drawText(text, topLeft = Offset(x - text.size.width / 2, 38.dp.toPx() - text.size.height / 2))
        }
        drawLine(Light, Offset(size.width / 2, 7.dp.toPx()), Offset(size.width / 2, 25.dp.toPx()), 3.dp.toPx(), StrokeCap.Round)
    }
}

/** The paints of the summits' names, and where they were drawn, to be touched. */
class Labels(typeface: Typeface, density: Float) {
    val name = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.typeface = typeface; textSize = 16f * density; color = Light.toArgb() }
    val halo = Paint(name).apply { style = Paint.Style.STROKE; strokeWidth = 3.5f * density; strokeJoin = Paint.Join.ROUND; color = 0xB00A1118.toInt() }
    /** Chosen for these summits, this wide a view. */
    private var chosenFor: Pair<List<Top>, Int>? = null
    var chosen: List<Top> = emptyList()
        private set
    /** Each name's foot and tip on the screen. */
    val drawn = ArrayList<Triple<Top, Offset, Offset>>()

    fun choose(state: MountainsState, apartPx: Float) {
        // In steps of zoom, not at every hair of it.
        val apart = apartPx / state.aim.perDegree
        val step = (kotlin.math.ln(apart) * 8).roundToInt()
        if (chosenFor?.let { it.first === state.tops && it.second == step } == true) return
        chosenFor = state.tops to step
        chosen = named(state.tops, state.ground, apart)
    }

    /** The names' feet and lengths, as they are drawn. */
    val standing = ArrayList<Pair<Offset, Float>>()

    /** [foot] raised until a name [long] px there runs into none drawn before it. */
    fun clear(foot: Offset, long: Float): Offset {
        val line = name.textSize * 1.25f
        var at = foot
        repeat(standing.size) {
            val hit = standing.find { (other, reach) ->
                val away = at - other
                val along = away.x * ALONG.x + away.y * ALONG.y
                abs(away.x * ACROSS.x + away.y * ACROSS.y) < line - 0.5f && along < reach + line && along > -long - line
            } ?: return at.also { standing += it to long }
            val away = at - hit.first
            at = at.copy(y = at.y - (line + away.x * ACROSS.x + away.y * ACROSS.y) / ACROSS.y)
        }
        standing += at to long
        return at
    }

    /** The summit whose name or mark is touched at [at]. */
    fun at(at: Offset): Top? = drawn.map { (top, foot, tip) ->
        val along = tip - foot
        val share = ((at - foot).let { it.x * along.x + it.y * along.y } / along.getDistanceSquared().coerceAtLeast(1f)).coerceIn(0f, 1f)
        top to (at - (foot + along * share)).getDistance()
    }.minByOrNull { it.second }?.takeIf { it.second < halo.textSize * 1.6f }?.first
}

@Composable
private fun rememberLabels(): Labels {
    val context = LocalContext.current
    return remember { Labels(context.resources.getFont(R.font.barlow_semibold), context.resources.displayMetrics.density) }
}

private fun DrawScope.drawMountains(state: MountainsState, labels: Labels) {
    val aim = state.aim
    val middle = Offset(size.width / 2, size.height / 2)
    // Off the screen by this much nothing shows.
    val reach = hypot(size.width, size.height) / 2 + 20.dp.toPx()
    val near = Path()
    val far = Path()
    for (line in state.outlines) {
        val path = if (line.km < NEAR_KM) near else far
        var pen = false
        var was = Offset.Zero
        for (n in line.bearing.indices) {
            val shows = aim.find(line.bearing[n], line.level[n], line.up[n]) && abs(aim.x) < reach && abs(aim.y) < reach
            if (!shows) { pen = false; continue }
            val at = Offset(middle.x + aim.x, middle.y + aim.y)
            // Points less than a px apart add nothing.
            if (pen && (at - was).getDistanceSquared() < 1f) continue
            if (pen) path.lineTo(at.x, at.y) else path.moveTo(at.x, at.y)
            pen = true
            was = at
        }
    }
    val shade = if (state.camera) ShadeOnMap else Color.Transparent
    for ((path, width) in listOf(far to 1.4.dp.toPx(), near to 2.4.dp.toPx())) {
        drawPath(path, shade, style = Stroke(width + 2.5.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
    }
    drawPath(far, Light.copy(alpha = 0.8f), style = Stroke(1.4.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
    drawPath(near, Light, style = Stroke(2.4.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))

    labels.choose(state, LABEL_APART.toPx())
    labels.drawn.clear()
    labels.standing.clear()
    val picked = state.picked
    for (top in if (picked == null || picked in labels.chosen) labels.chosen else labels.chosen + picked) {
        if (!aim.find(top.bearing, top.up) || abs(aim.x) > reach || abs(aim.y) > reach) continue
        val at = Offset(middle.x + aim.x, middle.y + aim.y)
        val text = top.metres?.let { "${top.name}  %,d m".format(it) } ?: top.name
        val long = labels.name.measureText(text)
        val foot = labels.clear(Offset(at.x, at.y - LABEL_OVER.toPx()), long)
        // Raised this far its line would cross the others' names.
        if (at.y - foot.y > LABEL_HIGHEST.toPx() && top !== picked) continue
        val colour = if (top === picked) Amber else Light
        drawLine(ShadeOnMap, at, foot, 3.dp.toPx(), StrokeCap.Round)
        drawLine(colour, at, foot, 1.2.dp.toPx(), StrokeCap.Round)
        drawCircle(ShadeOnMap, 5.dp.toPx(), at)
        drawCircle(colour, 3.dp.toPx(), at)
        drawIntoCanvas {
            val canvas = it.nativeCanvas
            canvas.save()
            canvas.translate(foot.x + 4.dp.toPx(), foot.y - 2.dp.toPx())
            canvas.rotate(LABEL_SLANT)
            canvas.drawText(text, 0f, 0f, labels.halo)
            labels.name.color = colour.toArgb()
            canvas.drawText(text, 0f, 0f, labels.name)
            canvas.restore()
        }
        labels.drawn += Triple(top, at, foot + ALONG * long)
    }
}

/** Outlines nearer than this are drawn bold. */
private const val NEAR_KM = 6f
