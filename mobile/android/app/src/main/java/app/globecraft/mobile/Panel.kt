package app.globecraft.mobile

import android.text.format.DateFormat
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

/** The pill, and what has grown out of its top: a card, a tray, a page of lines. */
@Composable
fun Panel(ui: ChromeState, host: ChromeHost, modifier: Modifier, trayMax: Dp) = Column(modifier.keptClear(ui, "panel").onGloballyPositioned { ui.panelTop = it.positionInRoot().y }) {
    Words(
        ui.credits, 12.sp, Light.copy(alpha = 0.85f), FontWeight.Medium, lines = 2, shadow = OnMap,
        modifier = Modifier
            .clickable(remember { MutableInteractionSource() }, indication = null, onClick = host::showCredits)
            .padding(start = 10.dp, end = 60.dp, bottom = 7.dp),
    )
    val shape = RoundedCornerShape(30.dp)
    Column(
        Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(Ink)
            .border(1.dp, Edge, shape)
            .opaqueToTouch()
            // From the bottom: the pill's own line stays where it is meanwhile.
            .animateContentSize(alignment = Alignment.BottomCenter),
    ) {
        val page = ui.page
        when {
            page != null -> PageTray(page, trayMax)
            ui.tray == Tray.SEARCH -> SearchTray(ui, host, trayMax)
            ui.area != null -> AreaCard(ui, host)
            ui.measured != null -> MeasureCard(ui, host)
            else -> {
                // Its own line stands over it: lying down, there is no more room than this.
                ui.card?.let { CardTray(ui, host, it, trayMax - 60.dp) }
                if (ui.tray == Tray.TIME) DayTray(ui, host)
            }
        }
        Row(Modifier.fillMaxWidth().height(60.dp), verticalAlignment = Alignment.CenterVertically) {
            when {
                page != null -> {
                    val back = page.back != null
                    IconButton(if (back) Icons.BACK else Icons.CLOSE, stringResource(if (back) R.string.back else R.string.close), 58.dp, 60.dp, 22.dp) { ui.leavePage() }
                    Words(page.title, 19.sp, weight = FontWeight.SemiBold, modifier = Modifier.weight(1f).padding(end = if (back) 0.dp else 20.dp))
                    if (back) IconButton(Icons.CLOSE, stringResource(R.string.close), 58.dp, 60.dp, 22.dp) { ui.page = null }
                }
                ui.tray == Tray.SEARCH -> SearchField(ui, host)
                ui.area != null -> AreaLine(ui, host)
                ui.measured != null -> {
                    IconButton(Icons.UNDO, stringResource(R.string.undo), 58.dp, 60.dp) { host.undoPoint() }
                    ProfileRuler(ui, host, Modifier.weight(1f))
                    WordButton(stringResource(R.string.done)) { host.endMeasure() }
                }
                else -> {
                    IconButton(Icons.SEARCH, stringResource(R.string.search), 58.dp, 60.dp) {
                        ui.rest()
                        ui.tray = Tray.SEARCH
                    }
                    TimeRuler(ui, host, Modifier.weight(1f))
                    val open = ui.pane != Pane.CLOSED
                    IconButton(if (open) Icons.CLOSE else Icons.LAYERS, stringResource(if (open) R.string.close else R.string.layers), 58.dp, 60.dp) {
                        ui.pane = if (open) Pane.CLOSED else Pane.SMALL
                    }
                }
            }
        }
    }
}

@Composable
private fun WordButton(text: String, action: () -> Unit) = Box(
    contentAlignment = Alignment.Center,
    modifier = Modifier.height(60.dp).roundTouch(action = action).padding(start = 8.dp, end = 20.dp),
) { Words(text, weight = FontWeight.SemiBold) }

/** A hairline under a tray, over the pill's own line. */
@Composable
private fun Rule() = Box(Modifier.fillMaxWidth().height(1.dp).background(Hair))

// --- Search -----------------------------------------------------------------------

@Composable
private fun RowScope.SearchField(ui: ChromeState, host: ChromeHost) = TypedField(
    ui.query, stringResource(if (ui.away == null) R.string.search else R.string.search_world),
    { ui.query = it; ui.found = null; ui.searchError = null },
    { if (ui.query.isNotBlank()) host.search(ui.query.trim()) },
) {
    // First what was typed goes, then the field.
    if (ui.query.isEmpty()) ui.tray = Tray.NONE else { ui.query = ""; ui.found = null; ui.searchError = null }
}

