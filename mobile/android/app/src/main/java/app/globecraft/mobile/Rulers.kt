package app.globecraft.mobile

import android.view.HapticFeedbackConstants
import androidx.compose.animation.core.animate
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.FlingBehavior
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.ScrollScope
import androidx.compose.foundation.gestures.ScrollableDefaults
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.rememberScrollableState
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import java.time.Instant
import java.time.ZoneId
import kotlin.math.abs
import kotlin.math.asin
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.ln
import kotlin.math.log10
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin

/** How far the time slides either way, seconds (a year, as the globe allows). */
const val MOST_OFFSET = 365 * 86_400.0

private const val HOUR = 3_600.0
/** An hour of the day's ruler, and of a trip's by its length. */
private val DAY_HOUR = 34.dp
private val VOYAGE_HOUR = 12.dp
private val FLIGHT_HOUR = 130.dp
private const val SHORT_TRIP_HOURS = 30.0
/** Let go this near to now, the ruler comes to rest on it. */
private val SNAP = 10.dp

private val Night = Color(0xFF2C4256)
private val Dusk = Color(0xFFD9925B)
private val Day = Color(0xFF8DB7DA)
private val Estimated = Color(0xFFC3D0D4)

/** A trip is shorter than a day and a bit: a flight, or a ferry. */
private fun Trip.short() = end - start < SHORT_TRIP_HOURS * HOUR

/** The time now, renewed as each minute begins. */
@Composable
private fun rememberNow(): Double {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(Unit) { while (true) { delay(60_000 - System.currentTimeMillis() % 60_000); now = System.currentTimeMillis() } }
    return now / 1000.0
}

/** Glides as the system's lists do ([share] of the finger's speed), then does [settle]. */
@Composable
private fun rememberGlide(share: Float = 1f, settle: suspend ScrollScope.() -> Unit = {}): FlingBehavior {
    val glide = ScrollableDefaults.flingBehavior()
    val after by rememberUpdatedState(settle)
    return remember(glide, share) {
        object : FlingBehavior {
            override suspend fun ScrollScope.performFling(initialVelocity: Float): Float {
                val left = with(glide) { performFling(initialVelocity * share) }
                after()
                return left
            }
        }
    }
}

/**
 * The ruler of time. Dragged sideways it changes the time shown and glides on; its
 * band is the day's light, or a trip in its colours. A tap opens the day's tray.
 */
