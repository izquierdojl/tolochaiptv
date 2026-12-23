package io.github.izquierdojl.tolochaiptv

import android.app.NativeActivity
import android.app.PendingIntent
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.wifi.WifiManager
import android.content.IntentFilter
import android.content.pm.PackageInfo
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.provider.Settings
import android.view.KeyEvent
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/**
 * The app is native; this class does what the native side cannot:
 *
 *  - It opens the document picker (FR-006, T055), because Android does not let an app read
 *    arbitrary files. The picked document is copied to the private storage of the app, and its
 *    copy is what the playlist keeps.
 *  - It translates the remote control keys that Slint drops (T037, research.md R-01).
 *  - It hands a new version to the system installer and opens addresses in the browser
 *    (specification 005, research.md R-54 and R-56).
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
            try {
                startActivityForResult(intent, PICK_PLAYLIST)
            } catch (e: ActivityNotFoundException) {
                answers.put("")
            }
        }
        return answers.take().ifEmpty { null }
    }

    /**
     * The backup to import, copied to the private cache: its path, null if nothing was picked,
     * or "!" if there is nothing to pick files with. Called from a worker thread.
     */
    fun pickBackup(): String? {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
        }
        return ask(intent, PICK_BACKUP)
    }

    /** Where to save a backup: the address of the new document, null or "!" as above. */
    fun createBackup(name: String): String? {
        val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "application/octet-stream"
            putExtra(Intent.EXTRA_TITLE, name)
        }
        return ask(intent, CREATE_BACKUP)
    }

    /** Copies the finished, already encrypted backup into the document. */
    fun saveBackup(address: String, path: String): Boolean = try {
        contentResolver.openOutputStream(Uri.parse(address), "wt")?.use { out ->
            File(path).inputStream().use { it.copyTo(out) }
            true
        } ?: false
    } catch (e: Exception) {
        false
    }

    /** Removes a document that could not be written. */
    fun deleteDocument(address: String) {
        try {
            DocumentsContract.deleteDocument(contentResolver, Uri.parse(address))
        } catch (e: Exception) {
            // Some providers do not allow it: the document stays empty.
        }
    }

    private fun ask(intent: Intent, request: Int): String? {
        answers.clear()
        runOnUiThread {
            try {
                startActivityForResult(intent, request)
            } catch (e: ActivityNotFoundException) {
                answers.put("!")
            }
        }
        return answers.take().ifEmpty { null }
    }

    /** Where temporary files of the app go. */
    fun cachePath(): String = cacheDir.absolutePath

    /** Whether the user allows this app to install packages. */
    fun canInstall(): Boolean = packageManager.canRequestPackageInstalls()

    /** The setting that allows it; televisions without that screen get the security one. */
    fun openInstallSettings() {
        runOnUiThread {
            val own = Intent(
                Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                Uri.parse("package:$packageName"),
            )
            for (intent in listOf(own, Intent(Settings.ACTION_SECURITY_SETTINGS))) {
                try {
                    startActivity(intent)
                    break
                } catch (e: ActivityNotFoundException) {
                    // Only the explanation on screen is left.
                }
            }
        }
    }

    /** Free bytes where downloads are written. */
    fun freeSpace(): Long = cacheDir.usableSpace

    /** Opens an address outside the app; false if nothing can. */
    fun openLink(url: String): Boolean = try {
        startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        true
    } catch (e: ActivityNotFoundException) {
        false
    }

    /**
     * Checks a downloaded package and hands it to the installer of the system. Called from a
     * worker thread of the native code; `sha256` is empty if the release announced none.
     */
    fun installPackage(path: String, size: Long, sha256: String): Int {
        val apk = File(path)
        return try {
            if (apk.length() != size || (sha256.isNotEmpty() && digest(apk) != sha256)) {
                return INSTALL_INVALID
            }
            val new = archiveInfo(apk) ?: return INSTALL_INVALID
            val installed = packageInfo(packageName)
            if (new.packageName != packageName || versionCode(new) <= versionCode(installed)) {
                return INSTALL_INVALID
            }
            val signers = signers(new)
            if (signers.isEmpty() || signers != signers(installed)) return INSTALL_OTHER_SIGNATURE
            commit(apk)
        } catch (e: Exception) {
            INSTALL_REJECTED
        }
    }

    private fun digest(file: File): String {
        val hash = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val read = input.read(buffer)
                if (read < 0) break
                hash.update(buffer, 0, read)
            }
        }
        return hash.digest().joinToString("") { "%02x".format(it) }
    }

    @Suppress("DEPRECATION")
    private fun signatureFlags(): Int = if (Build.VERSION.SDK_INT >= 28) {
        PackageManager.GET_SIGNING_CERTIFICATES
    } else {
        PackageManager.GET_SIGNATURES
    }

    private fun packageInfo(name: String): PackageInfo =
        packageManager.getPackageInfo(name, signatureFlags())

    private fun archiveInfo(apk: File): PackageInfo? =
        packageManager.getPackageArchiveInfo(apk.absolutePath, signatureFlags())

    @Suppress("DEPRECATION")
    private fun versionCode(info: PackageInfo): Long =
        if (Build.VERSION.SDK_INT >= 28) info.longVersionCode else info.versionCode.toLong()

    @Suppress("DEPRECATION")
    private fun signers(info: PackageInfo): Set<String> {
        val signatures = if (Build.VERSION.SDK_INT >= 28) {
            info.signingInfo?.apkContentsSigners
        } else {
            info.signatures
        }
        return signatures?.map { it.toCharsString() }?.toSet() ?: emptySet()
    }

    /** Writes the install session and waits for the first answer of the system. */
    private fun commit(apk: File): Int {
        val installer = packageManager.packageInstaller
        val parameters = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
        parameters.setAppPackageName(packageName)
        val id = installer.createSession(parameters)
        val result = LinkedBlockingQueue<Int>()
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                if (intent.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1) != id) return
                val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, -1)
                result.put(
                    when (status) {
                        PackageInstaller.STATUS_PENDING_USER_ACTION -> confirm(intent)
                        PackageInstaller.STATUS_SUCCESS -> INSTALL_OPENED
                        PackageInstaller.STATUS_FAILURE_CONFLICT -> INSTALL_OTHER_SIGNATURE
                        PackageInstaller.STATUS_FAILURE_INVALID -> INSTALL_INVALID
                        else -> INSTALL_REJECTED
                    },
                )
            }
        }
        val action = "$packageName.INSTALL_STATUS"
        if (Build.VERSION.SDK_INT >= 33) {
            registerReceiver(receiver, IntentFilter(action), Context.RECEIVER_NOT_EXPORTED)
        } else {
            // Only this app holds the permission; the answers come in its name.
            registerReceiver(
                receiver,
                IntentFilter(action),
                "$packageName.INSTALL_STATUS_PERMISSION",
                null,
            )
        }
        try {
            installer.openSession(id).use { session ->
                session.openWrite("update.apk", 0, apk.length()).use { output ->
                    apk.inputStream().use { it.copyTo(output) }
                    session.fsync(output)
                }
                // The system fills in the status, so the intent must be mutable.
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                    (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)
                val status = PendingIntent.getBroadcast(this, id, Intent(action).setPackage(packageName), flags)
                session.commit(status.intentSender)
            }
            return result.poll(INSTALL_WAIT_SECONDS, TimeUnit.SECONDS) ?: INSTALL_REJECTED
        } catch (e: Exception) {
            installer.abandonSession(id)
            return INSTALL_REJECTED
        } finally {
            unregisterReceiver(receiver)
        }
    }

    /** The system asks the user: its own screen is shown. */
    @Suppress("DEPRECATION")
    private fun confirm(intent: Intent): Int {
        val screen = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT) ?: return INSTALL_REJECTED
        return try {
            startActivity(screen.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            INSTALL_OPENED
        } catch (e: ActivityNotFoundException) {
            INSTALL_REJECTED
        }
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
        holdMulticast(false)
        super.onPause()
    }

    override fun onResume() {
        super.onResume()
        holdMulticast(wantsMulticast)
        onForeground()
    }

    private external fun onForeground()

    private var wantsMulticast = false
    private var multicastLock: WifiManager.MulticastLock? = null

    /**
     * Without this lock the Wi-Fi drops the announcements of other devices. It costs battery,
     * so it is only held on screen and while sharing or looking for a device.
     */
    fun setMulticast(on: Boolean) {
        runOnUiThread {
            wantsMulticast = on
            holdMulticast(on)
        }
    }

    private fun holdMulticast(on: Boolean) {
        val lock = multicastLock ?: run {
            val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
            wifi?.createMulticastLock("sharing")?.apply { setReferenceCounted(false) }
        } ?: return
        multicastLock = lock
        if (on) lock.acquire() else if (lock.isHeld) lock.release()
    }

    private external fun onBackground()

    @Deprecated("NativeActivity is not a ComponentActivity")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode !in PICK_PLAYLIST..CREATE_BACKUP) return
        val uri = data?.data
        if (resultCode != RESULT_OK || uri == null) {
            answers.put("")
            return
        }
        if (requestCode == CREATE_BACKUP) {
            answers.put(uri.toString())
            return
        }
        // Reading can be slow: not on the UI thread.
        thread {
            answers.put(if (requestCode == PICK_BACKUP) copyBackup(uri) else copyToPrivateStorage(uri))
        }
    }

    private fun copyBackup(uri: Uri): String = try {
        val copy = File.createTempFile("import", ".tolocha", cacheDir)
        val input = contentResolver.openInputStream(uri)
        if (input == null) {
            copy.delete()
            ""
        } else {
            input.use { source -> copy.outputStream().use { source.copyTo(it) } }
            copy.absolutePath
        }
    } catch (e: Exception) {
        ""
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
        const val PICK_BACKUP = 2
        const val CREATE_BACKUP = 3

        // The answers of installPackage, read by tolocha-app/src/platform/android.rs.
        const val INSTALL_OPENED = 0
        const val INSTALL_INVALID = 1
        const val INSTALL_OTHER_SIGNATURE = 2
        const val INSTALL_REJECTED = 3
        const val INSTALL_WAIT_SECONDS = 120L

        // The keys of tolocha-app/src/platform/remote_keys.rs.
        val REMOTE_KEYS = setOf(
            KeyEvent.KEYCODE_SEARCH,
            KeyEvent.KEYCODE_MEDIA_NEXT,
            KeyEvent.KEYCODE_MEDIA_PREVIOUS,
            KeyEvent.KEYCODE_INFO,
            KeyEvent.KEYCODE_GUIDE,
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