/** A line to search in, with the keyboard up: [go] on its key, [close] on the cross. */
@Composable
fun RowScope.TypedField(value: String, hint: String, typed: (String) -> Unit, go: () -> Unit, close: () -> Unit) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    Box(Modifier.size(58.dp, 60.dp), contentAlignment = Alignment.Center) { LineIcon(Icons.SEARCH) }
    BasicTextField(
        value = value,
        onValueChange = typed,
        singleLine = true,
        textStyle = words(18.sp),
        cursorBrush = SolidColor(Amber),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { go() }),
        decorationBox = { field ->
            if (value.isEmpty()) Words(hint, 18.sp, Faint)
            field()
        },
        modifier = Modifier.weight(1f).focusRequester(focus),
    )
    IconButton(Icons.CLOSE, stringResource(R.string.close), 58.dp, 60.dp, 22.dp, close)
}

/** Search shows at most this many of the app's own matches, and recent searches. */
private const val MAX_OWN = 5
private const val MAX_RECENT_SHOWN = 3

/** Recent searches; once typing, the app's own layers and tools, and the places found. */
@Composable
private fun SearchTray(ui: ChromeState, host: ChromeHost, trayMax: Dp) {
    val commands = remember { host.commands() }
    val typed = ui.query.trim()
    Column(Modifier.heightIn(max = trayMax).verticalScroll(rememberScrollState()).padding(start = 14.dp, end = 14.dp, top = 12.dp)) {
        if (typed.isEmpty()) {
            for (query in ui.recent.take(MAX_RECENT_SHOWN)) Hit(query, null) { ui.query = query; host.search(query) }
            return@Column
        }
        when {
            ui.searchError != null -> Note(stringResource(R.string.search_failed, ui.searchError ?: ""))
            ui.searching -> Note(stringResource(R.string.searching))
            ui.found == null -> {}
            ui.found!!.isEmpty() -> Note(stringResource(R.string.search_none, typed))
            else -> for (place in ui.found!!) {
                Hit(place.name.substringBefore(','), place.name.substringAfterLast(',', "").trim()) { ui.rest(); host.show(place) }
            }
        }
        for (command in commands.filter { matches(it.label, typed) }.sortedByDescending { startsWith(it.label, typed) }.take(MAX_OWN)) {
            val on = command.state?.invoke()
            Hit(command.label, command.kind ?: stringResource(if (on == null) R.string.tool else if (on) R.string.on else R.string.off)) {
                ui.rest()
                command.run(on != true)
            }
        }
        if (ui.found == null && !ui.searching) Hit(stringResource(R.string.search_places_for, typed), null) { host.search(typed) }
    }
}

@Composable
fun Hit(name: String, kind: String?, action: () -> Unit) = Row(
    verticalAlignment = Alignment.CenterVertically,
    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).lineTouch(action = action),
) {
    Words(name, 18.sp, lines = 2, modifier = Modifier.weight(1f))
    if (!kind.isNullOrEmpty()) Words(kind, 15.sp, Quiet, modifier = Modifier.padding(start = 12.dp))
}

@Composable
fun Note(text: String) = Words(text, 16.sp, Quiet, lines = 6, modifier = Modifier.padding(horizontal = LINE_INSET, vertical = 10.dp))

// --- Time -------------------------------------------------------------------------

@Composable
fun DayTray(ui: ChromeState, host: ChromeHost) = Column {
    Row(Modifier.fillMaxWidth().height(56.dp).padding(start = 4.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        val step = { days: Int -> host.setPlaying(false); host.setOffset(ui.offset + days * 86_400.0, sliding = false) }
        IconButton(Icons.BACK, stringResource(R.string.day_before), 44.dp, 48.dp, 20.dp) { step(-1) }
        val day = Instant.now().plusSeconds(ui.offset.toLong()).atZone(ZoneId.systemDefault())
        // In the order and with the points of the language.
        val locale = Locale.getDefault()
        val pattern = remember(locale) { DateTimeFormatter.ofPattern(DateFormat.getBestDateTimePattern(locale, "EEEdMMM"), locale) }
        Words(day.format(pattern), weight = FontWeight.Medium)
        IconButton(Icons.ON, stringResource(R.string.day_after), 44.dp, 48.dp, 20.dp) { step(1) }
        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterEnd) {
            // Back to now, once away from it.
            if (kotlin.math.abs(ui.offset) >= 60) Box(
                contentAlignment = Alignment.Center,
                modifier = Modifier.height(48.dp).clip(CircleShape).clickable { host.setPlaying(false); host.setOffset(0.0, sliding = false) }.padding(horizontal = 8.dp),
            ) { Words(stringResource(R.string.timeline_now), weight = FontWeight.SemiBold) }
        }
        PlayButton(ui.playing) { host.setPlaying(!ui.playing) }
    }
    Rule()
}

// --- What is picked ---------------------------------------------------------------

