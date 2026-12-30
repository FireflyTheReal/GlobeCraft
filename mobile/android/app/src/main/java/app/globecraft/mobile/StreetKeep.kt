package app.globecraft.mobile

import android.content.ContentValues
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.os.Environment
import android.provider.MediaStore
import java.io.File
import java.io.OutputStream

/* A picture of what one sees in street view, with whose it is written under it. */

private const val JPEG_QUALITY = 92
private const val ALBUM = "GlobeCraft"
/** The strip's letters: this share of the picture's height, and at least so many pixels. */
private const val CREDIT_SHARE = 0.016f
private const val LEAST_LETTERS = 18f

/** [picture] with a strip under it that says [credit]; a long one is written smaller, not cut. */
fun withCredit(picture: Bitmap, credit: String): Bitmap {
    val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(235, 235, 235)
        textSize = (picture.height * CREDIT_SHARE).coerceAtLeast(LEAST_LETTERS)
    }
    val pad = paint.textSize * 0.7f
    paint.textSize *= ((picture.width - 2 * pad) / paint.measureText(credit).coerceAtLeast(1f)).coerceAtMost(1f)
    val strip = (paint.descent() - paint.ascent() + 2 * pad).toInt()
    val out = Bitmap.createBitmap(picture.width, picture.height + strip, Bitmap.Config.ARGB_8888)
    Canvas(out).apply {
        drawColor(Color.rgb(18, 24, 30))
        drawBitmap(picture, 0f, 0f, null)
        drawText(credit, pad, picture.height + pad - paint.ascent(), paint)
    }
    return out
}

private fun Bitmap.write(to: OutputStream) = compress(Bitmap.CompressFormat.JPEG, JPEG_QUALITY, to)

/** Runs [work] beside the interface, then [done] on it with what it gave, or null if it failed. */
private fun <T : Any> MainActivity.beside(work: () -> T?, done: (T?) -> Unit) =
    Thread { val made = runCatching(work).getOrNull(); runOnUiThread { if (!isDestroyed) done(made) } }.start()

/** Hands the picture to another app, with [words] beside it. */
internal fun MainActivity.sharePhoto(picture: Bitmap, credit: String, words: String) = beside({
    File(ShareProvider.shareFolder(this), "globecraft-photo.jpg").also { file -> file.outputStream().use { withCredit(picture, credit).write(it) } }
}) { file ->
    if (file == null) return@beside toast(getString(R.string.photo_not_saved))
    val send = Intent(Intent.ACTION_SEND).apply {
        type = "image/jpeg"
        putExtra(Intent.EXTRA_STREAM, ShareProvider.uri(file.name))
        putExtra(Intent.EXTRA_TEXT, words)
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }
    startActivity(Intent.createChooser(send, getString(R.string.share_photo)))
}

/** Puts the picture among the phone's own, in an album named after the app. */
internal fun MainActivity.savePhoto(picture: Bitmap, credit: String) = beside({
    val about = ContentValues().apply {
        put(MediaStore.Images.Media.DISPLAY_NAME, credit.replace(Regex("[^\\p{L}\\p{N} ._()-]+"), " ").replace(Regex(" +"), " ").trim().take(90) + ".jpg")
        put(MediaStore.Images.Media.MIME_TYPE, "image/jpeg")
        put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/$ALBUM")
    }
    contentResolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, about)?.also { uri ->
        contentResolver.openOutputStream(uri)!!.use { withCredit(picture, credit).write(it) }
    }
}) { uri -> toast(getString(if (uri == null) R.string.photo_not_saved else R.string.photo_saved)) }
