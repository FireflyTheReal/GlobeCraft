package app.globecraft.mobile

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.indication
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
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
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

/** Under light lines on the map. */
val ShadeOnMap = Color(0x800A1118)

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
    const val SEARCH = "M10.500 4a6.500 6.500 0 1 0 0 13 6.500 6.500 0 0 0 0-13zM15.300 15.300 20.500 20.500"
    const val LAYERS = "m12 3.500 8.500 4.750L12 13 3.500 8.250zM3.500 12 12 16.750 20.500 12M3.500 15.750 12 20.500l8.500-4.750"
    const val CLOSE = "M6 6l12 12M18 6 6 18"
    const val ADD = "M12 5v14M5 12h14"
    const val BACK = "m15 5-7 7 7 7"
    const val ON = "m9 5 7 7-7 7"
    const val UP = "m6 15 6-6 6 6"
    const val LOCATE = "M12 6a6 6 0 1 0 0 12 6 6 0 0 0 0-12zM12 2.500V6M12 18v3.500M2.500 12H6M18 12h3.500"
    const val UNDO = "M4.500 9H14a5.500 5.500 0 0 1 0 11H9M8.500 5l-4 4 4 4"
    const val PIN = "M12 21.500C8 17 5.500 13.800 5.500 10a6.500 6.500 0 0 1 13 0C18.500 13.800 16 17 12 21.500zM12 7.800a2.200 2.200 0 1 0 0 4.400 2.200 2.200 0 0 0 0-4.400z"
    const val RULER = "M3 15 15 3l6 6L9 21zM6 12l2 2M9 9l3.200 3.200M12 6l2 2"
    const val DOWN = "M12 4v11M7 10.500l5 5 5-5M5 20h14"
    /** An eye, and all the way round it. */
    const val LOOK = "M4.500 9.500C7 5 17 5 19.500 9.500 17 14 7 14 4.500 9.500zM12 9.500v.01M3.500 15.500c3.500 5.500 13.500 5.500 17 0M20.800 19.200l-.3-3.700-3.700.5"
    /** A satellite, for what passes over. */
    const val ORBIT = "M12 9.200 14.800 12 12 14.800 9.200 12zM9.800 5 5 9.800 2.600 7.400 7.400 2.600zM14.200 19 19 14.200l2.400 2.400-4.800 4.800zM7.500 7.500l3.100 3.100M16.500 16.500l-3.100-3.100"
    /** Someone standing, for the view from the street. */
    const val FIGURE = "M12 3a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM8.500 14V11a2 2 0 0 1 2-2h3a2 2 0 0 1 2 2v3M10.200 11v10M13.800 11v10M12 15.500V21"
    const val FILE = "M12.500 3H5.500v18h13V9zM12.500 3v6h6"
    const val SHARE = "M12 15V4M8 7.500 12 3.500l4 4M5 12.500V20h14v-7.500"
    /** Out of the app, to a page on the web. */
    const val OUT = "M10 5.500H4.500v14h14V14M14.500 4.500h5v5M19.500 4.500 11 13"
    const val SETTINGS = "M4 7h8M18 7h2M4 17h2M12 17h8M15 4.500a2.500 2.500 0 1 0 0 5 2.500 2.500 0 0 0 0-5zM9 14.500a2.500 2.500 0 1 0 0 5 2.500 2.500 0 0 0 0-5z"
    /** A world with its ring. */
    const val WORLD = "M12 6.200a5.800 5.800 0 1 0 0 11.600 5.800 5.800 0 0 0 0-11.600zM6.500 13.900c-2.900 2-4.400 3.800-3.900 4.700.8 1.300 5.700-.7 11-4.400s8.900-7.800 8.100-9.100c-.5-.9-2.900-.4-6 1.100"
    const val MOUNTAINS = "M2.500 19 9 7.500l3.800 6.300 2.700-4.300 6 9.500zM9 7.500V2.800l3.500 1.200L9 5.200"
    /** The Plough, star to star. */
    const val DIPPER = "M2.800 6.500 7 5.500l3.700 3 3.300 3.500 6 .8-1.800 5.700-5.200-1.200 1-5.300M2.800 6.500v.01M7 5.500v.01M20 12.800v.01M18.200 18.500v.01M13 17.300v.01"
    /** A torch. */
    const val TORCH = "M8 3h8v4l-2 3.500V21h-4V10.500L8 7zM8 6.500h8M12 13.500v2.500"
    /** "1:1". */
    const val ONE_TO_ONE = "M4.500 8.800 7.500 7v10M12 10v.01M12 14.500v.01M15.500 8.800 18.500 7v10"
    const val CAMERA = "M4 7.500h3.500l1.500-2.500h6l1.500 2.500H20v11.500H4zM12 9.700a3.400 3.400 0 1 0 0 6.800 3.400 3.400 0 0 0 0-6.800z"
    const val CAMERA_OFF = "M4 7.500v11.500h13M9.500 5h5.500l1.500 2.500H20V17M3.500 3.500l17 17"
    /** Four round buttons. */
    const val QUICK = "M8 5a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM16 5a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM8 13a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM16 13a3 3 0 1 0 0 6 3 3 0 0 0 0-6z"
    const val MARK = "M7 3.500h10v17l-5-4-5 4z"
    const val EYE = "M2.500 12C6 4.600 18 4.600 21.500 12 18 19.400 6 19.400 2.500 12zM12 9.500a2.500 2.500 0 1 0 0 5 2.500 2.500 0 0 0 0-5z"
    /** Closer: the lens with a plus. */
    const val NEAR = "M10.500 4a6.500 6.500 0 1 0 0 13 6.500 6.500 0 0 0 0-13zM15.300 15.300 20.500 20.500M10.500 7.800v5.400M7.800 10.500h5.400"
    const val PLANE = "M12 2.500c1.100 0 1.600 1.300 1.600 2.900v4.200l7.400 4.700v2l-7.400-2.200v3.700l2.300 1.700v1.700L12 20.300l-3.900.9v-1.700l2.300-1.700v-3.700L3 16.300v-2l7.400-4.700V5.400c0-1.600.5-2.900 1.600-2.900z"
    /** The globe of the world's languages. */
    const val LANGUAGE = "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3c-5.300 5-5.300 13 0 18M12 3c5.300 5 5.300 13 0 18"
    const val PLAY = "M8.500 5.500v13l10-6.500z"
    const val PAUSE = "M9 6v12M15 6v12"
    const val MORE = "M5 11.300a.7 .7 0 1 0 .01 0zM12 11.300a.7 .7 0 1 0 .01 0zM19 11.300a.7 .7 0 1 0 .01 0z"
    /** A line between two sides. */
    const val SPLIT = "M12 3.500v17M8 8.500 4.500 12 8 15.500M16 8.500 19.500 12 16 15.500"
    /** The cardboard viewer. */
    const val VIEWER = "M3.500 7.500h17v9.500h-5l-1.700-2.700h-3.600L8.500 17h-5zM8 10.800a1.400 1.400 0 1 0 0 2.800 1.400 1.400 0 0 0 0-2.800zM16 10.800a1.400 1.400 0 1 0 0 2.800 1.400 1.400 0 0 0 0-2.800z"
    const val BIN = "M4.500 7h15M9.500 7V4h5v3M6.500 7l.8 13h9.400l.8-13M10.300 11v5M13.700 11v5"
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

