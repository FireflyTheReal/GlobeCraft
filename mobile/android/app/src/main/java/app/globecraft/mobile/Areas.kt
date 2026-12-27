package app.globecraft.mobile

import android.app.AlertDialog
import org.json.JSONArray
import org.json.JSONObject

/*
 * The areas saved for use without a connection: their list, and the card of one with its
 * download. They stay on the phone until they are removed here.
 */

private fun MainActivity.areas(): List<JSONObject> =
    JSONArray(globe.call("areas") ?: "[]").let { list -> (0 until list.length()).map { list.getJSONObject(it) } }

/** How an area stands: its size once saved, else how far it is. */
private fun MainActivity.standing(area: JSONObject): String = when (area.optString("state")) {
    "saved" -> getString(R.string.area_saved, area.optInt("mb"))
    "saving" -> getString(R.string.saving, area.optInt("percent"))
    "waiting" -> getString(R.string.waits_for_wifi)
    else -> getString(R.string.area_stopped, area.optInt("percent"))
}

/** The list, to save another from its top; null while there is none. */
internal fun MainActivity.savedAreas(): Page? {
    val list = areas().ifEmpty { return null }
    val lines = list.map { area ->
        Line.Go(Act("${area.optString("name")}, ${standing(area)}", Icons.DOWN) { ui.rest(); showArea(area.optLong("id"), fly = true) })
    }
    return Page("areas", getString(R.string.saved_areas), listOf(Line.Go(Act(getString(R.string.new_area), Icons.ADD) { ui.rest(); chooseArea() })) + lines)
}

/** The card of area [id]; [fly]: goes there, over the imagery that is kept. */
internal fun MainActivity.showArea(id: Long, fly: Boolean) {
    val area = areas().firstOrNull { it.optLong("id") == id } ?: return
    letGo()
    if (fly) {
        val world = area.getString("world")
        goTo(area.getDouble("lat"), area.getDouble("lon"), (area.optDouble("km") * AREA_FROM).coerceAtLeast(1.0), world)
        if (world == EARTH) setLayer("basemap", "sentinel2")
        globe.call("clear_pin")
    }
    ui.page = null
    ui.card = areaCard(area)
    watchDownload()
}

/** The open area's card as it stands now. */
internal fun MainActivity.refreshArea() {
    val id = ui.card?.id?.takeIf { it.startsWith(AREA) }?.removePrefix(AREA)?.toLongOrNull() ?: return
    val area = areas().firstOrNull { it.optLong("id") == id }
    if (area == null) letGo() else ui.card = areaCard(area)
}

private fun MainActivity.areaCard(area: JSONObject): Card {
    val id = area.optLong("id")
    fun change(what: String) = Act(getString(if (what == "stop") R.string.stop else R.string.go_on)) {
        globe.call("change_area", "id" to id, "do" to what)
        watchDownload()
    }
    val saved = area.optString("state") == "saved"
    val remove = Act(getString(R.string.remove), Icons.BIN) { removeArea(id, area.optString("name")) }
    return Card(
        "$AREA$id", area.optString("name"), standing(area), emptyList(),
        main = if (saved) remove else change(if (area.optString("state") == "stopped") "resume" else "stop"),
        acts = if (saved) emptyList() else listOf(remove),
    )
}

private fun MainActivity.removeArea(id: Long, name: String) {
    AlertDialog.Builder(this)
        .setMessage(getString(R.string.remove_area, name))
        .setPositiveButton(R.string.remove) { _, _ ->
            globe.call("change_area", "id" to id, "do" to "remove")
            letGo()
            tellNote()
        }
        .setNegativeButton(android.R.string.cancel, null)
        .show()
}

private const val AREA = "area:"
/** The camera's height over an area against its width. */
private const val AREA_FROM = 1.2
