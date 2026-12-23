// Mister Download Manager's link watcher (a content script, in every page and frame):
//  - a link clicked with the bypass key held (Options → General → Keys; Alt, or Option on a Mac,
//    unless the app chose another) is the browser's to download (background.js leaves its
//    download alone), the key the app's help names for it. The background hears of it as the
//    button goes down, before the browser can start a download. The link is then followed as a
//    plain click follows it, once the background knows, in every browser (#332, #1494): the
//    browser's own handling of that click is stopped. Chromium and Safari would save the link
//    without opening it ("download link"), which saves a bot check's page ("Just a moment...")
//    instead of letting its script run; followed, the check runs in the tab and the download
//    that comes after it stays the browser's. Firefox does nothing with that click (it saves
//    the link only with browser.altClickSave set, off by default);
//  - plain clicks on `magnet:?` links are held here when Torrent settings open magnet links with
//    MDM (message `magnet`); if MDM does not take it, the click goes on to the browser/OS (#2025);
//  - Safari only: it has no downloads API, so background.js can't take a download from the
//    browser. The click on a link to a file type Options lists is held here instead and offered
//    to the app (message `link`); if the app doesn't take it, the click goes on as if never held.
(() => {
  // One watcher per page: a copy cut off from the extension (after an update) gives way.
  const prev = globalThis.__mdmPage;
  if (prev && typeof prev === "object" && prev.alive()) return;
  if (prev && typeof prev.stop === "function") prev.stop();
  const ext = globalThis.browser ?? globalThis.chrome;
  const SAFARI = Boolean(ext.runtime.getManifest?.().browser_specific_settings?.safari);

  // Developer tracing, off by default: set `mdmDebug` in extension storage to true. A trace never
  // holds an address (background.js says why).
  let mdmDebug = false;
  ext.storage.local.get({ mdmDebug: false }).then((v) => (mdmDebug = Boolean(v.mdmDebug)), () => {});
  const dbg = (tag, data) => {
    if (mdmDebug) console.log(`[mdm:${tag}]`, data);
  };

  const tell = (message) => {
    try {
      return ext.runtime.sendMessage(message).catch(() => null);
    } catch {
      // The extension was updated or removed since this page loaded: nothing to tell.
      return Promise.resolve(null);
    }
  };

  // ---- stored rules: the bypass key, magnet links (#2025) and Safari's file types ------------

  let patterns = [];
  // The app's Torrent settings leave .torrent files to the browser (#1058).
  let noTorrents = false;
  let takesMagnets = false;
  // The key held while clicking a link to leave its download to the browser (Options → General
  // → Keys: Alt, Ctrl, Shift or Delete/Del; Alt for an older background or none). Mouse events
  // carry the modifiers, but not Delete: this hears Delete on the keys themselves.
  const MODIFIERS = ["ctrlKey", "altKey", "shiftKey", "metaKey"];
  const modOf = (key) =>
    key === "Ctrl"
      ? "ctrlKey"
      : key === "Shift"
        ? "shiftKey"
        : key === "Delete" || key === "Del"
          ? null
          : "altKey";
  let deleteHeld = false;
  let bypassMod = "altKey";
  let learnedKey = null;
  let learnedAt = 0;
  let rulesAskedAt = 0;
  // The page was left (window lost focus or hidden): returning to it asks for the rules even if
  // the last learned ones are recent, so a change made in Options applies to the next click.
  let pageAway = false;
  let pageFocused = globalThis.document?.hasFocus?.() ?? true;
  const heldDelete = (e) => e.key === "Delete" || e.key === "Del";
  // Only the user's own keys, focus and clicks count: a page can dispatch events of its own.
  const onKeyDown = (e) => {
    if (!e.isTrusted) return;
    if (heldDelete(e)) {
      deleteHeld = true;
      dbg("delete-key", { event: "down", key: e.key, code: e.code, held: deleteHeld, bypassMod });
    }
    // Back in the page after leaving: a key pressed before the click catches the new rules.
    if (!e.repeat && pageAway) askRulesSoon();
  };
  const onKeyUp = (e) => {
    if (!e.isTrusted) return;
    if (heldDelete(e)) {
      deleteHeld = false;
      dbg("delete-key", { event: "up", key: e.key, code: e.code, held: deleteHeld, bypassMod });
    }
  };
  const clearKeys = (why) => {
    if (deleteHeld) dbg("delete-clear", { why, held: false });
    deleteHeld = false;
  };
  // The page's own focus/blur, not an element's (an input losing focus is not leaving the page).
  // Element targets have `closest`; window and document targets don't (and in an isolated world
  // they needn't be identity-equal to this script's `globalThis`).
  const windowEvent = (e) => !e.target || typeof e.target.closest !== "function";
  const onBlur = (e) => {
    if (!e.isTrusted) return;
    if (windowEvent(e)) {
      pageAway = true;
      pageFocused = false;
      dbg("page-away", { event: "blur" });
    }
    clearKeys("blur");
  };
  const onVisibility = (e) => {
    if (!e.isTrusted) return;
    watchFocus();
    clearKeys("visibilitychange");
    if (globalThis.document?.visibilityState === "visible") askRulesSoon();
    else if (globalThis.document?.visibilityState === "hidden") {
      pageAway = true;
      dbg("page-away", { event: "hidden" });
    }
  };
  const onFocus = (e) => {
    if (!e.isTrusted || !windowEvent(e)) return;
    pageFocused = true;
    dbg("page-away", { event: "focus" });
    askRulesSoon();
  };
  // Switching to another application window does not always deliver the page's blur/focus (or
  // a browser's window-focus event); polling hasFocus() catches it in the top frame.
  const checkFocus = () => {
    if (typeof globalThis.document?.hasFocus !== "function") return;
    const focused = globalThis.document.hasFocus();
    if (focused === pageFocused) return;
    pageFocused = focused;
    if (!focused) {
      pageAway = true;
      dbg("page-away", { event: "poll-blur" });
    } else {
      dbg("page-away", { event: "poll-focus" });
      askRulesSoon();
    }
  };
  // Poll focus in the top frame only, and only while the page is shown (a hidden tab costs
  // nothing): 500ms catches a switch to another application and back even when the page's own
  // focus events don't arrive.
  let topFrame = true;
  try {
    topFrame = !globalThis.top || globalThis.top === globalThis;
  } catch {
    topFrame = false;
  }
  let focusTimer = null;
  const watchFocus = () => {
    const shown = globalThis.document?.visibilityState !== "hidden";
    if (shown && topFrame && focusTimer === null && typeof globalThis.document?.hasFocus === "function") {
      focusTimer = setInterval(checkFocus, 500);
    } else if (!shown && focusTimer !== null) {
      clearInterval(focusTimer);
      focusTimer = null;
    }
  };
  // Delete leaves every mouse modifier to the browser (Ctrl+click opens a new tab, and so on).
  const bypassHeld = (e) => (bypassMod ? Boolean(e[bypassMod]) : deleteHeld);
  const otherHeld = (e) => MODIFIERS.some((m) => m !== bypassMod && e[m]);
  const keysOf = (e) => ({
    button: e.button,
    ctrlKey: Boolean(e.ctrlKey),
    altKey: Boolean(e.altKey),
    shiftKey: Boolean(e.shiftKey),
    metaKey: Boolean(e.metaKey),
    deleteHeld,
    bypassMod,
    learnedKey,
    learnedAt,
    bypass: bypassHeld(e),
    other: otherHeld(e),
  });
  const learn = (rules) => {
    learnedKey = rules && rules.bypassKey;
    learnedAt = Date.now();
    bypassMod = modOf(learnedKey);
    dbg("page-learn", { key: learnedKey, bypassMod, at: learnedAt, capture: rules && rules.capture, opened: rules && rules.opened });
    // A refresh asked for by Delete's own keydown must not clear the Delete about to be clicked.
    // When the key is no longer Delete, the held flag isn't used; a trusted click ends it too.
    if (bypassMod) deleteHeld = false;
    noTorrents = Boolean(rules && rules.torrents === false);
    // Only the switch that opens magnet links with MDM (`magnets`, #1958); rules stored before
    // it follow `torrents`, as background.js takesMagnets does.
    takesMagnets = Boolean(
      rules && rules.capture && (rules.magnets === undefined ? rules.torrents !== false : rules.magnets !== false),
    );
    // As background.js typePatterns reads the list: names separated by spaces, `*` any run.
    patterns =
      rules && rules.capture
        ? String(rules.types || "")
            .split(/\s+/)
            .filter(Boolean)
            .map((t) => new RegExp("^" + t.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*") + "$", "i"))
        : [];
  };
  // Ask the background for the rules as they are now (it refreshes from the host when stale),
  // at most once a second and only when the last learned ones are not fresh — unless the page
  // was left, when returning to it must ask regardless. The reply carries them too, so a page
  // that missed a storage change catches up.
  const askRulesSoon = () => {
    const now = Date.now();
    if (!pageAway && (now - learnedAt < 1500 || now - rulesAskedAt < 1000)) return;
    rulesAskedAt = now;
    dbg("page-ask-rules", { key: learnedKey, learnedAt, at: now, away: pageAway });
    // `away` tells the background to refresh even if its own window-focus event didn't fire
    // (a sleeping worker, or a browser without it): returning to the page is enough. Any reply
    // ends the away state: a host that can't be reached leaves nothing to ask for, so every key
    // press needn't send another question until the next focus or visibility change.
    tell({ type: "rules", ...(pageAway ? { away: true } : {}) }).then((reply) => {
      pageAway = false;
      if (reply && reply.rules) learn(reply.rules);
    });
  };
  const onStorage = (changes, area) => {
    if (area !== "local") return;
    if (changes.mdmDebug) mdmDebug = Boolean(changes.mdmDebug.newValue);
    if (changes.rules) {
      const old = changes.rules.oldValue || {};
      const next = changes.rules.newValue || {};
      dbg("page-rules-change", { oldKey: old.bypassKey, newKey: next.bypassKey, oldAt: old.at, newAt: next.at });
      learn(next);
    }
  };
  ext.storage.local.get({ rules: null }).then((v) => learn(v.rules), () => {});
  ext.storage.onChanged.addListener(onStorage);
  if (SAFARI) {
    // Safari's background script sees no downloads, so nothing else would ask the app for
    // Options' rules once they are old: changed types, or capture turned back on, would never
    // reach the stored copy this reads. Asked here, it refreshes them when stale (onStorage).
    tell({ type: "rules" }).then((reply) => {
      if (reply && reply.rules) learn(reply.rules);
    });
  }

  // The file type a link leads to: its `download` name's, else its path's last name's.
  const typeOf = (a) => {
    let name = a.getAttribute("download") || "";
    if (!name) {
      try {
        name = new URL(a.href).pathname.split("/").pop() || "";
      } catch {
        return "";
      }
      // Match background.js addressName: decode only the last path segment, never a download attribute.
      try {
        name = decodeURIComponent(name);
      } catch {
        // Keep a name with invalid percent-encoding as it is.
      }
    }
    const base = name.split(/[\\/]/).pop() || "";
    const dot = base.lastIndexOf(".");
    return dot > 0 ? base.slice(dot + 1) : "";
  };

  const hold = (e, a) => {
    e.preventDefault();
    // The `download` name, when the link has one: the app's rules decide by it, as page.js did.
    const name = a.getAttribute("download") || "";
    tell({ type: "link", url: a.href, ...(name ? { name } : {}) }).then((reply) => {
      if (reply && reply.taken) return;
      // Not the app's (Options, an excluded site, MDM not running): the click as it was, its
      // other modifiers too (a new tab or window stays one). This one isn't trusted, so `note`
      // leaves it alone.
      const keys = { ctrlKey: e.ctrlKey, metaKey: e.metaKey, shiftKey: e.shiftKey };
      try {
        a.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, ...keys }));
      } catch {
        a.click();
      }
    });
  };

  // The web link a person's click (or press) is on, else null.
  const linkOf = (e) => {
    if (!e.isTrusted || !(e.target instanceof Element)) return null;
    const a = e.target.closest("a[href]");
    return a && /^https?:/i.test(a.href) ? a : null;
  };

  // A magnet link a person's click is on, else null.
  const magnetOf = (e) => {
    if (!e.isTrusted || !(e.target instanceof Element)) return null;
    const a = e.target.closest("a[href]");
    return a && /^magnet:\?/i.test(a.href) ? a : null;
  };

  // The bypass key held as the button goes down on a link: said before the click starts any
  // download.
  const press = (e) => {
    if (!e.isTrusted) return;
    // Back in the page after leaving: the button going down also asks for the rules, before the
    // click that follows.
    if (pageAway) askRulesSoon();
    if (!bypassHeld(e) || e.button > 1) return;
    const a = linkOf(e);
    if (a) {
      dbg("press", keysOf(e));
      tell({ type: "bypass", url: a.href, press: true });
    }
  };

  // A click with the bypass key on a link the page left alone (no script of its own took it): the
  // bypass is said at the press and the click, so a download the click starts stays with the
  // browser. With Alt, the browser's own handling of it (Chromium's and Safari's save of the link,
  // Firefox's nothing, or its save with browser.altClickSave) is stopped and the link followed as
  // a plain click once the background has it, so it happens once. With Ctrl, Shift or Delete the
  // browser's own click is kept (a new tab, a new window, a plain click). The bypass key with
  // another modifier (a new tab or window), the middle button: the browser's own, as they are. A
  // `download` link is followed as such (the browser downloads it, under its name).
  // A plain click on a magnet:? link is offered to MDM while Torrent settings take torrents (#2025).
  const follow = (e) => {
    if (e.button !== 0 || e.defaultPrevented) return;
    dbg("click", { phase: "follow", link: Boolean(linkOf(e)), magnet: Boolean(magnetOf(e)), type: e.type, defaultPrevented: e.defaultPrevented, ...keysOf(e) });
    if (bypassHeld(e)) {
      if (otherHeld(e)) return;
      const a = linkOf(e);
      if (!a) return;
      // Ctrl+click (a new tab), Shift+click (a new window) and a held Delete (a plain click) are
      // the browser's own to follow: the bypass was said at the press and the click, so a
      // download they start stays with the browser and an ordinary link keeps its new tab or
      // window. Only Alt+click needs the browser's own save (or nothing) stopped and the link
      // followed as a plain click, so a bot check's page opens in the tab first (#332, #1494).
      if (bypassMod !== "altKey") return;
      e.preventDefault();
      // Not trusted: `note` and `follow` leave this click alone.
      tell({ type: "bypass", url: a.href }).then(() => a.click());
      return;
    }
    if (!takesMagnets || MODIFIERS.some((m) => e[m])) return;
    const a = magnetOf(e);
    if (!a) return;
    e.preventDefault();
    tell({ type: "magnet", url: a.href }).then((reply) => {
      if (reply && reply.taken) return;
      try {
        a.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0 }));
      } catch {
        a.click();
      }
    });
  };

  const note = (e) => {
    // Every click of the user's ends a held Delete, once its listeners are done (`follow` still
    // needs it), also when the page stops the click on its way. A keyup can be lost when a
    // download or navigation takes focus, which would otherwise leave Delete down and bypass every
    // later click on the page. A key still down says so again as it repeats.
    if (e.isTrusted && deleteHeld) setTimeout(() => clearKeys("click"), 0);
    const a = linkOf(e);
    if (!a) return;
    dbg("click", { phase: "note", type: e.type, defaultPrevented: e.defaultPrevented, ...keysOf(e) });
    if (bypassHeld(e)) {
      tell({ type: "bypass", url: a.href });
      return;
    }
    // A plain left click on a link: the download it starts is MDM's, also when a link was clicked
    // with the bypass key just before, here or in the tab this page was opened from.
    if (e.type === "click" && e.button === 0 && !MODIFIERS.some((m) => e[m])) tell({ type: "plain-click", url: a.href });
    // Safari: a plain click (or Cmd/Shift: a link opened elsewhere is held the same).
    if (SAFARI && e.type === "click" && e.button === 0 && patterns.length) {
      const type = typeOf(a);
      if (type && !(noTorrents && /^torrent$/i.test(type)) && patterns.some((p) => p.test(type))) hold(e, a);
    }
  };
  addEventListener("keydown", onKeyDown, true);
  addEventListener("keyup", onKeyUp, true);
  // A key held while the page loses focus never sends its keyup here.
  addEventListener("blur", onBlur, true);
  addEventListener("visibilitychange", onVisibility, true);
  addEventListener("focus", onFocus, true);
  addEventListener("pointerdown", press, true);
  addEventListener("click", note, true);
  addEventListener("auxclick", note, true);
  // After the page's own listeners on the link and its document: a click bubbles to the window
  // last.
  addEventListener("click", follow, false);
  watchFocus();
  globalThis.__mdmPage = {
    alive: () => Boolean(ext.runtime?.id),
    debugState: () => ({ mdmDebug, learnedKey, learnedAt, bypassMod, deleteHeld, pageAway, pageFocused }),
    stop: () => {
      if (focusTimer !== null) clearInterval(focusTimer);
      removeEventListener("keydown", onKeyDown, true);
      removeEventListener("keyup", onKeyUp, true);
      removeEventListener("blur", onBlur, true);
      removeEventListener("visibilitychange", onVisibility, true);
      removeEventListener("focus", onFocus, true);
      removeEventListener("pointerdown", press, true);
      removeEventListener("click", note, true);
      removeEventListener("auxclick", note, true);
      removeEventListener("click", follow, false);
      ext.storage.onChanged.removeListener(onStorage);
    },
  };
})();
