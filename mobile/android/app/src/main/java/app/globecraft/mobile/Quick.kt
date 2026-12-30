package app.globecraft.mobile


/*
 * The quick buttons under the compass: up to five layers, views or tools, always there,
 * chosen in Settings or by holding one down (Julien, 25 Dec 2026; these five first,
 * 30 Dec 2026).
 */

/** A quick button: outlined while off, filled while on; a view ([mode]) shows on a light disc. */
class Quick(
    val id: String,
    val name: String,
    val icon: QuickIcon,
    val on: Boolean = false,
    val mode: Boolean = false,
    val run: () -> Unit = {},
)

/** Its lines, and the shapes filled while it is on. */
class QuickIcon(val line: String, val fill: String = "")

private const val NOTHING = "none"
private const val QUICK_BUTTONS = 5
private val FIRST_QUICK = listOf("light", "relief", "mountains", "night", STREET_QUICK)
/** Named anew when there were five: what was chosen of four does not hide the fifth. */
private const val CHOSEN = "quick_buttons"
/** While on, the figure to be dragged onto a road (StreetMan.kt). */
internal const val STREET_QUICK = "street"

private const val HILLS = "M2.500 19 9 7.500l3.800 6.300 2.700-4.300 6 9.500z"
private const val CLOUD = "M7.500 18.500a4 4 0 0 1-.4-8 5.500 5.500 0 0 1 10.500-1 4.500 4.500 0 0 1-.6 9z"
private const val STAR = "M12 3.200l2.600 5.700 6.200.7-4.600 4.200 1.300 6.100L12 16.800l-5.500 3.100 1.300-6.100-4.600-4.200 6.200-.7z"
private const val HOUSES = "M4 20V10.500h6V20zM10 20V4.500h7V20zM17 20v-7.500h3.500V20z"
/** A town under its dome of light. */
const val DOME = "M2.500 19a9.500 9.500 0 0 1 19 0zM6.500 19v-3.500h3V19M9.500 19v-6.500h4V19M13.500 19v-4.500h3.500V19"
private const val SHIP = "M12 3c2.600 2.400 4 5 4 8v7.500a2 2 0 0 1-2 2h-4a2 2 0 0 1-2-2V11c0-3 1.400-5.600 4-8z"
/** The sun's disc, half in the night. */
private const val DISC = "M12 6.500a5.500 5.500 0 1 0 0 11 5.500 5.500 0 0 0 0-11z"
private const val RAYS = "M12 6.500v11M9.500 2.700l.5 1.500M4.800 5.800l1.200 1.200M2.300 10.300l1.700.3M2.300 13.700l1.700-.3M4.800 18.200l1.200-1.200M9.500 21.300l.5-1.500" +
    "M17.300 5.300v.01M20.300 8.800v.01M21.500 12.500v.01M20 16.300v.01M17 19v.01"

