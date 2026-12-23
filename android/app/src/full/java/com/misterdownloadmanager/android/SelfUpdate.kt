package com.misterdownloadmanager.android

import android.app.Activity
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageInfo
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.system.ErrnoException
import android.system.OsConstants
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.content.IntentCompat
import androidx.core.content.pm.PackageInfoCompat
import java.io.File
import java.io.IOException
import java.lang.ref.WeakReference
import java.security.MessageDigest
import kotlin.concurrent.thread

/**
 * Android's part of the full edition's own updater (crates/app/src/android/selfupdate.rs says
 * what it does and what it trusts): what a downloaded APK is, the permission to install apps,
 * and Android's installer. In the full edition's sources only: the Google Play edition has
 * neither this class nor its receiver, its permission or its texts
 * (tools/android/verify-release.mjs checks that).
 */
internal object SelfUpdate {
    private const val TAG = "mdm-update"

    /** The app's edition, in the full edition's manifest; Google Play's has none. */
    private const val EDITION = "com.misterdownloadmanager.android.EDITION"
    const val ACTION_STATUS = "com.misterdownloadmanager.android.UPDATE_STATUS"
    private const val NOTICE_ID = 901

    /** The install under way, and what Android's installer said of it ([outcome], or `asked`). */
    private val installs = Installs()

    /** The screen Android's question opens over. */
    private var screen = WeakReference<Activity>(null)

    fun call(context: Context, activity: Activity?, what: String, a: String?): String? = when (what) {
        // The installer of record, its name when it is a store, and 1 for a debug build: a line each.
        "updateFacts" -> {
            // The app is open: its "was updated" notice has done its part.
            context.getSystemService(NotificationManager::class.java)?.cancel(NOTICE_ID)
            "ok:" + facts(context)
        }
        // Whether Android lets MDM install apps ("Allow from this source"): 1 or 0.
        "updateAllowed" -> "ok:" + if (context.packageManager.canRequestPackageInstalls()) "1" else "0"
        // Android's page with that switch, for MDM.
        "updateAllow" -> allow(activity ?: context)
        // What the downloaded APK `a` is: `good`, or the word for why not ([refusal]).
        "updateCheck" -> "ok:" + check(context, File(a.orEmpty()))
        // The APK to Android's installer (`a`: its path, then the notice's title and text for
        // after the update, a line each).
        "updateInstall" -> {
            val (path, title, text) = a.orEmpty().split('\n', limit = 3) + listOf("", "")
            screen = WeakReference(activity)
            install(context, File(path), title, text)
            "ok:"
        }
        "updateStatus" -> installs.take()?.let { "ok:$it" } ?: "none"
        "updateAbandon" -> {
            abandon(context)
            "ok:"
        }
        else -> null
    }

