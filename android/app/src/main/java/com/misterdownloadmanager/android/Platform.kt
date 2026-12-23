package com.misterdownloadmanager.android

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlarmManager
import android.app.DownloadManager
import android.app.PendingIntent
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.os.PowerManager
import android.os.Process
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.util.Log
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import java.io.File
import java.lang.ref.WeakReference
import java.security.KeyStore
import java.util.concurrent.atomic.AtomicLong
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * What only Android's Java side can do for the app (crates/app/src/android.rs `Host`, called
 * from libmdm.so's `JavaHost`): the keystore for sign-ins, the Scheduler's exact alarm, and while
 * downloads run the wake and Wi-Fi locks and the foreground service that keeps the process alive.
 *
 * One entry, [call], so the native side needs a single method signature; it answers `ok:<value>`,
 * `none`, or `err:<why>`.
 */
object Platform {
    private lateinit var app: Context

    /** The activity on screen, for what needs one (Back sending the app to the background). */
    private var activity = WeakReference<Activity>(null)

    /** How many clips were copied since the start: the watch for copied links reads only on a change. */
    private val clips = AtomicLong()

    private var listening = false

    /** MainActivity started the app in this process (not the Scheduler's alarm, [Headless]). */
    private var withScreen = false

    /** Whether MainActivity started the app in this process (the browser needs it running). */
    fun ready(): Boolean = withScreen

    fun init(activity: Activity) {
        this.activity = WeakReference(activity)
        withScreen = true
        init(activity.applicationContext)
    }

    /** For the app without a screen, as the Scheduler's alarm starts it ([Headless]). */
    fun init(context: Context) {
        app = context.applicationContext
        Transfers.channels(app)
        if (!listening) {
            app.getSystemService(ClipboardManager::class.java)
                ?.addPrimaryClipChangedListener { clips.incrementAndGet() }
            listening = true
        }
    }

    /** The clipboard: `get` its text (Android lets only the app in front read it), `set` it, or `changes`. */
    private fun clipboard(op: String, text: String?): String {
        val board = app.getSystemService(ClipboardManager::class.java) ?: return "err:no clipboard"
        return when (op) {
            "get" -> board.primaryClip?.takeIf { it.itemCount > 0 }
                ?.getItemAt(0)?.coerceToText(app)?.toString()
                ?.let { "ok:$it" } ?: "none"
            "set" -> {
                board.setPrimaryClip(ClipData.newPlainText(app.getString(R.string.app_name), text.orEmpty()))
                "ok:"
            }
            "changes" -> "ok:${clips.get()}"
            else -> "err:unknown clipboard op $op"
        }
    }

