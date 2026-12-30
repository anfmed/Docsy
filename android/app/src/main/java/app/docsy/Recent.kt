package app.docsy

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns

/** The last few opened files. */
object Recent {
    private fun prefs(c: Context) = c.getSharedPreferences("recent", Context.MODE_PRIVATE)

    fun list(c: Context): List<Pair<String, Uri>> = prefs(c).getString("files", "")!!.lines()
        .filter { it.contains('\t') }
        .map { it.substringAfter('\t') to Uri.parse(it.substringBefore('\t')) }

    fun add(c: Context, uri: Uri) {
        // Only files whose access can be kept are remembered.
        if (uri.scheme == "file") return put(c, uri.lastPathSegment ?: return, uri)
        val inFolder = android.provider.DocumentsContract.isTreeUri(uri)
        if (!inFolder) try {
            c.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        } catch (e: SecurityException) {
            return
        }
        val name = c.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        } ?: return
        put(c, name, uri)
    }

    private fun put(c: Context, name: String, uri: Uri) {
        val entries = listOf(name.replace('\t', ' ').replace('\n', ' ') to uri) + list(c).filter { it.second != uri }
        prefs(c).edit().putString("files", entries.take(20).joinToString("\n") { "${it.second}\t${it.first}" }).apply()
    }
}
