package app.globecraft.mobile

import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Shader
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.AnimationState
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.animateDecay
import androidx.compose.animation.core.tween
import androidx.compose.animation.rememberSplineBasedDecay
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/*
 * Street view: a photo from the street to look around in, by finger or by turning the
 * phone, and to walk on from: a touch on an arrow, or on the street, goes there. What is
 * seen is worked out in Rust (`street.rs`); here it is drawn.
 */

/** A photo, or a sharper piece of one, ready to be drawn on triangles. */
class StreetPicture(val bitmap: Bitmap) {
    val paint = Paint(Paint.FILTER_BITMAP_FLAG).apply { shader = BitmapShader(bitmap, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP) }
}

/** What is known of the photo shown. */
class StreetPhoto(
    val source: String, val page: String, val lat: Double, val lon: Double,
    /** Where its middle looks, degrees from north. */
    val heading: Float?,
    /** It shows all round. */
    val round: Boolean,
    val day: String?, val credit: String, val previous: Boolean, val next: Boolean,
    /** The user's own, from this phone. */
    val own: Boolean = false,
)

/** Which photos are wanted ([since]: a year, or 0), and how street view shows them. */
data class StreetChoice(val round: Boolean = false, val since: Int = 0, val names: Boolean = true, val even: Boolean = true, val speed: Int = 2)

/** Where the eye looks in a photo: right of its middle, up, and how much from top to bottom (degrees). */
data class StreetLook(val yaw: Double = 0.0, val pitch: Double = 0.0, val field: Double = STREET_FIELD_DEG)

class StreetState {
    var photo by mutableStateOf<StreetPhoto?>(null)
    var picture by mutableStateOf<StreetPicture?>(null)
    /** The sharper pieces here, by their numbers. */
    val pieces = HashMap<Int, StreetPicture>()
    /** Counts what changed in the picture besides where one looks. */
    var revision by mutableIntStateOf(0)
    var look by mutableStateOf(StreetLook())
    var busy by mutableStateOf(true)
    var note by mutableStateOf<String?>(null)
    /** The screen looks where the phone points. */
    var following by mutableStateOf(false)
    /** The days there are photos of this spot from, once asked for. */
    var days by mutableStateOf<List<String>?>(null)
    /** The photo walked from, whether it is all round, and how far it has gone. */
    var leaving: Pair<StreetPicture, Boolean>? = null
    /** The way between the two is shown, not only one fading into the other. */
    var steps = false
    var gone by mutableFloatStateOf(1f)
    /** Where in it one looked, and how large it was, when it was not all round. */
    var left = Offset(0.5f, 0.5f) to 1.0
    /** How many ways there are on from here. */
    var ways = 0
    /** The street one stands on. */
    var street by mutableStateOf<String?>(null)
    /** The plan of the streets around (`GlobeNative.streetPlan`), and which one it is. */
    var plan by mutableStateOf<FloatArray?>(null)
    var planned = 0
    /** A photo that is not all round: how large, and the point of it in the middle (0 to 1). */
    var zoom by mutableDoubleStateOf(1.0)
    var centre by mutableStateOf(Offset(0.5f, 0.5f))
    var wide = 1f
    var high = 1f
    /** What can be done with the photo, while it is asked for. */
    var more by mutableStateOf<List<Line>?>(null)
    /** Where the plan covers the photo: no name is written under it. */
    var covered: Rect? = null
    /** The map shows beside the photo; where the small plan was (px), and whose the map is. */
    var map by mutableStateOf(false)
    var planAt: Rect? = null
    var mapCredits by mutableStateOf("")
    /** Where the photo was taken on the map (px), and which way is up there (degrees). */
    var here by mutableStateOf<Offset?>(null)
    var mapHeading by mutableFloatStateOf(0f)
    /** What surrounds the photo changed: its names are drawn again. */
    var surroundings = 0
    var driving by mutableStateOf(false)
    /** Which way the drive goes, and how far the view still turns with it (degrees); each turn begins anew. */
    var driven: Float? = null
    var turn = 0f
    var turns by mutableIntStateOf(0)
    /** Another day beside this one: whether a day picked is shown so, its photo, and where the line is. */
    var besides by mutableStateOf(false)
    var other by mutableStateOf<OtherDay?>(null)
    var split by mutableFloatStateOf(0.5f)
    /** Measuring in the photo, and what to do next. */
    var measuring by mutableStateOf(false)
    var hint by mutableStateOf<String?>(null)
    /** A picture to share or to save is being made. */
    var making by mutableStateOf(false)
    /** In the cardboard viewer: how the head leans, and how much of the look that leads on is done. */
    var viewer by mutableStateOf(false)
    var roll = 0f
    /** Where the head points, and where it finds the photo's middle: north by the compass, unless one would miss the photo there. */
    var head = 0f
    var front = 0f
    var meant by mutableFloatStateOf(0f)

