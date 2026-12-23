package com.misterdownloadmanager.android

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.content.MutableContextWrapper
import android.graphics.Bitmap
import android.net.Uri
import android.net.http.SslError
import android.os.Bundle
import android.os.Message
import android.os.SystemClock
import android.util.Log
import android.view.View
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.SslErrorHandler
import android.webkit.URLUtil
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.ProfileStore
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import org.json.JSONObject
import java.io.ByteArrayInputStream

/** What a tab tells the screen showing it ([BrowserActivity]). */
interface TabScreen {
    fun tabChanged(tab: BrowserTab)
    fun openTab(url: String, private: Boolean, from: BrowserTab?): BrowserTab
    fun download(tab: BrowserTab, url: String, userAgent: String?, disposition: String?, mime: String?, length: Long)
    fun linkMenu(tab: BrowserTab, link: String?, image: String?)
    fun fullScreen(view: View?, done: WebChromeClient.CustomViewCallback?)
    fun pickFiles(callback: ValueCallback<Array<Uri>>, params: WebChromeClient.FileChooserParams): Boolean
    /** A link to another app, tapped in `tab`, opened there (or in `tab`, an address MDM itself would take): whether it went. */
    fun openOutside(tab: BrowserTab, url: String): Boolean
    fun closeTab(tab: BrowserTab)
    /** A page's Click'n'Load post in `tab`: what the page is told. */
    fun clickNLoad(tab: BrowserTab, path: String, body: String, origin: String): String
}

/**
 * The open tabs, outliving the screen (its WebViews are given to the next screen when Android
 * makes the activity again, or MDM's own screen comes in front). At most [LIVE] tabs keep their
 * page loaded: the others keep their history and scroll (WebView's saved state) and load again
 * when chosen, so a phone with many tabs doesn't run out of memory.
 */
object BrowserTabs {
    const val LIVE = 4
    private val tabs = ArrayList<BrowserTab>()
    var current: BrowserTab? = null
        private set

    fun all(): List<BrowserTab> = tabs.toList()
    fun of(private: Boolean): List<BrowserTab> = tabs.filter { it.private == private }

    fun add(tab: BrowserTab, after: BrowserTab?) {
        val at = after?.let { tabs.indexOf(it) }?.takeIf { it >= 0 }
        if (at != null) tabs.add(at + 1, tab) else tabs.add(tab)
    }

    fun select(tab: BrowserTab?) {
        current = tab
        tab?.used = SystemClock.elapsedRealtime()
        // The tabs least recently seen beyond LIVE let their page go.
        val live = tabs.filter { it.web != null && it !== tab }.sortedByDescending { it.used }
        live.drop(LIVE - 1).forEach { it.sleep() }
    }

    fun remove(tab: BrowserTab) {
        val i = tabs.indexOf(tab)
        tabs.remove(tab)
        tab.destroy()
        if (tab.private && tabs.none { it.private }) Browser.clearPrivate()
        if (current === tab) {
            current = tabs.filter { it.private == tab.private }.getOrNull((i - 1).coerceAtLeast(0))
                ?: tabs.lastOrNull()
        }
    }

    fun removeAll(private: Boolean) {
        of(private).forEach { remove(it) }
    }

    /** The usual tabs' addresses and titles, for the next start (private ones never). */
    fun saved(): String {
        val a = org.json.JSONArray()
        for (t in tabs.filter { !it.private && it.url.isNotEmpty() }) {
            a.put(JSONObject().put("u", t.url).put("t", t.title).put("c", t === current))
        }
        return a.toString()
    }
}

/** A tab's WebView, which also says how much of its page is left below what it shows. */
class PageView(context: Context) : WebView(context) {
    /** The page's height left below the view's bottom, in the view's pixels (0 at its end). */
    fun roomBelow(): Int =
        (computeVerticalScrollRange() - computeVerticalScrollExtent() - computeVerticalScrollOffset()).coerceAtLeast(0)
}

/** One tab: its page (a WebView, while it is kept loaded), its counts and what it found. */
class BrowserTab(val private: Boolean, var url: String, var title: String = "") {
    var web: WebView? = null
        private set
    private var state: Bundle? = null
    var screen: TabScreen? = null
    var used = SystemClock.elapsedRealtime()
    var thumb: Bitmap? = null
    var progress = 100
    var loading = false

