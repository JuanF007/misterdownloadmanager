# Options: General

[← Back to Options](options.md)

The **General** page of **Options** says how MDM starts and closes, what it takes from the clipboard and the browsers, what it keeps of past downloads, and the keyboard shortcut that shows its window. Open it with **Downloads → Options**, or **Options** on the toolbar; it is the first tab. **OK** saves what you changed; the window's close button or **Esc** throws it away.

![Options on its General page: start with the system, the clipboard, browser integration and the browsers MDM takes downloads from](images/help/options-general.webp)
*General: how MDM starts, and what it takes from the clipboard and the browsers.*

## Start MDM with Windows {#launch-on-startup}

**Launch Mister Download Manager on startup** starts MDM when you sign in. Off by default.

It starts in the notification area with its window hidden, and its queues, Scheduler and unfinished downloads carry on as before; click its icon there (or start MDM again) to show the window. On Linux and macOS it starts with your session the same way. Where no notification area shows MDM's icon (some Linux desktops), it starts minimized instead, and the box's tooltip says so. MDM waits up to 30 seconds for the notification area to appear, as a desktop's can come up after MDM at sign-in.

Turn it on when MDM should catch your browser's downloads and run the Scheduler without you starting it. It is greyed in a [portable copy](portable.md), which writes nothing to the system.

![Options, General: the arrow points at Launch Mister Download Manager on startup](images/help/general-startup.webp)
*Tick Launch Mister Download Manager on startup.*

## Download links I copy to the clipboard {#clipboard}