/** An icon straight on the map: dark under its light lines; [fill] is what is solid in it. */
@Composable
fun MapIcon(data: String, fill: String = "") {
    val shape = remember(data) { path(data) }
    val solid = remember(fill) { fill.takeIf { it.isNotEmpty() }?.let(::path) }
    Canvas(Modifier.size(24.dp)) {
        scale(size.width / 24f, pivot = Offset.Zero) {
            onMap(shape)
            solid?.let { drawPath(it, Light) }
        }
    }
}

private fun DrawScope.onMap(shape: Path, fill: Boolean = false) {
    drawPath(shape, ShadeOnMap, style = Stroke(4.4f, cap = StrokeCap.Round, join = StrokeJoin.Round))
    drawPath(shape, Light, style = Stroke(1.8f, cap = StrokeCap.Round, join = StrokeJoin.Round))
    if (fill) drawPath(shape, Light)
}

/** The side pane's "<", which bends round to ">" as the pane comes [out] (0 to 1). */
@Composable
fun MapArrow(out: () -> Float) = Canvas(Modifier.size(24.dp)) {
    val way = 3.5f - 7f * out()
    scale(size.width / 24f, pivot = Offset.Zero) {
        onMap(Path().apply { moveTo(12f + way, 5f); lineTo(12f - way, 12f); lineTo(12f + way, 19f) })
    }
}