/** Every quick button there is, as things stand. */
internal fun MainActivity.quickChoices(): List<Quick> {
    val now = layersNow()
    val extras = prefs().getStringSet("extras", emptySet())!!
    fun layers(id: String, name: Int, icon: QuickIcon, vararg keys: String): Quick {
        val on = keys.all { now.optBoolean(it) }
        return Quick(id, getString(name), icon, on) { keys.forEach { setLayer(it, !on) } }
    }
    fun extra(id: String, name: Int, icon: QuickIcon) =
        Quick(id, getString(name), icon, id in extras) { setExtra(id, id !in extras) }
    return listOf(
        Quick("look", getString(R.string.look_around), QuickIcon(Icons.LOOK), ui.looking, mode = true) { setLookAround(!ui.looking) },
        Quick("mountains", getString(R.string.mountains), QuickIcon(Icons.MOUNTAINS)) { mountains.begin() },
        Quick("night", getString(R.string.night_sky), QuickIcon(Icons.DIPPER)) { night.begin() },
        Quick(STREET_QUICK, getString(R.string.street_view), QuickIcon(Icons.FIGURE), ui.streets, mode = true) { if (ui.streets) letGo() else chooseStreet() },
        layers("light", R.string.sun_and_night, QuickIcon("$DISC$RAYS", "M12 6.500a5.500 5.500 0 0 0 0 11z"), "sunlight", "night_lights"),
        layers("relief", R.string.relief, QuickIcon(HILLS, HILLS), "relief"),
        layers("clouds", R.string.clouds, QuickIcon(CLOUD, CLOUD), "clouds"),
        layers("names", R.string.names_and_borders, QuickIcon("M3 18.500 8.500 5 14 18.500M5 14h7M18 11.500a3.500 3.500 0 1 0 0 7 3.500 3.500 0 0 0 0-7zM21.500 11.500v7", ""), "labels", "borders"),
        layers("buildings", R.string.buildings, QuickIcon(HOUSES, HOUSES), "buildings"),
        layers("stars", R.string.stars, QuickIcon(STAR, STAR), "stars"),
        layers("aircraft", R.string.aircraft, QuickIcon(Icons.PLANE, Icons.PLANE), "aircraft"),
        extra("lib:light_pollution", R.string.light_pollution, QuickIcon(DOME, "M2.500 19a9.500 9.500 0 0 1 19 0z")),
        extra("ships", R.string.ships, QuickIcon(SHIP, SHIP)),
        Quick("measure", getString(R.string.measure), QuickIcon(Icons.RULER)) { startMeasure() },
        Quick("worlds", getString(R.string.other_worlds), QuickIcon(Icons.WORLD)) { openWorlds() },
    )
}

private fun MainActivity.quickIds() =
    (prefs().getString(CHOSEN, null)?.split(',') ?: FIRST_QUICK).let { ids -> List(QUICK_BUTTONS) { ids.getOrNull(it) ?: NOTHING } }

/** The chosen ones, read anew as the layers change. */
internal fun MainActivity.refreshQuick() {
    val all = (ui.away?.let(::quickThere) ?: quickChoices()).associateBy { it.id }
    val chosen = quickIds()
    ui.quick = chosen.map { all[it] } + listOfNotNull(all[STREET_QUICK].takeIf { ui.streets && STREET_QUICK !in chosen })
}

internal const val QUICK_PAGE = "quick"

/** The places and what stands in each. */
internal fun MainActivity.quickPage(): Page {
    val all = quickChoices().associateBy { it.id }
    val lines = quickIds().mapIndexed { place, id ->
        val chosen = all[id]
        Line.Go(
            Act(getString(R.string.quick_button, place + 1), chosen?.icon?.line) { open(quickPlace(place, ::quickPage)) },
            further = true, value = chosen?.name ?: getString(R.string.quick_none),
        )
    }
    return Page(QUICK_PAGE, getString(R.string.quick_buttons), listOf(Line.Note(getString(R.string.quick_help))) + lines, back = ::showSettings)
}

/** What may stand in one [place]; chosen elsewhere already, the two change places. */
internal fun MainActivity.quickPlace(place: Int, from: (() -> Page)? = null): Page {
    val now = quickIds()
    fun choose(id: String) {
        val ids = now.toMutableList()
        val other = ids.indexOf(id).takeIf { id != NOTHING && it >= 0 }
        other?.let { ids[it] = ids[place] }
        ids[place] = id
        prefs().edit().putString(CHOSEN, ids.joinToString(",")).apply()
        refreshQuick()
        if (from == null) ui.rest() else open(from())
    }
    fun line(id: String, name: String, icon: String?) =
        Line.Go(Act(name, icon) { choose(id) }, value = getString(R.string.quick_now).takeIf { id == now[place] })
    return Page(
        "quick:$place", getString(R.string.quick_button, place + 1),
        quickChoices().map { line(it.id, it.name, it.icon.line) } + line(NOTHING, getString(R.string.quick_none), null),
        back = from?.let { { open(it()) } },
    )
}
