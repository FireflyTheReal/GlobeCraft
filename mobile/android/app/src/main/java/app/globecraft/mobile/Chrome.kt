package app.globecraft.mobile

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * The phone's controls over the globe (the design Julien picked and refined on 23 and
 * 24 Dec 2026, phone-redesign.md). One slim pill never goes away: search, a ruler, the
 * layers. The ruler shows what matters now (daylight, a voyage or flight, the height
 * profile while measuring, a download); what opens grows out of the pill's top. The
 * right edge is the height scale, and a small pane of layers and tools slides in from
 * it: swiped on to the left it fills the screen, to the right it closes. Whatever
 * slides glides on when let go.
 */

/** Something to do: a button, a tool, a result. */
class Act(val label: String, val icon: String? = null, val run: () -> Unit)

/** A layer, or another switch, by its symbol's id. */
class Layer(val id: String, val name: String, val help: String?, val on: Boolean, val set: (Boolean) -> Unit)

class LayerGroup(val key: String, val name: String, val layers: List<Layer>)

/** A place a search found; [there]: its number among another world's places; [thing]: its id in the solar system. */
class Found(val name: String, val lat: Double, val lon: Double, val alt: Double, val there: Int? = null, val thing: String? = null)

/** Something of the app that search finds by name; [state] when it is a switch, [kind] when no tool either. */
class Command(val label: String, val state: (() -> Boolean)? = null, val kind: String? = null, val run: (Boolean) -> Unit)

/** What is picked on the globe: a place, a ship, an aircraft, a point of a feed. */
class Card(
    /** Tells one from another as it is filled anew. */
    val id: String,
    val title: String,
    val sub: String?,
    val lines: List<String>,
    /** The one button beside its name; [mainOn] once it is done. */
    val main: Act?,
    val mainOn: Boolean = false,
    val acts: List<Act> = emptyList(),
)

/** A tray's lines: settings, passes, an airport's board, a file's places. */
sealed interface Line {
    class Heading(val text: String) : Line
    class Note(val text: String) : Line
    /** [further]: opens another page; [value]: what is set there. */
    class Go(val act: Act, val further: Boolean = false, val value: String? = null) : Line
    class Toggle(val text: String, val on: Boolean, val set: (Boolean) -> Unit) : Line
    /** [say]: what a value (0 to 1) means, shown beside the words. */
    class Slide(
        val text: String, val low: String, val high: String, val value: Float, val steps: Int,
        val say: ((Float) -> String)? = null, val set: (Float) -> Unit,
    ) : Line
    class Choice(val options: List<String>, val chosen: Int, val set: (Int) -> Unit) : Line
    /** Short names side by side; [chosen] is -1 when none is. */
    class Several(val acts: List<Act>, val chosen: Int) : Line
}

/** [back]: to the page it was opened from, if one. */
class Page(val key: String, val title: String, val lines: List<Line>, val back: (() -> Unit)? = null)

/** The measured line: its length and heights, and where a finger is on the profile. */
class Measured(
    val points: Int,
    val length: String,
    val sub: String?,
    /** Metres, evenly along the line; null while loading. */
    val heights: List<Float?>,
    val closed: Boolean,
    val sight: Boolean,
)

/** A voyage or flight on the ruler, times in Unix seconds; no colour where estimated. */
class Trip(val start: Double, val end: Double, val bands: List<Band>) {
    class Band(val from: Double, val to: Double, val colour: Int?)
}

class Download(val done: Int, val total: Int, val waiting: Boolean)

enum class Tray { NONE, TIME, SEARCH, FACTS }
enum class Pane { CLOSED, SMALL, FULL }

/** The controls' state, set by the activity as the globe and its answers change. */
class ChromeState {
    var tray by mutableStateOf(Tray.NONE)
    var pane by mutableStateOf(Pane.CLOSED)
    /** The pane's open group. */
    var group by mutableStateOf("globe")
    var page by mutableStateOf<Page?>(null)
    var card by mutableStateOf<Card?>(null)
    var measured by mutableStateOf<Measured?>(null)
    /** Where on the profile the finger is, 0 to 1, and the height there. */
    var profileAt by mutableFloatStateOf(0.5f)
    var profileHeight by mutableStateOf<String?>(null)
    /** The area to save, in dp on the screen; null while none is chosen. */
    var area by mutableStateOf<Rect?>(null)
    /** About how large it is, whether 3D buildings are wanted, and whether it is small enough for them. */
    var areaMb by mutableIntStateOf(0)
    var areaBuildings by mutableStateOf(true)
    var areaHasRoom by mutableStateOf(true)
    var download by mutableStateOf<Download?>(null)

