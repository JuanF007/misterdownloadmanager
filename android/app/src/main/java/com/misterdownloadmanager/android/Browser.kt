package com.misterdownloadmanager.android

import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.webkit.CookieManager
import android.webkit.WebStorage
import android.webkit.WebView
import androidx.webkit.ProfileStore
import androidx.webkit.WebViewFeature
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean

/**
 * The phone's browser, what outlives its screen: the settings (kept here, read on every
 * request), the tabs ([BrowserTabs]), the history, the block lists and the app's words. The
 * screen is [BrowserActivity]; the app reaches the browser through [call] (Platform's
 * `browser`, crates/app/src/phonebrowser.rs).
 */
object Browser {
    const val TAG = "mdm-browser"
    const val EXTRA_URL = "com.misterdownloadmanager.android.BROWSER_URL"
    /** MainActivity: open the browser once the app runs (the browser was started before it). */
    const val EXTRA_OPEN = "com.misterdownloadmanager.android.OPEN_BROWSER"
    const val PRIVATE_PROFILE = "mdm-private"
    /** BrowserActivity: open its settings page (`settings`), or that and the clear-data question (`clear`). */
    const val EXTRA_SHOW = "com.misterdownloadmanager.android.BROWSER_SHOW"

    private lateinit var app: Context

    /** The app's context, once [init] ran (both screens run it first): the browser's icons are read with it. */
    val context: Context get() = app
    private lateinit var prefs: SharedPreferences
    private val main = Handler(Looper.getMainLooper())

    fun init(context: Context) {
        if (::app.isInitialized) return
        app = context.applicationContext
        prefs = app.getSharedPreferences("browser", Context.MODE_PRIVATE)
        siteShields = prefs.getStringSet("shieldsDown", emptySet())!!.toHashSet()
    }

    // ---- settings ----

    /** Ad and tracker blocking, on by default (Settings → Browser). */
    val adBlock: Boolean get() = prefs.getBoolean("adblock", true)

    /** The sites whose shield is down (by host), read on every request. */
    @Volatile
    private var siteShields: Set<String> = emptySet()

    fun shieldUp(host: String?): Boolean = host == null || host !in siteShields

    fun setShield(host: String, up: Boolean) {
        val set = siteShields.toHashSet()
        if (up) set.remove(host) else set.add(host)
        siteShields = set
        prefs.edit().putStringSet("shieldsDown", set).apply()
    }

    /** Whether a request from a page on `host` is asked about at all. */
    fun blocking(host: String?): Boolean = adBlock && Lists.ready && shieldUp(host)

    data class Engine(val id: String, val name: String, val search: String, val home: String)

    val engines: List<Engine> by lazy {
        val out = ArrayList<Engine>()
        try {
            val a = JSONArray(BrowserNative.nativeEngines())
            for (i in 0 until a.length()) {
                val o = a.getJSONObject(i)
                out += Engine(o.getString("id"), o.getString("name"), o.getString("search"), o.getString("home"))
            }
        } catch (e: Throwable) {
            Log.w(TAG, "the search engines", e)
        }
        if (out.isEmpty()) out += Engine("google", "Google", "https://www.google.com/search?q={q}", "https://www.google.com/")
        out
    }

    val engine: Engine
        get() = prefs.getString("search", null)?.let { id -> engines.firstOrNull { it.id == id } } ?: engines[0]

    /** The page a new tab opens: the address set, or the search engine's home. */
    val home: String
        get() = prefs.getString("home", "").orEmpty().ifBlank { engine.home }

    var desktopDefault: Boolean
        get() = prefs.getBoolean("desktop", false)
        set(v) = prefs.edit().putBoolean("desktop", v).apply()

    var tabLayoutGrid: Boolean
        get() = prefs.getBoolean("tabsGrid", true)
        set(v) = prefs.edit().putBoolean("tabsGrid", v).apply()

    fun get(key: String): String? = when (key) {
        "adblock" -> if (adBlock) "1" else "0"
        "search" -> engine.id
        "home" -> prefs.getString("home", "").orEmpty()
        "listsUpdated" -> prefs.getLong("listsUpdated", 0).takeIf { it > 0 }?.toString()
        "listRules" -> prefs.getInt("listRules", 0).takeIf { it > 0 }?.toString()
        "listsStatus" -> Lists.status
        else -> null
    }

