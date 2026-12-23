package io.github.izquierdojl.tolochaiptv

import android.app.NativeActivity
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import android.view.KeyEvent
import java.io.File
import java.util.concurrent.LinkedBlockingQueue
import kotlin.concurrent.thread

/**
 * The app is native; this class does two things the native side cannot:
 *
 *  - It opens the document picker (FR-006, T055), because Android does not let an app read
 *    arbitrary files. The picked document is copied to the private storage of the app, and its
 *    copy is what the playlist keeps.
 *  - It translates the remote control keys that Slint drops (T037, research.md R-01).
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

    /**
     * Slint ignores the channel, search and info keys of a remote control, and an event it leaves
     * unhandled does not return to the native side. They are passed to the native code, which
     * turns them into the keys of the input contract (contracts/input-actions.md).
     */
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (event.keyCode !in REMOTE_KEYS) return super.dispatchKeyEvent(event)
        onRemoteKey(event.keyCode, event.action, event.repeatCount)
        return true
    }

    private external fun onRemoteKey(keyCode: Int, action: Int, repeat: Int)

    /** The system may end the process from the background: the position of a video is saved now. */
    override fun onPause() {
        onBackground()
        super.onPause()
    }

    private external fun onBackground()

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

        // The keys of tolocha-app/src/platform/remote_keys.rs.
        val REMOTE_KEYS = setOf(
            KeyEvent.KEYCODE_SEARCH,
            KeyEvent.KEYCODE_MEDIA_NEXT,
            KeyEvent.KEYCODE_MEDIA_PREVIOUS,
            KeyEvent.KEYCODE_INFO,
            KeyEvent.KEYCODE_CHANNEL_UP,
            KeyEvent.KEYCODE_CHANNEL_DOWN,
            KeyEvent.KEYCODE_MEDIA_TOP_MENU,
            KeyEvent.KEYCODE_TV_MEDIA_CONTEXT_MENU,
        )

        init {
            // NativeActivity loads the library by itself; this makes the JNI name resolve.
            System.loadLibrary("tolocha_app")
        }
    }
}
