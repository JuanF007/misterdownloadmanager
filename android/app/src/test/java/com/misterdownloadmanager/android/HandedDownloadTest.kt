package com.misterdownloadmanager.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What tells a download another app hands over from a page's link, and what is read with it. */
class HandedDownloadTest {
    private val view = "android.intent.action.VIEW"
    private val send = "android.intent.action.SEND"
    private val file = "https://files.example/get?id=1"

    private fun read(
        action: String?,
        text: String?,
        typed: Boolean = false,
        extras: Map<String, String> = emptyMap(),
        headers: Map<String, Map<String, String>> = emptyMap(),
    ) = HandedDownload.read(
        action, text?.substringBefore(':', ""), typed, text, extras::get, { headers[it].orEmpty() },
    )

    @Test
    fun aPagesLinkIsNoDownload() {
        assertNull(read(view, file))
        // Android's and browsers' own extras on a page's link: still a page's.
        assertNull(read(view, file, extras = mapOf("android.intent.extra.REFERRER" to "https://a.example/", "title" to "A page")))
        assertNull(read(view, file, headers = mapOf("com.android.browser.headers" to mapOf("Referer" to "https://a.example/"))))
    }

    @Test
    fun anAddressWithItsTypeIsAFile() {
        assertEquals(HandedDownload.Found(file, false, null, null, null, null), read(view, file, typed = true))
        val found = read(view, file, typed = true, extras = mapOf("android.intent.extra.REFERRER" to "https://a.example/"))!!
        assertEquals("https://a.example/", found.referer)
    }

    /** As Kiwi and Vivaldi send one (their public source). */
    @Test
    fun anAddressWithAFileNameIsAFile() {
        val found = read(
            view, file,
            extras = mapOf(
                "android.intent.extra.TEXT" to file,
                "com.android.extra.filename" to "report.pdf",
                "title" to "report.pdf",
                "filename" to "report.pdf",
            ),
        )
        assertEquals(HandedDownload.Found(file, false, "report.pdf", null, null, null), found)
    }

    @Test
    fun otherAddressesAreNot() {
        for (a in listOf("ftp://f.example/a", "content://f.example/a", "file:///a", "javascript:a", "magnet:?xt=a", "", " ")) {
            assertNull(a, read(view, a, typed = true, extras = mapOf("filename" to "a")))
        }
        assertNull(read(view, null, typed = true))
        assertNull(read("android.intent.action.MAIN", file, typed = true))
        assertNull(read(null, file, typed = true))
    }

    @Test
    fun theHeadersAreReadWhereverTheyCome() {
        val sent = mapOf("cookie" to "sid=1", "USER-AGENT" to "Browser/1", "Referer" to "https://a.example/", "Range" to "bytes=1-")
        for (key in HandedDownload.HEADERS) {
            val found = read(view, file, typed = true, headers = mapOf(key to sent))
            assertEquals(key, HandedDownload.Found(file, false, null, "https://a.example/", "Browser/1", "sid=1"), found)
        }
        val own = mapOf("extra_cookies" to "sid=2", "extra_useragent" to "Browser/2", "extra_referer" to "https://b.example/", "extra_filename" to "b.zip")
        assertEquals(
            HandedDownload.Found(file, false, "b.zip", "https://b.example/", "Browser/2", "sid=2"),
            read(view, file, typed = true, extras = own, headers = mapOf("headers" to sent)),
        )
    }

    @Test
    fun aSharedTextIsADownloadOnlyWithSomethingBesideIt() {
        val text = "Look at this $file"
        assertNull(read(send, text))
        assertNull(read(send, text, extras = mapOf("android.intent.extra.REFERRER" to "https://a.example/")))
        assertEquals(
            HandedDownload.Found(text, true, null, null, null, "sid=1"),
            read(send, text, extras = mapOf("extra_cookies" to "sid=1")),
        )
    }

    /** Read whole and as they are: the app drops them (crates/app/src/android/handed.rs). */
    @Test
    fun longPartsAndLineBreaksReachTheAppsOwnCheck() {
        val long = "a".repeat(200_000)
        val found = read(view, file, typed = true, extras = mapOf("filename" to long, "extra_cookies" to "a=1\r\nX: 1"))!!
        assertEquals(long, found.name)
        assertEquals("a=1\r\nX: 1", found.cookies)
    }

    @Test
    fun anArrayOfHeadersIsNamesAndValuesInTurn() {
        assertEquals(mapOf("Cookie" to "a=1", "Referer" to "b"), HandedDownload.pairs(listOf("Cookie", "a=1", "Referer", "b")))
        assertEquals(mapOf("Cookie" to "a=1"), HandedDownload.pairs(listOf("Cookie", "a=1", "Referer")))
        assertEquals(emptyMap<String, String>(), HandedDownload.pairs(listOf(null, "a", "b", null)))
    }
}
