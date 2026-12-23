package com.misterdownloadmanager.android

import com.misterdownloadmanager.android.WebViewGate.State
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The browser's pages wait for WebView's start instead of making it on the main thread in the
 * browser screen's onCreate (#3532, #3266): what waits runs once, after the start, in order.
 */
class WebViewGateTest {
    /** WebView's start as the gate asks for it: each call (`uiTasks`) and its `done`, answered by the test. */
    private class Starts {
        val asked = ArrayList<Pair<Boolean, () -> Unit>>()
        val gate = WebViewGate { uiTasks, done -> asked += uiTasks to done }
        fun answer(i: Int) = asked[i].second()
    }

    @Test
    fun `a page waits for the start, then is made once`() {
        val s = Starts()
        val made = ArrayList<String>()
        s.gate.whenReady { made += "first" }
        s.gate.whenReady { made += "second" }
        assertEquals("nothing made before WebView started", emptyList<String>(), made)
        assertEquals("one start asked for, with its main-thread part", listOf(true), s.asked.map { it.first })
        assertEquals(State.STARTING, s.gate.state)
        s.answer(0)
        assertTrue(s.gate.ready)
        assertEquals(listOf("first", "second"), made)
        // Answered twice (it isn't, but a second answer must not make the pages again).
        s.answer(0)
        assertEquals(listOf("first", "second"), made)
    }

    @Test
    fun `once started, a page is made at once and nothing starts again`() {
        val s = Starts()
        s.gate.whenReady {}
        s.answer(0)
        var made = false
        s.gate.whenReady { made = true }
        assertTrue(made)
        assertEquals(1, s.asked.size)
    }

    @Test
    fun `the app's own start asks only for the background part`() {
        val s = Starts()
        s.gate.prepare()
        s.gate.prepare()
        assertEquals("prepared once, background only", listOf(false), s.asked.map { it.first })
        s.answer(0)
        assertEquals(State.PREPARED, s.gate.state)
        assertFalse("the background part is no start: pages still wait", s.gate.ready)
        var made = false
        s.gate.whenReady { made = true }
        assertFalse(made)
        assertEquals(listOf(false, true), s.asked.map { it.first })
        s.answer(1)
        assertTrue(made)
    }

    @Test
    fun `the background part answering late doesn't undo the start`() {
        val s = Starts()
        s.gate.prepare()
        var made = false
        s.gate.whenReady { made = true }
        s.answer(1)
        assertTrue(made)
        s.answer(0)
        assertEquals(State.READY, s.gate.state)
        s.gate.prepare()
        assertEquals("prepare after the start asks for nothing", 2, s.asked.size)
    }
}