/** A compass: the needle in its ring, the half that points north filled. */
@Composable
fun MapCompass(heading: () -> Float) {
    val ring = remember { path("M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20z") }
    val north = remember { path("M12 5.200 14.700 12H9.300z") }
    val south = remember { path("M9.300 12 12 18.800 14.700 12") }
    Canvas(Modifier.size(28.dp)) {
        scale(size.width / 24f, pivot = Offset.Zero) {
            onMap(ring)
            rotate(-heading(), Offset(12f, 12f)) {
                drawPath(south, Light, style = Stroke(1.2f, cap = StrokeCap.Round, join = StrokeJoin.Round))
                drawPath(north, Light)
                drawPath(north, Light, style = Stroke(1.2f, join = StrokeJoin.Round))
            }
        }
    }
}

/** The tile's shape: what a symbol draws past it is cut off. */
private val TILE = Path().apply { addRoundRect(RoundRect(1f, 1f, 75f, 53f, CornerRadius(14f))) }

/** A layer's symbol on its tile. */
@Composable
fun SymbolTile(symbol: Symbol, on: Boolean) {
    val fill = remember(symbol) { symbol.fill.takeIf { it.isNotEmpty() }?.let(::path) }
    val line = remember(symbol) { symbol.line.takeIf { it.isNotEmpty() }?.let(::path) }
    // Lines of the ground's colour are gaps in the shapes, on or off.
    val gaps = symbol.stroke == symbol.ground
    Canvas(Modifier.size(42.dp, 30.dp)) {
        scale(size.width / 76f, pivot = Offset.Zero) {
            clipPath(TILE) {
                if (on) drawPath(TILE, Color(symbol.ground))
                fill?.let { drawPath(it, if (on) Color(symbol.ink) else Faint) }
                line?.let {
                    val colour = if (on) Color(symbol.stroke) else if (gaps) Ink else Faint
                    drawPath(it, colour, style = Stroke(3f, cap = StrokeCap.Round, join = StrokeJoin.Round))
                }
            }
            if (!on) drawPath(TILE, Faint, style = Stroke(2f))
        }
    }
}

/** A touch on an icon shows as a round, quiet glow about it; [held]: when it is held down. */
@Composable
fun Modifier.roundTouch(label: String? = null, held: (() -> Unit)? = null, action: () -> Unit) = combinedClickable(
    remember { MutableInteractionSource() }, ripple(bounded = false, radius = 24.dp),
    onClickLabel = label, role = Role.Button, onLongClick = held, onClick = action,
)

/** The touched line of a tray glows this far past its words, with round corners. */
val LINE_INSET = 10.dp

/** A touch on words over the map, which no glow surrounds. */
fun Modifier.plainTouch(label: String? = null, action: () -> Unit) = clickable(
    interactionSource = null, indication = null, onClickLabel = label, role = Role.Button, onClick = action,
)

fun Modifier.lineTouch(role: Role? = Role.Button, action: () -> Unit) =
    clip(RoundedCornerShape(14.dp)).clickable(role = role, onClick = action).padding(horizontal = LINE_INSET)