**Offer to download links copied to the clipboard** opens **Download File Info** when you copy a link to a file whose type is on the [File types](options-file-types.md) page, ready to start. With **Show start download dialog** off ([Downloads](options-downloads.md#start-download-dialog)), the download starts at once. On by default.

It keeps to archives, programs, music, videos, PDF and the types you added yourself, so copying the address of a picture, a font or a 3D model to use somewhere else never starts a download. A link already in the download list, finished or not, isn't offered again (a `#` part at its end doesn't make it another link); **Add URL** still takes it. Untick it if copying links for other reasons keeps opening windows.

## Manifest 2 Chrome extensions (greyed) {#manifest-2}

**Extend the availability of Manifest 2 Chrome extensions** is shown ticked and greyed. It is a Chrome policy older download managers used to keep their old extension working. MDM's extension is a current (Manifest 3) one, so there is nothing to change here.

## Let the browser hand downloads to MDM {#advanced-integration}

**Use advanced browser integration** lets the browser extension hand downloads to MDM. On by default. Untick it to keep every download in the browser, for example while you use another download manager for a while; the extension then leaves them alone. [Browser integration](browser-integration.md) says which downloads are handed over, and [Catch downloads from your browser](guide-catch-browser-downloads.md) sets it up step by step.

![Options, General: the arrow points at Use advanced browser integration](images/help/general-integration.webp)
*Use advanced browser integration: unticked, every download stays in the browser.*

## Ask before deleting downloads {#confirm-delete}

**Confirm before deleting downloads** asks before taking downloads off the list. On by default. **Don't show this dialog again** in that question turns it off; ticking it here turns it back on.

With it off, **Delete** takes downloads off the list at once and keeps their files. **Shift+Delete** still asks, as deleting files from the disk always does. See [Deleting downloads](download-list.md).

## Delete files without the Recycle Bin {#delete-for-good}

**Delete files for good, without the Recycle Bin** (**Delete files for good, without the Trash** on macOS and Linux) is off by default: a finished file deleted with its download goes to the Recycle Bin (the Trash), where its drive has one, so you can restore it. Ticked, it is deleted for good instead, and the question before deleting says so. Tick it when you delete large files often and don't want them to fill the Recycle Bin.

## Keep downloads from private windows {#private-downloads}

**Keep private-window downloads in the list** saves downloads that come from a browser's private (incognito) window in MDM's list like any other, so an unfinished one is still there to resume after MDM closes or restarts. On by default.

Unticked, they are kept in memory only, as the browser keeps them, and are gone when MDM closes. In the list, a private window's download has a small mask before its status; its tip says whether the list keeps it. The first time one comes, MDM says that they are kept and where to turn that off. Their cookies are never saved either way, and after a restart they still stay apart from normal windows' downloads: a private download that waits for a new address isn't given one by a normal window's, and a private window's video never uses **Cookies for video sites** from [Sites Logins](options-sites-logins.md#cookies-for-video-sites). Turning it off later doesn't remove the ones already saved by an earlier session.

## Turn off download statistics {#statistics}

**Keep download statistics** counts each download that finishes, fails or is removed before finishing in **Downloads → Statistics...**: its size, time, site name and outcome, kept on this computer only. On by default.

Untick it and nothing new is counted. MDM then asks whether to delete the statistics kept so far as well: **Yes** deletes them when you press **OK**, **No** keeps them. See [Statistics](download-list.md#statistics).

## Minimize MDM to the tray {#minimize-to-tray}

**Minimize to the notification area** makes Minimize hide the main window, and a download's progress window, in the notification area (the system tray); downloads go on. On by default. Where the tray has no icon, the main window minimizes to the taskbar instead.

It is greyed where no tray shows MDM's icon (some Linux desktops). In a Wayland window (**View → Window system**) Minimize is the desktop's: the main window goes to its dock or taskbar, where it has one.

## Keep downloading after closing the window {#close-to-tray}

**Keep running when closing the window** makes the window's close button hide MDM in the notification area instead of quitting, and downloads, queues and schedules go on. On by default. Unticked, closing the window quits MDM (so a [portable copy](portable.md)'s folder can then be deleted).

If there is no icon for MDM at all, not even behind the **^** of hidden icons, the window minimizes to the taskbar instead, so downloads continue and the window stays reachable. On macOS the window closes into the Dock, and a click on MDM's icon there (or in the menu bar) brings it back; **Cmd+Q** quits. It is greyed where no tray shows MDM's icon (some Linux desktops): closing quits there.

![Options, General: Minimize to the notification area, Keep running when closing the window, with the arrow, and Show downloads when the notification area icon is clicked](images/help/general-tray.webp)
*Keep running when closing the window: the close button hides MDM, downloads go on.*

## Hide MDM's tray icon {#tray-icon}

**Show the icon in the notification area** gives MDM its icon there (in the menu bar on macOS). On by default. **View → Tray icon** changes the same choice.

Untick it and the icon goes at once, and MDM never makes one. The rest works on:

- With **Keep running when closing the window** on, closing the window still leaves MDM running, with nothing to click. **Start MDM again to bring its window back.** To quit, choose **Tasks → Exit**.
- Minimize puts the window on the taskbar. **Minimize to the notification area** and **Show downloads when the notification area icon is clicked** are greyed, and keep their choice for when the icon is back.
- With **Launch Mister Download Manager on startup** on, MDM starts with no window and no icon.
- What the icon's menu offers is in the window's own menus. What only its tip said, such as how many downloads finished while **Download complete** was snoozed, is on the line under the list.

## What a click on the tray icon does {#tray-panel}

**Show downloads when the notification area icon is clicked** makes a click on MDM's icon show a small panel over it with what is downloading, each download's progress, **Pause** and **Cancel**, and a button that opens the window; a double click opens the window (Windows). Unticked, a click shows or hides the window.

It is on in a new copy of MDM; a copy set up before the panel existed keeps its click until you tick it. Greyed where no tray shows MDM's icon. See [The tray icon](getting-started.md#the-tray-icon).

## Hide the Dock icon on a Mac {#hide-dock-icon}

**Hide the Dock icon when closing the main window** (macOS only) hides MDM's Dock icon while it keeps downloading in the menu bar. Off by default. It needs **Keep running when closing the window**; reopening the main window brings its Dock icon back.

## Send crash reports by themselves {#crash-reports}

**Send crash reports automatically** sends MDM's crash, freeze and internal error reports to its developers by itself: where in MDM's code it happened, and which MDM and system it ran on. Nothing personal; the crash report window's **See what's sent** shows exactly what goes.

Unticked, the crash report window offers **Send automatically** beside **Send manually** (from your browser), and choosing **Send automatically** there ticks this box. Once a report was filed, **Last report: #…** after the box opens its issue on GitHub, to follow it. See [Crash reports](crash-reports.md#sending-reports-automatically).

## A keyboard shortcut to show or hide MDM {#show-hide-shortcut}

**Shortcut to show or hide window** is a key combination that works in every program: press it and MDM's window comes to the front, press it again and it hides. None by default.

1. Click the box beside the label. It says **Press keys...**.
2. Press the combination: two or three keys, at least one of them Ctrl, Alt, Shift (or Cmd on a Mac), such as **Ctrl+Alt+D**.
3. Click **OK**.

**Esc** while the box waits leaves the shortcut as it was; **Backspace** or **Delete** there, or the **Clear** button, removes it. When another program already uses the combination, the line under the box says **This shortcut is already in use**: choose another. The shortcut works on Windows and macOS; on Linux the box is greyed and says **Windows and macOS** (a shortcut made in your desktop's own keyboard settings that starts `misterdownloadmanager` brings its window to the front).

![Options, General: Shortcut to show or hide window, its box and the Clear button](images/help/general-shortcut.webp)
*Click the box, press two or three keys, then OK; Clear removes the shortcut.*

## Which browsers MDM takes downloads from {#browsers}

**Capture downloads from the following browsers** lists the browsers whose extension may hand downloads to MDM, each with its logo. All are ticked by default. Untick a browser to leave its downloads alone, for example a browser you keep for work, while the others still hand theirs over. Space ticks the selected row too.

**Add browser...** is greyed: the list already holds every browser MDM's extension is made for ([Browser integration](browser-integration.md) lists them).

![Options, General: the list of browsers MDM captures downloads from, each ticked, with Test browser integration and Add browser under it](images/help/general-browsers.webp)
*Untick a browser to leave its downloads to it.*

## Check that the browser reaches MDM {#test-browser-integration}

**Test browser integration...** checks, in order, what stands between a browser and MDM: that browser integration is on, that this is the installed copy, that the browsers can find MDM's helper program, on Windows that Chrome and Edge can start it (MDM starts it once the way they do), and which browsers' extension has connected (with its version). A check that fails says why, and **How to fix it** opens its section in [The browser and MDM aren't connected](browser-help.md). When something is missing, **Set it up** puts it back.

Use it when a click on a download link in the browser doesn't reach MDM.

![Test browser integration: each check with its result, from browser integration being on to the extensions that connected](images/help/general-test.webp)
*Test browser integration: each check in order, and how to fix the first that fails.*

## Let some downloads stay in the browser {#keys}

**Customize keys to prevent or force downloading with MDM → Keys...** opens a small window:

- **Key to hold:** the key held while clicking a link to let the browser download it instead of MDM: **Alt** (**Option** on a Mac) by default, or **Shift** or **Del/Delete**, and **Ctrl** on Windows and Linux (on a Mac, Ctrl+click is the context menu, so Ctrl is not in the list). With **Ctrl** or **Shift** chosen, Ctrl+click or Shift+click still opens a new tab or window in the browser, and a download it starts stays with the browser (on a Mac, **Shift**+click still opens a new window). The window reminds you of the choice, and the browser extension follows it; a change applies when you return to the browser, without reopening the extension's popup. The Windows key isn't in the list, since holding it opens Windows' own shortcuts. With **Del/Delete** chosen, click once in the page first: the browser tells the extension about the key only in the page, or the frame of it, you are working in. Some pages use the Delete key themselves (a mail site deletes the selected message), so choose another key if you use such a page.
- **Also take files the browser would open (PDF, music, video)**: on by default. A PDF, a song or a video the browser would show in a tab comes to MDM as a download. Untick it to let the browser open them in a tab, as it would without MDM; a link whose file the browser saves still comes to MDM.

![The Keys window: the key to hold while clicking a link to let the browser download it, and Also take files the browser would open](images/help/general-keys.webp)
*Keys: the chosen key (Alt by default) keeps a download in the browser; the box decides about PDF, music and video.*

## The browser's right-click menu (greyed) {#context-menu}

**Customize MDM menu items in context menu of browsers → Edit...** is greyed. The extension's right-click menu items (**Download with MDM** and the others) are set in the browser itself: see [Browser integration](browser-integration.md).

## The download button over videos {#download-panels}

**Customize MDM Download panels in browsers → Edit...** sets the download button the extension shows over videos on web pages:

- **Show a download button over videos in browsers**: on by default; untick it to hide the button everywhere.
- **Button size**: **Automatic** (the default: only the logo, the arrow and ✕ in a feed and over a small player, its words over a big one), **Full** (its words wherever they fit) or **Compact** (only the logo, the arrow and ✕ on every video), and how large it is: **80%**, **100%** or **120%**.
- **Never show it on these sites**: sites where the button never shows, separated by spaces. Wildcards work: `*.youtube.*`, `youtube.*` or `*.example.com`.
- **Export...** and **Import...** save that list to a file and read it back.

See [The download button over videos](browser-integration.md#the-download-button-over-videos).

![Download panels: Show a download button over videos in browsers, its size, and the sites it never shows on](images/help/general-panels.webp)
*Download panels: the button over videos, its size, and where it never shows.*

## Next

- [Options: File types →](options-file-types.md)
- [All the Options pages](options.md)