    private fun facts(context: Context): String {
        val pm = context.packageManager
        val installer = try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                pm.getInstallSourceInfo(context.packageName).installingPackageName
            } else {
                @Suppress("DEPRECATION")
                pm.getInstallerPackageName(context.packageName)
            }
        } catch (e: PackageManager.NameNotFoundException) {
            null
        }.orEmpty()
        val store = if (isStore(installer, context.packageName)) {
            val label = try {
                pm.getApplicationLabel(pm.getApplicationInfo(installer, 0)).toString()
            } catch (e: PackageManager.NameNotFoundException) {
                installer
            }
            oneLine(label, 60)
        } else {
            ""
        }
        val debuggable = context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0
        return "$installer\n$store\n${if (debuggable) "1" else "0"}"
    }

    /** Whether `installer` is an app store: not Android's own installer, adb, nor MDM itself. */
    fun isStore(installer: String, own: String): Boolean =
        installer.isNotEmpty() && installer != own && installer != "com.android.shell" &&
            !installer.endsWith(".packageinstaller")

    /** Another app's or the system's words as one short line. */
    fun oneLine(text: String, most: Int): String =
        text.map { if (it.isISOControl() || it.isWhitespace()) ' ' else it }.joinToString("").trim().take(most)

    private fun allow(from: Context): String {
        val page = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${from.packageName}"))
        if (from !is Activity) page.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        return try {
            from.startActivity(page)
            "ok:"
        } catch (e: ActivityNotFoundException) {
            Log.w(TAG, "no page for installing unknown apps", e)
            "err:no settings page"
        }
    }

    /** What an installed app or an APK says it is. */
    data class About(val name: String, val code: Long, val edition: String?, val signers: Set<String>, val minSdk: Int = 0)

    /**
     * Why the APK `file` may not replace the `installed` app, or null when it may: MDM's package,
     * this edition, a higher version code, and signed by the same certificate(s). The certificate
     * is what makes the file trusted; Android checks it again.
     */
    fun refusal(installed: About, file: About?, sdk: Int): String? = when {
        file == null -> "unreadable"
        file.name != installed.name -> "package"
        file.signers.isEmpty() || file.signers != installed.signers -> "signer"
        file.edition == null || file.edition != installed.edition -> "edition"
        file.code <= installed.code -> "version"
        file.minSdk > sdk -> "incompatible"
        else -> null
    }

    private fun check(context: Context, file: File): String {
        val pm = context.packageManager
        val installed = about(pm.getPackageInfo(context.packageName, flags()))
        val found = pm.getPackageArchiveInfo(file.path, flags())?.let(::about)
        val refused = refusal(installed, found, Build.VERSION.SDK_INT)
        Log.i(TAG, "the downloaded version ${found?.code} over ${installed.code}: ${refused ?: "good"}")
        return refused ?: "good"
    }

    /**
     * The certificates asked for both ways from Android 9 on: its first version leaves
     * `signingInfo` empty for an APK file, and fills `signatures`.
     */
    @Suppress("DEPRECATION")
    private fun flags(): Int = PackageManager.GET_META_DATA or PackageManager.GET_SIGNATURES or
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) PackageManager.GET_SIGNING_CERTIFICATES else 0

    private fun about(info: PackageInfo): About {
        val now = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) info.signingInfo?.apkContentsSigners else null

        @Suppress("DEPRECATION")
        val signers = now?.takeIf { it.isNotEmpty() } ?: info.signatures ?: emptyArray()
        return About(
            info.packageName,
            PackageInfoCompat.getLongVersionCode(info),
            info.applicationInfo?.metaData?.getString(EDITION),
            signers.map { s ->
                MessageDigest.getInstance("SHA-256").digest(s.toByteArray()).joinToString("") { "%02x".format(it) }
            }.toSet(),
            info.applicationInfo?.minSdkVersion ?: 0,
        )
    }

    /**
     * No install is under way from here on: the sessions this app left with Android's installer
     * go, their copies of the APK with them, and one still being made goes by itself
     * ([Installs.hand]).
     */
    private fun abandon(context: Context) {
        installs.end()
        prefs(context).edit().clear().commit()
        val installer = context.packageManager.packageInstaller
        for (s in installer.mySessions) {
            try {
                installer.abandonSession(s.sessionId)
            } catch (e: SecurityException) {
                Log.i(TAG, "a session was over already", e)
            }
        }
    }

    private fun install(context: Context, file: File, title: String, text: String) {
        abandon(context)
        val number = installs.begin()
        thread(name = "mdm-update") {
            try {
                installs.hand(number) { AndroidSession(context, file, title, text) }
            } catch (e: Exception) {
                Log.w(TAG, "the update couldn't be handed to Android's installer", e)
                val why = if (outOfSpace(e)) "storage\t" else "failed\t" + oneLine(e.message.orEmpty(), 200)
                installs.say(number, why)
            }
        }
    }

    /** A session of Android's installer for MDM's APK `file`; the notice once it is in: `title`, `text`. */
    private class AndroidSession(
        private val context: Context,
        private val file: File,
        private val title: String,
        private val text: String,
    ) : Installs.Session {
        private val installer = context.packageManager.packageInstaller
        override val id: Int = installer.createSession(
            PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
                // Another package in the file is refused by the session itself.
                setAppPackageName(context.packageName)
                setSize(file.length())
                setInstallReason(PackageManager.INSTALL_REASON_USER)
                // Always Android's own question: an update is never silent.
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_REQUIRED)
                }
            },
        )

        override fun write() {
            installer.openSession(id).use { s ->
                file.inputStream().use { from ->
                    s.openWrite("mdm.apk", 0, file.length()).use { to ->
                        from.copyTo(to, 1 shl 16)
                        s.fsync(to)
                    }
                }
            }
        }

        override fun commit() {
            // Kept first: the new version may be in before anything else runs here.
            prefs(context).edit().putString("title", title).putString("text", text).commit()
            // Mutable: Android's installer adds its answer to it. To MDM's own receiver only,
            // which no other app reaches.
            val mutable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
            val answer = PendingIntent.getBroadcast(
                context, id,
                Intent(context, UpdateReceiver::class.java).setAction(ACTION_STATUS).setPackage(context.packageName),
                PendingIntent.FLAG_UPDATE_CURRENT or mutable,
            )
            try {
                installer.openSession(id).use { it.commit(answer.intentSender) }
            } catch (e: Exception) {
                prefs(context).edit().clear().commit()
                throw e
            }
        }

        override fun abandon() {
            try {
                installer.abandonSession(id)
            } catch (e: SecurityException) {
                Log.i(TAG, "a session was over already", e)
            }
        }
    }

    private fun outOfSpace(e: Throwable?): Boolean = generateSequence(e) { it.cause }.any {
        (it is ErrnoException && it.errno == OsConstants.ENOSPC) ||
            (it is IOException && it.message.orEmpty().contains("space", ignoreCase = true))
    }

    /** Android's installer's answer for the session under way. */
    fun answered(context: Context, intent: Intent) {
        val id = intent.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, 0)
        val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
        val message = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)
        Log.i(TAG, "Android's installer: status $status, ${message.orEmpty()}")
        installs.answered(id) { number ->
            if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                try {
                    ask(context, IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java))
                    installs.say(number, "asked")
                } catch (e: Exception) {
                    Log.w(TAG, "Android's question couldn't be opened", e)
                    abandon(context)
                    installs.say(installs.begin(), "failed\t")
                }
            } else {
                outcome(status, message)?.let {
                    prefs(context).edit().clear().commit()
                    installs.say(number, it)
                }
            }
        }
    }

    /** Android's own question, over the app's screen. */
    private fun ask(context: Context, question: Intent?) {
        val over = screen.get()?.takeIf { !it.isFinishing && !it.isDestroyed }
        if (over != null) {
            over.startActivity(question)
        } else {
            context.startActivity(question?.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }

    /**
     * An installer's status and its message as the word the app says it by
     * (selfupdate.rs `Fault::of`), the message after a tab; null once the update is in.
     */
    fun outcome(status: Int, message: String?): String? {
        val text = oneLine(message.orEmpty(), 200)
        val word = when {
            status == PackageInstaller.STATUS_SUCCESS -> return null
            // The status is the same as for a no, the reason isn't.
            "VERIFICATION_FAILURE" in text || "USER_RESTRICTED" in text -> "blocked"
            "VERSION_DOWNGRADE" in text -> "version"
            status == PackageInstaller.STATUS_FAILURE_BLOCKED -> "blocked"
            status == PackageInstaller.STATUS_FAILURE_ABORTED -> "cancelled"
            status == PackageInstaller.STATUS_FAILURE_INVALID -> "invalid"
            status == PackageInstaller.STATUS_FAILURE_CONFLICT -> "conflict"
            status == PackageInstaller.STATUS_FAILURE_STORAGE -> "storage"
            status == PackageInstaller.STATUS_FAILURE_INCOMPATIBLE -> "incompatible"
            status == PackageInstaller.STATUS_FAILURE_TIMEOUT -> "timeout"
            else -> "failed"
        }
        return "$word\t$text"
    }

    private fun prefs(context: Context) = context.getSharedPreferences("self-update", Context.MODE_PRIVATE)

    /**
     * The new version is in (MY_PACKAGE_REPLACED). Android ended the app for it and lets no app
     * open itself again: a notice says it, whose tap opens MDM, where the downloads go on. The
     * APK goes now, not only at that start.
     */
    fun replaced(context: Context) {
        val kept = prefs(context)
        val title = kept.getString("title", null)
        val text = kept.getString("text", null)
        kept.edit().clear().commit()
        // Not this updater's doing (adb, a store): nothing to say.
        if (title.isNullOrEmpty()) return
        File(context.filesDir, "mdm/updates").listFiles { f -> f.name.endsWith(".apk") }?.forEach { it.delete() }
        Transfers.channels(context)
        val open = PendingIntent.getActivity(
            context, NOTICE_ID,
            Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val notice = NotificationCompat.Builder(context, Transfers.CHANNEL_DONE)
            .setSmallIcon(R.drawable.ic_stat_download)
            .setContentTitle(title)
            .setContentText(text)
            .setAutoCancel(true)
            .setContentIntent(open)
            .build()
        try {
            context.getSystemService(NotificationManager::class.java)?.notify(NOTICE_ID, notice)
        } catch (e: SecurityException) {
            // Notifications not allowed (Android 13 and later): the app says it when it opens.
            Log.i(TAG, "the updated notice can't be shown", e)
        }
    }
}

/**
 * The installs, one at a time, each with its number: what an older one still does (its session made
 * after it was cancelled, a late answer or failure) reaches neither the person nor the next one.
 */
internal class Installs {
    /** An installer's session. */
    interface Session {
        val id: Int
        fun write()
        fun commit()
        fun abandon()
    }

    private var number = 0
    private var session = 0
    private var said: String? = null

    /** The install under way is over: nothing of it counts any more. */
    @Synchronized
    fun end() {
        number += 1
        session = 0
        said = null
    }

    /** A new install's number. */
    @Synchronized
    fun begin(): Int {
        end()
        return number
    }

    /** What install `of` came to, kept for the app only while it is the one under way. */
    @Synchronized
    fun say(of: Int, word: String) {
        if (of == number) said = word
    }

    /** What was said, once. */
    @Synchronized
    fun take(): String? = said.also { said = null }

    /**
     * Install `of`'s session made, written and committed: abandoned instead, and never committed,
     * when that install was ended meanwhile ([end] waits for a commit that has begun).
     */
    fun hand(of: Int, make: () -> Session) {
        val made = make()
        var committed = false
        try {
            made.write()
            synchronized(this) {
                if (of == number) {
                    session = made.id
                    made.commit()
                    committed = true
                }
            }
        } finally {
            if (!committed) made.abandon()
        }
    }

    /** `act` with the install's number, if session `id` is the one under way. */
    @Synchronized
    fun answered(id: Int, act: (Int) -> Unit) {
        if (id != 0 && id == session) act(number)
    }
}

/**
 * Android's installer's answers (the app's own pending intent), and the system's news that the
 * app was updated. Not exported: no other app reaches it.
 */
class UpdateReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            SelfUpdate.ACTION_STATUS -> SelfUpdate.answered(context.applicationContext, intent)
            Intent.ACTION_MY_PACKAGE_REPLACED -> SelfUpdate.replaced(context.applicationContext)
        }
    }
}
