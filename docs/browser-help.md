# The browser and MDM aren't connected

[← Back to docs index](README.md)

When the browser can't hand a download to MDM, it keeps the download itself, so nothing is lost. The extension's toolbar button then shows a red **!**. Click it to see what's wrong, then **How to fix it** brings you to the matching section below.

To check MDM's side, open **Options → General** in MDM and click **Test browser integration...**. It checks that browser integration is on, that this is the installed copy, that the browsers can find MDM, on Windows that Chrome and Edge can start its helper program, and which browsers' extension has connected; **How to fix it** opens the section for the first that fails.

## MDM isn't installed, or browser integration isn't set up {#not-installed}

The browser can't find the small helper program it talks to. It is registered when MDM is installed.

1. Install MDM with the setup from [the download page](https://misterdownloadmanager.com/download.html), and keep **Set up browser integration** ticked.
2. Already installed? Open MDM, then **Options → General → Test browser integration**, and click **Set it up** if it offers to.
3. The portable copy can't be connected: it writes nothing outside its own folder. Use the installed copy for browser integration. See [Portable mode](portable.md).
4. **Started MDM from inside a zip?** WinRAR, 7-Zip and Windows itself run a program from inside a zip by unpacking it to a temporary folder, which they delete afterwards. A copy run that way can't be connected (**Test browser integration** says **This copy runs from a temporary folder that will be deleted**): unzip it to a folder of its own first. Older versions of MDM did set browser integration up from there, and left the browsers looking for a copy that was gone (**The browsers are set up for a copy that is gone**). Start your installed MDM, up to date, once: it takes browser integration back by itself.
5. **Edge (or another browser) says "Specified native messaging host not found", though the registry entry looks right?** On 64-bit Windows the browsers read the registry's 32-bit part (`HKLM\Software\WOW6432Node\…`) before the entry you find under `HKLM\Software\…`, and take the first one there, even one that leads to a copy that is gone. **Test browser integration** says **An older registry entry is in the way**, with that entry: click **Set it up** to give your account an entry of its own, which the browsers read before it. MDM also does that by itself at its start when that entry leads nowhere, and its setup for everyone removes it.
6. On Linux and macOS, MDM sets browser integration up itself each time it starts: start MDM once. **Test browser integration** says what went wrong if it couldn't, such as **The helper program the browsers start is missing**: **Set it up** puts it back.
7. Restart the browser after setting it up.
8. **Zen, Helium, Brave Origin or another browser built on Firefox or Chromium, as your only browser on Linux or macOS?** Older versions of MDM set browser integration up only for the browsers they knew; the current one also knows Brave Origin and the Beta, Dev and Nightly versions of Brave, Chrome and Edge. Update MDM and start it once.
9. **The AppImage on Linux:** the AppImage's files are gone once it quits, so MDM keeps a copy of its helper program in its data folder (`~/.local/share/misterdownloadmanager/browser-host`) and points the browsers there. Start MDM once after moving or renaming the AppImage, or after an AppImage manager (Gear Lever, AppImageLauncher and the like) moved it, so the helper knows where to start it from.
10. **Zen on Windows:** Zen 1.21.15b and later have a bug of their own that keeps add-ons from reaching their helper program ([zen-browser/desktop#15432](https://github.com/zen-browser/desktop/issues/15432)), with any add-on that uses one. Until Zen fixes it, Zen 1.21.14b works.

## MDM didn't start in time {#not-running}

When MDM isn't running, the browser starts it for each download and waits for it. It waited about 20 seconds this time and gave up.

- Start MDM yourself and try the download again.
- A first start, a slow disk, or an antivirus scanning MDM can take that long. Next time it is usually quick.
- With a VPN or proxy program, allow connections to `127.0.0.1` (your own computer): the browser's helper reaches MDM through one.
- If MDM never opens, see [The setup or MDM won't start](troubleshooting.md).

## The connection to MDM failed {#host-failed}

The browser found MDM's helper program, but couldn't start it, or the helper stopped before it answered. The popup shows the browser's own words under the message; they say which:

| The browser says | What happened |
|---|---|
| Failed to start native messaging host. | Chrome, Edge or another Chromium browser couldn't start the helper. On Windows, look at **ComSpec** first (below). |
| Error when communicating with the native messaging host., or Native host has exited. | The helper couldn't run, or stopped before it answered. Security software is a common cause. |
| An unexpected error occurred | Firefox couldn't start the helper, or it stopped before it answered. |

**On Windows, Firefox connects but Chrome and Edge don't?** Firefox starts the helper directly. Chrome, Edge and the other Chromium browsers start it through Windows' Command Prompt, which they find by the environment variable **ComSpec**. When ComSpec is missing or names something else, only they fail, and Command Prompt itself still opens as usual.

1. In MDM, open **Options → General → Test browser integration...**. It starts the helper the way Chrome and Edge do. If it says **Chrome and Edge can't start the helper program**, the lines under it say why and what to do.
2. To look at ComSpec yourself, press **Win + R**, type `cmd`, press Enter, then type `reg query "HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment" /v ComSpec` and press Enter. It should say `%SystemRoot%\system32\cmd.exe`, with nothing after it, such as a `;`. Then type `reg query HKCU\Environment /v ComSpec`: it should find nothing.
3. To put it right, search the Start menu for **environment variables** and open **Edit the system environment variables → Environment Variables...**. Set **ComSpec** under **System variables** to `%SystemRoot%\system32\cmd.exe`, and delete a **ComSpec** under your user's variables. Then sign out of Windows and in again.

**Otherwise:**

- Allow `misterdownloadmanager-nmhost.exe` (in MDM's folder) in your antivirus or anti-malware program.
- On a work or school computer, a policy can turn Command Prompt off: ask who manages it.
- Reinstall MDM to restore its files.
- On Linux, with Firefox or Chromium installed as a Snap, see [Flatpak and Snap browsers](#linux-sandbox).
- Uninstalled MDM on Linux? The .deb and .rpm take their browser files with them; the AppImage's and the tar.gz's stay in your home folder: [remove them](getting-started.md#uninstall-linux), and the extension too.

## MDM doesn't accept this copy of the extension {#forbidden}

MDM's helper serves only its own extension. The browser says this copy isn't one it knows.

- **MDM 0.2.x with the extension from the Chrome Web Store?** The store's copy needs a newer MDM:
  0.2.x knows only the copy in its own folder. Update MDM with **Help → Check for updates...**.
  Until then, remove the store's copy
  and load the one in MDM's folder instead (`extension\chromium`, see
  [Browser integration](browser-integration.md#chrome-edge-brave-opera-and-vivaldi)).
- **Two copies installed?** Open the browser's extensions page (`chrome://extensions`, `edge://extensions`, `brave://extensions`) and keep only one **Mister Download Manager**.
- **A copy from elsewhere?** Remove it and add the extension as MDM's **Add Mister Download Manager to your browser** window shows (see [Browser integration](browser-integration.md)).
- **An older MDM?** Update MDM: a newer extension may have an ID an old helper doesn't know.

## The extension is newer than MDM {#update-app}

Downloads still work, but some of the extension's features need a newer MDM. Update it with **Help → Check for updates...** in MDM.

If MDM says it's up to date, there's nothing for you to do. The extension updates by itself through its store and can get ahead of the app for a while. Everything keeps working, and the message goes away with the next version of MDM.

## A download's details were too large {#too-large}

A download carries its site's cookies (and a form's data) to MDM. A few sites set so many that together they exceed what MDM accepts from the browser (1 MB). The browser kept this one. Signing out and back in to the site usually trims them.

**Download all links** and **Download selected links** send a long list of links in parts of up to 1 MB, so a page with tens of thousands of links reaches Link grabber whole. A single link longer than that, which no server takes, can't be sent: it is left out, the others still reach Link grabber, and this page opens to say so. When a site's cookies alone fill the 1 MB, no link can go with them: sign out and back in to the site, as above.

## Nothing to download was found {#no-links}

You chose **Download selected links** or **Download all links**, and there was no link or picture MDM can download, so nothing was sent.

- **Download selected links** takes the links and pictures in the selection. When it holds no link, it takes the addresses written in it as text: those that start with `http://`, `https://` or `ftp://`, and magnet links. Select the whole address, from its first letter to its last.
- An address written without its start (`example.com/file.zip`), or shortened by the page (`https://example.com/fi…zip`), isn't taken: it doesn't say where the file is. Look for the full one, copy it and click **Add URL** in MDM.
- **Download all links** takes the page's links and pictures, not addresses written as text: select the text and choose **Download selected links** for those.
- Some pages build their links only when you click, or are closed to extensions (the browser's own pages, its extension store). Copy the address there and click **Add URL** in MDM, or press **Ctrl+B** for several.

## Downloads stay with the browser although MDM is connected {#options}

The extension is connected, but MDM's own settings leave this download to the browser. Check, in MDM:

1. **Options → General → Use advanced browser integration** is on, and your browser is ticked under **Capture downloads from the following browsers**.
2. The file's type is listed in **Options → File types**.
3. The site isn't in **Don't start downloading automatically from the following sites**, nor the address in **Don't start downloading automatically from the following addresses**.
4. The file isn't smaller than **Don't take files smaller than** in **Options → File types**.
5. For a `.torrent` file: **Open magnet links and .torrent files with Mister Download Manager** (or **Save .torrent links as a normal download**) is on in **Tasks → Torrent settings**.

Also check the extension's toolbar button: with **Take downloads from this browser** off, everything stays with the browser.

## The browser opens PDFs and music instead of sending them {#opened}

MDM also takes the file types the browser would show or play itself (a PDF, an MP3, also in a frame of a page), when they're listed in **Options → File types** and **Also take files the browser would open** is ticked in **Options → General → Keys...**. This needs a Chromium browser (Chrome, Edge, Brave, Opera, Vivaldi) version 128 or later, or Firefox. Sites in MDM's excluded sites keep opening them in the browser. Hold the key chosen in **Options → General → Keys...** (**Alt**, or **Option** on a Mac, by default; also **Shift** or **Del/Delete**, and **Ctrl** on Windows and Linux, not on a Mac where Ctrl+click is the context menu) while clicking a link to leave it to the browser: with **Alt** the extension follows it as a plain click does (the browser opens or downloads it, and a site's bot check runs in the tab first), instead of the browser's own Alt+click (which in Chromium browsers and Safari saves the link without opening it); with **Ctrl** or **Shift** the browser's own click still opens a new tab or window, and the download it starts stays with the browser.

## No Download video button on YouTube in Chrome, Edge or Brave {#store-youtube}

The copy of the extension from the Chrome Web Store showed no **Download video** button on YouTube before version 0.5.1. From 0.5.1 it shows it. Your browser updates extensions by itself; to get it sooner, open its extensions page and update them there.

You can always save a video without the button: in MDM, open **Tasks → Download video from a page** and paste the video's address.

## The extension can't read this site {#site-access}

In Chrome, Edge and Brave you can limit an extension to some sites (right-click its toolbar button → **This can read and change site data**). On a site it may not read, the extension can't pass your sign-in on, so it leaves the download to the browser. Choose **On all sites** to let MDM take downloads everywhere. In Firefox, the same switch is **Access your data for all websites** on `about:addons`. Step by step, with pictures: [Let the extension work on every site and in private windows](guide-browser-extension-permissions.md).

## The popup says this copy was loaded by hand {#loaded-by-hand}

A copy loaded with **Load unpacked** (Chrome, Edge, Brave, Opera, Vivaldi) or **Load Temporary Add-on** (Firefox) doesn't update itself, and its toolbar button's popup says so, with a link to the browser's store. Add the extension from that link, then remove the copy loaded by hand on the browser's extensions page (`chrome://extensions`, `edge://extensions`, `about:addons`...), so the browser doesn't run two. The store's copy is the same extension, and the browser keeps it up to date.

## Firefox forgets the extension after a restart {#firefox-temporary}

An add-on loaded with **Load Temporary Add-on** (from `about:debugging`) is removed when Firefox closes. Remove it and install the add-on from [its page on addons.mozilla.org](https://addons.mozilla.org/firefox/addon/mister-download-manager/) instead: Firefox keeps that one, and updates it.

## Linux: Flatpak and Snap browsers {#linux-sandbox}

Browsers installed as a Flatpak or a Snap run in a sandbox, which decides whether they can reach MDM.

- **Firefox as a Snap** (Ubuntu's own Firefox) reaches MDM through the desktop, which reads the browser files in your home folder and those the .deb or .rpm installs for everyone. The first time the extension calls MDM, the desktop asks **Allow Firefox to start WebExtension backend?** for Mister Download Manager: choose **Allow**. After **Don't allow**, the extension says the connection failed and the desktop doesn't ask again; to be asked again, run this in a terminal, then use the extension again:

  `gdbus call --session --dest org.freedesktop.impl.portal.PermissionStore --object-path /org/freedesktop/impl/portal/PermissionStore --method org.freedesktop.impl.portal.PermissionStore.Delete webextensions com.misterdownloadmanager.host`
- **Chromium as a Snap** (Ubuntu's Chromium) starts MDM's helper inside its sandbox, where it can't reach MDM, so MDM doesn't list it in **Add Mister Download Manager to your browser**. Use Firefox, or Google Chrome from its own `.deb`.
- **Flatpak browsers** (such as Zen's `app.zen_browser.zen`) can't start MDM's helper, so MDM doesn't list them either. Install the browser from your distribution's packages (or the browser maker's own `.deb`, `.rpm`, tarball or AppImage) to use browser integration.

What to do with such a browser, and how to download from it without the extension: [Linux: browsers installed as a Snap or a Flatpak](guide-browser-extension-permissions.md#snap-flatpak).

## Next steps

- [Browser integration →](browser-integration.md)
- [Troubleshooting →](troubleshooting.md)
- [Back to the docs index →](README.md)