@Composable
fun TimeRuler(ui: ChromeState, host: ChromeHost, modifier: Modifier, lat: Double = ui.lat, lon: Double = ui.lon) {
    val now = rememberNow()
    val trip = ui.trip
    val measurer = rememberTextMeasurer()
    val view = LocalView.current
    val density = LocalDensity.current
    val hourPx = with(density) { (if (trip == null) DAY_HOUR else if (trip.short()) FLIGHT_HOUR else VOYAGE_HOUR).toPx() }
    val snapPx = with(density) { SNAP.toPx() }
    val low = trip?.let { it.start - now } ?: -MOST_OFFSET
    val high = trip?.let { it.end - now } ?: MOST_OFFSET
    val slide = rememberScrollableState { delta ->
        val before = ui.offset
        val to = (before - delta / hourPx * HOUR).coerceIn(low, high)
        host.setOffset(to, sliding = true)
        if (before * to < 0) view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
        // What the ends hold back stops the glide.
        ((before - to) / HOUR * hourPx).toFloat()
    }
    val glide = rememberGlide {
        val away = ui.offset / HOUR * hourPx
        if (away != 0.0 && abs(away) < snapPx) {
            animate(away.toFloat(), 0f) { value, _ -> host.setOffset(value / hourPx * HOUR, sliding = true) }
            view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
        }
        host.setOffset(ui.offset, sliding = false)
    }
    val label = stringResource(R.string.tab_time)
    val nowSays = stringResource(R.string.timeline_now)
    Canvas(
        modifier
            .height(60.dp)
            .semantics { contentDescription = label; stateDescription = clock(now + ui.offset) }
            .pointerInput(Unit) { detectTapGestures { ui.tray = if (ui.tray == Tray.TIME) Tray.NONE else Tray.TIME } }
            .scrollable(slide, Orientation.Horizontal, flingBehavior = glide)
            .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen },
    ) {
        val at = now + ui.offset
        val middle = size.width / 2
        fun x(unix: Double) = middle + ((unix - at) / HOUR * hourPx).toFloat()
        fun band(from: Double, to: Double, colour: Color) {
            val left = x(from).coerceIn(-20f, size.width + 20f)
            val right = x(to).coerceIn(-20f, size.width + 20f)
            if (right > left) drawRect(colour, Offset(left, 11.dp.toPx()), Size(right - left + 0.5f, 5.dp.toPx()))
        }
        val zone = ZoneId.systemDefault()
        val first = at - middle / hourPx * HOUR
        val last = at + middle / hourPx * HOUR
        val sun = ui.sun
        if (trip == null && ui.away != null && sun == null) {
            // No place with days: the solar system, or a small world in its true shape.
            band(first, last, Night)
        } else if (trip == null) {
            // The light at the place, where the globe is looked at, by the Sun over its world.
            var from = floor(first / LIGHT_STEP) * LIGHT_STEP
            while (from < last) {
                val at = from + LIGHT_STEP / 2
                band(from, from + LIGHT_STEP, light(sun?.height(at, lat, lon) ?: sunHeight(at, lat, lon)))
                from += LIGHT_STEP
            }
        } else {
            val dash = 6.dp.toPx() / hourPx * HOUR
            for (band in trip.bands) {
                if (band.to < first || band.from > last) continue
                if (band.colour != null) band(band.from, band.to, Color(band.colour))
                else {
                    var dashAt = maxOf(band.from, band.from + floor((first - band.from) / (dash * 1.6)) * dash * 1.6)
                    while (dashAt < minOf(band.to, last)) {
                        band(dashAt, minOf(dashAt + dash, band.to), Estimated)
                        dashAt += dash * 1.6
                    }
                }
            }
        }
        val mark = if (trip != null) Amber else Light
        val away = abs(ui.offset) >= 60
        val says = if (trip != null && !away) nowSays else clock(at)
        val clock = measurer.measure(says, words(19.sp, mark, FontWeight.SemiBold))
        ticks(measurer, trip, zone, first, last, ::x, middle, clock.size.width / 2 + 8.dp.toPx())
        if (away) {
            // Where now is.
            val centre = Offset(x(now), 13.5.dp.toPx())
            drawCircle(Ink, 5.dp.toPx(), centre)
            drawCircle(Light, 3.8.dp.toPx(), centre, style = Stroke(2.5.dp.toPx()))
        }
        val wide = 3.dp.toPx()
        drawRoundRect(mark, Offset(middle - wide / 2, 6.dp.toPx()), Size(wide, 18.dp.toPx()), CornerRadius(wide))
        drawText(clock, topLeft = Offset(middle - clock.size.width / 2, 41.dp.toPx() - clock.size.height / 2))
        // The ends melt away.
        val fade = 34.dp.toPx() / size.width
        drawRect(
            Brush.horizontalGradient(0f to Color.Transparent, fade to Color.Black, 1 - fade to Color.Black, 1f to Color.Transparent),
            blendMode = BlendMode.DstIn,
        )
    }
}

/** The daylight band's steps, seconds. */
private const val LIGHT_STEP = 600.0
/** The sun this many degrees over or under the horizon is dusk or dawn. */
private const val TWILIGHT_DEG = 6.0

/** Night, twilight or day, by the sun's height in degrees. */
private fun light(height: Double) = if (height > TWILIGHT_DEG) Day else if (height > -TWILIGHT_DEG) Dusk else Night

/** The sun's height at a place on the Earth at [unix], degrees. */
private fun sunHeight(unix: Double, lat: Double, lon: Double): Double {
    // The Astronomical Almanac's short formula, good to a hundredth of a degree.
    val days = unix / 86_400 - 10_957.5
    val anomaly = Math.toRadians(357.528 + 0.9856003 * days)
    val along = Math.toRadians(280.460 + 0.9856474 * days + 1.915 * sin(anomaly) + 0.020 * sin(2 * anomaly))
    val tilt = Math.toRadians(23.439)
    val declination = asin(sin(tilt) * sin(along))
    val ascension = atan2(cos(tilt) * sin(along), cos(along))
    val sidereal = Math.toRadians(280.46062 + 360.98564737 * days + lon)
    val north = Math.toRadians(lat)
    return Math.toDegrees(asin(sin(north) * sin(declination) + cos(north) * cos(declination) * cos(sidereal - ascension)))
}

