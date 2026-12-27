package app.globecraft.mobile

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.roundToInt

/** The small pane's width. */
private val SMALL = 214.dp
/** A let-go pane carries on for this long at its speed before it settles, seconds. */
private const val CARRY_SECS = 0.18f
private const val TOOLS = "tools"
private val BORDER = 1.dp

/**
 * The pane of layers and tools at the right edge: pulled out by the "<" at the top
 * right or the pill's layers button. Swiped on to the left it fills the screen, to the
 * right it closes; let go, it settles where it was heading.
 */
@Composable
fun SidePane(ui: ChromeState, host: ChromeHost, screen: Dp, lying: Boolean) {
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    val insets = WindowInsets.safeDrawing.asPaddingValues()
    val direction = LocalLayoutDirection.current
    val edge = insets.calculateEndPadding(direction)
    val small = SMALL + edge
    // Never wider than half the screen while small: the globe stays in sight.
    val (smallPx, fullPx) = with(density) { small.toPx() to screen.toPx() }
    fun rest(pane: Pane) = when (pane) { Pane.CLOSED -> 0f; Pane.SMALL -> smallPx; Pane.FULL -> fullPx }
    // How much of the pane is out, px.
    val out = remember { Animatable(rest(ui.pane)) }
    LaunchedEffect(ui.pane, smallPx, fullPx) {
        if (!out.isRunning || out.targetValue != rest(ui.pane)) out.animateTo(rest(ui.pane), SETTLE)
    }
    val drag = rememberDraggableState { delta -> scope.launch { out.snapTo((out.value - delta).coerceIn(0f, fullPx)) } }
    val swipe = Modifier.draggable(drag, Orientation.Horizontal, onDragStopped = { velocity ->
        val heading = out.value - velocity * CARRY_SECS
        val pane = Pane.entries.minBy { abs(rest(it) - heading) }
        ui.pane = pane
        scope.launch { out.animateTo(rest(pane), SETTLE, initialVelocity = -velocity) }
    })
    val shown by remember { derivedStateOf { out.value > 0.5f } }
    val wide by remember(smallPx, fullPx) { derivedStateOf { ((out.value - smallPx) / (fullPx - smallPx)).coerceIn(0f, 1f) } }
    Box(Modifier.fillMaxSize()) {
        if (shown) {
            val top = insets.calculateTopPadding()
            val bottom = insets.calculateBottomPadding()
            // Small it leaves the place's name and the pill free; full it covers them.
            val above = lerp(top + if (lying) 54.dp else 60.dp, 0.dp, wide)
            val below = lerp(bottom + if (lying) 8.dp else if (ui.card != null || ui.measured != null) 168.dp else 106.dp, 0.dp, wide)
            val corner = lerp(26.dp, 0.dp, wide)
            val shape = RoundedCornerShape(topStart = corner, bottomStart = corner)
            Column(
                Modifier
                    .align(Alignment.TopEnd)
                    .padding(top = above, bottom = below)
                    // Its right border lies just past the screen.
                    .offset { IntOffset((smallPx - out.value).coerceAtLeast(0f).roundToInt() + BORDER.roundToPx(), 0) }
                    .width(lerp(small, screen, wide) + BORDER)
                    // As tall as its lines while small; pulled on it grows to the whole
                    // screen, bit by bit: a spring that overshoots must not fill it.
                    .layout { pane, room ->
                        val least = if (room.hasBoundedHeight) (room.maxHeight * wide).roundToInt() else 0
                        val placed = pane.measure(room.copy(minHeight = maxOf(room.minHeight, least)))
                        layout(placed.width, placed.height) { placed.place(0, 0) }
                    }
                    .clip(shape)
                    .background(Ink)
                    .border(BORDER, Edge.copy(alpha = 1f - wide), shape)
                    .opaqueToTouch()
                    .then(swipe)
                    .padding(top = lerp(0.dp, top, wide), end = edge + BORDER, start = lerp(0.dp, insets.calculateStartPadding(direction), wide)),
            ) {
                val full = wide > 0.5f
                if (full) {
                    Words(
                        stringResource(R.string.layers), 26.sp, weight = FontWeight.SemiBold,
                        modifier = Modifier.padding(start = 20.dp, top = 12.dp, bottom = 8.dp),
                    )
                }
                Groups(ui, host, full, if (full) bottom else 0.dp)
            }
        }
        // The "<": a tap opens or closes, a pull slides the pane along with the thumb.
        if (ui.area == null) {
            val label = stringResource(if (shown) R.string.close else R.string.open_pane)
            Box(
                contentAlignment = Alignment.Center,
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(top = insets.calculateTopPadding() + 4.dp, end = edge + 4.dp)
                    .size(48.dp)
                    .then(swipe)
                    .roundTouch { ui.pane = if (ui.pane == Pane.CLOSED) Pane.SMALL else Pane.CLOSED }
                    .semantics { contentDescription = label },
            ) { MapArrow { (out.value / smallPx).coerceIn(0f, 1f) } }
        }
    }
}

private val SETTLE = spring<Float>(dampingRatio = 0.9f, stiffness = Spring.StiffnessMediumLow)

