package app.globecraft.mobile

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

/**
 * The phone's controls over the globe (Julien, 11 Dec 2026: "re-haul the design
 * completely with swiping gestures and easy handling for even small screens"; the plan
 * in progress-2026-12-11 section 4). The globe fills the screen; on it only a slim
 * search pill at the top, a compass while the map is turned, My Location, and a handle
 * at the bottom with four chips. Swiping up from the bottom opens one sheet whose pages
 * (Layers, Time, Places, Tools) swipe sideways; down closes it. Every control sits low,
 * within a thumb's reach; touch targets are 48 dp and text 16 sp at least. In landscape
 * the sheet is a panel at the side.
 */

/** The teal of the earlier sheets and timeline. */
val Accent = Color(0xFF5ECFC0)
private val Panel = Color(0xF0202126)
private val PanelRaised = Color(0xFF34363D)

/** The sheet's pages, in order. */
enum class Page(val label: Int, val icon: Int) {
    Layers(R.string.layers, R.drawable.ic_layers),
    Time(R.string.tab_time, R.drawable.ic_play),
    Places(R.string.places, R.drawable.ic_bookmark),
    Tools(R.string.tools, R.drawable.ic_more),
}

/** Something Command Search finds by name: a switch, or a tool that opens. */
class AppCommand(
    val label: String,
    val icon: Int = 0,
    val state: (() -> Boolean)? = null,
    val run: (Boolean) -> Unit,
)

/** A place a search found. */
class Found(val name: String, val lat: Double, val lon: Double, val alt: Double)

/** The controls' state, set by the activity as the globe and its answers change. */
class ChromeState {
    var sheetOpen by mutableStateOf(false)
    var page by mutableIntStateOf(0)
    /** A detail (a place, a plane, results of a tool) shows in the classic sheet. */
    var detailOpen by mutableStateOf(false)
    var searchOpen by mutableStateOf(false)
    var query by mutableStateOf("")
    var searching by mutableStateOf(false)
    var found by mutableStateOf<List<Found>?>(null)
    var searchError by mutableStateOf<String?>(null)
    val recent = mutableStateListOf<String>()
    /** The timeline: minutes from now, in quarter hours. */
    var minutes by mutableIntStateOf(0)
    var playing by mutableStateOf(false)
    var heading by mutableFloatStateOf(0f)
    /** The map is turned or tilted (or turns with the phone): the compass shows. */
    var turned by mutableStateOf(false)
    /** Bumped when layers change elsewhere, so the pages read them again. */
    var revision by mutableIntStateOf(0)
}

/** What the controls ask of the activity. */
interface ChromeHost {
    fun layers(): org.json.JSONObject
    fun basemaps(): org.json.JSONArray
    fun wayback(): org.json.JSONObject
    fun setLayer(key: String, value: Any)
    fun setWayback(index: Int)
    fun commands(): List<AppCommand>
    fun search(query: String)
    fun show(found: Found)
    fun setMinutes(minutes: Int)
    fun setPlaying(on: Boolean)
    fun northUp()
    fun locate()
    fun myPlaces(): org.json.JSONArray
    fun showMyPlace(index: Int)
    fun removeMyPlace(index: Int, name: String)
    fun tools(): List<AppCommand>
}

@Composable
fun GlobeCraftTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = darkColorScheme(
            primary = Accent,
            onPrimary = Color(0xFF00201C),
            secondaryContainer = PanelRaised,
            onSecondaryContainer = Color.White,
            surface = Panel,
            onSurface = Color.White,
            surfaceVariant = PanelRaised,
        ),
        content = content,
    )
}