    // An instance method (the object's): libmdm.so calls it on the object it was given.
    fun call(what: String, a: String?, b: String?, c: String?, d: String?): String? = try {
        when (what) {
            "keychain" -> keychain(a.orEmpty(), b.orEmpty(), c.orEmpty(), d)
            // The Scheduler's start time (`a`: "at,start", seconds since 1970, UTC; `b` the
            // queue; `c` its notices' words), or none (null): `exact` (an alarm clock's, which
            // starts the queue with MDM closed), `inexact` (Alarms & reminders not allowed: a
            // notice at the start offers it) or `off`.
            "wakeAt" -> "ok:" + Alarms.wakeAt(app, a, b, c)
            // The queue's start has passed and nothing runs: the service the alarm started goes.
            "dueEnd" -> {
                Alarms.dueEnd(app)
                "ok:"
            }
            // Whether Settings → Alarms & reminders allows MDM's exact alarms: 1 or 0.
            "exactAlarms" -> "ok:" + if (Alarms.exactAllowed(app)) "1" else "0"
            // That settings page, for MDM, from the queue that has a start time.
            "exactAlarmsAsk" -> if (Alarms.ask(activity.get() ?: app)) "ok:" else "err:no settings page"
            "keepAwake" -> if (Locks.hold(app, a)) {
                if (a != null) Transfers.start(app, a) else Transfers.stop(app)
                "ok:"
            } else {
                "err:the locks were refused"
            }
            "clipboard" -> clipboard(a.orEmpty(), b)
            "downloads" -> {
                Notices.update(app, a.orEmpty())
                "ok:"
            }
            "pick" -> activity.get()?.let { Picker.pick(it, a.orEmpty(), b) }?.let { "ok:$it" } ?: "none"
            // A file or folder in a folder picked on a removable drive, through its grant (Docs).
            "doc" -> Docs.call(app, a.orEmpty(), b.orEmpty(), c)
            // The downloads' notifications: on, never asked (Android 13+), or off.
            "notifyState" -> "ok:" + Notify.state(app)
            // Android's question, once, at the first download (MainActivity asks it).
            "notifyAsk" -> (activity.get() as? MainActivity)?.let {
                it.askNotifications()
                "ok:"
            } ?: "err:no activity"
            // A network that reaches the internet: 1, else 0.
            "online" -> "ok:" + if (Notify.online(app)) "1" else "0"
            // The active network: metered (1) or not (0), and its kind, "1,mobile" / "0,wifi"
            // (#2577: finished torrents share over Wi-Fi only); empty without one.
            "metered" -> "ok:" + Notify.metered(app)
            // How the phone's region writes dates and times: the date's order ("mdy"), a
            // 24-hour clock (1 or 0), the week's first day (0 Sunday ... 6 Saturday).
            "regionFormats" -> {
                val order = android.text.format.DateFormat.getDateFormatOrder(app)
                    .joinToString("") { it.lowercaseChar().toString() }
                val clock24 = if (android.text.format.DateFormat.is24HourFormat(app)) 1 else 0
                val first = java.util.Calendar.getInstance().firstDayOfWeek - 1
                "ok:$order,$clock24,$first"
            }
            // Android's share sheet with a text (Tell a friend).
            "shareText" -> {
                val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, a.orEmpty())
                val chooser = Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                (activity.get() ?: app).startActivity(chooser)
                "ok:"
            }
            "status" -> {
                Transfers.status(app, a.orEmpty(), b.orEmpty())
                "ok:"
            }
            "open" -> {
                Opener.open(activity.get() ?: app, a.orEmpty(), b.orEmpty())
                "ok:"
            }
            // The package's versionName, as the system and the store show it (About shows it).
            "version" -> app.packageManager.getPackageInfo(app.packageName, 0).versionName?.let { "ok:$it" } ?: "none"
            // Its versionCode (the store's build number), for About.
            "versionCode" -> "ok:" + androidx.core.content.pm.PackageInfoCompat.getLongVersionCode(app.packageManager.getPackageInfo(app.packageName, 0))
            // The app's window ended by itself: the app starts again in a new process (Restart).
            "restart" -> {
                Notices.clearRunning(app)
                Transfers.stop(app)
                Restart.now(activity.get() ?: app, null)
                "ok:"
            }
            // The phone's browser (crates/app/src/phonebrowser.rs): open it, its settings.
            "browser" -> Browser.call(activity.get() ?: app, a.orEmpty(), b, c)
            // No screen and nothing runs any more (MainActivity.onDestroy kept the app for its
            // downloads): the process ends, the running downloads' notifications with it.
            "exit" -> {
                Notices.clearRunning(app)
                Transfers.stop(app)
                Process.killProcess(Process.myPid())
                "ok:"
            }
            "toBack" -> activity.get()?.let {
                it.runOnUiThread { it.moveTaskToBack(true) }
                "ok:"
            } ?: "err:no activity"
            // The interface's asks of its activity: its first frame is drawn (the launch screen
            // goes), the bars' icons for a dark or light page, a haptic tick.
            // The text selection's toolbar (crates/app/src/phonesel.rs): shown around `a`
            // (left,top,right,bottom in the view's pixels) with the items `b`, for the selected
            // text `c` (`d`: "1" when it is a field's); `a` null: it goes.
            "selectionBar" -> (activity.get() as? MainActivity)?.let {
                it.selectionBar(a, b.orEmpty(), c.orEmpty(), d == "1")
                "ok:"
            } ?: "err:no activity"
            "ready", "bars", "haptic" -> (activity.get() as? MainActivity)?.let {
                when (what) {
                    "ready" -> it.firstFrame()
                    "bars" -> it.barsFor(a == "dark")
                    else -> it.tick()
                }
                "ok:"
            } ?: "err:no activity"
            // What only this edition answers (src/full, src/play).
            else -> EditionCalls.call(app, activity.get(), what, a) ?: "err:unknown call $what"
        }
    } catch (e: Exception) {
        Log.w("mdm", "platform $what", e)
        "err:${e.message ?: e.javaClass.simpleName}"
    }

    private fun keychain(op: String, service: String, account: String, secret: String?): String {
        val secrets = Secrets(app)
        return when (op) {
            "probe" -> "none"
            "read" -> secrets.read(service, account)?.let { "ok:$it" } ?: "none"
            "write" -> {
                secrets.write(service, account, secret.orEmpty())
                "ok:"
            }
            "delete" -> {
                secrets.delete(service, account)
                "ok:"
            }
            "list" -> "ok:" + secrets.list(service).joinToString("\n")
            else -> "err:unknown keychain op $op"
        }
    }
}

