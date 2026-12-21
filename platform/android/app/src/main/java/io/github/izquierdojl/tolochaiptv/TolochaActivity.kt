package io.github.izquierdojl.tolochaiptv

import android.app.NativeActivity
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import java.io.File
import java.util.concurrent.LinkedBlockingQueue
import kotlin.concurrent.thread

/**
 * The app is native; this class only opens the document picker (FR-006, T055) because Android
 * does not let an app read arbitrary files. The picked document is copied to the private storage
 * of the app, and its copy is what the playlist keeps.
 */
class TolochaActivity : NativeActivity() {
    // The answer of the picker: "<stored path>\t<original name>", or "" if nothing was picked.
    private val answers = LinkedBlockingQueue<String>()

    /**
     * Called from a worker thread of the native code: opens the picker and waits for the user.
     * Returns "<stored path>\t<original name>", or null if the user cancelled or the copy failed.
     */
    fun pickPlaylist(): String? {
        answers.clear()
        runOnUiThread {
            val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                addCategory(Intent.CATEGORY_OPENABLE)
                // Playlists have no reliable MIME type (audio/x-mpegurl, text/plain, ...).
                type = "*/*"
            }
            startActivityForResult(intent, PICK_PLAYLIST)
        }
        return answers.take().ifEmpty { null }
    }

    @Deprecated("NativeActivity is not a ComponentActivity")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != PICK_PLAYLIST) return
        val uri = data?.data
        if (resultCode != RESULT_OK || uri == null) {
            answers.put("")
            return
        }
        // Reading can be slow: not on the UI thread.
        thread { answers.put(copyToPrivateStorage(uri)) }
    }

    private fun copyToPrivateStorage(uri: Uri): String {
        return try {
            val name = contentResolver.query(uri, null, null, null, null)?.use { cursor ->
                val column = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                if (column >= 0 && cursor.moveToFirst()) cursor.getString(column) else null
            } ?: "playlist.m3u"
            val dir = File(filesDir, "imports").apply { mkdirs() }
            val stored = File(dir, "${System.currentTimeMillis()}.m3u")
            val input = contentResolver.openInputStream(uri) ?: return ""
            input.use { source -> stored.outputStream().use { source.copyTo(it) } }
            "${stored.absolutePath}\t$name"
        } catch (e: Exception) {
            ""
        }
    }

    private companion object {
        const val PICK_PLAYLIST = 1
    }
}
