package app.globecraft.mobile

import android.graphics.Canvas
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect as ComposeRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

/*
 * Street view in a cardboard viewer: the phone lies in it, each eye has its half of the
 * screen, and the head's turns are the phone's. Looked at for a moment, a mark on the
 * street leads on there; the viewer's button, a touch on the screen, goes straight ahead.
 */

/** A way on as the eyes see it: where it leads, and how far it is from the middle of the view (degrees). */
class EyeMark(val bearing: Double, val off: Double, val left: Offset, val right: Offset)

/** A lens is this far from the middle, and shows this far around it on the screen (as in `eyes.rs`). */
private const val LENS_ASIDE_MM = 32f
private const val LENS_SHOWS_MM = 35.5f
/** Looked at this near for so long, a mark is meant. */
private const val MEANT_WITHIN_DEG = 7.0
private const val MEANT_AFTER_MS = 1_600f
private const val LOOK_EVERY_MS = 50L
private val MARK = Color(0xE6FFFFFF)
/** Around an ordinary photo. */
private val DUSK = Color(0xFF18222C)
private val MARK_FILLS = Color(0xFF2887FF)

@Composable
fun EyesScreen(state: StreetState, host: StreetHost) = Box(Modifier.fillMaxSize().background(Color.Black)) {
    LaunchedEffect(state.picture) {
        state.leaving = null
        state.gone = 1f
        state.meant = 0f
        while (true) {
            delay(LOOK_EVERY_MS)
            val meant = host.eyeMarks().minByOrNull { it.off }?.takeIf { it.off <= MEANT_WITHIN_DEG }
            state.meant = if (meant == null || state.busy) 0f else state.meant + LOOK_EVERY_MS / MEANT_AFTER_MS
            if (meant != null && state.meant >= 1f) { state.meant = 0f; host.goAhead(meant.bearing) }
        }
    }
    Canvas(
        Modifier
            .fillMaxSize()
            .onSizeChanged { state.wide = it.width.toFloat(); state.high = it.height.toFloat() }
            .pointerInput(Unit) { detectTapGestures { host.goAhead(null) } },
    ) {
        val (_, _) = state.look to state.revision
        val marks = host.eyeMarks()
        for (right in listOf(false, true)) {
            val from = if (right) size.width / 2 else 0f
            clipRect(from, 0f, from + size.width / 2, size.height) {
                val lens = Offset(center.x + (if (right) 1 else -1) * minOf(LENS_ASIDE_MM * host.perMm, size.width / 4), center.y)
                clipPath(Path().apply { addOval(ComposeRect(lens, LENS_SHOWS_MM * host.perMm)) }) {
                    drawRect(DUSK)
                    eye(state, host, marks, right)
                }
            }
        }
        // Where the phone's middle belongs in the viewer.
        drawLine(MARK.copy(alpha = 0.4f), Offset(center.x, size.height * 0.92f), Offset(center.x, size.height), 2.dp.toPx())
    }
    Box(Modifier.align(Alignment.TopCenter).padding(top = 6.dp)) { IconButton(Icons.CLOSE, stringResource(R.string.close)) { host.viewer(false) } }
    BackHandler { host.viewer(false) }
}

private fun DrawScope.eye(state: StreetState, host: StreetHost, marks: List<EyeMark>, right: Boolean) {
    val picture = state.picture ?: return
    drawIntoCanvas {
        val canvas: Canvas = it.nativeCanvas
        canvas.draw(picture, host.eye(WHOLE_PICTURE, right))
        for ((piece, sharp) in state.pieces) canvas.draw(sharp, host.eye(piece, right))
    }
    val nearest = marks.minByOrNull { it.off }
    for (mark in marks) {
        val at = if (right) mark.right else mark.left
        val radius = 11.dp.toPx()
        drawCircle(Color.Black.copy(alpha = 0.35f), radius + 2.dp.toPx(), at)
        drawCircle(MARK, radius, at, style = Stroke(3.dp.toPx()))
        drawCircle(MARK, 3.dp.toPx(), at)
        if (mark === nearest && state.meant > 0) {
            drawArc(MARK_FILLS, -90f, 360 * state.meant.coerceAtMost(1f), false, at - Offset(radius, radius), Size(2 * radius, 2 * radius), style = Stroke(4.dp.toPx(), cap = StrokeCap.Round))
        }
    }
}
