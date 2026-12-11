package app.globecraft.mobile

import android.Manifest
import android.app.Activity
import android.app.ActivityManager
import android.content.ComponentCallbacks2
import android.content.ComponentName
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.content.res.ColorStateList
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.View
import android.view.WindowInsets
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.SeekBar
import android.widget.Switch
import android.widget.TextView
import android.widget.Toast
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.text.DateFormat
import java.text.Normalizer
import java.util.Date
import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * The phone's screen (mobile plan, Phase 2): the globe full screen with its borders,
 * names and markers; the search box on top; Layers, compass and My Location buttons;
 * a slim timeline for the sun; and a bottom sheet for results, layers, a place's
 * details, the space station's passes, opened places and settings.
 */
class MainActivity : Activity() {
    private var handle = 0L
    private lateinit var globe: Globe
    private var globeView: GlobeView? = null
    private lateinit var overlay: OverlayView
    private lateinit var sheet: Sheet
    private lateinit var search: EditText
    private lateinit var searchCard: FrameLayout
    private lateinit var buttons: LinearLayout
    private lateinit var compass: ImageButton
    private lateinit var locateButton: ImageButton
    private lateinit var timeline: LinearLayout
    private lateinit var timelineLabel: TextView
    private lateinit var timelineBar: SeekBar
    private lateinit var stats: TextView
    private lateinit var sensors: Sensors
    private val main = Handler(Looper.getMainLooper())
    private val density get() = resources.displayMetrics.density
    private var insetTop = 0
    private var insetBottom = 0

    /** The map turns with the phone (a second tap on My Location). */
    private var compassFollow = false
    /** The view looks where the phone points (Settings). */
    private var lookAround = false
    /** Look-around's start: the phone's heading then, and the view's. */
    private var lookFrom = Float.NaN
    private var lookBase = 0f
    private var followTilt = 0f
    private var located = false
    /** A tap on My Location waits for the first position. */
    private var locateWhenFound = false
    private var lastMessagePoll = 0L

    private fun dp(value: Float) = (value * density).toInt()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.setDecorFitsSystemWindows(false)
        val memory = ActivityManager.MemoryInfo().also {
            getSystemService(ActivityManager::class.java).getMemoryInfo(it)
        }.totalMem
        handle = GlobeNative.create(applicationContext, filesDir.absolutePath, memory, Locale.getDefault().toLanguageTag())
        val root = FrameLayout(this)
        if (handle == 0L) {
            root.addView(TextView(this).apply {
                text = getString(R.string.start_failed)
                setTextColor(Color.WHITE)
                gravity = Gravity.CENTER
            })
            setContentView(root)
            return
        }
        globe = Globe(handle)
        // The layers as they were last time.
        prefs().getString("layers", null)?.let { saved ->
            // Layers saved before trees had their own switch: trees came with buildings.
            val layers = JSONObject(saved)
            if (!layers.has("trees")) layers.put("trees", layers.optBoolean("buildings"))
            GlobeNative.call(handle, "set_layers", layers.toString())
        }
        prefs().getStringSet("extras", emptySet())?.forEach { globe.call("set_extra", "id" to it, "on" to true) }
        prefs().getString("wayback", null)?.toIntOrNull()?.let { globe.call("set_wayback", "index" to it) }
        prefs().getString("globe", null)?.let { GlobeNative.call(handle, "set_globe_options", it) }
        // Terrain models, the seafloor and surface models as switched last time.
        prefs().getString("terrain", null)?.let { saved ->
            val terrain = JSONObject(saved)
            for (code in terrain.keys()) globe.call("set_terrain", "code" to code, "on" to terrain.getBoolean(code))
        }
        sensors = Sensors(this)
        val view = GlobeView(this, handle)
        globeView = view
        root.addView(view)
        overlay = OverlayView(this)
        root.addView(overlay)
        view.onFrame = ::frameShown
        view.onMoved = ::globeMoved
        view.onLongPress = ::showPlace
        view.onTap = ::tapMarker
        view.onTick = ::pollMessages

        stats = TextView(this).apply {
            setTextColor(Color.WHITE)
            setBackgroundColor(Color.argb(140, 0, 0, 0))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
            setPadding(dp(8f), dp(4f), dp(8f), dp(4f))
            visibility = View.GONE
            setOnClickListener { shareText(GlobeNative.log() ?: "No log.", "GlobeCraft log") }
        }
        view.onStats = { stats.text = it }
        root.addView(stats, FrameLayout.LayoutParams(-2, -2, Gravity.TOP or Gravity.START))

