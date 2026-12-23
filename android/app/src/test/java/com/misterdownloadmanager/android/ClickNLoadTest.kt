package com.misterdownloadmanager.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What a page's Click'n'Load message is read as: any page can send the channel anything. */
class ClickNLoadTest {
    @Test
    fun aPostIsItsNumberPathAndForm() {
        val p = ClickNLoad.read("7 addcrypted2 crypted=a+b&jk=x y")!!
        assertEquals("7", p.id)
        assertEquals("addcrypted2", p.path)
        assertEquals("crypted=a+b&jk=x y", p.body)
        assertEquals("", ClickNLoad.read("1 add ")!!.body)
    }

    @Test
    fun anythingElseIsNotOne() {
        for (d in listOf("", " ", "add", "1 add", "x add urls=1", " add urls=1", "1234567890123 add u", "1 ${"a".repeat(40)} u", "-1 add u")) {
            assertNull(d, ClickNLoad.read(d))
        }
    }

    @Test
    fun aLongPostIsCutJustOverTheLimit() {
        val at = ClickNLoad.read("1 add " + "a".repeat(ClickNLoad.MAX_BODY))!!
        assertEquals(ClickNLoad.MAX_BODY, at.body.length)
        val over = ClickNLoad.read("1 add " + "a".repeat(ClickNLoad.MAX_BODY * 3))!!
        assertEquals(ClickNLoad.MAX_BODY + 1, over.body.length)
    }
}
