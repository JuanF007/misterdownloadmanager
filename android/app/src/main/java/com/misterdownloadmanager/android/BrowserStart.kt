package com.misterdownloadmanager.android

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewOutcomeReceiver
import androidx.webkit.WebViewStartUpConfig
import androidx.webkit.WebViewStartUpResult
import androidx.webkit.WebViewStartupException
import java.util.concurrent.Executor
import java.util.concurrent.Executors

/**
 * WebView's start in MDM's process, through androidx.webkit's own call for it
 * (`WebViewCompat.startUpWebView`), as [WebViewGate] decides it (its comment says why). A WebView
 * that can start in steps does its main-thread part in short tasks; an older one does it in one,
 * but only after the browser's screen has drawn, never inside its onCreate.
 */
object BrowserStart {
    private val main = Handler(Looper.getMainLooper())
    private lateinit var app: Context

    private val gate = WebViewGate { uiTasks, done -> startUp(uiTasks, done) }

    /** WebView has started in this process: a WebView made now costs no start. */
    val ready: Boolean get() = gate.ready

    /** The part of WebView's start that needs no main thread, in the background (the app has drawn). */
    fun prepare(context: Context) {
        init(context)
        gate.prepare()
    }

    /** `then` on the main thread once WebView has started (at once if it has). */
    fun whenReady(context: Context, then: () -> Unit) {
        init(context)
        gate.whenReady(then)
    }

    private fun init(context: Context) {
        if (!::app.isInitialized) app = context.applicationContext
    }

    /** A start asked for and not answered yet. */
    private class Asked(val uiTasks: Boolean, val done: () -> Unit) {
        val began = SystemClock.elapsedRealtime()
        var answered = false
    }

    private val asked = ArrayList<Asked>()

    /**
     * WebView's background work: one thread of low priority. A throw there (no WebView on the
     * phone, one being updated) answers every start still asked for, so nothing waits for good;
     * the pages are then made as before, and WebView says what's wrong there.
     */
    private val background: Executor by lazy {
        val pool = Executors.newSingleThreadExecutor { r ->
            Thread({
                android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_BACKGROUND)
                r.run()
            }, "mdm-webview-start").apply { isDaemon = true }
        }
        Executor { task ->
            pool.execute {
                try {
                    task.run()
                } catch (t: Throwable) {
                    Log.w(Browser.TAG, "webview start: failed in the background", t)
                    main.post { ArrayList(asked).forEach { answer(it, "failed") } }
                }
            }
        }
    }

    private fun startUp(uiTasks: Boolean, done: () -> Unit) {
        val a = Asked(uiTasks, done)
        asked += a
        // Before the start itself, on the same one background thread: the files it runs from, so
        // its main-thread part doesn't wait for the storage (WebViewFiles). At the usual
        // priority: a page waits for it.
        if (uiTasks) {
            background.execute {
                android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_DEFAULT)
                WebViewFiles.read(app)
            }
        }
        try {
            val config = WebViewStartUpConfig.Builder(background).setShouldRunUiThreadStartUpTasks(uiTasks).build()
            WebViewCompat.startUpWebView(
                app,
                config,
                object : WebViewOutcomeReceiver<WebViewStartUpResult, WebViewStartupException> {
                    override fun onResult(result: WebViewStartUpResult) = onMain { answer(a, "started", result) }

                    override fun onError(error: WebViewStartupException) = onMain {
                        Log.w(Browser.TAG, "webview start: failed", error)
                        answer(a, "failed")
                    }
                },
            )
        } catch (t: Throwable) {
            Log.w(Browser.TAG, "webview start: couldn't be asked for", t)
            answer(a, "failed")
        }
    }

    private fun onMain(what: () -> Unit) {
        if (Looper.myLooper() == Looper.getMainLooper()) what() else main.post(what)
    }

    private fun answer(a: Asked, how: String, result: WebViewStartUpResult? = null) {
        if (a.answered) return
        a.answered = true
        asked.remove(a)
        // The measure of its cost, in the log: how long it took, and (a WebView that starts in
        // steps) how long the main thread spent on it, in its longest step.
        val steps = result?.totalTimeInUiThreadMillis?.let { total ->
            ", main thread $total ms, longest step ${result.maxTimePerTaskInUiThreadMillis} ms"
        } ?: ""
        Log.i(
            Browser.TAG,
            "webview start (${if (a.uiTasks) "whole" else "background part"}): $how in " +
                "${SystemClock.elapsedRealtime() - a.began} ms$steps",
        )
        a.done()
    }
}
