package app.globecraft.mobile

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.MediaStore
import android.provider.OpenableColumns
import org.json.JSONObject
import java.io.File
import java.io.InputStream
import java.text.DateFormat
import java.util.Date

/*
 * The user's own street photos: picked among the phone's, copied into the app, placed on
 * the map by what the camera wrote into them, and, if the user says so, sent to
 * Panoramax. The work is in Rust (`street/own.rs`).
 */

internal const val OWN_PAGE = "own"
private const val OWN_PHOTO_PAGE = "own_photo"
private const val OWN_ASK_MS = 700L
private const val OWN_FOLDER = "own-photos"

private fun MainActivity.ownPhotos() = JSONObject(globe.call("own_photos") ?: "{}")

/** Opens the page, which keeps itself up to date while it is open. */
internal fun MainActivity.showOwnPhotos() {
    globe.call("own_account", "do" to "look")
    agreed = false
    open(ownPage(ownPhotos()))
    keepOwnPage()
}

private fun MainActivity.keepOwnPage(): Unit = later(OWN_ASK_MS) {
    if (ui.page?.key != OWN_PAGE) return@later
    ui.page = ownPage(ownPhotos())
    keepOwnPage()
}

/** The user has said that the photos are theirs to publish. */
private var agreed = false

private fun MainActivity.ownPage(own: JSONObject): Page {
    val lines = mutableListOf<Line>()
    val photos = own.optJSONArray("photos")
    val count = photos?.length() ?: 0
    if (own.optBoolean("adding")) lines += Line.Note(getString(R.string.own_reading))
    else lines += Line.Go(Act(getString(R.string.own_add), Icons.ADD) { askForPhotos() })
    if (count == 0) lines += Line.Note(getString(R.string.own_none))
    own.optJSONObject("added")?.let { added ->
        if (added.optInt("placed") > 0) lines += Line.Note(getString(R.string.own_placed, added.optInt("placed")))
        lines += refused(added)
        added.words("error")?.let { lines += Line.Note(it) }
    }
    var unsent = 0
    for (n in 0 until count) {
        val photo = photos!!.getJSONObject(n)
        if (photo.isNull("sent")) unsent++
        val about = listOfNotNull(photo.words("day"), "360°".takeIf { photo.optBoolean("round") }).joinToString(" · ")
        lines += Line.Go(Act(photo.optString("title"), Icons.CAMERA) { open(ownPhotoPage(photo)) }, further = true, value = about)
    }
    lines += Line.Heading(getString(R.string.own_panoramax))
    lines += Line.Note(getString(R.string.own_panoramax_help))
    lines += sending(own, unsent)
    return Page(OWN_PAGE, getString(R.string.own_photos), lines)
}

private fun MainActivity.refused(told: JSONObject): List<Line> {
    val list = told.optJSONArray("refused") ?: return emptyList()
    return (0 until list.length()).map { list.getJSONObject(it) }.map { Line.Note(getString(R.string.own_refused, it.optString("file"), it.optString("error"))) }
}

/** The account, and sending the [unsent] photos with it. */
private fun MainActivity.sending(own: JSONObject, unsent: Int): List<Line> {
    val lines = mutableListOf<Line>()
    own.words("error")?.let { lines += Line.Note(it) }
    val account = own.optJSONObject("account")
    val (name, page) = account?.words("name") to account?.words("page")
    val again = { ui.page = ownPage(ownPhotos()) }
    when {
        own.optBoolean("asking") -> lines += Line.Note("…")
        name != null -> {
            val progress = own.optJSONObject("progress")
            val running = progress != null && !progress.optBoolean("finished")
            if (unsent > 0 && !running) {
                lines += Line.Toggle(getString(R.string.own_agree, own.optString("licence")), agreed) { agreed = it; again() }
                if (agreed) lines += Line.Go(Act(getString(R.string.own_send, unsent), Icons.SHARE) {
                    agreed = false
                    globe.call("own_send", "title" to "GlobeCraft, ${DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date())}")
                    again()
                })
            }
            if (progress != null) {
                lines += Line.Note(getString(if (running) R.string.own_sending else R.string.own_sent_all, progress.optInt("done"), progress.optInt("all")))
                lines += refused(progress)
                progress.words("error")?.let { lines += Line.Note(it) }
            }
            lines += Line.Note(getString(R.string.own_connected, name))
            lines += Line.Go(Act(getString(R.string.own_disconnect)) { globe.call("own_account", "do" to "disconnect"); again() })
        }
        page != null -> {
            lines += Line.Note(getString(R.string.own_allow_help))
            link(page, getString(R.string.own_allow))?.let { lines += Line.Go(it) }
            lines += Line.Go(Act(getString(R.string.own_allowed), Icons.ON) { globe.call("own_account", "do" to "look"); again() })
        }
        else -> lines += Line.Go(Act(getString(R.string.own_connect), Icons.OUT) { globe.call("own_account", "do" to "connect"); again() })
    }
    return lines
}