/**
 * Sign-ins encrypted with an AES key that never leaves Android's keystore, kept in the app's
 * private preferences; by service and account, as on the desktop's keychains.
 */
class Secrets(context: Context) {
    private val prefs = context.getSharedPreferences("mdm-secrets", Context.MODE_PRIVATE)

    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return gen.generateKey()
    }

    private fun name(service: String, account: String) = "$service\u0000$account"

    fun read(service: String, account: String): String? {
        val stored = prefs.getString(name(service, account), null) ?: return null
        val bytes = Base64.decode(stored, Base64.NO_WRAP)
        if (bytes.size < IV) return null
        val cipher = Cipher.getInstance(TRANSFORM)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, bytes, 0, IV))
        return String(cipher.doFinal(bytes, IV, bytes.size - IV), Charsets.UTF_8)
    }

    fun write(service: String, account: String, secret: String) {
        val cipher = Cipher.getInstance(TRANSFORM)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val sealed = cipher.iv + cipher.doFinal(secret.toByteArray(Charsets.UTF_8))
        prefs.edit().putString(name(service, account), Base64.encodeToString(sealed, Base64.NO_WRAP)).apply()
    }

    fun delete(service: String, account: String) {
        prefs.edit().remove(name(service, account)).apply()
    }

    fun list(service: String): List<String> =
        prefs.all.keys.filter { it.startsWith("$service\u0000") }.map { it.substringAfter('\u0000') }

    private companion object {
        const val ALIAS = "mdm-secrets"
        const val TRANSFORM = "AES/GCM/NoPadding"
        const val IV = 12
    }
}

/** A partial wake lock and a Wi-Fi lock while downloads run; multicast for torrents' peers. */
object Locks {
    private var wake: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null
    private var multicast: WifiManager.MulticastLock? = null

    @SuppressLint("WakelockTimeout")
    @Synchronized
    fun hold(context: Context, reason: String?): Boolean {
        if (reason == null) {
            wake?.takeIf { it.isHeld }?.release()
            wifi?.takeIf { it.isHeld }?.release()
            multicast?.takeIf { it.isHeld }?.release()
            wake = null
            wifi = null
            multicast = null
            return true
        }
        if (wake == null) {
            wake = context.getSystemService(PowerManager::class.java)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "mdm:downloads")
                .apply { setReferenceCounted(false); acquire() }
        }
        val wm = context.getSystemService(WifiManager::class.java)
        if (wifi == null) {
            @Suppress("DEPRECATION")
            val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                WifiManager.WIFI_MODE_FULL_LOW_LATENCY
            } else {
                WifiManager.WIFI_MODE_FULL_HIGH_PERF
            }
            wifi = wm.createWifiLock(mode, "mdm:downloads").apply { setReferenceCounted(false); acquire() }
        }
        if (multicast == null) {
            multicast = wm.createMulticastLock("mdm:torrents").apply { setReferenceCounted(false); acquire() }
        }
        return true
    }
}

/**
 * A page, a file or a folder handed to the app Android picks for it (`Platform.call("open")`):
 * `url` a web page, `view` a file by the app set for its type, `chooser` a file with the
 * system's choice of apps (Open with), `folder` the system's Downloads (Android has no folder
 * view to give a file to). Files go as content: addresses (the manifest's FileProvider).
 */