    var query by mutableStateOf("")
    var searching by mutableStateOf(false)
    var found by mutableStateOf<List<Found>?>(null)
    var searchError by mutableStateOf<String?>(null)
    val recent = mutableStateListOf<String>()

    /** The time shown, seconds from now. */
    var offset by mutableDoubleStateOf(0.0)
    var playing by mutableStateOf(false)
    var trip by mutableStateOf<Trip?>(null)

    /** The camera: over which place, how high (km), and which way it looks. */
    var lat by mutableDoubleStateOf(0.0)
    var lon by mutableDoubleStateOf(0.0)
    var height by mutableDoubleStateOf(12_000.0)
    var heading by mutableFloatStateOf(0f)
    /** The quick buttons under the compass; null where none is chosen. */
    var quick by mutableStateOf<List<Quick?>>(emptyList())
    /** Where the panel at the bottom begins (px in the window). */
    var panelTop by mutableFloatStateOf(Float.MAX_VALUE)
    /** The view looks where the phone points. */
    var looking by mutableStateOf(false)
    /** A road is being chosen for street view. */
    var streets by mutableStateOf(false)
    /** Street view's figure while it is dragged. */
    var man by mutableStateOf<StreetMan?>(null)
    /** The mountain view, while it is open over everything. */
    var mountains by mutableStateOf<MountainsState?>(null)
    /** The night sky, while it is open over everything. */
    var night by mutableStateOf<NightState?>(null)
    /** Street view, while it is open over everything. */
    var street by mutableStateOf<StreetState?>(null)
    var place by mutableStateOf("")
    /** The welcome of the first start is open over everything. */
    var welcome by mutableStateOf(false)
    /** The Earth is seen whole. */
    var whole by mutableStateOf(false)
    /** Another world instead of the Earth. */
    var away by mutableStateOf<Away?>(null)
    /** The Sun over that world, for the ruler of time. */
    var sun by mutableStateOf<SunThere?>(null)
    /** What is loading or wrong, under the place's name. */
    var note by mutableStateOf<String?>(null)
    var credits by mutableStateOf("")
    /** Where the title, the height scale and the panel stand (px in the window). */
    val taken = HashMap<String, android.graphics.RectF>()
    /** Bumped when layers change elsewhere, so the pane reads them again. */
    var revision by mutableIntStateOf(0)

    /** Something is open over the globe besides what is picked. */
    val opened get() = tray != Tray.NONE || pane != Pane.CLOSED || page != null

    fun leavePage() { page?.back?.invoke() ?: run { page = null } }

    /** Closes the trays and the pane; what is picked stays. */
    fun rest() {
        tray = Tray.NONE
        pane = Pane.CLOSED
        page = null
    }
}

/** What the controls ask of the activity. */
interface ChromeHost {
    fun groups(): List<LayerGroup>
    fun tools(): List<Act>
    /** Wayback's release dates, newest first, and the one shown. */
    fun wayback(): Pair<List<String>, Int>
    fun setWayback(index: Int)
    fun commands(): List<Command>
    fun search(query: String)
    fun show(found: Found)
    fun setOffset(seconds: Double, sliding: Boolean)
    fun setPlaying(on: Boolean)
    fun setHeight(km: Double)
    fun northUp()
    /** A quick button held down: what may stand there. */
    fun chooseQuick(place: Int)
    /** The blue road by a point of the screen (px): where on it the figure would stand. */
    fun roadUnder(at: Offset): Offset?
    /** The figure is let go there. */
    fun dropMan(at: Offset)
    fun locate()
    fun letGo()
    fun markProfile(share: Float)
    fun undoPoint()
    fun closeLine(closed: Boolean)
    fun setSight(on: Boolean)
    fun endMeasure()
    /** Drives along the measured line in street view. */
    fun driveLine()
    fun setArea(area: Rect?)
    fun saveArea()
    fun setAreaBuildings(on: Boolean)
    fun showCredits()
    fun openWorlds()
    fun backToEarth()
}