private fun MainActivity.ownPhotoPage(photo: JSONObject): Page {
    val id = photo.getString("id")
    val (lat, lon) = photo.getDouble("lat") to photo.getDouble("lon")
    val lines = mutableListOf<Line>()
    if (photo.optBoolean("placed")) lines += Line.Note(getString(R.string.own_by_hand))
    lines += Line.Go(Act(getString(R.string.own_show), Icons.EYE) { showOwn(id, lat, lon) })
    lines += Line.Go(Act(getString(R.string.own_go), Icons.PIN) { ui.rest(); setExtra("photos", true); goTo(lat, lon, NEAR_KM) })
    lines += Line.Go(Act(getString(R.string.own_here), Icons.LOCATE) { globe.call("own_place", "id" to id); refreshMarkers(); showOwnPhotos() })
    link(photo.words("sent"), getString(R.string.own_sent))?.let { lines += Line.Go(it) }
    lines += Line.Go(Act(getString(R.string.own_remove), Icons.BIN) {
        val path = globe.call("own_remove", "id" to id)?.let { JSONObject(it).words("path") }
        // The app's own copy; the phone's picture stays.
        path?.let(::File)?.takeIf { it.parentFile == ownFolder() }?.delete()
        refreshMarkers()
        showOwnPhotos()
    })
    return Page(OWN_PHOTO_PAGE, photo.optString("title"), lines, back = ::showOwnPhotos)
}

private const val NEAR_KM = 0.6

/** The photo itself, which street view finds on the map's layer. */
private fun MainActivity.showOwn(id: String, lat: Double, lon: Double) {
    ui.rest()
    setExtra("photos", true)
    street.begin(lat, lon, id)
}

/** Left out of the phone's backup, which such large files would fill. */
private fun MainActivity.ownFolder() = File(noBackupFilesDir, OWN_FOLDER).apply { mkdirs() }

/** The phone hides a picture's place from apps that do not ask for it. */
private fun MainActivity.askForPhotos() {
    if (checkSelfPermission(Manifest.permission.ACCESS_MEDIA_LOCATION) == PackageManager.PERMISSION_GRANTED) pickOwnPhotos()
    else requestPermissions(arrayOf(Manifest.permission.ACCESS_MEDIA_LOCATION), REQUEST_MEDIA_PLACE)
}

/** Without that permission a photo stands where one looks at the map. */
internal fun MainActivity.pickOwnPhotos() {
    val open = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
        addCategory(Intent.CATEGORY_OPENABLE)
        type = "image/*"
        putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("image/jpeg", "image/png", "image/webp"))
        putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
    }
    @Suppress("DEPRECATION")
    startActivityForResult(open, REQUEST_OWN_PHOTOS)
}

internal const val REQUEST_OWN_PHOTOS = 7
internal const val REQUEST_MEDIA_PLACE = 8

/** Copies the pictures picked into the app, whole with what the camera wrote, and adds them. */
internal fun MainActivity.addOwnPhotos(data: Intent) {
    val picked = data.clipData?.let { clip -> (0 until clip.itemCount).map { clip.getItemAt(it).uri } } ?: listOfNotNull(data.data)
    val folder = ownFolder()
    Thread {
        val paths = picked.mapNotNull { uri ->
            runCatching {
                val file = free(folder, nameOf(uri))
                original(uri).use { from -> file.outputStream().use { from.copyTo(it) } }
                file.absolutePath
            }.getOrNull()
        }
        runOnUiThread {
            if (isDestroyed) return@runOnUiThread
            if (paths.isEmpty()) return@runOnUiThread toast(getString(R.string.photo_not_read))
            globe.call("own_add", "paths" to org.json.JSONArray(paths))
            setExtra("photos", true)
            showOwnPhotos()
        }
    }.start()
}

/** The picture as it was taken, with its place, where the phone gives it out. */
private fun MainActivity.original(uri: Uri): InputStream {
    val whole = runCatching { contentResolver.openInputStream(MediaStore.setRequireOriginal(MediaStore.getMediaUri(this, uri)!!)) }.getOrNull()
    return whole ?: contentResolver.openInputStream(uri)!!
}

private fun MainActivity.nameOf(uri: Uri): String {
    val name = contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
    return (name ?: "photo.jpg").replace(Regex("[^\\p{L}\\p{N} ._()-]+"), "_").trimStart('.').takeLast(120).ifEmpty { "photo.jpg" }
}

/** A file of that name that is not there yet. */
private fun free(folder: File, name: String): File {
    var file = File(folder, name)
    var n = 2
    while (file.exists()) file = File(folder, "${name.substringBeforeLast('.')} ($n)${name.substringAfterLast('.', "").let { if (it.isEmpty()) "" else ".$it" }}").also { n++ }
    return file
}
