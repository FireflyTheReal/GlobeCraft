package app.globecraft.mobile

import android.view.TextureView
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.AnimationState
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateDecay
import androidx.compose.animation.core.tween
import androidx.compose.animation.rememberSplineBasedDecay
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.toRect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import kotlin.math.atan
import kotlin.math.exp
import kotlin.math.hypot
import kotlin.math.ln
import kotlin.math.roundToInt
import kotlin.math.tan

/** What the night sky asks of the activity. */
interface NightHost {
    fun endNight()
    /** The time shown changed: the sky anew. */
    fun turnSky()
    /** Looks for the faint stars where one looks now, if those known do not reach there. */
    fun deepen()
    fun followPhone(on: Boolean)
    /** The camera's picture behind the stars, or our own sky. */
    fun showCamera(on: Boolean)
    fun cameraReady(view: TextureView)
    fun zoomCamera(zoom: Float)
    fun showFigures(on: Boolean)
    /** Shows what stands under the horizon, as if the ground were of glass. */
    fun lookThrough(on: Boolean)
    /** The sky as in a class of the Bortle scale, null as it is here. */
    fun showBortle(bortle: Int?)
    fun showRed(on: Boolean)
    fun pickInSky(what: InSky?)
    /** Picks [what], found by its name; true when the view should turn to it. */
    fun findInSky(what: InSky): Boolean
    fun openArticle(url: String)
}

/** The view is this wide from top to bottom, degrees, and may be drawn this far apart. */
private const val NIGHT_VIEW_DEG = 74.0

