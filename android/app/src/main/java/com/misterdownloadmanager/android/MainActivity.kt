package com.misterdownloadmanager.android

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.graphics.Color
import android.graphics.Rect
import android.os.Process
import android.provider.Settings
import android.text.Selection
import android.util.Log
import android.view.ActionMode
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.Menu
import android.view.MenuItem
import android.view.View
import android.view.ViewTreeObserver
import android.view.WindowManager
import androidx.activity.OnBackPressedCallback
import androidx.core.content.IntentCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.google.androidgamesdk.GameActivity
import com.google.androidgamesdk.gametextinput.State
import org.json.JSONObject
import java.io.File

/**
 * The app's one activity: GameActivity loads libmdm.so (the manifest's `android.app.lib_name`)
 * and runs its `android_main` on a thread of its own, where MDM's interface draws (crates/android).
 */
class MainActivity : GameActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        if (detached || Headless.running) {
            // Opened again while the downloads went on without a screen (onDestroy), or while
            // the Scheduler's alarm runs the app without one (Headless, #2515): the app closes
            // as Exit does (they stop and save where they are, the running queues noted) and
            // starts again in a new process, where they go on at once. Before GameActivity's
            // onCreate, which would wait for the native side to end, which it can't (no window
            // to close), or would start a second one.
            Log.i("mdm", "opened while the app ran without a screen: starting the app again")
            nativeEnding()
            Notices.clearRunning(applicationContext)
            Transfers.stop(applicationContext)
            startAgain(intent)
            return
        }
        if (started) {
            // A second activity in this process (onDestroy normally ends the process first): the
            // native side can't run again in it (one window event loop per process), so the app
            // starts again in a new one, this intent with it.
            Log.w("mdm", "the activity was made again in the same process: starting the app again")
            super.onCreate(savedInstanceState)
            startAgain(intent)
            return
        }
        started = true
        // The launch screen's theme (the manifest's, Theme.Mdm.Starting) gives way to the app's,
        // whose window background is the app's own page colour too: no grey between the launch
        // screen and the first frame.
        setTheme(R.style.Theme_Mdm)
        // The launch, watched from before libmdm.so is loaded (Startup): the launch screen may
        // never be the last thing a person sees. A throw from GameActivity's onCreate below is
        // logged; one before it called Activity's own onCreate (a libmdm.so that won't load)
        // still ends the launch in Android's SuperNotCalledException.
        Startup.begin(this)
        Startup.reached(StartupMachine.State.NATIVE_LIBRARY)
        try {
            super.onCreate(savedInstanceState)
        } catch (t: Throwable) {
            // GameActivity loads libmdm.so and starts its native thread in its onCreate: a
            // library that won't load (another ABI, a broken file) or glue that throws must say
            // so, with the reason, instead of leaving the launch screen in place for good.
            Log.e("mdm", "the activity couldn't be created", t)
            Startup.fromActivityFailure(t)
            return
        }
        // The keyboard's text, empty, before the app reads it: GameActivity's text input holds
        // no text at all (a null pointer, not an empty one) until the keyboard first sends one,
        // and the app reads it every frame a text box has the keys. android-activity makes a
        // slice of that pointer, which debug builds stop on (Rust's precondition check) and
        // release builds read as undefined behaviour; a hardware keyboard, which sends no text
        // state, left it so for good (#2736).
        stateChanged(State("", 0, 0, -1, -1), false)
        Startup.reached(StartupMachine.State.ENGINE_STARTING)
        keepLaunchScreen()
        // The keystore, alarms, locks and the downloads' service, for the app (libmdm.so).
        Platform.init(this)
        // The phone's browser's settings, which the app reads (Settings → Browser).
        Browser.init(this)
        // A process that ended (the app relaunched, or ended by Android) left its downloads'
        // notifications behind: this one shows its own.
        Notices.clearRunning(this)
        nativeHost(Platform)
        display()
        // Started for a link (Share, or one opened with MDM): it goes to the app.
        links(intent)
        // Android 10 and older write to the Download folder only with storage's permission.
        // Notifications (Android 13 and later) are asked at the first download, where they mean
        // something (askNotifications), never over the first start's page.
        if (Build.VERSION.SDK_INT <= Build.VERSION_CODES.Q &&
            checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) != PackageManager.PERMISSION_GRANTED
        ) {
            requestPermissions(arrayOf(Manifest.permission.WRITE_EXTERNAL_STORAGE), 1)
        }
        // Edge to edge: the interface draws behind the status and navigation bars and the
        // display's cutout, in its own page colour, and keeps its content out of them (the app
        // is told their insets). The keyboard doesn't resize the window (the pages laid out
        // again during its animation and the text box lost it, so it went and came back without
        // end): the app is told how much of the window it covers, and the phone's sheets and
        // pages stand above it.
        edgeToEdge()
        val content = findViewById<View>(android.R.id.content)
        ViewCompat.setOnApplyWindowInsetsListener(content) { _, insets ->
            val bars = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout(),
            )
            val ime = insets.getInsets(WindowInsetsCompat.Type.ime())
            nativeInsets(bars.top, bars.bottom, bars.left, bars.right)
            nativeKeyboard(maxOf(0, ime.bottom))
            WindowInsetsCompat.CONSUMED
        }
        // Back (the gesture, the navigation bar's button) closes the window in front, as Esc
        // does on the desktop; with nothing in front, the app goes to the background (Platform's
        // toBack, as the app decides).
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                // The engine never started (Startup's error screen): Back closes the app, as
                // Back closes any screen that can't go on, rather than asking an engine that
                // isn't there.
                if (Startup.isFailed) {
                    finishAndRemoveTask()
                    return
                }
                nativeBack()
            }
        })
    }

    /**
     * The surface the app draws on, as GameActivity's own, with one difference for screen
     * readers (#2492). AccessKit's Android adapter (accesskit_winit, crates/android) gives this
     * view an accessibility delegate, and refuses (panics) when it already has one; it removes
     * its delegate when it is dropped, only if one of its own is there. Each time the app comes
     * back from behind another screen (the browser), its window is made again with a new
     * adapter, made before the old one is dropped: the new one found the old delegate and the
     * app crashed, and had it not, the old one's removal would have taken the new delegate
     * away. Asked by them, the view says it has none: the new delegate replaces the old one,
     * and the old adapter leaves it in place. Android itself reads the delegate's field, not
     * this getter. It also gives Android 8 and 9 (API 26-28, before View had this getter) the
     * method the adapter calls, which it would otherwise not find there.
     */
    override fun createSurfaceView(): GameActivity.InputEnabledSurfaceView = ReaderSurfaceView()

    private inner class ReaderSurfaceView : GameActivity.InputEnabledSurfaceView(this@MainActivity) {
        override fun getAccessibilityDelegate(): View.AccessibilityDelegate? = null
    }

    /**
     * The soft keyboard's Delete, done on the text it edits as a keyboard's own delete is
     * (`deleteSurroundingText`). Gboard sends it as a key event (each press, and each repeat
     * while it is held); GameActivity's text input answers every key event by restarting the
     * keyboard's input (`InputConnection.onKey` → `restartInput`), which ended a held Delete
     * after one character and made the keyboard jump while the user deleted an address.
     * The app's side hears the change as it hears typing (crates/app/src/android.rs).
     */
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        // Back reaches the app once, through the back dispatcher (handleOnBackPressed above,
        // which Android 13 and later call for the button, the key and the gesture alike).
        // Android 16 also hands the Back key to the activity's views, and GameActivity passed it
        // on to the app as a key of its own: one Back closed two things (Quality's sheet and
        // its page). Before Android 13 the key is Back's only way in: it goes on as before.
        if (event.keyCode == KeyEvent.KEYCODE_BACK && Build.VERSION.SDK_INT >= 33) {
            return true
        }
        if (event.keyCode == KeyEvent.KEYCODE_DEL &&
            (event.flags and KeyEvent.FLAG_SOFT_KEYBOARD) != 0
        ) {
            val ic = mSurfaceView?.onCreateInputConnection(null)
            if (ic != null) {
                if (event.action == KeyEvent.ACTION_DOWN) {
                    val text = ic.editable
                    val a = Selection.getSelectionStart(text)
                    val b = Selection.getSelectionEnd(text)
                    ic.beginBatchEdit()
                    ic.finishComposingText()
                    if (a >= 0 && b >= 0 && a != b) {
                        ic.commitText("", 1)
                    } else {
                        ic.deleteSurroundingTextInCodePoints(1, 0)
                    }
                    ic.endBatchEdit()
                }
                return true
            }
        }
        return super.dispatchKeyEvent(event)
    }

    /**
     * Android's question about the downloads' notifications (Android 13 and later), asked once:
     * at the first download (the app asks, crates/app/src/phonesystem.rs). Refused, the app's
     * notice over the downloads says what that means and opens Android's settings of them.
     */
    fun askNotifications() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        runOnUiThread {
            if (Notify.state(this) == "ask") {
                Notify.markAsked(this)
                requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 2)
            }
        }
    }

    /** The soft keyboard's action key (Done, Go): Enter for the app's text box. */
    override fun onEditorAction(action: Int) {
        nativeEditorAction()
        super.onEditorAction(action)
    }

    // ---- The text selection's toolbar (#2556) ----------------------------------------------

    /** The toolbar showing, and what it shows (the app's last ask, [selectionBar]). */
    private var selectionMode: ActionMode? = null
    private val selectionRect = Rect()
    private var selectionItems = listOf<String>()
    private var selectionText = ""
    private var selectionEditable = false

    /** The app ends the toolbar itself: no "closed" goes back to it. */
    private var selectionEnding = false

    /**
     * Android's own floating text selection toolbar over the app's view, as its text views
     * show one (crates/app/src/phonesel.rs draws the selection and its handles): around `rect`
     * ("left,top,right,bottom" in the view's pixels; null: it goes), its `items` (one a line:
     * `cut`, `copy`, `paste`, `selectAll`, `share=<label>`), and after them the apps that act on
     * a text (Translate, a search: Android's PROCESS_TEXT, the selected `text` given to them; a
     * field's (`editable`) takes the text they give back). A tap goes back as nativeSelection.
     */
    fun selectionBar(rect: String?, items: String, text: String, editable: Boolean) {
        runOnUiThread {
            if (rect == null) {
                selectionEnding = true
                selectionMode?.finish()
                selectionEnding = false
                selectionMode = null
                return@runOnUiThread
            }
            val p = rect.split(',').mapNotNull { it.trim().toIntOrNull() }
            if (p.size != 4) return@runOnUiThread
            selectionRect.set(p[0], p[1], p[2], p[3])
            val list = items.split('\n').filter { it.isNotEmpty() }
            val same = list == selectionItems && text == selectionText && editable == selectionEditable
            selectionItems = list
            selectionText = text
            selectionEditable = editable
            val mode = selectionMode
            if (mode == null) {
                val view = mSurfaceView ?: return@runOnUiThread
                selectionMode = view.startActionMode(SelectionToolbar(), ActionMode.TYPE_FLOATING)
            } else {
                if (!same) mode.invalidate()
                mode.invalidateContentRect()
            }
        }
    }

    private inner class SelectionToolbar : ActionMode.Callback2() {
        override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean {
            fillSelectionMenu(menu)
            return true
        }

        override fun onPrepareActionMode(mode: ActionMode, menu: Menu): Boolean {
            menu.clear()
            fillSelectionMenu(menu)
            return true
        }

        override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
            val what = when (item.itemId) {
                android.R.id.cut -> "cut"
                android.R.id.copy -> "copy"
                android.R.id.paste -> "paste"
                android.R.id.selectAll -> "selectAll"
                else -> null
            }
            if (what != null) {
                nativeSelection(what, null)
                return true
            }
            val intent = item.intent ?: return false
            try {
                // A field's text comes back from the app that changed it (a translation).
                if (selectionEditable && intent.action == Intent.ACTION_PROCESS_TEXT) {
                    @Suppress("DEPRECATION")
                    startActivityForResult(intent, PROCESS_TEXT)
                } else {
                    startActivity(intent)
                }
            } catch (e: ActivityNotFoundException) {
                Log.w("mdm", "selection: no app for ${intent.action}", e)
            }
            mode.finish()
            return true
        }

        override fun onDestroyActionMode(mode: ActionMode) {
            if (selectionMode === mode) {
                selectionMode = null
                if (!selectionEnding) nativeSelection("closed", null)
            }
        }

        override fun onGetContentRect(mode: ActionMode, view: View, outRect: Rect) {
            outRect.set(selectionRect)
        }
    }

    /** The toolbar's items: the app's, in Android's own words, then the apps that act on text. */
    private fun fillSelectionMenu(menu: Menu) {
        var order = 0
        for (item in selectionItems) {
            val (name, label) = item.split('=', limit = 2).let { it[0] to it.getOrNull(1) }
            val (id, res) = when (name) {
                "cut" -> android.R.id.cut to android.R.string.cut
                "copy" -> android.R.id.copy to android.R.string.copy
                "paste" -> android.R.id.paste to android.R.string.paste
                "selectAll" -> android.R.id.selectAll to android.R.string.selectAll
                "share" -> {
                    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, selectionText)
                    menu.add(Menu.NONE, Menu.NONE, order++, label ?: "Share")
                        .setIntent(Intent.createChooser(send, null))
                        .setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM)
                    continue
                }
                else -> continue
            }
            menu.add(Menu.NONE, id, order++, res).setShowAsAction(MenuItem.SHOW_AS_ACTION_ALWAYS)
        }
        if (selectionText.isEmpty()) return
        val pm = packageManager
        val query = Intent(Intent.ACTION_PROCESS_TEXT).setType("text/plain")
        @Suppress("DEPRECATION")
        for (info in pm.queryIntentActivities(query, 0)) {
            val a = info.activityInfo ?: continue
            val intent = Intent(Intent.ACTION_PROCESS_TEXT).setType("text/plain")
                .setClassName(a.packageName, a.name)
                .putExtra(Intent.EXTRA_PROCESS_TEXT, selectionText)
                .putExtra(Intent.EXTRA_PROCESS_TEXT_READONLY, !selectionEditable)
            menu.add(Menu.NONE, Menu.NONE, 100 + order++, info.loadLabel(pm))
                .setIntent(intent)
                .setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM)
        }
    }

    /** A picker's answer (the "..." buttons, [Picker]), or the text an app gave back for a selection. */
    @Deprecated("The picker's result, as startActivityForResult gives it")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (requestCode == PROCESS_TEXT) {
            val text = data?.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)?.toString()
            if (resultCode == RESULT_OK && text != null) nativeSelection("replace", text)
            return
        }
        if (!Picker.result(requestCode, resultCode, data)) {
            @Suppress("DEPRECATION")
            super.onActivityResult(requestCode, resultCode, data)
        }
    }

    /** A link handed over while the app runs (singleTask: the activity on screen gets it). */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        links(intent)
    }

    /**
     * The text of a Share, or the address of a link opened with MDM, to the app's Add URL (a
     * download another app hands over, with what it says of it: [handed]); a
     * `.torrent` file opened or shared (a content: address), copied into the cache, to its Add
     * torrent.
     */
    private fun links(intent: Intent?) {
        // A queue's due notice tapped (Android didn't let MDM start it by itself, #2515): the
        // queue starts, once, as its own Start starts it. Any app may send this intent, so it
        // counts only for the queue whose notice MDM posted, at its time (Alarms.dueQueue).
        if (intent?.action == Alarms.ACTION_START_QUEUE) {
            val queue = intent.getStringExtra(Alarms.EXTRA_QUEUE)
            intent.action = Intent.ACTION_MAIN
            if (queue != null && Alarms.dueQueue(this, queue)) {
                Alarms.clearNotice(this)
                nativeStartQueue(queue)
            } else {
                Log.w("mdm", "a request to start a queue that isn't due: ignored")
            }
            return
        }
        // The emulator's smoke test (android/README.md): a debug build downloads the address it
        // is given at once. Never in a release build.
        if (BuildConfig.DEBUG) {
            // Android relaunching the activity, as it does for a change it doesn't hand over.
            if (intent?.getBooleanExtra(TEST_RELAUNCH, false) == true) {
                intent.removeExtra(TEST_RELAUNCH)
                recreate()
                return
            }
            intent?.getStringExtra(TEST_DOWNLOAD)?.let {
                // The browser's every icon on one page, for the review of their pictures; its
                // settings page as Settings → Browser opens it (the smoke test: no page under it).
                if (it == "show:browser-icons" || it == "show:browser-settings") {
                    startActivity(Intent(this, BrowserActivity::class.java).putExtra(Browser.EXTRA_SHOW, it.removePrefix("show:browser-")))
                    return
                }
                nativeTestDownload(it)
                return
            }
            intent?.getStringExtra(TEST_QUEUE)?.let {
                nativeTestQueue(it)
                return
            }
        }
        // The browser asked for before the app ran (BrowserActivity started first, after Android
        // ended the process): it opens now.
        if (intent?.getBooleanExtra(Browser.EXTRA_OPEN, false) == true) {
            intent.removeExtra(Browser.EXTRA_OPEN)
            // Where the person was: back as it was, no push.
            Browser.open(this, intent.getStringExtra(Browser.EXTRA_URL), Motion.SECTION)
            return
        }
        // A download another app hands over (a browser's, with MDM picked as its download app):
        // to Add link's sheet with what came with it, which asks before anything starts.
        val handed = handed(intent)
        if (handed != null) {
            nativeHanded(
                JSONObject()
                    .put("address", handed.address)
                    .put("shared", handed.shared)
                    .put("name", handed.name)
                    .put("referer", handed.referer)
                    .put("user_agent", handed.userAgent)
                    .put("cookies", handed.cookies)
                    .toString(),
            )
            return
        }
        // A web page's link tapped in another app, with MDM as the browser: it opens in MDM's
        // browser.
        if (intent?.action == Intent.ACTION_VIEW && intent.type == null &&
            (intent.data?.scheme == "http" || intent.data?.scheme == "https")
        ) {
            Browser.open(this, intent.dataString, Motion.PUSH)
            return
        }
        val file = when (intent?.action) {
            // A content: address only (the manifest takes no file: one, another app's path).
            Intent.ACTION_VIEW -> intent.data?.takeIf { it.scheme == "content" }
            Intent.ACTION_SEND -> IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
            else -> null
        }
        if (file != null) {
            torrent(file)
            return
        }
        val text = when (intent?.action) {
            Intent.ACTION_SEND -> intent.getStringExtra(Intent.EXTRA_TEXT)
            Intent.ACTION_VIEW -> intent.dataString
            else -> null
        }
        if (!text.isNullOrBlank()) nativeLinks(text)
    }

    /** The download `intent` hands over ([HandedDownload]), or null when it is something else. */
    private fun handed(intent: Intent?): HandedDownload.Found? {
        if (intent == null) return null
        val text = when {
            intent.action == Intent.ACTION_VIEW -> intent.dataString
            intent.action == Intent.ACTION_SEND && intent.type == "text/plain" -> intent.getStringExtra(Intent.EXTRA_TEXT)
            else -> return null
        }
        fun read(one: (String) -> String?, headers: (String) -> Map<String, String>) =
            HandedDownload.read(intent.action, intent.data?.scheme, intent.type != null, text, one, headers)
        return try {
            read({ extraText(intent, it) }, { extraHeaders(intent, it) })
        } catch (e: RuntimeException) {
            // Extras Android can't unpack (a class of the other app's): the address without them.
            Log.w("mdm", "another app's extras can't be read: ${e.javaClass.simpleName}")
            read({ null }, { emptyMap() })
        }
    }

    /** An extra's text, or its address (Android's own EXTRA_REFERRER is a Uri). */
    private fun extraText(intent: Intent, key: String): String? = when {
        !intent.hasExtra(key) -> null
        key == Intent.EXTRA_REFERRER -> IntentCompat.getParcelableExtra(intent, key, Uri::class.java)?.toString()
        else -> intent.getCharSequenceExtra(key)?.toString()
    }

    /** An extra's headers: a Bundle of them, or an array of names and values in turn. */
    private fun extraHeaders(intent: Intent, key: String): Map<String, String> {
        if (!intent.hasExtra(key)) return emptyMap()
        intent.getStringArrayExtra(key)?.let { return HandedDownload.pairs(it.asList()) }
        val bundle = intent.getBundleExtra(key) ?: return emptyMap()
        return bundle.keySet().mapNotNull { k -> bundle.getString(k)?.let { k to it } }.toMap()
    }

    /** A shared `.torrent` (16 MB at most, [Picker.copyAtMost]) copied into the cache, its path to the app. */
    private fun torrent(uri: Uri) {
        try {
            val dir = File(cacheDir, "shared").apply { mkdirs() }
            val file = File(dir, "shared-${System.currentTimeMillis()}.torrent")
            if (Picker.copyAtMost(this, uri, file, Picker.MAX_COPY)) nativeFile(file.absolutePath)
        } catch (e: Exception) {
            Log.w("mdm", "shared torrent", e)
        }
    }

    /** The screen turned, another display, the system's font size: the app draws at the new density. */
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        display()
    }

    /**
     * The display's density and the user's font scale, to the app: it draws at the display's
     * own density (`DisplayMetrics`), and scales by the font size set in the system's settings.
     */
    private fun display() {
        // "Remove animations" sets the animator's scale to 0: the app's loaders keep still.
        val animators = Settings.Global.getFloat(contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
        nativeDisplay(resources.displayMetrics.density, resources.configuration.fontScale, animators)
    }

    /** The window drawn behind the system's bars, which are left transparent over it. */
    @Suppress("DEPRECATION")
    private fun edgeToEdge() {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        window.statusBarColor = Color.TRANSPARENT
        window.navigationBarColor = Color.TRANSPARENT
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            window.isStatusBarContrastEnforced = false
            window.isNavigationBarContrastEnforced = false
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }
    }

    /**
     * The launch screen (Android 12 and later: the system's, from Theme.Mdm.Starting; before:
     * the window's background, the app's colour with its icon) stays until the app has drawn
     * its first frame ([Startup]): the window's views don't draw until then. It then fades out.
     * The wait has a deadline, and a failure to show ([StartupMachine]): it never stays for good.
     */
    private fun keepLaunchScreen() {
        val content = findViewById<View>(android.R.id.content)
        content.viewTreeObserver.addOnPreDrawListener(object : ViewTreeObserver.OnPreDrawListener {
            override fun onPreDraw(): Boolean {
                // Startup: false until the first frame, or until the error screen must show —
                // never for ever, which is what an engine that stops without a word used to
                // leave on screen (a plain window in the page's colour).
                if (!Startup.allowsFirstDraw) return false
                content.viewTreeObserver.removeOnPreDrawListener(this)
                return true
            }
        })
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            splashScreen.setOnExitAnimationListener { view ->
                view.animate().alpha(0f).scaleX(1.04f).scaleY(1.04f).setDuration(220L)
                    .withEndAction { view.remove() }.start()
            }
        }
    }

    /**
     * The app's first frame is drawn ([Platform]'s `ready`, and libmdm.so's own report): the
     * launch screen goes, or the error screen it replaced does. Two seconds later, out of the
     * launch's way, the part of WebView's start that needs no main thread runs in the background
     * (BrowserStart), so the browser's first page waits less.
     */
    fun firstFrame() {
        runOnUiThread {
            Startup.firstFrame()
            findViewById<View>(android.R.id.content)?.invalidate()
            window.decorView.postDelayed({ BrowserStart.prepare(applicationContext) }, 2000)
        }
    }

    /**
     * libmdm.so reached a stage of its start-up (crates/android, [Startup]): the error screen can
     * say where a launch stopped, instead of "it didn't work".
     */
    fun startupStage(stage: String) = Startup.fromNativeStage(stage)

    /** libmdm.so drew its first frames (crates/android): the launch screen may go. */
    fun startupReady() = Startup.fromNativeReady()

    /**
     * libmdm.so stopped before its first frame (crates/android): the activity shows why, with the
     * log, instead of the launch screen waiting for an engine that has ended.
     */
    fun startupFailed(stage: String, why: String) = Startup.fromNativeFailure(stage, why)

    /** The system bars' icons drawn for a dark page (light icons) or a light one (dark icons). */
    fun barsFor(dark: Boolean) {
        runOnUiThread {
            WindowInsetsControllerCompat(window, window.decorView).apply {
                isAppearanceLightStatusBars = !dark
                isAppearanceLightNavigationBars = !dark
            }
        }
    }

    /** A light tick, as the phone's touch feedback setting allows. */
    fun tick() {
        runOnUiThread { window.decorView.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK) }
    }

    /** In front: the window draws, and does the app's work again. */
    override fun onStart() {
        super.onStart()
        Startup.onStart()
        inFront = true
        nativeVisible(1)
    }

    /** In the background: the app's work (queues, a download's end) goes on without a window. */
    override fun onStop() {
        Startup.onStop()
        inFront = false
        nativeVisible(0)
        super.onStop()
    }

    override fun onDestroy() {
        // Nothing is left to watch: this screen is going, and the process may go on without it.
        Startup.stop()
        if (!isChangingConfigurations && Transfers.wanted && keepNative()) {
            // The screen closes (the app swiped away from Recents, or Android reclaiming the
            // activity) while downloads run: they go on, the app's process with them, kept by the
            // transfer job or service and its notification (#2200). The native side stays as it
            // is, without a window, as while the app is in the background (its background runner
            // ticks it); GameActivity's onDestroy leaves it (it ends only a native side it owns).
            // Once nothing downloads, the app ends (libmdm.so's background runner); opened again
            // before, it starts again in a new process (onCreate).
            Log.i("mdm", "the screen is closed while downloads run: they go on in the background")
            nativeDetached()
            detached = true
            super.onDestroy()
            return
        }
        // The app's end, now (its downloads stop and save, the list and settings are written,
        // as Exit does): GameActivity's destruction waits for the app's thread, which can't end
        // without a window to draw, nor go on in the next activity (a process runs one window
        // event loop). So the process ends here; relaunched for a configuration change it
        // doesn't hand over (the manifest lists all it can), the app starts again in a new one,
        // its downloads going on from where they were.
        nativeEnding()
        // Nothing runs any more: the downloads' notifications and the job or service go with it.
        Notices.clearRunning(this)
        Transfers.stop(this)
        if (isChangingConfigurations) {
            Log.i("mdm", "the activity is relaunched: starting the app again")
            startAgain(null)
        } else {
            Process.killProcess(Process.myPid())
        }
        super.onDestroy()
    }

    /** The app started again in a new process with `intent` (null: as its launcher icon does). */
    private fun startAgain(intent: Intent?) = Restart.now(this, intent)

    /**
     * GameActivity's native side left running past this activity's destruction: its onDestroy
     * ends the native side only while this activity owns it (`nativeHandleOwner`), and would wait
     * for its thread, which the app's window loop can't end without a window. False if this
     * GameActivity has no such field (another version): the app ends with its screen, as before.
     */
    private fun keepNative(): Boolean = try {
        GameActivity::class.java.getDeclaredField("nativeHandleOwner")
            .apply { isAccessible = true }
            .set(null, null)
        true
    } catch (e: ReflectiveOperationException) {
        Log.w("mdm", "GameActivity's native side can't be kept: the downloads stop with the screen", e)
        false
    }

    private external fun nativeHost(platform: Any)

    private external fun nativeBack()

    private external fun nativeEnding()

    /** The activity is destroyed and the app goes on without a screen while downloads run (onDestroy). */
    private external fun nativeDetached()

    private external fun nativeEditorAction()

    private external fun nativeLinks(text: String)

    /** A download another app handed over ([HandedDownload]), as JSON. */
    private external fun nativeHanded(json: String)

    /** The selection toolbar's tap (`cut`, `copy`, `paste`, `selectAll`, `closed`) or an app's text (`replace`). */
    private external fun nativeSelection(what: String, text: String?)

    private external fun nativeFile(path: String)

    /** A queue's due notice tapped: the queue starts (#2515). */
    private external fun nativeStartQueue(name: String)

    private external fun nativeTestDownload(url: String)

    private external fun nativeTestQueue(urls: String)

    private external fun nativeDisplay(density: Float, fontScale: Float, animatorScale: Float)

    /** The system bars' and the cutout's insets over the window, in pixels. */
    private external fun nativeInsets(top: Int, bottom: Int, left: Int, right: Int)

    /** The soft keyboard's height over the window, in pixels (0: none). */
    private external fun nativeKeyboard(px: Int)

    /** 1 in front, 0 not (an Int: libmdm.so reads it the same with any JNI binding). */
    private external fun nativeVisible(visible: Int)

    companion object {
        /** An activity has started the native side in this process (once per process). */
        @Volatile
        private var started = false

        /** Whether an activity started the native side in this process ([Headless]). */
        val nativeStarted: Boolean
            get() = started

        /** The activity is in front (started): its window ticks the Scheduler ([Alarms]). */
        @Volatile
        var inFront = false
            private set

        /**
         * The activity was destroyed while downloads ran and the app goes on without a screen
         * (onDestroy): its native side still runs, and no activity can start it again in this
         * process.
         */
        @Volatile
        private var detached = false

        /** startActivityForResult's code for an app that acts on a selected text (selectionBar). */
        const val PROCESS_TEXT = 7302

        /** A debug build's test extra: the activity relaunched as Android does ([recreate]). */
        const val TEST_RELAUNCH = "com.misterdownloadmanager.android.TEST_RELAUNCH"

        /** A debug build's test extra: the address to download at once. */
        const val TEST_DOWNLOAD = "com.misterdownloadmanager.android.TEST_DOWNLOAD"

        /** A debug build's test extra: addresses (separated by spaces) added to the main queue, which starts. */
        const val TEST_QUEUE = "com.misterdownloadmanager.android.TEST_QUEUE"
    }
}
