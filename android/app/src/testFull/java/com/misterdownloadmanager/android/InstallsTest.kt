package com.misterdownloadmanager.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test

/** An update cancelled while its session is still being made is never put to the person. */
class InstallsTest {
    private val did = mutableListOf<String>()

    private inner class Fake(override val id: Int, private val writing: () -> Unit = {}) : Installs.Session {
        override fun write() {
            did += "write $id"
            writing()
        }

        override fun commit() {
            did += "commit $id"
        }

        override fun abandon() {
            did += "abandon $id"
        }
    }

    @Test
    fun `an install is written, committed and answered`() {
        val installs = Installs()
        val number = installs.begin()
        installs.hand(number) { Fake(7) }
        assertEquals(listOf("write 7", "commit 7"), did)
        installs.answered(7) { installs.say(it, "asked") }
        assertEquals("asked", installs.take())
        assertNull(installs.take())
    }

    @Test
    fun `cancelled before its session is made, it is abandoned and never committed`() {
        val installs = Installs()
        val number = installs.begin()
        installs.end()
        installs.hand(number) { Fake(7) }
        assertEquals(listOf("write 7", "abandon 7"), did)
    }

    @Test
    fun `cancelled while the file is written, it is abandoned and its answers are nobody's`() {
        val installs = Installs()
        installs.hand(installs.begin()) { Fake(7) { installs.end() } }
        assertEquals(listOf("write 7", "abandon 7"), did)
        installs.answered(7) { error("an old session's answer was taken") }
        assertNull(installs.take())
    }

    @Test
    fun `an old install's late failure says nothing of the next one`() {
        val installs = Installs()
        val old = installs.begin()
        val next = installs.begin()
        installs.say(old, "failed\t")
        assertNull(installs.take())
        installs.say(next, "asked")
        installs.say(old, "failed\t")
        assertEquals("asked", installs.take())
    }

    @Test
    fun `an answer after the cancel is nobody's`() {
        val installs = Installs()
        installs.hand(installs.begin()) { Fake(7) }
        installs.end()
        installs.answered(7) { error("an old session's answer was taken") }
        assertNull(installs.take())
    }

    @Test
    fun `a session that can't be written is abandoned`() {
        val installs = Installs()
        assertThrows(java.io.IOException::class.java) {
            installs.hand(installs.begin()) { Fake(7) { throw java.io.IOException("No space left") } }
        }
        assertEquals(listOf("write 7", "abandon 7"), did)
    }
}