    fun set(key: String, value: String) {
        when (key) {
            "adblock" -> prefs.edit().putBoolean("adblock", value == "1" || value == "true").apply()
            "search" -> if (engines.any { it.id == value }) prefs.edit().putString("search", value).apply()
            "home" -> {
                val v = value.trim()
                if (v.isEmpty() || v.startsWith("https://") || v.startsWith("http://")) {
                    prefs.edit().putString("home", v).apply()
                }
            }
            else -> throw IllegalArgumentException("unknown setting $key")
        }
        changed()
    }

    /** Something the screen shows changed (a setting, the lists): it draws again. */
    var onChange: (() -> Unit)? = null

    fun changed() = main.post { onChange?.invoke() }

    // ---- the app's words ----

    /**
     * MDM's Look (Settings → Look: light, dark or as the phone is), which the browser's bars
     * follow (#2478): AppCompat's night mode for it.
     */
    @Volatile
    var nightMode = androidx.appcompat.app.AppCompatDelegate.MODE_NIGHT_FOLLOW_SYSTEM
        private set

    @Volatile
    private var texts: Map<String, String> = emptyMap()

    @Volatile
    var rtl = false
        private set

    /** Pages' Click'n'Load goes to Link grabber (Settings → Link grabber, off by default; [ClickNLoad]). */
    var clickNLoad = false
        private set

    /** The interface's language (dates and numbers the browser writes itself, in its way). */
    @Volatile
    var locale: java.util.Locale = java.util.Locale.getDefault()
        private set

    /** The words again (the browser opening: the app's language may have changed). */
    fun loadTexts() {
        try {
            val o = JSONObject(BrowserNative.nativeTexts())
            val m = HashMap<String, String>()
            for (k in o.keys()) if (!k.startsWith("__")) m[k] = o.getString(k)
            nightMode = when (o.optString("__look")) {
                "dark" -> androidx.appcompat.app.AppCompatDelegate.MODE_NIGHT_YES
                "light" -> androidx.appcompat.app.AppCompatDelegate.MODE_NIGHT_NO
                else -> androidx.appcompat.app.AppCompatDelegate.MODE_NIGHT_FOLLOW_SYSTEM
            }
            texts = m
            rtl = o.optBoolean("__rtl", false)
            clickNLoad = o.optBoolean("__cnl", false)
            BrowserTabs.all().forEach { it.clickNLoad() }
            o.optString("__lang").takeIf { it.isNotBlank() }?.let { locale = java.util.Locale.forLanguageTag(it) }
        } catch (e: Throwable) {
            Log.w(TAG, "the browser's words", e)
        }
    }

    /** `english` in the interface's language (crates/app/src/phonebrowser.rs lists them all). */
    fun tr(english: String): String = texts[english] ?: english

    /** [tr] with its `{name}` slots filled. */
    fun tr(english: String, vararg args: Pair<String, Any>): String {
        var s = tr(english)
        for ((k, v) in args) s = s.replace("{$k}", v.toString())
        return s
    }

    // ---- the app's calls (Platform's `browser`) ----

    fun call(context: Context, op: String, a: String?, b: String?): String = when (op) {
        "open" -> {
            open(context, a, Motion.of(b))
            "ok:"
        }
        "get" -> get(a.orEmpty())?.let { "ok:$it" } ?: "none"
        "set" -> {
            set(a.orEmpty(), b.orEmpty())
            "ok:"
        }
        // Settings → Browser: the browser's own settings page (a = "clear": its clear-data question too).
        "settings" -> {
            val i = Intent(context, BrowserActivity::class.java).putExtra(EXTRA_SHOW, if (a == "clear") "clear" else "settings")
            start(context, i, Motion.PUSH)
            "ok:"
        }
        "updateLists" -> {
            Lists.update(force = true)
            "ok:"
        }
        "clearData" -> {
            main.post { clearData() }
            "ok:"
        }
        "clearHistory" -> {
            History.clear()
            "ok:"
        }
        // Download video's "Signed in, try again" (crates/app/src/signin.rs): the cookies the
        // browser's normal tabs (never the private ones) send to `a`, that address's site only.
        "cookies" -> CookieManager.getInstance().getCookie(a.orEmpty())?.takeIf { it.isNotBlank() }?.let { "ok:$it" } ?: "none"
        else -> "err:unknown browser call $op"
    }