    /**
     * Its WebView has something to show: a page came (or an error, a download, in its place).
     * Until then WebView draws the page's area plain black on a dark phone, for as long as the
     * site takes to answer (#3266, #3532), so the screen keeps its own spinner over it. A tab
     * opened with no address has nothing to wait for.
     */
    var painted = false
        private set
    var desktop = Browser.desktopDefault
    var error: String? = null
    var certError = false

    /**
     * The certificate error that stopped the page (WebView's own: which check failed, and the
     * certificate the site sent), for the lock's sheet; null while there is none.
     */
    var sslError: SslError? = null

    /** The page's address as the request threads read it. */
    @Volatile
    var page: String = url

    /** The shield's figures, from each page's first request (ShieldFigures says why). */
    val shield = ShieldFigures()

    // Those of the page now shown.
    val requests get() = shield.shown.requests
    val blocked get() = shield.shown.blocked
    val blockNanos get() = shield.shown.blockNanos
    val blockMax get() = shield.shown.blockMax
    val checks get() = shield.shown.checks

    /** The page's videos (their addresses), and whether it has a player. */
    val media = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()

    /**
     * The page's streams (HLS, DASH playlists), in the order it asked for them: a player asks
     * for the stream's master playlist first, then for one quality's (#2479).
     */
    val streams = java.util.concurrent.CopyOnWriteArrayList<String>()

    @Volatile
    var player = false

    /** The tab's WebView, made (or made again, with its saved state) for `context`. */
    fun view(context: Context): WebView {
        web?.let {
            (it.context as? MutableContextWrapper)?.baseContext = context
            return it
        }
        // Said in the log (the emulator's smoke test fails on it): a page made before WebView's
        // start held the main thread for that start (BrowserStart, #3532).
        if (!BrowserStart.ready) Log.w(Browser.TAG, "a page made before WebView started: its start ran on the main thread")
        val w = PageView(MutableContextWrapper(context))
        if (private && WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            try {
                ProfileStore.getInstance().getOrCreateProfile(Browser.PRIVATE_PROFILE)
                WebViewCompat.setProfile(w, Browser.PRIVATE_PROFILE)
            } catch (e: Throwable) {
                Log.w(Browser.TAG, "the private profile", e)
            }
        }
        setUp(w)
        web = w
        clickNLoad = null
        clickNLoad()
        painted = url.isEmpty()
        val saved = state
        state = null
        if (saved != null && w.restoreState(saved) != null) {
            // Its history and place came back; the page loads again.
        } else if (url.isNotEmpty()) {
            w.loadUrl(url)
        }
        return w
    }

    /** The page's side of Click'n'Load, while it is on: null when it isn't. */
    private var clickNLoad: ClickNLoad? = null

    /** Click'n'Load as the setting says now: for the pages loaded from here on. */
    fun clickNLoad() {
        val w = web ?: return
        val now = clickNLoad
        if (Browser.clickNLoad == (now != null)) return
        if (now != null) {
            now.stop(w)
            clickNLoad = null
        } else {
            clickNLoad = ClickNLoad.start(w) { path, body, origin -> screen?.clickNLoad(this, path, body, origin) }
        }
    }

    /** The page let go, its history and place kept (a tab not seen for a while). */
    fun sleep() {
        val w = web ?: return
        val b = Bundle()
        w.saveState(b)
        state = b
        (w.parent as? android.view.ViewGroup)?.removeView(w)
        w.destroy()
        web = null
    }

    fun destroy() {
        val w = web ?: return
        (w.parent as? android.view.ViewGroup)?.removeView(w)
        w.stopLoading()
        w.destroy()
        web = null
        painted = true
        thumb = null
    }

    /** The screen is going: the WebView stays, held by nothing of the old screen. */
    fun detach(app: Context) {
        val w = web ?: return
        (w.parent as? android.view.ViewGroup)?.removeView(w)
        (w.context as? MutableContextWrapper)?.baseContext = app
    }

