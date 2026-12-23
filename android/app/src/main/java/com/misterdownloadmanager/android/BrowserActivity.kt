package com.misterdownloadmanager.android

import android.annotation.SuppressLint
import android.app.Dialog
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ComponentName
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Bundle
import android.text.InputType
import android.text.format.DateUtils
import android.util.Log
import android.util.TypedValue
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebView
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.GridLayout
import android.widget.HorizontalScrollView
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.TextView
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import org.json.JSONArray
import org.json.JSONObject
import java.net.URLEncoder

/**
 * MDM's web browser: Android's WebView in an activity of its own over the app's (the app's
 * screen is egui's, in a GameActivity whose surface can't hold Android's views well), with its
 * chrome in Android's own views in MDM's colours: the address bar (its security sign, the
 * loading bar, the shield and its count), Back, Forward, Reload or Stop, the tabs and the menu
 * at the bottom where a thumb reaches them, the tab switcher (a grid or a list, private tabs
 * apart), the menu's sheet, find in page, the history and the browser's settings.
 *
 * Downloads a page starts are MDM's (its engine, with the page's cookies, user agent and
 * address), and a page's video opens MDM's Download video window; the Google Play edition
 * offers neither on YouTube (edition.rs, asked through [BrowserNative.nativeRefused]).
 */
class BrowserActivity : AppCompatActivity(), TabScreen {
    private lateinit var k: Tokens
    /** What the browser's lists tell this screen when they change (Browser.onChange). */
    private val onChange: () -> Unit = { refresh() }
    private lateinit var root: FrameLayout
    private lateinit var column: LinearLayout
    private lateinit var address: EditText
    private lateinit var security: ImageButton
    private lateinit var shield: TextView
    private lateinit var progress: ProgressBar
    private lateinit var progressGate: LoaderGate
    private lateinit var pageHolder: FrameLayout

    /** The spinner over the page's area while there is no page yet: WebView starting, or the tab's first page on its way. */
    private var cover: View? = null
    private lateinit var errorView: LinearLayout
    private lateinit var errorText: TextView
    private lateinit var chip: TextView
    private lateinit var snack: LinearLayout
    private lateinit var findBar: LinearLayout
    private lateinit var findField: EditText
    private lateinit var findCount: TextView
    private lateinit var backButton: ImageButton
    private lateinit var forwardButton: ImageButton
    private lateinit var reloadButton: ImageButton
    private lateinit var tabsButton: TextView
    private lateinit var privateBadge: View

    /** The browser's own bar and MDM's bottom bar under it: hidden while the page scrolls down. */
    private lateinit var bars: LinearLayout
    private lateinit var nav: LinearLayout
    private var barsHidden = false
    /**
     * A phone on its side (or a tablet): MDM's pages on a rail along the reading's start, the
     * browser's buttons in the address bar, so the page keeps the screen's height (#2481: the two
     * bottom bars left it a third), as the app's own landscape has it (phone.rs).
     */
    private var wide = false

    /** Over a private tab: what it is, and Close private tabs. */
    private lateinit var privateBar: LinearLayout

    /** Pull to refresh: its spinner, and where the finger went down at the page's top. */
    private lateinit var pull: FrameLayout
    private var pullFrom = -1f
    private var pullArmed = false
    /** What's over the page (the tab switcher, the history, the settings), the top one last. */
    private val overlays = ArrayList<View>()

    /** Opened for its settings alone, no page shown yet ([BrowserOpening.Page.NONE]): none is made for them. */
    private var pageless = false

    /**
     * The settings were asked for by MDM's screen (Settings → Browser), not from the browser's
     * menu: Back from them goes back there, the way the screen came, page or no page under them.
     */
    private var backToApp = false
    private var fullView: View? = null
    private var fullDone: WebChromeClient.CustomViewCallback? = null
    private var fileCallback: ValueCallback<Array<Uri>>? = null