@Composable
fun NightScreen(state: NightState, ui: ChromeState, host: ChromeHost, night: NightHost) = BoxWithConstraints(Modifier.fillMaxSize().redLight(state.red).background(Ink)) {
    val lying = maxWidth > maxHeight
    val cardMost = maxHeight * (if (lying) 0.42f else 0.36f)
    val context = LocalContext.current
    val points = stringArrayResource(R.array.compass_points)
    val painter = remember(points) { SkyPainter(context.resources.getFont(R.font.barlow_semibold), points, context.resources.displayMetrics.density) }
    LaunchedEffect(Unit) { snapshotFlow { ui.offset }.collect { night.turnSky() } }
    val inch = remember { inchPx(context.resources.displayMetrics) }
    // Drawn nearer than it is, the sky is seen as through a glass; the eye notices no smaller steps.
    LaunchedEffect(Unit) {
        snapshotFlow { (trueSizeCm(state.focal * state.zoom, inch) / EyeDistance.of(context)).let { it to (glassGain(it) * GAIN_STEPS).roundToInt() } }
            .distinctUntilChanged { was, now -> was.second == now.second && (now.second > 0) == (was.second > 0) }
            .collect { (larger, _) -> state.larger = larger; night.turnSky() }
    }
    LaunchedEffect(Unit) { snapshotFlow { state.aim }.collect { night.deepen() } }
    LaunchedEffect(Unit) { snapshotFlow { ui.offset }.collect { state.turn() } }
    LaunchedEffect(Unit) { while (true) { delay(state.turnsEvery); state.turn() } }
    val scope = rememberCoroutineScope()
    val decay = rememberSplineBasedDecay<Offset>()
    val glide = remember { arrayOfNulls<Job>(1) }
    val window = Window(state.focal, state.high, state.zooms, { state.zoom }) { state.zoom = it }
    // Turns to what is picked, and draws it nearer or further, to stand in what the title and the card leave free.
    val glideTo = { turn: Boolean, zoom: Float ->
        glide[0]?.cancel()
        glide[0] = scope.launch {
            val (from, low) = state.heading to state.up
            val (was, will) = ln(state.zoom) to ln(zoom)
            animate(0f, 1f, animationSpec = tween(if (will == was) TURN_TO_MS else TURN_TO_MS + ZOOM_TO_MS)) { part, _ ->
                // Even steps of time are even steps of size.
                state.zoom = exp(was + (will - was) * part)
                if (!turn) return@animate
                // The sky turns on meanwhile.
                state.turn()
                val (bearing, up) = state.targetNow() ?: return@animate
                val free = if (lying) state.high else state.high * (1 - CARD_SHARE)
                val lift = Math.toDegrees(atan((state.high - free - painter.title.bottom) / 2.0 / (state.focal * state.zoom)))
                // The shorter way round.
                val round = (bearing - from + 540).mod(360.0) - 180
                state.heading = (from + round * part).mod(360.0)
                state.up = low + (up - lift - low) * part
            }
            // The card tells the way back.
            night.turnSky()
        }
    }
    val find = { what: InSky ->
        state.finding = false
        state.query = ""
        val nearer = if (what.kind == InSky.Kind.OBJECT || what.kind == InSky.Kind.MOON) state.zoomFor(what) ?: state.zoom else state.zoom
        if (night.findInSky(what)) glideTo(true, nearer)
    }
    LaunchedEffect(state.zoomTo) {
        val to = state.zoomTo ?: return@LaunchedEffect
        state.zoomTo = null
        glideTo(to > state.zoom && !state.following && state.target?.let { it.second > 0 || state.through } == true, to)
    }
    if (state.camera) AndroidView({ TextureView(it).also(night::cameraReady) }, Modifier.fillMaxSize()) { night.zoomCamera(state.zoom) }
    Canvas(
        Modifier
            .fillMaxSize()
            .onSizeChanged { state.high = it.height.toFloat(); state.reach = hypot(it.width.toFloat(), it.height.toFloat()) / 2; state.plain = (it.height / 2 / tan(Math.toRadians(NIGHT_VIEW_DEG / 2))).toFloat() }
            .pointerInput(Unit) {
                lookGestures(state, begun = { glide[0]?.cancel() }) { speed ->
                    // Let go in motion it glides on.
                    glide[0] = scope.launch {
                        var was = Offset.Zero
                        AnimationState(Offset.VectorConverter, Offset.Zero, speed).animateDecay(decay) {
                            state.drag(value.x - was.x, value.y - was.y)
                            was = value
                        }
                    }
                }
            }
            .pointerInput(painter) {
                detectTapGestures { at ->
                    val hit = painter.at(at)
                    // Beside a panel a touch shuts it; what is touched again is let go.
                    val open = state.choosing || state.sizing || state.finding || ui.tray != Tray.NONE
                    state.choosing = false
                    state.sizing = false
                    state.finding = false
                    state.query = ""
                    ui.tray = Tray.NONE
                    if (hit != null || !open) night.pickInSky(hit.takeIf { it != state.picked })
                }
            },
    ) { painter.draw(this, state) }
    // Bright skies and names run under the title.
    Box(Modifier.fillMaxWidth().height(140.dp).background(Brush.verticalGradient(listOf(Ink.copy(alpha = 0.6f), Color.Transparent))))
    Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
        Column(Modifier.align(Alignment.TopStart).onGloballyPositioned { painter.title.set(0f, 0f, it.boundsInRoot().right, it.boundsInRoot().bottom) }.padding(start = 20.dp, top = 12.dp, end = 76.dp)) {
            state.sky?.let { sky ->
                Words(starsSeen(sky), 26.sp, weight = FontWeight.SemiBold, shadow = OnMap)
                Words(kindOfSky(sky, state.here.takeIf { state.bortle != null }), 16.sp, weight = FontWeight.Medium, lines = 2, shadow = OnMap, modifier = Modifier.padding(top = 2.dp))
            }
            if (state.where.isNotEmpty()) Words(state.where, 16.sp, weight = FontWeight.Medium, shadow = OnMap, modifier = Modifier.padding(top = 2.dp))
            state.note?.let { Words(it, 16.sp, weight = FontWeight.Medium, lines = 3, shadow = OnMap, modifier = Modifier.padding(top = 2.dp)) }
            // Only while the screen looks where it is held.
            if (state.following) TrueSizeLine(window)
        }
        Column(Modifier.align(Alignment.TopEnd).onGloballyPositioned { val place = it.boundsInRoot(); painter.buttons.set(place.left, place.top, place.right, place.bottom) }.verticalScroll(rememberScrollState()).padding(end = 8.dp, top = 8.dp)) {
            QuickButton(Quick("look", stringResource(R.string.look_around), QuickIcon(Icons.LOOK), state.following, mode = true) { night.followPhone(!state.following) }) {}
            QuickButton(Quick("camera", stringResource(if (state.camera) R.string.camera_off else R.string.camera_on), QuickIcon(Icons.CAMERA), state.camera, mode = true) { night.showCamera(!state.camera) }) {}
            QuickButton(Quick("figures", stringResource(R.string.constellations), QuickIcon(Icons.DIPPER), state.figures, mode = true) { night.showFigures(!state.figures) }) {}
            QuickButton(Quick("below", stringResource(R.string.sky_below_horizon), QuickIcon(BELOW), state.through, mode = true) { night.lookThrough(!state.through) }) {}
            QuickButton(Quick("find", stringResource(R.string.search), QuickIcon(Icons.SEARCH), state.finding, mode = true) { state.finding = !state.finding; state.query = "" }) {}
            TrueSizeButton(window, state.sizing) { state.sizing = it; state.choosing = false; state.finding = false }
            QuickButton(Quick("bortle", stringResource(R.string.light_pollution), QuickIcon(DOME), state.choosing || state.bortle != null, mode = true) { state.choosing = !state.choosing; state.sizing = false; state.finding = false }) {}
            QuickButton(Quick("red", stringResource(R.string.red_light), QuickIcon(Icons.TORCH), state.red, mode = true) { night.showRed(!state.red) }) {}
        }
        val shape = RoundedCornerShape(30.dp)
        Column(
            Modifier
                .align(if (lying) Alignment.BottomStart else Alignment.BottomCenter)
                .padding(12.dp)
                .onGloballyPositioned { painter.panel = it.boundsInRoot().top }
                .widthIn(max = 420.dp)
                .fillMaxWidth()
                .clip(shape)
                .background(Ink)
                .border(1.dp, Edge, shape),
        ) {
            if (state.finding) return@Column Finder(state, Modifier.heightIn(max = cardMost), find)
            state.card?.let { SkyCardView(it, night, Modifier.heightIn(max = cardMost)) }
            if (state.choosing) BortleSlider(state, night)
            if (state.sizing) TrueSizePanel(window)
            if (ui.tray == Tray.TIME) DayTray(ui, host)
            Row(Modifier.fillMaxWidth().height(60.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(Icons.CLOSE, stringResource(R.string.close), 58.dp, 60.dp, 22.dp) { night.endNight() }
                TimeRuler(ui, host, Modifier.weight(1f), state.lat, state.lon)
                // The open day tray has one of its own.
                if (ui.tray != Tray.TIME) PlayButton(ui.playing) { host.setPlaying(!ui.playing) }
            }
        }
    }
    BackHandler { if (state.finding) state.finding = false else if (state.choosing) state.choosing = false else if (state.sizing) state.sizing = false else if (state.picked != null) night.pickInSky(null) else if (ui.tray != Tray.NONE) ui.tray = Tray.NONE else night.endNight() }
}

