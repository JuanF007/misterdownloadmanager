// Runs extension/background.js against fake Firefox and Chrome APIs (no browser needed):
//   node tools/extension/test.mjs
import { spawnSync } from "node:child_process";
import fs, { readFileSync, readdirSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import vm from "node:vm";
import assert from "node:assert/strict";
import { WORK_MARKER, prepareWorkDir, validateWorkDir } from "./e2e.mjs";
import { checkCompat, findUnguarded, MIN as COMPAT_MIN } from "./compat.mjs";

// A file's text with LF line endings: a Windows checkout (core.autocrlf=true) hands us CRLF, and
// the tests slice and match sources, JSON and locales by "\n".
const readText = (url) => readFileSync(url instanceof URL ? url : new URL(url, import.meta.url), "utf8").replace(/\r\n/g, "\n");

const code = readText("../../extension/background.js");
const DEFAULT_TYPES = "3GP 7Z AAC EXE ISO MP3 MP4 MSI PDF R0* RAR ZIP";
const enMessages = JSON.parse(readText("../../extension/_locales/en/messages.json"));

// A fake extension API; `firefox` picks which download event exists. `reply` is the app's
// answer to a download; `types` its Options -> File types when the rules are asked (`host: false`:
// the host isn't registered and every native message fails, as the browser says then).
// `appName`: what runtime.getBrowserInfo says (Firefox's family only; "Zen").
// `session`: storage.session's contents (shared between two loads: the browser stopped the
// script and started it again); `frames`: what each frame's players are (mediaElements);
// `tabs`: tabs.get's answers by id. `proxyPerm`: how the manifest has the "proxy" permission
// ("optional": Firefox's; "required"; none: Chrome's, it can't be optional there), `proxyGranted`
// whether it is granted (a required one always is), `proxyAnswer` what permissions.request says.
function fakeApi({
  firefox,
  // Safari: no downloads API at all (nor proxy and declarativeNetRequest).
  safari,
  reply = { ok: true },
  // What the page's own player says it plays (video.js's button on YouTube); undefined: it can't be read.
  playing,
  // The video button's exclude_matches (the Chrome Web Store's copy).
  videoExcludes,
  types = DEFAULT_TYPES,
  host = true,
  finished,
  panelOn,
  // Options → Download panels → Button size (#1278): Compact (a function: the app's answer now);
  // undefined: an older host, which doesn't say.
  panelCompact,
  panelFull,
  panelScale,
  access = true,
  rules = {},
  rulesReply,
  appName,
  proxy,
  session,
  frames,
  tabs = {},
  // What each tab's own document is (#3601), by id: { url, tags (its elements beside html, head
  // and body), text }; none: the blank page a new tab starts on. "unreadable": a script can't run
  // there; "silent": it never answers. `injectNow` false: a browser that doesn't know
  // `injectImmediately` and refuses the call (Firefox ESR 115).
  documents = {},
  injectNow = true,
  proxyPerm = firefox ? "optional" : undefined,
  proxyGranted = false,
  proxyAnswer = true,
  proxyOn = false,
  noticeReply,
  // The host's answer to the video button's lookups (`videoLookup`, `videoPoll`, `videoPick`): a
  // function of the message; none: `reply`.
  lookup,
  // The page's links, as the right-click menu's script collects them (pageLinks).
  pageLinks = ["https://x/1.zip", "https://x/2.zip"],
  // The packed manifest's version fields (pack.ps1: `version`, and `version_name` for a pre-release
  // on Chromium and Safari).
  manifest = { version: "0.2.5" },
  // What pageImages found in each frame (#1781), frame 0 first; none: the page can't be read.
  pageImages,
  // tabs.query's answer for the active tab of the window last used (#607).
  activeTab,
  // tabs.query's answer for every tab (#2741: a site's pause shown on each of its tabs).
  allTabs = [],
  // runtime.connectNative (#1496): a port to the host, answered as sendNativeMessage answers.
  nativePort = false,
  // The browser's cookies (#1540): cookies.getAll answers from them as a browser does (by
  // domain, path and partition); none: one cookie of .tube.test for every address. `partitions`
  // false: a browser that knows no partition key (Safari, Chromium before 119) refuses it.
  cookieStore,
  partitions = true,
}) {
  const raw = [];
  // Objects made inside the sandbox have its prototypes: compare plain copies.
  const calls = { push: (c) => raw.push(JSON.parse(JSON.stringify(c))) };
  const listeners = {};
  // Every listener of an event is called (background.js has two for some); the answer is the
  // last one given.
  const event = (name) => {
    const fns = [];
    return {
      addListener: (f, ...spec) => {
        fns.push(f);
        listeners[name] = (...a) => fns.reduce((r, g) => g(...a) ?? r, undefined);
        // Its filter and extra info, as the listener asked (#900: Chromium's extraHeaders).
        listeners[`${name}Spec`] = spec;
      },
    };
  };
  // `proxyOn`: Chromium's proxy switch (#42), stored by the popup.
  const store = proxyOn ? { proxyOn: true } : {};
  const granted = { proxy: proxyGranted };
  const downloads = {
    pause: async (id) => calls.push(["pause", id]),
    cancel: async (id) => calls.push(["cancel", id]),
    erase: async (q) => calls.push(["erase", q.id]),
    resume: async (id) => calls.push(["resume", id]),
    // `finished`: the download completed before the extension could stop it (a small file).
    search: async ({ id }) => [{ id, state: finished ? "complete" : "interrupted", exists: true }],
    removeFile: async (id) => calls.push(["removeFile", id]),
  };
  if (firefox) downloads.onCreated = event("created");
  else downloads.onDeterminingFilename = event("determining");
  // A download's changes (#2896: the name the browser gave it, once all its listeners answered).
  downloads.onChanged = event("downloadChanged");
  const api = {
    downloads,
    storage: {
      local: {
        get: async (defaults) => ({ ...defaults, ...JSON.parse(JSON.stringify(store)) }),
        set: async (v) => {
          const changes = Object.fromEntries(Object.entries(v).map(([k, n]) => [k, { oldValue: store[k], newValue: n }]));
          Object.assign(store, JSON.parse(JSON.stringify(v)));
          listeners.storageChanged && listeners.storageChanged(changes, "local");
        },
        remove: async (k) => [k].flat().forEach((key) => delete store[key]),
      },
      onChanged: event("storageChanged"),
      ...(session
        ? {
            session: {
              get: async (defaults) => ({ ...defaults, ...JSON.parse(JSON.stringify(session)) }),
              set: async (v) => Object.assign(session, JSON.parse(JSON.stringify(v))),
            },
          }
        : {}),
    },
    cookies: {
      getAll: async (q) => {
        calls.push(["cookies", q]);
        if (cookieStore) return storeCookies(cookieStore, q, partitions);
        // As Chrome gives one: its other fields aren't sent.
        return [{ name: "sid", value: "1", domain: ".tube.test", hostOnly: false, path: "/", secure: true, httpOnly: true, sameSite: "lax", session: false, expirationDate: 1893456000.5, storeId: "0" }];
      },
    },
    permissions: {
      // The "proxy" permission (#42), else a site's access.
      contains: async (q) => {
        if (!(q.permissions || []).includes("proxy")) return access;
        calls.push(["contains-proxy"]);
        return proxyPerm === "required" || (proxyPerm === "optional" && granted.proxy);
      },
      request: async (q) => {
        calls.push(["request", q.permissions]);
        if (proxyPerm !== "optional" || !proxyAnswer) return false;
        granted.proxy = true;
        listeners.permAdded && listeners.permAdded(q);
        return true;
      },
      remove: async (q) => {
        calls.push(["remove", q.permissions]);
        granted.proxy = false;
        listeners.permRemoved && listeners.permRemoved(q);
        return true;
      },
      onAdded: event("permAdded"),
      onRemoved: event("permRemoved"),
    },
    runtime: {
      sendNativeMessage: async (name, m) => {
        if (!host) throw new Error("Specified native messaging host not found.");
        if (m.rules) {
          calls.push(["rules", m]);
          // `rulesReply`: the whole answer, as an older app's host gives it.
          if (rulesReply) return rulesReply;
          return { ok: true, version: "0.2.5", types, capture: true, excludedSites: "*.update.microsoft.com", excludedAddresses: [], opened: true, ...rules };
        }
        calls.push(["native", name, m]);
        // The video button: "may it show" follows `panelOn` (a function: the app's answer now).
        if (m.panel) {
          const on = typeof panelOn === "function" ? panelOn(m) : panelOn !== false;
          const compact = typeof panelCompact === "function" ? panelCompact(m) : panelCompact;
          const full = typeof panelFull === "function" ? panelFull(m) : panelFull;
          const scale = typeof panelScale === "function" ? panelScale(m) : panelScale;
          return {
            ok: on,
            ...(on && compact !== undefined ? { compact } : {}),
            ...(on && full !== undefined ? { full } : {}),
            ...(on && scale !== undefined ? { scale } : {}),
          };
        }
        // A notice of a download left alone (#208): an older host, which knows none, takes it
        // for an address it can't download (`noticeReply`).
        if (m.declined) return noticeReply || { ok: true };
        if (lookup && (m.videoLookup || m.videoPoll || m.videoPick)) return lookup(m);
        // A function: the app's answer to each message (a page's links' parts, one by one; it may
        // change its rules, as the app would).
        return typeof reply === "function" ? reply(m) : reply;
      },
      getManifest: () => ({
        ...manifest,
        content_scripts: [{ js: ["video.js"], ...(videoExcludes ? { exclude_matches: videoExcludes } : {}) }, { js: ["page.js"] }],
        permissions: [...(safari ? [] : ["downloads"]), ...(proxyPerm === "required" ? ["proxy"] : [])],
        ...(safari ? { browser_specific_settings: { safari: {} } } : {}),
        ...(proxyPerm === "optional" ? { optional_permissions: ["proxy"] } : {}),
      }),
      onInstalled: event("installed"),
      onStartup: event("startup"),
      onMessage: event("message"),
      onConnect: event("connect"),
      id: "ours",
      getURL: (p) => `chrome-extension://ours/${p}`,
    },
    tabs: {
      onCreated: event("tabCreated"),
      onRemoved: event("tabRemoved"),
      onUpdated: event("tabUpdated"),
      onActivated: event("tabActivated"),
      // Without the "tabs" permission Firefox gives a blank tab no `url` (seen in Firefox 162).
      get: async (id) => tabs[id] || { id, ...(firefox ? {} : { url: "about:blank" }), status: "complete" },
      remove: async (id) => calls.push(["closeTab", id]),
      query: async (q) => (q && q.active ? (activeTab ? [activeTab] : []) : allTabs),
      create: async (t) => calls.push(["openTab", t.url]),
      sendMessage: async (id, m, opts) => calls.push(["tabMessage", id, m, opts]),
    },
    windows: {
      WINDOW_ID_NONE: -1,
      onFocusChanged: event("focusChanged"),
    },
    webRequest: {
      onBeforeRequest: event("beforeRequest"),
      onBeforeSendHeaders: event("beforeSendHeaders"),
      onSendHeaders: event("sendHeaders"),
      onErrorOccurred: event("errorOccurred"),
      onHeadersReceived: event("headersReceived"),
      onBeforeRedirect: event("beforeRedirect"),
      onResponseStarted: event("responseStarted"),
      onAuthRequired: event("authRequired"),
    },
    scripting: {
      executeScript: async ({ func, target, args, injectImmediately }) => {
        if (func && func.name === "blankDocument") {
          if (injectImmediately !== undefined && !injectNow) throw new Error('Unexpected property "injectImmediately"');
          const doc = documents[target.tabId] || {};
          if (doc === "unreadable") throw new Error("Missing host permission for the tab");
          if (doc === "silent") return new Promise(() => {});
          return [{ frameId: 0, result: runInDocument(func, doc) }];
        }
        if (func && func.name === "playingAt") {
          if (playing === undefined) throw new Error("Cannot access contents of the page");
          return [{ result: playing }];
        }
        if (func && func.name === "pageImages") {
          calls.push(["pageImages", target, args]);
          if (!pageImages) throw new Error("Cannot access contents of the page");
          return pageImages.map((result, frameId) => ({ frameId, result }));
        }
        if (func && func.name === "mediaElements") {
          if (!frames) throw new Error("Cannot access contents of the page");
          return Object.entries(frames).map(([frameId, result]) => ({ frameId: Number(frameId), result }));
        }
        return func ? [{ result: pageLinks }] : [];
      },
    },
    action: {
      // A tab's own values (#2741) apart from the button's.
      setBadgeText: async (b) => calls.push(b.tabId === undefined ? ["badge", b.text] : ["tab-badge", b.tabId, b.text]),
      setBadgeBackgroundColor: async (b) => (b.tabId === undefined ? undefined : calls.push(["tab-color", b.tabId, b.color])),
      setTitle: async (t) => calls.push(t.tabId === undefined ? ["title", t.title] : ["tab-title", t.tabId, t.title]),
    },
    contextMenus: {
      create: (item, done) => {
        calls.push(["menu-item", item]);
        if (done) done();
      },
      removeAll: (done) => done(),
      onClicked: event("menu"),
    },
    // The browser's language: German here.
    i18n: {
      getMessage: (key, subs = []) => {
        if (key === "menu") return "Mit Mister Download Manager herunterladen";
        const m = enMessages[key];
        if (!m) return "";
        let text = m.message;
        for (const [name, p] of Object.entries(m.placeholders || {})) {
          text = text.replaceAll(`$${name}$`, subs[Number(p.content.slice(1)) - 1] ?? "");
        }
        return text;
      },
    },
  };
  if (nativePort) {
    api.runtime.connectNative = (name) => {
      calls.push(["port-open"]);
      const heard = [];
      const ended = [];
      return {
        onMessage: { addListener: (f) => heard.push(f) },
        onDisconnect: { addListener: (f) => ended.push(f) },
        postMessage: (m) => {
          api.runtime.sendNativeMessage(name, m).then((r) => setTimeout(() => heard.forEach((f) => f(JSON.parse(JSON.stringify(r)))), 1));
        },
        disconnect: () => calls.push(["port-closed"]),
      };
    };
  }
  if (safari) delete api.downloads;
  if (!firefox && !safari) api.declarativeNetRequest = { getSessionRules: async () => [], updateSessionRules: async (r) => calls.push(["dnr", r]) };
  if (appName) api.runtime.getBrowserInfo = async () => ({ name: appName, vendor: "Mozilla", version: "1.0" });
  // `proxy`: what proxy.settings.get says (#42; Chromium {mode, rules, pacScript}, Firefox {proxyType, …}).
  if (proxy) api.proxy = { settings: { get: async () => ({ value: proxy, levelOfControl: "controlled_by_other_extensions" }) } };
  return { api, calls: raw, listeners, store };
}

// The add-on's own function `func`, run as the browser runs it in a tab, on a page that is `doc`
// (fakeApi's `documents`). Its selector is read for real: `:not(a, b)`, the tags it passes over.
function runInDocument(func, { url = "about:blank", tags = [], text = "" }) {
  const document = {
    querySelector: (selector) => {
      const skipped = /^:not\(([\w\s,]+)\)$/.exec(selector);
      assert.ok(skipped, `a selector this test can read: ${selector}`);
      const skip = skipped[1].split(",").map((x) => x.trim());
      return tags.find((x) => !skip.includes(x)) || null;
    },
    body: { textContent: text },
  };
  return vm.runInNewContext(`(${func})()`, { document, location: { href: url } });
}

// The servers the extension reads manifests from (#38): address -> {status, body}.
let served = {};
const fetched = [];
async function fakeFetch(url, opts) {
  const range = /^bytes=(\d+)-(\d+)$/.exec((opts && opts.headers && opts.headers.Range) || "");
  fetched.push([String(url), opts && opts.credentials, ...(range ? [range[0]] : [])]);
  let r = served[url];
  if (typeof r === "function") r = r(opts);
  r = await r;
  if (!r) throw new TypeError("Failed to fetch");
  r.calls = [...(r.calls || []), opts];
  // Its body as a stream too, 1 KB a chunk: `r.read` counts what was pulled (#171 reads 4 KB).
  // `r.bytes`: a file's (#1092), whose ranges are served as a server does (206); `r.noRange`:
  // a server that ignores them (the whole file, 200).
  if (r.bytes && range && !r.noRange) {
    const part = r.bytes.slice(Number(range[1]), Number(range[2]) + 1);
    r.ranges = [...(r.ranges || []), range[0]];
    let sent = 0;
    const body = new ReadableStream({
      pull(c) {
        if (sent >= part.length) return c.close();
        c.enqueue(part.slice(sent, sent + 1024));
        sent += 1024;
      },
    });
    return { ok: true, status: 206, headers: { get: () => null }, body };
  }
  const bytes = r.bytes || new TextEncoder().encode(r.body);
  r.read = 0;
  const body = new ReadableStream({
    pull(c) {
      if (r.read >= bytes.length) return c.close();
      c.enqueue(bytes.slice(r.read, r.read + 1024));
      r.read += 1024;
    },
  });
  return {
    ok: (r.status || 200) < 300,
    status: r.status || 200,
    headers: { get: () => null },
    body,
    text: async () => r.body,
    json: async () => (typeof r.body === "string" ? JSON.parse(r.body) : r.body || null),
  };
}

// What background.js wrote to the console as an error or a warning (#42: none, granted or not).
const complaints = [];
const quietConsole = { ...console, error: (...a) => complaints.push(["error", ...a]), warn: (...a) => complaints.push(["warn", ...a]) };

// `extra`: more of the script's globals (a `Date` whose clock the test moves).
// cookies.getAll as browsers answer it (#1540): the cookies of `q.url` by domain (a host-only
// one for its own host), path, Secure and store; without a partition key the unpartitioned ones
// only, with `{}` those of every partition too, with a site that partition's. A browser without
// partitions (`partitions` false) refuses any key.
function storeCookies(list, q, partitions) {
  if ("partitionKey" in q && !partitions) throw new Error("Unexpected property: 'partitionKey'");
  const u = new URL(q.url);
  const host = u.hostname;
  return list.filter((c) => {
    const d = c.domain.replace(/^\./, "");
    const domainOk = c.hostOnly ? host === d : host === d || host.endsWith(`.${d}`);
    const pathOk = u.pathname === c.path || u.pathname.startsWith(c.path.endsWith("/") ? c.path : `${c.path}/`);
    const secureOk = !c.secure || u.protocol === "https:";
    const storeOk = (c.storeId || "0") === (q.storeId || "0");
    const key = c.partitionKey;
    const partOk = !("partitionKey" in q) ? !key : !q.partitionKey.topLevelSite ? true : Boolean(key) && key.topLevelSite === q.partitionKey.topLevelSite;
    return domainOk && pathOk && secureOk && storeOk && partOk;
  });
}

function load(api, firefox, extra = {}) {
  const ctx = {
    fetch: fakeFetch,
    // A Chromium whose session rules honour response header conditions (128 and later, #2619).
    navigator: { userAgent: "UA", userAgentData: { brands: [{ brand: "Chromium", version: "131" }, { brand: "Brave", version: "131" }] } },
    console: quietConsole,
    URL,
    URLSearchParams,
    TextDecoder,
    TextEncoder,
    atob,
    setTimeout,
    clearTimeout,
    Promise,
    crypto: globalThis.crypto,
  };
  if (firefox) ctx.browser = api;
  else ctx.chrome = api;
  Object.assign(ctx, extra);
  vm.runInNewContext(code, ctx);
  // Its globals (the functions it declares), for the tests of its parts (#1092: called as they are).
  return ctx;
}

const settle = () => new Promise((r) => setTimeout(r, 30));
// The messages to the host about downloads, and apart, the notices of downloads the extension
// left to the browser by Options (#208).
// The list's questions (#1496: the toolbar button's count, asked after a download is handed
// over) are apart too.
const natives = (calls) => calls.filter((c) => c[0] === "native" && !c[2].declined && !c[2].recent).map((c) => c[2]);
const notices = (calls) => calls.filter((c) => c[0] === "native" && c[2].declined).map((c) => c[2].declined);
const steps = (calls) => calls.filter((c) => ["pause", "cancel", "erase", "resume", "removeFile"].includes(c[0])).map((c) => c[0]);
let passed = 0;
const ok = (what) => {
  passed++;
  console.log(`ok - ${what}`);
};

// Firefox: a .zip in a container is taken over with that container's cookies and the browser's
// name, size and type; every message says which browser and version it comes from.
{
  const { api, calls, listeners } = fakeApi({ firefox: true });
  load(api, true);
  listeners.created({
    id: 7,
    url: "https://x/a.zip",
    filename: "C:\\dl\\a.zip",
    referrer: "https://page/",
    cookieStoreId: "firefox-container-2",
    totalBytes: 2048,
    mime: "application/zip",
  });
  await settle();
  const cookies = calls.find((c) => c[0] === "cookies");
  assert.deepEqual(cookies[1], { url: "https://x/a.zip", storeId: "firefox-container-2" });
  const native = calls.find((c) => c[0] === "native");
  assert.equal(native[1], "com.misterdownloadmanager.host");
  const m = native[2];
  assert.deepEqual(
    [m.url, m.referrer, m.cookies, m.filename, m.size, m.mime, m.userAgent, m.v],
    ["https://x/a.zip", "https://page/", "sid=1", "a.zip", 2048, "application/zip", "UA", "0.2.5"],
  );
  assert.deepEqual(m.brands, ["Chromium", "Brave"]);
  // And each cookie with its domain (#1540): the app's jar sends it to its own hosts only.
  assert.deepEqual(
    m.cookieJar,
    [{ name: "sid", value: "1", domain: ".tube.test", hostOnly: false, path: "/", secure: true, expirationDate: 1893456000.5 }],
    "a file's download: its cookies with their domains too",
  );
  assert.deepEqual(steps(calls), ["pause", "cancel", "erase"]);
  ok("Firefox: taken with its container's cookies, size and type");
}

// Zen (Firefox's family) says its own name through runtime.getBrowserInfo: it goes with the
// brands, so the app tells Zen from Firefox (#41).
{
  const { api, calls, listeners } = fakeApi({ firefox: true, appName: "Zen" });
  load(api, true);
  listeners.created({ id: 8, url: "https://x/b.zip", filename: "C:\\dl\\b.zip", totalBytes: 10, mime: "application/zip" });
  await settle();
  const m = natives(calls)[0];
  assert.deepEqual(m.brands, ["Chromium", "Brave", "Zen"]);
  ok("Zen: its own name goes with the brands");
}

// Firefox: the app doesn't take it → the browser's download resumes; nothing is lost.
{
  const { api, calls, listeners } = fakeApi({ firefox: true, reply: { ok: false } });
  load(api, true);
  listeners.created({ id: 8, url: "https://x/b.iso", filename: "/home/u/b.iso" });
  await settle();
  assert.deepEqual(steps(calls), ["pause", "resume"]);
  ok("Firefox: declined, resumed");
}

// A type not on the list (a web page) stays with the browser.
{
  const { api, calls, listeners } = fakeApi({ firefox: true });
  load(api, true);
  listeners.created({ id: 9, url: "https://x/page.html", filename: "C:\\dl\\page.html" });
  await settle();
  assert.deepEqual(natives(calls), []);
  assert.deepEqual(steps(calls), []);
  // Said, for MDM's log, under its own key and without an address.
  assert.deepEqual(notices(calls), [{ why: "file-type", name: "page.html", site: "x" }]);
  assert.ok(!calls.some((c) => c[0] === "native" && c[2].declined && "url" in c[2]));
  ok("a type not listed stays with the browser, and MDM's log hears why");
}

// Chrome: incognito downloads use the incognito store; the address asked for goes as the
// download's (an expired signed link is renewed from it), the redirect's end beside it.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  let suggested = false;
  listeners.determining(
    { id: 3, url: "https://x/redirect", finalUrl: "https://cdn/x.msi", filename: "x.msi", incognito: true },
    () => (suggested = true),
  );
  await settle();
  assert.ok(!suggested, "a download the app took is never named: Chrome wrote none of it");
  const cookies = calls.find((c) => c[0] === "cookies");
  assert.deepEqual(cookies[1], { url: "https://x/redirect", storeId: "1" });
  const [m] = natives(calls);
  assert.deepEqual([m.url, m.finalUrl, m.private], ["https://x/redirect", "https://cdn/x.msi", true]);
  assert.deepEqual(steps(calls), ["cancel", "erase"], "held at its name, not paused and resumed");
  ok("Chrome: taken at its name, incognito cookies, both addresses");
}

// Chrome: a page that left for the file by script (Chromium counts it as the download's start,
// #374) isn't the address of the file.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const page = "https://site.test/welcome";
  listeners.responseStarted({ type: "main_frame", tabId: 1, frameId: 0, statusCode: 200, url: page, responseHeaders: [{ name: "Content-Type", value: "text/html; charset=UTF-8" }] });
  listeners.determining({ id: 7, url: page, finalUrl: "https://cdn.test/x.exe", filename: "x.exe" }, () => {});
  await settle();
  const [m] = natives(calls);
  assert.deepEqual([m.url, m.finalUrl], ["https://cdn.test/x.exe", ""], "the file's address, not the page's");
  ok("Chrome: a page that went to the file by script isn't the file's address");
}

// Chrome: one the app doesn't take goes on as the browser's own (its name confirmed).
{
  const { api, calls, listeners } = fakeApi({ firefox: false, reply: { ok: false } });
  load(api, false);
  let suggested = false;
  listeners.determining({ id: 4, url: "https://x/y.zip", filename: "y.zip" }, () => (suggested = true));
  await settle();
  assert.ok(suggested);
  assert.deepEqual(steps(calls), []);
  ok("Chrome: declined, the browser's own");
}

// Chrome, #578: a download left to the browser keeps another extension's name. What Chromium
// does with each listener's answer (downloads_custom_bindings.js, then downloads_api.cc
// DetermineFilename and DeterminerCallback): no valid suggestion goes as an empty name with no
// conflict action, which counts as a name; a name the browser refuses is emptied after the
// answer is counted, and only an empty name with "uniquify" is no name at all. The newest
// extension's name wins (here MDM's, updated after Save In was installed).
{
  const answer = (s) => {
    const valid = s && typeof s === "object" && typeof s.filename === "string" && s.filename.length > 0;
    const [name, action] = valid ? [s.filename, s.conflictAction || ""] : ["", ""];
    const safe = name && !name.split(/[\/]/).some((p) => p === "" || p === "." || p === "..") && !/^[a-z]:|^[\/]/i.test(name);
    const filename = safe ? name : "";
    return filename || action !== "uniquify" ? { filename } : null; // null: no suggestion
  };
  // The determination of one download: `answers` in install order, oldest first.
  const determined = (creator, answers) => {
    let name = creator;
    let by = -1;
    answers.forEach((a, i) => {
      const s = answer(a);
      if (s && i >= by) [name, by] = [s.filename, i];
    });
    return name;
  };
  for (const [what, item, creator] of [
    ["its own listener's folder (Save In)", { id: 70, url: "https://img.test/cat.jpg", filename: "cat.jpg", byExtensionId: "savein" }, ""],
    ["a downloads.download filename", { id: 71, url: "https://img.test/dog.jpg", filename: "dog.jpg", byExtensionId: "savein" }, "Pic/OthersW/dog.jpg"],
    ["a page's download", { id: 72, url: "https://x/page.html", filename: "page.html" }, ""],
  ]) {
    const { api, listeners } = fakeApi({ firefox: false });
    load(api, false);
    const other = item.byExtensionId && !creator ? { filename: `Pic/OthersW/${item.filename}` } : undefined;
    let mdm = "none";
    listeners.determining(item, (s) => (mdm = s));
    await settle();
    assert.notEqual(mdm, "none", `${what}: answered, the download doesn't wait`);
    const want = other ? other.filename : creator;
    assert.equal(determined(creator, other ? [other, mdm] : [mdm]), want, `${what}: MDM's answer gives no name of its own`);
  }
  // The model, checked: Chromium's own cases.
  assert.equal(determined("Pic/a.jpg", [undefined]), "", "suggest() empties the creator's name");
  assert.equal(determined("", [{ filename: "Pic/b.jpg" }, undefined]), "", "and the older extension's");
  assert.equal(determined("", [undefined, { filename: "Pic/b.jpg" }]), "Pic/b.jpg", "an older suggest() loses");
  ok("Chrome: a download left alone keeps another extension's name and folder (#578)");

  // #2896: one MDM takes keeps that name too. Chromium's item names the download as the browser
  // would (its address, its answer), never the name another extension asked for: that one is
  // the browser's only once every listener answered, as `filename` in downloads.onChanged. MDM
  // answers with no name, waits for it, then offers the download under it. A page's download is
  // still taken at its name, as before.
  const slides = "https://slides.test/export?deck=7";
  for (const [what, item, creator, path, want] of [
    ["a downloads.download filename", { id: 80, url: slides, filename: "export.pdf", mime: "application/pdf", byExtensionId: "slidegrabber" }, "Deck 01 - Intro.pdf", "C:\\dl\\Deck 01 - Intro.pdf", "Deck 01 - Intro.pdf"],
    ["one in a folder", { id: 81, url: `${slides}&p=1`, filename: "export.png", mime: "image/png", byExtensionId: "slidegrabber" }, "slides/deck 01.png", "C:\\dl\\slides\\deck 01.png", "deck 01.png"],
    ["one with no name of its own", { id: 82, url: "https://x/pack.zip", filename: "pack.zip", byExtensionId: "slidegrabber" }, "", "C:\\dl\\pack.zip", "pack.zip"],
  ]) {
    const { api, calls, listeners } = fakeApi({ firefox: false, types: "PDF PNG ZIP" });
    load(api, false);
    let mdm = "none";
    listeners.determining(item, (s) => (mdm = s));
    await settle();
    assert.deepEqual(natives(calls).map((m) => m.filename), [], `${what}: not offered under the browser's own name (${item.filename})`);
    assert.notEqual(mdm, "none", `${what}: answered, the download doesn't wait`);
    assert.equal(determined(creator, [mdm]), creator, `${what}: the browser names it as the extension asked`);
    listeners.downloadChanged({ id: item.id, filename: { previous: "", current: path } });
    await settle();
    const sent = natives(calls);
    assert.deepEqual(sent.map((m) => [m.filename, Boolean(m.nameGuessed)]), [[want, false]], `${what}: offered under its name`);
    assert.deepEqual(steps(calls), ["pause", "cancel", "erase"], `${what}: held at its name, then taken`);
  }
  {
    const { api, calls, listeners } = fakeApi({ firefox: false, types: "PDF ZIP" });
    load(api, false);
    let suggested = false;
    listeners.determining({ id: 83, url: "https://x/page-made.zip", filename: "page-made.zip" }, () => (suggested = true));
    await settle();
    assert.ok(!suggested, "a page's download: taken at its name");
    assert.deepEqual(natives(calls).map((m) => m.filename), ["page-made.zip"]);
    // A name change of a download it didn't wait for is nothing to it.
    listeners.downloadChanged({ id: 83, filename: { previous: "", current: "C:\\dl\\other.zip" } });
    listeners.downloadChanged({ id: 99, filename: { previous: "", current: "C:\\dl\\x.zip" } });
    await settle();
    assert.equal(natives(calls).length, 1);
    // Another extension's download MDM doesn't take (declined): it goes on.
  }
  {
    const { api, calls, listeners } = fakeApi({ firefox: false, types: "PDF", reply: { ok: false } });
    load(api, false);
    listeners.determining({ id: 84, url: slides, filename: "export.pdf", byExtensionId: "slidegrabber" }, () => {});
    await settle();
    listeners.downloadChanged({ id: 84, filename: { previous: "", current: "C:\\dl\\Deck 02.pdf" } });
    await settle();
    assert.deepEqual(natives(calls).map((m) => m.filename), ["Deck 02.pdf"]);
    assert.deepEqual(steps(calls), ["pause", "resume"], "declined by the app: the browser's again");
  }
  ok("Chrome: another extension's download MDM takes keeps that extension's name (#2896)");
}

// Firefox: a small file finished before it could be stopped: the browser's copy is removed.
{
  const { api, calls, listeners } = fakeApi({ firefox: true, finished: true });
  load(api, true);
  listeners.created({ id: 5, url: "https://x/s.zip", filename: "C:\\dl\\s.zip" });
  await settle();
  assert.ok(calls.some((c) => c[0] === "removeFile" && c[1] === 5));
  assert.ok(calls.some((c) => c[0] === "erase" && c[1] === 5));
  ok("Firefox: a finished small file is removed");
}

// Options -> File types in the app decides what is offered: its list, not a built-in one.
{
  const { api, calls, listeners } = fakeApi({ firefox: true, types: "PNG ISO" });
  load(api, true);
  listeners.created({ id: 20, url: "https://x/pic.png", filename: "C:\\dl\\pic.png" });
  await settle();
  listeners.created({ id: 21, url: "https://x/a.zip", filename: "C:\\dl\\a.zip" });
  await settle();
  assert.deepEqual(natives(calls).map((m) => m.filename), ["pic.png"], "PNG is the app's, ZIP is not listed there");
  assert.equal(calls.filter((c) => c[0] === "rules").length, 1, "the rules kept, not asked per download");
  ok("the app's file types decide, asked once");
}

// Options changed in the app reach the extension without opening the popup: the local app can
// only change them while the browser is not focused, so losing focus marks the rules possibly
// changed and regaining it asks once. Tab switches and downloads within the fresh window ask
// nothing; a minute's fallback refreshes for a file edited by hand.
{
  const clock = { t: Date.now() };
  class FakeDate extends Date {
    static now() {
      return clock.t;
    }
  }
  const rules = { types: "PNG", capture: true, opened: true, bypassKey: "Alt" };
  const { api, calls, listeners, store } = fakeApi({ firefox: true, rules });
  const ctx = load(api, false, { Date: FakeDate });
  await settle();
  const asked = () => calls.filter((c) => c[0] === "rules").length;
  assert.equal(asked(), 1, "asked at startup");
  clock.t += 5000;
  listeners.focusChanged(1);
  await settle();
  assert.equal(asked(), 2, "a focus gain with stale rules refreshes (the loss event may have been missed)");
  assert.equal(listeners.tabActivated, undefined, "no tab-switch listener: switching tabs changes no settings");
  listeners.focusChanged(-1);
  await settle();
  assert.equal(asked(), 2, "losing focus asks nothing");
  assert.equal(store.rulesMayHaveChanged, true, "the away flag is kept for a sleeping worker");
  rules.bypassKey = "Delete";
  listeners.focusChanged(1);
  await settle();
  assert.equal(asked(), 3, "regaining focus refreshes");
  assert.equal(ctx.__mdmDebugState().rules.bypassKey, "Delete", "the change is stored");
  assert.equal(store.rulesMayHaveChanged, false, "and the away flag is cleared");
  // Within the fallback minute, page questions and downloads use the stored rules.
  clock.t += 3000;
  rules.bypassKey = "Ctrl";
  calls.length = 0;
  const pageRules = await new Promise((r) =>
    listeners.message(
      { type: "rules" },
      { id: "ours", frameId: 0, url: "https://x.test/", tab: { id: 3, url: "https://x.test/" } },
      (v) => r(JSON.parse(JSON.stringify(v))),
    ),
  );
  assert.equal(pageRules.rules.bypassKey, "Delete", "a page's question within the minute is answered from storage");
  assert.equal(asked(), 0, "no host question for it");
  listeners.created({ id: 30, url: "https://x/pic.png", filename: "C:\\dl\\pic.png" });
  await settle();
  assert.equal(asked(), 0, "a download within the minute asks nothing");
  // After the fallback minute, the next download asks and applies the change.
  clock.t += 61000;
  rules.types = "ZIP";
  calls.length = 0;
  listeners.created({ id: 31, url: "https://x/pic2.png", filename: "C:\\dl\\pic2.png" });
  await settle();
  assert.equal(asked(), 1, "the download refreshed the stale rules");
  assert.equal(natives(calls).length, 0, "a file type no longer listed is left to the browser");
  ok("Options changes reach the extension on returning to the browser, with a minute's fallback");
}

// Mister Download Manager not installed (no host): everything stays with the browser, and the
// toolbar button says something is wrong.
{
  const { api, calls, listeners, store } = fakeApi({ firefox: false, host: false });
  load(api, false);
  let suggested = false;
  listeners.determining({ id: 30, url: "https://x/a.zip", filename: "a.zip" }, () => (suggested = true));
  await settle();
  assert.ok(suggested);
  assert.deepEqual(steps(calls), []);
  assert.equal(store.status.why, "not-installed");
  assert.ok(calls.some((c) => c[0] === "badge" && c[1] === "!"));
  // Firefox isn't paused for nothing either.
  const ff = fakeApi({ firefox: true, host: false });
  load(ff.api, true);
  ff.listeners.created({ id: 31, url: "https://x/a.zip", filename: "a.zip" });
  await settle();
  assert.deepEqual(steps(ff.calls), []);
  ok("no host: nothing taken, nothing paused, the badge says so");
}

// The extension installed without the app: the help page opens at its section.
{
  const { api, calls, listeners } = fakeApi({ firefox: false, host: false });
  load(api, false);
  await listeners.installed({ reason: "install" });
  await settle();
  assert.ok(calls.some((c) => c[0] === "openTab" && c[1].endsWith("#not-installed")));
  const items = calls.filter((c) => c[0] === "menu-item").map((c) => c[1].id);
  assert.deepEqual(items, ["mdm-link", "mdm-selected", "mdm-all"]);
  ok("installed without the app: the help page, the menus");
}

// A form's download: posted again by the app with the same body (it can't be a GET).
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  listeners.beforeRequest({ method: "POST", url: "https://x/form", requestId: "9", requestBody: { formData: { token: ["abc"], note: ["hello world"] } } });
  listeners.beforeSendHeaders({ method: "POST", url: "https://x/form", requestId: "9", requestHeaders: [{ name: "Content-Type", value: "application/x-www-form-urlencoded" }] });
  listeners.determining({ id: 40, url: "https://x/form", filename: "invoice.pdf" }, () => {});
  await settle();
  const [m] = natives(calls);
  assert.deepEqual([m.post, m.postType], ["token=abc&note=hello+world", "application/x-www-form-urlencoded"]);
  // A form with a file in it can't be posted again: the browser keeps its download.
  listeners.beforeRequest({ method: "POST", url: "https://x/upload", requestId: "10", requestBody: { raw: [{ file: "C:\\a.txt" }] } });
  let suggested = false;
  listeners.determining({ id: 41, url: "https://x/upload", filename: "out.zip" }, () => (suggested = true));
  await settle();
  assert.ok(suggested);
  assert.equal(natives(calls).length, 1);
  // A multipart form: the browser gives its fields without their files, so it stays there too.
  listeners.beforeRequest({ method: "POST", url: "https://x/multi", requestId: "11", requestBody: { formData: { a: ["1"] } } });
  listeners.beforeSendHeaders({ method: "POST", url: "https://x/multi", requestId: "11", requestHeaders: [{ name: "Content-Type", value: "multipart/form-data; boundary=xyz" }] });
  let kept = false;
  listeners.determining({ id: 42, url: "https://x/multi", filename: "out.zip" }, () => (kept = true));
  await settle();
  assert.ok(kept);
  assert.equal(natives(calls).length, 1);
  ok("forms: posted again with their body, or left to the browser");
}

// Form fields can grow when URL-encoded. The limit applies to the body the app would resend.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const limit = 512 * 1024;
  for (const [id, value, keep] of [
    [45, "م".repeat(180000), true],
    [46, "a".repeat(limit - 2), false],
    [47, "a".repeat(limit - 1), true],
    [48, "a + م", false],
  ]) {
    const url = "https://site.test/form/" + id;
    listeners.beforeRequest({ method: "POST", url, requestId: String(id), requestBody: { formData: { q: [value] } } });
    let kept = false;
    listeners.determining({ id, url, filename: "out.zip" }, () => (kept = true));
    await settle();
    assert.equal(kept, keep, "encoded form " + id);
    const sent = natives(calls).filter((m) => m.url === url);
    assert.equal(sent.length, keep ? 0 : 1);
    if (!keep) assert.equal(sent[0].post, new URLSearchParams({ q: value }).toString());
  }
  ok("forms: apply the byte limit after encoding, including an exact fit");
}

// A link and a form can point to the same address. A later click starts a new download.
{
  const url = "https://site.test/report.zip";
  const tabs = { 1: { id: 1, url: "https://site.test/form" }, 2: { id: 2, url: "https://site.test/list" } };
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs });
  load(api, false);
  listeners.beforeRequest({ method: "POST", url, tabId: 1, requestId: "form", requestBody: { formData: { report: ["first"] } } });
  listeners.determining({ id: 43, url, filename: "report.zip" }, () => {});
  await settle();
  listeners.beforeRequest({ method: "GET", url, tabId: 2, requestId: "link" });
  listeners.determining({ id: 44, url, filename: "report.zip" }, () => {});
  await settle();
  assert.deepEqual(natives(calls).map((m) => [m.post, m.pageUrl]), [["report=first", tabs[1].url], [undefined, tabs[2].url]]);
  ok("Chromium: a link to a form's address gets its own page and no form body");
}

// Alt held on a link, a site the extension may not read, an excluded site, a blob: address:
// each stays with the browser without asking the app.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const send = (m, sender) => new Promise((r) => listeners.message(m, sender, r));
  await send({ type: "bypass", url: "https://x/alt.zip" }, { id: "ours", url: "https://x/", tab: { url: "https://x/" } });
  const keep = async (item) => {
    let suggested = false;
    listeners.determining(item, () => (suggested = true));
    await settle();
    return suggested;
  };
  assert.ok(await keep({ id: 50, url: "https://x/alt.zip", filename: "alt.zip" }), "Alt");
  assert.ok(await keep({ id: 51, url: "https://dl.update.microsoft.com/kb.exe", filename: "kb.exe" }), "excluded site");
  assert.ok(await keep({ id: 52, url: "blob:https://x/1234", filename: "a.zip" }), "blob:");
  assert.deepEqual(natives(calls), []);
  // Alt and blob: are the user's and the browser's own: nothing to say. An excluded site is.
  assert.deepEqual(notices(calls), [{ why: "site", name: "kb.exe", site: "dl.update.microsoft.com" }]);
  const limited = fakeApi({ firefox: false, access: false });
  load(limited.api, false);
  let suggested = false;
  limited.listeners.determining({ id: 53, url: "https://x/a.zip", filename: "a.zip" }, () => (suggested = true));
  await settle();
  assert.ok(suggested && natives(limited.calls).length === 0, "site access withdrawn");
  assert.deepEqual(notices(limited.calls).map((n) => n.why), ["site-access"]);
  ok("Alt, excluded sites, blob: and withdrawn site access stay with the browser");
}

// #1049: a plain name in Options' excluded sites takes its subdomains, and a file its pages link
// to on another host (a CDN) is the site's too, by the download's referrer; with no page known,
// the file's own host decides.
{
  const { api, calls, listeners } = fakeApi({ firefox: false, rules: { excludedSites: "example.test *.mirror.* https://*kept*" } });
  load(api, false);
  const keep = async (item) => {
    let suggested = false;
    listeners.determining(item, () => (suggested = true));
    await settle();
    return suggested;
  };
  assert.ok(await keep({ id: 60, url: "https://www.example.test/a.zip", filename: "a.zip" }), "a subdomain");
  assert.ok(
    await keep({ id: 61, url: "https://cdn.files.test/b.zip", referrer: "https://www.example.test/get", filename: "b.zip" }),
    "from the site's page",
  );
  assert.deepEqual(natives(calls), []);
  assert.deepEqual(notices(calls).map((n) => [n.why, n.name]), [["site", "a.zip"], ["site", "b.zip"]]);
  assert.ok(!(await keep({ id: 62, url: "https://cdn.files.test/c.zip", referrer: "https://other.test/", filename: "c.zip" })), "another site's page");
  assert.ok(!(await keep({ id: 63, url: "https://cdn.files.test/d.zip", referrer: "", filename: "d.zip" })), "no page known");
  assert.ok(!(await keep({ id: 64, url: "https://badexample.test/e.zip", filename: "e.zip" })), "not a subdomain");
  assert.deepEqual(natives(calls).map((m) => m.url), ["https://cdn.files.test/c.zip", "https://cdn.files.test/d.zip", "https://badexample.test/e.zip"]);
  // Wildcards, as the app reads them (#759): `*.mirror.*`, a scheme left out.
  assert.ok(await keep({ id: 65, url: "https://dl.mirror.org/f.zip", filename: "f.zip" }), "*.mirror.*");
  assert.ok(await keep({ id: 66, url: "https://mirror.net/g.zip", filename: "g.zip" }), "*.mirror.* takes the domain");
  assert.ok(await keep({ id: 67, url: "https://cdn.files.test/h.zip", referrer: "https://www.kept.test/", filename: "h.zip" }), "*kept*");
  // `example.test.` is `example.test` (the root's dot), for the file and for its page.
  assert.ok(await keep({ id: 68, url: "https://www.example.test./i.zip", filename: "i.zip" }), "the root's dot");
  assert.ok(
    await keep({ id: 69, url: "https://cdn.files.test/j.zip", referrer: "https://www.example.test./get", filename: "j.zip" }),
    "a page with the root's dot",
  );
  assert.equal(natives(calls).length, 3);
  ok("#1049: excluded sites take their subdomains and the files their pages link to");
}

// A cross-site link with Referrer-Policy: no-referrer still has a browser-reported initiator.
{
  const url = "https://cdn.test/report.zip";
  const { api, calls, listeners } = fakeApi({
    firefox: false, rules: { excludedSites: "excluded.test" }, session: { pausedSites: ["paused.test"] },
    activeTab: { id: 1, url: "https://excluded.test/" },
  });
  load(api, false);
  const click = async (id, initiator, incognito = false) => {
    listeners.beforeRequest({ requestId: String(id), method: "GET", url, initiator, incognito });
    let kept = false;
    listeners.determining({ id, url, filename: "report.zip", referrer: "" }, () => (kept = true));
    await settle();
    return kept;
  };
  assert.ok(await click(71, "https://dl.excluded.test"), "excluded site");
  assert.ok(await click(72, "https://paused.test"), "paused site");
  assert.deepEqual(natives(calls), []);
  assert.deepEqual(notices(calls).map((n) => n.why), ["site"], "a pause stays silent");
  assert.ok(!(await click(73, "https://other.test")), "same file from another page");
  assert.ok(!(await click(74, undefined)), "never guess from the active tab");
  assert.ok(!(await click(75, "https://paused.test", true)), "another window's private navigation");
  assert.deepEqual(natives(calls).map((m) => m.referrer), ["", "", ""]);
  ok("#1049, #2741 Chromium: site settings apply to links without a referrer");
}

// Paused from the toolbar button: nothing is taken until it is on again.
{
  const { api, calls, listeners, store } = fakeApi({ firefox: false });
  load(api, false);
  const send = (m) => new Promise((r) => listeners.message(m, { id: "ours" }, (v) => r(JSON.parse(JSON.stringify(v)))));
  const state = await send({ type: "state" });
  assert.deepEqual([state.connected, state.app, state.paused], [true, "0.2.5", false]);
  await send({ type: "pause", paused: true });
  assert.equal(store.paused, true);
  let suggested = false;
  listeners.determining({ id: 60, url: "https://x/a.zip", filename: "a.zip" }, () => (suggested = true));
  await settle();
  assert.ok(suggested && natives(calls).length === 0);
  assert.ok(calls.some((c) => c[0] === "badge" && c[1] === "II"));
  await send({ type: "exclude-site", host: "files.test" });
  assert.ok(natives(calls).some((m) => m.excludeSite === "files.test"));
  ok("the popup: state, pause, never this site");
}

// Options → General → Keys: the host tells the extension which key leaves a download to the
// browser, and the popup's `state` answer gives it to the hint. An older host that doesn't say
// (or says an unknown key) keeps Alt, as before the choice.
{
  const asked = async (bypassKey) => {
    const opts = bypassKey === undefined ? {} : { rules: { bypassKey } };
    const { api, listeners, store } = fakeApi(opts);
    load(api, false);
    const send = (m) => new Promise((r) => listeners.message(m, { id: "ours" }, (v) => r(JSON.parse(JSON.stringify(v)))));
    const state = await send({ type: "state" });
    return { state, stored: store.rules };
  };
  let got = await asked("Delete");
  assert.equal(got.stored.bypassKey, "Delete", "the host's key is kept with the rules");
  assert.equal(got.state.bypassKey, "Delete", "and sent to the popup");
  got = await asked("Del");
  assert.equal(got.stored.bypassKey, "Delete", "the key's other label is normalised");
  assert.equal(got.state.bypassKey, "Delete");
  got = await asked("Cmd");
  assert.equal(got.stored.bypassKey, "Alt", "the old Cmd key falls back to Alt");
  assert.equal(got.state.bypassKey, "Alt");
  got = await asked("bogus");
  assert.equal(got.stored.bypassKey, "Alt", "an unknown key falls back to Alt");
  assert.equal(got.state.bypassKey, "Alt");
  got = await asked();
  assert.equal(got.stored.bypassKey, "Alt", "a host before the setting says Alt");
  assert.equal(got.state.bypassKey, "Alt");
  ok("Options' bypass key reaches the stored rules and the popup; an older host means Alt");
}

// The popup's hint uses the key the background gives it (Options → General → Keys), not always
// Alt: `popup_alt` has a $key$ placeholder filled from `state`.
{
  const en = JSON.parse(readText("../../extension/_locales/en/messages.json"));
  const getMessage = (key, subs = []) => {
    const m = en[key];
    if (!m) return "";
    let text = m.message;
    for (const [name, ph] of Object.entries(m.placeholders || {})) text = text.replaceAll(`$${name}$`, subs[Number(ph.content.slice(1)) - 1] ?? "");
    return text;
  };
  const t = (key, ...subs) => getMessage(key, subs) || key;
  const popup = readText("../../extension/popup.js");
  const at = popup.indexOf("async function show()");
  const body = popup.slice(at, popup.indexOf("\n}\n", at) + 2);
  assert.ok(body.includes('$("popup-alt").textContent = t("popup_alt"'), "the hint is filled from the state");
  assert.ok(body.includes("bypass_key_delete"), "the key name comes from this extension's locales");
  for (const key of ["Alt", "Ctrl", "Shift", "Delete"]) assert.ok(en[`bypass_key_${key.toLowerCase()}`], `a name for ${key}`);
  const hint = async (bypassKey) => {
    const els = new Proxy({}, { get: (o, k) => (o[k] ??= { hidden: true, textContent: "", title: "", href: "", checked: false, disabled: false, classList: { add() {}, remove() {} }, dataset: {} }) });
    const run = new Function("t", "$", "ask", "HELP", "showDeclined", "renderRemotes", "currentTab", "showSitePause", "showExcluded", "showMedia", "showImages", "showQualities", "document", `${body}\nreturn show();`);
    await run(
      t,
      (id) => els[id],
      async () => ({ connected: true, app: "0.2.5", paused: false, declined: null, remotes: [], remote: null, bypassKey }),
      "https://help.test/browser-help.html",
      () => {}, () => {}, async () => null, async () => {}, async () => {}, async () => {}, () => {}, () => {},
      { body: { dataset: { tab: "downloads" } } },
    );
    return els["popup-alt"].textContent;
  };
  assert.equal(await hint("Ctrl"), "Hold Ctrl while clicking a link to let the browser download it.");
  assert.equal(await hint("Delete"), "Hold Del/Delete while clicking a link to let the browser download it.");
  assert.equal(await hint("Shift"), "Hold Shift while clicking a link to let the browser download it.");
  assert.equal(await hint(undefined), "Hold Alt while clicking a link to let the browser download it.");
  ok("the popup's Alt hint names the key chosen in Options");
}

// Developer tracing: `mdmDebug` is off by default; when set in storage, the rules pass and the
// console handle are logged without changing what the extension decides.
{
  const logs = [];
  const loggingConsole = {
    log: (...a) => logs.push(a.map(String).join(" ")),
    warn: quietConsole.warn,
    error: quietConsole.error,
  };
  const { api, listeners } = fakeApi({ rules: { types: "ZIP", capture: true, opened: true, bypassKey: "Delete" } });
  await api.storage.local.set({ mdmDebug: true });
  const ctx = load(api, false, { console: loggingConsole });
  await settle();
  assert.equal(ctx.__mdmDebugState().mdmDebug, true, "the flag is read from storage");
  await new Promise((r) => listeners.message({ type: "state" }, { id: "ours" }, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.ok(logs.some((l) => l.startsWith("[mdm:host-rules]")), "the host's rules reply is traced");
  assert.ok(logs.some((l) => l.startsWith("[mdm:rules-stored]")), "the stored rules are traced");
  await new Promise((r) =>
    listeners.message({ type: "rules", away: true }, { id: "ours", frameId: 0, url: "https://x.test/", tab: { id: 3 } }, (v) => r(JSON.parse(JSON.stringify(v)))),
  );
  assert.ok(logs.some((l) => l.startsWith("[mdm:rules-question]")), "a page's rules question is traced in the worker too");
  assert.equal(ctx.__mdmDebugState().rules.bypassKey, "Delete", "tracing doesn't change the rules");
  const quiet = [];
  const quietApi = fakeApi({ rules: { types: "ZIP", capture: true, opened: true, bypassKey: "Delete" } }).api;
  const quietCtx = load(quietApi, false, { console: { ...loggingConsole, log: (...a) => quiet.push(a.join(" ")) } });
  await settle();
  assert.equal(quietCtx.__mdmDebugState().mdmDebug, false, "the flag defaults off");
  assert.equal(quiet.length, 0, "no trace without the flag");
  ok("opt-in tracing shows the rules pass without changing it");
}
// No trace, and not the console handle either, holds an address, a site or a file name.
{
  const logs = [];
  const page = { id: "ours", url: "https://private-page.test/list?token=s3cret", frameId: 0, tab: { id: 3, url: "https://private-page.test/list?token=s3cret" } };
  const { api, listeners } = fakeApi({ firefox: false, rules: { types: "ZIP", capture: true, opened: true, bypassKey: "Ctrl", excludedSites: "private-site.test", excludedAddresses: ["https://private-address.test/x"] } });
  await api.storage.local.set({ mdmDebug: true });
  const ctx = load(api, false, { console: { ...quietConsole, log: (...a) => logs.push(JSON.stringify(a)) } });
  await settle();
  const send = (m) => new Promise((r) => listeners.message(m, page, r));
  const file = (id, url, referrer) => listeners.determining({ id, url, referrer, filename: "private-name.zip" }, () => {});
  await send({ type: "rules", away: true });
  await send({ type: "bypass", url: "https://private-link.test/a.zip?token=s3cret" });
  file(110, "https://private-link.test/a.zip?token=s3cret", page.url);
  await settle();
  await send({ type: "bypass", url: "https://private-link.test/check?token=s3cret" });
  file(111, "https://private-link.test/b.zip", "https://private-link.test/check?token=s3cret");
  await settle();
  await send({ type: "plain-click", url: "https://private-link.test/c.zip?token=s3cret" });
  file(112, "https://private-link.test/c.zip?token=s3cret", page.url);
  await settle();
  listeners.focusChanged(-1);
  listeners.focusChanged(1);
  await settle();
  for (const tag of ["download-left", "bypass-message", "plain-click", "rules-question", "focus-change"]) assert.ok(logs.some((l) => l.includes(`[mdm:${tag}]`)), `${tag} is traced`);
  const all = [...logs, JSON.stringify(ctx.__mdmDebugState())].join("\n");
  assert.ok(!/https?:|private-|s3cret|\.test/.test(all), "no address in a trace or the console handle");
  ok("tracing holds no address, site or file name");
}

// #404: "Never take downloads from <site>" says it worked, and its Undo takes the site off the
// excluded sites again; the popup opened later on that site knows it is excluded. A site excluded
// by a pattern of Options' own is said excluded, without Undo (the app would keep the pattern).
{
  const rules = { excludedSites: "*.update.microsoft.com" };
  // As the app: the host name added (once), or taken off by its own name only.
  const reply = (m) => {
    const sites = rules.excludedSites.split(/\s+/).filter(Boolean);
    if (m.excludeSite && !sites.includes(m.excludeSite)) rules.excludedSites = [...sites, m.excludeSite].join(" ");
    if (m.includeSite) rules.excludedSites = sites.filter((p) => p.toLowerCase() !== m.includeSite.toLowerCase()).join(" ");
    return { ok: true };
  };
  const { api, calls, listeners } = fakeApi({ firefox: false, rules, reply });
  load(api, false);
  const send = (m) => new Promise((r) => listeners.message(m, { id: "ours" }, (v) => r(JSON.parse(JSON.stringify(v)))));
  await settle();
  assert.deepEqual(await send({ type: "site-excluded", host: "files.test" }), { excluded: false, undo: false });
  assert.deepEqual(await send({ type: "exclude-site", host: "files.test" }), { ok: true });
  assert.deepEqual(await send({ type: "site-excluded", host: "files.test" }), { excluded: true, undo: true });
  // Its downloads stay with the browser now.
  let suggested = false;
  listeners.determining({ id: 61, url: "https://files.test/a.zip", filename: "a.zip" }, () => (suggested = true));
  await settle();
  assert.ok(suggested && !natives(calls).some((m) => m.url === "https://files.test/a.zip"), "excluded: left to the browser");
  // Undo: the host goes to the app, the site's downloads come back.
  assert.deepEqual(await send({ type: "include-site", host: "files.test" }), { ok: true });
  assert.ok(natives(calls).some((m) => m.includeSite === "files.test"));
  assert.deepEqual(await send({ type: "site-excluded", host: "files.test" }), { excluded: false, undo: false });
  listeners.determining({ id: 62, url: "https://files.test/b.zip", filename: "b.zip" }, () => {});
  await settle();
  assert.ok(natives(calls).some((m) => m.url === "https://files.test/b.zip"), "taken again after Undo");
  // Excluded by Options' own pattern: said so, no Undo.
  assert.deepEqual(await send({ type: "site-excluded", host: "dl.update.microsoft.com" }), { excluded: true, undo: false });
  // An app that can't take it back (an older one): Undo says it didn't work.
  const old = fakeApi({ firefox: false, reply: (m) => (m.includeSite ? { ok: false, why: "refused" } : { ok: true }) });
  load(old.api, false);
  const ask = (m) => new Promise((r) => old.listeners.message(m, { id: "ours" }, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await ask({ type: "include-site", host: "files.test" }), { ok: false });
  ok("#404 the popup: never this site, said, and its Undo");
}

// An app older than the extension: still connected, with a nudge to update it.
{
  const { api, store, listeners } = fakeApi({ firefox: false, rules: { version: "0.1.0" } });
  load(api, false);
  listeners.startup();
  await settle();
  assert.equal(store.status && store.status.why, "update-app");
  assert.equal(store.status.app, "0.1.0");
  ok("an older app: update-app");
}

// Only a bug-fix version apart (the store publishing the add-on first): no nudge, no update exists.
{
  const { api, store, listeners } = fakeApi({ firefox: false, rules: { version: "0.2.4" } });
  load(api, false);
  listeners.startup();
  await settle();
  assert.notEqual(store.status && store.status.why, "update-app");
  ok("a bug-fix version behind: no update-app");
}

// The version: the same table tools/release/version.py and crates/version are tested against
// (version-cases.json). Chromium and Safari read `version_name`; Firefox, the number decoded.
{
  const cases = JSON.parse(readText("../../tools/release/version-cases.json"));
  const { api } = fakeApi({ firefox: true });
  const g = load(api, true);
  for (const row of cases.rows) {
    assert.equal(g.displayVersion({ version: row.addon }), row.display, `Firefox: ${row.addon}`);
    const named = row.addon_name ? { version: row.addon, version_name: row.addon_name } : { version: row.addon };
    assert.equal(g.displayVersion(named), row.display, `Chromium: ${row.addon}`);
  }
  ok("the add-on's version reads back as the app's (version-cases.json)");
}

// What the add-on sends and shows: the display version, from either manifest.
for (const [firefox, manifest] of [
  [true, { version: "0.5.65535.1" }],
  [false, { version: "0.5.65535.1", version_name: "0.6.0-pre.1" }],
]) {
  const { api, store, listeners, calls } = fakeApi({ firefox, manifest, rules: { version: "0.6.0-pre.1" } });
  load(api, firefox);
  listeners.startup();
  await settle();
  const sent = calls.filter((c) => c[0] === "native").map((c) => c[2]);
  assert.ok(sent.length && sent.every((m) => m.v === "0.6.0-pre.1"), "v: the display version");
  assert.notEqual(store.status && store.status.why, "update-app", "a 0.6.0-pre.1 app with its own add-on");
  ok(`${firefox ? "Firefox" : "Chromium"}: a pre-release add-on says 0.6.0-pre.1`);
}

// A pre-release add-on and the release before it (0.5.2, the app's latest release): no nudge, there
// is nothing to update to; an app older than that release still gets it.
for (const [app, nudged] of [["0.5.2", false], ["0.4.1", true], ["0.6.0", false], ["0.6.0-pre.1", false]]) {
  const { api, store, listeners } = fakeApi({ firefox: false, manifest: { version: "0.5.65535.1", version_name: "0.6.0-pre.1" }, rules: { version: app } });
  load(api, false);
  listeners.startup();
  await settle();
  assert.equal(store.status && store.status.why === "update-app", nudged, `app ${app}`);
}
ok("a pre-release add-on nudges only an app older than the latest release");

// Files the browser would open (a PDF): a session rule makes them downloads, for the listed types
// only; none when the app says not to.
{
  const { api, calls } = fakeApi({ firefox: false, types: "PDF MP3 ZIP" });
  load(api, false);
  await settle();
  const rule = calls.filter((c) => c[0] === "dnr").pop()[1];
  const values = rule.addRules[0].condition.responseHeaders[0].values;
  assert.ok(values.includes("application/pdf*") && values.includes("audio/mpeg*"));
  assert.ok(!values.some((v) => v.startsWith("video/mp4")), "MP4 not listed");
  // #1087: one a page shows in a frame, an <embed> or an <object> too, never one its script
  // fetches (the page's own viewer reads it).
  assert.deepEqual(rule.addRules[0].condition.resourceTypes, ["main_frame", "sub_frame", "object"]);
  // Options' excluded sites keep opening in the browser, with their subdomains whether written
  // with *. or not (#1049), and so do the files their pages lead to on another host.
  const ex = fakeApi({ firefox: false, types: "PDF", rules: { excludedSites: "*.docs.test files.test:8080 docs.test" } });
  load(ex.api, false);
  await settle();
  const added = ex.calls.filter((c) => c[0] === "dnr").pop()[1].addRules;
  assert.equal(added.length, 2, "user exclusions share one header rule; Drive's print path has its own exception");
  const preview = added.find((rule) => rule.action.type === "allow");
  assert.ok(preview.priority > added[0].priority);
  assert.deepEqual(preview.condition.resourceTypes, added[0].condition.resourceTypes);
  assert.deepEqual(added[0].condition.excludedRequestDomains, ["docs.test", "files.test"]);
  assert.deepEqual(added[0].condition.excludedInitiatorDomains, ["docs.test", "files.test"]);
  const off = fakeApi({ firefox: false, rules: { opened: false } });
  load(off.api, false);
  await settle();
  assert.deepEqual(off.calls.filter((c) => c[0] === "dnr").pop()[1].addRules, []);
  ok("opened types: the session rule follows the app's list");
}

// File types uses the same wildcards for a file opened in a tab as for an attachment.
{
  const chromium = fakeApi({ firefox: false, types: "pD* MP* TIF*" });
  load(chromium.api, false);
  await settle();
  const rule = chromium.calls.filter((c) => c[0] === "dnr").at(-1)[1].addRules.find((r) => r.action.type === "modifyHeaders");
  assert.ok(rule, "wildcards matching browser-opened files need a session rule");
  const values = rule.condition.responseHeaders[0].values;
  assert.ok(values.includes("application/pdf*") && values.includes("audio/mpeg*") && values.includes("video/mp4*"));
  assert.equal(values.filter((v) => v === "image/tiff*").length, 1, "TIF and TIFF share one MIME type");
  assert.ok(!values.includes("audio/ogg*"), "OGG not listed");
  ok("Chromium: wildcards select only matching browser-opened file types");
}

// #2619: Chromium 123 to 127 (and the browsers built on them) accept a session rule's
// response header conditions and drop them unread, so the opened-types rule ("Content-Disposition:
// attachment" for a PDF's answer) matched every page load and each page opened became a download
// of itself ("download.htm"). The rule is set from 128 on only, whatever the browser calls itself;
// before, those files open in the browser, as without the rule, and a rule an older add-on left in
// the session is taken away.
{
  // A browser's DNR as Chromium 123 to 127 run it: the rule is taken, its header conditions ignored.
  const pageBecomesDownload = (rules, answer) =>
    rules.some((r) => r.action.type === "modifyHeaders" && r.condition.resourceTypes.includes(answer.type));
  const page = { type: "main_frame", url: "https://www.crxsoso.com/", contentType: "text/html; charset=utf-8" };
  for (const [what, navigator, honoured] of [
    ["Chromium 127's client hints", { userAgent: "Mozilla/5.0 Chrome/127.0.0.0 Safari/537.36", userAgentData: { brands: [{ brand: "Chromium", version: "127" }, { brand: "Google Chrome", version: "127" }] } }, false],
    ["a fork on Chromium 123 under its own brand", { userAgent: "Mozilla/5.0 Chrome/123.0.0.0 Safari/537.36 QIHU 360EE", userAgentData: { brands: [{ brand: "Not A(Brand", version: "99" }, { brand: "Chromium", version: "123" }] } }, false],
    ["Chrome 109 (no header conditions at all)", { userAgent: "Mozilla/5.0 (Windows NT 6.1) Chrome/109.0.5414.120 Safari/537.36", userAgentData: { brands: [{ brand: "Chromium", version: "109" }] } }, false],
    ["only a User-Agent, Chrome 125", { userAgent: "Mozilla/5.0 Chrome/125.0.6422.60 Safari/537.36" }, false],
    ["neither says", { userAgent: "UA" }, false],
    ["Chromium 128", { userAgent: "Mozilla/5.0 Chrome/128.0.0.0 Safari/537.36", userAgentData: { brands: [{ brand: "Chromium", version: "128" }] } }, true],
    ["only a User-Agent, Chrome 140", { userAgent: "Mozilla/5.0 Chrome/140.0.0.0 Safari/537.36" }, true],
    ["Edge 142", { userAgent: "Mozilla/5.0 Chrome/142.0.0.0 Safari/537.36 Edg/142.0.0.0", userAgentData: { brands: [{ brand: "Microsoft Edge", version: "142" }, { brand: "Chromium", version: "142" }] } }, true],
  ]) {
    const { api, calls, listeners } = fakeApi({ firefox: false, types: "PDF MP3 ZIP" });
    // A rule an older add-on set in this browser session (session rules outlive its worker).
    api.declarativeNetRequest.getSessionRules = async () => [{ id: 1 }, { id: 2 }];
    load(api, false, { navigator });
    await settle();
    const last = calls.filter((c) => c[0] === "dnr").pop();
    assert.ok(last, `${what}: the session rules are set`);
    assert.deepEqual(last[1].removeRuleIds, [1, 2], `${what}: the old rules go`);
    assert.equal(last[1].addRules.length > 0, honoured, `${what}: the opened-types rule ${honoured ? "set" : "not set"}`);
    if (!honoured) assert.equal(pageBecomesDownload(last[1].addRules, page), false, `${what}: a page stays a page`);
    // A PDF the browser downloads anyway (its server's attachment) is still MDM's, named as the
    // browser named it: never a guess from its address once the rule isn't there.
    const before = natives(calls).length;
    listeners.determining({ id: 900, url: "https://cdn.test/f/report.pdf", finalUrl: "https://cdn.test/f/report.pdf", filename: "report.pdf", mime: "application/pdf", referrer: "https://site.test/", totalBytes: 1 << 20 }, () => {});
    await settle();
    const sent = natives(calls).slice(before);
    assert.equal(sent.length, 1, `${what}: the PDF offered`);
    assert.equal(Boolean(sent[0].nameGuessed), honoured, `${what}: named after its address only when the rule made it a download`);
  }
  ok("opened types: no session rule where Chromium drops header conditions (before 128), so pages stay pages (#2619)");
}

// #948: the rule leaves an attachment alone (its server's name stays the browser's). A file it
// made a download, which Chromium then names after its address (`main.mkv`, an inline answer's own
// name dropped with the header), goes to MDM as only a guess: MDM names it from the server's answer.
// A name of the browser's own, or a type the rule doesn't take, stays a name.
{
  const { api, calls, listeners } = fakeApi({ firefox: false, types: "MKV MP4 ZIP" });
  load(api, false);
  await settle();
  const rule = calls.filter((c) => c[0] === "dnr").pop()[1].addRules[0];
  assert.deepEqual(rule.condition.excludedResponseHeaders, [{ header: "content-disposition", values: ["attachment*"] }]);
  let id = 300;
  const offered = async (item) => {
    const before = natives(calls).length;
    listeners.determining({ id: id++, referrer: "https://site.test/watch", totalBytes: 1 << 20, ...item }, () => {});
    await settle();
    const sent = natives(calls).slice(before);
    assert.equal(sent.length, 1, `offered: ${JSON.stringify(item)}`);
    return sent[0];
  };
  for (const [url, filename, mime] of [
    ["https://cdn.test/v/9f3/main.mkv?token=a1", "C:\\dl\\main.mkv", "video/x-matroska"],
    ["https://cdn.test/v/9f3/MAIN.mp4", "main.mp4", "video/mp4"],
    // No extension in the address: the browser adds the type's.
    ["https://cdn.test/v/stream", "stream.mp4", "video/mp4"],
  ]) {
    const m = await offered({ url, finalUrl: url, filename, mime });
    assert.equal(m.nameGuessed, true, url);
    assert.equal(m.filename, filename.split("\\").pop(), "still sent, for Options' file types");
  }
  for (const [url, filename, mime] of [
    // An attachment's own name, or a link's `download` name.
    ["https://cdn.test/v/9f3/main.mkv", "Real Movie (2024).mkv", "video/x-matroska"],
    // Not a type the rule makes a download.
    ["https://cdn.test/f/main.zip", "main.zip", "application/zip"],
  ]) {
    const m = await offered({ url, finalUrl: url, filename, mime });
    assert.equal(m.nameGuessed, undefined, url);
    assert.equal(m.filename, filename);
  }
  ok("#948 Chromium: a name only the address gave is sent as a guess; the rule keeps attachments");
}

// #2715: a browser's name that says nothing (a long hash) gives way to its page's title: the
// hand-off marks it a guess and sends the title, so MDM names it from the server's answer, or the
// title when that names nothing, instead of saving the hash.
{
  const tab = { id: 5, url: "https://watch.test/film", title: "The Real Film | Watch", incognito: false };
  const { api, calls, listeners } = fakeApi({ firefox: false, types: "MKV", tabs: { 5: tab } });
  load(api, false);
  await settle();
  const hash = "5664c3610ae92f1b9c0a3dc88d94ece2";
  const other = "0123456789abcdef0123456789abcdef";
  const urlOf = (h) => `https://cdn.test/v/${h}.mkv`;
  const offered = async (item) => {
    const before = natives(calls).length;
    listeners.determining({ id: 500 + before, referrer: tab.url, totalBytes: 1 << 20, ...item }, () => {});
    await settle();
    const sent = natives(calls).slice(before);
    assert.equal(sent.length, 1, `offered: ${JSON.stringify(item)}`);
    return sent[0];
  };
  // No `startedFrom`: the tab it was started in names it.
  const guessed = await offered({ url: urlOf(hash), finalUrl: urlOf(hash), filename: `${hash}.mkv`, mime: "video/x-matroska", tabId: 5 });
  assert.equal(guessed.nameGuessed, true, "the hash is only the address's guess");
  assert.equal(guessed.title, "The Real Film", "the page's title goes with it");
  assert.equal(guessed.filename, `${hash}.mkv`, "still sent, for Options' file types");
  assert.equal(guessed.pageUrl, "https://watch.test/film", "its page goes too");
  // `startedFrom` has the page (a main-frame load): the tab's title still names it.
  listeners.beforeRequest({ requestId: "d1", method: "GET", url: urlOf(other), tabId: 5, originUrl: tab.url, type: "main_frame" });
  await settle();
  const seen = await offered({ url: urlOf(other), finalUrl: urlOf(other), filename: `${other}.mkv`, mime: "video/x-matroska", tabId: 5 });
  assert.equal(seen.nameGuessed, true, "the hash is only the address's guess");
  assert.equal(seen.title, "The Real Film", "the title goes even when the load was seen");
  assert.equal(seen.pageUrl, "https://watch.test/film", "its page goes too");
  // Words run together are a name, not a hash: it stays, and no title goes with it.
  const words = "TheLordOfTheRingsExtendedEdition";
  // (The server's name for it, not the address's: an address's own name is always a guess, #948.)
  const long = await offered({ url: "https://cdn.test/v/get/7.mkv", finalUrl: "https://cdn.test/v/get/7.mkv", filename: `${words}.mkv`, mime: "video/x-matroska", tabId: 5 });
  assert.equal(long.nameGuessed, undefined, "a long name of words is the file's own");
  assert.equal(long.title, undefined, "no title for a name that says something");
  assert.equal(long.filename, `${words}.mkv`);
  const own = await offered({ url: "https://cdn.test/v/real.mkv", finalUrl: "https://cdn.test/v/real.mkv", filename: "Real Film (2024).mkv", mime: "video/x-matroska", tabId: 5 });
  assert.equal(own.nameGuessed, undefined, "a name of its own stays");
  assert.equal(own.title, undefined, "no title needed");
  assert.equal(own.filename, "Real Film (2024).mkv");
  ok("#2715 a hash-named browser download is named by its page's title");
}

// Right-click → Download with Mister Download Manager: handed over as an explicit request, so
// the host takes any link (an .html page here); a failure opens the help page's section.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  await listeners.menu({ menuItemId: "mdm-link", linkUrl: "https://x/page.html", pageUrl: "https://x/" }, { incognito: false });
  await settle();
  const [m] = natives(calls);
  assert.deepEqual([m.url, m.explicit, m.referrer], ["https://x/page.html", true, "https://x/"]);
  await listeners.menu({ menuItemId: "mdm-all", pageUrl: "https://x/" }, { id: 1, incognito: false });
  await settle();
  assert.deepEqual(natives(calls)[1].links, ["https://x/1.zip", "https://x/2.zip"]);
  const failing = fakeApi({ firefox: false, reply: { ok: false, why: "not-running" } });
  load(failing.api, false);
  await failing.listeners.menu({ menuItemId: "mdm-link", linkUrl: "https://x/a.zip", pageUrl: "https://x/" }, {});
  await settle();
  assert.ok(failing.calls.some((c) => c[0] === "openTab" && c[1].endsWith("#not-running")));
  // #2025: right-click Download with MDM on a magnet link sends it explicitly even with torrents off.
  const magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Show";
  const offTorrents = fakeApi({ firefox: false, rules: { torrents: false } });
  load(offTorrents.api, false);
  await offTorrents.listeners.menu({ menuItemId: "mdm-link", linkUrl: magnet, pageUrl: "https://x/" }, { incognito: true });
  await settle();
  const [magMsg] = natives(offTorrents.calls).filter((x) => x.url);
  assert.deepEqual([magMsg.url, magMsg.explicit, magMsg.private], [magnet, true, true]);
  await failing.listeners.menu({ menuItemId: "mdm-link", linkUrl: magnet, pageUrl: "https://x/" }, {});
  await settle();
  assert.equal(failing.calls.filter((c) => c[0] === "openTab" && c[1].endsWith("#not-running")).length, 2);
  ok("context menus: explicit links, magnet links, a page's links, failures explained");
}

// A page's links past what the host takes in one message (1 MB, crates/ipc MAX_MESSAGE): sent in
// parts, each under it as every browser writes it, in order, each with the page's referrer and
// Inline SVG links expose an animated href object. Resolve its value against the element's base.
{
  const baseURI = "https://site.test/maps/";
  const svg = (baseVal) => ({ href: { baseVal }, baseURI });
  const a = svg("../map.zip");
  const b = svg("cover.png");
  const links = [a, b, { href: "https://site.test/map.zip" }, svg("mailto:me@example.org"), svg("http://[")];
  const document = { baseURI, querySelectorAll: (q) => q === "a[*|href]" ? links : [] };
  const getSelection = () => ({ rangeCount: 1, containsNode: (el) => el === a });
  const g = load(fakeApi({ firefox: false }).api, false, { document, getSelection });
  assert.deepEqual([...g.pageLinks(false)], ["https://site.test/map.zip", baseURI + "cover.png"]);
  assert.deepEqual([...g.pageLinks(true)], ["https://site.test/map.zip"]);
  assert.deepEqual([...g.pageImages()].map((i) => i.url), [baseURI + "cover.png"]);
  ok("#2676, #1781: inline SVG links resolve like HTML links in the page and selection");
}

// An SVG link with xlink:href only, the form before SVG 2: [href] doesn't match an attribute in a
// namespace, [*|href] matches both, and baseVal gives href first, then xlink:href.
{
  const baseURI = "https://site.test/maps/";
  const svg = (attrs) => ({ attrs, href: { baseVal: attrs.href ?? attrs["xlink:href"] ?? "" }, baseURI });
  const old = svg({ "xlink:href": "../old.zip" });
  const picture = svg({ "xlink:href": "old.png" });
  const both = svg({ href: "new.png", "xlink:href": "older.png" });
  const links = [old, picture, both, svg({})];
  const document = {
    baseURI,
    querySelectorAll: (q) => links.filter(({ attrs }) =>
      (q === "a[href]" && "href" in attrs) || (q === "a[*|href]" && ("href" in attrs || "xlink:href" in attrs))),
  };
  const getSelection = () => ({ rangeCount: 1, containsNode: (el) => el === old || el === picture });
  const g = load(fakeApi({ firefox: false }).api, false, { document, getSelection });
  assert.deepEqual([...g.pageLinks(false)], ["https://site.test/old.zip", baseURI + "old.png", baseURI + "new.png"]);
  assert.deepEqual([...g.pageLinks(true)], ["https://site.test/old.zip", baseURI + "old.png"]);
  assert.deepEqual([...g.pageImages()].map((i) => i.url), [baseURI + "old.png", baseURI + "new.png"]);
  assert.deepEqual([...g.pageImages(true)].map((i) => i.url), [baseURI + "old.png"]);
  ok("#2676, #1781: SVG links with xlink:href only are collected too");
}

// Download all links (#2676): the page's script collects its web links and its magnet links
// (Link grabber lists both), each once, and leaves out the rest (mailto:, javascript:).
{
  const { api } = fakeApi({ firefox: false });
  const hrefs = [
    "https://x.example/a.zip",
    "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Show",
    "mailto:me@x.example",
    "javascript:void(0)",
    "ftp://x.example/b.iso",
    "https://x.example/a.zip",
  ];
  const document = {
    querySelectorAll: (q) => (q === "a[*|href]" ? hrefs.map((href) => ({ href })) : []),
  };
  const g = load(api, false, { document, getSelection: () => ({ rangeCount: 0 }) });
  assert.deepEqual([...g.pageLinks(false)], [hrefs[0], hrefs[1], hrefs[4]]);
  ok("Download all links: web and magnet links, each once");
}

// cookies and its place in the list; a list exactly at the limit still goes whole, without
// parts, as before.
{
  const MAX = 1 << 20;
  // As the host counts: the bytes of the message's JSON in UTF-8.
  const bytes = (m) => Buffer.byteLength(JSON.stringify(m), "utf8");
  const { api } = fakeApi({ firefox: false });
  const g = load(api, false);
  assert.equal(vm.runInContext("MESSAGE_MAX", g), MAX, "the host's limit (crates/ipc MAX_MESSAGE)");
  // wireSize: JSON.stringify's UTF-8, plus what Chromium (< DEL U+2028 U+2029) and Safari's
  // helper (/) escape: never less than any of them writes.
  assert.equal(g.wireSize({ a: "plain text, é, ✓, 😀" }), bytes({ a: "plain text, é, ✓, 😀" }));
  assert.equal(g.wireSize("a/b"), bytes("a/b") + 1);
  assert.equal(g.wireSize("<\u007f\u2028\u2029"), 2 + 4 * 6);
  assert.equal(g.wireSize("\ud800"), bytes("\ud800"), "a lone surrogate, escaped by JSON.stringify");
  // Cut in order, every part's message within the limit, nothing lost or doubled.
  const base = { referrer: "https://x.test/files/", cookies: "sid=1", private: false, userAgent: "UA", brands: [], v: "1", linksPart: { batch: "b", index: 256, count: 256 } };
  const many = Array.from({ length: 5000 }, (_, k) => `https://x.test/files/${"d".repeat(k % 300)}/file${k}.zip`);
  // The script's arrays are of its own realm: compared as plain copies.
  const cutAt = (...a) => JSON.parse(JSON.stringify(g.linkParts(...a)));
  const { parts, left } = cutAt(base, many, 100000);
  assert.ok(parts.length > 5);
  assert.deepEqual(parts.flat(), many);
  assert.equal(left.length, 0);
  for (const links of parts) assert.ok(g.wireSize({ ...base, links }) <= 100000);
  // Each part as full as the next link allows.
  for (let k = 0; k + 1 < parts.length; k++) assert.ok(g.wireSize({ ...base, links: [...parts[k], parts[k + 1][0]] }) > 100000);
  // A link too long to go even alone is left out, the others go.
  const huge = `https://x.test/${"x".repeat(100000)}`;
  const cut = cutAt(base, ["https://x.test/a.zip", huge, "https://x.test/b.zip"], 100000);
  assert.deepEqual([cut.parts, cut.left], [[["https://x.test/a.zip", "https://x.test/b.zip"]], [huge]]);
  // Exactly at the limit: one part; a byte more: two.
  const exact = cutAt(base, ["https://x.test/a"], g.wireSize({ ...base, links: ["https://x.test/a"] }));
  assert.equal(exact.parts.length, 1);
  const over = cutAt(base, ["https://x.test/a", "https://x.test/b"], g.wireSize({ ...base, links: ["https://x.test/a", "https://x.test/b"] }) - 1);
  assert.deepEqual(over.parts, [["https://x.test/a"], ["https://x.test/b"]]);
  ok("a page's links: measured as browsers write them, cut in order within the limit");
}

// Through the right-click menu: a page whose links' message would be exactly 1 MB goes as one
// message, as before (an older app knows nothing else); one byte more, in two parts; 30,000 long
// links (7 MB) in parts the host takes, as one list.
{
  const MAX = 1 << 20;
  const bytes = (m) => Buffer.byteLength(JSON.stringify(m), "utf8");
  // The message the menu sends for `links`, as background.js stamps it (fakeApi's browser).
  const message = (links) => ({ links, referrer: "https://x.test/files/", cookies: "sid=1", private: false, userAgent: "UA", brands: ["Chromium", "Brave"], v: "0.2.5" });
  const probe = load(fakeApi({ firefox: false }).api, false);
  const filler = (n) => `https://x.test/${"f".repeat(n)}`;
  const fixed = Array.from({ length: 2000 }, (_, k) => `https://x.test/files/file${k}.zip`);
  const room = MAX - probe.wireSize(message([...fixed, filler(0)]));
  const atLimit = [...fixed, filler(room)];
  assert.equal(probe.wireSize(message(atLimit)), MAX);
  const run = async (links, reply) => {
    const f = fakeApi({ firefox: false, pageLinks: links, ...(reply ? { reply } : {}) });
    load(f.api, false);
    // Its start's own asking for the rules done first.
    await settle();
    await f.listeners.menu({ menuItemId: "mdm-all", pageUrl: "https://x.test/files/", frameId: 0 }, { id: 1, incognito: false });
    await settle();
    return { sent: natives(f.calls), tabs: f.calls.filter((c) => c[0] === "openTab").map((c) => c[1]), store: f.store };
  };
  let { sent, tabs } = await run(atLimit);
  assert.equal(sent.length, 1);
  assert.equal(sent[0].linksPart, undefined, "whole, as before");
  assert.equal(probe.wireSize(sent[0]), MAX, "at the limit as the widest browser writes it");
  assert.ok(bytes(sent[0]) <= MAX);
  assert.deepEqual(tabs, []);
  ({ sent, tabs } = await run([...fixed, filler(room + 1)]));
  assert.equal(sent.length, 2);
  assert.deepEqual(sent.map((m) => [m.linksPart.index, m.linksPart.count]), [[0, 2], [1, 2]]);
  assert.equal(sent[0].linksPart.batch, sent[1].linksPart.batch);
  assert.deepEqual(sent.flatMap((m) => m.links), [...fixed, filler(room + 1)]);
  // 30,000 links of about 240 characters: parts within the limit, in order, one batch, each
  // with the page's context; nothing to explain.
  const long = Array.from({ length: 30000 }, (_, k) => `https://x.test/files/${"d".repeat(200)}/file${k}.zip?seed=${k}`);
  ({ sent, tabs } = await run(long));
  assert.ok(sent.length >= 7, `${sent.length} parts`);
  assert.deepEqual(sent.flatMap((m) => m.links), long);
  assert.deepEqual(sent.map((m) => m.linksPart.index), [...sent.keys()]);
  assert.ok(sent.every((m) => m.linksPart.count === sent.length && m.linksPart.batch === sent[0].linksPart.batch));
  assert.match(sent[0].linksPart.batch, /^[A-Za-z0-9-]{1,64}$/);
  for (const m of sent) {
    assert.ok(bytes(m) <= MAX, `${bytes(m)} bytes`);
    assert.deepEqual([m.referrer, m.cookies, m.private, m.v], ["https://x.test/files/", "sid=1", false, "0.2.5"]);
  }
  assert.deepEqual(tabs, []);
  // Another click: another batch.
  const again = await run(long);
  assert.notEqual(again.sent[0].linksPart.batch, sent[0].linksPart.batch);
  // A part refused (MDM quit meanwhile): no more parts, and the help page says why.
  let answered = 0;
  ({ sent, tabs } = await run(long, () => (++answered === 3 ? { ok: false, why: "not-running" } : { ok: true })));
  assert.equal(sent.length, 3);
  assert.deepEqual(tabs, ["https://misterdownloadmanager.com/help/browser-help.html#not-running"]);
  // A link longer than a whole message: the others go, and the help page says one was left out.
  const huge = `https://x.test/${"x".repeat(MAX)}`;
  ({ sent, tabs } = await run([...long, huge]));
  assert.deepEqual(sent.flatMap((m) => m.links), long);
  assert.deepEqual(tabs, ["https://misterdownloadmanager.com/help/browser-help.html#too-large"]);
  // Only such links: nothing goes, too large.
  let store;
  ({ sent, tabs, store } = await run([huge]));
  assert.deepEqual(sent, []);
  assert.deepEqual(tabs, ["https://misterdownloadmanager.com/help/browser-help.html#too-large"]);
  assert.equal(store.status.why, "too-large");
  ok("Download all links: a list at the limit whole, past it in parts the host takes, failures explained");
}

// #3321: Download selected links on a selection without a link takes the addresses written in it as
// text, and only those; links in it are taken alone, as before; with nothing to take, the help page
// says so. The menu's own scripts run on a page of fakes: `links` its links ({href, selected}),
// `text` what the selection reads as, `field` the text box in use.
{
  const page = "https://forum.test/topic/1";
  const magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Show";
  const nothing = ["https://misterdownloadmanager.com/help/browser-help.html#no-links"];
  const choose = async ({ text = "", links = [], field = null, info = {}, readable = true, item = "mdm-selected", images = [] }) => {
    const f = fakeApi({ firefox: false });
    const selection = {
      rangeCount: text || links.some((a) => a.selected) ? 1 : 0,
      containsNode: (a) => Boolean(a.selected),
      toString: () => text,
    };
    const document = { baseURI: page, activeElement: field, querySelectorAll: (q) => (/^a\[/.test(q) ? links : []) };
    const targets = [];
    f.api.scripting.executeScript = async ({ func, args = [], target }) => {
      if (!func) return [];
      targets.push(target);
      if (!readable) throw new Error("Cannot access contents of the page");
      return [{ frameId: 0, result: JSON.parse(JSON.stringify(func.name === "pageImages" ? images : func(...args))) }];
    };
    const from = fetched.length;
    load(f.api, false, { document, getSelection: () => selection });
    await settle();
    await f.listeners.menu({ menuItemId: item, pageUrl: page, frameId: 4, selectionText: text.replace(/\s+/g, " "), ...info }, { id: 1, incognito: false });
    await settle();
    const sent = natives(f.calls).filter((m) => m.links);
    assert.ok(sent.length <= 1, `${sent.length} messages`);
    assert.deepEqual(fetched.slice(from), [], "no address is contacted");
    if (item === "mdm-selected") for (const t of targets) assert.deepEqual(JSON.parse(JSON.stringify(t)), { tabId: 1, frameIds: [4] }, "the selection's own frame");
    return { links: sent.length ? sent[0].links : [], message: sent[0], tabs: f.calls.filter((c) => c[0] === "openTab").map((c) => c[1]) };
  };
  const takes = async (what, given, want) => {
    const got = await choose(given);
    assert.deepEqual([got.links, got.tabs], [want, want.length ? [] : nothing], what);
    return got;
  };
  const one = "https://files.test/a.zip";
  const two = "https://files.test/b.zip";

  const { message } = await takes("one address", { text: one }, [one]);
  assert.deepEqual([message.referrer, message.cookies, message.private], [page, "sid=1", false], "sent as a page's links are");
  await takes("several, on lines and in a sentence, each once", { text: `Part 1: ${one}\r\nPart 2:\t${two}\n\n${one} and ftp://files.test/c.iso or ${magnet}` }, [one, two, "ftp://files.test/c.iso", magnet]);
  // Text around an address stays out of it; what belongs to it stays in.
  for (const [text, want] of [
    [`Get it (${one}).`, [one]],
    [`"${one}", '${two}'!`, [one, two]],
    [`\u201c${one}\u201d \u00ab${two}\u00bb`, [one, two]],
    [`<${one}> <a href="${two}">b</a>`, [one, two]],
    [`[file](${one}) **${two}**`, [one, two]],
    [`[url]${one}[/url] [url=${two}]b[/url]`, [one, two]],
    [`${one},${two};${magnet}`, [one, two, magnet]],
    [`\u4e0b\u8f7d\uff1a${one}\u3002`, [one]],
    [`Link${one}`, [one]],
    ["https://files.test/Name_(film)_[1080p].mkv.", ["https://files.test/Name_(film)_[1080p].mkv"]],
    ["https://files.test/get?id=1&amp;part=2", ["https://files.test/get?id=1&part=2"]],
    ["HTTPS://Files.test/A.zip", ["https://files.test/A.zip"]],
    // A break a forum hides in a long word is not part of the address.
    ["https://files.test/very\u200blong.zip\u200b", ["https://files.test/verylong.zip"]],
    // An address the page shows shortened leads nowhere.
    [`https://files.test/abc\u2026.zip https://files.test/abc... ${one}`, [one]],
  ]) await takes(text, { text }, want);
  // Links beside text: the links alone, as before (none outside the selection).
  await takes("a link beside an address", { text: `the file ${two}`, links: [{ href: one, selected: true }, { href: "https://files.test/not-selected.zip" }] }, [one]);
  await takes("a link MDM can't take beside an address", { text: `me ${two}`, links: [{ href: "mailto:me@files.test", selected: true }] }, [two]);
  // A picture in the selection goes with the address beside it, marked.
  const picture = "https://files.test/cover.jpg";
  const both = await takes("a picture beside an address", { text: one, images: [{ url: picture, w: 100, h: 100, type: "" }] }, [one, picture]);
  assert.deepEqual(both.message.pageImages, [picture]);
  // A text field: its selected part only, never the rest of it, nor a password.
  const value = `${two}\n${one}\nhttps://files.test/z.zip`;
  const at = value.indexOf(one);
  await takes("a text box", { field: { tagName: "TEXTAREA", value, selectionStart: at, selectionEnd: at + one.length } }, [one]);
  await takes("a text box in an open shadow root", { field: { tagName: "X-BOX", shadowRoot: { activeElement: { tagName: "INPUT", type: "text", value: one, selectionStart: 0, selectionEnd: one.length } } } }, [one]);
  await takes("a password", { field: { tagName: "INPUT", type: "password", value: one, selectionStart: 0, selectionEnd: one.length } }, []);
  // A page extensions can't read (or a selection its script can't see): the browser's own copy of
  // the text. A long one may be cut anywhere: an address it ends in isn't sent.
  await takes("a page that can't be read", { readable: false, info: { selectionText: `${one} ${two}` } }, [one, two]);
  await takes("a closed shadow root", { info: { selectionText: one } }, [one]);
  await takes("a long text, cut", { readable: false, info: { selectionText: `${one} ${"x".repeat(2000)} https://files.test/cut-he` } }, [one]);
  // The page's own text is whole however long it is.
  await takes("a long selection", { text: `${"word ".repeat(20000)}${one}`, info: { selectionText: "word word" } }, [one]);
  // Nothing to take: said, not silent.
  for (const text of ["just some words", "me@files.test file:///C:/a.zip", "https:// http://.", "blob:https://files.test/1-2-3", "magnet:?dn=no-hash"]) await takes(text, { text }, []);
  await takes("a page without links", { item: "mdm-all", text: one }, []);
  ok("#3321: Download selected links: addresses written as text, and a word when there is nothing");
}

// The download button over videos: the page asks once a minute per site, a click opens the
// app's video window for the page the browser says sent it (with the tab as referrer and its
// cookies), "Never on this site" goes to the app and is remembered at once; nothing from
// another extension is answered.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const ask = (m, page = "https://tube.test/embed/1", sender) =>
    new Promise((resolve) => {
      // Plain copies: objects from the sandbox have its prototypes.
      const async_ = listeners.message(m, sender || { id: "ours", url: page, tab: { url: "https://blog.test/post", incognito: false } }, (r) =>
        resolve(JSON.parse(JSON.stringify(r))),
      );
      if (!async_) resolve(undefined);
    });
  assert.deepEqual(await ask({ type: "panel" }), { on: true, compact: false });
  assert.deepEqual(await ask({ type: "panel" }, "https://tube.test/embed/2"), { on: true, compact: false });
  assert.equal(natives(calls).filter((m) => m.panel).length, 1, "asked once for the site");
  assert.equal((await ask({ type: "video", page: "https://evil.test/" })).ok, true);
  const video = natives(calls).find((m) => m.video);
  assert.equal(video.url, "https://tube.test/embed/1", "the page the browser names, not the message's");
  assert.equal(video.referrer, "https://blog.test/post");
  assert.equal(video.cookies, "sid=1");
  // Each cookie with its domain and flags, for yt-dlp asking another host of the site.
  assert.deepEqual(video.cookieJar, [{ name: "sid", value: "1", domain: ".tube.test", hostOnly: false, path: "/", secure: true, expirationDate: 1893456000.5 }]);
  assert.deepEqual(await ask({ type: "hide-site", host: "elsewhere.test" }), { ok: true });
  assert.ok(natives(calls).some((m) => m.hideSite === "tube.test"));
  assert.deepEqual(await ask({ type: "panel" }, "https://tube.test/embed/3"), { on: false, compact: false }, "off at once");
  assert.deepEqual(await ask({ type: "panel" }, "https://tube.test:8443/embed/4"), { on: false, compact: false }, "whatever the port");
  assert.deepEqual(await ask({ type: "video" }, "javascript:alert(1)"), { ok: false });
  // The video's own address, when the content script names one of its site's: a watch page opened
  // from a mix or a playlist is the list in the address bar, but the video the button is on is one
  // video. The tab stays the referrer, and its cookies are read for that address.
  assert.equal((await ask({ type: "video", url: "https://tube.test/watch?v=abc123" })).ok, true);
  const own = natives(calls).filter((m) => m.video).at(-1);
  assert.equal(own.url, "https://tube.test/watch?v=abc123", "the video's own page");
  assert.equal(own.referrer, "https://blog.test/post");
  assert.equal(own.cookies, "sid=1");
  // #1662: "Download a part from here...": the second the player was at goes with it, as a whole
  // number of seconds; anything else doesn't.
  assert.equal((await ask({ type: "video", url: "https://tube.test/watch?v=abc123", part: 95 })).ok, true);
  assert.equal(natives(calls).filter((m) => m.video).at(-1).part, 95, "the part's start goes to the app");
  for (const part of [-1, 1.5, "95", null]) {
    await ask({ type: "video", url: "https://tube.test/watch?v=abc123", part });
    assert.equal(natives(calls).filter((m) => m.video).at(-1).part, undefined, `no part from ${JSON.stringify(part)}`);
  }
  // Another site's address is not the page's: ignored, as any message content was before.
  assert.equal((await ask({ type: "video", url: "https://evil.test/watch?v=abc123" })).ok, true);
  assert.equal(
    natives(calls).filter((m) => m.video).at(-1).url,
    "https://tube.test/embed/1",
    "another site's address is ignored",
  );
  assert.equal(await ask({ type: "panel" }, "https://x.test/", { id: "someone-else", url: "https://x.test/", tab: {} }), undefined);
}
// A player playing a stream (HLS) from a blob: the button sends the manifest its frame loaded
// first; the tab going elsewhere forgets it.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const sender = { id: "ours", url: "https://news.test/story", frameId: 0, tab: { id: 5, url: "https://news.test/story" } };
  listeners.responseStarted({ tabId: 5, frameId: 0, url: "https://cdn.test/v/master.m3u8?t=1", responseHeaders: [] });
  listeners.responseStarted({ tabId: 5, frameId: 0, url: "https://cdn.test/v/720p.m3u8", responseHeaders: [] });
  listeners.responseStarted({ tabId: 5, frameId: 0, url: "https://cdn.test/v/seg1.ts", responseHeaders: [{ name: "Content-Type", value: "video/mp2t" }] });
  const send = (m) => new Promise((r) => listeners.message(m, sender, r));
  await send({ type: "video", src: "", title: "A story's film" });
  const first = natives(calls).find((m) => m.video);
  assert.deepEqual([first.src, first.title], ["https://cdn.test/v/master.m3u8?t=1", "A story's film"], "the page's title goes with its stream");
  listeners.tabUpdated(5, { url: "https://news.test/other" });
  await send({ type: "video", src: "" });
  assert.equal(natives(calls).filter((m) => m.video)[1].src, undefined, "forgotten on another page");
  ok("streams: the frame's manifest goes with the button");
}
// #155: the right-click menu on a player playing from a blob: sends the manifest its frame loaded
// (it sent the page alone, which yt-dlp answered "Unsupported URL"), with the manifest's cookies;
// a manifest's own link goes with its cookies too; the button asks for the stream's cookies.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  listeners.responseStarted({ tabId: 7, frameId: 2, url: "https://cdn.test/s/master.m3u8", responseHeaders: [] });
  listeners.responseStarted({ tabId: 7, frameId: 0, url: "https://other.test/x/main.mpd", responseHeaders: [] });
  await listeners.menu(
    { menuItemId: "mdm-link", srcUrl: "blob:https://player.test/1", frameId: 2, frameUrl: "https://player.test/embed", pageUrl: "https://blog.test/post" },
    { id: 7, incognito: false, title: "A post with a film" },
  );
  await settle();
  const m = natives(calls).find((x) => x.video);
  assert.deepEqual(
    [m.url, m.src, m.referrer, m.explicit, m.title],
    ["https://player.test/embed", "https://cdn.test/s/master.m3u8", "https://blog.test/post", true, "A post with a film"],
    "the frame's stream, not the page alone; the tab's title names its file",
  );
  assert.ok(calls.some((c) => c[0] === "cookies" && c[1].url === "https://cdn.test/s/master.m3u8"), "the stream's cookies");
  await listeners.menu({ menuItemId: "mdm-link", linkUrl: "https://cdn.test/s/other.m3u8", pageUrl: "https://blog.test/post" }, { id: 7, incognito: false, title: "A post with a film" });
  await settle();
  const linked = natives(calls).filter((x) => x.video)[1];
  assert.deepEqual([linked.src, linked.title], ["https://cdn.test/s/other.m3u8", "A post with a film"], "a manifest's link: named after its tab");
  assert.ok(calls.some((c) => c[0] === "cookies" && c[1].url === "https://cdn.test/s/other.m3u8"), "the manifest's cookies");
  // Firefox names no address for a player fed by a MediaSource: the same stream goes.
  await listeners.menu({ menuItemId: "mdm-link", mediaType: "video", frameId: 2, frameUrl: "https://player.test/embed", pageUrl: "https://blog.test/post" }, { id: 7, incognito: false });
  await settle();
  assert.equal(natives(calls).filter((x) => x.video).pop().src, "https://cdn.test/s/master.m3u8", "Firefox: no srcUrl");
  // Nothing loaded in that tab: the page, as before (a page yt-dlp may know).
  await listeners.menu({ menuItemId: "mdm-link", srcUrl: "blob:https://tube.test/2", frameId: 0, pageUrl: "https://tube.test/watch" }, { id: 9, incognito: false });
  await settle();
  const page = natives(calls).filter((x) => x.video).pop();
  assert.deepEqual([page.url, page.src], ["https://tube.test/watch", undefined]);
  // The button: the stream's cookies, not the page's.
  const sender = { id: "ours", url: "https://blog.test/post", frameId: 0, tab: { id: 7, url: "https://blog.test/post" } };
  calls.length = 0;
  await new Promise((r) => listeners.message({ type: "video", src: "" }, sender, r));
  assert.ok(calls.some((c) => c[0] === "cookies" && c[1].url === "https://other.test/x/main.mpd"), "the button: the stream's cookies");
  ok("#155: the right-click menu on a stream's player sends its manifest; cookies of the stream");
}
// #532: Options changed while a page with a video is open: the app's answer is kept a few
// seconds, not a minute, so the button follows (the page asks again: video.js ASK_MS). An
// embedded player asks with its tab's address, so the site in the address bar counts too.
{
  const clock = { t: Date.now() };
  class FakeDate extends Date {
    static now() {
      return clock.t;
    }
  }
  let appSays = true;
  const { api, calls, listeners } = fakeApi({ firefox: false, panelOn: () => appSays });
  load(api, false, { Date: FakeDate });
  const embed = { id: "ours", url: "https://tube.test/embed/1", frameId: 3, tab: { url: "https://blog.test/post" } };
  const top = { id: "ours", url: "https://tube.test/watch", frameId: 0, tab: { url: "https://tube.test/watch" } };
  const ask = (sender) =>
    new Promise((r) => listeners.message({ type: "panel" }, sender, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await ask(embed), { on: true, compact: false });
  const asked = () => natives(calls).filter((m) => m.panel);
  assert.equal(asked()[0].referrer, "https://blog.test/post", "the tab's address with an embedded player's question");
  assert.deepEqual(await ask(top), { on: true, compact: false });
  assert.equal(asked()[1].referrer, undefined, "none for the tab's own page");
  appSays = false;
  clock.t += 1000;
  assert.deepEqual(await ask(top), { on: true, compact: false }, "kept a moment (the page's frames ask together)");
  assert.equal(asked().length, 2);
  clock.t += 5000;
  assert.deepEqual(await ask(top), { on: false, compact: false }, "switched off in Options: the next question has it");
  assert.deepEqual(await ask(embed), { on: false, compact: false });
  appSays = true;
  clock.t += 6000;
  assert.deepEqual(await ask(embed), { on: true, compact: false }, "and on again");
  // "Never on this site" from the embed: off at once, in its tab and in any other.
  await new Promise((r) => listeners.message({ type: "hide-site" }, embed, r));
  assert.deepEqual(await ask(embed), { on: false, compact: false });
  assert.deepEqual(await ask({ ...embed, tab: { url: "https://news.test/" } }), { on: false, compact: false }, "whatever the tab");
  ok("#532: the video button follows Options within seconds; an embed asks with its tab's address");
}
// #1278: Options → Download panels → Button size comes with the answer, and follows a change in
// Options as "may it show" does (kept a few seconds); an older host that doesn't say: Full.
{
  const clock = { t: Date.now() };
  class FakeDate extends Date {
    static now() {
      return clock.t;
    }
  }
  let compact = true;
  let on = true;
  const { api, listeners } = fakeApi({ firefox: false, panelOn: () => on, panelCompact: () => compact });
  load(api, false, { Date: FakeDate });
  const page = { id: "ours", url: "https://tube.test/watch", frameId: 0, tab: { url: "https://tube.test/watch" } };
  const ask = () =>
    new Promise((r) => listeners.message({ type: "panel" }, page, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await ask(), { on: true, compact: true });
  compact = false;
  clock.t += 1000;
  assert.deepEqual(await ask(), { on: true, compact: true }, "kept a moment");
  clock.t += 5000;
  assert.deepEqual(await ask(), { on: true, compact: false }, "Full again in Options: the next question has it");
  compact = true;
  on = false;
  clock.t += 6000;
  assert.deepEqual(await ask(), { on: false, compact: false }, "off: never compact");
  const older = fakeApi({ firefox: false, panelOn: () => true });
  load(older.api, false);
  const said = await new Promise((r) => older.listeners.message({ type: "panel" }, page, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(said, { on: true, compact: false }, "an older host: Automatic (video.js sizeMode)");
  // Full chosen (a newer app says it): said, and kept with the answer; not chosen: not said.
  let full = true;
  const newer = fakeApi({ firefox: false, panelOn: () => true, panelCompact: () => false, panelFull: () => full });
  load(newer.api, false, { Date: FakeDate });
  const askNewer = () => new Promise((r) => newer.listeners.message({ type: "panel" }, page, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await askNewer(), { on: true, compact: false, full: true });
  full = false;
  assert.deepEqual(await askNewer(), { on: true, compact: false, full: true }, "kept a moment");
  clock.t += 6000;
  assert.deepEqual(await askNewer(), { on: true, compact: false }, "Automatic again");
  // #1923: Options → Download panels → Button size's scale (80% or 120%) comes with the answer,
  // stays cached for PANEL_KEEP_MS, and follows a change in Options; 100% and off omit `scale`.
  let scale = 80;
  let scaledOn = true;
  const scaled = fakeApi({
    firefox: false,
    panelOn: () => scaledOn,
    panelCompact: () => false,
    panelScale: () => (scale === 100 ? undefined : scale),
  });
  load(scaled.api, false, { Date: FakeDate });
  const askScaled = () => new Promise((r) => scaled.listeners.message({ type: "panel" }, page, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await askScaled(), { on: true, compact: false, scale: 80 });
  scale = 120;
  assert.deepEqual(await askScaled(), { on: true, compact: false, scale: 80 }, "scale kept a moment");
  clock.t += 6000;
  assert.deepEqual(await askScaled(), { on: true, compact: false, scale: 120 }, "120% in Options: next question has it");
  scale = 100;
  clock.t += 6000;
  assert.deepEqual(await askScaled(), { on: true, compact: false }, "100% default omits scale");
  scale = 80;
  scaledOn = false;
  clock.t += 6000;
  assert.deepEqual(await askScaled(), { on: false, compact: false }, "off: never scaled");
  ok("#1278: the video button's size comes from Options with its answer, and follows a change");
}
{
  const { api, listeners } = fakeApi({ firefox: true, panelOn: false });
  load(api, true);
  const on = await new Promise((r) =>
    listeners.message({ type: "panel" }, { id: "ours", url: "https://x.test/", tab: {} }, (v) => r(JSON.parse(JSON.stringify(v)))),
  );
  assert.deepEqual(on, { on: false, compact: false }, "where the app says no");
  ok("video button messages");
}
{
  const { api, calls, listeners } = fakeApi({ firefox: true });
  load(api, true);
  const ask = (m, sender) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));

  // Valid pointer move in a Drive child frame -> forwarded to top frame (frameId 0)
  const driveSubframe = {
    id: "ours",
    url: "https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/preview",
    frameId: 2,
    tab: { id: 7, url: "https://drive.google.com/drive/folders/18l2MEarbNGo94E1x0sU2mpfkRmLrVVo3" },
  };
  const res1 = await ask({ type: "drive-frame-pointer" }, driveSubframe);
  assert.deepEqual(res1, { ok: true });
  assert.ok(
    calls.some(
      ([kind, tabId, msg, opts]) =>
        kind === "tabMessage" && tabId === 7 && msg.type === "drive-frame-pointer" && opts.frameId === 0,
    ),
    "forwarded to frameId 0",
  );

  // Subframe on another website -> rejected, no tabMessage
  const otherSubframe = {
    id: "ours",
    url: "https://other.test/frame",
    frameId: 2,
    tab: { id: 7, url: "https://other.test/watch" },
  };
  const res2 = await ask({ type: "drive-frame-pointer" }, otherSubframe);
  assert.deepEqual(res2, { ok: false });

  // Docs subframe that is not a player frame -> rejected
  const docsSubframe = {
    id: "ours",
    url: "https://docs.google.com/document/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/edit",
    frameId: 2,
    tab: { id: 7, url: "https://drive.google.com/drive/folders/18l2MEarbNGo94E1x0sU2mpfkRmLrVVo3" },
  };
  const resDocs = await ask({ type: "drive-frame-pointer" }, docsSubframe);
  assert.deepEqual(resDocs, { ok: false });

  // Top-level frame (frameId 0) -> rejected
  const topFrame = {
    id: "ours",
    url: "https://drive.google.com/drive/folders/18l2MEarbNGo94E1x0sU2mpfkRmLrVVo3",
    frameId: 0,
    tab: { id: 7, url: "https://drive.google.com/drive/folders/18l2MEarbNGo94E1x0sU2mpfkRmLrVVo3" },
  };
  const res3 = await ask({ type: "drive-frame-pointer" }, topFrame);
  assert.deepEqual(res3, { ok: false });

  ok("#758: background forwards frame pointer exclusively for Drive subframes to frameId 0");
}

// The button's qualities: an app whose rules say it looks videos up (`videoLookup`, kept with the
// status) gets the click as a lookup, never with `video` or a top-level `url` (an older host
// refuses such a message and does nothing), with the cookies of what yt-dlp is given; its answer
// goes back to the page as `lookup`. Without that (an older app, another MDM chosen, an answer
// that isn't a lookup's) the page gets {fallback: true}: the click as it always was.
{
  const ask = (listeners, m, sender) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  const sender = { id: "ours", url: "https://news.test/story", frameId: 0, tab: { id: 5, url: "https://news.test/story", incognito: false, cookieStoreId: "firefox-container-2" } };
  const lookups = (calls) => natives(calls).filter((m) => m.videoLookup || m.videoPoll || m.videoPick);
  // The lookup: the page names the video, the background what the browser knows.
  {
    const { api, calls, listeners, store } = fakeApi({ firefox: true, rules: { videoLookup: true }, lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1" } }) });
    load(api, true);
    await settle();
    assert.equal(store.status.videoLookup, true, "kept from the answer to rules");
    const r = await ask(listeners, { type: "video-lookup", src: "https://cdn.test/v/clip.mp4", title: "A story's film", url: "https://news.test/story", at: { x: 1, y: 1 } }, sender);
    // `show`: the address MDM lists its download under, for the button's "Show" (#703).
    assert.deepEqual(r, { lookup: { state: "pending", token: "t1" }, show: "https://cdn.test/v/clip.mp4" });
    const m = natives(calls).find((x) => x.videoLookup);
    assert.deepEqual([m.video, m.url], [undefined, undefined], "no `video`, no top-level `url`");
    // `silent` (#1735): the menu lists the picture without its sound too ("Video only, no sound").
    assert.deepEqual(m.videoLookup, { page: "https://news.test/story", src: "https://cdn.test/v/clip.mp4", title: "A story's film", storeId: "firefox-container-2", silent: true });
    assert.deepEqual([m.cookies, m.private, m.userAgent, m.v], ["sid=1", false, "UA", "0.2.5"]);
    assert.equal(m.cookieJar.length, 1, "each cookie with its domain");
    assert.deepEqual(calls.filter((c) => c[0] === "cookies").at(-1)[1], { url: "https://cdn.test/v/clip.mp4", storeId: "firefox-container-2" }, "the file's cookies, from the tab's container");
    // A player's page in a frame, in a private window: that page's cookies, from the private
    // store, and the tab as its referrer.
    const framed = { id: "ours", url: "https://player.test/embed/1", frameId: 3, tab: { id: 6, url: "https://blog.test/post", incognito: true } };
    await ask(listeners, { type: "video-lookup", src: "blob:https://player.test/x", title: "" }, framed);
    const p = natives(calls).filter((x) => x.videoLookup).at(-1);
    assert.deepEqual([p.videoLookup, p.private], [{ page: "https://player.test/embed/1", referrer: "https://blog.test/post", silent: true }, true]);
    assert.deepEqual(calls.filter((c) => c[0] === "cookies").at(-1)[1], { url: "https://player.test/embed/1", storeId: "1" }, "the page's cookies, from the private store");
    assert.ok(!natives(calls).some((x) => x.video), "never the window's message");
    // #1965: a YouTube player embedded in a page under the page's own layer (a webinar room).
    // The page's copy names the embedded video (`embed`): that goes, with the page as referrer,
    // never a stream of the page's (the room's own is its presenter's camera). Without `embed`,
    // or naming anything but a watch address, another site's address is the page's, as before.
    const room = { id: "ours", url: "https://room.test/live/1", frameId: 0, tab: { id: 7, url: "https://room.test/live/1", incognito: false } };
    const watch = "https://www.youtube.com/watch?v=SzIaCersLFQ";
    const roomLookup = async (m) => {
      await ask(listeners, { type: "video-lookup", src: "", title: "Day 5", at: { x: 1, y: 1 }, ...m }, room);
      return natives(calls).filter((x) => x.videoLookup).at(-1).videoLookup;
    };
    assert.deepEqual(await roomLookup({ url: watch, embed: true }), { page: watch, title: "Day 5", referrer: "https://room.test/live/1", silent: true });
    assert.equal((await roomLookup({ url: watch })).page, "https://room.test/live/1", "no `embed`: the page's own");
    assert.equal((await roomLookup({ url: "https://other.test/watch?v=SzIaCersLFQ", embed: true })).page, "https://room.test/live/1", "not YouTube's");
    assert.equal((await roomLookup({ url: `${watch}&list=PL1`, embed: true })).page, "https://room.test/live/1", "not one video's");
  }
  // An app whose rules say nothing of it (an older one): the click as it was, no lookup sent.
  {
    const { api, calls, listeners, store } = fakeApi({ firefox: false });
    load(api, false);
    await settle();
    assert.ok(!store.status.videoLookup, "an older app's rules");
    assert.deepEqual(await ask(listeners, { type: "video-lookup", src: "https://cdn.test/v/clip.mp4" }, sender), { fallback: true });
    assert.deepEqual(lookups(calls), []);
  }
  // Another MDM chosen: none of the three goes to the host, nor to the other MDM.
  {
    const { api, calls, listeners, store } = fakeApi({ firefox: false, rules: { videoLookup: true }, lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1" } }) });
    load(api, false);
    await settle();
    store.remote = { url: "https://server.test:8463/", token: "k" };
    fetched.length = 0;
    for (const m of [{ type: "video-lookup", src: "https://cdn.test/v/clip.mp4" }, { type: "video-poll", token: "t1" }, { type: "video-pick", token: "t1", choice: 0 }]) {
      assert.deepEqual(await ask(listeners, m, sender), { fallback: true }, m.type);
    }
    assert.deepEqual(lookups(calls), []);
    assert.deepEqual(fetched, [], "nothing to the other MDM");
  }
  // The ability kept from before, an older host or app now (MDM went back a version): its answer
  // has no `lookup`. Not kept as able, its rules asked again, the click as it was; the next click
  // sends no lookup at all. A refused message is no broken connection.
  {
    const { api, calls, listeners, store } = fakeApi({ firefox: false, reply: { ok: false, why: "refused", error: "not an http(s) or ftp(s) URL" } });
    store.status = { why: null, app: "0.2.5", videoLookup: true };
    store.rules = { types: DEFAULT_TYPES, capture: true, captureOff: "", excludedSites: "", excludedAddresses: [], opened: true, minKb: 0, at: Date.now() };
    load(api, false);
    await settle();
    const asked = () => calls.filter((c) => c[0] === "rules").length;
    const before = asked();
    assert.deepEqual(await ask(listeners, { type: "video-lookup", src: "https://cdn.test/v/clip.mp4" }, sender), { fallback: true });
    await settle();
    assert.equal(store.status.videoLookup, false, "not kept as able");
    assert.ok(asked() > before, "its rules asked again");
    assert.deepEqual(await ask(listeners, { type: "video-lookup", src: "https://cdn.test/v/clip.mp4" }, sender), { fallback: true });
    assert.equal(natives(calls).filter((x) => x.videoLookup).length, 1, "one lookup, then none");
    assert.ok(!calls.some((c) => c[0] === "badge" && c[1] === "!"), "no \"!\"");
  }
  // How the lookup is going, and the quality picked: the token and the row's number from the
  // page; private or not and the container from the tab, whatever the page says.
  {
    const ready = { state: "ready", token: "t1", title: "Film", choices: [{ label: "720p MP4", ext: "mp4", size: 187500000 }] };
    const answers = { videoPoll: { ok: true, lookup: ready }, videoPick: { ok: true, lookup: { state: "started" } } };
    const { api, calls, listeners } = fakeApi({ firefox: true, rules: { videoLookup: true }, lookup: (m) => answers[m.videoPoll ? "videoPoll" : "videoPick"] });
    load(api, true);
    await settle();
    assert.deepEqual(await ask(listeners, { type: "video-poll", token: "t1" }, sender), { lookup: ready });
    assert.deepEqual(natives(calls).find((x) => x.videoPoll).videoPoll, { token: "t1" });
    const privateTab = { id: 8, url: "https://news.test/story", incognito: true, cookieStoreId: "firefox-private" };
    const r = await ask(listeners, { type: "video-pick", token: "t1", choice: 0, private: false, storeId: "firefox-default" }, { id: "ours", url: "https://news.test/story", frameId: 0, tab: privateTab });
    assert.deepEqual(r, { lookup: { state: "started" } });
    const picked = natives(calls).find((x) => x.videoPick);
    assert.deepEqual(
      [picked.videoPick, picked.private, picked.url, picked.video],
      [{ token: "t1", choice: 0, storeId: "firefox-private" }, true, undefined, undefined],
      "the tab's window and container, not the page's say",
    );
    // Browser picks contain only the lookup token and selected row; settings control confirmation in MDM.
    await ask(listeners, { type: "video-pick", token: "t1", choice: 0, startNow: false }, sender);
    const directPick = natives(calls).filter((x) => x.videoPick).at(-1).videoPick;
    assert.deepEqual(directPick, { token: "t1", choice: 0, storeId: "firefox-container-2" });
    // An answer without `lookup`: the lookup is gone; a pick gets the window.
    answers.videoPoll = { ok: true };
    answers.videoPick = { ok: true };
    assert.deepEqual(await ask(listeners, { type: "video-poll", token: "t1" }, sender), { lookup: { state: "gone" } });
    assert.deepEqual(await ask(listeners, { type: "video-pick", token: "t1", choice: 0 }, sender), { fallback: true });
    // Nothing but a token and a row's number is sent on.
    const sent = natives(calls).length;
    assert.deepEqual(await ask(listeners, { type: "video-poll", token: { x: 1 } }, sender), { lookup: { state: "gone" } });
    assert.deepEqual(await ask(listeners, { type: "video-pick", token: "t1", choice: "0" }, sender), { fallback: true });
    assert.deepEqual(await ask(listeners, { type: "video-pick", token: "t1", choice: -1 }, sender), { fallback: true });
    assert.equal(natives(calls).length, sent);
  }
  // What a lookup comes to is never the connection's status: no "!" on the toolbar button, the
  // rule for PDFs and music untouched, still able.
  {
    const states = [
      { state: "failed", reason: "error", message: "ERROR: Unsupported URL" },
      { state: "failed", reason: "no-ytdlp" },
      { state: "busy" },
      { state: "off" },
      { state: "list" },
      { state: "use-window" },
      { state: "gone" },
    ];
    let next = 0;
    const { api, calls, listeners, store } = fakeApi({ firefox: false, rules: { videoLookup: true }, lookup: () => ({ ok: true, lookup: states[next++] }) });
    load(api, false);
    await settle();
    const rules = calls.filter((c) => c[0] === "dnr").length;
    for (let i = 0; i < states.length; i++) {
      const m = i % 2 ? { type: "video-poll", token: "t1" } : { type: "video-lookup", src: "https://cdn.test/v/clip.mp4" };
      assert.deepEqual((await ask(listeners, m, sender)).lookup, states[i]);
    }
    await settle();
    assert.equal(store.status.why, null);
    assert.ok(!calls.some((c) => c[0] === "badge" && c[1] === "!"), "no \"!\"");
    assert.equal(calls.filter((c) => c[0] === "dnr").length, rules, "the rule for PDFs and music untouched");
    assert.equal(store.status.videoLookup, true, "still able");
  }
  // #703: the button's own actions. "Show" (MDM's window, the download selected), "Turn on" (the
  // site off the list, at once here too), "Get MDM" and "Open post" (a tab next to this one; a post
  // only on this page's site), a plain file sent as a file. None of them has a top-level `url`.
  {
    const { api, calls, listeners } = fakeApi({ firefox: false, rules: { videoLookup: true } });
    const opened = [];
    api.tabs.create = async (o) => opened.push(JSON.parse(JSON.stringify(o)));
    load(api, false);
    await settle();
    const tab = { id: 5, index: 2, url: "https://news.test/story", incognito: false };
    const from = { id: "ours", url: "https://news.test/story", frameId: 0, tab };
    assert.deepEqual(await ask(listeners, { type: "show-download", address: "https://news.test/story" }, from), { ok: true });
    assert.deepEqual(await ask(listeners, { type: "show-download", address: "javascript:alert(1)" }, from), { ok: false });
    assert.deepEqual(await ask(listeners, { type: "show-site" }, from), { ok: true });
    const sent = natives(calls);
    assert.ok(sent.some((x) => x.showDownload === "https://news.test/story" && !x.url));
    assert.ok(sent.some((x) => x.showSite === "news.test" && !x.url));
    await ask(listeners, { type: "get-mdm" }, from);
    await ask(listeners, { type: "open-post", url: "https://news.test/p/1" }, from);
    assert.deepEqual(await ask(listeners, { type: "open-post", url: "https://elsewhere.test/p/1" }, from), { ok: false }, "a post on this page's site only");
    assert.deepEqual(opened, [
      { url: "https://misterdownloadmanager.com/download", openerTabId: 5, index: 3 },
      { url: "https://news.test/p/1", openerTabId: 5, index: 3 },
    ]);
    // A plain file: `direct` with it, and `show` back for "Show".
    const r = await ask(listeners, { type: "video", src: "https://cdn.test/v/clip.mp4", url: "https://news.test/story", direct: true, title: "" }, from);
    assert.deepEqual(r, { ok: true, show: "https://cdn.test/v/clip.mp4" });
    const v = natives(calls).filter((x) => x.video).at(-1);
    assert.deepEqual([v.direct, v.src, v.mime], [true, "https://cdn.test/v/clip.mp4", undefined]);
    // #800: a file the tab loaded goes with the type its server said (a script's answer is named
    // by it at once), and the page's title.
    listeners.responseStarted({ tabId: 5, frameId: 0, type: "media", url: "https://cdn.test/remote_control.php?id=4", statusCode: 200, responseHeaders: [{ name: "Content-Type", value: "video/mp4" }, { name: "Content-Length", value: "9000000" }] });
    await settle();
    await ask(listeners, { type: "video", src: "https://cdn.test/remote_control.php?id=4", url: "https://news.test/story", direct: true, title: "A talk" }, from);
    const s = natives(calls).filter((x) => x.video).at(-1);
    assert.deepEqual([s.direct, s.mime, s.title], [true, "video/mp4", "A talk"]);
    // `direct` without a file of its own: the page, as before.
    await ask(listeners, { type: "video", url: "https://news.test/story", direct: true, src: "blob:https://news.test/x" }, from);
    assert.equal(natives(calls).filter((x) => x.video).at(-1).direct, undefined);
  }
  ok("video button: qualities looked up by the app, picked in the page; else the window, as before; Show, Turn on, Get MDM, Open post, a plain file");
}

// The title a video is named by when yt-dlp knows it only by its address goes without the site's
// name, and a player in a frame of the page (another site's, an embed) is named by the tab's title,
// not by its own ("… from Justin Barry on Vimeo"): the film page a browser saw, reduced
// (crates/app/tests/data/embedded-player-title.json; the app's side is videodlg.rs').
{
  const film = JSON.parse(readText("../../crates/app/tests/data/embedded-player-title.json"));
  const ask = (listeners, m, sender) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  const tab = { id: 8, url: film.tab.url, title: film.tab.title, status: "complete" };
  const frames = { 0: { href: film.tab.url, players: [] }, 4: { href: film.frame.url, players: [] } };
  const { api, calls, listeners } = fakeApi({ firefox: false, frames, tabs: { 8: tab }, rules: { videoLookup: true }, lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1" } }) });
  load(api, false);
  await settle();
  listeners.responseStarted({ tabId: 8, frameId: 4, url: film.stream, responseHeaders: [{ name: "Content-Type", value: "application/vnd.apple.mpegurl" }] });
  const framed = { id: "ours", url: film.frame.url, frameId: 4, tab };
  const clicked = { src: "", title: film.frame.title, url: film.frame.url, at: { x: 1, y: 1 } };
  await ask(listeners, { type: "video-lookup", ...clicked }, framed);
  const looked = natives(calls).find((x) => x.videoLookup).videoLookup;
  assert.deepEqual([looked.page, looked.src, looked.title], [film.frame.url, film.stream, film.sent], "the lookup: the frame's stream, the tab's title");
  await ask(listeners, { type: "video", ...clicked }, framed);
  assert.equal(natives(calls).find((x) => x.video).title, film.sent, "the window: the same title");
  // The same page's own player (not in a frame): its title, without the site's name.
  const top = { id: "ours", url: film.tab.url, frameId: 0, tab: framed.tab };
  await ask(listeners, { type: "video", src: "", title: film.tab.title, url: film.tab.url }, top);
  assert.equal(natives(calls).filter((x) => x.video).at(-1).title, film.sent, "the page's own player");
  // A frame in a tab without a title: the frame's own.
  await ask(listeners, { type: "video", ...clicked }, { ...framed, tab: { id: 8, url: film.tab.url } });
  assert.equal(natives(calls).filter((x) => x.video).at(-1).title, film.frame.title);
  // The toolbar's media list: the stream goes with the tab's title, without the site's name.
  const listed = await ask(listeners, { type: "media-download", tab: 8, url: film.stream }, { id: "ours", url: "chrome-extension://ours/popup.html" });
  assert.ok(listed.ok, "sent from the list");
  assert.equal(natives(calls).filter((x) => x.video).at(-1).title, film.sent, "the media list");

  const ctx = { URL, URLSearchParams, console: quietConsole, setTimeout, clearTimeout, Promise, TextDecoder, fetch: fakeFetch, navigator: { userAgent: "UA" } };
  ctx.chrome = fakeApi({ firefox: false }).api;
  vm.runInNewContext(code, ctx);
  for (const [title, url, want] of [
    [film.tab.title, film.tab.url, film.sent],
    ["Election results – BBC News", "https://www.bbc.co.uk/news/x", "Election results"],
    ["The Verge | A phone, reviewed", "https://www.theverge.com/x", "A phone, reviewed"],
    ["Watch: a talk about download managers - YouTube", "https://m.youtube.com/watch?v=x", "Watch: a talk about download managers"],
    ["A talk :: Example", "https://example.org/", "A talk"],
    // Only the site's own name, only at an end; never the whole title.
    ["Before The - Short Film", film.tab.url, "Before The - Short Film"],
    ["A clip | Another site", film.tab.url, "A clip | Another site"],
    ["Apple pie - Easy dessert | Apple", "https://www.apple.com/", "Apple pie - Easy dessert"],
    ["Shortverse", film.tab.url, "Shortverse"],
    ["Shortverse | Shortverse", film.tab.url, "Shortverse"],
    ["Clip - 192", "http://192.168.1.5/clip", "Clip - 192"],
    [" A film | Shortverse ", "not an address", "A film | Shortverse"],
  ]) {
    assert.equal(ctx.withoutSiteName(title, url), want, title);
  }
  ok("a page's title names its video without the site's name; a player in a frame by the tab's title");
}

// What a fetched start says it is: an HLS playlist, a DASH manifest (after an XML declaration and
// comments, with a namespace prefix or not), or neither; read in one pass, so a long or odd start
// costs no more than its length.
{
  const ctx = { URL, URLSearchParams, console: quietConsole, setTimeout, clearTimeout, Promise, TextDecoder, fetch: async () => ({ ok: false }), navigator: { userAgent: "UA" } };
  ctx.chrome = fakeApi({ firefox: false }).api;
  vm.runInNewContext(code, ctx);
  for (const [text, want] of [
    ["#EXTM3U\n#EXT-X-VERSION:3", "hls"],
    ["﻿  #EXTM3U", "hls"],
    ['<?xml version="1.0" encoding="UTF-8"?>\n<MPD xmlns="urn:mpeg:dash:schema:mpd:2011">', "dash"],
    ['<!-- made by a packager -->\n<!-- two -->\n<MPD type="static">', "dash"],
    ['<?xml version="1.0"?><!-- c --><mpd:MPD xmlns:mpd="x">', "dash"],
    ["<MPD/>", "dash"],
    ["<html><body>MPD</body></html>", ""],
    ["<MPDX>", ""],
    ["<!-- never closed <MPD>", ""],
    ['<?xml version="1.0"', ""],
    ["", ""],
  ]) {
    assert.equal(ctx.manifestKind(text), want, JSON.stringify(text));
  }
  const odd = "<!--" + "--><!--".repeat(2000) + "x";
  const started = Date.now();
  assert.equal(ctx.manifestKind(odd), "");
  assert.ok(Date.now() - started < 200, `an odd start took ${Date.now() - started} ms`);
  ok("a fetched start is told an HLS playlist, a DASH manifest or neither, in one pass");
}

// #38: the media a tab loaded, as the popup lists them. A response is media by its type or its
// address; segments, byte ranges and small pieces a player fetched are parts of a stream.
const H = (type, more = {}) => [{ name: "Content-Type", value: type }, ...Object.entries(more).map(([name, value]) => ({ name, value }))];
const res = (url, type, headers = [], more = {}) => ({ tabId: 9, frameId: 0, url, type, statusCode: 200, responseHeaders: headers, ...more });
const popupAsk = (listeners, m) =>
  new Promise((r) => listeners.message(m, { id: "ours", url: "chrome-extension://ours/popup.html" }, (v) => r(JSON.parse(JSON.stringify(v)))));
const MASTER = `#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="aud",NAME="English",URI="audio/index.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=1280000,RESOLUTION=1280x720,AUDIO="aud"
720p/index.m3u8?tok=1
#EXT-X-STREAM-INF:BANDWIDTH=640000,RESOLUTION=640x360,AUDIO="aud"
360p/index.m3u8?tok=1
`;
const MPD = (protect) => `<?xml version="1.0"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static" mediaPresentationDuration="PT1M30S">
<Period><AdaptationSet mimeType="video/mp4">${protect ? '<ContentProtection schemeIdUri="urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed"/>' : ""}
<Representation id="1080p" bandwidth="4000000" width="1920" height="1080"/>
<Representation id="480p" bandwidth="900000" width="854" height="480"/>
</AdaptationSet></Period></MPD>`;
{
  served = {
    "https://cdn.test/v/master.m3u8": { body: MASTER },
    "https://cdn.test/d/manifest.mpd": { body: MPD(false) },
    "https://drm.test/p/manifest.mpd": { body: MPD(true) },
    "https://fair.test/f/master.m3u8": {
      body: '#EXTM3U\n#EXT-X-SESSION-KEY:METHOD=SAMPLE-AES,URI="skd://k",KEYFORMAT="com.apple.streamingkeydelivery"\n#EXT-X-STREAM-INF:RESOLUTION=1920x1080\nhi.m3u8\n',
    },
    "https://aes.test/a/index.m3u8": { body: '#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI="key.bin"\n#EXTINF:6.0,\ns0.ts\n#EXTINF:4.5,\ns1.ts\n#EXT-X-ENDLIST\n' },
  };
  const frames = {
    0: { href: "https://watch.test/v/1", players: [{ src: "https://files.test/movie.mp4", w: 1920, h: 1080, duration: 125, drm: false }] },
    3: { href: "https://player.test/embed/7", players: [{ src: "blob:https://player.test/x", w: 0, h: 0, duration: 0, drm: true }] },
  };
  const tabs = { 9: { id: 9, url: "https://watch.test/v/1", title: "A film", incognito: false } };
  const { api, calls, listeners } = fakeApi({ firefox: false, frames, tabs });
  load(api, false);
  listeners.tabUpdated(9, { url: "https://watch.test/v/1" });
  await settle();
  const seen = [
    // HLS: the master, then its variants (with a query) and segments.
    res("https://cdn.test/v/master.m3u8", "xmlhttprequest", H("application/vnd.apple.mpegurl")),
    res("https://cdn.test/v/720p/index.m3u8?tok=1", "xmlhttprequest", H("application/vnd.apple.mpegurl")),
    res("https://cdn.test/v/audio/index.m3u8", "xmlhttprequest", H("audio/mpegurl")),
    res("https://cdn.test/v/720p/seg0.ts", "xmlhttprequest", H("video/mp2t")),
    // DASH, its init segment (video/mp4, in its folder) and fragments.
    res("https://cdn.test/d/manifest.mpd", "xmlhttprequest", H("application/dash+xml")),
    res("https://cdn.test/d/1080p/init.mp4", "xmlhttprequest", H("video/mp4", { "Content-Length": "4000000" })),
    res("https://cdn.test/d/1080p/seg1.m4s", "xmlhttprequest", H("video/iso.segment")),
    // A protected DASH stream, and one in a frame whose manifest can't be read.
    res("https://drm.test/p/manifest.mpd", "xmlhttprequest", H("application/dash+xml")),
    res("https://locked.test/l/master.m3u8", "xmlhttprequest", H("application/x-mpegURL"), { frameId: 3 }),
    res("https://locked.test/l/hd/index.m3u8", "xmlhttprequest", H("application/x-mpegURL"), { frameId: 3 }),
    // FairPlay (SAMPLE-AES), and AES-128 with a plain key (not DRM).
    res("https://fair.test/f/master.m3u8", "xmlhttprequest", H("application/vnd.apple.mpegurl")),
    res("https://aes.test/a/index.m3u8", "xmlhttprequest", H("application/vnd.apple.mpegurl")),
    // A <video>'s own file in ranges (its size from Content-Range), asked twice.
    res("https://files.test/movie.mp4", "media", H("video/mp4", { "Content-Range": "bytes 0-1023/52428800" }), { statusCode: 206 }),
    res("https://files.test/movie.mp4", "media", H("video/mp4", { "Content-Range": "bytes 1024-2047/52428800" }), { statusCode: 206 }),
    // An <audio>'s file sent as octet-stream, known by its extension.
    res("https://files.test/song.mp3?x=1", "media", H("application/octet-stream", { "Content-Length": "3000000" })),
    // A player's fetch: a whole large file is listed; a range, a small piece, a 404 are not.
    res("https://files.test/whole.webm", "xmlhttprequest", H("video/webm", { "Content-Length": "9000000" })),
    res("https://files.test/part.mp4", "xmlhttprequest", H("video/mp4", { "Content-Range": "bytes 0-99/900000000" }), { statusCode: 206 }),
    res("https://yt.test/videoplayback?id=1&range=0-50000", "xmlhttprequest", H("video/mp4", { "Content-Length": "5000000" })),
    res("https://files.test/tiny.mp4", "xmlhttprequest", H("video/mp4", { "Content-Length": "40000" })),
    res("https://files.test/gone.mp4", "media", H("video/mp4"), { statusCode: 404 }),
    // Not media; not the tab's (the extension's own fetch); not a web address.
    res("https://files.test/page.html", "xmlhttprequest", H("text/html", { "Content-Length": "9000000" })),
    res("https://files.test/other.mp4", "media", H("video/mp4"), { tabId: -1 }),
    res("blob:https://files.test/1", "media", H("video/mp4")),
  ];
  for (const d of seen) listeners.responseStarted(d);
  await settle();
  const { media } = await popupAsk(listeners, { type: "media", tab: 9 });
  const by = Object.fromEntries(media.map((m) => [m.url, m]));
  assert.deepEqual(
    media.map((m) => m.url),
    [
      "https://cdn.test/v/master.m3u8",
      "https://cdn.test/d/manifest.mpd",
      "https://drm.test/p/manifest.mpd",
      "https://locked.test/l/master.m3u8",
      "https://fair.test/f/master.m3u8",
      "https://aes.test/a/index.m3u8",
      "https://files.test/movie.mp4",
      "https://files.test/song.mp3?x=1",
      "https://files.test/whole.webm",
    ],
    "streams with their variants inside, files once, no segment or piece",
  );
  const master = by["https://cdn.test/v/master.m3u8"];
  assert.deepEqual([master.kind, master.heights, master.drm, master.live], ["hls", [720, 360], false, false]);
  const dash = by["https://cdn.test/d/manifest.mpd"];
  assert.deepEqual([dash.kind, dash.heights, dash.duration, dash.drm], ["dash", [1080, 480], 90, false]);
  assert.equal(by["https://drm.test/p/manifest.mpd"].drm, true, "Widevine's ContentProtection");
  assert.equal(by["https://locked.test/l/master.m3u8"].drm, true, "unread, its frame's player has a key system");
  assert.equal(by["https://fair.test/f/master.m3u8"].drm, true, "FairPlay, SAMPLE-AES");
  const aes = by["https://aes.test/a/index.m3u8"];
  assert.deepEqual([aes.drm, aes.duration, aes.live], [false, 10.5, false], "AES-128 with its key: not DRM");
  const movie = by["https://files.test/movie.mp4"];
  assert.deepEqual([movie.kind, movie.size, movie.width, movie.heights, movie.duration], ["video", 52428800, 1920, [1080], 125]);
  const song = by["https://files.test/song.mp3?x=1"];
  assert.deepEqual([song.kind, song.size], ["audio", 3000000]);
  assert.ok(fetched.every(([, c]) => c === "include"), "manifests read with the site's cookies");
  const reads = fetched.length;
  await popupAsk(listeners, { type: "media", tab: 9 });
  assert.equal(fetched.length, reads, "each manifest read once");
  ok("media list: streams grouped, files, details, protected ones");

  // Download: a stream goes to the Download video window (explicitly), with the page that played
  // it and the cookies its own server gets; a file to the download path; a protected one nowhere.
  const sent = await popupAsk(listeners, { type: "media-download", tab: 9, url: "https://cdn.test/v/master.m3u8" });
  assert.equal(sent.ok, true);
  const v = natives(calls).find((m) => m.video);
  assert.deepEqual([v.explicit, v.src, v.url, v.title, v.cookies, v.referrer], [true, "https://cdn.test/v/master.m3u8", "https://watch.test/v/1", "A film", "sid=1", ""]);
  assert.deepEqual(calls.filter((c) => c[0] === "cookies").pop()[1], { url: "https://cdn.test/v/master.m3u8" });
  assert.deepEqual(v.cookieJar.map((c) => c.domain), [".tube.test"], "each cookie with its domain");
  await popupAsk(listeners, { type: "media-download", tab: 9, url: "https://files.test/movie.mp4" });
  const f = natives(calls).find((m) => m.url === "https://files.test/movie.mp4");
  assert.deepEqual([f.explicit, f.referrer, f.size, f.mime, f.video], [true, "https://watch.test/v/1", 52428800, "video/mp4", undefined]);
  assert.equal(f.filename, "", "a file with a name of its own is named by its address");
  await api.storage.local.set({ mediaTitleName: true });
  await popupAsk(listeners, { type: "media-download", tab: 9, url: "https://files.test/movie.mp4" });
  assert.equal(natives(calls).filter((m) => m.url === "https://files.test/movie.mp4").at(-1).filename, "A film - movie.mp4");
  // #345: an address that ends in a long hash names nothing: the tab's title does.
  const hashed = "https://files.test/SFp1NUcrZFRkRUVrUWlqM3paMitkakJIUW9JSFhOeEZkd0ZMNEc5UHpnZm5hRkY4Vis5MjlJU00xdDVqTk1vaw.mp4";
  listeners.responseStarted({ tabId: 9, frameId: 0, type: "media", url: hashed, responseHeaders: [{ name: "Content-Type", value: "video/mp4" }, { name: "Content-Length", value: "52428800" }] });
  await settle();
  await popupAsk(listeners, { type: "media-download", tab: 9, url: hashed });
  // A hash isn't worth keeping, with the switch on too: the title alone names it.
  assert.equal(natives(calls).filter((m) => m.url === hashed).at(-1).filename, "A film.mp4");
  await api.storage.local.set({ mediaTitleName: false });
  assert.equal(natives(calls).find((m) => m.url === hashed).filename, "A film.mp4");
  // #493: X's video server names each file with a short random id: the tab's title names it.
  const random = "https://video.twimg.com/ext_tw_video/1900000000000000000/pu/vid/avc1/720x1280/7HbL0kYxzF-fGjqd.mp4?tag=12";
  listeners.responseStarted({ tabId: 9, frameId: 0, type: "media", url: random, responseHeaders: [{ name: "Content-Type", value: "video/mp4" }, { name: "Content-Length", value: "52428800" }] });
  await settle();
  await popupAsk(listeners, { type: "media-download", tab: 9, url: random });
  assert.equal(natives(calls).find((m) => m.url === random).filename, "A film.mp4");
  const before = natives(calls).length;
  assert.deepEqual(await popupAsk(listeners, { type: "media-download", tab: 9, url: "https://drm.test/p/manifest.mpd" }), { ok: false, why: "drm" });
  assert.deepEqual(await popupAsk(listeners, { type: "media-download", tab: 9, url: "https://evil.test/x.mp4" }), { ok: false, why: "gone" });
  assert.equal(natives(calls).length, before, "nothing sent for a protected stream or an address the tab didn't load");
  ok("media list: downloads, never a protected one");

  // A move within the page keeps the list; another page clears it; so does closing the tab.
  listeners.tabUpdated(9, { url: "https://watch.test/v/1#t=30" });
  await settle();
  assert.equal((await popupAsk(listeners, { type: "media", tab: 9 })).media.length, 11);
  listeners.tabUpdated(9, { url: "https://watch.test/v/2" });
  await settle();
  assert.equal((await popupAsk(listeners, { type: "media", tab: 9 })).media.length, 0);
  listeners.responseStarted(res("https://files.test/movie.mp4", "media", H("video/mp4")));
  await settle();
  listeners.tabRemoved(9);
  await settle();
  assert.equal((await popupAsk(listeners, { type: "media", tab: 9 })).media.length, 0);
  ok("media list: cleared on another page, kept within one");
}
{
  // #695, #800: a video a server's program sends (`remote_control.php`, `stream.php?file=…`) is
  // listed and saved as the app's engine names it: the tab's title (or the `file=` value) and the
  // type its server said, never "remote_control.php · PHP". The popup's switch puts the title
  // before a real name.
  const tabs = { 9: { id: 9, url: "https://watch.test/v/2", title: "Movie: the title", incognito: false } };
  const { api, calls, listeners } = fakeApi({ firefox: false, frames: { 0: { href: "https://watch.test/v/2", players: [] } }, tabs });
  load(api, false);
  listeners.tabUpdated(9, { url: "https://watch.test/v/2" });
  await settle();
  const big = (type) => H(type, { "Content-Length": "176900000" });
  const script = "https://files.test/remote_control.php?id=7&t=1";
  const given = "https://files.test/baigiang/stream.php?file=FL262-1E01-4.mp4&token=x";
  const bare = "https://files.test/videoplayback?id=3";
  const real = "https://files.test/a/movie.mp4";
  for (const [u, type] of [[script, "video/mp4"], [given, "video/mp4"], [bare, "video/webm"], [real, "video/mp4"]]) {
    listeners.responseStarted(res(u, "media", big(type)));
  }
  await settle();
  const list = async () => (await popupAsk(listeners, { type: "media", tab: 9 })).media.map((m) => [m.name, m.ext]);
  assert.deepEqual(await list(), [
    ["Movie the title.mp4", "mp4"],
    ["FL262-1E01-4.mp4", "mp4"],
    ["Movie the title.webm", "webm"],
    ["movie.mp4", "mp4"],
  ]);
  const saved = async (u) => {
    await popupAsk(listeners, { type: "media-download", tab: 9, url: u });
    const m = natives(calls).filter((x) => x.url === u).at(-1);
    return [m.filename, m.title, m.mime];
  };
  assert.deepEqual(await saved(script), ["Movie the title.mp4", "Movie: the title", "video/mp4"]);
  // A name the app gives itself (the `file=` value, a real one) isn't sent: a server's own name
  // (Content-Disposition) still wins there.
  assert.deepEqual(await saved(given), ["", "Movie: the title", "video/mp4"]);
  assert.deepEqual(await saved(real), ["", "Movie: the title", "video/mp4"]);
  await api.storage.local.set({ mediaTitleName: true });
  assert.deepEqual(await list(), [
    ["Movie the title.mp4", "mp4"],
    ["Movie the title - FL262-1E01-4.mp4", "mp4"],
    ["Movie the title.webm", "webm"],
    ["Movie the title - movie.mp4", "mp4"],
  ]);
  assert.equal((await saved(given))[0], "Movie the title - FL262-1E01-4.mp4");
  assert.equal((await saved(bare))[0], "Movie the title.webm");
  // The popup's tag is the saved file's type (popup.js tagOf), its name the saved one (nameOf).
  const popup = readText("../../extension/popup.js");
  const part = (name) => popup.slice(popup.indexOf(`function ${name}(`), popup.indexOf("\n}\n", popup.indexOf(`function ${name}(`)) + 2);
  const shown = new Function(`const TYPES = {}; ${part("tagOf")}\n${part("nameOf")}\nreturn [tagOf, nameOf];`)();
  const [tagOf, nameOf] = shown;
  const listed = (await popupAsk(listeners, { type: "media", tab: 9 })).media;
  assert.deepEqual(listed.map((m) => `${nameOf(m)} · ${tagOf(m)}`), [
    "Movie the title.mp4 · MP4",
    "Movie the title - FL262-1E01-4.mp4 · MP4",
    "Movie the title.webm · WEBM",
    "Movie the title - movie.mp4 · MP4",
  ]);
  ok("media list: a script's video named by the title or its file= value, typed by its server (#695, #800)");
}
{
  // The names the extension gives a page's media are the app's engine's (crates/engine/src/naming.rs):
  // the same cases (crates/engine/tests/data/media-names.json), the same types, the same scripts.
  const ctx = { URL, URLSearchParams, console: quietConsole, setTimeout, clearTimeout, Promise, TextDecoder, fetch: fakeFetch, navigator: { userAgent: "UA" } };
  ctx.chrome = fakeApi({ firefox: false }).api;
  vm.runInNewContext(code, ctx);
  const cases = JSON.parse(readText("../../crates/engine/tests/data/media-names.json")).cases;
  for (const [u, mime, title, want] of cases) assert.equal(ctx.mediaName(u, mime, title, false).name, want, u);
  const naming = readText("../../crates/engine/src/naming.rs");
  const table = naming.slice(naming.indexOf("pub const TYPES"), naming.indexOf("];", naming.indexOf("pub const TYPES")));
  const rustTypes = Object.fromEntries([...table.matchAll(/\("([^"]+)", "([^"]+)"\)/g)].map((m) => [m[1], m[2]]));
  assert.ok(Object.keys(rustTypes).length > 30);
  const types = vm.runInNewContext("TYPE_EXTENSIONS", ctx);
  assert.deepEqual({ ...types }, rustTypes, "background.js' TYPE_EXTENSIONS is naming.rs' TYPES");
  const list = (name) => {
    const at = naming.indexOf(`pub const ${name}`);
    return [...naming.slice(at, naming.indexOf("];", at)).matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  };
  assert.deepEqual([...vm.runInNewContext("SCRIPT_EXTENSIONS", ctx)], list("SCRIPT_EXTENSIONS"));
  assert.deepEqual([...vm.runInNewContext("PAGE_EXTENSIONS", ctx)], list("PAGE_EXTENSIONS"));
  const video = readText("../../extension/video.js");
  const scripts = JSON.parse(/const SCRIPT_EXTENSIONS = (\[[^\]]+\]);/.exec(video)[1]);
  assert.deepEqual(scripts, [...list("SCRIPT_EXTENSIONS"), ...list("PAGE_EXTENSIONS")], "video.js knows the same scripts and pages");
  // The button over a plain file says its type as the address says it: a script's file= value's,
  // none for a script alone (not "PHP").
  const at = video.indexOf("  function fileType(");
  const fileType = new Function(`const SCRIPT_EXTENSIONS = ${JSON.stringify(scripts)};\n${video.slice(at, video.indexOf("\n  }\n", at) + 4)}\nreturn fileType;`)();
  assert.equal(fileType("https://u.test/stream.php?file=FL262-1E01-4.mp4&token=x"), "mp4");
  assert.equal(fileType("https://u.test/remote_control.php?id=1"), "");
  assert.equal(fileType("https://u.test/v/clip.webm?x=1"), "webm");
  assert.equal(fileType("https://u.test/stream.php?file=setup.exe"), "");
  ok("media names: the extension's are the engine's (types, scripts, cases)");
}
{
  // Bounded: a page loading file after file keeps at most 60 per tab, its first stream (the one
  // the button sends) included; at most 50 tabs.
  served = {};
  const { api, listeners } = fakeApi({ firefox: true, frames: { 0: { href: "https://live.test/", players: [] } } });
  load(api, true);
  for (let tab = 100; tab < 160; tab++) listeners.responseStarted(res("https://x.test/a.mp4", "media", H("video/mp4"), { tabId: tab }));
  listeners.responseStarted(res("https://live.test/s/master.m3u8", "xmlhttprequest", H("application/vnd.apple.mpegurl")));
  for (let i = 0; i < 500; i++) listeners.responseStarted(res(`https://live.test/clip${i}.mp4`, "media", H("video/mp4")));
  await settle();
  const { media } = await popupAsk(listeners, { type: "media", tab: 9 });
  assert.equal(media.length, 60);
  assert.equal(media[0].url, "https://live.test/s/master.m3u8");
  assert.equal(media[59].url, "https://live.test/clip499.mp4");
  assert.equal((await popupAsk(listeners, { type: "media", tab: 100 })).media.length, 0, "the least recent tabs go");
  assert.equal((await popupAsk(listeners, { type: "media", tab: 159 })).media.length, 1);
  ok("media list: bounded per tab and in tabs");
}
{
  // A stream an embedded player (a frame) loaded: the frame's page goes as its page, the tab's
  // as the referrer, as the button over videos sends it.
  served = { "https://emb.test/e/master.m3u8": { body: "#EXTM3U\n#EXT-X-STREAM-INF:RESOLUTION=1280x720\nhd.m3u8\n" } };
  const frames = { 0: { href: "https://blog.test/post", players: [] }, 2: { href: "https://emb.test/player/1", players: [] } };
  const tabs = { 9: { id: 9, url: "https://blog.test/post", title: "Post" } };
  const { api, calls, listeners } = fakeApi({ firefox: false, frames, tabs });
  load(api, false);
  listeners.responseStarted(res("https://emb.test/e/master.m3u8", "xmlhttprequest", H("application/vnd.apple.mpegurl"), { frameId: 2 }));
  await settle();
  assert.equal((await popupAsk(listeners, { type: "media-download", tab: 9, url: "https://emb.test/e/master.m3u8" })).ok, true);
  const v = natives(calls).find((m) => m.video);
  assert.deepEqual([v.url, v.referrer, v.src], ["https://emb.test/player/1", "https://blog.test/post", "https://emb.test/e/master.m3u8"]);
  ok("media list: a frame's stream goes with the frame's page");
}
{
  // #900: what the browser sent with a stream (its Referer, Origin and Cookie; Chromium shows
  // them with extraHeaders only) goes with it, from the media list and from the button over its
  // player: the Referer and Origin its player sent, and the cookies it sent that no store lists
  // (a frame's own) beside the store's, for its host. A request that failed leaves nothing.
  const ask = (listeners, m, sender) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  for (const firefox of [false, true]) {
    const frames = { 0: { href: "https://anime.test/ep/1", players: [] }, 2: { href: "https://player.video.test/embed/x", players: [] } };
    const tabs = { 9: { id: 9, url: "https://anime.test/ep/1", title: "Episode 1" } };
    const { api, calls, listeners } = fakeApi({ firefox, frames, tabs, rules: { videoLookup: true }, lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1" } }) });
    load(api, firefox);
    await settle();
    assert.deepEqual(JSON.parse(JSON.stringify(listeners.sendHeadersSpec[1])), firefox ? ["requestHeaders"] : ["requestHeaders", "extraHeaders"]);
    const url = "https://cdn.video.test/manifest/x.m3u8?sec=abc";
    const headers = [
      { name: "Accept", value: "*/*" },
      { name: "Origin", value: "https://player.video.test" },
      { name: "Referer", value: "https://player.video.test/" },
      { name: "Cookie", value: "sid=1; part=p1" },
    ];
    // Another request that failed (its answer is another's), then the stream's.
    listeners.sendHeaders({ requestId: "6", tabId: 9, frameId: 0, url: "https://cdn.video.test/x.m3u8", requestHeaders: [{ name: "Origin", value: "https://wrong.test" }] });
    listeners.errorOccurred({ requestId: "6" });
    listeners.responseStarted(res("https://cdn.video.test/x.m3u8", "xmlhttprequest", H("application/vnd.apple.mpegurl"), { requestId: "6" }));
    listeners.sendHeaders({ requestId: "7", tabId: 9, frameId: 2, url, requestHeaders: headers });
    listeners.responseStarted(res(url, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { frameId: 2, requestId: "7" }));
    await settle();
    assert.equal((await popupAsk(listeners, { type: "media-download", tab: 9, url })).ok, true);
    const v = natives(calls).find((m) => m.video);
    assert.deepEqual(v.fetchedWith, { referer: "https://player.video.test/", origin: "https://player.video.test" });
    assert.equal(v.cookies, "sid=1; part=p1", "the header the browser sent for it");
    assert.deepEqual(
      v.cookieJar.map((c) => [c.name, c.value, c.domain, c.hostOnly]),
      [
        ["sid", "1", ".tube.test", false],
        ["part", "p1", "cdn.video.test", true],
      ],
      "the store's, and the frame's own for its host",
    );
    await popupAsk(listeners, { type: "media-download", tab: 9, url: "https://cdn.video.test/x.m3u8" });
    const failed = natives(calls).filter((m) => m.video).at(-1);
    assert.deepEqual([failed.src, failed.fetchedWith], ["https://cdn.video.test/x.m3u8", undefined], "nothing kept from a failed request");
    // The button over the frame's player (playing from blob:): its stream, the same way.
    const sender = { id: "ours", url: "https://player.video.test/embed/x", frameId: 2, tab: { id: 9, url: "https://anime.test/ep/1", incognito: false } };
    await ask(listeners, { type: "video-lookup", src: "blob:https://player.video.test/1", title: "" }, sender);
    const m = natives(calls).find((x) => x.videoLookup);
    assert.equal(m.videoLookup.src, url);
    assert.deepEqual(m.fetchedWith, { referer: "https://player.video.test/", origin: "https://player.video.test" });
    assert.equal(m.cookieJar.length, 2);
  }
  ok("a stream goes with the Referer, Origin and cookies its player sent (#900)");
}
{
  // A YouTube tab signed in as another of the browser's Google accounts than the first: its
  // page's requests to YouTube's API name the account (X-Goog-AuthUser, its place among the
  // signed-in ones; X-Goog-PageId, a brand channel's), and the last one goes with the button's
  // click and the quality menu's look-up, so yt-dlp asks as that account (a members-only video).
  // The first account's own channel, a request naming none, or another site's add nothing. Kept
  // in the session's storage while the service worker sleeps; forgotten with the tab.
  const ask = (listeners, m, sender) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  for (const firefox of [false, true]) {
    const watch = "https://www.youtube.com/watch?v=2s8ryZpSkwc";
    const tabs = { 9: { id: 9, url: watch, title: "A members' video - YouTube" } };
    const session = {};
    const opts = { firefox, tabs, session, rules: { videoLookup: true }, lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1" } }) };
    const { api, calls, listeners } = fakeApi(opts);
    load(api, firefox);
    await settle();
    let n = 0;
    const sent = (l, url, user, page) =>
      l.sendHeaders({
        requestId: String(++n),
        tabId: 9,
        frameId: 0,
        url,
        requestHeaders: [{ name: "Accept", value: "*/*" }, ...(user === undefined ? [] : [{ name: "X-Goog-AuthUser", value: user }]), ...(page ? [{ name: "X-Goog-PageId", value: page }] : [])],
      });
    const player = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
    const sender = { id: "ours", url: watch, frameId: 0, tab: { id: 9, url: watch, incognito: false } };
    const click = async (l, c) => {
      await ask(l, { type: "video", url: watch }, sender);
      return natives(c).filter((m) => m.video).at(-1);
    };
    // The watch page loads as the first account's, then its player asks as the chosen one's.
    sent(listeners, player, "0");
    sent(listeners, player, "3");
    sent(listeners, "https://www.youtube.com/youtubei/v1/log_event?alt=json");
    await settle();
    assert.deepEqual((await click(listeners, calls)).googleAccount, { authUser: 3 });
    assert.deepEqual(session.googleAccounts, { 9: { authUser: 3 } }, "kept while the worker sleeps");
    await ask(listeners, { type: "video-lookup", url: watch, src: "blob:https://www.youtube.com/1", title: "" }, sender);
    assert.deepEqual(natives(calls).find((x) => x.videoLookup).googleAccount, { authUser: 3 }, "the quality menu's look-up too");
    // A brand channel of the first account: its page id.
    sent(listeners, player, "0", "113456789012345678901");
    await settle();
    assert.deepEqual((await click(listeners, calls)).googleAccount, { authUser: 0, pageId: "113456789012345678901" });
    // Another site naming an account, or a value that isn't one: nothing changes.
    sent(listeners, "https://www.youtube.com.evil.test/youtubei/v1/player", "5");
    sent(listeners, player, "1; x");
    sent(listeners, player, "2", "1\r\nX-Evil: 1");
    await settle();
    assert.deepEqual((await click(listeners, calls)).googleAccount, { authUser: 2 }, "the page id that could break a header left out");
    // Back to the first account's own channel: nothing goes, yt-dlp picks it anyway.
    sent(listeners, player, "0");
    await settle();
    assert.equal((await click(listeners, calls)).googleAccount, undefined);
    assert.deepEqual(session.googleAccounts, {});
    // The worker stopped and started again: the account the tab used is still known.
    sent(listeners, player, "3");
    await settle();
    const again = fakeApi(opts);
    load(again.api, firefox);
    await settle();
    assert.deepEqual((await click(again.listeners, again.calls)).googleAccount, { authUser: 3 }, "after the worker's restart");
    again.listeners.tabRemoved(9);
    await settle();
    assert.deepEqual(session.googleAccounts, {}, "forgotten with the tab");
  }
  ok("a YouTube tab's Google account goes with its video, for a members-only video of another account");
}
{
  // The browser stopped the script and started it again: what the tab loaded is read back.
  const session = {};
  const first = fakeApi({ firefox: false, session });
  load(first.api, false);
  first.listeners.responseStarted(res("https://files.test/kept.mp4", "media", H("video/mp4")));
  await new Promise((r) => setTimeout(r, 300));
  const again = fakeApi({ firefox: false, session, frames: {} });
  load(again.api, false);
  const { media } = await popupAsk(again.listeners, { type: "media", tab: 9 });
  assert.deepEqual(
    media.map((m) => m.url),
    ["https://files.test/kept.mp4"],
  );
  // The popup opened in a tab of its own (popup.html?page=) is still the popup.
  const state = await new Promise((r) =>
    again.listeners.message({ type: "media", tab: 9 }, { id: "ours", url: "chrome-extension://ours/popup.html?page=x", tab: { id: 4 } }, r),
  );
  assert.equal(JSON.parse(JSON.stringify(state)).media.length, 1);
  ok("media list: kept across the script's restarts; the popup in a tab");
}

// #171: a manifest whose address and type don't say so (text/plain, octet-stream, no .m3u8 or
// .mpd) is noted, never read on sight, and read (its first 4 KB) only when a stream is asked
// for: the popup's list for a frame whose player plays from a blob:, the button, the menu.
{
  const PL = "https://cdn.test/p/playlist?id=7";
  const PL_720 = "https://cdn.test/p/playlist?id=7&v=720";
  const DASH = "https://cdn.test/q/manifest?id=7";
  const CONFIG = "https://cdn.test/p/config?id=7";
  const FEED = "https://cdn.test/p/feed";
  const LONG = "https://cdn.test/p/log";
  served = {
    [PL]: { body: "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1280000,RESOLUTION=1280x720\nplaylist?id=7&v=720\n" },
    [PL_720]: { body: "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4.0,\nseg?i=0\n#EXT-X-ENDLIST\n" },
    // With a byte order mark and a comment before the MPD.
    [DASH]: { body: `﻿<?xml version="1.0"?>\n<!-- made by a packager -->\n${MPD(false).replace(/^<\?xml[^>]*\?>\n/, "")}` },
    [CONFIG]: { body: '{"autoplay":true}' },
    [FEED]: { body: '<?xml version="1.0"?><rss><channel><title>MPD news</title></channel></rss>' },
    // Text going on and on: only its start is read.
    [LONG]: { body: "x".repeat(200_000) },
  };
  const blob = { 0: { href: "https://watch.test/v/3", players: [{ src: "blob:https://watch.test/a", w: 0, h: 0, duration: 0, drm: false }] } };
  const tabs = { 9: { id: 9, url: "https://watch.test/v/3", title: "Clip", incognito: false } };
  const { api, calls, listeners } = fakeApi({ firefox: false, frames: blob, tabs });
  load(api, false);
  listeners.tabUpdated(9, { url: "https://watch.test/v/3" });
  await settle();
  fetched.length = 0;
  for (const d of [
    res(PL, "xmlhttprequest", H("text/plain; charset=utf-8")),
    res(PL_720, "xmlhttprequest", H("text/plain")),
    res("https://cdn.test/p/seg?i=0", "xmlhttprequest", H("video/mp2t")),
    res(DASH, "xmlhttprequest", H("application/octet-stream")),
    res(CONFIG, "xmlhttprequest", H("text/plain")),
    res(FEED, "other", H("application/xml")),
    res(LONG, "xmlhttprequest", []),
    // Not possible manifests: too large, a piece, a media element's own file, a page, JSON.
    res("https://cdn.test/p/huge", "xmlhttprequest", H("text/plain", { "Content-Length": String(3 << 20) })),
    res("https://cdn.test/p/part", "xmlhttprequest", H("application/octet-stream", { "Content-Range": "bytes 0-9/99" }), { statusCode: 206 }),
    res("https://cdn.test/p/el", "media", H("text/plain")),
    res("https://cdn.test/p/page", "xmlhttprequest", H("text/html")),
    res("https://cdn.test/p/api", "xmlhttprequest", H("application/json")),
  ]) {
    listeners.responseStarted(d);
  }
  await settle();
  assert.equal(fetched.length, 0, "nothing read on sight");
  const { media } = await popupAsk(listeners, { type: "media", tab: 9 });
  assert.deepEqual(
    media.map((m) => [m.kind, m.url]),
    [
      ["hls", PL],
      ["dash", DASH],
    ],
    "the manifests become streams (the variant inside its master); the rest stays unlisted",
  );
  assert.deepEqual(media[0].heights, [720]);
  assert.deepEqual([media[1].heights, media[1].duration], [[1080, 480], 90]);
  const sniffed = new Set(fetched.map(([u]) => u));
  for (const u of [PL, PL_720, DASH, CONFIG, FEED, LONG]) assert.ok(sniffed.has(u), `read: ${u}`);
  for (const u of ["https://cdn.test/p/huge", "https://cdn.test/p/part", "https://cdn.test/p/el", "https://cdn.test/p/page", "https://cdn.test/p/api"]) {
    assert.ok(!sniffed.has(u), `never read: ${u}`);
  }
  // 4 KB, and the stream's own read-ahead of a chunk or two.
  assert.ok(served[LONG].read <= 6 * 1024, `only the start read (${served[LONG].read} of 200000 bytes)`);
  assert.ok(fetched.every(([, c]) => c === "include"), "read with the site's cookies");
  const reads = fetched.length;
  await popupAsk(listeners, { type: "media", tab: 9 });
  assert.equal(fetched.length, reads, "each read once");
  ok("#171: manifests without .m3u8/.mpd or their type: noted, read only when asked, listed");
}
{
  // SVT Play (#377): the player first loads .../dash-full.mpd, a JSON answer naming the manifest,
  // then the manifest itself from an address without .mpd. The button must send the manifest.
  const SWITCHER = "https://switcher.test/resolve/1/dash-full.mpd";
  const REAL = "https://api.test/manifest?manifestUrl=x";
  served = { [SWITCHER]: { body: '{"location":"https://cdn.test/dash-full.mpd"}' } };
  const blob = { 0: { href: "https://watch.test/v/5", players: [{ src: "blob:https://watch.test/a", w: 0, h: 0, duration: 0, drm: false }] } };
  const tabs = { 9: { id: 9, url: "https://watch.test/v/5", title: "Clip", incognito: false } };
  const sender = { id: "ours", url: "https://watch.test/v/5", frameId: 0, tab: { id: 9, url: "https://watch.test/v/5" } };
  {
    const { api, calls, listeners } = fakeApi({ firefox: false, frames: blob, tabs });
    load(api, false);
    listeners.tabUpdated(9, { url: "https://watch.test/v/5" });
    await settle();
    fetched.length = 0;
    listeners.responseStarted(res(SWITCHER, "xmlhttprequest", H("application/json")));
    listeners.responseStarted(res(REAL, "xmlhttprequest", H("application/dash+xml")));
    await settle();
    await new Promise((r) => listeners.message({ type: "video", src: "" }, sender, r));
    assert.equal(natives(calls).find((x) => x.video).src, REAL, "the manifest, not the JSON that names it");
    assert.ok(!fetched.some(([u]) => u === SWITCHER), "a real stream known: the other isn't even read");
  }
  {
    // Alone, it is read when a stream is asked for: JSON is no stream, so nothing goes as one.
    const { api, calls, listeners } = fakeApi({ firefox: false, frames: blob, tabs });
    load(api, false);
    listeners.tabUpdated(9, { url: "https://watch.test/v/5" });
    await settle();
    fetched.length = 0;
    listeners.responseStarted(res(SWITCHER, "xmlhttprequest", H("application/json")));
    await settle();
    await new Promise((r) => listeners.message({ type: "video", src: "" }, sender, r));
    const m = natives(calls).find((x) => x.video);
    assert.equal(m.url, "https://watch.test/v/5", "the page goes");
    assert.equal(m.src, undefined, "no stream");
    assert.ok(fetched.some(([u]) => u === SWITCHER), "read before believed");
  }
  {
    // What keeps working: a .m3u8 or .mpd served as its own type, as text or as a file, is a stream
    // on sight; one served as something else is a stream too once read and found to be one.
    const OK_HLS = "https://cdn.test/a/index.m3u8";
    const TXT_MPD = "https://cdn.test/b/stream.mpd";
    const ODD = "https://cdn.test/c/odd.m3u8";
    served = { [ODD]: { body: "#EXTM3U"+String.fromCharCode(10)+"#EXT-X-ENDLIST"+String.fromCharCode(10) } };
    const { api, calls, listeners } = fakeApi({ firefox: false, frames: blob, tabs });
    load(api, false);
    listeners.tabUpdated(9, { url: "https://watch.test/v/5" });
    await settle();
    fetched.length = 0;
    listeners.responseStarted(res(OK_HLS, "xmlhttprequest", H("application/vnd.apple.mpegurl")));
    listeners.responseStarted(res(TXT_MPD, "xmlhttprequest", H("text/plain")));
    await settle();
    assert.equal(fetched.length, 0, "not read to be believed");
    assert.deepEqual((await popupAsk(listeners, { type: "media", tab: 9 })).media.map((m) => m.url).sort(), [OK_HLS, TXT_MPD].sort());
    listeners.tabUpdated(9, { url: "https://watch.test/v/6" });
    await settle();
    listeners.responseStarted(res(ODD, "xmlhttprequest", H("video/mp2t")));
    await settle();
    await new Promise((r) => listeners.message({ type: "video", src: "" }, { ...sender, url: "https://watch.test/v/6", tab: { id: 9, url: "https://watch.test/v/6" } }, r));
    assert.equal(natives(calls).filter((x) => x.video).pop().src, ODD, "read, and it is one");
  }
  ok("#377: a .mpd or .m3u8 address answering JSON is no stream: read first, the real manifest goes");
}
{
  // The popup reads nothing for a frame whose players have files of their own (no MediaSource).
  served = { "https://cdn.test/p/playlist?id=8": { body: "#EXTM3U\n#EXT-X-ENDLIST\n" } };
  const files = { 0: { href: "https://watch.test/v/4", players: [{ src: "https://files.test/movie.mp4", w: 0, h: 0, duration: 0, drm: false }] } };
  const { api, listeners } = fakeApi({ firefox: false, frames: files, tabs: { 9: { id: 9, url: "https://watch.test/v/4" } } });
  load(api, false);
  listeners.tabUpdated(9, { url: "https://watch.test/v/4" });
  await settle();
  fetched.length = 0;
  listeners.responseStarted(res("https://cdn.test/p/playlist?id=8", "xmlhttprequest", H("text/plain")));
  await settle();
  assert.deepEqual((await popupAsk(listeners, { type: "media", tab: 9 })).media, []);
  assert.equal(fetched.length, 0, "no player fed by a MediaSource: nothing read");
  ok("#171: nothing read where no player plays from a blob:");
}
{
  // The button over a player playing from a blob: and the right-click menu: no stream known, the
  // frame's possible manifests are read and the one that is goes; a frame of its own first.
  const PL = "https://emb.test/e/playlist?id=9";
  served = {
    [PL]: { body: "#EXTM3U\n#EXT-X-STREAM-INF:RESOLUTION=640x360\nplaylist?id=9&v=360\n" },
    "https://emb.test/e/settings": { body: "volume=1" },
    "https://blog.test/ads/list": { body: "#EXTM3U\n#EXTINF:5,\nad.ts\n" },
  };
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  // The page's own frame loaded another playlist (an ad's); the player's frame (2) its stream.
  listeners.responseStarted({ tabId: 7, frameId: 0, url: "https://blog.test/ads/list", type: "xmlhttprequest", statusCode: 200, responseHeaders: H("text/plain") });
  listeners.responseStarted({ tabId: 7, frameId: 2, url: "https://emb.test/e/settings", type: "xmlhttprequest", statusCode: 200, responseHeaders: H("text/plain") });
  listeners.responseStarted({ tabId: 7, frameId: 2, url: PL, type: "xmlhttprequest", statusCode: 200, responseHeaders: H("application/octet-stream") });
  await settle();
  fetched.length = 0;
  await listeners.menu(
    { menuItemId: "mdm-link", srcUrl: "blob:https://emb.test/1", frameId: 2, frameUrl: "https://emb.test/player", pageUrl: "https://blog.test/post" },
    { id: 7, incognito: false },
  );
  await settle();
  const m = natives(calls).find((x) => x.video);
  assert.deepEqual([m.url, m.src], ["https://emb.test/player", PL], "the menu: the frame's sniffed stream");
  assert.ok(!fetched.some(([u]) => u === "https://blog.test/ads/list"), "the frame's own found: the page's frame isn't read");
  assert.ok(calls.some((c) => c[0] === "cookies" && c[1].url === PL), "the stream's cookies");
  // The button in the page's frame (0): none of its own known yet; its frame's read, it goes.
  const sender = { id: "ours", url: "https://blog.test/post", frameId: 0, tab: { id: 7, url: "https://blog.test/post" } };
  await new Promise((r) => listeners.message({ type: "video", src: "" }, sender, r));
  assert.equal(natives(calls).filter((x) => x.video).pop().src, "https://blog.test/ads/list", "the button: its own frame's");
  ok("#171: the button and the menu read the frame's possible manifests when no stream is known");
}

// The button's logo is the extension's own icon, kept in video.js as data.
{
  const video = readText("../../extension/video.js");
  const icon = readFileSync(new URL("../../extension/icons/icon-48.png", import.meta.url)).toString("base64");
  assert.ok(video.includes(`"data:image/png;base64,${icon}"`), "video.js's LOGO is extension/icons/icon-48.png");
  // Loaded as the button shows, not as the script starts (#3638: a load of its own in an empty
  // frame a page sends a form into).
  const loads = [...video.matchAll(/\.src = LOGO/g)].map((m) => m.index);
  const from = video.indexOf("function wearLogo()");
  assert.ok(loads.length === 1 && loads[0] > from && loads[0] < video.indexOf("function show(v)", from), "video.js loads its logo in wearLogo only");
  assert.equal(video.match(/\bwearLogo\(\)/g).length, 2, "video.js's wearLogo is called once, in show");
  ok("video button logo");
}

// video.js's videoPage, with what it calls (from it to its end mark), run against `location` and
// `document`: the address the button hands the app for a <video>.
const videoPageOn = (() => {
  const source = readText("../../extension/video.js");
  const start = source.indexOf("function videoPage(v) {");
  const end = source.indexOf("// ---- the video's own address: end.");
  assert.ok(start > 0 && end > start, "video.js has videoPage and its end mark");
  const body = `${source.slice(start, end)}; return videoPage;`;
  return (location, document) => new Function("location", "document", body)(location, document);
})();

// "Hide on this video" (video.js): a player reused for the next video in a feed shows the button
// for it again; one hidden before it had an address stays hidden once it gets one (#1879).
{
  const source = readText("../../extension/video.js");
  const start = source.indexOf('  // ---- "Hide on this video": from here');
  const end = source.indexOf('  // ---- "Hide on this video": end.');
  assert.ok(start > 0 && end > start, "video.js has Hide on this video and its end mark");
  const fresh = () => new Function(`${source.slice(start, end)}; return { dismiss, isDismissed };`)();
  {
    const { dismiss, isDismissed } = fresh();
    const v = { currentSrc: "https://feed.test/1.mp4" };
    dismiss(v);
    assert.ok(isDismissed(v), "hidden");
    v.currentSrc = "";
    assert.ok(isDismissed(v), "between two videos");
    v.currentSrc = "https://feed.test/2.mp4";
    assert.ok(!isDismissed(v), "the next post's video");
    assert.ok(isDismissed({ currentSrc: "https://feed.test/1.mp4" }), "the hidden video, in another element");
  }
  {
    const { dismiss, isDismissed } = fresh();
    const v = { currentSrc: "" };
    dismiss(v);
    assert.ok(isDismissed(v), "hidden before it had an address");
    v.currentSrc = "https://feed.test/3.mp4";
    assert.ok(isDismissed(v), "still hidden once it has one");
    v.currentSrc = "https://feed.test/4.mp4";
    assert.ok(!isDismissed(v), "the next post's video");
    assert.ok(!isDismissed({ currentSrc: "" }), "another element");
  }
  ok("#1879: Hide on this video follows the video in a reused player");
}

// The top layer (video.js layerOf): a video in full screen itself, in a player in full screen, in
// a modal dialog or an open popover (across a shadow root) puts the button in the top layer, over
// that element; a dialog that isn't modal, a closed popover or none leave it as it was.
{
  const source = readText("../../extension/video.js");
  const start = source.indexOf("  // ---- the top layer: from here");
  const end = source.indexOf("  // ---- the top layer: end.");
  assert.ok(start > 0 && end > start, "video.js has layerOf and its end mark");
  const upFrom = (n) => n.parentElement || (n.parentNode && n.parentNode.host) || null;
  const layerOf = new Function("upFrom", `${source.slice(start, end)}; return layerOf;`)(upFrom);
  // A fake element: its name, its parent (an element, or a shadow root's host), the pseudo-classes
  // it matches.
  const el = (localName, parent = null, states = [], shadowed = false) => {
    const e = {
      localName,
      parentElement: shadowed ? null : parent,
      parentNode: shadowed ? { host: parent } : parent,
      matches: (sel) => states.includes(sel),
      contains: (o) => {
        for (let n = o; n; n = upFrom(n)) if (n === e) return true;
        return false;
      },
    };
    return e;
  };
  const body = el("body");
  const plain = el("video", el("div", body));
  assert.equal(layerOf(plain, null), null, "a plain video: not in the top layer");
  const own = el("video", body);
  assert.equal(layerOf(own, own), own, "the video itself in full screen");
  const player = el("div", body);
  const inPlayer = el("video", player);
  assert.equal(layerOf(inPlayer, player), player, "its player in full screen");
  assert.equal(layerOf(plain, player), null, "another element in full screen: not this video's layer");
  const modal = el("dialog", body, [":modal"]);
  const inModal = el("video", el("div", modal));
  assert.equal(layerOf(inModal, null), modal, "a modal dialog around it");
  assert.equal(layerOf(el("video", el("dialog", body)), null), null, "a dialog shown without showModal: in the page");
  const pop = el("div", body, [":popover-open"]);
  const host = el("x-player", pop);
  const inShadow = el("video", host, [], true);
  assert.equal(layerOf(inShadow, null), pop, "an open popover, the video in a shadow root inside it");
  assert.equal(layerOf(el("video", el("div", body)), null), null, "a closed popover");
  const old = el("video", el("dialog", body));
  old.parentElement.matches = () => {
    throw new Error("unknown pseudo-class");
  };
  assert.equal(layerOf(old, null), null, "a browser without :modal or :popover-open");
  assert.equal(layerOf(null, null), null, "no video");
  ok("video.js: a video in the top layer (full screen, a modal dialog, a popover) gets its button over it");
}

// Ads (video.js adVideo): a pre-roll ad's player, from Google's ad servers or in an ad frame, gets
// no button; the page's own video does, whatever its address (YouTube's googlevideo.com included).
{
  const source = readText("../../extension/video.js");
  const start = source.indexOf("  // ---- ads: from here");
  const end = source.indexOf("  // ---- ads: end.");
  assert.ok(start > 0 && end > start, "video.js has adVideo and its end mark");
  const adVideo = new Function(`${source.slice(start, end)}; return adVideo;`)();
  const v = (currentSrc) => ({ currentSrc, getAttribute: () => null });
  const page = "https://news.example.test/story";
  assert.ok(adVideo(v("https://redirector.gvt1.com/videoplayback/id/abc/itag/22/source/dclk_video_ads"), page), "IMA's ad file");
  assert.ok(adVideo(v("https://s0.2mdn.net/videoplayback/abc.mp4"), page), "DoubleClick's video server");
  assert.ok(adVideo(v("https://tpc.googlesyndication.com/simgad/123.mp4"), page), "an ad server's file");
  assert.ok(adVideo(v("blob:https://imasdk.googleapis.com/1"), "https://imasdk.googleapis.com/js/core/bridge.html"), "in IMA's own frame");
  assert.ok(!adVideo(v("https://news.example.test/media/story.mp4"), page), "the page's own file");
  assert.ok(!adVideo(v("blob:https://news.example.test/2"), page), "the page's own stream");
  assert.ok(!adVideo(v("https://rr1---sn-abc.googlevideo.com/videoplayback?id=1"), "https://www.youtube.com/watch?v=x"), "YouTube's own video");
  assert.ok(!adVideo(v("https://redirector.gvt1.com/edgedl/chrome/update.crx"), page), "the redirector's other files");
  assert.ok(!adVideo(v(""), page), "no address yet");
  assert.ok(!adVideo({ currentSrc: "", getAttribute: () => "https://s0.2mdn.net/ad.mp4" }, "not an address"), "an address it can't read: not an ad");
  ok("video.js: a pre-roll ad's player gets no button, the page's own video does");
}

// A page's own sound player (video.js soundBox, #2324): an <audio> the page keeps out of sight
// while its own waveform and buttons play it (Freesound's: display: none, 0 x 0, in a 785 x 330
// player on a sound's page, 212 x 115 ones in a list) gets the button over that player; the box
// must be the size of a sound player and hold no other player. A sound the page fetched or
// streams itself (blob:, no controls, in a player bar across the page) gets it once played. A
// shown <audio> keeps its own button; a page's hidden sounds elsewhere, or one with nothing to
// play, get none.
{
  const source = readText("../../extension/video.js");
  const start = source.indexOf("  // ---- a page's own sound player: from here");
  const end = source.indexOf("  // ---- a page's own sound player: end.");
  assert.ok(start > 0 && end > start, "video.js has soundBox and its end mark");
  const body = { name: "body" };
  const html = { name: "html" };
  const soundBox = new Function("document", "MIN_W", "MIN_AUDIO_H", `${source.slice(start, end)}; return soundBox;`)(
    { body, documentElement: html },
    200,
    24,
  );
  // A box of `w` x `h` holding `media` players, inside `parent`.
  const box = (w, h, parent = body, media = 1) => ({
    parentElement: parent,
    getBoundingClientRect: () => ({ width: w, height: h }),
    querySelectorAll: (sel) => (sel === "audio, video" ? { length: media } : { length: 0 }),
  });
  const sound = (parent, over = {}) => ({
    isConnected: true,
    currentSrc: "https://cdn.test/previews/1-lq.mp3",
    controls: true,
    paused: true,
    played: { length: 0 },
    parentElement: parent,
    getBoundingClientRect: () => ({ width: 0, height: 0 }),
    ...over,
  });
  const column = box(785, 1097);
  const player = box(785, 330, column);
  assert.equal(soundBox(sound(player)), player, "a sound's page: its big player");
  const card = box(212, 120, box(849, 120));
  const small = box(212, 115, card);
  assert.equal(soundBox(sound(small)), small, "a list of sounds: each one's small player");
  const wrap = box(0, 0, player);
  assert.equal(soundBox(sound(box(40, 40, wrap))), player, "the nearest box the size of a player, a few levels up");
  assert.equal(soundBox(sound(player, { getBoundingClientRect: () => ({ width: 300, height: 54 }) })), null, "shown with its own controls: its own button");
  assert.equal(soundBox(sound(player, { currentSrc: "" })), null, "nothing to play yet");
  const bar = box(1349, 70, column);
  const fetched = { currentSrc: "blob:https://site.test/0b6f", controls: false };
  assert.equal(soundBox(sound(bar, { ...fetched, played: { length: 1 } })), bar, "a sound the page fetched or streams (blob:), played: its player bar");
  assert.equal(soundBox(sound(bar, fetched)), null, "the same, never played: nothing says it is a player's");
  assert.equal(soundBox(sound(player, { currentSrc: "data:audio/wav;base64,UklGRg==" })), null, "a data: address: nothing to send");
  assert.equal(soundBox(sound(player, { isConnected: false })), null, "no longer on the page");
  assert.equal(soundBox(sound(player, { controls: false })), null, "no controls, never played: a page's sound, not a player's");
  assert.equal(soundBox(sound(player, { controls: false, played: { length: 1 } })), player, "played from the page's own buttons");
  assert.equal(soundBox(sound(player, { controls: false, paused: false })), player, "playing from them");
  assert.equal(soundBox(sound(box(785, 330, column, 2))), null, "a box holding two players is neither's");
  assert.equal(soundBox(sound(column)), null, "a column of the page, too tall for a player");
  assert.equal(soundBox(sound(body)), null, "straight in the page's body");
  assert.equal(soundBox(sound(box(10, 10, box(10, 10, box(10, 10, box(10, 10, player)))))), null, "a player more than four levels up");
  ok("#2324: a sound its page plays from a player of its own: the button over that player");
}

// video.js paintedOver: a transparent <video> whose player paints its picture on a canvas over the
// same box (TikTok's in Chromium) is shown; one with no such canvas, a canvas elsewhere, of another
// size or hidden, isn't.
{
  const source = readText("../../extension/video.js");
  const start = source.indexOf("  // ---- painted: from here");
  const end = source.indexOf("  // ---- painted: end.");
  assert.ok(start > 0 && end > start, "video.js has paintedOver and its end mark");
  assert.ok(source.includes("(Number(s.opacity) > 0.05 || paintedOver(v, r))"), "eligible() asks paintedOver for a transparent video");
  const rect = (left, top, width, height) => ({ left, top, width, height });
  const canvas = (r, style = {}) => ({ getBoundingClientRect: () => r, style: { visibility: "visible", display: "inline", opacity: "1", ...style } });
  const painted = (canvases, parent = true) => {
    const getComputedStyle = (e) => e.style;
    const fn = new Function("getComputedStyle", `${source.slice(start, end)}; return paintedOver;`)(getComputedStyle);
    const v = { parentElement: parent ? { querySelectorAll: (sel) => (sel === "canvas" ? canvases : []) } : null };
    return fn(v, rect(300, 16, 435, 773));
  };
  assert.ok(painted([canvas(rect(300, 16, 435, 773))]), "TikTok's: a canvas over the same box");
  assert.ok(painted([canvas(rect(10, 10, 433, 773)), canvas(rect(301, 17, 434, 772))]), "the one over the video counts, a placeholder elsewhere doesn't");
  assert.ok(!painted([]), "a transparent video with nothing painted: hidden");
  assert.ok(!painted([canvas(rect(300, 16, 200, 100))]), "a small canvas (a logo, a chart) isn't its picture");
  assert.ok(!painted([canvas(rect(300, 16, 435, 773), { opacity: "0" })]), "a transparent canvas paints nothing");
  assert.ok(!painted([canvas(rect(300, 16, 435, 773), { visibility: "hidden" })]), "a hidden canvas paints nothing");
  assert.ok(!painted([], false), "a video out of the page");
  ok("video.js: a transparent video its player paints on a canvas gets the button; a hidden one doesn't");
}

// #2168 video.js pageDark: the button wears the page's own look. What the page declares first
// (color-scheme on its root naming one, its meta), then the opaque colour behind the video past
// the player's own black box, then the system's setting.
{
  const source = readText("../../extension/video.js");
  const start = source.indexOf("  // ---- scheme: from here");
  const end = source.indexOf("  // ---- scheme: end.");
  assert.ok(start > 0 && end > start, "video.js has pageDark and its end mark");
  const fns = new Function("getComputedStyle", `${source.slice(start, end)}; return { pageDark, colorOf };`)((e) => e.css);
  const { pageDark, colorOf } = fns;
  const box = (w, h) => () => ({ left: 0, top: 0, width: w, height: h });
  const el = (css = {}, w = 1280, h = 2000, parentElement = null) => ({
    css: { colorScheme: "normal", backgroundColor: "rgba(0, 0, 0, 0)", color: "rgb(0, 0, 0)", ...css },
    getBoundingClientRect: box(w, h),
    parentElement,
  });
  // A page: html > body > a column > a player (as big as the video, black) > the video.
  const page = ({ html = {}, body = {}, column = {}, player = { backgroundColor: "rgb(0, 0, 0)" }, meta = null } = {}) => {
    const documentElement = el(html);
    const b = el(body, 1280, 2000, documentElement);
    const col = el(column, 900, 1400, b);
    const pl = el(player, 640, 360, col);
    const video = { css: {}, parentElement: pl, getBoundingClientRect: box(640, 360) };
    const doc = { documentElement, body: b, querySelector: (sel) => (meta && sel.includes("color-scheme") ? { getAttribute: () => meta } : null) };
    return { doc, video };
  };
  const dark = (p, system) => pageDark(p.doc, p.video, system);
  const darkSite = page({ body: { backgroundColor: "rgb(15, 15, 15)", color: "rgb(241, 241, 241)" } });
  const lightSite = page({ body: { backgroundColor: "rgb(255, 255, 255)" } });
  assert.equal(dark(darkSite, false), true, "a dark site on a light system: a dark button");
  assert.equal(dark(lightSite, true), false, "a light site on a dark system: a light button");
  assert.equal(dark(page({ html: { colorScheme: "dark" }, body: { backgroundColor: "rgb(255, 255, 255)" } }), false), true, "color-scheme: dark on the root wins over a light background");
  assert.equal(dark(page({ html: { colorScheme: "only light" }, body: { backgroundColor: "rgb(0, 0, 0)" } }), true), false, "color-scheme: only light wins over a dark background");
  assert.equal(dark(page({ meta: "dark", body: { backgroundColor: "rgb(250, 250, 250)" } }), false), true, "a color-scheme meta naming dark alone wins");
  assert.equal(dark(page({ meta: "light dark", body: { backgroundColor: "rgb(250, 250, 250)" } }), true), false, "a meta naming both: the background decides");
  assert.equal(dark(page({ html: { colorScheme: "light dark" }, body: { backgroundColor: "rgb(18, 18, 18)" } }), false), true, "color-scheme naming both: the background decides");
  assert.equal(dark(page(), true), true, "a transparent page: the system's (dark)");
  assert.equal(dark(page(), false), false, "a transparent page: the system's (light)");
  assert.equal(dark(page({ player: { backgroundColor: "rgb(0, 0, 0)" } }), false), false, "the player's own black around the picture never counts");
  assert.equal(dark(page({ column: { backgroundColor: "rgb(32, 33, 36)" }, body: { backgroundColor: "rgb(255, 255, 255)" } }), false), true, "the nearest opaque background counts: a dark column on a light body");
  assert.equal(dark(page({ column: { backgroundColor: "rgba(0, 0, 0, 0.5)" }, body: { backgroundColor: "rgb(255, 255, 255)" } }), true), false, "a see-through colour isn't the page's: on to the next");
  assert.equal(dark(page({ html: { backgroundColor: "rgb(24, 24, 27)" } }), false), true, "a transparent body on a dark root: the root's");
  assert.equal(dark(page({ body: { color: "rgb(230, 230, 230)" }, column: { color: "rgb(230, 230, 230)" } }), false), true, "no colour (a page drawn by a gradient), light words (inherited): dark");
  assert.equal(dark(page({ body: { backgroundColor: "oklch(0.2 0.02 260)" } }), false), true, "an oklch() background is read");
  assert.equal(dark(page({ body: { backgroundColor: "color(srgb 0.98 0.98 0.98)" } }), true), false, "a color() background is read");
  assert.equal(dark(page({ body: { backgroundColor: "rgb(119, 119, 119)" } }), false), true, "mid grey (luminance 0.18 < 0.4): dark");
  assert.equal(dark(page({ body: { backgroundColor: "rgb(200, 200, 200)" } }), true), false, "light grey (luminance 0.58): light");
  assert.equal(pageDark({ documentElement: null, body: null }, null, true), true, "nothing to read: the system's");
  assert.equal(colorOf("rgba(0, 0, 0, 0)").a, 0, "transparent is alpha 0");
  assert.ok(Math.abs(colorOf("rgb(255, 255, 255)").y - 1) < 1e-9 && colorOf("rgb(0, 0, 0)").y === 0, "WCAG luminance at the ends");
  // Each look keeps its words and its edge readable against the page it's chosen for.
  const css = source.slice(source.indexOf("const CSS = `"), source.indexOf("`;", source.indexOf("const CSS = `")));
  assert.ok(!css.includes("prefers-color-scheme"), "the look isn't the system's alone any more: no media query");
  assert.ok(css.includes(".pill.dark, .menu.dark, .tip.dark {"), "the dark look is a class the script sets");
  assert.ok(source.includes("for (const el of [pill, menu, tip]) el.classList.toggle(\"dark\", d);"), "the menu and tip follow the button");
  // Firefox sizes the button's frame from its parts' own widths, never their flex-basis: a length
  // given only there left the frame 9 px short, the ✕ outside it (#3249). A real browser checks
  // the boxes: e2e.mjs, fits.
  const basis = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].filter(([, , rule]) => /flex:\s*\d+\s+\d+\s+(?!0\b|auto|content)|flex-basis:/.test(rule) && !/(^|[;\s])width:/.test(rule));
  assert.deepEqual(basis.map(([, name]) => name.replace(/\/\*[\s\S]*?\*\//g, "").trim()), [], "a part's length is its width, not only its flex-basis");
  const hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const lum = (h) => colorOf(`rgb(${hex(h).join(", ")})`).y;
  const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
  const tokens = (block) => Object.fromEntries([...block.matchAll(/--([a-z0-9-]+): (#[0-9a-f]{6})/gi)].map((m) => [m[1], m[2]]));
  const light = tokens(css.slice(0, css.indexOf(".pill.dark, .menu.dark, .tip.dark {")));
  const darkT = { ...light, ...tokens(css.slice(css.indexOf(".pill.dark, .menu.dark, .tip.dark {"), css.indexOf("[dir=\"rtl\"]"))) };
  for (const [name, t, pages] of [["light", light, ["#ffffff", "#f2f2f2", "#e8e8e8"]], ["dark", darkT, ["#000000", "#0f0f0f", "#212121", "#2b2b2b"]]]) {
    for (const k of ["tx", "tx2", "accent", "ok", "warn", "err"]) {
      for (const bg of ["bg", "bg2"]) assert.ok(ratio(t[k], t[bg]) >= 4.5, `${name}: --${k} on --${bg} is ${ratio(t[k], t[bg]).toFixed(2)}:1, under 4.5`);
    }
    for (const p of pages) assert.ok(ratio(t.edge, p) >= 3, `${name}: its edge against a ${p} page is ${ratio(t.edge, p).toFixed(2)}:1, under 3`);
  }
  assert.ok(ratio(light["go-ink"], light.go) >= 4.5, "Download's words on its green");
  ok("#2168 video.js: the button follows the page's look (declared scheme, the colour behind the video, then the system's), readable in both");
}

// background.js senderPage: a frame its page wrote itself (about:srcdoc, about:blank) is its tab's
// page; any other frame its own address; the top frame its tab's (which follows the page).
{
  const start = code.indexOf("function senderPage(sender) {");
  const end = code.indexOf("\n}\n", start);
  assert.ok(start > 0 && end > start, "background.js has senderPage");
  const senderPage = new Function(`${code.slice(start, end + 2)}; return senderPage;`)();
  const tab = { url: "https://site.test/watch/1" };
  assert.equal(senderPage({ frameId: 0, tab, url: "https://site.test/old" }), "https://site.test/watch/1", "the top frame: its tab's address");
  assert.equal(senderPage({ frameId: 3, tab, url: "about:srcdoc" }), "https://site.test/watch/1", "an about:srcdoc frame: its tab's page");
  assert.equal(senderPage({ frameId: 4, tab, url: "about:blank" }), "https://site.test/watch/1", "an about:blank frame: its tab's page");
  assert.equal(senderPage({ frameId: 5, tab, url: "https://player.test/embed/9" }), "https://player.test/embed/9", "another site's frame: its own");
  assert.equal(senderPage({ frameId: 6, tab: { url: "chrome://newtab/" }, url: "about:blank" }), null, "not a web page: none");
  ok("background.js: a frame its page wrote itself speaks for its tab's page");
}

// The address the button hands the app (video.js's videoPage): the video's own page, not the page
// that plays it. YouTube's home, a search, a channel or a playlist is a list to yt-dlp, and a watch
// page opened from a mix carries the list in its address: the button sent either, and the app
// offered the whole feed (~50 videos) instead of the one playing. #311.
{
  // A page: its address, an optional ytd-watch-flexy video-id, and the cards a player can sit in
  // (each level on the way up from the video element names the video links it contains).
  const at = (href, { flexy = null, cards = [] } = {}) => {
    const element = (links) => ({
      parentElement: null,
      querySelectorAll: () => (links || []).map((href) => ({ href })),
    });
    const chain = cards.map(element);
    for (let i = 0; i < chain.length; i += 1) chain[i].parentElement = chain[i + 1] || null;
    const document = { querySelector: (sel) => (sel === "ytd-watch-flexy" && flexy ? { getAttribute: () => flexy } : null) };
    return videoPageOn({ href }, document)(chain[0] || element([]));
  };
  // A watch page from a mix or a playlist: the video's own address, without the list.
  assert.equal(at("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDdQw4w9WgXcQ&start_radio=1"), "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
  assert.equal(at("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL1234567890abcdef&index=12"), "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
  // A player that isn't the page's own: the card it sits in links to the video it is playing.
  assert.equal(at("https://www.youtube.com/", { cards: [[], ["https://www.youtube.com/watch?v=abc123XYZ_-&t=5s"]] }), "https://www.youtube.com/watch?v=abc123XYZ_-");
  // The card links to it twice (thumbnail and title): one video, still.
  assert.equal(at("https://www.youtube.com/results?search_query=rick+astley", { cards: [[], ["https://www.youtube.com/watch?v=abc123XYZ_-", "https://www.youtube.com/watch?v=abc123XYZ_-&pp=1"]] }), "https://www.youtube.com/watch?v=abc123XYZ_-");
  assert.equal(at("https://www.youtube.com/@someone", { cards: [[], [], ["https://www.youtube.com/watch?v=abc123XYZ_-"]] }), "https://www.youtube.com/watch?v=abc123XYZ_-");
  // A page that plays a video and names none: no address at all, so no button and nothing sent
  // (the page's own address — a channel's videos — would be a list of ~50 to yt-dlp).
  assert.equal(at("https://www.youtube.com/@someone/videos"), null);
  assert.equal(at("https://www.youtube.com/@someone/videos", { flexy: "feat12345" }), null);
  assert.equal(at("https://www.youtube.com/"), null);
  // A container naming two videos is the page's column, not a card: nothing is sent, rather than
  // some other card's video.
  assert.equal(at("https://www.youtube.com/@someone/videos", { cards: [[], ["https://www.youtube.com/watch?v=aaa", "https://www.youtube.com/watch?v=bbb"]] }), null);
  // Short links, embeds, and a site that isn't YouTube's (untouched).
  assert.equal(at("https://youtu.be/dQw4w9WgXcQ?t=10&list=PL999"), "https://youtu.be/dQw4w9WgXcQ");
  assert.equal(at("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?start=5"), "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
  assert.equal(at("https://vimeo.com/123456789?list=abc"), "https://vimeo.com/123456789?list=abc");
  ok("#311: the button sends the video's own page, not the page playing it");
}

// #1965: a YouTube player embedded in another site's page, under a layer of the page's own (a
// webinar room): the page's copy shows the button over the player's frame, and names the video
// its frame plays (its watch address), as the frame's own copy would. An embed of a list names no
// one video: the page's own, as for any player.
{
  const frame = (src) => ({ localName: "iframe", getAttribute: (n) => (n === "src" ? src : null), parentElement: null, parentNode: null, querySelectorAll: () => [] });
  const room = (src) => videoPageOn({ href: "https://event.room.test/live/1" }, { querySelector: () => null, querySelectorAll: () => [] })(frame(src));
  assert.equal(room("https://www.youtube.com/embed/SzIaCersLFQ?autoplay=1&controls=0&enablejsapi=1"), "https://www.youtube.com/watch?v=SzIaCersLFQ");
  assert.equal(room("//www.youtube-nocookie.com/embed/SzIaCersLFQ"), "https://www.youtube.com/watch?v=SzIaCersLFQ", "a scheme-relative src");
  assert.equal(room("https://youtube.com/embed/SzIaCersLFQ"), "https://www.youtube.com/watch?v=SzIaCersLFQ");
  assert.equal(room("https://www.youtube.com/embed/videoseries?list=PL1234567890"), "https://event.room.test/live/1", "a list's embed");
  assert.equal(room("https://www.youtube.com/embed/live_stream?channel=UC123"), "https://event.room.test/live/1", "a channel's live embed");
  assert.equal(room("https://www.youtube.com.evil.test/embed/SzIaCersLFQ"), "https://event.room.test/live/1", "not YouTube's host");
  assert.equal(room("https://player.test/embed/SzIaCersLFQ"), "https://event.room.test/live/1", "another site's player");
  ok("#1965: a YouTube player embedded under a page's layer: the button names its video");
}

// A page that moves in place (history.pushState): the button sends the address it's at now, not
// the one the document loaded at; the page's own player names the video on YouTube; nothing goes
// when nothing names it (the page would be a list of ~50 to yt-dlp).
{
  const message = (listeners, m, sender) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  const yt = (url, tabUrl = url, frameId = 0) => ({ id: "ours", url, frameId, tab: { id: 9, url: tabUrl, incognito: false } });
  const last = (calls) => natives(calls).filter((m) => m.video).at(-1);
  // Any site: `sender.url` is stale in the top frame, the tab's isn't. A frame keeps its own.
  {
    const { api, calls, listeners } = fakeApi({ firefox: false });
    load(api, false);
    await message(listeners, { type: "video" }, { id: "ours", url: "https://news.test/first", frameId: 0, tab: { id: 2, url: "https://news.test/second" } });
    assert.equal(last(calls).url, "https://news.test/second", "the tab's address, not the stale sender's");
    await message(listeners, { type: "video" }, { id: "ours", url: "https://player.test/embed", frameId: 4, tab: { id: 2, url: "https://news.test/second" } });
    assert.equal(last(calls).url, "https://player.test/embed", "a frame's own address");
    // m. and music. are the same site as www.
    await message(listeners, { type: "video", url: "https://www.mobile.test/watch?v=1" }, { id: "ours", url: "https://m.mobile.test/watch", frameId: 0, tab: { id: 2, url: "https://m.mobile.test/watch" } });
    assert.equal(last(calls).url, "https://www.mobile.test/watch?v=1", "another host of the same site");
  }
  // YouTube: the player's own answer, over the address and whatever the DOM named.
  {
    const { api, calls, listeners } = fakeApi({ firefox: false, playing: "dQw4w9WgXcQ" });
    load(api, false);
    const page = "https://www.youtube.com/@someone";
    assert.equal((await message(listeners, { type: "video", url: null, at: { x: 100, y: 80 } }, yt(page))).ok, true);
    assert.equal(last(calls).url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ", "the channel's player, named by the player");
    assert.equal(last(calls).referrer, page);
    await message(listeners, { type: "video", url: "https://www.youtube.com/watch?v=stale", at: { x: 1, y: 1 } }, yt("https://www.youtube.com/watch?v=stale"));
    assert.equal(last(calls).url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ", "the player over a DOM guess");
  }
  // The player can't be read: what the DOM named goes; with nothing named, nothing goes.
  {
    const { api, calls, listeners } = fakeApi({ firefox: false });
    load(api, false);
    await message(listeners, { type: "video", url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ", at: { x: 1, y: 1 } }, yt("https://www.youtube.com/shorts/dQw4w9WgXcQ"));
    assert.equal(last(calls).url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
    const r = await message(listeners, { type: "video", url: null, at: { x: 1, y: 1 } }, yt("https://www.youtube.com/@someone/videos"));
    assert.deepEqual([r.ok, r.why], [false, "unnamed"]);
    assert.equal(natives(calls).filter((m) => m.video).length, 1, "the channel's list is never sent");
  }
  // The popup, on a site this copy leaves alone, and on a player that streams pieces.
  {
    const excludes = ["*://*.youtube.com/*", "*://*.youtube-nocookie.com/*", "*://youtu.be/*"];
    const { api, listeners } = fakeApi({ firefox: false, videoExcludes: excludes, frames: { 0: { href: "https://www.youtube.com/watch?v=x", players: [{ src: "blob:https://www.youtube.com/1" }] } } });
    api.tabs.get = async (id) => ({ id, url: id === 1 ? "https://www.youtube.com/watch?v=x" : "https://example.test/" });
    load(api, false);
    const popup = { id: "ours", url: api.runtime.getURL("popup.html") };
    const on = await message(listeners, { type: "media", tab: 1 }, popup);
    assert.deepEqual([on.keptOff, on.streamed, on.media], [true, true, []], "the store's copy on YouTube");
    const off = await message(listeners, { type: "media", tab: 2 }, popup);
    assert.deepEqual([off.keptOff, off.streamed], [false, true], "elsewhere it isn't kept off");
  }
  // #3572: the sounds a page played are listed from MDM's Options → File types → "Don't take
  // files smaller than", even 0 (a 50 KB sound effect); while MDM hasn't answered, from 64 KB (a
  // click, a voice-search chime).
  {
    const listed = async (opts, remote = null) => {
      const { api, listeners } = fakeApi({ firefox: false, ...opts });
      if (remote) await api.storage.local.set({ remote });
      load(api, false);
      const sound = (url, length) => listeners.responseStarted({ tabId: 3, frameId: 0, type: "media", url, statusCode: 200, responseHeaders: [{ name: "content-type", value: "audio/mpeg" }, { name: "content-length", value: String(length) }] });
      sound("https://x.test/open.mp3", 6000);
      sound("https://x.test/sfx50.mp3", 50 << 10);
      sound("https://x.test/sfx101.mp3", 101 << 10);
      sound("https://x.test/song.mp3", 5 << 20);
      await settle();
      const popup = { id: "ours", url: api.runtime.getURL("popup.html") };
      const list = await message(listeners, { type: "media", tab: 3 }, popup);
      return list.media.map((m) => m.url.replace("https://x.test/", ""));
    };
    assert.deepEqual(await listed({}), ["open.mp3", "sfx50.mp3", "sfx101.mp3", "song.mp3"], "MDM's minimum at 0: every sound the page played");
    assert.deepEqual(await listed({ rules: { minKb: 100 } }), ["sfx101.mp3", "song.mp3"], "MDM's minimum at 100 KB");
    assert.deepEqual(await listed({ rules: { minKb: 200 } }), ["song.mp3"], "MDM's minimum at 200 KB: a 101 KB sound too");
    assert.deepEqual(await listed({ host: false }), ["sfx101.mp3", "song.mp3"], "MDM not reached: from 64 KB");
    // Another computer's MDM chosen (Send downloads to): its minimum isn't known here.
    assert.deepEqual(await listed({ host: false }, { url: "https://other.test:8463/", token: "t" }), ["sfx101.mp3", "song.mp3"], "another MDM: from 64 KB");
    // The same with this computer's rules (at 0) stored from before: they aren't the other MDM's.
    assert.deepEqual(await listed({}, { url: "https://other.test:8463/", token: "t" }), ["sfx101.mp3", "song.mp3"], "another MDM, this one's rules stored: from 64 KB");
  }
  ok("in-place navigation and YouTube's player: the video playing now, or nothing");
}

// #1271: the player the background asks on YouTube (playingAt, run in the page) is the one at the
// point video.js sends. YouTube's main player under its home page has no box (the window's
// corner, 0,0) and still names the video watched last; a hover preview it stopped has none either
// (hidden in a container of no size). Neither is at any point, the corner included: the preview
// playing there is, and with nothing there the address video.js named (the card's link) goes.
{
  const source = code.slice(code.indexOf("function playingAt("), code.indexOf("const isYouTube"));
  const page = (...videos) => new Function("document", `${source}
return playingAt;`)({ querySelectorAll: () => videos });
  const video = (id, left, top, width, height) => ({
    getBoundingClientRect: () => ({ left, top, right: left + width, bottom: top + height, width, height }),
    closest: () => ({ getVideoData: () => ({ video_id: id }) }),
  });
  const main = video("watchedLast", 0, 0, 0, 0);
  const stopped = page(main, video("thePreview1", 0, 0, 0, 0));
  assert.equal(stopped(0, 0), "", "the corner: no player there");
  assert.equal(stopped(660, 239), "", "where the stopped preview was");
  const playing = page(main, video("thePreview1", 476, 135, 369, 208));
  assert.equal(playing(660, 239), "thePreview1", "the preview playing there");
  assert.equal(playing(0, 0), "");
  ok("#1271: YouTube's player at a point: one with no box is at none");
}

// A small DOM for the sample pages (tools/extension/feeds): elements with their attributes, open
// shadow roots (<template shadowrootmode>), `a.href`, and querySelector(All) with the simple
// selectors video.js uses (a tag, #id, [attr], [attr="v"], [attr*="v"], [attr^="v"], lists).
function samplePage(html) {
  const VOID = new Set(["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"]);
  const ENTITY = { amp: "&", lt: "<", gt: ">", quot: '"', "#39": "'" };
  const decode = (s) => s.replace(/&(amp|lt|gt|quot|#39);/g, (_, e) => ENTITY[e]);
  let base = "about:blank";
  // Descendants in document order, not into shadow roots (as the DOM's own).
  const descendants = function* (n) {
    for (const c of n.children) {
      yield c;
      yield* descendants(c);
    }
  };
  const compound = (sel) => {
    const m = /^([a-z][\w-]*)?(?:#([\w-]+))?((?:\[[^\]]+\])*)$/i.exec(sel.trim());
    assert.ok(m, `a selector the sample DOM reads: ${sel}`);
    const attrs = [...m[3].matchAll(/\[([\w-]+)(?:([*^]?=)"([^"]*)")?\]/g)].map((a) => ({ name: a[1], op: a[2], value: a[3] }));
    return (el) =>
      (!m[1] || el.localName === m[1].toLowerCase()) &&
      (!m[2] || el.getAttribute("id") === m[2]) &&
      attrs.every(({ name, op, value }) => {
        const v = el.getAttribute(name);
        if (v === null) return false;
        return !op || (op === "=" ? v === value : op === "*=" ? v.includes(value) : v.startsWith(value));
      });
  };
  const finder = {
    querySelectorAll(sel) {
      const any = sel.split(",").map(compound);
      return [...descendants(this)].filter((el) => any.some((f) => f(el)));
    },
    querySelector(sel) {
      return this.querySelectorAll(sel)[0] || null;
    },
  };
  class Element {
    constructor(name, attributes, parent) {
      this.localName = name;
      this.attributes = attributes;
      this.children = [];
      this.parentNode = parent;
      this.shadowRoot = null;
    }
    get parentElement() {
      return this.parentNode instanceof Element ? this.parentNode : null;
    }
    getAttribute(name) {
      const a = this.attributes.find((x) => x.name === name);
      return a ? a.value : null;
    }
    get href() {
      return new URL(this.getAttribute("href"), base).href;
    }
  }
  Object.assign(Element.prototype, finder);
  const doc = { children: [], localName: "#document", ...finder };
  const stack = [doc];
  const tags = /<!--[\s\S]*?-->|<!doctype[^>]*>|<\/([\w-]+)\s*>|<([\w-]+)((?:\s+[^\s=/>]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+))?)*)\s*\/?>/gi;
  for (const t of html.matchAll(tags)) {
    if (t[1]) {
      const name = t[1].toLowerCase();
      const at = stack.findLastIndex((n) => n.localName === name || (name === "template" && n.isShadow));
      if (at > 0) stack.length = at;
      continue;
    }
    if (!t[2]) continue;
    const name = t[2].toLowerCase();
    const attributes = [...(t[3] || "").matchAll(/([^\s=/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g)].map((a) => ({
      name: a[1].toLowerCase(),
      value: decode(a[2] ?? a[3] ?? a[4] ?? ""),
    }));
    const parent = stack[stack.length - 1];
    // A declarative shadow root: what follows, up to its </template>, is the host's shadow tree.
    if (name === "template" && attributes.some((a) => a.name === "shadowrootmode" && a.value === "open")) {
      const root = { children: [], localName: "#shadow-root", isShadow: true, host: parent, ...finder };
      parent.shadowRoot = root;
      stack.push(root);
      continue;
    }
    const el = new Element(name, attributes, parent);
    parent.children.push(el);
    if (!VOID.has(name)) stack.push(el);
  }
  // Every element, into shadow roots too (the button finds the videos there).
  const all = function* (n) {
    for (const c of n.children) {
      yield c;
      if (c.shadowRoot) yield* all(c.shadowRoot);
      yield* all(c);
    }
  };
  const page = doc.querySelector('meta[name="mdm-page"]').getAttribute("content");
  base = page;
  return { document: doc, page, videos: [...all(doc)].filter((e) => e.localName === "video") };
}

// #689, #643: a video in a feed names the post it sits in, never the feed. Each sample page (our
// own, reduced to what names a post on each site; tools/extension/feeds) says what each of its
// videos must name: an address ({origin}: the page's own), "page" (the page is the video's) or
// "none" (nothing names it: the feed is not sent; its own plain file is, when it has one).
{
  const dir = new URL("feeds/", import.meta.url);
  const pages = readdirSync(dir).filter((f) => f.endsWith(".html"));
  assert.ok(pages.length >= 12, "the sample pages");
  // Each page at its own address, and at the big sites' other hosts too.
  const OTHER = {
    "x.html": ["https://twitter.com/home", "https://mobile.x.com/home"],
    "reddit.html": ["https://sh.reddit.com/"],
    "linkedin.html": ["https://linkedin.com/feed/foryou/"],
    "facebook.html": ["https://web.facebook.com/", "https://m.facebook.com/"],
  };
  let checked = 0;
  for (const file of pages) {
    const { document, page, videos } = samplePage(readText(new URL(file, dir)));
    assert.ok(videos.length, `${file}: its videos`);
    for (const at of [page, ...(OTHER[file] || [])]) {
      const location = new URL(at);
      const videoPage = videoPageOn(location, document);
      for (const [i, v] of videos.entries()) {
        const expect = v.getAttribute("data-expect");
        const want = expect === "page" ? location.href : expect === "none" ? null : expect.replaceAll("{origin}", location.origin);
        const got = videoPage(v);
        assert.equal(got, want, `${file} at ${at}: video ${i + 1}`);
        // Never the page itself, unless it is the video's own.
        if (expect !== "page") assert.notEqual(got, location.href, `${file}: video ${i + 1} named the page`);
        checked += 1;
      }
    }
  }
  ok(`#689: a video in a feed names its post, never the feed (${pages.length} sample pages, ${checked} videos)`);
}

// A Facebook story names a card in a bucket, not a reel or a video id. The other cards and
// the links around the player can belong to different videos.
{
  const id = btoa("S:_ISC:1234567890123456");
  const page = "https://www.facebook.com/stories/123456789/" + id + "/?bucket_count=9&source=story_tray";
  const { document, videos } = samplePage('<meta name="mdm-page" content="' + page + '"><div><video></video></div>');
  for (const at of [page, page.replace(id, encodeURIComponent(id)), page.replace("www.", "m."), page.replace("www.", "web.")]) {
    assert.equal(videoPageOn(new URL(at), document)(videos[0]), at, "one story has its own page");
  }
  for (const path of ["/stories/", "/stories/create/", "/stories/123456789/", "/stories/123456789/invalid%2Fpath/"]) {
    assert.equal(videoPageOn(new URL(path, page), document)(videos[0]), null, "never the story tray or an album");
  }
  const source = readText("../../extension/video.js");
  const read = new Function("location", "document", "fetch", "send",
    source.slice(source.indexOf("function videoPage(v) {"), source.indexOf("// ---- the video's own address: end.")) +
    source.slice(source.indexOf("// ---- Facebook story files"), source.indexOf("// ---- end of Facebook story files")) +
    "; const innerWidth = 1024, innerHeight = 768, getComputedStyle = () => ({ visibility: 'visible' }); return facebookStoryTarget;");
  const hd = "https://video.example.fbcdn.net/ours.mp4?x=1&signature=a%2Bb";
  const sd = "https://video.example.fbcdn.net/low.mp4";
  const other = "https://video.example.fbcdn.net/next.mp4";
  const card = (key, media) => ({ node: { id: key, attachments: [{ media }] } });
  const data = (...edges) => JSON.stringify({ data: { bucket: { unified_stories: { edges } } } });
  const neighbor = card(btoa("S:_ISC:1234567890123457"), { browser_native_hd_url: other });
  const legacy = card(id, { videoDeliveryLegacyFields: { browser_native_sd_url: sd, browser_native_hd_url: hd } });
  const player = videos[0];
  player.duration = 33.467;
  // Here the page's file has the player's length; `behind` below has the ones that don't.
  const resolve = async (text, fetch) => {
    const doc = { querySelectorAll: () => [{ textContent: "{" }, { textContent: text }] };
    return read(new URL(page), doc, fetch, async (m) => {
      assert.deepEqual([m.type, m.duration], ["story-fits", 33.467]);
      return { fits: true };
    })(player, id);
  };
  let requests = 0;
  const missing = async () => { requests++; return { ok: false }; };
  assert.equal((await resolve(data(neighbor, legacy), missing)).src, hd, "only this card, HD first");
  assert.equal(requests, 0, "the open page suffices");
  const progressive = { videoDeliveryResponseFragment: { videoDeliveryResponseResult: { progressive_urls: [
    { progressive_url: sd, metadata: { quality: "SD" } }, { progressive_url: hd, metadata: { quality: "HD" } },
  ] } } };
  assert.equal((await resolve(data(card(id, progressive)), missing)).src, hd);
  const dash = "https://video.example.fbcdn.net/master.mpd?sig=abc%2B123";
  const hls = "https://video.example.fbcdn.net/master.m3u8";
  const streams = { __typename: "Video", id: "234567890", videoDeliveryResponseFragment: {
    videoDeliveryResponseResult: { dash_manifest_urls: [{ manifest_url: dash }], hls_playlist_urls: [{ hls_playlist_url: hls }] },
  } };
  assert.equal((await resolve(data(neighbor, card(id, streams)), missing)).stream, dash);
  assert.equal((await resolve(data(card(id, { videoDeliveryResponseResult: { hls_playlist_urls: [{ hls_playlist_url: hls }] } })), missing)).stream, hls);
  assert.equal((await resolve(data(card(id, { ...streams, browser_native_hd_url: hd })), missing)).src, hd);
  assert.equal(await resolve(data(card(id, { dash_manifest_url: "https://video.fbcdn.net.evil.test/manifest.mpd" })), missing), null);
  assert.equal(await resolve(data(card(id, { dash_manifest_url: dash + "&bytestart=1" })), missing), null);
  const blob = "blob:https://www.facebook.com/blob-for-story";
  const inPlayer = async (scripts, answer) => {
    const dom = samplePage('<meta name="mdm-page" content="' + page + '"><div><video></video></div>');
    dom.videos[0].currentSrc = blob;
    const doc = { querySelectorAll: (s) => s.startsWith("script") ? scripts.map((textContent) => ({ textContent })) : [] };
    return read(new URL(page), doc, missing, async (m) => {
      assert.deepEqual(m, { type: "story-player", blob });
      return answer;
    })(dom.videos[0], id);
  };
  const large = " ".repeat(12 * 1024 * 1024) + "playable_url";
  assert.equal((await inPlayer([large], { urls: [hd] })).src, hd, "a large document must not disable the player");
  assert.equal((await inPlayer([], { urls: [dash] })).stream, dash);
  assert.equal(await inPlayer([data(card(id, streams))], { id: "765432109", urls: [other] }), null, "different player");
  assert.equal((await inPlayer([], { urls: [sd.replace("fbcdn.net", "cdninstagram.com")] })).src, sd.replace("fbcdn.net", "cdninstagram.com"));
  // A worker MediaSource can have loaded metadata and still report an empty currentSrc.
  // Keep the whole round trip tied to the selected player even with a preload in the DOM.
  const worker = {
    currentSrc: "", videoHeight: 1280, duration: 33.467, closest: () => null,
    getBoundingClientRect: () => ({ left: 100, top: 10, right: 460, bottom: 650, width: 360, height: 640 }),
  };
  const wrapper = { querySelectorAll: () => [worker] };
  worker.parentElement = wrapper;
  Object.defineProperty(wrapper, "__reactFiber$example", {
    value: { memoizedProps: { videoPlayerProps: { implementations: [{ data: { videoID: "234567890", hdSrc: hd } }] } } },
  });
  const main = readText("../../extension/background.js");
  const run = new Function("location", "document", "Element", "getComputedStyle",
    main.slice(main.indexOf("function storyPlayerAt("), main.indexOf("async function storyPlayer(")) + "; return storyPlayerAt;");
  const fromPage = (players) => run(new URL(page), { querySelectorAll: () => players }, class {}, () => ({ visibility: "visible" }));
  const at = { x: 280, y: 330, height: 1280, duration: worker.duration };
  const offscreen = { ...worker, getBoundingClientRect: () => ({ left: 0, right: 0, top: 0, bottom: 0 }) };
  const askPlayer = async (m) => {
    assert.deepEqual(m, { type: "story-player", blob: "", at });
    return fromPage([offscreen, worker])(page, m.blob, m.at);
  };
  const dom = { querySelectorAll: (q) => q === "video" ? [worker] : [] };
  assert.equal((await read(new URL(page), dom, missing, askPlayer)(worker, id)).src, hd);
  assert.equal(fromPage([worker, worker])(page, "", at), null, "two overlapping players");
  assert.equal(fromPage([worker])(page, "", { ...at, duration: 4 }), null);
  assert.equal(fromPage([{ ...worker, mediaKeys: {} }])(page, "", at), null);
  assert.equal(fromPage([worker])(page + "#next", "", at), null);
  const reused = card("765432109", { __typename: "Video", id: "234567890", playable_url: other });
  assert.equal((await resolve(data(reused, card(id, streams)), missing)).stream, dash, "never borrow a neighbouring attachment");
  ok("Facebook Stories: a worker player without a URL, DASH and HLS, preloads and changing stories");
  assert.equal((await resolve(data(card(id, { playable_url: sd })), missing)).src, sd);
  assert.equal((await resolve(data(card("1234567890123456", { browser_native_sd_url: sd })), missing)).src, sd);
  const ref = card(id, { __typename: "Video", id: "234567890" });
  const stored = { __typename: "Video", id: "234567890", browser_native_sd_url: sd };
  assert.equal((await resolve(data(neighbor, ref, stored), missing)).src, sd, "a separate record for the attachment");
  assert.equal(await resolve(data(neighbor), missing), null, "never the next story");
  assert.equal(await resolve(data(legacy, card(id, { playable_url: other })), missing), null, "ambiguous");
  for (const url of ["https://fbcdn.net.bad.test/x.mp4", "https://example.test@video.fbcdn.net/x.mp4",
    "http://video.fbcdn.net/x.mp4", hd + "&bytestart=0&byteend=100", "blob:https://www.facebook.com/a"]) {
    assert.equal(await resolve(data(card(id, { playable_url: url })), missing), null, url);
  }
  // The address bar can still name an earlier story: what the page's data says of it, in the
  // document or read again, goes only as the player's, by its video id or by its file's length.
  const behind = async (media, { inPage, own = "", named, lengths = {} }) => {
    const dom = samplePage('<meta name="mdm-page" content="' + page + '"><div' + (own ? ' data-video-id="' + own + '"' : "") + '><video></video></div>');
    const v = dom.videos[0];
    v.duration = 20;
    if (named) v.currentSrc = blob;
    const text = data(card(id, media));
    const doc = { querySelectorAll: (s) => (s.startsWith("script") && inPage ? [{ textContent: text }] : []) };
    // An HTML parser ends the script at this end tag too.
    const again = async () => (inPage ? { ok: false } : new Response('<script type="application/json" data-sjs>' + text + "</script\t\n bar>"));
    const check = {};
    const target = await read(new URL(page), doc, again, async (m) => {
      if (m.type === "story-player") return { id: named, urls: [] };
      assert.deepEqual([m.type, m.duration], ["story-fits", 20]);
      return { fits: lengths[m.url] === 20 };
    })(v, id, check);
    return (target && (target.src || target.stream || target.url)) || (check.conflict ? "can't tell" : "nothing");
  };
  const watch = (n) => "https://www.facebook.com/watch/?v=" + n;
  const only = { __typename: "Video", id: "234567890" };
  const withFile = { ...only, browser_native_hd_url: hd };
  for (const inPage of [true, false]) {
    const where = inPage ? "in the document" : "read again";
    assert.equal(await behind({ playable_url: hd }, { inPage, lengths: { [hd]: 33 } }), "can't tell", "another length, " + where);
    assert.equal(await behind(withFile, { inPage, lengths: { [hd]: 33 } }), "can't tell", "another length, with an id, " + where);
    assert.equal(await behind(withFile, { inPage, lengths: { [hd]: 20 } }), hd, "the player's length, " + where);
    assert.equal(await behind(streams, { inPage, lengths: { [dash]: 33 } }), "can't tell", "another stream, " + where);
    assert.equal(await behind(streams, { inPage, lengths: { [dash]: 20 } }), dash, "the player's stream, " + where);
    assert.equal(await behind(only, { inPage }), "can't tell", "a page nothing ties to the player, " + where);
    assert.equal(await behind(only, { inPage, own: only.id }), watch(only.id), "the player's own page, " + where);
    assert.equal(await behind(withFile, { inPage, own: only.id }), hd, "the player's own file by its id, " + where);
    assert.equal(await behind(withFile, { inPage, named: only.id }), hd, "the id the player's component gives, " + where);
    assert.equal(await behind(withFile, { inPage, named: "345678901", lengths: { [hd]: 20 } }), "can't tell", "another id, the same length, " + where);
  }
  ok("Facebook Stories: an address bar still on an earlier story never sends that story");
  assert.equal(await resolve(data(card(id, { __typename: "Photo", id: "123456789" })), missing), null);
  const fetched = [];
  const result = await resolve(data(neighbor), async (url, opts) => {
    fetched.push([String(url), opts.mode, opts.credentials, opts.redirect]);
    return new Response('<script type="application/json" data-sjs>' + data(neighbor, legacy) + '</script>');
  });
  assert.deepEqual(fetched, [[page.split("?")[0], "same-origin", "same-origin", "error"]]);
  assert.equal(result.src, hd, "opened from the tray without a page load");
  const withId = samplePage('<meta name="mdm-page" content="' + page + '"><div data-video-id="234567890"><video></video><a href="/reel/9999999/">More</a></div>');
  const onPlayer = (text) => read(new URL(page), { querySelectorAll: () => [{ textContent: text }] }, missing)(withId.videos[0], id);
  assert.equal((await onPlayer(data(neighbor))).url, "https://www.facebook.com/watch/?v=234567890");
  assert.equal(await onPlayer(data(card(id, { id: "345678901", playable_url: other }))), null, "a different player");
  // The extension's own background hands off the signed file intact as a direct download.
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const sender = { id: "ours", url: page, frameId: 0, tab: { id: 4, url: page, incognito: false } };
  const m = { type: "video", url: page, src: result.src, played: result.src, direct: true };
  const answer = await new Promise((done) => listeners.message(m, sender, done));
  assert.equal(answer.ok, true);
  const sent = natives(calls).filter((x) => x.video);
  assert.equal(sent.length, 1);
  assert.deepEqual([sent[0].src, sent[0].direct, sent[0].url], [hd, true, page]);
  const reel = "https://www.instagram.com/reel/SampleKey11/";
  const shared = (more = "") => samplePage('<meta name="mdm-page" content="' + page + '"><div><video></video><a href="' + reel + '?fbclid=ignored">View reel</a>' + more + '</div>');
  const fromCard = async (dom) => read(new URL(page), dom.document, missing)(dom.videos[0], id);
  assert.equal((await fromCard(shared())).url, reel);
  assert.equal((await fromCard(samplePage('<meta name="mdm-page" content="' + page + '"><div><video></video><a href="https://l.facebook.com/l.php?u=' +
    encodeURIComponent(reel + "?x=0") + '">View reel</a></div>'))).url, reel);
  assert.equal(await fromCard(shared('<a href="/reel/543210999/">Another</a>')), null);
  assert.equal(await fromCard(shared('<video></video>')), null);
  // The reel overlay can be outside the player, alongside a hidden preload.
  const overlay = samplePage('<meta name="mdm-page" content="' + page + '"><div><video></video><video></video></div>' +
    '<a href="' + reel + '?fbclid=ignored">View reel</a>');
  const visible = () => ({ width: 405, height: 720, left: 0, top: 0, bottom: 720, right: 405 });
  for (const v of overlay.videos) v.closest = () => null;
  overlay.videos[0].getBoundingClientRect = visible;
  overlay.videos[1].getBoundingClientRect = () => ({ width: 0, height: 0 });
  assert.equal((await fromCard(overlay)).url, reel);
  const fbLink = "https://www.facebook.com/reel/123456789/";
  const fb = samplePage('<meta name="mdm-page" content="' + page + '"><div><video></video><video></video></div><a href="' + fbLink + '">View reel</a>');
  for (const [i, v] of fb.videos.entries()) {
    v.closest = () => null;
    v.getBoundingClientRect = overlay.videos[i].getBoundingClientRect;
  }
  assert.equal((await fromCard(fb)).url, fbLink);
  overlay.videos[1].getBoundingClientRect = visible;
  assert.equal(await fromCard(overlay), null, "two visible players make a separate overlay ambiguous");
  for (const [origin, link, expected] of [[page, reel, reel], [page, reel + "?x=1", page],
    [page, "https://instagram.com.bad.test/reel/SampleKey11/", page],
    ["https://www.facebook.com/", reel, "https://www.facebook.com/"]]) {
    await new Promise((done) => listeners.message({ type: "video", url: link, storyReel: true }, {
      ...sender, url: origin, tab: { ...sender.tab, url: origin },
    }, done));
    const out = natives(calls).filter((x) => x.video).at(-1);
    assert.equal(out.url, expected);
    if (expected === reel) assert.equal(out.referrer, "", "no Facebook address sent to a reel");
  }
  ok("Facebook Stories: only the selected card's own video, including a story opened in place");
}

// #643: Facebook's feed as it is built in 2026 (our own synthetic posts, no real one). The <video>
// sits `depth` levels below its post (aria-posinset: 21 to 24), the id its player's wrapper carries
// (data-video-id) about 10 above it, before it plays. The timestamp link is a placeholder
// (?__cft__…, or the home page with it) until hovered or focused, then the video's /reel/<id>/;
// a comment's timestamp can be another video's reel (…?comment_id=…). What the button sends.
{
  const post = ({ id = null, idAt = 10, depth = 24, head = [], comment = null, inner = "" } = {}) => {
    let player = "<video></video>";
    for (let level = 1; level <= depth - 2; level += 1) {
      const named = (Array.isArray(id) ? id : [[idAt, id]]).find(([at, v]) => at === level && v);
      player = `<div${named ? ` data-video-id="${named[1]}"` : ""}>${player}${level === 3 ? inner : ""}</div>`;
    }
    return `<div aria-posinset="1"><div><h4><a href="https://www.facebook.com/sample.page?__cft__[0]=AZ">Sample Page</a></h4>
      <span>${head.map((h) => `<a href="${h}">4h</a>`).join(" ")}</span>${player}
      ${comment ? `<ul><li><a href="${comment}">1d</a></li></ul>` : ""}</div></div>`;
  };
  const send = (html, at = "https://www.facebook.com/") => {
    const { document, videos } = samplePage(`<html><head><meta name="mdm-page" content="${at}"></head><body><div role="main"><div role="feed">${html}</div></div></body></html>`);
    return videoPageOn(new URL(at), document)(videos[0]);
  };
  const ID = "8901234567890123";
  const OTHER = "9012345678901234";
  const reel = (id) => `https://www.facebook.com/reel/${id}/`;
  const placeholders = ["?__cft__[0]=AZsample&__tn__=%2CO%2CP-R", "https://www.facebook.com/?__cft__[0]=AZsample"];
  const hovered = (id) => `https://www.facebook.com/reel/${id}/?__cft__[0]=AZsample&__tn__=%2CO%2CP-R`;
  const commentOf = (id) => `https://www.facebook.com/reel/${id}/?comment_id=Y29tbWVudDpzYW1wbGU%3D&__cft__[0]=AZsample`;

  // An ordinary video post before it is hovered: its wrapper's id, as /reel/<id>/.
  assert.equal(send(post({ id: ID, head: placeholders })), reel(ID), "data-video-id 10 up, placeholders");
  // Hovered: its timestamp names the same video.
  assert.equal(send(post({ id: ID, head: [hovered(ID)] })), reel(ID));
  // A comment's reel link names another video: the post's own id still decides.
  assert.equal(send(post({ id: ID, head: placeholders, comment: commentOf(OTHER) })), reel(ID));
  // The nearest id up decides (an outer one is something else's).
  assert.equal(send(post({ id: [[10, ID], [14, OTHER]], head: placeholders })), reel(ID), "the nearest data-video-id");
  // No id: the hovered timestamp, 22 levels up (beyond the old 16-level walk), inside its post.
  assert.equal(send(post({ head: [hovered(ID)] })), reel(ID), "the timestamp link at the post's depth");
  assert.equal(send(post({ head: [hovered(ID)], comment: commentOf(OTHER) })), reel(ID), "the post's link, not its comment's");
  // No id, placeholders only, and a comment's reel: nothing (never the comment's video, nor the feed).
  assert.equal(send(post({ head: placeholders })), null, "placeholders name nothing");
  assert.equal(send(post({ head: placeholders, comment: commentOf(OTHER) })), null, "a comment's reel isn't the post's video");
  // The same in a shallower post (12 levels), which the old walk reached.
  assert.equal(send(post({ depth: 12, head: placeholders, comment: commentOf(OTHER) })), null, "a comment's reel, 12 levels up");
  assert.equal(send(post({ depth: 12, head: [hovered(ID)], comment: commentOf(OTHER) })), reel(ID), "the post's reel beside a comment's");
  // On another page too: a placeholder resolves against the page's address, and names nothing.
  assert.equal(send(post({ head: ["?__cft__[0]=AZsample"] }), "https://www.facebook.com/groups/123456789012/"), null);
  // A sponsored post: no id, no video link (the advertiser's page, an outside link).
  const sponsored = post({ head: ["?__cft__[0]=AZsample", "https://www.facebook.com/sample.advertiser?__cft__[0]=AZ", "https://l.facebook.com/l.php?u=https%3A%2F%2Fshop.example.test%2F&h=AT0"] });
  assert.equal(send(sponsored), null, "a sponsored post names nothing");
  // The video's other links, in the post, as before: a watch page, video.php, a page's video, fb.watch.
  assert.equal(send(post({ head: ["https://www.facebook.com/watch/?v=1234567890123456&__cft__[0]=AZ"] })), "https://www.facebook.com/watch/?v=1234567890123456");
  assert.equal(send(post({ head: ["https://www.facebook.com/video.php?v=1234567890123456"] })), "https://www.facebook.com/watch/?v=1234567890123456");
  assert.equal(send(post({ head: ["https://www.facebook.com/sample.page/videos/a-title/1234567890123456/?__cft__[0]=AZ"] })), "https://www.facebook.com/watch/?v=1234567890123456");
  assert.equal(send(post({ head: ["https://fb.watch/sAmPlE7x/?mibextid=sample"] })), "https://fb.watch/sAmPlE7x/");
  // A post's permalink is the last resort: a video link anywhere in the post goes first, even one
  // further from the <video> than the permalink.
  const permalink = "https://www.facebook.com/sample.page/posts/pfbid02SampleSampleSampleSampleSampleSample1l";
  assert.equal(send(post({ head: [permalink] })), permalink, "only a permalink: the post");
  assert.equal(send(post({ head: [hovered(ID)], inner: `<a href="${permalink}?__cft__[0]=AZ">See more</a>` })), reel(ID), "a video link over a nearer permalink");
  assert.equal(send(post({ id: ID, head: [permalink] })), reel(ID));
  // A permalink in a comment is no post's either.
  assert.equal(send(post({ head: placeholders, comment: `${permalink}?comment_id=Y29tbWVudA%3D%3D` })), null);
  // The walk ends at the post: the next post's link is never this video's.
  const two = `${post({ head: placeholders })}<div aria-posinset="2"><div><span><a href="${hovered(OTHER)}">2h</a></span></div></div>`;
  assert.equal(send(`<div>${two}</div>`), null, "nothing past the post");
  // Without a post container the walk keeps its 16 levels: a link 22 up names nothing.
  const bare = post({ head: [hovered(ID)] }).replace('aria-posinset="1"', 'class="x1"');
  assert.equal(send(bare), null, "no post container: 16 levels, as before");
  // m. and web. are the same site.
  assert.equal(send(post({ id: ID, head: placeholders }), "https://m.facebook.com/"), reel(ID));
  assert.equal(send(post({ id: ID, head: placeholders }), "https://web.facebook.com/"), reel(ID));
  ok("#643: Facebook's feed: the player's id, then the post's video links, its permalink last");
}

// #1458: Kwai's video page (our own sample of its player's shape: no real account or video) plays
// its video's plain MP4 in a <video src>, a signed `?tag=` after it, the next one ready below it.
// Each names the page (which yt-dlp can't read: it has no Kwai reader), and its own file goes with
// it as the click's download (video.js lookOf: a plain file, not a stream): MDM downloads that
// file, the page its Referer, rather than looking the file up as a page.
{
  const file = (n) => `https://aws-br-cdn.kwai.net/upic/2026/11/18/20/BMjAyNjExMTgy_b_Bsample${n}.mp4?tag=1-1795051555-s-0-sample${n}-8830deb705ea7edb`;
  const html = `<!doctype html><html><head><meta name="mdm-page" content="https://www.kwai.com/@sample/video/5250000000000000001"><title>kwai-nuxt-pwa-pc</title></head><body>
    <div class="video-swiper"><div class="video-content"><div class="video-box"><a-video-player class="container video-detail-player">
      <div class="video-tag _kwai-player_uxc1a_2"><div class="_kwai-player-video_uxc1a_11"><video src="${file(1)}"></video></div></div>
    </a-video-player></div><div class="video-box"><a-video-player class="container video-detail-player">
      <div class="video-tag _kwai-player_uxc1a_2"><div class="_kwai-player-video_uxc1a_11"><video src="${file(2)}"></video></div></div>
    </a-video-player></div></div></div></body></html>`;
  const { document, page, videos } = samplePage(html);
  const location = new URL(page);
  assert.equal(videos.length, 2);
  for (const v of videos) assert.equal(videoPageOn(location, document)(v), page, "the page names it");
  const source = readText("../../extension/video.js");
  const scripts = JSON.parse(/const SCRIPT_EXTENSIONS = (\[[^\]]+\]);/.exec(source)[1]);
  const at = source.indexOf("  function fileType(");
  const fileType = new Function(`const SCRIPT_EXTENSIONS = ${JSON.stringify(scripts)};\n${source.slice(at, source.indexOf("\n  }\n", at) + 4)}\nreturn fileType;`)();
  assert.equal(fileType(file(1)), "mp4", "its own file, an MP4");
  const stream = /const STREAM = \/(.+)\/i;/.exec(source)[1];
  assert.ok(!new RegExp(stream, "i").test(file(1)), "not a stream: no look-up, the file itself");
  // Kwai isn't one of the sites whose reader takes a post over its file (describe: `post`).
  const sites = source.indexOf("const SITES = [");
  assert.ok(sites > 0 && !/kwai/i.test(source.slice(sites, source.indexOf("\n  ];", sites))), "no Kwai reader");
  ok("#1458: Kwai's player: its page named, its own MP4 the click's download");
}

// A video that hasn't played has no stream yet: the button takes the one its page wrote for the
// player (video.js bestPageStream), the best quality its address names, escaped "\/" undone. Only
// what the page names: no address is guessed.
{
  const source = readText("../../extension/video.js");
  const cut = (name) => {
    const at = source.indexOf(`  function ${name}(`);
    return source.slice(at, source.indexOf("\n  }\n", at) + 4);
  };
  assert.ok(!/1080"\s*\+|higherStream/.test(source), "no guessed address (a 1080p beside a 720p)");
  const bestPageStream = new Function(`${cut("bestPageStream")}${cut("streamHeight")}\nreturn bestPageStream;`)();
  // The quality named beside the link, not in it; a master list (every quality) over them all.
  assert.equal(
    bestPageStream(`sources:[{label:"720p",file:"https://cdn.example.com/a/v1.m3u8"},{label:"1080p",file:"https://cdn.example.com/a/v2.m3u8"},{label:"480p",file:"https://cdn.example.com/a/v3.m3u8"}]`),
    "https://cdn.example.com/a/v2.m3u8",
    "the entry labelled 1080p",
  );
  assert.equal(bestPageStream(`{"720":"https://c.example.com/x/7.m3u8","1080":"https://c.example.com/x/9.m3u8"}`), "https://c.example.com/x/9.m3u8", "keyed by height");
  assert.equal(
    bestPageStream(`{"hd":"https://c.example.com/v_720p.m3u8","hls":"https://c.example.com/v/master.m3u8"}`),
    "https://c.example.com/v/master.m3u8",
    "a master list lists them all",
  );
  const html = `<script>var cfg={"hls":{"360":"https:\\/\\/cdn.example.com\\/v\\/abc_360p.m3u8?t=1\\u0026e=2",
    "1080":"https:\\/\\/cdn.example.com\\/v\\/abc_1080p.m3u8?t=1\\u0026e=2","720":"https://cdn.example.com/v/abc_720p.m3u8"}}</script>`;
  assert.equal(bestPageStream(html), "https://cdn.example.com/v/abc_1080p.m3u8?t=1&e=2", "the 1080p one, unescaped");
  assert.equal(
    bestPageStream(`<video data-src="https://cdn.example.com/master.m3u8?a=1&amp;b=2"></video>`),
    "https://cdn.example.com/master.m3u8?a=1&b=2",
    "no quality named: the first, &amp; undone",
  );
  // Each escape undone once: a script's "&amp;" is the text "&amp;", not "&".
  assert.equal(
    bestPageStream(`{"hls":"https:\\/\\/c.example.com\\/v\\/master.m3u8?a=1\\u0026amp;b=2"}`),
    "https://c.example.com/v/master.m3u8?a=1&amp;b=2",
    "\\u0026amp; undone once",
  );
  assert.equal(bestPageStream("<p>no video here, just video.mp4</p>"), "", "none");
  // The page is read as a look-up starts, never as the button follows the pointer (describe).
  const body = (name) => {
    const at = source.indexOf(`  function ${name}(`);
    return source.slice(at, source.indexOf("\n  }\n", at));
  };
  assert.ok(!body("describe").includes("pageStream("), "describe doesn't read the page");
  assert.ok(body("startLook").includes("pageStream()"), "startLook does");
  // One minute for the whole look-up, the page's stream included: it always ends.
  assert.ok(body("startLook").includes("pageLook(lookUp, l.at + LOOKUP_MS)"), "the page's stream within the look-up's minute");
  ok("a stream the page wrote is found before the video plays");
}

// What the resolvers build is a form yt-dlp's extractors read (their _VALID_URL, yt-dlp
// 2026.08.19), so the app's lookup finds the one video.
{
  const YTDLP = [
    /^https?:\/\/(?:www\.)?linkedin\.com\/feed\/update\/urn:li:activity:(\d+)/,
    /^https?:\/\/(?:[\w-]+\.)?facebook\.com\/(?:(?:permalink\.php|video\.php|watch\/?)\?(?:.*?)(?:v|story_fbid)=|[^/]+\/videos\/(?:[^/]+\/)?|[^/]+\/posts\/|groups\/[^/]+\/(?:permalink|posts)\/|reel\/)(pfbid[A-Za-z0-9]+|\d+)/,
    /^https?:\/\/(?:(?:www|m(?:obile)?)\.)?(?:twitter|x)\.com\/(?:(?:i\/web|[^/]+)\/status|statuses)\/(\d+)/,
    /^https?:\/\/(?:www\.)?instagram\.com(?:\/[^/?#]+)?\/(?:p|tv|reels?)\/([^/?#&]+)/,
    /^https?:\/\/(?:\w+\.)?reddit\.com\/(?:(?:r|user)\/[^/]+\/)?comments\/([^/?#&]+)/,
    /^https?:\/\/www\.tiktok\.com\/@[\w.-]+\/video\/(\d+)/,
    /^https?:\/\/vimeo\.com\/(\d+)(?:\/[\da-f]{10})?$/,
    /^https?:\/\/www\.dailymotion\.com\/video\/([^/?_&#]+)/,
    /^https?:\/\/(?:www\.)?douyin\.com\/video\/([0-9]+)/,
  ];
  const dir = new URL("feeds/", import.meta.url);
  let checked = 0;
  for (const file of readdirSync(dir).filter((f) => f.endsWith(".html") && !/^(social|article)\.html$/.test(f))) {
    const { page, videos } = samplePage(readText(new URL(file, dir)));
    for (const v of videos) {
      const expect = v.getAttribute("data-expect").replaceAll("{origin}", new URL(page).origin);
      // fb.watch's short links lead to the video's page; a LinkedIn post known by its ugcPost
      // URN is its public page, which yt-dlp's generic reader reads.
      if (expect === "none" || expect === "page" || expect.startsWith("https://fb.watch/") || /urn:li:ugcPost:/.test(expect)) continue;
      assert.ok(YTDLP.some((r) => r.test(expect)), `${file}: ${expect} is a form yt-dlp reads`);
      checked += 1;
    }
  }
  ok(`#689: the ${checked} addresses built are forms yt-dlp's extractors read`);
}

// #689: what the background does with what video.js named on a feed. A post: it goes alone (no
// stream the tab loaded, which may be another video's, nor the feed's title), the feed as its
// Referer. Nothing named: never the feed; the video's own plain file when it has one (the feed
// as its Referer), else nothing and the button says to open the post.
{
  const message = (listeners, m, sender) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  const at = (url) => ({ id: "ours", url, frameId: 0, tab: { id: 4, url, incognito: false } });
  const videos = (calls) => natives(calls).filter((m) => m.video);
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  const feed = "https://www.linkedin.com/feed/";
  // A stream the feed loaded (another video's, as far as anyone knows).
  listeners.responseStarted({ tabId: 4, frameId: 0, url: "https://cdn.test/feed/master.m3u8", responseHeaders: [] });
  const post = "https://www.linkedin.com/feed/update/urn:li:activity:7390000000000000001/";
  assert.equal((await message(listeners, { type: "video", url: post, src: "", title: "Feed | LinkedIn" }, at(feed))).ok, true);
  assert.deepEqual(
    (({ url, src, title, referrer }) => ({ url, src, title, referrer }))(videos(calls).at(-1)),
    { url: post, src: undefined, title: "", referrer: feed },
    "the post alone, the feed as its Referer",
  );
  // Nothing names it, no file of its own: nothing goes, and the button says why.
  const r = await message(listeners, { type: "video", url: null, src: "", title: "Feed | LinkedIn" }, at(feed));
  assert.deepEqual([r.ok, r.why], [false, "feed"]);
  assert.equal(videos(calls).length, 1, "the feed is never sent");
  // Nothing names it, its own plain file: that file, the feed as its Referer, no title.
  await message(listeners, { type: "video", url: null, src: "https://media.test/clip.mp4", title: "Home" }, at("https://social.test/home"));
  const file = videos(calls).at(-1);
  assert.deepEqual([file.src, file.url, file.title], ["https://media.test/clip.mp4", "https://social.test/home", ""]);
  // Another host of the same site is the site's (Facebook's short links, X's old name).
  await message(listeners, { type: "video", url: "https://fb.watch/sAmPlE7x/", src: "" }, at("https://web.facebook.com/"));
  assert.equal(videos(calls).at(-1).url, "https://fb.watch/sAmPlE7x/");
  await message(listeners, { type: "video", url: "https://x.com/someone/status/1", src: "" }, at("https://twitter.com/home"));
  assert.equal(videos(calls).at(-1).url, "https://x.com/someone/status/1");
  // Another site's address named by a page is not taken: the page's own goes, as before.
  await message(listeners, { type: "video", url: "https://elsewhere.test/v/1", src: "" }, at("https://news.test/story"));
  assert.equal(videos(calls).at(-1).url, "https://news.test/story");
  ok("#689: a post alone, the video's own file, or nothing; never the feed");
}

// Shorts and live streams name their video in the path (video.js videoPage); the page is the
// video's, not a list. Their addresses as yt-dlp reads them (the same video as watch?v=).
{
  const named = (href) => videoPageOn({ href }, { querySelector: () => null })({ parentElement: null, querySelectorAll: () => [] });
  assert.equal(named("https://www.youtube.com/shorts/cxkLg22mWco"), "https://www.youtube.com/watch?v=cxkLg22mWco");
  assert.equal(named("https://www.youtube.com/shorts/cxkLg22mWco?feature=share"), "https://www.youtube.com/watch?v=cxkLg22mWco");
  assert.equal(named("https://m.youtube.com/shorts/cxkLg22mWco"), "https://www.youtube.com/watch?v=cxkLg22mWco");
  assert.equal(named("https://www.youtube.com/live/abc123XYZ_-"), "https://www.youtube.com/watch?v=abc123XYZ_-");
  // The Shorts landing page, before it moves to the first one, names none.
  assert.equal(named("https://www.youtube.com/shorts/"), null);
  ok("video.js: Shorts and live pages name their video");
}

// #758: Google Drive videos played in shared folders or direct file pages.
{
  const testDrive = (href, { parentAttrs = {}, links = [], iframes = [], src = "" } = {}) => {
    const el = {
      localName: "video",
      currentSrc: src,
      parentElement: null,
      getAttribute: () => null,
      querySelectorAll: () => [],
    };
    const parent = {
      localName: "div",
      parentElement: null,
      getAttribute: (k) => parentAttrs[k] || null,
      querySelectorAll: (sel) => {
        if (sel === "a[href]") {
          return links.map((h) => ({
            localName: "a",
            getAttribute: (k) => (k === "href" ? h : null),
            querySelector: () => null,
          }));
        }
        if (sel === "iframe, embed") {
          return iframes.map((s) => ({
            localName: "iframe",
            getAttribute: (k) => (k === "src" ? s : null),
          }));
        }
        if (sel === "[data-doc-id]") {
          return parentAttrs["data-doc-id"]
            ? [{ localName: "div", getAttribute: (k) => (k === "data-doc-id" ? parentAttrs["data-doc-id"] : null) }]
            : [];
        }
        return [];
      },
    };
    el.parentElement = parent;
    const document = { querySelector: () => null, querySelectorAll: () => [el] };
    return videoPageOn(new URL(href), document)(el);
  };

  // Direct file URL returns the file's own page.
  assert.equal(
    testDrive("https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/view"),
    "https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/view",
  );

  // Video in a shared folder with stream URL carrying driveid: picked first.
  assert.equal(
    testDrive("https://drive.google.com/drive/folders/18l2MEarbNGo94E1x0sU2mpfkRmLrVVo3", {
      src: "https://rr1---sn-4g5ednss.googlevideo.com/videoplayback?expire=123&driveid=1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu",
    }),
    "https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/view",
  );

  // Video in a shared folder with preview dialog holding one link: falls back to dialog's link.
  assert.equal(
    testDrive("https://drive.google.com/drive/folders/18l2MEarbNGo94E1x0sU2mpfkRmLrVVo3", {
      parentAttrs: { role: "dialog" },
      links: ["https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/view"],
    }),
    "https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/view",
  );

  // Video in a shared folder with preview dialog holding one iframe.
  assert.equal(
    testDrive("https://drive.google.com/drive/folders/18l2MEarbNGo94E1x0sU2mpfkRmLrVVo3", {
      parentAttrs: { role: "dialog" },
      iframes: ["https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/preview"],
    }),
    "https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/view",
  );

  // Video in signed-out Google Drive viewer: player container carrying data-doc-id.
  assert.equal(
    testDrive("https://drive.google.com/viewer/main?origin=https://drive.google.com&source=10", {
      parentAttrs: { "data-doc-id": "1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu" },
    }),
    "https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/view",
  );

  // Video in preview dialog with data-doc-id inside dialog element.
  assert.equal(
    testDrive("https://drive.google.com/drive/folders/18l2MEarbNGo94E1x0sU2mpfkRmLrVVo3", {
      parentAttrs: { role: "dialog", "data-doc-id": "1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu" },
    }),
    "https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/view",
  );

  // Links outside a preview dialog (in the folder list) are ignored.
  assert.equal(
    testDrive("https://drive.google.com/drive/folders/18l2MEarbNGo94E1x0sU2mpfkRmLrVVo3", {
      parentAttrs: { role: "grid" },
      links: ["https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/view"],
    }),
    null,
  );

  // More than one candidate in preview dialog returns null (maybe, not sure).
  assert.equal(
    testDrive("https://drive.google.com/drive/folders/18l2MEarbNGo94E1x0sU2mpfkRmLrVVo3", {
      parentAttrs: { role: "dialog" },
      links: [
        "https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/view",
        "https://drive.google.com/file/d/2t63fk_5ZUERu_FPlx2GT64v-wKb1d5ov/view",
      ],
    }),
    null,
  );

  // Shared folder without any video file identification returns null (never the folder itself).
  assert.equal(
    testDrive("https://drive.google.com/drive/folders/18l2MEarbNGo94E1x0sU2mpfkRmLrVVo3"),
    null,
  );

  // Test page: a folder list with two files and one playing in the preview dialog.
  const { page: gdrivePage, videos: gdriveVideos } = samplePage(readText(new URL("google-drive.html", import.meta.url)));
  for (const v of gdriveVideos) {
    const expect = v.getAttribute("data-expect");
    assert.equal(videoPageOn(new URL(gdrivePage), v.ownerDocument)(v), expect === "none" ? null : expect);
  }

  ok("#758: Google Drive videos in shared folders name the file, never the folder");
}

// #670: video.js's button against a fake DOM — whether it shows over a video while the page is
// in full screen, with the popup's option off (as installed) or on.
function videoButton({ stored = {}, location, iframes, videos, audios = [], answer = null, subframe = false, fullscreenMedia = false, topFullscreen = false, fullScreenWindow = false, panelScale, systemDark = false, pageStyle = null } = {}) {
  const source = readText("../../extension/video.js");
  const handlers = {};
  // #2168: the shadow tree's parts by selector (the first asked for each: the script's own),
  // the page's observers and the system scheme's listeners.
  const parts = {};
  const observers = [];
  const schemeListeners = [];
  // The frames asked for, by id: one cancelled since (a tick after a hide) does not run.
  const frames = new Map();
  let frameId = 0;
  let root = null;
  const node = (name = "") => {
    const style = new Map();
    const classes = new Set();
    const el = {
      localName: name,
      children: new Proxy([], {
        get(t, k) {
          if (typeof k === "string" && /^\d+$/.test(k)) return t[k] || (t[k] = node());
          return t[k];
        },
      }),
      parentNode: null,
      dataset: {},
      textContent: "",
      innerHTML: "",
      dir: "",
      title: "",
      src: "",
      offsetWidth: 0,
      offsetHeight: 0,
      activeElement: undefined,
      hidden: false,
      style: {
        setProperty: (k, v) => style.set(k, v),
        getPropertyValue: (k) => style.get(k) || "",
      },
      classList: {
        add: (c) => classes.add(c),
        remove: (c) => classes.delete(c),
        toggle: (c, on) => (on === false ? classes.delete(c) : classes.add(c)),
        contains: (c) => classes.has(c),
      },
      addEventListener(n, f) {
        (el.handlers[n] = el.handlers[n] || []).push(f);
      },
      removeEventListener() {},
      setAttribute() {},
      append(c) {
        el.appendChild(c);
      },
      appendChild(c) {
        c.parentNode = el;
        el.children.push(c);
        return c;
      },
      get lastElementChild() {
        return el.children[el.children.length - 1] || node();
      },
      replaceChildren(...kids) {
        el.children.length = 0;
        for (const k of kids) if (k && typeof k === "object") el.appendChild(k);
      },
      attachShadow: () => node("#shadow-root"),
      querySelector: (sel) => {
        const n = node();
        if (name === "#shadow-root" && !parts[sel]) parts[sel] = n;
        return n;
      },
      querySelectorAll: () => [],
      closest: () => null,
      matches: () => false,
      contains: () => true,
      remove() {
        el.parentNode = null;
      },
      focus() {},
      blur() {},
      setPointerCapture() {},
      getAttribute: () => null,
      getBoundingClientRect: () => ({ left: 0, top: 0, right: 640, bottom: 360, width: 640, height: 360 }),
    };
    el.handlers = {};
    if (name === "mdm-video-button") root = el;
    return el;
  };
  const rect = { left: 0, top: 0, right: 640, bottom: 360, width: 640, height: 360 };
  const video = {
    isConnected: true,
    muted: false,
    loop: false,
    controls: true,
    duration: 60,
    currentSrc: "",
    getBoundingClientRect: () => rect,
  };
  const fs = node("div");
  const documentElement = node("html");
  // #2168: a page with a look of its own: the video right in its root.
  if (pageStyle) video.parentElement = documentElement;
  pageStyle = pageStyle || {};
  const doc = {
    title: "A video",
    createElement: (tag) => node(tag),
    getElementsByTagName: (tag) => (tag === "video" ? (videos !== undefined ? videos : [video]) : tag === "audio" ? audios : []),
    querySelector: () => null,
    querySelectorAll: (sel) => {
      if (iframes && sel.includes("iframe")) {
        return iframes.filter((el) => {
          if (sel.includes("drive-viewer-video-iframe") && el.classList.contains("drive-viewer-video-iframe")) return true;
          if (sel.includes("youtube.googleapis.com") && el.src.includes("youtube.googleapis.com")) return true;
          if (sel.includes("driveid=") && el.src.includes("driveid=")) return true;
          if (sel.includes("docid=") && el.src.includes("docid=")) return true;
          return false;
        });
      }
      return [];
    },
    documentElement,
    elementsFromPoint: () => [],
    activeElement: null,
    fullscreenElement: null,
    addEventListener(n, f) {
      (handlers[n] = handlers[n] || []).push(f);
    },
    createTreeWalker: () => ({ nextNode: () => null }),
  };
  // The storage and runtime listeners the script keeps, so changes can be fired at them.
  const storageListeners = [];
  const runtimeListeners = [];
  const asked = [];
  let currentScale = panelScale;
  const api = {
    i18n: { getMessage: () => "" },
    runtime: {
      id: "ours",
      // #2324: what the script asked besides `panel`, answered by `answer` when given.
      sendMessage: async (m) =>
        m.type === "panel"
          ? { on: true, ...(topFullscreen ? { topFullscreen: true } : {}), ...(currentScale ? { scale: currentScale } : {}) }
          : (asked.push(m), answer ? answer(m) : { ok: false }),
      onMessage: {
        addListener: (f) => runtimeListeners.push(f),
        removeListener: (f) => {
          const i = runtimeListeners.indexOf(f);
          if (i >= 0) runtimeListeners.splice(i, 1);
        },
      },
    },
    storage: {
      local: {
        get: async (defaults) => ({ ...defaults, ...stored }),
        set: async (patch) => Object.assign(stored, patch),
      },
      onChanged: { addListener: (f) => storageListeners.push(f) },
    },
  };
  const loc = { hostname: "vid.test", href: "https://vid.test/watch", search: "", pathname: "/watch", ...location };
  const win = {
    top: null,
    location: loc,
    document: doc,
    fullScreen: fullScreenWindow,
  };
  win.top = subframe ? {} : win;
  class HTMLAudioElement {}
  vm.runInNewContext(source, {
    browser: api,
    location: loc,
    window: win,
    document: doc,
    matchMedia: (q) =>
      String(q).includes("prefers-color-scheme")
        ? { get matches() { return systemDark; }, addEventListener: (n, f) => schemeListeners.push(f), removeEventListener() {} }
        : { matches: Boolean(fullscreenMedia && String(q).includes("fullscreen")), addEventListener() {} },
    getComputedStyle: (e) => ({ visibility: "visible", display: "block", opacity: "1", ...(e === documentElement ? pageStyle : {}) }),
    MutationObserver: class {
      constructor(f) {
        this.f = f;
        this.targets = [];
        observers.push(this);
      }
      observe(t, o) {
        this.targets.push({ t, o });
      }
      disconnect() {
        this.targets = [];
      }
    },
    requestAnimationFrame: (f) => (frames.set(++frameId, f), frameId),
    cancelAnimationFrame: (id) => frames.delete(id),
    addEventListener: (n, f) => ((handlers[n] = handlers[n] || []).push(f)),
    removeEventListener: () => {},
    setTimeout,
    clearTimeout,
    Promise,
    Date,
    innerHeight: 800,
    innerWidth: 1280,
    NodeFilter: { SHOW_ELEMENT: 1 },
    HTMLAudioElement,
    console: quietConsole,
  });
  // The pointer over the video, up to the button's question being answered: only its look runs
  // (its tick would ask for another frame). Each move lands a pixel to the side, as the script
  // ignores a move at the same spot (#741).
  let moved = 0;
  const move = async () => {
    moved += 1;
    for (const f of handlers.pointermove || []) f({ clientX: 320 + (moved % 2), clientY: 180 });
    assert.ok(frames.size, "the look queued");
    const [id, look] = [...frames].pop();
    frames.delete(id);
    await look();
    await settle();
  };
  return {
    display: () => root.style.getPropertyValue("display"),
    asked,
    move,
    setFullscreen: (on) => {
      doc.fullscreenElement = on ? fs : null;
    },
    fullscreenchange: async () => {
      for (const f of handlers.fullscreenchange || []) await f();
      await settle();
    },
    // The popup's checkbox changing, as the browser tells every page (#670).
    setting: async (value) => {
      stored.hideVideoFullscreen = value;
      for (const f of storageListeners) f({ hideVideoFullscreen: { newValue: value } }, "local");
      await settle();
    },
    topFullscreenChange: async (on) => {
      for (const f of [...runtimeListeners]) f({ type: "top-fullscreen", on });
      await settle();
    },
    setPanelScale: (next) => {
      currentScale = next;
    },
    hasFramePointer: () => Boolean((handlers.pointermove || []).some((f) => f.name === "onFrameMove")),
    // The frames asked for so far, each run once (the button's fade-in among them).
    frames: async () => {
      const now = [...frames];
      for (const [id, f] of now) {
        frames.delete(id);
        await f();
      }
    },
    dark: () => ["pill", "menu", "tip"].map((k) => parts[`.${k}`].classList.contains("dark")),
    // A part of its shadow tree by its selector (#2635: the grip's and the main part's handlers).
    part: (sel) => parts[sel],
    stored,
    shown: () => parts[".pill"].classList.contains("shown"),
    // The page restyling its root (a theme switch: its class and colours), as its observers see.
    restyle: (style) => {
      Object.assign(pageStyle, style);
      for (const o of observers) if (o.targets.some((x) => x.t === documentElement && x.o.attributeFilter?.includes("class"))) o.f([{ type: "attributes", attributeName: "class" }]);
    },
    setSystemDark: (on) => {
      systemDark = on;
      for (const f of schemeListeners) f({ matches: on });
    },
  };
}
{
  // Off, as installed: the button shows in full screen once the pointer moves, and entering full
  // screen leaves it out of the way until then.
  const b = videoButton();
  b.setFullscreen(true);
  await b.move();
  assert.equal(b.display(), "block", "off: the button shows in full screen");
  b.setFullscreen(false);
  await b.fullscreenchange();
  await b.move();
  assert.equal(b.display(), "block", "off, not fullscreen: the button shows");
  b.setFullscreen(true);
  await b.fullscreenchange();
  assert.equal(b.display(), "none", "off: entering full screen hides it");
  await b.move();
  assert.equal(b.display(), "block", "off: the pointer's next move brings it back");
  ok("#670: with the option off, the button shows in full screen once the pointer moves");
}
{
  // #2635: its grip is the one part that moves it; its main part only downloads, by a click, a
  // tap or a key (a click's detail 1 as well as the keyboard's 0).
  const b = videoButton();
  await b.move();
  const grip = b.part(".grip");
  const go = b.part(".go");
  const pill = b.part(".pill");
  assert.ok(grip.handlers.pointerdown && grip.handlers.pointermove && grip.handlers.pointerup, "the grip takes the pointer");
  assert.ok(!go.handlers.pointerdown && !go.handlers.pointermove, "the main part takes no drag");
  const press = (type, x, y) => grip.handlers[type].forEach((f) => f({ type, button: 0, pointerId: 1, isTrusted: true, clientX: x, clientY: y, preventDefault() {} }));
  // Taken and let go on the spot: nothing at all. (Its early look-up may ask meanwhile.)
  const handed = () => b.asked.filter((m) => !/^video-(lookup|played)$/.test(m.type)).length;
  const before = handed();
  press("pointerdown", 600, 20);
  press("pointerup", 600, 20);
  await settle();
  assert.equal(handed(), before, "a press on the grip downloads nothing");
  assert.equal(pill.dataset.state, "ready", "nor says it's sending");
  // Dragged: moved and kept for the site, nothing downloaded.
  press("pointerdown", 600, 20);
  press("pointermove", 560, 60);
  assert.ok(pill.classList.contains("dragging"), "a move past DRAG_PX drags it");
  press("pointerup", 40, 330);
  await settle();
  assert.ok(!pill.classList.contains("dragging"), "let go");
  assert.ok(b.stored.positions && b.stored.positions["vid.test"], "its spot kept for the site");
  assert.equal(handed(), before, "a drag downloads nothing");
  // A page's made-up click does nothing; the user's click downloads (sending, or the look-up asked).
  for (const f of go.handlers.click) f({ isTrusted: false, detail: 1 });
  await settle();
  assert.equal(pill.dataset.state, "ready", "a script's click: nothing");
  for (const f of go.handlers.click) f({ isTrusted: true, detail: 1 });
  await settle();
  assert.ok(handed() > before || pill.dataset.state !== "ready", `the main part's click downloads (${pill.dataset.state})`);
  // Its grip stays where it is as its quality arrives (a press aimed at it just then missed it):
  // the skeleton from the moment the look-up is set to start, a short quality as wide as the
  // skeleton, and the start kept (not the end) while the pointer is on the grip or the main part.
  const source = readText("../../extension/video.js");
  assert.ok(/<span class="grip"[^>]*>(<i><\/i>){6}<\/span>\s*<button class="go"/.test(source), "six dots, before the main part and outside it");
  assert.ok(!/\.grip \{[^}]*visibility: hidden/.test(source) && !/\.pill\.bare \.grip \{ display: none/.test(source), "the grip always shows");
  const skel = /\.chip\.skel \{ width: (calc\([^)]*\)\))/.exec(source);
  assert.ok(skel && source.includes(`min-width: ${skel[1]}; text-align: center;`), "a chip at least as wide as its skeleton");
  assert.ok(source.includes("chipFor(look, t) || (!look && video && lookingFor === video ? { skeleton: true } : null)"), "the skeleton once the look-up is set to start");
  assert.ok(source.includes('const keepRight = grip.matches(":hover") || go.matches(":hover") ? rtl : pinned.end;'), "the start kept under the pointer on the grip");
  ok("#2635: only the grip drags the button; its main part's click, tap or key downloads; the grip holds still as the quality arrives");
}
{
  // On: it never shows while the page is in full screen: entering it hides a placed button,
  // leaving it shows the button again.
  const b = videoButton({ stored: { hideVideoFullscreen: true } });
  await b.move();
  assert.equal(b.display(), "block", "on, not fullscreen: the button shows");
  b.setFullscreen(true);
  await b.fullscreenchange();
  assert.equal(b.display(), "none", "on: entering full screen hides it");
  await b.move();
  assert.equal(b.display(), "none", "on: it stays hidden while fullscreen");
  b.setFullscreen(false);
  await b.fullscreenchange();
  assert.equal(b.display(), "block", "on: leaving full screen shows it again");
  ok("#670: with the option on, the button hides in full screen");
}
{
  // The setting changed while the video was already in full screen: it hides at once, and comes
  // back at once when turned off again, without waiting for the page to leave full screen.
  const b = videoButton();
  b.setFullscreen(true);
  await b.move();
  assert.equal(b.display(), "block", "off in full screen: the button shows");
  await b.setting(true);
  assert.equal(b.display(), "none", "turned on in full screen: the button hides at once");
  await b.setting(false);
  await b.move();
  assert.equal(b.display(), "block", "turned off in full screen: the button comes back");
  ok("#670: turning the option on and off while in full screen");
}
{
  // #2168: the button, its menu and its tip wear the page's look as the button appears, and follow
  // the page's theme switch and the system's change while it's shown. Waited for by its
  // condition (the script checks a change at once and again after the page's transition).
  const until = async (cond, what) => {
    const end = Date.now() + 3000;
    while (!cond()) {
      assert.ok(Date.now() < end, what);
      await settle();
    }
  };
  const darkOn = videoButton({ systemDark: false, pageStyle: { backgroundColor: "rgb(15, 15, 15)" } });
  await darkOn.move();
  assert.deepEqual(darkOn.dark(), [true, true, true], "a dark site on a light system: a dark button, menu and tip");
  await darkOn.frames();
  assert.ok(darkOn.shown(), "the button faded in");
  darkOn.restyle({ backgroundColor: "rgb(255, 255, 255)" });
  await until(() => !darkOn.dark()[0], "the site switching to light: the button follows");
  assert.deepEqual(darkOn.dark(), [false, false, false], "its menu and tip too");
  darkOn.restyle({ colorScheme: "dark" });
  await until(() => darkOn.dark()[0], "the site declaring dark: the button follows");

  const lightOn = videoButton({ systemDark: true, pageStyle: { backgroundColor: "rgb(255, 255, 255)" } });
  await lightOn.move();
  assert.deepEqual(lightOn.dark(), [false, false, false], "a light site on a dark system: a light button");

  const plain = videoButton({ systemDark: false, pageStyle: {} });
  await plain.move();
  assert.deepEqual(plain.dark(), [false, false, false], "a page that says nothing, a light system: light, as before");
  await plain.frames();
  plain.setSystemDark(true);
  await until(() => plain.dark()[0], "the system turning dark while it's shown: the button follows");
  ok("#2168: the button follows the page's look as it appears and when the page or the system switches");
}
{
  // #1923: cross-origin embedded player frame obeys real DOM full screen relayed from the top
  // frame, without false positives from browser window F11 (`window.fullScreen` / `display-mode: fullscreen`).
  const f11Only = videoButton({
    stored: { hideVideoFullscreen: true },
    subframe: true,
    fullscreenMedia: true,
    fullScreenWindow: true,
  });
  await f11Only.move();
  assert.equal(f11Only.display(), "block", "F11 browser fullscreen alone does not hide embedded video button");
  await f11Only.topFullscreenChange(true);
  assert.equal(f11Only.display(), "none", "relayed top DOM fullscreen hides embedded button at once");
  await f11Only.move();
  assert.equal(f11Only.display(), "none", "stays hidden while top frame is in DOM fullscreen");
  await f11Only.topFullscreenChange(false);
  assert.equal(f11Only.display(), "block", "leaving top DOM fullscreen shows embedded button again");

  // Also check background.js relays `top-fullscreen` only from frameId 0 and attaches `topFullscreen` to subframe `panel` replies.
  const { api, calls, listeners } = fakeApi({ firefox: true });
  load(api, true);
  const frame0 = { id: "ours", tab: { id: 7, url: "https://site.test/watch" }, frameId: 0, url: "https://site.test/watch" };
  const sub = { id: "ours", tab: { id: 7, url: "https://site.test/watch" }, frameId: 2, url: "https://embed.other/player" };
  const spoof = await new Promise((r) => listeners.message({ type: "top-fullscreen", on: true }, sub, r));
  assert.equal(spoof.ok, false, "subframe cannot spoof top-fullscreen");
  const setFs = await new Promise((r) => listeners.message({ type: "top-fullscreen", on: true }, frame0, r));
  assert.equal(setFs.ok, true);
  assert.ok(calls.some((c) => c[0] === "tabMessage" && c[1] === 7 && c[2]?.type === "top-fullscreen" && c[2]?.on === true), "relayed to tab frames");
  const subPanel = await new Promise((r) => listeners.message({ type: "panel" }, sub, r));
  assert.equal(subPanel.topFullscreen, true, "subframe panel reply carries topFullscreen");
  listeners.tabUpdated(7, { url: "https://site.test/next" });
  await settle();
  const afterNav = await new Promise((r) => listeners.message({ type: "panel" }, sub, r));
  assert.equal(afterNav.topFullscreen, undefined, "navigation clears tabFullscreen");

  // Dynamic check that video.js's ask() applies a non-default `scale` from `panel` without error.
  const bScaled = videoButton({ panelScale: 80 });
  await bScaled.move();
  assert.equal(bScaled.display(), "block", "80% scaled button renders and shows");
  ok("#1923: cross-origin iframe obeys real DOM fullscreen without F11 false positives");
}
{
  // #758: on docs.google.com / drive.google.com, non-video preview frames (Docs, Sheets) must not get the button.
  const docFrame = {
    localName: "iframe",
    id: "doc-preview",
    src: "https://docs.google.com/document/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/preview",
    classList: { contains: () => false },
    isConnected: true,
    muted: false,
    loop: false,
    controls: false,
    duration: 0,
    getBoundingClientRect: () => ({ left: 0, top: 0, right: 640, bottom: 360, width: 640, height: 360 }),
  };
  const bDoc = videoButton({
    location: { hostname: "docs.google.com", href: "https://docs.google.com/document/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/preview" },
    videos: [],
    iframes: [docFrame],
  });
  await bDoc.move();
  assert.notEqual(bDoc.display(), "block", "a non-video preview frame on docs.google.com does not get the button");

  // A Google Drive video player frame gets the button.
  const videoFrame = {
    localName: "iframe",
    src: "https://youtube.googleapis.com/embed/abc?driveid=1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu",
    classList: { contains: (c) => c === "drive-viewer-video-iframe" },
    isConnected: true,
    muted: false,
    loop: false,
    controls: false,
    duration: 0,
    getBoundingClientRect: () => ({ left: 0, top: 0, right: 640, bottom: 360, width: 640, height: 360 }),
  };
  const bVideo = videoButton({
    location: { hostname: "drive.google.com", href: "https://drive.google.com/drive/folders/18l2MEarbNGo94E1x0sU2mpfkRmLrVVo3" },
    videos: [],
    iframes: [videoFrame],
  });
  await bVideo.move();
  assert.equal(bVideo.display(), "block", "the video player frame on drive.google.com gets the button");
  ok("#758: non-video preview frame never gets the button, video player frame does");

  // #758: only the player's own subframe sets isDriveFrame, never docs/sheets subframes
  const playerYt = videoButton({
    location: { hostname: "youtube.googleapis.com", href: "https://youtube.googleapis.com/embed/abc?driveid=1s52ek", search: "?driveid=1s52ek", pathname: "/embed/abc" },
    subframe: true,
  });
  assert.equal(playerYt.hasFramePointer(), true, "youtube embed with driveid registers frame pointer");

  const playerYtDoc = videoButton({
    location: { hostname: "youtube.googleapis.com", href: "https://youtube.googleapis.com/embed/abc?docid=1s52ek", search: "?docid=1s52ek", pathname: "/embed/abc" },
    subframe: true,
  });
  assert.equal(playerYtDoc.hasFramePointer(), true, "youtube embed with docid registers frame pointer");

  const playerPreview = videoButton({
    location: { hostname: "drive.google.com", href: "https://drive.google.com/file/d/1s52ek/preview", search: "", pathname: "/file/d/1s52ek/preview" },
    subframe: true,
  });
  assert.equal(playerPreview.hasFramePointer(), true, "Drive /file/d/.../preview registers frame pointer");

  const docsSubframe = videoButton({
    location: { hostname: "docs.google.com", href: "https://docs.google.com/document/d/1s52ek/edit", search: "", pathname: "/document/d/1s52ek/edit" },
    subframe: true,
  });
  assert.equal(docsSubframe.hasFramePointer(), false, "Docs subframe does not register frame pointer");

  const sheetsSubframe = videoButton({
    location: { hostname: "docs.google.com", href: "https://docs.google.com/spreadsheets/d/1s52ek/edit", search: "", pathname: "/spreadsheets/d/1s52ek/edit" },
    subframe: true,
  });
  assert.equal(sheetsSubframe.hasFramePointer(), false, "Sheets subframe does not register frame pointer");

  const folderSubframe = videoButton({
    location: { hostname: "drive.google.com", href: "https://drive.google.com/drive/folders/18l2MEarb", search: "", pathname: "/drive/folders/18l2MEarb" },
    subframe: true,
  });
  assert.equal(folderSubframe.hasFramePointer(), false, "Folder subframe does not register frame pointer");
  ok("#758: pointer bridge only triggers on player subframe, not Docs or Sheets");
}
{
  // #2324: a page whose only player is its own sound player around a hidden <audio>: the pointer
  // over that player shows the button; a page's hidden sound outside any player shows none.
  const rect = { left: 0, top: 0, right: 785, bottom: 330, width: 785, height: 330 };
  const player = {
    localName: "div",
    isConnected: true,
    parentElement: null,
    getBoundingClientRect: () => rect,
    querySelectorAll: (sel) => (sel === "audio, video" ? [audio] : []),
    querySelector: () => null,
    closest: () => null,
    matches: () => false,
    contains: (n) => n === player || n === audio,
    getAttribute: () => null,
  };
  const audio = {
    localName: "audio",
    isConnected: true,
    currentSrc: "https://cdn.test/previews/1-lq.mp3",
    controls: true,
    paused: true,
    played: { length: 0 },
    muted: false,
    loop: false,
    duration: NaN,
    parentElement: player,
    getBoundingClientRect: () => ({ left: 0, top: 0, right: 0, bottom: 0, width: 0, height: 0 }),
    getAttribute: () => null,
  };
  const b = videoButton({ videos: [], audios: [audio] });
  await b.move();
  assert.equal(b.display(), "block", "the page's own sound player gets the button");
  const page = { ...player, getBoundingClientRect: () => ({ left: 0, top: 0, right: 1280, bottom: 2400, width: 1280, height: 2400 }) };
  const ding = { ...audio, parentElement: page };
  const none = videoButton({ videos: [], audios: [ding] });
  await none.move();
  assert.notEqual(none.display(), "block", "a hidden sound in a box that is no player: no button");
  ok("#2324: the button shows over a page's own sound player, not over a page holding a hidden sound");

  // Its <audio> plays a blob: (the page fetched the sound and plays it from memory, no controls,
  // in a player bar): its look-up asks what the tab played for a sound first, which needs no
  // look-up from the app (MDM 0.5.2 has none: its window got the page, which yt-dlp can't read);
  // the page only when the tab played nothing that fits.
  const R = "https://calls.test/api/recording/42";
  const fetched = { ...audio, currentSrc: "blob:https://calls.test/0b6f", controls: false, played: { length: 1 }, duration: 115 };
  const bar = { ...player, querySelectorAll: (sel) => (sel === "audio, video" ? [fetched] : []), contains: (n) => n === bar || n === fetched };
  fetched.parentElement = bar;
  const lookAfterRest = async (b) => {
    await b.move();
    await b.frames();
    await new Promise((r) => setTimeout(r, 700));
    await settle();
  };
  const found = videoButton({
    videos: [],
    audios: [fetched],
    answer: (m) => (m.type === "video-played" ? { played: { url: R, stream: false, ext: "wav", size: 132344, height: 0, duration: 0 } } : { fallback: true }),
  });
  await lookAfterRest(found);
  assert.equal(found.display(), "block", "a player bar playing a blob: gets the button");
  assert.deepEqual(found.asked.map((m) => m.type), ["video-played"], "what the tab played, asked first; the page not looked up");
  assert.deepEqual([found.asked[0].audio, found.asked[0].duration, found.asked[0].alone], [true, 115, true], "asked as the page's one sound player, of its length");
  const nothing = videoButton({ videos: [], audios: [fetched], answer: (m) => (m.type === "video-played" ? {} : { fallback: true }) });
  await lookAfterRest(nothing);
  assert.deepEqual(nothing.asked.map((m) => m.type), ["video-played", "video-lookup"], "nothing that fits: the page, as before");
  ok("#2324: a sound player playing a blob: asks what the tab played first, then the page");
}

// The qualities' menu (video.js; its plain functions run here): the questions' pace and their
// minute, a row's text, and what a page can never make it do.
{
  const source = readText("../../extension/video.js");
  // A function's own source (async with its keyword), by its braces.
  const fn = (name) => {
    let start = source.indexOf(`function ${name}(`);
    assert.ok(start > 0, `video.js has ${name}`);
    if (source.slice(start - 6, start) === "async ") start -= 6;
    let depth = 0;
    // The body's brace: after the parameters (which may destructure).
    for (let i = source.indexOf(") {", start) + 2; i < source.length; i += 1) {
      if (source[i] === "{") depth += 1;
      if (source[i] === "}" && --depth === 0) return source.slice(start, i + 1);
    }
    throw new Error(`${name}: no end`);
  };
  const make = (names, value) => new Function(`${names.map(fn).join("\n")}\nreturn ${value};`)();
  // A selected quality is sent directly; SENT stays neutral, BUSY leaves it retryable, and stale choices fail closed.
  {
    const messages = [];
    const statuses = [];
    const windows = [];
    const context = {
      LOOKUP_MS: 60000, t: (key) => key, endStatus() {},
      within: (promise) => promise,
      setStatus: (status) => statuses.push(status),
      showFlash: (action) => statuses.push(action),
      useWindow: (...args) => { windows.push(args); },
      send: async (message) => { messages.push({ ...message }); return { lookup: { state: "sent" } }; },
    };
    vm.createContext(context);
    vm.runInContext(["qualityName", "replyState", "lookupAction", "playedJob", "pick"].map(fn).join("\n"), context);
    const look = { token: "lookup-one", picked: false, choices: [{ label: "720p MP4" }] };
    await context.pick({}, look, 0);
    assert.deepEqual(messages, [{ type: "video-pick", token: "lookup-one", choice: 0 }]);
    // #2731: the menu's Subtitles only: the window's choice instead of the row's, with the
    // subtitles picked among the menu's chips, else none named (MDM picks the language).
    {
      const subsLook = (token) => ({ state: "ready", subs_only: true, token, picked: false, choices: [{ label: "720p MP4" }], subtitles: [{ code: "de", label: "German" }, { code: "en", label: "English", automatic: true }] });
      const SUBS = 1048576;
      const sent = [];
      const said = [];
      const c2 = { ...context, subPick: undefined, subPickAuto: false, showFlash: (a, l, words) => said.push(words), send: async (m) => { sent.push({ ...m }); return { lookup: { state: "sent" } }; } };
      vm.createContext(c2);
      vm.runInContext(["qualityName", "replyState", "lookupAction", "playedJob", "pick", "subsOnlyOffered"].map(fn).join("\n"), c2);
      await c2.pick({}, subsLook("s1"), SUBS, true);
      assert.deepEqual(sent.at(-1), { type: "video-pick", token: "s1", choice: SUBS, subsOnly: true }, "no language named: MDM picks");
      c2.subPick = "";
      await c2.pick({}, subsLook("s2"), SUBS, true);
      assert.deepEqual(sent.at(-1), { type: "video-pick", token: "s2", choice: SUBS, subsOnly: true }, "None among the chips: MDM picks too");
      c2.subPick = "en";
      c2.subPickAuto = true;
      await c2.pick({}, subsLook("s3"), SUBS, true);
      assert.deepEqual(sent.at(-1), { type: "video-pick", token: "s3", choice: SUBS, subsOnly: true, subLang: "en", subAuto: true }, "the chip picked");
      assert.deepEqual(said, ["video_subs_only", "video_subs_only", "video_subs_only"], "the button says what it saved");
      // This add-on with an older MDM (0.6.0's look-ups never say subs_only): nothing is sent,
      // not even a quality; and the place it names is past every menu's (0.6.0 takes < 96 and
      // refuses the rest), so no MDM can read it as a quality.
      const older = { ...subsLook("old"), subs_only: undefined };
      const before = sent.length;
      await c2.pick({}, older, SUBS, true);
      assert.equal(sent.length, before, "an older MDM's look-up: no Subtitles only pick");
      assert.equal(older.picked, false);
      assert.ok(source.includes("const SUBS_ONLY_CHOICE = 1048576;") && SUBS >= 96, "the place no menu has");
      // An older add-on with this MDM: it never sends subsOnly, and its quality picks are as
      // before (the app's side: videolookup's subtitles_only_from_the_menu).
      // Offered once the look-up says so, never before it ends, from an older app or for a file.
      const offered = c2.subsOnlyOffered;
      assert.equal(offered({ state: "ready", token: "t", subs_only: true }), true);
      for (const l of [null, { state: "pending", token: "t", subs_only: true }, { state: "ready", token: "t" }, { state: "ready", token: "t", subs_only: false }, { state: "ready", token: "", subs_only: true }, { state: "ready", token: "t", subs_only: true, file: "a.mp4" }]) {
        assert.equal(offered(l), false, JSON.stringify(l));
      }
      // The menu's item: hidden until then, under "Download a part from here...", and its click
      // picks the window's choice from the same look-up.
      assert.ok(/data-act="part">[\s\S]*?<\/button>\s*<button role="menuitem" data-act="subs" hidden>/.test(source), "its item, hidden, under the part's");
      assert.ok(source.includes('item("subs").hidden = !subsOnlyOffered(look);'), "shown as the look-up says");
      assert.ok(/if \(act === "subs"\) return download\(\{ subsOnly: true, token:/.test(source), "its click downloads from the look-up");
      assert.ok(/if \(row && row\.subsOnly\) \{\s*if \(!subsOnlyOffered\(l\)\) return setStatus\([^;]*;\s*return await pick\(j, l, SUBS_ONLY_CHOICE, true\);/.test(fn("download")), "as the window's Subtitles only, only where the app offered it");
      ok("#2731: the video button's menu offers Subtitles only when its look-up found subtitles, and sends it with the language picked, else none");
    }
    // #3524: the menu's Thumbnail only: the video's picture alone, from the same look-up, without
    // the subtitles picked among the chips.
    {
      const THUMB = 1048577;
      const look = (token) => ({ state: "ready", thumb_only: true, subs_only: true, token, picked: false, choices: [{ label: "720p MP4" }], subtitles: [{ code: "de", label: "German" }] });
      const sent = [];
      const said = [];
      const c3 = { ...context, subPick: "de", subPickAuto: false, showFlash: (a, l, words) => said.push(words), send: async (m) => { sent.push({ ...m }); return { lookup: { state: "sent" } }; } };
      vm.createContext(c3);
      vm.runInContext(["qualityName", "replyState", "lookupAction", "playedJob", "pick", "subsOnlyOffered", "thumbOnlyOffered"].map(fn).join("\n"), c3);
      await c3.pick({}, look("p1"), THUMB, false, true);
      assert.deepEqual(sent, [{ type: "video-pick", token: "p1", choice: THUMB, thumbOnly: true }]);
      assert.deepEqual(said, ["video_thumb_only"], "the button says what it saved");
      // An older MDM's look-up never says thumb_only: nothing is sent.
      const older = { ...look("old"), thumb_only: undefined };
      await c3.pick({}, older, THUMB, false, true);
      assert.equal(sent.length, 1);
      assert.equal(older.picked, false);
      assert.ok(source.includes("const THUMB_ONLY_CHOICE = 1048577;"), "a place no menu has");
      const offered = c3.thumbOnlyOffered;
      assert.equal(offered({ state: "ready", token: "t", thumb_only: true }), true);
      for (const l of [null, { state: "pending", token: "t", thumb_only: true }, { state: "ready", token: "t" }, { state: "ready", token: "", thumb_only: true }, { state: "ready", token: "t", thumb_only: true, file: "a.mp4" }]) {
        assert.equal(offered(l), false, JSON.stringify(l));
      }
      assert.ok(/data-act="subs" hidden>[\s\S]*?<\/button>\s*<button role="menuitem" data-act="thumb" hidden>/.test(source), "its item, hidden, under Subtitles only");
      assert.ok(source.includes('item("thumb").hidden = !thumbOnlyOffered(look);'), "shown as the look-up says");
      assert.ok(/if \(act === "thumb"\) return download\(\{ thumbOnly: true, token:/.test(source), "its click downloads from the look-up");
      assert.ok(/if \(row && row\.thumbOnly\) \{\s*if \(!thumbOnlyOffered\(l\)\) return setStatus\([^;]*;\s*return await pick\(j, l, THUMB_ONLY_CHOICE, false, true\);/.test(fn("download")), "only where the app offered it");
      ok("#3524: the video button's menu offers Thumbnail only when its look-up found a picture, and sends it alone");
    }
    assert.equal(statuses.at(-1).text, "video_sent");
    const busyLook = { token: "lookup-two", picked: false, choices: [{}] };
    context.send = async () => ({ lookup: { state: "busy" } });
    await context.pick({}, busyLook, 0);
    assert.equal(busyLook.picked, false, "BUSY permits retry");
    assert.equal(statuses.at(-1).text, "video_busy");
    const windowLook = { token: "lookup-three", picked: false, played: "https://video.test/played.mp4", file: true, choices: [{}] };
    const windowJob = { asked: { src: "https://video.test/original" } };
    context.send = async () => ({ lookup: { state: "use-window" } });
    await context.pick(windowJob, windowLook, 0);
    assert.equal(windows.length, 1, "app USE_WINDOW calls the native window once");
    assert.equal(windows[0][0].asked.src, windowLook.played, "window fallback uses the tab's played file");
    assert.equal(windows[0][0].asked.played, windowLook.played);
    const goneLook = { token: "lookup-four", picked: false, played: "https://video.test/gone.mp4", file: true, choices: [{}] };
    context.send = async () => ({ lookup: { state: "gone" } });
    await context.pick({ asked: { src: "old" } }, goneLook, 0);
    assert.equal(windows.length, 2, "a forgotten lookup calls the native window once");
    assert.equal(windows[1][0].asked.src, goneLook.played);
    const fallbackLook = { token: "lookup-five", picked: false, played: "https://video.test/fallback.mp4", file: true, choices: [{}] };
    context.send = async () => ({ fallback: true });
    await context.pick({ asked: { src: "old" } }, fallbackLook, 0);
    assert.equal(windows.length, 3, "an unavailable native reply calls the native window once");
    assert.equal(windows[2][0].asked.src, fallbackLook.played);
    assert.ok(!fn("pick").includes("startNow"));
    ok("video pick: direct selection, neutral SENT, BUSY retry, and app fallback window");
  }
  // Execute download() itself with only its page and app dependencies stubbed. A menu row is
  // valid only for the ready look-up it came from; an expired row must never fall back to a
  // fresh look-up or the Download video window.
  {
    const statuses = [];
    const calls = [];
    let activeLook;
    const context = {
      busy: false,
      video: { currentSrc: "", getBoundingClientRect: () => ({}) },
      held: { d: { src: "", url: "https://video.test/watch", at: null, drm: false } },
      location: { href: "https://video.test/watch" },
      landedAt: "https://video.test/watch",
      document: { title: "A video", querySelector: () => null },
      closeMenu() {}, tipOff() {}, render() {},
      mediaOf: (v) => v,
      domSubtitles: () => [],
      lookKey: () => "video-key",
      lookOf: () => activeLook,
      usable: (l) => Boolean(l),
      startLook: (...args) => { calls.push(["startLook", ...args]); return activeLook; },
      lookupAction: () => ({ act: "offer" }),
      bestOf: (l) => l.choices[0],
      qualityName: () => "720p",
      t: (key) => key,
      setStatus: (status) => statuses.push(status),
      within: (p) => p,
      useWindow: (...args) => { calls.push(["useWindow", ...args]); },
      send: (...args) => { calls.push(["send", ...args]); },
      LOOKUP_MS: 60000,
    };
    vm.createContext(context);
    vm.runInContext(`${fn("download")}\nglobalThis.runDownload = download; globalThis.isBusy = () => busy;`, context);
    const ready = (overrides = {}) => ({ token: "live-token", state: "ready", picked: false, choices: [{}, {}, {}], ...overrides });
    const rejected = [
      ["stale token", ready(), { token: "expired-token", choice: 1 }],
      ["missing look-up", null, { token: "live-token", choice: 1 }],
      ["already picked", ready({ picked: true }), { token: "live-token", choice: 1 }],
      ["non-ready look-up", ready({ state: "pending" }), { token: "live-token", choice: 1 }],
      ["mismatched token", ready({ token: "other-token" }), { token: "live-token", choice: 1 }],
    ];
    for (const [label, look, row] of rejected) {
      activeLook = look;
      calls.length = 0;
      statuses.length = 0;
      await context.runDownload(row);
      assert.deepEqual(calls.map(([name]) => name), [], `${label}: no lookup, window, pick, or send`);
      assert.equal(statuses.at(-1)?.text, "video_choice_expired", `${label}: expired warning`);
      assert.equal(context.isBusy(), false, `${label}: busy released`);
    }

    activeLook = ready();
    calls.length = 0;
    statuses.length = 0;
    let release;
    context.pick = (...args) => {
      calls.push(["pick", ...args]);
      return new Promise((resolve) => { release = resolve; });
    };
    const first = context.runDownload({ token: "live-token", choice: 2 });
    const second = context.runDownload({ token: "live-token", choice: 2 });
    await second;
    assert.deepEqual(calls.map(([name]) => name), ["pick"], "a repeated in-flight click submits once, without lookup or window fallback");
    assert.equal(calls[0][2].token, "live-token");
    assert.equal(calls[0][3], 2, "the selected non-first choice reaches pick unchanged");
    assert.equal(context.isBusy(), true, "busy remains held for the pending pick");
    release();
    await first;
    assert.equal(context.isBusy(), false, "busy released after pick completes");
    ok("video download: stale rows fail closed; exact choice sent once while busy");

    // A story's look-up kept over a minute is made again by the click itself: the row picked in
    // the open menu belongs to the old list, whose places can hold other qualities now.
    const story = { src: "", url: "https://video.test/watch", at: null, drm: false, story: "card", playerKey: "player" };
    context.held = { d: story };
    context.video.isConnected = true;
    context.storyPlayerKey = () => "player";
    context.pick = async (...args) => { calls.push(["pick", ...args]); };
    const renewed = ready({ storyUrl: "https://www.facebook.com/watch/?v=234567890" });
    for (const [token, expected] of [["renewed", []], ["live-token", ["pick"]]]) {
      activeLook = ready();
      calls.length = 0;
      statuses.length = 0;
      context.startLook = () => ({ ...renewed, token });
      await context.runDownload({ token: ready().token, choice: 1 });
      assert.deepEqual(calls.map(([name]) => name), expected, token);
      assert.equal(statuses.some((s) => s.text === "video_choice_expired"), !expected.length, token);
    }
    ok("Facebook Stories: a quality picked from an expired menu is never taken from a new look-up");
  }
  // A page's other player counts as playing by its address, on every site.
  {
    const v = { currentSrc: "blob:a", duration: 10, videoHeight: 720, localName: "video" };
    const facts = (...others) => new Function("mediaOf", "videos", "audios", "began", fn("playedFacts") + "; return playedFacts;")(
      (p) => p, [v, ...others], [], new Map())(v);
    assert.equal(facts({ currentSrc: "", src: "", srcObject: {} }).alone, true, "a camera's or a call's picture isn't a file");
    assert.equal(facts({ currentSrc: "https://video.test/b.mp4" }).alone, false);
    ok("#1092: what counts as another player is the same on every site");
  }
  // 100 ms before the first question, then the old backoff's target (1 s x 1.25^n, 2 s at most)
  // less what the last answer took (50 ms at least): an older app (60 ms) is asked as seldom as
  // before, a newer one (holding the answer ~1.5 s) is asked again almost at once early on.
  const pollDelay = make(["pollDelay"], "pollDelay");
  assert.equal(pollDelay(0, 0), 100);
  assert.equal(pollDelay(0, 5000), 100);
  assert.equal(pollDelay(1, 60), 1190);
  assert.equal(pollDelay(1, 1500), 50);
  assert.equal(pollDelay(2, 1500), 50);
  assert.equal(pollDelay(2, 999), 564);
  assert.equal(pollDelay(9, 0), 2000);
  assert.equal(pollDelay(9, 1500), 50);
  assert.equal(pollDelay(9, 99999), 50);
  assert.equal(pollDelay(3, undefined), 1953);
  assert.equal(pollDelay(3, NaN), 1953);
  assert.equal(pollDelay(3, -20), 1953);
  // The qualities in tabs: sound-only ones apart when the video has both kinds; else one list. Every
  // number is the place in the app's list.
  const groupChoices = make(["groupChoices"], "groupChoices");
  const grp = (list, max) => JSON.parse(JSON.stringify(groupChoices(list, max)));
  const mixed = [{ audio: false }, { audio: false }, { audio: true }, { audio: false }, { audio: true }];
  assert.deepEqual(grp(mixed), { tabbed: true, video: [0, 1, 3], audio: [2, 4], silent: [], all: [0, 1, 2, 3, 4], start: "video" });
  assert.deepEqual(grp([{ audio: true }, { audio: false }]), { tabbed: true, video: [1], audio: [0], silent: [], all: [0, 1], start: "video" });
  assert.deepEqual(grp([{ label: "720p" }, { label: "360p" }]), { tabbed: false, video: [0, 1], audio: [], silent: [], all: [0, 1], start: "video" }, "an older app: no audio flag, one list");
  assert.equal(grp([{ audio: "yes" }, { audio: 1 }, null, "x"]).tabbed, false, "only true counts as audio");
  assert.deepEqual(grp([{ audio: true }, { audio: true }]), { tabbed: false, video: [], audio: [0, 1], silent: [], all: [0, 1], start: "audio" }, "only audio: one list");
  assert.deepEqual(grp([{ audio: false }, { audio: false }]), { tabbed: false, video: [0, 1], audio: [], silent: [], all: [0, 1], start: "video" }, "only video: one list");
  assert.deepEqual(grp([]), { tabbed: false, video: [], audio: [], silent: [], all: [], start: "video" });
  assert.deepEqual(grp(undefined), { tabbed: false, video: [], audio: [], silent: [], all: [], start: "video" });
  // #1735: the picture without its sound, apart (a newer app's, asked for); never a video line.
  assert.deepEqual(grp([{ audio: false }, { audio: true }, { silent: true }, { silent: true }]), { tabbed: true, video: [0], audio: [1], silent: [2, 3], all: [0, 1, 2, 3], start: "video" });
  assert.deepEqual(grp(mixed, 3), { tabbed: true, video: [0, 1], audio: [2], silent: [], all: [0, 1, 2], start: "video" }, "the cap keeps the app's order");
  // A row: the app's name for the quality as it is (set as text), its size in the browser's language.
  const { sizeText, rowText } = make(["sizeText", "choiceSize", "rowText"], "{ sizeText, rowText }");
  assert.equal(sizeText(187500000, "en"), "178.8 MB");
  assert.equal(sizeText(3 * 2 ** 30, "en"), "3 GB");
  assert.equal(sizeText(null, "en"), "");
  assert.equal(sizeText(undefined, "en"), "");
  assert.deepEqual({ ...rowText({ label: "<img src=x onerror=alert(1)> 720p", ext: "mp4", size: null }, "en") }, { name: "<img src=x onerror=alert(1)> 720p", size: "" });
  assert.deepEqual({ ...rowText(null, "en") }, { name: "", size: "" });
  // Following a lookup: the next question only after the last answer, on a clock of its own here.
  const followLookup = make(["pollDelay", "followLookup"], "followLookup");
  const follow = async (first, answers, { alive = () => true, took = 0 } = {}) => {
    let clock = 0;
    let open = 0;
    const asked = [];
    const result = await followLookup(first, {
      ask: async (token, ms) => {
        assert.equal(open++, 0, "one question at a time");
        asked.push({ token, at: clock, ms });
        await Promise.resolve();
        clock += took;
        open -= 1;
        return answers.length ? answers.shift() : { lookup: { state: "pending" } };
      },
      alive: () => alive(asked),
      sleep: async (ms) => {
        clock += ms;
      },
      now: () => clock,
      end: 60000,
    });
    return { result: result && { ...result }, asked, clock };
  };
  const pending = { state: "pending", token: "t1" };
  const ready = { state: "ready", token: "t1", choices: [{ label: "720p MP4", ext: "mp4", size: 1 }] };
  let f = await follow(pending, [{ lookup: pending }, { lookup: ready }]);
  assert.deepEqual(f.result, ready);
  assert.deepEqual(f.asked.map((a) => [a.token, a.at]), [["t1", 100], ["t1", 1350]], "100 ms, then the old backoff (an app that answers at once)");
  // Still looking after a minute: given up then, never asked after it.
  f = await follow(pending, []);
  assert.deepEqual(f.result, { state: "late" });
  assert.equal(f.clock, 60000);
  assert.ok(f.asked.every((a) => a.at < 60000 && a.ms > 0 && a.token === "t1"), "the token from the first answer");
  // An older app (answers in ~60 ms): no more questions than the old schedule (1 s x 1.25^n, 2 s at
  // most: asks at 1 s, 2.25 s, ...) made in a minute.
  let old = 0;
  for (let at = 0, n = 0; (at += Math.min(2000, 1000 * 1.25 ** n)) < 60000; n += 1) old += 1;
  f = await follow(pending, [], { took: 60 });
  assert.deepEqual(f.result, { state: "late" });
  assert.equal(f.asked[0].at, 100);
  assert.ok(f.asked.length <= old, `old host: ${f.asked.length} questions in a minute, the old schedule's ${old}`);
  // A newer app (holds the answer ~1.5 s while it looks): one at a time, asked again almost at once
  // early on, and the answer reaches the page soon after it is ready. A host that is ready at `r`
  // answers its question in flight 100 ms later (else after 1.5 s).
  const latency = async (r) => {
    let clock = 0;
    let done = null;
    let ready = { state: "ready", token: "t1", choices: [] };
    const res = await followLookup(pending, {
      ask: async () => {
        const start = clock;
        const end = Math.min(start + 1500, Math.max(start, r) + 100);
        clock = end;
        return { lookup: end >= r ? ((done = end), ready) : pending };
      },
      alive: () => true,
      sleep: async (ms) => {
        clock += ms;
      },
      now: () => clock,
      end: 60000,
    });
    assert.equal(res.state, "ready");
    return done - r;
  };
  for (const r of [0, 300, 1000, 1700, 2500, 3000]) assert.ok((await latency(r)) <= (r ? 150 : 250), `new host, ready at ${r} ms: answered ${await latency(r)} ms later`);
  for (const r of [5000, 12000, 30000]) assert.ok((await latency(r)) <= 150, `new host, ready at ${r} ms: answered ${await latency(r)} ms later`);
  f = await follow(pending, [], { took: 1500 });
  assert.deepEqual(f.result, { state: "late" });
  assert.ok(f.asked.length > 20 && f.asked.length <= 40, `new host: ${f.asked.length} questions in a minute`);
  // In between (an answer after 600 ms): the rest of the second.
  f = await follow(pending, [{ lookup: pending }, { lookup: pending }, { lookup: ready }], { took: 600 });
  assert.deepEqual(f.asked.map((a) => a.at), [100, 1350, 2913]);
  assert.deepEqual(f.result, ready);
  // Dropped (the menu closed, the video or the page changed): nothing more, no answer shown.
  f = await follow(pending, [{ lookup: pending }, { lookup: ready }], { alive: (asked) => asked.length < 1 });
  assert.deepEqual([f.result, f.asked.length], [null, 1]);
  // The background's other answers.
  assert.deepEqual((await follow(pending, [{ late: true }])).result, { state: "late" });
  assert.deepEqual((await follow(pending, [{ fallback: true }])).result, { state: "use-window", token: "t1" }, "another MDM chosen meanwhile");
  assert.deepEqual((await follow(pending, [{ ok: false }])).result, { state: "gone" });
  assert.equal((await follow(pending, [{ ok: false, gone: true }])).result, null, "the extension gone");
  f = await follow({ state: "pending" }, []);
  assert.deepEqual([f.result, f.asked.length], [{ state: "gone" }, 0], "no token, no questions");
  assert.deepEqual((await follow({ state: "use-window" }, [])).result, { state: "use-window", token: "" });
  // What each answer comes to (replyState, then lookupAction): the background's answer to the
  // click, the lookup's end, and the answer to a choice.
  const { replyState, lookupAction, firstWindow, pointerTarget } = make(
    ["replyState", "lookupAction", "firstWindow", "pointerTarget"],
    "{ replyState, lookupAction, firstWindow, pointerTarget }",
  );
  const key = (k) => k;
  const act = (r, picked) => {
    const s = replyState(r);
    return s && { ...lookupAction(s, key, picked) };
  };
  const look = (lookup) => act({ lookup });
  assert.deepEqual(look(pending), { act: "follow" });
  assert.deepEqual(look(ready), { act: "offer" });
  assert.deepEqual(look({ state: "ready", token: "t1", choices: [] }), { act: "say", text: "video_no_choices" });
  assert.deepEqual(look({ state: "failed", reason: "no-choices" }), { act: "say", text: "video_no_choices" });
  assert.deepEqual(look({ state: "failed", reason: "no-ytdlp" }), { act: "say", text: "video_no_ytdlp" });
  assert.deepEqual(look({ state: "failed", reason: "error", message: "HTTP 403" }), { act: "say", text: "video_failed_lookup", detail: "HTTP 403" });
  assert.deepEqual(look({ state: "failed", reason: "error", message: { html: "<b>" } }), { act: "say", text: "video_failed_lookup", detail: "" });
  assert.deepEqual(look({ state: "list" }), { act: "say", text: "video_playlist" });
  assert.deepEqual(look({ state: "busy" }), { act: "say", text: "video_busy" });
  assert.deepEqual(look({ state: "late" }), { act: "say", text: "video_too_long" });
  assert.deepEqual(act({ late: true }), { act: "say", text: "video_too_long" }, "no answer within the minute");
  assert.deepEqual(look({ state: "off" }), { act: "flash", kind: "off", text: "video_off" });
  assert.deepEqual(act({ ok: false, why: "unnamed" }), { act: "flash", kind: "warn", text: "video_unnamed" });
  assert.deepEqual(act({ ok: false, why: "feed" }), { act: "flash", kind: "warn", text: "video_open_post" });
  // The click as it always was (the Download video window): no lookups here, the app forgot the
  // lookup, an older or a newer answer, a host that failed.
  const windows = [{ fallback: true }, { ok: false }, { ok: false, why: "not_running" }, { lookup: null }, { lookup: "ready" }, {}, null];
  for (const s of ["use-window", "gone", "a-newer-state", "", 7]) windows.push({ lookup: { state: s } });
  for (const r of windows) assert.deepEqual(act(r), { act: "window" }, JSON.stringify(r));
  assert.equal(act({ ok: false, gone: true }), null, "the extension gone: nothing");
  // A choice: downloading, or handed to the app ("sent", which didn't say in time what became of
  // it: it will download it, so no window), or queued; anything else, the window.
  assert.deepEqual(act({ lookup: { state: "started" } }, true), { act: "flash", kind: "ok", text: "video_added" });
  assert.deepEqual(act({ lookup: { state: "sent" } }, true), { act: "flash", kind: "ok", text: "video_sent" });
  assert.deepEqual(act({ lookup: { state: "queued" } }, true), { act: "flash", kind: "ok", text: "video_queued" });
  for (const s of ["use-window", "gone", "pending", "ready", "busy", "off", "failed", "list", "late"]) {
    assert.deepEqual(act({ lookup: { state: s, token: "t1", choices: ready.choices } }, true), { act: "window" }, `a choice answered ${s}`);
  }
  assert.deepEqual(act({ fallback: true }, true), { act: "window" });
  assert.equal(act({ ok: false, gone: true }, true), null);
  // #852: the app's word on what the look-up lacked, shown with the qualities: its text, and a
  // link to MDM's own help page only (never another address a page could slip in).
  const { noticeOf } = make(["noticeOf"], "{ noticeOf }");
  const help = "https://misterdownloadmanager.com/de/help/video.html#javascript-runtime";
  const notice = { text: "YouTube needs a JavaScript runtime", link: "How to install one", url: help };
  assert.deepEqual(noticeOf({ ...ready, notice }), notice);
  assert.deepEqual(noticeOf({ state: "failed", reason: "no-choices", notice }), notice);
  for (const url of ["javascript:alert(1)", "https://misterdownloadmanager.com.evil.test/", "http://misterdownloadmanager.com/help/", 7]) {
    assert.deepEqual(noticeOf({ ...ready, notice: { ...notice, url } }), { text: notice.text, link: "", url: "" }, String(url));
  }
  for (const n of [undefined, null, "words", { text: "" }, { text: 7 }, { link: "x", url: help }]) {
    assert.equal(noticeOf({ ...ready, notice: n }), null, JSON.stringify(n));
  }
  assert.equal(noticeOf(null), null);
  assert.equal(noticeOf({ ...ready, notice: { ...notice, text: "x".repeat(900) } }).text.length, 400);
  assert.ok(fn("fillMenu").includes("tell(noticeOf(look))"), "fillMenu shows it");
  // One window per click, whichever way it comes to it: a lookup's end, then the choice's answer,
  // then "Open in…" (and a second click gets its own).
  const click = {};
  assert.deepEqual([firstWindow(click), firstWindow(click), firstWindow(click)], [true, false, false]);
  assert.equal(firstWindow({}), true, "the next click");
  assert.equal(firstWindow(null), false);
  // …and every way there goes through it: the window's message is sent from useWindow alone,
  // after firstWindow, and each answer is read by lookupAction.
  assert.equal(source.split('send({ type: "video",').length, 2, "one place sends the window's message");
  assert.ok(/if \(!firstWindow\(j\)\) return;[^]*send\(\{ type: "video",/.test(fn("useWindow")), "useWindow: once per click");
  for (const name of ["download", "pick", "fillMenu"]) assert.ok(fn(name).includes("lookupAction("), `${name} reads answers with lookupAction`);
  assert.ok(fn("pick").includes("lookupAction(s, t, true)"), "pick: a choice's answer");
  // While the qualities' menu is open, the pointer over another video (a feed's next one, under
  // the menu) leaves the button on its own; over its own, or with no menu, it follows.
  const mine = { id: "mine" };
  const next = { id: "next" };
  assert.equal(pointerTarget(next, mine, true), null);
  assert.equal(pointerTarget(mine, mine, true), mine);
  assert.equal(pointerTarget(next, mine, false), next);
  assert.equal(pointerTarget(next, null, false), next);
  assert.equal(pointerTarget(null, mine, false), null);
  assert.ok(fn("look").includes("pointerTarget(videoAt(pointer.x, pointer.y), video, menuOpen)"), "look: kept on its video while its menu is open");
  // The open menu inside the window (menuFit): below the button when it fits, above when only
  // there, else its list shortened on the side with more room, never past the window's top.
  const menuFit = make(["menuFit"], "menuFit");
  assert.deepEqual(menuFit(100, 400, 300, 300, 900), { top: 36, list: null }, "room below");
  assert.deepEqual(menuFit(700, 400, 300, 300, 900), { top: -406, list: null }, "room above only");
  // The played case's window (805 px high, the button at 230 over a feed's second video): 575 px
  // fit neither side; below, its list 44 px shorter.
  assert.deepEqual(menuFit(230, 575, 300, 300, 805), { top: 36, list: 256 }, "more room below");
  const up = menuFit(560, 575, 300, 300, 805);
  assert.deepEqual(up, { top: -552, list: 271 }, "more room above");
  assert.ok(560 + up.top >= 8, "above: inside the window");
  // A list shortened before, the window grown since: whole again.
  assert.deepEqual(menuFit(230, 531, 256, 300, 1000), { top: 36, list: null }, "whole again");
  // A tiny window: three lines at least; above, its top kept in the window.
  const tiny = menuFit(150, 575, 300, 300, 300);
  assert.equal(tiny.list, 84);
  assert.ok(150 + tiny.top >= 8, "tiny: never past the window's top");
  assert.ok(fn("placeMenu").includes("menuFit("), "placeMenu places the menu with menuFit");
  // #1582: where the page is asked what lies under a spot the button would take (onControl).
  // Bilibili's player keeps a feedback button (54 x 24) at its top right, 12 px from its edge, in
  // view while the pointer moves over the player: on a 1550 px wide player the button's default
  // spot (155 x 32, 8 px in) covers its glyph, yet the spot's middle and four corners all miss
  // it. Every point the page is asked at lies inside the spot, and any control of 14 x 14 px or
  // more under any part of it lies under one of them.
  const probes = make(["probes"], "probes");
  const inside = (p, r) => p[0] >= r.left && p[0] <= r.right && p[1] >= r.top && p[1] <= r.bottom;
  const hits = (pts, r) => pts.some((p) => inside(p, r));
  const spotAt = { left: 1387, top: 8, right: 1542, bottom: 40 };
  const feedback = { left: 1484, top: 18, right: 1538, bottom: 42 };
  const fivePoints = [[1464.5, 24], [1391, 12], [1538, 12], [1391, 36], [1538, 36]];
  assert.ok(!fivePoints.some((p) => p[0] > feedback.left && p[0] < feedback.right && p[1] > feedback.top && p[1] < feedback.bottom), "the middle and corners alone miss Bilibili's feedback button (the miss #1582 saw)");
  assert.ok(hits(probes(spotAt), feedback), "the points find Bilibili's feedback button under the button's end");
  for (const box of [spotAt, { left: 8, top: 8, right: 44, bottom: 40 }, { left: 100, top: 300, right: 399, bottom: 334 }, { left: 5, top: 5, right: 5, bottom: 5 }]) {
    const pts = probes(box);
    assert.ok(pts.length >= 6 && pts.length <= 3 * 33, `a bounded number of points (${pts.length})`);
    assert.ok(pts.every((p) => Number.isFinite(p[0]) && Number.isFinite(p[1]) && inside(p, box)), "every point inside the spot");
    for (let x = box.left - 13; x <= box.right; x += 1) {
      for (let y = box.top - 13; y <= box.bottom; y += 1) {
        const c = { left: x, top: y, right: x + 14, bottom: y + 14 };
        // Overlapping the spot by 14 px both ways (a smaller box can't fit inside it): found.
        const over = Math.min(c.right, box.right) - Math.max(c.left, box.left) >= 14 && Math.min(c.bottom, box.bottom) - Math.max(c.top, box.top) >= 14;
        if (over) assert.ok(hits(pts, c), `a 14 px control at ${x},${y} under the spot ${JSON.stringify(box)}`);
      }
    }
  }
  assert.ok(fn("onControl").includes("for (const [x, y] of probes(b))"), "onControl asks at every point of probes");
  // #1271: where the background asks the page's player what the click's video is (the window's
  // message): its middle while it has a box on the screen; a hover preview the page stopped as
  // the pointer went to the button (taken out, or hidden in a container of no size) is at the
  // point the click was taken at, never the window's corner (YouTube's main player there names
  // the video watched last).
  const middle = make(["middle"], "middle");
  const shown = (left, top, width, height, isConnected = true) => ({ isConnected, getBoundingClientRect: () => ({ left, top, width, height }) });
  const was = { x: 660, y: 239 };
  assert.deepEqual(middle(shown(100, 50, 640, 360), was), { x: 420, y: 230 }, "a video on the screen: its middle now");
  assert.deepEqual(middle(shown(0, 0, 0, 0), was), was, "a stopped preview, hidden");
  assert.deepEqual(middle(shown(476, 135, 369, 0), was), was, "no height");
  assert.deepEqual(middle(shown(476, 135, 369, 208, false), was), was, "taken out of the page");
  assert.equal(middle(shown(0, 0, 0, 0), undefined), undefined, "nowhere known: no point");
  assert.ok(fn("useWindow").includes("at: middle(j.video, j.asked.at)"), "useWindow: the point the click was taken at, for a video gone");
  assert.ok(/const d = held \? held\.d : describe\(/.test(fn("download")), "download: a held video's own (#503), its point with it");
  // What a page can never make it do: the menu's rows and keys take only the user's own clicks
  // and keys; rows are text (markup only for the fixed parts); a pick sends the token, row and,
  // when the user chose one, its subtitle code; nothing is asked on a timer of its own, nor
  // before a click.
  assert.ok(/shadow\.addEventListener\("keydown", \(e\) => \{\s*if \(!e\.isTrusted\) return;/.test(source), "keys: the user's own");
  assert.ok(/menu\.addEventListener\("click", \(e\) => \{\s*if \(!e\.isTrusted\) return;/.test(source), "rows: the user's own clicks");
  assert.ok(/acts\.addEventListener\("click", async \(e\) => \{\s*if \(!e\.isTrusted\) return;/.test(source), "a status's buttons: the user's own clicks");
  // The page's own controls: a key the open menu used doesn't reach the page, and the button (and
  // so its menu) stays where it is while the menu is open.
  const keys = source.slice(source.indexOf('shadow.addEventListener("keydown"'), source.indexOf("// Its grip moves it (#2635)"));
  assert.equal(keys.match(/e\.stopPropagation\(\)/g).length, 5, "Escape, Enter and Space, arrows: not the page's too");
  assert.ok(fn("spot").includes("if (menuOpen && auto.v === video && auto.at) return auto.at;"), "spot: still while its menu is open");
  assert.equal(source.match(/innerHTML/g).length, 1, "markup only for the fixed parts");
  assert.ok(!/insertAdjacentHTML|outerHTML|setInterval/.test(source));
  const pickSource = fn("pick");
  assert.ok(/type: "video-pick", token: l\.token, choice: i/.test(pickSource), "a pick: the token and the row's number");
  assert.ok(/subLang: subPick/.test(pickSource) && /subAuto: true/.test(pickSource), "a chosen subtitle goes with the pick");
  // The menu's subtitle chips: fillFilters is given the video's look-up. The page's own look()
  // (the pointer's scan, a function) has no subtitles, which left the chips out (0.6.0). The chip
  // shown checked is the app's `default_sub` (snake_case, as the app sends it), else "None".
  // Only from an app that says `subs_only` (0.6.1 on): 0.6.0's host turns "None" into Options'
  // subtitles, so with it the menu stays as in 0.6.0, without chips.
  {
    const el = (tag) => ({
      localName: tag, children: [], dataset: {}, attrs: {}, className: "", textContent: "", hidden: false,
      setAttribute(k, v) { this.attrs[k] = String(v); },
      append(...c) { this.children.push(...c); },
    });
    const filters = { hidden: true, children: [], replaceChildren(...c) { this.children = c; } };
    const context = { document: { createElement: el }, filters, t: (k) => k, subPick: undefined, look: null };
    vm.createContext(context);
    // As on the page: a top-level look() beside fillFilters.
    vm.runInContext(`function look() {}\nconst span = (cls, text) => Object.assign(document.createElement("span"), { className: cls, textContent: text });\nfunction filterGroups() { return []; }\n${fn("fillFilters")}\nglobalThis.fill = (l) => fillFilters({}, l);`, context);
    const chips = (l) => {
      context.fill(l);
      const g = filters.children.find((x) => x.attrs["aria-label"] === "video_subs");
      return g ? g.children.filter((b) => b.localName === "button").map((b) => [b.dataset.sub, b.attrs["aria-checked"] === "true", b.dataset.auto === "1"]) : null;
    };
    const subtitles = [{ code: "de", label: "German" }, { code: "en", label: "English", automatic: true }];
    assert.equal(chips({ subtitles, default_sub: "de" }), null, "an app without subs_only (0.6.0): no chips");
    assert.equal(filters.hidden, true, "nothing shown");
    const flag = { subs_only: true };
    assert.deepEqual(chips({ ...flag, subtitles, default_sub: "de" }), [["", false, false], ["de", true, false], ["en", false, true]], "the chips, the app's choice checked");
    assert.equal(filters.hidden, false, "shown");
    assert.deepEqual(chips({ ...flag, subtitles }), [["", true, false], ["de", false, false], ["en", false, true]], "no choice from the app: None");
    assert.deepEqual(chips({ ...flag, subtitles, defaultSub: "de" }).map((c) => c[1]), [true, false, false], "the field is default_sub");
    context.subPick = "en";
    assert.deepEqual(chips({ ...flag, subtitles, default_sub: "de" }).map((c) => c[1]), [false, false, true], "the chip clicked stays checked");
    context.subPick = undefined;
    assert.equal(chips({ ...flag, choices: [{}] }), null, "no subtitles: no chips");
    assert.ok(fn("fillMenu").includes("fillFilters(m.kept, look)"), "fillMenu gives fillFilters the video's look-up");
  }
  // Each version mix, as the pick sends it: no chip clicked sends what an add-on without chips
  // always sent (no subLang: the app's Options choice, the chip shown checked); a chip clicked
  // adds subLang (and subAuto for automatic captions); "None" sends an empty one, which the
  // host passes on as none. To an app without subs_only (0.6.0: no chips) nothing new is sent,
  // even with a chip's choice left over.
  {
    const messages = [];
    const context = {
      LOOKUP_MS: 60000, t: (key) => key, endStatus() {}, within: (promise) => promise,
      setStatus() {}, showFlash() {}, useWindow() {}, subPick: undefined, subPickAuto: false,
      send: async (message) => { messages.push({ ...message }); return { lookup: { state: "sent" } }; },
    };
    vm.createContext(context);
    vm.runInContext(["qualityName", "replyState", "lookupAction", "playedJob", "pick"].map(fn).join("\n"), context);
    const lk = (token, subsOnly = true) => ({ token, picked: false, choices: [{ label: "720p MP4" }], subtitles: [{ code: "de", label: "German" }, { code: "en", label: "English", automatic: true }], default_sub: "de", ...(subsOnly ? { subs_only: true } : {}) });
    await context.pick({}, lk("c1"), 0);
    assert.deepEqual(messages.at(-1), { type: "video-pick", token: "c1", choice: 0 }, "no chip clicked: as before");
    context.subPick = "de";
    await context.pick({}, lk("c2"), 0);
    assert.deepEqual(messages.at(-1), { type: "video-pick", token: "c2", choice: 0, subLang: "de" });
    context.subPick = "en";
    context.subPickAuto = true;
    await context.pick({}, lk("c3"), 0);
    assert.deepEqual(messages.at(-1), { type: "video-pick", token: "c3", choice: 0, subLang: "en", subAuto: true });
    context.subPick = "";
    await context.pick({}, lk("c4"), 0);
    assert.deepEqual(messages.at(-1), { type: "video-pick", token: "c4", choice: 0, subLang: "" }, "None: none");
    context.subPick = "de";
    context.subPickAuto = false;
    await context.pick({}, lk("c5", false), 0);
    assert.deepEqual(messages.at(-1), { type: "video-pick", token: "c5", choice: 0 }, "an app without subs_only (0.6.0): as before");
  }
  assert.equal(source.split('"video-lookup"').length, 2, "one lookup message");
  // #703: asked as the button shows, once it stayed a moment over the same video (previews the
  // pointer only crosses aren't), one per video for the page's life; a plain file never.
  assert.ok(fn("startLook").includes('"video-lookup"'), "sent by startLook alone");
  assert.ok(/if \(lookingFor === v\) return;[^]*setTimeout\(\(\) => \{[^]*if \(video === v && v\.isConnected && pill\.classList\.contains\("shown"\)\) startLook\(describeNow\(v\)\);\s*\/\/[^\n]*\s*if \(video === v\) render\(\);\s*\}, LOOK_DELAY_MS\)/.test(fn("scheduleLook")), "scheduleLook: after LOOK_DELAY_MS, the same video still shown, not put off by each move (#2635: its skeleton redrawn)");
  assert.ok(fn("startLook").includes("if (usable(kept) && !(byUser && kept.state === \"busy\")) return kept;"), "one look-up per video, kept");
  assert.ok(fn("startLook").includes("!STREAM.test(c.d.src)"), "none for a plain file");
  // #1053: the pointer resting on the button starts the look-up (REST_MS), a pass over it doesn't;
  // it is sent once, and the click (or its menu) shares it rather than asking again. Run here on a
  // clock of the test's own, with startLook, lookOf and usable as video.js has them.
  {
    const constant = (name) => {
      const m = new RegExp(`const ${name} = [^]*?;\\n`).exec(source);
      assert.ok(m, `video.js has ${name}`);
      return m[0];
    };
    assert.ok(/const REST_MS = (\d+);/.test(source) && +/const REST_MS = (\d+);/.exec(source)[1] >= 150 && +/const REST_MS = (\d+);/.exec(source)[1] <= 250, "REST_MS: 150 to 250 ms");
    const page = new Function(
      "send",
      `const LOOKUP_MS = 60000;
      ${constant("LOOK_RETRY_MS")}${constant("STREAM")}${constant("REST_MS")}${constant("usable")}
      const looks = new Map();
      const location = { href: "https://videos.test/watch?v=1" };
      const landedAt = location.href;
      const document = { title: "A talk", querySelector: () => null };
      const domSubtitles = () => [];
      const current = null;
      const menuOpen = false;
      const render = () => {};
      const fillMenu = () => {};
      const within = (p) => p;
      // #1092: what the tab played, never asked for here.
      const playedLook = async () => null;
      ${["pollDelay", "followLookup", "replyState", "playedWanted", "lookOf", "startLook", "restWait"].map(fn).join("\n")}
      return { REST_MS, looks, usable, lookOf, startLook, restWait };`,
    );
    const asked = [];
    let answer = { lookup: { state: "pending", token: "t1" } };
    const w = page((m) => {
      asked.push(m);
      return Promise.resolve(answer);
    });
    // The page's timers, on the test's clock.
    let now = 0;
    let timers = [];
    let next = 1;
    const set = (f, ms) => {
      timers.push({ id: next, at: now + ms, f });
      return next++;
    };
    const clear = (id) => (timers = timers.filter((x) => x.id !== id));
    const to = (t) => {
      for (;;) {
        const due = timers.filter((x) => x.at <= t).sort((a, b) => a.at - b.at)[0];
        if (!due) break;
        clear(due.id);
        now = due.at;
        due.f();
      }
      now = t;
    };
    const v = { id: "video" };
    const c = { v, d: { url: "https://videos.test/watch?v=1", src: "", at: null, drm: false }, key: "https://videos.test/watch?v=1 " };
    const resting = w.restWait(w.REST_MS, (x) => x === v && w.startLook(c), set, clear);
    // A pass: over the button and off it again before REST_MS.
    resting.rest(v);
    to(w.REST_MS - 50);
    resting.leave();
    to(5000);
    assert.equal(asked.length, 0, "a pass over the button asks nothing");
    // Resting: nothing before REST_MS (the pointer's moves on it don't start the wait over), then
    // one look-up.
    resting.rest(v);
    to(5000 + w.REST_MS - 100);
    resting.rest(v);
    to(5000 + w.REST_MS - 1);
    assert.equal(asked.length, 0, "not before REST_MS");
    to(5000 + w.REST_MS);
    assert.equal(asked.length, 1, "after REST_MS: the look-up");
    assert.equal(asked[0].type, "video-lookup");
    to(60000);
    assert.equal(asked.length, 1, "once");
    // The click, as download() takes it: the rest's look-up, still running, and no second one.
    let l = w.lookOf(c);
    assert.ok(w.usable(l) && l.state === "pending", "the click finds it running");
    if (!w.usable(l) || l.state === "busy") l = w.startLook(c, true);
    assert.equal(l, w.looks.get(c.key));
    assert.equal(w.startLook(c, true), l, "the menu's arrow too");
    // Off the button and back: rested again, the same look-up.
    resting.leave();
    resting.rest(v);
    to(60000 + w.REST_MS);
    assert.equal(asked.length, 1, "one look-up per video");
    assert.ok(/if \(!usable\(l\) \|\| l\.state === "busy"\) l = startLook\(c, true\);/.test(fn("download")), "download: shares the kept look-up");
    assert.ok(fn("openMenu").includes("if (video) startLook(describeNow(video), true);"), "openMenu: shares it too");
    // An early look-up the app was too busy for (other videos' running): kept for the rests, which
    // don't ask again, but the click asks again.
    const c2 = { v, d: { url: "https://videos.test/watch?v=2", src: "", at: null, drm: false }, key: "https://videos.test/watch?v=2 " };
    answer = { lookup: { state: "busy" } };
    const early = w.startLook(c2);
    await early.done;
    assert.equal(early.state, "busy");
    assert.equal(w.startLook(c2), early, "a rest keeps it");
    answer = { lookup: { state: "pending", token: "t2" } };
    const clicked = w.startLook(c2, true);
    assert.notEqual(clicked, early, "the click asks again");
    assert.equal(asked.length, 3);
    // A delayed hover can fire after the native dialog has taken this lookup's choice.
    const c3 = { ...c, key: "https://videos.test/watch?v=3 ", d: { ...c.d, url: "https://videos.test/watch?v=3" } };
    answer = { lookup: { state: "ready", token: "t3", choices: [{}] } };
    const picked = w.startLook(c3, true);
    await picked.done;
    picked.picked = true;
    const lookupCount = () => asked.filter((m) => m.type === "video-lookup").length;
    const beforePickedHover = lookupCount();
    const afterPick = w.restWait(w.REST_MS, () => w.startLook(c3), set, clear);
    afterPick.rest(v);
    to(now + w.REST_MS);
    assert.equal(lookupCount(), beforePickedHover, "a delayed hover after a pick must not request another lookup");
    assert.equal(w.startLook(c3), picked, "automatic lookups leave the consumed choice alone");
    const explicit = w.startLook(c3, true);
    await explicit.done;
    assert.notEqual(explicit, picked, "a later explicit click can request a fresh token");
    assert.equal(lookupCount(), beforePickedHover + 1);
    // A private window: neither the button showing nor resting on it asks; the click and the menu do.
    assert.ok(source.includes("const PRIVATE = Boolean(ext.extension?.inIncognitoContext);"), "PRIVATE: the browser's word");
    assert.ok(fn("show").includes("if (!PRIVATE && !usable(looks.get(c.key))) scheduleLook(v);"), "show: not in a private window");
    assert.ok(/restWait\(\s*REST_MS,\s*\(v\) => \{\s*if \(!PRIVATE && video === v && v\.isConnected && root\.matches\(":hover"\)\) startLook\(describeNow\(v\)\);/.test(source), "resting: not in a private window, the same video, still on the button");
    assert.ok(/pill\.addEventListener\("pointerenter", \(\) => \{\s*if \(video && !PRIVATE\) resting\.rest\(video\);\s*\}\);\s*pill\.addEventListener\("pointerleave", \(\) => resting\.leave\(\)\);/.test(source), "the pointer on the button rests, off it leaves");
    assert.ok(fn("hide").includes("resting.leave();") && fn("teardown").includes("resting.leave();"), "hidden or torn down: no rest's look-up after");
    assert.ok(!/PRIVATE/.test(fn("openMenu")) && !/PRIVATE/.test(fn("download")), "the click and the menu look up in a private window too");
  }
  // #741: only the pointer really moving shows it (a repeated move, as a browser sends when the
  // page changes under a still pointer on pause or play, doesn't), nor the focus a click gives.
  assert.ok(fn("onMove").startsWith("function onMove(e) {\n    if (e.clientX === pointer.x && e.clientY === pointer.y) return;"), "onMove: a move in place is no move");
  assert.ok(source.includes('if (!t.matches(":focus-visible")) return;'), "focusin: the keyboard's focus only");
  assert.ok(/const IDLE_MS = 1500;/.test(source), "fades 1.5 s after the pointer rests");
  // Its texts: English's, kept as the fallback too.
  const english = JSON.parse(readText("../../extension/_locales/en/messages.json"));
  for (const key of ["video_looking", "video_all_qualities", "video_part", "video_no_choices", "video_playlist", "video_no_ytdlp", "video_too_long", "video_busy", "video_queued", "video_failed_lookup",
    "video_off", "video_drm", "video_cant_save", "video_open_post", "video_open_post_button", "video_drag_dots", "video_tip_best", "video_sending", "video_added", "video_sent", "video_show",
    "video_no_answer", "video_get_mdm", "video_retry", "video_turn_on", "video_download_best", "video_best", "video_original", "video_compatible", "video_choice_expired"]) {
    assert.ok(english[key], key);
    assert.ok(source.includes(`${key}: ${JSON.stringify(english[key].message)}`), `video.js FALLBACK: ${key}`);
    assert.ok(source.includes(`t("${key}")`), `video.js uses ${key}`);
  }
  {
    const w = make(["sizeText", "choiceSize", "qualityName", "qualityMeta", "qualityWords", "bestOf", "chipFor", "tipFor", "durationText", "headerLine", "moveIn", "fitsWords", "compactFor"],
      "{ choiceSize, qualityName, qualityMeta, qualityWords, bestOf, chipFor, tipFor, durationText, headerLine, moveIn, fitsWords, compactFor }");
    const tt = (k, ...a) => (a.length ? `${k}(${a.join(",")})` : k);
    const hd = { label: "1080p 60fps MP4", ext: "mp4", size: 412000000, audio: false, height: 1080, fps: 60 };
    const k4 = { label: "2160p MP4", ext: "mp4", height: 2160 };
    const sound = { label: "Audio only original M4A", ext: "m4a", size: 9000000, audio: true, kbps: 128 };
    const mp3 = { label: "Audio only MP3 320 kbps", ext: "mp3", audio: true };
    const older = { label: "720p MP4", ext: "mp4", size: 1 };
    assert.deepEqual([hd, k4, { height: 4320 }, { height: 480 }, sound, older, null].map((c) => w.qualityName(c, tt)), ["1080p", "4K", "8K", "480p", "video_tab_audio", "720p MP4", ""]);
    assert.equal(w.qualityName({ file: true, ext: "webm" }, tt), "WEBM");
    assert.equal(w.qualityMeta(hd, tt), "MP4 · 60 fps");
    assert.equal(w.qualityMeta(sound, tt), "128 kbps");
    assert.equal(w.qualityMeta(mp3, tt), "", "a conversion says it in its label");
    assert.equal(w.qualityMeta(older, tt), "", "an older app's label says it all");
    // #755, #1465: the file type and the codec (every merged video is an MP4, whatever its
    // picture), the frame rate and range; each line of one height its own.
    const av1 = { label: "2160p MP4 · AV1 · 60 fps · HDR", ext: "mp4", height: 2160, fps: 60, codec: "AV1", range: "HDR", size: 305554961 };
    const vp9 = { label: "2160p MP4 · VP9 · 60 fps · SDR", ext: "mp4", height: 2160, fps: 60, codec: "VP9", range: "SDR", size: 292630287 };
    assert.equal(w.qualityMeta(av1, tt), "MP4 · AV1 · 60 fps · HDR");
    assert.equal(w.qualityMeta(vp9, tt), "MP4 · VP9 · 60 fps · SDR");
    // #1465: a quality's whole name is the app's label, as its window and video-info say it.
    for (const c of [av1, vp9]) assert.equal(w.qualityWords(c, tt), c.label.replace(/^2160p/, "4K"));
    const fhd = { label: "1080p MP4 · AV1 · 30 fps", ext: "mp4", height: 1080, fps: 30, codec: "AV1" };
    assert.equal(w.qualityWords(fhd, tt), fhd.label);
    assert.equal(w.qualityWords(av1, tt, true), "4K MP4 · AV1", "Download best's line: the name, type and codec");
    assert.equal(w.qualityMeta(av1, tt, true), "MP4 · AV1");
    assert.equal(w.qualityWords({ height: 720, ext: "mp4" }, tt), "720p MP4", "no codec said: none guessed");
    // #1961: a video whose sound comes in several languages says each row's, as the app names it;
    // Download best's brief line doesn't.
    const dubbed = { ...fhd, language: "English, original" };
    assert.equal(w.qualityMeta(dubbed, tt), "MP4 · AV1 · 30 fps · English, original");
    assert.equal(w.qualityMeta(dubbed, tt, true), "MP4 · AV1");
    assert.equal(w.qualityMeta({ ...sound, language: "Deutsch · German" }, tt), "128 kbps · Deutsch · German");
    assert.equal(w.qualityMeta({ ...mp3, language: "Deutsch · German" }, tt), "Deutsch · German");
    assert.equal(w.qualityMeta({ ...sound, language: 7 }, tt), "128 kbps", "only the app's words");
    assert.equal(w.qualityWords(sound, tt), "video_tab_audio");
    assert.equal(w.qualityWords(older, tt), "720p MP4", "an older app's label as it is");
    assert.equal(w.qualityWords({ file: true, ext: "webm" }, tt), "WEBM", "a plain file's type once");
    assert.equal(w.qualityWords({ file: true, height: 720, ext: "mp4" }, tt), "720p MP4");
    assert.equal(w.qualityMeta({ height: 360, ext: "webm", codec: "VP9", fps: 30 }, tt), "WEBM · VP9 · 30 fps", "a type other than MP4 is said");
    assert.equal(w.qualityMeta({ height: 720, ext: "mp4", codec: 7, range: { x: 1 } }, tt), "MP4", "only text is shown");
    assert.equal(w.qualityMeta({ height: 720, ext: "mp4", codec: "H.264".repeat(9) }, tt).split(" · ")[1].length, 24, "a codec's name is cut");
    // #1439: the most compatible choice (H.264 + AAC) says so in place of its codec.
    const compatible = { label: "Most compatible (H.264 + AAC) · 1080p", ext: "mp4", height: 1080, fps: 60, codec: "H.264", compatible: true };
    assert.ok(source.includes('if (c && c.compatible === true) b.title = String(c.label ?? "").slice(0, 200);'), "its line's tip is the app's whole name");
    assert.equal(w.qualityName(compatible, tt), "1080p");
    assert.equal(w.qualityMeta(compatible, tt), "video_compatible");
    // #801: an estimate is marked; an exact size isn't; an older app's has no mark.
    assert.equal(w.choiceSize({ size: 557842432, approx: true }, "en"), "~532 MB");
    assert.equal(w.choiceSize({ size: 557842432 }, "en"), "532 MB");
    assert.equal(w.choiceSize({ size: null, approx: true }, "en"), "");
    assert.equal(w.choiceSize(null, "en"), "");
    // The list's sound lines: the type, then the bitrate, and "original" for the sound as the site
    // sends it (with or without a bitrate); a conversion's VBR.
    const lw = make(["qualityName", "qualityMeta", "lineWords"], "lineWords");
    assert.deepEqual({ ...lw({ ext: "m4a", audio: true, kbps: 128, original: true }, tt) }, { q: "M4A", f: "128 kbps · video_original" });
    assert.deepEqual({ ...lw({ ext: "mp4", audio: true, original: true }, tt) }, { q: "MP4", f: "video_original" });
    assert.deepEqual({ ...lw({ ext: "mp3", audio: true, kbps: 320 }, tt) }, { q: "MP3", f: "320 kbps" });
    assert.deepEqual({ ...lw({ ext: "mp3", audio: true, label: "Audio only MP3 VBR" }, tt) }, { q: "MP3", f: "VBR" });
    // The best: the app's first video choice (its order is best first), else its first.
    const ready = { state: "ready", choices: [sound, hd, older] };
    assert.equal(w.bestOf(ready), hd);
    assert.equal(w.bestOf({ state: "ready", choices: [sound] }), sound);
    assert.equal(w.bestOf({ state: "pending" }), null);
    assert.deepEqual(w.chipFor({ state: "pending" }, tt), { skeleton: true });
    assert.deepEqual(w.chipFor(ready, tt), { text: "1080p", hd: true });
    assert.deepEqual(w.chipFor({ state: "ready", choices: [{ height: 480, ext: "mp4" }] }, tt), { text: "480p", hd: false });
    assert.equal(w.chipFor({ state: "ready", choices: [older] }, tt), null, "no height: no chip");
    assert.deepEqual(w.chipFor({ file: true, height: 720, ext: "mp4" }, tt), { text: "720p", hd: true });
    assert.equal(w.chipFor({ state: "failed" }, tt), null);
    assert.equal(w.tipFor(ready, tt, "en"), "video_tip(1080p MP4 · 60 fps · 392.9 MB)");
    assert.equal(w.tipFor({ state: "ready", choices: [{ ...hd, approx: true }] }, tt, "en"), "video_tip(1080p MP4 · 60 fps · ~392.9 MB)");
    assert.equal(w.tipFor({ state: "ready", choices: [fhd] }, tt, "en"), "video_tip(1080p MP4 · AV1 · 30 fps)", "#1465: the codec too");
    assert.equal(w.tipFor({ state: "pending" }, tt, "en"), "video_tip_best");
    assert.equal(w.tipFor(null, tt, "en"), "video_download");
    assert.deepEqual([596, 3723, 0, null, "x"].map(w.durationText), ["9:56", "1:02:03", "", "", ""]);
    assert.equal(w.headerLine("Big Buck Bunny", 596, "youtube.com"), "Big Buck Bunny · 9:56 · youtube.com");
    assert.equal(w.headerLine("", NaN, "a.test"), "a.test");
    assert.deepEqual([[-1, 4, "ArrowDown"], [3, 4, "ArrowDown"], [0, 4, "ArrowUp"], [-1, 4, "ArrowUp"], [2, 4, "Home"], [1, 4, "End"], [1, 0, "ArrowDown"]].map(([i, n, k]) => w.moveIn(i, n, k)), [0, 0, 3, 3, 0, 3, -1]);
    assert.equal(w.fitsWords(640, 240, 14), true);
    assert.equal(w.fitsWords(359, 100, 14), false, "under 360 px: the round button only");
    assert.equal(w.fitsWords(400, 380, 14), false, "a long language that wouldn't fit");
    // #1278: Options → Download panels → Button size. Full: the words where they fit, the round
    // button on a small video or for a long language; Compact: round on every video; Automatic
    // (the default, feedback 2026-11-23): the words on a big player only, round in a feed and on a
    // small player.
    const english = 240;
    const german = 380; // the same button's width with longer words
    assert.equal(w.compactFor("full", 1280, 720, english, 14, false), false, "Full on a large video: the words");
    assert.equal(w.compactFor("full", 1280, 720, german, 14, false), false, "Full, a long language on a large video: the words");
    assert.equal(w.compactFor("full", 320, 180, english, 14, false), true, "Full on a small video: round");
    assert.equal(w.compactFor("full", 400, 225, german, 14, false), true, "Full, a long language that wouldn't fit: round");
    assert.equal(w.compactFor("full", 680, 680, english, 14, true), false, "Full in a feed: the words, as before Automatic");
    for (const [width, full] of [[1920, english], [1280, german], [640, english], [400, german], [200, english]]) {
      assert.equal(w.compactFor("compact", width, 720, full, 14, false), true, `Compact: round at ${width} px whatever the language`);
    }
    assert.equal(w.compactFor("auto", 1280, 720, english, 14, false), false, "Automatic, a watch page's big player: the words");
    assert.equal(w.compactFor("auto", 854, 480, german, 14, false), false, "Automatic, a big player in a long language: the words");
    assert.equal(w.compactFor("auto", 680, 680, english, 14, true), true, "Automatic, a post's video in a feed: round, however big");
    assert.equal(w.compactFor("auto", 560, 315, english, 14, false), true, "Automatic, a small player: round");
    assert.equal(w.compactFor("auto", 900, 260, english, 14, false), true, "Automatic, a short wide strip: round");
    // The app's answer: Compact, Full (newer apps say it), else Automatic, which an older app's
    // compact: false is (its Full was the default, never chosen).
    const sizeMode = make(["sizeMode"], "sizeMode");
    assert.deepEqual([{ on: true, compact: true }, { on: true, compact: false, full: true }, { on: true, compact: false }, { on: true }, null, { compact: "yes", full: 1 }].map(sizeMode),
      ["compact", "full", "auto", "auto", "auto", "auto"]);
    // The answer to `panel` sets it, and position() decides from it, the video's size and its feed.
    assert.ok(fn("ask").includes("size = sizeMode(r);"), "ask: the size comes with the app's answer");
    assert.ok(fn("position").includes('pill.classList.toggle("compact", compactFor(size, vr.width, vr.height, fullWidth, INSET, isFeed(video)));'), "position: compact from the setting, the video's size and its feed");
  }
  // The button fades instead of vanishing (feedback 2026-11-23): full while the pointer moves over
  // the video, faint 1.5 s after it rests or 0.4 s after it left (on its way to a button outside
  // the player, #1735), gone 3 s later; full whenever it is wanted (the pointer on it, its menu, a
  // drag, the keyboard).
  {
    const fadeState = make(["fadeState"], "fadeState");
    const f = (held, over, sinceMove, sinceOver) => fadeState(held, over, sinceMove, sinceOver, 1500, 400, 3000);
    assert.equal(f(false, true, 0, 0), "full", "the pointer moving over the video");
    assert.equal(f(false, true, 1499, 0), "full");
    assert.equal(f(false, true, 1500, 0), "faint", "rested 1.5 s: faint");
    assert.equal(f(false, true, 4499, 0), "faint");
    assert.equal(f(false, true, 4500, 0), "gone", "and gone 3 s after");
    assert.equal(f(false, false, 0, 399), "full", "just left (towards a button outside the player): still whole");
    assert.equal(f(false, false, 0, 400), "faint", "left: faint");
    assert.equal(f(false, false, 0, 3400), "gone", "and gone");
    for (const [move, over] of [[99999, 99999], [0, 99999], [99999, 0]]) assert.equal(f(true, false, move, over), "full", "wanted: whole");
    assert.ok(/const IDLE_MS = 1500;\s*const LEAVE_MS = 400;\s*const FAINT_MS = 3000;/.test(source), "its times");
    const tick = fn("tick");
    assert.ok(tick.includes("const wanted = onButton || menuOpen || Boolean(dragging) || keyboardOn();"), "tick: wanted while on it, its menu, a drag, the keyboard");
    // #3015: the keyboard's focus on the player keeps it whole only IDLE_MS after the last key, as
    // the pointer's move does (the e2e's videoFocus runs it); the button's own focus keeps it.
    assert.ok(/playerFocused\(\) && Date\.now\(\) - lastKey < IDLE_MS\)/.test(source), "keyboardOn: the player's focus only IDLE_MS after a key (#3015)");
    assert.ok(tick.includes("const sinceMove = now - Math.max(over ? lastMove : 0, keyed ? lastKey : 0);"), "tick: a key on the player counts as the pointer's move (#3015)");
    assert.ok(/if \(!over && !wanted && lookingFor\) \{\s*clearTimeout\(lookTimer\);\s*lookingFor = null;/.test(tick), "tick: off the video, the early look-up waits no more (#1053's pass asks nothing)");
    assert.ok(tick.includes('if (fade === "gone") return hide();') && tick.includes('pill.classList.toggle("faint", fade === "faint");'), "tick: faint, then gone");
    assert.ok(fn("show").includes('pill.classList.remove("faint");'), "show: whole again as the pointer moves over the video");
    // Reached as it fades out: whole again (a click there would open its menu in a button about
    // to go).
    assert.ok(/root\.addEventListener\("pointerenter", \(\) => \{[^}]*if \(video && !pill\.classList\.contains\("shown"\)\) show\(video\);/.test(source), "reached while fading out: shown again");
    // A show right after a hide (the pointer's move landing just after a fullscreen change hid it)
    // isn't taken away by the hide's delayed display: none.
    assert.ok(fn("show").includes("clearTimeout(hideTimer);") && fn("hide").includes("hideTimer = setTimeout("), "show cancels a hide's pending display: none");
    assert.ok(/\.pill\.shown\.faint \{ opacity: \.3;/.test(source) && /\.pill\.shown\.faint:hover, \.pill\.shown\.faint:focus-within \{ opacity: 1;/.test(source), "faint: whole again under the pointer and the keyboard at once");
    assert.ok(/@media \(prefers-reduced-motion: reduce\) \{\s*\.pill \{ transition: none;/.test(source), "reduced motion: no fade's motion");
    ok("video.js: the button fades to faint, then goes; whole while wanted (#1735's feedback)");
  }
  // Where it sits (#1735): a spot on the video's edge, or outside the player next to it; snapped to
  // the edge's corners and middle; remembered per site; mirrored for right to left.
  {
    const w = make(["edgeOf", "snap", "spotAt", "dragAt"], "{ edgeOf, snap, spotAt, dragAt }");
    const r = { left: 100, top: 200, right: 740, bottom: 560, width: 640, height: 360 };
    const view = { width: 1280, height: 800 };
    const plain = (x) => JSON.parse(JSON.stringify(x));
    // Over the player: the corners, inset 8 px.
    assert.deepEqual(plain(w.spotAt(r, 40, 30, { x: 1, y: 0 }, 8, 6, view)), { left: 692, top: 208, out: false }, "top right");
    assert.deepEqual(plain(w.spotAt(r, 40, 30, { x: 0, y: 1 }, 8, 6, view)), { left: 108, top: 522, out: false }, "bottom left");
    // Outside it, 6 px from its side, along it.
    assert.deepEqual(plain(w.spotAt(r, 40, 30, { x: 1, y: 0, out: true, side: "top" }, 8, 6, view)), { left: 700, top: 164, out: true }, "above its top right");
    assert.deepEqual(plain(w.spotAt(r, 40, 30, { x: 0, y: 1, out: true, side: "bottom" }, 8, 6, view)), { left: 100, top: 566, out: true }, "under its bottom left");
    assert.deepEqual(plain(w.spotAt(r, 40, 30, { x: 1, y: 0, out: true, side: "right" }, 8, 6, view)), { left: 746, top: 200, out: true }, "beside its right, at the top");
    assert.deepEqual(plain(w.spotAt(r, 40, 30, { x: 0, y: 0.5, out: true, side: "left" }, 8, 6, view)), { left: 54, top: 365, out: true }, "beside its left, halfway");
    // Where outside doesn't fit (a player at the window's top, as wide as it, in full screen): over
    // it, on that edge.
    const top = { left: 0, top: 0, right: 1280, bottom: 720, width: 1280, height: 720 };
    assert.deepEqual(plain(w.spotAt(top, 40, 30, { x: 1, y: 0, out: true, side: "top" }, 8, 6, view)), { left: 1232, top: 8, out: false }, "no room above: inside, at the top");
    assert.deepEqual(plain(w.spotAt(top, 40, 30, { x: 1, y: 0.5, out: true, side: "right" }, 8, 6, view)), { left: 1232, top: 345, out: false }, "no room beside: inside, on the right");
    // A drag: over the player while the button's middle is; past an edge, outside on that side.
    assert.deepEqual(plain(w.dragAt(r, 40, 30, 400, 300, 8)), { x: 292 / 584, y: 92 / 314 }, "free over the player");
    assert.deepEqual(plain(w.dragAt(r, 40, 30, 700, 160, 8)), { x: 1, y: 0, out: true, side: "top" }, "above the top right");
    assert.deepEqual(plain(w.dragAt(r, 40, 30, 760, 365, 8)), { x: 1, y: 0.5, out: true, side: "right" }, "beside the right");
    assert.deepEqual(plain(w.dragAt(r, 40, 30, 90, 580, 8)), { x: 0, y: 1, out: true, side: "bottom" }, "under the bottom left");
    assert.deepEqual(plain(w.dragAt(r, 40, 30, 50, 300, 8)), { x: 0, y: 100 / 330, out: true, side: "left" }, "beside the left");
    assert.equal(w.dragAt(r, 40, 30, 700, 190, 8).out, undefined, "half out (its middle still over the player): over it");
    assert.deepEqual(plain(w.dragAt(r, 200, 30, 650, 160, 8)), { x: 1, y: 0, out: true, side: "top" }, "a wide button above the top right corner: above it, though its middle is further right");
    // Dropped: snapped to its edge's corners and middle, along the side outside it.
    assert.deepEqual(plain(w.snap({ x: 0.97, y: 0.03 })), { x: 1, y: 0 }, "into the corner");
    assert.deepEqual(plain(w.snap({ x: 0.52, y: 0.9 })), { x: 0.5, y: 1 }, "the bottom's middle");
    assert.deepEqual(plain(w.snap({ x: 0.3, y: 0.02 })), { x: 0.3, y: 0 }, "along the top");
    assert.deepEqual(plain(w.snap({ x: 0.95, y: 0, out: true, side: "top" })), { x: 1, y: 0, out: true, side: "top" }, "outside, into its corner");
    assert.deepEqual(plain(w.snap({ x: 1, y: 0.47, out: true, side: "right" })), { x: 1, y: 0.5, out: true, side: "right" }, "outside, the side's middle");
    // What the site kept, whatever it is: a spot on an edge (an older copy's kept spot as it was).
    assert.deepEqual(plain(w.snap({ x: 1, y: 0 })), { x: 1, y: 0 });
    assert.deepEqual(plain(w.snap({ x: "a", y: null, out: "yes", side: "middle" })), { x: 0, y: 0 }, "nonsense: a corner, over the player");
    assert.deepEqual(plain(w.snap({ x: 7, y: -3, out: true, side: "bottom" })), { x: 1, y: 1, out: true, side: "bottom" }, "out of range: clamped");
    assert.deepEqual(plain(w.snap({ x: 0.5, y: 0.5, out: true, side: "left" })), { x: 0, y: 0.5, out: true, side: "left" });
    assert.equal(w.edgeOf({ x: 1, y: 0, out: true, side: "top" }), "top", "outside: its side, not the nearest edge");
    assert.equal(w.edgeOf({ x: 0.5, y: 0.02 }), "top");
    // Wired: the drag, the guide, kept per site (not in a private window), its corner mirrored.
    assert.ok(source.includes("dragging.at = dragAt(r, w, h, e.clientX - dragging.dx, e.clientY - dragging.dy, INSET);"), "the drag: inside or out");
    assert.ok(fn("position").includes("const p = spotAt(r, w, h, at, INSET, GAP, view());"), "position: inside or out, where it fits");
    assert.ok(fn("remember").includes("if (PRIVATE) return;"), "remember: never in a private window");
    assert.ok(/remember\("positions", place\);/.test(source), "a drag's spot kept for the site");
    assert.ok(source.includes('const HOME = { x: rtl ? 0 : 1, y: 0, out: true, side: "top" };'), "its own place: above the top's end, outside the player (the top left right to left)");
    assert.ok(source.includes('const UNDER = { x: rtl ? 0 : 1, y: 1, out: true, side: "bottom" };'), "else under the bottom's end");
    assert.ok(source.includes("const INSIDE = { x: rtl ? 0 : 1, y: 0 };"), "else inside, its old corner");
    assert.ok(source.includes("const ORDER = [HOME, UNDER, INSIDE, ...CORNERS];"), "in that order, then the other corners");
    assert.ok(source.includes("const CORNERS = rtl ? [{ x: 1, y: 0 }, { x: 1, y: 1 }, { x: 0, y: 1 }] : [{ x: 0, y: 0 }, { x: 0, y: 1 }, { x: 1, y: 1 }];"), "the other corners mirrored too");
    assert.ok(fn("look").includes('if (video && root.matches(":hover")) return;'), "on the button (outside its player, over the next post): it stays with its video");
    assert.ok(fn("openMenu").includes('item("home").hidden = !chosen;'), "Put the button back in its corner: once it was moved");
    // #2170: its own place is outside the player, never over the picture: above its top's end,
    // else under its bottom's end, else inside; a spot outside counts only where it fits in the
    // window and covers no control of the page nor its header bar. The user's own spot wins.
    {
      const start = source.indexOf("  function spot(r, w, h) {");
      const end = source.indexOf("\n  }\n", start) + 4;
      assert.ok(start > 0 && end > start, "video.js has spot");
      const ltr = { HOME: { x: 1, y: 0, out: true, side: "top" }, UNDER: { x: 1, y: 1, out: true, side: "bottom" }, INSIDE: { x: 1, y: 0 } };
      const corners = [{ x: 0, y: 0 }, { x: 0, y: 1 }, { x: 1, y: 1 }];
      const pick = ({ r, vw = 1280, vh = 800, control = () => false, bar = () => false, chosen = false, place = null }) => {
        const f = new Function(
          "spotAt", "onControl", "takenOutside", "view", "ORDER", "INSIDE", "chosen", "place",
          `let menuOpen = false, auto = { v: null, at: null, t: 0 }; const video = {}; const AUTO_MS = 400, INSET = 8, GAP = 6; ${source.slice(start, end)}; return spot;`,
        )(w.spotAt, (b) => control(b), (b) => bar(b), () => ({ width: vw, height: vh }), [ltr.HOME, ltr.UNDER, ltr.INSIDE, ...corners], ltr.INSIDE, chosen, place);
        const at = f(r, 150, 30);
        return { at, p: plain(w.spotAt(r, 150, 30, at, 8, 6, { width: vw, height: vh })) };
      };
      const mid = { left: 100, top: 200, right: 820, bottom: 605, width: 720, height: 405 };
      let got = pick({ r: mid });
      assert.equal(got.at, ltr.HOME, "room above: above the top's end");
      assert.deepEqual(got.p, { left: 670, top: 164, out: true }, "6 px above the player, its end at the player's end: off the picture");
      const atTop = { left: 100, top: 10, right: 820, bottom: 415, width: 720, height: 405 };
      got = pick({ r: atTop });
      assert.equal(got.at, ltr.UNDER, "a player at the window's top: under its bottom's end");
      assert.deepEqual(got.p, { left: 670, top: 421, out: true }, "6 px under the player");
      assert.equal(pick({ r: { left: 0, top: 0, right: 1280, bottom: 800, width: 1280, height: 800 } }).at, ltr.INSIDE, "a player filling the window (full screen): inside, its corner");
      const above = (b) => b.bottom <= mid.top;
      assert.equal(pick({ r: mid, control: above }).at, ltr.UNDER, "a control of the page right above the player (its tabs): under it instead");
      assert.equal(pick({ r: mid, bar: above }).at, ltr.UNDER, "the page's header bar (or another video) above the player: under it instead");
      assert.equal(pick({ r: mid, bar: (b) => b.bottom <= mid.top || b.top >= mid.bottom }).at, ltr.INSIDE, "other videos above and under (a feed's posts close together): inside");
      assert.equal(pick({ r: mid, control: (b) => b.bottom <= mid.top || b.top >= mid.bottom }).at, ltr.INSIDE, "controls above and under (a thumbnail between rows of links): inside");
      const covered = (b) => b.bottom <= mid.top || b.top >= mid.bottom || (b.top < mid.top + 50 && b.right > mid.right - 20);
      assert.equal(pick({ r: mid, control: covered }).at, corners[0], "and inside, past a control in its corner, the next corner (#421)");
      const theirs = { x: 0, y: 1 };
      assert.equal(pick({ r: mid, chosen: true, place: theirs }).at, theirs, "a spot the user gave it on this site wins (#1735)");
      assert.ok(fn("position").includes("spot(r, w, h)"), "position asks spot");
      ok("#2170 video.js: the button's own place is outside the player, above (else under) its end, inside only where neither fits");
    }
    // #1923: pixel-aware free interior placement (> 20 px from edges) vs. 20 px edge snap.
    const interior = plain(w.snap({ x: 0.94, y: 0.4 }, 1750, 1034)); // 105 px from right on 1080p (> 20 px)
    assert.deepEqual(interior, { x: 0.94, y: 0.4, free: true }, "105 px from edge on 1080p stays free");
    assert.deepEqual(plain(w.snap(interior)), { x: 0.94, y: 0.4, free: true }, "kept free spot survives reload");
    assert.deepEqual(plain(w.snap({ x: 0.992, y: 0.4 }, 1750, 1034)), { x: 1, y: 0.4, exact: true }, "14 px from right edge snaps to edge");
    assert.deepEqual(plain(w.snap({ x: 0.4, y: 0.015 }, 1750, 1034)), { x: 0.4, y: 0, exact: true }, "15.5 px from top edge snaps to top");
    // Along the edge, a drop goes into the corner or the middle only within 12 px of it.
    assert.deepEqual(plain(w.snap({ x: 0.95, y: 0 }, 1750, 1034)), { x: 0.95, y: 0, exact: true }, "87 px from the corner: stays where dropped");
    assert.deepEqual(plain(w.snap({ x: 0.995, y: 0 }, 1750, 1034)), { x: 1, y: 0, exact: true }, "9 px from the corner: into it");
    assert.deepEqual(plain(w.snap({ x: 0.53, y: 1 }, 1750, 1034)), { x: 0.53, y: 1, exact: true }, "52 px from the middle: stays");
    assert.deepEqual(plain(w.snap({ x: 0.504, y: 1 }, 1750, 1034)), { x: 0.5, y: 1, exact: true }, "7 px from the middle: into it");
    assert.deepEqual(plain(w.snap({ x: 0, y: 0.9 }, 1750, 1034)), { x: 0, y: 0.9, exact: true }, "the left edge: measured along its height");
    // Read back (this tab's own write, a reload), a dropped spot stays where it was dropped.
    const dropped = plain(w.snap({ x: 0.95, y: 0 }, 1750, 1034));
    assert.deepEqual(plain(w.snap(dropped)), { x: 0.95, y: 0, exact: true }, "kept drop survives reload");
    assert.deepEqual(plain(w.snap({ x: 0.95, y: 0, out: true, side: "top", exact: true })), { x: 0.95, y: 0, out: true, side: "top", exact: true }, "kept drop outside survives reload");
    ok("video.js: the button moves to a corner or outside the player, snapped, kept per site (#1735)");
  }
  // #1923: Options scale (80% / 100% / 120% from `panel`), menu full-screen toggle, and iframe full-screen check.
  {
    const w = make(["scaleFactor", "menuFit", "pageFullscreen"], "{ scaleFactor, menuFit, pageFullscreen }");
    assert.deepEqual(
      [{ scale: 80 }, { scale: 100 }, { scale: 120 }, {}, null, { scale: 999 }].map(w.scaleFactor),
      [0.8, 1, 1.2, 1, 1, 1],
    );
    // menuFit respects the scaled button's gap (30 px at 80%, 36 px at 100%, 42 px at 120%).
    assert.equal(w.menuFit(10, 200, 100, 100, 800, 30).top, 30);
    assert.equal(w.menuFit(10, 200, 100, 100, 800).top, 36);
    assert.equal(w.menuFit(10, 200, 100, 100, 800, 42).top, 42);
    // Same-document, same-origin parent, and cross-origin relayed full screen.
    assert.equal(w.pageFullscreen({ fullscreenElement: {} }, null, false), true);
    assert.equal(w.pageFullscreen({ webkitFullscreenElement: {} }, null, false), true);
    assert.equal(w.pageFullscreen({ mozFullScreenElement: {} }, null, false), true);
    assert.equal(w.pageFullscreen({}, { top: null }, false), false);
    assert.equal(w.pageFullscreen({}, { top: { document: { fullscreenElement: {} } } }, false), true);
    const crossWin = {
      fullScreen: true,
      get top() {
        return {
          get document() {
            throw new Error("cross-origin");
          },
        };
      },
    };
    assert.equal(w.pageFullscreen({}, crossWin, false), false, "browser F11 alone is false");
    assert.equal(w.pageFullscreen({}, crossWin, true), true, "relayed top DOM fullscreen is true");
    // Wiring: scale comes from `panel` (no duplicate Size in menu or popup), menu has fullscreen checkbox, teardown cleans listeners.
    const english = JSON.parse(readText("../../extension/_locales/en/messages.json"));
    assert.ok(english.popup_video_hide_fullscreen, "en/messages.json has popup_video_hide_fullscreen");
    assert.ok(source.includes(`popup_video_hide_fullscreen: ${JSON.stringify(english.popup_video_hide_fullscreen.message)}`), "video.js FALLBACK has popup_video_hide_fullscreen");
    assert.ok(!english.video_size_label && !source.includes("scale-row") && !readText("../../extension/popup.html").includes("video-scale"), "no second Size control in popup or menu");
    assert.ok(source.includes('role="menuitemcheckbox" aria-checked="false" data-act="fullscreen"'), "menu has fullscreen menuitemcheckbox");
    assert.ok(fn("ask").includes("scale = scaleFactor(r);") && fn("ask").includes("pinned = null;"), "ask applies panel scale and resets pinned");
    assert.ok(fn("teardown").includes("removeEventListener(ev, onFullscreenChange)") && fn("teardown").includes("removeListener(onTopFullscreen)"), "teardown cleans fullscreen listeners");
    ok("video.js: Options scale from panel, pixel-aware free drag, menu fullscreen toggle, iframe fullscreen (#1923)");
  }
  // #2652: YouTube's miniplayer, as its own page marks it (its player minimized, or inside its
  // miniplayer element), across shadow roots; never a small player of a page's own. The button
  // stays off it unless the popup's switch is on, and goes at once when the switch goes off.
  {
    const w = make(["miniplayerOf"], "{ miniplayerOf }");
    const node = (localName, classes = [], parent = null) => ({ localName, classList: { contains: (c) => classes.includes(c) }, parentElement: parent });
    const up = (n) => n.parentElement;
    const app = node("ytd-app");
    const mini = node("ytd-miniplayer", [], app);
    const inMini = node("video", [], node("div", ["html5-video-container"], node("div", ["html5-video-player"], node("div", [], mini))));
    assert.equal(w.miniplayerOf(inMini, up), mini, "inside ytd-miniplayer");
    const minimized = node("div", ["html5-video-player", "ytp-player-minimized"], node("div", [], app));
    assert.equal(w.miniplayerOf(node("video", [], node("div", [], minimized)), up), minimized, "its player minimized");
    const watch = node("video", [], node("div", ["html5-video-container"], node("div", ["html5-video-player"], node("ytd-watch-flexy", [], app))));
    assert.equal(w.miniplayerOf(watch, up), null, "the full player: none");
    assert.equal(w.miniplayerOf(node("video", [], node("div", ["small-player"])), up), null, "a small player of a page's own: none");
    const show = fn("show");
    const tick = fn("tick");
    assert.ok(show.includes("if (!showMiniplayer && inMiniplayer(v)) return hide(true);") && tick.includes("if (!showMiniplayer && inMiniplayer(video)) return hide(true);"), "hidden over it unless the switch is on");
    assert.ok(readText("../../extension/video.js").includes("ext.storage.local.get({ hideVideoFullscreen: false, videoMiniplayer: false })"), "off by default");
    ok("video.js: no button over YouTube's miniplayer unless the popup says so (#2652)");
  }
  // #1735: the menu's filters. What it lists (both kinds, the sound only), its file types and
  // codecs where they differ; a filter kept from another video never empties the list.
  {
    const w = make(["cleanFilter", "typeOf", "codecOf", "ofKind", "filterOptions", "filterChoices"], "{ cleanFilter, filterOptions, filterChoices }");
    const yt = [
      { label: "2160p MP4 · AV1", ext: "mp4", height: 2160, codec: "AV1" },
      { label: "2160p MP4 · VP9", ext: "mp4", height: 2160, codec: "VP9" },
      { label: "Most compatible (H.264 + AAC) · 1080p", ext: "mp4", height: 1080, codec: "H.264", compatible: true },
      { label: "1080p MP4 · AV1", ext: "mp4", height: 1080, codec: "AV1" },
      { label: "Audio only original M4A", ext: "m4a", audio: true, original: true },
      { label: "Audio only original WEBM", ext: "webm", audio: true, original: true },
      { label: "Audio only MP3 VBR", ext: "mp3", audio: true },
    ];
    const plain = (x) => JSON.parse(JSON.stringify(x));
    assert.deepEqual(plain(w.filterOptions(yt, "all")), { kinds: ["all", "video", "audio"], types: ["MP4", "M4A", "WEBM", "MP3"], codecs: [] }, "both kinds: no codecs beside the sound");
    assert.deepEqual(plain(w.filterOptions(yt, "video")), { kinds: ["all", "video", "audio"], types: [], codecs: ["AV1", "VP9", "H.264"] }, "pictures, every one an MP4: codecs only");
    assert.deepEqual(plain(w.filterOptions(yt, "audio")), { kinds: ["all", "video", "audio"], types: ["M4A", "WEBM", "MP3"], codecs: [] });
    assert.deepEqual(plain(w.filterOptions(yt.slice(0, 2), "audio")), { kinds: [], types: [], codecs: ["AV1", "VP9"] }, "one kind: no kinds, a filter kept for another kind is any");
    assert.deepEqual(plain(w.filterOptions([{ label: "720p MP4" }, { label: "360p MP4" }], "all")), { kinds: [], types: [], codecs: [] }, "an older app's: nothing to filter");
    assert.deepEqual(plain(w.filterChoices(yt, { kind: "all" }).keep), [0, 1, 2, 3, 4, 5, 6], "no filter: everything, in the app's order");
    assert.deepEqual(plain(w.filterChoices(yt, { kind: "audio" }).keep), [4, 5, 6]);
    assert.deepEqual(plain(w.filterChoices(yt, { kind: "audio", type: "mp3" }).keep), [6], "a type as kept, in any case");
    assert.deepEqual(plain(w.filterChoices(yt, { kind: "video", codec: "AV1" }).keep), [0, 3], "the places in the app's list (what a pick sends)");
    assert.deepEqual(plain(w.filterChoices(yt, { kind: "video", codec: "HEVC" }).keep), [0, 1, 2, 3], "a codec this video hasn't: any");
    assert.deepEqual(plain(w.filterChoices(yt, { kind: "all", codec: "AV1" }).keep), [0, 1, 2, 3, 4, 5, 6], "a codec beside the sound: any");
    assert.deepEqual(plain(w.filterChoices(yt.slice(0, 4), { kind: "audio" }).keep), [0, 1, 2, 3], "the sound kept for a video that has none: everything");
    const f = w.filterChoices(yt, { kind: "video", codec: "VP9" });
    assert.deepEqual([f.kind, f.type, f.codec], ["video", "", "VP9"], "the filter as it applies");
    // What a page or an older copy kept is checked: words only, short.
    assert.deepEqual(plain(w.cleanFilter({ kind: "<b>", type: "x".repeat(11), codec: "<img>" })), { kind: "all", type: "", codec: "" });
    assert.deepEqual(plain(w.cleanFilter(null)), { kind: "all", type: "", codec: "" });
    assert.deepEqual(plain(w.cleanFilter({ kind: "audio", type: "webm", codec: "H.264" })), { kind: "audio", type: "WEBM", codec: "H.264" });
    assert.deepEqual(plain(w.cleanFilter({ kind: "silent" })), { kind: "silent", type: "", codec: "" });
    // "Video only, no sound" (#1735): a newer app's pictures alone, after its other lines. Their own
    // kind, between Video and Audio only; "All" and "Video" leave them out (each is a video's line
    // again); their types and codecs as theirs.
    const silent = [
      ...yt,
      { label: "2160p WEBM · VP9", ext: "webm", height: 2160, codec: "VP9", silent: true },
      { label: "1080p MP4 · AV1", ext: "mp4", height: 1080, codec: "AV1", silent: true },
    ];
    assert.deepEqual(plain(w.filterOptions(silent, "all")).kinds, ["all", "video", "silent", "audio"]);
    assert.deepEqual(plain(w.filterChoices(silent, { kind: "all" }).keep), [0, 1, 2, 3, 4, 5, 6], "All: as before, no picture alone");
    assert.deepEqual(plain(w.filterChoices(silent, { kind: "video" }).keep), [0, 1, 2, 3]);
    assert.deepEqual(plain(w.filterChoices(silent, { kind: "silent" }).keep), [7, 8], "the places in the app's list");
    assert.deepEqual(plain(w.filterOptions(silent, "silent")), { kinds: ["all", "video", "silent", "audio"], types: ["WEBM", "MP4"], codecs: ["VP9", "AV1"] });
    assert.deepEqual(plain(w.filterChoices(silent, { kind: "silent", type: "WEBM" }).keep), [7]);
    assert.deepEqual(plain(w.filterChoices(yt, { kind: "silent" }).keep), [0, 1, 2, 3, 4, 5, 6], "kept for a site whose app offers none (an older one): everything");
    assert.deepEqual(plain(w.filterOptions(yt, "all")).kinds, ["all", "video", "audio"], "an older app: no such chip");
    // The menu: its chips as text, the rows it keeps, "Download best" the best of those; kept per
    // site, forgotten when it lists everything again; chips are the keyboard's too.
    const lines = fn("menuLines");
    assert.ok(lines.includes("const kept = filterChoices(choices, filter);") && lines.includes("const shown = groups[kind].filter((i) => keep.has(i));"), "menuLines: the filter's rows");
    assert.ok(lines.includes("const top = bestOf({ state: \"ready\", choices: kept.keep.map((i) => choices[i]) }) || bestOf(look);"), "Download best: the best the filter keeps");
    assert.ok(fn("fillMenu").includes("const m = menuLines(look);") && fn("popupMenu").includes("const m = menuLines(look);"), "one list for the menu and the toolbar popup (#1747)");
    assert.ok(fn("fillFilters").includes("filterGroups(f)") && fn("popupMenu").includes("filters: filterGroups(m.kept)"), "one set of chips for both");
    assert.ok(fn("fillFilters").includes("b.textContent = words;") && !fn("fillFilters").includes("innerHTML"), "chips: text only");
    assert.ok(fn("applyFilter").includes('remember("videoFilters", all ? null : filter);') && fn("setFilter").includes("applyFilter(dim, value);"), "kept per site");
    assert.ok(fn("runItem").includes('if (b.dataset.filter !== undefined) return setFilter(b.dataset.filter, b.dataset.value || "");'), "a chip, clicked or by key");
    ok("video.js: the menu's filters (#1735)");
  }
  // Which videos are a feed's (the Automatic size's round button there): the big sites' feeds and
  // home pages, YouTube's home; not a video's own page, an embedded player, a watch page.
  {
    const source = readText("../../extension/video.js");
    const start = source.indexOf("function videoPage(v) {");
    const end = source.indexOf("// ---- the video's own address: end.");
    const body = `${source.slice(start, end)}; return feedVideo;`;
    const feedOf = (href, { feed = false, videos = 1 } = {}) => {
      const v = { parentElement: null, parentNode: null, getAttribute: () => null };
      if (feed) v.parentElement = { parentElement: null, parentNode: null, getAttribute: (a) => (a === "role" ? "feed" : null) };
      const document = { querySelectorAll: (sel) => (sel === "video" ? { length: videos } : []), querySelector: () => null };
      return new Function("location", "document", body)({ href }, document)(v);
    };
    for (const page of ["https://www.facebook.com/", "https://www.facebook.com/watch/", "https://x.com/home", "https://www.linkedin.com/feed/", "https://www.instagram.com/", "https://www.reddit.com/", "https://www.reddit.com/r/videos/", "https://www.youtube.com/", "https://www.youtube.com/@channel/videos", "https://www.tiktok.com/foryou"]) {
      assert.equal(feedOf(page), true, `a feed: ${page}`);
    }
    for (const page of ["https://www.youtube.com/watch?v=abc", "https://www.youtube.com/shorts/abc", "https://www.facebook.com/watch/?v=1234567", "https://www.facebook.com/reel/1234567", "https://x.com/someone/status/123", "https://www.reddit.com/r/videos/comments/abc/title/", "https://www.instagram.com/p/AbCdEf1/", "https://vimeo.com/123456", "https://www.youtube-nocookie.com/embed/abc"]) {
      assert.equal(feedOf(page), false, `a video's own page: ${page}`);
    }
    assert.equal(feedOf("https://social.example/@me", { feed: true }), true, "any site's role=\"feed\"");
    assert.equal(feedOf("https://news.example/", { videos: 3 }), true, "a home page of many videos");
    assert.equal(feedOf("https://news.example/", { videos: 1 }), false, "a home page's one video");
    assert.equal(feedOf("https://news.example/article/1", { videos: 3 }), false, "an article's players");
    ok("video.js: a feed's videos get the round button by default (feedback 2026-11-23)");
  }
  // A short muted loop without controls is a moving picture (no button), unless the page's site
  // names it: a reel on its own page (Instagram's plays muted at first, looping, often under
  // 15 s, from a MediaSource: its button was missing), a post's clip in a feed, a YouTube Short.
  {
    const source = readText("../../extension/video.js");
    const start = source.indexOf("function videoPage(v) {");
    const end = source.indexOf("// ---- the video's own address: end.");
    assert.ok(source.slice(start, end).includes("function decorative(v) {"), "decorative is in the video's own address part");
    assert.ok(source.includes("    if (decorative(v)) return false;"), "eligible() asks decorative");
    const body = `const CLIP_S = 15; ${source.slice(start, end)}; return decorative;`;
    const reel = { muted: true, loop: true, controls: false, duration: 12, currentSrc: "blob:https://www.instagram.com/1" };
    const decorativeOn = (href, video = {}, { post = "", videos = 1 } = {}) => {
      const v = { ...reel, ...video, parentElement: null, parentNode: null, getAttribute: () => null };
      if (post) {
        const a = { localName: "a", getAttribute: (n) => (n === "href" ? post : null), querySelector: () => null };
        v.parentElement = { localName: "article", parentElement: null, parentNode: null, getAttribute: () => null, querySelectorAll: (sel) => (sel === "video" ? [v] : sel === "a[href]" ? [a] : []) };
      }
      const document = { querySelectorAll: (sel) => (sel === "video" ? { length: videos } : []), querySelector: () => null };
      return new Function("location", "document", body)({ href }, document)(v);
    };
    // The reel on its own page, muted and looping, short or not yet known (a MediaSource before
    // its first part); the same on a post's page, a Short's, a Facebook reel's.
    for (const page of ["https://www.instagram.com/reels/DSampleReel1/", "https://www.instagram.com/reel/DSampleReel1/", "https://www.instagram.com/sample.account/reel/DSampleReel1/", "https://www.instagram.com/p/DSampleCode1/", "https://www.youtube.com/shorts/abc", "https://www.facebook.com/reel/1234567"]) {
      assert.equal(decorativeOn(page), false, `a short muted loop on its own page: ${page}`);
      assert.equal(decorativeOn(page, { duration: NaN }), false, `before its length is known: ${page}`);
    }
    // In a feed: a post's clip the site names is the post's; one nothing names stays a picture.
    assert.equal(decorativeOn("https://www.instagram.com/", {}, { post: "/p/DSampleCode1/" }), false, "a post's clip in Instagram's feed");
    assert.equal(decorativeOn("https://www.instagram.com/"), true, "a loop Instagram's feed names nothing for");
    assert.equal(decorativeOn("https://www.youtube.com/", {}, { videos: 3 }), true, "a muted loop on YouTube's home");
    // Any other site's short muted loop without controls: a background, an animated picture.
    for (const page of ["https://shop.example.test/", "https://news.example/article/1", "https://www.instagram.example/reels/DSampleReel1/"]) {
      assert.equal(decorativeOn(page), true, `a decorative loop: ${page}`);
      assert.equal(decorativeOn(page, { duration: NaN }), true, `a decorative loop, its length not known: ${page}`);
    }
    // Not such a clip at all: with sound, not looping, with controls, longer than 15 s.
    for (const [what, video] of [["with sound", { muted: false }], ["not looping", { loop: false }], ["with controls", { controls: true }], ["40 s long", { duration: 40 }]]) {
      assert.equal(decorativeOn("https://shop.example.test/", video), false, `a video ${what} is no moving picture`);
    }
    ok("video.js: a reel on its own page (muted, looping, short) gets the button; a decorative loop doesn't");
  }
  ok("video.js: the qualities' menu follows a lookup one question at a time for a minute; rows as text, the user's own clicks and keys; its words, #703's early look-up, #741's moves");
}

// No other download manager's name in what ships (the clean-room rule, CLAUDE.md).
{
  for (const file of readdirSync(new URL("../../extension/", import.meta.url))) {
    if (!/\.(js|html|css|json)$/.test(file)) continue;
    const text = readText(`../../extension/${file}`);
    assert.ok(!/\bIDM\b|Internet Download Manager|notes\//.test(text), `${file} names IDM or the private notes`);
  }
  ok("nothing of IDM's in the extension");
}

// #3620: a connection the browser says failed keeps the browser's own words with the status, from
// a message by itself and from the popup's list (its port), hands them to the popup, and drops
// them once connected. The other reasons keep none: their text says it all.
{
  for (const words of ["Native host has exited.", "Failed to start native messaging host.", "Error when communicating with the native messaging host."]) {
    const { api, listeners, store } = fakeApi({ firefox: false });
    const works = api.runtime.sendNativeMessage;
    let broken = words;
    api.runtime.sendNativeMessage = async (...a) => {
      if (broken) throw new Error(broken);
      return works(...a);
    };
    api.runtime.connectNative = () => {
      const ended = [];
      return {
        onMessage: { addListener() {} },
        onDisconnect: { addListener: (f) => ended.push(f) },
        postMessage: () =>
          setTimeout(() => {
            api.runtime.lastError = { message: broken };
            for (const f of ended) f();
            delete api.runtime.lastError;
          }, 1),
        disconnect() {},
      };
    };
    const ctx = load(api, false);
    await settle();
    const state = () => new Promise((r) => listeners.message({ type: "state" }, { id: "ours", url: "chrome-extension://ours/popup.html" }, r));
    let s = await state();
    assert.deepEqual([s.connected, s.why, s.error], [false, "host-failed", words]);
    assert.equal(store.status.error, words);
    // Another failure, met by the popup's list on its port.
    broken = `${words} (again)`;
    assert.equal((await ctx.recentList({ limit: 5 })).why, "host-failed");
    assert.equal(store.status.error, broken);
    broken = "Specified native messaging host not found.";
    s = await state();
    assert.deepEqual([s.why, s.error], ["not-installed", ""]);
    broken = "";
    s = await state();
    assert.deepEqual([s.connected, s.why, s.error], [true, null, ""]);
  }
  ok("a failed connection keeps the browser's own words");
}

// The right-click command in the browser's language. Every locale carries every English key;
// untranslated catalog rows use the English message until a translation is available.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  await listeners.installed({ reason: "update" });
  const item = calls.find((c) => c[0] === "menu-item")[1];
  assert.equal(item.title, "Mit Mister Download Manager herunterladen");
  const dir = new URL("../../extension/_locales/", import.meta.url);
  const english = JSON.parse(readText(new URL("en/messages.json", dir)));
  for (const locale of readdirSync(dir)) {
    const m = JSON.parse(readText(new URL(`${locale}/messages.json`, dir)));
    for (const key of Object.keys(m)) assert.ok(english[key], `${locale}: known message ${key}`);
    assert.deepEqual(Object.keys(m).sort(), Object.keys(english).sort(), `${locale}: every English key`);
    for (const key of Object.keys(english)) assert.ok(m[key].message, `${locale}: ${key}`);
  }
  for (const name of ["manifest.json", "manifest.firefox.json"]) {
    const text = readText(`../../extension/${name}`);
    assert.equal(JSON.parse(text).default_locale, "en", `${name}: missing translations fall back to English`);
    for (const [, key] of text.matchAll(/__MSG_(\w+)__/g)) assert.ok(english[key], `${name}: ${key}`);
  }
  // Every key the scripts use exists in English.
  for (const file of ["background.js", "popup.js", "popup.html", "video.js"]) {
    const text = readText(`../../extension/${file}`);
    for (const [, key] of text.matchAll(/(?:t\(|data-i18n=)"((?:menu|status|popup|video)_\w+)"/g)) assert.ok(english[key], `${file}: ${key}`);
  }
  // The popup's (#1496): every key named in them, however it is passed on, and those its row
  // buttons make by adding "_named".
  for (const file of ["popup.html", "popup.js", "popup-ui.js", "popup-downloads.js"]) {
    const text = readText(`../../extension/${file}`);
    for (const [, key] of text.matchAll(/"((?:popup|status)_[a-z0-9_]+)"/g)) assert.ok(english[key], `${file}: ${key}`);
    for (const [, key] of text.matchAll(/data-i18n(?:-label|-placeholder)?="(\w+)"/g)) assert.ok(english[key], `${file}: ${key}`);
  }
  for (const b of ["popup_act_folder", "popup_act_pause", "popup_act_resume", "popup_act_more"]) assert.ok(english[`${b}_named`], `${b}_named`);
  for (const why of ["not_installed", "forbidden", "not_running", "host_failed", "too_large", "update_app"]) {
    assert.ok(english[`status_${why}`], `status_${why}`);
  }
  ok("translations and their default-locale fallback");
}

// #42: the browser's proxy goes with the download, so the app uses the same one: an opt-in, the
// popup's switch. Chromium can't make the "proxy" permission optional, so its extension has it
// from the install ("required") and the switch is its own setting (`proxyOn`, off as installed).
// What Chromium's proxy.settings.get says, handed over for each address: {url: proxy or PAC}.
async function chromeProxy(proxy, urls, { on = true, levelOfControl } = {}) {
  const { api, calls, listeners } = fakeApi({ firefox: false, proxy, proxyPerm: "required", proxyOn: on });
  if (levelOfControl) api.proxy.settings.get = async () => ({ value: proxy, levelOfControl });
  load(api, false);
  let id = 600;
  for (const url of urls) listeners.determining({ id: id++, url, filename: "f.zip" }, () => {});
  await settle();
  const sent = natives(calls);
  assert.equal(sent.length, urls.length, "every download handed over");
  return Object.fromEntries(sent.map((m) => [m.url, m.proxy || (m.proxyPac ? `PAC ${m.proxyPac}` : null)]));
}
{
  // A VPN extension's fixed SOCKS5 proxy: remote DNS (socks5h), as Chromium does.
  const proxy = { mode: "fixed_servers", rules: { singleProxy: { scheme: "socks5", host: "vpn.example", port: 1080 }, bypassList: ["<local>"] } };
  const { api, calls, listeners } = fakeApi({ firefox: false, proxy, proxyPerm: "required", proxyOn: true });
  load(api, false);
  listeners.determining({ id: 31, url: "https://files.example/p.zip", filename: "p.zip" }, () => {});
  await settle();
  const m = natives(calls)[0];
  assert.equal(m.proxy, "socks5h://vpn.example:1080");
  assert.equal(m.proxyLogin, undefined);
  assert.ok(!calls.some((c) => c[0] === "contains-proxy" || c[0] === "request"), "no permission call: Chrome's is required");
  ok("Chrome, switched on: the extension's SOCKS5 proxy goes with the download");
}
{
  // One server per scheme: http and https each their own, the fallback for the one not given;
  // a scheme and a port left out are Chromium's defaults (http; 80, 443, 1080).
  const per = { mode: "fixed_servers", rules: { proxyForHttp: { scheme: "http", host: "h.example", port: 3128 }, proxyForHttps: { scheme: "https", host: "s.example" } } };
  assert.deepEqual(await chromeProxy(per, ["http://x/a.zip", "https://x/b.zip"]), { "http://x/a.zip": "http://h.example:3128", "https://x/b.zip": "https://s.example:443" });
  const fallback = { mode: "fixed_servers", rules: { proxyForHttp: { host: "h.example" }, fallbackProxy: { scheme: "socks4", host: "f.example" } } };
  assert.deepEqual(await chromeProxy(fallback, ["http://x/c.zip", "https://x/d.zip"]), { "http://x/c.zip": "http://h.example:80", "https://x/d.zip": "socks4://f.example:1080" });
  const onlyHttp = { mode: "fixed_servers", rules: { proxyForHttp: { scheme: "http", host: "h.example", port: 8080 } } };
  assert.deepEqual(await chromeProxy(onlyHttp, ["http://x/e.zip", "https://x/f.zip"]), { "http://x/e.zip": "http://h.example:8080", "https://x/f.zip": null });
  const socks = { mode: "fixed_servers", rules: { singleProxy: { scheme: "socks5", host: "10.8.0.1" } } };
  assert.deepEqual(await chromeProxy(socks, ["https://x/g.zip"]), { "https://x/g.zip": "socks5h://10.8.0.1:1080" });
  const quic = { mode: "fixed_servers", rules: { singleProxy: { scheme: "quic", host: "q.example", port: 443 } } };
  assert.deepEqual(await chromeProxy(quic, ["https://x/h.zip"]), { "https://x/h.zip": null }, "a QUIC proxy, which the app can't use: nothing");
  ok("Chrome: a fixed server for each scheme, the fallback, Chromium's default ports");
}
{
  // The bypass list, read as Chromium reads it: those addresses go without the proxy.
  const P = "http://p.example:8080";
  const rules = (bypassList) => ({ mode: "fixed_servers", rules: { singleProxy: { scheme: "http", host: "p.example", port: 8080 }, bypassList } });
  const list = ["*.intranet.example", ".corp.example", "<local>", "10.0.0.0/8", "files.example:8080", "https://secure.example", "*mirror.example"];
  const urls = [
    "https://files.intranet.example/a.zip", // *.intranet.example
    "https://intranet.example/b.zip", // not *.intranet.example's
    "https://a.corp.example/c.zip", // .corp.example is *.corp.example
    "https://corp.example/d.zip", // not .corp.example's
    "http://nas/e.zip", // <local>: no dot
    "http://10.1.2.3/f.zip", // 10.0.0.0/8
    "http://11.1.2.3/g.zip", // not in it
    "http://files.example:8080/h.zip", // its port
    "http://files.example/i.zip", // another port
    "https://secure.example/j.zip", // its scheme
    "http://secure.example/k.zip", // another scheme
    "https://dl.mirror.example/l.zip", // *mirror.example
    "https://other.example/m.zip",
  ];
  const got = await chromeProxy(rules(list), urls);
  assert.deepEqual(
    urls.map((u) => got[u]),
    [null, P, null, P, null, null, P, null, P, null, P, null, P],
  );
  // Chromium never sends loopback to a proxy, unless the list has "<-loopback>".
  const local = ["http://localhost:8000/n.zip", "http://127.0.0.1/o.zip", "http://[::1]/p.zip", "http://app.localhost/q.zip"];
  const plain = await chromeProxy(rules([]), [...local, "http://[fe80::1]/r.zip", "https://feature.example/s.zip", "https://127.example/t.zip"]);
  assert.deepEqual(local.map((u) => plain[u]), [null, null, null, null], "loopback: direct");
  assert.equal(plain["http://[fe80::1]/r.zip"], null, "link-local: direct");
  assert.deepEqual([plain["https://feature.example/s.zip"], plain["https://127.example/t.zip"]], [P, P], "names that only look local");
  const forced = await chromeProxy(rules(["<-loopback>"]), local);
  assert.deepEqual(local.map((u) => forced[u]), [P, P, P, P], "<-loopback>: through the proxy");
  ok("Chrome: the bypass list (patterns, ranges, ports, schemes, <local>, loopback and <-loopback>)");
}
{
  // A proxy that asked for a login (the VPN extension answers it): flagged for the app.
  const proxy = { mode: "fixed_servers", rules: { proxyForHttps: { scheme: "https", host: "gw.vpn.example" } } };
  const { api, calls, listeners } = fakeApi({ firefox: false, proxy, proxyPerm: "required", proxyOn: true });
  load(api, false);
  await settle();
  listeners.authRequired({ isProxy: true, challenger: { host: "gw.vpn.example", port: 443 } });
  listeners.determining({ id: 33, url: "https://x/q.zip", filename: "q.zip" }, () => {});
  await settle();
  const m = natives(calls)[0];
  assert.deepEqual([m.proxy, m.proxyLogin], ["https://gw.vpn.example:443", true]);
  ok("Chrome: a proxy that asks for a login is flagged");
}
{
  // A PAC script: inline (its data) or by its address (fetched without cookies); one that can't
  // be fetched, or isn't a PAC script, sends nothing.
  const data = 'function FindProxyForURL(u, h) { return "PROXY p:3128"; }';
  assert.deepEqual(await chromeProxy({ mode: "pac_script", pacScript: { data } }, ["https://x/r.zip"]), { "https://x/r.zip": `PAC ${data}` });
  served = { "http://wpad.example/vpn.pac": { body: data }, "http://wpad.example/page.html": { body: "<html>" } };
  const before = fetched.length;
  assert.deepEqual(await chromeProxy({ mode: "pac_script", pacScript: { url: "http://wpad.example/vpn.pac", mandatory: false } }, ["https://x/s.zip"]), { "https://x/s.zip": `PAC ${data}` });
  assert.deepEqual(fetched.slice(before).filter(([u]) => u.includes("wpad")), [["http://wpad.example/vpn.pac", "omit"]]);
  assert.deepEqual(await chromeProxy({ mode: "pac_script", pacScript: { url: "http://wpad.example/gone.pac" } }, ["https://x/t.zip"]), { "https://x/t.zip": null });
  assert.deepEqual(await chromeProxy({ mode: "pac_script", pacScript: { url: "http://wpad.example/page.html" } }, ["https://x/u.zip"]), { "https://x/u.zip": null });
  served = {};
  ok("Chrome: a PAC script, inline or by its address");
}
{
  // Direct, the system's, auto-detect: nothing (the app goes by its own Options). A policy's or
  // the command line's proxy (not_controllable) is the browser's too.
  for (const mode of ["direct", "system", "auto_detect"]) {
    assert.deepEqual(await chromeProxy({ mode }, ["https://x/v.zip"]), { "https://x/v.zip": null }, mode);
  }
  const policy = { mode: "fixed_servers", rules: { singleProxy: { scheme: "http", host: "corp-proxy", port: 8080 } } };
  assert.deepEqual(await chromeProxy(policy, ["https://x/w.zip"], { levelOfControl: "not_controllable" }), { "https://x/w.zip": "http://corp-proxy:8080" });
  ok("Chrome: direct, system and auto-detect send nothing; a policy's proxy goes");
}
{
  // As installed (the switch off): nothing read or sent, a proxy login seen included; the popup
  // switches it on (storage), then off: it follows at once. No permission call, nothing in the
  // console.
  const before = complaints.length;
  const proxy = { mode: "fixed_servers", rules: { singleProxy: { scheme: "http", host: "10.0.0.9", port: 3128 } } };
  const { api, calls, listeners, store } = fakeApi({ firefox: false, proxy, proxyPerm: "required" });
  let read = 0;
  api.proxy.settings.get = async () => (read++, { value: proxy, levelOfControl: "controlled_by_other_extensions" });
  load(api, false);
  await settle();
  listeners.authRequired({ isProxy: true, challenger: { host: "10.0.0.9", port: 3128 } });
  listeners.determining({ id: 42, url: "https://x/off.zip", filename: "off.zip" }, () => {});
  await settle();
  let m = natives(calls)[0];
  assert.deepEqual([m.proxy, m.proxyPac, m.proxyLogin], [undefined, undefined, undefined]);
  assert.equal(read, 0, "the browser's proxy settings never read while off");
  await api.storage.local.set({ proxyOn: true });
  await settle();
  listeners.determining({ id: 43, url: "https://x/on.zip", filename: "on.zip" }, () => {});
  await settle();
  m = natives(calls)[1];
  assert.deepEqual([m.proxy, m.proxyLogin], ["http://10.0.0.9:3128", undefined], "on: the proxy goes; the login seen while off was not kept");
  listeners.authRequired({ isProxy: true, challenger: { host: "10.0.0.9", port: 3128 } });
  await api.storage.local.set({ proxyOn: false });
  await settle();
  assert.equal(store.proxyOn, false);
  listeners.determining({ id: 44, url: "https://x/off2.zip", filename: "off2.zip" }, () => {});
  await settle();
  m = natives(calls)[2];
  assert.deepEqual([m.proxy, m.proxyPac, m.proxyLogin], [undefined, undefined, undefined], "off again: nothing");
  await api.storage.local.set({ proxyOn: true });
  listeners.determining({ id: 45, url: "https://x/on2.zip", filename: "on2.zip" }, () => {});
  await settle();
  m = natives(calls)[3];
  assert.deepEqual([m.proxy, m.proxyLogin], ["http://10.0.0.9:3128", undefined], "on again: the login seen before was forgotten when off");
  assert.equal(read, 2, "read only while on");
  assert.ok(!calls.some((c) => c[0] === "contains-proxy" || c[0] === "request" || c[0] === "remove"), "no permission call");
  assert.equal(complaints.length, before, `the console: ${JSON.stringify(complaints.slice(before))}`);
  ok("Chrome: off as installed (nothing read or sent), on and off from the popup's switch, nothing in the console");
}
{
  // Firefox, switched on (the optional permission granted): the proxy its own request for the
  // file took (proxy.onRequest extensions too).
  const { api, calls, listeners } = fakeApi({ firefox: true, proxyGranted: true });
  load(api, true);
  await settle();
  listeners.responseStarted({ url: "https://x/s.zip", proxyInfo: { type: "socks", host: "10.8.0.1", port: 1080, proxyDNS: true, username: "u" } });
  listeners.created({ id: 35, url: "https://x/s.zip", filename: "C:\\dl\\s.zip" });
  await settle();
  const m = natives(calls)[0];
  assert.deepEqual([m.proxy, m.proxyLogin], ["socks5h://10.8.0.1:1080", true]);
  ok("Firefox: the request's own proxy goes, its login flagged");
}
{
  // Firefox, not switched on (as installed, or the request refused): as before #42, nothing read
  // and nothing sent, the browser's own proxy settings included; no complaint in the console.
  const before = complaints.length;
  const settings = { proxyType: "manual", http: "10.0.0.9:3128", httpProxyAll: true };
  const { api, calls, listeners } = fakeApi({ firefox: true, proxy: settings, proxyAnswer: false });
  let read = 0;
  api.proxy.settings.get = async () => (read++, { value: settings });
  load(api, true);
  await settle();
  listeners.responseStarted({ url: "https://x/u.zip", proxyInfo: { type: "http", host: "10.0.0.9", port: 3128 } });
  listeners.authRequired({ isProxy: true, challenger: { host: "10.0.0.9", port: 3128 } });
  listeners.created({ id: 37, url: "https://x/u.zip", filename: "C:\\dl\\u.zip" });
  await settle();
  const m = natives(calls)[0];
  assert.deepEqual([m.proxy, m.proxyPac, m.proxyLogin], [undefined, undefined, undefined]);
  assert.equal(read, 0, "the browser's proxy settings never read");
  // Refused: still nothing.
  assert.equal(await api.permissions.request({ permissions: ["proxy"] }), false);
  listeners.created({ id: 38, url: "https://x/u.zip", filename: "C:\\dl\\u2.zip" });
  await settle();
  assert.equal(natives(calls)[1].proxy, undefined);
  assert.equal(complaints.length, before, `the console: ${JSON.stringify(complaints.slice(before))}`);
  ok("Firefox, not switched on or refused: no proxy read or sent, nothing in the console");
}
{
  // Firefox: switched on (granted while it runs), then off (removed): it follows at once, and
  // what it saw while on is forgotten.
  const { api, calls, listeners } = fakeApi({ firefox: true });
  load(api, true);
  await settle();
  assert.equal(await api.permissions.request({ permissions: ["proxy"] }), true);
  await settle();
  listeners.responseStarted({ url: "https://x/v.zip", proxyInfo: { type: "http", host: "10.0.0.9", port: 3128 } });
  listeners.created({ id: 39, url: "https://x/v.zip", filename: "C:\\dl\\v.zip" });
  await settle();
  assert.equal(natives(calls)[0].proxy, "http://10.0.0.9:3128", "granted: the request's proxy goes");
  listeners.responseStarted({ url: "https://x/w.zip", proxyInfo: { type: "http", host: "10.0.0.9", port: 3128 } });
  await api.permissions.remove({ permissions: ["proxy"] });
  await settle();
  listeners.created({ id: 40, url: "https://x/w.zip", filename: "C:\\dl\\w.zip" });
  await settle();
  assert.equal(natives(calls)[1].proxy, undefined, "removed: nothing, not even what it saw before");
  ok("Firefox: switched on, then off: the proxy goes only while on");
}
{
  // A Chromium manifest without the "proxy" permission (0.2.4's, the API absent), even with the
  // switch's setting there: as before #42, and the extension never asks about the permission;
  // nothing in the console.
  const before = complaints.length;
  const { api, calls, listeners } = fakeApi({ firefox: false, proxyOn: true });
  load(api, false);
  listeners.authRequired && listeners.authRequired({ isProxy: true, challenger: { host: "p", port: 1 } });
  listeners.determining({ id: 41, url: "https://x/y.zip", filename: "y.zip" }, () => {});
  await settle();
  const m = natives(calls)[0];
  assert.deepEqual([m.proxy, m.proxyPac, m.proxyLogin], [undefined, undefined, undefined]);
  assert.ok(!calls.some((c) => c[0] === "contains-proxy" || c[0] === "request"), "no permission call");
  assert.equal(listeners.authRequired, undefined, "no proxy-login listener");
  assert.equal(complaints.length, before, `the console: ${JSON.stringify(complaints.slice(before))}`);
  ok("Chromium without the proxy permission: no reading, no permission call, nothing in the console");
}
{
  // No proxy in use (switched on): nothing extra.
  const { api, calls, listeners } = fakeApi({ firefox: false, proxyPerm: "required", proxyOn: true });
  load(api, false);
  listeners.determining({ id: 36, url: "https://x/t.zip", filename: "t.zip" }, () => {});
  await settle();
  const m = natives(calls)[0];
  assert.deepEqual([m.proxy, m.proxyPac, m.proxyLogin], [undefined, undefined, undefined]);
  ok("no proxy: nothing extra goes");
}

// ---- #208: why a download stayed with the browser, and older apps --------------------------

const popupState = (listeners) =>
  new Promise((r) => listeners.message({ type: "state" }, { id: "ours" }, (v) => r(JSON.parse(JSON.stringify(v)))));

// The host refuses by Options (its rules changed since): the rule it names is kept for the popup
// (the host logged it; no notice); a download taken later clears it.
{
  const { api, calls, listeners, store } = fakeApi({ firefox: false, reply: { ok: false, why: "options", declined: "browser", error: "left to the browser by Options (Browser)" } });
  load(api, false);
  let kept = false;
  listeners.determining({ id: 60, url: "https://x/a.zip", filename: "a.zip" }, () => (kept = true));
  await settle();
  assert.ok(kept);
  assert.deepEqual(notices(calls), []);
  const s = await popupState(listeners);
  assert.deepEqual([s.declined.why, s.declined.name, s.declined.site, s.connected], ["browser", "a.zip", "x", true]);
  ok("#208: the host's refusal is kept for the popup, by its rule");
}
{
  const { api, listeners, store } = fakeApi({ firefox: false });
  load(api, false);
  store.declined = { why: "file-type", name: "p.png", site: "x", at: 1 };
  listeners.determining({ id: 61, url: "https://x/b.zip", filename: "b.zip" }, () => {});
  await settle();
  assert.equal(store.declined, undefined, "a download taken clears it");
  assert.equal((await popupState(listeners)).declined, null);
  ok("#208: a download taken clears the last refusal");
}

// An app before #208 (0.2.4, 0.3.0): its rules say only the types (0.2.4) or no reason for
// `capture` (0.3.0), its refusal only in the error text, and it takes a notice for an address it
// can't download. Downloads go as before, the popup still names the rule, the status stays.
{
  const old024 = { ok: true, types: "ZIP EXE" };
  const notice024 = { ok: false, error: "not an http(s) or ftp(s) URL" };
  const { api, calls, listeners } = fakeApi({ firefox: false, rulesReply: old024, noticeReply: notice024 });
  load(api, false);
  listeners.determining({ id: 62, url: "https://x/a.zip", filename: "a.zip" }, () => {});
  await settle();
  assert.equal(natives(calls).length, 1, "a listed type is offered");
  listeners.determining({ id: 63, url: "https://x/p.png", filename: "p.png" }, () => {});
  await settle();
  assert.deepEqual(notices(calls).map((n) => n.why), ["file-type"]);
  const s = await popupState(listeners);
  assert.ok(s.connected && !s.why, `the older host's answer to a notice changes no status: ${JSON.stringify(s)}`);
  assert.equal(s.declined.why, "file-type");
  ok("#208: a 0.2.4 app: downloads as before, a notice it can't read is harmless");
}
{
  const { api, listeners } = fakeApi({ firefox: true, reply: { ok: false, error: "left to the browser by Options (Small)" } });
  load(api, true);
  listeners.created({ id: 64, url: "https://x/c.zip", filename: "C:\\dl\\c.zip" });
  await settle();
  assert.equal((await popupState(listeners)).declined.why, "small");
  const off = fakeApi({ firefox: false, rules: { capture: false } });
  load(off.api, false);
  off.listeners.determining({ id: 65, url: "https://x/d.zip", filename: "d.zip" }, () => {});
  await settle();
  assert.deepEqual(notices(off.calls).map((n) => n.why), ["browser"], "0.3.0: capture off, no reason: the browser's box");
  const integration = fakeApi({ firefox: false, rules: { capture: false, captureOff: "integration-off" } });
  load(integration.api, false);
  integration.listeners.determining({ id: 66, url: "https://x/e.zip", filename: "e.zip" }, () => {});
  await settle();
  assert.deepEqual(natives(integration.calls), []);
  assert.deepEqual(notices(integration.calls).map((n) => n.why), ["integration-off"]);
  ok("#208: an older host's refusal read from its words; capture off by the reason given");
}

// A private window's: neither its name nor its site is kept or sent.
{
  const { api, calls, listeners, store } = fakeApi({ firefox: false });
  load(api, false);
  listeners.determining({ id: 67, url: "https://secret.test/p.png", filename: "p.png", incognito: true }, () => {});
  await settle();
  assert.deepEqual([store.declined.why, store.declined.name, store.declined.site], ["file-type", "", ""]);
  const sent = calls.find((c) => c[0] === "native" && c[2].declined)[2];
  assert.ok(sent.private && !JSON.stringify(sent).includes("secret"));
  ok("#208: a private window's refusal names nothing");
}

// A tracker can encode the extension and supply a different attachment name.
{
  for (const firefox of [false, true]) {
    const { api, calls, listeners } = fakeApi({ firefox, types: "ZIP", rules: { torrents: false } });
    load(api, firefox);
    for (const [id, path] of ["file%2Etorrent", "file.tor%72ent", "file%252Etorrent", "a.zip?name=x.torrent"].entries()) {
      const item = { id: id + 80, url: "https://tracker.test/" + path, filename: "bundle.zip" };
      if (firefox) listeners.created(item);
      else listeners.determining(item, () => {});
      await settle();
    }
    assert.deepEqual(notices(calls).map((n) => n.why), ["torrents", "torrents"]);
    assert.deepEqual(natives(calls).map((m) => m.url), ["https://tracker.test/file%252Etorrent", "https://tracker.test/a.zip?name=x.torrent"]);
  }
  ok("#1058: decode the torrent path once and leave the request URL alone");
}

// #1058: the app's Torrent settings leave torrents to the browser (its own torrent client): a
// .torrent (a tracker's download.php named by Content-Disposition, or a .torrent address) stays
// with the browser and says why; other types go as before. On, or a host before it: taken.
for (const firefox of [false, true]) {
  const fire = (listeners, id, url, filename, mime) =>
    firefox ? listeners.created({ id, url, filename: `C:\\dl\\${filename}`, mime }) : listeners.determining({ id, url, filename, mime }, () => {});
  const types = "ZIP TORRENT";
  {
    const { api, calls, listeners } = fakeApi({ firefox, types, rules: { torrents: false } });
    load(api, firefox);
    fire(listeners, 70, "https://tracker.test/download.php?id=42", "Show.S01.torrent", "application/x-bittorrent");
    await settle();
    fire(listeners, 71, "https://tracker.test/dl/set.torrent", "set.torrent", "");
    await settle();
    assert.deepEqual(natives(calls).filter((m) => m.url), [], "no torrent offered");
    assert.deepEqual(notices(calls).map((n) => n.why), ["torrents", "torrents"]);
    assert.equal((await popupState(listeners)).declined.why, "torrents");
    fire(listeners, 72, "https://tracker.test/a.zip", "a.zip", "application/zip");
    await settle();
    assert.deepEqual(natives(calls).filter((m) => m.url).map((m) => m.filename), ["a.zip"], "other types as before");
  }
  for (const rules of [{ torrents: true }, {}]) {
    const { api, calls, listeners } = fakeApi({ firefox, types, rules });
    load(api, firefox);
    fire(listeners, 73, "https://tracker.test/download.php?id=42", "Show.S01.torrent", "application/x-bittorrent");
    await settle();
    assert.deepEqual(natives(calls).filter((m) => m.url).map((m) => m.filename), ["Show.S01.torrent"], JSON.stringify(rules));
    assert.deepEqual(notices(calls), []);
  }
}
{
  // Safari's page.js holds no .torrent link then (its stored rules say so).
  const page = readText("../../extension/page.js");
  assert.ok(/noTorrents = Boolean\(rules && rules\.torrents === false\)/.test(page) && page.includes("!(noTorrents && /^torrent$/i.test(type))"));
}
ok("#1058: a torrent stays with the browser while the app's Torrent settings leave torrents alone");

// The codes agree end to end: the app's (mdm_ipc::capture::Declined::code), the extension's own
// ("site-access"), and a popup text for each.
{
  const rust = readText("../../crates/ipc/src/capture.rs");
  const body = /pub fn code\(self\)[\s\S]*?\n    \}\n/.exec(rust)[0];
  const codes = [...body.matchAll(/=> "([a-z-]+)"/g)].map((m) => m[1]);
  assert.deepEqual(codes, ["integration-off", "browser", "file-type", "site", "address", "small", "torrents"]);
  const en = JSON.parse(readText("../../extension/_locales/en/messages.json"));
  for (const c of [...codes, "site-access"]) assert.ok(en[`declined_${c.replace(/-/g, "_")}`], `a popup text for ${c}`);
  assert.ok(en.popup_declined && en.popup_declined_unnamed);
  const bg = code;
  for (const name of ["IntegrationOff", "Browser", "FileType", "Site", "Address", "Small"]) assert.ok(bg.includes(`${name}: "`), `older hosts' ${name}`);
  ok("#208: refusal codes, the app's and the popup's, agree");
}

// #208: Firefox (and Waterfox, which always asks first) creates a download only after its "What
// should … do with this file?" dialog, having downloaded the whole file behind it. The answer to
// the page load is caught before that instead: offered with its name (Content-Disposition), size,
// type and the page that linked it, then cancelled (no dialog, no browser download); the
// download it would still become is left alone, never asked twice.
const answer = (url, headers, more = {}) => ({
  requestId: "r1",
  url,
  method: "GET",
  type: "main_frame",
  tabId: 3,
  statusCode: 200,
  responseHeaders: Object.entries(headers).map(([name, value]) => ({ name, value })),
  ...more,
});
// The listener's answer, as a plain object (it is made in the sandbox).
const held = async (listeners, d) => JSON.parse(JSON.stringify(await listeners.headersReceived(d)));
const ask = (listeners) => (m, sender) => new Promise((r) => listeners.message(m, sender, r));
{
  const { api, calls, listeners } = fakeApi({ firefox: true });
  load(api, true);
  await settle();
  listeners.beforeSendHeaders({ requestId: "r1", method: "GET", url: "https://dl.test/get?id=1", requestHeaders: [{ name: "Referer", value: "https://site.test/page" }] });
  const res = await held(listeners, 
    answer(
      "https://dl.test/get?id=1",
      {
        "Content-Type": "application/octet-stream",
        "Content-Disposition": "attachment; filename=\"fallback.zip\"; filename*=UTF-8''r%C3%A9sum%C3%A9%20v2.zip",
        "Content-Length": "4096",
      },
      { cookieStoreId: "firefox-container-3" },
    ),
  );
  assert.deepEqual(res, { cancel: true });
  const m = natives(calls)[0];
  assert.deepEqual(
    [m.url, m.filename, m.size, m.mime, m.referrer, m.cookies],
    ["https://dl.test/get?id=1", "résumé v2.zip", 4096, "application/octet-stream", "https://site.test/page", "sid=1"],
  );
  assert.deepEqual(calls.find((c) => c[0] === "cookies")[1], { url: "https://dl.test/get?id=1", storeId: "firefox-container-3" });
  // Were the browser to create the download all the same: left alone, not asked twice.
  listeners.created({ id: 30, url: "https://dl.test/get?id=1", filename: "C:\\dl\\résumé v2.zip" });
  await settle();
  assert.equal(natives(calls).length, 1);
  assert.deepEqual(steps(calls), []);
  ok("#208 Firefox: a download caught from its answer, before the browser's dialog");
}
{
  const { api, calls, listeners } = fakeApi({ firefox: true, rules: { excludedSites: "files.test" } });
  load(api, true);
  const url = "https://cdn.test/report.zip";
  listeners.beforeRequest({ requestId: "f", method: "GET", url, tabId: 3, originUrl: "https://files.test/list" });
  assert.deepEqual(await held(listeners, answer(url, { "Content-Type": "application/zip" }, { requestId: "f" })), {});
  assert.deepEqual(natives(calls), []);
  ok("#1049 Firefox: a download without a Referer still has its origin page");
}
// #607: the page a download was started from goes whole with it (the app's Refresh download
// address opens it), where the Referer is often the site's address only. Firefox names it for the
// load (originUrl), through its redirects; never the file's own address.
{
  const { api, calls, listeners } = fakeApi({ firefox: true });
  load(api, true);
  await settle();
  const page = "https://site.test/files/report.html?lang=en";
  listeners.beforeRequest({ requestId: "q1", method: "GET", url: "https://site.test/get?id=7", tabId: 3, originUrl: page });
  listeners.beforeRequest({ requestId: "q1", method: "GET", url: "https://cdn.test/r/7.zip", tabId: 3, originUrl: page });
  listeners.beforeRedirect({ url: "https://site.test/get?id=7", redirectUrl: "https://cdn.test/r/7.zip" });
  listeners.beforeSendHeaders({ requestId: "q1", method: "GET", url: "https://cdn.test/r/7.zip", requestHeaders: [{ name: "Referer", value: "https://site.test/" }] });
  await held(listeners, answer("https://cdn.test/r/7.zip", { "Content-Type": "application/zip", "Content-Disposition": "attachment" }, { requestId: "q1" }));
  const m = natives(calls)[0];
  assert.deepEqual([m.url, m.referrer, m.pageUrl], ["https://site.test/get?id=7", "https://site.test/", page]);
  // Typed in the address bar: no page started it, the tab shows none, nothing is said.
  listeners.beforeRequest({ requestId: "q2", method: "GET", url: "https://cdn.test/typed.zip", tabId: 3 });
  await held(listeners, answer("https://cdn.test/typed.zip", { "Content-Type": "application/zip", "Content-Disposition": "attachment" }, { requestId: "q2" }));
  assert.equal(natives(calls)[1].pageUrl, undefined);
  ok("#607 Firefox: the page a download was started from goes with it, whole");
}
// Keep a form through its 303, but a direct visit to the same file is a fresh request.
{
  const { api, calls, listeners } = fakeApi({ firefox: true });
  load(api, true);
  const form = "https://site.test/form";
  const file = "https://site.test/report.zip";
  const headers = { "Content-Type": "application/zip", "Content-Disposition": "attachment" };
  listeners.beforeRequest({ method: "POST", url: form, requestId: "a", requestBody: { formData: { report: ["first"] } } });
  listeners.beforeRedirect({ requestId: "a", url: form, redirectUrl: file, statusCode: 303 });
  for (const requestId of ["a", "b"]) {
    listeners.beforeRequest({ method: "GET", url: file, requestId });
    await held(listeners, answer(file, headers, { requestId }));
  }
  assert.deepEqual(natives(calls).map((m) => [m.url, m.finalUrl, m.post]), [[form, file, "report=first"], [file, "", undefined]]);
  ok("Firefox: a direct download after a form redirect starts at the file itself");
}
// #607 Chromium: the tab the download's load was in still shows the page; a link opened in a tab
// of its own, the tab that opened it; a download no load names (a script's, <a download>), the
// active tab of the window last used, from the same kind of window only.
{
  const page = "https://site.test/list?page=2";
  const tabs = { 4: { id: 4, url: page }, 5: { id: 5, url: "about:blank", openerTabId: 4 } };
  const { api, calls, listeners } = fakeApi({ tabs, activeTab: { id: 6, url: "https://other.test/news", incognito: false } });
  load(api, false);
  await settle();
  listeners.beforeRequest({ requestId: "c1", method: "GET", url: "https://cdn.test/a.zip", tabId: 4, initiator: "https://site.test" });
  listeners.determining({ id: 41, url: "https://cdn.test/a.zip", referrer: "https://site.test/", filename: "a.zip" }, () => {});
  await settle();
  listeners.beforeRequest({ requestId: "c2", method: "GET", url: "https://cdn.test/b.zip", tabId: 5 });
  listeners.determining({ id: 42, url: "https://cdn.test/b.zip", filename: "b.zip" }, () => {});
  await settle();
  listeners.determining({ id: 43, url: "https://cdn.test/c.zip", filename: "c.zip" }, () => {});
  await settle();
  listeners.determining({ id: 44, url: "https://cdn.test/d.zip", filename: "d.zip", incognito: true }, () => {});
  await settle();
  const sent = natives(calls).map((m) => [m.url, m.pageUrl]);
  assert.deepEqual(sent, [
    ["https://cdn.test/a.zip", page],
    ["https://cdn.test/b.zip", page],
    ["https://cdn.test/c.zip", "https://other.test/news"],
    ["https://cdn.test/d.zip", undefined],
  ]);
  ok("#607 Chromium: the page is the download's tab, its opener, else the active tab");
}
// A file host's Download button (a premium Rapidgator file): the file page is on the site's
// /file/… address, the download comes from another of its servers, the Referer is the site's
// address only. Chromium: by the time the answer is a download, the tab opened for the button's
// link is closed by the browser (or the tab has gone on to another page): the page is the one
// its tab (or its opener) showed as the load started, never the Referer's bare site.
{
  const page = "https://rapidgator.test/file/0a1b2c/report.zip.html";
  const file = "https://s118.rapidgator.test/download/7f3e-uuid/report.zip";
  const tabs = { 4: { id: 4, url: page }, 5: { id: 5, url: "", openerTabId: 4 }, 6: { id: 6, url: page } };
  const { api, calls, listeners } = fakeApi({ tabs, activeTab: { id: 9, url: "https://other.test/news", incognito: false } });
  load(api, false);
  await settle();
  // Opened in a tab of its own, which the browser closes as the download starts.
  listeners.beforeRequest({ requestId: "r1", method: "GET", url: file, tabId: 5, type: "main_frame", initiator: "https://rapidgator.test" });
  await settle();
  Object.defineProperty(tabs, 5, { get: () => Promise.reject(new Error("No tab with id: 5")) });
  listeners.determining({ id: 51, url: file, referrer: "https://rapidgator.test/", filename: "report.zip" }, () => {});
  await settle();
  // Through a redirect in the same tab, which has moved on by then (the site's home).
  const start = "https://rapidgator.test/download/premium/0a1b2c";
  const file2 = "https://s118.rapidgator.test/download/8a4f-uuid/report2.zip";
  listeners.beforeRequest({ requestId: "r2", method: "GET", url: start, tabId: 6, type: "main_frame", initiator: "https://rapidgator.test" });
  listeners.beforeRequest({ requestId: "r2", method: "GET", url: file2, tabId: 6, type: "main_frame", initiator: "https://rapidgator.test" });
  await settle();
  tabs[6] = { id: 6, url: "https://rapidgator.test/" };
  listeners.determining({ id: 52, url: start, finalUrl: file2, referrer: "https://rapidgator.test/", filename: "report2.zip" }, () => {});
  await settle();
  const sent = natives(calls).map((m) => [m.finalUrl || m.url, m.referrer, m.pageUrl]);
  assert.deepEqual(sent, [
    [file, "https://rapidgator.test/", page],
    [file2, "https://rapidgator.test/", page],
  ]);
  ok("#607 Chromium: a file host's button, its tab closed or moved on: the file page, not the site");
}
// Firefox: the same button's load names its page (originUrl), the one in a tab of its own too.
{
  const page = "https://rapidgator.test/file/0a1b2c/report.zip.html";
  const file = "https://s118.rapidgator.test/download/7f3e-uuid/report.zip";
  const { api, calls, listeners } = fakeApi({ firefox: true, activeTab: { id: 9, url: "https://other.test/news", incognito: false } });
  load(api, true);
  await settle();
  listeners.beforeRequest({ requestId: "f1", method: "GET", url: file, tabId: 5, type: "main_frame", originUrl: page });
  listeners.beforeSendHeaders({ requestId: "f1", method: "GET", url: file, requestHeaders: [{ name: "Referer", value: "https://rapidgator.test/" }] });
  await held(listeners, answer(file, { "Content-Type": "application/octet-stream", "Content-Disposition": "attachment; filename=report.zip" }, { requestId: "f1", tabId: 5 }));
  const m = natives(calls)[0];
  assert.deepEqual([m.url, m.referrer, m.pageUrl], [file, "https://rapidgator.test/", page]);
  ok("#607 Firefox: a file host's button on another of its servers: the file page, not the site");
}
// #447: Firefox hands a header's value over byte for byte, each byte one character. A name sent as
// raw UTF-8 is read as UTF-8; bytes that aren't valid UTF-8 (ISO-8859-1) and a real percent sign stay.
{
  const asBytes = (text) => String.fromCharCode(...new TextEncoder().encode(text));
  for (const [value, want] of [
    [`attachment; filename="${asBytes("تقرير.pdf")}"`, "تقرير.pdf"],
    [`attachment; filename="${asBytes("été à Paris.pdf")}"`, "été à Paris.pdf"],
    [`attachment; filename="${asBytes("日本語.pdf")}"`, "日本語.pdf"],
    ["attachment; filename=\"plain report.pdf\"", "plain report.pdf"],
    // ISO-8859-1 bytes (é alone is not valid UTF-8).
    ["attachment; filename=\"caf\u00e9.pdf\"", "café.pdf"],
    // Percent-encoded UTF-8 in the plain name, as Firefox and the app read it; ASCII too (#1427).
    ["attachment; filename=\"%D8%AA%D9%82%D8%B1%D9%8A%D8%B1.pdf\"", "تقرير.pdf"],
    ["attachment; filename=\"100%25.pdf\"", "100%.pdf"],
    ["attachment; filename=\"50%.pdf\"", "50%.pdf"],
    ["attachment; filename=\"fallback.pdf\"; filename*=ISO-8859-1'fr'caf%E9.pdf", "café.pdf"],
    ["attachment; filename*=ISO-8859-1''%E9%2F100%2525.pdf", "é_100%25.pdf"],
    ["attachment; filename*=X-UNKNOWN''other.pdf; filename=plain.pdf", "plain.pdf"],
    ["attachment; filename*=UTF-8''%FF.pdf; filename=plain.pdf", "plain.pdf"],
    ["attachment; filename=\"notes; filename*=UTF-8''inner.pdf\"", "notes; filename*=UTF-8''inner.pdf"],
    // RFC 8187 keeps winning, ASCII as it comes.
    ["attachment; filename=\"fallback.pdf\"; filename*=UTF-8''%D8%AA%D9%82%D8%B1%D9%8A%D8%B1.pdf", "تقرير.pdf"],
  ]) {
    const { api, calls, listeners } = fakeApi({ firefox: true });
    load(api, true);
    await settle();
    await held(listeners, answer("https://dl.test/get?id=2", { "Content-Type": "application/octet-stream", "Content-Disposition": value }));
    assert.equal(natives(calls)[0].filename, want, value);
  }
  ok("#447 Firefox: a raw UTF-8 file name in a header reaches the app readable, other names as they were");
}
// #1427: a link that only redirects (302) to the file, whose own answer alone names it: the 302 is
// no download, the file's answer is, under its name read as Chrome and Firefox read it (both
// checked on a lab server) and as the app does (naming.rs `decode_plain`): a plain filename's
// percent-encoding decoded, ASCII too, and RFC 2047's encoded words.
{
  for (const [value, want] of [
    ["attachment; filename=\"fallback.bin\"; filename*=UTF-8''My%20Report%20%E2%80%93%20v2.pdf", "My Report – v2.pdf"],
    ["attachment; filename*=UTF-8''My%20Report%20%E2%80%93%20v2.pdf", "My Report – v2.pdf"],
    ["attachment; filename=\"My%20Report.pdf\"", "My Report.pdf"],
    ["attachment; filename=My%20Report%20v3.pdf", "My Report v3.pdf"],
    ["attachment; filename=\"100%25 sure.zip\"", "100% sure.zip"],
    ["attachment; filename=\"50%off sale.zip\"", "50%off sale.zip"],
    ["attachment; filename=\"caf%E9 menu.zip\"", "caf%E9 menu.zip"],
    ["attachment; filename=\"=?UTF-8?B?5oql5ZGKIHY1LnBkZg==?=\"", "报告 v5.pdf"],
    ["attachment; filename=\"=?utf-8?q?My_Report_=E2=80=93_v6.pdf?=\"", "My Report – v6.pdf"],
    ["attachment; filename=\"Report =?UTF-8?B?5oql5ZGK?= v7.pdf\"", "Report 报告 v7.pdf"],
    ["attachment; filename=\"=?UTF-8?Q?My_?= =?UTF-8?Q?Report.pdf?=\"", "My Report.pdf"],
    ["attachment; filename=\"=?ISO-8859-1?Q?caf=E9.zip?=\"", "café.zip"],
    ["attachment; filename*=UTF-8''100%2525%20double.zip", "100%25 double.zip"],
    ["attachment; filename=\"a%2Fb report.pdf\"", "a_b report.pdf"],
    ["attachment; filename*=UTF-8''a%2Fb%5Cc.pdf", "a_b_c.pdf"],
  ]) {
    const { api, calls, listeners } = fakeApi({ firefox: true });
    load(api, true);
    await settle();
    const first = "https://site.test/download/42";
    const file = "https://cdn.test/files/7f3e/x.bin";
    listeners.beforeRequest({ requestId: "c1", method: "GET", url: first, tabId: 3, type: "main_frame" });
    // The 302 itself: no name, no download.
    assert.deepEqual(await held(listeners, answer(first, { Location: file }, { requestId: "c1", statusCode: 302 })), {});
    listeners.beforeRedirect({ requestId: "c1", url: first, redirectUrl: file });
    listeners.beforeRequest({ requestId: "c1", method: "GET", url: file, tabId: 3, type: "main_frame" });
    const res = await held(listeners, answer(file, { "Content-Type": "application/octet-stream", "Content-Disposition": value }, { requestId: "c1" }));
    assert.deepEqual(res, { cancel: true }, value);
    const sent = natives(calls);
    assert.equal(sent.length, 1, value);
    assert.deepEqual([sent[0].url, sent[0].finalUrl, sent[0].filename], [first, file, want], value);
  }
  ok("#1427 Firefox: a link that redirects to its file, named by the file's own answer as browsers read it");
}
// A download taken from its answer (#208) is cancelled, so its response never starts: the proxy a
// VPN add-on chose for it (proxy.onRequest, in the answer's proxyInfo) still goes with it.
{
  const { api, calls, listeners } = fakeApi({ firefox: true, proxyGranted: true });
  load(api, true);
  await settle();
  const res = await held(
    listeners,
    answer("https://dl.test/vpn.zip", { "Content-Type": "application/zip", "Content-Disposition": "attachment" }, { proxyInfo: { type: "socks", host: "10.8.0.1", port: 1080, proxyDNS: true } }),
  );
  assert.deepEqual(res, { cancel: true });
  assert.deepEqual([natives(calls)[0].proxy, natives(calls)[0].proxyLogin], ["socks5h://10.8.0.1:1080", undefined]);
  ok("#208 Firefox: a download taken from its answer keeps its request's proxy (a VPN add-on's)");
}
// Firefox's own proxy settings never cover loopback addresses (allow_hijacking_localhost is off):
// nothing is sent for them, the proxy for anything else.
{
  const settings = { proxyType: "manual", http: "10.0.0.9:3128", httpProxyAll: true, passthrough: "" };
  const { api, calls, listeners } = fakeApi({ firefox: true, proxyGranted: true, proxy: settings });
  api.proxy.settings.get = async () => ({ value: settings });
  load(api, true);
  await settle();
  const urls = ["http://127.0.0.1:8231/a.zip", "http://localhost/b.zip", "http://[::1]/c.zip", "http://127.9.9.9/d.zip", "https://x.test/e.zip"];
  urls.forEach((url, i) => listeners.created({ id: 60 + i, url, filename: `C:\dl\f${i}.zip` }));
  await settle();
  assert.deepEqual(natives(calls).map((m) => m.proxy), [undefined, undefined, undefined, undefined, "http://10.0.0.9:3128"]);
  ok("Firefox: loopback addresses skip its proxy settings' proxy, as Firefox itself does");
}
// A type the app doesn't take: the browser goes on (its dialog shows), MDM's log hears why once,
// and the download after the dialog isn't paused or asked again.
{
  const { api, calls, listeners } = fakeApi({ firefox: true });
  load(api, true);
  await settle();
  const res = await held(listeners, answer("https://dl.test/data.xyz", { "Content-Type": "application/octet-stream", "Content-Disposition": "attachment" }));
  assert.deepEqual(res, {});
  listeners.created({ id: 31, url: "https://dl.test/data.xyz", filename: "C:\\dl\\data.xyz" });
  await settle();
  assert.deepEqual(natives(calls), []);
  assert.deepEqual(notices(calls), [{ why: "file-type", name: "data.xyz", site: "dl.test" }]);
  assert.deepEqual(steps(calls), []);
  ok("#208 Firefox: a type not taken goes on to the browser, said once");
}
// Pages, pictures, feeds, add-ons, redirects, pieces and errors are never held; an inline PDF
// opens when Options don't take the files the browser would open; a type the browser can't show
// is a download even without "attachment".
{
  const { api, calls, listeners } = fakeApi({ firefox: true, rules: { opened: false } });
  load(api, true);
  await settle();
  for (const [url, headers, more] of [
    ["https://x.test/", { "Content-Type": "text/html; charset=utf-8" }],
    ["https://x.test/p.png", { "Content-Type": "image/png" }],
    ["https://x.test/doc.pdf", { "Content-Type": "application/pdf" }],
    ["https://x.test/a.json", { "Content-Type": "application/json" }],
    ["https://x.test/feed", { "Content-Type": "application/rss+xml" }],
    ["https://x.test/addon.xpi", { "Content-Type": "application/x-xpinstall" }],
    ["https://x.test/old.zip", { "Content-Type": "application/zip", Location: "https://x.test/new.zip" }, { statusCode: 302 }],
    ["https://x.test/part.zip", { "Content-Type": "application/zip" }, { statusCode: 206 }],
    ["https://x.test/gone.zip", { "Content-Type": "application/zip" }, { statusCode: 404 }],
    ["https://x.test/untyped", {}],
  ]) {
    assert.deepEqual(await held(listeners, answer(url, headers, more)), {}, url);
  }
  assert.deepEqual(natives(calls), []);
  assert.deepEqual(notices(calls), []);
  assert.deepEqual(await held(listeners, answer("https://x.test/dl/setup.exe", { "Content-Type": "application/x-msdownload", "Content-Length": "10" })), { cancel: true });
  assert.equal(natives(calls)[0].filename, "setup.exe");
  ok("#208 Firefox: pages, pictures, redirects, inline PDFs untouched; an unshowable type taken");
}
// A PDF the browser would show is taken when Options say so; the app saying no lets the browser
// go on.
{
  const taken = fakeApi({ firefox: true });
  load(taken.api, true);
  await settle();
  assert.deepEqual(await held(taken.listeners, answer("https://x.test/doc.pdf", { "Content-Type": "application/pdf" })), { cancel: true });
  const refused = fakeApi({ firefox: true, reply: { ok: false } });
  load(refused.api, true);
  await settle();
  assert.deepEqual(await held(refused.listeners, answer("https://x.test/a.zip", { "Content-Type": "application/zip" })), {});
  assert.equal(natives(refused.calls).length, 1);
  ok("#208 Firefox: a PDF taken when Options say so; the app's no lets the browser go on");
}
{
  for (const opened of [true, false]) {
    const { api, listeners } = fakeApi({ firefox: true, types: "*", rules: { opened } });
    load(api, true);
    await settle();
    const pdf = answer("https://x.test/report.pdf", { "Content-Type": "application/pdf" });
    assert.deepEqual(await held(listeners, pdf), opened ? { cancel: true } : {});
    assert.deepEqual(await held(listeners, answer("https://x.test/page.html", { "Content-Type": "text/html" })), {});
  }
  ok("Firefox: * takes an inline PDF only when enabled and leaves ordinary pages alone");
}
// #1087: a PDF a page shows in a frame, an <embed> or an <object> (a course's, from a CDN, at a
// signed address) is taken as one the tab goes to is, with the page as its referrer; the page,
// in a tab just opened, stays. One the page's script fetches is never held: its listener isn't
// asked for those.
{
  const { api, calls, listeners } = fakeApi({ firefox: true });
  load(api, true);
  await settle();
  assert.deepEqual([...listeners.headersReceivedSpec[0].types], ["main_frame", "sub_frame", "object"]);
  assert.deepEqual([...listeners.beforeSendHeadersSpec[0].types], ["main_frame", "sub_frame", "object"]);
  const pdf = { "Content-Type": "application/pdf", "Content-Length": "448712" };
  const signed = "https://d1.cloudfront.test/pro/course/content/01M5.pdf?Expires=1893456000&Signature=a~b__&Key-Pair-Id=K2";
  listeners.tabCreated({ id: 14 });
  for (const [i, type] of ["sub_frame", "object"].entries()) {
    const requestId = `f${i}`;
    listeners.beforeSendHeaders({ requestId, method: "GET", url: signed, type, requestHeaders: [{ name: "Referer", value: "https://course.test/lesson/7" }] });
    const res = await held(listeners, answer(signed, pdf, { requestId, type, tabId: 14, frameId: 5 }));
    assert.deepEqual(res, { cancel: true }, type);
    const m = natives(calls)[i];
    assert.deepEqual([m.url, m.filename, m.size, m.referrer], [signed, "01M5.pdf", 448712, "https://course.test/lesson/7"], type);
  }
  await settle();
  assert.ok(!calls.some((c) => c[0] === "closeTab"), "the page's tab stays");
  ok("#1087 Firefox: a PDF in a frame, an <embed> or an <object> taken, its page stays");
}
// Alt held, Options' excluded sites, a file under the minimum size, a form that can't be posted
// again, paused: the browser keeps it, nothing asked.
{
  const { api, calls, listeners } = fakeApi({ firefox: true, rules: { excludedSites: "*.skip.test", minKb: 100 } });
  load(api, true);
  await settle();
  const send = ask(listeners);
  const zip = { "Content-Type": "application/zip" };
  await send({ type: "bypass", url: "https://x.test/alt.zip" }, { id: "ours", url: "https://x.test/", tab: { url: "https://x.test/" } });
  assert.deepEqual(await held(listeners, answer("https://x.test/alt.zip", zip)), {});
  assert.deepEqual(await held(listeners, answer("https://dl.skip.test/a.zip", zip)), {});
  assert.deepEqual(await held(listeners, answer("https://x.test/small.zip", { ...zip, "Content-Length": "2048" })), {});
  listeners.beforeRequest({ method: "POST", url: "https://x.test/upload", requestId: "p1", requestBody: { raw: [{ file: "C:\\f" }] } });
  const upload = answer("https://x.test/upload", { ...zip, "Content-Disposition": "attachment; filename=r.zip" }, { method: "POST", requestId: "p1" });
  assert.deepEqual(await held(listeners, upload), {});
  assert.deepEqual(natives(calls), []);
  await send({ type: "pause", paused: true }, { id: "ours", url: "chrome-extension://ours/popup.html" });
  assert.deepEqual(await held(listeners, answer("https://x.test/paused.zip", zip)), {});
  assert.deepEqual(natives(calls), []);
  ok("#208 Firefox: Alt, excluded sites, small files, file uploads and pause stay the browser's");
}
// Firefox: identity leaves the size known. A real coding anywhere in the list means the
// Content-Length is the size on the wire, so it can't decide Options' minimum.
{
  const { api, calls, listeners } = fakeApi({ firefox: true, rules: { minKb: 100 } });
  load(api, true);
  await settle();
  const zip = (name, size, encoding) => answer(`https://dl.test/${name}.zip`, {
    "Content-Type": "application/zip",
    "Content-Length": String(size),
    "Content-Encoding": encoding,
  });
  assert.deepEqual(await held(listeners, zip("small", 2048, "identity")), {});
  assert.deepEqual(natives(calls), []);
  assert.deepEqual(await held(listeners, zip("limit", 102400, "Identity, identity")), { cancel: true });
  assert.equal(natives(calls)[0].size, 102400);
  const coded = zip("coded", 2048, "identity");
  coded.responseHeaders.push({ name: "content-encoding", value: "gzip" });
  assert.deepEqual(await held(listeners, coded), { cancel: true });
  assert.deepEqual(await held(listeners, zip("mixed", 2048, "identity, br")), { cancel: true });
  assert.deepEqual(natives(calls).map((m) => m.size), [102400, undefined, undefined]);
  ok("#208 Firefox: identity keeps the file size for Options' minimum and the handoff");
}
// #2741: "Pause on this site", the popup's switch. Its downloads (from the site, a subdomain, or
// a page of it on another host) stay with the browser at once; other sites' don't. It lasts the
// browser's session (storage.session: kept while the browser stops and starts the script, gone
// with the browser), shows "II" on the site's tabs only, and another click takes it back.
{
  const popup = { id: "ours", url: "chrome-extension://ours/popup.html" };
  // Answers as plain objects (they are made in the sandbox).
  const askPlain = (listeners) => async (m, sender) => JSON.parse(JSON.stringify(await ask(listeners)(m, sender)));
  const session = {};
  const allTabs = [
    { id: 21, url: "https://files.test/list" },
    { id: 22, url: "https://www.files.test/other" },
    { id: 23, url: "https://elsewhere.test/" },
  ];
  const chrome = fakeApi({ firefox: false, session, allTabs, types: "PDF ZIP" });
  load(chrome.api, false);
  await settle();
  const send = askPlain(chrome.listeners);
  assert.deepEqual(await send({ type: "site-paused", host: "files.test" }, popup), { paused: false, site: "" });
  assert.deepEqual(await send({ type: "pause-site", host: "files.test", paused: true }, popup), { ok: true });
  assert.deepEqual(session.pausedSites, ["files.test"], "kept for the session only");
  assert.deepEqual(await send({ type: "site-paused", host: "www.files.test" }, popup), { paused: true, site: "files.test" });
  const tabBadges = (calls) => calls.filter((c) => c[0] === "tab-badge").map((c) => [c[1], c[2]]);
  assert.deepEqual(tabBadges(chrome.calls), [[21, "II"], [22, "II"]], "its tabs say II, the others nothing of their own");
  assert.ok(chrome.calls.some((c) => c[0] === "tab-title" && c[1] === 21 && /Paused on this site/.test(c[2])));
  // A file the browser would open isn't made a download on the paused site.
  const rule = chrome.calls.filter((c) => c[0] === "dnr").pop()[1].addRules[0];
  assert.ok(rule.condition.excludedRequestDomains.includes("files.test"));
  assert.ok(rule.condition.excludedInitiatorDomains.includes("files.test"));
  // Downloads: the site's own, a subdomain's, and a CDN's started from its page stay the browser's.
  let suggested = 0;
  const dl = (id, url, referrer = "") => chrome.listeners.determining({ id, url, filename: url.split("/").pop(), referrer }, () => suggested++);
  dl(31, "https://files.test/a.zip");
  dl(32, "https://dl.files.test/b.zip");
  dl(33, "https://cdn.test/c.zip", "https://www.files.test/page");
  await settle();
  assert.equal(suggested, 3);
  assert.deepEqual(natives(chrome.calls), [], "nothing offered to MDM");
  dl(34, "https://elsewhere.test/d.zip", "https://elsewhere.test/");
  await settle();
  assert.deepEqual(natives(chrome.calls).map((m) => m.url), ["https://elsewhere.test/d.zip"], "another site's still taken");
  // A page of the site navigated: the browser dropped the tab's values; given again.
  chrome.listeners.tabUpdated(21, { status: "complete" }, { id: 21, url: "https://files.test/next" });
  chrome.listeners.tabUpdated(23, { url: "https://elsewhere.test/2" }, { id: 23, url: "https://elsewhere.test/2" });
  await settle();
  assert.deepEqual(tabBadges(chrome.calls).slice(2), [[21, "II"]]);
  // The browser stopped the script and started it again: still paused, from the session.
  const again = fakeApi({ firefox: false, session, allTabs });
  load(again.api, false);
  await settle();
  again.listeners.determining({ id: 35, url: "https://files.test/e.zip", filename: "e.zip" }, () => {});
  await settle();
  assert.deepEqual(natives(again.calls), [], "still paused after the script's restart");
  // Another click: taken again at once, and the tabs show what the button shows everywhere.
  const send2 = askPlain(again.listeners);
  assert.deepEqual(await send2({ type: "pause-site", host: "www.files.test", paused: false }, popup), { ok: true });
  assert.deepEqual(session.pausedSites, []);
  // (Its tabs, known from the session, kept "II" meanwhile; now the button's values again.)
  const last = new Map(tabBadges(again.calls));
  assert.deepEqual([...last.keys()].sort(), [21, 22], "only the site's tabs have values of their own");
  assert.ok([...last.values()].every((text) => text !== "II"), "the site's tabs given the button's values again");
  again.listeners.determining({ id: 36, url: "https://files.test/f.zip", filename: "f.zip" }, () => {});
  await settle();
  assert.deepEqual(natives(again.calls).map((m) => m.url), ["https://files.test/f.zip"]);
  // The browser closed: a new session holds nothing, so nothing is paused.
  const fresh = fakeApi({ firefox: false, session: {}, allTabs });
  load(fresh.api, false);
  await settle();
  assert.deepEqual(await askPlain(fresh.listeners)({ type: "site-paused", host: "files.test" }, popup), { paused: false, site: "" });
  // A page's script can't pause a site.
  const page = { id: "ours", url: "https://files.test/", tab: { id: 21, url: "https://files.test/" } };
  await askPlain(fresh.listeners)({ type: "pause-site", host: "files.test", paused: true }, page);
  assert.deepEqual(await askPlain(fresh.listeners)({ type: "site-paused", host: "files.test" }, popup), { paused: false, site: "" });
  // Firefox: the answer to a page load, and a magnet link clicked on the paused site, too.
  const ff = fakeApi({ firefox: true, session: {} });
  load(ff.api, true);
  await settle();
  const sendFf = askPlain(ff.listeners);
  await sendFf({ type: "pause-site", host: "files.test", paused: true }, popup);
  assert.deepEqual(await held(ff.listeners, answer("https://files.test/g.zip", { "Content-Type": "application/zip" })), {});
  const magnetFrom = { id: "ours", frameId: 0, url: "https://files.test/", tab: { id: 4, url: "https://files.test/list", incognito: false } };
  assert.deepEqual(await sendFf({ type: "magnet", url: "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567" }, magnetFrom), { taken: false });
  assert.deepEqual(natives(ff.calls), []);
  assert.deepEqual(JSON.parse(JSON.stringify(await held(ff.listeners, answer("https://other.test/h.zip", { "Content-Type": "application/zip" }, { requestId: "r2" })))), { cancel: true });
  ok("#2741 Pause on this site: its downloads stay the browser's at once, II on its tabs, for the session only, undone by another click");
}
// #332: Alt (Option on a Mac) held on a link, in the order each browser's events come. page.js
// says it as the button goes down (pointerdown) and again at the click; the download may come
// before the click's word, under the link's address, its redirect's end, or another address a
// page's script went to. Each is the browser's; one click leaves one such download to it, for ten
// seconds; the link's own address, and a download its own page starts, for a minute (#1494: a
// bot check's page runs its script first).
{
  const clock = { t: Date.now() };
  class FakeDate extends Date {
    static now() {
      return clock.t;
    }
  }
  const page = { id: "ours", url: "https://site.test/files", frameId: 0, tab: { id: 3, url: "https://site.test/files" } };
  // Chrome and Edge on a Mac (and everywhere): Option+click downloads the link itself, at the
  // click; only the press was said by then.
  {
    const { api, calls, listeners } = fakeApi({ firefox: false });
    load(api, false, { Date: FakeDate });
    const send = (m, sender) => new Promise((r) => listeners.message(m, sender, r));
    const kept = async (item) => {
      let suggested = false;
      listeners.determining(item, () => (suggested = true));
      await settle();
      return suggested;
    };
    await send({ type: "bypass", url: "https://site.test/get?id=7" }, page);
    assert.ok(await kept({ id: 60, url: "https://site.test/get?id=7", finalUrl: "https://cdn.test/a.zip", referrer: "https://site.test/files", filename: "a.zip" }), "redirected: the link's own address");
    // The click's word comes after: still the same click, nothing more is left to the browser.
    await send({ type: "bypass", url: "https://site.test/get?id=7" }, page);
    assert.ok(!(await kept({ id: 61, url: "https://site.test/b.zip", referrer: "https://site.test/files", filename: "b.zip" })), "a later plain download from the page");
    assert.equal(natives(calls).length, 1);
    // A new Alt+click on the same link, seconds later, is a click of its own: the download that
    // follows it under another address is the browser's too (the link's own address always was).
    clock.t += 3000;
    await send({ type: "bypass", url: "https://site.test/get?id=7" }, page);
    assert.ok(await kept({ id: 73, url: "https://site.test/c.zip", referrer: "https://site.test/files", filename: "c.zip" }), "a new press on the same link");
    assert.equal(natives(calls).length, 1);
    // A link the page's script took (the click's own download prevented): the download it
    // started instead, under another address, sent from the page (the referrer cut to the site
    // too, the default across sites); once.
    calls.length = 0;
    await send({ type: "bypass", url: "https://site.test/dl/9" }, page);
    assert.ok(await kept({ id: 62, url: "https://files.test/token/c.zip", referrer: "https://site.test/", filename: "c.zip" }), "a script's download");
    assert.ok(!(await kept({ id: 63, url: "https://files.test/token/d.zip", referrer: "https://site.test/", filename: "d.zip" })), "only one");
    assert.equal(natives(calls).length, 1);
    // Another site's download meanwhile is not the click's.
    calls.length = 0;
    await send({ type: "bypass", url: "https://site.test/dl/10" }, page);
    assert.ok(!(await kept({ id: 64, url: "https://other.test/e.zip", referrer: "https://other.test/page", filename: "e.zip" })), "another site's");
    // Ten seconds on, a download from the page the link was on is MDM's again; the link's own
    // address stays the browser's for a minute (#1494), then it is forgotten too.
    clock.t += 10001;
    assert.ok(!(await kept({ id: 65, url: "https://files.test/token/f.zip", referrer: "https://site.test/files", filename: "f.zip" })), "the page's, later");
    assert.ok(await kept({ id: 66, url: "https://site.test/dl/10", referrer: "https://site.test/files", filename: "g.zip" }), "the link itself, later");
    clock.t += 50000;
    assert.ok(!(await kept({ id: 67, url: "https://site.test/dl/10", referrer: "https://site.test/files", filename: "h.zip" })), "forgotten");
    assert.equal(natives(calls).length, 3);
    // #1494: a link to a page behind a bot check ("Just a moment..."). page.js followed it: its
    // page opened in the tab, its script ran (half a minute, a box ticked) and loaded the address
    // again, which is the file now: the browser's. Or the check sent to the file elsewhere, from
    // its page (its referrer: the link's address with the check's token added): the browser's,
    // once. A download from the page the link was on that late is MDM's.
    calls.length = 0;
    await send({ type: "bypass", url: "https://site.test/get?id=8" }, page);
    clock.t += 30000;
    assert.ok(await kept({ id: 68, url: "https://site.test/get?id=8", referrer: "https://site.test/files", filename: "i.zip" }), "the link, after its check");
    await send({ type: "bypass", url: "https://site.test/get?id=9" }, page);
    clock.t += 30000;
    assert.ok(!(await kept({ id: 69, url: "https://files.test/j.zip", referrer: "https://site.test/files", filename: "j.zip" })), "the page the link was on, half a minute on");
    assert.ok(!(await kept({ id: 70, url: "https://files.test/k.zip", referrer: "https://site.test/get?id=10&__cf_chl_rt_tk=abc", filename: "k.zip" })), "another link's page");
    assert.ok(await kept({ id: 71, url: "https://files.test/l.zip", referrer: "https://site.test/get?id=9&__cf_chl_rt_tk=abc", filename: "l.zip" }), "the link's page, after its check");
    assert.ok(!(await kept({ id: 72, url: "https://files.test/m.zip", referrer: "https://site.test/get?id=9&__cf_chl_rt_tk=abc", filename: "m.zip" })), "once");
    assert.equal(natives(calls).length, 3);
    // A file link with a #part: the HTTP request need not include it. With no referrer the
    // address alone identifies the click. Its query (including an encoded #) still matters.
    await send({ type: "bypass", url: "https://site.test/a.zip?id=1%23b#download" }, page);
    assert.ok(!(await kept({ id: 74, url: "https://site.test/a.zip?id=1", filename: "a.zip" })), "a different query");
    assert.ok(await kept({ id: 75, url: "https://site.test/a.zip?id=1%23b", filename: "a.zip" }), "the request without its fragment");
  }
  // Firefox (on a Mac too): page.js follows the link once the background has it (the browser
  // alone does nothing with an Alt+click); the page load's answer is the download. Straight, by a
  // redirect, or a page whose script goes to the file in the same tab.
  {
    const { api, calls, listeners } = fakeApi({ firefox: true });
    load(api, true, { Date: FakeDate });
    await settle();
    const send = ask(listeners);
    const zip = { "Content-Type": "application/zip" };
    await send({ type: "bypass", url: "https://site.test/a.zip" }, page);
    assert.deepEqual(await held(listeners, answer("https://site.test/a.zip", zip)), {}, "straight");
    await send({ type: "bypass", url: "https://site.test/go?f=b" }, page);
    listeners.beforeRedirect({ url: "https://site.test/go?f=b", redirectUrl: "https://cdn.test/b.zip", type: "main_frame", tabId: 3 });
    assert.deepEqual(await held(listeners, answer("https://cdn.test/b.zip", zip, { requestId: "r2" })), {}, "redirected");
    await send({ type: "bypass", url: "https://site.test/thanks?f=c" }, page);
    assert.deepEqual(await held(listeners, answer("https://cdn.test/c.zip", zip, { requestId: "r3" })), {}, "a script's, same tab");
    assert.deepEqual(natives(calls), []);
    // That click's leave is used: the next download in the tab is MDM's.
    assert.deepEqual(await held(listeners, answer("https://cdn.test/d.zip", zip, { requestId: "r4" })), { cancel: true });
    assert.equal(natives(calls).length, 1);
    // The download Firefox itself makes of it (a save with browser.altClickSave, a script's
    // downloads.download): by its address.
    calls.length = 0;
    await send({ type: "bypass", url: "https://site.test/e.zip" }, page);
    listeners.created({ id: 70, url: "https://site.test/e.zip", filename: "/dl/e.zip", referrer: "https://site.test/files" });
    await settle();
    assert.deepEqual(natives(calls), []);
    assert.deepEqual(steps(calls), []);
    // The first address of a redirect also loses the #part. The answer can arrive after
    // the same-tab grace period, while the link itself still belongs to the browser.
    await send({ type: "bypass", url: "https://site.test/go?id=42#file" }, page);
    listeners.beforeRedirect({ url: "https://site.test/go?id=42", redirectUrl: "https://cdn.test/f.zip", type: "main_frame", tabId: 3 });
    clock.t += 30000;
    assert.deepEqual(await held(listeners, answer("https://cdn.test/f.zip", zip, { requestId: "r5" })), {}, "redirect from a link with a fragment");
    assert.deepEqual(natives(calls), []);
  }
  // Safari: Option+click downloads the link itself (nothing to see here); a plain click on another
  // link of that page right after is still offered to the app.
  {
    const { api, calls, listeners } = fakeApi({ firefox: true, safari: true });
    load(api, true, { Date: FakeDate });
    const send = (m) => new Promise((r) => listeners.message(m, page, (v) => r(JSON.parse(JSON.stringify(v)))));
    await send({ type: "bypass", url: "https://site.test/a.zip" });
    assert.deepEqual(await send({ type: "link", url: "https://site.test/b.zip" }), { taken: true });
    assert.deepEqual(await send({ type: "link", url: "https://site.test/a.zip" }), { taken: false }, "the Alt-clicked link itself");
    assert.equal(natives(calls).length, 1);
  }
  ok("#332: Alt / Option+click: the link, its redirect, a script's download after it, once; Chrome, Firefox, Safari orders");
}
// Firefox lists no field of a form over about 1 MB (seen in Firefox 162): sent again it would be
// empty. Its Content-Length tells it from a form that has no field.
{
  const post = async (firefox, length) => {
    const { api, calls, listeners } = fakeApi({ firefox });
    load(api, firefox);
    const url = "https://site.test/form/no-fields";
    listeners.beforeRequest({ method: "POST", url, requestId: "50", requestBody: { formData: {} } });
    const headers = [{ name: "Content-Type", value: "application/x-www-form-urlencoded" }];
    if (length !== null) headers.push({ name: "Content-Length", value: String(length) });
    listeners.beforeSendHeaders({ method: "POST", url, requestId: "50", requestHeaders: headers });
    if (firefox) await held(listeners, answer(url, { "Content-Type": "application/zip", "Content-Disposition": "attachment; filename=out.zip" }, { method: "POST", requestId: "50" }));
    else listeners.determining({ id: 50, url, filename: "out.zip" }, () => {});
    await settle();
    return natives(calls).filter((m) => m.url === url).map((m) => m.post);
  };
  assert.deepEqual(await post(true, 1080002), [], "Firefox: a big form stays with the browser");
  assert.deepEqual(await post(true, null), [], "Firefox: nor is a form of unknown size sent empty");
  assert.deepEqual(await post(true, 0), [""], "Firefox: a form without a field goes to the app");
  assert.deepEqual(await post(false, null), [""], "Chromium names every field: none is none");
  ok("forms: one Firefox lists no field of is never sent again empty");
}
// One bypass click leaves one download to the browser: once that download has gone through, the
// same link is MDM's again. A plain click on a link cancels a bypass still waiting on a bot
// check, so a normal click on the same link is MDM's too.
{
  const clock = { t: Date.now() };
  class FakeDate extends Date {
    static now() {
      return clock.t;
    }
  }
  const page = { id: "ours", url: "https://site.test/files", frameId: 0, tab: { id: 3, url: "https://site.test/files" } };
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false, { Date: FakeDate });
  const send = (m) => new Promise((r) => listeners.message(m, page, (v) => r(JSON.parse(JSON.stringify(v)))));
  const kept = async (item) => {
    let suggested = false;
    listeners.determining(item, () => (suggested = true));
    await settle();
    return suggested;
  };
  // One bypass click, one bypassed download: the same link again is MDM's, even inside the minute.
  await send({ type: "bypass", url: "https://site.test/one.zip" });
  assert.ok(await kept({ id: 80, url: "https://site.test/one.zip", referrer: "https://site.test/files", filename: "one.zip" }), "the bypassed download");
  clock.t += 3000;
  assert.ok(!(await kept({ id: 81, url: "https://site.test/one.zip", referrer: "https://site.test/files", filename: "one.zip" })), "the same link again, still inside the minute");
  assert.equal(natives(calls).length, 1, "MDM took the second");
  // A new bypass click on it is a new leave.
  calls.length = 0;
  await send({ type: "bypass", url: "https://site.test/one.zip" });
  assert.ok(await kept({ id: 82, url: "https://site.test/one.zip", referrer: "https://site.test/files", filename: "one.zip" }), "a new bypass click");
  // A double-click with the key held: two presses, so both downloads are the browser's; the word
  // of the second click, after its download, leaves nothing more.
  calls.length = 0;
  const twice = { url: "https://site.test/twice.zip", referrer: "https://site.test/files", filename: "twice.zip" };
  await send({ type: "bypass", url: twice.url, press: true });
  await send({ type: "bypass", url: twice.url });
  assert.ok(await kept({ id: 84, ...twice }), "a double-click's first download");
  clock.t += 200;
  await send({ type: "bypass", url: twice.url, press: true });
  assert.ok(await kept({ id: 85, ...twice }), "a double-click's second download");
  await send({ type: "bypass", url: twice.url });
  assert.ok(!(await kept({ id: 86, ...twice })), "nothing more is left to the browser");
  assert.equal(natives(calls).length, 1, "MDM took the third");
  // A pending bypass (a bot check still running) is cancelled by a plain click on the link.
  calls.length = 0;
  await send({ type: "bypass", url: "https://site.test/check" });
  await send({ type: "plain-click", url: "https://site.test/check" });
  assert.ok(!(await kept({ id: 83, url: "https://site.test/check", referrer: "https://site.test/files", filename: "check.zip" })), "a plain click cancels the pending bypass");
  assert.equal(natives(calls).length, 1, "MDM took it");
  ok("one bypass click leaves one download to the browser; a plain click cancels a pending bypass");
}
// With Ctrl or Shift chosen, every ordinary link opened in a new tab or window is a bypass-key
// click. A plain click after it is MDM's all the same: on a file in the page that opened, and on
// one in the page the link was on. What a bot check's script starts there stays the browser's.
for (const key of ["Ctrl", "Shift"]) {
  const clock = { t: Date.now() };
  class FakeDate extends Date {
    static now() {
      return clock.t;
    }
  }
  const list = "https://site.test/files";
  const article = "https://site.test/article?id=1";
  const from = (url, id) => ({ id: "ours", url, frameId: 0, tab: { id, url } });
  const send = (listeners, m, sender) => new Promise((r) => listeners.message(m, sender, (v) => r(JSON.parse(JSON.stringify(v)))));
  // Chromium: downloads by their referrer.
  {
    const { api, calls, listeners } = fakeApi({ firefox: false, rules: { types: "ZIP", capture: true, opened: true, bypassKey: key } });
    load(api, false, { Date: FakeDate });
    await settle();
    const kept = async (item) => {
      let suggested = false;
      listeners.determining(item, () => (suggested = true));
      await settle();
      return suggested;
    };
    const taken = () => natives(calls).filter((m) => m.url).map((m) => m.url);
    // The new page: the file is linked there, half a minute later.
    await send(listeners, { type: "bypass", url: article }, from(list, 3));
    clock.t += 30000;
    await send(listeners, { type: "plain-click", url: "https://cdn.test/a.zip" }, from(article, 4));
    clock.t += 100;
    assert.ok(!(await kept({ id: 100, url: "https://cdn.test/a.zip", referrer: article, filename: "a.zip" })), `${key}: a plain click in the page that opened`);
    // The page the link was on, seconds later; the file's link redirects.
    clock.t += 61000;
    await send(listeners, { type: "bypass", url: article }, from(list, 3));
    clock.t += 3000;
    await send(listeners, { type: "plain-click", url: "https://site.test/get?id=2" }, from(list, 3));
    clock.t += 100;
    assert.ok(!(await kept({ id: 101, url: "https://site.test/get?id=2", finalUrl: "https://cdn.test/b.zip", referrer: list, filename: "b.zip" })), `${key}: a plain click in the page the link was on`);
    assert.deepEqual(taken(), ["https://cdn.test/a.zip", "https://site.test/get?id=2"], `${key}: both are MDM's`);
    // The page that opened is a bot check: its script goes to the file, no click on it.
    clock.t += 20000;
    assert.ok(await kept({ id: 102, url: "https://cdn.test/c.zip", referrer: `${article}&__cf_chl_rt_tk=abc`, filename: "c.zip" }), `${key}: a bot check's download`);
    // The key held on a link clicked plainly before: that download is the browser's.
    clock.t += 1000;
    await send(listeners, { type: "bypass", url: "https://site.test/get?id=2" }, from(list, 3));
    clock.t += 100;
    assert.ok(await kept({ id: 103, url: "https://site.test/get?id=2", finalUrl: "https://cdn.test/b.zip", referrer: list, filename: "b.zip" }), `${key}: the key held after a plain click`);
    assert.equal(taken().length, 2, `${key}: MDM got neither`);
  }
  // Firefox: the page load's answer, by its tab too.
  {
    const { api, listeners } = fakeApi({ firefox: true, rules: { types: "ZIP", capture: true, opened: true, bypassKey: key } });
    load(api, true, { Date: FakeDate });
    await settle();
    const zip = { "Content-Type": "application/zip" };
    await send(listeners, { type: "bypass", url: article }, from(list, 3));
    clock.t += 3000;
    await send(listeners, { type: "plain-click", url: "https://cdn.test/d.zip" }, from(list, 3));
    clock.t += 100;
    assert.deepEqual(await held(listeners, answer("https://cdn.test/d.zip", zip)), { cancel: true }, `${key}: Firefox, a plain click in the same tab`);
    assert.deepEqual(await held(listeners, answer("https://cdn.test/e.zip", zip, { requestId: "r2" })), {}, `${key}: Firefox, a script's download`);
  }
  ok(`${key} chosen: a plain click after a link opened with it is MDM's, there and here; a bot check's download stays the browser's`);
}
// The scenario: Delete bypassed link A; the user leaves for the app, changes the key to Alt and
// returns. A key press asks for the rules and gets Alt: Alt+click B bypasses, a Delete click C
// is MDM's. Link A's bypass entry doesn't affect them.
{
  const clock = { t: Date.now() };
  class FakeDate extends Date {
    static now() {
      return clock.t;
    }
  }
  const page = { id: "ours", url: "https://site.test/files", frameId: 0, tab: { id: 3, url: "https://site.test/files" } };
  const rules = { types: "ZIP", capture: true, opened: true, bypassKey: "Delete" };
  const { api, listeners } = fakeApi({ firefox: false, rules });
  const ctx = load(api, false, { Date: FakeDate });
  await settle();
  const send = (m) => new Promise((r) => listeners.message(m, page, (v) => r(JSON.parse(JSON.stringify(v)))));
  const kept = async (item) => {
    let suggested = false;
    listeners.determining(item, () => (suggested = true));
    await settle();
    return suggested;
  };
  await send({ type: "bypass", url: "https://site.test/a.zip" });
  assert.ok(await kept({ id: 90, url: "https://site.test/a.zip", referrer: "https://site.test/files", filename: "a.zip" }), "Delete+click A bypassed");
  clock.t += 5000;
  listeners.focusChanged(-1);
  await settle();
  rules.bypassKey = "Alt";
  listeners.focusChanged(1);
  await settle();
  assert.equal(ctx.__mdmDebugState().rules.bypassKey, "Alt", "returning to the browser refreshed the key");
  const asked = await send({ type: "rules" });
  assert.equal(asked.rules.bypassKey, "Alt", "a key press's rules question gets Alt");
  await send({ type: "bypass", url: "https://site.test/b.zip" });
  assert.ok(await kept({ id: 91, url: "https://site.test/b.zip", referrer: "https://site.test/files", filename: "b.zip" }), "Alt+click B bypassed");
  assert.ok(!(await kept({ id: 92, url: "https://site.test/c.zip", referrer: "https://site.test/files", filename: "c.zip" })), "Delete+click C is MDM's");
  ok("changing the key while away applies on return: Alt+click B bypasses, Delete+click C doesn't");
}
// A page returning from being away refreshes even if the browser's focus event was missed (a
// sleeping worker, a browser without it): the page's `away` question is enough.
{
  const clock = { t: Date.now() };
  class FakeDate extends Date {
    static now() {
      return clock.t;
    }
  }
  const rules = { types: "PNG", capture: true, opened: true, bypassKey: "Alt" };
  const { api, calls, listeners } = fakeApi({ firefox: true, rules });
  const ctx = load(api, false, { Date: FakeDate });
  await settle();
  assert.equal(calls.filter((c) => c[0] === "rules").length, 1, "asked at startup");
  clock.t += 10001;
  rules.bypassKey = "Delete";
  calls.length = 0;
  const reply = await new Promise((r) =>
    listeners.message(
      { type: "rules", away: true },
      { id: "ours", frameId: 0, url: "https://x.test/", tab: { id: 3, url: "https://x.test/" } },
      (v) => r(JSON.parse(JSON.stringify(v))),
    ),
  );
  assert.equal(reply.rules.bypassKey, "Delete", "the away page got the new key");
  assert.equal(calls.filter((c) => c[0] === "rules").length, 1, "the host was asked once");
  assert.equal(ctx.__mdmDebugState().rules.bypassKey, "Delete");
  // Staleness is bounded, not zero: a page question within RULES_AWAY_MS of that refresh uses
  // the stored copy, so going from tab to tab doesn't start the host's program each time.
  clock.t += 9000;
  rules.bypassKey = "Ctrl";
  calls.length = 0;
  const fresh = await new Promise((r) =>
    listeners.message(
      { type: "rules", away: true },
      { id: "ours", frameId: 0, url: "https://x.test/", tab: { id: 3, url: "https://x.test/" } },
      (v) => r(JSON.parse(JSON.stringify(v))),
    ),
  );
  assert.equal(fresh.rules.bypassKey, "Delete", "a freshly refreshed copy stands");
  assert.equal(calls.filter((c) => c[0] === "rules").length, 0, "no host ask within the fresh window");
  // The browser itself left and come back to: asked at once, however fresh the rules are.
  listeners.focusChanged(-1);
  await settle();
  listeners.focusChanged(1);
  await settle();
  assert.equal(calls.filter((c) => c[0] === "rules").length, 1, "back in the browser: asked");
  assert.equal(ctx.__mdmDebugState().rules.bypassKey, "Ctrl", "and the change applies");
  ok("a page returning from away refreshes the rules even without the window-focus event");
}
// A private window's download goes as one; a tab opened only for it closes with it.
{
  const { api, calls, listeners } = fakeApi({ firefox: true });
  load(api, true);
  await settle();
  listeners.tabCreated({ id: 12 });
  const res = await held(listeners, answer("https://x.test/p.zip", { "Content-Type": "application/zip" }, { incognito: true, tabId: 12 }));
  assert.deepEqual(res, { cancel: true });
  await settle();
  assert.equal(natives(calls)[0].private, true);
  assert.ok(calls.some((c) => c[0] === "closeTab" && c[1] === 12));
  ok("#208 Firefox: private stays private; a tab opened for the download closes");
}
// #3601: a tab a page uses for itself is never closed, whatever MDM takes from it: a blank window
// the page filled (an office system's "submitting" window, its form posted from there), a page at
// the very address its form posts to. A tab opened only for the download still closes.
{
  const file = "https://oa.test/seeyon/form.do?method=send";
  const zip = { "Content-Type": "application/zip", "Content-Disposition": "attachment; filename=form.zip" };
  const opener = "https://oa.test/seeyon/main.do";
  // [what, the tab as the browser names it, its document, closed?]
  const cases = [
    ["a blank window its page filled with a form", { url: "about:blank" }, { tags: ["form", "input"] }, false],
    ["a blank window its page wrote text into", { url: "about:blank" }, { text: "Submitting..." }, false],
    ["a blank window its page gave a script", { url: "about:blank" }, { tags: ["script"] }, false],
    ["a window written with document.write (its document has its opener's address)", { url: "about:blank" }, { url: opener }, false],
    ["a page at the form's own address", { url: file }, { url: file, tags: ["form"] }, false],
    ["a page going on to the file's address", { url: opener, pendingUrl: file }, { url: opener, tags: ["form"] }, false],
    ["a tab the add-on can't look into", { url: file }, "unreadable", false],
    ["a tab opened for the download", { url: "", pendingUrl: file }, {}, true],
    ["the same, another extension's style in it", { url: "", pendingUrl: file }, { tags: ["style", "meta"], text: "\n" }, true],
  ];
  const got = { Firefox: [], Chromium: [] };
  const want = { Firefox: [], Chromium: [] };
  for (const firefox of [true, false]) {
    const browser = firefox ? "Firefox" : "Chromium";
    for (const [what, tab, doc, closes] of cases) {
      // Firefox gives a blank tab no `url` (the add-on has no "tabs" permission), and no pendingUrl.
      const seen = !firefox ? tab : tab.url && tab.url !== "about:blank" ? { url: tab.url } : {};
      const { api, calls, listeners } = fakeApi({ firefox, tabs: { 12: { id: 12, ...seen } }, documents: { 12: doc } });
      load(api, firefox);
      await settle();
      listeners.tabCreated({ id: 12 });
      if (firefox) assert.deepEqual(await held(listeners, answer(file, zip, { method: "POST", tabId: 12 })), { cancel: true }, what);
      else listeners.determining({ id: 81, url: file, finalUrl: file, filename: "form.zip" }, () => {});
      await settle();
      assert.equal(natives(calls).length, 1, `${browser}, ${what}: MDM took the file`);
      got[browser].push([what, calls.some((c) => c[0] === "closeTab" && c[1] === 12) ? "closed" : "kept"]);
      want[browser].push([what, closes ? "closed" : "kept"]);
    }
  }
  assert.deepEqual(got, want);
  ok("#3601: a window a page fills or shows stays; a tab opened only for the download closes");
}
// Firefox ESR 115 refuses `injectImmediately`: asked again without it. A tab that never answers stays.
{
  const file = "https://x.test/esr.zip";
  for (const [doc, injectNow, closes] of [[{}, false, true], [{ tags: ["form"] }, false, false], ["silent", true, false]]) {
    const { api, calls, listeners } = fakeApi({ firefox: true, documents: { 12: doc }, injectNow });
    // The 3 seconds a tab has to answer pass at once here.
    load(api, true, doc === "silent" ? { setTimeout: (f) => setImmediate(f) } : {});
    await settle();
    listeners.tabCreated({ id: 12 });
    await held(listeners, answer(file, { "Content-Type": "application/zip" }, { tabId: 12 }));
    await settle();
    assert.equal(calls.some((c) => c[0] === "closeTab"), closes, JSON.stringify({ doc, injectNow }));
  }
  ok("#3601: Firefox ESR 115 is asked its way; a tab that doesn't answer stays");
}
// #3601: a form answered with a page closes nothing and sends MDM nothing (the add-on closes a
// tab only for a file MDM took), nor does a file in a window that isn't new.
{
  const { api, calls, listeners } = fakeApi({ firefox: true });
  load(api, true);
  await settle();
  const url = "https://oa.test/seeyon/collaboration.do?method=send";
  for (const type of ["text/html;charset=UTF-8", "text/plain", "application/json", ""]) {
    listeners.tabCreated({ id: 12 });
    assert.deepEqual(await held(listeners, answer(url, type ? { "Content-Type": type } : {}, { method: "POST", tabId: 12 })), {}, type);
  }
  await settle();
  assert.deepEqual(natives(calls), []);
  assert.deepEqual(calls.filter((c) => c[0] === "closeTab"), []);
  await held(listeners, answer("https://oa.test/a.zip", { "Content-Type": "application/zip" }, { tabId: 40 }));
  await settle();
  assert.equal(natives(calls).length, 1);
  assert.deepEqual(calls.filter((c) => c[0] === "closeTab"), []);
  ok("#3601: a form answered with a page: nothing taken, nothing closed; an older tab stays");
}
// Chromium has its own pause (onDeterminingFilename): no answer is held there.
{
  const { api, listeners } = fakeApi({ firefox: false });
  load(api, false);
  await settle();
  assert.equal(listeners.headersReceived, undefined);
  ok("#208 Chromium: answers aren't held");
}
// #1345: Telegram Web's downloads come from its service worker, under addresses that are
// nothing outside the page (a 302 to the app): the browser keeps them, from the K and A apps.
for (const [id, url] of [
  [93, "https://web.telegram.org/k/d/1284042609"],
  [94, "https://web.telegram.org/a/progressive/document5123456789"],
]) {
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  await settle();
  let suggested;
  listeners.determining(
    {
      id,
      url,
      finalUrl: url,
      referrer: "https://web.telegram.org/k/",
      filename: "Episode.mp4",
      totalBytes: 376_637_440,
      mime: "video/mp4",
    },
    (value) => (suggested = value),
  );
  await settle();
  assert.ok(suggested, `the browser keeps Telegram Web's download (${url})`);
  assert.equal(natives(calls).length, 0, "nothing offered to MDM");
}
ok("#1345 Chromium: Telegram Web's service-worker downloads stay in the browser");
// #2706: WeTransfer's Download button hands its service worker an address with the transfer's
// details (`?id=`), which MDM asks WeTransfer's API with: offered to MDM. The worker's own key
// (`/download/local-bartender/<key>`, an end-to-end encrypted transfer's) means nothing outside
// this browser: the browser keeps it.
{
  const details = btoa(JSON.stringify({ apiBase: "/api/v4", transferId: "4c7e2b0f9d1a3e5b6c8d0f2a4b6c8e0a20261206081500", secret: "1a2b3c", intent: "entire_transfer" }));
  const button = `https://wetransfer.com/download/local-bartender?id=${encodeURIComponent(details)}`;
  const own = "https://wetransfer.com/download/local-bartender/0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  await settle();
  const kept = [];
  for (const [id, url] of [[95, button], [96, own]]) {
    listeners.determining(
      {
        id,
        url,
        finalUrl: url,
        referrer: "https://wetransfer.com/downloads/4c7e2b0f9d1a3e5b6c8d0f2a4b6c8e0a20261206081500/1a2b3c",
        filename: "Lab transfer.zip",
        totalBytes: 314_572_800,
        mime: "application/octet-stream",
      },
      (value) => kept.push([url, value]),
    );
    await settle();
  }
  assert.deepEqual(natives(calls).map((m) => m.url), [button], "only the address with the transfer's details goes to MDM");
  assert.ok(kept.some(([url, value]) => url === own && value), "the browser keeps the worker's own address");
  ok("#2706 Chromium: WeTransfer's button address goes to MDM, the worker's own key stays in the browser");
}
// #2322: Drive's Print tab needs its PDF response, even when MDM normally takes PDFs.
{
  const viewer = "https://doc-0a-1b.apps-viewer.googleusercontent.com/viewer/secure/pdf/page/print.pdf";
  const shard = viewer.replace(".apps-viewer.", "-apps-viewer.");
  const ordinary = viewer.replace("/viewer/secure/pdf/", "/download/");
  const chromium = fakeApi({ firefox: false, types: "PDF" });
  load(chromium.api, false);
  await settle();
  for (const url of [viewer, shard, ordinary]) {
    chromium.listeners.determining({ id: 92, url, finalUrl: url, filename: "print.pdf", mime: "application/pdf" }, () => {});
    await settle();
  }
  assert.deepEqual(natives(chromium.calls).map((m) => m.url), [ordinary]);

  const firefox = fakeApi({ firefox: true, types: "PDF" });
  load(firefox.api, true);
  await settle();
  const headers = { "Content-Type": "application/pdf", "Content-Disposition": 'inline; filename="print.pdf"' };
  for (const type of ["main_frame", "sub_frame", "object"]) {
    assert.deepEqual(await held(firefox.listeners, answer(viewer, headers, { type })), {});
  }
  assert.equal(natives(firefox.calls).length, 0);
  assert.deepEqual(await held(firefox.listeners, answer(ordinary, headers)), { cancel: true });
  ok("#2322: Drive print previews stay in the tab while ordinary PDFs are captured");
}
// #603: only a tokenized Colab runtime-proxy transfer stays with the browser. A normal
// download linked from a Colab notebook is still offered to MDM.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  await settle();
  let suggested;
  listeners.determining(
    {
      id: 91,
      url: "https://us-west1-colab.googleusercontent.com/files/out.zip?colab-runtime-proxy-token=secret",
      finalUrl: "https://us-west1-colab.googleusercontent.com/files/out.zip?colab-runtime-proxy-token=secret",
      referrer: "https://colab.research.google.com/drive/abc",
      filename: "out.zip",
      totalBytes: 1024,
      mime: "application/zip",
    },
    (value) => (suggested = value),
  );
  await settle();
  assert.ok(suggested, "the browser keeps the authenticated runtime-proxy download");
  assert.equal(natives(calls).length, 0);
  ok("#603 Chromium: tokenized Colab runtime-proxy download stays in the browser");
}
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  await settle();
  listeners.determining(
    {
      id: 92,
      url: "https://github.com/example/data/archive/refs/heads/main.zip",
      finalUrl: "https://github.com/example/data/archive/refs/heads/main.zip",
      referrer: "https://colab.research.google.com/drive/abc",
      filename: "data.zip",
      totalBytes: 4096,
      mime: "application/zip",
    },
    () => {},
  );
  await settle();
  assert.equal(natives(calls).length, 1, "ordinary notebook links remain capturable");
  ok("#603 Chromium: a GitHub file linked from Colab is still handed to MDM");
}
{
  const { api, calls, listeners } = fakeApi({ firefox: true });
  load(api, true);
  await settle();
  const url = "https://us-west1.prod.r.colab.dev/files/out.zip?colab-runtime-proxy-token=secret";
  listeners.beforeSendHeaders({
    requestId: "r-colab",
    method: "GET",
    type: "main_frame",
    url,
    originUrl: "https://colab.research.google.com/drive/abc",
    requestHeaders: [],
  });
  const response = await held(
    listeners,
    answer(
      url,
      {
        "Content-Type": "application/zip",
        "Content-Disposition": "attachment; filename=out.zip",
        "Content-Length": "1024",
      },
      { requestId: "r-colab" },
    ),
  );
  assert.deepEqual(response, {});
  assert.equal(natives(calls).length, 0, "Firefox leaves the authenticated transfer to the browser");
  ok("#603 Firefox: tokenized Colab runtime-proxy download stays in the browser");
}

// A token alone is not enough: unrelated hosts must still be captured.
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  await settle();
  listeners.determining(
    {
      id: 93,
      url: "https://downloads.example/data.zip?colab-runtime-proxy-token=not-colab",
      finalUrl: "https://downloads.example/data.zip?colab-runtime-proxy-token=not-colab",
      referrer: "https://colab.research.google.com/drive/abc",
      filename: "data.zip",
      totalBytes: 4096,
      mime: "application/zip",
    },
    () => {},
  );
  await settle();
  assert.equal(natives(calls).length, 1, "a token on a non-proxy host must not bypass MDM");
  ok("#603 Chromium: tokenized non-Colab URLs remain capturable");
}
{
  const { api, calls, listeners } = fakeApi({ firefox: false });
  load(api, false);
  await settle();
  listeners.determining(
    {
      id: 94,
      url: "https://prod.r.colab.dev/files/out.zip",
      finalUrl: "https://prod.r.colab.dev/files/out.zip",
      referrer: "https://colab.research.google.com/drive/abc",
      filename: "out.zip",
      totalBytes: 4096,
      mime: "application/zip",
    },
    () => {},
  );
  await settle();
  assert.equal(natives(calls).length, 1, "a proxy host without its token must not bypass MDM");
  ok("#603 Chromium: an un-tokenized Colab host remains capturable");
}

// The manifests (#42): "proxy" optional in Firefox's, required in Chrome's (it can't be optional
// there); the popup's switch: the permission in Firefox, the extension's own setting in Chrome.
{
  const chrome = JSON.parse(readText("../../extension/manifest.json"));
  const firefox = JSON.parse(readText("../../extension/manifest.firefox.json"));
  assert.ok((chrome.permissions || []).includes("proxy") && !(chrome.optional_permissions || []).includes("proxy"), "Chrome: proxy required");
  assert.ok(!(firefox.permissions || []).includes("proxy"), "Firefox: proxy not required");
  assert.deepEqual(firefox.optional_permissions, ["proxy"], "Firefox: proxy optional");
  const popup = readText("../../extension/popup.js");
  assert.ok(/optional_permissions \|\| \[\]\)\.includes\("proxy"\)/.test(popup), "Firefox's switch where proxy is optional");
  assert.ok(/permissions\.request\(PROXY\)/.test(popup) && /permissions\.remove\(PROXY\)/.test(popup), "asked for and taken back on the switch");
  assert.ok(/storage\.local\s*\.get\(\{ proxyOn: false \}\)/.test(popup) && /storage\.local\.set\(\{ proxyOn: box\.checked \}\)/.test(popup), "Chrome's switch: its own setting");
  assert.ok(/const PROXY_SWITCH = "proxyOn"/.test(code), "the same setting in background.js");
  const en = JSON.parse(readText("../../extension/_locales/en/messages.json"));
  assert.ok(en.popup_proxy && en.popup_proxy_title && en.popup_proxy_title_chromium, "the switch's texts");
  ok("manifests: proxy optional in Firefox, required in Chrome; the popup's switch in each");
}
// Another MDM (#157): the file types caught for it are the app's defaults, and every message
// the pairing can end with is there.
{
  const capture = readText("../../crates/ipc/src/capture.rs");
  const app = /pub const DEFAULT_AUTO_TYPES: &str = "([^"]+)"/.exec(capture)[1];
  const ours = /const DEFAULT_TYPES =\s*"([^"]+)"/.exec(code)[1];
  assert.equal(ours, app, "DEFAULT_TYPES is the app's DEFAULT_AUTO_TYPES");
  const english = JSON.parse(readText("../../extension/_locales/en/messages.json"));
  for (const why of ["address", "unreachable", "wrong_code", "no_code", "too_soon", "failed", "device_name"]) {
    assert.ok(english[`remote_${why}`], `remote_${why}`);
  }
  assert.ok(english.status_remote, "status_remote");
  ok("another MDM: the app's file types, every pairing message");
}
// Another MDM (#157): multiple servers, migration from a single remote, switching, forget, and 401 pruning.
{
  const { api, listeners, store } = fakeApi({ firefox: false });
  load(api, false);
  const send = (m) => new Promise((r) => listeners.message(m, { id: "ours" }, (v) => r(JSON.parse(JSON.stringify(v)))));

  // 1. Migration: upgrading from a single legacy `remote` in storage.
  store.remote = { url: "https://server-a.test:8463/", token: "token-a" };
  delete store.remotes;
  const state1 = await send({ type: "state" });
  assert.equal(state1.remote, "https://server-a.test:8463/");
  assert.deepEqual(state1.remotes, ["https://server-a.test:8463/"]);
  assert.deepEqual(store.remotes, [{ url: "https://server-a.test:8463/", token: "token-a" }], "migrated list saved on read");

  // Switching to "This computer" (remote-off) sets active remote to null, but leaves the server in remotes.
  assert.deepEqual(await send({ type: "remote-off" }), { ok: true });
  assert.equal(store.remote, null);
  assert.deepEqual(store.remotes, [{ url: "https://server-a.test:8463/", token: "token-a" }]);
  const state2 = await send({ type: "state" });
  assert.equal(state2.remote, null);
  assert.deepEqual(state2.remotes, ["https://server-a.test:8463/"]);

  // 2. Pair a second server: both are remembered, and the new one becomes active.
  served["https://server-b.test:8463/api/pair"] = { status: 200, body: JSON.stringify({ token: "token-b" }) };
  const paired = await send({ type: "remote-pair", url: "https://server-b.test:8463/", code: "12345678" });
  assert.deepEqual(paired, { ok: true });
  assert.equal(store.remote.url, "https://server-b.test:8463/");
  assert.deepEqual(store.remotes.map((r) => r.url), ["https://server-a.test:8463/", "https://server-b.test:8463/"]);

  // 3. remote-select: switch back to server A.
  assert.deepEqual(await send({ type: "remote-select", url: "https://server-a.test:8463/" }), { ok: true });
  assert.equal(store.remote.url, "https://server-a.test:8463/");
  // An address not in the list is refused.
  assert.deepEqual(await send({ type: "remote-select", url: "https://unknown.test:8463/" }), { ok: false, why: "not-found" });
  assert.equal(store.remote.url, "https://server-a.test:8463/");

  // 4. remote-forget: the token goes only to its own server.
  served["https://server-a.test:8463/api/forget"] = { status: 200, body: JSON.stringify({ ok: true }) };
  served["https://server-b.test:8463/api/forget"] = { status: 200, body: JSON.stringify({ ok: true }) };
  const beforeFetches = fetched.length;
  assert.deepEqual(await send({ type: "remote-forget", url: "https://server-a.test:8463/" }), { ok: true });
  assert.equal(store.remote, null, "active server A cleared on forget");
  assert.deepEqual(store.remotes.map((r) => r.url), ["https://server-b.test:8463/"]);
  const forgetCalls = fetched.slice(beforeFetches).filter(([u]) => u.includes("api/forget"));
  assert.equal(forgetCalls.length, 1);
  assert.ok(forgetCalls[0][0].startsWith("https://server-a.test:8463/"), "token went only to server A");
  assert.equal(served["https://server-a.test:8463/api/forget"].calls?.[0]?.headers?.Authorization, "Bearer token-a");
  assert.equal(served["https://server-b.test:8463/api/forget"].calls, undefined, "server B never received forget");

  // 5. 401 pruning: a 401 from server B removes B and resets active B to null.
  store.remotes = [
    { url: "https://server-a.test:8463/", token: "token-a" },
    { url: "https://server-b.test:8463/", token: "token-b" },
  ];
  store.remote = { url: "https://server-b.test:8463/", token: "token-b" };
  served["https://server-b.test:8463/api/add"] = { status: 401, body: JSON.stringify({ error: "unauthorized" }) };
  listeners.determining({ id: 81, url: "https://dl.test/file.zip", filename: "file.zip" }, () => {});
  await settle();
  assert.deepEqual(store.remotes.map((r) => r.url), ["https://server-a.test:8463/"], "server B pruned on 401");
  assert.equal(store.remote, null, "active server B reset on 401");

  // 6. Race: a late 401 from server A while user already switched to B prunes A but keeps active B.
  store.remotes = [
    { url: "https://server-a.test:8463/", token: "token-a" },
    { url: "https://server-b.test:8463/", token: "token-b" },
  ];
  store.remote = { url: "https://server-a.test:8463/", token: "token-a" };
  let serverACalled;
  const serverACalledPromise = new Promise((resolve) => { serverACalled = resolve; });
  let finishLate401;
  served["https://server-a.test:8463/api/add"] = () => new Promise((resolve) => {
    serverACalled();
    finishLate401 = () => resolve({ status: 401, body: JSON.stringify({ error: "unauthorized" }) });
  });
  listeners.determining({ id: 82, url: "https://dl.test/file2.zip", filename: "file2.zip" }, () => {});
  await serverACalledPromise;
  assert.deepEqual(await send({ type: "remote-select", url: "https://server-b.test:8463/" }), { ok: true });
  assert.equal(store.remote?.url, "https://server-b.test:8463/");
  finishLate401();
  await settle();
  assert.deepEqual(store.remotes.map((r) => r.url), ["https://server-b.test:8463/"], "server A pruned on late 401");
  assert.equal(store.remote?.url, "https://server-b.test:8463/", "active server B kept after late 401 from A");

  // 7. Token mismatch: a late 401 with old token does not prune re-paired server A.
  store.remotes = [{ url: "https://server-a.test:8463/", token: "token-a-old" }];
  store.remote = { url: "https://server-a.test:8463/", token: "token-a-old" };
  let oldCalled;
  const oldCalledPromise = new Promise((resolve) => { oldCalled = resolve; });
  let finishOld401;
  served["https://server-a.test:8463/api/add"] = () => new Promise((resolve) => {
    oldCalled();
    finishOld401 = () => resolve({ status: 401, body: JSON.stringify({ error: "unauthorized" }) });
  });
  listeners.determining({ id: 83, url: "https://dl.test/file3.zip", filename: "file3.zip" }, () => {});
  await oldCalledPromise;
  store.remotes = [{ url: "https://server-a.test:8463/", token: "token-a-new" }];
  store.remote = { url: "https://server-a.test:8463/", token: "token-a-new" };
  finishOld401();
  await settle();
  assert.deepEqual(store.remotes, [{ url: "https://server-a.test:8463/", token: "token-a-new" }], "re-paired server A kept");
  assert.deepEqual(store.remote, { url: "https://server-a.test:8463/", token: "token-a-new" });

  ok("another MDM: multiple servers, migration, switching, forget, and 401 pruning");
}
// Another MDM chosen (#157): only a download becomes one there (its api/add), each once; every
// other message is this computer's MDM's or nobody's, and no remote call. The video button's
// "may it show here" went to api/add too: pointing at videos added the page to the other MDM's
// list every few seconds. With and without an MDM on this computer to ask.
for (const here of [true, false]) {
  const clock = { t: Date.now() };
  class FakeDate extends Date {
    static now() {
      return clock.t;
    }
  }
  const film = "https://tube.test/watch?v=1";
  const tab = { id: 5, index: 2, url: film, title: "A film - Tube", incognito: false };
  const { api, calls, listeners, store } = fakeApi({ firefox: false, host: here, tabs: { 5: tab } });
  load(api, false, { Date: FakeDate });
  await settle();
  const R = "https://server.test:8463/";
  store.remotes = [{ url: R, token: "k" }];
  store.remote = { url: R, token: "k" };
  served = {
    [`${R}api/add`]: { status: 200, body: JSON.stringify({ ok: true }) },
    [`${R}api/act`]: { status: 200, body: JSON.stringify({ done: [4] }) },
  };
  // What reached the other MDM since `from`: [path, what was sent].
  const remoteCalls = (from) =>
    fetched.slice(from).filter(([u]) => u.startsWith(R)).map(([u]) => {
      const path = u.slice(R.length);
      const opts = ((served[u] && served[u].calls) || []).shift();
      const body = opts ? JSON.parse(opts.body) : null;
      return [path, path === "api/add" ? body.url : body];
    });
  const page = { id: "ours", frameId: 0, url: film, tab };
  const popup = { id: "ours", url: "chrome-extension://ours/popup.html" };
  const send = (m, sender) => new Promise((r) => listeners.message(m, sender, (v) => r(JSON.parse(JSON.stringify(v ?? null)))));
  const table = [
    // The video button: its question, its menu's look-ups, its other buttons; none a download.
    ["panel", () => send({ type: "panel" }, page), []],
    ["video-lookup", () => send({ type: "video-lookup", src: "https://cdn.test/v/clip.mp4", url: film }, page), []],
    ["video-poll", () => send({ type: "video-poll", token: "t1" }, page), []],
    ["video-pick", () => send({ type: "video-pick", token: "t1", choice: 0 }, page), []],
    ["video-played", () => send({ type: "video-played", played: { duration: 60 } }, page), []],
    ["show-download", () => send({ type: "show-download", address: "https://cdn.test/v/clip.mp4" }, page), []],
    ["show-site", () => send({ type: "show-site" }, page), []],
    ["options", () => send({ type: "options" }, page), []],
    ["get-mdm", () => send({ type: "get-mdm" }, page), []],
    ["open-post", () => send({ type: "open-post", url: "https://tube.test/p/1" }, page), []],
    ["rules", () => send({ type: "rules" }, page), []],
    ["bypass", () => send({ type: "bypass", url: "https://x.test/a.zip" }, page), []],
    ["drive-frame-pointer", () => send({ type: "drive-frame-pointer" }, page), []],
    // The popup's: its state, its switches, its media list; a download's button goes to the
    // other MDM's own api/act.
    ["state", () => send({ type: "state" }, popup), []],
    ["pause", () => send({ type: "pause", paused: false }, popup), []],
    ["exclude-site", () => send({ type: "exclude-site", host: "tube.test" }, popup), []],
    ["include-site", () => send({ type: "include-site", host: "tube.test" }, popup), []],
    ["site-excluded", () => send({ type: "site-excluded", host: "tube.test" }, popup), []],
    ["open-app", () => send({ type: "open-app" }, popup), []],
    ["open-options", () => send({ type: "open-options" }, popup), []],
    ["media", () => send({ type: "media", tab: 5 }, popup), []],
    ["download-act", () => send({ type: "download-act", act: "pause", id: 4 }, popup), [["api/act", { action: "pause", ids: [4] }]]],
    // Downloads: the button's click (Download video), the browser's own download, the right-click
    // menu's link, its player and a stream's manifest. Each one api/add, of its address.
    ["video", () => send({ type: "video", src: "https://cdn.test/v/clip.mp4", url: film, title: "A film" }, page), [["api/add", film]]],
    ["download", () => (listeners.determining({ id: 91, url: "https://dl.test/f.zip", filename: "f.zip" }, () => {}), settle()), [["api/add", "https://dl.test/f.zip"]]],
    ["menu link", () => listeners.menu({ menuItemId: "mdm-link", linkUrl: "https://dl.test/g.zip", pageUrl: film }, tab), [["api/add", "https://dl.test/g.zip"]]],
    ["menu all links", () => listeners.menu({ menuItemId: "mdm-all", pageUrl: film }, tab), [["api/add", "https://x/1.zip"], ["api/add", "https://x/2.zip"]]],
    ["menu selected links", () => listeners.menu({ menuItemId: "mdm-selected", pageUrl: film }, tab), [["api/add", "https://x/1.zip"], ["api/add", "https://x/2.zip"]]],
    ["menu player", () => listeners.menu({ menuItemId: "mdm-link", mediaType: "video", srcUrl: "blob:https://tube.test/1", frameId: 0, pageUrl: film }, tab), [["api/add", film]]],
    ["menu stream", () => listeners.menu({ menuItemId: "mdm-link", linkUrl: "https://cdn.test/s/a.m3u8", pageUrl: film }, tab), [["api/add", film]]],
  ];
  for (const [kind, act, want] of table) {
    const from = fetched.length;
    await act();
    await settle();
    assert.deepEqual(remoteCalls(from), want, `${kind}, ${here ? "an MDM here too" : "no MDM here"}`);
  }
  // Regression: pointing at videos for a while (the page asks again every few seconds, each
  // answer kept PANEL_KEEP_MS) never adds anything to the other MDM; the button shows, as this
  // computer's Options say, or as they are at first when there's no MDM here to ask.
  clock.t += 6000;
  const from = fetched.length;
  const asked = natives(calls).filter((m) => m.panel).length;
  for (let i = 0; i < 5; i++) {
    assert.deepEqual(await send({ type: "panel" }, page), { on: true, compact: false });
    clock.t += 6000;
  }
  assert.deepEqual(remoteCalls(from), [], "the panel question never reaches the other MDM");
  assert.equal(natives(calls).filter((m) => m.panel).length - asked, here ? 5 : 0, "asked of this computer's MDM, when there is one");
  // A site this computer's Options keep the button off: off with another MDM chosen too.
  if (here) {
    const off = fakeApi({ firefox: false, panelOn: false });
    load(off.api, false);
    await settle();
    Object.assign(off.store, { remotes: [{ url: R, token: "k" }], remote: { url: R, token: "k" } });
    assert.deepEqual(await new Promise((r) => off.listeners.message({ type: "panel" }, page, (v) => r(JSON.parse(JSON.stringify(v))))), { on: false, compact: false });
  }
  // Only the kinds a download is may become one there, and nothing else calls the remote's
  // api/add.
  assert.ok(/const REMOTE_ADD = new Set\(\["file", "video", "links"\]\);/.test(code), "the whitelist");
  assert.equal((code.match(/"api\/add"/g) || []).length, 1, "api/add sent from one place");
  assert.equal((code.match(/remoteSend\(/g) || []).length, 2, "remoteSend called from `download` only");
  ok(`another MDM: only downloads reach its api/add, the button's question never (${here ? "an MDM here too" : "no MDM here"})`);
}
// Back to this computer: the same downloads and questions as before, all to its MDM.
{
  const film = "https://tube.test/watch?v=1";
  const tab = { id: 5, index: 2, url: film, title: "A film - Tube", incognito: false };
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs: { 5: tab } });
  load(api, false);
  await settle();
  const from = fetched.length;
  const page = { id: "ours", frameId: 0, url: film, tab };
  const send = (m) => new Promise((r) => listeners.message(m, page, r));
  await send({ type: "panel" });
  await send({ type: "video", src: "https://cdn.test/v/clip.mp4", url: film, title: "A film" });
  listeners.determining({ id: 92, url: "https://dl.test/f.zip", filename: "f.zip" }, () => {});
  await settle();
  await listeners.menu({ menuItemId: "mdm-all", pageUrl: film }, tab);
  await settle();
  const sent = natives(calls);
  assert.deepEqual(
    sent.map((m) => [m.panel ? "panel" : m.video ? "video" : m.links ? "links" : "file", m.url || m.links]),
    [["panel", film], ["video", film], ["file", "https://dl.test/f.zip"], ["links", ["https://x/1.zip", "https://x/2.zip"]]],
  );
  assert.deepEqual(fetched.slice(from).filter(([u]) => /\/api\//.test(u)), [], "nothing to any remote control");
  ok("this computer: the button's question, Download video and a download go to its MDM");
}
// Another MDM: apply the file type list to the decoded filename, but send the untouched link.
{
  const links = ["file%2Ezip?x=.html", "book.p%64f", "bad%ZZ.zip", "page.html?f=.zip", "file%252Ezip"].map((s) => "https://x.test/" + s);
  const server = "https://server-test.test:8463/";
  for (const types of ["ZIP PDF", ""]) {
    const { api, listeners, store } = fakeApi({ firefox: false, types, pageLinks: links });
    load(api, false);
    await settle();
    store.remote = { url: server, token: "token-test" };
    const sent = [];
    served[server + "api/add"] = (opts) => {
      sent.push(JSON.parse(opts.body).url);
      return { status: 200, body: { ok: true } };
    };
    await listeners.menu({ menuItemId: "mdm-all", pageUrl: "https://x.test/" }, { id: 7 });
    assert.deepEqual(sent, types ? links.slice(0, 3) : [], "respect the configured list, even when empty");
  }
  ok("#1596: remote links use the actual file type list and preserve encoded URLs");
}

// Another MDM: remote links capped, filtered, notice reported, early stop on unreachable, 401 unpair, and file without url.
{
  const film = "https://tube.test/watch?v=1";
  const tab = { id: 5, index: 2, url: film, title: "A film - Tube", incognito: false };
  const R = "https://server-test.test:8463/";

  // 1. List over the cap: 105 capturable files + 5 non-matching links = 110 total.
  // Exactly 100 links sent, 10 left out, and the notice reports the cut.
  {
    const manyLinks = [];
    for (let i = 0; i < 105; i++) manyLinks.push(`https://x/file${i}.zip`);
    manyLinks.push("https://x/page.html", "https://x/about", "https://x/contact", "https://x/home.php", "https://x/index");
    const { api, calls, listeners, store } = fakeApi({ firefox: false, pageLinks: manyLinks, tabs: { 5: tab } });
    load(api, false);
    await settle();
    store.remotes = [{ url: R, token: "token-test" }];
    store.remote = { url: R, token: "token-test" };
    served[`${R}api/add`] = { status: 200, body: JSON.stringify({ ok: true }) };
    const from = fetched.length;
    await listeners.menu({ menuItemId: "mdm-all", pageUrl: film }, tab);
    await settle();
    const adds = fetched.slice(from).filter(([u]) => u.includes("api/add"));
    assert.equal(adds.length, 100, "capped at 100 remote links");
    assert.equal(store.status.notice, "Links sent: 100, 10 left out");
    assert.ok(calls.some((c) => c[0] === "badge" && c[1] === ""), "badge count left out on remote send");
    assert.ok(calls.some((c) => c[0] === "title" && c[1] === "Links sent: 100, 10 left out"), "title shows notice");
    // Nice to have: cookies not read for remote MDM
    assert.equal(calls.filter((c) => c[0] === "cookies").length, 0, "cookies omitted for remote links");
  }

  // 2. Server that refuses some links: partial result.
  {
    const fourLinks = ["https://x/a.zip", "https://x/b.zip", "https://x/c.zip", "https://x/d.zip"];
    const { api, calls, listeners, store } = fakeApi({ firefox: false, pageLinks: fourLinks, tabs: { 5: tab } });
    load(api, false);
    await settle();
    store.remotes = [{ url: R, token: "token-test" }];
    store.remote = { url: R, token: "token-test" };
    served[`${R}api/add`] = (opts) => {
      const b = JSON.parse(opts.body);
      if (b.url.endsWith("b.zip") || b.url.endsWith("d.zip")) {
        return { status: 400, body: JSON.stringify({ error: "duplicate" }) };
      }
      return { status: 200, body: JSON.stringify({ ok: true }) };
    };
    await listeners.menu({ menuItemId: "mdm-all", pageUrl: film }, tab);
    await settle();
    assert.equal(store.status.notice, "Links sent: 2, refused: 2");
    assert.ok(calls.some((c) => c[0] === "badge" && c[1] === ""), "badge count left out on partial send");
    assert.ok(calls.some((c) => c[0] === "title" && c[1] === "Links sent: 2, refused: 2"), "title shows notice");
  }

  // 3. Unreachable server (status 0): stops on the very first link and reports unreachable.
  {
    const tenLinks = [];
    for (let i = 0; i < 10; i++) tenLinks.push(`https://x/item${i}.zip`);
    const { api, calls, listeners, store } = fakeApi({ firefox: false, pageLinks: tenLinks, tabs: { 5: tab } });
    const ctx = load(api, false);
    await settle();
    store.remotes = [{ url: R, token: "token-test" }];
    store.remote = { url: R, token: "token-test" };
    served[`${R}api/add`] = () => { throw new TypeError("Failed to fetch"); };
    const from = fetched.length;
    await listeners.menu({ menuItemId: "mdm-all", pageUrl: film }, tab);
    await settle();
    const adds = fetched.slice(from).filter(([u]) => u.includes("api/add"));
    assert.equal(adds.length, 1, "stops immediately on first status 0");
    assert.equal(store.status.remoteWhy, "unreachable");
    assert.equal(store.status.notice, "Server not reached");
    assert.ok(calls.some((c) => c[0] === "badge" && c[1] === "!"), "badge shows !");

    // A later send that works (single or batch) clears "unreachable" and the "!" badge
    served[`${R}api/add`] = { status: 200, body: JSON.stringify({ ok: true }) };
    await listeners.menu({ menuItemId: "mdm-all", pageUrl: film }, tab);
    await settle();
    assert.equal(store.status.remoteWhy, null, "unreachable cleared by later successful send");
    assert.ok(calls.some((c) => c[0] === "badge" && c[1] === ""), "badge ! cleared");

    // Expired notice (after 10s) dropped by showStatus
    await ctx.noteLinksNotice({ sent: 5, refused: 0, leftOut: 0 });
    const s = await ctx.readStatus();
    s.at = Date.now() - 11000;
    store.status.at = Date.now() - 11000;
    await ctx.showStatus();
    await settle();
    assert.equal(store.status.notice, "", "notice dropped after 10s");
  }

  // 4. 401 unpair halfway through list: stops loop and unpairs.
  {
    const fiveLinks = ["https://x/1.zip", "https://x/2.zip", "https://x/3.zip", "https://x/4.zip", "https://x/5.zip"];
    const { api, listeners, store } = fakeApi({ firefox: false, pageLinks: fiveLinks, tabs: { 5: tab } });
    load(api, false);
    await settle();
    store.remotes = [{ url: R, token: "token-test" }];
    store.remote = { url: R, token: "token-test" };
    let callsCount = 0;
    served[`${R}api/add`] = () => {
      callsCount++;
      if (callsCount === 1) return { status: 200, body: JSON.stringify({ ok: true }) };
      return { status: 401, body: JSON.stringify({ error: "unauthorized" }) };
    };
    await listeners.menu({ menuItemId: "mdm-all", pageUrl: film }, tab);
    await settle();
    assert.equal(callsCount, 2, "stops on 401 at second link");
    assert.equal(store.remote, null, "active server cleared on 401");
  }

  // 5. File message without a url with a server chosen goes to this computer's MDM.
  {
    const { api, calls, store } = fakeApi({ firefox: false, tabs: { 5: tab } });
    const ctx = load(api, false);
    await settle();
    store.remotes = [{ url: R, token: "token-test" }];
    store.remote = { url: R, token: "token-test" };
    const from = fetched.length;
    await ctx.download("file", { file: true });
    await settle();
    assert.equal(fetched.slice(from).filter(([u]) => u.includes("api/add")).length, 0, "nothing to remote");
    const nativeFiles = natives(calls).filter((m) => m.file);
    assert.equal(nativeFiles.length, 1, "sent to this computer's MDM");

    // Notice dropped at next download, singular for 1 link
    await ctx.noteLinksNotice({ sent: 1, refused: 0, leftOut: 0 });
    assert.equal(store.status.notice, "Links sent: 1", "holds for 1 link");
    await ctx.noteLinksNotice({ sent: 10, refused: 0, leftOut: 0 });
    assert.equal(store.status.notice, "Links sent: 10");
    await ctx.download("file", { file: true });
    await settle();
    assert.equal(store.status.notice, "", "notice dropped at next download");

    // Switching back to This computer clears remote unreachable and does not leak
    await ctx.noteLinksNotice({ sent: 0, refused: 0, leftOut: 0, why: "unreachable" });
    assert.equal(store.status.remoteWhy, "unreachable");
    await ctx.remoteOff();
    await settle();
    assert.equal(store.status.remoteWhy, null, "remoteWhy cleared on remoteOff");
    assert.equal(store.status.why, null, "this computer why untouched");
  }

  delete served[`${R}api/add`];
  ok("another MDM: remote links capped, filtered, notice reported, early stop on unreachable, 401 unpair, and file without url");
}
// Safari has no downloads API: the extension still starts, and a link page.js holds (a file type
// Options lists) is offered to the app as a browser's download is; the app taking it is told to
// page.js, which lets the click go on when it isn't.
{
  const { api, calls, listeners } = fakeApi({ firefox: true, safari: true });
  load(api, true);
  const send = (m, sender) => new Promise((r) => listeners.message(m, sender, (v) => r(JSON.parse(JSON.stringify(v)))));
  const sender = { id: "ours", frameId: 0, url: "https://page.test/", tab: { id: 3, url: "https://page.test/dl", incognito: false } };
  assert.deepEqual(await send({ type: "link", url: "https://x.test/files/a.zip" }, sender), { taken: true });
  const m = natives(calls)[0];
  assert.deepEqual([m.url, m.filename, m.referrer, m.cookies], ["https://x.test/files/a.zip", "a.zip", "https://page.test/dl", "sid=1"]);
  assert.ok(!("explicit" in m), "Options' rules apply, as for the browser's own downloads");
  // Not a listed type: the click goes on, and MDM's log hears why.
  calls.length = 0;
  assert.deepEqual(await send({ type: "link", url: "https://x.test/page.html" }, sender), { taken: false });
  await settle();
  assert.deepEqual(natives(calls), []);
  assert.deepEqual(notices(calls), [{ why: "file-type", name: "page.html", site: "x.test" }]);
  // A `download` name (page.js sends it) decides the type and names the file.
  calls.length = 0;
  assert.deepEqual(await send({ type: "link", url: "https://x.test/dl?id=4", name: "b.iso" }, sender), { taken: true });
  assert.equal(natives(calls)[0].filename, "b.iso");
  // An address's own name reaches the app readable, not percent-encoded.
  calls.length = 0;
  assert.deepEqual(await send({ type: "link", url: "https://x.test/f/My%20Report.zip?x=1" }, sender), { taken: true });
  assert.equal(natives(calls)[0].filename, "My Report.zip");
  calls.length = 0;
  assert.deepEqual(await send({ type: "link", url: "https://x.test/f/bad%ZZ.zip" }, sender), { taken: true });
  assert.equal(natives(calls)[0].filename, "bad%ZZ.zip", "not percent-encoding: left as it is");
  // page.js's "rules" at a page's start: fresh ones aren't asked for again, and the answer
  // carries them so the page can learn them directly.
  calls.length = 0;
  const freshRules = await send({ type: "rules" }, sender);
  assert.equal(freshRules.ok, true);
  assert.equal(freshRules.rules.bypassKey, "Alt");
  await settle();
  assert.deepEqual(natives(calls), []);
  // A PDF is the browser's own to open unless Options say to take such files too.
  const closed = fakeApi({ firefox: true, safari: true, rules: { opened: false } });
  load(closed.api, true);
  const closedAsk = (m) => new Promise((r) => closed.listeners.message(m, sender, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await closedAsk({ type: "link", url: "https://x.test/d.pdf" }, sender), { taken: false });
  assert.deepEqual(await closedAsk({ type: "link", url: "https://x.test/d%2Epdf?x=.zip" }), { taken: false });
  const zip = "https://x.test/d%2Ez%69p?x=.pdf";
  assert.deepEqual(await closedAsk({ type: "link", url: zip }), { taken: true });
  assert.deepEqual(natives(closed.calls).map((m) => [m.url, m.filename]), [[zip, "d.zip"]]);
  assert.deepEqual(await closedAsk({ type: "link", url: "https://x.test/d.zip" }, sender), { taken: true });
  // The app says no: the click goes on.
  const refused = fakeApi({ firefox: true, safari: true, reply: { ok: false } });
  load(refused.api, true);
  const ask = (m, sender) => new Promise((r) => refused.listeners.message(m, sender, (v) => r(JSON.parse(JSON.stringify(v)))));
  assert.deepEqual(await ask({ type: "link", url: "https://x.test/b.iso" }, sender), { taken: false });
  // Alt held: the browser's own (page.js sends `bypass`).
  await ask({ type: "bypass", url: "https://x.test/c.zip" }, sender);
  assert.deepEqual(await ask({ type: "link", url: "https://x.test/c.zip" }, sender), { taken: false });
  ok("Safari: no downloads API; a held link is offered to the app, else the click goes on");
}

// page.js, in a page: Safari holds a plain click on a link to a listed file type, tells the app,
// and (when it isn't taken) clicks again; Alt and other types are never held.
{
  const pageCode = readText("../../extension/page.js");
  const run = async ({ safari, firefox, taken, types = "ZIP ISO R0*", capture = true, torrents = true, rules: customRules, mdmDebug = false, Date: FakeDate } = {}) => {
    const sent = [];
    const logs = [];
    const handlers = {};
    let onStorage = null;
    class Element {
      constructor(href, attrs = {}) {
        Object.assign(this, { href, attrs });
        this.clicks = 0;
      }
      closest() {
        return this;
      }
      getAttribute(n) {
        return this.attrs[n] || "";
      }
      click() {
        this.dispatchEvent(new MouseEvent("click", {}));
      }
      dispatchEvent(ev) {
        this.clicks++;
        this.again = ev;
        const plain = { type: "click", button: 0, isTrusted: false, target: this, preventDefault() {} };
        handlers.click(plain);
        handlers["click:bubble"](plain);
      }
    }
    class MouseEvent {
      constructor(type, init) {
        Object.assign(this, { type }, init);
      }
    }
    const stored = { rules: customRules === undefined ? { types, capture, torrents } : customRules, mdmDebug };
    const focusState = { focused: true };
    const document = { visibilityState: "visible", hasFocus: () => focusState.focused };
    let pollFocus = null;
    const api = {
      runtime: {
        id: "ours",
        getManifest: () => (safari ? { browser_specific_settings: { safari: {} } } : {}),
        getURL: (p) => (firefox ? "moz-extension://5d0c/" : safari ? "safari-web-extension://5d0c/" : "chrome-extension://ours/") + p,
        sendMessage: async (m) =>
          (sent.push(JSON.parse(JSON.stringify(m))),
          m.type === "link" || m.type === "magnet" ? { taken } : m.type === "rules" ? { ok: true, rules: stored.rules } : { ok: true }),
      },
      storage: { local: { get: async () => stored }, onChanged: { addListener: (f) => (onStorage = f), removeListener() {} } },
    };
    vm.runInNewContext(pageCode, {
      browser: api,
      Element,
      MouseEvent,
      URL,
      Promise,
      console: { log: (...a) => logs.push(JSON.stringify(a)) },
      ...(FakeDate ? { Date: FakeDate } : {}),
      document,
      setTimeout,
      setInterval: (f) => ((pollFocus = f), 1),
      clearInterval: () => (pollFocus = null),
      // The capture listeners by the event's name, the bubbling ones as "name:bubble".
      addEventListener: (n, f, capture) => (handlers[capture ? n : `${n}:bubble`] = f),
      removeEventListener() {},
    });
    await settle();
    // Delete isn't on mouse events: page.js hears the keys themselves. `blur` and a hidden tab
    // clear it when no keyup reaches the page. `isTrusted` false: an event the page dispatched.
    const keyDown = (which = "Delete", isTrusted = true) => handlers.keydown({ key: which, isTrusted });
    const keyUp = (which = "Delete", isTrusted = true) => handlers.keyup({ key: which, isTrusted });
    // A person's click: the button pressed, then the click going down to the link (capture) and
    // back up to the window (`page`: what the page's own listener does with it on the way).
    const click = (href, extra = {}, attrs, page = () => {}) => {
      const { deleteKey, ...keys } = extra;
      if (deleteKey) keyDown(deleteKey === true ? "Delete" : deleteKey);
      const a = new Element(href, attrs);
      const e = { type: "click", button: 0, isTrusted: true, altKey: false, target: a, defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, ...keys };
      handlers.pointerdown({ ...e, type: "pointerdown" });
      handlers.click(e);
      // `false`: the page stopped the click, so it never reaches the window again.
      if (page(e) !== false) handlers["click:bubble"](e);
      if (deleteKey) keyUp(deleteKey === true ? "Delete" : deleteKey);
      return { a, e };
    };
    const blur = (isTrusted = true) => handlers.blur({ isTrusted });
    const focus = (isTrusted = true) => handlers.focus({ isTrusted });
    // The tab hidden or shown, as `visibilitychange` says it.
    const visibility = (state, isTrusted = true) => {
      document.visibilityState = state;
      handlers.visibilitychange({ isTrusted });
    };
    const pointerDown = (isTrusted = true) => handlers.pointerdown({ type: "pointerdown", button: 0, isTrusted });
    const changeRules = (next) => {
      const old = stored.rules;
      stored.rules = next;
      if (onStorage) onStorage({ rules: { oldValue: old, newValue: next } }, "local");
    };
    // The rules the background would answer with, changed without a storage event.
    const setRules = (next) => {
      stored.rules = next;
    };
    const setFocus = (focused) => {
      focusState.focused = focused;
    };
    const poll = () => {
      if (pollFocus) pollFocus();
    };
    const polling = () => pollFocus !== null;
    return { blur, changeRules, click, focus, keyDown, keyUp, logs, pointerDown, polling, poll, sent, setFocus, setRules, settle, visibility };
  };
  let t = await run({ safari: true, taken: true });
  let { a, e } = t.click("https://x.test/f/a.zip");
  await t.settle();
  assert.ok(e.defaultPrevented && a.clicks === 0);
  // At the page's start it has the rules refreshed when old (Safari's background sees no downloads).
  assert.deepEqual(t.sent, [{ type: "rules" }, { type: "plain-click", url: "https://x.test/f/a.zip" }, { type: "link", url: "https://x.test/f/a.zip" }]);
  // The address's last name is decoded once for the type. The request keeps the exact link.
  const encoded = "https://x.test/f/Report%2Ez%69p?file=page.html#part";
  assert.ok(t.click(encoded).e.defaultPrevented, "encoded dot and extension");
  assert.deepEqual(t.sent.at(-1), { type: "link", url: encoded });
  assert.ok(t.click("https://x.test/%ZZ/a.%7Aip").e.defaultPrevented, "only decode the last name");
  assert.ok(t.click("https://x.test/f/bad%ZZ.zip").e.defaultPrevented, "malformed escape stays literal");
  assert.ok(!t.click("https://x.test/f/a%252Ezip").e.defaultPrevented, "no second decode");
  assert.ok(!t.click(encoded, {}, { download: "literal%2Ezip" }).e.defaultPrevented, "download names are literal");
  // R0* is a wildcard; the type is the last name's, the query is not part of it.
  ({ e } = t.click("https://x.test/f/a.r07?x=1.html"));
  assert.ok(e.defaultPrevented);
  ({ e } = t.click("https://x.test/f/page.html"));
  assert.ok(!e.defaultPrevented, "not a listed type");
  // Alt (Option): never held; Safari's own Option+click (a save of the link) is stopped and the
  // link followed as a plain click once the background has it, not held either (#1494).
  const links = () => t.sent.filter((m) => m.type === "link").length;
  const before = links();
  ({ a, e } = t.click("https://x.test/f/a.zip", { altKey: true }));
  assert.ok(e.defaultPrevented && a.clicks === 0, "Alt: the browser's, not held");
  await t.settle();
  assert.ok(a.clicks === 1 && !a.again.altKey, "Safari: followed as a plain click");
  assert.equal(links(), before, "the click followed isn't held");
  assert.ok(t.sent.slice(-2).every((m) => m.type === "bypass" && m.url === "https://x.test/f/a.zip"));
  ({ e } = t.click("https://x.test/dl?id=4", {}, { download: "b.iso" }));
  assert.ok(e.defaultPrevented, "a download attribute names the type");
  assert.deepEqual(t.sent.at(-1), { type: "link", url: "https://x.test/dl?id=4", name: "b.iso" }, "and is sent with it");
  ({ e } = t.click("https://x.test/f/a.zip", { button: 1 }));
  assert.ok(!e.defaultPrevented, "only the primary button");
  // The app doesn't take it: the same link is clicked again, untrusted, and let through.
  t = await run({ safari: true, taken: false });
  ({ a, e } = t.click("https://x.test/f/a.zip"));
  await t.settle();
  assert.ok(e.defaultPrevented && a.clicks === 1, "clicked again");
  // Cmd held (a new tab): the click let through holds it too.
  ({ a } = t.click("https://x.test/f/a.zip", { metaKey: true, shiftKey: false, ctrlKey: false }));
  await t.settle();
  assert.ok(a.clicks === 1 && a.again.metaKey === true && a.again.bubbles, "Cmd kept");
  assert.equal(t.sent.filter((m) => m.type === "link").length, 2, "the clicks let through are not held");
  // Capture off in Options, or another browser: nothing held.
  t = await run({ safari: true, taken: true, capture: false });
  assert.ok(!t.click("https://x.test/f/a.zip").e.defaultPrevented);
  t = await run({ safari: false, taken: true });
  assert.ok(!t.click("https://x.test/f/a.zip").e.defaultPrevented, "Chrome and Firefox take it from the downloads API");
  // #332, #1494: Alt (Option on a Mac) on a link, in every browser. Chromium would save the link
  // without opening it at the click (a bot check's page, "Just a moment...", saved instead of
  // run), Firefox does nothing with it (or saves it, with browser.altClickSave): the browser's
  // own handling is stopped, and once the background has it the link is followed as a plain
  // click (one click, not trusted, without Alt), so its page opens in the tab and its check runs.
  for (const firefox of [false, true]) {
    const who = firefox ? "Firefox" : "Chromium";
    t = await run({ firefox, taken: true });
    ({ a, e } = t.click("https://x.test/go?f=a", { altKey: true }));
    assert.ok(e.defaultPrevented && a.clicks === 0, `${who}: not before the background has it`);
    await t.settle();
    assert.ok(a.clicks === 1 && !a.again.altKey && a.again.isTrusted !== true, `${who}: followed`);
    assert.deepEqual(t.sent.slice(0, 2), [{ type: "bypass", url: "https://x.test/go?f=a", press: true }, { type: "bypass", url: "https://x.test/go?f=a" }], `${who}: at the press, and the click`);
    assert.ok(t.sent.every((m) => m.type === "bypass" && m.url === "https://x.test/go?f=a"));
    // A link with a `download` name: followed the same way (the browser then downloads it under
    // that name, as a plain click does).
    ({ a, e } = t.click("https://x.test/dl?id=5", { altKey: true }, { download: "c.iso" }));
    await t.settle();
    assert.ok(e.defaultPrevented && a.clicks === 1 && !a.again.altKey, `${who}: a download link`);
    // A link the page's own script took, Alt with Shift, Cmd or Ctrl (a new window, a new tab),
    // the middle button: left as they are (said, so their download stays the browser's).
    ({ a, e } = t.click("https://x.test/go?f=b", { altKey: true }, undefined, (ev) => ev.preventDefault()));
    await t.settle();
    assert.equal(a.clicks, 0, `${who}: the page's script`);
    for (const keys of [{ shiftKey: true }, { metaKey: true }, { ctrlKey: true }, { button: 1 }]) {
      ({ a, e } = t.click("https://x.test/go?f=c", { altKey: true, ...keys }));
      await t.settle();
      assert.ok(!e.defaultPrevented && a.clicks === 0, `${who}: ${JSON.stringify(keys)}`);
      assert.deepEqual(t.sent.at(-1), { type: "bypass", url: "https://x.test/go?f=c" });
    }
    // Without Alt the click is the browser's own, and said to be a plain one.
    const said = t.sent.length;
    ({ a, e } = t.click("https://x.test/f/a.zip"));
    await t.settle();
    assert.ok(!e.defaultPrevented && a.clicks === 0, `${who}: a plain click`);
    assert.deepEqual(t.sent.slice(said), [{ type: "plain-click", url: "https://x.test/f/a.zip" }], `${who}: said once, as plain`);
  }
  ok("Safari: page.js holds a click on a listed file type, never Alt or other types; #332, #1494: Alt said at the press, the link followed in every browser");

  // Options → General → Keys: another key is the one that leaves a link's download to the
  // browser; Alt is then the browser's own, like any other modifier.
  t = await run({ firefox: false, taken: true, rules: { types: "ZIP ISO R0*", capture: true, torrents: true, bypassKey: "Ctrl" } });
  ({ a, e } = t.click("https://x.test/go?f=k", { ctrlKey: true }));
  assert.ok(!e.defaultPrevented && a.clicks === 0, "Ctrl: the browser's own click (a new tab), not stopped");
  await t.settle();
  assert.deepEqual(t.sent.slice(0, 2), [{ type: "bypass", url: "https://x.test/go?f=k", press: true }, { type: "bypass", url: "https://x.test/go?f=k" }], "said at the press and the click");
  // A plain click on the same link cancels the bypass still pending on it.
  ({ a, e } = t.click("https://x.test/go?f=k"));
  await t.settle();
  assert.deepEqual(t.sent.at(-1), { type: "plain-click", url: "https://x.test/go?f=k" }, "a plain click cancels the pending bypass");
  // Ctrl with another modifier opens a tab or window: that is the browser's own, but said.
  for (const keys of [{ shiftKey: true }, { metaKey: true }, { altKey: true }, { button: 1 }]) {
    ({ a, e } = t.click("https://x.test/go?f=m", { ctrlKey: true, ...keys }));
    await t.settle();
    assert.ok(!e.defaultPrevented && a.clicks === 0, `Ctrl with ${JSON.stringify(keys)}`);
    assert.deepEqual(t.sent.at(-1), { type: "bypass", url: "https://x.test/go?f=m" });
  }
  // Alt on its own is now one of the browser's modifiers: no bypass is said.
  const said = t.sent.length;
  ({ a, e } = t.click("https://x.test/f/a.zip", { altKey: true }));
  await t.settle();
  assert.ok(!e.defaultPrevented && a.clicks === 0 && t.sent.length === said, "Alt is no longer the bypass key");
  // A magnet link clicked with Ctrl is the browser's, as one clicked with Alt is by default.
  const magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Show";
  t = await run({ firefox: false, taken: true, torrents: true, rules: { types: "ZIP ISO R0*", capture: true, torrents: true, bypassKey: "Ctrl" } });
  ({ a, e } = t.click(magnet, { ctrlKey: true }));
  await t.settle();
  assert.ok(!e.defaultPrevented && a.clicks === 0 && !t.sent.some((m) => m.type === "magnet"), "Ctrl + magnet is left to the browser");
  ({ a, e } = t.click(magnet));
  await t.settle();
  assert.deepEqual(t.sent.at(-1), { type: "magnet", url: magnet }, "a plain click still goes to MDM");
  ok("Options' bypass key: Ctrl leaves the link to the browser and keeps the browser's own click; Alt no longer does; magnets follow it");

  // Delete is not a mouse-event modifier: page.js hears it on keydown, keeps it until keyup or a
  // lost focus, and uses it in place of the old Cmd choice.
  t = await run({ firefox: false, taken: true, rules: { types: "ZIP ISO R0*", capture: true, torrents: true, bypassKey: "Delete" } });
  ({ a, e } = t.click("https://x.test/go?f=d", { deleteKey: true }));
  assert.ok(!e.defaultPrevented && a.clicks === 0, "Delete: the browser's own click, not stopped");
  await t.settle();
  assert.deepEqual(t.sent.slice(0, 2), [{ type: "bypass", url: "https://x.test/go?f=d", press: true }, { type: "bypass", url: "https://x.test/go?f=d" }], "said at the press and the click");
  // `Del` (the key's other label) works too.
  ({ a, e } = t.click("https://x.test/go?f=del", { deleteKey: "Del" }));
  await t.settle();
  assert.ok(!e.defaultPrevented && t.sent.filter((m) => m.url === "https://x.test/go?f=del").length >= 2, "Del: the same key");
  // Delete with Ctrl (a new tab) is the browser's own, but still said.
  for (const keys of [{ ctrlKey: true }, { metaKey: true }, { altKey: true }, { shiftKey: true }, { button: 1 }]) {
    ({ a, e } = t.click("https://x.test/go?f=o", { deleteKey: true, ...keys }));
    await t.settle();
    assert.ok(!e.defaultPrevented && a.clicks === 0, `Delete with ${JSON.stringify(keys)}`);
    assert.deepEqual(t.sent.at(-1), { type: "bypass", url: "https://x.test/go?f=o" });
  }
  // Losing focus while Delete is down clears it: no stuck bypass on the next click.
  const beforeHold = t.sent.filter((m) => m.type === "bypass").length;
  t.keyDown("Delete");
  t.blur();
  ({ a, e } = t.click("https://x.test/go?f=blur"));
  await t.settle();
  assert.ok(
    !e.defaultPrevented && a.clicks === 0 && t.sent.filter((m) => m.type === "bypass").length === beforeHold,
    "blur clears Delete",
  );
  // A magnet link clicked with Delete is left to the browser.
  const deleteMagnet = "magnet:?xt=urn:btih:89abcdef0123456789abcdef0123456789abcdef01&dn=Show";
  ({ a, e } = t.click(deleteMagnet, { deleteKey: true }));
  await t.settle();
  assert.ok(!e.defaultPrevented && a.clicks === 0 && !t.sent.some((m) => m.type === "magnet"), "Delete + magnet is left to the browser");
  ok("Options' bypass key: held Delete (or Del) leaves the link to the browser, clears on blur; magnets follow it");

  // A download or navigation can take focus before Delete's keyup reaches the page. The trusted
  // click still ends the press, or every later click on the page would be bypassed too.
  t = await run({ firefox: false, taken: true, rules: { types: "ZIP", capture: true, torrents: true, bypassKey: "Delete" } });
  t.keyDown("Delete");
  ({ a, e } = t.click("https://x.test/held.zip"));
  await t.settle();
  assert.ok(!e.defaultPrevented && t.sent.some((m) => m.type === "bypass" && m.url === "https://x.test/held.zip"), "the first click is bypassed with Delete held");
  const afterHeld = t.sent.length;
  ({ a, e } = t.click("https://x.test/next.zip"));
  await t.settle();
  assert.ok(!e.defaultPrevented, "the next click is the browser's own");
  assert.deepEqual(t.sent.slice(afterHeld), [{ type: "plain-click", url: "https://x.test/next.zip" }], "a lost keyup does not bypass the next click");
  // Also when the page stops the click before it reaches the window again.
  t.keyDown("Delete");
  t.click("https://x.test/stopped.zip", {}, undefined, () => false);
  await t.settle();
  const afterStopped = t.sent.length;
  t.click("https://x.test/after-stopped.zip");
  await t.settle();
  assert.deepEqual(t.sent.slice(afterStopped), [{ type: "plain-click", url: "https://x.test/after-stopped.zip" }], "a click the page stopped ends the press too");
  ok("Delete: a trusted click ends the press, so a lost keyup cannot bypass every later click");

  // A rules refresh reaching the page while Delete is held must not clear it (the keydown that
  // asked for the refresh is often the Delete press of the click about to happen); changing the
  // key away from Delete ends the held press.
  t = await run({ firefox: false, taken: true, rules: { types: "ZIP", capture: true, torrents: true, bypassKey: "Delete" } });
  t.keyDown("Delete");
  t.changeRules({ types: "ZIP", capture: true, torrents: true, bypassKey: "Delete" });
  ({ a, e } = t.click("https://x.test/go?f=held"));
  await t.settle();
  assert.ok(!e.defaultPrevented && t.sent.some((m) => m.type === "bypass" && m.url === "https://x.test/go?f=held"), "a same-key refresh keeps the held Delete");
  t.keyUp("Delete");
  t.keyDown("Delete");
  t.changeRules({ types: "ZIP", capture: true, torrents: true, bypassKey: "Alt" });
  ({ a, e } = t.click("https://x.test/go?f=switched"));
  await t.settle();
  assert.ok(
    !e.defaultPrevented && !t.sent.some((m) => m.type === "bypass" && m.url === "https://x.test/go?f=switched"),
    "a changed key no longer uses the held Delete",
  );
  ok("a rules refresh keeps a held Delete when the key stays Delete, and clears it when the key changes");

  // The scenario: the key was Delete and link A was bypassed; the page is left, Options changes
  // the key to Alt, and returning to the page asks for the rules at once (even if the last
  // learned ones were fresh): a key press after leaving, or focus returning, so Alt+click
  // bypasses and a Delete+click does not.
  {
    t = await run({
      firefox: false,
      taken: true,
      rules: { types: "ZIP", capture: true, torrents: true, bypassKey: "Delete" },
    });
    ({ a, e } = t.click("https://x.test/a.zip", { deleteKey: true }));
    await t.settle();
    assert.ok(!e.defaultPrevented && t.sent.some((m) => m.type === "bypass" && m.url === "https://x.test/a.zip"), "Delete+click A bypasses");
    t.blur();
    t.setRules({ types: "ZIP", capture: true, torrents: true, bypassKey: "Alt" });
    const beforeAsk = t.sent.filter((m) => m.type === "rules").length;
    t.keyDown("Alt");
    await t.settle();
    assert.equal(t.sent.filter((m) => m.type === "rules").length, beforeAsk + 1, "a key press after leaving asks for the rules");
    assert.equal(t.sent.at(-1).away, true, "the question says the page was away");
    ({ a, e } = t.click("https://x.test/b.zip", { altKey: true }));
    await t.settle();
    assert.ok(e.defaultPrevented && a.clicks === 1, "Alt+click B bypasses with the new key");
    const bypassForC = t.sent.filter((m) => m.type === "bypass" && m.url === "https://x.test/c.zip").length;
    ({ a, e } = t.click("https://x.test/c.zip", { deleteKey: true }));
    await t.settle();
    assert.ok(
      !e.defaultPrevented && a.clicks === 0 && t.sent.filter((m) => m.type === "bypass" && m.url === "https://x.test/c.zip").length === bypassForC,
      "Delete+click C does not bypass",
    );
    // Returning by focus (no key press) asks too.
    t.blur();
    t.setRules({ types: "ZIP", capture: true, torrents: true, bypassKey: "Delete" });
    const beforeFocus = t.sent.filter((m) => m.type === "rules").length;
    t.focus();
    await t.settle();
    assert.equal(t.sent.filter((m) => m.type === "rules").length, beforeFocus + 1, "focus return asks for the rules");
    assert.equal(t.sent.at(-1).away, true, "the question says the page was away");
    ok("after leaving the page, returning to it asks for the changed bypass key before the click");
  }

  // Switching to another application can miss the page's blur/focus events: polling hasFocus()
  // catches the loss and the return, and the return asks for the rules with away.
  {
    t = await run({
      firefox: false,
      taken: true,
      rules: { types: "ZIP", capture: true, torrents: true, bypassKey: "Delete" },
    });
    t.setFocus(false);
    t.poll();
    t.setRules({ types: "ZIP", capture: true, torrents: true, bypassKey: "Alt" });
    const before = t.sent.filter((m) => m.type === "rules").length;
    t.poll();
    assert.equal(t.sent.filter((m) => m.type === "rules").length, before, "still unfocused: no question");
    t.setFocus(true);
    t.poll();
    await t.settle();
    assert.equal(t.sent.filter((m) => m.type === "rules").length, before + 1, "focus return by polling asks for the rules");
    assert.equal(t.sent.at(-1).away, true);
    ({ a, e } = t.click("https://x.test/p.zip", { altKey: true }));
    await t.settle();
    assert.ok(e.defaultPrevented && a.clicks === 1, "Alt+click bypasses after the polled return");
    // A hidden tab isn't polled; shown again, it is.
    assert.ok(t.polling(), "polled while shown");
    t.visibility("hidden");
    assert.ok(!t.polling(), "not while hidden");
    t.visibility("visible");
    assert.ok(t.polling(), "again once shown");
    ok("polling focus catches a switch to another application and back, only in a page that is shown");
  }

  // A page dispatches events of its own (not trusted): none of them holds or lets go of the key,
  // and none has the rules asked for.
  {
    const own = async () => {
      const page = await run({ firefox: false, taken: true, rules: { types: "ZIP", capture: true, torrents: true, bypassKey: "Delete" } });
      return { page, count: (type) => page.sent.filter((m) => m.type === type).length };
    };
    let { page, count } = await own();
    page.keyDown("Delete", false);
    page.click("https://x.test/fake-down.zip");
    await page.settle();
    assert.equal(count("bypass"), 0, "keydown: a page can't hold Delete");
    for (const [what, fake] of [
      ["keyup", () => page.keyUp("Delete", false)],
      ["blur", () => page.blur(false)],
      ["visibilitychange", () => page.visibility("visible", false)],
    ]) {
      ({ page, count } = await own());
      page.keyDown("Delete");
      fake();
      page.click("https://x.test/fake-up.zip");
      await page.settle();
      assert.equal(count("bypass"), 2, `${what}: a page can't let go of the held Delete`);
    }
    // Away for real: the page's own events don't ask for the rules, the user's do.
    for (const [what, act] of [
      ["keydown", (trusted) => page.keyDown("a", trusted)],
      ["focus", (trusted) => page.focus(trusted)],
      ["visibilitychange", (trusted) => page.visibility("visible", trusted)],
      ["pointerdown", (trusted) => page.pointerDown(trusted)],
    ]) {
      ({ page, count } = await own());
      page.blur();
      act(false);
      await page.settle();
      assert.equal(count("rules"), 0, `${what}: the page's own asks nothing`);
      act(true);
      await page.settle();
      assert.equal(count("rules"), 1, `${what}: the user's asks`);
    }
    // Not away: a blur or a hidden tab the page made up doesn't count as leaving it.
    for (const [what, act] of [["blur", () => page.blur(false)], ["visibilitychange", () => page.visibility("hidden", false)]]) {
      ({ page, count } = await own());
      act();
      page.keyDown("a");
      await page.settle();
      assert.equal(count("rules"), 0, `${what}: the page isn't away`);
    }
    ok("a page's own events never hold or let go of the bypass key, nor have the rules asked for");
  }

  // The page's traces (`mdmDebug`) hold no address either.
  for (const bypassKey of ["Alt", "Ctrl", "Delete"]) {
    t = await run({ firefox: false, taken: true, mdmDebug: true, rules: { types: "ZIP", capture: true, torrents: true, bypassKey, excludedSites: "private-site.test" } });
    const held = { Alt: { altKey: true }, Ctrl: { ctrlKey: true }, Delete: { deleteKey: true } }[bypassKey];
    t.click("https://private-link.test/a.zip?token=s3cret", held);
    await t.settle();
    t.click("https://private-link.test/b.zip?token=s3cret");
    t.click("magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=private-name");
    await t.settle();
    t.blur();
    t.focus();
    await t.settle();
    for (const tag of ["press", "click", "page-learn", "page-ask-rules"]) assert.ok(t.logs.some((l) => l.includes(`[mdm:${tag}]`)), `${bypassKey}: ${tag} is traced`);
    assert.ok(!/https?:|magnet:\?|private-|s3cret/.test(t.logs.join("\n")), `${bypassKey}: no address in the page's traces`);
  }
  ok("the page's traces hold no address");

  // #2025: plain clicks on magnet:? links in every browser while rules take torrents; modifier
  // clicks and pages that preventDefault stay the browser's; background `magnet` checks rules.
  const magnetUrl = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Show";
  for (const [who, opts] of [["Chromium", { firefox: false }], ["Firefox", { firefox: true }], ["Safari", { safari: true }]]) {
    t = await run({ ...opts, taken: true, torrents: true });
    ({ a, e } = t.click(magnetUrl));
    await t.settle();
    assert.ok(e.defaultPrevented && a.clicks === 0, `${who}: magnet taken`);
    assert.deepEqual(t.sent.at(-1), { type: "magnet", url: magnetUrl }, `${who}: sent magnet`);
    for (const keys of [{ altKey: true }, { ctrlKey: true }, { metaKey: true }, { shiftKey: true }, { button: 1 }]) {
      const beforeCount = t.sent.length;
      ({ a, e } = t.click(magnetUrl, keys));
      await t.settle();
      assert.ok(!e.defaultPrevented && a.clicks === 0 && t.sent.length === beforeCount, `${who}: modifier ${JSON.stringify(keys)}`);
    }
    const beforePage = t.sent.length;
    ({ a, e } = t.click(magnetUrl, {}, undefined, (ev) => ev.preventDefault()));
    await t.settle();
    assert.equal(t.sent.length, beforePage, `${who}: page prevented`);

    t = await run({ ...opts, taken: false, torrents: true });
    ({ a, e } = t.click(magnetUrl));
    await t.settle();
    assert.ok(e.defaultPrevented && a.clicks === 1 && a.again.isTrusted !== true, `${who}: magnet replay when not taken`);
    assert.equal(t.sent.filter((m) => m.type === "magnet").length, 1, `${who}: replay not re-held`);

    // #1958: Torrent settings save .torrent links as files but leave magnet links to the user's
    // own program (`magnets: false`, `torrents: true`): the click stays the browser's.
    for (const off of [{ torrents: false }, { capture: false }, { rules: null }, { rules: { types: "ZIP", capture: true, torrents: true, magnets: false } }]) {
      t = await run({ ...opts, taken: true, ...off });
      ({ a, e } = t.click(magnetUrl));
      await t.settle();
      assert.ok(!e.defaultPrevented && a.clicks === 0, `${who}: off ${JSON.stringify(off)}`);
      assert.equal(t.sent.filter((m) => m.type === "magnet").length, 0);
    }
  }
  const sender = { id: "ours", frameId: 0, url: "https://page.test/", tab: { id: 4, url: "https://page.test/list", incognito: false } };
  const askBg = (opts, m, s = sender) => {
    const f = fakeApi({ firefox: false, ...opts });
    if (opts.paused) f.store.paused = true;
    load(f.api, false);
    return new Promise((r) => f.listeners.message(m, s, (v) => r({ reply: JSON.parse(JSON.stringify(v)), calls: f.calls })));
  };
  let bg = await askBg({ rules: { torrents: true, capture: true } }, { type: "magnet", url: magnetUrl });
  assert.deepEqual(bg.reply, { taken: true });
  assert.deepEqual([natives(bg.calls).at(-1).url, natives(bg.calls).at(-1).explicit], [magnetUrl, true]);
  for (const opts of [{ rules: { torrents: false } }, { rules: { torrents: true, magnets: false } }, { rules: { capture: false } }, { paused: true }, { rules: { torrents: true, excludedSites: "page.test" } }]) {
    bg = await askBg(opts, { type: "magnet", url: magnetUrl });
    assert.deepEqual(bg.reply, { taken: false }, JSON.stringify(opts));
    assert.deepEqual(natives(bg.calls).filter((x) => x.url), []);
  }
  for (const bad of ["https://x.test/a.zip", "magnet:noquery"]) {
    bg = await askBg({ rules: { torrents: true } }, { type: "magnet", url: bad });
    assert.deepEqual(bg.reply, { taken: false }, bad);
  }
  // A host that says `magnets: true` (the switch on) takes them whatever `torrents` would say.
  bg = await askBg({ rules: { torrents: true, magnets: true, capture: true } }, { type: "magnet", url: magnetUrl });
  assert.deepEqual(bg.reply, { taken: true });
  bg = await askBg({ reply: { ok: false, why: "not-running" } }, { type: "magnet", url: magnetUrl });
  assert.deepEqual(bg.reply, { taken: false });
  ok("#2025: magnet links clicked in page and handled in background according to Torrent settings");
}

// #1092: what the tab played, offered when the page's look-up finds nothing (a feed, a post
// yt-dlp can't read, a site it doesn't know). A file's header (MP4) says its length and its
// tracks; the video under the button is the one whose length is its own, never a feed's next
// video, a picture or a sound alone, nor a guess between several.
const MP4 = (() => {
  const cat = (...parts) => {
    const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
    let at = 0;
    for (const p of parts) {
      out.set(p, at);
      at += p.length;
    }
    return out;
  };
  const u32 = (n) => new Uint8Array([(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255]);
  const text = (s) => new TextEncoder().encode(s);
  const box = (type, ...parts) => {
    const body = cat(...parts);
    return cat(u32(8 + body.length), text(type), body);
  };
  const zeros = (n) => new Uint8Array(n);
  // A movie of `seconds` (timescale 1000; 0: unknown, as a fragmented file's mvhd may say), its
  // tracks ("vide" with a picture `height`, "soun"), `pad` bytes of sample tables in each track
  // (a long file's header), the movie after its data when `atEnd`, a fragmented one's length in
  // its mehd (`fragments`).
  return ({ seconds, tracks = ["soun", "vide"], height = 720, pad = 100, atEnd = false, fragments = 0, data = 2000 }) => {
    const mvhd = box("mvhd", zeros(4), zeros(8), u32(1000), u32(Math.round(seconds * 1000)), zeros(80));
    const trak = (kind) =>
      box(
        "trak",
        box("tkhd", zeros(4), zeros(72), u32(kind === "vide" ? (height * 2) << 15 : 0), u32(kind === "vide" ? height << 16 : 0)),
        box("mdia", box("mdhd", zeros(24)), box("hdlr", zeros(8), text(kind), zeros(13)), box("minf", zeros(pad))),
      );
    const mvex = fragments ? [box("mvex", box("mehd", zeros(4), u32(fragments * 1000)))] : [];
    const moov = box("moov", mvhd, ...tracks.map(trak), ...mvex);
    const ftyp = box("ftyp", text("isomiso2avc1mp41"));
    const mdat = box("mdat", zeros(data));
    return atEnd ? cat(ftyp, mdat, moov) : cat(ftyp, moov, mdat);
  };
})();
{
  const ctx = load(fakeApi({ firefox: false }).api, false);
  // The header, read from bytes in memory as the background reads a file's (a few small reads).
  const head = async (bytes) => {
    const reads = [];
    const info = await ctx.mp4Head(async (start, len) => {
      reads.push(start);
      return start < bytes.length ? bytes.slice(start, start + len) : null;
    });
    return { info: info && JSON.parse(JSON.stringify(info)), reads };
  };
  let h = await head(MP4({ seconds: 10.007 }));
  assert.deepEqual(h.info, { duration: 10.007, video: true, audio: true, height: 720 });
  assert.equal(h.reads.length, 1, "a short file's header in one read");
  // A long file: its first track's tables are large, the second track is read where it starts.
  h = await head(MP4({ seconds: 1501.8, height: 1080, pad: 300_000 }));
  assert.deepEqual(h.info, { duration: 1501.8, video: true, audio: true, height: 1080 });
  assert.ok(h.reads.length >= 2 && h.reads.length <= 6, `${h.reads.length} reads`);
  // The movie after its data (not made for the web): found past it.
  h = await head(MP4({ seconds: 33, atEnd: true, data: 5_000_000 }));
  assert.deepEqual([h.info.duration, h.info.video, h.info.audio], [33, true, true]);
  // One of a video's tracks alone (Douyin's long videos: a picture and a sound, apart).
  assert.deepEqual((await head(MP4({ seconds: 796.5, tracks: ["vide"] }))).info, { duration: 796.5, video: true, audio: false, height: 720 });
  assert.deepEqual((await head(MP4({ seconds: 796.5, tracks: ["soun"] }))).info, { duration: 796.5, video: false, audio: true, height: 0 });
  // A fragmented file: its length in the mehd.
  assert.equal((await head(MP4({ seconds: 0, fragments: 42 }))).info.duration, 42);
  // Tracks past the reads it may make: not known (never a picture alone by mistake).
  h = await head(MP4({ seconds: 60, tracks: ["soun", "soun", "soun", "soun", "soun", "soun", "vide"], pad: 50_000 }));
  assert.deepEqual([h.info.duration, h.info.video, h.info.audio], [60, null, null]);
  // Not an MP4: a WebM, a page, nothing.
  assert.equal((await head(new Uint8Array([0x1a, 0x45, 0xdf, 0xa3, 0x9f, 0x42, 0x86, 0x81, 1, 0x42, 0xf7, 0x81]))).info, null);
  assert.equal((await head(new TextEncoder().encode("<!doctype html><title>x</title>"))).info, null);
  assert.equal((await head(new Uint8Array(0))).info, null);
  ok("#1092: an MP4's header read for its length, its tracks and its picture's height, in a few small reads");

  // The choice (playedChoice), each candidate as playedCandidates makes it.
  const file = (url, duration, more = {}) => ({
    url,
    kind: "video",
    stream: false,
    at: 0,
    size: 2e6,
    duration,
    live: false,
    tracks: { video: true, audio: true },
    height: 720,
    drm: false,
    ...more,
  });
  const stream = (url, duration, more = {}) => ({ ...file(url, duration), kind: "hls", stream: true, size: 0, tracks: null, ...more });
  const choose = (cands, v) => {
    const r = JSON.parse(JSON.stringify(ctx.playedChoice(cands, { duration: 0, live: false, height: 720, audio: false, began: 0, nextBegan: 0, alone: false, ...v })));
    return r.pick ? r.pick.url : r.several ? `several ${r.several}` : "none";
  };
  // Douyin's feed: the video playing (10 s), the next one preloaded (5.6 s), the page's own clip.
  const feed = [file("https://v.test/clip-a/", 10.007), file("https://v.test/clip-b/", 5.617), file("https://s.test/bg.mp4", 2.6, { size: 199164 })];
  assert.equal(choose(feed, { duration: 10.167 }), "https://v.test/clip-a/", "its length (the player says a little more)");
  assert.equal(choose(feed, { duration: 5.757 }), "https://v.test/clip-b/");
  assert.equal(choose(feed, { duration: 31 }), "none", "nothing of its length");
  // A picture and a sound apart: neither is the video.
  const split = [
    file("https://v.test/a/media-video-hvc1/", 796.5, { tracks: { video: true, audio: false } }),
    file("https://v.test/a/media-audio-und-mp4a/", 796.5, { tracks: { video: false, audio: true }, height: 0 }),
  ];
  assert.equal(choose(split, { duration: 796.5 }), "none");
  assert.equal(choose([...split, ...feed], { duration: 10 }), "https://v.test/clip-a/");
  // Two of its length: the one with the player's picture height, else said, never guessed.
  const two = [file("https://v.test/hd.mp4", 30, { height: 1080 }), file("https://v.test/sd.mp4", 30, { height: 480 })];
  assert.equal(choose(two, { duration: 30, height: 480 }), "https://v.test/sd.mp4");
  assert.equal(choose(two, { duration: 30, height: 720 }), "several 2");
  // A stream of its length is the video, its files beside it its pieces; a protected one never.
  assert.equal(choose([stream("https://v.test/m.m3u8", 12), file("https://v.test/init.mp4", 12)], { duration: 12 }), "https://v.test/m.m3u8");
  assert.equal(choose([stream("https://v.test/m.m3u8", 12, { drm: true })], { duration: 12 }), "none");
  // A live video: a live stream; never a file.
  const live = stream("https://v.test/live.m3u8", 0, { live: true });
  assert.equal(choose([live, file("https://v.test/x.mp4", 30)], { live: true }), "https://v.test/live.m3u8");
  assert.equal(choose([live], { duration: 30 }), "none");
  // A sound player: a sound.
  const m4a = file("https://v.test/x.m4a", 30, { kind: "audio", tracks: { video: false, audio: true } });
  assert.equal(choose([file("https://v.test/x.mp4", 30), m4a], { duration: 30, audio: true }), "https://v.test/x.m4a");
  // Lengths not known (a WebM, a manifest the extension can't read): the frame's only video's,
  // or what came while this video loaded before the next one began to; else said.
  const webm = (url, at) => file(url, 0, { at, tracks: null });
  assert.equal(choose([webm("https://v.test/a.webm", 5000)], { duration: 30, alone: true }), "https://v.test/a.webm");
  const loaded = [webm("https://v.test/a.webm", 5000), webm("https://v.test/b.webm", 9000)];
  assert.equal(choose(loaded, { duration: 30, began: 4000, nextBegan: 8000 }), "https://v.test/a.webm");
  assert.equal(choose(loaded, { duration: 30, began: 8000 }), "https://v.test/b.webm");
  assert.equal(choose(loaded, { duration: 30 }), "several 2", "when it began isn't known");
  assert.equal(choose(loaded, { duration: 30, began: 1000, nextBegan: 2000 }), "several 2");
  // A known length beats an unknown one.
  assert.equal(choose([...loaded, file("https://v.test/c.mp4", 30)], { duration: 30, alone: true }), "https://v.test/c.mp4");
  ok("#1092: what the tab played is offered for the video of its length, never the next one, a track alone or a guess");

  // A stream its player asked for again long after, signed anew for that load (in one part of its
  // path or in its query, from another of the site's servers): one video, its newest load (the
  // older one's signature may have run out), never "several".
  const HOUR = 3600 * 1000;
  const signed = (sig, at, host = "hls-cdn1", id = "ab") => stream(`https://${host}.cdn.test/${sig}-1700000000/videos/${id}/hls.m3u8`, 600, { at });
  assert.equal(
    choose([signed("q1w2", 1000), signed("z9x8", 3 * HOUR, "hls-cdn7")], { duration: 600 }),
    "https://hls-cdn7.cdn.test/z9x8-1700000000/videos/ab/hls.m3u8",
    "signed in its path, hours later, from another server",
  );
  const query = (h, at) => stream(`https://cdn.v.test/hls/123/master.m3u8?hash=${h}&expires=${at}`, 600, { at });
  assert.equal(choose([query("b", 2 * HOUR), query("a", 1000)], { duration: 600 }), `https://cdn.v.test/hls/123/master.m3u8?hash=b&expires=${2 * HOUR}`, "signed in its query");
  // Two videos, never one: loaded seconds apart (a feed's next one), or after the page's next
  // player began to load; the video named in the path besides the signature; the query naming
  // each; another file; another picture height; a few hundredths apart in length.
  assert.equal(choose([signed("q1w2", 1000), signed("z9x8", 4000)], { duration: 600 }), "several 2", "seconds apart");
  assert.equal(choose([signed("q1w2", 1000), signed("z9x8", 3 * HOUR)], { duration: 600, began: 900, nextBegan: 5000 }), "several 2", "after the next player began");
  assert.equal(choose([signed("q1w2", 1000), signed("z9x8", 3 * HOUR, "hls-cdn1", "cd")], { duration: 600 }), "several 2", "another video's part");
  // The same path on another site: two videos.
  assert.equal(choose([signed("q1w2", 1000), stream("https://hls.other.test/z9x8-1700000000/videos/ab/hls.m3u8", 600, { at: 3 * HOUR })], { duration: 600 }), "several 2", "another site");
  // Signed in its query the way S3 and Google Cloud Storage sign (X-Amz-…, X-Goog-…): one video.
  const s3 = (sig, at) => stream(`https://b.s3.test/v/ab/hls.m3u8?X-Amz-Date=${at}&X-Amz-Signature=${sig}`, 600, { at });
  assert.equal(choose([s3("a", 1000), s3("b", 3 * HOUR)], { duration: 600 }), `https://b.s3.test/v/ab/hls.m3u8?X-Amz-Date=${3 * HOUR}&X-Amz-Signature=b`, "S3-signed");
  const byId = (id, at) => stream(`https://cdn.v.test/master.m3u8?id=${id}&hash=x`, 600, { at });
  assert.equal(choose([byId(1, 1000), byId(2, 3 * HOUR)], { duration: 600 }), "several 2");
  const index = stream("https://hls-cdn1.cdn.test/z9-1/videos/ab/index.m3u8", 600, { at: 3 * HOUR });
  assert.equal(choose([signed("q1w2", 1000), index], { duration: 600 }), "several 2");
  assert.equal(choose([signed("q1w2", 1000), signed("z9x8", 3 * HOUR, "hls-cdn7")].map((c, i) => ({ ...c, height: i ? 1080 : 720 })), { duration: 600, height: 480 }), "several 2");
  assert.equal(choose([signed("q1w2", 1000), { ...signed("z9x8", 3 * HOUR), duration: 600.4 }], { duration: 600 }), "several 2");
  // A file: its size too.
  const mp4 = (sig, at, size) => file(`https://f.cdn.test/${sig}/v/clip.mp4`, 600, { at, size });
  assert.equal(choose([mp4("a1", 1000, 5e7), mp4("b2", 3 * HOUR, 5e7)], { duration: 600 }), "https://f.cdn.test/b2/v/clip.mp4");
  assert.equal(choose([mp4("a1", 1000, 5e7), mp4("b2", 3 * HOUR, 4e7)], { duration: 600 }), "several 2", "another size");
  // A newer load that isn't a video (protected): the older one stays.
  assert.equal(choose([signed("q1w2", 1000), { ...signed("z9x8", 3 * HOUR), drm: true }], { duration: 600 }), "https://hls-cdn1.cdn.test/q1w2-1700000000/videos/ab/hls.m3u8");
  // The signature's parameters are the app's (app.rs SIGNATURE_PARAMS), the same list.
  const listed = (text, start) => [...text.slice(text.indexOf(start)).split(/[\]\)];/)[0].matchAll(/"([^"]+)"/g)].map((m) => m[1]).sort();
  const js = listed(readText("../../extension/background.js"), "const SIGNATURE_PARAMS = new Set([");
  const rust = listed(readText("../../crates/app/src/app.rs"), "const SIGNATURE_PARAMS: [&str;");
  assert.ok(js.length > 10);
  assert.deepEqual(js, rust, "the extension's and the app's signature parameters");
  ok("#1092: a video its player loaded again, signed anew, is one video: its newest load");

  // A master playlist and what loaded with it. Its own playlists, their addresses changed on the
  // way (none it names was loaded): the master.
  const master = (url, at, more = {}) => stream(url, 0, { at, master: true, joined: false, height: 1080, ...more });
  const part = (url, at, more = {}) => stream(url, 0, { at, master: false, joined: false, height: 0, ...more });
  const near = { duration: 60, alone: true, height: 720 };
  const M1 = "https://cdn.v.test/a/master.m3u8";
  assert.equal(choose([master(M1, 1000), part("https://cdn.v.test/a/s1g/720p.m3u8", 1200), part("https://cdn.v.test/a/s1g/sound.m3u8", 1250)], near), M1);
  // Two players of a page that load together are two videos, whatever their playlists are.
  for (const [what, cands] of [
    ["two masters", [master(M1, 1000), master("https://cdn.v.test/b/master.m3u8", 1100)]],
    ["two masters, one folder", [master(M1, 1000), master("https://cdn.v.test/a/other.m3u8", 1100)]],
    ["no master", [part("https://cdn.v.test/a/index.m3u8", 1000), part("https://cdn.v.test/b/index.m3u8", 1100)]],
    ["another folder", [master(M1, 1000), part("https://cdn.v.test/b/index.m3u8", 1100)]],
    ["the master's own playlist loaded", [master(M1, 1000, { joined: true }), part("https://cdn.v.test/a/b.m3u8", 1100)]],
    ["loaded before the master", [part("https://cdn.v.test/a/b.m3u8", 900), master(M1, 1000)]],
    ["long after the master", [master(M1, 1000), part("https://cdn.v.test/a/b.m3u8", 4000)]],
    ["a site's root", [master("https://cdn.v.test/a.m3u8", 1000), part("https://cdn.v.test/b.m3u8", 1100)]],
  ]) {
    assert.equal(choose(cands, near), "several 2", what);
  }
  ok("what the tab played: a master stands for its own playlists only; two players loading together are asked about");
}

// #1092, from the button's question to the app: a feed's player fetched files in ranges (kept
// apart, never in the media list), the button asks what the tab played for its video, the file of
// its length goes to the app as the video's own (its page as Referer, its title, its type); a
// stream goes to the look-up instead of the feed. An address the tab didn't load is never taken.
{
  const A = "https://v3.douyinvod.test/video/tos/cn/a/?mime_type=video_mp4&sig=1";
  const B = "https://v3.douyinvod.test/video/tos/cn/b/?mime_type=video_mp4&sig=2";
  const V = "https://v3.douyinvod.test/video/tos/cn/c/media-video-hvc1/?sig=3";
  const S = "https://v3.douyinvod.test/video/tos/cn/c/media-audio-und-mp4a/?sig=4";
  const M = "https://cdn.test/f/master.m3u8";
  const M720 = "https://cdn.test/f/720p/index.m3u8";
  served = {
    [A]: { bytes: MP4({ seconds: 10.007, data: 300_000 }) },
    [B]: { bytes: MP4({ seconds: 5.617, data: 200_000 }) },
    [V]: { bytes: MP4({ seconds: 796.5, tracks: ["vide"] }) },
    [S]: { bytes: MP4({ seconds: 796.5, tracks: ["soun"] }) },
    [M]: { body: "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1280000,RESOLUTION=1280x720\n720p/index.m3u8\n" },
    [M720]: { body: "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4.0,\na.ts\n#EXTINF:4.0,\nb.ts\n#EXTINF:4.0,\nc.ts\n#EXT-X-ENDLIST\n" },
  };
  const page = "https://www.douyin.test/?recommend=1";
  const tabs = { 4: { id: 4, url: page, title: "抖音-记录美好生活", incognito: false } };
  const { api, calls, listeners } = fakeApi({
    firefox: false,
    tabs,
    rules: { videoLookup: true },
    lookup: () => ({ ok: true, lookup: { state: "pending", token: "t9" } }),
  });
  load(api, false);
  listeners.tabUpdated(4, { url: page });
  await settle();
  const ranged = (url, total) => res(url, "xmlhttprequest", H("video/mp4", { "Content-Range": `bytes 0-1023/${total}` }), { statusCode: 206, tabId: 4 });
  for (const d of [
    ranged(A, 2304964),
    ranged(B, 1981590),
    ranged(V, 76408983),
    ranged(S, 19271821),
    // Too small to be a video's file; a piece named by its address.
    ranged("https://v3.douyinvod.test/tiny.mp4", 40000),
    res("https://v3.douyinvod.test/x.mp4?range=0-99", "xmlhttprequest", H("video/mp4", { "Content-Range": "bytes 0-99/900000" }), { statusCode: 206, tabId: 4 }),
  ]) {
    listeners.responseStarted(d);
  }
  await settle();
  assert.deepEqual((await popupAsk(listeners, { type: "media", tab: 4 })).media, [], "never in the media list");
  const message = (m, frameId = 0) =>
    new Promise((r) => listeners.message(m, { id: "ours", url: page, frameId, tab: tabs[4] }, (x) => r(JSON.parse(JSON.stringify(x)))));
  fetched.length = 0;
  const answer = await message({ type: "video-played", duration: 10.167, height: 720, began: 0, nextBegan: 0, alone: false });
  assert.deepEqual(answer, { played: { url: A, stream: false, ext: "mp4", size: 2304964, height: 720, duration: 10.007 } });
  assert.ok(
    fetched.every(([, c, r]) => c === "include" && /^bytes=\d+-\d+$/.test(r)),
    "each header read in ranges, with the site's cookies",
  );
  assert.ok(fetched.length <= 8, `${fetched.length} reads`);
  assert.deepEqual(served[A].ranges, ["bytes=0-4095"]);
  // Asked again: each header read once.
  const reads = fetched.length;
  assert.deepEqual(await message({ type: "video-played", duration: 5.7, height: 720 }), {
    played: { url: B, stream: false, ext: "mp4", size: 1981590, height: 720, duration: 5.617 },
  });
  assert.equal(fetched.length, reads);
  // The feed moving to another address of the site (Douyin's /jingxuan to /?recommend=1, after its
  // player fetched the first video): its files stay; another site's page: they go.
  listeners.tabUpdated(4, { url: "https://www.douyin.test/jingxuan?from=feed" });
  await settle();
  assert.equal((await message({ type: "video-played", duration: 10.167, height: 720 })).played.url, A);
  listeners.tabUpdated(4, { url: page });
  await settle();
  // The long video, a picture and a sound apart: nothing (its post, if any, is the way).
  assert.deepEqual(await message({ type: "video-played", duration: 796.5, height: 1080 }), {});
  // Another frame played none of these.
  assert.deepEqual(await message({ type: "video-played", duration: 10.167, height: 720 }, 3), {});
  // The click: the file as the video's own, the feed as its page and Referer, the page's title,
  // the type the server said.
  assert.equal((await message({ type: "video", url: null, src: A, played: A, direct: true, title: "抖音-记录美好生活" })).ok, true);
  const sent = natives(calls).filter((x) => x.video).at(-1);
  assert.deepEqual([sent.url, sent.src, sent.direct, sent.mime, sent.title, sent.referrer], [page, A, true, "video/mp4", "抖音-记录美好生活", ""]);
  // A post's (Douyin's /video/<id>, #707 names it): the same file, with its title.
  const post = "https://www.douyin.test/video/7677883232318323279";
  await message({ type: "video", url: post, src: A, played: A, direct: true, title: "抖音" });
  const fromPost = natives(calls).filter((x) => x.video).at(-1);
  assert.deepEqual([fromPost.src, fromPost.direct, fromPost.title], [A, true, "抖音"]);
  // A stream the frame played: its master stands for its variants and goes to the look-up.
  listeners.responseStarted(res(M, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { tabId: 4, frameId: 2 }));
  listeners.responseStarted(res(M720, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { tabId: 4, frameId: 2 }));
  await settle();
  assert.deepEqual(await message({ type: "video-played", duration: 12, height: 720 }, 2), {
    played: { url: M, stream: true, ext: "", size: 0, height: 720, duration: 12 },
  });
  const looked = await message({ type: "video-lookup", url: null, src: "", played: M, title: "Feed" }, 2);
  assert.deepEqual(looked, { lookup: { state: "pending", token: "t9" }, show: M });
  // Named after the tab, as a frame's player is (#1075), not after its frame's own title.
  assert.deepEqual(natives(calls).filter((x) => x.videoLookup).at(-1).videoLookup, { page, src: M, title: "抖音-记录美好生活", silent: true });
  // Without it (or with an address the tab didn't load, or another frame's): the feed, as before.
  for (const [played, frame] of [
    [undefined, 2],
    ["https://evil.test/x.m3u8", 2],
    [M, 0],
  ]) {
    assert.deepEqual(await message({ type: "video-lookup", url: null, src: "", played, title: "Feed" }, frame), { ok: false, why: "feed" }, String(played));
  }
  listeners.tabUpdated(4, { url: "https://elsewhere.test/" });
  await settle();
  assert.deepEqual(await message({ type: "video-played", duration: 10.167, height: 720 }), {}, "another site: its files gone");
  ok("#1092: a feed's file of the video's length goes as its own (kept while the tab stays on its site), its stream to the look-up; ranged files never listed");
}

// Facebook can preload a whole MP4 before the address changes. Only one full matching
// file from the tab can stand in for the card. Never choose a single track or a tie.
{
  const base = "https://www.facebook.com/stories/123456789/";
  const page = base + "987654322/";
  const a = "https://video.test.fbcdn.net/first.mp4";
  const b = "https://video.test.fbcdn.net/second.mp4";
  const silent = "https://video.test.fbcdn.net/silent.mp4";
  const stream = "https://video.test.fbcdn.net/other.mpd";
  served = {
    [a]: { bytes: MP4({ seconds: 33.467, height: 1280 }) },
    [b]: { bytes: MP4({ seconds: 33.467, height: 1280 }) },
    [silent]: { bytes: MP4({ seconds: 33.467, height: 1280, tracks: ["vide"] }) },
    [stream]: { body: MPD(false) },
  };
  const tab = { id: 4, url: page, incognito: false };
  const { api, listeners } = fakeApi({ firefox: false, tabs: { 4: tab } });
  load(api, false);
  const play = (url) => listeners.responseStarted(res(url, "xmlhttprequest", H("video/mp4", { "Content-Length": "4000000" }), { tabId: 4 }));
  const ask = (height = 1280, duration = 33.467) => new Promise((resolve) => listeners.message(
    { type: "video-played", story: true, height, duration }, { id: "ours", url: page, frameId: 0, tab }, resolve));
  listeners.tabUpdated(4, { url: base + "987654321/" });
  await settle();
  play(a);
  play(silent);
  await settle();
  listeners.tabUpdated(4, { url: page });
  await settle();
  assert.equal((await ask()).played?.url, a);
  assert.equal((await ask(720)).played, undefined);
  assert.equal((await ask(1280, 20)).played, undefined);
  assert.deepEqual((await popupAsk(listeners, { type: "media", tab: 4 })).media, []);
  play(b);
  listeners.responseStarted(res(stream, "xmlhttprequest", H("application/dash+xml"), { tabId: 4 }));
  await settle();
  assert.equal((await ask()).played, undefined, "two files with matching metadata");
  assert.equal((await ask(480, 90)).played?.url, stream, "a matching DASH representation below the maximum");
  listeners.tabUpdated(4, { url: "https://www.facebook.com/" });
  await settle();
  listeners.tabUpdated(4, { url: page });
  await settle();
  assert.equal((await ask()).played, undefined, "leaving Stories clears the preload");
  ok("Facebook Stories: preloaded files and adaptive streams match a unique player's duration and resolution");
}

// A tab reloaded on a story's address fires no address change, and Facebook fetches every
// story file in slices answered 200. The first slice must still start the tab's record,
// but only when the tab's own address is a story.
{
  const page = "https://www.facebook.com/stories/123456789/987654324/";
  const cdn = "https://video.test.fbcdn.net/";
  const tab = { id: 4, url: page, incognito: false };
  const feed = { id: 5, url: "https://www.facebook.com/", incognito: false };
  const { api, listeners } = fakeApi({ firefox: false, tabs: { 4: tab, 5: feed } });
  load(api, false);
  const file = cdn + "reloaded.mp4?sig=Ab%2bc";
  served = { [file]: { bytes: MP4({ seconds: 15.5, height: 1280, data: 128 << 10 }) } };
  const slice = (tabId) => listeners.responseStarted(res(file + "&bytestart=0&byteend=4095", "xmlhttprequest",
    H("video/mp4", { "Content-Length": "4096" }), { tabId, frameId: 0, initiator: "https://www.facebook.com", statusCode: 200 }));
  const ask = (t) => new Promise((resolve) => listeners.message(
    { type: "video-played", story: true, height: 1280, duration: 15.5 }, { id: "ours", url: t.url, frameId: 0, tab: t }, resolve));
  slice(5);
  slice(4);
  await settle();
  await settle();
  assert.equal((await ask(tab)).played?.url, file, "the record starts from the first slice");
  assert.deepEqual((await popupAsk(listeners, { type: "media", tab: 4 })).media, []);
  assert.equal(served[file].calls?.length > 0, true, "the full file's header was verified");
  ok("Facebook Stories: a tab reloaded on a story keeps its sliced files");

  // DASH: the picture and the sound in separate files. The picture track that matches the
  // player names its video (`efg`'s video_id); never a sound track, another size or a tie.
  const efg = (o) => encodeURIComponent(Buffer.from(JSON.stringify(o)).toString("base64").replace(/=+$/, ""));
  const track = (name, id, kind, height, seconds = 33.467) => {
    const url = cdn + name + ".mp4?efg=" + efg({ vencode_tag: "dash_" + name, video_id: id }) + "&oh=sig";
    served[url] = { bytes: MP4({ seconds, height, tracks: [kind], data: 128 << 10 }) };
    listeners.responseStarted(res(url + "&bytestart=0&byteend=4095", "xmlhttprequest",
      H("video/mp4", { "Content-Length": "4096" }), { tabId: 4, frameId: 0, initiator: "https://www.facebook.com", statusCode: 200 }));
  };
  const dash = (height = 1280) => new Promise((resolve) => listeners.message(
    { type: "video-played", story: true, height, duration: 33.467 }, { id: "ours", url: page, frameId: 0, tab }, resolve));
  track("v720", 1234567890123, "vide", 1280);
  track("v1080", 1234567890123, "vide", 1920);
  track("a", 1234567890123, "soun", 0);
  track("other", 5555555555555, "vide", 1280, 20);
  await settle();
  await settle();
  assert.equal((await dash()).storyVideo, "1234567890123", "the matching picture track's video");
  assert.equal(JSON.stringify(await dash(720)), "{}", "no track of the player's size");
  track("twin", 7777777777777, "vide", 1280);
  await settle();
  await settle();
  assert.equal(JSON.stringify(await dash()), JSON.stringify({ several: 2 }), "two videos fit: never pick one");
  ok("Facebook Stories: separate DASH tracks name the playing video by its picture track");
}

// Which video the tab's files name: an id's exact digits, and never one of several that fit.
{
  const page = "https://www.facebook.com/stories/123456789/987654325/";
  const cdn = "https://video.test.fbcdn.net/";
  const tab = { id: 4, url: page, incognito: false };
  const { api, listeners } = fakeApi({ firefox: false, tabs: { 4: tab } });
  load(api, false);
  served = {};
  // `efg`: the text the CDN's field holds ("" for none); `sig` tells two addresses of one video apart.
  const play = (name, seconds, efg, { tracks, height = 1280, sig = "a" } = {}) => {
    const url = cdn + name + ".mp4?" + (efg ? "efg=" + encodeURIComponent(Buffer.from(efg).toString("base64")) + "&" : "") + "oh=" + sig;
    served[url] = { bytes: MP4({ seconds, height, data: 128 << 10, ...(tracks ? { tracks } : {}) }) };
    listeners.responseStarted(res(url + "&bytestart=0&byteend=4095", "xmlhttprequest",
      H("video/mp4", { "Content-Length": "4096" }), { tabId: 4, frameId: 0, initiator: "https://www.facebook.com", statusCode: 200 }));
    return url;
  };
  const picture = { tracks: ["vide"] };
  const say = async (m, from = page) => JSON.parse(JSON.stringify(await new Promise((resolve) =>
    listeners.message(m, { id: "ours", url: from, frameId: 0, tab: { ...tab, url: from } }, resolve))));
  const ask = (duration) => say({ type: "video-played", story: true, height: 1280, duration });

  play("long", 21.1, '{"vencode_tag":"dash_v","video_id":12345678901234567}', picture);
  play("text", 22.2, '{"video_id": "12345678901234569", "vencode_tag":"dash_v"}', picture);
  play("one", 23.3, "");
  play("two", 23.3, "");
  play("named", 24.4, '{"video_id":1111111111}', picture);
  play("unnamed", 24.4, '{"vencode_tag":"dash_v"}', picture);
  play("whole", 25.5, '{"video_id":2222222222}');
  play("beside", 25.5, '{"video_id":3333333333}', picture);
  play("again", 26.6, '{"video_id":4444444444}');
  play("again", 26.6, '{"video_id":4444444444}', { sig: "b" });
  const file = play("alone", 27.7, "");
  // A manifest (90 s) and the picture track its player loaded from it.
  const own = cdn + "own.mpd";
  served[own] = { body: MPD(false) };
  listeners.responseStarted(res(own, "xmlhttprequest", H("application/dash+xml"), { tabId: 4 }));
  play("part", 90, '{"video_id":5555555555}', { ...picture, height: 1080 });
  await settle();
  await settle();
  assert.deepEqual(await ask(21.1), { storyVideo: "12345678901234567" }, "a number past 2^53 keeps its digits");
  assert.deepEqual(await ask(22.2), { storyVideo: "12345678901234569" });
  assert.equal((await ask(23.3)).several, 2, "two files fit: said, so the address bar's story isn't tried");
  assert.ok((await ask(24.4)).several > 1, "a track without an id fits too: the other one's id is a guess");
  assert.ok((await ask(25.5)).several > 1, "a whole file and another video's track fit");
  assert.ok((await ask(26.6)).played?.url.startsWith(cdn + "again.mp4?"), "one video under two signed addresses is one");
  assert.equal((await say({ type: "video-played", story: true, height: 1080, duration: 90 })).played?.url, own, "a manifest is no tie with its own track");
  ok("Facebook Stories: a video id keeps all its digits, and files that tie are said, never picked");

  // The length of a file the page's data names, read for the player's button.
  const stream = cdn + "story.mpd";
  served[stream] = { body: MPD(false) };
  const fits = (url, duration, from) => say({ type: "story-fits", url, duration }, from);
  assert.deepEqual(await fits(file, 27.7), { fits: true });
  assert.deepEqual(await fits(file, 15), { fits: false }, "another story's file");
  assert.deepEqual(await fits(stream, 90), { fits: true });
  assert.deepEqual(await fits(stream, 15), { fits: false }, "another story's stream");
  assert.deepEqual(await fits(cdn + "missing.mp4", 27.7), { fits: false }, "a file that can't be read");
  assert.deepEqual(await fits(file, 0), { fits: false }, "a player with no length yet");
  assert.deepEqual(await fits(file, 27.7, "https://www.facebook.com/"), { fits: false }, "only for a story's page");
  const elsewhere = "https://files.test/alone.mp4";
  served[elsewhere] = { bytes: served[file].bytes };
  assert.deepEqual(await fits(elsewhere, 27.7), { fits: false });
  assert.equal(served[elsewhere].calls, undefined, "only Facebook's file servers are asked");
  ok("Facebook Stories: the page's file goes only with the length of the video in the player");
}

// Tabs reloaded on a story keep to the same number of records as every other tab.
{
  const tabs = {};
  for (let id = 1; id <= 60; id += 1) tabs[id] = { id, url: "https://www.facebook.com/stories/123456789/" + (987654000 + id) + "/", incognito: false };
  const { api, listeners } = fakeApi({ firefox: false, tabs });
  const ctx = load(api, false);
  for (const id of Object.keys(tabs)) {
    listeners.responseStarted(res("https://video.test.fbcdn.net/" + id + ".mp4?oh=a&bytestart=0&byteend=4095", "xmlhttprequest",
      H("video/mp4", { "Content-Length": "4096" }), { tabId: Number(id), frameId: 0, initiator: "https://www.facebook.com", statusCode: 200 }));
  }
  await settle();
  assert.equal(vm.runInContext("media.size", ctx), 50, "MEDIA_TABS records at most");
  assert.equal(vm.runInContext("media.has(60) && !media.has(1)", ctx), true, "the oldest go first");
  ok("Facebook Stories: reloaded tabs' records are bounded");
}

// Chrome can report a worker's requests without a frame. Only a Facebook worker in
// this Stories tab can supply a candidate, and its full MP4 must pass the header check.
{
  const page = "https://www.facebook.com/stories/123456789/987654323/";
  const cdn = "https://video.test.fbcdn.net/";
  const tab = { id: 4, url: page, incognito: false };
  const { api, listeners } = fakeApi({ firefox: false, tabs: { 4: tab, 5: { ...tab, id: 5 } } });
  let now = Date.now();
  load(api, false, { Date: class extends Date { static now() { return now; } } });
  const play = (url, headers, more = {}) => listeners.responseStarted(res(url, "xmlhttprequest", H("video/mp4", headers),
    { tabId: 4, frameId: -1, initiator: "https://www.facebook.com", ...more }));
  const ask = (duration) => new Promise((resolve) => listeners.message(
    { type: "video-played", story: true, height: 1280, duration }, { id: "ours", url: page, frameId: 0, tab }, resolve));
  const movie = (seconds) => MP4({ seconds, height: 1280, data: 128 << 10 });
  served = {};
  for (const id of [4, 5]) listeners.tabUpdated(id, { url: page });
  await settle();

  const file = cdn + "sliced.mp4?sig=Ab%2bc%2Fd%3D&key=a%20b~c";
  served[file] = { bytes: movie(11.111) };
  for (const start of [0, 4096]) {
    const end = start + 4095;
    play(file + "&bytestart=" + start + "&byteend=" + end, {
      "Content-Length": "4096", "Content-Range": "bytes " + start + "-" + end + "/" + served[file].bytes.length,
    }, { statusCode: 206 });
  }
  await settle();
  assert.equal((await ask(11.111)).played?.url, file, "one full URL with the original signed query");
  assert.ok(served[file].ranges?.length, "verified the full file's header");
  assert.deepEqual((await popupAsk(listeners, { type: "media", tab: 4 })).media, []);
  ok("Facebook Stories: worker slices identify a single verified MP4 outside the popup");

  const small = movie(12.222);
  const whole = { "Content-Length": String(small.length) };
  for (const [name, more] of [["origin", { initiator: "https://other.test" }], ["tab", { tabId: 5 }], ["frame", { frameId: 2 }]]) {
    const url = cdn + name + ".mp4";
    served[url] = { bytes: small };
    play(url, whole, more);
    await settle();
    assert.equal((await ask(12.222)).played, undefined, "wrong " + name);
    assert.equal(served[url].calls, undefined, "no probe for the wrong " + name);
  }
  const clip = cdn + "small.mp4";
  served[clip] = { bytes: small };
  play(clip, whole);
  await settle();
  assert.equal((await ask(12.222)).played?.url, clip);
  assert.deepEqual((await popupAsk(listeners, { type: "media", tab: 4 })).media, []);
  ok("Facebook Stories: small whole MP4 from this tab's Facebook worker only");

  const stale = movie(20);
  for (let i = 0; i < 16; i++) {
    const url = cdn + "old-" + i + ".mp4";
    served[url] = { bytes: stale };
    play(url, { "Content-Range": "bytes 0-4095/" + stale.length }, { statusCode: 206, frameId: 0 });
  }
  await settle();
  now += 1000;
  const fresh = cdn + "fresh.mp4";
  served[fresh] = { bytes: MP4({ seconds: 13.333, height: 1280, data: 2 << 20 }) };
  play(fresh, { "Content-Length": String(served[fresh].bytes.length) }, { frameId: 0 });
  await settle();
  assert.equal((await ask(13.333)).played?.url, fresh);
  ok("Facebook Stories: sixteen older range requests cannot crowd out a newer whole file");

  now += 1000;
  const retry = cdn + "retry.mp4";
  served[retry] = { status: 503, body: "" };
  play(retry, whole);
  await settle();
  assert.equal((await ask(14.444)).played, undefined);
  assert.ok(served[retry].calls?.length, "the first probe failed");
  served[retry] = { bytes: movie(14.444) };
  assert.equal((await ask(14.444)).played?.url, retry);
  ok("Facebook Stories: a failed header probe can recover on the next click");
}

// #2324: a page's own sound player whose <audio> plays a blob: (the page's script fetched the
// sound, here from an address with no extension, and plays it from memory). The fetch, smaller
// than a listed file, is kept apart (never in the media list); the button over that player asks
// what the tab played for a sound, and gets it; never for a video. A page's chime, a sound sent
// untyped, a failed answer: nothing.
{
  const R = "https://calls.test/api/recording/42";
  const page = "https://calls.test/recordings";
  const tabs = { 6: { id: 6, url: page, title: "Recordings", incognito: false } };
  const { api, calls, listeners } = fakeApi({ firefox: false, tabs });
  load(api, false);
  listeners.tabUpdated(6, { url: page });
  await settle();
  const at = (url, headers, more = {}) => res(url, "xmlhttprequest", headers, { tabId: 6, ...more });
  for (const d of [
    at(R, H("audio/wav", { "Content-Length": "132344" })),
    at("https://calls.test/static/chime.mp3", H("audio/mpeg", { "Content-Length": "6000" })),
    at("https://calls.test/api/recording/44", H("application/octet-stream", { "Content-Length": "500000" })),
    at("https://calls.test/api/recording/45", H("audio/mpeg", { "Content-Length": "500000" }), { statusCode: 404 }),
  ]) {
    listeners.responseStarted(d);
  }
  await settle();
  assert.deepEqual((await popupAsk(listeners, { type: "media", tab: 6 })).media, [], "never in the media list");
  const message = (m) => new Promise((r) => listeners.message(m, { id: "ours", url: page, frameId: 0, tab: tabs[6] }, (x) => r(JSON.parse(JSON.stringify(x)))));
  assert.deepEqual(await message({ type: "video-played", duration: 3, height: 0, audio: true, began: 0, nextBegan: 0, alone: true }), {
    played: { url: R, stream: false, ext: "wav", size: 132344, height: 0, duration: 0 },
  });
  assert.deepEqual(await message({ type: "video-played", duration: 3, height: 720, audio: false, alone: true }), {}, "a video: never a sound alone");
  // The click: the sound as the player's own file, with the type its server said.
  assert.equal((await message({ type: "video", url: page, src: R, played: R, direct: true, title: "Recordings" })).ok, true);
  const sent = natives(calls).filter((x) => x.video).at(-1);
  assert.deepEqual([sent.src, sent.direct, sent.mime], [R, true, "audio/wav"]);
  ok("#2324: a sound the page fetched and plays from memory goes as its sound player's own file, never listed");
}

// #3572: a page's own short sound (an <audio>'s 6 KB chime) is listed while MDM's minimum is 0,
// but the button never offers it as what the tab played, and a page whose player streams still
// says so beside it.
{
  const page = "https://tube.test/watch";
  const tabs = { 6: { id: 6, url: page, title: "Watch", incognito: false } };
  const frames = { 0: { href: page, players: [{ src: "blob:https://tube.test/1" }] } };
  const { api, listeners } = fakeApi({ firefox: false, tabs, frames });
  load(api, false);
  listeners.tabUpdated(6, { url: page });
  await settle();
  listeners.responseStarted(res("https://tube.test/s/chime.mp3", "media", H("audio/mpeg", { "Content-Length": "6000" }), { tabId: 6 }));
  await settle();
  const listed = await popupAsk(listeners, { type: "media", tab: 6 });
  assert.deepEqual([listed.media.map((m) => m.url), listed.streamed], [["https://tube.test/s/chime.mp3"], true], "listed, and the streamed player still said");
  const message = (m) => new Promise((r) => listeners.message(m, { id: "ours", url: page, frameId: 0, tab: tabs[6] }, (x) => r(JSON.parse(JSON.stringify(x)))));
  assert.deepEqual(await message({ type: "video-played", duration: 1, height: 0, audio: true, began: 0, nextBegan: 0, alone: true }), {}, "never the button's sound");
  ok("#3572: a page's chime listed at MDM's minimum 0, never the button's, the streamed player still said");
}

// #3572: a page's short sounds never push its video out of the tab's media (a dictionary's page
// playing 61 different 10 KB pronunciations after its lesson video): the video is still listed,
// sent from the list and read by the button as what the tab played; a short file's header is
// never read for the button.
{
  const page = "https://words.test/entry";
  const tabs = { 7: { id: 7, url: page, title: "Entry", incognito: false } };
  const { api, listeners } = fakeApi({ firefox: false, tabs });
  load(api, false);
  listeners.tabUpdated(7, { url: page });
  await settle();
  const V = "https://words.test/v/lesson.mp4";
  const T = "https://words.test/v/tick.mp4";
  listeners.responseStarted(res(V, "media", H("video/mp4", { "Content-Length": String(5 << 20) }), { tabId: 7 }));
  for (let i = 0; i < 61; i++) listeners.responseStarted(res(`https://words.test/say/${i}.mp3`, "media", H("audio/mpeg", { "Content-Length": "10240" }), { tabId: 7 }));
  listeners.responseStarted(res(T, "media", H("video/mp4", { "Content-Length": "6000" }), { tabId: 7 }));
  await settle();
  const listed = (await popupAsk(listeners, { type: "media", tab: 7 })).media.map((m) => m.url);
  assert.ok(listed.includes(V), `the video still listed (${listed.length} listed, first ${listed[0]})`);
  assert.ok(listed.includes(T) && listed.length <= 60, `the newest short files listed, within the cap (${listed.length})`);
  const message = (m) => new Promise((r) => listeners.message(m, { id: "ours", url: page, frameId: 0, tab: tabs[7] }, (x) => r(JSON.parse(JSON.stringify(x)))));
  fetched.length = 0;
  await message({ type: "video-played", duration: 30, height: 720, audio: false, alone: true });
  const read = fetched.map(([u]) => u);
  assert.ok(read.includes(V), `the video read as the button's candidate (read: ${JSON.stringify(read)})`);
  assert.ok(!read.includes(T), "a short file's header never read");
  assert.equal((await popupAsk(listeners, { type: "media-download", tab: 7, url: V })).ok, true, "sent from the list");
  ok("#3572: a page's short sounds never push its video out of the list or the button's files");
}

// #1092: Douyin names its posts (a slide's data-e2e-vid, ?modal_id=), and the button asks what the
// tab played only after a look-up found nothing.
{
  const source = readText("../../extension/video.js");
  const start = source.indexOf("  function playedWanted(");
  const playedWanted = new Function(`${source.slice(start, source.indexOf("\n  }\n", start) + 4)}\nreturn playedWanted;`)();
  for (const s of [{ state: "feed" }, { state: "failed", reason: "error" }, { state: "failed", reason: "no-ytdlp" }, { state: "ready", choices: [] }, { state: "failed", reason: "no-choices" }]) {
    assert.equal(playedWanted(s), true, JSON.stringify(s));
  }
  for (const s of [{ state: "ready", choices: [{ label: "720p" }] }, { state: "list" }, { state: "busy" }, { state: "off" }, { state: "late" }, { state: "unnamed" }, { state: "use-window" }, { state: "gone" }, null]) {
    assert.equal(playedWanted(s), false, JSON.stringify(s));
  }
  // Douyin's own pages, and one opened over a profile's (videoPage).
  const named = (href) =>
    videoPageOn(new URL(href), { querySelector: () => null, querySelectorAll: () => [] })({ parentElement: null, getAttribute: () => null, querySelectorAll: () => [] });
  assert.equal(named("https://www.douyin.com/video/7692732464107719962"), "https://www.douyin.com/video/7692732464107719962");
  assert.equal(
    named("https://www.douyin.com/user/self?modal_id=7704568510928004170&showSubTab=video&showTab=favorite_collection"),
    "https://www.douyin.com/video/7704568510928004170",
  );
  assert.equal(named("https://www.douyin.com/?recommend=1"), null);
  assert.equal(named("https://www.douyin.com/jingxuan?modal_id=12"), null);
  ok("#1092: Douyin's posts named; what the tab played asked only after a look-up found nothing");
}

// ---- #1496: the popup's Downloads tab and the toolbar button's count ------------------------

// The popup's shared pieces (popup-ui.js) in English: what a row says, which buttons it has, a
// name cut in its middle.
{
  const en = JSON.parse(readText("../../extension/_locales/en/messages.json"));
  const getMessage = (key, subs = []) => {
    const m = en[key];
    if (!m) return "";
    let text = m.message;
    for (const [name, p] of Object.entries(m.placeholders || {})) text = text.replaceAll(`$${name}$`, subs[Number(p.content.slice(1)) - 1] ?? "");
    return text;
  };
  const ctx = { chrome: { i18n: { getMessage, getUILanguage: () => "en-US" } }, console: quietConsole, URL };
  vm.runInNewContext(readText("../../extension/popup-ui.js"), ctx);
  const MB = 2 ** 20;
  const now = Date.UTC(2026, 10, 19, 12, 0, 0);
  const st = (d) => JSON.parse(JSON.stringify(ctx.statusOf(d, now, "en-US")));
  assert.deepEqual(st({ status: "Downloading", size: 48 * MB, downloaded: 12 * MB, speed: 2 * MB, left: 42 }), {
    text: "12 MB of 48 MB · 2 MB/s · 0:42 left",
    tone: "",
    bar: 0.25,
    busy: false,
  });
  // No size: how much came, a bar that can't measure; another MDM's row without `left`: from its speed.
  assert.deepEqual(st({ status: "Downloading", downloaded: 5 * MB, speed: MB }), { text: "5 MB · 1 MB/s", tone: "", bar: null, busy: true });
  assert.equal(st({ status: "Downloading", size: 10 * MB, downloaded: 4 * MB, speed: MB }).text, "4 MB of 10 MB · 1 MB/s · 0:06 left");
  assert.equal(st({ status: "Downloading", downloaded: 0, speed: 0 }).text, "Starting...");
  assert.equal(st({ status: "Stopped", size: 40 * MB, downloaded: 10 * MB }).text, "Paused · 25% · 10 MB of 40 MB");
  assert.equal(st({ status: "Queued", size: 2 ** 30, downloaded: 0 }).text, "Waiting · 1 GB");
  const done = (ago) => st({ status: "Complete", size: 48.7 * MB, downloaded: 48.7 * MB, exists: true, finished: (now - ago) / 1000 });
  assert.deepEqual(done(10e3), { text: "48.7 MB · Done", tone: "ok" });
  assert.deepEqual(done(2 * 3600e3), { text: "48.7 MB · 2 hours ago", tone: "" });
  assert.equal(done(26 * 3600e3).text, "48.7 MB · yesterday");
  assert.deepEqual(st({ status: "Complete", size: 1, exists: false }), { text: "File deleted or moved", tone: "muted" });
  assert.deepEqual(st({ status: "Error", error: "the server refused the connection" }), { text: "Failed: the server refused the connection", tone: "bad" });
  assert.deepEqual(st({ status: "Error" }), { text: "Failed", tone: "bad" });
  // The buttons: this computer's file, another MDM's (nothing that needs the file here), running, gone, failed.
  const on = (a) => Object.entries(a).filter(([, v]) => v).map(([k]) => k).sort();
  const d = { status: "Complete", exists: true, url: "https://files.example.com/a.zip", redownload: true };
  assert.deepEqual(on(ctx.actionsOf(d, { local: true, share: true })), ["again", "copyFile", "copyLink", "del", "folder", "open", "remove", "share"]);
  assert.deepEqual(on(ctx.actionsOf(d, { local: true, share: false })), ["again", "copyFile", "copyLink", "del", "folder", "open", "remove"], "no share sheet (Linux)");
  assert.deepEqual(on(ctx.actionsOf(d, { local: false, share: true })), ["copyLink", "remove"], "another MDM's: nothing that needs the file here");
  assert.deepEqual(on(ctx.actionsOf({ ...d, status: "Downloading", redownload: false }, { local: true })), ["copyLink", "folder", "pause"]);
  assert.deepEqual(on(ctx.actionsOf({ ...d, exists: false }, { local: true, share: true })), ["again", "copyLink", "folder", "remove"]);
  assert.deepEqual(on(ctx.actionsOf({ ...d, status: "Error", redownload: false }, { local: false })), ["copyLink", "remove", "resume"]);
  assert.ok(!ctx.actionsOf({ ...d, url: "javascript:alert(1)" }).copyLink, "only a web, FTP or magnet address is copied");
  // A long name keeps its start and its extension.
  const fits = (n) => (text) => Array.from(text).length <= n;
  const long = "HushGram-automated-release-workflow (4).zip";
  const cut = ctx.middleCut(long, fits(24));
  assert.ok(Array.from(cut).length <= 24 && cut.startsWith("HushGram") && cut.endsWith("(4).zip") && cut.includes("…"), cut);
  assert.equal(ctx.middleCut("short.zip", fits(24)), "short.zip");
  assert.ok(ctx.middleCut("abcdefghijklmnopqrstuvwxyz", fits(10)).length <= 10);
  // Sizes and speeds in the browser's language.
  assert.equal(ctx.sizeText(1536, "en-US"), "1.5 kB");
  assert.equal(ctx.speedText(3 * MB, "de"), "3 MB/s");
  assert.equal(ctx.clockText(3725), "1:02:05");
  assert.equal(ctx.actWhyText("missing"), "Its file is no longer where it was saved (moved or deleted).");
  assert.equal(ctx.actWhyText("odd"), "That didn't work. Try again.");
  ok("#1496 the popup's rows: status lines, buttons, cut names");
}

// #1613: a copy loaded by hand says so in its popup, with its browser's store; the store's copy,
// a policy's, one another program installed (Chrome adding the store's copy from MDM's setup)
// and "other" say nothing. popup-ui.js installNote, and popup.js showInstall as the popup runs it
// (management.getSelf, which needs no "management" permission; none in Safari).
{
  const en = JSON.parse(readText("../../extension/_locales/en/messages.json"));
  const getMessage = (key) => (en[key] ? en[key].message : "");
  const ctx = { chrome: { i18n: { getMessage, getUILanguage: () => "en-US" } }, console: quietConsole, URL };
  vm.runInNewContext(readText("../../extension/popup-ui.js"), ctx);
  const AMO = "https://addons.mozilla.org/firefox/addon/mister-download-manager/";
  const CWS = "https://chromewebstore.google.com/detail/mister-download-manager/ejoleppdfgjdndddcjoehopknmlglojp";
  const note = (installType, firefox) => JSON.parse(JSON.stringify(ctx.installNote({ installType }, firefox)));
  assert.deepEqual(note("development", false), {
    text: "This copy was loaded by hand and won't update itself.",
    link: "Add it from the Chrome Web Store",
    href: CWS,
  });
  assert.deepEqual(note("development", true), {
    text: "This copy was loaded by hand: it won't update itself, and the browser removes it when it restarts.",
    link: "Add it from addons.mozilla.org",
    href: AMO,
  });
  for (const type of ["normal", "admin", "sideload", "other", undefined]) {
    for (const firefox of [false, true]) assert.equal(ctx.installNote({ installType: type }, firefox), null, `${type}, firefox ${firefox}`);
  }
  assert.equal(ctx.installNote(null, false), null, "no answer: nothing");
  // The links are the ones the README and the website use.
  const readme = readText("../../README.md");
  const site = readText("../website/build.py");
  assert.ok(readme.includes(AMO) && readme.includes(CWS), "the README's store links");
  assert.ok(site.includes(`AMO = "${AMO}"`) && site.includes(`CWS = "${CWS}"`), "the website's store links");

  // popup.js' showInstall against a fake popup: what its line shows for each browser and answer.
  const popup = readText("../../extension/popup.js");
  const at = popup.indexOf("async function showInstall(");
  const body = popup.slice(at, popup.indexOf("\n}\n", at) + 2);
  const shown = async ({ firefox, self, safari = false, management = true }) => {
    const els = Object.fromEntries(["by-hand", "by-hand-text", "by-hand-store"].map((id) => [id, { hidden: true, textContent: "", href: "" }]));
    const ext = {
      runtime: { getManifest: () => (safari ? { browser_specific_settings: { safari: {} } } : {}) },
      ...(management ? { management: { getSelf: () => (self instanceof Error ? Promise.reject(self) : Promise.resolve(self)) } } : {}),
    };
    const run = new Function("ext", "firefox", "$", "installNote", `${body}\nreturn showInstall();`);
    await run(ext, firefox, (id) => els[id], ctx.installNote);
    return els["by-hand"].hidden ? null : [els["by-hand-text"].textContent, els["by-hand-store"].textContent, els["by-hand-store"].href];
  };
  assert.deepEqual(await shown({ firefox: false, self: { installType: "development" } }), [en.popup_by_hand.message, en.popup_store_chrome.message, CWS]);
  assert.deepEqual(await shown({ firefox: true, self: { installType: "development" } }), [en.popup_by_hand_firefox.message, en.popup_store_firefox.message, AMO]);
  for (const installType of ["normal", "admin", "sideload", "other"]) {
    assert.equal(await shown({ firefox: false, self: { installType } }), null, `Chromium ${installType}`);
    assert.equal(await shown({ firefox: true, self: { installType } }), null, `Firefox ${installType}`);
  }
  // Safari (no getSelf; its extension comes only with the app), no management at all, a refusal.
  assert.equal(await shown({ firefox: false, safari: true, self: { installType: "development" } }), null, "Safari");
  assert.equal(await shown({ firefox: false, management: false }), null, "no management API");
  assert.equal(await shown({ firefox: true, self: new Error("refused") }), null, "getSelf refused");
  // No "management" permission for it, in any manifest.
  for (const m of ["manifest.json", "manifest.firefox.json", "manifest.safari.json"]) {
    const j = JSON.parse(readText(`../../extension/${m}`));
    assert.ok(![...(j.permissions || []), ...(j.optional_permissions || [])].includes("management"), `${m} asks no "management" permission`);
  }
  ok("#1613 a copy loaded by hand says it won't update itself, with its store; the store's, a policy's or a sideloaded one says nothing");
}

// Another MDM's list cut to the popup's view as the app cuts its own (mdm_ipc RecentAnswer::of,
// its test recent_view_filters_counts_and_limits: the same downloads, the same answers).
{
  const { api } = fakeApi({ firefox: false });
  const ctx = load(api, false);
  const row = (id, file, status) => ({ id, file, url: `https://files.example.com/${file}`, status });
  const all = [
    row(1, "Report final.pdf", "Complete"),
    row(2, "report draft.docx", "Error"),
    row(3, "holiday.mp4", "Downloading"),
    row(4, "report-2.zip", "Downloading"),
    row(5, "notes.txt", "Stopped"),
    row(6, "report 3.pdf", "Complete"),
  ];
  const view = (filter, search, limit) => JSON.parse(JSON.stringify(ctx.recentView(all, { filter, search, limit }, 9)));
  const ids = (v) => v.downloads.map((x) => x.id);
  const every = view("all", "", 50);
  assert.deepEqual(ids(every), [6, 5, 4, 3, 2, 1]);
  assert.deepEqual(every.counts, { all: 6, running: 2, done: 2, failed: 1 });
  assert.deepEqual([every.running, every.speed], [2, 9]);
  const reports = view("done", "REPORT", 50);
  assert.deepEqual(ids(reports), [6, 1]);
  assert.deepEqual(reports.counts, { all: 4, running: 1, done: 2, failed: 1 });
  assert.equal(reports.running, 2);
  assert.deepEqual(ids(view("all", "report files.example", 50)), [6, 4, 2, 1]);
  assert.deepEqual(ids(view("all", "report mp4", 50)), []);
  assert.deepEqual(ids(view("running", "", 50)), [4, 3]);
  assert.deepEqual(ids(view("failed", "", 50)), [2]);
  assert.deepEqual(ids(view("paused", "", 2)), [6, 5]);
  assert.deepEqual(ids(view("all", "", 0)), []);
  const many = Array.from({ length: 500 }, (_, i) => row(i + 1, "a.bin", "Complete"));
  const capped = ctx.recentView(many, { filter: "all", search: "", limit: 10000 });
  assert.deepEqual([capped.downloads.length, capped.downloads[0].id], [200, 500]);
  // The same cases as the app's own test.
  const rust = readText("../../crates/ipc/src/api.rs");
  assert.ok(rust.includes('row(4, "report-2.zip", "Downloading")') && rust.includes('ask("done", "REPORT", 50)'), "the app's test has the same cases");
  ok("#1496 another MDM's list: the same view as the app's");
}

// A popup's port (as popup-downloads.js opens it): what it is sent, and what it can do.
function popupPort(sender = { id: "ours", url: "chrome-extension://ours/popup.html" }) {
  const posted = [];
  const heard = [];
  const ended = [];
  return {
    posted,
    port: {
      name: "recent",
      sender,
      onMessage: { addListener: (f) => heard.push(f) },
      onDisconnect: { addListener: (f) => ended.push(f) },
      postMessage: (m) => posted.push(JSON.parse(JSON.stringify(m))),
    },
    send: (m) => heard.forEach((f) => f(m)),
    close: () => ended.forEach((f) => f()),
  };
}
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (what, ms, check) => {
  const end = Date.now() + ms;
  for (;;) {
    const got = await check();
    if (got) return got;
    if (Date.now() > end) throw new Error(`waited for ${what}`);
    await wait(20);
  }
};

// This computer's MDM: one native port for the list (not a helper per question), the file type
// icons sent once, the toolbar button's count while something runs, the buttons' messages; a
// page's script can't ask; the port closes once nothing runs and the popup is closed.
{
  let running = 2;
  const list = (m) => ({
    downloads: m.recent.limit
      ? [{ id: 3, file: "a.zip", url: "https://files.example.com/a.zip", path: "C:\\dl\\a.zip", status: "Complete", size: 5, downloaded: 5, speed: 0, exists: true, icon: "zip" }]
      : [],
    counts: { all: 1, running: 0, done: 1, failed: 0 },
    running,
    speed: 0,
    icons: m.recent.have.includes("zip") ? {} : { zip: "data:image/png;base64,iVBORw0KGgo=" },
    share: true,
  });
  const reply = (m) => (m.recent ? { ok: true, recent: list(m) } : m.downloadAct ? { ok: true, act: { done: true } } : { ok: true });
  const { api, calls, listeners } = fakeApi({ firefox: false, reply, nativePort: true });
  load(api, false);
  await settle();
  const badges = () => calls.filter((c) => c[0] === "badge").map((c) => c[1]);
  const recents = () => calls.filter((c) => c[0] === "native" && c[2].recent).map((c) => c[2].recent);
  // A download handed over: the count is watched.
  listeners.determining({ id: 70, url: "https://x/big.zip", filename: "big.zip" }, () => {});
  await until("the count", 3000, () => badges().includes("2"));
  assert.equal(recents()[0].limit, 0, "the badge asks for counts only");
  // The popup's port: the list, the icons once.
  const p = popupPort();
  listeners.connect(p.port);
  p.send({ type: "ask", ask: { filter: "done", search: "a", limit: 60, px: 48 } });
  await until("the popup's list", 3000, () => p.posted.length);
  const first = p.posted[0];
  assert.deepEqual([first.type, first.ok, first.remote, first.list.downloads[0].file, first.px], ["list", true, null, "a.zip", 48]);
  assert.equal(first.icons.zip, "data:image/png;base64,iVBORw0KGgo=");
  const asked = recents().at(-1);
  assert.deepEqual([asked.filter, asked.search, asked.limit, asked.px], ["done", "a", 60, 48]);
  await until("the second answer", 3000, () => p.posted.length >= 2);
  assert.deepEqual(p.posted[1].icons, {}, "an icon is sent once");
  assert.deepEqual(recents().at(-1).have, ["zip"], "the app is told which icons are here");
  assert.equal(calls.filter((c) => c[0] === "port-open").length, 1, "one helper for all the questions");
  // A page's script can't open that port.
  const page = popupPort({ id: "ours", url: "https://evil.test/", tab: { id: 4 } });
  listeners.connect(page.port);
  page.send({ type: "ask", ask: { limit: 60 } });
  // The buttons.
  assert.deepEqual(await popupAsk(listeners, { type: "download-act", act: "folder", id: 3 }), { ok: true, why: null });
  assert.deepEqual(calls.filter((c) => c[0] === "native" && c[2].downloadAct).map((c) => c[2].downloadAct), [{ act: "folder", id: 3 }]);
  await wait(1100);
  assert.equal(page.posted.length, 0, "never answered");
  // Nothing runs any more, and the popup closes: the count goes, the helper's port closes.
  running = 0;
  p.close();
  await until("the count gone", 6000, () => badges().at(-1) === "");
  await until("the port closed", 6000, () => calls.some((c) => c[0] === "port-closed"));
  ok("#1496 this computer's list: one port, icons once, the count, the buttons; never for a page");
}

// MDM not running, an older helper (which refuses the question), a button that can't: said so,
// and the browser still counts as connected.
{
  const replies = [{ ok: false, appState: "off" }, { ok: false, why: "refused", error: "not an http(s) or ftp(s) URL" }];
  const reply = (m) => (m.recent ? replies[0] : m.downloadAct ? { ok: false, act: { done: false, why: "missing" } } : { ok: true });
  const { api, store, listeners } = fakeApi({ firefox: false, reply, nativePort: true });
  load(api, false);
  await settle();
  const p = popupPort();
  listeners.connect(p.port);
  await until("the popup's word", 3000, () => p.posted.length);
  assert.deepEqual([p.posted[0].ok, p.posted[0].appState, p.posted[0].why], [false, "off", null]);
  replies.shift();
  await until("an older helper's word", 3000, () => p.posted.some((x) => x.appState === "old"));
  assert.equal(store.status && store.status.why, null, "still connected");
  assert.deepEqual(await popupAsk(listeners, { type: "download-act", act: "copy-file", id: 3 }), { ok: false, why: "missing" });
  p.close();
  ok("#1496 MDM not running, an older helper, a button refused: said, still connected");
}

// Another MDM (#157): its remote control's list cut to the view, no icons, nothing that needs
// the file here; pause, resume and remove go to its API.
{
  const { api, listeners } = fakeApi({ firefox: false, nativePort: true });
  await api.storage.local.set({ remote: { url: "https://srv.test:8463/", token: "tok" }, remotes: [{ url: "https://srv.test:8463/", token: "tok" }] });
  served["https://srv.test:8463/api/list"] = {
    body: JSON.stringify({
      downloads: [
        { id: 1, file: "old.iso", url: "https://files.example.com/old.iso", path: "", status: "Complete", size: 9, downloaded: 9, speed: 0 },
        { id: 2, file: "new.zip", url: "https://files.example.com/new.zip", path: "", status: "Downloading", size: 9, downloaded: 3, speed: 3 },
      ],
      speed: 3,
    }),
  };
  let acted = null;
  served["https://srv.test:8463/api/act"] = (opts) => {
    acted = JSON.parse(opts.body);
    return { body: JSON.stringify({ done: acted.ids, skipped: [] }) };
  };
  load(api, false);
  await settle();
  const p = popupPort();
  listeners.connect(p.port);
  p.send({ type: "ask", ask: { filter: "all", search: "", limit: 60, px: 24 } });
  await until("the server's list", 3000, () => p.posted.length);
  const got = p.posted.at(-1);
  assert.deepEqual([got.ok, got.remote, got.list.downloads.map((d) => d.id), got.list.share], [true, "https://srv.test:8463/", [2, 1], false]);
  const listCall = fetched.filter((f) => f[0] === "https://srv.test:8463/api/list");
  assert.ok(listCall.length && listCall.every((f) => f[1] === "omit"), "no cookies to the server");
  assert.deepEqual(await popupAsk(listeners, { type: "download-act", act: "pause", id: 2 }), { ok: true });
  assert.deepEqual(acted, { action: "pause", ids: [2] });
  assert.deepEqual(await popupAsk(listeners, { type: "download-act", act: "resume", id: 2 }), { ok: true });
  assert.deepEqual(acted, { action: "start", ids: [2] });
  assert.deepEqual(await popupAsk(listeners, { type: "download-act", act: "open", id: 1 }), { ok: false, why: "unsupported" });
  assert.deepEqual(await popupAsk(listeners, { type: "download-act", act: "delete", id: 1 }), { ok: false, why: "unsupported" });
  p.close();
  delete served["https://srv.test:8463/api/list"];
  delete served["https://srv.test:8463/api/act"];
  ok("#1496 another MDM's list: its view, no icons, only what its remote control does");
}

// The permissions don't grow for the list: the popup copies a link and asks the app for the rest.
{
  const before = { chrome: ["downloads", "contextMenus", "nativeMessaging", "cookies", "storage", "webRequest", "scripting", "declarativeNetRequestWithHostAccess", "proxy"], firefox: ["downloads", "contextMenus", "nativeMessaging", "cookies", "storage", "webRequest", "webRequestBlocking", "scripting"] };
  assert.deepEqual(JSON.parse(readText("../../extension/manifest.json")).permissions, before.chrome);
  assert.deepEqual(JSON.parse(readText("../../extension/manifest.firefox.json")).permissions, before.firefox);
  const pack = readText("./pack.ps1");
  for (const f of ["popup-ui.js", "popup-downloads.js"]) assert.ok(pack.includes(`"${f}"`), `pack.ps1 copies ${f}`);
  ok("#1496 no new permissions; the popup's new scripts are packed");
}

// The e2e's tabs (tools/extension/e2e.mjs): a session's `tab` hands out an extension's page only
// once it loaded. Chrome's Target.createTarget answers while the popup is still being read, its
// Reset button there for hundreds of milliseconds before popup.js gives it its listener: calm's
// click on it then did nothing, and "the button's places forgotten" timed out in Chrome only.
{
  const e2e = readText("./e2e.mjs");
  const loaded = /export const PAGE_LOADED = '([^']+)';/.exec(e2e);
  assert.ok(loaded, "e2e.mjs says what a loaded page is (PAGE_LOADED)");
  const isLoaded = (readyState, protocol) => new Function("document", "location", `return ${loaded[1]};`)({ readyState }, { protocol });
  assert.equal(isLoaded("loading", "chrome-extension:"), false, "a popup still being read (its scripts not run) isn't loaded");
  assert.equal(isLoaded("interactive", "moz-extension:"), false, "nor one waiting for its pictures");
  assert.equal(isLoaded("complete", "about:"), false, "nor the blank page a new tab starts on");
  assert.equal(isLoaded("complete", "chrome-extension:"), true, "a popup whose scripts ran is");
  // Each browser's `tab` (Chromium's, Firefox's) waits for it before it returns the tab.
  const tabs = [...e2e.matchAll(/\n {4}const tab = async \(url\) => \{\n([\s\S]*?)\n {4}\};/g)].map((m) => m[1]);
  assert.equal(tabs.length, 2, "e2e.mjs has Chromium's and Firefox's tab");
  for (const body of tabs) {
    const wait = body.search(/await until\([^\n]*\bev\(PAGE_LOADED\)/);
    assert.ok(wait > 0 && wait < body.lastIndexOf("return { evaluate: ev"), "the tab is handed out once its page loaded");
  }
  ok("the e2e's tabs are handed out once their page loaded (calm's Reset in Chrome)");
}
// #2182: Firefox's `install` refreshes `session.base` after the add-on updates (as `fullscreen`
// does, so later cases opening its pages don't use the uninstalled copy's UUID), and `videoButton`
// unlists the lab site in `finally` (with `calmButton`, `outsideButton`, `schemeButton` and
// `reconnect` keeping their own `labUnlisted` guard).
{
  const e2e = readText("./e2e.mjs");
  const firefoxBlock = /\nasync function firefox\([\s\S]*?\n\}\n/.exec(e2e);
  assert.ok(firefoxBlock, "e2e.mjs has firefox()");
  const installMatch = /install:\s*async\s*\(dir\)\s*=>\s*\{([\s\S]*?)\n {6}\},/.exec(firefoxBlock[0]);
  assert.ok(installMatch, "firefox() defines install(dir)");
  const installBody = installMatch[1];
  assert.ok(installBody.includes("id === FIREFOX_ID"), "install checks for our Firefox add-on ID");
  assert.ok(installBody.includes("WebExtensionPolicy") && installBody.includes("extensions.webextensions.uuids"), "install resolves the new moz-extension UUID via inBrowser");
  assert.ok(/if\s*\(!base\)\s*throw\b/.test(installBody), "install throws if no UUID is found");
  assert.ok(installBody.includes("session.base = base"), "install updates session.base");

  const videoBlock = /\nasync function videoButton\([\s\S]*?\n\}\n/.exec(e2e);
  assert.ok(videoBlock, "e2e.mjs has videoButton()");
  assert.ok(/try\s*\{[\s\S]*?await neverHere\(\);[\s\S]*?\}\s*finally\s*\{\s*await labUnlisted\(\);\s*\}/.test(videoBlock[0]), "videoButton unlists the lab site in finally");

  for (const [label, fnPattern] of [
    ["calmButton", /\nasync function calmButton\([\s\S]*?\n\}\n/],
    ["outsideButton", /\nasync function outsideButton\([\s\S]*?\n\}\n/],
    ["schemeButton", /\nasync function schemeButton\([\s\S]*?\n\}\n/],
    ["reconnect", /\n  async reconnect\(t\)\s*\{[\s\S]*?\n  \},\n/],
  ]) {
    const fn = fnPattern.exec(e2e);
    assert.ok(fn && fn[0].includes("await labUnlisted();"), `${label} retains await labUnlisted()`);
  }
  ok("#2182: Firefox reinstall refreshes session.base and videoButton unlists the lab site in finally");
}
// #1781: the popup's Find images. pageImages, in a page (a fake DOM here; e2e.mjs `images` runs it
// in real browsers): each picture at the largest size its srcset and <picture> list, a lazy
// loader's apart, links straight to pictures; each address once, absolute, no data:; the sizes
// the page tells. Then the tab's frames together, typed; the kept ones to Link grabber as the
// menu's "Download all links" sends a page's links.
{
  const ctx = load(fakeApi({ firefox: false }).api, false);
  const base = "https://pics.test/g/";
  const abs = (u) => new URL(u, base).href;
  const PIXEL = "data:image/gif;base64,R0lGODlhAQABAAAAACw=";
  const el = (tagName, attrs = {}, more = {}) => ({ tagName, getAttribute: (n) => (n in attrs ? attrs[n] : null), ...more });
  // An <img>: its attributes, the size it shows at, the address it shows, its parent.
  const img = (attrs, [naturalWidth, naturalHeight] = [0, 0], current = attrs.src || "", parentElement = null) =>
    el("IMG", attrs, { naturalWidth, naturalHeight, currentSrc: current ? abs(current) : "", parentElement });
  const picture = el("PICTURE");
  picture.children = [el("SOURCE", { type: "image/webp", srcset: "p2-600.webp 600w, p2.webp 1200w" })];
  const imgs = [
    img({ src: "icon.png" }, [48, 48]),
    img({ src: "p1-small.jpg", srcset: "p1-small.jpg 400w,p1.jpg   1600w" }, [400, 300]),
    img({ src: "p2.jpg" }, [300, 200], "p2-600.webp", picture),
    img({ src: "p1.jpg" }, [1600, 1200]),
    img({ src: "p3-thumb.png" }, [200, 150]),
    // Shown at 2x: naturalWidth is the file's 600 px over 2.
    img({ src: "p4.gif", srcset: "p4@2x.gif 2x" }, [300, 200], "p4@2x.gif"),
    // Not loaded yet: its placeholder says nothing of the picture.
    img({ src: PIXEL, "data-src": "p5.avif" }, [1, 1]),
    img({ src: PIXEL }, [1, 1]),
    // An image service's addresses, commas in them.
    img({ srcset: "https://cdn.test/w_300,h_200/a.jpg 300w, https://cdn.test/w_900,h_600/a.jpg 900w" }, [300, 200], "https://cdn.test/w_300,h_200/a.jpg"),
    img({ src: "https://cdn.test/img?id=7&fm=webp" }, [640, 480]),
    // A lazy loader's own srcset, beside the small picture it shows now.
    img({ src: "p6-tiny.jpg", "data-srcset": "p6-800.jpg 800w, p6-2000.jpg 2000w" }, [40, 30]),
    img({ src: "blob:https://pics.test/1234" }, [500, 500]),
  ];
  picture.children.push(imgs[2]);
  const anchors = ["p1.jpg", "p3.png", "p3.png#zoom", "notes.pdf", "view.php?img=1.jpg", "ftp://pics.test/raw.tif", "javascript:void 0"].map((h) => el("A", {}, { href: abs(h) }));
  ctx.document = { baseURI: base, querySelectorAll: (q) => (q === "img" ? imgs : q === "a[*|href]" ? anchors : []) };
  const found = JSON.parse(JSON.stringify(ctx.pageImages()));
  assert.deepEqual(found, [
    { url: abs("icon.png"), w: 48, h: 48, type: "" },
    { url: abs("p1.jpg"), w: 1600, h: 1200, type: "" },
    { url: abs("p2.webp"), w: 1200, h: 800, type: "image/webp" },
    { url: abs("p3-thumb.png"), w: 200, h: 150, type: "" },
    { url: abs("p4@2x.gif"), w: 600, h: 400, type: "" },
    { url: abs("p5.avif"), w: 0, h: 0, type: "" },
    { url: "https://cdn.test/w_900,h_600/a.jpg", w: 900, h: 600, type: "" },
    { url: "https://cdn.test/img?id=7&fm=webp", w: 640, h: 480, type: "" },
    { url: abs("p6-tiny.jpg"), w: 40, h: 30, type: "" },
    { url: abs("p6-2000.jpg"), w: 2000, h: 0, type: "" },
    { url: abs("p3.png"), w: 0, h: 0, type: "", link: true },
  ]);
  // Typed by extension, else the query's format, else its <source>'s type.
  const typed = [
    ["https://x.test/a.JPG", "", "JPEG"],
    ["https://x.test/a.jpeg?v=2", "", "JPEG"],
    ["https://x.test/a.png", "image/webp", "PNG"],
    ["https://x.test/img?id=7&fm=webp", "", "WEBP"],
    ["https://x.test/img?format=avif", "", "AVIF"],
    ["https://x.test/pic", "image/svg+xml", "SVG"],
    ["https://x.test/pic", "image/jxl", "JXL"],
    ["https://x.test/a.tif", "", "TIFF"],
    ["https://x.test/pic", "", "other"],
    ["https://x.test/a.raw", "", "other"],
  ];
  for (const [u, mime, want] of typed) assert.equal(ctx.imageType(u, mime), want, u);
  // Download selected links: the pictures and links in the selection only.
  const inSelection = new Set([imgs[1], imgs[6], anchors[1]]);
  ctx.getSelection = () => ({ rangeCount: 1, containsNode: (n, partly) => partly === true && inSelection.has(n) });
  assert.deepEqual(JSON.parse(JSON.stringify(ctx.pageImages(true))).map((i) => i.url), [abs("p1.jpg"), abs("p5.avif"), abs("p3.png")]);
  ctx.getSelection = () => ({ rangeCount: 0, containsNode: () => true });
  assert.deepEqual(JSON.parse(JSON.stringify(ctx.pageImages(true))), [], "no selection, none");
  ok("#1781 Find images: the largest size listed, lazy ones apart, links to pictures, each once, no data:; a selection's");
}
{
  const page = "https://pics.test/g/";
  const frames = [
    [{ url: `${page}p1.jpg`, w: 1600, h: 1200, type: "" }, { url: `${page}icon.png`, w: 48, h: 48, type: "" }, { url: `${page}p2`, w: 1200, h: 800, type: "image/webp" }],
    // A frame's: one the page has (its size kept), an ad, nothing that isn't http(s).
    [{ url: `${page}p1.jpg`, w: 0, h: 0, type: "" }, { url: "https://ads.test/banner.gif", w: 728, h: 90, type: "" }, { url: "data:image/png;base64,AAAA", w: 1, h: 1 }, null],
    "not a list",
  ];
  const run = (opts) => {
    const f = fakeApi({ firefox: false, tabs: { 9: { id: 9, url: page, incognito: false, status: "complete" } }, ...opts });
    load(f.api, false);
    return f;
  };
  let f = run({ pageImages: frames });
  await settle();
  const r = await popupAsk(f.listeners, { type: "images", tab: 9 });
  assert.equal(r.readable, true);
  assert.deepEqual(r.images, [
    { url: `${page}p1.jpg`, w: 1600, h: 1200, type: "JPEG" },
    { url: `${page}icon.png`, w: 48, h: 48, type: "PNG" },
    { url: `${page}p2`, w: 1200, h: 800, type: "WEBP" },
    { url: "https://ads.test/banner.gif", w: 728, h: 90, type: "GIF" },
  ]);
  assert.equal(natives(f.calls).filter((m) => m.links).length, 0, "finding them sends nothing");
  // A page no extension may read: said so.
  f = run({});
  await settle();
  assert.deepEqual(await popupAsk(f.listeners, { type: "images", tab: 9 }), { readable: false, images: [] });
  // Sent: the http(s) ones, once each, with the tab's address as their referrer, as the menu's.
  f = run({ pageImages: frames });
  await settle();
  const links = [`${page}p1.jpg`, `${page}p2`, `${page}p1.jpg`, "javascript:alert(1)", "data:image/png;base64,AAAA", 7, "https://ads.test/banner.gif"];
  assert.deepEqual(await popupAsk(f.listeners, { type: "images-send", tab: 9, links }), { ok: true });
  const sent = natives(f.calls).filter((m) => m.links);
  assert.equal(sent.length, 1);
  assert.deepEqual(sent[0].links, [`${page}p1.jpg`, `${page}p2`, "https://ads.test/banner.gif"]);
  assert.deepEqual([sent[0].referrer, sent[0].private, typeof sent[0].cookies], [page, false, "string"]);
  assert.deepEqual(f.calls.filter((c) => c[0] === "openTab"), []);
  assert.deepEqual(await popupAsk(f.listeners, { type: "images-send", tab: 9, links: ["data:x"] }), { ok: false, why: "none" });
  // MDM not running: the answer says why, and the help page's section opens, as for the menu.
  f = run({ pageImages: frames, reply: { ok: false, why: "not-running" } });
  await settle();
  const failed = await popupAsk(f.listeners, { type: "images-send", tab: 9, links: [`${page}p1.jpg`] });
  assert.deepEqual([failed.ok, failed.why], [false, "not-running"]);
  assert.ok(f.calls.some((c) => c[0] === "openTab" && c[1].endsWith("#not-running")));
  // The popup's look-up: in every frame, the whole page.
  f = run({ pageImages: frames });
  await settle();
  await popupAsk(f.listeners, { type: "images", tab: 9 });
  assert.deepEqual(f.calls.filter((c) => c[0] === "pageImages").map((c) => c.slice(1)), [[{ tabId: 9, allFrames: true }, [false]]]);

  // The right-click menu's Download all links: the page's links, then the pictures located on
  // the page and its frames (the same finder, none left out), marked as such (pageImages); a
  // picture the page links to stays a link (also when the link names it with a #fragment), and
  // isn't sent twice. Download selected links: the selection's, in the frame clicked.
  const shown = [
    [
      { url: `${page}p1.jpg`, w: 1600, h: 1200, type: "" },
      { url: `${page}full.png`, w: 0, h: 0, type: "", link: true },
    ],
    // A frame's: the banner shown there; its link to a picture is a link (in that frame only).
    [{ url: "https://ads.test/banner.gif", w: 728, h: 90, type: "" }, { url: "https://ads.test/big.jpg", w: 0, h: 0, type: "", link: true }],
  ];
  f = run({ pageImages: shown, pageLinks: [`${page}a.zip`, `${page}full.png`, "https://ads.test/banner.gif#ad"] });
  await settle();
  await f.listeners.menu({ menuItemId: "mdm-all", pageUrl: page, frameId: 0 }, { id: 9, incognito: false });
  await settle();
  assert.deepEqual(f.calls.filter((c) => c[0] === "pageImages").map((c) => c.slice(1)), [[{ tabId: 9, allFrames: true }, [false]]]);
  const pageSent = natives(f.calls).filter((m) => m.links);
  assert.equal(pageSent.length, 1);
  assert.deepEqual(pageSent[0].links, [`${page}a.zip`, `${page}full.png`, "https://ads.test/banner.gif#ad", `${page}p1.jpg`]);
  assert.deepEqual(pageSent[0].pageImages, [`${page}p1.jpg`]);
  assert.deepEqual([pageSent[0].referrer, pageSent[0].private, pageSent[0].cookies], [page, false, "sid=1"]);
  f = run({ pageImages: [shown[0]], pageLinks: [`${page}a.zip`] });
  await settle();
  await f.listeners.menu({ menuItemId: "mdm-selected", pageUrl: page, frameId: 3 }, { id: 9, incognito: false });
  await settle();
  assert.deepEqual(f.calls.filter((c) => c[0] === "pageImages").map((c) => c.slice(1)), [[{ tabId: 9, frameIds: [3] }, [true]]], "the selection's, in its frame");
  assert.deepEqual(natives(f.calls).filter((m) => m.links).map((m) => [m.links, m.pageImages]), [[[`${page}a.zip`, `${page}p1.jpg`], [`${page}p1.jpg`]]]);
  // A page with no links but pictures: they go; a page no extension may read: its links alone,
  // nothing marked.
  f = run({ pageImages: shown, pageLinks: [] });
  await settle();
  await f.listeners.menu({ menuItemId: "mdm-all", pageUrl: page, frameId: 0 }, { id: 9, incognito: false });
  await settle();
  assert.deepEqual(natives(f.calls).filter((m) => m.links)[0].pageImages, [`${page}p1.jpg`, "https://ads.test/banner.gif"]);
  f = run({ pageLinks: [`${page}a.zip`] });
  await settle();
  await f.listeners.menu({ menuItemId: "mdm-all", pageUrl: page, frameId: 0 }, { id: 9, incognito: false });
  await settle();
  assert.deepEqual(natives(f.calls).filter((m) => m.links).map((m) => [m.links, m.pageImages]), [[[`${page}a.zip`], undefined]]);
  // Too long for one message: each part names its own pictures, measured with them.
  const many = Array.from({ length: 30000 }, (_, k) => `${page}f/${String(k).padStart(6, "0")}-${"x".repeat(40)}.zip`);
  const pics = Array.from({ length: 6000 }, (_, k) => ({ url: `${page}i/${String(k).padStart(6, "0")}-${"y".repeat(40)}.jpg`, w: 0, h: 0, type: "" }));
  f = run({ pageImages: [pics], pageLinks: many });
  await settle();
  await f.listeners.menu({ menuItemId: "mdm-all", pageUrl: page, frameId: 0 }, { id: 9, incognito: false });
  await settle();
  const parts = natives(f.calls).filter((m) => m.links);
  assert.ok(parts.length >= 2, `${parts.length} parts`);
  assert.deepEqual(parts.flatMap((m) => m.links), [...many, ...pics.map((i) => i.url)]);
  assert.deepEqual(parts.flatMap((m) => m.pageImages), pics.map((i) => i.url));
  for (const m of parts) {
    assert.ok(m.pageImages.every((u) => m.links.includes(u)), "a part's pictures are its own links");
    assert.ok(JSON.stringify(m).length <= 1 << 20, `a part of ${JSON.stringify(m).length} bytes`);
  }

  // The popup's filters (popup.js imagesKept): as wide and high as typed where the size is
  // known, a size the page doesn't give kept; the types switched off left out.
  const popup = readText("../../extension/popup.js");
  const at = popup.indexOf("function imagesKept(");
  const imagesKept = new Function(`${popup.slice(at, popup.indexOf("\n}\n", at) + 2)}\nreturn imagesKept;`)();
  const all = [
    { url: "a", w: 48, h: 48, type: "PNG" },
    { url: "b", w: 1600, h: 1200, type: "JPEG" },
    { url: "c", w: 0, h: 0, type: "AVIF" },
    { url: "d", w: 2000, h: 0, type: "JPEG" },
    { url: "e", w: 600, h: 200, type: "GIF" },
  ];
  const kept = (off, w, h) => imagesKept(all, new Set(off), w, h).map((i) => i.url).join("");
  assert.equal(kept([], 0, 0), "abcde");
  assert.equal(kept([], 300, 300), "bcd");
  assert.equal(kept([], 500, 0), "bcde");
  assert.equal(kept(["JPEG", "AVIF"], 0, 0), "ae");
  assert.equal(kept(["PNG", "JPEG", "AVIF", "GIF"], 0, 0), "");
  ok("#1781 Find images: the tab's frames together and typed; the kept ones to Link grabber with the page's context; Download all and selected links send the pictures too, marked");
}
// #1540: a file whose download went through other hosts in the browser (a sign-in host, a CDN)
// goes to the app with the cookies of each host it went through, partitioned ones of its page
// included, each with its domain (the app sends each to its own hosts), never another site's
// partition, a host no redirect reached, nor another store's.
{
  const site = "https://site.test";
  const cookieStore = [
    { name: "sid", value: "a", domain: "site.test", hostOnly: true, path: "/", secure: true },
    { name: "login", value: "b", domain: ".login.test", hostOnly: false, path: "/", secure: true },
    { name: "tok", value: "c", domain: "files.cdn.test", hostOnly: true, path: "/", secure: true, expirationDate: 1893456000.5 },
    { name: "deep", value: "d", domain: "files.cdn.test", hostOnly: true, path: "/f", secure: false },
    { name: "chip", value: "e", domain: "files.cdn.test", hostOnly: true, path: "/", secure: true, partitionKey: { topLevelSite: site } },
    { name: "theirs", value: "f", domain: "files.cdn.test", hostOnly: true, path: "/", secure: true, partitionKey: { topLevelSite: "https://elsewhere.test" } },
    { name: "other", value: "g", domain: "other.test", hostOnly: true, path: "/", secure: true },
    { name: "private", value: "h", domain: "files.cdn.test", hostOnly: true, path: "/", secure: true, storeId: "1" },
  ];
  const { api, calls, listeners } = fakeApi({ firefox: true, cookieStore });
  load(api, true);
  // The page's link redirected through the sign-in host to the CDN.
  listeners.beforeRedirect({ url: `${site}/get?id=1`, redirectUrl: "https://auth.login.test/go?t=1", type: "main_frame" });
  listeners.beforeRedirect({ url: "https://auth.login.test/go?t=1", redirectUrl: "https://files.cdn.test/f/a.zip", type: "main_frame" });
  listeners.created({ id: 41, url: "https://files.cdn.test/f/a.zip", referrer: `${site}/files`, filename: "C:\\dl\\a.zip", mime: "application/zip" });
  await settle();
  const [m] = natives(calls);
  assert.deepEqual([m.url, m.finalUrl], [`${site}/get?id=1`, "https://files.cdn.test/f/a.zip"]);
  assert.equal(m.cookies, "sid=a", "the header is the link's own, as before");
  assert.deepEqual(
    m.cookieJar.map((c) => [c.name, c.domain, c.hostOnly, c.path, c.secure]),
    [
      ["sid", "site.test", true, "/", true],
      ["login", ".login.test", false, "/", true],
      ["tok", "files.cdn.test", true, "/", true],
      ["deep", "files.cdn.test", true, "/f", false],
      ["chip", "files.cdn.test", true, "/", true],
    ],
  );
  assert.equal(m.cookieJar.find((c) => c.name === "tok").expirationDate, 1893456000.5);
  const fields = ["name", "value", "domain", "hostOnly", "path", "secure", "expirationDate"];
  assert.ok(m.cookieJar.every((c) => Object.keys(c).every((k) => fields.includes(k))), "only what the app reads (no partition, no store)");
  // Each host asked once without a partition and once for all of them; none other.
  const asked = calls.filter((c) => c[0] === "cookies").map((c) => [c[1].url, "partitionKey" in c[1]]);
  for (const u of [`${site}/get?id=1`, "https://auth.login.test/go?t=1", "https://files.cdn.test/f/a.zip"]) {
    assert.ok(asked.some(([a, p]) => a === u && !p) && asked.some(([a, p]) => a === u && p), `${u} asked both ways`);
  }
  assert.ok(!asked.some(([a]) => a.includes("other.test")), "a host the download never reached isn't asked");

  // A private window: its own store's cookies only.
  const priv = fakeApi({ firefox: false, cookieStore });
  load(priv.api, false);
  priv.listeners.determining({ id: 42, url: `${site}/get?id=2`, finalUrl: "https://files.cdn.test/f/b.zip", filename: "b.zip", incognito: true }, () => {});
  await settle();
  const [pm] = natives(priv.calls);
  assert.deepEqual(pm.cookieJar.map((c) => c.name), ["private"]);
  assert.equal(pm.cookies, "", "no private cookie for the link's host");

  // A browser without partitioned cookies: the others still go, nothing written as an error.
  const old = fakeApi({ firefox: false, cookieStore, partitions: false });
  load(old.api, false);
  old.listeners.determining({ id: 43, url: `${site}/get?id=3`, finalUrl: "https://files.cdn.test/f/c.zip", filename: "c.zip", referrer: `${site}/files` }, () => {});
  await settle();
  const [om] = natives(old.calls);
  assert.deepEqual(om.cookieJar.map((c) => c.name), ["sid", "tok", "deep"]);

  // No cookie anywhere: no jar at all (the message an older app knows).
  const none = fakeApi({ firefox: false, cookieStore: [] });
  load(none.api, false);
  none.listeners.determining({ id: 44, url: "https://x.test/a.zip", filename: "a.zip" }, () => {});
  await settle();
  const [nm] = natives(none.calls);
  assert.ok(!("cookieJar" in nm) && nm.cookies === "");
  ok("#1540: a file goes with the cookies of each host its redirects went through, its page's partitioned ones included, each with its domain");
}

// #1540: a partitioned cookie goes when its partition is the download's page's site or the
// file's own (the browser went there itself), on the same scheme; never a look-alike host's.
{
  const cookieStore = [
    { name: "page", value: "1", domain: "cdn.test", hostOnly: true, path: "/", secure: true, partitionKey: { topLevelSite: "https://site.test" } },
    { name: "own", value: "2", domain: "cdn.test", hostOnly: true, path: "/", secure: true, partitionKey: { topLevelSite: "https://cdn.test" } },
    { name: "plain", value: "3", domain: "cdn.test", hostOnly: true, path: "/", secure: true, partitionKey: { topLevelSite: "http://site.test" } },
    { name: "alike", value: "4", domain: "cdn.test", hostOnly: true, path: "/", secure: true, partitionKey: { topLevelSite: "https://ite.test" } },
  ];
  const { api, calls, listeners } = fakeApi({ firefox: false, cookieStore });
  load(api, false);
  listeners.determining({ id: 45, url: "https://cdn.test/a.zip", filename: "a.zip", referrer: "https://www.site.test/files" }, () => {});
  await settle();
  const [m] = natives(calls);
  assert.deepEqual(m.cookieJar.map((c) => c.name), ["page", "own"]);
  ok("#1540: partitioned cookies of the page's site and of the file's own, never another site's");
}

// #1540: what the browser sent the address the download ended at goes too (a cookie no store
// lists), for that host only and under the names the stores don't have; an address it sent
// nothing to adds nothing, and an old capture is forgotten.
{
  const cookieStore = [{ name: "tok", value: "c", domain: "files.cdn.test", hostOnly: true, path: "/", secure: true }];
  const { api, calls, listeners } = fakeApi({ firefox: false, cookieStore });
  load(api, false);
  await settle();
  listeners.sendHeaders({ requestId: "d1", tabId: 3, type: "main_frame", url: "https://files.cdn.test/f/a.zip", requestHeaders: [{ name: "Cookie", value: "tok=c; hidden=z" }] });
  listeners.sendHeaders({ requestId: "d2", tabId: 3, type: "main_frame", url: "https://unrelated.test/", requestHeaders: [{ name: "Cookie", value: "u=1" }] });
  listeners.determining({ id: 46, url: "https://site.test/get?id=4", finalUrl: "https://files.cdn.test/f/a.zip", filename: "a.zip" }, () => {});
  await settle();
  const [m] = natives(calls);
  assert.deepEqual(
    m.cookieJar.map((c) => [c.name, c.domain, c.hostOnly, c.path, c.secure]),
    [
      ["tok", "files.cdn.test", true, "/", true],
      ["hidden", "files.cdn.test", true, "/", true],
    ],
  );
  ok("#1540: the cookies the browser sent where the download ended go too, for that host only");
}
// Subtitles: external .vtt/.srt sniffing (rejecting sprites & YouTube timedtext), DOM <track> +
// network subs merge on videoLookup/video, and subLang/subAuto forwarding on videoPick.
// (a fake player page with <track> elements, as the extension's tests fake its APIs)
{
  const askMsg = (listeners, m, sender) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  // 1. Sniffing .vtt/.srt, rejecting sprites/thumbnails & YouTube /api/timedtext, plus popup tag/meta.
  const tab = { id: 91, url: "https://watch.example/ep1", title: "Episode 1", incognito: false };
  const { api, listeners } = fakeApi({ firefox: false, rules: { videoLookup: true }, tabs: { 91: tab } });
  load(api, false);
  listeners.tabUpdated(91, { url: tab.url });
  await settle();
  listeners.responseStarted({
    tabId: 91,
    frameId: 0,
    type: "xmlhttprequest",
    url: "https://cdn.example/subs/turkish.tr.vtt",
    statusCode: 200,
    responseHeaders: [{ name: "Content-Type", value: "text/vtt; charset=utf-8" }],
  });
  listeners.responseStarted({
    tabId: 91,
    frameId: 0,
    type: "xmlhttprequest",
    url: "https://cdn.example/subs/thumbnails_sprite.vtt",
    statusCode: 200,
    responseHeaders: [{ name: "Content-Type", value: "text/vtt" }],
  });
  listeners.responseStarted({
    tabId: 91,
    frameId: 0,
    type: "xmlhttprequest",
    url: "https://www.youtube.com/api/timedtext?v=abc&lang=en",
    statusCode: 200,
    responseHeaders: [{ name: "Content-Type", value: "text/vtt" }],
  });
  await settle();
  const { media: listed } = await popupAsk(listeners, { type: "media", tab: 91 });
  assert.equal(listed.length, 1, "sprite VTT and YouTube timedtext are ignored");
  assert.deepEqual([listed[0].kind, listed[0].ext, listed[0].lang], ["sub", "vtt", "tr"]);
  const popupSrc = readText("../../extension/popup.js");
  const tagOfSrc = popupSrc.slice(popupSrc.indexOf("function tagOf("), popupSrc.indexOf("\n}\n", popupSrc.indexOf("function tagOf(")) + 3);
  const nameOfSrc = popupSrc.slice(popupSrc.indexOf("function nameOf("), popupSrc.indexOf("\n}\n", popupSrc.indexOf("function nameOf(")) + 3);
  const shown = new Function(`const TYPES = {}; ${tagOfSrc}\n${nameOfSrc}\nreturn [tagOf, nameOf];`)();
  assert.equal(shown[0]({ kind: "sub", url: listed[0].url }), "VTT");
  assert.equal(shown[0]({ kind: "sub", url: "https://cdn.example/sub?id=1" }), "SUB");
}
{
  const askMsg = (listeners, m, sender) => new Promise((r) => listeners.message(m, sender, (x) => r(JSON.parse(JSON.stringify(x)))));
  // 2. DOM <track> + network subtitle merge on videoLookup & video, plus subLang on videoPick.
  const ready = { state: "ready", token: "t-sub", choices: [{ label: "720p MP4", ext: "mp4" }], subtitles: [{ code: "ext:0", label: "Turkish" }] };
  const tab = { id: 92, url: "https://watch.example/ep2", title: "Episode 2", incognito: false };
  const { api, calls, listeners } = fakeApi({
    firefox: false,
    rules: { videoLookup: true },
    tabs: { 92: tab },
    lookup: (m) => (m.videoPick ? { ok: true, lookup: { state: "started" } } : { ok: true, lookup: ready }),
  });
  load(api, false);
  listeners.tabUpdated(92, { url: tab.url });
  await settle();
  const from = { id: "ours", url: tab.url, frameId: 0, tab };
  listeners.responseStarted({
    tabId: 92,
    frameId: 0,
    type: "xmlhttprequest",
    url: "https://cdn.example/subs/en.srt",
    statusCode: 200,
    responseHeaders: [{ name: "Content-Type", value: "application/x-subrip" }],
  });
  await settle();
  await askMsg(listeners, {
    type: "video-lookup",
    src: "https://cdn.example/video.m3u8",
    url: tab.url,
    title: "Episode 2",
    subs: [{ url: "https://cdn.example/subs/tr.vtt", ext: "vtt", lang: "tr", label: "Turkish" }],
  }, from);
  const lk = natives(calls).find((x) => x.videoLookup);
  assert.equal(lk.subs.length, 2, "merges DOM <track> and network subtitles");
  assert.deepEqual(lk.subs.map((s) => s.url), ["https://cdn.example/subs/tr.vtt", "https://cdn.example/subs/en.srt"]);
  assert.equal("subs" in lk.videoLookup, false, "subs stays top-level, not inside videoLookup");

  await askMsg(listeners, { type: "video-pick", token: "t-sub", choice: 0, subLang: "ext:0", subAuto: true }, from);
  const pk = natives(calls).find((x) => x.videoPick);
  assert.deepEqual(pk.videoPick, { token: "t-sub", choice: 0, subLang: "ext:0", subAuto: true });
  // #2731: the menu's Subtitles only goes to the host as asked; nothing else turns it on.
  await askMsg(listeners, { type: "video-pick", token: "t-sub", choice: 1048576, subsOnly: true }, from);
  assert.deepEqual(natives(calls).filter((x) => x.videoPick).at(-1).videoPick, { token: "t-sub", choice: 1048576, subsOnly: true });
  // #3524: its Thumbnail only the same way.
  await askMsg(listeners, { type: "video-pick", token: "t-sub", choice: 1048577, thumbOnly: true }, from);
  assert.deepEqual(natives(calls).filter((x) => x.videoPick).at(-1).videoPick, { token: "t-sub", choice: 1048577, thumbOnly: true });
  await askMsg(listeners, { type: "video-pick", token: "t-sub", choice: 0, thumbOnly: "yes" }, from);
  assert.deepEqual(natives(calls).filter((x) => x.videoPick).at(-1).videoPick, { token: "t-sub", choice: 0 });
  await askMsg(listeners, { type: "video-pick", token: "t-sub", choice: 0, subsOnly: "yes" }, from);
  assert.deepEqual(natives(calls).filter((x) => x.videoPick).at(-1).videoPick, { token: "t-sub", choice: 0 });
}
// #2639: e2e.mjs refuses to wipe an E2E_WORK folder it didn't create, and rejects roots, the
// repository and user folders.
{
  const sandbox = fs.mkdtempSync(path.join(os.tmpdir(), "mdm-e2e-guard-test-"));
  try {
    const fakeRepo = path.join(sandbox, "repo");
    const fakeTemp = path.join(sandbox, "temp");
    const fakeHome = path.join(sandbox, "home");
    const fakeCargoTarget = path.join(sandbox, "cargo-target");
    const fakeOutside = path.join(sandbox, "outside");
    for (const d of [fakeRepo, fakeTemp, fakeHome, path.join(fakeHome, "Documents"), fakeCargoTarget, fakeOutside]) {
      fs.mkdirSync(d, { recursive: true });
    }
    const opts = { repoRoot: fakeRepo, tempDirs: [fakeTemp], homeDirs: [fakeHome], cargoTargetDir: fakeCargoTarget };

    // 1. Creates missing work folder and writes the marker file.
    const fresh = path.join(fakeTemp, "fresh-run");
    prepareWorkDir(fresh, opts);
    assert.ok(fs.lstatSync(path.join(fresh, WORK_MARKER)).isFile(), "marker file created for new work folder");

    // 2. Replaces a previously marked folder (even when it holds run files).
    fs.mkdirSync(path.join(fresh, "data"), { recursive: true });
    fs.writeFileSync(path.join(fresh, "data", "downloads.json"), "{}");
    fs.writeFileSync(path.join(fresh, "stale.txt"), "old");
    prepareWorkDir(fresh, opts);
    assert.deepEqual(fs.readdirSync(fresh), [WORK_MARKER], "marked folder is reset with fresh marker only");

    // 3. Replaces an empty existing folder and writes the marker file.
    const empty = path.join(fakeTemp, "empty-run");
    fs.mkdirSync(empty, { recursive: true });
    prepareWorkDir(empty, opts);
    assert.deepEqual(fs.readdirSync(empty), [WORK_MARKER], "empty folder gets marker file");

    // 4. Refuses a non-empty folder without the marker file and preserves its files.
    const unmarked = path.join(fakeTemp, "unmarked-run");
    fs.mkdirSync(unmarked, { recursive: true });
    const keepFile = path.join(unmarked, "other-run.txt");
    fs.writeFileSync(keepFile, "keep me");
    assert.throws(() => validateWorkDir(unmarked, opts), /not empty.*marker/i);
    assert.throws(() => prepareWorkDir(unmarked, opts), /not empty.*marker/i);
    assert.equal(fs.readFileSync(keepFile, "utf8"), "keep me", "unmarked folder contents untouched");

    // 5. Refuses fake markers (a directory or wrong contents) without deleting contents.
    const badMarkerDir = path.join(fakeTemp, "bad-marker-dir");
    fs.mkdirSync(path.join(badMarkerDir, WORK_MARKER), { recursive: true });
    fs.writeFileSync(path.join(badMarkerDir, "keep.txt"), "safe");
    assert.throws(() => prepareWorkDir(badMarkerDir, opts), /marker/i);
    assert.equal(fs.readFileSync(path.join(badMarkerDir, "keep.txt"), "utf8"), "safe");

    const badMarkerContent = path.join(fakeTemp, "bad-marker-content");
    fs.mkdirSync(badMarkerContent, { recursive: true });
    fs.writeFileSync(path.join(badMarkerContent, WORK_MARKER), "not-ours");
    fs.writeFileSync(path.join(badMarkerContent, "keep.txt"), "safe");
    assert.throws(() => prepareWorkDir(badMarkerContent, opts), /marker/i);
    assert.equal(fs.readFileSync(path.join(badMarkerContent, "keep.txt"), "utf8"), "safe");

    // 6. Refuses a regular file at E2E_WORK.
    const filePath = path.join(fakeTemp, "a-file");
    fs.writeFileSync(filePath, "hello");
    assert.throws(() => prepareWorkDir(filePath, opts), /not a folder/i);

    // 7. Refuses direct symlinks and intermediate symlinks escaping temp/run folders.
    const linkType = process.platform === "win32" ? "junction" : "dir";
    const directLink = path.join(fakeTemp, "link-work");
    fs.symlinkSync(fresh, directLink, linkType);
    assert.throws(() => validateWorkDir(directLink, opts), /symbolic link/i);
    const escapeParent = path.join(fakeTemp, "escape-home");
    fs.symlinkSync(fakeHome, escapeParent, linkType);
    assert.equal(validateWorkDir(path.join(escapeParent, "sub"), opts), path.join(escapeParent, "sub"), "a missing folder under a link to a plain folder is fine");

    // 8. Allows subfolders under repo target/ and CARGO_TARGET_DIR, refuses roots and user/outside paths.
    const repoRun = path.join(fakeRepo, "target", "e2e-2");
    prepareWorkDir(repoRun, opts);
    assert.ok(fs.lstatSync(path.join(repoRun, WORK_MARKER)).isFile(), "repo target subfolder allowed");
    const cargoRun = path.join(fakeCargoTarget, "e2e-cargo");
    prepareWorkDir(cargoRun, opts);
    assert.ok(fs.lstatSync(path.join(cargoRun, WORK_MARKER)).isFile(), "CARGO_TARGET_DIR subfolder allowed");

    const forbidden = [
      [path.parse(sandbox).root, /drive or filesystem root/i],
      [fakeRepo, /repository root/i],
      [sandbox, /repository root|parent/i],
      [path.join(fakeRepo, "target"), /not the folder itself/i],
      [fakeTemp, /not the folder itself/i],
      [fakeCargoTarget, /not the folder itself/i],
      [fakeHome, /user folder/i],
      [path.join(fakeHome, "Documents"), /user folder/i],
    ];
    // A run folder anywhere else (beside the worktree) is fine while it's missing or empty; a
    // full one without the marker is refused (case 4).
    const outsideRun = path.join(fakeOutside, "e2e");
    prepareWorkDir(outsideRun, opts);
    assert.ok(fs.lstatSync(path.join(outsideRun, WORK_MARKER)).isFile(), "a run folder outside temp and target is allowed");
    for (const [badPath, pattern] of forbidden) {
      assert.throws(() => validateWorkDir(badPath, opts), pattern, `refuses ${badPath}`);
    }

    // 9. Real CLI invocation refuses unsafe/unmarked E2E_WORK before doing anything else.
    const e2eScript = fileURLToPath(new URL("./e2e.mjs", import.meta.url));
    const repoActualRoot = path.resolve(path.dirname(e2eScript), "..", "..");
    const realUnmarked = fs.mkdtempSync(path.join(os.tmpdir(), "mdm-e2e-cli-"));
    try {
      const cliKeep = path.join(realUnmarked, "important.txt");
      fs.writeFileSync(cliKeep, "do not wipe");
      for (const [envWork, pattern] of [
        [realUnmarked, /not empty.*marker/i],
        [repoActualRoot, /repository root/i],
        [path.parse(repoActualRoot).root, /drive or filesystem root/i],
      ]) {
        const r = spawnSync(process.execPath, [e2eScript], {
          env: { ...process.env, E2E_WORK: envWork },
          encoding: "utf8",
        });
        assert.notEqual(r.status, 0, `e2e.mjs exits non-zero for ${envWork}`);
        assert.match(r.stderr, pattern, `e2e.mjs explains refusal for ${envWork}`);
      }
      assert.equal(fs.readFileSync(cliKeep, "utf8"), "do not wipe", "CLI refusal leaves unmarked folder intact");
    } finally {
      fs.rmSync(realUnmarked, { recursive: true, force: true });
    }
  } finally {
    fs.rmSync(sandbox, { recursive: true, force: true });
  }
  ok("#2639: e2e refuses unsafe or unmarked E2E_WORK folders and writes its marker when creating work");
}

// Windows 7's last browsers (Chrome and Edge 109, Firefox ESR 115) and the forks on them: the
// manifests take them, and nothing in extension/ uses a feature newer than them without its own
// fallback (tools/extension/compat.mjs lists each one and the fallback it needs).
{
  const chromeManifest = JSON.parse(readText("../../extension/manifest.json"));
  const firefoxManifest = JSON.parse(readText("../../extension/manifest.firefox.json"));
  assert.equal(chromeManifest.minimum_chrome_version, String(COMPAT_MIN.chrome), "Chrome and Edge 109 (Windows 7's last) take it");
  const gecko = firefoxManifest.browser_specific_settings.gecko;
  assert.equal(gecko.strict_min_version, `${COMPAT_MIN.firefox}.0`, "Firefox ESR 115 (Windows 7's last) takes it");
  // AMO wants the data-collection declaration on every new version; Firefox before 140 ignores
  // the key (the linter only warns about it with a lower strict_min_version).
  assert.deepEqual(gecko.data_collection_permissions, { required: ["none"] }, "AMO's data-collection declaration kept");
  ok("the manifests take Chrome 109 and Firefox 115");

  assert.deepEqual(checkCompat(), [], "every newer feature used falls back");
  // The checker finds what it should: a use without its fallback, and passes the same with it.
  const bad = (text, kind) => findUnguarded(text, kind, "x").length;
  assert.equal(bad("const a = list.toSorted((x, y) => x - y);", "js"), 1, "toSorted (Chrome 110)");
  assert.equal(bad("// list.toSorted() in a comment\nconst s = 'x';", "js"), 0, "a comment's words aren't code");
  assert.equal(bad("const groups = Object.groupBy(list, f);", "js"), 1, "Object.groupBy");
  assert.equal(bad("const { promise } = Promise.withResolvers();", "js"), 1, "Promise.withResolvers");
  assert.equal(bad("const re = /[\\p{L}--\\p{Ll}]/v;", "js"), 1, "the RegExp v flag");
  assert.equal(bad("const re = /[\\p{L}]/gu;", "js"), 0, "the u flag is old enough");
  assert.equal(bad('if (el.matches(":popover-open")) el.hidePopover();', "js"), 2, "popover, no try, no test");
  assert.equal(bad('function f(el) {\n  if (typeof el.hidePopover !== "function") return;\n  try {\n    if (el.matches(":popover-open")) el.hidePopover();\n  } catch {}\n}', "js"), 0, "popover with its test and try");
  assert.equal(bad("action.setBadgeTextColor({ color: '#fff' });", "js"), 1, "setBadgeTextColor (Chrome 110)");
  assert.equal(bad("if (action.setBadgeTextColor) action.setBadgeTextColor({ color: '#fff' });", "js"), 0, "setBadgeTextColor tested first");
  assert.equal(bad('ext.scripting.executeScript({ target, world: "MAIN", func });', "js"), 1, "world MAIN (Firefox 128) outside try");
  assert.equal(bad("chrome.sidePanel.open({ windowId });", "js"), 1, "sidePanel without a test");
  assert.equal(bad(".a { color: color-mix(in srgb, red 50%, blue); }", "css"), 1, "color-mix (Chrome 111)");
  assert.equal(bad("@supports (color: color-mix(in srgb, red, red)) { .a { color: color-mix(in srgb, red 50%, blue); } }", "css"), 0, "color-mix under @supports");
  assert.equal(bad(".a:has(b) { outline: 0; }", "css"), 1, ":has() (Firefox 121) without a fallback");
  assert.equal(bad(".a:has(b) { outline: 0; }\n@supports not selector(:has(a)) { .b { outline: 0; } }", "css"), 0, ":has() with its fallback");
  assert.equal(bad(".a { color: red; & .b { color: blue; } }", "css"), 1, "nesting (Chrome 112, Firefox 117)");
  assert.equal(bad(".a { color: light-dark(#000, #fff); }", "css"), 1, "light-dark()");
  assert.equal(bad(".a { scrollbar-color: red transparent; }", "css"), 1, "scrollbar-color (Chrome 121) without its fallback");
  assert.equal(bad(".a { text-wrap: balance; }", "css"), 0, "text-wrap is only an enhancement");
  assert.equal(bad('<div id="menu" popover></div>', "html"), 1, "the popover attribute (Firefox 125)");
  ok("no feature newer than Chrome 109 and Firefox 115 without its fallback");

  // The popup's worked-out colours (Chrome 109 and 110 have no color-mix()) are still the mixes of
  // its palette, in both schemes.
  const css = readText("../../extension/popup.css");
  const scheme = (block) => Object.fromEntries([...block.matchAll(/--([\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
  const light = scheme(css.slice(css.indexOf(":root {"), css.indexOf("}", css.indexOf(":root {"))));
  const darkAt = css.indexOf(":root {", css.indexOf("prefers-color-scheme: dark"));
  const dark = { ...light, ...scheme(css.slice(darkAt, css.indexOf("}", darkAt))) };
  const rgb = (c) => {
    const hex = /^#([0-9a-f]{6})$/i.exec(c);
    if (hex) return [0, 2, 4].map((i) => parseInt(hex[1].slice(i, i + 2), 16)).concat(1);
    const f = /^rgba?\(([^)]+)\)$/.exec(c);
    const v = f[1].split(",").map(Number);
    return v.length === 3 ? [...v, 1] : v;
  };
  const mix = (a, p, b) => rgb(a).slice(0, 3).map((x, i) => Math.round(x * p + rgb(b)[i] * (1 - p)));
  const fade = (a, p) => [...rgb(a).slice(0, 3), p];
  for (const [name, v] of [["light", light], ["dark", dark]]) {
    const want = {
      "btn-under": mix(v.control, 0.7, v["control-under"]),
      "btn-hover": mix(v.surface, 0.92, v.text),
      "btn-press": mix(v.surface, 0.88, v.text),
      "bad-hover": mix(v.bad, 0.88, "#000000"),
      "bad-line": fade(v.bad, 0.3),
      "thumb-rest": fade(v["text-2"], 0.55),
      "thumb-hover": fade(v["text-2"], 0.85),
      "name-line": fade(v.text, 0.4),
    };
    for (const [token, color] of Object.entries(want)) {
      const got = rgb(v[token]);
      assert.deepEqual(color.length === 3 ? got.slice(0, 3) : got, color, `${name}: --${token} is its mix`);
    }
  }
  // The video button's thumb: its --tx2 at 55 % and 85 %, light and dark.
  const sheet = readText("../../extension/video.js");
  for (const [tx2, rest, hover] of [...sheet.matchAll(/--tx2: (#[0-9a-f]{6});[\s\S]*?--thumb-rest: (rgba\([^)]+\)); --thumb-hover: (rgba\([^)]+\));/gi)].map((m) => m.slice(1))) {
    assert.deepEqual(rgb(rest), fade(tx2, 0.55), `video button: --thumb-rest follows --tx2 ${tx2}`);
    assert.deepEqual(rgb(hover), fade(tx2, 0.85), `video button: --thumb-hover follows --tx2 ${tx2}`);
  }
  assert.equal([...sheet.matchAll(/--thumb-rest:/g)].length, 2, "the video button's thumb, light and dark");
  ok("the colours worked out for browsers without color-mix()");
}

// Chrome 109 (Windows 7's last) stops the service worker 30 seconds after it started, whatever it
// does, unless a native messaging port is open: a download handed over then holds a port to the
// host (one it never writes to) while the app is asked, from the moment the worker is 15 seconds
// old, and lets it go 3 seconds after the last job ended. A young worker's quick job, a background
// page (Firefox) and a browser without the host need none.
{
  const realNow = Date.now;
  let offset = 0;
  class Clock extends Date {
    static now() {
      return realNow() + offset;
    }
  }
  const sw = { version: "0.2.5", background: { service_worker: "background.js" } };
  // The ports opened, each with what was written to it and whether it was closed.
  const watch = (api, { fail = false } = {}) => {
    const ports = [];
    api.runtime.connectNative = (name) => {
      const port = { name, posted: 0, closed: false, gone: [], heard: [] };
      ports.push(port);
      // `fail`: the first port (the job's, opened as the download comes) goes at once.
      if (fail && ports.length === 1) setTimeout(() => port.gone.forEach((f) => f()), 1);
      return {
        onMessage: { addListener: (f) => port.heard.push(f) },
        onDisconnect: { addListener: (f) => port.gone.push(f) },
        // Answered as sendNativeMessage answers (the popup's list, the toolbar button's count).
        postMessage: (m) => {
          port.posted++;
          api.runtime.sendNativeMessage(name, m).then((r) => setTimeout(() => port.heard.forEach((f) => f(JSON.parse(JSON.stringify(r)))), 1));
        },
        disconnect: () => (port.closed = true),
      };
    };
    return () => ports.filter((p) => p.posted === 0);
  };
  const slow = () => new Promise((r) => setTimeout(() => r({ ok: true }), 150));
  const hand = (listeners, id) => listeners.determining({ id, url: `https://x/${id}.zip`, filename: `${id}.zip` }, () => {});

  // An old worker: the port at once, kept while the app answers, let go after it.
  {
    offset = 0;
    const { api, calls, listeners } = fakeApi({ firefox: false, manifest: sw, reply: slow });
    const silent = watch(api);
    load(api, false, { Date: Clock });
    offset = 20000;
    hand(listeners, 801);
    // Opened as the job starts, before the app (answering in 150 ms) was asked.
    assert.equal(silent().length, 1, "an old worker holds a port while the app is asked");
    assert.equal(silent()[0].name, "com.misterdownloadmanager.host", "to the host");
    assert.equal(natives(calls).length, 0, "before the app answered");
    await until("the download handed over", 10000, () => natives(calls).length === 1);
    const answered = Date.now();
    assert.equal(silent()[0].closed, false, "open while the job ran");
    // Let go AWAKE_GRACE (3 s) after the last job, not before (the popup's list asks every second).
    await until("the port let go", 15000, () => silent()[0].closed);
    assert.ok(Date.now() - answered >= 2500, `kept a moment after the job (${Date.now() - answered} ms)`);
    assert.equal(silent().length, 1, "one port for the job");
  }
  // A young worker's quick job: no port.
  {
    offset = 0;
    const { api, calls, listeners } = fakeApi({ firefox: false, manifest: sw });
    const silent = watch(api);
    load(api, false, { Date: Clock });
    hand(listeners, 802);
    await until("handed over", 10000, () => natives(calls).length === 1);
    await settle();
    assert.equal(silent().length, 0, "a young worker's quick job needs no port");
  }
  // Firefox's background page (no service worker): never stopped like that, no port.
  {
    offset = 0;
    const { api, calls, listeners } = fakeApi({ firefox: true, reply: slow });
    const silent = watch(api);
    load(api, true, { Date: Clock });
    offset = 60000;
    listeners.created({ id: 803, url: "https://x/803.zip", filename: "C:\\dl\\803.zip", mime: "application/zip", fileSize: 1000, totalBytes: 1000, state: "in_progress" });
    await until("handed over", 10000, () => natives(calls).length === 1);
    assert.equal(silent().length, 0, "a background page holds no port");
  }
  // No host to hold (the port goes at once): the job goes on as before, nothing said of it.
  {
    offset = 0;
    const { api, calls, listeners } = fakeApi({ firefox: false, manifest: sw, reply: slow });
    const silent = watch(api, { fail: true });
    load(api, false, { Date: Clock });
    offset = 20000;
    hand(listeners, 804);
    await until("handed over without the port", 10000, () => natives(calls).length === 1);
    assert.ok(silent().length >= 1 && silent()[0].gone.length > 0, "tried");
    assert.ok(!calls.some((c) => c[0] === "badge" && c[1] === "!"), "no problem said for it");
  }
  offset = 0;
  ok("Chrome 109: a native port keeps the worker up while a download is handed over, and only then");
}
{
  // A trick-play (I-frames only) playlist is a player's hover preview, never the video; a master
  // playlist stands for its variants and sound playlists, also when several loaded at once.
  served = {
    "https://streams.test/preview.m3u8": {
      body: "#EXTM3U\n#EXT-X-I-FRAMES-ONLY\n#EXT-X-TARGETDURATION:4\n#EXTINF:4.0,\nf0.ts\n#EXT-X-ENDLIST\n",
    },
    "https://streams.test/v/master.m3u8": {
      body: "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1280000,RESOLUTION=1280x720\n720p/index.m3u8\n",
    },
    "https://streams.test/v/720p/index.m3u8": {
      body: "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4.0,\na.ts\n#EXT-X-ENDLIST\n",
    },
  };
  const page = "https://watch.test/ep/1";
  const tabs = { 4: { id: 4, url: page, title: "Episode 1", incognito: false } };
  const { api, listeners } = fakeApi({
    firefox: false,
    tabs,
    rules: { videoLookup: true },
    lookup: () => ({ ok: true, lookup: { state: "pending", token: "t1" } }),
  });
  load(api, false);
  listeners.tabUpdated(4, { url: page });
  await settle();
  for (const u of [
    "https://streams.test/preview.m3u8",
    "https://streams.test/v/master.m3u8",
    "https://streams.test/v/720p/index.m3u8",
  ]) {
    listeners.responseStarted(res(u, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { tabId: 4 }));
  }
  await settle();
  await popupAsk(listeners, { type: "media", tab: 4 });
  const message = (m, frameId = 0) =>
    new Promise((r) => listeners.message(m, { id: "ours", url: page, frameId, tab: tabs[4] }, (x) => r(JSON.parse(JSON.stringify(x)))));
  const looked = await message({ type: "video-lookup", url: page, title: "Episode 1" });
  assert.deepEqual(looked, {
    lookup: { state: "pending", token: "t1" },
    show: "https://streams.test/v/master.m3u8",
  });
  const played = await message({ type: "video-played", duration: 4, height: 720 });
  assert.equal(played.played.url, "https://streams.test/v/master.m3u8");
  assert.equal(played.played.stream, true);
  ok("video button: a trick-play preview is skipped and the master playlist preferred");

  // The preview alone (the video not started): no stream is known, and nothing played.
  const reload = async (urls) => {
    listeners.tabUpdated(4, { url: "https://elsewhere.test/" });
    listeners.tabUpdated(4, { url: page });
    await settle();
    for (const u of urls) listeners.responseStarted(res(u, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { tabId: 4 }));
    await settle();
    await popupAsk(listeners, { type: "media", tab: 4 });
  };
  await reload(["https://streams.test/preview.m3u8"]);
  assert.deepEqual(await message({ type: "video-played", duration: 4, height: 720, alone: true }), {});
  assert.equal((await message({ type: "video-lookup", url: page, title: "Episode 1" })).show, page, "the page alone, no stream");

  // Two players that load together, each its own video of the same length: asked, not guessed; the
  // button's stream stays the first one's, never the other's for being a master.
  served["https://streams.test/w/index.m3u8"] = served["https://streams.test/v/720p/index.m3u8"];
  await reload(["https://streams.test/w/index.m3u8", "https://streams.test/v/master.m3u8", "https://streams.test/v/720p/index.m3u8"]);
  assert.deepEqual(await message({ type: "video-played", duration: 4, height: 480 }), { several: 2 });
  assert.equal((await message({ type: "video-lookup", url: page, title: "Episode 1" })).show, "https://streams.test/w/index.m3u8");
  ok("video button: a preview alone is no video, and two players that load together stay two");

  // Nothing read before (no popup, no question what played): the button's look-up reads the
  // stream it would send, finds a preview, and sends the video. A tab's only stream isn't read.
  const fresh = async (urls) => {
    listeners.tabUpdated(4, { url: "https://elsewhere.test/" });
    listeners.tabUpdated(4, { url: page });
    await settle();
    for (const u of urls) listeners.responseStarted(res(u, "xmlhttprequest", H("application/vnd.apple.mpegurl"), { tabId: 4 }));
    await settle();
    return (await message({ type: "video-lookup", url: page, title: "Episode 1" })).show;
  };
  const video = "https://streams.test/v/master.m3u8";
  assert.equal(await fresh(["https://streams.test/preview.m3u8", video, "https://streams.test/v/720p/index.m3u8"]), video);
  assert.equal(await fresh(["https://streams.test/preview.m3u8"]), "https://streams.test/preview.m3u8", "the only stream, not read");
  ok("video button: a preview that loaded first is read at the look-up, and the video sent");
}
assert.deepEqual(complaints, [], "nothing written to the console as an error or warning");

console.log(`extension: ${passed} checks passed`);