    /** Which way one looks, degrees from north. */
    val bearing get() = ((photo?.heading ?: 0f) + (if (photo?.round == true) look.yaw.toFloat() else 0f)).mod(360f)

    /** What Rust is told of it: in a photo that is not all round, its place in the middle and how large. */
    val seen get() = if (photo?.round != false) look else StreetLook(centre.x.toDouble(), centre.y.toDouble(), zoom)

    /** The picture follows the finger. */
    fun drag(x: Float, y: Float) {
        if (photo?.round != false) {
            val degree = look.field / high
            look = look.copy(yaw = (look.yaw - x * degree).mod(360.0), pitch = (look.pitch + y * degree).coerceIn(-MOST_PITCH, MOST_PITCH))
            return
        }
        val shown = fitted() ?: return
        centre = Offset(centre.x - x / shown.first, centre.y - y / shown.second)
        within()
    }

    fun nearer(by: Float) {
        if (photo?.round != false) look = look.copy(field = (look.field / by).coerceIn(LEAST_FIELD, MOST_FIELD))
        else { zoom = (zoom * by).coerceIn(1.0, MOST_FLAT_ZOOM); within() }
    }

    /** A photo that is not all round begins large: whole, it would be a strip across an upright screen. */
    fun fill() {
        zoom = 1.0
        centre = Offset(0.5f, 0.5f)
        if (photo?.round != false) return
        val (across, down) = fitted() ?: return
        zoom = maxOf(wide / across, high / down).toDouble().coerceIn(1.0, MOST_FILL)
        within()
    }

    /** How large the flat photo is drawn, px. */
    fun fitted(): Pair<Float, Float>? = picture?.let { fitted(it.bitmap, zoom.toFloat()) }

    fun fitted(bitmap: Bitmap, zoom: Float): Pair<Float, Float> {
        val scale = minOf(wide / bitmap.width, high / bitmap.height) * zoom
        return bitmap.width * scale to bitmap.height * scale
    }

    /** No edge of the photo comes inside the screen, as far as it fills it. */
    private fun within() {
        val (across, down) = fitted() ?: return
        fun kept(at: Float, size: Float, room: Float) = (room / size / 2).let { half -> if (half >= 0.5f) 0.5f else at.coerceIn(half, 1 - half) }
        centre = Offset(kept(centre.x, across, wide), kept(centre.y, down, high))
    }
}