/**
 * Everything drawn in shades of red (Julien, 25 Dec 2026: "And red light setting"): red
 * light leaves the eyes used to the dark.
 */
private fun Modifier.redLight(on: Boolean) = if (!on) this else drawWithContent {
    drawIntoCanvas {
        it.saveLayer(size.toRect(), RED_LIGHT)
        drawContent()
        it.restore()
    }
}

/** The brightness of each colour as red, a little dimmed. */
private val RED_LIGHT = Paint().apply {
    colorFilter = ColorFilter.colorMatrix(ColorMatrix(floatArrayOf(
        0.3f, 0.42f, 0.13f, 0f, 0f,
        0f, 0f, 0f, 0f, 0f,
        0f, 0f, 0f, 0f, 0f,
        0f, 0f, 0f, 1f, 0f,
    )))
}

/** The sky from the perfect one to a great city's, and back to what it is here. */
@Composable
private fun BortleSlider(state: NightState, night: NightHost) = Column(Modifier.padding(start = 20.dp, end = 20.dp, top = 8.dp)) {
    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
        val here = state.here
        for ((words, on, shown) in listOf(
            Triple(stringResource(R.string.sky_perfect), state.bortle == 1, 1),
            Triple(if (here == null) stringResource(R.string.sky_here) else stringResource(R.string.sky_here_is, here).replaceFirstChar { it.uppercase() }, state.bortle == null, null),
        )) Box(Modifier.heightIn(min = 48.dp).lineTouch { night.showBortle(shown) }, contentAlignment = Alignment.Center) {
            Words(words, 18.sp, if (on) Amber else Light, if (on) FontWeight.SemiBold else FontWeight.Normal)
        }
    }
    val at = (state.bortle ?: state.here ?: 1).toFloat()
    ThinSlider(at, 1f..WORST_BORTLE.toFloat(), WORST_BORTLE - 2, Modifier.semantics { contentDescription = "Bortle" }) {
        val chosen = it.roundToInt()
        if (chosen != state.bortle) night.showBortle(chosen)
    }
}

