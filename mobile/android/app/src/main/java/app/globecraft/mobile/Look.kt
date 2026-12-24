package app.globecraft.mobile

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/*
 * The phone's look (Julien picked direction E on 23 Dec 2026): dark ink, light text, no
 * shadows or glass; colour belongs to the map, and amber to the one thing picked.
 */
val Ink = Color(0xFF12212B)
val Edge = Color(0xFF33464F)
val Hair = Color(0xFF263842)
val Light = Color(0xFFF1F5F4)
val Quiet = Color(0xFFA9BAC1)
val Faint = Color(0xFF7F949D)
val Amber = Color(0xFFFFBE3C)

val Barlow = FontFamily(
    Font(R.font.barlow_regular, FontWeight.Normal),
    Font(R.font.barlow_medium, FontWeight.Medium),
    Font(R.font.barlow_semibold, FontWeight.SemiBold),
)

/** Text straight on the map: a dark halo keeps it readable over snow and at night. */
val OnMap = Shadow(Color(0xFF0A1118), Offset.Zero, blurRadius = 8f)

fun words(
    size: TextUnit,
    color: Color = Light,
    weight: FontWeight = FontWeight.Normal,
    shadow: Shadow? = null,
) = TextStyle(
    fontFamily = Barlow, fontSize = size, color = color, fontWeight = weight, shadow = shadow,
    // Figures of one width: a sliding time or height does not jitter.
    fontFeatureSettings = "tnum",
)

@Composable
fun Words(
    text: String,
    size: TextUnit = 17.sp,
    color: Color = Light,
    weight: FontWeight = FontWeight.Normal,
    lines: Int = 1,
    shadow: Shadow? = null,
    modifier: Modifier = Modifier,
) = BasicText(text, modifier, words(size, color, weight, shadow), overflow = TextOverflow.Ellipsis, maxLines = lines)

/** Material's ripple and slider in these colours. */
@Composable
fun GlobeCraftTheme(content: @Composable () -> Unit) = MaterialTheme(
    colorScheme = darkColorScheme(
        primary = Light, onPrimary = Ink, surface = Ink, onSurface = Light,
        surfaceVariant = Hair, secondaryContainer = Hair,
    ),
    content = content,
)

/** Icons as lines on a 24 by 24 square, as SVG path data. */
object Icons {
    const val SEARCH = "M10.5 4a6.5 6.5 0 1 0 .1 0zM15.300 15.300 20.500 20.500"
    const val LAYERS = "m12 3.500 8.500 4.750L12 13 3.500 8.250zM3.500 12 12 16.750 20.500 12M3.500 15.750 12 20.500l8.500-4.750"
    const val CLOSE = "M6 6l12 12M18 6 6 18"
    const val ADD = "M12 5v14M5 12h14"
    const val BACK = "m15 5-7 7 7 7"
    const val ON = "m9 5 7 7-7 7"
    const val UP = "m6 15 6-6 6 6"
    const val LOCATE = "M12 6a6 6 0 1 0 .1 0zM12 2v4M12 18v4M2 12h4M18 12h4"
    const val UNDO = "M4 9h10a5.500 5.500 0 0 1 0 11H9M8 5 4 9l4 4"
    const val PIN = "M12 21c-4-5-6.500-8-6.500-11.500a6.500 6.500 0 0 1 13 0C18.500 13 16 16 12 21zM12 7.300a2.200 2.200 0 1 0 .1 0z"
    const val RULER = "M3 15 15 3l6 6L9 21zM7 11l2.500 2.500M10.500 7.500l2 2M14 4l2.500 2.500"
    const val DOWN = "M12 4v11M7 11l5 5 5-5M5 20h14"
    const val LOOK = "M12 3a9 9 0 1 0 .1 0zM15.500 8.500l-2 5-5 2 2-5z"
    const val ORBIT = "M12 9a3 3 0 1 0 .1 0zM4 17C1 12 14 2 19 6s-9 15-15 11z"
    const val FILE = "M6 3h8l4 4v14H6zM14 3v4h4"
    const val SHARE = "M12 15V4M8 7.500 12 3.500l4 4M5 13v7h14v-7"
    const val SETTINGS = "M4 7h9M17 7h3M4 17h3M11 17h9M15 4.500a2.500 2.500 0 1 0 .1 0zM9 14.500a2.500 2.500 0 1 0 .1 0z"
    const val MARK = "M7 3h10v18l-5-4-5 4z"
    const val EYE = "M2.500 12C6 6 18 6 21.500 12 18 18 6 18 2.500 12zM12 9.500a2.500 2.500 0 1 0 .1 0z"
    const val NEAR = "M12 5v14M5 12h14"
}

private fun path(data: String) = PathParser().parsePathString(data).toPath()