/** What street view asks of the activity. */
interface StreetHost {
    fun endStreet()
    fun mesh(piece: Int, look: StreetLook, gone: Float): FloatArray?
    fun arrows(look: StreetLook): FloatArray?
    fun tapStreet(x: Float, y: Float)
    /** The map beside the photo, or the photo alone. */
    fun showMap(on: Boolean)
    /** The part of the screen the globe has there (px); null: all of it, behind the photo. */
    fun placeMap(size: IntSize?)
    fun stepStreet(forward: Boolean)
    fun followPhone(on: Boolean)
    fun askDays()
    fun goToDay(day: String)
    fun openPage()
    /** The names and what else is written over the photo. */
    fun labels(look: StreetLook): StreetLabels?
    fun drive(on: Boolean)
    /** Shows that day beside this one; null ends it. */
    fun compare(day: String?)
    fun measure(on: Boolean)
    /** What else can be done with the photo. */
    fun showMore()
    fun viewer(on: Boolean)
    /** The screen's pixels in a millimetre. */
    val perMm: Float
    fun eye(piece: Int, right: Boolean): FloatArray?
    fun eyeMarks(): List<EyeMark>
    /** On along the way that leads there, or, without one, about where one looks. */
    fun goAhead(bearing: Double?)
}

const val WHOLE_PICTURE = -1
/** The photo walked from, among the pieces. */
const val LEAVING_PICTURE = -2
/** The photo of the other day, and the picture to share. */
const val OTHER_DAY_PICTURE = -3
const val STILL_PICTURE = -4
private const val STREET_FIELD_DEG = 88.0
internal const val LEAST_FIELD = 25.0
internal const val MOST_FIELD = 100.0
private const val MOST_PITCH = 89.0
private const val MOST_FLAT_ZOOM = 8.0
/** Larger than this a photo does not begin: too little of it would show, and too coarse. */
private const val MOST_FILL = 2.2
/** Going from one photo to the next takes this long; one fades into the other faster. */
private const val WALK_MS = 700
private const val FADE_MS = 350
/** The map opens and closes in this time. */
private const val MAP_MS = 420
/** The view has turned after a drive around a corner in this time. */
private const val TURN_MS = 1_100
private const val MAPILLARY = "Mapillary"
private val ARROW_OUTLINE = Color(0x96000000)
private val ARROW = Color(0xE6FFFFFF)

@Composable
fun StreetScreen(state: StreetState, host: StreetHost) = if (state.viewer) EyesScreen(state, host) else {
    var whole by remember { mutableStateOf(IntSize.Zero) }
    val share by animateFloatAsState(if (state.map) 1f else 0f, tween(MAP_MS), label = "map")
    LaunchedEffect(state.map, whole) {
        if (whole == IntSize.Zero) return@LaunchedEffect
        // Until the photo covers it again the globe keeps its place.
        if (!state.map) delay(MAP_MS + 50L)
        host.placeMap(if (state.map) mapPart(whole, 1f).let { IntSize(it.width.toInt(), it.height.toInt()) } else null)
    }
    Box(Modifier.fillMaxSize().onSizeChanged { whole = it }) { StreetParts(state, host, whole, share) }
    BackHandler {
        when {
            state.more != null -> state.more = null
            state.measuring -> host.measure(false)
            state.other != null -> host.compare(null)
            state.days != null -> state.days = null
            state.map -> host.showMap(false)
            else -> host.endStreet()
        }
    }
}

/** The photo, and the map as far as it is open ([share]). */
@Composable
internal fun BoxScope.StreetParts(state: StreetState, host: StreetHost, whole: IntSize, share: Float) {
    val map = mapPart(whole, share)
    val room = with(LocalDensity.current) { if (whole.width > whole.height) Modifier.padding(start = map.width.toDp()) else Modifier.padding(top = map.height.toDp()) }
    PhotoPart(state, host, if (share == 0f) Modifier else room)
    StreetMap(state, host, whole, share)
}

