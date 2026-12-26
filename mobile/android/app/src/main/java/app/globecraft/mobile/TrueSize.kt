package app.globecraft.mobile

import android.content.Context
import android.util.DisplayMetrics
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.atan
import kotlin.math.exp
import kotlin.math.hypot
import kotlin.math.ln
import kotlin.math.roundToInt

/*
 * The screen as a window (Julien, 25 Dec 2026: "your phone size is... hold the phone ~x
 * meters from face for seamless screen to sky"): held as far from the eyes as a radian is
 * wide on it, what it shows is as large as the sky or the mountains behind it.
 */

/** How far from the eyes the phone is held, cm: chosen by the user, kept for the next time. */
object EyeDistance {
    val WITHIN = 20f..100f
    private const val AT_FIRST = 40f
    private const val KEY = "eye_cm"
    private var read = false
    private var kept by mutableFloatStateOf(AT_FIRST)
    /** The picture goes to a size by itself, or went to this one: the distance stays as it was chosen. */
    var gliding = false
    var leftAt = 0f

    fun of(context: Context): Float {
        if (!read) {
            read = true
            kept = settings(context).getFloat(KEY, AT_FIRST).coerceIn(WITHIN)
        }
        return kept
    }

    fun set(context: Context, cm: Float) {
        kept = cm.coerceIn(WITHIN)
        settings(context).edit().putFloat(KEY, kept).apply()
    }

    private fun settings(context: Context) = (context.applicationContext as android.app.Application).getSharedPreferences("size", Context.MODE_PRIVATE)
}

/** This near to it, it counts as 1:1. */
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

/** What is looked at through the screen, as the 1:1 panel works on it: [focal] is at zoom 1, [high] the screen's height, px. */
class Window(val focal: Float, val high: Float, val within: ClosedFloatingPointRange<Float>, val zoom: () -> Float, val set: (Float) -> Unit) {
    /** How many times larger than in reality it looks from [cm] away. */
    fun larger(cm: Float, inch: Float) = trueSizeCm(focal * zoom(), inch) / cm
    fun zoomFor(larger: Float, cm: Float, inch: Float) = (larger * cm / trueSizeCm(focal, inch)).coerceIn(within)
    /** From top to bottom it shows so many degrees. */
    fun field(zoom: Float) = Math.toDegrees(2 * atan(high / 2 / (focal * zoom)).toDouble()).toFloat()
}

@Composable
private fun inch(): Float {
    val context = LocalContext.current
    return remember { inchPx(context.resources.displayMetrics) }
}

/** "6.7″ screen: hold it 40 cm from your eyes …", while the picture is 1:1 at the distance chosen. */
@Composable
fun TrueSizeLine(window: Window) {
    val context = LocalContext.current
    val inch = inch()
    val cm = EyeDistance.of(context)
    if (window.focal <= 0 || abs(window.larger(cm, inch) - 1) > SAME) return
    val wide = remember { screenInches(context, inch) }
    Words(
        stringResource(R.string.true_size_hold, "%.1f".format(wide), cm.roundToInt()),
        16.sp, Amber, FontWeight.Medium, lines = 3, shadow = OnMap, modifier = Modifier.padding(top = 2.dp),
    )
}

/** Opens and shuts the panel; opened, the picture goes to 1:1. */
@Composable
fun TrueSizeButton(window: Window, open: Boolean, change: (Boolean) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val inch = inch()
    if (window.focal <= 0) return
    QuickButton(Quick("true_size", stringResource(R.string.true_size), QuickIcon(Icons.ONE_TO_ONE), open, mode = true) {
        change(!open)
        if (!open) scope.launch { window.glide(window.zoomFor(1f, EyeDistance.of(context), inch)) }
    }) {}
}

private suspend fun Window.glide(to: Float) = try {
    EyeDistance.gliding = true
    EyeDistance.leftAt = to
    animate(ln(zoom()), ln(to), animationSpec = tween(ZOOM_MS)) { value, _ -> set(exp(value)) }
} finally {
    EyeDistance.gliding = false
}

/**
 * Distance and field of view are one (Julien, 25 and 26 Dec 2026: "There should be more
 * than 1:1 by changing fov and distance", "not yet strictly connecting distance and fov
 * sliders"): whichever is moved, by a slider or two fingers, takes the other along, so
 * that the picture stays as large as what is behind it. Beyond the distances a phone is
 * held at, it tells how much larger or smaller it looks.
 */
@Composable
fun TrueSizePanel(window: Window) = Column(Modifier.padding(start = 20.dp, end = 20.dp, top = 8.dp)) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val inch = inch()
    val cm = EyeDistance.of(context)
    val larger = window.larger(cm, inch)
    val same = abs(larger - 1) <= SAME
    val latest by rememberUpdatedState(window)
    LaunchedEffect(Unit) {
        snapshotFlow { latest.zoom() }.collect {
            if (!EyeDistance.gliding && abs(it / EyeDistance.leftAt.coerceAtLeast(0.01f) - 1) > 1e-3f) EyeDistance.set(context, trueSizeCm(latest.focal * it, inch))
        }
    }
    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
        for ((words, on, to) in listOf(
            Triple(stringResource(R.string.size_true), same, window.zoomFor(1f, cm, inch)),
            Triple(stringResource(R.string.size_overview), abs(window.zoom() - 1) < 0.01f, 1f),
        )) Box(Modifier.heightIn(min = 48.dp).lineTouch { scope.launch { window.glide(to) } }, contentAlignment = Alignment.Center) {
            Words(words, 18.sp, if (on) Amber else Light, if (on) FontWeight.SemiBold else FontWeight.Normal)
        }
    }
    val distance = stringResource(R.string.eye_distance)
    Told(distance, stringResource(R.string.size_cm, cm.roundToInt()))
    ThinSlider(cm, EyeDistance.WITHIN, modifier = Modifier.semantics { contentDescription = distance }) {
        EyeDistance.set(context, it)
        window.set(window.zoomFor(1f, it, inch))
    }
    val sizes = if (same) "1:1" else stringResource(R.string.size_times, figure(larger))
    val field = stringResource(R.string.field_of_view)
    Told(field, "${figure(window.field(window.zoom()))}° · $sizes")
    // Even steps of the knob are even steps of size; to the right it sees more.
    val (near, wide) = ln(window.within.endInclusive) to ln(window.within.start)
    ThinSlider((near - ln(window.zoom())) / (near - wide), modifier = Modifier.semantics { contentDescription = field }) {
        window.set(exp(near + (wide - near) * it).coerceIn(window.within))
    }
    val smooth = stringResource(R.string.follow_smooth)
    Told(smooth, percent(Smoothness.of(context)))
    ThinSlider(Smoothness.of(context), modifier = Modifier.semantics { contentDescription = smooth }) { Smoothness.set(context, it) }
}

fun percent(share: Float) = "${(share * 100).roundToInt()} %"

/** A setting's name and its value at the other end. */
@Composable
private fun Told(name: String, value: String) = Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
    Words(name, 16.sp, Quiet)
    Words(value, 16.sp, weight = FontWeight.Medium)
}

/** 21, 4.2, 0.35. */
private fun figure(value: Float) = if (value >= 10) "%.0f".format(value) else if (value >= 1) "%.1f".format(value) else "%.2f".format(value)
