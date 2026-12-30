package app.globecraft.mobile

import android.content.ContentProvider
import android.content.ContentValues
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import java.io.File
import java.io.FileNotFoundException

/**
 * Lends pictures from the app's `cache/share` folder to the app a picture is shared
 * with (the share sheet), read-only, by name. The app has no AndroidX, so this stands
 * in for its FileProvider.
 */
class ShareProvider : ContentProvider() {
    override fun onCreate() = true

    private fun file(uri: Uri): File {
        val name = uri.lastPathSegment ?: throw FileNotFoundException("no name")
        val folder = shareFolder(context ?: throw FileNotFoundException("no context"))
        val file = File(folder, name)
        // Only files directly in the share folder.
        if (file.parentFile?.canonicalPath != folder.canonicalPath || !file.isFile) {
            throw FileNotFoundException(name)
        }
        return file
    }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor =
        ParcelFileDescriptor.open(file(uri), ParcelFileDescriptor.MODE_READ_ONLY)

    override fun getType(uri: Uri) = if (uri.lastPathSegment?.endsWith(".jpg") == true) "image/jpeg" else "image/png"

    override fun query(
        uri: Uri, projection: Array<out String>?, selection: String?,
        selectionArgs: Array<out String>?, sortOrder: String?,
    ): Cursor {
        val file = file(uri)
        return MatrixCursor(arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)).apply {
            addRow(arrayOf(file.name, file.length()))
        }
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?) = 0
    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?) = 0

    companion object {
        const val AUTHORITY = "app.globecraft.mobile.share"
        fun shareFolder(context: android.content.Context) =
            File(context.cacheDir, "share").apply { mkdirs() }
        fun uri(name: String): Uri = Uri.parse("content://$AUTHORITY/$name")
    }
}