private fun DrawScope.ticks(
    measurer: TextMeasurer, trip: Trip?, zone: ZoneId, first: Double, last: Double,
    x: (Double) -> Float, middle: Float, clear: Float,
) {
    val every = if (trip == null) HOUR else if (trip.short()) HOUR / 4 else 3 * HOUR
    val named = if (trip == null) HOUR else if (trip.short()) HOUR / 2 else 6 * HOUR
    val shift = zone.rules.getOffset(Instant.ofEpochSecond(first.toLong())).totalSeconds
    val style = words(14.sp, Quiet)
    var local = floor((first + shift) / every) * every
    while (local - shift < last + every) {
        val at = x(local - shift)
        val name = abs(local % named) < 1
        drawLine(Faint, Offset(at, 20.dp.toPx()), Offset(at, (if (name) 28 else 26).dp.toPx()), 1.5.dp.toPx())
        if (name) {
            val hour = Math.floorMod((local / HOUR).toLong(), 24L)
            val minute = Math.floorMod((local / 60).toLong(), 60L)
            val text = measurer.measure(if (trip == null) "$hour" else "%d:%02d".format(hour, minute), style)
            if (abs(at - middle) > clear + text.size.width / 2) {
                drawText(text, topLeft = Offset(at - text.size.width / 2, 42.dp.toPx() - text.size.height / 2))
            }
        }
        local += every
    }
}

fun clock(unix: Double): String {
    val at = Instant.ofEpochSecond(unix.toLong()).atZone(ZoneId.systemDefault())
    return "%02d:%02d".format(at.hour, at.minute)
}

/** The whole scale is short, a throw at full speed ran from one end to the other. */
private const val HEIGHT_GLIDE = 0.5f
/** The height scale's ends, km: past the camera's own reach either way. */
private const val HIGHEST_KM = 30_000.0
private const val LOWEST_KM = 0.05
/** The camera's own reach: Saturn is seen with its rings from there. */
private const val FARTHEST_KM = 50_000.0
private fun markText(km: Double) = when {
    km < 0.05 -> "${(km * 1000).roundToInt()} m"
    km < 1 -> "%.1f".format(km)
    else -> "%,d".format(km.roundToInt())
}
/** The powers of ten between two heights, the highest first. */
private fun marks(lowest: Double, highest: Double) =
    generateSequence(10.0.pow(floor(log10(highest * 1.001)))) { it / 10 }.takeWhile { it > lowest }.toList()

fun heightText(km: Double): String = when {
    km >= 1_000 -> "%,d km".format((km / 10).roundToInt() * 10)
    km >= 10 -> "${km.roundToInt()} km"
    km >= 1 -> "%.1f km".format(km)
    else -> "${(km * 1000).roundToInt()} m"
}

/**
 * The height over the ground, down the right edge: dragged down it comes closer, and
 * glides on when let go. Straight on the map, its flag telling the height.
 */