    /** The browser on screen, `url` in a new tab (null: as it was left), coming in as `motion` says. */
    fun open(context: Context, url: String?, motion: Motion) {
        val i = Intent(context, BrowserActivity::class.java)
        if (url != null) i.putExtra(EXTRA_URL, url)
        start(context, i, motion)
    }

    /**
     * How the browser last came in from the app's screen, a section or a push: its Back leaves
     * the same way. Coming back to it (Motion.RETURN, after Download video) keeps what it was.
     */
    var entry = Motion.SECTION
        private set

    /** The browser's screen started by `i`, with `motion`'s animations. */
    private fun start(context: Context, i: Intent, motion: Motion) {
        if (motion != Motion.RETURN) entry = motion
        if (context !is android.app.Activity) i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        main.post {
            // The interface's language may have changed since the browser last showed: its
            // reading direction picks the side a push comes from.
            loadTexts()
            context.startActivity(i, motion.options(context, rtl))
        }
    }

    /**
     * Cookies, site data, cache, the history and the tabs' pages forgotten: once WebView has
     * started (BrowserStart), whose start would otherwise hold the main thread here, from
     * Settings → Browser with no page open.
     */
    fun clearData() = BrowserStart.whenReady(app) { clearNow() }

    private fun clearNow() {
        CookieManager.getInstance().removeAllCookies(null)
        CookieManager.getInstance().flush()
        WebStorage.getInstance().deleteAllData()
        clearPrivateNow()
        BrowserTabs.all().forEach { it.web?.clearCache(true) }
        WebView(app).apply {
            clearCache(true)
            destroy()
        }
        History.clear()
        // Download video's sign-ins (crates/app/src/signin.rs, in the app's data folder, which
        // crates/android makes filesDir/mdm): each site's cookies kept for yt-dlp go with the
        // browser's.
        File(app.filesDir, "mdm/video-sign-ins").deleteRecursively()
        changed()
    }

    /**
     * The private tabs' cookies and storage forgotten (the last private tab closed), once WebView
     * has started: a private tab closed while it starts must not wait for it on the main thread.
     */
    fun clearPrivate() = BrowserStart.whenReady(app) { clearPrivateNow() }