    /** `screen` is going: the WebView let go of it only while it is still `screen`'s, not once a newer screen took it (#2613). */
    fun detach(screen: Context, app: Context) {
        val w = web ?: return
        if ((w.context as? MutableContextWrapper)?.baseContext !== screen) return
        detach(app)
    }

    fun cookies(of: String): String? = try {
        if (private && WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            ProfileStore.getInstance().getProfile(Browser.PRIVATE_PROFILE)?.cookieManager?.getCookie(of)
        } else {
            CookieManager.getInstance().getCookie(of)
        }
    } catch (e: Throwable) {
        null
    }

    fun userAgent(): String = web?.settings?.userAgentString ?: ""

    private fun newPage(address: String) {
        page = address
        shield.pageStarted(address)
        media.clear()
        streams.clear()
        player = false
        error = null
        certError = false
        sslError = null
        tappedRedirect = false
        redirectsLogged.clear()
        appLinkBack.pageStarted(address, SystemClock.elapsedRealtime())
    }

    /**
     * The page moved to another of its own addresses without loading one (`history.pushState`:
     * an app-like site's next page, which gets no onPageStarted): the bar takes its address and
     * the shield counts from zero for it, as for a page loaded (#2481: the count went on from the
     * page before until a reload). Another part of the same page (`#…`) is the same page.
     * Requests the page makes in the moment before this call reaches the main thread count for
     * the address before (no main-frame request marks this move's start).
     */
    fun addressChanged(address: String) {
        if (address.substringBefore('#') == page.substringBefore('#')) return
        page = address
        url = address
        shield.addressChanged()
        screen?.tabChanged(this)
    }

    /**
     * The navigation going on started with a tap on an app-redirect service's own link: its
     * server redirects (one such service to another) may go on. Until the next page starts.
     */
    private var tappedRedirect = false

    /** The app redirects stopped and intent fallbacks taken on this page, logged once each. */
    private val redirectsLogged = HashSet<String>()

    private fun logRedirect(what: String, host: String) {
        if (redirectsLogged.add("$what $host")) Log.i(Browser.TAG, "app redirect ${Browser.host(page)}: $what $host")
    }

    /**
     * Whether the tab stays where it is instead of going to `u`, a main-frame http(s) address
     * (#2608): a page moving the tab by itself to an "open in app" redirect service
     * ([AppRedirects]) is stopped, as Chrome does, and so is a server's redirect to one: a
     * tapped link to a site's video means the video on the web, even when the site's server
     * sends phones to its app's page. A link to the service that the person tapped goes, with
     * its own redirects.
     */
    private fun stopAppRedirect(u: Uri, gesture: Boolean, redirect: Boolean): Boolean {
        if (!redirect) tappedRedirect = false
        val host = u.host?.lowercase() ?: return false
        if (!AppRedirects.isRedirect(host, u.path)) return false
        if (gesture && !redirect) {
            tappedRedirect = true
            return false
        }
        if (redirect && tappedRedirect) return false
        logRedirect(if (redirect) "stopped a server redirect to" else "stopped (not tapped)", host)
        if (redirect) redirectStopped = true
        return true
    }

    /**
     * A server's redirect was stopped: WebView then ends that navigation with onPageFinished for
     * the address it never reached, which mustn't become the tab's address or go in the history.
     */
    private var redirectStopped = false

    /**
     * An intent: link that wasn't opened: its web fallback (`S.browser_fallback_url`), when it is
     * an http(s) address, loads in the tab, as Chrome does (#2608). Nothing is launched here.
     * Whether it went there.
     */
    fun intentFallback(view: WebView, url: String): Boolean {
        if (!url.startsWith("intent:")) return false
        val fallback = try {
            Intent.parseUri(url, Intent.URI_INTENT_SCHEME).getStringExtra("browser_fallback_url")
        } catch (e: Exception) {
            null
        } ?: return false
        val f = Uri.parse(fallback)
        val host = f.host?.lowercase()
        if (f.scheme?.lowercase() !in setOf("http", "https") || host.isNullOrEmpty()) return false
        // Never to an app-redirect service (it would only try the app again), nor the page
        // itself again (a page that sends itself to the app at every load).
        if (AppRedirects.isRedirect(host, f.path) || fallback == view.url) return false
        logRedirect("went to its web fallback", host)
        view.post { view.loadUrl(fallback) }
        return true
    }

