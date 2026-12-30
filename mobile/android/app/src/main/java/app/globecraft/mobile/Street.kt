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
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.rememberScrollState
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
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Job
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
)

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
    /** The photo walked from, while it goes: how far it has. */
    var leaving: Pair<StreetPicture, StreetLook>? = null
    var gone by mutableFloatStateOf(1f)
    /** A photo that is not all round: how large, and the point of it in the middle (0 to 1). */
    var zoom by mutableDoubleStateOf(1.0)
    var centre by mutableStateOf(Offset(0.5f, 0.5f))
    var wide = 1f
    var high = 1f

    /** Which way one looks, degrees from north. */
    val bearing get() = ((photo?.heading ?: 0f) + look.yaw.toFloat()).mod(360f)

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

    /** How large the flat photo is drawn, px. */
    fun fitted(): Pair<Float, Float>? {
        val bitmap = picture?.bitmap ?: return null
        val scale = minOf(wide / bitmap.width, high / bitmap.height) * zoom.toFloat()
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
    fun mesh(piece: Int, look: StreetLook): FloatArray?
    fun arrows(look: StreetLook): FloatArray?
    fun tapStreet(x: Float, y: Float)
    fun stepStreet(forward: Boolean)
    fun followPhone(on: Boolean)
    fun askDays()
    fun goToDay(day: String)
    fun openPage()
    fun openGoogleMaps()
}

const val WHOLE_PICTURE = -1
private const val STREET_FIELD_DEG = 88.0
private const val LEAST_FIELD = 25.0
private const val MOST_FIELD = 100.0
private const val MOST_PITCH = 89.0
private const val MOST_FLAT_ZOOM = 8.0
/** The photo walked from fades this long, drawn this much nearer at the end. */
private const val WALK_MS = 350
private const val WALK_ZOOM = 0.35
private val ARROW_OUTLINE = Color(0x96000000)
private val ARROW = Color(0xE6FFFFFF)

@Composable
fun StreetScreen(state: StreetState, host: StreetHost) = Box(Modifier.fillMaxSize().background(Color.Black)) {
    val scope = rememberCoroutineScope()
    val decay = rememberSplineBasedDecay<Offset>()
    val glide = remember { arrayOfNulls<Job>(1) }
    LaunchedEffect(state.picture) {
        if (state.leaving == null) return@LaunchedEffect
        animate(0f, 1f, animationSpec = tween(WALK_MS)) { gone, _ -> state.gone = gone }
        state.leaving = null
    }
    Canvas(
        Modifier
            .fillMaxSize()
            .onSizeChanged { state.wide = it.width.toFloat(); state.high = it.height.toFloat() }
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
    // Bright skies run under the button and the note.
    Box(Modifier.fillMaxWidth().height(110.dp).background(Brush.verticalGradient(listOf(Ink.copy(alpha = 0.55f), Color.Transparent))))
    Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
        state.note?.let { Words(it, 20.sp, weight = FontWeight.SemiBold, lines = 3, shadow = OnMap, modifier = Modifier.align(Alignment.TopStart).padding(start = 20.dp, top = 12.dp, end = 76.dp)) }
        val photo = state.photo
        Column(Modifier.align(Alignment.TopEnd).padding(end = 8.dp, top = 8.dp)) {
            if (photo?.round == true && photo.heading != null) {
                QuickButton(Quick("look", stringResource(R.string.look_around), QuickIcon(Icons.LOOK), state.following, mode = true) { glide[0]?.cancel(); host.followPhone(!state.following) }) {}
            }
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
            photo?.let { PhotoLine(it, state, host) }
            Row(Modifier.fillMaxWidth().height(60.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(Icons.CLOSE, stringResource(R.string.close), 58.dp, 60.dp, 22.dp) { host.endStreet() }
                if (photo?.previous == true) IconButton(Icons.BACK, stringResource(R.string.photo_before), 48.dp, 60.dp) { host.stepStreet(false) }
                if (photo?.round == true && photo.heading != null) HeadingRuler({ state.bearing }, Modifier.weight(1f).height(60.dp))
                else Words(stringResource(R.string.street_view), 18.sp, Quiet, modifier = Modifier.weight(1f).padding(horizontal = 12.dp))
                if (photo?.next == true) IconButton(Icons.ON, stringResource(R.string.photo_after), 48.dp, 60.dp) { host.stepStreet(true) }
            }
        }
    }
    BackHandler { if (state.days != null) state.days = null else host.endStreet() }
}

/** The photo's day, whose it is, and the other days there are photos of its spot from. */
@Composable
private fun PhotoLine(photo: StreetPhoto, state: StreetState, host: StreetHost) = Column(Modifier.padding(top = 8.dp)) {
    Row(Modifier.fillMaxWidth().padding(start = 6.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        val other = stringResource(R.string.other_days)
        Column(Modifier.weight(1f).lineTouch { if (state.days == null) host.askDays() else state.days = null }.padding(vertical = 4.dp)) {
            Words(listOfNotNull(photo.day, other.takeIf { state.days == null }).joinToString("  ·  "), 19.sp, weight = FontWeight.SemiBold)
            Words(photo.credit, 15.sp, Quiet, lines = 2, modifier = Modifier.padding(top = 1.dp))
        }
        IconButton(Icons.PIN, stringResource(R.string.google_maps)) { host.openGoogleMaps() }
        IconButton(Icons.OUT, stringResource(R.string.open_link)) { host.openPage() }
    }
    state.days?.let { days ->
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 4.dp), Arrangement.spacedBy(8.dp)) {
            if (days.isEmpty()) Words("…", 18.sp, Quiet, modifier = Modifier.padding(vertical = 12.dp))
            for (day in days) MainButton(day, on = day == photo.day) { if (day != photo.day) host.goToDay(day) }
        }
    }
}