/** Everything over the globe. */
@Composable
fun Chrome(ui: ChromeState, host: ChromeHost) {
    GlobeCraftTheme {
        Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
            val idle = !ui.searchOpen && !ui.detailOpen
            AnimatedVisibility(
                visible = idle,
                enter = fadeIn(),
                exit = fadeOut(),
                modifier = Modifier.align(Alignment.TopCenter),
            ) { SearchPill(ui) }
            AnimatedVisibility(
                visible = idle && !ui.sheetOpen,
                enter = fadeIn(),
                exit = fadeOut(),
                modifier = Modifier.align(Alignment.BottomEnd).padding(end = 12.dp, bottom = 116.dp),
            ) { SideButtons(ui, host) }
            if (!ui.searchOpen && !ui.detailOpen) BottomSheet(ui, host)
        }
        if (ui.searchOpen) SearchScreen(ui, host)
        // Back closes search, then the sheet (the classic sheet's own comes first).
        BackHandler(enabled = ui.sheetOpen && !ui.searchOpen && !ui.detailOpen) { ui.sheetOpen = false }
        BackHandler(enabled = ui.searchOpen) { ui.searchOpen = false }
    }
}

@Composable
private fun SearchPill(ui: ChromeState) {
    Surface(
        shape = RoundedCornerShape(26.dp),
        color = Panel,
        shadowElevation = 6.dp,
        modifier = Modifier
            .padding(horizontal = 12.dp, vertical = 8.dp)
            .fillMaxWidth()
            .height(52.dp)
            .clickable { ui.searchOpen = true },
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(horizontal = 14.dp)) {
            Icon(painterResource(R.drawable.ic_search), null, tint = Color.White)
            Text(
                stringResource(R.string.search_hint),
                color = Color.White.copy(alpha = 0.6f),
                fontSize = 16.sp,
                modifier = Modifier.padding(start = 12.dp),
            )
        }
    }
}

/** The compass (only while the map is turned or tilted) and My Location. */
@Composable
private fun SideButtons(ui: ChromeState, host: ChromeHost) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp), horizontalAlignment = Alignment.End) {
        AnimatedVisibility(visible = ui.turned, enter = fadeIn(), exit = fadeOut()) {
            RoundButton(R.drawable.ic_compass, R.string.compass, Modifier.rotate(-ui.heading)) { host.northUp() }
        }
        RoundButton(R.drawable.ic_my_location, R.string.locate) { host.locate() }
    }
}

@Composable
private fun RoundButton(icon: Int, label: Int, iconModifier: Modifier = Modifier, action: () -> Unit) {
    FilledTonalIconButton(
        onClick = action,
        colors = IconButtonDefaults.filledTonalIconButtonColors(containerColor = Panel, contentColor = Color.White),
        modifier = Modifier.size(52.dp),
    ) {
        Icon(painterResource(icon), stringResource(label), modifier = iconModifier)
    }
}

/**
 * The handle and the sheet: closed, a handle with the four pages' chips; a swipe up
 * on it (or from the screen's bottom edge) opens the sheet, a swipe down on the sheet's
 * top closes it. In landscape it opens as a panel at the side.
 */
@Composable
private fun BottomSheet(ui: ChromeState, host: ChromeHost) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val landscape = maxWidth > maxHeight
        val sheetHeight = if (landscape) maxHeight - 8.dp else maxHeight * SHEET_SHARE
        val sheetWidth = if (landscape) minOf(maxWidth * 0.5f, 420.dp) else maxWidth
        val heightPx = with(LocalDensity.current) { sheetHeight.toPx() }
        // 0: open; 1: closed (the sheet below the screen's bottom).
        val hidden = remember { Animatable(if (ui.sheetOpen) 0f else 1f) }
        val scope = rememberCoroutineScope()
        LaunchedEffect(ui.sheetOpen) {
            hidden.animateTo(if (ui.sheetOpen) 0f else 1f, spring(stiffness = Spring.StiffnessMediumLow))
        }
        val drag = rememberDraggableState { delta ->
            scope.launch { hidden.snapTo((hidden.value + delta / heightPx).coerceIn(0f, 1f)) }
        }
        val settle: (Float) -> Unit = { velocity ->
            val open = when {
                velocity < -FLING_VELOCITY -> true
                velocity > FLING_VELOCITY -> false
                else -> hidden.value < 0.5f
            }
            ui.sheetOpen = open
            scope.launch { hidden.animateTo(if (open) 0f else 1f, spring(stiffness = Spring.StiffnessMediumLow)) }
        }
        val dragModifier = Modifier.draggable(drag, Orientation.Vertical, onDragStopped = { settle(it) })
        // The handle: shown while the sheet is mostly closed.
        if (hidden.value > 0.02f) {
            Handle(
                ui,
                host,
                Modifier
                    .align(Alignment.BottomCenter)
                    .then(dragModifier),
            )
        }
        if (hidden.value < 0.999f) {
            Surface(
                shape = RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp, bottomStart = if (landscape) 22.dp else 0.dp, bottomEnd = if (landscape) 22.dp else 0.dp),
                color = Panel,
                shadowElevation = 12.dp,
                modifier = Modifier
                    .align(if (landscape) Alignment.BottomEnd else Alignment.BottomCenter)
                    .width(sheetWidth)
                    .height(sheetHeight)
                    .offset { IntOffset(0, (hidden.value * heightPx).roundToInt()) },
            ) {
                SheetPages(ui, host, dragModifier)
            }
        }
    }
}

