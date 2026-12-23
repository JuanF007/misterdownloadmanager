package com.misterdownloadmanager.android

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.Process
import android.os.SystemClock
import android.util.Log
import androidx.webkit.WebViewCompat
import java.io.File
import java.io.InputStream
import java.util.zip.ZipFile

/**
 * WebView's own files read into the phone's memory (its page cache) before WebView starts, off
 * the main thread. WebView's start runs its library on the main thread, and what isn't in memory
 * yet is read from storage there, a page at a time: the first time after the phone started, or
 * with other apps busy on its storage, that held the main thread for more than the 5 s after
 * which Android says the app isn't responding (#3532: the thread was waiting for the disk, 0.6 s
 * of its own work in 5). Read here first, in order, the start finds them in memory.
 */
object WebViewFiles {
    /** The longest the page waits for this: on a storage slower than that, WebView starts anyway. */
    const val LIMIT_MS = 4000L

    /**
     * The entries of a WebView APK its start uses, in the order to read them: its code and
     * resources (small), then this process's library. The other processor's library, which some
     * WebViews carry as well (100 MB), is left out.
     */
    fun wanted(entries: List<String>, abi: String): List<String> {
        val small = entries.filter { it.endsWith(".dex") || it == "resources.arsc" || it.startsWith("assets/resources.pak") || it.startsWith("assets/icudtl.dat") || it.startsWith("assets/snapshot_blob") }
        return small + entries.filter { it.startsWith("lib/$abi/") && it.endsWith(".so") }
    }

    /** All of `from` read, while `more` says so; the bytes read. */
    fun drain(from: InputStream, buffer: ByteArray, more: () -> Boolean): Long {
        var read = 0L
        while (more()) {
            val n = from.read(buffer)
            if (n < 0) break
            read += n
        }
        return read
    }

    /** Reads them, on the calling (background) thread; never throws: the start then reads what it needs itself. */
    fun read(context: Context) {
        val began = SystemClock.elapsedRealtime()
        val more = { SystemClock.elapsedRealtime() - began < LIMIT_MS }
        var bytes = 0L
        try {
            val name = WebViewCompat.getCurrentWebViewPackage(context)?.packageName ?: return
            val info = context.packageManager.getApplicationInfo(name, PackageManager.GET_SHARED_LIBRARY_FILES)
            val abi = (if (Process.is64Bit()) Build.SUPPORTED_64_BIT_ABIS else Build.SUPPORTED_32_BIT_ABIS).firstOrNull() ?: return
            val apks = (listOf(info.sourceDir) + info.splitSourceDirs.orEmpty() + info.sharedLibraryFiles.orEmpty()).distinct().filter { it.endsWith(".apk") }
            val buffer = ByteArray(1 shl 20)
            for (apk in apks) {
                ZipFile(apk).use { zip ->
                    for (e in wanted(zip.entries().asSequence().map { it.name }.toList(), abi)) {
                        zip.getInputStream(zip.getEntry(e)).use { bytes += drain(it, buffer, more) }
                    }
                }
            }
            // A WebView whose library was unpacked when it was installed.
            for (f in File(info.nativeLibraryDir ?: "").listFiles().orEmpty()) {
                if (f.name.endsWith(".so")) f.inputStream().use { bytes += drain(it, buffer, more) }
            }
        } catch (t: Throwable) {
            Log.w(Browser.TAG, "webview files: not read ahead", t)
        }
        Log.i(Browser.TAG, "webview files: ${bytes shr 20} MB read in ${SystemClock.elapsedRealtime() - began} ms")
    }
}
