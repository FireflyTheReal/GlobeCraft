package app.globecraft.mobile

import android.Manifest
import android.app.ActivityManager
import android.content.ComponentCallbacks2
import android.content.ComponentName
import android.content.Context
import android.content.pm.ActivityInfo
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.View
import android.view.WindowInsets
import android.widget.FrameLayout
import android.widget.TextView
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.platform.ComposeView
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.Locale
import kotlin.math.roundToInt

/**
 * The phone's screen: the globe full screen with its borders, names and markers, and
 * over it the controls drawn with Compose (`Chrome.kt`). What a tap picks is in
 * `Cards.kt`, the pages of settings and answers in `Pages.kt`, the layers in `Layers.kt`.
 */
class MainActivity : ComponentActivity(), ChromeHost {
    private var handle = 0L
    internal lateinit var globe: Globe
    private var globeView: GlobeView? = null
    private lateinit var overlay: OverlayView
    private lateinit var stats: TextView
    internal val ui = ChromeState()
    private lateinit var sensors: Sensors
    internal lateinit var mountains: MountainsMode
    internal lateinit var street: StreetMode
    internal lateinit var night: NightMode
    private val main = Handler(Looper.getMainLooper())

    /** The view looks where the phone points (Tools, Settings). */
    private var lookAround = false
    private var located = false
    /** A tap on My Location waits for the first position. */
    private var locateWhenFound = false
    private var lastPoll = 0L
    private var online = true
    /** The craft the globe rides with, until a finger moves it. */
    internal var following: String? = null
    /** The picked ship's page on the web. */
    internal var pickedLink: String? = null

    internal fun dp(value: Float) = (value * resources.displayMetrics.density).toInt()
    internal fun prefs() = getSharedPreferences("globecraft", MODE_PRIVATE)
    /** The globe has something new to draw. */
    internal fun wake() { if (!mountains.open && !night.open && (!street.open || street.mapped)) globeView?.resume() }
    /** The globe takes this part of the screen from its corner (px), or all of it. */
    internal fun placeGlobe(size: androidx.compose.ui.unit.IntSize?) {
        for (view in listOfNotNull(globeView, overlay)) view.layoutParams = FrameLayout.LayoutParams(size?.width ?: -1, size?.height ?: -1, Gravity.TOP or Gravity.START)
    }
    internal fun keepAwake(on: Boolean) {
        globeView?.keepScreenOn = on
        if (on) globeView?.pause()
    }
    internal fun feel(kind: Int) { globeView?.performHapticFeedback(kind) }
    internal fun later(ms: Long, run: () -> Unit) { main.postDelayed(run, ms) }
    internal fun toast(text: String) = Toast.makeText(this, text, Toast.LENGTH_SHORT).show()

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
        keepErrors()
        welcomeOnce()
        sensors = Sensors(this)
        mountains = MountainsMode(this, sensors)
        street = StreetMode(this, sensors)
        night = NightMode(this, sensors)
        // What it sets back asks whether one of these is open.
        restoreLayers()
        street.restore()
        val view = GlobeView(this, handle)
        globeView = view
        root.addView(view)
        overlay = OverlayView(this).apply { taken = ui.taken }
        root.addView(overlay)
        view.onFrame = ::frameShown
        view.onMoved = ::globeMoved
        view.onLongPress = ::holdGlobe
        view.onTap = ::tapGlobe
        view.onTick = ::poll

        stats = TextView(this).apply {
            setTextColor(Color.WHITE)
            setBackgroundColor(Color.argb(140, 0, 0, 0))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
            setPadding(dp(8f), dp(4f), dp(8f), dp(4f))
            visibility = View.GONE
            setOnClickListener { shareLog() }
        }
        view.onStats = { stats.text = it }
        root.addView(stats, FrameLayout.LayoutParams(-2, -2, Gravity.TOP or Gravity.START))

        prefs().getString("recent", null)?.split('\n')?.filter { it.isNotBlank() }?.let { ui.recent.addAll(it) }
        ui.credits = shortCredits()
        refreshQuick()
        root.addView(ComposeView(this).apply { setContent { Chrome(ui, this@MainActivity, mountains, night, street) } })