/** The pill's width at most, upright and lying. */
private val PILL_UPRIGHT = 420.dp
private val PILL_LYING = 480.dp

/** A button on the map, and the height scale at most and at least. */
private val MAP_BUTTON = 48.dp
private val SCALE_MOST = 390.dp
private val SCALE_LEAST = 170.dp
private val SCALE_LYING = 190.dp

/** Everything over the globe. */
@Composable
fun Chrome(ui: ChromeState, host: ChromeHost, mountains: MountainsHost? = null, night: NightHost? = null, street: StreetHost? = null) = GlobeCraftTheme {
    ui.night?.let { if (night != null) return@GlobeCraftTheme NightScreen(it, ui, host, night) }
    ui.street?.let { if (street != null) return@GlobeCraftTheme StreetScreen(it, street) }
    ui.mountains?.let { if (mountains != null) return@GlobeCraftTheme MountainScreen(it, mountains) }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val lying = maxWidth > maxHeight
        val trayMax = if (lying) maxHeight - 130.dp else maxHeight * 0.62f
        ui.area?.let { AreaFrame(it, host, DpSize(maxWidth, maxHeight)) }
        BoxWithConstraints(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
            Title(ui, host, Modifier.align(Alignment.TopStart).padding(start = 20.dp, top = if (lying) 4.dp else 6.dp, end = 120.dp).keptClear(ui, "title"))
            val barTop = if (lying) 52.dp else 72.dp
            AnimatedVisibility(
                // Tall trays would cover half the scale.
                visible = ui.pane == Pane.CLOSED && ui.page == null && ui.tray != Tray.SEARCH,
                enter = fadeIn(), exit = fadeOut(),
                modifier = Modifier.align(Alignment.TopEnd),
            ) {
                // Upright, the scale leaves room for every button above the pill at rest.
                val buttons = MAP_BUTTON * (2 + ui.quick.count { it != null })
                val scale = if (lying) SCALE_LYING else (maxHeight - barTop - buttons - 88.dp).coerceIn(SCALE_LEAST, SCALE_MOST)
                Column(horizontalAlignment = Alignment.End) {
                    // Among the planets there is no ground to be over.
                    if (ui.away?.space != true) HeightBar(ui, host, scale, Modifier.padding(top = barTop).keptClear(ui, "height"))
                    else Box(Modifier.padding(top = barTop))
                    if (ui.tray == Tray.NONE || ui.tray == Tray.TIME) SideButtons(ui, host, lying)
                }
            }
            Panel(
                ui, host,
                Modifier
                    // Left of the middle when lying: the pane fits beside it.
                    .align(if (lying) Alignment.BottomStart else Alignment.BottomCenter)
                    .imePadding()
                    .padding(start = if (lying) 64.dp else 12.dp, end = 12.dp, bottom = if (lying) 8.dp else 12.dp)
                    .widthIn(max = if (lying) PILL_LYING else PILL_UPRIGHT),
                trayMax,
            )
        }
        ui.man?.let { HeldMan(it) }
        SidePane(ui, host, maxWidth, lying)
        // Back closes the last thing opened, and at last leaves another world.
        BackHandler(enabled = ui.away != null) { host.backToEarth() }
        BackHandler(enabled = ui.area != null) { host.setArea(null) }
        BackHandler(enabled = ui.measured != null) { host.endMeasure() }
        BackHandler(enabled = ui.card != null) { host.letGo() }
        BackHandler(enabled = ui.tray != Tray.NONE) { ui.tray = Tray.NONE }
        BackHandler(enabled = ui.page != null) { ui.leavePage() }
        BackHandler(enabled = ui.pane != Pane.CLOSED) { ui.pane = if (ui.pane == Pane.FULL) Pane.SMALL else Pane.CLOSED }
        if (ui.welcome) Welcome { ui.welcome = false }
        BackHandler(enabled = ui.welcome) { ui.welcome = false }
    }
}