    private fun clearPrivateNow() {
        if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            try {
                val p = ProfileStore.getInstance().getOrCreateProfile(PRIVATE_PROFILE)
                p.cookieManager.removeAllCookies(null)
                p.webStorage.deleteAllData()
            } catch (e: Throwable) {
                Log.w(TAG, "the private profile", e)
            }
        }
    }

    fun host(url: String?): String? = url?.let { runCatching { Uri.parse(it).host?.lowercase() }.getOrNull() }

    // ---- the history ----

    /** The pages seen in the usual tabs (never a private tab's), newest first, 1000 at most. */
    object History {
        data class Entry(val url: String, val title: String, val at: Long)

        private val file by lazy { File(app.filesDir, "browser-history.json") }
        private var entries: MutableList<Entry>? = null

        @Synchronized
        fun list(): List<Entry> {
            entries?.let { return it.toList() }
            val out = ArrayList<Entry>()
            try {
                if (file.exists()) {
                    val a = JSONArray(file.readText())
                    for (i in 0 until a.length()) {
                        val o = a.getJSONObject(i)
                        out += Entry(o.getString("u"), o.optString("t"), o.optLong("a"))
                    }
                }
            } catch (e: Exception) {
                Log.w(TAG, "the history", e)
            }
            entries = out
            return out.toList()
        }

        @Synchronized
        fun add(url: String, title: String) {
            if (!(url.startsWith("http://") || url.startsWith("https://"))) return
            list()
            val e = entries!!
            e.removeAll { it.url == url }
            e.add(0, Entry(url, title, System.currentTimeMillis()))
            while (e.size > 1000) e.removeAt(e.size - 1)
            save()
        }

        @Synchronized
        fun clear() {
            entries = ArrayList()
            file.delete()
            changed()
        }

        private fun save() {
            val a = JSONArray()
            for (x in entries!!) a.put(JSONObject().put("u", x.url).put("t", x.title).put("a", x.at))
            val part = File(file.path + ".part")
            part.writeText(a.toString())
            part.renameTo(file)
        }
    }

    // ---- the block lists ----

    /**
     * EasyList and EasyPrivacy (easylist.to; GPL-3.0 or CC BY-SA 3.0, their own licences):
     * downloaded by the app with MDM's own engine, never carried in the APK, and brought up to
     * date every four days in the background. The blocker (Rust, mdm_adblock) compiles them once
     * and keeps the result beside them, so a start loads it in milliseconds.
     *
     * A list that can't be downloaded never fails silently: each is tried three times (5 s, then
     * 20 s apart), the whole update again after 2, 5, 15 and 30 minutes while the app runs, and
     * until a list has ever loaded the shield and the settings say that blocking waits for them,
     * with Update now ([status]).
     */
    object Lists {
        private val SOURCES = listOf(
            "easylist.txt" to "https://easylist.to/easylist/easylist.txt",
            "easyprivacy.txt" to "https://easylist.to/easylist/easyprivacy.txt",
        )
        private const val EVERY_MS = 4L * 24 * 3600 * 1000
        private val TRIES_MS = longArrayOf(0, 5_000, 20_000)
        private val AGAIN_MS = longArrayOf(2 * 60_000L, 5 * 60_000L, 15 * 60_000L, 30 * 60_000L)

        @Volatile
        var ready = false
            private set

        @Volatile
        var updating = false
            private set

        @Volatile
        var failed = false
            private set

        /** The failed updates in a row (the next one waits longer, [AGAIN_MS]). */
        private var failures = 0

        private val busy = AtomicBoolean(false)
        private lateinit var dir: File

        /**
         * Where the lists are, as Settings → Browser and the shield say it: `ready` (loaded),
         * `updating`, `failed` (none ever loaded and the last try failed: retried by itself) or
         * `none` (not downloaded yet).
         */
        val status: String
            get() = when {
                ready -> "ready"
                updating -> "updating"
                failed -> "failed"
                else -> "none"
            }

        /** The blocker loaded, and its lists brought up to date if due: when the browser opens. */
        fun start() = run(force = false)

        fun update(force: Boolean) = run(force)

        private fun run(force: Boolean) {
            if (!::dir.isInitialized) dir = File(app.filesDir, "adblock").apply { mkdirs() }
            if (!busy.compareAndSet(false, true)) return
            Thread({
                var retry = false
                try {
                    if (!ready) {
                        val rules = BrowserNative.nativeAdblockLoad(dir.path, 0)
                        if (rules >= 0) {
                            ready = true
                            // Compiled from lists already here (not the saved engine): their count.
                            if (rules > 0) prefs.edit().putInt("listRules", rules).apply()
                            changed()
                        }
                    }
                    val last = prefs.getLong("listsUpdated", 0) * 1000
                    if (force || !ready || System.currentTimeMillis() - last > EVERY_MS) {
                        updating = true
                        changed()
                        val got = SOURCES.count { (name, url) -> fetch(url, File(dir, name)) }
                        if (got > 0) {
                            val rules = BrowserNative.nativeAdblockLoad(dir.path, 1)
                            if (rules >= 0) {
                                ready = true
                                prefs.edit()
                                    .putLong("listsUpdated", System.currentTimeMillis() / 1000)
                                    .putInt("listRules", rules)
                                    .apply()
                            }
                        }
                        failed = got < SOURCES.size
                        retry = failed
                    }
                } catch (e: Throwable) {
                    Log.w(TAG, "the block lists", e)
                    failed = true
                    retry = true
                } finally {
                    updating = false
                    busy.set(false)
                    if (retry) {
                        val wait = AGAIN_MS[minOf(failures, AGAIN_MS.size - 1)]
                        failures++
                        Log.w(TAG, "the block lists: tried again in ${wait / 1000} s")
                        main.postDelayed({ run(force = false) }, wait)
                    } else {
                        failures = 0
                    }
                    changed()
                }
            }, "mdm-blocklists").apply { priority = Thread.MIN_PRIORITY }.start()
        }

        /**
         * `url` into `to` with MDM's own engine (its connections, its proxy), tried three times;
         * false if it couldn't be. The list already there stays until a new one is complete.
         */
        private fun fetch(url: String, to: File): Boolean {
            for ((i, wait) in TRIES_MS.withIndex()) {
                if (wait > 0) Thread.sleep(wait)
                val why = BrowserNative.nativeFetchList(url, to.path) ?: return true
                Log.w(TAG, "the block list $url (try ${i + 1} of ${TRIES_MS.size}): $why")
            }
            return false
        }
    }
}