/** The groups, one open at a time; [full] tells what each layer is, too. */
@Composable
private fun Groups(ui: ChromeState, host: ChromeHost, full: Boolean, bottom: Dp) {
    val groups = remember(ui.revision) { host.groups() }
    val tools = remember(ui.revision) { host.tools() }
    val start = if (full) 10.dp else 8.dp
    LazyColumn(Modifier.padding(start = start, end = 4.dp).padding(vertical = 8.dp)) {
        for (group in groups) {
            val open = ui.group == group.key
            item(key = group.key) {
                // The maps are a choice, not switches: nothing to count. The real height shows
                // nothing by itself.
                val on = if (group.key == MAPS) 0 else group.layers.count { it.on && it.id != HEIGHTS }
                GroupLine(group.name, if (on == 0) "" else "$on", open) { ui.group = if (open) "" else group.key }
            }
            if (!open) continue
            items(group.layers, key = { it.id }) { layer ->
                LayerLine(layer, full)
                if (layer.id == "map:wayback" && layer.on) Releases(host)
            }
        }
        val open = ui.group == TOOLS
        item(key = TOOLS) { GroupLine(stringResource(R.string.tools), "", open) { ui.group = if (open) "" else TOOLS } }
        if (open) {
            items(tools, key = { "tool:" + it.label }) { tool ->
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).lineTouch { ui.rest(); tool.run() },
                ) {
                    Box(Modifier.width(42.dp), Alignment.Center) { tool.icon?.let { LineIcon(it, 22.dp, Quiet) } }
                    Words(tool.label, lines = 2)
                }
            }
        }
        item { Box(Modifier.padding(bottom = bottom)) }
    }
}

/** The group of base maps. */
const val MAPS = "maps"

@Composable
private fun GroupLine(name: String, count: String, open: Boolean, action: () -> Unit) = Row(
    verticalAlignment = Alignment.CenterVertically,
    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).lineTouch(action = action),
) {
    Words(name, 18.sp, weight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
    Words(count, 15.sp, Quiet, FontWeight.Medium, modifier = Modifier.padding(end = 6.dp))
    LineIcon(Icons.ON, 18.dp, Quiet, Modifier.rotate(if (open) 90f else 0f))
}

@Composable
private fun LayerLine(layer: Layer, full: Boolean) {
    val says = stringResource(if (layer.on) R.string.on else R.string.off)
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .lineTouch(Role.Switch) { layer.set(!layer.on) }
            .semantics { stateDescription = says },
    ) {
        SymbolTile(symbolOf(layer.id), layer.on)
        Column(Modifier.weight(1f).padding(vertical = 4.dp)) {
            // The source's name in brackets waits for the room of the full pane.
            Words(if (full) layer.name else layer.name.substringBefore(" ("), color = if (layer.on) Light else Quiet, lines = 2)
            if (full) layer.help?.let { Words(it, 14.sp, Faint, lines = 4) }
        }
    }
}

/** Wayback's releases, old on the left. */
@Composable
private fun Releases(host: ChromeHost) {
    val (dates, shown) = remember { host.wayback() }
    if (dates.size < 2) return Words(stringResource(R.string.wayback_loading), 14.sp, Quiet, lines = 2)
    val last = dates.size - 1
    var at by remember { mutableFloatStateOf((last - shown).toFloat()) }
    Column(Modifier.padding(horizontal = LINE_INSET)) {
        Words(dates[last - at.roundToInt()], 16.sp)
        ThinSlider(at, 0f..last.toFloat(), done = { host.setWayback(last - at.roundToInt()) }) { at = it }
    }
}

/** The smallest area, dp a side. */
private const val LEAST_AREA = 80f

/** The frame round the area to save: its corners drag, the globe still moves within. */
@Composable
fun AreaFrame(area: Rect, host: ChromeHost, screen: DpSize) {
    val now by rememberUpdatedState(area)
    Box(
        Modifier.fillMaxSize().drawBehind {
            val shade = Color(0x8C070B1C)
            val r = Rect(area.left.dp.toPx(), area.top.dp.toPx(), area.right.dp.toPx(), area.bottom.dp.toPx())
            drawRect(shade, Offset.Zero, Size(size.width, r.top))
            drawRect(shade, Offset(0f, r.bottom), Size(size.width, size.height - r.bottom))
            drawRect(shade, Offset(0f, r.top), Size(r.left, r.height))
            drawRect(shade, Offset(r.right, r.top), Size(size.width - r.right, r.height))
            drawRect(Color.White, r.topLeft, r.size, style = androidx.compose.ui.graphics.drawscope.Stroke(2.dp.toPx()))
        },
    ) {
        val label = stringResource(R.string.area_corner)
        for (left in listOf(true, false)) for (top in listOf(true, false)) {
            var placed by remember { mutableStateOf<LayoutCoordinates?>(null) }
            Box(
                contentAlignment = Alignment.Center,
                modifier = Modifier
                    .offset((if (left) area.left else area.right).dp - 24.dp, (if (top) area.top else area.bottom).dp - 24.dp)
                    .size(48.dp)
                    .semantics { contentDescription = label }
                    .onPlaced { placed = it }
                    .pointerInput(left, top) {
                        // By where the finger is on the screen: the handle moves with it.
                        var grabbed = Offset.Zero
                        fun onScreen(at: Offset) = (placed?.takeIf { it.isAttached }?.localToRoot(at) ?: at) / density
                        detectDragGestures(onDragStart = { at ->
                            grabbed = onScreen(at) - Offset(if (left) now.left else now.right, if (top) now.top else now.bottom)
                        }) { change, _ ->
                            change.consume()
                            val to = onScreen(change.position) - grabbed
                            val r = now
                            host.setArea(
                                Rect(
                                    if (left) to.x.coerceIn(8f, r.right - LEAST_AREA) else r.left,
                                    if (top) to.y.coerceIn(8f, r.bottom - LEAST_AREA) else r.top,
                                    if (left) r.right else to.x.coerceIn(r.left + LEAST_AREA, screen.width.value - 8f),
                                    if (top) r.bottom else to.y.coerceIn(r.top + LEAST_AREA, screen.height.value - 8f),
                                ),
                            )
                        }
                    },
            ) { Box(Modifier.size(18.dp).background(Color.White, CircleShape).border(1.dp, Ink, CircleShape)) }
        }
    }
}
