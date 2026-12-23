package com.misterdownloadmanager.android

/**
 * When this process may make a WebView: once WebView has started in it, never before.
 *
 * WebView's start (its library, then its browser engine) runs once per process, on the main
 * thread wherever the first WebView is made. Made in the browser screen's onCreate, it held that
 * screen's first frame and the main thread for seconds after a phone started (an Android 16
 * emulator: www.google.com over a black page, then "isn't responding", #3532, #3266). The start is
 * asked for here instead, out of the screen's way: [prepare] does the part that needs no main
 * thread (WebView's library loaded) once the app has drawn; [whenReady] runs the rest and then
 * what waits for it, on the main thread, after the screen that asked has drawn its own frame.
 *
 * Pure logic: `startUp(uiTasks, done)` starts WebView (only its background part when `uiTasks` is
 * false) and calls `done` on the main thread when it has finished, failed or not (a failed start is
 * WebView's to report when a page is made: the pages are made as before). Every call is on the
 * main thread.
 */
class WebViewGate(private val startUp: (uiTasks: Boolean, done: () -> Unit) -> Unit) {
    enum class State { IDLE, PREPARING, PREPARED, STARTING, READY }

    var state = State.IDLE
        private set

    private val waiting = ArrayList<() -> Unit>()

    val ready: Boolean get() = state == State.READY

    /** WebView's library loaded in the background, nothing on the main thread (the app's start). */
    fun prepare() {
        if (state != State.IDLE) return
        state = State.PREPARING
        startUp(false) {
            if (state == State.PREPARING) state = State.PREPARED
        }
    }

    /** `then` once WebView has started: now if it has, else after its start, which this asks for. */
    fun whenReady(then: () -> Unit) {
        if (state == State.READY) {
            then()
            return
        }
        waiting += then
        if (state == State.STARTING) return
        state = State.STARTING
        startUp(true) {
            state = State.READY
            val all = ArrayList(waiting)
            waiting.clear()
            all.forEach { it() }
        }
    }
}
