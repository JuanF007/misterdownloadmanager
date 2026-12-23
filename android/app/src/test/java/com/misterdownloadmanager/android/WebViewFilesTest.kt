package com.misterdownloadmanager.android

import org.junit.Assert.assertEquals
import org.junit.Test

/** What is read ahead of WebView's start (#3532): what the start uses, and never for longer than it is let. */
class WebViewFilesTest {
    @Test
    fun `this process's library last, the other processor's never`() {
        val apk = listOf(
            "lib/arm64-v8a/libmonochrome_64.so", "AndroidManifest.xml", "lib/armeabi-v7a/libmonochrome.so", "classes.dex",
            "assets/resources.pak+com.google.android.webview+", "assets/stored-locales/my.pak", "resources.arsc", "res/drawable/icon_webview",
        )
        assertEquals(
            listOf("classes.dex", "assets/resources.pak+com.google.android.webview+", "resources.arsc", "lib/arm64-v8a/libmonochrome_64.so"),
            WebViewFiles.wanted(apk, "arm64-v8a"),
        )
    }

    @Test
    fun `read to its end, or until its time is up`() {
        val buffer = ByteArray(10)
        assertEquals(95L, WebViewFiles.drain(ByteArray(95).inputStream(), buffer) { true })
        var turns = 0
        assertEquals(30L, WebViewFiles.drain(ByteArray(95).inputStream(), buffer) { turns++ < 3 })
    }
}