/** Tells the overlay where this stands, so no place name is written under it. */
fun Modifier.keptClear(ui: ChromeState, key: String) = onGloballyPositioned {
    val at = it.boundsInRoot()
    ui.taken[key] = android.graphics.RectF(at.left, at.top, at.right, at.bottom)
}

/**
 * The name of the place looked at; under it what loads or is wrong. The whole Earth's and
 * another world's name opens the list of worlds, and from another one leads a way back.
 */
@Composable
private fun Title(ui: ChromeState, host: ChromeHost, modifier: Modifier) = Column(modifier) {
    val leads = ui.whole || ui.away != null
    val label = stringResource(R.string.other_worlds)
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = if (!leads) Modifier.heightIn(min = 44.dp) else Modifier.heightIn(min = 48.dp).plainTouch(label) { host.openWorlds() },
    ) {
        Words(ui.place, 26.sp, weight = FontWeight.SemiBold, shadow = OnMap)
        if (leads) Box(Modifier.padding(start = 4.dp, top = 4.dp).rotate(90f)) { MapIcon(Icons.ON) }
    }
    if (ui.away != null) Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.offset(x = (-6).dp, y = (-8).dp).height(48.dp).plainTouch { host.backToEarth() },
    ) {
        MapIcon(Icons.BACK)
        Words(stringResource(R.string.back_to_earth), 17.sp, weight = FontWeight.Medium, shadow = OnMap)
    }
    ui.note?.let { Words(it, 16.sp, weight = FontWeight.Medium, lines = 2, shadow = OnMap, modifier = Modifier.padding(top = 2.dp)) }
}

/** My Location, the compass, and the quick buttons under it: straight on the map. */
@Composable
private fun SideButtons(ui: ChromeState, host: ChromeHost, lying: Boolean) {
    var top by remember { mutableFloatStateOf(0f) }
    val button = with(LocalDensity.current) { MAP_BUTTON.toPx() }
    val chosen = ui.quick.withIndex().filter { it.value != null }
    // A card covers the place of the last ones: as many show as fit, a view that is on first.
    val fit = if (lying) (if (top + button <= ui.panelTop) chosen.size else 0) else ((ui.panelTop - top) / button).toInt() - (if (ui.away == null) 2 else 1)
    val shown = chosen.sortedByDescending { it.value!!.mode && it.value!!.on }.take(fit.coerceAtLeast(0)).map { it.index }
    val buttons = @Composable {
        if (ui.away == null) MapButton(stringResource(R.string.locate), { host.locate() }) { MapIcon(Icons.LOCATE) }
        MapButton(stringResource(R.string.compass), { host.northUp() }) { MapCompass { ui.heading } }
        for ((place, quick) in chosen) AnimatedVisibility(visible = place in shown, enter = fadeIn(), exit = fadeOut()) {
            if (quick!!.id == STREET_QUICK && quick.on) ManButton(quick, ui, host) else QuickButton(quick) { host.chooseQuick(place) }
        }
    }
    val space = Modifier.padding(end = 4.dp).keptClear(ui, "buttons").onGloballyPositioned { top = it.positionInRoot().y }
    if (lying) Row(space, horizontalArrangement = Arrangement.End) { buttons() } else Column(space.padding(top = 6.dp)) { buttons() }
}

/** One of the user's own buttons; held down, another can be chosen. */
@Composable
fun QuickButton(quick: Quick, choose: () -> Unit) = Box(
    contentAlignment = Alignment.Center,
    modifier = Modifier
        .size(MAP_BUTTON)
        .roundTouch(held = choose, action = quick.run)
        .semantics { contentDescription = quick.name; toggleableState = ToggleableState(quick.on) },
) {
    // A view that is on stands on a light disc: a touch ends it.
    if (quick.mode && quick.on) Box(Modifier.size(40.dp).background(Light, CircleShape), Alignment.Center) { LineIcon(quick.icon.line, color = Ink) }
    else MapIcon(quick.icon.line, if (quick.on) quick.icon.fill else "")
}

@Composable
private fun MapButton(label: String, action: () -> Unit, icon: @Composable () -> Unit) = Box(
    contentAlignment = Alignment.Center,
    modifier = Modifier.size(MAP_BUTTON).roundTouch(action = action).semantics { contentDescription = label },
) { icon() }