object Opener {
    /**
     * The intent that views the file at `path` with the app set for its type (its content:
     * address: the FileProvider's, or in a folder picked on a removable drive its document's).
     */
    fun viewIntent(context: Context, path: String): Intent? = try {
        val file = File(path)
        val uri = Docs.uriFor(context, path)
            ?: FileProvider.getUriForFile(context, context.packageName + ".files", file)
        val type = MimeTypeMap.getSingleton()
            .getMimeTypeFromExtension(file.extension.lowercase())
            ?: "application/octet-stream"
        Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, type)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    } catch (e: IllegalArgumentException) {
        // Outside the folders the FileProvider serves.
        null
    }

    fun open(context: Context, asked: String, path: String) {
        // A downloaded .apk in the Google Play edition: Android's installer refuses a package from
        // an app that may not ask to install apps, which this edition may not (Play's policy; the
        // full edition does, src/full/AndroidManifest.xml). Its folder opens in Files instead,
        // whose tap on it installs it (#3248).
        val playApk = BuildConfig.FLAVOR == "play" && (asked == "view" || asked == "chooser") &&
            File(path).extension.equals("apk", ignoreCase = true)
        val kind = if (playApk) "folder" else asked
        val target = if (playApk) File(path).parent.orEmpty() else path
        val intent = when (kind) {
            // A web page only: never another app's address (an intent: one, a file:) handed on.
            "url" -> Uri.parse(target).takeIf { it.scheme == "http" || it.scheme == "https" }
                ?.let { Intent(Intent.ACTION_VIEW, it).addCategory(Intent.CATEGORY_BROWSABLE) }
                ?: throw IllegalArgumentException("not a web page")
            // The download's own folder in Files (M15), else Android's Downloads.
            "folder" -> folderIntent(target) ?: Docs.folderIntent(target) ?: Intent(DownloadManager.ACTION_VIEW_DOWNLOADS)
            // Settings → Notifications: Android's own settings of the app's notifications.
            // Android's "Open by default" for MDM (its links: web pages, magnets), M13.
            "open-by-default" -> if (Build.VERSION.SDK_INT >= 31) {
                Intent(android.provider.Settings.ACTION_APP_OPEN_BY_DEFAULT_SETTINGS, Uri.parse("package:${context.packageName}"))
            } else {
                Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${context.packageName}"))
            }
            "notifications" -> Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, context.packageName)
            "view", "chooser" -> {
                val view = viewIntent(context, target)
                    ?: throw IllegalStateException("no app on this phone opens it")
                if (kind == "chooser") Intent.createChooser(view, null) else view
            }
            // A finished download's file to Android's share sheet.
            "share" -> {
                val view = viewIntent(context, target)
                    ?: throw IllegalStateException("no app on this phone opens it")
                val send = Intent(Intent.ACTION_SEND)
                    .setType(view.type)
                    .putExtra(Intent.EXTRA_STREAM, view.data)
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                Intent.createChooser(send, null)
            }
            else -> throw IllegalArgumentException("unknown kind $kind")
        }
        if (context !is Activity) intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        try {
            context.startActivity(intent)
        } catch (e: Exception) {
            if (e !is ActivityNotFoundException && e !is SecurityException) throw e
            if (kind == "folder" && intent.action == Intent.ACTION_VIEW) {
                val downloads = Intent(DownloadManager.ACTION_VIEW_DOWNLOADS)
                if (context !is Activity) downloads.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                context.startActivity(downloads)
                return
            }
            throw IllegalStateException("no app on this phone opens it")
        }
    }

    /** A folder on the phone's own storage as Files opens it (its documents provider's address). */
    @Suppress("DEPRECATION")
    private fun folderIntent(path: String): Intent? {
        val root = android.os.Environment.getExternalStorageDirectory().path
        if (path.isEmpty() || !path.startsWith(root)) return null
        val inside = path.removePrefix(root).trim('/')
        val uri = android.provider.DocumentsContract.buildDocumentUri(
            "com.android.externalstorage.documents", "primary:$inside",
        )
        return Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, android.provider.DocumentsContract.Document.MIME_TYPE_DIR)
    }
}

/** The downloads' notifications and the network, as the app asks about them. */
object Notify {
    private const val PREFS = "notify"

    /** `on`; `ask` while Android 13+ hasn't asked yet; `off` (refused, or turned off). */
    fun state(context: Context): String {
        val enabled = androidx.core.app.NotificationManagerCompat.from(context).areNotificationsEnabled()
        if (enabled) return "on"
        val asked = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getBoolean("asked", false)
        return if (Build.VERSION.SDK_INT >= 33 && !asked) "ask" else "off"
    }

    fun markAsked(context: Context) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putBoolean("asked", true).apply()
    }

    /// The active network for sharing finished torrents (#2577): metered unless it is Wi-Fi or
    /// Ethernet Android doesn't call metered (a hotspot's Wi-Fi is), as "1,mobile" / "0,wifi";
    /// empty without one.
    fun metered(context: Context): String = try {
        val cm = context.getSystemService(android.net.ConnectivityManager::class.java)
        val caps = cm?.getNetworkCapabilities(cm.activeNetwork)
        if (cm == null || caps == null) {
            ""
        } else {
            val wifi = caps.hasTransport(android.net.NetworkCapabilities.TRANSPORT_WIFI) ||
                caps.hasTransport(android.net.NetworkCapabilities.TRANSPORT_ETHERNET)
            val metered = !wifi || cm.isActiveNetworkMetered
            (if (metered) "1" else "0") + "," + (if (wifi) "wifi" else "mobile")
        }
    } catch (e: Exception) {
        ""
    }

    fun online(context: Context): Boolean = try {
        val cm = context.getSystemService(android.net.ConnectivityManager::class.java)
        val caps = cm?.getNetworkCapabilities(cm.activeNetwork)
        caps?.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_INTERNET) == true
    } catch (e: Exception) {
        true
    }
}