        searchCard = buildSearch()
        root.addView(searchCard, FrameLayout.LayoutParams(-1, dp(52f), Gravity.TOP))
        buttons = buildButtons()
        root.addView(buttons, FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM or Gravity.END))
        timeline = buildTimeline()
        root.addView(timeline, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))

        sheet = Sheet(this) {
            globe.call("clear_pin")
            // Closing the sheet ends measuring too.
            if (measuring) {
                measuring = false
                globe.call("measure_clear")
            }
            refreshMarkers()
        }
        sheet.onMoved = { placeFloating() }
        sheet.onHeight = { h -> backCloses(h != Sheet.Height.HIDDEN) }
        root.addView(sheet, FrameLayout.LayoutParams(-1, -1))

        root.setOnApplyWindowInsetsListener { _, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            insetTop = bars.top
            insetBottom = bars.bottom
            (searchCard.layoutParams as FrameLayout.LayoutParams).setMargins(bars.left + dp(12f), bars.top + dp(8f), bars.right + dp(12f), 0)
            (stats.layoutParams as FrameLayout.LayoutParams).setMargins(bars.left + dp(12f), bars.top + dp(64f), 0, 0)
            (buttons.layoutParams as FrameLayout.LayoutParams).rightMargin = bars.right + dp(12f)
            (timeline.layoutParams as FrameLayout.LayoutParams).setMargins(bars.left + dp(12f), 0, bars.right + dp(84f), 0)
            sheet.bottomInset = bars.bottom
            searchCard.requestLayout(); stats.requestLayout()
            placeFloating()
            insets
        }
        setContentView(root)

        sensors.onLocation = { location ->
            globe.call("set_location", "lat" to location.latitude, "lon" to location.longitude, "accuracy" to location.accuracy.toDouble())
            if (locateWhenFound) {
                locateWhenFound = false
                globe.call("locate")
                located = true
                view.resume()
            }
            refreshMarkers()
        }
        sensors.onOrientation = { heading, pitch, roll ->
            when {
                lookAround -> {
                    // Relative to where look-around started: turning the phone turns the
                    // view (a little more than the turn), and tilting it sideways too.
                    if (lookFrom.isNaN()) {
                        lookFrom = heading
                        lookBase = globe.call("camera")?.let { JSONObject(it).optDouble("heading") }?.toFloat() ?: 0f
                    }
                    var turned = heading - lookFrom
                    if (turned > 180) turned -= 360
                    if (turned < -180) turned += 360
                    val view = lookBase + turned * LOOK_TURN_GAIN + roll * LOOK_ROLL_GAIN
                    globe.call("look", "heading" to ((view % 360 + 360) % 360).toDouble(), "pitch" to pitch.toDouble())
                }
                compassFollow -> globe.call("look", "heading" to heading.toDouble(), "pitch" to followTilt.toDouble())
            }
            view.resume()
            updateCompass()
        }
        sensors.onMetered = { metered -> main.post { globe.call("metered", "on" to metered); view.resume() } }
        handleIntent(intent)
    }

    // --- Building the screen -------------------------------------------------------

    private fun card(radius: Float = 26f) = GradientDrawable().apply {
        setColor(Color.argb(235, 32, 33, 38)); cornerRadius = radius * density
    }

    private fun buildSearch(): FrameLayout {
        val box = FrameLayout(this).apply { background = card(); elevation = 6 * density }
        val icon = ImageButton(this).apply {
            setImageResource(R.drawable.ic_search); background = null
            contentDescription = getString(R.string.search_hint)
            setOnClickListener { runSearch() }
        }
        box.addView(icon, FrameLayout.LayoutParams(dp(48f), -1, Gravity.START))
        search = EditText(this).apply {
            hint = getString(R.string.search_hint)
            setHintTextColor(Color.argb(150, 255, 255, 255))
            setTextColor(Color.WHITE)
            background = null
            isSingleLine = true
            inputType = InputType.TYPE_CLASS_TEXT
            imeOptions = EditorInfo.IME_ACTION_SEARCH
            setOnEditorActionListener { _, action, event ->
                if (action == EditorInfo.IME_ACTION_SEARCH || event?.keyCode == KeyEvent.KEYCODE_ENTER) {
                    runSearch(); true
                } else false
            }
        }
        box.addView(search, FrameLayout.LayoutParams(-1, -1).apply { marginStart = dp(48f); marginEnd = dp(52f) })
        val settings = ImageButton(this).apply {
            setImageResource(R.drawable.ic_settings); background = null
            contentDescription = getString(R.string.settings)
            setOnClickListener { showSettings() }
        }
        box.addView(settings, FrameLayout.LayoutParams(dp(48f), -1, Gravity.END))
        return box
    }

    private fun roundButton(icon: Int, description: Int, action: () -> Unit) = ImageButton(this).apply {
        setImageResource(icon)
        background = GradientDrawable().apply { shape = GradientDrawable.OVAL; setColor(Color.argb(235, 32, 33, 38)) }
        elevation = 6 * density
        contentDescription = getString(description)
        setOnClickListener { action() }
    }

    private fun buildButtons(): LinearLayout {
        val column = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val size = dp(52f)
        val gap = dp(12f)
        val layers = roundButton(R.drawable.ic_layers, R.string.layers) { showLayers() }
        compass = roundButton(R.drawable.ic_compass, R.string.compass) { northUp() }
        locateButton = roundButton(R.drawable.ic_my_location, R.string.locate) { locate() }
        for (button in listOf(layers, compass, locateButton)) {
            column.addView(button, LinearLayout.LayoutParams(size, size).apply { bottomMargin = gap })
        }
        return column
    }

    private fun buildTimeline(): LinearLayout {
        val bar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = card(20f)
            elevation = 6 * density
            setPadding(dp(14f), 0, dp(6f), 0)
            contentDescription = getString(R.string.timeline_description)
        }
        timelineLabel = TextView(this).apply {
            setTextColor(Color.WHITE); setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            text = getString(R.string.timeline_now)
            minWidth = dp(64f)
            setOnClickListener { timelineBar.progress = TIMELINE_STEPS / 2 }
        }
        bar.addView(timelineLabel)
        timelineBar = SeekBar(this).apply {
            max = TIMELINE_STEPS
            progress = TIMELINE_STEPS / 2
            contentDescription = getString(R.string.timeline_description)
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(s: SeekBar, value: Int, fromUser: Boolean) {
                    val minutes = (value - TIMELINE_STEPS / 2) * TIMELINE_STEP_MINUTES
                    globe.call("time_offset", "secs" to minutes * 60.0)
                    timelineLabel.text = if (minutes == 0) getString(R.string.timeline_now) else
                        DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(System.currentTimeMillis() + minutes * 60_000L))
                    if (minutes == 0 && fromUser) s.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                    globeView?.resume()
                }
                override fun onStartTrackingTouch(s: SeekBar) {}
                override fun onStopTrackingTouch(s: SeekBar) {}
            })
        }
        bar.addView(timelineBar, LinearLayout.LayoutParams(0, dp(44f), 1f))
        playButton = ImageButton(this).apply {
            setImageResource(R.drawable.ic_play)
            background = null
            contentDescription = getString(R.string.timeline_play)
            setOnClickListener { setPlaying(!playing) }
        }
        bar.addView(playButton, LinearLayout.LayoutParams(dp(44f), dp(44f)))
        return bar
    }

    /** The timeline plays: an hour of sun a second, round the day it spans. */
    private var playing = false
    private lateinit var playButton: ImageButton
    private val play = object : Runnable {
        override fun run() {
            timelineBar.progress = (timelineBar.progress + 1) % (TIMELINE_STEPS + 1)
            main.postDelayed(this, PLAY_STEP_MS)
        }
    }

    private fun setPlaying(on: Boolean) {
        playing = on
        main.removeCallbacks(play)
        if (on) main.postDelayed(play, PLAY_STEP_MS)
        playButton.setImageResource(if (on) R.drawable.ic_pause else R.drawable.ic_play)
        playButton.contentDescription = getString(if (on) R.string.timeline_pause else R.string.timeline_play)
    }

    /** The buttons and the timeline ride on the sheet's top, or the screen's bottom. */
    private fun placeFloating() {
        val parentHeight = (sheet.parent as? View)?.height ?: return
        val sheetTop = if (sheet.height == Sheet.Height.HIDDEN) parentHeight.toFloat() else sheet.translationY
        val floor = minOf(sheetTop, parentHeight.toFloat() - insetBottom)
        val lift = parentHeight - floor + dp(12f)
        timeline.translationY = -lift
        buttons.translationY = -(lift + dp(56f)) // above the timeline
        // Keep the buttons below the search box when the sheet is high.
        val visible = floor > insetTop + dp(260f)
        buttons.visibility = if (visible) View.VISIBLE else View.INVISIBLE
        timeline.visibility = if (visible) View.VISIBLE else View.INVISIBLE
    }

    // --- The globe's events --------------------------------------------------------

    private fun frameShown() {
        overlay.update(GlobeNative.lines(handle), globe.call("labels"), globe.call("markers"), globe.call("paths"))
        updateCompass()
    }

    private fun globeMoved() {
        if (compassFollow || lookAround) {
            // A finger on the globe takes over from the sensors.
            compassFollow = false
            if (!lookAround) sensors.stopOrientation()
        }
        updateCompass()
    }

    private fun refreshMarkers() {
        overlay.updateMarkers(globe.call("markers"), globe.call("paths"))
    }

    private fun updateCompass() {
        val camera = globe.call("camera")?.let { JSONObject(it) } ?: return
        compass.rotation = -camera.optDouble("heading").toFloat()
        val tilted = camera.optDouble("tilt") > 1
        val turned = abs(((camera.optDouble("heading") + 180) % 360) - 180) > 1
        compass.alpha = if (tilted || turned || compassFollow) 1f else 0.6f
    }

    /** Collects the Rust side's answers (search, passes, places) and progress. */
    private fun pollMessages() {
        while (true) {
            val message = globe.call("message") ?: break
            val json = runCatching { JSONObject(message) }.getOrNull() ?: continue
            when {
                json.has("query") -> showResults(json)
                json.has("passes") -> showPasses(json)
                json.has("places") -> showPlaces(json.getJSONArray("places"), json.optJSONArray("tours"))
                json.has("board") -> showBoard(json.getJSONObject("board"))
                json.has("kml_error") -> toast(getString(R.string.kml_failed, json.getString("kml_error")))
            }
        }
        val now = System.currentTimeMillis()
        if (now - lastMessagePoll > 500) {
            lastMessagePoll = now
            showDownloadStatus()
        }
    }

    // --- Search ----------------------------------------------------------------------

    /**
     * The search box finds the app's own switches and tools by name too (Command
     * Search), shown at once above the places, which come when the search answers.
     */
    private var placesBox: LinearLayout? = null

    private fun runSearch() {
        val query = search.text.toString().trim()
        if (query.isEmpty()) return
        hideKeyboard()
        if (query.startsWith("globecraft://")) {
            val opened = globe.call("open_link", "text" to query)?.let { JSONObject(it).optBoolean("ok") } == true
            if (opened) { globeView?.resume(); return }
        }
        globe.call("search", "q" to query)
        val found = commands().filter { matches(it.label, query) }.take(MAX_COMMANDS_FOUND)
        val content = sheet.open(getString(R.string.results), if (found.isEmpty()) Sheet.Height.PEEK else Sheet.Height.HALF)
        if (found.isNotEmpty()) {
            content.addView(section(getString(R.string.in_app)))
            for (command in found) content.addView(command.view())
            content.addView(section(getString(R.string.places)))
        }
        val box = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        box.addView(note(getString(R.string.searching)))
        content.addView(box)
        placesBox = box
        globeView?.resume()
    }

    private fun showResults(answer: JSONObject) {
        // The places go under the app's own matches when that search is still shown.
        val box = placesBox?.takeIf { it.parent === sheet.content && sheet.height != Sheet.Height.HIDDEN }
            ?: sheet.open(getString(R.string.results), Sheet.Height.HALF)
        placesBox = null
        box.removeAllViews()
        // A search with none of the app's own matches waited at the peek.
        if (sheet.height == Sheet.Height.PEEK) sheet.moveTo(Sheet.Height.HALF)
        if (answer.has("error")) {
            box.addView(note(getString(R.string.search_failed, answer.getString("error"))))
            return
        }
        val results = answer.optJSONArray("results") ?: JSONArray()
        if (results.length() == 0) {
            box.addView(note(getString(R.string.search_none, answer.optString("query"))))
            return
        }
        for (n in 0 until results.length()) {
            val result = results.getJSONObject(n)
            box.addView(row(result.getString("name")) {
                globe.call("fly_to", "lat" to result.getDouble("lat"), "lon" to result.getDouble("lon"), "alt" to result.getDouble("alt"))
                sheet.open(result.getString("name").substringBefore(','), Sheet.Height.PEEK)
                globeView?.resume()
            })
        }
    }

    /** Something the app does, found by its name: a switch, or a tool that opens. */
    private inner class Command(
        val label: String,
        val icon: Int = 0,
        val state: (() -> Boolean)? = null,
        val run: (Boolean) -> Unit,
    ) {
        fun view(): View = if (state != null) switch(label, state.invoke()) { run(it) } else toolRow(icon, label) { run(true) }
    }

    /** Everything Command Search can find, in the app's language. */
    private fun commands(): List<Command> {
        val list = mutableListOf<Command>()
        val layers = globe.call("layers")?.let { JSONObject(it) } ?: JSONObject()
        for ((key, label) in GLOBE_LAYERS + LIVE_LAYERS + CLOSE_UP_LAYERS) {
            list += Command(getString(label), state = { layers.optBoolean(key) }) { on -> keepLiveMoving(setLayer(key, on)) }
        }
        val basemaps = JSONArray(globe.call("basemaps") ?: "[]")
        for (n in 0 until basemaps.length()) {
            val map = basemaps.getJSONObject(n)
            list += Command(getString(R.string.map_named, map.getString("name")), R.drawable.ic_layers) {
                setLayer("basemap", map.getString("code")); showLayers()
            }
        }
        val catalogue = JSONArray(globe.call("catalogue") ?: "[]")
        for (n in 0 until catalogue.length()) {
            val entry = catalogue.getJSONObject(n)
            list += Command(entry.optString("name"), state = { entry.optBoolean("on") }) { on -> setExtra(entry.getString("id"), on) }
        }
        val options = JSONObject(globe.call("globe_options") ?: "{}")
        for ((key, label) in GLOBE_OPTIONS) {
            list += Command(getString(label), state = { options.optBoolean(key, key == "atmosphere") }) { on -> setGlobeOption(key, on) }
        }
        for ((code, label) in listOf("seafloor" to R.string.seafloor, "surface" to R.string.surface_models)) {
            list += Command(getString(label), state = { options.optBoolean(code) }) { on -> setTerrain(code, on) }
        }
        val terrain = JSONArray(globe.call("terrain_sources") ?: "[]")
        for (n in 0 until terrain.length()) {
            val source = terrain.getJSONObject(n)
            list += Command(source.optString("name"), state = { source.optBoolean("on") }) { on -> setTerrain(source.getString("code"), on) }
        }
        list += Command(getString(R.string.look_around), state = { lookAround }) { on -> setLookAround(on) }
        list += Command(getString(R.string.statistics), state = { stats.visibility == View.VISIBLE }) { on ->
            stats.visibility = if (on) View.VISIBLE else View.GONE
        }
        for (tool in tools() + listOf(
            Command(getString(R.string.settings), R.drawable.ic_settings) { showSettings() },
            Command(getString(R.string.terrain_models), R.drawable.ic_terrain) { showTerrainModels() },
            Command(getString(R.string.locate), R.drawable.ic_my_location) { sheet.hide(); locate() },
            Command(getString(R.string.compass), R.drawable.ic_compass) { sheet.hide(); northUp() },
            Command(getString(R.string.timeline_play), R.drawable.ic_play) { sheet.hide(); setPlaying(true) },
        ) + shares()) list += tool
        return list
    }

    /** The Layers sheet's tools. */
    private fun tools() = listOf(
        Command(getString(R.string.more_layers), R.drawable.ic_more) { showCatalogue() },
        Command(getString(R.string.measure), R.drawable.ic_ruler) { startMeasure() },
        Command(getString(R.string.my_places), R.drawable.ic_bookmark) { showMyPlaces() },
        Command(getString(R.string.passes_button), R.drawable.ic_orbit) { askPasses() },
        Command(getString(R.string.open_kml), R.drawable.ic_file) { pickKml() },
        Command(getString(R.string.offline_download), R.drawable.ic_download) { downloadArea() },
    )

    /** Settings' ways to share. */
    private fun shares() = listOf(
        Command(getString(R.string.share_view), R.drawable.ic_share) { globe.call("share_text")?.let { shareText(it, "GlobeCraft") } },
        Command(getString(R.string.share_picture), R.drawable.ic_picture) { sharePicture() },
        Command(getString(R.string.share_log), R.drawable.ic_log) { shareText(GlobeNative.log() ?: "No log.", "GlobeCraft log") },
    )

    /** Text without case or accents ("Árvores" finds with "arv"). */
    private fun fold(text: String) =
        Normalizer.normalize(text, Normalizer.Form.NFD).replace(Regex("\\p{M}+"), "").lowercase(Locale.ROOT)

    /** Each word typed starts a word of [label]. */
    private fun matches(label: String, query: String): Boolean {
        val words = fold(label).split(Regex("[^\\p{L}\\p{N}]+")).filter { it.isNotEmpty() }
        val typed = fold(query).split(Regex("\\s+")).filter { it.isNotEmpty() }
        return typed.isNotEmpty() && typed.all { t -> words.any { it.startsWith(t) } }
    }

    // --- Layers ----------------------------------------------------------------------

    private fun showLayers() {
        val content = sheet.open(getString(R.string.layers), Sheet.Height.HALF)
        val layers = globe.call("layers")?.let { JSONObject(it) } ?: return
        content.addView(section(getString(R.string.basemap)))
        val group = RadioGroup(this)
        val basemaps = JSONArray(globe.call("basemaps") ?: "[]")
        for (n in 0 until basemaps.length()) {
            val map = basemaps.getJSONObject(n)
            group.addView(RadioButton(this).apply {
                id = View.generateViewId()
                text = map.getString("name")
                setTextColor(Color.WHITE)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
                buttonTintList = ColorStateList.valueOf(ACCENT)
                minHeight = dp(48f)
                isChecked = map.getString("code") == layers.getString("basemap")
                setOnClickListener { setLayer("basemap", map.getString("code")) }
            })
        }
        content.addView(group)
        if (layers.getString("basemap") == "wayback") content.addView(waybackSlider())
        for ((heading, keys) in listOf(
            R.string.on_the_globe to GLOBE_LAYERS, R.string.group_live to LIVE_LAYERS, R.string.close_up to CLOSE_UP_LAYERS,
        )) {
            content.addView(section(getString(heading)))
            for ((key, label) in keys) {
                content.addView(switch(getString(label), layers.optBoolean(key)) { on ->
                    keepLiveMoving(setLayer(key, on))
                })
            }
        }
        layers.optString("aircraft_error").takeIf { it.isNotEmpty() && it != "null" && layers.optBoolean("aircraft") }?.let {
            content.addView(note(it).apply { setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f) })
        }
        content.addView(section(getString(R.string.tools)))
        for (tool in tools()) content.addView(tool.view())
        content.addView(note(layers.optString("credits")).apply { setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f); alpha = 0.7f })
    }

    /** Sets one layer, keeps the layers for next time; the layers as they are now. */
    private fun setLayer(key: String, value: Any): JSONObject {
        val answer = globe.call("set_layers", key to value)
        answer?.let { prefs().edit().putString("layers", it).apply() }
        globeView?.resume()
        return answer?.let { JSONObject(it) } ?: JSONObject()
    }

    /**
     * While planes, the station or the clouds show, the globe is looked at again on a
     * timer: planes move every second, the station every few seconds, and a cloud map
     * that arrived is drawn.
     */
    private var liveRefreshMs = 0L
    private val liveTick = object : Runnable {
        override fun run() {
            globeView?.resume()
            refreshMarkers()
            main.postDelayed(this, liveRefreshMs)
        }
    }

    /** While the wind shows, its particles move on thirty times a second. */
    private val windTick = object : Runnable {
        override fun run() {
            val strokes = GlobeNative.wind(handle)
            overlay.updateWind(strokes)
            main.postDelayed(this, WIND_STEP_MS)
        }
    }

    private fun keepLiveMoving(layers: JSONObject) {
        main.removeCallbacks(liveTick)
        main.removeCallbacks(windTick)
        val aircraft = layers.optBoolean("aircraft")
        liveRefreshMs = if (aircraft) PLANE_REFRESH_MS else STATION_REFRESH_MS
        val live = globe.call("live")?.let { JSONObject(it) }
        val extras = live?.optBoolean("live") == true
        if (live?.optBoolean("wind") == true) main.post(windTick) else overlay.updateWind(null)
        if (aircraft || extras || listOf("station", "clouds", "radar", "buildings", "trees").any { layers.optBoolean(it) }) {
            main.postDelayed(liveTick, liveRefreshMs)
        }
    }

    /** A tap on a plane, the station or a place shows what it is. */
    private fun tapMarker(x: Float, y: Float) {
        if (measuring) {
            showMeasure(globe.call("measure_add", "x" to x, "y" to y))
            globeView?.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
            refreshMarkers()
            return
        }
        val marker = globe.call("marker_at", "x" to x, "y" to y)?.let { JSONObject(it) } ?: return
        globeView?.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
        when (marker.optString("k")) {
            "plane" -> showPlane(marker)
            "info" -> showInfo(marker)
            "station" -> askPasses()
            "place" -> {
                val content = sheet.open(marker.optString("name"), Sheet.Height.PEEK)
                marker.optString("desc").takeIf { it.isNotBlank() }?.let { content.addView(note(it)) }
                content.addView(note(getString(R.string.coordinates, marker.optDouble("lat"), marker.optDouble("lon"))))
            }
        }
    }

    private fun showPlane(plane: JSONObject) {
        val callsign = plane.optString("callsign").ifBlank { plane.optString("hex").uppercase(Locale.ROOT) }
        val content = sheet.open(callsign, Sheet.Height.PEEK)
        val parts = mutableListOf<String>()
        if (!plane.isNull("altitude_ft")) {
            val feet = plane.getDouble("altitude_ft")
            parts += getString(R.string.plane_altitude, feet.roundToInt(), (feet * 0.3048).roundToInt())
        }
        if (!plane.isNull("speed_kt")) {
            val knots = plane.getDouble("speed_kt")
            parts += getString(R.string.plane_speed, knots.roundToInt(), (knots * 1.852).roundToInt())
        }
        content.addView(note(parts.joinToString(" · ")))
        listOf("type", "registration", "squawk").mapNotNull { key ->
            plane.optString(key).takeIf { it.isNotEmpty() && it != "null" }
        }.takeIf { it.isNotEmpty() }?.let { content.addView(note(it.joinToString(" · "))) }
        plane.optString("follow").takeIf { it.isNotEmpty() }?.let { id ->
            content.addView(action(getString(R.string.follow)) { follow(id) })
        }
    }

    // --- A place ---------------------------------------------------------------------

    private fun showPlace(x: Float, y: Float) {
        val place = globe.call("pick", "x" to x, "y" to y)?.let { JSONObject(it) } ?: return
        globeView?.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        val lat = place.getDouble("lat")
        val lon = place.getDouble("lon")
        val title = place.optString("country").takeIf { it.isNotEmpty() && it != "null" } ?: getString(R.string.place)
        val content = sheet.open(title, Sheet.Height.PEEK)
        content.addView(note(getString(R.string.coordinates, lat, lon)))
        if (!place.isNull("elevation_m")) {
            content.addView(note(getString(R.string.elevation, place.getDouble("elevation_m").roundToInt().toString())))
        }
        if (!place.isNull("local_time")) content.addView(note(place.getString("local_time")))
        content.addView(action(getString(R.string.zoom_here)) {
            val camera = globe.call("camera")?.let { JSONObject(it) }
            val alt = (camera?.optDouble("alt") ?: 1000.0) / 4
            globe.call("fly_to", "lat" to lat, "lon" to lon, "alt" to alt)
            globeView?.resume()
        })
        content.addView(action(getString(R.string.save_place)) { askPlaceName(title, lat, lon) })
        content.addView(action(getString(R.string.viewshed)) {
            globe.call("viewshed", "lat" to lat, "lon" to lon)
            globeView?.resume()
            showViewshed()
        })
        content.addView(action(getString(R.string.share_place)) {
            shareText(String.format(Locale.ROOT, "%.5f, %.5f\nhttps://www.openstreetmap.org/?mlat=%.5f&mlon=%.5f", lat, lon, lat, lon), title)
        })
    }

    /** What is seen from a place: the share once swept, and a way to clear it. */
    private fun showViewshed() {
        val content = sheet.open(getString(R.string.viewshed), Sheet.Height.PEEK)
        val state = globe.call("viewshed_state")?.let { JSONObject(it) }
        val share = state?.optDouble("seen_share")
        content.addView(note(if (share == null) getString(R.string.viewshed_working) else getString(R.string.viewshed_seen, (share * 100).roundToInt())))
        if (share == null) globeView?.postDelayed({ if (sheet.title.text == getString(R.string.viewshed)) showViewshed() }, 1000)
        content.addView(action(getString(R.string.clear)) {
            globe.call("clear_viewshed")
            globeView?.resume()
            sheet.hide()
        })
    }

    // --- More layers, Wayback, globe options, measuring ----------------------------

    /** The desktop's live feeds and Data Sources library, by group, each a switch. */
    private fun showCatalogue() {
        val content = sheet.open(getString(R.string.more_layers), Sheet.Height.FULL)
        val list = JSONArray(globe.call("catalogue") ?: "[]")
        var group = ""
        for (n in 0 until list.length()) {
            val entry = list.getJSONObject(n)
            if (entry.optString("group") != group) {
                group = entry.optString("group")
                content.addView(section(groupName(group)))
            }
            val id = entry.getString("id")
            content.addView(switch(entry.optString("name"), entry.optBoolean("on")) { on -> setExtra(id, on) })
            entry.optString("help").takeIf { it.isNotEmpty() && it != "null" }?.let {
                content.addView(note(it).apply { setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f); alpha = 0.7f })
            }
        }
        content.addView(section(getString(R.string.keys)))
        content.addView(note(getString(R.string.keys_help)).apply { setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f) })
        for ((id, name) in listOf("openaq" to "OpenAQ", "windy" to "Windy Webcams", "mapillary" to "Mapillary")) {
            content.addView(toolRow(R.drawable.ic_key, name) { askKey(id, name) })
        }
    }

    /** Turns a live feed or library layer on or off, kept for next time. */
    private fun setExtra(id: String, on: Boolean) {
        globe.call("set_extra", "id" to id, "on" to on)
        val kept = prefs().getStringSet("extras", emptySet())!!.toMutableSet()
        if (on) kept.add(id) else kept.remove(id)
        prefs().edit().putStringSet("extras", kept).apply()
        globe.call("layers")?.let { keepLiveMoving(JSONObject(it)) }
        globeView?.resume()
    }

    /** A globe option (grid, air, borders and coasts), kept for next time. */
    private fun setGlobeOption(key: String, value: Any) {
        globe.call("set_globe_options", key to value)?.let { prefs().edit().putString("globe", it).apply() }
        globeView?.resume()
    }

    /**
     * A terrain model, the seafloor or surface models on or off, kept for next time
     * (they started over at each launch until 11 Dec).
     */
    private fun setTerrain(code: String, on: Boolean) {
        globe.call("set_terrain", "code" to code, "on" to on)
        val kept = JSONObject(prefs().getString("terrain", null) ?: "{}").put(code, on)
        prefs().edit().putString("terrain", kept.toString()).apply()
        globeView?.resume()
    }

    private fun groupName(group: String) = getString(when (group) {
        "weather" -> R.string.group_weather
        "live" -> R.string.group_live
        "hazards" -> R.string.group_hazards
        "sky" -> R.string.group_sky
        "map" -> R.string.group_map
        "ocean" -> R.string.group_ocean
        else -> R.string.group_earth
    })

    private fun askKey(id: String, name: String) {
        val field = EditText(this).apply { isSingleLine = true; hint = name }
        android.app.AlertDialog.Builder(this)
            .setTitle(name)
            .setView(FrameLayout(this).apply { setPadding(dp(20f), dp(8f), dp(20f), 0); addView(field) })
            .setPositiveButton(R.string.save) { _, _ ->
                globe.call("set_key", "id" to id, "key" to field.text.toString().trim())
                showCatalogue()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** Wayback's releases on a slider, newest on the right. */
    private fun waybackSlider(): View {
        val box = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val wayback = JSONObject(globe.call("wayback") ?: "{}")
        val dates = wayback.optJSONArray("dates") ?: JSONArray()
        val label = note(if (dates.length() == 0) getString(R.string.wayback_loading) else dates.optString(wayback.optInt("index")))
        box.addView(label)
        if (dates.length() > 1) {
            box.addView(SeekBar(this).apply {
                max = dates.length() - 1
                // Newest first in the list: the slider runs old (left) to new (right).
                progress = max - wayback.optInt("index")
                setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                    override fun onProgressChanged(s: SeekBar, value: Int, fromUser: Boolean) {
                        val index = s.max - value
                        label.text = dates.optString(index)
                        if (fromUser) {
                            globe.call("set_wayback", "index" to index)
                            prefs().edit().putString("wayback", index.toString()).apply()
                            globeView?.resume()
                        }
                    }
                    override fun onStartTrackingTouch(s: SeekBar) {}
                    override fun onStopTrackingTouch(s: SeekBar) {}
                })
            }, LinearLayout.LayoutParams(-1, dp(48f)))
        } else {
            // The list loads after Wayback is chosen: look again shortly.
            main.postDelayed({ if (sheet.height != Sheet.Height.HIDDEN) showLayers() }, 2_000)
        }
        return box
    }

    /** Relief exaggeration, grid, air, seafloor, surface models and terrain models. */
    private fun globeSettings(content: LinearLayout) {
        val options = JSONObject(globe.call("globe_options") ?: "{}")
        content.addView(section(getString(R.string.exaggeration)))
        content.addView(SeekBar(this).apply {
            max = 9 // 0.5 to 5 in halves
            progress = ((options.optDouble("exaggeration", 1.0) - 0.5) * 2).roundToInt()
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(s: SeekBar, value: Int, fromUser: Boolean) {
                    if (fromUser) setGlobeOption("exaggeration", 0.5 + value / 2.0)
                }
                override fun onStartTrackingTouch(s: SeekBar) {}
                override fun onStopTrackingTouch(s: SeekBar) {}
            })
        }, LinearLayout.LayoutParams(-1, dp(48f)))
        for ((key, label) in GLOBE_OPTIONS) {
            content.addView(switch(getString(label), options.optBoolean(key, key == "atmosphere")) { setGlobeOption(key, it) })
        }
        content.addView(switch(getString(R.string.seafloor), options.optBoolean("seafloor")) { setTerrain("seafloor", it) })
        content.addView(switch(getString(R.string.surface_models), options.optBoolean("surface")) { setTerrain("surface", it) })
        content.addView(toolRow(R.drawable.ic_terrain, getString(R.string.terrain_models)) { showTerrainModels() })
    }

    private fun showTerrainModels() {
        val content = sheet.open(getString(R.string.terrain_models), Sheet.Height.FULL)
        val list = JSONArray(globe.call("terrain_sources") ?: "[]")
        for (n in 0 until list.length()) {
            val source = list.getJSONObject(n)
            content.addView(switch(source.optString("name"), source.optBoolean("on")) { setTerrain(source.getString("code"), it) })
        }
    }

    /** Measuring: each tap on the globe adds a point; the sheet shows the distance. */
    private var measuring = false
    private var sight = false

    private fun startMeasure() {
        measuring = true
        showMeasure(globe.call("measure"))
    }

    private fun showMeasure(answer: String?) {
        val state = answer?.let { JSONObject(it) } ?: return
        val content = sheet.open(getString(R.string.measure), Sheet.Height.PEEK)
        val km = state.optDouble("km")
        val parts = mutableListOf(if (km < 1) "${(km * 1000).roundToInt()} m" else String.format(Locale.getDefault(), "%.2f km", km))
        if (!state.isNull("area_km2")) {
            val area = state.getDouble("area_km2")
            parts += if (area < 1) "${(area * 1e6).roundToInt()} m²" else String.format(Locale.getDefault(), "%.2f km²", area)
        }
        content.addView(note(if (state.optInt("points") == 0) getString(R.string.measure_help) else parts.joinToString(" · ")))
        val row = LinearLayout(this)
        for ((label, call) in listOf(R.string.undo to "measure_undo", R.string.clear to "measure_clear")) {
            row.addView(action(getString(label)) { showMeasure(globe.call(call)); refreshMarkers() })
        }
        row.addView(action(getString(if (state.optBoolean("closed")) R.string.measure_open else R.string.measure_area)) {
            showMeasure(globe.call("measure_close", "closed" to !state.optBoolean("closed"))); refreshMarkers()
        })
        content.addView(row)
        state.optJSONObject("profile")?.let { profile ->
            val heights = profile.optJSONArray("h") ?: return@let
            content.addView(ProfileView(this, heights))
            if (!profile.isNull("lowest_m")) {
                content.addView(note(getString(R.string.profile_summary,
                    profile.getDouble("lowest_m").roundToInt(), profile.getDouble("highest_m").roundToInt(),
                    profile.getDouble("ascent_m").roundToInt(), profile.getDouble("descent_m").roundToInt())))
            }
            // Heights still loading: look again in a moment.
            if ((0 until heights.length()).any { heights.isNull(it) }) {
                globeView?.postDelayed({ if (measuring && sheet.title.text == getString(R.string.measure)) showMeasure(globe.call("measure")) }, 1000)
            }
        }
        if (state.optInt("points") >= 2) {
            content.addView(switch(getString(R.string.line_of_sight), sight) { on ->
                sight = on
                globe.call("sight", "on" to on)
                refreshMarkers()
            })
        }
        content.addView(action(getString(R.string.done)) {
            measuring = false
            sight = false
            globe.call("sight", "on" to false)
            globe.call("measure_clear")
            refreshMarkers()
            sheet.hide()
        })
    }

    /** Rides with a plane or a satellite until a finger moves the globe. */
    private fun follow(id: String) {
        val ok = globe.call("follow", "id" to id)?.let { JSONObject(it).optBoolean("ok") } == true
        if (ok) {
            globeView?.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
            sheet.moveTo(Sheet.Height.PEEK)
            globeView?.resume()
        }
    }

    /** A point of a live feed or the library: its name, what is known, and its page. */
    private fun showInfo(info: JSONObject) {
        val content = sheet.open(info.optString("title"), Sheet.Height.PEEK)
        val lines = info.optJSONArray("lines") ?: JSONArray()
        for (n in 0 until lines.length()) content.addView(note(lines.optString(n)))
        info.optString("follow").takeIf { it.isNotEmpty() && it != "null" }?.let { id ->
            content.addView(action(getString(R.string.follow)) { follow(id) })
        }
        info.optString("norad").takeIf { it.isNotEmpty() && it != "null" }?.let { norad ->
            content.addView(action(getString(R.string.passes)) {
                globe.call("satellite_passes", "norad" to norad)?.let { showPasses(JSONObject(it)) }
            })
        }
        info.optString("board").takeIf { it.isNotEmpty() && it != "null" }?.let { code ->
            content.addView(action(getString(R.string.flights)) {
                if (globe.call("airport_board", "code" to code)?.let { JSONObject(it).optBoolean("ok") } == true) {
                    sheet.open(code, Sheet.Height.HALF).addView(note(getString(R.string.board_loading)))
                }
            })
        }
        info.optString("url").takeIf { it.startsWith("http") }?.let { url ->
            content.addView(action(getString(R.string.open_link)) {
                runCatching { startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }
            })
        }
    }

    /** An airport's board: the flights near it, arriving then leaving; a tap follows one. */
    private fun showBoard(board: JSONObject) {
        val content = sheet.open(board.optString("code"), Sheet.Height.HALF)
        if (board.has("error")) {
            content.addView(note(board.getString("error")))
            return
        }
        val flights = board.optJSONArray("flights") ?: JSONArray()
        if (flights.length() == 0) content.addView(note(getString(R.string.board_none)))
        for (arriving in listOf(true, false)) {
            val these = (0 until flights.length()).map { flights.getJSONObject(it) }.filter { it.optBoolean("arriving") == arriving }
            if (these.isEmpty()) continue
            content.addView(section(getString(if (arriving) R.string.arrivals else R.string.departures)))
            for (flight in these) {
                val height = if (flight.isNull("alt_ft")) getString(R.string.on_ground) else "${flight.getDouble("alt_ft").roundToInt()} ft"
                val line = "${flight.optString("callsign")} · ${flight.optString("other")} · ${flight.optDouble("km")} km · $height"
                content.addView(action(line) { follow("plane:" + flight.optString("hex")) })
            }
        }
    }

    // --- My places -------------------------------------------------------------------

    private fun askPlaceName(suggested: String, lat: Double, lon: Double) {
        val field = EditText(this).apply {
            setText(suggested)
            setSelectAllOnFocus(true)
            isSingleLine = true
        }
        android.app.AlertDialog.Builder(this)
            .setTitle(R.string.save_place)
            .setView(FrameLayout(this).apply {
                setPadding(dp(20f), dp(8f), dp(20f), 0)
                addView(field)
            })
            .setPositiveButton(R.string.save) { _, _ ->
                globe.call("save_place", "name" to field.text.toString(), "lat" to lat, "lon" to lon)
                globeView?.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
                refreshMarkers()
                showMyPlaces()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    private fun showMyPlaces() {
        val content = sheet.open(getString(R.string.my_places), Sheet.Height.HALF)
        val places = JSONArray(globe.call("my_places") ?: "[]")
        if (places.length() == 0) content.addView(note(getString(R.string.my_places_none)))
        for (n in 0 until places.length()) {
            val place = places.getJSONObject(n)
            val row = row(place.optString("name")) {
                globe.call("fly_to", "lat" to place.getDouble("lat"), "lon" to place.getDouble("lon"), "alt" to 3.0)
                globeView?.resume()
            }
            // A long press removes it.
            row.setOnLongClickListener {
                android.app.AlertDialog.Builder(this)
                    .setMessage(getString(R.string.remove_place, place.optString("name")))
                    .setPositiveButton(R.string.remove) { _, _ ->
                        globe.call("remove_place", "index" to n)
                        refreshMarkers()
                        showMyPlaces()
                    }
                    .setNegativeButton(android.R.string.cancel, null)
                    .show()
                true
            }
            content.addView(row)
        }
    }

    // --- Space station ---------------------------------------------------------------

    private fun askPasses() {
        globe.call("station_passes")
        sheet.open(getString(R.string.passes), Sheet.Height.PEEK).addView(note(getString(R.string.passes_loading)))
        globeView?.resume()
    }

    private fun showPasses(answer: JSONObject) {
        val content = sheet.open("${getString(R.string.passes)} · ${answer.optString("name")}", Sheet.Height.HALF)
        val passes = answer.getJSONArray("passes")
        when {
            answer.has("error") -> content.addView(note(answer.getString("error")))
            passes.length() == 0 -> content.addView(note(getString(R.string.passes_none)))
        }
        val day = DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT)
        val time = DateFormat.getTimeInstance(DateFormat.SHORT)
        for (n in 0 until passes.length()) {
            val pass = passes.getJSONObject(n)
            val line = getString(
                R.string.pass_line,
                day.format(Date((pass.getDouble("rise") * 1000).toLong())),
                time.format(Date((pass.getDouble("set") * 1000).toLong())),
                pass.getDouble("peak_deg").roundToInt(),
            )
            content.addView(note(if (pass.optBoolean("visible")) "$line\n★ ${getString(R.string.pass_visible)}" else line))
        }
    }

    // --- Places from KML -------------------------------------------------------------

    private fun pickKml() {
        val open = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("application/vnd.google-earth.kml+xml", "application/vnd.google-earth.kmz", "application/xml", "text/xml", "application/zip", "application/octet-stream"))
        }
        @Suppress("DEPRECATION")
        startActivityForResult(open, REQUEST_KML)
    }

    /** Copies the chosen file into the cache, keeping its kind, and opens it. */
    private fun openKml(uri: Uri) {
        val name = uri.lastPathSegment.orEmpty().lowercase(Locale.ROOT)
        val kmz = name.endsWith(".kmz") || contentResolver.getType(uri)?.contains("kmz") == true
        val target = File(cacheDir, "opened." + if (kmz) "kmz" else "kml")
        val copied = runCatching {
            contentResolver.openInputStream(uri)!!.use { input -> target.outputStream().use { input.copyTo(it) } }
        }
        if (copied.isFailure) {
            toast(getString(R.string.kml_failed, copied.exceptionOrNull()?.message ?: "?"))
            return
        }
        globe.call("open_kml", "path" to target.absolutePath)
        globeView?.resume()
    }

    private fun showPlaces(places: JSONArray, tours: JSONArray? = null) {
        val content = sheet.open(getString(R.string.places), Sheet.Height.HALF)
        if (tours != null && tours.length() > 0) {
            content.addView(section(getString(R.string.tours)))
            for (n in 0 until tours.length()) {
                content.addView(action("▶ " + tours.optString(n)) {
                    globe.call("play_tour", "index" to n)
                    sheet.moveTo(Sheet.Height.PEEK)
                    globeView?.resume()
                })
            }
            content.addView(section(getString(R.string.places)))
        }
        for (n in 0 until places.length()) {
            val place = places.getJSONObject(n)
            content.addView(row(place.optString("name")) {
                globe.call("fly_to", "lat" to place.getDouble("lat"), "lon" to place.getDouble("lon"), "alt" to 3.0)
                globeView?.resume()
            })
        }
        if (places.length() > 0) {
            val first = places.getJSONObject(0)
            globe.call("fly_to", "lat" to first.getDouble("lat"), "lon" to first.getDouble("lon"), "alt" to 50.0)
            globe.call("clear_pin")
        }
        refreshMarkers()
    }

    // --- Offline ---------------------------------------------------------------------

    private fun downloadArea() {
        val tiles = globe.call("download_region")?.let { JSONObject(it).optInt("tiles") } ?: 0
        if (tiles == 0) toast(getString(R.string.offline_none))
        globeView?.resume()
        showDownloadStatus()
    }

    private var downloadNote: TextView? = null

    private fun showDownloadStatus() {
        val status = globe.call("download_status")?.let { JSONObject(it) }
        if (status == null) {
            downloadNote?.let { (it.parent as? LinearLayout)?.removeView(it) }
            downloadNote = null
            return
        }
        val total = status.optInt("total")
        val done = total - status.optInt("left")
        val text = getString(if (status.optBoolean("metered")) R.string.offline_waiting else R.string.offline_progress, done, total)
        val note = downloadNote
        if (note != null && note.parent != null) {
            note.text = text
        } else if (sheet.height != Sheet.Height.HIDDEN) {
            downloadNote = note(text).also { sheet.content.addView(it, 0) }
            sheet.content.addView(action(getString(R.string.offline_cancel)) { globe.call("cancel_download") }, 1)
        }
    }

    // --- Settings --------------------------------------------------------------------

    private fun showSettings() {
        val content = sheet.open(getString(R.string.settings), Sheet.Height.HALF)
        content.addView(section(getString(R.string.motion_quality)))
        content.addView(SeekBar(this).apply {
            max = 3 // 0.25, 0.5, 0.75, 1
            progress = (prefs().getFloat("motion", 0.5f) * 4).roundToInt() - 1
            contentDescription = getString(R.string.motion_quality)
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(s: SeekBar, value: Int, fromUser: Boolean) {
                    val share = (value + 1) / 4f
                    globe.call("motion_quality", "share" to share.toDouble())
                    prefs().edit().putFloat("motion", share).apply()
                }
                override fun onStartTrackingTouch(s: SeekBar) {}
                override fun onStopTrackingTouch(s: SeekBar) {}
            })
        }, LinearLayout.LayoutParams(-1, dp(48f)))
        content.addView(switch(getString(R.string.look_around), lookAround) { on -> setLookAround(on) })
        content.addView(section(getString(R.string.globe_section)))
        globeSettings(content)
        content.addView(section(getString(R.string.app_icon)))
        val icons = RadioGroup(this)
        for ((alias, label) in listOf("IconGlobe" to R.string.icon_globe, "IconFlower" to R.string.icon_flower, "IconMac" to R.string.icon_mac)) {
            icons.addView(RadioButton(this).apply {
                id = View.generateViewId()
                text = getString(label)
                setTextColor(Color.WHITE)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
                buttonTintList = ColorStateList.valueOf(ACCENT)
                minHeight = dp(48f)
                isChecked = alias == currentIcon()
                setOnClickListener { setIcon(alias) }
            })
        }
        content.addView(icons)
        content.addView(section(getString(R.string.share_section)))
        for (share in shares()) content.addView(share.view())
        content.addView(switch(getString(R.string.statistics), stats.visibility == View.VISIBLE) { on ->
            stats.visibility = if (on) View.VISIBLE else View.GONE
        })
    }

    private fun prefs() = getSharedPreferences("globecraft", MODE_PRIVATE)

    /** The launcher icon in use: one of the manifest's three aliases. */
    private fun currentIcon(): String = listOf("IconFlower", "IconMac").firstOrNull { alias ->
        packageManager.getComponentEnabledSetting(ComponentName(this, "$packageName.$alias")) ==
            PackageManager.COMPONENT_ENABLED_STATE_ENABLED
    } ?: "IconGlobe"

    /** Shows `alias`'s icon in the launcher (it may take the launcher a moment). */
    private fun setIcon(alias: String) {
        for (other in listOf("IconGlobe", "IconFlower", "IconMac")) {
            val state = if (other == alias) PackageManager.COMPONENT_ENABLED_STATE_ENABLED
                else PackageManager.COMPONENT_ENABLED_STATE_DISABLED
            packageManager.setComponentEnabledSetting(
                ComponentName(this, "$packageName.$other"), state, PackageManager.DONT_KILL_APP,
            )
        }
    }

    private fun setLookAround(on: Boolean) {
        lookAround = on
        lookFrom = Float.NaN
        if (on) {
            if (!sensors.startOrientation()) lookAround = false
        } else if (!compassFollow) {
            sensors.stopOrientation()
        }
    }

    // --- Location and compass --------------------------------------------------------

    private fun locate() {
        if (checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) != PackageManager.PERMISSION_GRANTED &&
            checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION) != PackageManager.PERMISSION_GRANTED
        ) {
            requestPermissions(arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION), REQUEST_LOCATION)
            return
        }
        sensors.startLocation()
        if (located && !compassFollow) {
            // Second tap: the map turns with the phone.
            compassFollow = sensors.startOrientation()
            followTilt = globe.call("camera")?.let { JSONObject(it).optDouble("tilt").toFloat() } ?: 0f
            if (compassFollow) {
                locateButton.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
                toast(getString(R.string.compass_follow_on))
            }
            return
        }
        val found = globe.call("locate")?.let { JSONObject(it).optBoolean("ok") } == true
        if (found) {
            located = true
        } else {
            locateWhenFound = true
            toast(getString(R.string.location_waiting))
        }
        globeView?.resume()
    }

    private fun northUp() {
        if (compassFollow) {
            compassFollow = false
            if (!lookAround) sensors.stopOrientation()
            toast(getString(R.string.compass_follow_off))
        }
        globe.call("north_up")
        compass.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
        globeView?.resume()
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, results: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, results)
        if (requestCode != REQUEST_LOCATION) return
        if (results.any { it == PackageManager.PERMISSION_GRANTED }) locate()
        else toast(getString(R.string.location_denied))
    }

    // --- Sharing, files and links ----------------------------------------------------

    private fun shareText(text: String, subject: String) {
        val send = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_SUBJECT, subject)
            putExtra(Intent.EXTRA_TEXT, text)
        }
        startActivity(Intent.createChooser(send, subject))
    }

    private fun sharePicture() {
        val file = File(ShareProvider.shareFolder(this), "globecraft.png")
        val saved = globe.call("save_frame", "path" to file.absolutePath)?.let { JSONObject(it).optBoolean("ok") } == true
        if (!saved) return
        val send = Intent(Intent.ACTION_SEND).apply {
            type = "image/png"
            putExtra(Intent.EXTRA_STREAM, ShareProvider.uri(file.name))
            putExtra(Intent.EXTRA_TEXT, globe.call("share_text"))
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        startActivity(Intent.createChooser(send, getString(R.string.share_picture)))
    }

    private fun handleIntent(intent: Intent?) {
        val data = intent?.data ?: return
        if (data.scheme == "globecraft") {
            globe.call("open_link", "text" to data.toString())
        } else {
            openKml(data)
        }
        globeView?.resume()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (handle != 0L) handleIntent(intent)
    }

    @Deprecated("Activity result API without AndroidX")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == REQUEST_KML && resultCode == RESULT_OK) data?.data?.let(::openKml)
    }

    // --- Small views -----------------------------------------------------------------

    private fun note(text: String) = TextView(this).apply {
        this.text = text
        setTextColor(Color.argb(220, 255, 255, 255))
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
        setPadding(0, dp(6f), 0, dp(6f))
    }

    private fun section(text: String) = TextView(this).apply {
        this.text = text
        setTextColor(Color.argb(160, 255, 255, 255))
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
        isAllCaps = true
        setPadding(0, dp(14f), 0, dp(4f))
    }

    private fun row(text: String, action: () -> Unit) = TextView(this).apply {
        this.text = text
        setTextColor(Color.WHITE)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
        minHeight = dp(48f)
        gravity = Gravity.CENTER_VERTICAL
        setPadding(0, dp(8f), 0, dp(8f))
        isClickable = true
        setOnClickListener { action() }
    }

    /** Touch feedback over [shape] (a ripple), as the system's own controls give. */
    private fun pressable(shape: GradientDrawable?) =
        RippleDrawable(ColorStateList.valueOf(Color.argb(60, 255, 255, 255)), shape, shape ?: GradientDrawable().apply { setColor(Color.WHITE) })

    /** A button in a sheet: a rounded pill, not the system's grey one. */
    private fun action(text: String, action: () -> Unit) = Button(this).apply {
        this.text = text
        isAllCaps = false
        setTextColor(Color.WHITE)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
        stateListAnimator = null
        background = pressable(GradientDrawable().apply {
            setColor(Color.argb(255, 52, 54, 61)); cornerRadius = 24 * density
        })
        minHeight = dp(48f)
        minimumHeight = dp(48f)
        setPadding(dp(18f), 0, dp(18f), 0)
        layoutParams = LinearLayout.LayoutParams(-2, -2).apply { setMargins(0, dp(4f), dp(8f), dp(4f)) }
        setOnClickListener { action() }
    }

    /** A tool in a list: its icon, its name, and a chevron; 52 dp tall. */
    private fun toolRow(icon: Int, text: String, action: () -> Unit) = TextView(this).apply {
        this.text = text
        setTextColor(Color.WHITE)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
        gravity = Gravity.CENTER_VERTICAL
        minHeight = dp(52f)
        compoundDrawablePadding = dp(16f)
        setCompoundDrawablesRelativeWithIntrinsicBounds(if (icon != 0) icon else R.drawable.ic_more, 0, R.drawable.ic_chevron, 0)
        background = pressable(null)
        isClickable = true
        isFocusable = true
        setOnClickListener { action() }
    }

    private fun switch(text: String, on: Boolean, changed: (Boolean) -> Unit) = Switch(this).apply {
        this.text = text
        isChecked = on
        setTextColor(Color.WHITE)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
        minHeight = dp(48f)
        thumbTintList = ColorStateList(arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf()), intArrayOf(ACCENT, Color.rgb(190, 190, 196)))
        trackTintList = ColorStateList(arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf()), intArrayOf(Color.argb(140, 94, 207, 192), Color.argb(90, 255, 255, 255)))
        setOnCheckedChangeListener { _, value -> changed(value) }
    }

    private fun toast(text: String) = Toast.makeText(this, text, Toast.LENGTH_SHORT).show()

    private fun hideKeyboard() {
        getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(search.windowToken, 0)
        search.clearFocus()
    }

    // --- Lifecycle -------------------------------------------------------------------

    override fun onResume() {
        super.onResume()
        if (handle == 0L) return
        globe.call("motion_quality", "share" to prefs().getFloat("motion", 0.5f).toDouble())
        sensors.startNetwork()
        if (located) sensors.startLocation()
        if (compassFollow || lookAround) sensors.startOrientation()
        globe.call("layers")?.let { keepLiveMoving(JSONObject(it)) }
        globeView?.resume()
    }

    override fun onPause() {
        super.onPause()
        if (handle == 0L) return
        globeView?.pause()
        main.removeCallbacks(liveTick)
        main.removeCallbacks(windTick)
        if (playing) setPlaying(false)
        sensors.stopLocation()
        sensors.stopOrientation()
        sensors.stopNetwork()
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        // In the background or short of memory: decoded tiles go, the disk keeps them.
        @Suppress("DEPRECATION")
        if (handle != 0L && level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND) globe.call("trim_memory")
    }

    @Deprecated("Still sent on Android 15")
    override fun onLowMemory() {
        @Suppress("DEPRECATION")
        super.onLowMemory()
        if (handle != 0L) globe.call("trim_memory")
    }

    /**
     * While the sheet is open, Back closes it (the system's back callback, Android 13+).
     * Made only there: the class does not exist on Android 11 and 12.
     */
    private var closeSheet: Any? = null
    private var closingOnBack = false

    private fun backCloses(on: Boolean) {
        if (android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.TIRAMISU || on == closingOnBack) return
        closingOnBack = on
        val callback = (closeSheet as? android.window.OnBackInvokedCallback)
            ?: android.window.OnBackInvokedCallback { sheet.hide() }.also { closeSheet = it }
        if (on) {
            onBackInvokedDispatcher.registerOnBackInvokedCallback(android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, callback)
        } else {
            onBackInvokedDispatcher.unregisterOnBackInvokedCallback(callback)
        }
    }

    @Deprecated("Back on Android 11 and 12")
    override fun onBackPressed() {
        if (sheet.height != Sheet.Height.HIDDEN) {
            sheet.hide()
            return
        }
        @Suppress("DEPRECATION")
        super.onBackPressed()
    }

    override fun onDestroy() {
        main.removeCallbacksAndMessages(null)
        globeView = null
        if (handle != 0L) {
            GlobeNative.destroy(handle)
            handle = 0L
        }
        super.onDestroy()
    }

    private companion object {
        const val REQUEST_LOCATION = 1
        const val REQUEST_KML = 2
        /** Command Search shows at most this many of the app's own matches. */
        const val MAX_COMMANDS_FOUND = 8
        /** The sheets' accent: the timeline's teal. */
        val ACCENT = Color.rgb(94, 207, 192)
        /** The Layers sheet's switches, by section (the layer's key and its name). */
        val GLOBE_LAYERS = listOf(
            "relief" to R.string.relief, "borders" to R.string.borders, "labels" to R.string.names,
            "sunlight" to R.string.sunlight, "night_lights" to R.string.night_lights,
            "clouds" to R.string.clouds, "stars" to R.string.stars,
        )
        val LIVE_LAYERS = listOf("aircraft" to R.string.aircraft, "station" to R.string.station, "radar" to R.string.radar)
        val CLOSE_UP_LAYERS = listOf("buildings" to R.string.buildings, "trees" to R.string.trees)
        /** Settings' globe switches (the option's key and its name). */
        val GLOBE_OPTIONS = listOf(
            "grid" to R.string.grid, "atmosphere" to R.string.atmosphere,
            "municipal" to R.string.municipal, "coastlines" to R.string.coastlines,
        )
        /** The timeline's steps: a day either way in quarter hours. */
        const val TIMELINE_STEPS = 192
        const val TIMELINE_STEP_MINUTES = 15
        const val STATION_REFRESH_MS = 3_000L
        const val PLANE_REFRESH_MS = 1_000L
        const val WIND_STEP_MS = 33L
        /** Look-around: the view turns this much per degree the phone turns or tilts sideways. */
        const val LOOK_TURN_GAIN = 1.3f
        const val LOOK_ROLL_GAIN = 1.5f
        /** A quarter hour of the timeline every quarter second: an hour a second. */
        const val PLAY_STEP_MS = 250L
    }
}