        root.setOnApplyWindowInsetsListener { _, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            (stats.layoutParams as FrameLayout.LayoutParams).setMargins(bars.left + dp(12f), bars.top + dp(76f), dp(90f), 0)
            stats.requestLayout()
            insets
        }
        setContentView(root)
        listen(view)
        // Begun anew in another language or after the system ended it: as it was.
        if (savedInstanceState == null) handleIntent(intent)
        savedInstanceState?.getString(KEPT_VIEW)?.let { globe.call("open_link", "text" to it, "at_once" to true) }
        if (savedInstanceState?.getString(KEPT_PAGE) == SETTINGS_PAGE) showSettings()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        if (handle == 0L) return
        // The link is the shared text's last line.
        outState.putString(KEPT_VIEW, globe.call("share_text")?.lines()?.last())
        outState.putString(KEPT_PAGE, ui.page?.key)
    }

    override fun attachBaseContext(base: Context) {
        super.attachBaseContext(base)
        speakChosenLanguage()
    }

    private fun listen(view: GlobeView) {
        sensors.onLocation = { location ->
            mountains.moved(location)
            night.moved(location)
            globe.call("set_location", "lat" to location.latitude, "lon" to location.longitude, "accuracy" to location.accuracy.toDouble())
            if (locateWhenFound) {
                locateWhenFound = false
                globe.call("locate")
                located = true
                wake()
            }
            refreshMarkers()
        }
        sensors.onOrientation = orientation@{ held ->
            if (mountains.open) return@orientation mountains.held(held)
            if (night.open) return@orientation night.held(held)
            if (street.open) return@orientation street.held(held)
            if (lookAround) {
                // The eye stands still and looks where the phone points: north when it
                // points north, and as far up or down. Tilted sideways, the phone turns
                // about a level picture.
                globe.call(
                    "look_around", "heading" to held.heading.toDouble(),
                    "pitch" to held.pitch.toDouble(), "roll" to held.roll.toDouble(),
                )
            }
            view.resume()
            readCamera()
        }
        sensors.onMetered = { metered -> main.post { globe.call("metered", "on" to metered); wake() } }
        sensors.onOnline = { on -> main.post { online = on; tellNote() } }
    }

    // --- Time ------------------------------------------------------------------------

    override fun setOffset(seconds: Double, sliding: Boolean) {
        ui.offset = seconds.coerceIn(-MOST_OFFSET, MOST_OFFSET)
        globe.call(if (sliding) "slide_time" else "time_offset", "secs" to ui.offset)
        if (ui.trip != null) refreshMarkers()
        wake()
    }

    /** Plays the time shown: an hour a second, a flight's quarter of one. */
    private val play = object : Runnable {
        override fun run() {
            val trip = ui.trip
            val rate = if (trip != null && trip.end - trip.start < SHORT_TRIP_SECS) PLAY_FLIGHT_RATE else PLAY_RATE
            val next = ui.offset + rate * PLAY_STEP_MS / 1000.0
            val end = trip?.let { it.end - System.currentTimeMillis() / 1000.0 } ?: MOST_OFFSET
            setOffset(minOf(next, end), sliding = true)
            if (next >= end) setPlaying(false) else main.postDelayed(this, PLAY_STEP_MS)
        }
    }

    override fun setPlaying(on: Boolean) {
        ui.playing = on
        main.removeCallbacks(play)
        if (on) main.postDelayed(play, PLAY_STEP_MS) else setOffset(ui.offset, sliding = false)
    }

    // --- The camera ------------------------------------------------------------------

    override fun setHeight(km: Double) {
        globe.call("stop_fling")
        globe.call("set_alt", "km" to km)
        readCamera()
        wake()
    }

    /** Flies to a place of a [world], [km] there over it; a [pin] marks it. */
    internal fun goTo(lat: Double, lon: Double, km: Double, world: String = EARTH, pin: Boolean = true) {
        enterWorld(world)
        globe.call("fly_to", "lat" to lat, "lon" to lon, "alt" to km)
        if (!pin) globe.call("clear_pin")
        following = null
        wake()
    }

    private fun readCamera() {
        val camera = globe.call("camera")?.let { JSONObject(it) } ?: return
        ui.lat = camera.optDouble("lat")
        ui.lon = camera.optDouble("lon")
        ui.height = camera.optDouble("alt")
        ui.heading = camera.optDouble("heading").toFloat()
        tellStreets()
        // A search or a place led elsewhere.
        if (ui.card?.id == STAND_CARD && !camera.optBoolean("stands")) ui.card = null
    }

    private fun frameShown() {
        overlay.take(handle, globe.call("names"))
        if (windy) overlay.updateWind(GlobeNative.wind(handle))
        readCamera()
        street.mapMoved()
    }

    /** A finger on the globe takes over from the sensors and the craft followed. */
    private fun globeMoved() {
        keepPicked()
        if (following != null) {
            following = null
            refreshPicked()
        }
        readCamera()
    }

    internal fun refreshMarkers() {
        globe.call("refresh")
        overlay.take(handle, globe.call("names"))
    }

    // --- What the globe tells ----------------------------------------------------------

    /** Collects the Rust side's answers (search, passes, places), the view's name and progress. */
    private fun poll() {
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
        if (now - lastPoll < POLL_MS) return
        lastPoll = now
        tellNote()
    }

    /** The place's name at the top, and under it what loads, saves or is wrong. */
    internal fun tellNote() {
        val view = globe.call("view")?.let { JSONObject(it) } ?: return
        ui.whole = view.optBoolean("earth")
        ui.place = if (ui.whole) getString(R.string.earth) else view.words("name") ?: ""
        ui.sun = view.optJSONArray("sun")?.let(::SunThere)
        // A link may have led to another world, or My Location back from it.
        val world = view.words("world")
        if (world != ui.away?.id) {
            ui.away = world?.let { Away(it, view.optDouble("scale", 1.0)) }
            // Landed from the solar system: what was picked there is left.
            if (ui.card?.let(::ofSpace) == true) ui.card = null
            readCamera()
            layersChanged()
        }
        val saving = globe.call("download_status")?.let { JSONObject(it) }
        ui.download = saving?.let { Download(it.optInt("done"), it.optInt("total"), it.optBoolean("metered")) }
        val download = ui.download
        ui.note = when {
            !online -> getString(R.string.no_connection)
            download != null ->
                if (download.waiting) getString(R.string.waits_for_wifi) else getString(R.string.saving, 100 * download.done / download.total.coerceAtLeast(1))
            view.optBoolean("buildings") -> getString(R.string.loading_buildings)
            else -> null
        }
    }

    // --- Search ------------------------------------------------------------------------

    /** Searches for places (a GlobeCraft link opens at once); kept among the recent. */
    override fun search(query: String) {
        if (query.startsWith("globecraft://")) {
            val opened = globe.call("open_link", "text" to query)?.let { JSONObject(it).optBoolean("ok") } == true
            if (opened) { ui.rest(); street.beginLink(query); wake(); return }
        }
        ui.searching = true
        ui.found = null
        ui.searchError = null
        globe.call("search", "q" to query)
        ui.recent.remove(query)
        ui.recent.add(0, query)
        while (ui.recent.size > MAX_RECENT) ui.recent.removeAt(ui.recent.size - 1)
        prefs().edit().putString("recent", ui.recent.joinToString("\n")).apply()
        wake()
    }

    private fun showResults(answer: JSONObject) {
        ui.searching = false
        if (answer.has("error")) {
            ui.searchError = answer.getString("error")
            return
        }
        val results = answer.optJSONArray("results") ?: JSONArray()
        ui.found = (0 until results.length()).map { n ->
            val r = results.getJSONObject(n)
            Found(
                r.getString("name"), r.getDouble("lat"), r.getDouble("lon"), r.getDouble("alt"),
                if (r.has("place")) r.getInt("place") else null, r.words("thing"),
            )
        }
    }

    /** A place found: flown to, and picked. */
    override fun show(found: Found) {
        found.there?.let { return pickThere(it, fly = true) }
        found.thing?.let { return goToThing(it) }
        letGo()
        goTo(found.lat, found.lon, found.alt)
        val about = found.name.substringAfter(',', "").trim().ifEmpty { null }
        pickPlace(found.name.substringBefore(','), about, found.lat, found.lon)
    }

    override fun commands(): List<Command> = layerCommands() + tools().map { tool -> Command(tool.label) { tool.run() } } + listOf(
        Command(getString(R.string.locate)) { locate() },
        Command(getString(R.string.compass)) { northUp() },
        Command(getString(R.string.share_picture)) { sharePicture() },
        Command(getString(R.string.share_log)) { shareLog() },
        Command(getString(R.string.language)) { open(languages()) },
    ) + worldCommands()

    override fun tools() = ui.away?.let { toolsThere(it) } ?: listOf(
        Act(getString(R.string.measure), Icons.RULER) { startMeasure() },
        offlineTool(),
        Act(getString(R.string.my_places), Icons.MARK) { open(myPlaces()) },
        Act(getString(R.string.look_around), Icons.LOOK) { setLookAround(!lookAround) },
        Act(getString(R.string.street_view), Icons.FIGURE) { chooseStreet() },
        Act(getString(R.string.mountains), Icons.MOUNTAINS) { mountains.begin() },
        Act(getString(R.string.night_sky), Icons.DIPPER) { night.begin() },
        Act(getString(R.string.other_worlds), Icons.WORLD) { openWorlds() },
        Act(getString(R.string.passes_button), Icons.ORBIT) { askPasses() },
        Act(getString(R.string.open_kml), Icons.FILE) { pickKml() },
        shareView(),
        Act(getString(R.string.settings), Icons.SETTINGS) { showSettings() },
    )

    private fun offlineTool() = Act(getString(R.string.offline_download), Icons.DOWN) { savedAreas()?.let { open(it) } ?: chooseArea() }

    private fun shareView() = Act(getString(R.string.share_view), Icons.SHARE) { globe.call("share_text")?.let { shareText(it, "GlobeCraft") } }

    private fun toolsThere(away: Away) = listOfNotNull(
        Act(getString(R.string.other_worlds), Icons.WORLD) { openWorlds() },
        if (away.small) null else Act(getString(R.string.measure), Icons.RULER) { startMeasure() },
        if (away.small) null else offlineTool(),
        Act(getString(R.string.my_places), Icons.MARK) { open(myPlaces()) },
        if (away.small) null else Act(getString(R.string.look_around), Icons.LOOK) { setLookAround(!lookAround) },
        shareView(),
        Act(getString(R.string.share_picture), Icons.CAMERA) { sharePicture() },
        Act(getString(R.string.settings), Icons.SETTINGS) { showSettings() },
    )

    override fun openWorlds() = open(worldsPage())

    override fun backToEarth() = leaveWorld()

    override fun showCredits() = open(credits())

    // --- Layers ------------------------------------------------------------------------

    override fun groups() = layerGroups()

    override fun wayback(): Pair<List<String>, Int> {
        val answer = JSONObject(globe.call("wayback") ?: "{}")
        val dates = answer.optJSONArray("dates") ?: JSONArray()
        return (0 until dates.length()).map { dates.optString(it) } to answer.optInt("index")
    }

    override fun setWayback(index: Int) {
        globe.call("set_wayback", "index" to index)
        prefs().edit().putString("wayback", index.toString()).apply()
        wake()
    }

    /**
     * While live layers show, the globe is looked at again on a timer: aircraft, ships and
     * satellites move every second, and a cloud map that arrived is drawn.
     */
    private var liveRefreshMs = FEED_REFRESH_MS
    private val liveTick = object : Runnable {
        override fun run() {
            wake()
            refreshPicked(draw = false)
            refreshMarkers()
            main.postDelayed(this, liveRefreshMs)
        }
    }

    /** While the wind shows, its particles move on thirty times a second. */
    private var windy = false
    private val windTick = object : Runnable {
        override fun run() {
            overlay.updateWind(GlobeNative.wind(handle))
            main.postDelayed(this, WIND_STEP_MS)
        }
    }

    internal fun keepLiveMoving(layers: JSONObject) {
        main.removeCallbacks(liveTick)
        main.removeCallbacks(windTick)
        if (ui.away != null) {
            windy = false
            return overlay.updateWind(null)
        }
        val live = globe.call("live")?.let { JSONObject(it) }
        val craft = layers.optBoolean("aircraft") || layers.optBoolean("station") || live?.optBoolean("craft") == true
        liveRefreshMs = if (craft) CRAFT_REFRESH_MS else FEED_REFRESH_MS
        windy = live?.optBoolean("wind") == true
        if (windy) main.post(windTick) else overlay.updateWind(null)
        val moving = listOf("clouds", "radar", "buildings", "trees").any { layers.optBoolean(it) }
        if (craft || moving || live?.optBoolean("live") == true) main.postDelayed(liveTick, liveRefreshMs)
    }

    // --- What is picked ------------------------------------------------------------------

    /** Lets go of what is picked: its card, pin, trip and the time of it. */
    override fun letGo() {
        val card = ui.card
        ui.card = null
        ui.trip = null
        following = null
        pickedLink = null
        if (ui.tray == Tray.FACTS) ui.tray = Tray.NONE
        globe.call("clear_pin")
        when {
            card == null -> {}
            card.id == "viewshed" -> globe.call("clear_viewshed")
            card.id == STAND_CARD -> {
                setLookAround(false)
                globe.call("stand_end")
                wake()
            }
            card.id == STREET_CARD -> showStreets(false)
            card.id.startsWith(PLACE_CARD) -> globe.call("world_place")
            ofSpace(card) -> globe.call("space_go")
            card.id.startsWith("ship:") -> globe.call("select_ship", "mmsi" to "")
            card.id.startsWith("plane:") -> globe.call("select_plane", "hex" to "")
            card.id.startsWith("sat:") -> globe.call("select_satellite", "norad" to "")
        }
        // A trip's past or future ends with it.
        if (card != null && (card.id.startsWith("ship:") || card.id.startsWith("plane:")) && ui.offset != 0.0) {
            setPlaying(false)
            setOffset(0.0, sliding = false)
        }
        refreshMarkers()
        wake()
    }

    /** What a tap on open ground does, unless it begins a double tap. */
    private var tapped: () -> Unit = {}
    private val tappedOnce = Runnable { if (globeView?.touching == false) tapped() }

    internal fun unlessTappedAgain(then: () -> Unit) {
        tapped = then
        main.removeCallbacks(tappedOnce)
        main.postDelayed(tappedOnce, LET_GO_MS)
    }

    internal fun letGoUnlessTappedAgain() {
        // A place stood on is left by its button.
        if (ui.card != null && ui.card?.id != STAND_CARD) unlessTappedAgain(::letGo)
    }

    internal fun keepPicked() = main.removeCallbacks(tappedOnce)

    override fun markProfile(share: Float) {
        ui.profileAt = share
        val mark = globe.call("measure_mark", "share" to share.toDouble())?.let { JSONObject(it) }
        ui.profileHeight = mark?.takeIf { !it.isNull("m") }?.let { "%,d m".format(it.getDouble("m").roundToInt()) }
        refreshMarkers()
    }

    override fun undoPoint() {
        globe.call("measure_undo")
        ui.profileHeight = null
        refreshMeasure()
    }

    override fun closeLine(closed: Boolean) {
        globe.call("measure_close", "closed" to closed)
        refreshMeasure()
    }

    override fun setSight(on: Boolean) {
        globe.call("sight", "on" to on)
        ui.measured = ui.measured?.let { Measured(it.points, it.length, it.sub, it.heights, it.closed, on) }
        refreshMarkers()
    }

    override fun endMeasure() {
        ui.measured = null
        ui.profileHeight = null
        if (ui.tray == Tray.FACTS) ui.tray = Tray.NONE
        globe.call("sight", "on" to false)
        globe.call("measure_clear")
        refreshMarkers()
    }

    override fun driveLine() = street.driveLine()

    // --- Saving an area --------------------------------------------------------------------

    /** The frame first round the middle of the screen, clear of the height scale and the pill. */
    internal fun chooseArea() {
        letGo()
        val view = globeView ?: return
        val density = resources.displayMetrics.density
        val (wide, high) = view.width / density to view.height / density
        setArea(Rect(wide * 0.1f, high * 0.16f, wide * 0.78f, high * 0.66f))
    }

    private fun askArea(call: String, area: Rect) = globe.call(
        call, "x0" to area.left.toDouble(), "y0" to area.top.toDouble(), "x1" to area.right.toDouble(), "y1" to area.bottom.toDouble(),
        "buildings" to ui.areaBuildings, "name" to ui.place,
    )?.let { JSONObject(it) }

    override fun setArea(area: Rect?) {
        ui.area = area
        val plan = area?.let { askArea("area_plan", it) }
        ui.areaMb = plan?.optInt("mb") ?: 0
        ui.areaHasRoom = plan?.optBoolean("buildings") ?: true
        tellNote()
    }

    override fun setAreaBuildings(on: Boolean) {
        ui.areaBuildings = on
        setArea(ui.area)
    }

    override fun saveArea() {
        val area = ui.area ?: return
        val id = askArea("save_area", area)?.takeIf { !it.isNull("id") }?.getLong("id")
            ?: return toast(getString(R.string.offline_none))
        feel(HapticFeedbackConstants.CONFIRM)
        setArea(null)
        layersChanged()
        showArea(id, fly = false)
        watchDownload()
    }

    /** Looks at the download each second, its app asleep or not. */
    private val watch = object : Runnable {
        override fun run() {
            wake()
            tellNote()
            refreshArea()
            if (ui.download != null) main.postDelayed(this, FEED_WATCH_MS)
        }
    }

    internal fun watchDownload() {
        main.removeCallbacks(watch)
        main.post(watch)
    }

    // --- Settings ----------------------------------------------------------------------------

    internal fun showsStatistics() = stats.visibility == View.VISIBLE
    internal fun showStatistics(on: Boolean) { stats.visibility = if (on) View.VISIBLE else View.GONE }

    /** The launcher icon in use: one of the manifest's three aliases. */
    internal fun currentIcon(): String = listOf("IconFlower", "IconMac").firstOrNull { alias ->
        packageManager.getComponentEnabledSetting(ComponentName(this, "$packageName.$alias")) ==
            PackageManager.COMPONENT_ENABLED_STATE_ENABLED
    } ?: "IconGlobe"

    /** Shows `alias`'s icon in the launcher (it may take the launcher a moment). */
    internal fun setIcon(alias: String) {
        for (other in LAUNCHER_ICONS) {
            val state = if (other == alias) PackageManager.COMPONENT_ENABLED_STATE_ENABLED
                else PackageManager.COMPONENT_ENABLED_STATE_DISABLED
            packageManager.setComponentEnabledSetting(
                ComponentName(this, "$packageName.$other"), state, PackageManager.DONT_KILL_APP,
            )
        }
    }

    internal fun looksAround() = lookAround

    /** Stands still over the spot and looks where the phone points. */
    internal fun setLookAround(on: Boolean) {
        if (on == lookAround) return
        lookAround = on && senseLook()
        ui.looking = lookAround
        refreshQuick()
        // Nobody touches the screen meanwhile.
        globeView?.keepScreenOn = lookAround
        // The picture stays level by itself: a screen turning over as well would jump.
        requestedOrientation =
            if (lookAround) ActivityInfo.SCREEN_ORIENTATION_LOCKED else ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        if (lookAround) {
            feel(HapticFeedbackConstants.CONFIRM)
            toast(getString(R.string.look_around_help))
        } else {
            sensors.stopOrientation()
            globe.call("look_end")
        }
        wake()
    }

    private fun senseLook() = sensors.startOrientation(without = ui.heading)

    override fun chooseQuick(place: Int) {
        feel(HapticFeedbackConstants.LONG_PRESS)
        open(quickPlace(place))
    }

    override fun roadUnder(at: Offset): Offset? {
        val dp = resources.displayMetrics.density
        return blueRoad(at.x / dp, at.y / dp, MAN_REACH_DP)?.let { Offset(it.getDouble("x").toFloat() * dp, it.getDouble("y").toFloat() * dp) }
    }

    override fun dropMan(at: Offset) {
        val dp = resources.displayMetrics.density
        val place = blueRoad(at.x / dp, at.y / dp, MAN_REACH_DP) ?: globe.call("pick", "x" to at.x / dp, "y" to at.y / dp)?.let { JSONObject(it) } ?: return
        standOnStreet(place.getDouble("lat"), place.getDouble("lon"))
    }

    // --- Location and compass ------------------------------------------------------------------

    /** Brings the globe to where the phone is, and no more (Julien, 25 Dec 2026). */
    override fun locate() {
        if (checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) != PackageManager.PERMISSION_GRANTED &&
            checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION) != PackageManager.PERMISSION_GRANTED
        ) {
            requestPermissions(arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION), REQUEST_LOCATION)
            return
        }
        sensors.startLocation()
        val found = globe.call("locate")?.let { JSONObject(it).optBoolean("ok") } == true
        if (found) {
            located = true
        } else {
            locateWhenFound = true
            toast(getString(R.string.location_waiting))
        }
        wake()
    }

    override fun northUp() {
        // Looking around, it comes down onto the spot stood over.
        globe.call("north_up")
        setLookAround(false)
        feel(HapticFeedbackConstants.CONFIRM)
        wake()
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<String>, results: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, results)
        if (requestCode == MountainsMode.REQUEST_MOUNTAINS) mountains.answered()
        if (requestCode == NightMode.REQUEST_NIGHT) night.answered()
        if (requestCode == NightMode.REQUEST_NIGHT_CAMERA) night.cameraAnswered()
        if (requestCode == REQUEST_MEDIA_PLACE) pickOwnPhotos()
        if (requestCode != REQUEST_LOCATION) return
        if (results.any { it == PackageManager.PERMISSION_GRANTED }) locate()
        else toast(getString(R.string.location_denied))
    }

    // --- Sharing, files and links ----------------------------------------------------------------

    internal fun shareText(text: String, subject: String) {
        val send = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_SUBJECT, subject)
            putExtra(Intent.EXTRA_TEXT, text)
        }
        startActivity(Intent.createChooser(send, subject))
    }

    internal fun sharePicture() {
        val file = File(ShareProvider.shareFolder(this), "globecraft.png")
        var saved = globe.call("save_frame", "path" to file.absolutePath)?.let { JSONObject(it).optBoolean("ok") } == true
        ui.away?.let { saved = saveWorldPicture(file, overlay, if (it.small) null else readPicture(file)) }
        if (!saved) return
        val send = Intent(Intent.ACTION_SEND).apply {
            type = "image/png"
            putExtra(Intent.EXTRA_STREAM, ShareProvider.uri(file.name))
            putExtra(Intent.EXTRA_TEXT, globe.call("share_text"))
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        startActivity(Intent.createChooser(send, getString(R.string.share_picture)))
    }

    internal fun shareLog() = shareText("${lastExits()}\n\n${GlobeNative.log() ?: "No log."}", "GlobeCraft log")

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
        wake()
    }

    private fun handleIntent(intent: Intent?) {
        val data = intent?.data ?: return
        if (data.scheme == "globecraft") {
            globe.call("open_link", "text" to data.toString())
            street.beginLink(data.toString())
        } else {
            openKml(data)
        }
        wake()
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
        if (requestCode == REQUEST_OWN_PHOTOS && resultCode == RESULT_OK) data?.let(::addOwnPhotos)
    }

    // --- Lifecycle -------------------------------------------------------------------

    override fun onResume() {
        super.onResume()
        if (handle == 0L) return
        globe.call("motion_quality", "share" to prefs().getFloat("motion", 0.5f).toDouble())
        moveLess()
        sensors.startNetwork()
        if (located) sensors.startLocation()
        if (mountains.open) mountains.go() else if (night.open) night.go() else if (street.open) street.go() else if (lookAround) senseLook()
        globe.call("layers")?.let { keepLiveMoving(JSONObject(it)) }
        wake()
    }

    override fun onPause() {
        super.onPause()
        if (handle == 0L) return
        globeView?.pause()
        globe.call(WORLDS_ON_CHIP, "rest" to true)
        globe.call(TRIANGLES_ON_CHIP, "rest" to true)
        main.removeCallbacks(liveTick)
        main.removeCallbacks(windTick)
        if (ui.playing) setPlaying(false)
        mountains.halt()
        night.halt()
        street.halt()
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

    override fun onDestroy() {
        main.removeCallbacksAndMessages(null)
        globeView?.close()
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
        /** Recent searches kept. */
        const val MAX_RECENT = 8
        /** The view's name and the notes are asked for this often. */
        const val POLL_MS = 400L
        /** Longer than the pause within a double tap. */
        const val LET_GO_MS = 350L
        /** The dragged figure steps onto a blue road this near. */
        const val MAN_REACH_DP = 32f
        const val KEPT_VIEW = "view"
        const val KEPT_PAGE = "page"
        const val FEED_REFRESH_MS = 3_000L
        const val FEED_WATCH_MS = 1_000L
        const val CRAFT_REFRESH_MS = 1_000L
        const val WIND_STEP_MS = 33L
        /** Playing: seconds of the globe's time a second, thirty steps a second. */
        const val PLAY_RATE = 3_600.0
        const val PLAY_FLIGHT_RATE = 600.0
        const val SHORT_TRIP_SECS = 30 * 3_600.0
        const val PLAY_STEP_MS = 33L
    }
}
