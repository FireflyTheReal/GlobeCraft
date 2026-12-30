package app.globecraft.mobile

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

/*
 * Street view's figure (Julien, 30 Dec 2026: "becomes man you can drag when selected like
 * for desktop"): it stands in the place of its quick button while a road is chosen.
 * Dragged onto the map it steps onto the blue road nearby and, let go, street view opens
 * there. A touch on it ends the choosing.
 */

/** Where the dragged figure stands (px), and whether that is a blue road. */
class StreetMan(val foot: Offset, val found: Boolean)

private val MAN_BLUE = Color(0xFF2887FF)
private val MAN_IN_BUTTON = 34.dp
private val MAN_HELD = 60.dp
/** The finger does not cover its feet: they stand this far above. */
private val OVER_FINGER = 36.dp
/** Let go this near its button, it goes back. */
private val BACK_WITHIN = 40.dp
/** The road is looked for no more often than this (ms). */
private const val LOOK_EVERY_MS = 40L

/** A standing person, [tall] px high, its feet at [foot]; the same as on the desktop. */
private fun DrawScope.figure(foot: Offset, tall: Float) {
    fun at(x: Float, y: Float) = foot + Offset(x, y) * tall
    for ((grow, colour) in listOf(0.05f to Color.White, 0f to MAN_BLUE)) {
        fun limb(from: Offset, to: Offset, width: Float) = drawLine(colour, from, to, (width + 2 * grow) * tall, StrokeCap.Round)
        limb(at(-0.08f, -0.38f), at(-0.09f, -0.06f), 0.12f)
        limb(at(0.08f, -0.38f), at(0.09f, -0.06f), 0.12f)
        limb(at(-0.2f, -0.58f), at(-0.23f, -0.34f), 0.09f)
        limb(at(0.2f, -0.58f), at(0.23f, -0.34f), 0.09f)
        limb(at(-0.1f, -0.6f), at(0.1f, -0.6f), 0.16f)
        limb(at(0f, -0.58f), at(0f, -0.4f), 0.27f)
        drawCircle(colour, (0.13f + grow) * tall, at(0f, -0.86f))
    }
}

/** In the quick button's place, to be dragged from there. */
@Composable
internal fun ManButton(quick: Quick, ui: ChromeState, host: ChromeHost) {
    val now by rememberUpdatedState(quick)
    val feel = LocalHapticFeedback.current
    var corner by remember { mutableStateOf(Offset.Zero) }
    Canvas(
        Modifier
            .size(48.dp)
            .onGloballyPositioned { corner = it.positionInRoot() }
            .semantics { contentDescription = quick.name; role = Role.Button; onClick { now.run(); true } }
            .pointerInput(Unit) {
                awaitEachGesture {
                    val down = awaitFirstDown().also { it.consume() }
                    var lifted = false
                    var asked = 0L
                    try {
                        while (true) {
                            val finger = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                            finger.consume()
                            if (!finger.pressed) {
                                val man = ui.man
                                val back = (finger.position - down.position).getDistance() < BACK_WITHIN.toPx()
                                if (!lifted) now.run() else if (man != null && !back) host.dropMan(man.foot)
                                break
                            }
                            if (!lifted && (finger.position - down.position).getDistance() > viewConfiguration.touchSlop) {
                                lifted = true
                                feel.performHapticFeedback(HapticFeedbackType.LongPress)
                            }
                            if (!lifted || finger.uptimeMillis - asked < LOOK_EVERY_MS) continue
                            asked = finger.uptimeMillis
                            val foot = corner + finger.position - Offset(0f, OVER_FINGER.toPx())
                            val road = host.roadUnder(foot)
                            if (road != null && ui.man?.found == false) feel.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            ui.man = StreetMan(road ?: foot, road != null)
                        }
                    } finally {
                        ui.man = null
                    }
                }
            },
    ) { if (ui.man == null) figure(Offset(center.x, center.y + MAN_IN_BUTTON.toPx() / 2), MAN_IN_BUTTON.toPx()) }
}

/** Over the map, under the finger. */
@Composable
internal fun HeldMan(man: StreetMan) = Canvas(Modifier.fillMaxSize()) {
    if (man.found) {
        drawCircle(MAN_BLUE.copy(alpha = 0.35f), 15.dp.toPx(), man.foot)
        drawCircle(Color.White, 15.dp.toPx(), man.foot, style = Stroke(2.5.dp.toPx()))
    }
    figure(man.foot, MAN_HELD.toPx())
}