@Composable
private fun CardTray(ui: ChromeState, host: ChromeHost, card: Card, trayMax: Dp) = Column {
    val open = ui.tray == Tray.FACTS
    Row(Modifier.fillMaxWidth().height(60.dp).padding(start = 20.dp), verticalAlignment = Alignment.CenterVertically) {
        // Its glow would end in the middle of the pill: the arrow turning is answer enough.
        Column(Modifier.weight(1f).clickable(remember { MutableInteractionSource() }, null) { ui.tray = if (open) Tray.NONE else Tray.FACTS }.padding(vertical = 6.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Words(card.title, 18.sp, Amber, FontWeight.SemiBold, modifier = Modifier.weight(1f, fill = false))
                LineIcon(Icons.UP, 18.dp, Quiet, Modifier.padding(start = 4.dp).rotate(if (open) 180f else 0f))
            }
            card.sub?.let { Words(it, 15.sp, Color(0xFFC3D0D4)) }
        }
        card.main?.let { main -> Box(Modifier.padding(start = 10.dp)) { MainButton(main.label, card.mainOn, main.run) } }
        IconButton(Icons.CLOSE, stringResource(R.string.close), 52.dp, 56.dp, 22.dp) { host.letGo() }
    }
    Rule()
    if (open) {
        Column(Modifier.heightIn(max = trayMax).verticalScroll(rememberScrollState())) {
            Column(Modifier.padding(horizontal = 20.dp, vertical = 10.dp)) {
                for (line in card.lines) Words(line, 16.sp, lines = 14, modifier = Modifier.padding(vertical = 4.dp))
            }
            if (card.acts.isNotEmpty()) {
                Rule()
                ActGrid(card.acts)
            }
        }
        Rule()
    }
}

/** Things to do, two to a row. */
@Composable
private fun ActGrid(acts: List<Act>) = Column(Modifier.padding(horizontal = 10.dp, vertical = 4.dp)) {
    for (pair in acts.chunked(2)) {
        Row {
            for (act in pair) LineButton(act.label, act.icon, modifier = Modifier.weight(1f), action = act.run)
            if (pair.size == 1) Box(Modifier.weight(1f))
        }
    }
}

@Composable
private fun MeasureCard(ui: ChromeState, host: ChromeHost) = Column {
    val measured = ui.measured ?: return@Column
    val open = ui.tray == Tray.FACTS
    Row(
        Modifier.fillMaxWidth().height(60.dp).clickable { ui.tray = if (open) Tray.NONE else Tray.FACTS }.padding(horizontal = 20.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Words(if (measured.points == 0) stringResource(R.string.measure) else measured.length, 18.sp, weight = FontWeight.SemiBold)
                LineIcon(Icons.UP, 18.dp, Quiet, Modifier.padding(start = 4.dp).rotate(if (open) 180f else 0f))
            }
            Words(measured.sub ?: stringResource(R.string.measure_help), 15.sp, Color(0xFFC3D0D4))
        }
        ui.profileHeight?.let {
            Column(horizontalAlignment = Alignment.End) {
                Words(it, 18.sp, Amber, FontWeight.SemiBold)
                Words(stringResource(R.string.at_the_dot), 15.sp, Color(0xFFC3D0D4))
            }
        }
    }
    Rule()
    if (open) {
        Column(Modifier.padding(horizontal = 10.dp, vertical = 4.dp)) {
            ToggleLine(stringResource(R.string.measure_area), measured.closed, host::closeLine)
            // It reckons with the Earth's air.
            if (ui.away == null) ToggleLine(stringResource(R.string.line_of_sight), measured.sight, host::setSight)
            if (ui.away == null && measured.points > 1) LineButton(stringResource(R.string.drive_line), Icons.PLAY, action = host::driveLine)
        }
        Rule()
    }
}

// --- Saving an area ---------------------------------------------------------------

@Composable
private fun AreaCard(ui: ChromeState, host: ChromeHost) = Column {
    Column(Modifier.padding(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 12.dp)) {
        Words(stringResource(R.string.save_area), 18.sp, weight = FontWeight.SemiBold)
        Words(stringResource(R.string.save_area_help), 15.sp, Color(0xFFC3D0D4), lines = 3, modifier = Modifier.padding(top = 2.dp))
    }
    if (ui.areaHasRoom) Box(Modifier.padding(start = 10.dp, end = 10.dp, bottom = 4.dp)) {
        ToggleLine(stringResource(R.string.buildings), ui.areaBuildings, host::setAreaBuildings)
    } else if (ui.away == null) Words(stringResource(R.string.area_too_wide), 15.sp, Color(0xFFC3D0D4), lines = 2, modifier = Modifier.padding(start = 20.dp, end = 20.dp, bottom = 12.dp))
    Rule()
}