    /** The "open in app" bounce behind the page shown ([AppLinkBack], #2621). */
    private val appLinkBack = AppLinkBack()

    /**
     * The page tried an app by itself, nothing opened it and it has no web fallback: when a
     * redirect (or the page before, by itself) brought the tab here a moment ago, the tab goes
     * back to the page the person was on, as Chrome does (#2621); otherwise it stays.
     */
    fun backFromAppLink(view: WebView) {
        val host = Browser.host(page)
        if (!view.canGoBack() || !appLinkBack.back(host, SystemClock.elapsedRealtime())) return
        Log.i(Browser.TAG, "app link $host: not tapped, no web page, went back")
        view.post { view.goBack() }
    }

    /** The blocker's figures for the page, in the log (the measure of its cost). */
    private fun logFigures() {
        val n = checks.get()
        if (n == 0) {
            if (requests.get() > 0) Log.i(Browser.TAG, "shield ${Browser.host(page)}: down, ${requests.get()} requests")
            return
        }
        Log.i(
            Browser.TAG,
            "shield ${Browser.host(page)}: ${blocked.get()} of ${requests.get()} requests blocked; " +
                "check ${blockNanos.get() / n / 1000} µs on average, ${blockMax.get() / 1000} µs at most ($n checks)",
        )
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun setUp(w: WebView) {
        val s = w.settings
        s.javaScriptEnabled = true
        s.domStorageEnabled = true
        s.mediaPlaybackRequiresUserGesture = true
        s.setSupportMultipleWindows(true)
        s.javaScriptCanOpenWindowsAutomatically = false
        s.builtInZoomControls = true
        s.displayZoomControls = false
        s.loadWithOverviewMode = true
        s.useWideViewPort = true
        s.allowFileAccess = false
        s.allowContentAccess = false
        s.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        if (private) s.cacheMode = WebSettings.LOAD_NO_CACHE
        s.userAgentString = agent(WebSettings.getDefaultUserAgent(w.context), desktop)
        if (WebViewFeature.isFeatureSupported(WebViewFeature.ALGORITHMIC_DARKENING)) {
            WebSettingsCompat.setAlgorithmicDarkeningAllowed(s, true)
        }
        CookieManager.getInstance().setAcceptThirdPartyCookies(w, false)
        w.addJavascriptInterface(Shield(this), "MdmShield")
        if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            WebViewCompat.addDocumentStartJavaScript(w, COSMETIC_JS, setOf("*"))
        }
        w.webViewClient = Client(this)
        w.webChromeClient = Chrome(this)
        w.setDownloadListener { address, ua, disposition, mime, length ->
            // A download never becomes the tab's page: its address may have taken the address
            // bar (onPageStarted), so the tab goes back to the page still shown (the WebView's
            // last committed one), which a later "More qualities" and the bar must use.
            val shown = w.url
            if (!shown.isNullOrEmpty() && shown != address && (url == address || page == address)) {
                url = shown
                page = shown
                loading = false
                screen?.tabChanged(this)
            }
            if (!painted) {
                // A tab opened on a download: no page comes.
                painted = true
                screen?.tabChanged(this)
            }
            screen?.download(this, address, ua, disposition, mime, length)
        }
        w.setOnLongClickListener {
            val hit = w.hitTestResult
            when (hit.type) {
                WebView.HitTestResult.SRC_ANCHOR_TYPE -> { screen?.linkMenu(this, hit.extra, null); true }
                WebView.HitTestResult.IMAGE_TYPE -> { screen?.linkMenu(this, null, hit.extra); true }
                WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE -> {
                    // The link's address is the anchor's, asked of the page.
                    val image = hit.extra
                    val answer = android.os.Handler(android.os.Looper.getMainLooper()) { m ->
                        screen?.linkMenu(this, m.data.getString("url"), image)
                        true
                    }
                    w.requestFocusNodeHref(answer.obtainMessage())
                    true
                }
                else -> false
            }
        }
    }

    fun useDesktop(on: Boolean) {
        desktop = on
        val w = web ?: return
        w.settings.userAgentString = agent(WebSettings.getDefaultUserAgent(w.context), on)
        w.reload()
    }