/** The horizon, and stars under it. */
private const val BELOW = "M2.500 8.500h19M7 12.500v4M5 14.500h4M15 15v5M12.500 17.500h5M18.500 11.500v2.500M17.250 12.750h2.500"

/** Turning to what was found takes this long. */
private const val TURN_TO_MS = 700
private const val ZOOM_TO_MS = 500
/** A glass's gain changes in steps of an eighth of a magnitude. */
private const val GAIN_STEPS = 8
/** The card covers up to this share of the screen. */
private const val CARD_SHARE = 0.44f
private const val MOST_FOUND = 8

/** Finds a star, a planet or a constellation by its name; first, what stands out now. */
@Composable
private fun Finder(state: NightState, modifier: Modifier, find: (InSky) -> Unit) = Column {
    val typed = state.query.trim()
    val found = remember(typed, state.craftNames, state.small) {
        if (typed.isEmpty()) state.outstanding()
        else state.all.filter { (what, name) -> matches(name, typed) || state.others(what).any { matches(it, typed) } ||
            // "nebel" finds the Orionnebel, too.
            what.kind == InSky.Kind.OBJECT && typed.length > 3 && name.contains(typed, ignoreCase = true) }
            .sortedBy { state.rank(it.first) }.sortedByDescending { (what, name) -> if (name.equals(typed, true) || state.others(what).any { it.equals(typed, true) }) 2 else if (startsWith(name, typed)) 1 else 0 }
    }.take(MOST_FOUND)
    Column(modifier.verticalScroll(rememberScrollState()).padding(start = 14.dp, end = 14.dp, top = 12.dp)) {
        for ((what, name) in found) Hit(name, when {
            what.kind == InSky.Kind.STAR -> stringResource(R.string.star)
            what.kind == InSky.Kind.FIGURE -> stringResource(R.string.constellation)
            what.kind == InSky.Kind.OBJECT -> state.objects[what.index].designation.takeIf { it != name }
            what.kind == InSky.Kind.CRAFT -> stringResource(if (what.index in state.stations) R.string.space_station else if (what.index in state.trains) R.string.starlink_train else R.string.satellite)
            what.kind == InSky.Kind.SMALL -> stringResource(if (state.small.seen.any { it.comet && it.number == what.index }) R.string.comet else R.string.asteroid)
            what.kind == InSky.Kind.MOON -> stringResource(R.string.moon_of, state.bodyNames[planetOf(what.index)])
            what.index > MOON -> stringResource(R.string.planet)
            else -> null
        }) { find(what) }
        if (found.isEmpty() && typed.isNotEmpty()) Note(stringResource(R.string.search_none, typed))
    }
    Row(Modifier.fillMaxWidth().height(60.dp), verticalAlignment = Alignment.CenterVertically) {
        TypedField(state.query, stringResource(R.string.sky_find), { state.query = it }, { found.firstOrNull()?.let { find(it.first) } }) {
            if (state.query.isEmpty()) state.finding = false else state.query = ""
        }
    }
}

