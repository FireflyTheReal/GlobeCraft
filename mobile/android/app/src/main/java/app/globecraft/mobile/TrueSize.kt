package app.globecraft.mobile

import android.content.Context
import android.util.DisplayMetrics
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.roundToInt

/*
 * The screen as a window (Julien, 25 Dec 2026: "your phone size is... hold the phone ~x
 * meters from face for seamless screen to sky"): held as far from the eyes as a radian is
 * wide on it, what it shows is as large as the sky or the mountains behind it.
 */

/** A phone is held this far from the eyes at ease, cm: the 1:1 button zooms for it. */
const val EYE_CM = 40f
/** Nearer than this no eye sees sharply, further than that no arm reaches. */
private val HELD_CM = 20f..90f
/** This near to [EYE_CM] it counts as 1:1. */
private const val SAME = 0.03f
private const val ZOOM_MS = 500
private const val CM_PER_INCH = 2.54f

/** Px an inch of the real screen. */
fun inchPx(metrics: DisplayMetrics): Float {
    val told = (metrics.xdpi + metrics.ydpi) / 2
    // Some phones tell nonsense: then what the system draws by.
    return if (told / metrics.densityDpi in 0.6f..1.6f) told else metrics.densityDpi.toFloat()
}

/** How far from the eyes the picture is in its true size, a radian being [focal] px: cm. */
fun trueSizeCm(focal: Float, inch: Float) = focal / inch * CM_PER_INCH

/** The screen from corner to corner, inches. */
private fun screenInches(context: Context, inch: Float): Float {
    val bounds = (context.getSystemService(Context.WINDOW_SERVICE) as android.view.WindowManager).maximumWindowMetrics.bounds
    return hypot(bounds.width().toFloat(), bounds.height().toFloat()) / inch
}

/** "6.7″ screen: held 40 cm from your eyes …", while an arm can hold it so. */
@Composable
fun TrueSizeLine(focal: Float) {
    val context = LocalContext.current
    val inch = remember { inchPx(context.resources.displayMetrics) }
    val far = trueSizeCm(focal, inch)
    if (far !in HELD_CM) return
    val wide = remember { screenInches(context, inch) }
    Words(
        stringResource(R.string.true_size_hold, "%.1f".format(wide), far.roundToInt()),
        16.sp, Amber, FontWeight.Medium, lines = 3, shadow = OnMap, modifier = Modifier.padding(top = 2.dp),
    )
}

/** Zooms so that the picture is in its true size at arm's length, and back. [focal] is at zoom 1. */
@Composable
fun TrueSizeButton(focal: Float, zoom: () -> Float, within: ClosedFloatingPointRange<Float>, set: (Float) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val inch = remember { inchPx(context.resources.displayMetrics) }
    if (focal <= 0) return
    val right = (EYE_CM / trueSizeCm(focal, inch)).coerceIn(within)
    val on = abs(zoom() / right - 1) < SAME
    QuickButton(Quick("true_size", stringResource(R.string.true_size), QuickIcon(Icons.ONE_TO_ONE), on, mode = true) {
        scope.launch { animate(zoom(), if (on) 1f else right, animationSpec = tween(ZOOM_MS)) { value, _ -> set(value) } }
    }) {}
}