@Composable
fun IconButton(icon: String, label: String, width: Dp = 48.dp, height: Dp = 48.dp, size: Dp = 24.dp, action: () -> Unit) = Box(
    contentAlignment = Alignment.Center,
    modifier = Modifier
        .size(width, height)
        .roundTouch(label, action = action)
        .semantics { contentDescription = label },
) { LineIcon(icon, size) }

/** The one thing to do with what is picked: light and round, dark once it is on. */
@Composable
fun MainButton(text: String, on: Boolean = false, action: () -> Unit) {
    val touches = remember { MutableInteractionSource() }
    Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
            // 48 to touch, 40 to see.
            .heightIn(min = 48.dp)
            .clickable(touches, indication = null, role = Role.Button, onClick = action)
            .padding(vertical = 4.dp)
            .clip(CircleShape)
            .background(if (on) Ink else Light)
            .border(1.dp, Light, CircleShape)
            .indication(touches, ripple(color = if (on) Light else Ink))
            .padding(horizontal = 16.dp, vertical = 9.dp),
    ) { Words(text, 16.sp, if (on) Light else Ink, FontWeight.SemiBold) }
}

/** Plays or pauses the time: the light round button without a word to fit. */
@Composable
fun PlayButton(playing: Boolean, action: () -> Unit) {
    val touches = remember { MutableInteractionSource() }
    val label = stringResource(if (playing) R.string.timeline_pause else R.string.play)
    Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
            .size(48.dp)
            .clickable(touches, indication = null, role = Role.Button, onClick = action)
            .semantics { contentDescription = label }
            .padding(4.dp)
            .clip(CircleShape)
            .background(Light)
            .indication(touches, ripple(color = Ink)),
    ) {
        val shape = remember(playing) { path(if (playing) "M8.500 7v10M15.500 7v10" else "M9 6.500v11l8.500-5.500z") }
        Canvas(Modifier.size(24.dp)) {
            scale(size.width / 24f, pivot = Offset.Zero) {
                if (!playing) drawPath(shape, Ink)
                drawPath(shape, Ink, style = Stroke(if (playing) 3f else 1.6f, cap = StrokeCap.Round, join = StrokeJoin.Round))
            }
        }
    }
}

/** A line of a tray to touch. */
@Composable
fun LineButton(text: String, icon: String? = null, trailing: String? = null, value: String? = null, modifier: Modifier = Modifier, action: () -> Unit) = Row(
    verticalAlignment = Alignment.CenterVertically,
    horizontalArrangement = Arrangement.spacedBy(12.dp),
    modifier = modifier.fillMaxWidth().heightIn(min = 48.dp).lineTouch(action = action),
) {
    icon?.let { LineIcon(it, 22.dp, Quiet) }
    Words(text, lines = 2, modifier = Modifier.weight(1f))
    value?.let { Words(it, 16.sp, Quiet) }
    trailing?.let { LineIcon(it, 18.dp, Quiet) }
}

@Composable
fun ToggleLine(text: String, on: Boolean, change: (Boolean) -> Unit) = Row(
    verticalAlignment = Alignment.CenterVertically,
    modifier = Modifier.fillMaxWidth().heightIn(min = 50.dp).lineTouch(Role.Switch) { change(!on) }.semantics { toggleableState = ToggleableState(on) },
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

private val KNOB = 20.dp

/** A thin slider with a round knob. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ThinSlider(value: Float, range: ClosedFloatingPointRange<Float> = 0f..1f, steps: Int = 0, modifier: Modifier = Modifier, done: () -> Unit = {}, change: (Float) -> Unit) = Slider(
    value = value, onValueChange = change, valueRange = range, steps = steps, onValueChangeFinished = done,
    // Material keeps half a knob free at both ends: out there, so the track is as wide as its words.
    modifier = modifier.layout { slider, room ->
        val knob = KNOB.roundToPx()
        val placed = slider.measure(room.copy(minWidth = room.maxWidth + knob, maxWidth = room.maxWidth + knob))
        layout(room.maxWidth, placed.height) { placed.place(-knob / 2, 0) }
    },
    thumb = { Box(Modifier.size(KNOB).background(Light, CircleShape)) },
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
