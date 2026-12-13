package app.globecraft.mobile

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import kotlin.math.roundToInt

/** The Layers page's switches on the globe and live (the layer's key and its name). */
private val GLOBE_CHIPS = listOf(
    "relief" to R.string.relief, "borders" to R.string.borders, "labels" to R.string.names,
    "sunlight" to R.string.sunlight, "night_lights" to R.string.night_lights,
    "clouds" to R.string.clouds, "stars" to R.string.stars,
)
private val LIVE_CHIPS = listOf("aircraft" to R.string.aircraft, "station" to R.string.station, "radar" to R.string.radar)

/** A map's card colours, as a small picture of it: imagery dark, streets light, topography tan. */
private fun mapColours(code: String): List<Color> = when {
    code.contains("satellite") || code.contains("imagery") || code == "esri" ->
        listOf(Color(0xFF1D3B2A), Color(0xFF2E5A7A))
    code.contains("wayback") -> listOf(Color(0xFF5A4A32), Color(0xFF8A7656))
    code.contains("topo") || code.contains("terrain") -> listOf(Color(0xFFB9A97C), Color(0xFF7FA06A))
    code.contains("dark") || code.contains("night") -> listOf(Color(0xFF15171C), Color(0xFF2A2D36))
    code.contains("plain") -> listOf(Color(0xFF2A4E6E), Color(0xFF3B6E4E))
    else -> listOf(Color(0xFFE8E4DA), Color(0xFFB8D4E8))
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun LayersPage(ui: ChromeState, host: ChromeHost) {
    // Read again whenever a layer changes (here, by search, or by a command).
    var revision by remember { mutableStateOf(0) }
    val layers = remember(ui.revision, revision) { host.layers() }
    val basemaps = remember(ui.revision, revision) { host.basemaps() }
    val set: (String, Any) -> Unit = { key, value -> host.setLayer(key, value); revision++ }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
        SectionLabel(stringResource(R.string.basemap))
        LazyRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            items((0 until basemaps.length()).map { basemaps.getJSONObject(it) }) { map ->
                val code = map.getString("code")
                val chosen = code == layers.optString("basemap")
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    modifier = Modifier.width(92.dp).clickable { set("basemap", code) },
                ) {
                    Box(
                        Modifier
                            .size(width = 92.dp, height = 64.dp)
                            .clip(RoundedCornerShape(14.dp))
                            .background(Brush.linearGradient(mapColours(code)))
                            .border(
                                if (chosen) BorderStroke(3.dp, Accent) else BorderStroke(1.dp, Color.White.copy(alpha = 0.15f)),
                                RoundedCornerShape(14.dp),
                            ),
                    )
                    Text(
                        map.getString("name"),
                        fontSize = 14.sp,
                        maxLines = 2,
                        color = if (chosen) Accent else Color.White,
                        modifier = Modifier.padding(top = 4.dp),
                    )
                }
            }
        }
        if (layers.optString("basemap") == "wayback") WaybackSlider(host)
        SectionLabel(stringResource(R.string.on_the_globe))
        ChipFlow(GLOBE_CHIPS, layers, set)
        SectionLabel(stringResource(R.string.group_live))
        ChipFlow(LIVE_CHIPS, layers, set)
        layers.optString("aircraft_error").takeIf { it.isNotEmpty() && it != "null" && layers.optBoolean("aircraft") }?.let {
            Text(it, fontSize = 13.sp, color = Color.White.copy(alpha = 0.7f))
        }
        // Buildings and trees together: what shows close up.
        SectionLabel(stringResource(R.string.close_up))
        Surface(shape = RoundedCornerShape(16.dp), color = Color.White.copy(alpha = 0.06f), modifier = Modifier.fillMaxWidth()) {
            Column(Modifier.padding(horizontal = 14.dp)) {
                for ((key, label) in listOf("buildings" to R.string.buildings, "trees" to R.string.trees)) {
                    SwitchRow(stringResource(label), layers.optBoolean(key)) { set(key, it) }
                }
            }
        }
        Spacer(Modifier.height(10.dp))
        host.tools().firstOrNull()?.let { more -> Chip(more.label, more.icon) { more.run(true) } }
        Text(
            layers.optString("credits"),
            fontSize = 12.sp,
            color = Color.White.copy(alpha = 0.55f),
            modifier = Modifier.padding(vertical = 12.dp),
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ChipFlow(chips: List<Pair<String, Int>>, layers: JSONObject, set: (String, Any) -> Unit) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((key, label) in chips) {
            val on = layers.optBoolean(key)
            FilterChip(
                selected = on,
                onClick = { set(key, !on) },
                label = { Text(stringResource(label), fontSize = 16.sp) },
                colors = FilterChipDefaults.filterChipColors(
                    containerColor = Color.White.copy(alpha = 0.06f),
                    labelColor = Color.White,
                    selectedContainerColor = Accent.copy(alpha = 0.28f),
                    selectedLabelColor = Color.White,
                ),
                modifier = Modifier.heightIn(min = 48.dp),
            )
        }
    }
}