/** The sheet's height in portrait, as a share of the screen. */
private const val SHEET_SHARE = 0.58f
/** A swipe faster than this (px a second) opens or closes the sheet whatever its place. */
private const val FLING_VELOCITY = 900f
/** The timeline's reach either way, minutes (a day), and its step. */
const val TIMELINE_REACH_MINUTES = 24 * 60
const val TIMELINE_STEP_MINUTES = 15

@Composable
private fun Handle(ui: ChromeState, host: ChromeHost, modifier: Modifier) {
    Surface(
        shape = RoundedCornerShape(24.dp),
        color = Panel,
        shadowElevation = 6.dp,
        modifier = modifier.padding(horizontal = 12.dp, vertical = 10.dp).fillMaxWidth(),
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.padding(vertical = 4.dp)) {
            Grabber()
            PageTabs(ui, host, selected = null) { page ->
                ui.page = page.ordinal
                ui.sheetOpen = true
            }
        }
    }
}

/**
 * The four pages side by side, each an icon over its name: on the handle (a tap opens
 * the sheet at it; a sideways swipe on Time scrubs the time) and on the sheet's top.
 */
@Composable
private fun PageTabs(ui: ChromeState, host: ChromeHost, selected: Int?, choose: (Page) -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.fillMaxWidth().padding(horizontal = 6.dp)) {
        for (page in Page.entries) {
            val timeSet = page == Page.Time && ui.minutes != 0
            val label = if (timeSet) timeLabel(ui.minutes, short = true) else stringResource(page.label)
            var scrubbed by remember { mutableFloatStateOf(0f) }
            val scrub = if (page == Page.Time) {
                Modifier.draggable(
                    rememberDraggableState { delta ->
                        scrubbed += delta
                        val steps = (scrubbed / CHIP_SCRUB_PX_PER_STEP).toInt()
                        if (steps != 0) {
                            scrubbed -= steps * CHIP_SCRUB_PX_PER_STEP
                            host.setMinutes(ui.minutes + steps * TIMELINE_STEP_MINUTES)
                        }
                    },
                    Orientation.Horizontal,
                )
            } else Modifier
            val on = selected == page.ordinal || timeSet
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
                modifier = Modifier
                    .weight(1f)
                    .height(60.dp)
                    .clip(RoundedCornerShape(16.dp))
                    .background(if (on) Accent.copy(alpha = 0.22f) else Color.Transparent)
                    .then(scrub)
                    .clickable { choose(page) }
                    .semantics { contentDescription = label },
            ) {
                Icon(painterResource(page.icon), null, tint = if (on) Accent else Color.White, modifier = Modifier.size(22.dp))
                BasicText(
                    label,
                    maxLines = 1,
                    style = TextStyle(color = Color.White, textAlign = TextAlign.Center),
                    autoSize = TextAutoSize.StepBased(minFontSize = 12.sp, maxFontSize = 16.sp),
                    modifier = Modifier.padding(horizontal = 2.dp),
                )
            }
        }
    }
}

