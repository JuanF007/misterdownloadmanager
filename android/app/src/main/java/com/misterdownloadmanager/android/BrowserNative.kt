package com.misterdownloadmanager.android

/**
 * The browser's calls into libmdm.so (crates/android/src/browser.rs): the app's words, the
 * edition's refusals, downloads and videos handed to MDM's engine, and the ad blocker. The
 * library is loaded by the time the browser opens: MainActivity (GameActivity) loads it, and the
 * browser opens only once MainActivity has started in this process ([BrowserActivity.onCreate]).
 */
object BrowserNative {
    /** Every word the browser shows, English to the interface's language (a JSON object). */
    external fun nativeTexts(): String

    /** The search engines to choose from (a JSON array of `id`, `name`, `search`, `home`). */
    external fun nativeEngines(): String

    /** Why this edition doesn't offer `url` (the Play edition: YouTube), or null when it does. */
    external fun nativeRefused(url: String): String?

    /** What to say as the browser comes to the front (a video Download video added), once; null: nothing. */
    external fun nativeNotice(): String?

    /** A caught download (JSON) to MDM's engine: null when added, else why not. */
    external fun nativeDownload(json: String): String?

    /** A video page (JSON) to MDM's Download video window: null when it went, else why not. */
    external fun nativeVideo(json: String): String?

    /**
     * A page's Click'n'Load post, from the `origin` WebView names: what the browser does next (a
     * JSON object: `reply` for the page, `show` MDM in front, `say` a message, `offer` Show in it).
     */
    external fun nativeClickNLoad(path: String, body: String, origin: String, private: Int): String

    /** MDM comes in front for the links waiting (the message's Show). */
    external fun nativeClickNLoadShown()

    /** A page's address to MDM's Add link. */
    external fun nativeAddLink(url: String)

    /** MDM's page 
ame (downloads, queues, settings) shown when MDM's screen comes to the front. */
    external fun nativeShowTab(name: String)

    /** A block list downloaded with MDM's engine into `path`: null when there, else why not. */
    external fun nativeFetchList(url: String, path: String): String?

    /** The blocker loaded from `dir`: the rules compiled, 0 for the saved engine, -1 for none. */
    external fun nativeAdblockLoad(dir: String, rebuild: Int): Int

    /** 1 when the request for `url` from the page at `source` is blocked. */
    external fun nativeBlock(url: String, source: String, accept: String, mainFrame: Int): Int

    /** The page's own hiding rules (JSON: `css`, `generic`, `exceptions`). */
    external fun nativeCosmetic(url: String): String

    /** The generic hiding rules for these classes and ids (one per line): a style sheet. */
    external fun nativeHidden(classes: String, ids: String, exceptions: String): String
}