/** How large the area would be, where the ruler is, and Save. */
@Composable
private fun RowScope.AreaLine(ui: ChromeState, host: ChromeHost) {
    IconButton(Icons.CLOSE, stringResource(R.string.close), 58.dp, 60.dp, 22.dp) { host.setArea(null) }
    Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
        Words(stringResource(R.string.about_mb, ui.areaMb), weight = FontWeight.Medium)
    }
    WordButton(stringResource(R.string.save)) { host.saveArea() }
}

// --- Pages of lines ----------------------------------------------------------------

@Composable
private fun PageTray(page: Page, trayMax: Dp) = Column {
    // Another page starts at its top; the same one filled anew stays where it was.
    val scroll = androidx.compose.runtime.key(page.key) { rememberScrollState() }
    Column(Modifier.heightIn(max = trayMax).verticalScroll(scroll).padding(horizontal = 10.dp, vertical = 8.dp)) {
        for (line in page.lines) PageLine(line)
    }
    Rule()
}

@Composable
internal fun PageLine(line: Line) = when (line) {
    is Line.Heading -> Words(line.text, 20.sp, weight = FontWeight.SemiBold, modifier = Modifier.padding(horizontal = LINE_INSET).padding(top = 18.dp, bottom = 2.dp))
    is Line.Note -> Words(line.text, 15.sp, Quiet, lines = 40, modifier = Modifier.padding(horizontal = LINE_INSET, vertical = 6.dp))
    is Line.Go -> LineButton(line.act.label, line.act.icon, if (line.further) Icons.ON else null, line.value, action = line.act.run)
    is Line.Toggle -> ToggleLine(line.text, line.on, line.set)
    is Line.Slide -> SlideLine(line)
    is Line.Several -> SeveralLine(line)
    is Line.Choice -> Column {
        line.options.forEachIndexed { n, option ->
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).lineTouch(Role.RadioButton) { line.set(n) }.semantics { selected = n == line.chosen },
            ) {
                Words(option, modifier = Modifier.weight(1f), color = if (n == line.chosen) Light else Quiet)
                Box(Modifier.size(20.dp).border(1.5.dp, if (n == line.chosen) Light else Faint, CircleShape), Alignment.Center) {
                    if (n == line.chosen) Box(Modifier.size(10.dp).background(Light, CircleShape))
                }
            }
        }
    }
}

/** Short names as buttons side by side, as many to a row as fit. */
@Composable
private fun SeveralLine(line: Line.Several) = FlowRow(Modifier.padding(horizontal = LINE_INSET), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
    line.acts.forEachIndexed { n, act ->
        val chosen = n == line.chosen
        Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier
                .height(48.dp)
                .padding(vertical = 4.dp)
                .clip(CircleShape)
                .border(1.dp, if (chosen) Amber else Edge, CircleShape)
                .clickable(role = Role.Button, onClick = act.run)
                .semantics { selected = chosen }
                .padding(horizontal = 14.dp),
        ) { Words(act.label, 17.sp, if (chosen) Amber else Light, FontWeight.Medium) }
    }
}

@Composable
private fun SlideLine(line: Line.Slide) = Column(Modifier.padding(horizontal = LINE_INSET).padding(top = 8.dp)) {
    var value by remember(line.value) { mutableFloatStateOf(line.value) }
    Row {
        Words(line.text, modifier = Modifier.weight(1f))
        line.say?.let { Words(it(value), 16.sp, Quiet) }
    }
    ThinSlider(value, steps = line.steps, modifier = Modifier.semantics { contentDescription = line.text }) { value = it; line.set(it) }
    Row {
        Words(line.low, 14.sp, Quiet, modifier = Modifier.weight(1f))
        Words(line.high, 14.sp, Quiet)
    }
}

// --- Matching ---------------------------------------------------------------------

/** Text without case or accents ("Árvores" is found with "arv"). */
private fun fold(text: String) =
    java.text.Normalizer.normalize(text, java.text.Normalizer.Form.NFD).replace(Regex("\\p{M}+"), "").lowercase(Locale.ROOT)

fun startsWith(label: String, query: String) = fold(label).startsWith(fold(query))

/** Each word typed starts a word of [label]. */
fun matches(label: String, query: String): Boolean {
    val words = fold(label).split(Regex("[^\\p{L}\\p{N}]+")).filter { it.isNotEmpty() }
    val typed = fold(query).split(Regex("\\s+")).filter { it.isNotEmpty() }
    return typed.isNotEmpty() && typed.all { t -> words.any { it.startsWith(t) } }
}