@Composable
fun LineIcon(data: String, size: Dp = 24.dp, color: Color = Light, modifier: Modifier = Modifier) {
    val shape = remember(data) { path(data) }
    Canvas(modifier.size(size)) {
        scale(this.size.width / 24f, pivot = Offset.Zero) {
            drawPath(shape, color, style = Stroke(1.8f, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }
}

/** An icon straight on the map: dark under its light lines. */
@Composable
fun MapIcon(data: String, modifier: Modifier = Modifier) {
    val shape = remember(data) { path(data) }
    Canvas(modifier.size(24.dp)) {
        scale(size.width / 24f, pivot = Offset.Zero) {
            for ((color, width) in listOf(Color(0x8C0A1118) to 4.6f, Light to 1.8f)) {
                drawPath(shape, color, style = Stroke(width, cap = StrokeCap.Round, join = StrokeJoin.Round))
            }
        }
    }
}

/** A layer's symbol on its tile. */
@Composable
fun SymbolTile(symbol: Symbol, on: Boolean) {
    val fill = remember(symbol) { symbol.fill.takeIf { it.isNotEmpty() }?.let(::path) }
    val line = remember(symbol) { symbol.line.takeIf { it.isNotEmpty() }?.let(::path) }
    Canvas(Modifier.size(42.dp, 30.dp)) {
        scale(size.width / 76f, pivot = Offset.Zero) {
            val corner = CornerRadius(14f)
            val (at, within) = Offset(1f, 1f) to Size(74f, 52f)
            if (on) drawRoundRect(Color(symbol.ground), at, within, corner)
            else drawRoundRect(Faint, at, within, corner, style = Stroke(2f))
            fill?.let { drawPath(it, if (on) Color(symbol.ink) else Faint) }
            line?.let {
                drawPath(it, if (on) Color(symbol.stroke) else Faint, style = Stroke(3f, cap = StrokeCap.Round, join = StrokeJoin.Round))
            }
        }
    }
}

@Composable
fun IconButton(icon: String, label: String, width: Dp = 48.dp, height: Dp = 48.dp, size: Dp = 24.dp, action: () -> Unit) = Box(
    contentAlignment = Alignment.Center,
    modifier = Modifier
        .size(width, height)
        .clickable(onClickLabel = label, role = Role.Button, onClick = action)
        .semantics { contentDescription = label },
) { LineIcon(icon, size) }

/** The one thing to do with what is picked: light and round, dark once it is on. */
@Composable
fun MainButton(text: String, on: Boolean = false, action: () -> Unit) = Box(
    contentAlignment = Alignment.Center,
    modifier = Modifier
        // 48 to touch, 40 to see.
        .heightIn(min = 48.dp)
        .clickable(remember { MutableInteractionSource() }, indication = null, role = Role.Button, onClick = action)
        .padding(vertical = 4.dp)
        .clip(CircleShape)
        .background(if (on) Ink else Light)
        .border(1.dp, Light, CircleShape)
        .padding(horizontal = 16.dp, vertical = 9.dp),
) { Words(text, 16.sp, if (on) Light else Ink, FontWeight.SemiBold) }

/** A line of a tray to touch. */
@Composable
fun LineButton(text: String, icon: String? = null, trailing: String? = null, modifier: Modifier = Modifier, action: () -> Unit) = Row(
    verticalAlignment = Alignment.CenterVertically,
    horizontalArrangement = Arrangement.spacedBy(12.dp),
    modifier = modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Button, onClick = action),
) {
    icon?.let { LineIcon(it, 22.dp, Quiet) }
    Words(text, lines = 2, modifier = Modifier.weight(1f))
    trailing?.let { LineIcon(it, 18.dp, Quiet) }
}

@Composable
fun ToggleLine(text: String, on: Boolean, change: (Boolean) -> Unit) = Row(
    verticalAlignment = Alignment.CenterVertically,
    modifier = Modifier.fillMaxWidth().heightIn(min = 50.dp).clickable(role = Role.Switch) { change(!on) },
) {
    Words(text, lines = 2, modifier = Modifier.weight(1f).padding(end = 12.dp))
    Knob(on)
}

@Composable
private fun Knob(on: Boolean) {
    val at by androidx.compose.animation.core.animateDpAsState(if (on) 23.dp else 5.dp, label = "knob")
    val shape = RoundedCornerShape(14.dp)
    Box(Modifier.size(46.dp, 28.dp).clip(shape).background(if (on) Light else Color.Transparent).border(1.5.dp, if (on) Light else Faint, shape)) {
        Box(Modifier.offset(at, 5.dp).size(18.dp).clip(CircleShape).background(if (on) Ink else Quiet))
    }
}

/** A thin slider with a round knob. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ThinSlider(value: Float, range: ClosedFloatingPointRange<Float> = 0f..1f, steps: Int = 0, modifier: Modifier = Modifier, done: () -> Unit = {}, change: (Float) -> Unit) = Slider(
    value = value, onValueChange = change, valueRange = range, steps = steps, onValueChangeFinished = done, modifier = modifier,
    thumb = { Box(Modifier.size(20.dp).background(Light, CircleShape)) },
    track = { state ->
        val share = (state.value - range.start) / (range.endInclusive - range.start)
        Box(Modifier.fillMaxWidth().height(4.dp).clip(CircleShape).background(Edge)) {
            Box(Modifier.fillMaxWidth(share).height(4.dp).background(Light))
        }
    },
)

/**
 * Touches on a surface stay on it and off the globe: listening is enough. Consuming
 * them here would end the drags and taps of what lies on the surface.
 */
fun Modifier.opaqueToTouch() = pointerInput(Unit) {
    awaitPointerEventScope { while (true) awaitPointerEvent() }
}