    private val files = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        fileCallback?.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(r.resultCode, r.data))
        fileCallback = null
    }

    private fun tr(s: String) = Browser.tr(s)
    private fun tr(s: String, vararg a: Pair<String, Any>) = Browser.tr(s, *a)

    override fun onCreate(savedInstanceState: Bundle?) {
        // MDM's Look (light, dark or as the phone is) for the browser's bars too (#2478): set
        // before the screen is made, so that it is made once, in its colours.
        if (Platform.ready()) {
            Browser.loadTexts()
            delegate.localNightMode = Browser.nightMode
        }
        super.onCreate(savedInstanceState)
        if (!Platform.ready()) {
            // Android made this screen again in a new process (it ended the app's while the
            // browser was in front): the app starts first, and opens the browser again.
            startActivity(
                Intent(this, MainActivity::class.java)
                    .putExtra(Browser.EXTRA_OPEN, true)
                    .putExtra(Browser.EXTRA_URL, intent.getStringExtra(Browser.EXTRA_URL)),
            )
            finish()
            return
        }
        Browser.init(this)
        Browser.Lists.start()
        k = Tokens(this)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        // The bars transparent over the browser's own colours (MDM's bottom bar reaches under the
        // gesture area, as the app's does).
        @Suppress("DEPRECATION")
        window.statusBarColor = android.graphics.Color.TRANSPARENT
        @Suppress("DEPRECATION")
        window.navigationBarColor = android.graphics.Color.TRANSPARENT
        if (android.os.Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
        WindowInsetsControllerCompat(window, window.decorView).apply {
            isAppearanceLightStatusBars = !k.dark
            isAppearanceLightNavigationBars = !k.dark
        }
        build()
        Browser.onChange = onChange
        if (BrowserTabs.all().isEmpty()) restoreTabs()
        val asked = intent.getStringExtra(Browser.EXTRA_URL)
        val current = BrowserTabs.current
        val own = intent.getStringExtra(Browser.EXTRA_SHOW)
        backToApp = own != null && asked == null
        when (BrowserOpening.page(asked, own, current != null, current?.web != null)) {
            BrowserOpening.Page.ASKED -> openTab(asked!!, false, null).also { show(it) }
            BrowserOpening.Page.CURRENT -> show(current!!)
            BrowserOpening.Page.HOME -> show(openTab(Browser.home, false, null))
            // Its settings alone (Settings → Browser): no page under them (BrowserOpening).
            BrowserOpening.Page.NONE -> pageless = true
        }
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() = back()
        })
        showAsked(intent)
    }

    /** Settings → Browser asked for the settings page (and the clear-data question). */
    private fun showAsked(intent: Intent?) {
        val what = intent?.getStringExtra(Browser.EXTRA_SHOW) ?: return
        intent.removeExtra(Browser.EXTRA_SHOW)
        // A debug build's review of every icon (MainActivity's test extra, `show:browser-icons`).
        if (what == "icons" && BuildConfig.DEBUG) {
            iconsPage()
            return
        }
        if (overlays.none { it.tag == "settings" }) settingsPage()
        if (what == "clear") confirmClear()
    }

    /** Every icon of the browser, at its size in the bars (24 dp) and twice that, each named: their review page. */
    private fun iconsPage() {
        val grid = GridLayout(this).apply { columnCount = 4; setPadding(k.dp(8), k.dp(8), k.dp(8), k.dp(8)) }
        for (kind in Glyph.Kind.values()) {
            grid.addView(LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                gravity = Gravity.CENTER_HORIZONTAL
                setPadding(0, k.dp(8), 0, k.dp(8))
                addView(ImageView(context).apply { setImageDrawable(Glyph(kind, k.text, k.dp(48))) })
                addView(ImageView(context).apply { setImageDrawable(Glyph(kind, k.muted, k.dp(24))) }, LinearLayout.LayoutParams(k.dp(24), k.dp(24)).apply { topMargin = k.dp(4) })
                addView(k.label(kind.name.lowercase(), 11f, k.muted).apply { gravity = Gravity.CENTER })
            }, GridLayout.LayoutParams().apply { width = 0; columnSpec = GridLayout.spec(GridLayout.UNDEFINED, 1f) })
        }
        overlay(page("Icons", emptyList(), grid), "icons")
    }

    /** Cookies, site data and the history forgotten, once the person said so. */
    private fun confirmClear() {
        sheet { s ->
            s.addView(k.label(tr("Clear cookies and site data"), 22f).apply { setPaddingRelative(k.dp(24), 0, k.dp(24), k.dp(8)) })
            s.addView(k.label(tr("Signs you out of sites, and forgets the history and the open tabs' pages."), 14f, k.muted).apply { setPaddingRelative(k.dp(24), 0, k.dp(24), k.dp(16)) })
            val buttons = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.END; setPaddingRelative(k.dp(24), 0, k.dp(24), 0) }
            buttons.addView(pillButton(tr("Cancel"), k.grid, k.text) { (s.tag as? Dialog)?.dismiss() })
            buttons.addView(pillButton(tr("OK"), k.accent, k.onAccent) {
                (s.tag as? Dialog)?.dismiss()
                Browser.clearData()
                snackbar(tr("Cleared"), null, null)
            }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginStart = k.dp(8) })
            s.addView(buttons, k.matchWrap())
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val url = intent.getStringExtra(Browser.EXTRA_URL)
        // The browser itself asked for (a link, its tab): Back from the settings now goes to its page.
        if (url != null || intent.getStringExtra(Browser.EXTRA_SHOW) == null) backToApp = false
        if (url != null) {
            show(openTab(url, false, null))
        } else if (pageless && intent.getStringExtra(Browser.EXTRA_SHOW) == null) {
            // The browser itself asked for over its settings opened alone: its page now, under
            // them, as when the settings are opened from the browser.
            show(BrowserTabs.current ?: openTab(Browser.home, false, null))
        }
        showAsked(intent)
    }

    override fun onResume() {
        super.onResume()
        // Back from MDM, whose Look may have changed meanwhile: the bars drawn again in it
        // (Android hands the change to onConfigurationChanged).
        Browser.loadTexts()
        if (delegate.localNightMode != Browser.nightMode) delegate.localNightMode = Browser.nightMode
        BrowserTabs.current?.web?.onResume()
        // Back from Download video (opened here): what it added, with View.
        if (::snack.isInitialized) {
            BrowserNative.nativeNotice()?.let { snackbar(it, tr("View")) { toApp("downloads") } }
        }
    }

    override fun onPause() {
        BrowserTabs.current?.web?.onPause()
        saveTabs()
        super.onPause()
    }

    override fun onDestroy() {
        if (::root.isInitialized) {
            // Only what is still this screen's: a link handed to the browser while it showed a
            // page (shared to MDM, opened from another app) brings MDM's screen to the front,
            // which ends this one, and the new browser screen has already shown the link's tab
            // by the time this one is destroyed. Taking every tab's page away from it here left
            // the new tab blank (#2613).
            if (Browser.onChange === onChange) Browser.onChange = null
            for (t in BrowserTabs.all()) {
                if (t.screen === this) t.screen = null
                t.detach(this, applicationContext)
            }
        }
        super.onDestroy()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        // The phone turned dark or light, or its font size changed: the chrome is drawn again
        // around the same pages.
        val current = BrowserTabs.current
        BrowserTabs.all().forEach { it.detach(applicationContext) }
        k = Tokens(this)
        overlays.clear()
        build()
        // The settings MDM's screen asked for stay, drawn again in the new look (still over no
        // page when they were opened alone).
        if (!pageless) current?.let { show(it) }
        if (backToApp) settingsPage()
    }

    // ---- the screen ----

    private fun build() {
        barsHidden = false
        // As the app decides it (phone.rs): wider than tall, and 560 dp at least.
        wide = resources.configuration.let { it.screenWidthDp > it.screenHeightDp && it.screenWidthDp >= 560 }
        root = FrameLayout(this)
        root.layoutDirection = if (Browser.rtl) View.LAYOUT_DIRECTION_RTL else View.LAYOUT_DIRECTION_LTR
        root.setBackgroundColor(k.window)
        column = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        if (wide) {
            // The rail, then the browser beside it (mirrored right to left with the layout).
            nav = navBar(rail = true)
            root.addView(LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                addView(nav, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.MATCH_PARENT))
                addView(column, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f))
            }, k.frameMatch())
        } else {
            root.addView(column, k.frameMatch())
        }

        // The address bar.
        val top = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(k.surface)
            minimumHeight = k.dp(64)
            setPaddingRelative(k.dp(4), k.dp(8), k.dp(4), k.dp(8))
        }
        security = k.iconButton(Glyph.Kind.LOCK, tr("Connection is secure"), k.muted) { securityInfo() }
        top.addView(security)
        address = EditText(this).apply {
            hint = tr("Search or type an address")
            setSingleLine()
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
            setTextColor(k.text)
            setHintTextColor(k.muted)
            background = k.round(k.field, 24f)
            setPaddingRelative(k.dp(16), k.dp(10), k.dp(16), k.dp(10))
            minHeight = k.dp(48)
            imeOptions = EditorInfo.IME_ACTION_GO
            inputType = InputType.TYPE_TEXT_VARIATION_URI or InputType.TYPE_CLASS_TEXT
            textDirection = View.TEXT_DIRECTION_LTR
            setSelectAllOnFocus(true)
            setOnEditorActionListener { _, action, event ->
                if (action == EditorInfo.IME_ACTION_GO || event?.keyCode == KeyEvent.KEYCODE_ENTER) {
                    go(text.toString())
                    true
                } else false
            }
            setOnFocusChangeListener { _, has ->
                val t = BrowserTabs.current
                if (has) setText(t?.url.orEmpty()) else showAddress(t)
                if (has) selectAll()
            }
        }
        top.addView(address, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        shield = TextView(this).apply {
            setCompoundDrawablesRelativeWithIntrinsicBounds(null, Glyph(Glyph.Kind.SHIELD, k.accent, k.dp(24)), null, null)
            // Its count in the icon's own size (it sits in the bar's 64 dp, not in the text's
            // flow): a large font size doesn't push the shield into the address.
            setTextSize(TypedValue.COMPLEX_UNIT_DIP, 11f)
            setTextColor(k.accentText)
            gravity = Gravity.CENTER
            setSingleLine()
            ellipsize = android.text.TextUtils.TruncateAt.END
            minWidth = k.dp(48)
            maxWidth = k.dp(88)
            minHeight = k.dp(48)
            background = k.ripple(null, GradientDrawable().apply { shape = GradientDrawable.OVAL; setColor(-1) })
            setOnClickListener { shieldSheet() }
        }
        // The bar's spacing on both sides of the address, as the lock has it (its 12 dp inside
        // its 48): the shield and its count never touch the field, either way the bar reads.
        top.addView(shield, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
            marginStart = k.dp(4)
        })
        column.addView(top, k.matchWrap())

        // The loading bar: real progress (WebView's), shown after 300 ms, for 500 ms at least.
        progress = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            progressTintList = ColorStateList.valueOf(k.accent)
            progressBackgroundTintList = ColorStateList.valueOf(k.grid)
            visibility = View.GONE
        }
        progressGate = LoaderGate(progress)
        column.addView(progress, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, k.dp(4)))

        // A private tab: said, with Close private tabs in reach of a glance.
        privateBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(k.secondary)
            setPaddingRelative(k.dp(16), k.dp(4), k.dp(8), k.dp(4))
            visibility = View.GONE
            addView(ImageView(context).apply { setImageDrawable(Glyph(Glyph.Kind.PRIVATE, k.text, k.dp(20))) })
            addView(k.label(tr("Private"), 14f, k.text, bold = true).apply { setPaddingRelative(k.dp(8), 0, 0, 0) },
                LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            addView(pillButton(tr("Close private tabs"), k.surface, k.text) { closePrivate() }.apply {
                setCompoundDrawablesRelativeWithIntrinsicBounds(Glyph(Glyph.Kind.CLOSE, k.text, k.dp(18)), null, null, null)
                compoundDrawablePadding = k.dp(6)
                setPaddingRelative(k.dp(12), k.dp(8), k.dp(16), k.dp(8))
            })
        }
        column.addView(privateBar, k.matchWrap())
        // Find in page.
        findBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(k.surface)
            setPaddingRelative(k.dp(12), 0, k.dp(4), 0)
            visibility = View.GONE
        }
        findField = EditText(this).apply {
            hint = tr("Find in page")
            setSingleLine()
            setTextColor(k.text)
            setHintTextColor(k.muted)
            background = null
            imeOptions = EditorInfo.IME_ACTION_SEARCH
            addTextChangedListener(object : android.text.TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun afterTextChanged(s: android.text.Editable?) {
                    BrowserTabs.current?.web?.findAllAsync(s?.toString().orEmpty())
                }
            })
        }
        findCount = k.label("", 14f, k.muted)
        findBar.addView(findField, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        findBar.addView(findCount)
        findBar.addView(k.iconButton(Glyph.Kind.UP, tr("Previous")) { BrowserTabs.current?.web?.findNext(false) })
        findBar.addView(k.iconButton(Glyph.Kind.DOWN, tr("Next")) { BrowserTabs.current?.web?.findNext(true) })
        findBar.addView(k.iconButton(Glyph.Kind.CLOSE, tr("Close")) { closeFind() })
        column.addView(findBar, k.matchWrap())

        // The page, and what floats over it.
        pageHolder = FrameLayout(this)
        val content = FrameLayout(this)
        content.addView(pageHolder, k.frameMatch())
        errorView = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setBackgroundColor(k.window)
            setPadding(k.dp(32), k.dp(32), k.dp(32), k.dp(32))
            visibility = View.GONE
            addView(ImageView(context).apply { setImageDrawable(Glyph(Glyph.Kind.WARN, k.muted, k.dp(72))) })
            errorText = k.label("", 16f).apply { gravity = Gravity.CENTER; setPadding(0, k.dp(16), 0, k.dp(16)) }
            addView(errorText)
            addView(pillButton(tr("Try again"), k.accent, k.onAccent) {
                val t = BrowserTabs.current ?: return@pillButton
                t.error = null
                t.web?.reload()
                tabChanged(t)
            })
        }
        content.addView(errorView, k.frameMatch())
        // Pull to refresh's spinner, over the page's top while the finger pulls it down.
        pull = FrameLayout(this).apply {
            background = GradientDrawable().apply { shape = GradientDrawable.OVAL; setColor(k.sheet) }
            elevation = k.dp(6).toFloat()
            visibility = View.GONE
            addView(ProgressBar(context).apply { indeterminateTintList = ColorStateList.valueOf(k.accent) },
                FrameLayout.LayoutParams(k.dp(28), k.dp(28), Gravity.CENTER))
        }
        content.addView(pull, FrameLayout.LayoutParams(k.dp(44), k.dp(44), Gravity.TOP or Gravity.CENTER_HORIZONTAL).apply { topMargin = k.dp(8) })
        chip = TextView(this).apply {
            text = tr("Video found")
            setTextColor(k.onGo)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            setTypeface(typeface, android.graphics.Typeface.BOLD)
            setCompoundDrawablesRelativeWithIntrinsicBounds(Glyph(Glyph.Kind.VIDEO, k.onGo, k.dp(20)), null, null, null)
            compoundDrawablePadding = k.dp(8)
            background = k.ripple(k.round(k.go, 24f), k.round(-1, 24f))
            setPaddingRelative(k.dp(16), k.dp(12), k.dp(20), k.dp(12))
            minHeight = k.dp(48)
            elevation = k.dp(4).toFloat()
            visibility = View.GONE
            setOnClickListener { video() }
        }
        content.addView(chip, FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM or Gravity.END).apply {
            setMargins(k.dp(16), k.dp(16), k.dp(16), k.dp(16))
        })
        snack = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = k.round(if (k.dark) 0xFFE6E9F0.toInt() else 0xFF2B2B2B.toInt(), 8f)
            setPaddingRelative(k.dp(16), k.dp(6), k.dp(8), k.dp(6))
            minimumHeight = k.dp(48)
            elevation = k.dp(6).toFloat()
            visibility = View.GONE
        }
        content.addView(snack, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM).apply {
            setMargins(k.dp(12), k.dp(12), k.dp(12), k.dp(12))
        })
        column.addView(content, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        // Back, Forward, Reload, the tabs and the menu, at the bottom.
        val bottom = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(k.surface)
            minimumHeight = k.dp(56)
        }
        // Side by side in the bottom bar; on their side, in the address bar after the shield.
        fun cell(v: View) = if (wide) {
            top.addView(v, LinearLayout.LayoutParams(k.dp(48), ViewGroup.LayoutParams.WRAP_CONTENT))
        } else {
            bottom.addView(v, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        }
        backButton = k.iconButton(Glyph.Kind.BACK, tr("Back")) { BrowserTabs.current?.web?.takeIf { it.canGoBack() }?.goBack() }
        forwardButton = k.iconButton(Glyph.Kind.FORWARD, tr("Forward")) { BrowserTabs.current?.web?.takeIf { it.canGoForward() }?.goForward() }
        reloadButton = k.iconButton(Glyph.Kind.RELOAD, tr("Reload")) {
            val t = BrowserTabs.current ?: return@iconButton
            if (t.loading) t.web?.stopLoading() else { t.error = null; t.web?.reload() ?: show(t) }
        }
        val tabsCell = FrameLayout(this)
        tabsButton = TextView(this).apply {
            gravity = Gravity.CENTER
            setTextColor(k.text)
            // Inside the icon's square: its size follows the icon's, not the font size.
            setTextSize(TypedValue.COMPLEX_UNIT_DIP, 11f)
            setTypeface(typeface, android.graphics.Typeface.BOLD)
            background = k.ripple(Glyph(Glyph.Kind.TABS, k.text, k.dp(24)).let { g ->
                android.graphics.drawable.InsetDrawable(g, k.dp(12))
            }, GradientDrawable().apply { shape = GradientDrawable.OVAL; setColor(-1) })
            contentDescription = tr("Tabs")
            setOnClickListener { withPicture { tabSwitcher(BrowserTabs.current?.private ?: false, push = true) } }
        }
        tabsCell.addView(tabsButton, FrameLayout.LayoutParams(k.dp(48), k.dp(48), Gravity.CENTER))
        privateBadge = View(this).apply {
            background = GradientDrawable().apply { shape = GradientDrawable.OVAL; setColor(k.accent) }
            visibility = View.GONE
        }
        tabsCell.addView(privateBadge, FrameLayout.LayoutParams(k.dp(8), k.dp(8), Gravity.CENTER).apply {
            setMargins(k.dp(28), 0, 0, k.dp(28))
        })
        cell(backButton); cell(forwardButton); cell(reloadButton); cell(tabsCell)
        cell(k.iconButton(Glyph.Kind.MENU, tr("Menu")) { menuSheet() })
        // MDM's own bottom bar under the browser's, as the app has it, Browser chosen: the other
        // pages bring MDM's screen to the front there, the tabs kept as they are.
        // On its side the rail is MDM's bar and the address bar holds the buttons: no bars below.
        bars = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setBackgroundColor(k.surface) }
        if (!wide) {
            bars.addView(bottom, k.matchWrap())
            nav = navBar(rail = false)
            bars.addView(nav, k.matchWrap())
            column.addView(bars, k.matchWrap())
        }
        // Edge to edge: the bars stand clear of the status and navigation bars and the keyboard.
        ViewCompat.setOnApplyWindowInsetsListener(root) { v, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            val ime = insets.getInsets(WindowInsetsCompat.Type.ime())
            if (fullView == null) {
                // MDM's bar reaches under the gesture area, as the app's does; the keyboard
                // covers it (it goes while one is up).
                val typing = ime.bottom > bars.bottom
                if (wide) {
                    // No bar below: the page stops above the gesture area or the keyboard.
                    v.setPadding(bars.left, bars.top, bars.right, maxOf(ime.bottom, bars.bottom))
                } else {
                    v.setPadding(bars.left, bars.top, bars.right, if (typing) ime.bottom else 0)
                    nav.visibility = if (typing) View.GONE else View.VISIBLE
                    nav.setPadding(0, 0, 0, bars.bottom)
                }
                top.setBackgroundColor(k.surface)
            }
            WindowInsetsCompat.CONSUMED
        }
        root.setBackgroundColor(k.surface)
        setContentView(root)
    }

    /**
     * MDM's bottom bar (phone.rs's nav_bar, its look): Downloads, Browser (chosen), Queues,
     * Settings; `rail`: the same stacked from the top on a rail (phonekit's nav_rail), as wide as
     * its widest label (80 to 128 dp), each label on up to two lines.
     */
    private fun navBar(rail: Boolean): LinearLayout = LinearLayout(this).apply {
        orientation = if (rail) LinearLayout.VERTICAL else LinearLayout.HORIZONTAL
        setBackgroundColor(k.sheet)
        if (rail) setPadding(0, k.dp(12), 0, 0) else minimumHeight = k.dp(80)
        val dests = listOf(
            Triple(Glyph.Kind.DOWNLOAD, tr("Downloads"), "downloads"),
            Triple(Glyph.Kind.GLOBE, tr("Browser"), null),
            Triple(Glyph.Kind.QUEUES, tr("Queues"), "queues"),
            Triple(Glyph.Kind.SLIDERS, tr("Settings"), "settings"),
        )
        val railWidth = if (!rail) 0 else {
            val paint = k.label("", 12f, k.text, bold = true).paint
            val widest = dests.maxOf { paint.measureText(it.second) }.toInt()
            (widest + k.dp(16)).coerceIn(k.dp(80), k.dp(128))
        }
        for ((glyph, label, tab) in dests) {
            val on = tab == null
            val ink = if (on) k.text else k.muted
            val cell = LinearLayout(context).apply {
                orientation = LinearLayout.VERTICAL
                gravity = Gravity.CENTER_HORIZONTAL
                setPadding(0, k.dp(12), 0, k.dp(12))
                contentDescription = label
                isSelected = on
                if (!on) {
                    background = k.ripple(null)
                    setOnClickListener { toApp(tab!!) }
                }
            }
            cell.addView(ImageView(context).apply {
                setImageDrawable(Glyph(glyph, ink, k.dp(24)))
                scaleType = ImageView.ScaleType.CENTER
                if (on) background = k.round(k.secondary, 16f)
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            }, LinearLayout.LayoutParams(k.dp(64), k.dp(32)))
            cell.addView(k.label(label, 12f, ink, bold = true).apply {
                gravity = Gravity.CENTER
                textAlignment = View.TEXT_ALIGNMENT_CENTER
                if (rail) maxLines = 2 else setSingleLine()
                ellipsize = android.text.TextUtils.TruncateAt.END
                setPadding(k.dp(2), k.dp(4), k.dp(2), 0)
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            }, k.matchWrap())
            if (rail) {
                cell.setPadding(k.dp(4), k.dp(4), k.dp(4), k.dp(8))
                addView(cell, LinearLayout.LayoutParams(railWidth, ViewGroup.LayoutParams.WRAP_CONTENT))
            } else {
                addView(cell, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            }
        }
    }

    /**
     * MDM's page `tab` in front (its screen comes to the front there); the tabs stay as they
     * are. Another of the app's sections: no push.
     */
    private fun toApp(tab: String) {
        BrowserNative.nativeShowTab(tab)
        toMdm(Motion.SECTION)
    }

    /** Every private tab closed (their history and cookies with them), back to a usual tab. */
    private fun closePrivate() {
        BrowserTabs.removeAll(true)
        val next = BrowserTabs.of(false).lastOrNull() ?: openTab(Browser.home, false, null)
        show(next)
        snackbar(tr("Private tabs closed"), null, null)
        refresh()
    }

    /**
     * The page scrolled by `dy` to `y`: the bars go on the way down, come back on the way up.
     * They go only while more of the page is left below than they take: gone, they give the
     * page their height, and a page that then fits (or ends higher) is scrolled back up by
     * WebView, which brought them back, which took the room again, and so on: the bars and
     * the page flickered near the bottom of a page a little taller than the screen (Google's
     * home page with its trends, #3248).
     */
    private fun pageScrolled(w: WebView, dy: Int, y: Int) {
        if (wide) return
        if (dy > k.dp(6) && !barsHidden && y > k.dp(64) && roomBelow(w) > bars.height) barsShown(false)
        else if ((dy < -k.dp(6) || y <= 0) && barsHidden) barsShown(true)
    }

    /** How much of `w`'s page is left below what it shows (a tab's are PageViews). */
    private fun roomBelow(w: WebView): Int = (w as? PageView)?.roomBelow() ?: Int.MAX_VALUE

    private fun barsShown(on: Boolean, animate: Boolean = true) {
        barsHidden = !on
        bars.animate().cancel()
        if (!animate) {
            bars.translationY = 0f
            bars.visibility = if (on) View.VISIBLE else View.GONE
            return
        }
        if (on) {
            bars.visibility = View.VISIBLE
            bars.translationY = bars.height.toFloat()
            bars.animate().translationY(0f).setDuration(180).start()
        } else {
            bars.animate().translationY(bars.height.toFloat()).setDuration(180)
                .withEndAction { if (barsHidden) bars.visibility = View.GONE }.start()
        }
    }

    /** Pull to refresh: a pull down from the page's very top, far enough, loads it again. */
    @SuppressLint("ClickableViewAccessibility")
    private fun pulled(w: WebView, e: android.view.MotionEvent) {
        when (e.actionMasked) {
            android.view.MotionEvent.ACTION_DOWN -> {
                pullFrom = if (!w.canScrollVertically(-1)) e.rawY else -1f
                pullArmed = false
            }
            android.view.MotionEvent.ACTION_MOVE -> if (pullFrom >= 0) {
                val d = e.rawY - pullFrom
                if (w.canScrollVertically(-1) || d < 0) {
                    pullFrom = -1f
                    pull.visibility = View.GONE
                } else if (d > k.dp(24)) {
                    pull.visibility = View.VISIBLE
                    pull.translationY = minOf(d / 2f, k.dp(96).toFloat())
                    pullArmed = d > k.dp(150)
                    pull.alpha = if (pullArmed) 1f else 0.5f
                }
            }
            android.view.MotionEvent.ACTION_UP, android.view.MotionEvent.ACTION_CANCEL -> {
                if (pullArmed && e.actionMasked == android.view.MotionEvent.ACTION_UP) {
                    BrowserTabs.current?.let { t -> t.error = null; t.web?.reload() }
                }
                pullFrom = -1f
                pullArmed = false
                pull.animate().alpha(0f).setDuration(150).withEndAction { pull.visibility = View.GONE; pull.alpha = 1f }.start()
            }
        }
    }

    private fun pillButton(label: String, fill: Int, ink: Int, onClick: () -> Unit): TextView = TextView(this).apply {
        text = label
        setTextColor(ink)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
        setTypeface(typeface, android.graphics.Typeface.BOLD)
        gravity = Gravity.CENTER
        minHeight = k.dp(40)
        minWidth = k.dp(48)
        setPaddingRelative(k.dp(24), k.dp(10), k.dp(24), k.dp(10))
        background = k.ripple(k.round(fill, 20f), k.round(-1, 20f))
        setOnClickListener { onClick() }
    }

    /** The page's address as the bar shows it: without "https://", whole while edited. */
    private fun showAddress(t: BrowserTab?) {
        if (address.hasFocus()) return
        val u = t?.url.orEmpty()
        address.setText(u.removePrefix("https://").removePrefix("http://").removeSuffix("/"))
    }

    /** What's typed: an address (with https:// added) or words for the search engine. */
    private fun go(typed: String) {
        val text = typed.trim()
        if (text.isEmpty()) return
        val url = address(text) ?: Browser.engine.search.replace("{q}", URLEncoder.encode(text, "UTF-8"))
        val t = BrowserTabs.current ?: openTab(url, false, null)
        address.clearFocus()
        hideKeyboard()
        load(t, url)
    }

    private fun load(t: BrowserTab, url: String) {
        t.url = url
        t.error = null
        val w = t.web
        if (w == null) show(t) else w.loadUrl(url)
        tabChanged(t)
    }

    private fun hideKeyboard() {
        getSystemService(InputMethodManager::class.java)?.hideSoftInputFromWindow(address.windowToken, 0)
    }

    // ---- tabs ----

    override fun openTab(url: String, private: Boolean, from: BrowserTab?): BrowserTab {
        val t = BrowserTab(private, url)
        BrowserTabs.add(t, from)
        if (from != null) show(t)
        return t
    }

    /** `t` shown: its page in the holder (loaded again if it was let go), the bars for it. */
    @SuppressLint("ClickableViewAccessibility")
    fun show(t: BrowserTab) {
        // Another tab: an address being typed for the one before is left (the bar shows only
        // the tab's own while it isn't edited; Close private tabs left it empty over a page).
        // Which tab is on screen is the page in the holder: a closed tab's successor is
        // already BrowserTabs.current by the time it is shown.
        val onScreen = pageHolder.getChildAt(0)
        if (address.hasFocus() && (onScreen == null || onScreen !== t.web)) {
            address.clearFocus()
            hideKeyboard()
        }
        BrowserTabs.current?.let { old ->
            if (old !== t) {
                // Its picture from when it was last shown (the screen's own, withPicture); drawn
                // again only when it has none.
                if (old.thumb == null) old.thumb = snapshot(old)
                old.web?.onPause()
            }
        }
        BrowserTabs.select(t)
        t.screen = this
        pageless = false
        pageHolder.removeAllViews()
        cover = null
        if (!BrowserStart.ready) {
            // WebView hasn't started in this process yet: its start never runs inside this
            // screen's onCreate or a tap (#3532, #3266). The screen draws first, a spinner where
            // the page goes, and the page is made once WebView has started (BrowserStart).
            coverPage()
            tabChanged(t)
            afterFrame {
                BrowserStart.whenReady(this) {
                    if (!isDestroyed && BrowserTabs.current === t && t.screen === this && t.web == null) show(t)
                }
            }
            return
        }
        val w = t.view(this)
        (w.parent as? ViewGroup)?.removeView(w)
        pageHolder.addView(w, k.frameMatch())
        if (!t.painted) coverPage()
        w.setOnScrollChangeListener { _, _, y, _, oldY -> pageScrolled(w, y - oldY, y) }
        w.setOnTouchListener { v, e -> pulled(v as WebView, e); false }
        if (barsHidden) barsShown(true, animate = false)
        w.onResume()
        if (t.url.isEmpty() && t.private) privateIntro()
        tabChanged(t)
    }

    /** [cover] over the page's area: the page's colour, the accent's spinner in its middle ([tabChanged] takes it away). */
    private fun coverPage() {
        cover = FrameLayout(this).apply {
            setBackgroundColor(k.window)
            addView(ProgressBar(context).apply { indeterminateTintList = ColorStateList.valueOf(k.accent) },
                FrameLayout.LayoutParams(k.dp(40), k.dp(40), Gravity.CENTER))
        }.also { pageHolder.addView(it, k.frameMatch()) }
    }

    /** `then` on the main thread once the frame being made now is drawn (in onCreate: the screen's first). */
    private fun afterFrame(then: () -> Unit) {
        val main = android.os.Handler(mainLooper)
        android.view.Choreographer.getInstance().postFrameCallback { main.post(then) }
    }

    private fun privateIntro() {
        snackbar(tr("Private tab: what you see here isn't kept in the history, and its cookies are forgotten when the last private tab closes."), null, null)
    }

    /**
     * The current tab's picture taken from the screen itself (PixelCopy: what WebView shows,
     * which drawing it into a canvas leaves blank with hardware drawing), then `then`. Its tab
     * card shows it; without one (Android 7, a copy refused) the card shows its site instead.
     */
    private fun withPicture(then: () -> Unit) {
        val t = BrowserTabs.current
        val w = t?.web
        if (t == null || w == null || w.width == 0 || w.height == 0 || android.os.Build.VERSION.SDK_INT < 26) {
            then()
            return
        }
        try {
            val at = IntArray(2)
            w.getLocationInWindow(at)
            val full = Bitmap.createBitmap(w.width, w.height, Bitmap.Config.ARGB_8888)
            android.view.PixelCopy.request(
                window,
                android.graphics.Rect(at[0], at[1], at[0] + w.width, at[1] + w.height),
                full,
                { result ->
                    if (result == android.view.PixelCopy.SUCCESS) {
                        t.thumb = Bitmap.createScaledBitmap(full, maxOf(1, (w.width * 0.35f).toInt()), maxOf(1, (w.height * 0.35f).toInt()), true)
                    }
                    full.recycle()
                    then()
                },
                android.os.Handler(mainLooper),
            )
        } catch (e: Exception) {
            then()
        }
    }

    private fun snapshot(t: BrowserTab): Bitmap? {
        val w = t.web ?: return t.thumb
        if (w.width == 0 || w.height == 0) return t.thumb
        return try {
            val scale = 0.35f
            val b = Bitmap.createBitmap((w.width * scale).toInt().coerceAtLeast(1), (w.height * scale).toInt().coerceAtLeast(1), Bitmap.Config.RGB_565)
            val c = Canvas(b)
            c.scale(scale, scale)
            // WebView draws what is on screen at its scroll position: the canvas goes there too.
            c.translate(-w.scrollX.toFloat(), -w.scrollY.toFloat())
            w.draw(c)
            b
        } catch (e: Throwable) {
            t.thumb
        }
    }

    override fun closeTab(tab: BrowserTab) {
        BrowserTabs.remove(tab)
        val next = BrowserTabs.current
        if (next != null) show(next) else if (overlays.isEmpty()) show(openTab(Browser.home, false, null))
        refresh()
    }

    override fun tabChanged(tab: BrowserTab) {
        if (tab !== BrowserTabs.current || !::root.isInitialized) return
        if (tab.painted) {
            cover?.let { pageHolder.removeView(it) }
            cover = null
        }
        if (tab.web == null && tab.screen === this && pageHolder.childCount == 0) {
            // Its page process ended: it loads again.
            show(tab)
            return
        }
        showAddress(tab)
        val https = tab.url.startsWith("https://")
        val plain = tab.url.startsWith("http://")
        security.setImageDrawable(
            Glyph(
                when {
                    tab.certError -> Glyph.Kind.WARN
                    https -> Glyph.Kind.LOCK
                    plain -> Glyph.Kind.UNLOCKED
                    else -> Glyph.Kind.SEARCH
                },
                if (tab.certError || plain) k.warn else k.muted,
                k.dp(24),
            ),
        )
        security.contentDescription = if (https && !tab.certError) tr("Connection is secure") else tr("Connection is not secure")
        progress.progress = tab.progress
        progressGate.set(tab.loading && tab.progress < 100)
        reloadButton.setImageDrawable(Glyph(if (tab.loading) Glyph.Kind.STOP else Glyph.Kind.RELOAD, k.text, k.dp(24)))
        reloadButton.contentDescription = if (tab.loading) tr("Stop") else tr("Reload")
        val w = tab.web
        backButton.isEnabled = w?.canGoBack() == true
        backButton.alpha = if (backButton.isEnabled) 1f else 0.38f
        forwardButton.isEnabled = w?.canGoForward() == true
        forwardButton.alpha = if (forwardButton.isEnabled) 1f else 0.38f
        val count = BrowserTabs.of(tab.private).size
        tabsButton.text = if (count > 99) "99+" else count.toString()
        privateBadge.visibility = if (tab.private) View.VISIBLE else View.GONE
        privateBar.visibility = if (tab.private) View.VISIBLE else View.GONE
        // The shield: its count while blocking, struck out when down for this site.
        val host = Browser.host(tab.url)
        // Struck out only when blocking is off (in Settings, or for this site); while its lists
        // download it is the shield, quiet, and says so to a reader.
        val on = Browser.adBlock && Browser.shieldUp(host)
        val up = on && Browser.Lists.ready
        shield.setCompoundDrawablesRelativeWithIntrinsicBounds(
            null, Glyph(if (on) Glyph.Kind.SHIELD else Glyph.Kind.SHIELD_OFF, if (up) k.accent else k.muted, k.dp(24)), null, null,
        )
        val n = tab.blocked.get()
        shield.text = if (up && n > 0) tr("{n} blocked", "n" to n) else ""
        // The icon alone sits in the middle of its 48 dp; with its count, both do, 8 dp in from
        // the sides so the count's ends keep clear of the address.
        shield.setPaddingRelative(k.dp(8), if (shield.text.isEmpty()) k.dp(12) else k.dp(3), k.dp(8), 0)
        shield.contentDescription = if (up) tr("Shield up: {n} blocked on this page", "n" to n) else if (on) tr("Ad blocking starts soon") else tr("Shield down for this site")
        // A page that failed: what happened, and Try again.
        errorView.visibility = if (tab.error != null) View.VISIBLE else View.GONE
        errorText.text = tab.error.orEmpty()
        // A video found: the chip, never where this edition offers none.
        val found = tab.player || tab.media.isNotEmpty()
        chip.visibility = if (found && offered(tab.url) && tab.media.all { offered(it) }) View.VISIBLE else View.GONE
    }

    /** Whether this edition offers MDM's downloads for `url` (the Play edition: not YouTube). */
    private fun offered(url: String): Boolean = url.isEmpty() || BrowserNative.nativeRefused(url) == null

    private fun refresh() {
        BrowserTabs.current?.let { tabChanged(it) }
        overlays.lastOrNull()?.let { top ->
            when (top.tag) {
                "settings" -> { closeOverlay(); settingsPage() }
                "history" -> { closeOverlay(); historyPage() }
            }
        }
    }

    // ---- Back ----

    private fun back() {
        when {
            fullView != null -> fullScreen(null, null)
            overlays.isNotEmpty() -> closeOverlay(back = true)
            findBar.visibility == View.VISIBLE -> closeFind()
            address.hasFocus() -> { address.clearFocus(); hideKeyboard() }
            BrowserTabs.current?.web?.canGoBack() == true -> BrowserTabs.current?.web?.goBack()
            // Back to the app's screen the way the browser came: a section fades, a push reverses.
            else -> Browser.entry.finish(this, Browser.rtl)
        }
    }

    // ---- overlays: the tab switcher, the history, the settings ----

    /**
     * `v` over the page (the tab switcher, the history, the settings). `push`: opened now, it
     * comes in as the app's pages do (from the trailing side, fading in); drawn again in place
     * (its list changed), it doesn't move.
     */
    private fun overlay(v: View, tag: String, push: Boolean = false) {
        v.tag = tag
        v.isClickable = true
        root.addView(v, k.frameMatch())
        overlays += v
        address.clearFocus()
        hideKeyboard()
        if (push) {
            v.alpha = 0f
            v.translationX = side() * 0.25f * root.width
            v.animate().alpha(1f).translationX(0f).setDuration(300)
                .setInterpolator(android.view.animation.AnimationUtils.loadInterpolator(this, android.R.interpolator.linear_out_slow_in))
                .start()
        }
    }

    /**
     * The top overlay closed. `back`: Back (its arrow, the system's Back, a choice that returns
     * to the page), its push reversed (out to the trailing side, fading); else it goes at once,
     * to be drawn again in place.
     */
    private fun closeOverlay(back: Boolean = false) {
        if (back && backToApp && overlays.size == 1) {
            // The settings MDM's screen asked for: back there, the way the screen came (a push
            // reversed). No page is made on the way out.
            Browser.entry.finish(this, Browser.rtl)
            return
        }
        val v = overlays.removeLastOrNull() ?: return
        if (back) {
            // Out of the list already (Back goes to what is under it); drawn until out of sight.
            v.animate().cancel()
            v.animate().alpha(0f).translationX(side() * 0.25f * root.width).setDuration(200)
                .setInterpolator(android.view.animation.AnimationUtils.loadInterpolator(this, android.R.interpolator.fast_out_linear_in))
                .withEndAction { root.removeView(v) }
                .start()
        } else {
            root.removeView(v)
        }
        // Drawn again in place (refresh) over no page: still none.
        if (pageless) return
        if (BrowserTabs.current == null) show(openTab(Browser.home, false, null))
    }

    /** The trailing side's sign along x: 1 (right), -1 right to left. */
    private fun side(): Float = if (root.layoutDirection == View.LAYOUT_DIRECTION_RTL) -1f else 1f

    /** A full page over the browser: a bar with Back and its title, then `body`, scrolling. */
    private fun page(title: String, actions: List<View>, body: View): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        setBackgroundColor(k.window)
        val bar = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(k.surface)
            minimumHeight = k.dp(64)
            setPaddingRelative(k.dp(4), 0, k.dp(4), 0)
        }
        bar.addView(k.iconButton(Glyph.Kind.BACK, tr("Back")) { closeOverlay(back = true) })
        bar.addView(k.label(title, 22f).apply { setSingleLine() }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { marginStart = k.dp(8) })
        // Each action apart from the next and from the screen's edge.
        actions.forEach { bar.addView(it, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginEnd = k.dp(8) }) }
        addView(bar, k.matchWrap())
        addView(ScrollView(context).apply { isFillViewport = true; addView(body) }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
    }

    private fun tabSwitcher(private: Boolean, push: Boolean = false) {
        val body = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(k.dp(8), k.dp(8), k.dp(8), k.dp(88)) }
        val tabs = BrowserTabs.of(private)
        val grid = Browser.tabLayoutGrid
        if (tabs.isEmpty()) {
            body.addView(k.label(tr("No tabs"), 16f, k.muted).apply { gravity = Gravity.CENTER; setPadding(0, k.dp(64), 0, 0) }, k.matchWrap())
        } else if (grid) {
            val g = GridLayout(this).apply { columnCount = if (resources.configuration.screenWidthDp >= 600) 3 else 2 }
            tabs.forEach { t -> g.addView(tabCard(t), GridLayout.LayoutParams().apply {
                width = 0
                columnSpec = GridLayout.spec(GridLayout.UNDEFINED, 1f)
                setMargins(k.dp(6), k.dp(6), k.dp(6), k.dp(6))
            }) }
            body.addView(g, k.matchWrap())
        } else {
            tabs.forEach { t -> body.addView(tabRow(t), k.matchWrap()) }
        }
        val segment = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        fun seg(label: String, on: Boolean, glyph: Glyph.Kind, open: Boolean) = TextView(this).apply {
            text = label
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            setTextColor(if (on) k.onAccent else k.text)
            setCompoundDrawablesRelativeWithIntrinsicBounds(Glyph(glyph, if (on) k.onAccent else k.text, k.dp(18)), null, null, null)
            compoundDrawablePadding = k.dp(6)
            gravity = Gravity.CENTER
            minHeight = k.dp(40)
            setPaddingRelative(k.dp(14), k.dp(8), k.dp(14), k.dp(8))
            background = k.ripple(k.round(if (on) k.accent else k.grid, 20f), k.round(-1, 20f))
            setOnClickListener { if (!on) { closeOverlay(); tabSwitcher(open) } }
        }
        segment.addView(seg(tr("Tabs"), !private, Glyph.Kind.TABS, false))
        segment.addView(seg(tr("Private"), private, Glyph.Kind.PRIVATE, true), LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginStart = k.dp(8) })
        val actions = listOf<View>(
            // Said in words, as Close all is (an icon alone read as a menu).
            pillButton(if (grid) tr("List") else tr("Grid"), k.grid, k.text) {
                Browser.tabLayoutGrid = !grid
                closeOverlay(); tabSwitcher(private)
            },
            // Said in words, not a bare ×: what it closes.
            pillButton(if (private) tr("Close private tabs") else tr("Close all"), k.grid, k.text) {
                BrowserTabs.removeAll(private)
                closeOverlay(); tabSwitcher(private)
                refresh()
            },
        )
        val p = page(tr("Tabs"), actions, body)
        p.addView(HorizontalScrollView(this).apply {
            setBackgroundColor(k.surface)
            setPaddingRelative(k.dp(16), 0, k.dp(16), k.dp(8))
            addView(segment)
        }, 1, k.matchWrap())
        val frame = FrameLayout(this)
        frame.addView(p, k.frameMatch())
        frame.addView(pillButton(if (private) tr("New private tab") else tr("New tab"), k.go, k.onGo) {
            closeOverlay(back = true)
            val t = openTab(if (private) "" else Browser.home, private, null)
            show(t)
            if (private) { address.requestFocus(); getSystemService(InputMethodManager::class.java)?.showSoftInput(address, 0) }
        }.apply {
            minHeight = k.dp(56)
            setCompoundDrawablesRelativeWithIntrinsicBounds(Glyph(Glyph.Kind.ADD, k.onGo, k.dp(24)), null, null, null)
            compoundDrawablePadding = k.dp(8)
            elevation = k.dp(6).toFloat()
        }, FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM or Gravity.END).apply {
            setMargins(k.dp(16), k.dp(16), k.dp(16), k.dp(16))
        })
        overlay(frame, "tabs", push)
    }

    private fun pickTab(t: BrowserTab) {
        closeOverlay(back = true)
        show(t)
    }

    private fun tabCard(t: BrowserTab): View = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        val chosen = t === BrowserTabs.current
        background = k.ripple(k.round(k.surface, 16f, if (chosen) k.accent else k.line), k.round(-1, 16f))
        setPadding(k.dp(2), k.dp(2), k.dp(2), k.dp(2))
        clipToOutline = true
        setOnClickListener { pickTab(t) }
        val head = LinearLayout(context).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL; setPaddingRelative(k.dp(10), 0, 0, 0) }
        head.addView(k.label(t.title.ifBlank { Browser.host(t.url) ?: tr("New tab") }, 13f).apply { setSingleLine(); ellipsize = android.text.TextUtils.TruncateAt.END }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        head.addView(k.iconButton(Glyph.Kind.CLOSE, tr("Close tab")) { closeTab(t); closeOverlay(); tabSwitcher(t.private) })
        addView(head, k.matchWrap())
        // The page as it was last seen; until there is a picture of it, its site's globe and
        // name (never an empty box).
        val b = t.thumb ?: if (t === BrowserTabs.current) snapshot(t) else null
        val host = Browser.host(t.url)
        if (b != null) {
            addView(ImageView(context).apply {
                scaleType = ImageView.ScaleType.CENTER_CROP
                setImageBitmap(b)
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, k.dp(140)))
        } else {
            addView(LinearLayout(context).apply {
                orientation = LinearLayout.VERTICAL
                gravity = Gravity.CENTER
                setBackgroundColor(k.grid)
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
                addView(ImageView(context).apply { setImageDrawable(Glyph(if (t.private) Glyph.Kind.PRIVATE else Glyph.Kind.GLOBE, k.muted, k.dp(40))) })
                addView(k.label(host ?: tr("New tab"), 13f, k.muted).apply { gravity = Gravity.CENTER; setSingleLine(); ellipsize = android.text.TextUtils.TruncateAt.END; setPadding(k.dp(8), k.dp(8), k.dp(8), 0); textDirection = View.TEXT_DIRECTION_LTR })
            }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, k.dp(140)))
        }
        // Its address under it.
        addView(k.label(t.url.removePrefix("https://").removePrefix("http://").ifBlank { tr("New tab") }, 12f, k.muted).apply {
            setSingleLine(); ellipsize = android.text.TextUtils.TruncateAt.END
            setPaddingRelative(k.dp(10), k.dp(6), k.dp(10), k.dp(8))
            textDirection = View.TEXT_DIRECTION_LTR
        }, k.matchWrap())
        contentDescription = t.title.ifBlank { host ?: "" }
    }

    private fun tabRow(t: BrowserTab): View = k.row(
        if (t.private) Glyph.Kind.PRIVATE else Glyph.Kind.TABS,
        t.title.ifBlank { Browser.host(t.url) ?: tr("New tab") },
        t.url.ifBlank { null },
        k.iconButton(Glyph.Kind.CLOSE, tr("Close tab")) { closeTab(t); closeOverlay(); tabSwitcher(t.private) },
    ) { pickTab(t) }.apply {
        if (t === BrowserTabs.current) background = k.ripple(k.round(k.grid, 12f))
    }

    private fun historyPage(push: Boolean = false) {
        val body = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val list = Browser.History.list()
        if (list.isEmpty()) {
            body.addView(k.label(tr("No pages yet"), 16f, k.muted).apply { gravity = Gravity.CENTER; setPadding(0, k.dp(64), 0, 0) }, k.matchWrap())
        }
        for (e in list.take(300)) {
            body.addView(k.row(Glyph.Kind.HISTORY, e.title.ifBlank { e.url }, DateUtils.getRelativeTimeSpanString(e.at).toString() + "  " + (Browser.host(e.url) ?: "")) {
                closeOverlay(back = true)
                val t = BrowserTabs.current
                if (t == null || t.private) show(openTab(e.url, false, null)) else load(t, e.url)
            }, k.matchWrap())
        }
        overlay(page(tr("History"), listOf(k.iconButton(Glyph.Kind.CLOSE, tr("Clear history")) { Browser.History.clear() }), body), "history", push)
    }

    @SuppressLint("UseSwitchCompatOrMaterialCode")
    private fun settingsPage(push: Boolean = false) {
        val body = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(0, k.dp(8), 0, k.dp(24)) }
        fun header(s: String) = body.addView(k.label(s, 14f, k.accentText, bold = true).apply { setPaddingRelative(k.dp(16), k.dp(24), k.dp(16), k.dp(8)) }, k.matchWrap())
        // The app's own switch (phonekit's look).
        val sw = k.switchView(Browser.adBlock)
        body.addView(k.row(Glyph.Kind.SHIELD, tr("Block ads and trackers"), tr("With the EasyList and EasyPrivacy lists. Each site's shield turns it off for that site."), sw) {
            Browser.set("adblock", if (Browser.adBlock) "0" else "1")
        }, k.matchWrap())
        val updated = Browser.get("listsUpdated")?.toLongOrNull()
        val rules = Browser.get("listRules")
        val listsLine = when {
            // Nothing is blocked until a list has loaded: said first, whatever else is going on.
            !Browser.Lists.ready -> tr("Ad blocking starts once its lists have downloaded.") + when {
                Browser.Lists.updating -> " " + tr("Updating…")
                Browser.Lists.failed -> " " + tr("The block lists couldn't be downloaded. They are tried again later.")
                else -> ""
            }
            Browser.Lists.updating -> tr("Updating…")
            updated != null -> tr("Updated {when}, {n} rules", "when" to DateUtils.getRelativeTimeSpanString(updated * 1000), "n" to (rules ?: "0"))
            else -> tr("Not downloaded yet")
        }
        val now = if (Browser.Lists.updating) null else pillButton(tr("Update now"), k.grid, k.text) { Browser.Lists.update(force = true) }
        body.addView(k.row(Glyph.Kind.RELOAD, tr("Update block lists"), listsLine, now) { Browser.Lists.update(force = true) }, k.matchWrap())
        header(tr("Search engine"))
        for (e in Browser.engines) {
            val on = e.id == Browser.engine.id
            body.addView(k.row(null, e.name, null, if (on) checkView() else null) {
                Browser.set("search", e.id)
            }.apply { if (on) contentDescription = "${e.name} ✓" }, k.matchWrap())
        }
        header(tr("Home page"))
        val custom = Browser.get("home").orEmpty()
        body.addView(k.row(null, tr("The search engine's page"), Browser.engine.home, if (custom.isEmpty()) checkView() else null) { Browser.set("home", "") }, k.matchWrap())
        body.addView(k.row(null, tr("An address"), custom.ifEmpty { null }, if (custom.isNotEmpty()) checkView() else null) { homeDialog(custom) }, k.matchWrap())
        header(tr("History"))
        body.addView(k.row(Glyph.Kind.HISTORY, tr("Clear history"), null) {
            Browser.History.clear()
            snackbar(tr("Cleared"), null, null)
        }, k.matchWrap())
        body.addView(k.row(Glyph.Kind.CLOSE, tr("Clear cookies and site data"), tr("Signs you out of sites, and forgets the history and the open tabs' pages.")) {
            confirmClear()
        }, k.matchWrap())
        body.addView(k.label(tr("The block lists are EasyList and EasyPrivacy (easylist.to), downloaded by the app; the blocker is Brave's adblock-rust (MPL-2.0)."), 12f, k.muted).apply {
            setPaddingRelative(k.dp(16), k.dp(24), k.dp(16), 0)
        }, k.matchWrap())
        overlay(page(tr("Browser settings"), emptyList(), body), "settings", push)
    }

    /** The chosen one's tick (the app's own, Ico::Check), in the accent. */
    private fun checkMark() = Glyph(Glyph.Kind.CHECK, k.accent, k.dp(24))

    private fun checkView() = ImageView(this).apply { setImageDrawable(checkMark()) }

    private fun homeDialog(current: String) {
        val field = EditText(this).apply {
            setText(current.ifEmpty { "https://" })
            setSingleLine()
            inputType = InputType.TYPE_TEXT_VARIATION_URI or InputType.TYPE_CLASS_TEXT
            setTextColor(k.text)
            textDirection = View.TEXT_DIRECTION_LTR
        }
        sheet { s ->
            s.addView(k.label(tr("Home page"), 22f).apply { setPaddingRelative(k.dp(24), k.dp(8), k.dp(24), k.dp(16)) })
            s.addView(field, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { setMargins(k.dp(24), 0, k.dp(24), k.dp(16)) })
            val buttons = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.END; setPaddingRelative(k.dp(24), 0, k.dp(24), k.dp(8)) }
            buttons.addView(pillButton(tr("Cancel"), k.grid, k.text) { s.tag.let { (it as? Dialog)?.dismiss() } })
            buttons.addView(pillButton(tr("OK"), k.accent, k.onAccent) {
                val v = field.text.toString().trim()
                val u = if (v.isEmpty() || v == "https://") "" else (address(v) ?: "")
                Browser.set("home", u)
                (s.tag as? Dialog)?.dismiss()
            }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginStart = k.dp(8) })
            s.addView(buttons, k.matchWrap())
        }
    }

    // ---- sheets: the menu, the shield, a link's, a download's ----

    /** A sheet rising from the bottom (28 dp corners, a handle), filled by `fill`. */
    private fun sheet(fill: (LinearLayout) -> Unit): Dialog {
        val d = Dialog(this)
        d.requestWindowFeature(android.view.Window.FEATURE_NO_TITLE)
        val body = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutDirection = root.layoutDirection
            background = GradientDrawable().apply {
                setColor(k.sheet)
                val r = k.dp(28).toFloat()
                cornerRadii = floatArrayOf(r, r, r, r, 0f, 0f, 0f, 0f)
            }
            setPadding(0, k.dp(8), 0, k.dp(16))
            tag = d
        }
        body.addView(View(this).apply { background = k.round(k.handle, 2f) }, LinearLayout.LayoutParams(k.dp(32), k.dp(4)).apply {
            gravity = Gravity.CENTER_HORIZONTAL; setMargins(0, k.dp(14), 0, k.dp(14))
        })
        fill(body)
        val scroll = ScrollView(this).apply { addView(body) }
        d.setContentView(scroll)
        d.window?.apply {
            setBackgroundDrawable(ColorDrawable(0))
            setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
            setGravity(Gravity.BOTTOM)
            setDimAmount(0.32f)
            addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
            WindowCompat.setDecorFitsSystemWindows(this, false)
        }
        ViewCompat.setOnApplyWindowInsetsListener(scroll) { v, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.navigationBars())
            body.setPadding(0, k.dp(8), 0, k.dp(16) + bars.bottom)
            insets
        }
        d.show()
        return d
    }

    private fun sheetRow(s: LinearLayout, glyph: Glyph.Kind, label: String, end: View? = null, action: () -> Unit) {
        s.addView(k.row(glyph, label, null, end) {
            (s.tag as? Dialog)?.dismiss()
            action()
        }, k.matchWrap())
    }

    private fun menuSheet() {
        val t = BrowserTabs.current
        val url = t?.url.orEmpty()
        val web = url.startsWith("http://") || url.startsWith("https://")
        sheet { s ->
            sheetRow(s, Glyph.Kind.ADD, tr("New tab")) { show(openTab(Browser.home, false, null)) }
            sheetRow(s, Glyph.Kind.PRIVATE, tr("New private tab")) { show(openTab("", true, null)); address.requestFocus() }
            sheetRow(s, Glyph.Kind.HOME, tr("Home")) { t?.let { load(it, Browser.home) } }
            if (web) {
                sheetRow(s, Glyph.Kind.SHARE, tr("Share")) { share(url, t?.title) }
                sheetRow(s, Glyph.Kind.FIND, tr("Find in page")) { openFind() }
                val sw = k.switchView(t?.desktop == true)
                sheetRow(s, Glyph.Kind.DESKTOP, tr("Desktop site"), sw) { t?.let { it.useDesktop(!it.desktop) } }
                sheetRow(s, Glyph.Kind.EXTERNAL, tr("Open in another app")) { openElsewhere(url) }
                sheetRow(s, Glyph.Kind.COPY, tr("Copy address")) { copy(url) }
                // MDM's Add link for the page's address, never where this edition doesn't download.
                if (offered(url)) sheetRow(s, Glyph.Kind.MDM, tr("Add to MDM")) {
                    BrowserNative.nativeAddLink(url)
                    toMdm()
                }
            }
            sheetRow(s, Glyph.Kind.HISTORY, tr("History")) { historyPage(push = true) }
            // MDM's Downloads: its bottom bar's first page (no second way in the menu, N10).
            sheetRow(s, Glyph.Kind.SETTINGS, tr("Settings")) { settingsPage(push = true) }
        }
    }

    private fun shieldSheet() {
        val t = BrowserTabs.current ?: return
        val host = Browser.host(t.url) ?: return
        sheet { s ->
            s.addView(k.label(host, 22f).apply { setPaddingRelative(k.dp(24), 0, k.dp(24), k.dp(8)); textDirection = View.TEXT_DIRECTION_LTR })
            when {
                !Browser.adBlock -> s.addView(k.label(tr("Ad blocking is off in Settings."), 14f, k.muted).apply { setPaddingRelative(k.dp(24), 0, k.dp(24), k.dp(8)) })
                !Browser.Lists.ready -> {
                    // Blocking waits for its lists: said plainly, with Update now.
                    val why = if (Browser.Lists.updating) tr("Updating…") else if (Browser.Lists.failed) tr("The block lists couldn't be downloaded. They are tried again later.") else null
                    // Red only for a failure; updating is news, in the secondary colour.
                    s.addView(k.label(tr("Ad blocking starts once its lists have downloaded.") + (why?.let { " $it" } ?: ""), 14f, if (Browser.Lists.failed && !Browser.Lists.updating) k.warn else k.muted).apply { setPaddingRelative(k.dp(24), 0, k.dp(24), k.dp(8)) })
                    if (!Browser.Lists.updating) sheetRow(s, Glyph.Kind.RELOAD, tr("Update now")) { Browser.Lists.update(force = true) }
                }
            }
            val up = Browser.shieldUp(host)
            val sw = k.switchView(up && Browser.adBlock, Browser.adBlock)
            s.addView(k.row(if (up) Glyph.Kind.SHIELD else Glyph.Kind.SHIELD_OFF, tr("Block ads and trackers on this site"), null, sw) {
                if (!Browser.adBlock) { (s.tag as? Dialog)?.dismiss(); settingsPage(push = true); return@row }
                Browser.setShield(host, !up)
                (s.tag as? Dialog)?.dismiss()
                t.web?.reload()
            }, k.matchWrap())
            // No count before the lists are there: it would read as nothing to block.
            val blockedLine = if (Browser.adBlock && !Browser.Lists.ready) tr("Lists not downloaded yet") else tr("Ads and trackers blocked: {ads}", "ads" to t.blocked.get())
            s.addView(k.label(blockedLine, 16f).apply { setPaddingRelative(k.dp(24), k.dp(8), k.dp(24), 0) })
            s.addView(k.label(tr("Requests on this page: {n}", "n" to t.requests.get()), 14f, k.muted).apply { setPaddingRelative(k.dp(24), k.dp(4), k.dp(24), 0) })
        }
    }

    /**
     * The lock tapped: the page's connection in a sheet, as browsers have it. Whether it is
     * secure (and why not), then the site's certificate as WebView checked it (its
     * `SslCertificate`, or the one of the error that stopped the page): who it was issued to and
     * by, its dates, its SHA-256 fingerprint; then what WebView doesn't tell, read from the site
     * in a check of the app's own (BrowserCerts.probe): the connection's protocol and the whole
     * chain, a tap away.
     */
    private fun securityInfo() {
        val t = BrowserTabs.current ?: return
        val https = t.url.startsWith("https://")
        val plain = t.url.startsWith("http://")
        // A new tab's empty page, a search not yet made: no site to tell about.
        if (!https && !plain && !t.certError) return
        val uri = Uri.parse(t.url)
        val host = uri.host ?: return
        val error = t.sslError
        val cert = error?.certificate ?: t.web?.certificate?.takeIf { https }
        sheet { s ->
            s.addView(k.label(host, 22f).apply {
                setPaddingRelative(k.dp(24), 0, k.dp(24), k.dp(8))
                textDirection = View.TEXT_DIRECTION_LTR
            }, k.matchWrap())
            val (glyph, ink, line, why) = when {
                t.certError -> Status(Glyph.Kind.WARN, k.warn, tr("This site's certificate isn't valid. The page wasn't loaded."), certProblem(error))
                https -> Status(Glyph.Kind.LOCK, k.text, tr("Connection is secure"), tr("What you send and see here is encrypted on its way to and from this site."))
                else -> Status(Glyph.Kind.UNLOCKED, k.warn, tr("Connection is not secure"), tr("What you send and see here can be read or changed on its way: don't type a password or a card number on this site."))
            }
            s.addView(LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                setPaddingRelative(k.dp(24), k.dp(8), k.dp(24), k.dp(8))
                addView(ImageView(context).apply {
                    setImageDrawable(Glyph(glyph, ink, k.dp(24)))
                    importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
                }, LinearLayout.LayoutParams(k.dp(24), k.dp(24)).apply { marginEnd = k.dp(16) })
                val texts = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
                texts.addView(k.label(line, 16f, ink, bold = true))
                texts.addView(k.label(why, 14f, k.muted).apply { setPadding(0, k.dp(2), 0, 0) })
                addView(texts, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            }, k.matchWrap())
            if (cert == null) return@sheet
            val c = BrowserCerts.of(cert)
            certHeader(s, tr("Certificate"))
            certFields(s, c)
            if (!https || t.certError) return@sheet
            // The connection and the chain: the site asked again, each line filled once it answers.
            val protocol = certField(s, tr("Connection"), tr("Checking…"))
            val chain = k.row(Glyph.Kind.LIST, tr("Certificate chain"), tr("Checking…"), null, null)
            chain.alpha = 0.38f
            s.addView(chain, k.matchWrap())
            BrowserCerts.probe(host, if (uri.port > 0) uri.port else 443) { probe ->
                runOnUiThread {
                    if ((s.tag as? Dialog)?.isShowing != true) return@runOnUiThread
                    protocol.text = probe?.let { "${it.protocol} · ${it.cipher}" } ?: tr("Unknown")
                    val summary = (chain.getChildAt(chain.childCount - 1) as? LinearLayout)?.getChildAt(1) as? TextView
                    if (probe == null || probe.chain.isEmpty()) {
                        summary?.text = tr("The chain couldn't be read.")
                        return@runOnUiThread
                    }
                    summary?.text = tr("Certificates: {n}", "n" to probe.chain.size)
                    chain.alpha = 1f
                    chain.background = k.ripple(null)
                    chain.setOnClickListener {
                        (s.tag as? Dialog)?.dismiss()
                        chainPage(host, probe, c.sha256)
                    }
                }
            }
        }
    }

    private data class Status(val glyph: Glyph.Kind, val ink: Int, val line: String, val why: String)

    /** What is wrong with the certificate that stopped the page, plainly. */
    private fun certProblem(error: android.net.http.SslError?): String = when (error?.primaryError) {
        // WebView says only "a date": the certificate's own dates say which.
        android.net.http.SslError.SSL_DATE_INVALID -> {
            val now = java.util.Date()
            val c = error.certificate
            when {
                c?.validNotAfterDate?.before(now) == true -> tr("The certificate has expired.")
                c?.validNotBeforeDate?.after(now) == true -> tr("The certificate isn't valid yet.")
                else -> tr("The certificate's dates aren't valid.")
            }
        }
        android.net.http.SslError.SSL_EXPIRED -> tr("The certificate has expired.")
        android.net.http.SslError.SSL_NOTYETVALID -> tr("The certificate isn't valid yet.")
        android.net.http.SslError.SSL_IDMISMATCH -> tr("The certificate is for another site.")
        android.net.http.SslError.SSL_UNTRUSTED -> tr("The certificate isn't from an authority this phone trusts.")
        else -> tr("The certificate isn't valid.")
    }

    private fun certHeader(s: LinearLayout, title: String) =
        s.addView(k.label(title, 14f, k.accentText, bold = true).apply { setPaddingRelative(k.dp(24), k.dp(16), k.dp(24), k.dp(4)) }, k.matchWrap())

    /** A certificate's fields, each its label over its value. */
    private fun certFields(s: LinearLayout, c: BrowserCerts.Cert) {
        val dates = java.text.DateFormat.getDateInstance(java.text.DateFormat.LONG, Browser.locale)
        certField(s, tr("Issued to"), c.subject.ifEmpty { tr("Unknown") })
        certField(s, tr("Issued by"), c.issuer.ifEmpty { tr("Unknown") })
        certField(s, tr("Valid from"), c.from?.let { dates.format(it) } ?: tr("Unknown"))
        certField(s, tr("Valid until"), c.until?.let { dates.format(it) } ?: tr("Unknown"))
        // Its 32 bytes in four lines of eight, never broken inside a byte.
        val sha = c.sha256?.split(':')?.chunked(8)?.joinToString("\n") { it.joinToString(":") }
        certField(s, tr("SHA-256 fingerprint"), sha ?: tr("Unknown"), mono = true)
    }

    /** `label` over `value` (an address, a name, a fingerprint: left to right, selectable); the value's view. */
    private fun certField(s: LinearLayout, label: String, value: String, mono: Boolean = false): TextView {
        val v = k.label(value, if (mono) 13f else 16f).apply {
            textDirection = View.TEXT_DIRECTION_LTR
            setTextIsSelectable(true)
            if (mono) typeface = android.graphics.Typeface.MONOSPACE
        }
        s.addView(LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPaddingRelative(k.dp(24), k.dp(8), k.dp(24), k.dp(8))
            contentDescription = "$label: $value"
            addView(k.label(label, 14f, k.muted))
            addView(v)
        }, k.matchWrap())
        return v
    }

    /** The site's certificate chain, the site's own first, each with its fields. */
    private fun chainPage(host: String, probe: BrowserCerts.Probe, pageSha256: String?) {
        val body = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(0, k.dp(8), 0, k.dp(24)) }
        body.addView(k.label(tr("As {host} sent it just now, the site's own certificate first.", "host" to host), 14f, k.muted).apply {
            setPaddingRelative(k.dp(24), k.dp(8), k.dp(24), k.dp(8))
        }, k.matchWrap())
        certField(body, tr("Connection"), "${probe.protocol} · ${probe.cipher}")
        // Sites with several certificates may answer a check with another than the page's.
        if (pageSha256 != null && probe.chain.firstOrNull()?.sha256 != pageSha256) {
            body.addView(k.label(tr("The site answered this check with another certificate than the page's: sites with several certificates do."), 14f, k.muted).apply {
                setPaddingRelative(k.dp(24), 0, k.dp(24), k.dp(8))
            }, k.matchWrap())
        }
        probe.chain.forEachIndexed { i, c ->
            certHeader(body, "${i + 1}. ${c.subject.ifEmpty { tr("Unknown") }}")
            certFields(body, c)
        }
        overlay(page(tr("Certificate chain"), emptyList(), body), "chain")
    }

    override fun linkMenu(tab: BrowserTab, link: String?, image: String?) {
        val target = link ?: image ?: return
        sheet { s ->
            s.addView(k.label(target, 14f, k.muted).apply { maxLines = 2; ellipsize = android.text.TextUtils.TruncateAt.END; setPaddingRelative(k.dp(24), 0, k.dp(24), k.dp(8)); textDirection = View.TEXT_DIRECTION_LTR })
            if (link != null) {
                sheetRow(s, Glyph.Kind.ADD, tr("Open in new tab")) { openTab(link, tab.private, tab); show(BrowserTabs.current!!) }
                sheetRow(s, Glyph.Kind.PRIVATE, tr("Open in private tab")) { show(openTab(link, true, null)) }
                sheetRow(s, Glyph.Kind.COPY, tr("Copy link")) { copy(link) }
                sheetRow(s, Glyph.Kind.SHARE, tr("Share link")) { share(link, null) }
                if (offered(link) && offered(tab.url)) sheetRow(s, Glyph.Kind.DOWNLOAD, tr("Download link")) {
                    download(tab, link, tab.userAgent(), null, null, -1)
                }
            }
            if (image != null && (image.startsWith("http://") || image.startsWith("https://")) && offered(tab.url)) {
                sheetRow(s, Glyph.Kind.DOWNLOAD, tr("Download image")) { download(tab, image, tab.userAgent(), null, null, -1) }
            }
        }
    }

    /**
     * A download the page started (or a link or an image chosen): to MDM's own Add a link
     * sheet (its name, size in the app's units, Save to, Start download / Download later), as
     * a link added in the app is, with the page's cookies and agent; MDM comes to the front.
     */
    override fun download(tab: BrowserTab, url: String, userAgent: String?, disposition: String?, mime: String?, length: Long) {
        val why = BrowserNative.nativeRefused(url) ?: BrowserNative.nativeRefused(tab.url)
        if (why != null) {
            snackbar(why, null, null)
            return
        }
        val name = BrowserTab.fileName(url, disposition, mime)
        val json = JSONObject()
            .put("url", url)
            .put("name", name)
            .put("mime", mime ?: JSONObject.NULL)
            .put("size", length)
            .put("page", tab.url)
            .put("cookies", tab.cookies(url) ?: JSONObject.NULL)
            .put("user_agent", userAgent ?: tab.userAgent())
            .put("private", tab.private)
            .put("ask", true)
        val err = BrowserNative.nativeDownload(json.toString())
        if (err != null) snackbar(err, null, null) else toMdm()
    }

    /**
     * Video found: a page that plays a video file itself (an mp4, a webm... its address seen
     * as the page loaded it) offers that file first, downloaded by MDM's engine at once (no
     * helper to install); then, or alone on a site's page, Download video's qualities and
     * formats (yt-dlp): of the stream the page plays (HLS, DASH) when it played one, as a
     * stream's address typed in Add a link is (#2479), else of the page.
     *
     * No "Subtitles only" here (#2731), unlike the desktop browsers' video button: this sheet
     * comes before any look-up, so it can't know whether the video has subtitles. Download
     * video's own Subtitles only (the shared window, crates/app/src/videodlg.rs) is one tap
     * there once the page is looked up: it picks a language by itself.
     */
    private fun video() {
        val t = BrowserTabs.current ?: return
        val files = t.media.filter { directFile(it) && offered(it) }.sorted().take(3)
        if (files.isEmpty()) {
            videoPage(t)
            return
        }
        sheet { s ->
            s.addView(k.label(tr("Video found"), 22f).apply { setPaddingRelative(k.dp(24), 0, k.dp(24), k.dp(8)) })
            for (url in files) {
                val name = BrowserTab.fileName(url, null, null)
                s.addView(k.row(Glyph.Kind.DOWNLOAD, tr("Download this file"), name, null) {
                    (s.tag as? Dialog)?.dismiss()
                    downloadNow(t, url, name)
                }, k.matchWrap())
            }
            s.addView(k.row(Glyph.Kind.VIDEO, tr("More qualities and formats"), null, null) {
                (s.tag as? Dialog)?.dismiss()
                videoPage(t)
            }, k.matchWrap())
        }
    }

    /** A video file's own address (not a stream's playlist: HLS, DASH), which MDM's engine downloads. */
    private fun directFile(url: String): Boolean {
        if (!url.startsWith("http://") && !url.startsWith("https://")) return false
        val path = Uri.parse(url).path?.lowercase() ?: return false
        return listOf(".mp4", ".webm", ".mov", ".m4v", ".mkv").any { path.endsWith(it) }
    }

    /** `url` handed to MDM's engine at once (the page's cookies and agent with it), then a snackbar. */
    private fun downloadNow(tab: BrowserTab, url: String, name: String) {
        val json = JSONObject()
            .put("url", url)
            .put("name", name)
            .put("mime", JSONObject.NULL)
            .put("size", -1L)
            .put("page", tab.url)
            .put("cookies", tab.cookies(url) ?: JSONObject.NULL)
            .put("user_agent", tab.userAgent())
            .put("private", tab.private)
        val err = BrowserNative.nativeDownload(json.toString())
        if (err != null) snackbar(err, null, null) else snackbar(tr("Downloading {name}", "name" to name), tr("View")) { toApp("downloads") }
    }

    /**
     * The page's video to MDM's Download video window (its qualities), MDM in front: the first
     * stream the page asked for (a player asks for the master playlist first), else the page.
     */
    private fun videoPage(t: BrowserTab) {
        val stream = t.streams.firstOrNull { offered(it) }
        val json = JSONObject()
            .put("page", t.url)
            .put("stream", stream ?: JSONObject.NULL)
            .put("title", t.title)
            .put("cookies", t.cookies(stream ?: t.url) ?: JSONObject.NULL)
            .put("user_agent", t.userAgent())
            .put("private", t.private)
        val err = BrowserNative.nativeVideo(json.toString())
        if (err != null) snackbar(err, null, null) else toMdm()
    }

    /**
     * A page's Click'n'Load: its links to MDM, which asks about the site and shows them in Link
     * grabber. Only from the page being looked at: one in another tab, or behind MDM's own
     * screen, can't bring anything up.
     */
    override fun clickNLoad(tab: BrowserTab, path: String, body: String, origin: String): String {
        if (tab !== BrowserTabs.current || !lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.RESUMED)) {
            return "failed: not in front"
        }
        val next = JSONObject(BrowserNative.nativeClickNLoad(path, body, origin, if (tab.private) 1 else 0))
        if (next.optBoolean("show")) {
            toMdm()
        } else if (!next.isNull("say")) {
            val offer = next.optBoolean("offer")
            snackbar(next.getString("say"), if (offer) tr("Show") else null) {
                BrowserNative.nativeClickNLoadShown()
                toMdm()
            }
        }
        return next.optString("reply")
    }

    /**
     * MDM's own screen in front (its downloads, or the window just opened for the browser:
     * Download video, Add link), coming in as `motion` says: forward (a push) unless it is
     * another of the app's sections.
     */
    private fun toMdm(motion: Motion = Motion.PUSH) {
        saveTabs()
        if (isTaskRoot) {
            // Nothing under the browser (it came first in its task): MDM's screen starts.
            startActivity(
                Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT),
                motion.options(this, Browser.rtl),
            )
        } else {
            // MDM's screen is under the browser: the browser goes, and it shows as `motion` says.
            motion.reveal(this, Browser.rtl)
        }
    }

    private fun snackbar(text: String, action: String?, onAction: (() -> Unit)?) {
        snack.removeAllViews()
        val ink = if (k.dark) 0xFF1A1A1A.toInt() else 0xFFF2F2F2.toInt()
        snack.addView(k.label(text, 14f, ink).apply { maxLines = 3 }, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply { setMargins(0, k.dp(8), 0, k.dp(8)) })
        if (action != null && onAction != null) {
            snack.addView(TextView(this).apply {
                this.text = action
                setTextColor(if (k.dark) 0xFF0067C0.toInt() else 0xFF60CDFF.toInt())
                setTypeface(typeface, android.graphics.Typeface.BOLD)
                setPadding(k.dp(12), k.dp(12), k.dp(12), k.dp(12))
                minHeight = k.dp(48)
                gravity = Gravity.CENTER
                background = k.ripple(null)
                setOnClickListener { snack.visibility = View.GONE; onAction() }
            })
        }
        snack.visibility = View.VISIBLE
        snack.removeCallbacks(hideSnack)
        snack.postDelayed(hideSnack, if (action != null) 6000 else 4000)
    }

    private val hideSnack = Runnable { snack.visibility = View.GONE }

    // ---- find in page ----

    private fun openFind() {
        findBar.visibility = View.VISIBLE
        findField.setText("")
        findField.requestFocus()
        getSystemService(InputMethodManager::class.java)?.showSoftInput(findField, 0)
        BrowserTabs.current?.web?.setFindListener { active, count, done ->
            if (done) findCount.text = if (count == 0) tr("No matches") else tr("{i} of {n}", "i" to active + 1, "n" to count)
        }
    }

    private fun closeFind() {
        findBar.visibility = View.GONE
        BrowserTabs.current?.web?.clearMatches()
        getSystemService(InputMethodManager::class.java)?.hideSoftInputFromWindow(findField.windowToken, 0)
    }

    // ---- what goes outside ----

    private fun share(url: String, title: String?) {
        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, url)
        if (title != null) send.putExtra(Intent.EXTRA_SUBJECT, title)
        startActivity(Intent.createChooser(send, null))
    }

    private fun copy(text: String) {
        getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText(text, text))
        if (android.os.Build.VERSION.SDK_INT < 33) snackbar(tr("Copied"), null, null)
    }

    /** The page in another app (another browser), MDM left out of the choice. */
    private fun openElsewhere(url: String) {
        val view = Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE)
        val chooser = Intent.createChooser(view, null)
        chooser.putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, arrayOf(ComponentName(this, MainActivity::class.java)))
        try {
            startActivity(chooser)
        } catch (e: ActivityNotFoundException) {
            Log.w(Browser.TAG, "no other app opens it")
        }
    }

    /**
     * A page's link to another app (intent:, mailto:, tel:, market:…), never into MDM itself: a
     * web address one of MDM's own entries would take opens in `tab` ([OwnLinks]); false when
     * no app took it (the tab then goes to an intent: link's web fallback).
     */
    override fun openOutside(tab: BrowserTab, url: String): Boolean {
        try {
            val i = if (url.startsWith("intent:")) Intent.parseUri(url, Intent.URI_INTENT_SCHEME) else Intent(Intent.ACTION_VIEW, Uri.parse(url))
            i.addCategory(Intent.CATEGORY_BROWSABLE)
            i.component = null
            i.selector = null
            val resolvers = packageManager.queryIntentActivities(i, PackageManager.MATCH_DEFAULT_ONLY).map { it.activityInfo.packageName }
            val address = i.data
            if (address != null && OwnLinks.inTab(i.action, address.scheme, resolvers, packageName)) {
                Log.i(Browser.TAG, "a link to an app MDM itself would take: opened in the tab")
                load(tab, address.toString())
                return true
            }
            startActivity(i)
            return true
        } catch (e: ActivityNotFoundException) {
            return false
        } catch (e: Exception) {
            Log.w(Browser.TAG, "a link to another app", e)
            return false
        }
    }

    override fun fullScreen(view: View?, done: WebChromeClient.CustomViewCallback?) {
        val c = WindowInsetsControllerCompat(window, window.decorView)
        if (view != null) {
            fullView = view
            fullDone = done
            root.addView(view, k.frameMatch())
            root.setPadding(0, 0, 0, 0)
            c.hide(WindowInsetsCompat.Type.systemBars())
            c.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        } else {
            fullView?.let { root.removeView(it) }
            fullView = null
            fullDone?.onCustomViewHidden()
            fullDone = null
            c.show(WindowInsetsCompat.Type.systemBars())
            ViewCompat.requestApplyInsets(root)
        }
    }

    override fun pickFiles(callback: ValueCallback<Array<Uri>>, params: WebChromeClient.FileChooserParams): Boolean {
        fileCallback?.onReceiveValue(null)
        fileCallback = callback
        return try {
            files.launch(params.createIntent())
            true
        } catch (e: ActivityNotFoundException) {
            fileCallback = null
            false
        }
    }

    // ---- the tabs kept for the next start ----

    private fun saveTabs() {
        getSharedPreferences("browser", MODE_PRIVATE).edit().putString("tabs", BrowserTabs.saved()).apply()
    }

    private fun restoreTabs() {
        val saved = getSharedPreferences("browser", MODE_PRIVATE).getString("tabs", null) ?: return
        try {
            val a = JSONArray(saved)
            var current: BrowserTab? = null
            for (i in 0 until a.length()) {
                val o = a.getJSONObject(i)
                val t = BrowserTab(false, o.getString("u"), o.optString("t"))
                BrowserTabs.add(t, null)
                if (o.optBoolean("c")) current = t
            }
            (current ?: BrowserTabs.all().lastOrNull())?.let { BrowserTabs.select(it) }
        } catch (e: Exception) {
            Log.w(Browser.TAG, "the saved tabs", e)
        }
    }

    companion object {
        /** `text` as an address when it reads as one (a scheme, a host with a dot, an IP and port), else null. */
        fun address(text: String): String? {
            val t = text.trim()
            if (t.contains(' ')) return null
            val lower = t.lowercase()
            if (lower.startsWith("http://") || lower.startsWith("https://")) return t
            if (lower.startsWith("about:")) return t
            val host = lower.substringBefore('/').substringBefore('?')
            val local = host.startsWith("localhost") || Regex("^\\d{1,3}(\\.\\d{1,3}){3}(:\\d+)?$").matches(host)
            if (local) return "http://$t"
            if (Regex("^[a-z0-9-]+(\\.[a-z0-9-]+)+(:\\d+)?$").matches(host) && !host.endsWith(".")) return "https://$t"
            return null
        }
    }
}