    /** The cosmetic filter's calls from the page (its document-start script). */
    private class Shield(private val tab: BrowserTab) {
        @JavascriptInterface
        fun cosmetic(url: String): String =
            if (Browser.blocking(Browser.host(tab.page))) BrowserNative.nativeCosmetic(url) else NONE

        @JavascriptInterface
        fun hidden(classes: String, ids: String, exceptions: String): String =
            if (Browser.blocking(Browser.host(tab.page))) BrowserNative.nativeHidden(classes, ids, exceptions) else ""

        /**
         * The page has a player; `sources` its videos' own addresses (space-parted: a `<video>`'s
         * src, its `<source>`s), which Video found offers as files. A video file the page
         * didn't fetch yet (no preload), or took from the cache, is never caught as a request.
         */
        @JavascriptInterface
        fun player(sources: String) {
            var added = false
            for (a in sources.split(' ')) {
                val u = a.trim()
                if ((u.startsWith("http://") || u.startsWith("https://")) && tab.media.add(u)) added = true
            }
            if (!tab.player || added) {
                tab.player = true
                tab.web?.post { tab.screen?.tabChanged(tab) }
            }
        }
    }

    private class Client(private val tab: BrowserTab) : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val u = request.url
            return when (u.scheme?.lowercase()) {
                "http", "https" -> {
                    if (!request.isForMainFrame) return false
                    val gesture = request.hasGesture()
                    val stop = tab.stopAppRedirect(u, gesture, request.isRedirect)
                    if (!stop) tab.appLinkBack.navigation(u.toString(), gesture, request.isRedirect, SystemClock.elapsedRealtime())
                    stop
                }
                "about", "data", "blob", "javascript" -> false
                // Another app (intent:, mailto:, market:…) only for a link the person tapped: a
                // page sending the phone elsewhere by itself (a site's "open in our app") is
                // stopped, as browsers do. An intent: link not opened (no tap, or no app for
                // it) goes to its own web page instead, when it names one (#2608); with none,
                // a page a redirect just brought the tab to goes back (#2621).
                else -> {
                    val gesture = request.hasGesture()
                    val opened = gesture && tab.screen?.openOutside(tab, u.toString()) == true
                    if (!opened && request.isForMainFrame && !tab.intentFallback(view, u.toString()) && !gesture) {
                        tab.backFromAppLink(view)
                    }
                    true
                }
            }
        }

        override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
            tab.newPage(url)
            tab.url = url
            tab.loading = true
            tab.screen?.tabChanged(tab)
        }

        /** The new page is what WebView draws next (the one before, or nothing, until now). */
        override fun onPageCommitVisible(view: WebView, url: String) {
            if (tab.painted) return
            tab.painted = true
            tab.screen?.tabChanged(tab)
        }

        override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
            if (!isReload) tab.addressChanged(url)
        }

        override fun onPageFinished(view: WebView, url: String) {
            tab.loading = false
            tab.painted = true
            val shown = view.url
            if (tab.redirectStopped && shown != null && shown != url) {
                // The end of a navigation stopped on its way (stopAppRedirect): the page shown stays.
                tab.redirectStopped = false
                tab.url = shown
                tab.screen?.tabChanged(tab)
                return
            }
            tab.redirectStopped = false
            tab.url = url
            view.title?.let { if (it.isNotBlank()) tab.title = it }
            if (!tab.private && tab.error == null) Browser.History.add(url, tab.title)
            // Where the document-start script didn't run (no such WebView feature, or a page
            // that came from the back-forward cache), the cosmetic filter runs now; it runs once
            // per document either way.
            view.evaluateJavascript(COSMETIC_JS, null)
            view.evaluateJavascript(PLAYER_JS, null)
            tab.logFigures()
            tab.screen?.tabChanged(tab)
        }

        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            val address = request.url.toString()
            if (request.isForMainFrame) {
                tab.shield.navigating(address)
                return null
            }
            tab.shield.count { it.requests.incrementAndGet() }
            val accept = request.requestHeaders["Accept"] ?: request.requestHeaders["accept"] ?: ""
            if (isMedia(address, accept) && tab.media.add(address)) {
                if (isStream(address)) tab.streams.add(address)
                view.post { tab.screen?.tabChanged(tab) }
            }
            val page = tab.page
            if (!Browser.blocking(Browser.host(page))) return null
            val t0 = System.nanoTime()
            val block = BrowserNative.nativeBlock(address, page, accept, 0) == 1
            val dt = System.nanoTime() - t0
            tab.shield.count {
                it.blockNanos.addAndGet(dt)
                it.checks.incrementAndGet()
                it.blockMax.accumulateAndGet(dt) { a, b -> maxOf(a, b) }
            }
            if (!block) return null
            tab.shield.count { it.blocked.incrementAndGet() }
            if (tab.blocked.get() % 4 == 1) view.post { tab.screen?.tabChanged(tab) }
            return WebResourceResponse("text/plain", "utf-8", ByteArrayInputStream(ByteArray(0)))
        }

        @SuppressLint("WebViewClientOnReceivedSslError")
        override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
            // Never past a certificate error.
            handler.cancel()
            tab.certError = true
            tab.sslError = error
            tab.error = Browser.tr("This site's certificate isn't valid. The page wasn't loaded.")
            tab.screen?.tabChanged(tab)
        }

        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (!request.isForMainFrame) return
            tab.error = Browser.tr("This page couldn't be loaded: {error}", "error" to error.description)
            tab.screen?.tabChanged(tab)
        }

        override fun onRenderProcessGone(view: WebView, detail: android.webkit.RenderProcessGoneDetail): Boolean {
            // The page's process ended (killed for memory, or crashed): the tab loads it again
            // when shown, and the app goes on.
            Log.w(Browser.TAG, "a tab's page process ended (crashed: ${detail.didCrash()})")
            tab.destroy()
            tab.screen?.tabChanged(tab)
            return true
        }
    }

    private class Chrome(private val tab: BrowserTab) : WebChromeClient() {
        override fun onProgressChanged(view: WebView, newProgress: Int) {
            tab.progress = newProgress
            tab.screen?.tabChanged(tab)
        }

        override fun onReceivedTitle(view: WebView, title: String?) {
            if (!title.isNullOrBlank()) tab.title = title
            tab.screen?.tabChanged(tab)
        }

        override fun onCreateWindow(view: WebView, isDialog: Boolean, isUserGesture: Boolean, resultMsg: Message): Boolean {
            // Only a link the person tapped opens a tab (never a page's own pop-up).
            if (!isUserGesture) return false
            val screen = tab.screen ?: return false
            val opened = screen.openTab("", tab.private, tab)
            val transport = resultMsg.obj as? WebView.WebViewTransport ?: return false
            transport.webView = opened.view(view.context.let { (it as? MutableContextWrapper)?.baseContext ?: it })
            resultMsg.sendToTarget()
            return true
        }

        override fun onCloseWindow(window: WebView) {
            tab.screen?.closeTab(tab)
        }

        override fun onShowCustomView(view: View, callback: CustomViewCallback) {
            tab.screen?.fullScreen(view, callback)
        }

        override fun onHideCustomView() {
            tab.screen?.fullScreen(null, null)
        }

        override fun onShowFileChooser(webView: WebView, filePathCallback: ValueCallback<Array<Uri>>, fileChooserParams: FileChooserParams): Boolean =
            tab.screen?.pickFiles(filePathCallback, fileChooserParams) ?: false

        override fun onGeolocationPermissionsShowPrompt(origin: String, callback: android.webkit.GeolocationPermissions.Callback) {
            // MDM asks for no location: a page gets none.
            callback.invoke(origin, false, false)
        }

        override fun onPermissionRequest(request: android.webkit.PermissionRequest) {
            // Nor the camera or the microphone.
            request.deny()
        }
    }

    companion object {
        const val NONE = """{"css":"","generic":false,"exceptions":[]}"""

        /** A video's or a stream's address (or a request asking for one). */
        fun isMedia(url: String, accept: String): Boolean {
            if (accept.startsWith("video/") || accept.startsWith("audio/")) return true
            val path = Uri.parse(url).path?.lowercase() ?: return false
            return path.endsWith(".mp4") || path.endsWith(".webm") || path.endsWith(".m3u8") ||
                path.endsWith(".mpd") || path.endsWith(".mov") || path.endsWith(".m4v") || path.endsWith(".mkv")
        }

        /** A stream's playlist (HLS, DASH): what a page plays through its player's own code. */
        fun isStream(url: String): Boolean {
            if (!url.startsWith("http://") && !url.startsWith("https://")) return false
            val path = Uri.parse(url).path?.lowercase() ?: return false
            return path.endsWith(".m3u8") || path.endsWith(".mpd")
        }

        /**
         * WebView's user agent as a browser's: without the "wv" and "Version/4.0" that make
         * sites treat it as an app's view; or the computer's (Desktop site).
         */
        fun agent(default: String, desktop: Boolean): String {
            val mobile = default.replace("; wv)", ")").replace(Regex(" Version/\\d+(\\.\\d+)*"), "")
            if (!desktop) return mobile
            val chrome = Regex("Chrome/[\\d.]+").find(mobile)?.value ?: "Chrome/130.0.0.0"
            return "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) $chrome Safari/537.36"
        }

        /** The file name a download gets: its Content-Disposition's (RFC 6266, `filename*` first), else its address's. */
        fun fileName(url: String, disposition: String?, mime: String?): String {
            if (disposition != null) {
                Regex("filename\\*\\s*=\\s*([^']*)'[^']*'([^;]+)", RegexOption.IGNORE_CASE).find(disposition)?.let { m ->
                    val charset = m.groupValues[1].ifBlank { "UTF-8" }
                    runCatching { java.net.URLDecoder.decode(m.groupValues[2].trim().replace("+", "%2B"), charset) }
                        .getOrNull()?.takeIf { it.isNotBlank() }?.let { return it }
                }
                Regex("filename\\s*=\\s*\"([^\"]+)\"", RegexOption.IGNORE_CASE).find(disposition)?.let { return it.groupValues[1] }
                Regex("filename\\s*=\\s*([^;\\s]+)", RegexOption.IGNORE_CASE).find(disposition)?.let { return it.groupValues[1] }
            }
            return URLUtil.guessFileName(url, null, mime)
        }

        /**
         * The cosmetic filter, at each document's start: the page's own hiding rules as a style
         * sheet, then the generic ones for the classes and ids it has, asked again as it grows.
         */
        val COSMETIC_JS = """
            (function(){
              if (window.__mdmShield || !window.MdmShield) return; window.__mdmShield = 1;
              var r; try { r = JSON.parse(MdmShield.cosmetic(location.href)); } catch (e) { return; }
              function add(css) { if (!css) return; var s = document.createElement('style'); s.textContent = css;
                (document.head || document.documentElement).appendChild(s); }
              add(r.css);
              if (!r.generic) return;
              var seenC = {}, seenI = {}, ex = (r.exceptions || []).join('\n'), t = null;
              function scan() { t = null; var c = [], i = [], all = document.querySelectorAll('[class],[id]');
                for (var k = 0; k < all.length; k++) { var e = all[k];
                  if (e.id && !seenI[e.id]) { seenI[e.id] = 1; i.push(e.id); }
                  var cl = e.classList; if (cl) for (var j = 0; j < cl.length; j++) { var n = cl[j]; if (!seenC[n]) { seenC[n] = 1; c.push(n); } } }
                if (c.length || i.length) add(MdmShield.hidden(c.join('\n'), i.join('\n'), ex)); }
              function later() { if (!t) t = setTimeout(scan, 300); }
              function go() { scan(); new MutationObserver(later).observe(document.documentElement,
                { childList: true, subtree: true, attributes: true, attributeFilter: ['class', 'id'] }); }
              if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', go); else go();
            })();
        """.trimIndent()

        /** Whether the page plays a video (a player MDM's video window can look up). */
        val PLAYER_JS = """
            (function(){ if (!window.MdmShield) return;
              function look() {
                var vs = document.querySelectorAll('video'); if (!vs.length) return;
                var a = [];
                vs.forEach(function(v){ a.push(v.currentSrc || '', v.src || '');
                  v.querySelectorAll('source').forEach(function(x){ a.push(x.src || ''); }); });
                MdmShield.player(a.join(' '));
              }
              look(); setTimeout(look, 2000); })();
        """.trimIndent()
    }
}