private fun DrawScope.drawStreet(state: StreetState, host: StreetHost) {
    val picture = state.picture ?: return
    val (look, _) = state.look to state.revision
    drawIntoCanvas {
        val canvas = it.nativeCanvas
        if (state.photo?.round != true) return@drawIntoCanvas drawFlat(canvas, state, picture)
        canvas.draw(picture, host.mesh(WHOLE_PICTURE, look))
        for ((piece, sharp) in state.pieces) canvas.draw(sharp, host.mesh(piece, look))
        val gone = state.gone
        state.leaving?.let { (before, from) ->
            before.paint.alpha = ((1 - gone) * 255).toInt()
            canvas.draw(before, host.mesh(WHOLE_PICTURE, from.copy(field = from.field / (1 + WALK_ZOOM * gone))))
        }
    }
    val corners = host.arrows(look) ?: return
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

/** [mesh]: triangles, first where they stand on the screen, then their places in the picture. */
private fun Canvas.draw(picture: StreetPicture, mesh: FloatArray?) {
    if (mesh == null || mesh.isEmpty()) return
    val half = mesh.size / 2
    // The picture's own pixels, in an array of their own: an offset into a shared one is
    // not heeded everywhere.
    val (wide, high) = picture.bitmap.width.toFloat() to picture.bitmap.height.toFloat()
    val places = FloatArray(half) { mesh[half + it] * if (it % 2 == 0) wide else high }
    drawVertices(Canvas.VertexMode.TRIANGLES, half, mesh, 0, places, 0, null, 0, null, 0, 0, picture.paint)
}

private fun drawFlat(canvas: Canvas, state: StreetState, picture: StreetPicture) {
    val (across, down) = state.fitted() ?: return
    val place = Matrix().apply {
        setScale(across / picture.bitmap.width, down / picture.bitmap.height)
        postTranslate(state.wide / 2 - state.centre.x * across, state.high / 2 - state.centre.y * down)
    }
    canvas.drawBitmap(picture.bitmap, place, FLAT)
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