@Composable
fun SwitchRow(label: String, on: Boolean, changed: (Boolean) -> Unit) {
    var checked by remember(on) { mutableStateOf(on) }
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable { checked = !checked; changed(checked) },
    ) {
        Text(label, fontSize = 16.sp, color = Color.White, modifier = Modifier.weight(1f))
        Switch(
            checked = checked,
            onCheckedChange = { checked = it; changed(it) },
            colors = SwitchDefaults.colors(checkedTrackColor = Accent.copy(alpha = 0.6f), checkedThumbColor = Accent),
        )
    }
}

/** Wayback's releases on a slider, old on the left, newest on the right. */
@Composable
private fun WaybackSlider(host: ChromeHost) {
    val wayback = remember { host.wayback() }
    val dates = wayback.optJSONArray("dates")
    if (dates == null || dates.length() < 2) {
        Text(stringResource(R.string.wayback_loading), fontSize = 14.sp, color = Color.White.copy(alpha = 0.7f))
        return
    }
    val last = dates.length() - 1
    var position by remember { mutableFloatStateOf((last - wayback.optInt("index")).toFloat()) }
    val index = last - position.roundToInt()
    Text(dates.optString(index), fontSize = 16.sp, color = Color.White, modifier = Modifier.padding(top = 10.dp))
    Slider(
        value = position,
        onValueChange = { position = it },
        onValueChangeFinished = { host.setWayback(last - position.roundToInt()) },
        valueRange = 0f..last.toFloat(),
        steps = (last - 1).coerceAtLeast(0),
    )
}

/**
 * The Time page: a strip to swipe sideways (the hours slide under a fixed mark, a
 * quarter hour at a time), the time it sets in large type, Play and Now.
 */
@Composable
fun TimePage(ui: ChromeState, host: ChromeHost) {
    val view = LocalView.current
    var dragged by remember { mutableFloatStateOf(0f) }
    Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.fillMaxSize().padding(top = 8.dp)) {
        Text(timeLabel(ui.minutes), fontSize = 28.sp, color = Color.White)
        Text(stringResource(R.string.timeline_description), fontSize = 14.sp, color = Color.White.copy(alpha = 0.6f))
        Spacer(Modifier.height(18.dp))
        Box(
            Modifier
                .fillMaxWidth()
                .height(88.dp)
                .clip(RoundedCornerShape(18.dp))
                .background(Color.White.copy(alpha = 0.06f))
                .draggable(
                    rememberDraggableState { delta ->
                        // Right to the past, left to the future, as the hours slide.
                        dragged -= delta
                        val steps = (dragged / STRIP_PX_PER_STEP).toInt()
                        if (steps != 0) {
                            dragged -= steps * STRIP_PX_PER_STEP
                            val before = ui.minutes
                            host.setMinutes(ui.minutes + steps * TIMELINE_STEP_MINUTES)
                            if ((before < 0) != (ui.minutes < 0) || ui.minutes == 0) {
                                view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                            }
                        }
                    },
                    Orientation.Horizontal,
                ),
        ) {
            Canvas(Modifier.fillMaxSize()) {
                val middle = size.width / 2
                val stepPx = STRIP_PX_PER_STEP
                // Quarter hours as short ticks, hours tall, the day's start taller.
                val first = -(middle / stepPx).toInt() - 1
                val last = (middle / stepPx).toInt() + 1
                val now = java.util.Calendar.getInstance()
                val minuteOfDay = now.get(java.util.Calendar.HOUR_OF_DAY) * 60 + now.get(java.util.Calendar.MINUTE)
                for (k in first..last) {
                    val minutesAt = ui.minutes + k * TIMELINE_STEP_MINUTES
                    val ofDay = Math.floorMod(minuteOfDay + minutesAt, 24 * 60)
                    val x = middle + k * stepPx - (dragged % stepPx)
                    val quarter = (ofDay / TIMELINE_STEP_MINUTES)
                    val tall = when {
                        quarter == 0 -> 0.8f
                        quarter % 4 == 0 -> 0.5f
                        else -> 0.22f
                    }
                    val top = size.height * (1 - tall) / 2
                    drawLine(Color.White.copy(alpha = if (tall > 0.3f) 0.8f else 0.35f), Offset(x, top), Offset(x, size.height - top), strokeWidth = 3f)
                }
                drawLine(Accent, Offset(middle, 6f), Offset(middle, size.height - 6f), strokeWidth = 8f)
            }
        }
        Spacer(Modifier.height(18.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Chip(
                stringResource(if (ui.playing) R.string.timeline_pause else R.string.timeline_play),
                if (ui.playing) R.drawable.ic_pause else R.drawable.ic_play,
                selected = ui.playing,
            ) { host.setPlaying(!ui.playing) }
            Chip(stringResource(R.string.timeline_now), selected = false) {
                host.setPlaying(false)
                host.setMinutes(0)
            }
        }
    }
}