/** One finger turns the view, two draw it nearer; [thrown] hears how fast it was let go. */
private suspend fun PointerInputScope.lookGestures(state: NightState, begun: () -> Unit, thrown: (Offset) -> Unit) = awaitEachGesture {
    val slop = viewConfiguration.touchSlop
    awaitFirstDown(requireUnconsumed = false)
    begun()
    val tracker = VelocityTracker()
    var moved = Offset.Zero
    var dragging = false
    var fingers = 1
    while (true) {
        val event = awaitPointerEvent()
        val pressed = event.changes.count { it.pressed }
        if (pressed == 0) break
        val zoom = event.calculateZoom()
        val pan = event.calculatePan()
        moved += pan
        if (!dragging && (moved.getDistance() > slop || pressed > 1)) dragging = true
        if (!dragging) continue
        if (pressed > 1) state.zoom = (state.zoom * zoom).coerceIn(state.zooms)
        // Two fingers draw it nearer without taking the view from the phone.
        if (pressed == 1 || !state.following) state.drag(pan.x, pan.y)
        if (pressed != fingers) tracker.resetTracking()
        fingers = pressed
        tracker.addPosition(event.changes[0].uptimeMillis, event.calculateCentroid())
        event.changes.forEach { if (it.positionChanged()) it.consume() }
    }
    if (dragging && fingers == 1 && !state.following) {
        val speed = tracker.calculateVelocity()
        thrown(Offset(speed.x, speed.y))
    }
}

/** How many stars show, to the ten or the hundred. */
@Composable
private fun starsSeen(sky: SkyNow): String {
    val seen = sky.seen
    val step = if (seen >= 1_000) 100 else if (seen >= 100) 10 else 1
    return if (seen == 0) stringResource(R.string.no_stars) else stringResource(R.string.stars_seen, "%,d".format((seen.toFloat() / step).roundToInt() * step))
}

/** What sort of sky it is, and what brightens it now; [here], the place's own class, when another is shown. */
@Composable
private fun kindOfSky(sky: SkyNow, here: Int?): String {
    val bortle = sky.bortle
    val kinds = stringArrayResource(R.array.sky_kinds)
    val kind = kinds[when (bortle) { 1, 2 -> 0; 3, 4 -> 1; 5, 6 -> 2; 7, 8 -> 3; else -> 4 }]
    val brighter = if (sky.darkest - sky.darkness < 0.5f) null else stringResource(
        when { sky.sun > -0.8f -> R.string.sky_day; sky.sun > -18 -> R.string.sky_twilight; else -> R.string.sky_moon },
    )
    return listOfNotNull(stringResource(R.string.sky_class, kind, bortle), here?.let { stringResource(R.string.sky_here_is, it) }, brighter).joinToString(" · ")
}

@Composable
private fun SkyCardView(card: SkyCard, night: NightHost, modifier: Modifier) = Column(modifier.verticalScroll(rememberScrollState())) {
    Row(Modifier.fillMaxWidth().padding(start = 20.dp, top = 8.dp), verticalAlignment = Alignment.Top) {
        Column(Modifier.weight(1f).padding(top = 4.dp)) {
            Words(card.title, 21.sp, Amber, FontWeight.SemiBold, lines = 2)
            card.sub?.let { Words(it, 16.sp, lines = 2, modifier = Modifier.padding(top = 2.dp)) }
        }
        IconButton(Icons.CLOSE, stringResource(R.string.close), 52.dp, 48.dp, 20.dp) { night.pickInSky(null) }
    }
    Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 10.dp)) {
        for (line in card.lines) Words(line, 16.sp, Quiet, lines = 2, modifier = Modifier.padding(top = 2.dp))
        card.act?.let { act -> LineButton(act.label, act.icon) { act.run() } }
        card.article?.let { Words(it, 16.sp, lines = 12, modifier = Modifier.padding(top = 8.dp)) }
        card.picture?.let { (credit, page) ->
            Box(Modifier.padding(top = 2.dp)) { LineButton(stringResource(R.string.picture_credit, credit), Icons.OUT) { night.openArticle(page) } }
        }
        // The words are Wikipedia's (CC BY-SA 4.0): its name leads to the article.
        card.url?.let { url ->
            Box(Modifier.padding(top = 2.dp)) { LineButton("Wikipedia, CC BY-SA 4.0", Icons.OUT) { night.openArticle(url) } }
        }
    }
}
