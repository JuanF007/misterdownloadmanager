package com.misterdownloadmanager.android

import android.util.Log
import android.webkit.WebView
import androidx.webkit.ScriptHandler
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature

/**
 * Click'n'Load in the browser's pages: a link site's button posts its links to a download manager
 * at `http://127.0.0.1:9666/flash/add` or `/flash/addcrypted2` (crates/cnl has the protocol).
 * MDM opens no port for it on a phone: a script in each page takes that post before it leaves, by
 * a form, `fetch` or `XMLHttpRequest`, and hands it to the app through WebView's own message
 * channel. WebView names the page's origin there, so a page can't pose as another site; a page
 * that calls the channel itself gets no more than one that posts its form. (WebView shows an app
 * the requests a page makes without what they post, so `shouldInterceptRequest` can't do this.)
 *
 * The site's own check for a program (`/jdcheck.js`) isn't answered, as on the desktop.
 */
class ClickNLoad private constructor(private val script: ScriptHandler) {
    fun stop(web: WebView) {
        script.remove()
        WebViewCompat.removeWebMessageListener(web, PORT)
    }

    companion object {
        private const val PORT = "mdmClickNLoad"

        /** The longest post handed on (mdm_cnl's MAX_BODY, 256 KB); one character over is enough for it to be refused there. */
        const val MAX_BODY = 256 * 1024

        /** A page's message: its number (for the answer), the post's path and its form. Null: not one. */
        data class Post(val id: String, val path: String, val body: String)

        fun read(data: String): Post? {
            val a = data.indexOf(' ')
            val b = if (a in 1..12) data.indexOf(' ', a + 1) else -1
            if (b < 0 || b - a > 16) return null
            val id = data.substring(0, a)
            if (!id.all { it in '0'..'9' }) return null
            return Post(id, data.substring(a + 1, b), data.substring(b + 1, minOf(data.length, b + 2 + MAX_BODY)))
        }

        /**
         * On for the pages `web` loads from here on, each post answered by `take` (null: nobody
         * to take it). Null where WebView is too old for it: nothing changes for its pages.
         */
        fun start(web: WebView, take: (path: String, body: String, origin: String) -> String?): ClickNLoad? {
            if (!WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER) ||
                !WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)
            ) {
                Log.w(Browser.TAG, "Click'n'Load needs a newer Android System WebView")
                return null
            }
            WebViewCompat.addWebMessageListener(web, PORT, setOf("*")) { _, message, origin, _, reply ->
                // A page can send bytes instead of text, whose `data` throws.
                val text = if (message.type == WebMessageCompat.TYPE_STRING) message.data else null
                val post = text?.let { read(it) }
                if (post != null) reply.postMessage(post.id + " " + (take(post.path, post.body, origin.toString()) ?: "failed"))
            }
            return ClickNLoad(WebViewCompat.addDocumentStartJavaScript(web, JS, setOf("*")))
        }

        /**
         * The page's side, at each document's start. A request to another address, or one that
         * isn't a post, goes on as it was. A form posted this way leaves the page where it is.
         * A synchronous XMLHttpRequest can't wait for the app's answer, and goes on too.
         */
        val JS = """
            (function(){
              var port = window.$PORT; if (!port || window.__mdmClickNLoad) return; window.__mdmClickNLoad = 1;
              var ADDRESS = /^http:\/\/(?:127\.0\.0\.1|localhost):9666\/flash\/(add|addcrypted2)\/?(?:[?#].*)?$/i;
              var last = 0, waiting = {};
              port.onmessage = function(e) { var d = String(e.data), i = d.indexOf(' '), id = d.slice(0, i), done = waiting[id];
                delete waiting[id]; if (done) done(d.slice(i + 1) + '\r\n'); };
              function path(a) { try { var m = ADDRESS.exec(new URL(a, document.baseURI).href); return m && m[1].toLowerCase(); } catch (e) { return null; } }
              function send(p, form, done) { var id = ++last; if (done) waiting[id] = done; port.postMessage(id + ' ' + p + ' ' + form); }
              function text(body) { return body instanceof FormData ? Promise.resolve(new URLSearchParams(body).toString()) : new Response(body).text(); }
              var F = HTMLFormElement.prototype, submit = F.submit;
              function own(f, name) { return Object.getOwnPropertyDescriptor(F, name).get.call(f); }
              function taken(f, b) {
                var p = path(b && b.hasAttribute('formaction') ? b.formAction : own(f, 'action'));
                var how = b && b.hasAttribute('formmethod') ? b.formMethod : own(f, 'method');
                if (!p || how !== 'post') return false;
                var d = new FormData(f); if (b && b.name) d.append(b.name, b.value);
                send(p, new URLSearchParams(d).toString()); return true; }
              window.addEventListener('submit', function(e) {
                if (!e.defaultPrevented && e.target instanceof HTMLFormElement && taken(e.target, e.submitter)) e.preventDefault(); });
              F.submit = function() { if (!taken(this)) submit.call(this); };
              var get = window.fetch;
              window.fetch = function(input, init) {
                var asked = input instanceof Request, p = path(asked ? input.url : input);
                var how = (init && init.method) || (asked ? input.method : 'GET');
                if (!p || String(how).toUpperCase() !== 'POST') return get.apply(this, arguments);
                return (init && init.body != null ? text(init.body) : asked ? input.clone().text() : text('')).then(function(form) {
                  return new Promise(function(done) { send(p, form, function(t) {
                    done(new Response(t, { headers: { 'Content-Type': 'text/plain; charset=utf-8' } })); }); }); }); };
              var X = XMLHttpRequest.prototype, open = X.open, go = X.send, posts = new WeakMap();
              X.open = function(how, a, wait) {
                var p = String(how).toUpperCase() === 'POST' && (arguments.length < 3 || wait) ? path(a) : null;
                if (p) posts.set(this, p); else posts.delete(this);
                return open.apply(this, arguments); };
              X.send = function(body) {
                var x = this, p = posts.get(x); if (!p) return go.apply(x, arguments);
                posts.delete(x);
                text(body == null ? '' : body).then(function(form) { send(p, form, function(t) {
                  open.call(x, 'GET', 'data:text/plain;charset=utf-8,' + encodeURIComponent(t), true); go.call(x); }); }); };
            })();
        """.trimIndent()
    }
}