/** The strip's spacing: pixels per quarter hour. */
private const val STRIP_PX_PER_STEP = 28f

/** The Places page: search, my places (a tap flies there, a long press removes), files. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun PlacesPage(ui: ChromeState, host: ChromeHost) {
    var revision by remember { mutableStateOf(0) }
    val places = remember(ui.revision, revision) { host.myPlaces() }
    LazyColumn(Modifier.fillMaxSize()) {
        item {
            Spacer(Modifier.height(8.dp))
            Chip(stringResource(R.string.search_hint), R.drawable.ic_search) { ui.searchOpen = true }
        }
        if (ui.recent.isNotEmpty()) {
            item { SectionLabel(stringResource(R.string.search_recent)) }
            items(ui.recent.toList()) { query ->
                ListRow(query, R.drawable.ic_search) {
                    ui.query = query
                    ui.searchOpen = true
                    host.search(query)
                }
            }
        }
        item { SectionLabel(stringResource(R.string.my_places)) }
        if (places.length() == 0) {
            item { Text(stringResource(R.string.my_places_none), fontSize = 15.sp, color = Color.White.copy(alpha = 0.7f)) }
        }
        items((0 until places.length()).toList()) { n ->
            val name = places.getJSONObject(n).optString("name")
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 52.dp)
                    .combinedClickable(
                        onClick = { host.showMyPlace(n) },
                        onLongClick = { host.removeMyPlace(n, name); revision++ },
                    ),
            ) {
                Icon(painterResource(R.drawable.ic_bookmark), null, tint = Accent, modifier = Modifier.size(22.dp))
                Text(name, fontSize = 16.sp, color = Color.White, modifier = Modifier.padding(start = 14.dp))
            }
        }
        item { Spacer(Modifier.height(16.dp)) }
    }
}

/** The Tools page: every tool a tile, two to a row (three in landscape). */
@Composable
fun ToolsPage(host: ChromeHost, closeSheet: () -> Unit) {
    val tools = remember { host.tools() }
    LazyVerticalGrid(
        columns = GridCells.Adaptive(150.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
        modifier = Modifier.fillMaxSize().padding(top = 8.dp),
    ) {
        items(tools) { tool ->
            var on by remember { mutableStateOf(tool.state?.invoke() ?: false) }
            Surface(
                shape = RoundedCornerShape(18.dp),
                color = if (tool.state != null && on) Accent.copy(alpha = 0.25f) else Color.White.copy(alpha = 0.06f),
                modifier = Modifier.height(84.dp).clickable {
                    if (tool.state != null) {
                        on = !on
                        tool.run(on)
                    } else {
                        closeSheet()
                        tool.run(true)
                    }
                },
            ) {
                Column(verticalArrangement = Arrangement.Center, modifier = Modifier.padding(horizontal = 14.dp)) {
                    Icon(painterResource(if (tool.icon != 0) tool.icon else R.drawable.ic_more), null, tint = Accent, modifier = Modifier.size(24.dp))
                    Spacer(Modifier.height(6.dp))
                    Text(tool.label, fontSize = 16.sp, color = Color.White, maxLines = 2)
                }
            }
        }
    }
}

@Composable
private fun ListRow(text: String, icon: Int, action: () -> Unit) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(onClick = action),
    ) {
        Icon(painterResource(icon), null, tint = Color.White.copy(alpha = 0.7f), modifier = Modifier.size(22.dp))
        Text(text, fontSize = 16.sp, color = Color.White, modifier = Modifier.padding(start = 14.dp), maxLines = 2)
    }
}