@Composable
fun HeightBar(ui: ChromeState, host: ChromeHost, tall: Dp, modifier: Modifier) {
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    val pad = 20.dp
    // Another world is drawn as large as the Earth, its heights are its own.
    val scale = ui.away?.scale ?: 1.0
    val (lowest, highest) = LOWEST_KM * scale to (if (ui.away == null) HIGHEST_KM else FARTHEST_KM) * scale
    val marks = remember(scale) { marks(lowest, highest) }
    val perPx = with(density) { ln(highest / lowest) / (tall - pad * 2).toPx() }
    val slide = rememberScrollableState { delta ->
        val before = ui.height
        host.setHeight((before * exp(-delta * perPx)).coerceIn(lowest, highest))
        // Held back by the camera's limits: the glide stops there.
        (ln(before / ui.height) / perPx).toFloat()
    }
    val label = stringResource(R.string.height_scale)
    Canvas(
        modifier
            .size(76.dp, tall)
            .semantics { contentDescription = label; stateDescription = heightText(ui.height) }
            .scrollable(slide, Orientation.Vertical, flingBehavior = rememberGlide(HEIGHT_GLIDE)),
    ) {
        val (top, bottom) = pad.toPx() to size.height - pad.toPx()
        fun y(km: Double) = (top + ln(highest / km) / perPx).toFloat().coerceIn(top, bottom)
        val flag = y(ui.height)
        val edge = size.width - 0.75.dp.toPx()
        // One path for the edge and all its marks: the shade under them is one, too.
        val line = Path().apply { moveTo(edge, top); lineTo(edge, bottom) }
        fun mark(km: Double, long: Dp) {
            if (km > highest) return
            line.moveTo(size.width - long.toPx(), y(km))
            line.lineTo(edge, y(km))
        }
        for (km in marks) {
            mark(km, 14.dp)
            mark(km * 2, 7.dp)
            mark(km * 5, 7.dp)
        }
        drawPath(line, ShadeOnMap.copy(alpha = 0.35f), style = Stroke(3.5.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
        drawPath(line, Light.copy(alpha = 0.9f), style = Stroke(1.5.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
        for (km in marks) {
            if (abs(y(km) - flag) < 28.dp.toPx()) continue
            val text = measurer.measure(markText(km), words(14.sp, weight = FontWeight.Medium, shadow = OnMap))
            drawText(text, topLeft = Offset(size.width - 22.dp.toPx() - text.size.width, y(km) - text.size.height / 2))
        }
        val text = measurer.measure(heightText(ui.height), words(16.sp, Ink, FontWeight.SemiBold))
        val (wide, high) = text.size.width + 24.dp.toPx() to 34.dp.toPx()
        drawRoundRect(Light, Offset(size.width - wide, flag - high / 2), Size(wide + 20.dp.toPx(), high), CornerRadius(12.dp.toPx()))
        drawText(text, topLeft = Offset(size.width - wide + 12.dp.toPx(), flag - text.size.height / 2))
    }
}

/** The measured line's heights; a finger along them moves a dot on the globe. */
@Composable
fun ProfileRuler(ui: ChromeState, host: ChromeHost, modifier: Modifier) {
    val heights = ui.measured?.heights ?: emptyList()
    val label = stringResource(R.string.height_profile)
    Canvas(
        modifier
            .height(60.dp)
            .semantics { contentDescription = label; stateDescription = ui.profileHeight ?: "" }
            .pointerInput(Unit) {
                val pad = PROFILE_PAD.toPx()
                fun mark(x: Float) = host.markProfile(((x - pad) / (size.width - 2 * pad)).coerceIn(0f, 1f))
                awaitEachGesture {
                    val down = awaitFirstDown()
                    mark(down.position.x)
                    while (true) {
                        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        if (!change.pressed) break
                        mark(change.position.x)
                        change.consume()
                    }
                }
            },
    ) {
        val pad = PROFILE_PAD.toPx()
        val floor = size.height
        val known = heights.filterNotNull()
        if (known.size < 2) {
            drawLine(Faint, Offset(pad, 48.dp.toPx()), Offset(size.width - pad, 48.dp.toPx()), 2.dp.toPx())
            return@Canvas
        }
        val (low, high) = known.min() to known.max()
        val span = maxOf(high - low, FLATTEST_M)
        fun y(metres: Float) = 50.dp.toPx() - (metres - low) / span * 36.dp.toPx()
        fun x(n: Int) = pad + (size.width - 2 * pad) * n / (heights.size - 1)
        val line = Path()
        var started = false
        heights.forEachIndexed { n, metres ->
            if (metres == null) return@forEachIndexed
            if (started) line.lineTo(x(n), y(metres)) else line.moveTo(x(n), y(metres))
            started = true
        }
        val area = Path().apply { addPath(line); lineTo(size.width - pad, floor); lineTo(pad, floor); close() }
        drawPath(area, Color(0xFF29404D))
        drawPath(line, Light, style = Stroke(2.dp.toPx(), join = StrokeJoin.Round))
        val at = pad + (size.width - 2 * pad) * ui.profileAt
        drawLine(Amber, Offset(at, 6.dp.toPx()), Offset(at, floor), 2.dp.toPx())
        heights[((heights.size - 1) * ui.profileAt).roundToInt()]?.let { drawCircle(Amber, 5.dp.toPx(), Offset(at, y(it))) }
    }
}

private val PROFILE_PAD = 8.dp
/** A flatter line than this many metres is not stretched to the full height. */
private const val FLATTEST_M = 20f
