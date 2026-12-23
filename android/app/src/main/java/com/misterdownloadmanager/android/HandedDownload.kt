package com.misterdownloadmanager.android

/**
 * A download another app hands MDM (#2173), told apart from a web page's link and a shared text,
 * and what may come with it: a browser that lets people pick a download app starts that app with
 * the file's address and, in extras, whatever it knows of the request. There is no standard for
 * those: the names below are Android's own, those browsers with public source send, and those
 * documented for the same use, so a browser that already hands downloads over needs nothing new
 * for MDM. docs/android.md lists them.
 *
 * Any app may send any of it. Nothing is checked here beyond telling what it is: the app checks
 * each part (crates/app/src/android/handed.rs) and asks before anything starts.
 *
 * Plain Kotlin (no Android class), so it can be checked on a computer's JVM.
 */
object HandedDownload {
    private const val VIEW = "android.intent.action.VIEW"
    private const val SEND = "android.intent.action.SEND"
    private val WEB = setOf("http", "https")

    /** The file's name (a text). */
    val NAME = listOf("com.android.extra.filename", "filename", "extra_filename")

    /** The request's headers: a Bundle of texts, or an array of names and values in turn. */
    val HEADERS = listOf(
        "android.media.intent.extra.HTTP_HEADERS",
        "com.android.browser.headers",
        "headers",
        "extra_headers",
    )
    const val COOKIES = "extra_cookies"
    const val USER_AGENT = "extra_useragent"
    const val REFERER = "extra_referer"

    /** Android's own, on any intent: the page or the app it comes from (an address, or its text). */
    val REFERRER = listOf("android.intent.extra.REFERRER", "android.intent.extra.REFERRER_NAME")

    /** `shared`: `address` is a shared text, with the address somewhere in it. */
    data class Found(
        val address: String,
        val shared: Boolean,
        val name: String?,
        val referer: String?,
        val userAgent: String?,
        val cookies: String?,
    )

    /**
     * The download an intent hands over, or null when it is something else (a web page's link,
     * which MDM's browser opens; a shared text with nothing beside it). Its `action`, its
     * address's `scheme`, whether it has a type (`typed`), its address or shared text (`text`),
     * and its extras: `one` a text's, `headers` a set of headers' (empty when there is none).
     *
     * An address opened with its type is a file's. Without one it is a page's, unless a file name
     * comes with it: Kiwi and Vivaldi hand a download over so, to the activity that also takes
     * web pages.
     */
    fun read(
        action: String?,
        scheme: String?,
        typed: Boolean,
        text: String?,
        one: (String) -> String?,
        headers: (String) -> Map<String, String>,
    ): Found? {
        if (text.isNullOrBlank()) return null
        val sent = HEADERS.map(headers)
        fun header(name: String) =
            sent.firstNotNullOfOrNull { h -> h.entries.firstOrNull { it.key.equals(name, ignoreCase = true) }?.value }
        val name = NAME.firstNotNullOfOrNull(one)
        val cookies = one(COOKIES) ?: header("Cookie")
        val userAgent = one(USER_AGENT) ?: header("User-Agent")
        val referer = one(REFERER) ?: header("Referer")
        val shared = action == SEND
        val download = when (action) {
            VIEW -> scheme?.lowercase() in WEB && (typed || name != null)
            SEND -> name != null || cookies != null || userAgent != null || referer != null
            else -> false
        }
        if (!download) return null
        return Found(text, shared, name, referer ?: REFERRER.firstNotNullOfOrNull(one), userAgent, cookies)
    }

    /** Headers given as an array: names at the even places, each one's value after it. */
    fun pairs(flat: List<String?>): Map<String, String> =
        flat.chunked(2).mapNotNull { p ->
            val name = p[0] ?: return@mapNotNull null
            p.getOrNull(1)?.let { name to it }
        }.toMap()
}