/**
 * Search, filling the screen so the keyboard covers nothing: the app's own switches and
 * tools that match as you type (Command Search), recent searches, and the places found
 * once the search is sent.
 */
@Composable
fun SearchScreen(ui: ChromeState, host: ChromeHost) {
    val focus = remember { FocusRequester() }
    val commands = remember { host.commands() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    Surface(color = Color(0xFF16171B), modifier = Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing).imePadding()) {
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(8.dp)) {
                IconButton(onClick = { ui.searchOpen = false }, modifier = Modifier.size(48.dp)) {
                    Icon(painterResource(R.drawable.ic_close), stringResource(R.string.close), tint = Color.White)
                }
                TextField(
                    value = ui.query,
                    onValueChange = { ui.query = it; ui.found = null; ui.searchError = null },
                    placeholder = { Text(stringResource(R.string.search_hint), fontSize = 16.sp) },
                    singleLine = true,
                    textStyle = androidx.compose.ui.text.TextStyle(fontSize = 17.sp, color = Color.White),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                    keyboardActions = KeyboardActions(onSearch = { if (ui.query.isNotBlank()) host.search(ui.query.trim()) }),
                    colors = TextFieldDefaults.colors(
                        focusedContainerColor = Color(0xFF26282E),
                        unfocusedContainerColor = Color(0xFF26282E),
                        focusedIndicatorColor = Color.Transparent,
                        unfocusedIndicatorColor = Color.Transparent,
                        cursorColor = Accent,
                    ),
                    shape = RoundedCornerShape(24.dp),
                    modifier = Modifier.weight(1f).focusRequester(focus),
                )
            }
            val typed = ui.query.trim()
            val matching = if (typed.isEmpty()) emptyList() else commands.filter { matches(it.label, typed) }.take(MAX_COMMANDS_FOUND)
            LazyColumn(Modifier.fillMaxSize().padding(horizontal = 16.dp)) {
                if (typed.isEmpty() && ui.recent.isNotEmpty()) {
                    item { SectionLabel(stringResource(R.string.search_recent)) }
                    items(ui.recent.toList()) { query ->
                        ListRow(query, R.drawable.ic_search) { ui.query = query; host.search(query) }
                    }
                }
                if (matching.isNotEmpty()) {
                    item { SectionLabel(stringResource(R.string.in_app)) }
                    items(matching) { command ->
                        val state = command.state
                        if (state != null) {
                            SwitchRow(command.label, state()) { command.run(it) }
                        } else {
                            ListRow(command.label, if (command.icon != 0) command.icon else R.drawable.ic_more) {
                                ui.searchOpen = false
                                command.run(true)
                            }
                        }
                    }
                }
                if (typed.isNotEmpty()) {
                    item { SectionLabel(stringResource(R.string.places)) }
                    val found = ui.found
                    when {
                        ui.searchError != null -> item { Note(stringResource(R.string.search_failed, ui.searchError ?: "")) }
                        ui.searching -> item { Note(stringResource(R.string.searching)) }
                        found == null -> item {
                            ListRow(stringResource(R.string.search_places_for, typed), R.drawable.ic_search) { host.search(typed) }
                        }
                        found.isEmpty() -> item { Note(stringResource(R.string.search_none, typed)) }
                        else -> items(found) { place ->
                            ListRow(place.name, R.drawable.ic_my_location) {
                                ui.searchOpen = false
                                host.show(place)
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Note(text: String) {
    Text(text, fontSize = 15.sp, color = Color.White.copy(alpha = 0.75f), modifier = Modifier.padding(vertical = 8.dp))
}

/** Command Search shows at most this many of the app's own matches. */
private const val MAX_COMMANDS_FOUND = 8

/** Text without case or accents ("Árvores" is found with "arv"). */
private fun fold(text: String) =
    java.text.Normalizer.normalize(text, java.text.Normalizer.Form.NFD).replace(Regex("\\p{M}+"), "").lowercase(java.util.Locale.ROOT)

/** Each word typed starts a word of [label]. */
fun matches(label: String, query: String): Boolean {
    val words = fold(label).split(Regex("[^\\p{L}\\p{N}]+")).filter { it.isNotEmpty() }
    val typed = fold(query).split(Regex("\\s+")).filter { it.isNotEmpty() }
    return typed.isNotEmpty() && typed.all { t -> words.any { it.startsWith(t) } }
}