/** Pixels of a sideways swipe on the Time chip per quarter hour. */
private const val CHIP_SCRUB_PX_PER_STEP = 18f

@Composable
private fun Grabber() {
    Box(
        Modifier
            .padding(vertical = 4.dp)
            .size(width = 36.dp, height = 4.dp)
            .clip(CircleShape)
            .background(Color.White.copy(alpha = 0.35f)),
    )
}

@Composable
fun Chip(label: String, icon: Int = 0, selected: Boolean = false, modifier: Modifier = Modifier, action: () -> Unit) {
    Surface(
        shape = RoundedCornerShape(20.dp),
        color = if (selected) Accent.copy(alpha = 0.25f) else PanelRaised,
        modifier = modifier.height(48.dp).clickable(onClick = action),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(horizontal = 14.dp)) {
            if (icon != 0) {
                Icon(painterResource(icon), null, tint = if (selected) Accent else Color.White, modifier = Modifier.size(20.dp))
                Spacer(Modifier.width(8.dp))
            }
            Text(label, fontSize = 16.sp, color = Color.White, maxLines = 1)
        }
    }
}

@Composable
private fun SheetPages(ui: ChromeState, host: ChromeHost, dragModifier: Modifier) {
    val pager = rememberPagerState(initialPage = ui.page) { Page.entries.size }
    LaunchedEffect(ui.page) { if (pager.currentPage != ui.page) pager.animateScrollToPage(ui.page) }
    LaunchedEffect(pager.currentPage) { ui.page = pager.currentPage }
    Column(Modifier.fillMaxSize()) {
        // The sheet's top: drag it down to close; the pages' tabs and dots.
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            modifier = Modifier.fillMaxWidth().then(dragModifier).padding(top = 6.dp, bottom = 4.dp),
        ) {
            Grabber()
            PageTabs(ui, host, selected = pager.currentPage) { page -> ui.page = page.ordinal }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.padding(top = 8.dp)) {
                for (page in Page.entries) {
                    Box(
                        Modifier.size(7.dp).clip(CircleShape)
                            .background(if (pager.currentPage == page.ordinal) Accent else Color.White.copy(alpha = 0.3f)),
                    )
                }
            }
        }
        HorizontalPager(pager, modifier = Modifier.fillMaxSize()) { index ->
            Box(Modifier.fillMaxSize().padding(horizontal = 16.dp)) {
                when (Page.entries[index]) {
                    Page.Layers -> LayersPage(ui, host)
                    Page.Time -> TimePage(ui, host)
                    Page.Places -> PlacesPage(ui, host)
                    Page.Tools -> ToolsPage(host) { ui.sheetOpen = false }
                }
            }
        }
    }
}

/** "14:30 · +3 h" for an offset from now; `short`: the time alone. */
@Composable
fun timeLabel(minutes: Int, short: Boolean = false): String {
    if (minutes == 0) return stringResource(R.string.timeline_now)
    val time = java.text.DateFormat.getTimeInstance(java.text.DateFormat.SHORT)
        .format(java.util.Date(System.currentTimeMillis() + minutes * 60_000L))
    if (short) return time
    val sign = if (minutes > 0) "+" else "−"
    val h = kotlin.math.abs(minutes) / 60
    val m = kotlin.math.abs(minutes) % 60
    val offset = if (m == 0) "$sign$h h" else if (h == 0) "$sign$m min" else "$sign$h h $m"
    return "$time · $offset"
}

@Composable
fun SectionLabel(text: String) {
    Text(
        text.uppercase(),
        fontSize = 13.sp,
        color = Color.White.copy(alpha = 0.6f),
        modifier = Modifier.padding(top = 14.dp, bottom = 6.dp).semantics { contentDescription = text },
    )
}

@Composable
fun CloseButton(action: () -> Unit) {
    IconButton(onClick = action, modifier = Modifier.size(48.dp)) {
        Icon(painterResource(R.drawable.ic_close), stringResource(R.string.close), tint = Color.White)
    }
}