/** The photo and what one does with it, in its part of the screen ([room]). */
@Composable
private fun PhotoPart(state: StreetState, host: StreetHost, room: Modifier) = Box(room.fillMaxSize().clipToBounds().background(Color.Black)) {
    val scope = rememberCoroutineScope()
    val decay = rememberSplineBasedDecay<Offset>()
    val glide = remember { arrayOfNulls<Job>(1) }
    LaunchedEffect(state.picture) {
        if (state.leaving == null) return@LaunchedEffect
        animate(0f, 1f, animationSpec = tween(if (state.steps) WALK_MS else FADE_MS)) { gone, _ -> state.gone = gone }
        state.leaving = null
        state.revision++
    }
    // The view turns with the way a drive takes.
    LaunchedEffect(state.turns) {
        if (state.turn == 0f) return@LaunchedEffect
        val all = state.turn
        var done = 0f
        animate(0f, all, animationSpec = tween(TURN_MS)) { to, _ ->
            state.look = state.look.copy(yaw = (state.look.yaw + to - done).mod(360.0))
            state.turn = all - to
            done = to
        }
    }
    Canvas(
        Modifier
            .fillMaxSize()
            .onSizeChanged {
                state.wide = it.width.toFloat()
                state.high = it.height.toFloat()
                if (state.photo?.round == false) state.fill()
            }
            .pointerInput(Unit) {
                streetGestures(state, begun = { glide[0]?.cancel() }) { speed ->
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
            .pointerInput(Unit) { detectTapGestures(onDoubleTap = { state.nearer(2f) }) { host.tapStreet(it.x, it.y) } },
    ) { drawStreet(state, host) }
    DayLine(state)
    // Bright skies run under the button and the note.
    Box(Modifier.fillMaxWidth().height(110.dp).background(Brush.verticalGradient(listOf(Ink.copy(alpha = 0.55f), Color.Transparent))))
    // Under the map there is no bar at the top to keep clear of.
    Box(Modifier.fillMaxSize().windowInsetsPadding(if (state.map) WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal) else WindowInsets.safeDrawing)) {
        Column(Modifier.align(Alignment.TopStart).padding(start = 16.dp, top = 10.dp, end = 76.dp)) {
            (state.hint ?: state.note ?: state.street)?.let { Words(it, 22.sp, weight = FontWeight.SemiBold, lines = 3, shadow = OnMap, modifier = Modifier.padding(start = 4.dp, bottom = 10.dp)) }
            state.plan?.takeIf { it.isNotEmpty() && state.other == null && !state.measuring && !state.map }?.let { Box(Modifier.onGloballyPositioned { at -> state.covered = at.boundsInRoot(); state.planAt = state.covered }) { StreetPlan(it, state) { host.showMap(true) } } } ?: run { state.covered = null }
        }
        val photo = state.photo
        Column(Modifier.align(Alignment.TopEnd).padding(end = 8.dp, top = 8.dp)) {
            if (photo?.round == true && photo.heading != null) {
                QuickButton(Quick("look", stringResource(R.string.look_around), QuickIcon(Icons.LOOK), state.following, mode = true) { glide[0]?.cancel(); host.followPhone(!state.following) }) {}
            }
        }
        val shape = RoundedCornerShape(30.dp)
        Column(Modifier.align(Alignment.BottomCenter).padding(12.dp).widthIn(max = 420.dp).fillMaxWidth()) {
        if (photo?.source == MAPILLARY) MapillaryLogo { host.openPage() }
        Column(
            Modifier
                .fillMaxWidth()
                .clip(shape)
                .background(Ink)
                .border(1.dp, Edge, shape),
        ) {
            val more = state.more
            if (more != null) Column(Modifier.heightIn(max = if (state.map) 240.dp else 380.dp).verticalScroll(rememberScrollState()).padding(start = 6.dp, end = 6.dp, top = 8.dp)) { for (line in more) PageLine(line) }
            else photo?.let { PhotoLine(it, state, host) }
            Row(Modifier.fillMaxWidth().height(60.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(Icons.CLOSE, stringResource(R.string.close), 58.dp, 60.dp, 22.dp) { host.endStreet() }
                if (photo?.previous == true) IconButton(Icons.BACK, stringResource(R.string.photo_before), 48.dp, 60.dp) { host.stepStreet(false) }
                if (photo?.round == true && photo.heading != null) HeadingRuler({ state.bearing }, Modifier.weight(1f).height(60.dp))
                else Words(stringResource(R.string.street_view), 18.sp, Quiet, modifier = Modifier.weight(1f).padding(horizontal = 12.dp))
                if (photo?.next == true) IconButton(Icons.ON, stringResource(R.string.photo_after), 48.dp, 60.dp) { host.stepStreet(true) }
            }
        }
        }
    }
}

/** Mapillary's own logo on its photos, unchanged, which leads to the photo there, as its terms ask. */
@Composable
private fun MapillaryLogo(open: () -> Unit) = Image(
    painterResource(R.drawable.mapillary_logo),
    MAPILLARY,
    Modifier
        .padding(start = 8.dp, bottom = 8.dp)
        .clip(RoundedCornerShape(6.dp))
        .background(Color.Black.copy(alpha = 0.5f))
        .clickable(onClick = open)
        .padding(horizontal = 10.dp, vertical = 8.dp)
        .size(76.dp, 17.5.dp),
)

/** The photo's day, whose it is, and the other days there are photos of its spot from. */
@Composable
private fun PhotoLine(photo: StreetPhoto, state: StreetState, host: StreetHost) = Column(Modifier.padding(top = 8.dp)) {
    Row(Modifier.fillMaxWidth().padding(start = 6.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        val other = stringResource(R.string.other_days)
        Column(Modifier.weight(1f).lineTouch { if (state.days == null) host.askDays() else { state.days = null; host.compare(null) } }.padding(vertical = 4.dp)) {
            Words(listOfNotNull(photo.day, other.takeIf { state.days == null }).joinToString("  ·  "), 19.sp, weight = FontWeight.SemiBold)
            Words(photo.credit, 15.sp, Quiet, lines = 2, modifier = Modifier.padding(top = 1.dp))
        }
        when {
            state.measuring -> MainButton(stringResource(R.string.done)) { host.measure(false) }
            state.other != null -> MainButton(stringResource(R.string.done)) { host.compare(null) }
            photo.heading != null -> IconButton(if (state.driving) Icons.PAUSE else Icons.PLAY, stringResource(if (state.driving) R.string.drive_stop else R.string.drive_along)) { host.drive(!state.driving) }
        }
        IconButton(Icons.MORE, stringResource(R.string.more)) { host.showMore() }
    }
    state.days?.let { days ->
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 4.dp), Arrangement.spacedBy(8.dp)) {
            if (days.isEmpty()) Words("…", 18.sp, Quiet, modifier = Modifier.padding(vertical = 12.dp))
            for (day in days) MainButton(day, on = day == photo.day || day == state.other?.day) { if (day != photo.day) { if (state.besides) host.compare(day) else host.goToDay(day) } }
        }
        if (days.size > 1) Box(Modifier.padding(horizontal = 6.dp)) { ToggleLine(stringResource(R.string.then_and_now), state.besides) { on ->
            state.besides = on
            host.compare(if (on) days.lastOrNull { it != photo.day } else null)
        } }
    }
}

private fun DrawScope.drawStreet(state: StreetState, host: StreetHost) {
    val picture = state.picture ?: return
    val (look, _) = state.look to state.revision
    val other = state.other
    if (other != null) {
        val line = size.width * state.split
        clipRect(right = line) {
            drawIntoCanvas {
                if (other.round) it.nativeCanvas.draw(other.picture, host.mesh(OTHER_DAY_PICTURE, look, 1f))
                else drawFlat(it.nativeCanvas, state, other.picture.bitmap, state.centre, state.zoom.toFloat(), 1f)
            }
        }
        clipRect(left = line) { drawPhoto(state, host, picture, look) }
        return
    }
    drawPhoto(state, host, picture, look)
    // On the way they would lie somewhere between.
    if (state.leaving != null) return
    if (!state.measuring) drawArrows(host.arrows(state.seen))
    host.labels(state.seen)?.let { labels -> drawIntoCanvas { labels.draw(it.nativeCanvas, density, state.covered) } }
}

private fun DrawScope.drawPhoto(state: StreetState, host: StreetHost, picture: StreetPicture, look: StreetLook) {
    drawIntoCanvas {
        val canvas = it.nativeCanvas
        val leaving = state.leaving
        val gone = if (leaving == null) 1f else state.gone
        if (state.photo?.round == true) {
            canvas.draw(picture, host.mesh(WHOLE_PICTURE, look, gone))
            for ((piece, sharp) in state.pieces) canvas.draw(sharp, host.mesh(piece, look, gone))
            leaving?.let { canvas.draw(it.first, host.mesh(LEAVING_PICTURE, look, gone), shows = true) }
        } else {
            drawFlat(canvas, state, picture.bitmap, state.centre, state.zoom.toFloat(), 1f)
            leaving?.let { drawFlat(canvas, state, it.first.bitmap, state.left.first, state.left.second.toFloat(), 1 - gone) }
        }
    }
}

private fun DrawScope.drawArrows(corners: FloatArray?) {
    if (corners == null) return
    for (first in corners.indices step ARROW_NUMBERS) {
        val arrow = Path()
        for (corner in first until first + ARROW_NUMBERS step 2) {
            if (corner == first) arrow.moveTo(corners[corner], corners[corner + 1]) else arrow.lineTo(corners[corner], corners[corner + 1])
        }
        arrow.close()
        drawPath(arrow, ARROW_OUTLINE, style = Stroke(3.dp.toPx(), join = StrokeJoin.Round))
        drawPath(arrow, ARROW)
    }
}

/** Six corners, across and down each. */
private const val ARROW_NUMBERS = 12

/**
 * [mesh]: triangles, first where they stand on the screen, then their places in the picture;
 * with [shows] then how much of it shows at each corner.
 */
internal fun Canvas.draw(picture: StreetPicture, mesh: FloatArray?, shows: Boolean = false) {
    if (mesh == null || mesh.isEmpty()) return
    val half = if (shows) mesh.size / 5 * 2 else mesh.size / 2
    val colours = if (shows) IntArray(half / 2) { ((mesh[2 * half + it] * 255).toInt() shl 24) or 0xFFFFFF } else null
    // The picture's own pixels, in an array of their own: an offset into a shared one is
    // not heeded everywhere.
    val (wide, high) = picture.bitmap.width.toFloat() to picture.bitmap.height.toFloat()
    val places = FloatArray(half) { mesh[half + it] * if (it % 2 == 0) wide else high }
    drawVertices(Canvas.VertexMode.TRIANGLES, half, mesh, 0, places, 0, colours, 0, null, 0, 0, picture.paint)
}

private fun drawFlat(canvas: Canvas, state: StreetState, bitmap: Bitmap, centre: Offset, zoom: Float, shows: Float) {
    val (across, down) = state.fitted(bitmap, zoom)
    val place = Matrix().apply {
        setScale(across / bitmap.width, down / bitmap.height)
        postTranslate(state.wide / 2 - centre.x * across, state.high / 2 - centre.y * down)
    }
    FLAT.alpha = (shows * 255).toInt()
    canvas.drawBitmap(bitmap, place, FLAT)
}

private val FLAT = Paint(Paint.FILTER_BITMAP_FLAG)

/** One finger looks around, two draw nearer. */
private suspend fun PointerInputScope.streetGestures(state: StreetState, begun: () -> Unit, thrown: (Offset) -> Unit) = awaitEachGesture {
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
        val pan = event.calculatePan()
        moved += pan
        if (!dragging && (moved.getDistance() > slop || pressed > 1)) dragging = true
        if (!dragging) continue
        if (pressed > 1) state.nearer(event.calculateZoom())
        // The phone leads while it is followed.
        if (!state.following) state.drag(pan.x, pan.y)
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
