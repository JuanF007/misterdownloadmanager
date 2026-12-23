# Roadmap

What's in version 0.6.1, released on 2026-12-20, what's being built, and what's
planned. Each item links to its issue, where the details and the discussion are. Released
changes are in [CHANGELOG.md](CHANGELOG.md). Bug reports are welcome in
[Issues](https://github.com/anefzaoui/misterdownloadmanager/issues), ideas in
[Discussions](https://github.com/anefzaoui/misterdownloadmanager/discussions/categories/ideas).

The newest lines are in [roadmap/](roadmap), one small file for each change; the next release
moves them into this page.

✅ done · 🔄 being built · 📋 planned · 🔍 looking into it

## Version 0.5.0

Everything below ships together, in version 0.5.0.

### Done

- ✅ Menus on compositors that animate windows (Hyprland): no border and no slide-in, and going from
  title to title moves one window, so nothing fades; the reporter confirmed it
  ([#277](https://github.com/anefzaoui/misterdownloadmanager/issues/277))
- ✅ A very slow first window on Windows: MDM draws with Direct3D 12 by default and keeps it through
  a slow start ([#57](https://github.com/anefzaoui/misterdownloadmanager/issues/57))
- ✅ A crash on Linux as Download File Info opens
  ([#48](https://github.com/anefzaoui/misterdownloadmanager/issues/48))
- ✅ Linux on GNOME Wayland: right-click menus open where you click, and windows fit their buttons
  ([#29](https://github.com/anefzaoui/misterdownloadmanager/issues/29))
- ✅ Windows 11 Insider builds: no black band across the top of menus, the drop target, the
  progress window and the windows whose title bar MDM draws (the style themes); the reporter
  confirmed it ([#208](https://github.com/anefzaoui/misterdownloadmanager/issues/208))
- ✅ The progress window's Download status tab: as much room above its first row as below its
  last; where the server is says "this computer" or "the local network", each with its icon
- ✅ **View → Interface size**: every window larger, 100 % to 200 %, with Ctrl + / Ctrl − / Ctrl 0
  as in a browser; a window larger than the screen scrolls. Sharper text on Windows (part of
  [#262](https://github.com/anefzaoui/misterdownloadmanager/issues/262))
- ✅ Windows: **View → Text → Smooth** draws the text anti-aliased at its own size, not as
  thick, hard-edged whole-pixel letters that read badly on a 1440p screen; **Classic**, the
  default, keeps the hinted look MDM had. **Interface size** gains 110 %, 115 % and 120 % between 100 % and
  125 %
- ✅ Windows: sharp, evenly spaced text at every interface size: letters no longer run together
  or drift apart ([#323](https://github.com/anefzaoui/misterdownloadmanager/issues/323),
  [#334](https://github.com/anefzaoui/misterdownloadmanager/issues/334))
- ✅ Linux: Update now asks the package manager which package MDM is; a copy installed by
  another package manager (pacman) is left to the system's updates, with a plain message
- ✅ Linux: the .deb and .rpm install the browsers' host files for everyone and remove them on
  uninstall, so nothing is left in the home folders for Chrome, Chromium, Edge, Brave, Vivaldi and
  Firefox (the Snap too); the guide says what the AppImage and the tar.gz leave, and how to remove
  it ([#266](https://github.com/anefzaoui/misterdownloadmanager/issues/266))
- ✅ Linux: menus and drop-down lists open under what was clicked on tiling compositors (sway)
  too, through XWayland, as on GNOME and KDE
  ([#267](https://github.com/anefzaoui/misterdownloadmanager/issues/267))
- ✅ Linux: a library the window needs that the system lacks (libxkbcommon-x11 and the other X11
  ones, from the tar.gz and the AppImage) is named at start, on the terminal and in a message box,
  with the command that installs it, instead of a crash; in a Wayland session the window opens
  on Wayland instead ([#265](https://github.com/anefzaoui/misterdownloadmanager/issues/265))
- ✅ Linux: plain HTTP downloads work on a system without CA certificates, and HTTPS ones say to
  install them ([#264](https://github.com/anefzaoui/misterdownloadmanager/issues/264))
- ✅ Linux: torrents and magnet links work on a system without CA certificates too (peers, the
  DHT and `http://` trackers; `https://` trackers say why they can't), part of
  [#264](https://github.com/anefzaoui/misterdownloadmanager/issues/264)
- ✅ Update now finds the Linux and macOS release files whether or not their names end in
  "-experimental"
- ✅ The Linux release files are named without "-experimental" (`…-linux-x86_64.deb` and the
  others), in the packages' descriptions too; the macOS ones keep it
- ✅ Linux packages checked in clean Ubuntu 24.04, Debian 12 and Fedora 45 systems: install, the
  command line, the window, the desktop entry and icon, browser integration and uninstall; the
  .deb and .rpm now bring the keyboard library MDM's window needs under X11 and the CA
  certificates downloads need, and require the glibc their programs were built for (part of
  [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ Options → Proxy's Get System and the Scheduler's "when done" drop-down fit in the last
  languages that still cut them (Bulgarian, Armenian, Macedonian, Tamil; Greek, Malayalam, and
  six the translation review lengthened), and the Proxy
  page's title no longer runs over its icon or past the window's edge in Greek, Finnish, Catalan
  and a few more: a title too long for one line beside Get System takes two
  ([#192](https://github.com/anefzaoui/misterdownloadmanager/issues/192))
- ✅ Linux: galleries work with the gallery-dl the distribution ships (Ubuntu 24.04's 1.26.9
  failed at once): MDM passes only the options that release accepts, from 1.20 on, and an older
  one gives way to MDM's own copy, saying why; the lab's test streams are real ones, which ffmpeg
  6.1 and 8 download to the end
  ([#236](https://github.com/anefzaoui/misterdownloadmanager/issues/236))
- ✅ Run MDM on a server without a window (Docker, Unraid, any Linux machine), and send it
  downloads from the phone or the browser extension
  ([#157](https://github.com/anefzaoui/misterdownloadmanager/issues/157))
- ✅ Better translations in every language: each language has a style guide and the terms its
  reviewers settled, and every machine translation of the program and the website was reviewed
  again against them
- ✅ The newest texts of the program and the website translated into every language (machine
  translations, marked for review; a person's rows untouched)
- ✅ The texts added since then (the phone app, torrents, Windows 7, the video helpers) translated
  into every language, about 190 per language (machine translations, marked for review)
- ✅ The translation tool moved to a current model after its old one was retired, so new texts keep
  reaching every language
- ✅ Weblate counts machine translations as translated (waiting for review) and a person's checks
  as approved, so each language's progress there matches the app; a person's translations stay
  protected
- ✅ Linux: browser integration reaches Brave Origin (and the Beta, Dev and Nightly versions of
  Brave, Chrome and Edge, and Vivaldi's snapshot); on macOS Brave is set up where it reads it,
  Chrome's folder. From the AppImage, the helper program the browsers start is copied out
  reliably, even while a browser still runs the old one, and put back at each start if it went
  missing; Test browser integration says when it is missing, or why setting it up failed
  ([#253](https://github.com/anefzaoui/misterdownloadmanager/issues/253))
- ✅ The extension's popup shows **Open Mister Download Manager** whole: it was cut to "Open Mister
  Do…" on Linux and in longer languages; Options moves below it when both don't fit on one line
  (part of [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ The crash report window's status line (such as "The symbols couldn't be fetched: …") stays
  inside the window: cut with "…" at its margin and shown whole under the pointer; its title is
  in MDM's language, and its title bar in MDM's light or dark (part of
  [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ Control MDM from a phone or another computer on the local network: **Options → Remote**, off
  by default; a paired device adds links, magnets and torrents, sees the list and pauses, starts
  and removes downloads ([#141](https://github.com/anefzaoui/misterdownloadmanager/issues/141))
- ✅ Linux: moving the pointer from an open submenu back onto its menu, or to another item, closes
  only the submenu, not the whole menu
  ([#250](https://github.com/anefzaoui/misterdownloadmanager/issues/250))
- ✅ Download File Info's Preview, Options → Proxy's Get System and the Scheduler's "when done"
  drop-down fit their translated text (Russian and others), after #212
  ([#192](https://github.com/anefzaoui/misterdownloadmanager/issues/192))
- ✅ A menu of the menu bar shut with Escape opens again at the first click on its title (on
  Linux it took two; on Windows, Escape with the pointer on the title left the menu open)
- ✅ A YouTube look-up that fails with "Requested format is not available" (signed in, no
  JavaScript runtime for yt-dlp) tries once more without the cookies; the video window says when
  ffmpeg would bring the better qualities a page offers
- ✅ Signed-in videos from YouTube Music and YouTube's mobile site: the browser's cookies reach
  the YouTube host yt-dlp asks, each for the domain the browser keeps it for
  ([#229](https://github.com/anefzaoui/misterdownloadmanager/issues/229))
- ✅ Cookies for video sites: yt-dlp can read a browser's cookies on this computer (Firefox,
  Chrome, Edge, Brave, Opera, Vivaldi, Chromium, Whale; Safari on macOS), so a pasted YouTube
  link that asks to "confirm you're not a bot" works when you're signed in there; and the button
  over videos now passes the page's cookies to the download as well as to the look-up
  ([#229](https://github.com/anefzaoui/misterdownloadmanager/issues/229))
- ✅ When the browser keeps a download, MDM says why: each one is in MDM's log with the setting
  that decided, and the extension's button shows the last one. The extension from the Chrome Web
  Store needs this release (0.2.x serves only the copy in MDM's folder)
  ([#208](https://github.com/anefzaoui/misterdownloadmanager/issues/208))
- ✅ Waterfox, and Firefox set to ask what to do with each file: MDM takes the download before
  the browser's *What should … do with this file?* dialog, which no longer shows for the files
  MDM takes ([#208](https://github.com/anefzaoui/misterdownloadmanager/issues/208))
- ✅ More file types taken from the browser by default: DMG, PKG, DEB, RPM, APPIMAGE, MSIX, APPX,
  CAB, JAR, XZ, ZST, WEBM, FLAC, OPUS and others; a list never edited gains them
  ([#208](https://github.com/anefzaoui/misterdownloadmanager/issues/208))
- ✅ Windows: Download File Info and the progress window open in front of the browser, even when
  Windows doesn't let MDM take the foreground; the keyboard stays where it was until a click
  ([#208](https://github.com/anefzaoui/misterdownloadmanager/issues/208))
- ✅ The window no longer freezes on Linux when the system's sleep service (logind) or keyring
  (Secret Service) is slow or doesn't answer: keeping the computer awake for a woken queue is
  asked in the background, a keyring that doesn't answer at start is waited for once instead of
  once per saved password, and the tray check and Download File Info's Save As check no longer
  wait on every frame (follows [#222](https://github.com/anefzaoui/misterdownloadmanager/issues/222))
- ✅ Linux: Dark Mode support follows the desktop's dark or light theme on XFCE, MATE and others
  without the portal's setting, and on GNOME without the portal, live
  ([#156](https://github.com/anefzaoui/misterdownloadmanager/issues/156))
- ✅ Started with the computer, MDM waits in the notification area instead of opening its window
  in front, on Windows, Linux and macOS (minimized where no notification area shows its icon);
  startup entries written before are updated, and the installer writes the new one
  ([#226](https://github.com/anefzaoui/misterdownloadmanager/issues/226))
- ✅ Open folder in Download complete no longer freezes the window on Linux when the file
  manager is slow to answer or never does: MDM asks in the background and opens the folder after
  5 seconds without an answer; every other program a window starts (Set it up, the Trash, an
  update being put in place, pages and folders) no longer holds the window either
  ([#222](https://github.com/anefzaoui/misterdownloadmanager/issues/222))
- ✅ A download too big for its drive is refused on a very busy computer too: the free-space
  check's 5 seconds count from when it runs, not from when it was asked, and it asks only the
  folder's own drive (shared network folders too) instead of listing every drive; and the host
  connection limit test tells a reconnect from a connection too many ([#224](https://github.com/anefzaoui/misterdownloadmanager/issues/224))
- ✅ The crash report window in every language: the report keeps its lines (German and Arabic
  ran them together) and reads left to right in Arabic and Persian; **End and restart MDM** fits
  its text ([#204](https://github.com/anefzaoui/misterdownloadmanager/issues/204))
- ✅ Every window's buttons fit their text in every language: Download File Info (German
  **Später herunterladen** was cut), Download complete, Add torrent, Download a gallery, the
  progress window, the Scheduler, Options, the Help menu's windows, RSS feeds, the video helpers
  and the browser window; English is unchanged, right to left too
  ([#192](https://github.com/anefzaoui/misterdownloadmanager/issues/192))
- ✅ Linux builds and window shots in minutes: a WSL2 machine builds any branch in about 5
  minutes (under one after a change) and shoots every window in any language in about a second
  each, never showing on the screen; the Linux desktops still check what needs them (part of
  [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ The Scheduler wakes the computer from sleep to run a queue, and keeps it awake while the
  queue runs: on Windows when the power plan allows wake timers (the Scheduler says when it
  doesn't), on Linux once an administrator allows it, and on macOS it says why it can't
  ([#142](https://github.com/anefzaoui/misterdownloadmanager/issues/142))
- ✅ A finished download no longer fails with "part file still in use" on a busy computer, and
  the rest of the engine tests that failed now and then there (slow connections, a prompt stop,
  speed limits, links that expire, sparse files and a few more) wait for what they check, not for
  time; the slow-connection test now fails if the engine stops reconnecting slow connections,
  which it didn't before ([#201](https://github.com/anefzaoui/misterdownloadmanager/issues/201))
- ✅ A window closed with its title bar's × keeps its contents until it goes, instead of turning
  black for a moment (seconds on Linux) ([#207](https://github.com/anefzaoui/misterdownloadmanager/issues/207))
- ✅ A freeze while MDM handles a command, or minimized, opens the crash report window and writes
  its freeze report again ([#202](https://github.com/anefzaoui/misterdownloadmanager/issues/202))
- ✅ Where a download's server is: its country's flag and name and its round trip (near, medium or
  far) in Download File Info, the progress window and Properties, from a table that comes with MDM
  (no address is sent anywhere); a proxy or a CDN said as such
  ([#140](https://github.com/anefzaoui/misterdownloadmanager/issues/140))
- ✅ Torrents: Download in order, to watch a video while it downloads (each file's first and last
  pieces first, its own choice); other torrents now take the rarest pieces first
  ([#39](https://github.com/anefzaoui/misterdownloadmanager/issues/39))
- ✅ Every mark in the windows is drawn in every language (the browser window's ✔ Connected
  was an empty box, → on Linux), and the browser and video-helper windows put their logo at the
  start side in Arabic and Persian and fit a long German headline and subline
  ([#185](https://github.com/anefzaoui/misterdownloadmanager/issues/185),
  [#170](https://github.com/anefzaoui/misterdownloadmanager/issues/170))
- ✅ A Linux test machine for every change, scripted: an Ubuntu 24.04 desktop that builds each
  branch and drives MDM, Firefox and Chrome there (part of
  [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ The Linux test machine also has KDE Plasma, Cinnamon and XFCE copies, which test a build
  without making it; store packages and theme windows are checked there too (part of
  [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ The Linux test machine's setup script also prepares Fedora (dnf) and Arch (pacman), detected
  from `/etc/os-release`, and was run on both (a Fedora KDE and an Arch Xfce machine)
- ✅ The lab's VM helper takes the machine's name (`vm.ps1 -Vm mdm-ubuntu-2 ...`), so several Linux
  test machines run side by side, each a linked clone with its own hostname (part of
  [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ Firefox: reading the browser's proxy (#42) is an opt-in, a switch in the extension's popup, so
  the extension's update asks for no new permission; a VPN add-on's proxy goes with the downloads
  taken before Firefox's file dialog too, and addresses on this computer skip the proxy, as in
  Firefox
- ✅ Chrome and the other Chromium browsers: downloads go through the browser's proxy or VPN
  extension too (#42), with the same switch, off as installed: a fixed server for each scheme and
  its bypass list, or an auto-config script
- ✅ Streams whose address doesn't end in .m3u8 or .mpd, served as plain text, are found too: by
  the button over the video, the right-click menu and the media list, read only when asked
  ([#171](https://github.com/anefzaoui/misterdownloadmanager/issues/171))
- ✅ The extension in the [Chrome Web Store](https://chromewebstore.google.com/detail/mister-download-manager/ejoleppdfgjdndddcjoehopknmlglojp): **Add to Chrome** beside **Add to Firefox**
  on the website, in the help, the FAQ and the README; MDM's **Add Mister Download Manager to
  your browser** window opens the store in Chrome, Edge, Brave, Opera and Vivaldi, with the
  manual install as the fallback
- ✅ Themes, the groundwork: every colour and size the controls are drawn with comes from one
  theme, and theme files can change them; the classic look is unchanged
  ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ View → Theme: Classic (the default), Native (the system's accent colour and high contrast,
  followed as they change) and High contrast
  ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Themes: Metro, Windows 8's flat look (its controls, a drawn title bar on Windows, Fluent
  icons); themes choose each control's style and bring their own icons
  ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Themes: Adwaita, GNOME's look (its controls, a header bar on Windows, GNOME's Adwaita icons
  in colour and one colour)
  ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Themes: Breeze, KDE Plasma's look (its focus frame, check boxes, buttons and title bar on
  Windows, KDE's Breeze icons)
  ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Themes: Luna, Aero and Aqua, the looks of Windows XP, Windows 7 and Mac OS X (shaded and
  glossy buttons, their check boxes and progress bars, their title bars on Windows, icons drawn
  for MDM); Metro, Adwaita and Breeze get MDM's own icons where theirs had none
  ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Themes: Luna closer to Windows XP's own look: its title bar's shading and buttons, push
  buttons white over their top half, progress in XP's green blocks, scroll bars on pale blue
  buttons, column headers shaded along their bottom, Tahoma menus, and the progress window's
  connections in XP-era colours; theme files can take the headers, scroll bars and menu font
  too ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Themes: Base16 and pywal colour schemes imported as themes (View → Theme → Add a theme
  file…, or the themes folder); **pywal** follows `wal` as it writes new colours, text kept
  readable (4.5:1) ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Themes: Emerald (a white canvas, one near-black ink, emerald
  fills carrying near-black text, 6-point corners, Metro's one-colour icons); its theme file
  gives a few seeds per variant and derives every other colour, so a role added later arrives
  in this look rather than the classic one
  ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Themes: the toolbar's Preview button drawn by every icon set (Luna, Aero, Aqua, Metro,
  Adwaita, Breeze), mirrored in right-to-left languages, and each set's icon for the coming
  "Delete the entries whose file is gone" button
  ([#2574](https://github.com/anefzaoui/misterdownloadmanager/issues/2574))
- ✅ Dark mode: grey notes and error texts readable (4.5:1), Options' failed checks no longer dark
  red on the dark dialog ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Themes compared with the real systems: Aero's title bar one smooth glass gradient (no step
  across its middle) with Windows 7's joined caption buttons, Metro's red Close at rest, Aqua's
  red, amber and green buttons ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ macOS: the style themes draw their own title bar in the main window, as on
  Windows, in place of macOS's own; it moves the window, resizes from the edges, and a
  double-click does what System Settings says
  ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Drop-down lists open lined up with their box (left edges together, right edges in a
  right-to-left language), their rows' pictures and names under the box's own; every label
  beside a box on the box's text line
- ✅ A minimized MDM keeps working: queues, the Scheduler, download limits, the kill switch and
  saving the list no longer wait for the window to be restored
- ✅ Download video: every button fits its text in every language (German **ffmpeg installieren**
  was cut), right to left too ([#172](https://github.com/anefzaoui/misterdownloadmanager/issues/172))
- ✅ The engine tests that failed now and then on a busy computer (a refused connection coming
  back, the learned connection limit, a dead address) wait for what they check, not for time
  ([#136](https://github.com/anefzaoui/misterdownloadmanager/issues/136))
- ✅ HLS and DASH videos from the browser reach yt-dlp as their stream, by the button over the
  video, the right-click menu (it did nothing in Firefox) and the media list
  ([#155](https://github.com/anefzaoui/misterdownloadmanager/issues/155))
- ✅ A download or magnet link sent while the window is minimized opens its window at once
  ([#162](https://github.com/anefzaoui/misterdownloadmanager/issues/162))
- ✅ Linux: Ubuntu's Firefox (the Snap) reaches MDM: browser integration is set up for it, and the
  help says what the desktop asks the first time; Chromium as a Snap, which can't reach MDM, is no
  longer offered (part of [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ A smaller download: the installer 15 % and the zips 19 % smaller, nothing removed
  ([#158](https://github.com/anefzaoui/misterdownloadmanager/issues/158))
- ✅ Linux: MDM's first window opens seconds sooner; the system's fonts are looked up all at once
  while it starts, not one by one in the window (on a busy computer that froze it, part of
  [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ Firefox's add-on offered from [addons.mozilla.org](https://addons.mozilla.org/firefox/addon/mister-download-manager/)
  first: **Add to Firefox** on the website, in the help, the FAQ and the README, and in MDM's
  **Add Mister Download Manager to your browser** window (for Zen and LibreWolf too)
- ✅ Support MDM: a way to support its creator on [GitHub Sponsors](https://github.com/sponsors/anefzaoui),
  asked for only (**Help → Support MDM**, a line in About, the website, the README, the
  extension's popup and GitHub's Sponsor button); MDM stays free, nothing changes or unlocks
- ✅ A server that can't resume a download no longer gets the file downloaded twice on a busy
  computer (part of [#136](https://github.com/anefzaoui/misterdownloadmanager/issues/136))
- ✅ Translators: a reviewed translation is never replaced by machine translation, and CI checks it;
  Italian is the first catalog reviewed by a native speaker
  ([#150](https://github.com/anefzaoui/misterdownloadmanager/pull/150))
- ✅ Screen readers reach every row of a list, in view or not (300 around the view in long lists)
  ([#111](https://github.com/anefzaoui/misterdownloadmanager/issues/111))
- ✅ Less memory in the notification area after Minimize too, and again 2 minutes after hiding
  ([#72](https://github.com/anefzaoui/misterdownloadmanager/issues/72))
- ✅ Windows: MDM draws with Direct3D 12 by default; **View → Draw with** goes back to OpenGL, and
  either one falls back to the other when it can't start
  ([#89](https://github.com/anefzaoui/misterdownloadmanager/issues/89))
- ✅ A slow start no longer turns Direct3D off for good: its 10 seconds for the first frame count
  only Direct3D's own time, not MDM's loading (on one computer that sent MDM to OpenGL, where
  Intel's driver froze it); crash and freeze reports say near the top what drew, on which card
  and driver, and why
  ([#280](https://github.com/anefzaoui/misterdownloadmanager/issues/280))
- ✅ Linux and macOS: **View → Draw with → Vulkan** (Linux) and **Metal** (macOS), with the same
  fallback to OpenGL as Direct3D on Windows; OpenGL stays their default for now, and the menu
  says why when one can't start here
  ([#206](https://github.com/anefzaoui/misterdownloadmanager/issues/206))
- ✅ Screen readers see a window's contents the first time they read it, not only its title bar
  ([#131](https://github.com/anefzaoui/misterdownloadmanager/issues/131))
- ✅ Magnet links get their file list in seconds again: the DHT keeps going after a computer it
  asked is gone, and Add torrent shows the wait (peers found, from where, what may be in the
  way) ([#92](https://github.com/anefzaoui/misterdownloadmanager/issues/92))
- ✅ Two engine tests that failed now and then on busy machines are reliable
  ([#123](https://github.com/anefzaoui/misterdownloadmanager/issues/123))
- ✅ Numbers are grouped and pointed the interface language's way (German `10.200`, `1,50 MB`)
  ([#128](https://github.com/anefzaoui/misterdownloadmanager/issues/128))
- ✅ The extension's button lists the media the tab has loaded (HLS and DASH streams, video and
  sound files), to download a stream the page won't give up; copy-protected ones are shown as
  protected, never downloaded ([#38](https://github.com/anefzaoui/misterdownloadmanager/issues/38))
- ✅ Torrents: RSS feeds with download rules (words, episodes, each episode once, a folder per rule)
  ([#39](https://github.com/anefzaoui/misterdownloadmanager/issues/39))
- ✅ Torrents: Recheck, Reannounce, Add trackers and Copy magnet link; choose files while a
  torrent runs, or in Torrent → Files… for any torrent (stopped or complete too); a check of the
  files says "Checking 42%"; a finished torrent that isn't shared lets go of its files; a
  `.torrent` file's web address opens Add torrent ([#39](https://github.com/anefzaoui/misterdownloadmanager/issues/39))
- ✅ Link grabber: links in packages, looked up for name and size; archives (zip and tar
  built in; 7z and RAR need 7-Zip) extracted when they are downloaded, in place
  with HatchZip when asked ([#37](https://github.com/anefzaoui/misterdownloadmanager/issues/37));
  collecting copied links comes later
- ✅ Link grabber: Click'n'Load from link sites, in their packages with their archive passwords;
  off by default, asked once per site, the links not looked up before they are added
  ([#37](https://github.com/anefzaoui/misterdownloadmanager/issues/37))
- ✅ Add URL: a web page's files instead of the page, chosen in Link grabber's list before they
  become downloads (all, none, Shift and Ctrl to pick); a first version that added them unseen was
  taken back ([#3079](https://github.com/anefzaoui/misterdownloadmanager/issues/3079),
  [#3044](https://github.com/anefzaoui/misterdownloadmanager/pull/3044))
- ✅ Archives: saved archive passwords, tried before the password is asked, the one that fits
  first ([#37](https://github.com/anefzaoui/misterdownloadmanager/issues/37))
- ✅ Image galleries with gallery-dl: Wikimedia Commons, Flickr, DeviantArt and many more,
  verified like yt-dlp, or your own copy ([#58](https://github.com/anefzaoui/misterdownloadmanager/issues/58))
- ✅ Torrents: seeding limits (a share ratio, or a time), off by default, and a finished torrent's
  tabs while it is shared ([#39](https://github.com/anefzaoui/misterdownloadmanager/issues/39))
- ✅ A paused or finished download no longer leaves its progress file to be written again a moment
  later ([#106](https://github.com/anefzaoui/misterdownloadmanager/issues/106)), and a download
  finishing during a save no longer fails ([#116](https://github.com/anefzaoui/misterdownloadmanager/issues/116))
- ✅ Tests and test tools stay on 127.0.0.1: no Windows Firewall questions while developing
- ✅ Debrid accounts (experimental): Real-Debrid, AllDebrid and Premiumize; file-host links downloaded through your own account (Options → Accounts)
  ([#44](https://github.com/anefzaoui/misterdownloadmanager/issues/44))
- ✅ Debrid accounts: a per-download "directly instead" choice, "through the service" in Download
  File Info, and the command line using the accounts
  ([#44](https://github.com/anefzaoui/misterdownloadmanager/issues/44))
- ✅ Debrid accounts: torrents and magnet links through the service, their files downloaded over
  HTTP, no peer connections ([#44](https://github.com/anefzaoui/misterdownloadmanager/issues/44))
- ✅ Debrid accounts (experimental): TorBox, for file-host links and torrents
  ([#391](https://github.com/anefzaoui/misterdownloadmanager/issues/391))
- ✅ Debrid accounts: Mega-Debrid, with its user name and password or an application's API key
  ([#44](https://github.com/anefzaoui/misterdownloadmanager/issues/44))
- ✅ Sign-ins in the system's keychain: Windows Credential Manager, the Secret Service keyring on
  Linux, the macOS keychain; for debrid accounts, Sites Logins and the proxy
  ([#44](https://github.com/anefzaoui/misterdownloadmanager/issues/44))
- ✅ Downloads through one network adapter (a VPN's), with a kill switch: nothing goes out
  another way when it disconnects ([#35](https://github.com/anefzaoui/misterdownloadmanager/issues/35))
- ✅ Torrents on Windows through the chosen network adapter, with the same kill switch
  ([#143](https://github.com/anefzaoui/misterdownloadmanager/issues/143))
- ✅ Video pages and image galleries through the chosen network adapter too, with the same kill
  switch ([#35](https://github.com/anefzaoui/misterdownloadmanager/issues/35))
- ✅ Downloads from a browser behind a VPN or proxy extension go through the same proxy
  ([#42](https://github.com/anefzaoui/misterdownloadmanager/issues/42))
- ✅ Hide to the notification area: a download's progress window (its own button, or Minimize)
  and the main window's Minimize, with the tray's "Downloads in progress"
  ([#63](https://github.com/anefzaoui/misterdownloadmanager/issues/63))
- ✅ Whole playlists and channels, one quality for all: also as the original sound, MP3, Opus or FLAC
  ([#69](https://github.com/anefzaoui/misterdownloadmanager/issues/69))
- ✅ Choose the DNS: Cloudflare, Google, Quad9, AdGuard, NextDNS or your own, over HTTPS, TLS or
  plain, with a Test button and no silent fallback
  ([#36](https://github.com/anefzaoui/misterdownloadmanager/issues/36))
- ✅ Less memory in the notification area: under 10 MB there, and the language list's fonts let
  go when it closes ([#72](https://github.com/anefzaoui/misterdownloadmanager/issues/72))
- ✅ Video downloads: subtitles, beside the video or inside it
  ([#68](https://github.com/anefzaoui/misterdownloadmanager/issues/68)); more audio choices:
  the original track, Opus and FLAC ([#70](https://github.com/anefzaoui/misterdownloadmanager/issues/70))
- ✅ Torrent security: stricter file-name checks, no silent overwrite, files marked as downloaded
  from the internet, network switches (incoming, UPnP, port, DHT, local peers), SOCKS5 proxy and
  IP blocklist ([#40](https://github.com/anefzaoui/misterdownloadmanager/issues/40))
- ✅ Torrents: a speed limit per torrent, remembered limits, and the global cap covering torrents
  too ([#39](https://github.com/anefzaoui/misterdownloadmanager/issues/39))
- ✅ Torrents: upload limits (all torrents, and each one), and a share ratio that survives pauses
  and restarts ([#39](https://github.com/anefzaoui/misterdownloadmanager/issues/39))
- ✅ Google Drive: public files download by their share links
  ([#34](https://github.com/anefzaoui/misterdownloadmanager/issues/34)); folders come later
- ✅ Video downloads: Stop ends yt-dlp and everything it started
  ([#61](https://github.com/anefzaoui/misterdownloadmanager/issues/61)); no error while yt-dlp
  goes on and finishes ([#79](https://github.com/anefzaoui/misterdownloadmanager/issues/79)); a
  quality the reachable YouTube servers don't serve falls back to the nearest one
  ([#94](https://github.com/anefzaoui/misterdownloadmanager/issues/94))
- ✅ A video's sound as MP3, at the quality you pick
  ([#32](https://github.com/anefzaoui/misterdownloadmanager/issues/32))
- ✅ More than 32 connections per download, if you want them
  ([#12](https://github.com/anefzaoui/misterdownloadmanager/issues/12))
- ✅ Your own yt-dlp and ffmpeg ([#51](https://github.com/anefzaoui/misterdownloadmanager/issues/51))
- ✅ View → Always dark ([#60](https://github.com/anefzaoui/misterdownloadmanager/issues/60))
- ✅ Zen, Helium and other Firefox- and Chromium-based browsers
  ([#41](https://github.com/anefzaoui/misterdownloadmanager/issues/41))
- ✅ Linux: menus open where clicked under Wayland
  ([#50](https://github.com/anefzaoui/misterdownloadmanager/issues/50)), and the window closes on
  desktops without a tray, such as MangoWC ([#59](https://github.com/anefzaoui/misterdownloadmanager/issues/59))
- ✅ Downloads that hand out one-time links no longer fail with 403
  ([#28](https://github.com/anefzaoui/misterdownloadmanager/issues/28))
- ✅ The extension's Download video menu keeps its highlight inside its edge
  ([#81](https://github.com/anefzaoui/misterdownloadmanager/issues/81))
- ✅ No crash when a window opens while MDM is minimized or in the notification area, such as a
  download or a magnet link from the browser
  ([#22](https://github.com/anefzaoui/misterdownloadmanager/issues/22),
  [#145](https://github.com/anefzaoui/misterdownloadmanager/issues/145))
- ✅ Long file names stay inside the progress window: the Save to path is shortened in the
  middle, in every language ([#62](https://github.com/anefzaoui/misterdownloadmanager/issues/62))
- ✅ Every button translated: Download complete's Open with... no longer stays in English
  ([#80](https://github.com/anefzaoui/misterdownloadmanager/issues/80))
- ✅ A smaller download ([#25](https://github.com/anefzaoui/misterdownloadmanager/issues/25)),
  AppImage updates with zsync ([#24](https://github.com/anefzaoui/misterdownloadmanager/issues/24)),
  the Bangladesh flag for Bangla ([#27](https://github.com/anefzaoui/misterdownloadmanager/issues/27))
- ✅ Download complete shows above other windows, Options from the extension comes to the front
  ([#77](https://github.com/anefzaoui/misterdownloadmanager/issues/77)), and dragging the file out
  of Download complete works in every language
  ([#78](https://github.com/anefzaoui/misterdownloadmanager/issues/78))
- ✅ The built-in categories can be renamed, given other file types and deleted, and restored
  ([#93](https://github.com/anefzaoui/misterdownloadmanager/issues/93))
- ✅ A file-type icon before every file name, in every window that names a file (the download
  list, Download File Info, Properties, Download complete, Add torrent, a torrent's files, the
  Scheduler, Batch download, Download video and its playlists), each the system's own icon for
  its type (Windows Explorer's, macOS Finder's, the Linux desktop's icon theme), sharp at every
  display scale
  ([#122](https://github.com/anefzaoui/misterdownloadmanager/issues/122)), and every
  list's rows named for screen readers ([#95](https://github.com/anefzaoui/misterdownloadmanager/issues/95)),
  inside their list, with their place in it ([#102](https://github.com/anefzaoui/misterdownloadmanager/issues/102));
  the Categories pane, the menu bar and every right-click menu too, with Shift+F10 and the Menu key
  ([#113](https://github.com/anefzaoui/misterdownloadmanager/issues/113))
- ✅ The README's, the docs' and the website's screenshots are taken on a stock Windows (GitHub's
  runner), so the file icons in them are Windows' own
- ✅ The README opens with MDM in its Luna look, the systems it runs on as logos, and its four
  numbers (faster, languages, free, torrents) as cards that read in GitHub's light and dark themes, each picture's facts also written out as text for readers and tools that read only text; the rest of the README tidied (plainer wording, alt text that says what each picture shows, consistent headings and tables), and every screenshot in the README, the docs and the help pages taken again on GitHub's runner
- ✅ The help shows what it describes: pictures of each window, numbered where a step points at
  one control, step strips for the usual flows, in light and dark, made from one shot list
  ([#228](https://github.com/anefzaoui/misterdownloadmanager/issues/228))
- ✅ Help: a page for each page of Options, with every setting on it (what it does, how it
  starts, when to change it) under a heading phrased the way people ask, and a picture of where it
  is; the help's pictures can point at a control with an arrow
- ✅ Help: Torrent settings explained one by one (stopping seeding, leaving magnet links to
  another program, peers, trackers, a watched folder), the Help menu's commands, and pictures for the
  keyboard shortcuts, debrid accounts, galleries and site rules
- ✅ Website in European Portuguese, and an [intended use](https://misterdownloadmanager.com/intended-use.html) page
- ✅ Website: the [free IDM alternative](https://misterdownloadmanager.com/idm-alternative.html) page compares
  MDM with IDM and with nine other free download managers, each checked on its own site, with
  their logos, a feature-by-feature form and an MDM-vs-IDM label with the benchmark's times to scale
- ✅ Website: the header fits its row in every language at every width (it hides the Sponsor heart,
  then tightens, then turns into the menu, only as far as a language needs)
  ([#168](https://github.com/anefzaoui/misterdownloadmanager/issues/168)), and no page scrolls
  sideways on a phone, Arabic and Persian included: long paths, links and tables wrap or scroll
  inside the page ([#169](https://github.com/anefzaoui/misterdownloadmanager/issues/169))
- ✅ Help opens the website's help pages, in the interface language when the website has it
  ([#227](https://github.com/anefzaoui/misterdownloadmanager/issues/227))
- ✅ Website: a page for every feature, old and new, with its real window, where it is in the app
  and what it can't do yet; tiles of them all on the home page; and a
  [Themes](https://misterdownloadmanager.com/themes.html) page with every built-in theme, light and
  dark, and how to make, try and share your own
  ([#260](https://github.com/anefzaoui/misterdownloadmanager/issues/260))
- ✅ Thanks to the people who make MDM possible: everyone who sent a pull request, opened an issue
  or commented on GitHub, as round photos in the home page's first view and the README, on a
  [Contributors](https://misterdownloadmanager.com/contributors.html) page with what each one did,
  at the end of each release on the News page, and in each release's notes on GitHub
- ✅ Themes ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45)): today's look stays the default. Every colour, size and spacing now
  comes from the chosen theme (the classic look pixel for pixel the same); **View → Theme** with
  Classic, Native (follows the system's accent and contrast on Windows, Linux and macOS) and High
  contrast; style themes with their own control shapes, a drawn title bar on Windows and their own
  icons: Metro, Adwaita, Breeze, Luna, Aero and Aqua; and theme files anyone can make, try and
  share, in TOML or JSON, built on any theme (`inherits`), with their own icons; Base16 and
  pywal colour schemes read as themes ([the guide](docs/themes.md))
- ✅ Linux, no longer experimental: every change is checked on Ubuntu (GNOME) as well as Windows,
  and on KDE Plasma, Cinnamon and Xfce; Wayland sessions (through XWayland, menus under their
  titles on sway too); the .deb and .rpm installed in clean Ubuntu, Debian and Fedora systems, the
  AppImage and the tar.gz; the tray, Dark Mode support and Launch on startup on all four desktops;
  the Snap Firefox, Google Chrome and Brave reaching MDM
  ([#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164)), and its release files
  named without "-experimental"
- ✅ Every screenshot taken again on Windows and Linux (smaller files, WebP), and every page of the
  docs, the README and the website brought up to date
  ([#186](https://github.com/anefzaoui/misterdownloadmanager/issues/186))

## Version 0.5.2

Bug fixes from the first days of 0.5.0, a Safari extension, and more file types.

- ✅ A link from the browser no longer ends in 403 where a site refuses the browser's
  User-Agent: MDM asks once more as itself ([#372](https://github.com/anefzaoui/misterdownloadmanager/issues/372))
- ✅ The video button no longer covers a control of the page (a preview's own button): it takes
  a free corner, and dragging it keeps it where you put it
  ([#421](https://github.com/anefzaoui/misterdownloadmanager/issues/421))
- ✅ A background task stopping as MDM closes no longer shows a crash report
  ([#422](https://github.com/anefzaoui/misterdownloadmanager/issues/422))
- ✅ A freeze that was over before its dump was taken is reported as a freeze, not a crash in the
  watchdog (part of [#420](https://github.com/anefzaoui/misterdownloadmanager/issues/420))
- ✅ File names and titles in any script show their letters: the system font for a script
  outside the interface language loads the first time it is needed, instead of boxes
  ([#405](https://github.com/anefzaoui/misterdownloadmanager/issues/405))
- ✅ yt-dlp and gallery-dl use the proxy set in Options → Proxy / Socks
  ([#363](https://github.com/anefzaoui/misterdownloadmanager/issues/363))
- ✅ The window keeps answering while reading the clipboard or removing a cancelled download's
  files from a slow disk ([#418](https://github.com/anefzaoui/misterdownloadmanager/issues/418),
  [#423](https://github.com/anefzaoui/misterdownloadmanager/issues/423))
- ✅ Fast downloads keep going on a slow disk: flushing the resume state no longer holds up
  the connections, and a connection is never replaced for the disk's wait
  ([#361](https://github.com/anefzaoui/misterdownloadmanager/issues/361))
- ✅ Freeze reports taken after the window has already answered say so, instead of blaming a deadlock
  (part of [#355](https://github.com/anefzaoui/misterdownloadmanager/issues/355))
- ✅ **Move/Rename** works on several selected downloads at once: pick a folder and they all go there
  ([#333](https://github.com/anefzaoui/misterdownloadmanager/issues/333))
- ✅ Download video shows the size of a plain file (what the server says), not "size unknown"
  (part of [#320](https://github.com/anefzaoui/misterdownloadmanager/issues/320))
- ✅ Download video on pages whose player first loads a manifest's address answering something else
  (SVT Play): the real manifest goes to MDM, not that first answer
  ([#377](https://github.com/anefzaoui/misterdownloadmanager/issues/377))
- ✅ Windows: sharp, evenly spaced text at every interface size: letters no longer run together
  or drift apart ([#323](https://github.com/anefzaoui/misterdownloadmanager/issues/323),
  [#334](https://github.com/anefzaoui/misterdownloadmanager/issues/334))
- ✅ Far more file types taken by default: AI models and datasets, 3D and CAD, design and camera
  RAW, ebooks, Office, disk images and split archives; a list never edited gains them
  ([#382](https://github.com/anefzaoui/misterdownloadmanager/issues/382))
- ✅ A save folder relative to the home folder is found where it really is
- ✅ Browser link import: tighter handling of site data
- ✅ The extension asks for a newer MDM only when a whole release separates them, not over a
  bug-fix version
- ✅ Add URL: a YouTube playlist opens the video window; Dailymotion's embedded player is looked
  up as the video's own page ([#338](https://github.com/anefzaoui/misterdownloadmanager/issues/338),
  [#359](https://github.com/anefzaoui/misterdownloadmanager/issues/359))
- ✅ macOS: video look-ups work in a copy of MDM a browser downloaded, without the Terminal command:
  yt-dlp's folder build, unpacked once and checked against its signed list
  ([#330](https://github.com/anefzaoui/misterdownloadmanager/issues/330),
  [#339](https://github.com/anefzaoui/misterdownloadmanager/issues/339))
- ✅ In English, the list's dates follow the system's 12- or 24-hour clock
  ([#392](https://github.com/anefzaoui/misterdownloadmanager/issues/392))
- ✅ Help: what to do when an antivirus or VirusTotal flags MDM, and how to check a copy is the real
  one
- ✅ The Safari extension (macOS), part of the app: a click on a link to a listed file type, the
  right-click items, the button over videos, Media on this page and the toolbar button, from one
  source with the other browsers' extension. Safari gives extensions no way to see its downloads, so
  a download a page starts by itself stays with Safari
- ✅ A torrent's peers and share ratio as columns in the download list
  ([#357](https://github.com/anefzaoui/misterdownloadmanager/issues/357))
- ✅ The browser extension's media list can name a file after its page, as an option (off as
  installed)
- ✅ Malay: the menus, toolbar and list columns checked by a native speaker
- ✅ Closing the main window follows a setting (on by default, MDM keeps running), and with no tray
  icon the window goes to the taskbar instead of vanishing
  ([#457](https://github.com/anefzaoui/misterdownloadmanager/pull/457))
- ✅ Download File Info no longer stays open but invisible, with later browser downloads waiting
  behind it ([#440](https://github.com/anefzaoui/misterdownloadmanager/issues/440))
- ✅ Arabic and other non-Latin file names arrive readable from Firefox and browsers built on it
  ([#447](https://github.com/anefzaoui/misterdownloadmanager/issues/447))
- ✅ A file renamed to avoid a clash shows and opens under its new name
  ([#442](https://github.com/anefzaoui/misterdownloadmanager/issues/442))
- ✅ RSS feeds: the rule boxes keep the keyboard while you type
  ([#353](https://github.com/anefzaoui/misterdownloadmanager/issues/353))
- ✅ Video progress no longer reads 100 % while still downloading, and a video known only by its
  address is named after its page, not a long encoded string
  ([#344](https://github.com/anefzaoui/misterdownloadmanager/issues/344),
  [#345](https://github.com/anefzaoui/misterdownloadmanager/issues/345))
- ✅ A page that starts a download by script: MDM gets the file, not the page
  ([#374](https://github.com/anefzaoui/misterdownloadmanager/issues/374))
- ✅ "Hide tab" in a download's window takes the tab off its row; **Show hidden tabs** brings it back
  ([#326](https://github.com/anefzaoui/misterdownloadmanager/issues/326))
- ✅ A download stopped in a running queue stays stopped
  ([#341](https://github.com/anefzaoui/misterdownloadmanager/issues/341))
- ✅ No crash when removing the last feed in the RSS feeds window
  ([#321](https://github.com/anefzaoui/misterdownloadmanager/issues/321))
- ✅ **Open folder** works on a torrent still downloading
  ([#354](https://github.com/anefzaoui/misterdownloadmanager/issues/354))
- ✅ Alt and F10 open the menu bar while a control has the focus
  ([#328](https://github.com/anefzaoui/misterdownloadmanager/issues/328))
- ✅ Windows: no crash when a window opens while MDM falls back from Direct3D to OpenGL
  ([#337](https://github.com/anefzaoui/misterdownloadmanager/issues/337))
- ✅ Windows: no crash when a screen goes away while MDM runs
  ([#335](https://github.com/anefzaoui/misterdownloadmanager/issues/335))
- ✅ No duplicate prompt for a finished file that is gone
  ([#342](https://github.com/anefzaoui/misterdownloadmanager/issues/342))
- ✅ Crash reports: a monitor that cannot open its socket exits, and an unreachable one is cleaned up
  instead of staying beside MDM
  ([#458](https://github.com/anefzaoui/misterdownloadmanager/pull/458))

## Version 0.5.1

- ✅ The Download video button on YouTube: the video playing now instead of the one before or a
  whole list, Shorts included
  ([#311](https://github.com/anefzaoui/misterdownloadmanager/issues/311))
- ✅ The Download video button on YouTube in Chrome, Edge, Brave, Opera and Vivaldi

## Version 0.6.0

Released on 2026-12-14: everything below is in version 0.6.0.

- ✅ Version 0.6.0 released: every program, package and the browser add-on say `0.6.0`, the
  changelog has its section, and the release workflow builds a release without code signing only
  when the maintainer chooses it, never by accident; an add-on version already sent to
  addons.mozilla.org counts as sent; macOS and Windows 7 are no longer called experimental, and
  the macOS files are named without "-experimental" (Update now finds either name)
  ([#3147](https://github.com/anefzaoui/misterdownloadmanager/issues/3147))
- ✅ 32-bit Windows 10 and 11 without a graphics driver: MDM offers to download Mesa's software
  drawing and starts again with it, as Windows 7's build does, instead of only saying it can't
  open its windows
  ([#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728))
- ✅ Uninstalling right after MDM quits removes the whole program: setup and the uninstaller now
  wait for every copy of MDM's program to end, its crash-report helper included, before they
  replace or remove its files
  ([#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728))
- ✅ Dialogs: Enter on a focused check box, radio button or tab presses OK only, as in Windows;
  Space ticks the box (it ticked the box and pressed OK, so Options closed and lost the tick)
  (in [#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728))
- ✅ Windows: MDM's own ffmpeg comes in the installer and the zips (x64, ARM64 and 32-bit) and is
  put in place at the first start, so a video's first download needs no ffmpeg download and works
  behind networks that block helper downloads; it is updated as a downloaded copy is, and an ffmpeg
  you chose is left as it is ([#2350](https://github.com/anefzaoui/misterdownloadmanager/issues/2350),
  in [#2742](https://github.com/anefzaoui/misterdownloadmanager/issues/2742))
- ✅ The README's, the docs' and the website's pictures show 0.6.0's windows (Link grabber with
  its Batch download tab and queue choice, Torrent settings, Download File Info, Options), taken
  again on a stock Windows
  ([#3147](https://github.com/anefzaoui/misterdownloadmanager/issues/3147))
- ✅ YouTube: a Look up that fails with "Requested format is not available" because yt-dlp had
  no JavaScript runtime says so, offers **Install Node.js** and looks the page up again once it
  is in; the browser's video menu shows the same note
  ([#3108](https://github.com/anefzaoui/misterdownloadmanager/issues/3108), in
  [#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ Clicking the same download again in the browser, from a site that gives every click a new
  signed address, brings its open Download File Info window to the front instead of opening
  another one with a numbered name
  ([#3107](https://github.com/anefzaoui/misterdownloadmanager/issues/3107), in
  [#3043](https://github.com/anefzaoui/misterdownloadmanager/issues/3043))
- ✅ No pause on a slow disk or a network folder as a download starts, or as an internet
  shortcut or a list of addresses is dropped on MDM: those files are read beside the window,
  which keeps drawing
- ✅ The main window follows a resolution or display-scale change: it keeps its place in the
  screen's work area as a share of it instead of its old pixels, so the windows centred on it
  open in the middle of the new screen, not in its top-left area
- ✅ A download list of thousands stays fast: only the rows on the screen are made at each frame, so
  a list of 10,000 downloads scrolls, sorts and filters without a pause
  ([#2726](https://github.com/anefzaoui/misterdownloadmanager/issues/2726))
- ✅ Mini mode: a small window of the running downloads (progress, share, speed, time left,
  Pause, Resume and Cancel) from **View → Mini mode** or the tray icon's menu, that stays open
  while the main window is hidden, opens again where it was left at its size, and stays on top
  unless its menu says otherwise; the tray icon's panel shows each download's share too
  ([#2741](https://github.com/anefzaoui/misterdownloadmanager/issues/2741))
- ✅ After an update, only the files that update set aside are removed from the program's folder: a
  `notes.old` or a `backup.old` folder kept beside MDM stays
  ([#3037](https://github.com/anefzaoui/misterdownloadmanager/issues/3037))
- ✅ A download list that can't be read no longer costs the saved sign-ins: they stay in the system's
  keychain while a copy of it put aside is there, and no copy that doesn't read is written over
  ([#3036](https://github.com/anefzaoui/misterdownloadmanager/issues/3036))
- ✅ **Options → Regional → Show download speeds in bits per second (Mbit/s)**: every speed in
  Kbit/s, Mbit/s or Gbit/s, as internet lines are sold, instead of bytes; off by default
  ([#2674](https://github.com/anefzaoui/misterdownloadmanager/issues/2674))
- ✅ **Downloads → Statistics...**: how much, how fast, from where and how reliably MDM downloaded,
  for today, the last 7 or 30 days, this year or all time, from MDM's own record of finished,
  failed and removed downloads, kept on the computer only; the phone's page comes later
  ([#2434](https://github.com/anefzaoui/misterdownloadmanager/issues/2434))
- ✅ Statistics: **Reset statistics...** empties MDM's statistics record (after a question), and
  **Options → General → Keep download statistics** turns it off: nothing is recorded while it is
  off, and turning it off asks whether to delete what is kept
  ([#2434](https://github.com/anefzaoui/misterdownloadmanager/issues/2434))
- ✅ Bilibili videos download again: its video servers send a file only in pieces of limited size and
  turned away MDM's whole-file request as a bot check; MDM now asks such a server for its file in
  pieces, on several connections, and goes on so after a pause
  ([#2996](https://github.com/anefzaoui/misterdownloadmanager/issues/2996))
- ✅ Browser integration docs: what to do when a VPN extension switches off MDM's extension in
  Chrome, Edge or Brave ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730))
- ✅ macOS: **⌘W** closes dialogs, progress windows and the tray panel, and hides the main window to the menu bar (following **Keep running when closing the window** and **Hide the Dock icon when closing the main window**, and returning focus cleanly when no other window is open)
- ✅ Prepare category folders at the installed desktop app's first start and when a category is
  added, respecting saved destinations and existing files
  ([#2739](https://github.com/anefzaoui/misterdownloadmanager/issues/2739), originally #1115)
- ✅ Right-to-left languages: an English error, an address or a name shown on its own reads in its own direction, a size or a speed in the interface's words keeps its number first, a path broken across lines keeps its order, and Download File Info's free space line shows whole ([#2734](https://github.com/anefzaoui/misterdownloadmanager/issues/2734), [#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ Download video from a page, Download a gallery and Helpers open without looking for yt-dlp,
  ffmpeg, gallery-dl and Node.js on the window's thread: one status of the helpers is kept up to
  date beside the window, and they say "Checking helpers..." for the moment it takes; the browser's
  quality menu answers at once right after MDM starts
  ([#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728))
- ✅ A video or gallery starts without waiting on its helpers' files on the window's thread, and
  the browser's quality menu gets its answer while MDM is still opening its window, instead of
  "MDM is busy" ([#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728))

- ✅ The notification-area icon's library moves to tray-icon 0.27 on every system
- ✅ Download video: a long error is shown whole (it scrolls, and copies from its right-click menu), and the window can be resized, the list taking the room, never larger than the screen allows ([#2848](https://github.com/anefzaoui/misterdownloadmanager/issues/2848))
- ✅ Download video opens at the size it was left at, and an Arabic (right-to-left) file name keeps its extension after it in the File name box and a playlist's First file line ([#2848](https://github.com/anefzaoui/misterdownloadmanager/issues/2848), [#2685](https://github.com/anefzaoui/misterdownloadmanager/issues/2685))
- ✅ MDM's own Windows calls move to windows-sys 0.101; Windows 7's build keeps its checks
- ✅ Linux: the clipboard watch sets the clipboard up once, instead of every 2 seconds (each time a warning in a GNOME Wayland session) ([#2444](https://github.com/anefzaoui/misterdownloadmanager/issues/2444))
- ✅ Linux: a normal Exit ends without the window system's clean-up, which crashed on some systems after everything was saved ([#2526](https://github.com/anefzaoui/misterdownloadmanager/issues/2526))
- ✅ A Windows Internet Shortcut (`.url`) dropped on the window or the drop target downloads the
  address it holds, as a dropped link does
  ([#2684](https://github.com/anefzaoui/misterdownloadmanager/issues/2684))
- ✅ Drag downloads from the list onto a queue in the categories pane to move them there, one or
  several, as **Move to queue** does: the queue under the pointer is highlighted with a tip saying
  how many move, a closed **Queues** opens when held over, and a running download keeps running
  ([#2692](https://github.com/anefzaoui/misterdownloadmanager/issues/2692))
- ✅ A Linux desktop's link (a `.desktop` file of the Link type) dropped on the window or the drop
  target downloads the address it holds, and a dropped shortcut that points to a file on the
  computer, a script or nothing is refused with the reason
  ([#2684](https://github.com/anefzaoui/misterdownloadmanager/issues/2684))
- ✅ Linux (X11, XWayland): a maximized window brought back from the tray is maximized again, a start keeps it maximized on GNOME and KDE Plasma too, and a restart keeps the window where it was ([#2418](https://github.com/anefzaoui/misterdownloadmanager/issues/2418))
- ✅ Tests: the aria2 RPC tests give the app a port no other connection can take before it
  listens, wait until the app says it listens instead of polling, and always end the MDM they
  started, also when a check fails
- ✅ Tests: the check that a dragged table header keeps its column widths no longer fails now and then: each test keeps its own copy of the tables' widths, so another test loading the settings can't reset them mid-drag
- ✅ Tests: the engine's memory test checks the memory held for the disk while the disk holds
  the writes, and the whole download against the larger budget a flush of its own may use, so
  a slower machine whose flush runs during the download no longer fails it
- ✅ Tests: four app tests that failed now and then on a busy computer no longer depend on its
  speed. The list of thousands of downloads and the torrent of 1,500 files already there count
  the work they bound (processor time, paths resolved) instead of timing it; the video look-up's
  two readings are put in order by the test itself, not by sleeps; and the clipboard test takes
  turns with other test runs on the same computer and stops only when it stops making progress
- ✅ Windows: the helper programs (the command line's launcher, the MCP server, the browser connection) show MDM's icon and version, not Windows' plain one ([#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728))
- ✅ Browser add-on: the Download video button over a YouTube video embedded in a page that lays
  a layer of its own over the player (a webinar room's recorded class), naming that video with
  the page as its referrer ([#1965](https://github.com/anefzaoui/misterdownloadmanager/issues/1965))
- ✅ Copies built from source: the window's file-call watch names its calls beside the window, no longer freezing it ([#2833](https://github.com/anefzaoui/misterdownloadmanager/issues/2833))
- ✅ Torrents: adding a torrent that's already in the list (finished ones too) offers the trackers its new `.torrent` or magnet link brings ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: **Add torrent → Create a folder for this torrent** is remembered: untick it once and the next torrents of several files go straight into **Save to**, keeping their own folders inside ([#2700](https://github.com/anefzaoui/misterdownloadmanager/issues/2700), [#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: share limits for each torrent (share ratio, time shared, time without sending anything) and what happens when one is reached: stop sharing, remove from the list, or remove with its files, asked once ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: Add torrent checks that its **Save to** folder can be written, and says why not, before the torrent is added ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Connections per server: a server that let two connections receive at once is never learned as allowing one (found by [@Hitsuji-mememe](https://github.com/Hitsuji-mememe) in [#2590](https://github.com/anefzaoui/misterdownloadmanager/pull/2590))
- ✅ Android: a scheduled queue starts at its start time with MDM closed, the screen off and the
  phone dozing, stops at its stop time, never twice, and its alarm is set again after a restart;
  without Alarms & reminders a notice starts it with a tap
  ([#2515](https://github.com/anefzaoui/misterdownloadmanager/issues/2515))
- ✅ Freeze reports: a window waiting while the computer reads MDM's memory back from its disk isn't reported as a freeze ([#2196](https://github.com/anefzaoui/misterdownloadmanager/issues/2196))
- ✅ No freeze report for a window that stalls as the PC goes to sleep: the time Windows says it sleeps and wakes isn't counted ([#2537](https://github.com/anefzaoui/misterdownloadmanager/issues/2537))
- ✅ A file the browser hands over under a hash name is named by the server's own name, else by
  its page's title ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730),
  [discussion #2709](https://github.com/anefzaoui/misterdownloadmanager/discussions/2709))
- ✅ Helpers: the automatic updates of yt-dlp, gallery-dl, ffmpeg and Node.js wait while the
  connection is metered (Windows 8 and later, NetworkManager on Linux), unless **Also on a
  metered connection** is ticked ([#2486](https://github.com/anefzaoui/misterdownloadmanager/issues/2486))
- ✅ Queues: a torrent that gets no data for 5 minutes keeps looking for peers without holding its queue's place, so the next download starts ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: a search over a torrent's files in **Add torrent**, **Torrent → Files...** and on
  the phone: text, patterns (`*.srt`, `Season 1/*.srt`, `*.mkv !*sample*`) and `/regular
  expressions/`; what it finds stays in its folders, with **Select these** and **Leave these
  out**; **Torrent → Files...** shows the files as a folder tree
- ✅ Torrents: a finished torrent keeps its own window (double click, or right-click → Torrent →
  Details...): its files, peers, trackers, pieces and sharing; ticking more files there takes it
  out of Complete, paused, and Resume downloads them
  ([#2800](https://github.com/anefzaoui/misterdownloadmanager/issues/2800))
- ✅ Torrents: **Save .torrent file as...** in the right-click menu's **Torrent** submenu saves the `.torrent` MDM keeps for a torrent (a magnet link's too, once its files are known) ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: **Open torrent file...** takes several `.torrent` files at once, their Add torrent windows one after the other ([#2679](https://github.com/anefzaoui/misterdownloadmanager/issues/2679)); **Torrent settings → Add the .torrent files saved in this folder**, a watched folder whose files open Add torrent or are added without asking, never moved or deleted ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: a torrent's **Trackers** tab → right-click → **Add trackers...**, **Edit tracker...** and **Remove tracker**, kept with the torrent and applied at once (on a phone: tap a tracker) ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: a torrent's **Peers** tab → right-click → **Add peers...** (by address and port, asked at once) and **Ban this peer** (every torrent lets it go and never connects to it again; the list in **Torrent settings → Banned peers...**), and the peers a magnet link names (`x.pe`) asked first ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: excluded file names (**Add torrent → Excluded names...**: `*.lnk`, `*.exe`, one a line): their files start unticked in every torrent added, and RSS rules leave them out ([#2696](https://github.com/anefzaoui/misterdownloadmanager/issues/2696), [#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: **Open torrent file...** takes several `.torrent` files at once, their Add torrent windows one after the other ([#2679](https://github.com/anefzaoui/misterdownloadmanager/issues/2679)); **Torrent settings → Add the .torrent files saved in this folder**, a watched folder whose files open Add torrent or are added without asking, never moved or deleted ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: rename a file or folder inside a torrent (**Torrent → Files...**, right-click → **Rename...** or F2, and on the phone), on the disk too, while it downloads or shares; its pieces are kept and the new names last through restarts ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: file priorities per file and folder (Maximum, High, Normal, Skip) in **Add torrent**, **Torrent → Files...** (several rows picked at once) and the phone's file list; the highest-priority files' pieces come first, kept across restarts ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: the first time a torrent starts, MDM asks itself whether other peers may connect through Windows Firewall (installed and portable alike): **Allow** adds a rule for MDM's own program only after one administrator prompt, **Not now** is remembered, Torrent settings shows the rule and can add or remove it, and uninstalling removes it ([#1663](https://github.com/anefzaoui/misterdownloadmanager/issues/1663), [#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: **Torrent settings → Leave magnet links to another program** (off by default): the browser add-on leaves magnet links to the browser and MDM stops being the system's magnet link handler, while `.torrent` files stay with MDM ([#2669](https://github.com/anefzaoui/misterdownloadmanager/issues/2669), [#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: a torrent's **Files** tab in its download window is the same folder tree as **Torrent → Files...** and **Add torrent**: pick several files with Ctrl and Shift (or Ctrl+A), Space ticks or unticks them all, and the right-click menu gives them a priority, so a torrent of hundreds of files is trimmed in a few keys ([#2677](https://github.com/anefzaoui/misterdownloadmanager/issues/2677), [#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Scheduler: the Schedule tab's check boxes, lines and time boxes in one column
- ✅ Windows: i, l and ı keep their width in the classic text at 125 %, where they ran together (Turkish showed it most) ([#2594](https://github.com/anefzaoui/misterdownloadmanager/issues/2594))
- ✅ The progress window's share downloaded in plain brackets outside English, `(%4,66)` ([#2594](https://github.com/anefzaoui/misterdownloadmanager/issues/2594))
- ✅ A CDN that keeps a copy of a file on each of its servers (each its own date, no ETag) no longer stops a download as a changed file: the other copy's bytes are compared with the download's at three places, and the download goes on with both when they are the same ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730))
- ✅ Chromium browsers: a download another extension starts under a name of its own keeps that name when MDM's add-on takes it, as it already did when the add-on left it to the browser ([#2896](https://github.com/anefzaoui/misterdownloadmanager/issues/2896), [#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730))
- ✅ A download whose server never says the size is no longer listed as complete when it was cut short: MDM asks the server once more when it ends, and fails it when the file goes on; where nothing can tell, its log says the size couldn't be checked ([#2222](https://github.com/anefzaoui/misterdownloadmanager/issues/2222))
- ✅ A failed download names its server and what happened (refused, reset, not found, unreachable, no answer in time, lost while receiving) instead of "network error"; a server that never answers fails the download after about a minute instead of over three, and the download's window says why while it tries again instead of "Connecting..." ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730))
- ✅ Mesa's software renderer (llvmpipe) downloads from MDM's own build of Mesa, made from
  pal1000's mesa-dist-win: about 15 MB on 64-bit Windows and 13 MB on 32-bit instead of 66 MB,
  built for Windows 7 and later, the same renderer
  ([#476](https://github.com/anefzaoui/misterdownloadmanager/issues/476))
- ✅ Translations: the texts of the app's sub-folders (Android's notifications) are collected and translated ([#2516](https://github.com/anefzaoui/misterdownloadmanager/issues/2516))
- ✅ No freeze report for a window that stalls as the PC goes to sleep: the time Windows says it sleeps and wakes isn't counted ([#2537](https://github.com/anefzaoui/misterdownloadmanager/issues/2537))
- ✅ Use system settings on Windows reads Windows' own proxy settings only, not `HTTP_PROXY` and the like, so a leftover variable no longer turns every download away ([#2228](https://github.com/anefzaoui/misterdownloadmanager/issues/2228))
- ✅ A download address that answers 401 without any login asked for (an iCloud Drive share's) is asked once over the other IP family, as a signed link's 403 is ([#2591](https://github.com/anefzaoui/misterdownloadmanager/issues/2591))
- ✅ macOS: switching the system to Dark Mode or back (Appearance: Auto included) changes MDM's open window, with no restart ([#2529](https://github.com/anefzaoui/misterdownloadmanager/issues/2529))
- ✅ Android browser: a link shared to MDM or opened from another app while the browser shows a page loads in its new tab instead of a blank one ([#2613](https://github.com/anefzaoui/misterdownloadmanager/issues/2613))
- ✅ Traditional Chinese: the progress window's connection number column is titled 序號 (number),
  not 否 ("no")
- ✅ The daily User-Agent test also looks each video up from a home connection's address, and a
  site's "too many requests" on GitHub's shared addresses no longer drops a User-Agent that
  passed elsewhere ([#2656](https://github.com/anefzaoui/misterdownloadmanager/issues/2656))
- ✅ The daily User-Agent test runs on Windows again: it unpacks yt-dlp with Python, since the
  Windows runners stopped shipping unzip
- ✅ Windows: MDM waiting in the notification area no longer stops answering for good when
  Explorer announces a new taskbar twice in quick succession (restarts, display or session
  changes); the tray icon and the window keep answering
  ([#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728); thanks to
  [@3ALLBUY14](https://github.com/3ALLBUY14))
- ✅ The app's own tests keep a torrent session they start on this computer (loopback, no DHT,
  local discovery or trackers), so running them no longer makes Windows Firewall ask about the
  test build
- ✅ Extracting keeps files and folders whose names are 231 to 255 characters long instead of deleting them as unsafe ([#2754](https://github.com/anefzaoui/misterdownloadmanager/pull/2754))
- ✅ Torrents: IP blocklists keep lines whose description has colons or hyphens, and `.gz` lists of several parts are read whole ([#2753](https://github.com/anefzaoui/misterdownloadmanager/pull/2753))
- ✅ Proxy auto-config: `dateRange()` reads single dates, ranges with years and wrong calls by the rules ([#2757](https://github.com/anefzaoui/misterdownloadmanager/pull/2757))
- ✅ A link the browser hands over that a site's bot check refuses goes on from where the
  browser's own download of it ended, when that is somewhere else (Moddb's mirror link, its file
  on another server), as a refused link already did
  ([#2614](https://github.com/anefzaoui/misterdownloadmanager/issues/2614), part of
  [#668](https://github.com/anefzaoui/misterdownloadmanager/issues/668))
- ✅ A file a server sends compressed (`Content-Encoding: gzip`, deflate, br or zstd, as an S3 or
  CloudFront object stored compressed) is saved as the file itself, uncompressed once it has
  arrived, with its own size; a `.tar.gz` sent so stays a `.tar.gz`, and data that doesn't
  uncompress fails the download instead of completing
  ([#2643](https://github.com/anefzaoui/misterdownloadmanager/issues/2643))
- ✅ Linux: the window no longer stops answering at start on a slow disk: the debrid accounts'
  connection is set up off the window's thread (none without an account), and the system's
  certificates are read once and kept instead of for every connection
  ([#2640](https://github.com/anefzaoui/misterdownloadmanager/issues/2640))
- ✅ WeTransfer: a transfer's link (its page, a `we.tl` short link) and the address WeTransfer's
  Download button hands the browser download the file through MDM, over several connections and
  with resume, instead of failing with 404 Not Found; an expired or deleted transfer says so
  ([#2706](https://github.com/anefzaoui/misterdownloadmanager/issues/2706))
- ✅ Command line: `/p folder` is **Download File Info**'s folder too, not only with `/n` or `/a`
  ([#2633](https://github.com/anefzaoui/misterdownloadmanager/issues/2633))
- ✅ Android: a download whose part file Android took away from MDM after a reinstall finishes
  anyway (copied to a file of MDM's own under its name) instead of failing at its very end
  ([#2638](https://github.com/anefzaoui/misterdownloadmanager/issues/2638))
- ✅ The browser add-on no longer turns every web page into a download (`download.htm`) in
  browsers on Chromium 123 to 127 (Chrome of those versions and the browsers built on them):
  the rule that makes PDFs and songs downloads is set from Chromium 128 on only
  ([#2619](https://github.com/anefzaoui/misterdownloadmanager/issues/2619))
- ✅ Browser add-on: works from Chrome and Edge 109 and Firefox ESR 115, the last versions for
  Windows 7 and 8.1, and the browsers built on them there (Supermium, r3dfox, Thorium): its
  popup's colours and the video button's look without the newer CSS those versions lack, the
  background part kept running while a download is handed over (Chrome 109 stops it after 30
  seconds otherwise), the popup's **Allow on all sites** where Firefox before 127 didn't give the
  add-on access to web sites, and a test that fails when the add-on uses a newer browser feature
  without a fallback
- ✅ The screenshots' demo ZIP is a real archive, so the list in the pictures no longer shows it
  as Damaged after the archive test ([#1661](https://github.com/anefzaoui/misterdownloadmanager/issues/1661))
- ✅ Windows 7: crash reports work there, the crash monitor and MDM meeting on 127.0.0.1 where
  Windows has no Unix domain sockets (Windows 7, 8.x, and 10 before 1803)
  ([#2649](https://github.com/anefzaoui/misterdownloadmanager/issues/2649))
- ✅ Windows 7's build: a weekly run tries Rust's newest nightly for it (both processors, the
  import check and the tests) and proposes the new pin when all pass
- ✅ Windows 7's build: Rust's nightly-2026-12-07 (was nightly-2026-11-12), checked on the 64-bit and
  32-bit Windows 7 test machines ([#2818](https://github.com/anefzaoui/misterdownloadmanager/issues/2818))
- ✅ The Windows test machines' guide says how to recover one whose guest sessions fail or hang:
  what each error means, repairing Windows 7's Guest Additions, the power button fix, and why the
  Windows 7 machine keeps 3D acceleration off (stale window contents after a resize)
- ✅ Windows 7's build: windows-link's one Windows 7 change comes from a fork,
  [anefzaoui/windows-link](https://github.com/anefzaoui/windows-link), pinned by commit, instead
  of a copy in this repository; CI checks the pinned commit is the published crate with that one
  change
- ✅ A freeze inside a Direct3D 12 graphics driver moves MDM to OpenGL from the next start, as
  a freeze inside OpenGL's driver already did
  ([#847](https://github.com/anefzaoui/misterdownloadmanager/issues/847))
- ✅ A start while other programs keep the processor saturated no longer turns Direct3D 12 (and
  then OpenGL) off for a week: the wait for the first window counts less then, and a late one is
  tried again at the next start ([#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ **View → Draw with → Software** (Windows, Linux) for a graphics driver that draws MDM's windows
  wrongly without failing, and `--software-drawing` for one start when the window can't be read;
  a software start that fails is remembered, so it never comes back again and again
  (part of [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ A video from an HLS stream of MP4 pieces is saved as a regular MP4 with its index, so
  players seek in it cleanly ([#2775](https://github.com/anefzaoui/misterdownloadmanager/issues/2775))
- ✅ Drawn without a graphics card (WARP, llvmpipe), the list redraws once a second while
  downloads run: a third of the processor a download took
  ([#2637](https://github.com/anefzaoui/misterdownloadmanager/issues/2637))
- ✅ Windows 7: the first start no longer offers the browser extension, which Windows 7's
  last browsers (Chrome 109, Firefox ESR 115) can't add yet
  ([#2733](https://github.com/anefzaoui/misterdownloadmanager/issues/2733))
- ✅ Alt+Tab to another program no longer opens MDM's Tasks menu and leaves it on screen
  ([#2658](https://github.com/anefzaoui/misterdownloadmanager/issues/2658))

- ✅ Android: a torrent's files as folders when adding it and on its Torrent files page: a check
  box per folder that takes or leaves it whole, a search, filters by kind (audio, video, pictures,
  archives, other), Select all, Select none and Invert, what is chosen in a bar at the bottom, and
  only the rows on the screen drawn, so 10,000 files scroll smoothly
  ([#2601](https://github.com/anefzaoui/misterdownloadmanager/issues/2601))
- ✅ Why MDM can't connect while the browser can: the cause found on the computer (an antivirus
  or firewall, a Windows Firewall rule, a proxy, the DNS, a VPN) and the steps for that program,
  once ([#2545](https://github.com/anefzaoui/misterdownloadmanager/issues/2545))
- ✅ Big downloads no longer frozen by anti-ransomware protection: the download list is backed up
  from the copy MDM last saved, without the read-then-replace pattern that tools such as Acronis
  Active Protection take for ransomware
  ([#2606](https://github.com/anefzaoui/misterdownloadmanager/issues/2606))
- ✅ Windows 7 without a graphics driver: Mesa's software renderer (llvmpipe) offered, installed
  and drawn with, as on Windows 10 and 11, on 64-bit and 32-bit Windows 7
  ([#2651](https://github.com/anefzaoui/misterdownloadmanager/issues/2651))
- ✅ Windows 7 with its Basic or Classic theme (no desktop composition): the windows whose title bar MDM draws
  have a one-pixel border, as on Windows 10 and 11, instead of a light 7-pixel band down three sides, and
  resize from every edge ([#2733](https://github.com/anefzaoui/misterdownloadmanager/issues/2733))
- ✅ Drawn title bars: caption buttons on whole pixels at every scale, Metro's inside the
  window's border (Metro's Close no longer a pixel higher and farther out)
  ([#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ Themes: the title bar in the theme file (`[chrome]`): buttons' sizes, places and colours per
  state, from a preset; the Windows 11 and Metro buttons' colours first, the other looks next
  (part of [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ Every theme's title bar and frame reviewed at once: one command takes every theme light and
  dark at each scale, and shows what a change did to each window's corners and caption buttons
  against the build before it (part of [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ Themes: the Windows 11 and Metro title bars composed by MDM, pixel for pixel, so Direct3D and
  OpenGL draw them the same; the other looks' title bars follow, one by one
  (part of [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ Themes: the Adwaita and Breeze title bars composed by MDM too, their round buttons' edges
  included, so every renderer draws them the same; their buttons' colours per state now in the
  theme file (`[chrome]`) (part of [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ Themes: Aero's title bar composed by MDM too, pixel for pixel (its glass, its button strip with
  rounded corners, the title's glow), and its buttons' colours in the theme file, so Direct3D and
  OpenGL draw it the same (part of [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ Themes: Luna's title bar composed by MDM too, pixel for pixel (its shaded bar, its rounded
  buttons, Windows XP's glyphs, the title's shadow), and its bar's shading, buttons' colours, frame
  and corners in the theme file, so Direct3D and OpenGL draw it the same (part of [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ Themes: Aqua's title bar composed by MDM too, pixel for pixel (its shaded bar, its round gel
  buttons, the title's light line), and its bar's shading and buttons' colours in the theme file,
  Minimize's and Maximize's own included, so Direct3D and OpenGL draw it the same (part of [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ Themes: each window's frame and corners from its theme, as far as Windows can draw them: on
  Windows 7 Basic and Classic the theme's frame (Luna's blue one, Aero's pale Basic one, never a
  black line) and its rounded corners cut out; on Windows 11 the corners rounded as the theme says
  (Metro's square) (part of [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ Themes on Linux: a theme's title bar and frame on the main window, drawn by MDM on X11 and
  Wayland (GNOME, KDE, XFCE and the others), moved, sized, snapped and maximized by the
  desktop as its own windows are, with the desktop's window menu on a right-click; rounded corners
  and a soft shadow where the desktop composites windows, the theme's square corners where it
  doesn't. The System look keeps the desktop's own title bar (part of [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ Options → General: the menu items' Edit... button as wide as its label, its caption ending before it;
  a scroll bar too short for a thumb shows its arrows only, a list row that fits counts as shown
  ([#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ **Turn off computer when done** (and Exit, Hang up), a download's or a queue's, waits until no
  download is running or finishing any more, saying how many it waits for, before its 30-second
  countdown: other downloads are no longer cut off halfway
  ([#2535](https://github.com/anefzaoui/misterdownloadmanager/issues/2535))
- ✅ Finished downloads whose file is gone dimmed in the list (never one on an unplugged drive or
  an offline share), and **Delete Missing** to take them off it, always asked first
  ([#2574](https://github.com/anefzaoui/misterdownloadmanager/issues/2574))
- ✅ Read-only addresses, paths and values can be selected and copied like normal text: a caret,
  drag and Shift+arrows, double-click for all of it, right-click Copy and Select all, Ctrl+C; a
  value cut with "..." copies whole
  ([#2566](https://github.com/anefzaoui/misterdownloadmanager/issues/2566), [discussion #2527](https://github.com/anefzaoui/misterdownloadmanager/discussions/2527))
- ✅ Phone: text fields and read-only values select like Android's own: hold or double-tap a word,
  drag the handles, Android's selection toolbar (Cut, Copy, Paste, Select all, Share, Translate
  and other apps for text) ([#2556](https://github.com/anefzaoui/misterdownloadmanager/issues/2556))

- ✅ Main window with a drawn title bar: its buttons at the window's top edge and the bar as tall
  as the dialogs', no strip of the sizing frame above it (Aero's buttons hang from the top again)
  ([#2555](https://github.com/anefzaoui/misterdownloadmanager/issues/2555))
- ✅ Main window with a drawn title bar: Windows no longer paints its sizing frame over the bar's
  top (a light strip with OpenGL; Metro's buttons looked cut off)
  ([#2624](https://github.com/anefzaoui/misterdownloadmanager/issues/2624))
- ✅ Resizable windows with a drawn title bar (Metro, Adwaita, Breeze, Luna, Aero, Aqua) on
  Windows: the dialogs and the main window drag down to their exact least size and open at the size
  asked for, no longer taller by the top sizing border (7 px at 100 %; without composition, on
  Windows 7's Basic and Windows Classic themes, 12 or 4 px wider and taller)
  ([#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728))
- ✅ A text in the interface's language is never held up while another language is unpacked
  (the window's lookups waited for it; a macOS test of a restart's start failed behind it)
- ✅ The Windows setup checks that MDM can run (`--self-check`) and offers to install a missing
  Microsoft runtime, or explains an old graphics driver
  ([#2544](https://github.com/anefzaoui/misterdownloadmanager/issues/2544))
- ✅ MDM checks what it needs at every start and offers the fix in its own window; a folder it
  can't write to (helpers, a download's, a read-only portable copy) falls back to one that works,
  remembered and said ([#2544](https://github.com/anefzaoui/misterdownloadmanager/issues/2544))
- ✅ Windows: MDM's own motion follows Windows' "Animation effects" setting, without a restart
  ([#2188](https://github.com/anefzaoui/misterdownloadmanager/issues/2188))
- ✅ Tests never open the browser or another program on the computer they run on: the expired-link
  tests had opened their test server's page in the browser of whoever was using it
- ✅ README: a first look at the Android app, coming soon to Google Play
- ✅ Android: a launch that says where it stopped, instead of a blue window: the start reports the
  stage it reached (native library, engine, interface, first frame), the screen waits 20 seconds
  at most, and a start that fails shows the stage, the last log lines and **Try again**, **Copy
  details** and **Share log**
- ✅ Settings: **Options → Export / Import...** saves them in a file or copies them as text to paste
  on another computer or phone, and reads either back, showing every change before it is made; no
  passwords, download list or window places in it
  ([#1891](https://github.com/anefzaoui/misterdownloadmanager/issues/1891))
- ✅ Import settings: choose what comes in, a check box on every change (all ticked, the settings
  that run a program unticked), on each group's heading and on each entry of a list (one site rule
  from a file, not the rest); **Apply** makes only those ticked and says how many; on the phone too
  ([#2600](https://github.com/anefzaoui/misterdownloadmanager/issues/2600))
- ✅ Tests: the browser popup's icon test waits for the system's answer instead of a 5-second clock

- ✅ Android browser: a site's own "open in the app" page that can't open the app by itself takes
  you back to the page you were on
  ([#2621](https://github.com/anefzaoui/misterdownloadmanager/issues/2621))

- ✅ Android browser: TikTok's site no longer leaves you on its "open in the app" page; pages can't
  move the tab to an app's link service by themselves, and app links fall back to their web page
  ([#2608](https://github.com/anefzaoui/misterdownloadmanager/issues/2608))

- ✅ Android: TikTok videos download from a page open in MDM's own browser; yt-dlp reads pages
  as a computer, not as the phone's browser
  ([#2557](https://github.com/anefzaoui/misterdownloadmanager/issues/2557))

- ✅ Video look-ups try today's Chrome and Firefox when a site refuses one browser, remember what
  works for each site, and keep the list current from a daily-rebuilt file in this repository
  that holds only browsers proven on real TikTok, YouTube and Instagram videos with every yt-dlp
  MDM runs (Windows, macOS, Linux, Android)
  ([#2559](https://github.com/anefzaoui/misterdownloadmanager/issues/2559))

- ✅ A server that allows one connection keeps it when the file takes a moment to get ready; the
  Android emulator test waits for a video's finished file, bounds every step and lets the app's
  screen stop before clearing the app ([#2547](https://github.com/anefzaoui/misterdownloadmanager/issues/2547))

- ✅ The Android emulator test finishes its long download before it starts the queue: the lab
  server counts a client's connections across files, so the queue's downloads made the long one
  fail now and then, and its leftover part file showed up in a later check

- ✅ Android: one outlined text box everywhere, its name on its top edge, errors under it
  ([#2466](https://github.com/anefzaoui/misterdownloadmanager/issues/2466))

- ✅ Android: a real medium weight for titles and buttons, a larger transfer rate, short times and
  speeds ("1 h 6 min", "385 KB/s") everywhere
  ([#2466](https://github.com/anefzaoui/misterdownloadmanager/issues/2466))

- ✅ Android: green only on buttons that start a download; other main buttons blue, Pause all /
  Resume all tonal, the list's own buttons grey
  ([#2466](https://github.com/anefzaoui/misterdownloadmanager/issues/2466))

- ✅ Android: MDM's own colour palette (MDM's blue, blue-tinted greys in light, the navy in dark),
  fixed whatever the desktop's theme, every text at 4.5:1 or more
  ([#2466](https://github.com/anefzaoui/misterdownloadmanager/issues/2466))

- ✅ Website: the feature pages, the questions and answers and the text for AI assistants say what version 0.6.0
  brings, with seven new feature pages
- ✅ Website: ready for search engines at the 0.6.0 launch: the banner says "Version 0.6 is here" on
  release day, each help page lists its sections at its top, the sitemaps give each page the day it
  last changed, the structured data lists every system MDM runs on and marks the tutorials' steps,
  every build checks each page in every language before the site is published, and the site says
  plainly that MDM runs on macOS ([#3154](https://github.com/anefzaoui/misterdownloadmanager/issues/3154))
- ✅ Website: the home page shows what MDM does for you in seven blocks, each with a short silent
  clip or a picture of MDM doing it (a still picture when the visitor asks for less motion); a
  searchable "What's new in 0.6" page grouped the same way; MDM's own windows on the feature pages,
  in light and dark
- ✅ Website: the clips' windows have their Windows 11 look (rounded corners, border, shadow), are
  recorded at their real size so the title bar is in proportion, and the download window's block
  comes first on the home page
- ✅ Builds between releases say `0.6.0-pre.1` (About, the title, crash reports, the
  Linux packages as `0.6.0~pre.1`, the add-on), from one version source; a pre-release is never
  released ([#2471](https://github.com/anefzaoui/misterdownloadmanager/issues/2471))
- ✅ Android browser: its bars follow MDM's Look ([#2478](https://github.com/anefzaoui/misterdownloadmanager/issues/2478))
- ✅ Android: dates as the phone's region writes them, one notification for downloads completed
  together, a sharp Welcome logo, the Language page without empty boxes ([#2481](https://github.com/anefzaoui/misterdownloadmanager/issues/2481))
- ✅ Android: the empty list during Undo, waiting and failed counts, sizes on a download's page, a
  long refusal in Add a link, an opened .torrent's name, New queue over its tab ([#2481](https://github.com/anefzaoui/misterdownloadmanager/issues/2481))
- ✅ Android browser: Video found offers the stream an HLS or DASH page plays ([#2479](https://github.com/anefzaoui/misterdownloadmanager/issues/2479))
- ✅ Android: a finished torrent's page shows its size, files, folder, ratio and sharing, with Stop
  sharing / Start sharing ([#2477](https://github.com/anefzaoui/misterdownloadmanager/issues/2477))
- ✅ Android: a queue's start time asks for Alarms & reminders, and says what happens without it
  ([#2476](https://github.com/anefzaoui/misterdownloadmanager/issues/2476))
- ✅ Android: Delete with files removes a finished torrent's files (Android 11 and later)
  ([#2475](https://github.com/anefzaoui/misterdownloadmanager/issues/2475))
- ✅ Android: Add a link's Rename asks for the file's name, in its folder, and leaves the category's
  folder as it is ([#2474](https://github.com/anefzaoui/misterdownloadmanager/issues/2474))
- ✅ Android: every change to the phone's screens is looked at with Android's font size at 1.3
  and at its largest, 2.0, in light and dark, as well as on a tablet in light and dark
  ([#2466](https://github.com/anefzaoui/misterdownloadmanager/issues/2466))

- ✅ Android: TalkBack and other screen readers read the app's screens, every button, row, tab
  and switch by its name and state
  ([#2492](https://github.com/anefzaoui/misterdownloadmanager/issues/2492))

- ✅ Android: Download video's Quality opens its list again after it was shut once (and any page's
  sheet over its page) ([#2454](https://github.com/anefzaoui/misterdownloadmanager/issues/2454))
- ✅ Android: the browser's icons drawn smooth everywhere, the reload arrow whole, and a link's
  outline in Add a link before a link is in ([#2458](https://github.com/anefzaoui/misterdownloadmanager/issues/2458), [#2464](https://github.com/anefzaoui/misterdownloadmanager/issues/2464))
- ✅ Android browser: the lock opens the connection's and the certificate's details (its fingerprint,
  the protocol, the whole chain); Google is the search engine and start page to begin with; the
  shield keeps its distance from the address ([#2460](https://github.com/anefzaoui/misterdownloadmanager/issues/2460), [#2457](https://github.com/anefzaoui/misterdownloadmanager/issues/2457),
  [#2459](https://github.com/anefzaoui/misterdownloadmanager/issues/2459))
- ✅ Android: forward pushes from the right (from the left right to left), Back reverses the push (the
  system gesture too), and the bottom bar's sections switch with a fade instead of a push
  ([#2455](https://github.com/anefzaoui/misterdownloadmanager/issues/2455), [#2456](https://github.com/anefzaoui/misterdownloadmanager/issues/2456))
- ✅ **Refresh download address** waits for the new link instead of opening Properties: it opens
  the page the download was started from, tells you to click the download again, takes the link
  the browser's add-on or the clipboard brings (plain, `thunder://`, `flashget://` or
  `qqdl://`), checks it is the same file before using it (its size, and `ETag`, `Last-Modified`
  or a digest when the server gives one, never an HTML page), replaces the old address, and goes
  on
  ([#1744](https://github.com/anefzaoui/misterdownloadmanager/issues/1744))
- ✅ Moving downloads to another folder (**Move/Rename** on a selection, File Properties'
  **Move**) and **Browse** no longer read or create the folder on the window's thread: names are
  picked beside the window in the order asked, finished files move one after the other on a
  thread of their own (a copy under a temporary name, nothing replaced that came meanwhile), and
  **Browse** makes a missing folder on the thread that opens it (thanks to
  [@aoright](https://github.com/aoright); follows
  [#743](https://github.com/anefzaoui/misterdownloadmanager/issues/743),
  [#1170](https://github.com/anefzaoui/misterdownloadmanager/issues/1170))
- ✅ A site whose bot check refused a download rests, not just that file: no other download of
  that site starts, and none is retried, for 2 minutes, then 5, 15 and 30 after each refusal in a
  row; a queue no longer runs through a site's files as fast as they are refused
  ([#2024](https://github.com/anefzaoui/misterdownloadmanager/issues/2024))
- ✅ MediaFire: a file is looked up through MediaFire's public API (its name and size) instead of
  its page, which the site's bot check watches; a file the API doesn't know shows as not found,
  and a MediaFire link's row is named after its file, not `file`
  ([#2029](https://github.com/anefzaoui/misterdownloadmanager/issues/2029); thanks to
  [@aKazm1](https://github.com/aKazm1))
- ✅ **External subtitles captured from web players**: the browser add-on captures `<track>` elements and subtitle network requests beside the video (skipping sprite/thumbnail tracks), offers them under **Subtitles** in the **Download video** button's menu and in **Download video**, converts them to `.srt`, and embeds the chosen track with ffmpeg when **Embed** is on
  ([#2284](https://github.com/anefzaoui/misterdownloadmanager/issues/2284))
- ✅ **Many connections ask only for what they need**: each starts with its own equal share (also
  on a resume with more connections), the last seconds send no tiny extra requests, and a
  connection that goes quiet no longer holds the end of a download (one waiting for a busy disk
  is not taken for quiet) ([#2334](https://github.com/anefzaoui/misterdownloadmanager/issues/2334))
- ✅ macOS: choose a running download in the menu bar to open its progress window. The menu
  shows the file name and percentage when available, above the existing tray commands. The Dock icon
  stays visible by default and can be hidden when closing the main window while completion dialogs can still appear. Optional
  launch at login starts in the menu bar with the main window hidden
  ([#1732](https://github.com/anefzaoui/misterdownloadmanager/issues/1732)).
- ✅ Link grabber's window can be resized and maximized: the list takes the room it gains, and it
  opens at the size it was left at; Ctrl-click, Shift-click (and Shift with the arrows) and Ctrl+A highlight
  several rows, which Space or the right-click menu's **Check** / **Uncheck** tick or untick
  together ([#973](https://github.com/anefzaoui/misterdownloadmanager/discussions/973),
  [#972](https://github.com/anefzaoui/misterdownloadmanager/discussions/972))
- ✅ A finished file deleted with its download goes to the Recycle Bin (the Trash on macOS and
  Linux), and the delete question says which go for good, on a drive with no bin or a Recycle Bin
  turned off or too small for the file, and why; a file the bin turns down stays where it is and is
  reported, archives after extracting too; **Options → General → Delete files for good** (off by
  default) skips the bin
  ([#2661](https://github.com/anefzaoui/misterdownloadmanager/issues/2661), in [#2739](https://github.com/anefzaoui/misterdownloadmanager/issues/2739))
- ✅ macOS before 14: the **Add MDM to your browser** window no longer offers Safari, whose
  extension needs macOS 14 or later; the other browsers' rows stay
  ([discussion #2948](https://github.com/anefzaoui/misterdownloadmanager/discussions/2948), in [#2735](https://github.com/anefzaoui/misterdownloadmanager/issues/2735))
- ✅ The download progress window opens with its details shown or hidden as Show / Hide details
  last left them ([discussion #2759](https://github.com/anefzaoui/misterdownloadmanager/discussions/2759), in [#2739](https://github.com/anefzaoui/misterdownloadmanager/issues/2739))
- ✅ macOS: yt-dlp, gallery-dl and the other helpers installed with `pip install --user`, in
  `~/Library/Python/<version>/bin`, are found without picking them by hand
  ([discussion #2951](https://github.com/anefzaoui/misterdownloadmanager/discussions/2951), in [#2735](https://github.com/anefzaoui/misterdownloadmanager/issues/2735))
- ✅ **Options → Sites Logins → Cookies for video sites → From a file**: yt-dlp signs in with a
  `cookies.txt` (or a JSON export) you saved from your browser, each video's site given only its
  own cookies; MDM only reads the file, again for each look-up, and the copy yt-dlp gets is
  deleted when it ends ([#2691](https://github.com/anefzaoui/misterdownloadmanager/issues/2691),
  in [#2737](https://github.com/anefzaoui/misterdownloadmanager/issues/2737))
- ✅ **Subtitles only** in Download video: a video's subtitles saved as files (the uploader's own
  or the site's automatic captions), without the video
  ([#2542](https://github.com/anefzaoui/misterdownloadmanager/issues/2542), from
  [discussion #2521](https://github.com/anefzaoui/misterdownloadmanager/discussions/2521), in
  [#2737](https://github.com/anefzaoui/misterdownloadmanager/issues/2737))
- ✅ MDM's own ffmpeg on Linux (x64, ARM64, any distribution) and macOS 11 and later (Intel and
  Apple silicon), installed and kept up to date as on Windows, checked against MDM's signed list
  of builds; a system's ffmpeg is still used as it is, and a Flatpak keeps its runtime's (from
  [discussion #2951](https://github.com/anefzaoui/misterdownloadmanager/discussions/2951), in
  [#2737](https://github.com/anefzaoui/misterdownloadmanager/issues/2737))
- ✅ A playlist's file names from a template: **File names** in the playlist window takes the
  video's number in the list (with leading zeros, so the files sort in order), its title, channel,
  upload date and id, with any text between them, and shows the first file's name under it; the
  last template is remembered, and the title alone stays the default
  ([#2653](https://github.com/anefzaoui/misterdownloadmanager/issues/2653), in
  [#2737](https://github.com/anefzaoui/misterdownloadmanager/issues/2737))
- ✅ MP4 or MKV in Download video: the box after File name (a playlist's Quality) saves a video
  as an MKV, every stream copied as it comes (each sound and subtitle track, any codec), never
  encoded again; the last choice is kept for the next video, a playlist and the browser's video
  button, and the command line has `--container mkv`
  ([#2667](https://github.com/anefzaoui/misterdownloadmanager/issues/2667), in
  [#2737](https://github.com/anefzaoui/misterdownloadmanager/issues/2737))
- ✅ A Subtitles row in the playlist window, as a single video has: the language chosen last time,
  the interface's and English (the uploader's or automatic), or all the uploader's, saved beside
  every video or put into it, also as `playlist-get --subs`
  ([#2670](https://github.com/anefzaoui/misterdownloadmanager/issues/2670), in
  [#2737](https://github.com/anefzaoui/misterdownloadmanager/issues/2737))
- ✅ **Options → Downloads → Exit MDM when all downloads finish**: MDM exits once nothing is left
  to download (torrents only sharing don't count) ([#2487](https://github.com/anefzaoui/misterdownloadmanager/issues/2487), from
  [discussion #1687](https://github.com/anefzaoui/misterdownloadmanager/discussions/1687)); it
  counts down 10 seconds first, with Exit now and Cancel, as Turn off does
  ([#2487](https://github.com/anefzaoui/misterdownloadmanager/issues/2487))
- ✅ **Options → Connection → Retries when a download fails**: a download that fails because of
  the network, a busy server or a timeout starts again by itself a few times, a short wait
  apart, from where it stopped, and keeps its place in its queue; a missing file, a refused
  password or a full disk never ([#2694](https://github.com/anefzaoui/misterdownloadmanager/issues/2694), in
  [#2739](https://github.com/anefzaoui/misterdownloadmanager/issues/2739))
- ✅ An expired link is renewed from the page the download was started from, for any site that
  lists the file's link there: the same file (its size checked) takes over with no window
  (in [#2739](https://github.com/anefzaoui/misterdownloadmanager/issues/2739))
- ✅ **Refresh download address** for video downloads: MDM reads the page the video was picked on
  for its stream's new address by itself; else picking the same video again there, in the same
  quality, or pasting its page's link, gives the waiting download its new address, and it goes on
  from what it has instead of starting over in a new row
- ✅ The Scheduler's window can be resized and maximized: the queues' list and the queue's files
  take the room it gains, and it opens at the size it was left at
- ✅ Download File Info can be made wider and taller (its address, folder, file name and description
  boxes widen with it, its buttons stay at its bottom, and the next one opens at the size it was left
  at, for each display scale), the folder and the file name are two boxes, and both show the whole
  path on hover
  ([#2488](https://github.com/anefzaoui/misterdownloadmanager/issues/2488), from [discussion #2355](https://github.com/anefzaoui/misterdownloadmanager/discussions/2355))
- ✅ Silence automatic 7-Zip reminders across restarts while keeping the explanation for manual extraction
  ([#2152](https://github.com/anefzaoui/misterdownloadmanager/issues/2152))
- ✅ Archives: a chosen 7-Zip is judged by its answer, not by how fast it answers on a busy
  computer; a program with a window is recognised without being shown
- ✅ Android: Chinese, Japanese and Korean each drawn with the face the phone names for them
  ([#2308](https://github.com/anefzaoui/misterdownloadmanager/issues/2308))
- ✅ Chinese (Simplified): Windows punctuation, one word per feature and about 90 sentences
  reworded ([#2052](https://github.com/anefzaoui/misterdownloadmanager/pull/2052))
- ✅ **Preview while downloading**: right-click an unfinished video or sound file → **Preview**
  plays it in its player while it downloads, in order from the start; a torrent's opens its
  largest chosen video or sound file. What Preview makes to open it is removed once it is over
  ([#2369](https://github.com/anefzaoui/misterdownloadmanager/issues/2369), asked in [#1378](https://github.com/anefzaoui/misterdownloadmanager/discussions/1378))
- ✅ Windows 10 1507 (build 10240): MDM starts; the display-scaling functions of 1607 and
  later are looked up as it starts instead of linked
  ([#2277](https://github.com/anefzaoui/misterdownloadmanager/issues/2277))
- ✅ Android: Chinese, Japanese and Korean each drawn with the face the phone names for them
  ([#2308](https://github.com/anefzaoui/misterdownloadmanager/issues/2308))
- ✅ Open the torrent file list while the saved file and progress map load in the background
  ([#2198](https://github.com/anefzaoui/misterdownloadmanager/issues/2198)).
- ✅ **A slim ffmpeg of MDM's own** on Windows (x64, ARM64 and now 32-bit): only what MDM uses,
  about 7 MB to download instead of 77, every video feature tested against it on each processor
  ([discussion #2316](https://github.com/anefzaoui/misterdownloadmanager/discussions/2316))
- ✅ A video look-up that can't read the cookies of the browser chosen in **Options → Sites
  Logins** is tried once without them, so a public video still lists its qualities (part of
  [#2254](https://github.com/anefzaoui/misterdownloadmanager/issues/2254))
- ✅ **macOS: respect the system region** for date order, clock format and the first day of the week
  ([#2154](https://github.com/anefzaoui/misterdownloadmanager/issues/2154))
- ✅ **aria2's RPC**: AriaNg, browser add-ons made for aria2, NAS tools and scripts send their
  downloads to MDM over aria2's JSON-RPC (HTTP and WebSocket, with its notifications), off by
  default, with a secret, this computer only unless the local network is allowed
  (**Options → Remote → aria2 RPC...**, `MDM_ARIA2=on` on a server)
  ([#2171](https://github.com/anefzaoui/misterdownloadmanager/issues/2171))
- ✅ **Send to device**: right-click a download → **Send to ▸** a paired phone or computer (and
  **Send to** in Download File Info and Download video); devices on the network found with
  DNS-SD, paired with the code they show; an unfinished download goes as its address with its
  cookies, a finished one as its file (resumable, checked by its SHA-256); the Google Play
  edition never takes a YouTube address, it gets the file
  ([#2141](https://github.com/anefzaoui/misterdownloadmanager/issues/2141)). The phone's side
  comes with the Android app
- ✅ A **Download duration** column in the main download list showing active download time (`MM:SS`
  or `HH:MM:SS`, excluding pauses, app downtime and torrent seeding), hidden by default and
  sortable by clicking its header (unmeasured items always at the bottom)
  ([#2116](https://github.com/anefzaoui/misterdownloadmanager/issues/2116), from
  [discussion #2082](https://github.com/anefzaoui/misterdownloadmanager/discussions/2082))
- ✅ An **Average speed** column beside it: what came in over that active time, hidden by
  default and sortable the same way ([#2433](https://github.com/anefzaoui/misterdownloadmanager/issues/2433), from [discussion #2428](https://github.com/anefzaoui/misterdownloadmanager/discussions/2428))
- ✅ **Time taken and average speed** of every finished download in **Download complete** and
  **Properties** (the phone's too): only the time it was downloading counts (pauses, queues,
  waits to retry and the time MDM was closed don't), kept with the download over restarts, and
  added up in **Statistics**; a download begun before the time was kept shows none rather than a
  wrong one ([#2433](https://github.com/anefzaoui/misterdownloadmanager/issues/2433))
- ✅ Headless / Docker server: configure custom download categories via `MDM_CATEGORIES` or
  `--categories` (comma-separated names, optional file extensions and folders)
- ✅ Magnet links clicked in the browser reach MDM's **Add torrent** window while Torrent settings take torrents, even without OS protocol association; right-click **Download with Mister Download Manager** sends a magnet link regardless of that setting ([#2025](https://github.com/anefzaoui/misterdownloadmanager/issues/2025))
- ✅ **Tasks → Torrent settings... → Own trackers...** opens a window for your own trackers (one address a line, `http`,
  `https`, or `udp`), added after a new public torrent's own trackers (never to private torrents,
  and local-network trackers are refused). Existing torrents keep their trackers, it works beside
  the public tracker list without duplicates, and `misterdownloadmanager-cli torrent-get` follows it
  ([#1959](https://github.com/anefzaoui/misterdownloadmanager/issues/1959), from
  [#1507](https://github.com/anefzaoui/misterdownloadmanager/discussions/1507))
- ✅ Torrents: ticking another file on a finished torrent no longer re-checks every piece already on
  disk: MDM keeps the piece map when a finished torrent leaves the session (when sharing is off or
  a seeding limit is reached) and removes it on delete, Recheck, or file replacement
  ([#2079](https://github.com/anefzaoui/misterdownloadmanager/issues/2079))
- ✅ Torrents share after they finish, with guard rails: asked once in plain words (Yes / No) the
  first time a torrent finishes, stopping at a share ratio of 1.00, using at most half of the
  measured upload speed, and paused on metered connections (mobile data, hotspots; Wi-Fi only on
  Android); each one changeable in Torrent settings
  ([discussion #2577](https://github.com/anefzaoui/misterdownloadmanager/discussions/2577))
- ✅ The browser add-on's Download video button over TikTok's videos in Chromium browsers (a player
  that paints its picture on a canvas over a transparent video), checked logged out on a video's own
  page and its feed at Facebook, X, LinkedIn, Reddit, TikTok and Dailymotion
- ✅ Torrents: names a disk can't hold as they are (a `/` or `\` inside a name, control characters,
  Windows' reserved characters and device names) are downloaded under plain names instead of
  refusing the torrent ([#2077](https://github.com/anefzaoui/misterdownloadmanager/issues/2077))
- ✅ Torrents: with files unticked, the list counts the ticked files only (downloaded and size),
  as Properties does ([#2080](https://github.com/anefzaoui/misterdownloadmanager/issues/2080))
- ✅ Torrents: a torrent of many files stays within its budget of open files when a file is
  opened again and at a pause (a follow-up to #2060)
- ✅ The browser add-on's Download video button checked on about 30 video sites and player types in
  Chrome and Firefox, and shown where it was missing: YouTube embedded in other sites before it plays,
  a player in a lightbox (a modal dialog or a popover), a player with a closed shadow root, one written
  into a frame of the page's own, a page that keeps the pointer's moves, and an Instagram reel on its
  own page (muted and looping at first); a pre-roll ad's player no longer gets the button
- ✅ Downloads that redirect through other sites keep the cookies each site needs: the browser
  add-on hands over the cookies of every address the download went through (partitioned ones
  included), MDM keeps those a server sets along the way, and each site gets only its own
  ([#1540](https://github.com/anefzaoui/misterdownloadmanager/issues/1540); thanks to
  [@solovyov-jenya2004](https://github.com/solovyov-jenya2004))
- ✅ Large videos with chapters: after the streams are in, the MP4's index is moved to the front
  of the file by the last of yt-dlp's passes only, not by each one (a full rewrite of the file
  each time); the finished file is the same, byte for byte, and a 3 GB video with chapters writes
  about a quarter less after its download (a third less with its subtitles in the file)
  ([#2098](https://github.com/anefzaoui/misterdownloadmanager/issues/2098))
- ✅ Download video: choose the language of a video's sound when it comes in several (YouTube's
  dubbed tracks), the original first and marked; every quality, Audio only and MP3, Opus and
  FLAC take that language's sound, and the button over a video says each line's language.
  Options → Regional chooses one for every video and playlist, the original when a video lacks
  it ([#1961](https://github.com/anefzaoui/misterdownloadmanager/issues/1961); thanks to
  [@toji2002](https://github.com/toji2002), [@Hanif-afzal](https://github.com/Hanif-afzal) and
  [@twistedwolfyt00](https://github.com/twistedwolfyt00))
- ✅ Audio only downloads: the video's thumbnail as the cover of an MP3, M4A, Opus or FLAC file,
  put in by ffmpeg without encoding the sound again; a box in Download video, kept as you leave
  it ([#1962](https://github.com/anefzaoui/misterdownloadmanager/issues/1962); thanks to
  [@twistedwolfyt00](https://github.com/twistedwolfyt00))
- ✅ MDM's window toolkit (egui) on the same copy as the Craft suite's libraries (storytold's
  `next`), MDM's own fixes rebased on it: every window, menus included, connected to screen
  readers before it first shows, and accessibility stays on while any window is read
- ✅ The shared Craft libraries for saving files and for translations brought up to date: the
  temporary files a save cut short by a crash leaves in the data folder are removed at the next
  start, and a file saved over keeps more of the original (its attributes, its group)
- ✅ The shared Craft libraries for saving files and for translations brought up to date: the
  temporary files a save cut short by a crash leaves in the data folder are removed at the next
  start, and a file saved over keeps more of the original (its attributes, its group)
- ✅ Google Drive shared folders: a folder's link in Add URL, Link grabber or the browser's
  right-click command opens its files and its subfolders' in Link grabber, ticked, named and
  sized as Drive lists them, downloaded into the same folders on disk; Docs, Sheets and Slides
  as Office files; a folder shared with your account only, with the browser's sign-in; Drive's
  refusals said per file as for single files, and a folder of more than 50 items said as listed
  in part ([#2032](https://github.com/anefzaoui/misterdownloadmanager/issues/2032))
- ✅ **No proxy/socks** chosen in Options → Proxy / Socks keeps yt-dlp and gallery-dl direct too, off Windows'
  proxy and the proxy variables; the untouched default still follows them, and so does a list saved before
  ([#1616](https://github.com/anefzaoui/misterdownloadmanager/issues/1616))
- ✅ The window no longer freezes while an antivirus scans a file MDM opens
  ([#1292](https://github.com/anefzaoui/misterdownloadmanager/issues/1292); thanks to
  [@seifmoustafa](https://github.com/seifmoustafa) and
  [@fernandopeguero](https://github.com/fernandopeguero)): fonts, archive tests, Options' look
  for 7-Zip, theme files and sounds are read beside the window, and test builds log any file
  the window's thread opens
- ✅ The command line's `torrent-info` and `torrent-get` hold their torrent session to the network
  adapter chosen in Options → Connection, and don't start while it isn't connected
  ([#2050](https://github.com/anefzaoui/misterdownloadmanager/issues/2050); thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ macOS: a download from the browser brings up its Download File Info window alone, not the
  main window with it
- ✅ macOS: a dialog MDM brought up over another app hands the keyboard back to that app when it
  closes, instead of MDM’s main window coming up in its place
- ✅ The video button follows the pointer smoothly while dragged and stays where it is dropped
  (it snapped back to its corner or middle from up to 100 px away on a wide player)
- ✅ The browser add-on's video button has a grip, six dots at its start that are always there
  and the only part that moves it; its logo and words only download (a click, a tap or Enter),
  and the grip holds still as the button's quality arrives
  ([#2635](https://github.com/anefzaoui/misterdownloadmanager/pull/2635); thanks to
  [@Loukious](https://github.com/Loukious)!)
- ✅ Every pull request and every change to main is scanned for signs of a tampered commit: code
  hidden at the end of long lines, scripts that run on install or when a folder opens, files that
  aren't what their name says and known indicators; main's whole history once a week
  (`tools/security/scan_suspicious.py`)
- ✅ macOS: browser integration recognizes Cra and registers the native messaging host in its
  Chromium profile without relying on a manifest imported from another browser
  ([#2090](https://github.com/anefzaoui/misterdownloadmanager/pull/2090))
- ✅ More file types in the built-in categories: apps and installers (APK, IPA, AppImage, DEB,
  RPM, Flatpak, Snap, MSIX, DMG, PKG…) in Programs, disc and disk images (ISO, IMG, VHD, VMDK…)
  and more archives in Compressed, e-books, OpenDocument files and spreadsheets in Documents,
  OPUS, FLAC, M4B and AIFF in Music, M2TS and MTS in Video; a list you edited stays yours
  ([#1725](https://github.com/anefzaoui/misterdownloadmanager/issues/1725); thanks to
  [@twistedwolfyt00](https://github.com/twistedwolfyt00))
- ✅ Website: live counters under the home page's contributors, the downloads from GitHub (every
  file of every release) and the browser add-on's users (the Chrome Web Store and Firefox Add-ons), on
  split-flap tiles that flip up from zero when the page opens; read at most every 15 minutes, the
  build's figures when they can't be; the site's download figure is now GitHub's real count of every
  file of every release, read at every build
- ✅ Windows without a graphics card's driver (Windows Server, a virtual machine, Remote Desktop):
  MDM offers once to download Mesa's software renderer (llvmpipe), with its size, and from
  **View → Draw with**; nothing downloads without a click. Checked against MDM's signed list, it
  draws from the next start before Windows' own software renderer (WARP), which keeps the
  processor far busier; one that can't draw there is remembered, and WARP draws again
  ([#476](https://github.com/anefzaoui/misterdownloadmanager/issues/476))
- ✅ Browser integration on Windows reads the registry as the browsers do, its 32-bit part first: an older entry
  there that leads nowhere no longer hides MDM's from Edge, Test browser integration says when one is in the way,
  and MDM's start and its setup for everyone fix it
  ([#1688](https://github.com/anefzaoui/misterdownloadmanager/issues/1688); thanks to
  [@Priest6969](https://github.com/Priest6969))
- ✅ A checksum the server announces that doesn't match no longer fails the download: the file is
  kept, with a warning in the list, its log, Properties and Download complete; a checksum you
  enter, or one the site publishes, still must match. A `Content-MD5` beside a body the server
  says it transformed (PikPak's storage, a compressed answer) isn't checked
  ([#2064](https://github.com/anefzaoui/misterdownloadmanager/issues/2064); thanks to
  [@asasass](https://github.com/asasass))
- ✅ Website FAQ: why installing yt-dlp or another helper times out where GitHub can't be reached, and what to do
  (a proxy in Options → Proxy / Socks, or Helpers → Use another program)
  ([#1926](https://github.com/anefzaoui/misterdownloadmanager/issues/1926); thanks to
  [@HandSome507](https://github.com/HandSome507))
- ✅ Site rules give a site a proxy: **No proxy** (straight to the site) or one of its own
  (`host:port`, `socks5://…`) with its login, kept with MDM's other passwords; a download's own
  proxy first, then the first rule that names the site and sets one, then Options. Video and
  gallery look-ups for that site go through it too, and the network adapter still holds every
  connection ([#1960](https://github.com/anefzaoui/misterdownloadmanager/issues/1960), from
  [#1619](https://github.com/anefzaoui/misterdownloadmanager/discussions/1619); thanks to
  [@MoeHero](https://github.com/MoeHero))
- ✅ A download's progress window can start minimized: **Options → Downloads → Customize
  "Download progress" dialog → Edit...** offers **Show normally**, **Show minimized** and
  **Don't show** ([#1966](https://github.com/anefzaoui/misterdownloadmanager/issues/1966); thanks to
  [@Raghav2012Code](https://github.com/Raghav2012Code))
- ✅ Import: an `.ef2` list's `filename:` lines name its downloads (only a file name: folder parts
  are left out), shown in Link grabber before they are added
  ([#1963](https://github.com/anefzaoui/misterdownloadmanager/issues/1963); thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ **Tasks → Torrent settings... → Save .torrent links as a normal download**
  ([#1958](https://github.com/anefzaoui/misterdownloadmanager/issues/1958); thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia)): off by default; when enabled, `http`
  and `https` `.torrent` links from the browser or **Add URL** save as regular `.torrent`
  downloads (including when **Open magnet links and .torrent files with Mister Download Manager**
  is off for another torrent program); magnet links and local `.torrent` files are unchanged
- ✅ Each browser's logo before its name in the browser extension's window, the first start's
  browser step and Options → General's browser list, sharp at every display scale; a globe for a
  browser without one
- ✅ Icons where they help recognition, second part
  ([#2008](https://github.com/anefzaoui/misterdownloadmanager/issues/2008)): drop-down lists with
  icons (the categories' in Download File Info and Options → Save to, the queues' in Download
  later, the browsers' logos in Sites Logins' cookies list); a drawn mark before error and warning
  lines; one empty-list block (icon, title, what goes there) for RSS feeds, Accounts, Site rules,
  the Scheduler's files, Add torrent and Link grabber
- ✅ Icons where they help recognition, first part
  ([#2008](https://github.com/anefzaoui/misterdownloadmanager/issues/2008)): a status icon before
  each download's status in the list and the tray panel, in every theme (a theme's own, else
  MDM's); drawn check and cross marks in Test browser integration and beside "Installed" and
  "Connected", with the browser's logo on its line; file-type icons in the tray panel; the
  helpers' role icons in the Helpers window, a new one for gallery-dl
- ✅ A menu left open no longer stays on the screen when the main window hides or minimizes:
  the menu bar's menus and their submenus close with the window, hidden to the notification area
  or minimized, instead of staying over other programs (from
  [#2016](https://github.com/anefzaoui/misterdownloadmanager/pull/2016))
- ✅ Torrents: a session keeps uTP when the port it picked is taken for UDP at the last moment
  (it tries another port instead of going on over TCP alone), and on Windows the pick no longer
  runs into ranges the system keeps or a port another session holds (from
  [#1607](https://github.com/anefzaoui/misterdownloadmanager/pull/1607), fixes
  [#1589](https://github.com/anefzaoui/misterdownloadmanager/issues/1589))
- ✅ Native Wayland (**View → Window system → Wayland**): menus, submenus and drop-down lists
  open where clicked, drawn in the window and kept inside it, instead of wherever the compositor
  put a new window (from [#2328](https://github.com/anefzaoui/misterdownloadmanager/pull/2328),
  part of [#1509](https://github.com/anefzaoui/misterdownloadmanager/issues/1509))
- ✅ Linux (X11 and XWayland): a window brought back from the taskbar or the tray no longer
  hides itself again with Minimize to the notification area on: a Minimize is confirmed a
  moment later, and a stale "minimized" reading after a restore is ignored
  ([#1405](https://github.com/anefzaoui/misterdownloadmanager/issues/1405))
- ✅ X11 and XWayland: a menu left open no longer stays on the screen when another program's
  window is clicked: the window manager's active window is asked, whether or not the X input
  focus still reports MDM's (XWayland can leave it there), and every window of MDM's counts as
  ours by its `_NET_WM_PID` (from
  [#2231](https://github.com/anefzaoui/misterdownloadmanager/pull/2231))
- 📋 Icons where they help recognition, the rest of
  [#2008](https://github.com/anefzaoui/misterdownloadmanager/issues/2008): icons in combo boxes
  (categories, queues, the cookies' browser), message lines, empty lists and the smaller touches
- ✅ The browser add-on's **Download video** button can be scaled (**80%**, **100%**, **120%**) beside **Button size** in **Options → General → Download panels**, keeps free interior positions when dragged anywhere over the player, offers **Hide the download button in full screen** directly in its menu, and respects DOM full-screen hiding inside embedded frames
  ([#1923](https://github.com/anefzaoui/misterdownloadmanager/issues/1923))
- ✅ The first start's setup in one window: the language, the video helpers (each with its own
  Install button and progress) and the browser extension as steps with Back and Next; the
  language switches the window at once, steps not needed are left out, any can be passed, and it
  doesn't come back once done. On Linux under X11 the window belongs to the main window
  ([#1839](https://github.com/anefzaoui/misterdownloadmanager/issues/1839))
- ✅ CodeQL no longer reads the windows' control names as salts or passwords: the shared drawing
  helpers call a control's name `id` and a box that hides its text `masked`; nothing changes on
  screen
- ✅ Windows: the tiny window MDM's window toolkit keeps for its own messages is made far off the
  screens, not at the top left of the main screen. It was never drawn, but programs that list
  windows saw it there, and MDM's off-screen test runs left it on the screen
- ✅ Windows: a graphics driver reset no longer keeps MDM off Direct3D 12 for a month: a start
  just after it that finds no graphics card yet isn't remembered, and the next start draws on the
  card again ([#1974](https://github.com/anefzaoui/misterdownloadmanager/issues/1974))
- ✅ Sinhala: about a hundred texts reworded and the missing ones translated (thanks to [@ShammiSandaruwan](https://github.com/ShammiSandaruwan))
- ✅ **Browser add-on:** send all and selected links to the paired server when another MDM is chosen ([#1596](https://github.com/anefzaoui/misterdownloadmanager/issues/1596), [PR #1602](https://github.com/anefzaoui/misterdownloadmanager/pull/1602))
- ✅ Windows: closing a dialog of the main window's with **OK**, after bringing it back with
  MDM's taskbar button, leaves the main window in front with the keyboard instead of the
  taskbar ([#1852](https://github.com/anefzaoui/misterdownloadmanager/issues/1852); thanks to
  [@wmwlwmwl](https://github.com/wmwlwmwl))
- ✅ Fast downloads started while the disk is already busy no longer freeze on their first
  progress save: when writing the download's initial resume state takes seconds and hundreds of
  megabytes have piled up meanwhile, that first save counts both how long the initial state wait
  took and the buffered bytes at a hard disk's speed instead of no time at all, and is skipped when
  it wouldn't fit in memory
  ([#1633](https://github.com/anefzaoui/misterdownloadmanager/issues/1633))
- ✅ Windows: a crash inside the graphics driver while OpenGL draws (Intel's and AMD's OpenGL
  drivers, NVIDIA's Direct3D 11 thread on laptops with two graphics chips) moves MDM off OpenGL
  from the next start, as a freeze there does: Direct3D 12, on WARP when the card can't, and
  View → Draw with says why; tried again after a driver update or a month
  ([#1659](https://github.com/anefzaoui/misterdownloadmanager/issues/1659))
- ✅ Windows: a Direct3D 12 device lost while MDM draws (older Radeon drivers resetting) starts
  MDM again instead of closing it with a crash report; lost twice within 10 minutes, MDM draws
  with OpenGL from the next start ([#2128](https://github.com/anefzaoui/misterdownloadmanager/issues/2128))
- ✅ Options: a longer translation's note stays inside its page, whole on hover; HatchZip's
  check box ends inside its group box ([#1845](https://github.com/anefzaoui/misterdownloadmanager/issues/1845));
  the note under Temporary directory in Save to wraps inside its group box too, so its first line
  no longer crosses the group box's and the page's borders in Chinese (part of
  [#192](https://github.com/anefzaoui/misterdownloadmanager/issues/192))
- ✅ Hugging Face models and datasets (a whole repository or a folder, at a branch, tag or commit)
  and GitHub releases and tags pasted in Add URL or Link grabber: every file listed with its size
  and folder, unticked, downloaded as one group with the folders kept, each checked against the
  SHA-256 the site publishes; gated models with the Hugging Face token saved in Sites Logins
  ([#1772](https://github.com/anefzaoui/misterdownloadmanager/issues/1772))
- ✅ Site rules: a User-Agent, extra request headers, a number of connections and "connect the
  way a browser does" from the first request, for every download from a site pattern
  (`*.example.com`, the first rule that names a site and sets a setting giving it, as for the
  per-server exceptions); a stopped download's Properties → Connection... changes its own
  User-Agent, headers, proxy and connections, and its resume still checks it is the same file
  (size, ETag, date) before writing anything
  ([#1778](https://github.com/anefzaoui/misterdownloadmanager/issues/1778))
- ✅ Only some files from inside a ZIP on a server: Download File Info's Preview lists the files in
  a `.zip` (from its end, with range requests) to tick those to download, each fetched alone and
  checked against its CRC-32 ([#1775](https://github.com/anefzaoui/misterdownloadmanager/issues/1775))
- ✅ The browser add-on's scrollbars in its own look: the video button's list of qualities and
  the popup's lists scroll with a thin bar in their own colours, light and dark, not the browser's
  stock grey one
- ✅ Folder downloads: an FTP folder or a web server's "Index of" page given to Link grabber lists
  every file in it and its subfolders (a depth and file types you choose), and the folder tree is
  kept under the download folder; never above the folder or onto another site
  ([#1774](https://github.com/anefzaoui/misterdownloadmanager/issues/1774))
- ✅ **Stop and keep** for a download that never ends (an internet radio, a camera feed: no size,
  no resume): the progress window's pause button ends it and keeps what arrived as the finished
  file; Stop, Stop All, a queue's stop, the tray panel, the phone page's pause and Cancel keep
  nothing (the button is the only way), and every other download pauses as before
  ([#1780](https://github.com/anefzaoui/misterdownloadmanager/issues/1780))
- ✅ The browser add-on finds all the images on a page when asked (**This page → Find images**),
  at the largest size listed, filtered by size and type, and sends them to Link grabber;
  **Download all links** and **Download selected links** send the page's pictures too, which
  Link grabber hides under **Hide images located on this web page** until you untick it
  ([#1781](https://github.com/anefzaoui/misterdownloadmanager/issues/1781))
- ✅ Extension: Sinhala (සිංහල), from the translation the catalogs already held (the one text
  they lacked is translated too): the add-on's locale folder was never written. It ships in
  Firefox's package; Chrome and Safari have no Sinhala, and the stores check a package's locales
  ([#1903](https://github.com/anefzaoui/misterdownloadmanager/issues/1903))
- ✅ The browser add-on's video button before the video plays: on a site yt-dlp doesn't read, it
  looks up the stream address the page wrote for its player (master playlist first, else the best
  quality named), only addresses the page names, on a page with one video
  ([#1826](https://github.com/anefzaoui/misterdownloadmanager/issues/1826))
- ✅ Galleries: file paths are checked more carefully
- ✅ Helpers: ffmpeg's download is checked more carefully
- ✅ Torrents: a torrent made from a folder lists its files by name, the same on every computer
- ✅ Tests: the check that the torrent session asks trackers through MDM's own client no longer
  fails now and then on a busy machine (seen on the Linux test machine): its test tracker noted
  each request after answering it, so the redirected request could be noted first; it now notes
  each one before answering
- ✅ Torrents: the engine's upstream fixes brought in ahead of its release: pieces announced as
  they finish, trackers asked at the interval they ask for, one failing tracker no longer stops
  the others, a paused torrent keeps every finished piece, UTF-8 file names (`name.utf-8`,
  `path.utf-8`), the command line's torrents on Windows past a file another program has open,
  a file's progress past an empty file, and several torrents added at once without waiting for
  each other
- ✅ Torrents: downloads pick up within seconds when the network comes back (Wi-Fi, sleep, VPN),
  instead of staying stalled: the peers that dropped with it are called again once, at once, and
  the trackers and the DHT asked again
- ✅ Torrents: a paused torrent no longer keeps its files locked, and a finished one lets other
  programs open, move or rename them (on Windows, held read-only while it is shared)
- ✅ Torrents: files you didn't tick are no longer created on disk; big torrents keep fewer
  files open (a budget for the whole of MDM, the least recently used file closed first)
- ✅ Tests: the check that a torrent picks up when the network comes back no longer fails now and
  then (seen on a Windows runner): it took the torrent's first check of its files for the
  download, as both count up the same number, and cut the network before the peer was ever
  reached; each stage now waits for the session's own word (downloading, the peer given up, its
  retry refused) instead of the time that should have passed
- ✅ Torrents: a paused torrent's finished pieces are saved before MDM quits
- ✅ Torrents: a torrent added again with its pieces kept keeps its progress also when its numbers
  were being read as it left the session
  ([#1648](https://github.com/anefzaoui/misterdownloadmanager/issues/1648))
- ✅ Torrents: the engine checks what it's sent more carefully
- ✅ Extracting: 7z and RAR archives are checked more carefully
- ✅ Archive test: archives are checked more carefully
- ✅ Downloaded files are marked as coming from the internet more carefully
- ✅ Command line: a playlist range from 0 or of 0 entries is refused
- ✅ Command line: a resumed download's speed starts right
- ✅ Command line: `video-info` sizes in the same unit as the rest
- ✅ Automation: a busy MDM is no longer taken for one that isn't running
- ✅ MCP: a busy or too large request is an error, not a success
- ✅ Logs: writing resumes after the disk refused the log file
- ✅ Crash reports: `mdm-symbolicate` takes a `.ZIP` and refuses a wrong path
- ✅ Extracting: a damaged AES zip says it is damaged, not that the password is wrong
- ✅ Extracting: one entry in the way no longer stops a whole archive
- ✅ Video pieces: a server's announced size is handled more carefully
- ✅ Download video: a piece that can't be saved fails with the reason
- ✅ Video playlists: enormous entry numbers no longer break the listing
- ✅ Download video: absurd announced sizes no longer overflow the total
- ✅ Galleries: a relative download folder no longer leaves the files to gallery-dl
- ✅ README and website: SourceForge's badges (its download button, the downloads count and its
  *Users Love Us* award); the website serves the award's picture itself, so showing it asks
  SourceForge for nothing
- ✅ Sinhala, the 87th language: the app, its setup and uninstaller, Sri Lanka's flag,
  Windows' Nirmala UI for its script (machine translated, open to a native speaker's review)
- ✅ A drive too full for a download says the space needed and the space free right
- ✅ FTP: the 32-bit build never resumes a file over 4 GB at the wrong place
- ✅ A file from a server without ranges is no longer failed as cut short when it starts over on one connection
- ✅ Replacing a file never takes a paused download's name
- ✅ Debrid torrents: a "ready" torrent with no files listed yet is asked again
- ✅ Real-Debrid: a download waits out the service's maintenance for up to an hour
- ✅ Premiumize: large torrents with many folders come down
- ✅ Find: Sites searches the parent web page too
- ✅ Sites Logins: a saved login is matched more carefully
- ✅ Sites Logins: saved passwords are shown more discreetly
- ✅ Sizes: a size that rounds up to the next unit is shown in it; 1 Byte in the singular
- ✅ Tray panel: it stays on the screen its icon is on
- ✅ Drag files into running order in the Scheduler, including a selection or a move across a long queue
  ([#1934](https://github.com/anefzaoui/misterdownloadmanager/issues/1934))
- ✅ Scheduler: a queue's Once at date is kept while its start time is off
- ✅ Download limits: an empty box keeps the limit in force
- ✅ A phone can sign in and retry a file that returned HTTP 401 from its failed row
  ([#2207](https://github.com/anefzaoui/misterdownloadmanager/issues/2207))
- ✅ Scheduler: a clock that goes back no longer runs every schedule time at once
- ✅ Browser add-on: each Alt+click on the same link leaves its download to the browser
- ✅ Browser add-on: a media row whose page changed says it is gone
- ✅ Browser add-on: Hide on this video follows the video in a reused feed player
- ✅ Browser add-on: a full list of streams keeps each frame's first one
- ✅ Browser add-on: the toolbar count stays while MDM is busy for a moment
- ✅ Click'n'Load is checked more carefully
- ✅ Browser detection copes with letters that grow when lowercased in a browser's program name
- ✅ Linux and macOS: the running downloads' progress on MDM's icon in the dock (Ubuntu Dock,
  Dash to Dock, KDE Plasma's task manager and others) and in the macOS Dock, as on the Windows
  taskbar ([#1777](https://github.com/anefzaoui/misterdownloadmanager/issues/1777))
- ✅ Tests: the check that one download's IP family never changes another download of the same
  host no longer fails now and then (seen on a Windows runner): it took for granted that the
  first download, slowed down, was still running when the second one ended; the test server now
  holds the first one's part until the second one has ended, then lets it finish
- ✅ Tests: the check that a stream's two playlist requests share one time budget no longer fails
  now and then on a busy machine (seen on the Linux test machine): it timed the fetch on the
  wall clock, which a busy CPU stretches; it now runs on Tokio's paused clock, where only the
  time the test server takes passes
- ✅ Torrents: an optional public tracker list (ngosang/trackerslist's best, or an address you
  give) added to public torrents, those already in the list and those added, fetched once a day
  (an hour after a failed fetch) through MDM's own downloader, its last good copy kept; never
  added to private torrents; the command line's `torrent-get` follows it; **Tasks → Torrent
  settings**, off by default
  ([#1776](https://github.com/anefzaoui/misterdownloadmanager/issues/1776))
- ✅ A link signed for the page's IPv4 address no longer fails with 403 over IPv6 (#1660): a
  first request refused with 403 by a host that has addresses of both IP families is asked once
  (one request, no retries) over the other one: the download's, the file's information
  window's look, and the browser-like connection's, after the User-Agent fallback too. When
  that works the log says so and that download keeps the family, in its resume state as well;
  the choice is the download's own, never another download's of the same host. A 403 over both
  stands, no other error is asked again this way, never through a proxy; an adapter that can't
  reach the other family is named in the log. The lab server listens on both families
  (`--both-families`) with a `refuse_family` fault.
- ✅ LuluStream ([#1593](https://github.com/anefzaoui/misterdownloadmanager/issues/1593)): when
  the site answers its download form with the form again, MDM waits before sending it back (half
  a second, then one, two and four seconds) instead of sending its five tries within three
  seconds, which may be what the site refused
- ✅ `thunder://`, `flashget://` and `qqdl://` links (#1782): the ordinary address wrapped in
  each (base64) is unwrapped and downloaded, in **Add URL**, in a link copied to the clipboard and
  wherever links are found in text (Add batch download from clipboard, Link grabber, an imported
  list); kept under its real address, so a wrapped and a plain link to one file are one
  download. Only http, https, ftp and magnet addresses are taken; anything else inside is not
  supported. Registering MDM for these link types is not done yet.
- ✅ Pop-ups wait while a full-screen game, app or video, a presentation or the locked screen is
  on, and show when you're back, in the order they came; links from the browser and windows you
  open still show at once; **Options → Downloads** turns it off
  ([#1773](https://github.com/anefzaoui/misterdownloadmanager/issues/1773))
- ✅ CI and the release take NASM from nasm.us, checked against its pinned SHA256, and use
  Chocolatey's feed only when that download fails (its outage had stopped every Windows build)
- ✅ CI keeps its build caches within GitHub's 10 GB: the Rust builds' caches are saved from
  `main` only and without incremental files, so the Android jobs' Gradle cache stays and they no
  longer fetch everything from Maven Central, which refused them at times (429)
- ✅ CI cancels a pull request's runs when it is merged or closed: runs of pull requests already
  merged no longer hold the runners main and the open pull requests wait for
- ✅ CI: the fuzzing builds no longer walk the repository's whole artifact list through GitHub's API
  (it never held what they looked for, and could loop until the hourly request limit of the
  repository's token was gone for every other workflow); the website build reads the latest release's
  tag from github.com when that limit is out, so its download links stay right
- ✅ CI: the Android app's debug APKs are built once, then its smoke tests (Android 14 and 16) and
  the phone's screenshots run side by side, each in its own emulator; a pull request takes the
  screenshots only when what they show can change
- ✅ CI: the Android builds wait out Maven Central's "too many requests" (up to 8 tries, waits doubling
  from 1 s) instead of failing the job
- ✅ CI: the Android builds fetch Maven Central's files from Google's copy of it first, with Central
  itself as the fallback; the files are checked against the same checksums
- ✅ CI: a pull request compiles the Android app's Rust once: its unsigned release build packs the
  library the debug APKs were built with; main still builds the release for every processor
- ✅ CI: the Android app's two editions are built side by side, each on a machine of its own, and
  the phone's screenshots are shared between two emulators, so a change to the app waits less for
  the Android checks; every check still runs
- ✅ CI: the Android jobs' cache of Rust's downloads is saved from main only: each pull request's
  own copy (about 470 MB) had filled GitHub's 10 GB and pushed out the Gradle caches, so Gradle
  fetched from Maven Central again, which refused it at times (429)
- ✅ CI: the Android store compliance check (advisory) runs on main and by hand, and on a pull
  request only when it changes the app's manifest, its Gradle files or what they pull in
- ✅ CI: CodeQL analyses the Rust code of a pull request only when it changes Rust files, the
  Cargo files or CodeQL's setup; main and its weekly run analyse everything
- ✅ CI: a shared cache of compiled code for every Rust build CI makes (Windows, Linux, macOS,
  Windows 7, Android), written by main and read by pull requests, so a pull request doesn't
  compile again what main already compiled where GitHub's own cache doesn't keep it (Windows 7,
  the Android jobs). Release builds never use it
- ✅ CI: each pull request's run keeps the app's programs it built (Windows, Linux, macOS when it
  builds there, and Windows 7) as downloads for three days, so a reviewer tries the change in a
  test machine without building it there
- ✅ CI: the Linux checks run on Ubuntu 24.04, so the Linux programs a pull request's run keeps
  start on Ubuntu 24.04 and newer, and those downloads leave out their debug information to stay
  small
- ✅ Torrents: trackers are checked more carefully.
- ✅ Download video: **Split into chapters** saves a video with chapters as one file per chapter
  too (numbered, titled, without encoding again), the whole video kept; `--split-chapters` on the
  command line; Delete with files removes exactly those files
  ([#1830](https://github.com/anefzaoui/misterdownloadmanager/issues/1830))
- ✅ A **Columns** window for the download list (the header's **Columns...**, **View → Customize
  URL List...**): which columns show and their order, from the keyboard too
  ([#1566](https://github.com/anefzaoui/misterdownloadmanager/issues/1566))
- ✅ A **Save To** column in the download list (the folder each download is in), sorted by a click
  on its title or **View → Arrange files → By Save Path**
  ([#1827](https://github.com/anefzaoui/misterdownloadmanager/issues/1827))
- ✅ The download list's downloaded bytes and % move on a steady clock, four times a second,
  whether the mouse moves or not, and the list redraws as it ticks
  ([#1441](https://github.com/anefzaoui/misterdownloadmanager/pull/1441))
- ✅ A quick Ctrl- or Shift-click on a row of the download list or the Scheduler's Files list
  keeps its key on a busy computer: a click has the keys held as its button went down
  ([#1734](https://github.com/anefzaoui/misterdownloadmanager/issues/1734))
- ✅ Helpers installs a helper that isn't there yet (gallery-dl before the first gallery, or
  any other): **Install** in its row downloads MDM's own copy, checked as always, with its
  progress, then shows its version and **Update**, and automatic updates cover it; greyed, with
  the reason, where MDM has no copy for the system
  ([#1801](https://github.com/anefzaoui/misterdownloadmanager/issues/1801))
- ✅ Torrents: filtering a torrent's trackers never adds one it didn't list (a torrent that
  repeats its tracker list counts the first only)
  ([#1805](https://github.com/anefzaoui/misterdownloadmanager/issues/1805))
- ✅ A preview pane beside the download list (View, the toolbar, Alt+P): the selected download's
  picture (the system's thumbnail, else its type's icon) and details, whether its file is still
  there, resizable, on the left in right-to-left languages
  ([discussion #1368](https://github.com/anefzaoui/misterdownloadmanager/discussions/1368))
- ✅ The browser add-on's video button on Facebook's feed sends the video it is over, by the id
  Facebook gives its player (as its /reel/ address), else the video's links in its post, the post's
  permalink last; a comment's link to another video is never taken
  ([#643](https://github.com/anefzaoui/misterdownloadmanager/issues/643))
- ✅ Website: the browser stores' ratings and users under their buttons on the home and download
  pages, read again at every build; visitors rate MDM from one to five stars on the site (change
  or remove their rating, keyboard and screen readers too), served by a small Cloudflare Worker
  that keeps no IP address; only these ratings go into the structured data
  ([#1784](https://github.com/anefzaoui/misterdownloadmanager/issues/1784))
- ✅ Website for AI tools and agents: every page in Markdown at its `.md` address, Content Signals in
  robots.txt (search, AI input and AI training allowed), an API catalog, a server card for MDM's
  local MCP server, and a page that explains them
  ([#1785](https://github.com/anefzaoui/misterdownloadmanager/issues/1785),
  [#1786](https://github.com/anefzaoui/misterdownloadmanager/issues/1786),
  [#1788](https://github.com/anefzaoui/misterdownloadmanager/issues/1788),
  [#1789](https://github.com/anefzaoui/misterdownloadmanager/issues/1789))
- ✅ Website: `Link` headers on the home page for the API catalog, the sitemap and its Markdown
  ([#1787](https://github.com/anefzaoui/misterdownloadmanager/issues/1787))
- ✅ Website: an [Android page](https://misterdownloadmanager.com/android.html) (the app screen by
  screen, and its two editions: Google Play without YouTube downloads, the APK with them, both
  coming with 0.6.0), the app on the home page, a band asking for a star on GitHub with the
  repository's count, and a band on every page about what 0.6 brings, closed with one click
- ✅ Website: the Android app's two buttons (Google's own Google Play badge in each language,
  "coming soon" beside it, and a matching button for the APK), the app's own band on the home page
  with its eight pictures opening full size, the downloads board on the Android page, Android in
  the download menu and on the download page (the APK for any phone, then one per kind of phone),
  fonts of their own for Arabic, Persian, Russian, Ukrainian, Hindi, Bengali, Thai, Chinese,
  Japanese and Korean (loaded only on their pages), and a new top band
- ✅ Website: under the Android buttons, a crying face for "No YouTube downloads" and a heart-eyes
  face for "YouTube downloads too" (Microsoft's Fluent Emoji)
- 🔄 Website: the star count read live by the stats service (written; live once the service is next deployed)
- 🔄 Website: a page asked for with `Accept: text/markdown` answered in Markdown (the Worker is
  written, not switched on)
- ✅ Website: a star rating shows as given the moment it's picked (thanks and numbers included),
  then follows the ratings service's answer, or goes back and says why if it couldn't be sent;
  the check that a person is rating starts as the visitor reaches for the stars, and the service
  answers in fewer steps
- ✅ Tests: the check that a finished file's damaged part is downloaded again no longer fails now
  and then (seen on a Linux runner): the test server damages only the first answer that carries
  those bytes, and the first download, on several connections, could split that answer off
  before it got there, so the file came out whole; the first download now takes one connection
- ✅ Move a paused or stopped download to another folder: **Move/Rename** and File Properties'
  **Move** take a download stopped part-way too, its part file and resume state along (copied
  then deleted on another drive, after a free space check), and it resumes there from where it
  stopped; a move cut short by MDM closing is settled at the next start. Videos, galleries and
  torrents still move once they're finished, and say so
  ([#1739](https://github.com/anefzaoui/misterdownloadmanager/issues/1739))
- ✅ Several Download File Info windows at once, one for each link, side by side: each opens a
  step from the one before and comes to the front, its title numbered from the second on; up to
  six, more links waiting their turn
  ([#1741](https://github.com/anefzaoui/misterdownloadmanager/issues/1741))
- ✅ The browser add-on's Download video button out of the way: **Automatic** size, the new
  default (round in a feed and over a small player, whole over a big one), faint as the pointer
  rests or leaves before it goes, movable outside the player and kept for each site, with
  **Put the button back in its corner** in its menu and **Reset** in the add-on's popup; its
  menu filters what it lists (all, video, audio only; the file type or the codec where they
  differ), kept for each site ([#1735](https://github.com/anefzaoui/misterdownloadmanager/issues/1735))
- ✅ The Download video button's menu filters **Video only, no sound** too, the picture alone in
  its own file type, for sites that serve the picture and the sound apart
  ([#1735](https://github.com/anefzaoui/misterdownloadmanager/issues/1735)); the add-on's popup
  lists the video's qualities on **This page**, with the menu's own filters and lines
  ([#1747](https://github.com/anefzaoui/misterdownloadmanager/issues/1747)); no button over
  YouTube's miniplayer, with a switch in the popup's Settings to keep it there
  ([#2652](https://github.com/anefzaoui/misterdownloadmanager/issues/2652))
- ✅ Tests: the browser add-on's real-browser tests no longer hang on a browser that stops
  answering: each command has a deadline, past which that browser is stopped and its test fails
  with the command's name; stopping a run (Ctrl+C) or an error in the test tool still cleans up
  what it started. Each run takes free ports of its own (`E2E_PORT` fixes them from one base), so
  two runs on one computer no longer meet
- ✅ `/exit` from a second launch quits MDM every time, with a dialog open or the main window
  minimized too, and a link handed over by one is added once, never twice
  ([#1651](https://github.com/anefzaoui/misterdownloadmanager/issues/1651))
- ✅ Redownload replaces the finished file under its name once the new copy is complete, as its
  question says, instead of saving `name (1)` beside it; one that fails or is stopped keeps the
  file, and one whose file another program holds keeps both and says so
  ([#1698](https://github.com/anefzaoui/misterdownloadmanager/issues/1698))
- ✅ Tests: the check of a video part's progress no longer fails now and then on a fast machine
  (seen on macOS): the test tool held nothing back, so the whole part could come in between two
  looks at the progress; it now waits half-way until the test has seen the progress, and the
  stop-and-start-again check stops it there for certain too
- ✅ Resume after a crash or a kill continues the download instead of starting it over as
  "name (1)" (#1705): a row whose name was still to be numbered at start resumes the resume
  state at that name when it is its own (the same address, no other row at the name), looked at
  on the download's task; the list is saved as soon as a run's file is named.
- ✅ Website and help: what to do when an antivirus flags MDM (why it happens, how to check your
  copy against the release's checksums, where to report the false alarm), linked from the README
- ✅ Website: the home page shows MDM's one-minute film under its first view; YouTube's player
  loads only when the visitor presses play, and the privacy policy says so
- ✅ The README opens with MDM's film: its picture, under the download buttons, plays it on
  YouTube; and Trendshift's badge beside the star button
- ✅ Download only a part of a video or a sound, from one time to another, cut quickly at the
  keyframes or exactly (encoded again), from the Download video window and the browser add-on's
  menu over a video ([#1662](https://github.com/anefzaoui/misterdownloadmanager/issues/1662))
- ✅ A file that changes on the server during a download's very first requests is reported as a
  changed file, by the whole file's checksum the server sends, instead of the download quietly
  going on with one connection ([#1646](https://github.com/anefzaoui/misterdownloadmanager/issues/1646))
- ✅ macOS checked for real on GitHub's Macs (Apple Silicon and Intel): a workflow builds MDM there,
  runs a download to its end and checks the file, the automation API, the command line, the
  windows and quitting, takes pictures of every window in light, dark and the style themes and a
  screen recording, and installs the release's .dmg files as a person does and checks them, so a
  change can be verified on macOS before it's merged
- ✅ Tests: the checks of a DNS that never answers ask one on this computer, not an address
  nobody has: on a network that answers every DNS question itself (a transparent DNS proxy) that
  address answered, and one check failed while another passed for the wrong reason
  ([#1653](https://github.com/anefzaoui/misterdownloadmanager/issues/1653))
- ✅ Windows: bringing a window forward no longer sends a fake Alt key press that programs with
  Alt hotkeys, such as Discord's push-to-talk, picked up (the add-on's Download video and
  Options, a second launch, the tray icon's panel)
  ([#1645](https://github.com/anefzaoui/misterdownloadmanager/issues/1645))
- ✅ Torrents: unticked files are no longer made in the download's folder; the parts of the
  pieces they share with ticked files are kept in a parts file of MDM's own, and a file ticked
  later, while the torrent downloads or once it has finished, is made then and gets them from
  there ([#1567](https://github.com/anefzaoui/misterdownloadmanager/pull/1567))
- ✅ Torrents through a debrid account: only the files ticked in Add torrent are downloaded
  (Real-Debrid's `selectFiles` gets their ids; every service's files are matched by path), the
  choice kept in the list, the download's size theirs; a ticked file the service doesn't list
  stops the download with its name rather than taking every file
  ([#1640](https://github.com/anefzaoui/misterdownloadmanager/issues/1640))
- ✅ Torrents: a torrent added again while it downloads (a file ticked, trackers added, its
  folder moved) keeps every piece it has, not only those of librqbit's last saved piece map
  ([#1623](https://github.com/anefzaoui/misterdownloadmanager/issues/1623))
- ✅ Torrents: while a torrent is added again with its pieces kept (a file ticked, trackers
  added), its progress stays what it had, not 0.00 % while the session checks a sample of
  them; the log says when its piece map can't be written back
  ([#1648](https://github.com/anefzaoui/misterdownloadmanager/issues/1648))
- ✅ Downloads from servers that keep several copies of a file, each with its own version tag
  and date (ModelScope's), go on with all their connections when the copies carry the same
  checksum of the whole file, checked on every part, instead of stopping with "the file changed
  on the server" or falling back to one connection; a file is still never made of two versions,
  and stopped connections no longer say "Connecting..."
  ([#1577](https://github.com/anefzaoui/misterdownloadmanager/issues/1577))
- ✅ Torrents: Torrent → Files… shows a file ticked later as far as its pieces are, not 100 %,
  for a torrent out of the session (its saved piece map, as the session counts it)
  ([#1624](https://github.com/anefzaoui/misterdownloadmanager/issues/1624))
- ✅ Windows: Simplified Chinese drawn with a Chinese font on every Windows, no longer as boxes
  where Microsoft YaHei's usual file is missing (Windows 7's `msyh.ttf`, DengXian, SimSun and
  SimHei are looked for too, a Chinese font must have its language's own characters, the Chinese
  fonts come before the Japanese ones for every Chinese character, a font per character), and
  the log names the font ([#1605](https://github.com/anefzaoui/misterdownloadmanager/issues/1605))
- ✅ Private-window downloads stay in the list by default (Options → General → Keep
  private-window downloads in the list is on for every list that never chose, their cookies
  still never saved): each is marked with a mask before its status, whose tip says whether the
  list keeps it, the first one brings a notice saying so and where to turn it off, and the log
  notes each one without its name or address
  ([#1581](https://github.com/anefzaoui/misterdownloadmanager/issues/1581))
- ✅ YouTube's JavaScript runtime: MDM installs Node.js (its newest LTS, from nodejs.org, its
  checksum list checked against Node.js's releasers' signing keys) instead of Deno, for Windows
  (x64, ARM64, 32-bit), macOS and Linux (x64, ARM64), kept up to date with the other helpers; a
  runtime already on the computer (Deno, Node.js 22 or newer, QuickJS, Bun) comes first, and
  **Use another program...** in Helpers picks any of them; the first start offers Node.js only
  when none is found; the Deno an earlier version installed gives way to Node.js and is removed;
  the command line's `install-js-runtime` (`install-deno` still works)
  ([#1570](https://github.com/anefzaoui/misterdownloadmanager/issues/1570))
- ✅ HTTPS certificates are also checked against Mozilla's trusted roots (Firefox's) where the
  system's own don't complete the chain, so an older Windows that hasn't fetched Let's Encrypt's
  roots downloads from the sites Firefox opens; the system's own certificates stay trusted
  ([#1546](https://github.com/anefzaoui/misterdownloadmanager/issues/1546))
- ✅ macOS: file names in Sinhala show their letters on every Mac: its Sinhala font is used by
  name, as Khmer's and Lao's are, where the system's own choice could be a downloaded font MDM
  couldn't find ([#1592](https://github.com/anefzaoui/misterdownloadmanager/issues/1592))
- ✅ With the browser add-on sending downloads to another MDM, pointing at videos no longer adds
  the page to that MDM's list: only real downloads go there (a list of the message kinds that
  may, nothing else), and the video button asks this computer's MDM whether to show
- ✅ The Download video button on Bilibili stays on one corner, clear of the player's feedback
  button, and can be clicked: it looks for a page's controls under the whole of the spot it would
  take, not only its middle and corners ([#1582](https://github.com/anefzaoui/misterdownloadmanager/issues/1582))
- ✅ MDM keeps its own yt-dlp, gallery-dl, ffmpeg and Deno up to date by itself: a check a few
  seconds after it starts and then while it runs (yt-dlp and gallery-dl at most every 6 hours,
  Deno daily, ffmpeg weekly, remembered across starts), each new version checked as its first
  install was and switched to only once no download is using it, the previous one kept to go
  back to. A video or gallery that fails in a way that usually means its helper is out of date
  has MDM look for a newer one at once and try again with it. Helpers says how each stands, with
  **Check for updates**, **Update** and **Go back to** the previous version, and a switch to turn
  it off; the command line has `update-helpers`
  ([#1544](https://github.com/anefzaoui/misterdownloadmanager/issues/1544))
- ✅ Deleting a download keeps its file unless **Also delete the files from disk** is ticked in
  that question. Only a selection of unfinished downloads recalls its last choice
  ([#2045](https://github.com/anefzaoui/misterdownloadmanager/issues/2045)). A selection with
  finished downloads starts unticked except for **Shift+Delete** or **Remove with files**.
  The question says how many finished files go with it, a question turned
  off only takes downloads off the list, and deleting files always asks
  ([#1563](https://github.com/anefzaoui/misterdownloadmanager/issues/1563))
- ✅ The command line's downloads, look-ups, helper installs and torrents go through Options →
  Proxy / Socks (and its network adapter and DNS) as the app's do, with a `--proxy` switch for
  one run ([#1556](https://github.com/anefzaoui/misterdownloadmanager/issues/1556))
- ✅ SOCKS5 and SOCKS4 as a real choice in Options → Proxy / Socks: a **Type** (HTTP, HTTPS,
  SOCKS5, SOCKS4), site names looked up through the proxy (on by default), a SOCKS5 login, Get
  System reading Windows' SOCKS proxy, a **Test** button; every connection follows it: downloads
  and FTP, video pages and galleries, MDM's own downloads and the update check, a proxy script's
  SOCKS answers, and torrents when asked
  ([#1558](https://github.com/anefzaoui/misterdownloadmanager/issues/1558))
- ✅ 7z and RAR archives are extracted with the 7-Zip another archiver brings: PeaZip's and
  NanaZip's command line are found by themselves on Windows, and **Options → Archives → Use
  another program...** takes any other 7-Zip command line program (a portable copy), checked
  before it is used
  ([#1525](https://github.com/anefzaoui/misterdownloadmanager/issues/1525))
- ✅ Archives tested when their download completes (ZIP, 7z, RAR, split ones too, up to a size in
  **Options → Archives**; right-click → **Test archive** for any): a damaged one says so and is
  offered for Redownload, and a ZIP's damaged files are downloaded again from the same version of
  the file ([#1661](https://github.com/anefzaoui/misterdownloadmanager/issues/1661))
- ✅ The proxy reaches yt-dlp: Options' automatic configuration script is asked about the
  video's page for every yt-dlp run, "Use system settings" follows Windows' setup script (a
  proxy program's PAC mode), and a manual proxy chosen with no protocol ticked gets http and
  https ticked ([#1448](https://github.com/anefzaoui/misterdownloadmanager/issues/1448))
- ✅ Website: screenshots open over the page in [Vitrine](https://github.com/anefzaoui/vitrine), growing out of their
  place and back: arrows, keys and swipes through a group, zoom by click, double tap, pinch or
  wheel, Back and Escape to close, the focus and the page kept where they were, right to left,
  light and dark, reduced motion; the language picker opens and closes the same way
- ✅ A video download, look-up, playlist or gallery finishes when yt-dlp (or gallery-dl) does:
  a program it started that still held its output open kept the download running at its last
  progress ([#1521](https://github.com/anefzaoui/misterdownloadmanager/issues/1521))
- ✅ The browser add-on's popup lists MDM's newest downloads, live while it is open: the system's
  own icon for each file type, its progress, speed and time left, search and filters (running,
  done, failed), and on each one **Open**, **Show in folder**, **Pause** / **Resume**, **Copy
  file** (to paste the file itself into a folder, a chat or an upload box), **Share** (Windows'
  and macOS's share sheet), **Copy link**, **Download again**, **Remove from list** and **Delete
  file**; the toolbar button counts the running ones. The popup has tabs now: **Downloads**,
  **This page** and **Settings** ([#1496](https://github.com/anefzaoui/misterdownloadmanager/issues/1496))
- ✅ macOS crash and freeze reports: the release's symbols are found (by the program's name, or
  by its id when the report has no name for it) and carry unwinding tables and inlined calls, so
  no frame is skipped; a freeze says how much the window's thread ran and how many pages MDM read
  from disk meanwhile ([#1515](https://github.com/anefzaoui/misterdownloadmanager/issues/1515))
- ✅ Alt+click on a link behind a site's bot check (Cloudflare's "Just a moment...") opens it in
  the tab, so the browser passes the check and keeps the file: Chromium browsers and Safari saved
  the check's page instead ([#1494](https://github.com/anefzaoui/misterdownloadmanager/issues/1494))
- ✅ The browser-like connection's `sec-ch-ua` names the browser's own version when it is newer
  than the newest profile MDM has, its request's priority and Accept-Encoding are Chrome's, and
  the User-Agent goes once
  ([#1494](https://github.com/anefzaoui/misterdownloadmanager/issues/1494))
- ✅ Small windows (About, Tell a friend, Speed Limiter settings, Keys and the others) are exactly
  as large as their content at every display scale and interface size, with no scroll bars over
  their buttons ([#1495](https://github.com/anefzaoui/misterdownloadmanager/issues/1495))
- ✅ Chinese text from a font collection (macOS's Songti) is drawn with its regular face, not its
  first one, Songti SC Black ([#1483](https://github.com/anefzaoui/misterdownloadmanager/issues/1483))
- ✅ **View → Font** draws every window's text in a font file of your own and at its own size,
  apart from **View → Interface size**: the file is checked before use and read beside the
  window, **System font** stays drawn in the computer's own font even when a chosen file is
  damaged, so the way back is always readable, and the file in use is named and checked in the
  menu
  ([#1489](https://github.com/anefzaoui/misterdownloadmanager/issues/1489))
- ✅ The browser extension remembers paired servers and switches between them and this computer
  with a click without re-pairing (thanks to [@kngkatak](https://github.com/kngkatak))
- ✅ Helpers downloads Deno, the JavaScript runtime YouTube now needs yt-dlp to have (without one a
  look-up is slow, lists few qualities or fails with "Requested format is not available"):
  Deno's official build, checked against its release's SHA-256, used by yt-dlp from then on; a
  Node.js or Deno already on the computer is found and said instead, and the Download video
  window offers **Install Deno** where YouTube lacked one
  ([#1448](https://github.com/anefzaoui/misterdownloadmanager/issues/1448),
  [#1470](https://github.com/anefzaoui/misterdownloadmanager/issues/1470))
- ✅ Video qualities say the file and the codec that downloads (`1080p MP4 · AV1 · 60 fps`): in
  the Download video window, the menu over a video and `video-info`; "MP4" alone read as H.264.
  A line whose very stream is gone takes the nearest of its codec first
  ([#1465](https://github.com/anefzaoui/misterdownloadmanager/issues/1465))
- ✅ A download the browser handed over is never called complete with an answer no larger than a
  web page where the browser's file was larger than any (a JSON or text error, an empty answer):
  it stops before anything is saved, says both sizes and suggests Alt+click; where the browser's
  own download ended is asked once first
  ([#1460](https://github.com/anefzaoui/misterdownloadmanager/issues/1460))
- ✅ A live stream that is recording is saved when it is stopped: the progress window says
  **Recording...** with **Downloaded** and **Transfer rate** following the recording's size, its
  pause button reads **Stop and save**, and Stop, Stop All, a queue's stop and the phone page's
  pause end the recording and make it an MP4 (streams copied, nothing re-encoded), complete as when
  a live stream ends by itself; the recording goes only once the MP4 is as long as it, else a
  `.ts` file is kept (beside the MP4 if there is one). Resuming records
  anew after setting the earlier recording aside as `<name> (recording 1).ts`, where it used to
  record over it; a new speed limit no longer restarts a recording. Closing MDM while it records
  and the command line still don't save it
  ([#1450](https://github.com/anefzaoui/misterdownloadmanager/pull/1450))
- ✅ A live stream that ends by itself while it records is made an MP4 by MDM with Stop and save's
  check, never by yt-dlp in place of the recording unchecked: the recording goes only once the
  MP4 holds all of it, else it is kept beside it (or as the download's `.ts`); an MP3, Opus or
  FLAC of a live stream keeps the recording beside it; one left as MPEG-TS when a try failed or
  MDM closed is made an MP4 the same way before the download starts again, else kept as
  `<name> (recording 1).ts` and the download starts over (found while testing [#1450](https://github.com/anefzaoui/misterdownloadmanager/pull/1450))
- ✅ A live stream being recorded says **Recording...** (and its connection Receiving) as soon as
  the recorder has opened its file, a few seconds in, instead of "Connecting..." with 0 KB until
  its first 256 KB block was written (some 15 s at 128 kbit/s, longer at lower bitrates); Stop and
  save before that block keeps nothing yet and leaves the download stopped to resume
  ([#1450](https://github.com/anefzaoui/misterdownloadmanager/pull/1450))
- ✅ Tests: the Node.js check of an older release passes on 32-bit Windows too: it listed a
  release older than the 64-bit builds take but not 32-bit Windows' own oldest (Node.js has no
  newer 32-bit build), so there it was a refused downgrade rather than nothing offered
- ✅ Tests: the live recording checks that failed now and then (most runs on Linux) wait until
  enough is recorded for what they check, instead of saving at the first block: a recording that
  short is within the second an MP4 may lose and still count as whole, so whether the MP4 was
  judged short depended on when the save came
- ✅ Download video: a video's own file (Kwai's MP4) is offered and downloaded when its server
  doesn't say it is a video, instead of "No video this can download on that page"; the button's
  click downloads such a file at once
  ([#1458](https://github.com/anefzaoui/misterdownloadmanager/issues/1458))
- ✅ Your own yt-dlp config file: Options → Sites Logins → Use my yt-dlp config file (off by
  default) lets yt-dlp read it for the app's videos, most of MDM's own choices still winning; an
  external downloader it names doesn't stop the progress
- ✅ Videos in Google Drive shared folders: the Download video button reads the file's ID from
  the player's stream or preview dialog, and MDM downloads the file directly through its Google
  Drive segmented engine instead of failing on the folder address
  ([#758](https://github.com/anefzaoui/misterdownloadmanager/issues/758))
- ✅ Download File Info: a name typed in **Save as** that is a file already there asks first
  (the duplicate question: a numbered name, or overwrite it, replaced only once the download
  completes), instead of numbering it without a word
  ([#1447](https://github.com/anefzaoui/misterdownloadmanager/issues/1447))
- ✅ A Docker image of the headless server is published with each release, at
  `ghcr.io/anefzaoui/misterdownloadmanager` (x86-64 only for now, thanks to
  [@kngkatak](https://github.com/kngkatak))
- ✅ The Docker image is built whenever a release is published, also when the steps before it
  were skipped (0.6.0's wasn't), and an earlier release's image can be built from its tag
- ✅ OpenGL: no crash when the graphics driver can't switch drawing between MDM's windows for a
  moment (an Intel HD Graphics 520); that window is drawn again just after, and one that can't be
  drawn for seconds starts MDM again, as a lost graphics card does
  ([#1448](https://github.com/anefzaoui/misterdownloadmanager/issues/1448))
- ✅ File names as browsers read them: a server's percent-encoded `filename="My%20Report.pdf"` is
  `My Report.pdf`, as in Chrome and Firefox (it stayed encoded), and RFC 2047's encoded words are
  read too; checked behind one and two redirects, relative ones included
  ([#1427](https://github.com/anefzaoui/misterdownloadmanager/issues/1427))
- ✅ Firefox reads UTF-8 and Latin-1 attachment names the same way as the download engine
  ([#2295](https://github.com/anefzaoui/misterdownloadmanager/issues/2295))
- ✅ Video qualities: **Most compatible (H.264 + AAC)**, the best H.264 picture with AAC sound in an
  MP4 that editors, older TVs and phones open as it is, in the Download video window, the menu over
  a video, a playlist's quality and `video-get -q compatible`; picked, never converted
  ([#1439](https://github.com/anefzaoui/misterdownloadmanager/issues/1439))
- ✅ SourceForge downloads from the browser: when a site's bot check refuses the browser's
  User-Agent and the browser-like connection too, MDM asks once more under its own name, with
  the same cookies and referrer, and remembers the site for the session, resumes included
  ([#1422](https://github.com/anefzaoui/misterdownloadmanager/issues/1422))
- ✅ Add batch download: a long address scrolls to its caret in right-to-left languages (every
  one-line box did not), and a Save to row puts the whole batch in one folder
  ([#1403](https://github.com/anefzaoui/misterdownloadmanager/issues/1403))
- ✅ Malay: 24 menu and column items reviewed by a native speaker (torrent columns, Linux display
  systems, text rendering and graphics notes) (thanks to [@9M2PJU](https://github.com/9M2PJU))
- ✅ Fuzzing: the parts that read what servers, pages and downloaded files send (HLS playlists,
  yt-dlp's answers, web pages, file names, .torrent files and magnet links, release signatures,
  Click'n'Load posts, archives) are tried with generated inputs on every pull request that
  changes them and every week (ClusterFuzzLite); robustness fixes in reading HLS and DASH
  streams' pieces, a video's sizes and a .torrent file's trackers came out of it, and Link grabber
  no longer lists an `ftps:` link that names no server

- ✅ Torrents connect over uTP (BitTorrent over UDP) beside TCP, on by default with a switch in
  Torrent settings: peers that take only uTP are reached, so torrents find as many peers as in
  other clients; off with a SOCKS5 proxy, held to a chosen network adapter
  ([#1384](https://github.com/anefzaoui/misterdownloadmanager/issues/1384))
- ✅ Torrents keep uTP when the port picked for them is taken for UDP by another program: the
  session listens on a port free for both TCP and UDP, where it went on with TCP alone and never
  reached the peers that take only uTP. Two tests that failed now and then on Windows runners
  because of it are steady, and a Rapidgator test whose link expired before a slow runner's first
  request times the link from that request
- ✅ A stream's own address — an HLS playlist (`.m3u8`) or DASH's (`.mpd`) — opens the video
  window like a page's: pasting a playlist downloads the video and merges it into one playable
  file, instead of saving the playlist itself
- ✅ The window never waits for the disk to log: lines go to the log's own thread through a
  queue that drops (and counts) what a stuck disk can't take, and a crash or freeze report
  carries the last lines from memory when the file doesn't have them yet
  ([#1354](https://github.com/anefzaoui/misterdownloadmanager/issues/1354))
- ✅ Check for updates and the yt-dlp and ffmpeg downloads work when GitHub's API refuses a shared
  internet address for its hourly limit: the release is read from github.com's own release pages
  instead, and checked as before (signed checksum lists, checksums)
  ([#1337](https://github.com/anefzaoui/misterdownloadmanager/issues/1337))
- ✅ Browser downloads open only the relevant dialog (Download File Info or Download video)
  without pulling up, unhiding, or focusing the main window, and starting MDM from the browser
  launches it in the notification area without marking an OS session login (thanks to
  [@9M2PJU](https://github.com/9M2PJU)) ([#1333](https://github.com/anefzaoui/misterdownloadmanager/pull/1333))
- ✅ Windows: dialogs open on the main window's monitor when the monitors have different display
  scales (a 125 % laptop and a 100 % monitor), where they opened out of sight; a window on no
  screen is brought onto one ([#1311](https://github.com/anefzaoui/misterdownloadmanager/issues/1311))
- ✅ Tests: more of the ones that failed now and then on a busy runner are steady. A port that
  stands for a server or a proxy that refuses is held for the whole test (one let go at once
  could be taken before the request came, and the answer found there read as "can't reach the
  server"); whether a program fell back is read once its run is over, not after a fixed wait; a
  call that must never wait is offered a long wait it would show taking, not a short one any
  busy machine takes; a linear-time check always runs its few rounds before it gives up; a DNS
  that never answers is given a timeout with room to be asked; a stream's time budget times
  its requests alone. Each was run in loops on a machine kept busy on purpose, on Windows and
  Linux
- ✅ AI assistants (MCP) can provide a referring page (referer) when adding downloads, preserving
  the Referer header for protected CDNs and expired link renewal (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ AI assistants (MCP) can provide a custom User-Agent header when adding downloads, enabling
  downloads from sites and CDNs that require specific browser signatures (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ AI assistants (MCP) can provide a Cookie header when adding downloads, enabling
  downloads that require session authentication (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ The automation API's add may carry the checksum the finished file must have (the command
  line's `--checksum` form), kept with the download for **Verify checksum** and the finish
  check; one the app can't read is refused (`bad-request`) instead of dropped
- ✅ The command line's add accepts `--referer` (or `--referrer`) to preserve the referring page
  address (Referer header) for protected CDNs and expired link renewal (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ The command line's add accepts `--user-agent` (or `--ua`) to send a custom User-Agent header
  with the download request (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ The command line's add accepts `--cookie` (or `--cookies`) to send a Cookie header with the
  download request; `-` reads it from standard input instead of the command line (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ The command line's get and resume accept `--cookie` (or `--cookies`), `--referer` (or
  `--referrer`), and `--user-agent` (or `--ua`) to send custom request headers with the download;
  `-` reads cookies from standard input instead of the command line, and resume accepts them
  afresh without saving headers to the state file (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ The command line's add accepts `--private` (or `-p`) to add downloads flagged as private, and
  the MCP server's add_download tool accepts `private: true` (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ The command line's resume accepts `--checksum`, `--dns`, and `--adapter`, matching get's
  options for verifying finished downloads, custom DNS resolvers, and network adapter routing (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ The tests run in English whatever Windows' display language is: a Chinese, German or
  Arabic Windows ran 27 of `mdm-app`'s tests red on code CI's English runner passed, as the
  interface language followed the system in tests too
- ✅ **Alt** and a button's underlined letter press the button (the **Scheduler**'s **Apply**,
  **Close** and the others pressed nothing), letters of other scripts too, and **Alt** in such a
  window underlines the letters in every look, as in the main window
- ✅ With **Start immediately** on, picking the folder the early download already saves to in
  **Save As** keeps its name: the download's own `.mdm.part` and `.mdm.json` no longer count as
  taken, so it isn't offered as `song (1).mp3` and doesn't start over
  ([#597](https://github.com/anefzaoui/misterdownloadmanager/issues/597))
- ✅ The crash crate's tests build on 32-bit Windows again: the alternate-stack test uses a
  top a 32-bit `usize` can hold, with that crash's own address kept in its comment, so CI's
  `windows-x86` job is green again
- ✅ **Options → General → Download panels → Edit... → Button size**: **Full**, as before, or
  **Compact**, the round Download video button (the logo, the arrow and ✕) over every video
  ([#1278](https://github.com/anefzaoui/misterdownloadmanager/issues/1278))
- ✅ The extension's checks also pass from a Windows checkout with Git for Windows' defaults
  (`core.autocrlf=true`): the tree keeps LF everywhere except batch files, and the tests read
  sources, JSON and the catalogs by lines, so the 103 checks pass with either line ending
- ✅ The Download video button over a YouTube preview: it stays as the pointer reaches it, and a
  click that opens the Download video window sends the preview's video, not the one watched last
  ([#1271](https://github.com/anefzaoui/misterdownloadmanager/issues/1271))
- ✅ Linux: a crash is reported on computers whose processor doesn't offer XSAVE (an older
  processor, a virtual machine), where the crash handler faulted a second time and no report came
  ([#1239](https://github.com/anefzaoui/misterdownloadmanager/issues/1239))
- ✅ A crawling connection at a download's end is replaced again after the disk set the pace, instead
  of holding a last piece for a minute; the shared-line slow-connection test no longer fails on a busy
  CI runner
- ✅ **View → Draw with**'s note on when a graphics system is tried again reads the time zone
  the way the rest of the window does, never waiting for Windows
- ✅ Every release file gets a signed build provenance record (`gh attestation verify`), and the
  repository an OpenSSF Scorecard (thanks to [@joyahmed](https://github.com/joyahmed))
- ✅ The Linux AppImage is packaged by the same appimagetool and runtime on every rebuild: each
  at a fixed release, checked by its sha256 (thanks to [@joyahmed](https://github.com/joyahmed))
- ✅ The release build's helper downloads (dump_syms, appimagetool) wait out GitHub's rate limits,
  answered as 403 too, and try the public address, instead of failing the release
- ✅ macOS: dialogs and download progress windows activate MDM and open in front of browsers and
  other applications (including when raised or opened while MDM is behind another program or hidden
  in the menu bar), without pulling up minimized or tray-hidden windows or stealing focus for
  Download complete notices
- ✅ Screen readers in the main window: Tab goes round the toolbar, the Categories tree and the
  download list, and the screen reader says and follows the download, category or toolbar button
  the keys are on; the toolbar is a toolbar of named buttons; the lists in MDM's windows say their
  selected row as the arrows move it
  ([#1190](https://github.com/anefzaoui/misterdownloadmanager/issues/1190))
- ✅ A crash monitor slower than half a second to start is still connected to from beside the
  window, instead of the session going without crash reports; the end-to-end tests no longer
  fail on a slow CI runner
- ✅ The crash reports' end-to-end tests wait for the crash monitor before crashing, so a slow
  CI runner no longer fails them
- ✅ The Linux lab scripts (tools/lab) keep the lab VM account's password in private files, never on
  a command line, on the host or in the VM
- ✅ Bangla: a plural is **-গুলো**, never "-গুলি" — "নামগুলো", "সাইটগুলো", "ফাইলগুলো" — and
  a tab or window title takes none (thanks to [@Seyamalam](https://github.com/Seyamalam))
- ✅ Bangla: a web page is a **পেজ**, never a পৃষ্ঠা (a book's page) — "এই পেজে", "পেজটি",
  "পেজের ঠিকানা" — and a checksum a **চেকসাম** (thanks to [@Seyamalam](https://github.com/Seyamalam))
- ✅ Bangla: the control verbs stay distinct — stop is **থামান** (its state "থেমে গেছে"), a pause
  "বিরতি দিন", a resume "পুনরায় শুরু করুন", remove "বাদ দিন" — and a queue is a **সারি**, never
  "কিউ" (thanks to [@Seyamalam](https://github.com/Seyamalam))
- ✅ Arabic: the browser is the **مستعرض**, never المتصفح — "ملحق المستعرض", "الربط المتقدم
  بالمستعرض" (thanks to [@Seyamalam](https://github.com/Seyamalam))
- ✅ Bangla: termbase alignment — export is **এক্সপোর্ট**, import is **ইম্পোর্ট**, help is
  **সহায়তা**, category is **শ্রেণি**, options is **বিকল্প** and redownload is **আবার ডাউনলোড**
  (thanks to [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ Bangla: spelled the Bangla Academy way — a link is a **লিংক**, a category a **শ্রেণি**,
  "already" is **ইতোমধ্যে** and a plural takes **-গুলো**, as the style guide settles them
  (thanks to [@Seyamalam](https://github.com/Seyamalam))
- ✅ Bangla: a menu or button's shortcut is its letter in brackets — "ফাইল(&F)", "থামান(&T)" —
  not "&" on a Bangla letter no key can press (thanks to
  [@Seyamalam](https://github.com/Seyamalam))
- ✅ The browser extension's window and Test browser integration read the browsers' folders
  beside the window, so a slow folder can't freeze it; macOS: a browser's folder macOS keeps MDM
  out of is said, with the setting that allows it
  ([#1218](https://github.com/anefzaoui/misterdownloadmanager/issues/1218))
- ✅ Malay: a queue is a **baris gilir**, the clipboard a **papan klip** and a checksum a
  **jumlah semak**, as the reviewed termbase settles them — not "giliran", "papan keratan" or
  "jumlah hasil tambah" (thanks to [@Seyamalam](https://github.com/Seyamalam))
- ✅ Windows: finished downloads drag out of the list onto a folder or a program, one or several,
  moved or copied as from Explorer; a moved file is followed, as from Download complete
  ([#1210](https://github.com/anefzaoui/misterdownloadmanager/issues/1210))
- ✅ Linux and macOS: finished downloads drag out of the list onto the desktop, a folder or
  another app, one or several, as copies (Linux: X11 and MDM's default XWayland windows; not yet
  on MDM's own Wayland windows) ([#2742](https://github.com/anefzaoui/misterdownloadmanager/issues/2742))
- ✅ French: a torrent's **tracker** is a "tracker", as French download managers call it, not a
  "traqueur" (thanks to [@Seyamalam](https://github.com/Seyamalam))
- ✅ A way of drawing that failed once is tried again: after a graphics driver update, or a
  while that depends on why it failed (twice as long each time it fails again), and at the next
  start for a window slow just after signing in; View → Draw with says since when and until when
  ([#1205](https://github.com/anefzaoui/misterdownloadmanager/issues/1205))
- ✅ The guide's links to **Click'n'Load** and **Proxy / Socks** land on their sections (thanks to [@Seyamalam](https://github.com/Seyamalam))
- ✅ The termbases reach the newest machine rows too — Arabic's browser is the مستعرض and
  Bangla's details are বিস্তারিত (thanks to [@Seyamalam](https://github.com/Seyamalam))
- ✅ macOS: no more **The window stopped responding** report while a file dialog is open: the
  time its window thread spends in a system Open or Save dialog isn't counted
  ([#1192](https://github.com/anefzaoui/misterdownloadmanager/issues/1192))
- ✅ macOS: no more **The window stopped responding** report while the window's thread is in
  macOS's own event loop (waiting, drawing a hidden window, a menu, a window drag): only the time
  it spends in MDM's code counts
  ([#1314](https://github.com/anefzaoui/misterdownloadmanager/issues/1314),
  [#1349](https://github.com/anefzaoui/misterdownloadmanager/issues/1349),
  [#1369](https://github.com/anefzaoui/misterdownloadmanager/issues/1369))
- ✅ The speed limit shows where the speed does: the progress window's Transfer rate names the
  limit holding the download back (its own, the Speed Limiter's, or the one for all downloads),
  the list's Transfer rate says it in its tip, and the status bar and the tray's tip say while the
  Speed Limiter is on ([#1191](https://github.com/anefzaoui/misterdownloadmanager/issues/1191))
- ✅ The window opens at once when an unfinished download is on a network share that doesn't
  answer or a sleeping drive: downloads' progress, and a new video's name, are read beside it
  (found with [#1170](https://github.com/anefzaoui/misterdownloadmanager/issues/1170))
- ✅ macOS: MDM no longer closes when the displays change while it draws with OpenGL (a dock
  and the lid closed): it takes its OpenGL context back when the system left its thread without
  it, and a texture OpenGL still refuses is made on a later frame
  ([#1173](https://github.com/anefzaoui/misterdownloadmanager/issues/1173))
- ✅ **Offer to download links copied to the clipboard** no longer opens Download File Info again
  for a link still on the clipboard after a moment another program held it
  ([#1157](https://github.com/anefzaoui/misterdownloadmanager/issues/1157))
- ✅ No freeze when downloads are deleted with their files: the rows go at once and the files are
  deleted beside the window ([#1170](https://github.com/anefzaoui/misterdownloadmanager/issues/1170))
- ✅ No freeze when a torrent is deleted on a slow disk: its kept `.torrent` and renamed file's
  record go beside the window, in order with adding the same torrent again
- ✅ No freeze when a download starts over at its own place on a slow disk (Redownload, a
  duplicate overwritten, a restart under the same name): the old files go beside the window and
  the new start waits for them on its own; a finished duplicate's file is looked at beside it too
  (found with [#1170](https://github.com/anefzaoui/misterdownloadmanager/issues/1170))
- ✅ More disk work beside the window: a start under a name another download has, a playlist's
  names, batch, Link grabber, browser and paired-device adds' names, File Properties' new address,
  and a rename on completion's check
  (found with [#1170](https://github.com/anefzaoui/misterdownloadmanager/issues/1170))
- ✅ The window no longer waits for its crash monitor at start: the connection is made beside it,
  a monitor slow to listen is connected to late, with what was sent meanwhile told again, and one
  the system refuses for a while no longer ends the session's crash reports
  ([#476](https://github.com/anefzaoui/misterdownloadmanager/issues/476))
- ✅ **Stop All** stops the queues too: a running queue no longer starts its next download
  ([#1164](https://github.com/anefzaoui/misterdownloadmanager/issues/1164))
- ✅ macOS: closing the window leaves MDM running in the Dock, and a click on its icon there brings
  the window back, menu bar icon or not; Cmd+Q quits
- ✅ Windows: shutting down, restarting or signing out saves MDM as File → Exit does (its
  downloads stop where they are and resume there, no crash report at the next start), and an
  installer closing MDM through the Restart Manager closes it; File → Exit also stops the
  downloads where they are
- ✅ Linux: logging out or shutting down saves MDM as File → Exit does (its downloads stop where
  they are and resume there, no crash report at the next start), whether the system asks it to end
  or its display goes away first
- ✅ No more **The window stopped responding** report in the first minutes after MDM starts with
  the computer: as after a wake, a stall then is the computer's (logged, and reported only if it
  lasts past the first three minutes)
  (for [#1126](https://github.com/anefzaoui/misterdownloadmanager/issues/1126))
- ✅ No more **The window stopped responding** report while MDM waits in the notification area
  with no window on screen and its thread waits on the computer: logged, and reported only if it
  lasts past a minute, if MDM's thread is busy, or if MDM is asked for something meanwhile and
  doesn't answer (for [#1126](https://github.com/anefzaoui/misterdownloadmanager/issues/1126))
- ✅ Link grabber's **Status** column: a failure whose sentence ends in advice shows that advice
  in the column, with the whole sentence on hover, and the column is as wide as its longest answer
  ([#1110](https://github.com/anefzaoui/misterdownloadmanager/issues/1110))
- ✅ A malformed stream playlist no longer stops the video downloader: that download fails and
  says why ([#1141](https://github.com/anefzaoui/misterdownloadmanager/issues/1141))
- ✅ A queue (or a download) set to **Exit Mister Download Manager when done** quits MDM, as File →
  Exit does, with **Keep running when closing the window** on; it only hid MDM in the notification
  area
- ✅ Windows and macOS: names in any script a font on the computer has show their letters, whatever
  the interface language: the system's own font for the scripts MDM lists none for
  ([#1125](https://github.com/anefzaoui/misterdownloadmanager/issues/1125))
- ✅ Tests: the ones that failed now and then on a busy runner (keeping the computer awake, a
  program or a call to the system that hangs, a stream's time for both its requests, a helper's
  children ending with it, the clipboard used from many threads at once) check what they guard
  by the order things happen in, not by the runner's speed: a fake system that answers when the
  test says, a program that ends when the test lets it, a count of the work done instead of a
  fixed time
- ✅ The Download video button over a video in a feed, or on a site yt-dlp can't read (Douyin):
  when MDM finds nothing on the page, it offers what the tab played for that video, told apart
  from the feed's next one by its length, and says so when it can't tell
  ([#1092](https://github.com/anefzaoui/misterdownloadmanager/issues/1092))
- ✅ No freeze when a video or a gallery finishes on a slow or busy disk: its files are marked as
  downloaded from the internet by the download itself, before it's done, and a rename on
  completion happens beside the window (for [#1103](https://github.com/anefzaoui/misterdownloadmanager/issues/1103))
- ✅ A crash while checking for updates on some computers; a check that goes wrong says why
  ([#1123](https://github.com/anefzaoui/misterdownloadmanager/issues/1123))
- ✅ Torrents: trackers at addresses that can't be on the internet are skipped
- ✅ Declared videos: script text inside a script is not read as a declaration
- ✅ Reading a page's text stops at the right closing tag
- ✅ Torrents with a file and a folder of the same name are refused cleanly
- ✅ Archive volumes with unusual letters in their names no longer close MDM
- ✅ A damaged progress file no longer miscounts a download's size
- ✅ An RSS feed's failed first fetch leaves its backlog a backlog, and an empty search feed still
  gets its episode as news
- ✅ An excluded site is the same site written with the root's dot (`example.com.`), in the app
  and the extension
- ✅ Proxy auto-config follows the address a script was given, and an https address's path stays
  out of the script
- ✅ Tests: the programs tests write and then run (the extraction tests' stand-in for HatchZip,
  the Linux file manager's and the browser helper's) no longer fail now and then with "Text file
  busy" (a file written while another test started a program was still open there for writing
  when it ran); a program of their own writes them, and a test that gets another result says which
- ✅ A video with a long title (an X post's text) no longer fails at 0% with **No such file or
  directory** on Windows: its name is shortened so its download's files fit Windows' path limit,
  and a name or folder too long says so
  ([#1102](https://github.com/anefzaoui/misterdownloadmanager/issues/1102))
- ✅ A gallery of tens of thousands of files already in its folder no longer seems to hang: its
  files are listed in time linear in their number
  ([#1142](https://github.com/anefzaoui/misterdownloadmanager/issues/1142))
- ✅ The notification-area icon is sharp beside the others: it is the hand-made picture of the
  size the taskbar draws it at (16 px at 100 %, 24 at 150 %, 32 at 200 %), drawn again when the
  display's scale changes, instead of the 256 px one Windows shrank
  ([#1161](https://github.com/anefzaoui/misterdownloadmanager/issues/1161))
- ✅ Tests: the checks that a long list is read in linear time, which still failed now and then on
  a busy macOS runner, time one input 16 times as long against 16 short ones (as many items, as
  long a run), take each side's fastest of several runs, and fail at three times as long (a square
  costs 16 times): steady under load, and they catch more of the squares they guard against
- ✅ Tests: a MediaFire download resumed after its address expired is checked request by
  request (nothing it had on disk is asked again, but for the few bytes each part re-reads to
  check the file), not by a total of what the server sent, which grew on a busy runner when a
  part was split while its bytes were on the way
  ([#952](https://github.com/anefzaoui/misterdownloadmanager/issues/952))
- ✅ macOS: a browser hand-off while MDM is hidden from the menu bar opens its window
- ✅ Downloads for Windows on ARM, 32-bit Windows and Linux on ARM, beside the x64 ones: the
  installer, the portable zip and the plain zip; the AppImage, .deb, .rpm and .tar.gz. Each is
  built and tested on its own processor, Update now keeps each copy on its own, and the helpers
  come in each processor's build (no ffmpeg for 32-bit Windows: Helpers says so)
  ([#977](https://github.com/anefzaoui/misterdownloadmanager/discussions/977),
  [#1010](https://github.com/anefzaoui/misterdownloadmanager/discussions/1010))
- ✅ Torrents through a debrid service: a file already at the torrent's place counts as the
  torrent's only at its size; another one stays untouched and the torrent's file comes down
  beside it, numbered ([#1143](https://github.com/anefzaoui/misterdownloadmanager/issues/1143))
- ✅ The progress window's connections table shows connection numbers 10 and up instead of
  **...**: the number column fits its widest number
  ([#1101](https://github.com/anefzaoui/misterdownloadmanager/issues/1101))
- ✅ YouTube: a video the browser's button sends with the page's cookies, refused with 403 or the
  bot check as a signed-in viewer's, is looked up once more without them, as a private window
  gets it; private, members' and age-restricted videos keep them
  ([#686](https://github.com/anefzaoui/misterdownloadmanager/issues/686))
- ✅ RSS feeds: removing a feed turns off the download rules that watched only it, instead of
  widening them to every feed, and the rule says why
  ([#1144](https://github.com/anefzaoui/misterdownloadmanager/issues/1144))
- ✅ **Download File Info**: **...** beside **Save As** opens the system's Save dialog (the
  folder and the file name, the download's type listed), and the name typed there is the one
  saved ([#1088](https://github.com/anefzaoui/misterdownloadmanager/issues/1088))
- ✅ **Download File Info**: **Yes** to the Save dialog's "Replace?" replaces that file under its
  own name once the download is complete (it stays as it was until then); it was saved as
  `name (1)` ([#1088](https://github.com/anefzaoui/misterdownloadmanager/issues/1088))
- ✅ The browser's **Download all links** on a page with thousands of long links: the list goes to
  MDM in parts the browser lets through, and opens in Link grabber whole, as one list; past 1 MB of
  links nothing arrived
- ✅ Browser integration: a copy run from inside a zip (a temporary folder) no longer sets it up
  for itself and leaves the browsers looking for a copy that is gone; MDM takes back a
  registration that leads nowhere at each start, never one that works, and Test browser
  integration says which copy is gone
  ([#818](https://github.com/anefzaoui/misterdownloadmanager/issues/818))
- ✅ Text boxes keep their selection under a right-click, so the menu's Copy and Cut take it
  (Select all, then Copy, copied nothing)
  ([#1084](https://github.com/anefzaoui/misterdownloadmanager/issues/1084))
- ✅ A page that says which video it is about (its JSON-LD, `og:video` or `twitter:player`) gets
  that video from Add URL, Download video and the command line, not the first player written in
  its HTML (a hidden welcome video)
  ([#1076](https://github.com/anefzaoui/misterdownloadmanager/issues/1076))
- ✅ The browser extension's popup has **Hide the download button in full screen**, off as installed: entering full screen hides the **Download video** button at once, as the player's own controls, and the pointer's next move brings it back; on, a page in full screen shows no button at all, for watching without it in the way ([#670](https://github.com/anefzaoui/misterdownloadmanager/issues/670))
- ✅ Windows: MDM listed in Settings → Default apps for MAGNET and .torrent, and Torrent
  settings' switch says when another app chosen there still opens them, and opens that page
  ([#1091](https://github.com/anefzaoui/misterdownloadmanager/issues/1091))
- ✅ A .torrent downloaded in the browser stays with the browser (and your own torrent program)
  while Torrent settings' **Open magnet links and .torrent files with Mister Download Manager**
  is off ([#1058](https://github.com/anefzaoui/misterdownloadmanager/issues/1058))
- ✅ A video in a player embedded from another site (Vimeo's on a film site) is named after the
  page's title, without the site's name, instead of the player's own title
- ✅ No freeze of the window in Link grabber with thousands of links (a big page's links): each
  link's category is worked out once, and a frame goes over the links once, however many
  packages they make ([#1063](https://github.com/anefzaoui/misterdownloadmanager/issues/1063))
- ✅ **Refresh download address** opens the page the download was started from, not the site's
  home page ([#607](https://github.com/anefzaoui/misterdownloadmanager/issues/607))
- ✅ A video's look-up no longer waits 20 s on a server the network drops: 5 s, and once more
  with yt-dlp's own wait only when the look-up failed for a slow server
  ([#1053](https://github.com/anefzaoui/misterdownloadmanager/issues/1053))
- ✅ MediaFire: a download resumed after its address expired asks the file's MediaFire page for a
  fresh one and goes on; a MediaFire file page's link downloads the file
  ([#952](https://github.com/anefzaoui/misterdownloadmanager/issues/952))
- ✅ Chromium browsers: a video (or a PDF, an MP3) the browser would play, taken by MDM, keeps
  the name its server gives it instead of its address's (`main.mkv`)
  ([#948](https://github.com/anefzaoui/misterdownloadmanager/issues/948))
- ✅ A download refused for its site's security certificate says why (expired, not trusted, for
  another name) instead of a bare **Error** (follows [#762](https://github.com/anefzaoui/misterdownloadmanager/issues/762))
- ✅ HTTPS servers with a self-signed, expired or untrusted certificate: when refused, MDM says why
  and offers **Continue once**, **Always for this site** (pinned to the certificate's SHA-256
  fingerprint, site and port) or **Cancel**, with the certificate's issuer, CN, SAN and validity
  dates shown and the failing field in red, with allowed sites listed in **Options → Sites
  Logins → Certificates...** where they can be removed ([#1964](https://github.com/anefzaoui/misterdownloadmanager/issues/1964))
- ✅ **Options → Downloads → Customize "Download progress" dialog → Edit...** works: it can turn
  off the progress window that opens when a download starts; the button was greyed and did
  nothing ([#1041](https://github.com/anefzaoui/misterdownloadmanager/issues/1041))
- ✅ The browser popup's **Never take downloads from <site>** says it worked, with **Undo**
  ([#404](https://github.com/anefzaoui/misterdownloadmanager/issues/404))
- ✅ A download to a disk slower than the network no longer stands still for a second or more
  just after it starts (a second save of its progress came too soon after the first); a server
  whose name the DNS doesn't answer in time says it couldn't be found, not that it didn't answer.
  Two tests that failed now and then on macOS check both without the network or the runner's speed
  ([#782](https://github.com/anefzaoui/misterdownloadmanager/issues/782))
- ✅ Linux, Wayland: MDM chooses its windows' system the same way however it starts (its menu
  entry, the browser's helper, autostart): Wayland's own windows on a scaled screen where nothing
  tells X11 programs the scale (Hyprland, labwc, sway), XWayland elsewhere; **View → Window
  system** to choose ([#624](https://github.com/anefzaoui/misterdownloadmanager/issues/624))
- ✅ A PDF a page shows in a frame, an embed or an object goes to MDM like one opened from a link,
  in Chromium browsers and Firefox; a page's own PDF viewer keeps the file it reads
  (part of [#1087](https://github.com/anefzaoui/misterdownloadmanager/issues/1087))
- ✅ The sites in **Don't start downloading automatically from the following sites** take their
  subdomains and the files their pages link to on another server (a CDN), as the Download panels'
  list does
  ([#1049](https://github.com/anefzaoui/misterdownloadmanager/issues/1049))
- ✅ The menu bar with a screen reader: Alt opens it again, and the screen reader says each item
  as Alt, F10 or the arrows reach it; Shift+F10's menus too
  ([#328](https://github.com/anefzaoui/misterdownloadmanager/issues/328))
- ✅ Windows with Direct3D 12: the progress window no longer flashes a stretched picture when
  Show details or Hide details changes its size
  ([#471](https://github.com/anefzaoui/misterdownloadmanager/issues/471))
- ✅ Videos looked up about a second sooner on Windows (yt-dlp's folder build, which doesn't unpack
  itself at every start), and the video button's look-up starts once the pointer rests on it;
  in a private window only on the click (for
  [#1053](https://github.com/anefzaoui/misterdownloadmanager/issues/1053))
- ✅ Extracting archives: the size limit covers every entry, also the ones left out, and
  cancelling stops there too
  (part of [#37](https://github.com/anefzaoui/misterdownloadmanager/issues/37))
- ✅ No reconnecting in waves on a shared line: a connection is measured against its share of
  what the connections bring together, not the speed the first one had alone
  ([#896](https://github.com/anefzaoui/misterdownloadmanager/pull/896))
- ✅ Download panels (the video button): site exclusions support wildcards (`*`) like `*.youtube.*` or `youtube.*` ([#759](https://github.com/anefzaoui/misterdownloadmanager/issues/759))
- ✅ Firefox: one Download video button over a video, not two, after the extension is updated while
  it shows (seen on YouTube in full screen)
  ([#336](https://github.com/anefzaoui/misterdownloadmanager/issues/336))
- ✅ Alt+click (Option+click on a Mac) leaves a download to the browser in Firefox too, where it
  did nothing, and when the link redirects or a page's script starts the download
  ([#332](https://github.com/anefzaoui/misterdownloadmanager/issues/332))
- ✅ Left and Right in Download File Info's Save As box and Add URL's Address box move the caret,
  no longer the focus to the button beside the box
  ([#812](https://github.com/anefzaoui/misterdownloadmanager/pull/812))
- ✅ The progress window shows no scroll bars over content that fits at an interface size above
  100 % (125 %), where the window's client comes back a pixel short of its content
  ([#672](https://github.com/anefzaoui/misterdownloadmanager/issues/672))
- ✅ Less memory during fast downloads to a slower disk: what waits for the disk stays within its
  256 MB as allocated (a 4 GB download: 967 MB in 0.5.2, 523 MB now with the window open)
- ✅ Windows and macOS: **Options → General → Shortcut to show or hide window**: a global
  shortcut of two or three keys that shows or hides MDM's window from any program
  ([#558](https://github.com/anefzaoui/misterdownloadmanager/issues/558))
- ✅ Linux: no crash when fontconfig offers a font MDM can't draw with (an old bitmap font for
  Japanese or for the symbols): the best font that scales and MDM can read is used instead, and
  no font MDM can't read reaches its windows on any system
  ([#931](https://github.com/anefzaoui/misterdownloadmanager/issues/931),
  [#1412](https://github.com/anefzaoui/misterdownloadmanager/issues/1412))
- ✅ Bangla reviewed by a native speaker: the main window, the list, the progress window, the
  dialogs and the tray, with the menus' letters on English letters
  ([#927](https://github.com/anefzaoui/misterdownloadmanager/pull/927))
- ✅ Menus' keyboard letters: no two items of one menu share one. Arrange files' By Status has U, so A
  reaches By Date Added ([#926](https://github.com/anefzaoui/misterdownloadmanager/issues/926),
  [#928](https://github.com/anefzaoui/misterdownloadmanager/pull/928)); the list's blank-space menu
  adds a download with N, so A reaches Select all; View → Text has X. A test checks every menu
  MDM builds, in English and in the languages that keep its letters
- ✅ Windows 10: no FSI and PDI boxes around a file's name in the taskbar's preview and tip of a
  progress window, or in the notification-area icon's tip; right-to-left titles keep their order
  ([#919](https://github.com/anefzaoui/misterdownloadmanager/issues/919))
- ✅ Windows: Open starts the program Windows has for the file's type (7-Zip for a .zip when it
  opens them), as a double-click in Explorer does, instead of failing and showing the folder
  ([#811](https://github.com/anefzaoui/misterdownloadmanager/issues/811),
  [#854](https://github.com/anefzaoui/misterdownloadmanager/pull/854))
- ✅ The download list's column lines run straight from the header down: the rows' lines sat a
  pixel to the right of the header's dividers
  ([#924](https://github.com/anefzaoui/misterdownloadmanager/issues/924))
- ✅ With a style theme (Metro, Adwaita, Aero…), windows minimize, maximize and restore with
  Windows' animation, as with Classic, and fade out into the notification area; on Windows 10
  without its own title bar showing over MDM's for those frames
  ([#874](https://github.com/anefzaoui/misterdownloadmanager/issues/874))
- ✅ Windows 10 with a style theme (Metro, Adwaita, Aero…): no black band above the main window's
  title bar, and its menus and clicks land where they show; framed as on Windows 11, as the
  progress window already was ([#802](https://github.com/anefzaoui/misterdownloadmanager/issues/802))
- ✅ An idle MDM no longer redraws its window each second to watch the clipboard for copied
  links: the watch runs on its own thread and wakes the window only for a new text (with
  Windows' software renderer, idle MDM went from most of a processor core to a sixth of it)
  ([#847](https://github.com/anefzaoui/misterdownloadmanager/issues/847))
- ✅ Windows: a graphics card without Direct3D 12 (Intel's HD Graphics 3000 to 5500, older AMD
  Radeon cards) draws with OpenGL, then with Direct3D 12 on Windows' own software renderer (WARP)
  once OpenGL fails there: it can't start, is too old, shows no first window, or MDM freezes
  inside its driver (read from the freeze report); remembered, **View → Draw with** says why, and
  choosing **OpenGL** tries it again ([#847](https://github.com/anefzaoui/misterdownloadmanager/issues/847))
- ✅ Chinese, Japanese and Korean: interface text is at least 12 px (the theme's `font.cjk`) and
  is drawn by the same DirectWrite rasterizer as Latin, so it reads larger and stays sharp at
  110–120 % interface sizes instead of thinning out; English and the other languages keep their
  sizes ([#837](https://github.com/anefzaoui/misterdownloadmanager/issues/837))
- ✅ Help: videos that need you signed in, in short: the button over the video brings the page's
  own cookies, Options reads a browser profile's for pasted links and playlists (a separate
  profile with a spare account works well), and why some videos and networks need it (from
  [#721](https://github.com/anefzaoui/misterdownloadmanager/issues/721))
- ✅ A video whose picture and sound can't be joined says so in full and why, and that its downloaded
  parts stay in the folder for Resume; deleting it with its files removes them
- ✅ Tests: the merge's percentages, which a slow macOS runner once saw go back (the test's fake
  ffmpeg rewrote its file, read empty between two writes), never go back: the app holds them, and
  the test writes its file as ffmpeg does, empties it once on purpose and checks the end is reached
- ✅ Torrents: File Properties closes with OK, instead of asking for an http(s) or ftp(s)
  address; a torrent's magnet link is shown read only there
  ([#904](https://github.com/anefzaoui/misterdownloadmanager/issues/904))
- ✅ Tests: the test server's HLS videos carry a real picture (H.264), so its video and sound
  tracks merge into one file as a site's do; its video tracks held only sound, which made the
  merge fail ("Error opening output files: Invalid argument"). Real sites' videos merged already
- ✅ macOS: .torrent files open in MDM from Finder (double-click, Open With, the Dock's icon) and
  magnet links from the browser, and Torrent settings can make MDM their default app there
  ([#698](https://github.com/anefzaoui/misterdownloadmanager/issues/698))
- ✅ Windows 10: menus and submenus have a visible border (drawn by MDM in the theme's menu
  border colour; Windows 11 keeps its own)
  ([#2368](https://github.com/anefzaoui/misterdownloadmanager/issues/2368))
- ✅ Windows: a menu closes at once when you click outside MDM, instead of 0.4 seconds later
  ([#859](https://github.com/anefzaoui/misterdownloadmanager/issues/859))
- ✅ Windows: programs MDM starts (an update's installer, a browser, the power options) start
  beside the window, which no longer waits while an antivirus checks them
  ([#846](https://github.com/anefzaoui/misterdownloadmanager/issues/846))
- ✅ No "The window stopped responding" report in the first minute after the computer wakes from
  sleep, while its disk, network and screen come back: such a stall is logged, and reported only
  if it lasts longer; every freeze report says what the window was doing when it stopped
  ([#574](https://github.com/anefzaoui/misterdownloadmanager/issues/574),
  [#613](https://github.com/anefzaoui/misterdownloadmanager/issues/613))
- ✅ A stream the browser played (an .m3u8) is looked up and downloaded with the Referer, Origin
  and cookies the browser sent with it, for its playlists and every piece too: a site's video
  server that serves its own pages' players only answered 403
  ([#900](https://github.com/anefzaoui/misterdownloadmanager/issues/900))
- ✅ A video of unknown size no longer reads 99.9 % from its first second while yt-dlp downloads it,
  and a video named after a page titled with its file's name gets its extension once (Dropbox's
  `Episode 31.mp4.mp4`) ([#622](https://github.com/anefzaoui/misterdownloadmanager/issues/622))
- ✅ Tests: the crash reports' end-to-end tests find their crashing example where Rust 1.100's
  Cargo builds the tests (in its build folder, no longer in deps/), as well as where earlier ones
  did ([#934](https://github.com/anefzaoui/misterdownloadmanager/issues/934))
- ✅ Where a download's server is: shown once the server answered, its address and round trip
  together, not a round trip alone (twice too long over https) while a slow server answers; it
  also made a test fail now and then on Linux
  ([#933](https://github.com/anefzaoui/misterdownloadmanager/issues/933))
- ✅ Tests: the slow disk's model is checked on its own clock, and the speed limiter's and a DNS
  check on Tokio's paused one, instead of the time a busy runner takes (one failed on macOS)
- ✅ Tests: the five that checked a long list is read in linear time against a fixed number of
  seconds (one failed on a slow macOS runner) now time the same work at two sizes, eight times
  apart, and fail only when the larger one costs over 24 times as much (a square costs 64 times),
  whatever the machine's speed
- ✅ Touch screens: a tap on a menu's item chooses it (the menu bar's, right-click menus,
  drop-downs), where only a mouse could
  ([#733](https://github.com/anefzaoui/misterdownloadmanager/issues/733))
- ✅ A video's Address is its file's (the stream MDM downloads) in the progress window, Download
  complete and File Properties, its page the web page it was obtained from; a download's page and
  Referer are kept after a restart
  ([#795](https://github.com/anefzaoui/misterdownloadmanager/issues/795))
- ✅ The progress window's connections table while a video downloads: MDM's own connections (as
  many as Options → Connection gives), and yt-dlp's one connection while it looks the page up or
  downloads a live stream itself, instead of an empty table
  ([#793](https://github.com/anefzaoui/misterdownloadmanager/issues/793))
- ✅ After the last byte, the progress window says **Verifying… (45%)** or **Merging… (45%)**
  and the list's Status column, wider by default, **Checking 45%** or **Merging 45%** (the
  whole words in its tip), the bar
  showing it in the accent colour, no transfer rate and no connection still receiving, and
  **Finishing…** rather than **Connecting…**; a finished download's map of parts has no gaps
  ([#736](https://github.com/anefzaoui/misterdownloadmanager/issues/736))
- ✅ Windows: the file dragged out of **Download complete** is moved or copied as Explorer does
  it (moved on the same drive or with Shift, copied to another drive or with Ctrl), no longer
  always copied, and its download follows a moved file to its new place; where MDM can't learn
  the new place, **Open** and **Open folder** say the file was moved elsewhere
  ([#869](https://github.com/anefzaoui/misterdownloadmanager/issues/869))
- ✅ Windows: a graphics card whose OpenGL is older than 3.0 and that has no Direct3D 12 (Intel's
  first HD Graphics) no longer draws MDM's windows as garbage: MDM notices that OpenGL, draws
  with Direct3D on Windows' own software renderer (WARP) instead, from then on, and **View → Draw
  with** says why; the reporter confirmed WARP draws it right
  ([#835](https://github.com/anefzaoui/misterdownloadmanager/issues/835))
- ✅ System helper detection on Windows and Unix: yt-dlp, ffmpeg, gallery-dl and JS runtimes
  (deno, node, quickjs, bun) are discovered across package managers (WinGet, Scoop, Chocolatey,
  Homebrew, Flatpak, Nix), pip environments and standard directories; a bgutil Proof-of-Origin
  Token (POT) provider the person already runs is detected (a server on 127.0.0.1:4416, a
  `bgutil-pot` binary, an installed yt-dlp plugin), never downloaded or started by MDM
- ✅ A helper (yt-dlp, ffmpeg, gallery-dl) that can't be downloaded says which server and why
  (not found, refused, no answer, a secure connection an antivirus or a proxy reads, GitHub's
  limit on requests, cut short) and what to do; its release list goes through the proxy set in
  Options, as its download did ([#816](https://github.com/anefzaoui/misterdownloadmanager/issues/816))
- ✅ Link grabber lists a web page's links when given the page's address (pasted, copied, in
  a list), as the browser's "Download all links" does, instead of only the page itself
  ([#705](https://github.com/anefzaoui/misterdownloadmanager/issues/705))
- ✅ Windows: **Open with...** shows Windows' "Select an app to open this file" again, for
  files whose name or folder has a space too
  ([#720](https://github.com/anefzaoui/misterdownloadmanager/issues/720))
- ✅ A file host's web page (a countdown, a captcha, DropMeFiles', dailyuploads') is never saved
  under the archive's name and called finished: the download stops, says the site sent its page
  and to finish in the browser, and the progress window's **Open in browser** opens the link
  there. The page is told by its first bytes too, when it comes as the file's own type or under
  its name, by the size the browser announced, and on resume, which keeps the data already
  downloaded ([#701](https://github.com/anefzaoui/misterdownloadmanager/issues/701),
  [#692](https://github.com/anefzaoui/misterdownloadmanager/issues/692))
- ✅ **Embed chapters**: a video's chapters go into the downloaded file (with ffmpeg), on by
  default, in the Download video window under Subtitles
  ([#827](https://github.com/anefzaoui/misterdownloadmanager/issues/827))
- ✅ A YouTube video that lists only the sound says why: yt-dlp has no JavaScript runtime. The
  video window, the menu over a video and the command line say to install Node.js or Deno, with
  a link to the help page's commands for each system
  ([#852](https://github.com/anefzaoui/misterdownloadmanager/issues/852))
- ✅ Video helpers: the JavaScript runtime yt-dlp is given is looked for more carefully
- ✅ Linux: no freeze of the window where the session bus doesn't answer (a session started
  without D-Bus, a bus that hangs): the tray icon is set up beside the window, which carries on
  without it until the bus answers, and gets it then, however late
  ([#828](https://github.com/anefzaoui/misterdownloadmanager/issues/828))
- ✅ Looking up a new video (put online in the last two days) no longer fails with "Permission
  denied" in MDM's install folder, or in `System32` when MDM started with Windows: the helpers
  run in your temporary folder, or MDM's own if that one can't be written; on Windows a file
  opened from MDM starts in its own folder
  ([#834](https://github.com/anefzaoui/misterdownloadmanager/issues/834),
  [#1216](https://github.com/anefzaoui/misterdownloadmanager/issues/1216))
- ✅ A video a site sends through a program's address (`stream.php?file=…`,
  `remote_control.php`) is named by what it is: the page's title (or the address's `file=` name)
  and its real type, `Lecture.mp4`, not `stream.php`; the browser's media list shows that name
  and type, and the Download video window saves it instead of failing on its `.php`
  ([#695](https://github.com/anefzaoui/misterdownloadmanager/issues/695),
  [#800](https://github.com/anefzaoui/misterdownloadmanager/issues/800))
- ✅ The issue tracker: an issue waiting for details from its reporter is labelled "needs info";
  with no answer 14 days after our question it closes with a note, and the reporter's reply
  opens it again
- ✅ Ideas move to GitHub Discussions (Ideas), where they can be talked over and voted on; the
  issue form for them points there
- ✅ **Add batch download from clipboard** reads every link copied (a list, a forum post): http,
  ftp and magnet links, each once, ticked in Link grabber, started or queued together with one
  summary at the end; a copied address with a number in it (`…/ep01.mp4`) opens Batch download
  with its pattern; also in the tray menu, and Ctrl+B. Copying several links no longer opens
  Download File Info with them run together
  ([#709](https://github.com/anefzaoui/misterdownloadmanager/issues/709),
  [#780](https://github.com/anefzaoui/misterdownloadmanager/issues/780))
- ✅ Windows: downloads follow the Group Policy "Do not preserve zone information in file
  attachments", as browsers' do; **Options → Save to → Mark downloaded files as coming from
  the internet** (on by default) turns the mark off for MDM alone, on every system
  ([#813](https://github.com/anefzaoui/misterdownloadmanager/issues/813))
- ✅ **Tasks → Import** reads link lists saved with a UTF-16 byte-order mark
  ([#2296](https://github.com/anefzaoui/misterdownloadmanager/issues/2296))
- ✅ No freeze of the window on **Tasks → Import** of a large file, or of one that isn't a list
  (a video, an archive, another program's backup): it is read beside the window, the status strip
  says "Reading …", a file over 64 MB is refused with a message, and Link grabber takes 10,000
  links at once ([#805](https://github.com/anefzaoui/misterdownloadmanager/issues/805))
- ✅ A video quality's size is the size of what downloads: each line of the Download video window
  and of the browser's menu is the very video and sound it was sized from, and a size that is
  only an estimate shows as about ("~532 MB"); a portrait 4K video showed 3.79 GB and downloaded
  532 MB ([#801](https://github.com/anefzaoui/misterdownloadmanager/issues/801))
- ✅ Video qualities show their codec, frame rate and HDR (`2160p · VP9 · 60 fps · HDR`), and AV1,
  VP9 and H.264, HDR and SDR of one resolution are each their own choice; the best stays first
  ([#755](https://github.com/anefzaoui/misterdownloadmanager/issues/755))
- ✅ Fewer Download complete windows: downloads added together (a playlist, a batch, Link
  grabber's links) show one summary once all are done, with how many finished and which failed,
  Open folder and Show in list; a single download keeps its window
  ([#766](https://github.com/anefzaoui/misterdownloadmanager/issues/766)). **Snooze** in Download complete keeps it away for
  30 minutes, 1 hour, 8 hours or until MDM restarts, and Options → Downloads says until when, with
  Resume now ([#741](https://github.com/anefzaoui/misterdownloadmanager/issues/741))
- ✅ WinGet in the install steps: the README, the help and the website's download page give
  `winget install AhmedNefzaoui.MisterDownloadManager` and `winget upgrade`
  ([#798](https://github.com/anefzaoui/misterdownloadmanager/issues/798))
- ✅ The Download video button, redesigned ([#703](https://github.com/anefzaoui/misterdownloadmanager/issues/703)): MDM looks the video up as the
  button appears and the button names the best quality, which one click downloads; a plain file
  downloads as a file; its menu lists every quality; after a click it says what happened in its
  own colour, with Show, Open post, Get MDM and Retry, or Turn on
- ✅ The video button no longer comes back on play or pause, and fades sooner (part of
  [#741](https://github.com/anefzaoui/misterdownloadmanager/issues/741))
- ✅ No freeze of the window while it checks Windows' light or dark mode and the registry takes
  seconds to answer: the system's look and the theme files are read beside the window
  ([#719](https://github.com/anefzaoui/misterdownloadmanager/issues/719))
- ✅ Windows 10: no black band above the progress window's title bar, and clicks land on its
  buttons again ([#620](https://github.com/anefzaoui/misterdownloadmanager/issues/620),
  [#772](https://github.com/anefzaoui/misterdownloadmanager/issues/772)): the progress window and
  the style themes' dialogs are framed as on Windows 11, without a hidden title bar
- ✅ Windows: download progress on each download window's taskbar button, alongside the main
  window's existing combined progress
  ([#678](https://github.com/anefzaoui/misterdownloadmanager/issues/678))
- ✅ Fast downloads to a hard disk keep going past the first gigabytes: no more freezes of 7 to
  10 s once the system's cache is full, and no connection replaced as "much slower" for waiting on
  the disk; a disk slower than the network slows the download down evenly
  ([#782](https://github.com/anefzaoui/misterdownloadmanager/issues/782))
- ✅ Windows: MDM starts on a PC without Microsoft's Visual C++ runtime, or with the wrong copy of it
  (0xc000007b at setup's end): the runtime is inside MDM's programs
  ([#785](https://github.com/anefzaoui/misterdownloadmanager/issues/785))
- ✅ Videos in one file (YouTube's qualities and their sound, most sites' MP4s) come down through
  MDM's own downloader: yt-dlp finds them, then every connection Options → Connection gives, the
  speed limits (a change applies at once), pause and resume like a file, after a restart too,
  and a fresh address from yt-dlp when one expires (part of
  [#769](https://github.com/anefzaoui/misterdownloadmanager/issues/769))
- ✅ Videos in pieces (HLS) tested stopped and continued, after a restart, with expiring and failing
  pieces, AES-128, byte ranges, discontinuities and several sounds and pictures (AC-3, MP2, HEVC,
  MPEG-2), each checked for its length and a clean decode: the pieces on disk count only for the same
  stream and list, a sound an MP4 can't hold (LATM) is saved as MPEG-TS instead of failing, parts of
  one file a server sends whole are cut from it, a piece cut off without a length is asked again
- ✅ Videos sent in pieces (HLS, DASH) through MDM's own downloader too, several pieces at once
  (as many as a file's connections), AES-128 pieces decrypted, expired pieces' addresses asked of
  yt-dlp again ([#531](https://github.com/anefzaoui/misterdownloadmanager/issues/531), part of
  [#769](https://github.com/anefzaoui/misterdownloadmanager/issues/769))
- ✅ YouTube videos with an ad before them come down through MDM's own downloader: it waits, as
  yt-dlp does, until YouTube serves their streams (403 before then)
  ([#1655](https://github.com/anefzaoui/misterdownloadmanager/issues/1655))
- ✅ Image galleries through MDM's own downloader: gallery-dl lists the pictures, MDM brings
  them in 4 at a time under the speed limits, gallery-dl fetches only what is left
  ([#769](https://github.com/anefzaoui/misterdownloadmanager/issues/769))
- ✅ Sites behind Akamai's bot check (a 403 page for MDM, the file for a browser) download, through the
  browser-like connection ([#771](https://github.com/anefzaoui/misterdownloadmanager/issues/771))
- ✅ Crash and freeze reports no longer have their log's end filled with warnings about the
  file-type icons ([#767](https://github.com/anefzaoui/misterdownloadmanager/issues/767))
- ✅ Videos and image galleries keep to the speed limits (for one file, their own, and all
  downloads together), and start again with a new one when it changes; one started while the
  Scheduler's download limit is reached waits
  ([#708](https://github.com/anefzaoui/misterdownloadmanager/issues/708))
- ✅ The browser's Download video button in right-to-left languages: its corners and divider follow the text direction, so its outline stays whole
- ✅ Download video: a title with line breaks stays on one line, shortened with "..." and shown
  whole on hover, instead of drawing its extra rows over the list and past the window (part of
  [#350](https://github.com/anefzaoui/misterdownloadmanager/issues/350))
- ✅ A freeze of the download windows on a drive slow to answer (a sleeping disk, a USB drive, a
  network folder): Download File Info's numbered name, Show in folder, Download complete and
  creating a missing folder ask the disk beside the window
  ([#743](https://github.com/anefzaoui/misterdownloadmanager/issues/743),
  [#751](https://github.com/anefzaoui/misterdownloadmanager/issues/751))
- ✅ **Deferred Rename** on a download's **Download status** tab: save a new name while downloading to rename the finished file's stem (and video subtitles) or an exclusive finished folder on completion, leaving shared/save or pre-existing folders, split-archive volumes and single-file torrents under their original names ([#655](https://github.com/anefzaoui/misterdownloadmanager/pull/655))
- ✅ Links added by hand go with the User-Agent of your default browser, at the version you have
  (Chrome, Edge, Brave, Opera, Vivaldi, Firefox, Safari), instead of a years-old one; **Automatic**
  in Options, or one you type (part of
  [#668](https://github.com/anefzaoui/misterdownloadmanager/issues/668))
- ✅ Linux freeze and crash reports name MDM's functions again, and the right ones: the stack of
  a program whose code begins a page after its start (0.5.0's) was read at the wrong place, so
  reports showed only system libraries, or names from elsewhere in MDM
  ([#661](https://github.com/anefzaoui/misterdownloadmanager/issues/661))
- ✅ Windows: a freeze in the C runtime's memory routines, where the window hardly ran, is
  reported as a computer too busy or slow to load MDM from disk, not as a deadlock
  ([#663](https://github.com/anefzaoui/misterdownloadmanager/issues/663))
- ✅ macOS: helpers opened from Finder find Homebrew's Deno and ffmpeg, so YouTube formats
  load ([#659](https://github.com/anefzaoui/misterdownloadmanager/issues/659))
- ✅ The website is named as the official one in the README, the browser add-on and the
  site's data for search engines
- ✅ Left click on the tray icon toggles the main window (on Windows also with the icon under
  the taskbar's ^), and browser downloads open only their dialog when the main window is
  hidden or minimized ([#520](https://github.com/anefzaoui/misterdownloadmanager/pull/520))
- ✅ Debrid accounts: signing in by code opens only the service's own page
- ✅ A speed limit raised or turned off applies at once, to the connections already waiting
  under the old one too ([#621](https://github.com/anefzaoui/misterdownloadmanager/issues/621))
- ✅ The build and release workflows: each job gets only the permissions it needs, and every
  action and release tool is pinned to an exact version
- ✅ A freeze on a slow disk, the data folder looked up on every tick
  ([#565](https://github.com/anefzaoui/misterdownloadmanager/issues/565))
- ✅ A `funding.json` file, the open format funds use to find projects and what they need
- ✅ The tools that send the browser extension to the stores, at their current versions
- ✅ macOS: downloads to a network volume (SMB, AFP, NFS), refused for "0 bytes free"
  ([#623](https://github.com/anefzaoui/misterdownloadmanager/issues/623))
- ✅ Helium: MDM offers it the extension on Linux and macOS, through Helium's own services, the Linux
  packages' helper files cover it, and the docs say how to add the extension in Helium
  ([#685](https://github.com/anefzaoui/misterdownloadmanager/issues/685))
- ✅ Torrents: the window no longer freezes while torrents run on a busy or slow disk: their numbers
  are read beside the window instead of waiting on the torrent engine
  ([#693](https://github.com/anefzaoui/misterdownloadmanager/issues/693))
- ✅ Sites that let only browsers through (Cloudflare's bot check, FileHippo's 412): MDM tries once
  more connecting the way a browser does, with the cookies it has for that site (part of
  [#668](https://github.com/anefzaoui/misterdownloadmanager/issues/668))
- ✅ Downloads through the browser-like connection use all their connections, each asking for its
  part, and fall back to one when a site refuses parts there; a stream's pieces behind a bot check
  are asked that way too ([#668](https://github.com/anefzaoui/misterdownloadmanager/issues/668),
  [#1289](https://github.com/anefzaoui/misterdownloadmanager/issues/1289))
- ✅ Downloads from FileHippo no longer fail at once with 412 Precondition Failed: a link the site
  refuses goes on from where the browser's own download of it had reached, then through the
  browser-like connection above
  ([#630](https://github.com/anefzaoui/misterdownloadmanager/issues/630))
- ✅ Download video: a sound-only choice (MP3, a playlist as sound) saves in the Music folder and is
  listed under Music ([#611](https://github.com/anefzaoui/misterdownloadmanager/issues/611))
- ✅ Linux and macOS: the system's gallery-dl is used when MDM has none of its own, as yt-dlp is
  ([#571](https://github.com/anefzaoui/misterdownloadmanager/issues/571))
- ✅ Linux and macOS: the system's yt-dlp is used when MDM has none of its own, and Helpers can
  switch to MDM's copy ([#452](https://github.com/anefzaoui/misterdownloadmanager/issues/452))
- ✅ The Download video button lists the video's qualities, with their sizes, in a menu on the page,
  video and audio in their own tabs. Picking a quality follows **Show start download dialog**:
  when enabled, Download video opens with that quality selected for confirmation; when disabled,
  the choice starts or enters the main queue according to Options. A hidden main window stays
  hidden. "Open in Mister Download Manager…" keeps the Download video window
  ([#1114](https://github.com/anefzaoui/misterdownloadmanager/pull/1114)).
  A stream the page plays (HLS) is listed at once, the same video asked again within 10
  minutes opens at once, and the pick starts without looking the video up a second time
  video and audio in their own tabs: the one picked downloads at once with only its progress window,
  MDM's main window staying where it is; "Open in Mister Download Manager…" keeps the Download video
  window. A stream the page plays (HLS, including safe same-scheme variants on another CDN, and
  static single-period DASH `.mpd` manifests) is listed at once; opening Download video reuses a
  recent lookup only for a matching browser request context, and direct `.m3u8` or `.mpd` links
  skip the page scrape. The pick starts without looking the video up a second time
  video and audio in their own tabs. Picking a quality follows **Show start download dialog**:
  when enabled, Download video opens with that quality selected for confirmation; when disabled,
  the choice starts or enters the main queue according to Options. A hidden main window stays
  hidden. "Open in Mister Download Manager…" keeps the Download video window
  ([#1114](https://github.com/anefzaoui/misterdownloadmanager/pull/1114)).
  A stream the page plays (HLS) is listed at once, the same video asked again within 10
  minutes opens at once, and the pick starts without looking the video up a second time
  video and audio in their own tabs: the one picked downloads at once with only its progress window,
  MDM's main window staying where it is; "Open in Mister Download Manager…" keeps the Download video
  window. A stream the page plays (HLS, including safe same-scheme variants on another CDN, and
  static single-period DASH `.mpd` manifests) is listed at once; opening Download video reuses a
  recent lookup only for a matching browser request context, and direct `.m3u8` or `.mpd` links
  skip the page scrape. The pick starts without looking the video up a second time
  ([#449](https://github.com/anefzaoui/misterdownloadmanager/pull/449))
- ✅ Picking a video quality already in the list (the menu over a video, the Download video window)
  follows Options' duplicate setting instead of downloading it again
  ([#449](https://github.com/anefzaoui/misterdownloadmanager/pull/449))
- ✅ The progress window's bar glides instead of moving in steps
  ([#449](https://github.com/anefzaoui/misterdownloadmanager/pull/449))
- ✅ The download speed shown is steady: an average of the last few seconds whatever the frame
  rate, its figure (and the time left) changing twice a second, together in the list, the progress
  window, the status bar and the tray's tip
  ([#1176](https://github.com/anefzaoui/misterdownloadmanager/issues/1176))
- ✅ A stream's qualities (HLS) show a size in the Download video window, estimated from their
  bitrate and the video's length
  ([#449](https://github.com/anefzaoui/misterdownloadmanager/pull/449))
- ✅ Torrents: an **Upload speed** column in the download list, beside **Transfer rate** (part of
  [#357](https://github.com/anefzaoui/misterdownloadmanager/issues/357))
- ✅ Cancel in Download File Info asks whether the downloads waiting behind it are cancelled too (a
  browser selection's arrive one by one)
  ([#394](https://github.com/anefzaoui/misterdownloadmanager/issues/394))
- ✅ The browser's video button over a video in a feed sends the post the video sits in (LinkedIn,
  Facebook, X, Instagram, Reddit, TikTok, Vimeo, Dailymotion, and a post's own link on other sites),
  else the video's own file, else it says to open the post, instead of the feed's address where
  yt-dlp found nothing ([#689](https://github.com/anefzaoui/misterdownloadmanager/issues/689));
  checked on a signed-in LinkedIn feed and Facebook's video pages, Facebook's feed posts still to
  check ([#643](https://github.com/anefzaoui/misterdownloadmanager/issues/643))
- ✅ Torrents: a pause landing while a piece is being checked no longer leaves the torrent one piece
  short until MDM restarts: the piece is downloaded again
  ([#706](https://github.com/anefzaoui/misterdownloadmanager/issues/706))
- ✅ Windows: the tray icon's menu follows MDM's look, dark or light, on Windows 10 and 11
  ([#682](https://github.com/anefzaoui/misterdownloadmanager/issues/682))
- ✅ Torrents: magnet links without trackers find peers where the DHT's first nodes don't answer:
  four public routers asked together, the IPv6 nodes kept for the next start, and the port picked
  kept from one start to the next
  ([#650](https://github.com/anefzaoui/misterdownloadmanager/issues/650))
- ✅ Windows: the window no longer stops on a stalled system (a disk held for a restore point or a
  backup, for one) to check its title bars' colours: they are set once, when a window opens or the
  theme changes; MDM's log and the RSS feeds are written beside the window too
  ([#633](https://github.com/anefzaoui/misterdownloadmanager/issues/633),
  [#583](https://github.com/anefzaoui/misterdownloadmanager/issues/583),
  [#513](https://github.com/anefzaoui/misterdownloadmanager/issues/513))
- ✅ Windows: no crash when the clipboard is read in two places at once (the clipboard monitor and
  Add URL, or a paste in a text box): every read and write of it goes one at a time
  ([#629](https://github.com/anefzaoui/misterdownloadmanager/issues/629),
  [#1103](https://github.com/anefzaoui/misterdownloadmanager/issues/1103))
- ✅ The window no longer waits on the program that owns the clipboard when it doesn't answer (Linux
  especially): a text box's right-click menu, Add URL, Add batch download, Add torrent and Download
  video read the clipboard beside the window, and fill in a copied link when it comes (follows
  [#418](https://github.com/anefzaoui/misterdownloadmanager/issues/418))
- ✅ Categories without their own folder follow General's folder (`Video`, `Music`, `Torrents` inside
  it), and Add torrent starts with the Torrents category's folder instead of flipping from General
  when the metadata arrives ([#556](https://github.com/anefzaoui/misterdownloadmanager/issues/556),
  [#550](https://github.com/anefzaoui/misterdownloadmanager/issues/550))
- ✅ Windows: dragging a file out of Download complete no longer holds up the window for as long as
  the program under the pointer takes: the drag runs beside the window
  ([#561](https://github.com/anefzaoui/misterdownloadmanager/issues/561))
- ✅ The video button keeps one corner over YouTube's thumbnail previews, within the pointer's reach
  ([#560](https://github.com/anefzaoui/misterdownloadmanager/issues/560)), and over a player whose
  settings button comes and goes as the pointer moves, checked in a real browser
  ([#899](https://github.com/anefzaoui/misterdownloadmanager/issues/899))
- ✅ Menus: moving on from an item with a submenu closes the submenu at once, and only the item under
  the pointer is lit ([#579](https://github.com/anefzaoui/misterdownloadmanager/issues/579))
- ✅ Chromium browsers: a download MDM's extension leaves to the browser keeps the file name and
  folder another extension gives it (Save In's)
  ([#578](https://github.com/anefzaoui/misterdownloadmanager/issues/578))
- ✅ Without ffmpeg, YouTube's sound alone comes from a format sent as one file, and HLS pieces are
  saved as what they are, not as an `.mp4` no player opened
  ([#569](https://github.com/anefzaoui/misterdownloadmanager/issues/569))
- ✅ A progress window with a title of 256 characters or more gets MDM's own title bar, not the
  system's above it, so its buttons answer (part of
  [#540](https://github.com/anefzaoui/misterdownloadmanager/issues/540), with the Windows 10 fix
  above)
- ✅ macOS 15 and later: Chinese text finds PingFang again, which moved into the system's font assets
  ([#541](https://github.com/anefzaoui/misterdownloadmanager/issues/541))
- ✅ The video button goes when it is switched off, or its site listed, in Options, in pages already
  open ([#532](https://github.com/anefzaoui/misterdownloadmanager/issues/532)); and comes in a page
  opened while the browser couldn't reach MDM once it can, without a reload
  ([#474](https://github.com/anefzaoui/misterdownloadmanager/issues/474))
- ✅ macOS: Persian and other Arabic-script file names show their letters in the download list, not
  boxes ([#533](https://github.com/anefzaoui/misterdownloadmanager/issues/533))
- ✅ A server's refusal page is no longer saved under the document's name and shown as complete,
  where the browser had the file: a web page where a file was expected stops with an error (part of
  [#533](https://github.com/anefzaoui/misterdownloadmanager/issues/533))
- ✅ macOS: Download File Info opens in front of the browser that asked for it
  ([#484](https://github.com/anefzaoui/misterdownloadmanager/issues/484))
- ✅ macOS: MDM's icon shows in the menu bar, so closing the window keeps MDM running there instead
  of quitting ([#529](https://github.com/anefzaoui/misterdownloadmanager/issues/529))
- ✅ The video button fades after a click on the player, in fullscreen too, and stays while you use
  the keyboard; its browser test runs before the one that turns the button off
  ([#480](https://github.com/anefzaoui/misterdownloadmanager/issues/480))
- ✅ The video button stays over a hover-to-play preview (YouTube's thumbnails) long enough to be
  clicked ([#503](https://github.com/anefzaoui/misterdownloadmanager/issues/503))
- ✅ Add URL's **Use authorization** shows the login Options → Sites Logins has for the address, the
  one the download uses ([#511](https://github.com/anefzaoui/misterdownloadmanager/issues/511))
- ✅ Windows: closing the window hides MDM in the notification area again, its icon among the hidden
  ones behind ^ too; the window stays in the taskbar only when Windows says it has no icon of MDM's
  ([#750](https://github.com/anefzaoui/misterdownloadmanager/issues/750),
  [#718](https://github.com/anefzaoui/misterdownloadmanager/issues/718),
  [#754](https://github.com/anefzaoui/misterdownloadmanager/issues/754),
  [#545](https://github.com/anefzaoui/misterdownloadmanager/issues/545),
  [#534](https://github.com/anefzaoui/misterdownloadmanager/issues/534),
  [#527](https://github.com/anefzaoui/misterdownloadmanager/issues/527),
  [#590](https://github.com/anefzaoui/misterdownloadmanager/issues/590),
  [#779](https://github.com/anefzaoui/misterdownloadmanager/issues/779)); Minimize to the notification
  area too, every time, checked again on Windows 10 for the same reports in 0.5.2
  ([#2609](https://github.com/anefzaoui/misterdownloadmanager/issues/2609),
  [#2928](https://github.com/anefzaoui/misterdownloadmanager/issues/2928))
- ✅ The window no longer freezes while Explorer is slow to answer about MDM's notification-area
  icon: it is asked beside the window
  ([#747](https://github.com/anefzaoui/misterdownloadmanager/issues/747))
- ✅ Two tests that failed now and then on busy CI runners: the slow-flush one measures the transfer,
  not the runner's disk, and the crash-and-resume one found a real delay in saving a new download's
  progress, fixed too ([#518](https://github.com/anefzaoui/misterdownloadmanager/issues/518))
- ✅ The window no longer waits while Windows takes seconds to look up the time zone for the queues'
  schedules ([#536](https://github.com/anefzaoui/misterdownloadmanager/issues/536))
- ✅ Video look-ups no longer fail with "WinError 448 ... untrusted mount point" when a folder on
  PATH goes through a junction Windows won't let yt-dlp cross
  ([#508](https://github.com/anefzaoui/misterdownloadmanager/issues/508))
- ✅ Dailymotion's embedded player from the browser's button: looked up without the embedding site's
  Referer, which Dailymotion refused
  ([#359](https://github.com/anefzaoui/misterdownloadmanager/issues/359))
- ✅ A magnet link handed over while Add torrent is already open waits its turn instead of being
  dropped ([#507](https://github.com/anefzaoui/misterdownloadmanager/issues/507))
- ✅ No freeze when a video finishes: its file is marked as downloaded from the web beside the window
  ([#510](https://github.com/anefzaoui/misterdownloadmanager/issues/510))
- ✅ Linux: Dark Mode support on window managers such as Hyprland and sway, which often have no
  desktop portal to say dark or light: GNOME's setting is read
  ([#324](https://github.com/anefzaoui/misterdownloadmanager/issues/324))
- ✅ No bright white line under the menu bar in dark mode
  ([#379](https://github.com/anefzaoui/misterdownloadmanager/issues/379))
- ✅ The Download video window remembers the folder you saved into
  ([#475](https://github.com/anefzaoui/misterdownloadmanager/issues/475))
- ✅ Download video says in plain words when a site's bot check (Cloudflare) refuses yt-dlp (part of
  [#317](https://github.com/anefzaoui/misterdownloadmanager/issues/317))
- ✅ Google Colab: only its tokenized runtime-proxy transfers stay with the browser; ordinary
  notebook links can still be taken
  ([#603](https://github.com/anefzaoui/misterdownloadmanager/issues/603))
- ✅ A gofile share link says it is a web page to open in the browser, instead of saving the page as
  the file ([#346](https://github.com/anefzaoui/misterdownloadmanager/issues/346))
- ✅ Export and Import for the sites the download button stays off (part of
  [#424](https://github.com/anefzaoui/misterdownloadmanager/issues/424))
- ✅ Videos in the progress window: no percentage when the size isn't known, and the real file size
  at the end
- ✅ X (Twitter) videos from the media list are named after the tab instead of a random file name
  (part of [#493](https://github.com/anefzaoui/misterdownloadmanager/issues/493))
- ✅ Windows: **Open folder** uses the file manager set up to open folders, not always Explorer
  ([#446](https://github.com/anefzaoui/misterdownloadmanager/issues/446))
- ✅ Linux: **Show in folder** opens the file manager you chose for folders, also when another one
  answers the desktop's "show this file" request; the folder opens there, without the file
  selected ([#2673](https://github.com/anefzaoui/misterdownloadmanager/issues/2673))
- ✅ Linux: the tray icon follows the panel's theme on KDE Plasma and GNOME: one colour, light or
  dark like the other icons there, from the .deb and .rpm (MDM's colour icon elsewhere)
  ([#2665](https://github.com/anefzaoui/misterdownloadmanager/issues/2665))
- ✅ Linux: downloads to an NTFS drive (`ntfs3`) start at once instead of filling the file with
  zeros first, which held the download at 0% and slowed the whole computer
- ✅ Linux on Wayland (XWayland) with NVIDIA's driver: typing and clicking no longer lag by 1 to 2
  seconds; MDM spaces its frames itself instead of waiting for the screen's refresh
- ✅ Linux on X11 and XWayland with Mesa's drivers (Intel, AMD, llvmpipe): one window at most waits
  for the screen's refresh, none under XWayland, as `vblank_mode=0` did for the lag when moving the
  main window and clicking in the download dialog (for
  [#347](https://github.com/anefzaoui/misterdownloadmanager/issues/347), waiting for the reporter)
  seconds; MDM spaces its frames itself instead of waiting for the screen's refresh (other drivers
  keep the refresh)
- ✅ The computer stays awake while anything downloads, not only during a queue that woke it, and
  sleeps as its settings say once the downloads are done
  ([#939](https://github.com/anefzaoui/misterdownloadmanager/issues/939))
- ✅ macOS: a menu whose item opens a file dialog (View → Theme → Add a theme file, Tasks → Open
  torrent file) closes first, instead of floating on top of every window until MDM quits
  ([#615](https://github.com/anefzaoui/misterdownloadmanager/issues/615))
- ✅ Download video works behind an antivirus or a proxy that reads HTTPS: yt-dlp is asked again
  with the system's certificates when it refuses a site's
  ([#955](https://github.com/anefzaoui/misterdownloadmanager/issues/955))
- ✅ Linux: MDM pins to the taskbar and the dock: its desktop entry names its windows' class, and
  every window of MDM carries it ([#940](https://github.com/anefzaoui/misterdownloadmanager/issues/940))
- ✅ A menu's underlined letter runs its item without typing that letter into the text box under
  the menu, the arrows move in the menu only, and Alt with a dialog's letter types nothing either;
  letters of other scripts (Arabic, Russian) choose their menu item
- ✅ The command line's `video-get` takes the best quality as the Download video window does (a
  Bilibili video, whose pictures and sounds come apart, failed), `--quality` takes a height or the
  nearest below it, and an error with no format to download lists the ones the page offers
  ([#1240](https://github.com/anefzaoui/misterdownloadmanager/issues/1240))
- ✅ Create new queue (the Categories tree's menu, Add to queue) shows its name box in front of the
  Scheduler, and proposes a name no queue has
  ([#1237](https://github.com/anefzaoui/misterdownloadmanager/issues/1237))
- ✅ Torrents: peers at addresses that can't be on the internet are left alone, whoever names
  them (a tracker, the DHT, another peer), as trackers there already were
- ✅ AI assistants (MCP) can stop the main download queue too (`stop_queue`), and the automation
  API's queue actions take the main download queue when no queue is named (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ The command line starts and stops a queue of the running app: `start-queue` and
  `stop-queue`, the main download queue unless one is named (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ The command line adds downloads to the running app: `add <url>`, with folder, file name, category, queue, checksum, referer and silent flags (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ AI assistants (MCP) can choose a download queue and a category when adding downloads, and start or stop a queue by name (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ AI assistants (MCP) can filter downloads by category or queue in `list_downloads`, and see the app's available queues and categories (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ AI assistants (MCP) can inspect a download by id and see free disk space in `list_downloads` (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ The command line lists and filters downloads: `status` (or `list`) takes `--id`, `--status`, `--category`, `--queue`, `--search` and `--limit` flags (thanks to
- ✅ The command line prints pairing details as JSON: `pair --json` outputs code, valid minutes and URLs for scripts (thanks to
  [@abdul-karim-mia](https://github.com/abdul-karim-mia))
- ✅ Linux (X11): Minimize to the notification area takes the window out of the taskbar's window
  list, as closing it does ([#1255](https://github.com/anefzaoui/misterdownloadmanager/issues/1255))
- ✅ A failed download says why in MDM's log too, with the site's name and no tokens
  ([#1262](https://github.com/anefzaoui/misterdownloadmanager/issues/1262))
- ✅ Download panels: the hint under the sites list has its own row instead of running under
  Export...
- ✅ Linux: pausing or cancelling a video (or a gallery) ends all of yt-dlp's processes, so it
  stops downloading; MDM's exit and the command line's Ctrl+C end them too
  ([#1301](https://github.com/anefzaoui/misterdownloadmanager/issues/1301); thanks to
  [@arifrhm](https://github.com/arifrhm), who found the same cause)
- ✅ Internet Archive: a download that needs your account keeps the browser's sign-in on its way to
  archive.org's storage servers (thanks to [@arifrhm](https://github.com/arifrhm))
  ([#1298](https://github.com/anefzaoui/misterdownloadmanager/issues/1298))
- ✅ Persian: a native speaker's review of the first 23 texts (thanks to
  [@RedemptionMHA](https://github.com/RedemptionMHA))
- ✅ Linux: the notification area's icon has its name (KDE showed none)
  ([#1305](https://github.com/anefzaoui/misterdownloadmanager/issues/1305))
- ✅ Pause and Resume answer at once on a slow disk: the download stops right away and MDM
  finishes writing in the background; a resume no longer waits for the disk before its first
  request ([#1328](https://github.com/anefzaoui/misterdownloadmanager/issues/1328))
- ✅ Windows: Open folder finds a file manager that names its own default verb for folders
  (One Commander) (thanks to [@haohaaaa](https://github.com/haohaaaa))
  ([#1335](https://github.com/anefzaoui/misterdownloadmanager/issues/1335))
- ✅ About's links include **Contributors**, which opens the website's page that thanks everyone who
  sent a pull request, opened an issue or joined a conversation (built from GitHub at every build,
  so it never goes stale): the smaller form of
  [#1253](https://github.com/anefzaoui/misterdownloadmanager/pull/1253), whose author
  [@9M2PJU](https://github.com/9M2PJU) handed it over
- ✅ Windows: a dialog that opens while you are in another program (the duplicate download
  question the browser asks, Download File Info) no longer brings the main window up behind it;
  it has its own taskbar button
- ✅ Different files captured by the browser at one download address get their own rows
  ([#2244](https://github.com/anefzaoui/misterdownloadmanager/issues/2244))
- ✅ The same video picked from the quality menu in a second tab of its page is a duplicate, even
  when its stream's address is signed for each load (it was downloaded again without a word)
- ✅ **Refresh download address** opens the file page a file host's Download button was on (a
  premium Rapidgator file), not the site's home page, in Chromium browsers too: the page is
  noted as the download's load starts, before the browser closes the tab the button opened or
  the tab moves on; a site's address alone is the download's page only when nothing names a page
  on it ([#607](https://github.com/anefzaoui/misterdownloadmanager/issues/607))
- ✅ A download whose link expired goes on: Rapidgator's file page (the tab the download came
  from) is asked with the browser's sign-in for a fresh link, at most once per expiry and never
  again at once for a link it then refused; a Rapidgator download stopped with an expired or
  refused link, or any download after **Refresh download address**, takes the browser's own next
  hand-off of the same file (same site, same name, same size when known; never a private
  window's, nor an explicit, command-line or script add) as its new address and goes on, instead
  of a second row starting over; a fresh link on another of Rapidgator's own servers, whose copy
  has its own ETag and date, goes on there instead of failing at 100% with "the file changed on
  the server" (any other site's same-size copy still stops)
- ✅ Linux (XWayland on Hyprland): a click in MDM's window gives it the keyboard again where
  Hyprland had left it with another X11 program's window, or with none after the window came back
  from the notification area; a box in File Properties took the caret but no typing or Ctrl+V
- ✅ Linux: started without a Wayland display in a Wayland session (an XWayland-only start),
  MDM knows its windows are XWayland's; Download File Info and Download complete answered a click
  a second or two late while the main window was out of sight (on another workspace)
- ✅ Linux on native Wayland: while the main window is out of sight (on another workspace), the
  other windows (Download File Info, Download complete, the dialogs) open and answer; the
  compositor doesn't let a window it isn't showing redraw, and every dialog was drawn only when
  the main window was (by [@madratzz](https://github.com/madratzz),
  [anefzaoui/egui#3](https://github.com/anefzaoui/egui/pull/3))
- ✅ Google Drive’s print-preview PDF stays in its tab with browser capture enabled
  ([#2322](https://github.com/anefzaoui/misterdownloadmanager/issues/2322))
- ✅ Telegram Web's downloads stay with the browser, which makes them in the page
  ([#1345](https://github.com/anefzaoui/misterdownloadmanager/issues/1345))
- ✅ The download button over a video in a tab left open for hours no longer says it can't tell which
  video it is: its player's new load of the same stream counts as the same video
  ([#1828](https://github.com/anefzaoui/misterdownloadmanager/issues/1828))
- ✅ A video in another site's player embedded in a page is named by the page's title, not the
  player's own ("Watch file.mp4 - VOE")
  ([#1351](https://github.com/anefzaoui/misterdownloadmanager/issues/1351))
- ✅ Torrents start again after a crash or a power cut left their saved list empty: the list is
  kept aside and a new one begins, the download list's torrents are added again from MDM's own
  copies and find their pieces on disk; MDM's own rewrite of the list reaches the disk before it
  replaces the old one ([#1357](https://github.com/anefzaoui/misterdownloadmanager/issues/1357))
- ✅ **Options → General → Keep private-window downloads in the list** (on by default since
  [#1581](https://github.com/anefzaoui/misterdownloadmanager/issues/1581)): a private
  window's downloads are saved like any other and survive MDM closing or restarting, still apart
  from normal windows' downloads (a saved private-window mark; their cookies never saved); a
  private window's video never falls back to Cookies for video sites, after a restart either
- ✅ CodeQL reads the Rust, the extension's JavaScript and the workflows on every pull request,
  every change to main and once a week; its results are in the Security tab
- ✅ CodeQL's first findings went through one by one; it leaves out the local test server and the
  test tooling, which never ship, and still reads everything that does
- ✅ The log's test of a flush writing what was dropped holds on a slow machine too (it failed now
  and then on macOS)
- ✅ Dependabot proposes updates to the workflows' actions, the Rust crates, the store tools and
  the website build's Python package, once a week, grouped into one pull request per kind
- ✅ The lab VM scripts clear the temporary files an interrupted run left behind
- ✅ The website's translation check takes a list of the app's names (themes) as it is, so those
  lines are no longer left in English
- ✅ The browser extension tells a stream's manifest by a simpler reading of its start
- ✅ The Docker image's base images, the website build's Python package and the lab VM's Rust
  installer are pinned to exact versions and checked by their hashes; the MCP server's library
  (rmcp) is updated to 3.9.0
- ✅ Dependency updates leave the font parser to move with the drawing library
- ✅ Website: Linux is called supported everywhere (no longer "experimental" or "to try"; macOS
  still is); the download page's **Get it safely** lists the official places to get MDM, how to
  check a download's checksum and signature, and why Windows or an antivirus may warn; the home
  page shows the browser stores' and GitHub's figures and what reviewers wrote, quoted exactly;
  a new [Press and mentions](https://misterdownloadmanager.com/press.html) page lists articles and
  videos by language, the fair criticism of the benchmark, and where MDM is available (official
  first, community packages labelled); the benchmark's figures say they come from a test server
  on the same PC
- ✅ CI's Linux libraries step retries a slow package mirror instead of timing out
- ✅ Website: a [code signing policy](https://misterdownloadmanager.com/code-signing-policy.html)
  page (which Windows files are signed, who reviews and approves, privacy), linked from every
  page's footer, the download page and the README; the privacy policy says what the crash
  report window asks GitHub
- ✅ The extension's translations match its catalogs again — the shipped Arabic, Bangla, Malay
  and Chinese texts take the termbase corrections (المستعرض, সব, বিস্তারিত, baris gilir) —
  and the catalogs carry the extension's **Forget** row again, so regenerating the locale
  files keeps the popup's forget-a-server button in every language (thanks to
  [@Seyamalam](https://github.com/Seyamalam))
- ✅ CI keeps the extension's locale files equal to the catalogs' output: a text added to
  English's messages.json without a translate.py run, or a catalog fix left unregenerated,
  fails the browser-extension job (thanks to [@Seyamalam](https://github.com/Seyamalam))
- ✅ How a change is verified, written down: a `verify` skill (`.claude/skills/verify`) for
  running a change for real before it's merged, and REVIEW.md, what to check by what a pull
  request touches; every pull request says what was verified and what wasn't
- ✅ Screen readers name the buttons a glyph or a shared word hid: "+" is "Add category",
  "..." is "Browse", Options' two "Edit..." buttons take their captions ("Customize MDM
  menu items in context menu of browsers", "Customize MDM Download panels in browsers"),
  and the remembered folder field is "Category folder", not the checkbox's caption
  ([#1407](https://github.com/anefzaoui/misterdownloadmanager/issues/1407); thanks to
  [@Seyamalam](https://github.com/Seyamalam))
- ✅ Screen readers name more of **Options → Connection**: the exceptions list is
  "Exceptions" instead of unnamed, and each of the two **Download limits** boxes says what
  it counts ("Download limit: MBytes", "Download limit: every how many hours") instead of
  only its number; the same two boxes on the **Scheduler**'s limits page are named too
  ([#1407](https://github.com/anefzaoui/misterdownloadmanager/issues/1407); thanks to
  [@Seyamalam](https://github.com/Seyamalam))
- ✅ Screen readers name the lists and number boxes that still had none (#1407): the
  **Accounts**, **Sites Logins** and **Paired devices** lists in Options say what they hold,
  and the number boxes inside sentences — a queue's **Download N files at the same time**
  and the Speed Limiter's **KBytes/sec** — are named by the words around them in the
  translated sentence, in every language
  ([#1407](https://github.com/anefzaoui/misterdownloadmanager/issues/1407); thanks to
  [@abivan100-stack](https://github.com/abivan100-stack))
- ✅ Screen readers read the **Get ready for video downloads** window: its headline, each
  helper's name and description, the status line under the bar and the advice under it
  were painted text a reader never saw (the same banner wherever it heads a window); the
  window now opens with the focus on its default button, **Yes, download them
  (recommended)**, instead of on the frame, and **Close** takes it when Yes goes away
  ([#1407](https://github.com/anefzaoui/misterdownloadmanager/issues/1407); thanks to
  [@Seyamalam](https://github.com/Seyamalam))
- ✅ Screen readers name every window's frame: the tree showed "[frame] ''" where a reader
  looks for the window's title, so the main window, every dialog, the menus, the progress
  window and the drop target all said nothing; each frame now carries the window's own
  title
  ([#1407](https://github.com/anefzaoui/misterdownloadmanager/issues/1407); thanks to
  [@Seyamalam](https://github.com/Seyamalam))
- ✅ Screen readers read the **Helpers** window: each row's name and status line were
  painted text a reader never saw, and the buttons that repeat on every row all said the
  same thing; every **Use another program...**, **Use MDM's own copy**, **Update** and
  **Go back to ...** now says which helper it is for, and a row's name and status are
  there to read
  ([#1407](https://github.com/anefzaoui/misterdownloadmanager/issues/1407); thanks to
  [@Seyamalam](https://github.com/Seyamalam))
- ✅ Screen readers read the **Add Mister Download Manager to your browser** window: each
  browser's name, its **Connected** mark and where the window stands were painted text a
  reader never saw, and every browser's button said the same **Add the extension**; each
  button now says its browser ("Add the extension to Firefox"), and the steps for Safari
  read their numbered list
  ([#1407](https://github.com/anefzaoui/misterdownloadmanager/issues/1407); thanks to
  [@Seyamalam](https://github.com/Seyamalam))
- ✅ Screen readers speak the **Get ready for video downloads** failure as it comes: the
  status line is a polite live region while it holds a failure, so a reader says it without
  the focus; the running percentages aren't one, or they would interrupt endlessly
  ([#1407](https://github.com/anefzaoui/misterdownloadmanager/issues/1407); thanks to
  [@Seyamalam](https://github.com/Seyamalam))
- ✅ Tests: the video checks of an address that expires while downloading (a stream's, and DASH
  pieces') no longer fail now and then on a busy computer: the test server times such a link from
  its first request, not from the look-up that gave it, so a slow start can't kill it before the
  download has asked for it
- ✅ Linux and macOS: **Launch Mister Download Manager on startup** is ticked only when the startup
  entry is on and starts this copy; an entry naming a program that's gone (moved, or replaced by an
  upgrade while MDM ran) is written again as MDM starts
  ([#1484](https://github.com/anefzaoui/misterdownloadmanager/issues/1484))
- ✅ No more **The window stopped responding** report while MDM's window is minimized to the
  taskbar and its thread waits on the computer: as in the notification area, logged, and reported
  only if it lasts past a minute, if MDM's thread is busy, or if MDM is asked for something
  meanwhile and doesn't answer ([#1481](https://github.com/anefzaoui/misterdownloadmanager/issues/1481))
- ✅ LuluStream: a video's link (its watch page or player, on `lulustream.com`, `luluvdo.com` or
  `lplaygo.com`) downloads the video, in the best quality its download page lists; a download
  taken from the browser whose link expired asks the video's page for a fresh one
- ✅ The browser add-on from its stores first: every release's notes start with **Add to
  Firefox** and **Add to Chrome, Edge, Brave, Opera, Vivaldi**, the release no longer lists the
  unsigned Firefox `.xpi` (Firefox drops it at every restart), and a copy loaded by hand says in
  its popup that it won't update itself, with a link to its browser's store
  ([#1613](https://github.com/anefzaoui/misterdownloadmanager/discussions/1613))
- ✅ Tests: the slow-disk test no longer fails when the test machine's own disk is slow to flush:
  its stand-in disk holds the writes only for the flush it models, no longer for the machine's
  real flush after it as well ([#1626](https://github.com/anefzaoui/misterdownloadmanager/issues/1626))
- ✅ Luna: a window that isn't the active one has Windows XP's title bar buttons, half-faded
  into the paler bar (a mid blue, Close a dusty rose) with a crisp pale edge and solid white
  symbols, instead of greyish buttons with faint symbols; and XP's symbols in every state
  (Minimize a short thick bar low in the button, a thick-topped Maximize and Restore, a thick X)
  ([#1612](https://github.com/anefzaoui/misterdownloadmanager/issues/1612))
- ✅ Luna, Windows 7 and Mac OS X: the title bar's buttons sit exactly inside their edges, with
  no sliver of the face outside them; Luna's active bar has XP's brighter light band and rows,
  and its buttons a pure white edge
  ([#1612](https://github.com/anefzaoui/misterdownloadmanager/issues/1612))
- ✅ Dialogs show their file icons while the main window is minimized, and the log no longer
  fills with `Failed to find texture` / `Missing texture` lines, with OpenGL and Direct3D
  ([#1639](https://github.com/anefzaoui/misterdownloadmanager/issues/1639))
- ✅ Screen readers read a download's progress window: its **Download status** page painted its
  address and its six rows (status, file size, downloaded with the percentage, transfer rate, time
  left and resume capability), so only the buttons and the tabs were in the tree; each row is a
  label named by its caption and carrying its whole value now (never the "..." the page cuts it
  to), and the page's own progress bar is a value within a range (0–100) that a reader follows
  without anyone moving the focus
  ([#1406](https://github.com/anefzaoui/misterdownloadmanager/issues/1406); thanks to
  [@YairDies](https://github.com/YairDies))
- ✅ Screen readers and voice control press MDM's round radio buttons at once: **Quick cut** /
  **Exact cut** in **Download video**, the **Duplicate download link** choices, and every other
  radio group published the old choice in the frame that answered UI Automation's
  `SelectionItem.Select` (or AT-SPI's `click`), so the selection and the dot stayed where they
  were; choosing one now redraws and publishes the group's new checked states in that same frame,
  and the arrow keys move between **Quick cut** / **Exact cut** and **Delete category**'s choices
  too ([#1692](https://github.com/anefzaoui/misterdownloadmanager/issues/1692))
- ✅ Tests: the check of a live stream stopped after its recording was renamed no longer fails now
  and then on Windows: the fake yt-dlp's copy of the recording is there only once it is whole and
  closed, so the check never reads it while the copy still holds it
- ✅ The Download video button's menu stays inside the browser's window: grown with its filters
  and its new lines, it was taller than the room below a video in the middle of the window,
  opened above it and went past the window's top, "Download best" and the first qualities out of
  reach; where neither side has room for it whole, its list of qualities is shorter and scrolls.
  Tests: the feed case of the add-on's real-browser tests checks that the menu is inside the
  window, and waits for the button over the video it points at, not the last one's, still fading
- ✅ Torrents: magnet links, torrent files and trackers are checked more carefully.
- ✅ A screen reader says a tab's place on its strip — "Connection 5 of 12" in Options, "2 of 2"
  in Download progress — where before the tab's position and count weren't published
  ([#1407](https://github.com/anefzaoui/misterdownloadmanager/issues/1407); thanks to
  [@Seyamalam](https://github.com/Seyamalam))
- ✅ One folder for every download: **Options → Save to → Save every download in "General"
  category's folder** sends every new download there, whatever its category, from every place a
  download comes from; the categories still sort the list, and a single download can still go
  elsewhere ([#1973](https://github.com/anefzaoui/misterdownloadmanager/issues/1973), asked in
  [#716](https://github.com/anefzaoui/misterdownloadmanager/issues/716))
- ✅ Linux: menus opened near a screen's bottom or right edge stay on the screen (X11 and
  XWayland: the monitor's work area, read from RandR and the desktop's work area), submenus and
  larger interface sizes too (thanks to [@madratzz](https://github.com/madratzz))
- ✅ Torrents: a magnet link with its hash in lower-case Base32 (32 characters) opens; the
  torrent engine took only upper-case Base32 (thanks to
  [@jamaica1000](https://github.com/jamaica1000))
- ✅ Tests: the check of a download that starts while the disk is busy no longer fails now and
  then on a slower computer: whether a save may run during the transfer depends on how fast the
  computer receives, so the download's own check keeps to what the user sees (no stall, no
  connection dropped), and the save rule is checked at every speed on the test disk's own clock
  ([#1633](https://github.com/anefzaoui/misterdownloadmanager/issues/1633))
- ✅ Tests: the download checks on 32-bit Windows no longer stop halfway now and then: the
  largest test downloads (up to 1 GiB) are compared with what they should hold a piece at a
  time, instead of both whole in memory at once, which a 32-bit test program couldn't always fit
- ✅ Torrents: turning DHT off in Torrent settings now really keeps it off, also when MDM is
  started for a magnet link or a .torrent file, and for the command line's `torrent-info` and
  `torrent-get`; the other Torrent settings switches and the network adapter apply from the
  first moment too
- ✅ A screen reader says a download's size with one space before the unit ("1.00 MB"): the
  Size column's padding for its looks ("1.00  MB", as IDM writes it) was read aloud, extra
  space and all, both in the size cell and in the status of a download with no known total
  ([#1407](https://github.com/anefzaoui/misterdownloadmanager/issues/1407); thanks to
  [@Seyamalam](https://github.com/Seyamalam))
- ✅ Tests: the check that a torrent added again keeps showing what it had no longer fails now
  and then on a slow computer: it counted how often it had looked, which the computer's pace
  decides; it now holds the re-add half-way, the torrent out of the session, until its numbers
  were read there, which a fast computer hardly ever did
  ([#2002](https://github.com/anefzaoui/misterdownloadmanager/issues/2002))
- ✅ GOVERNANCE.md says how MDM is run (who decides, how changes are reviewed and released, AI-assisted
  development, what happens if the maintainer can't continue), and CODE_OF_CONDUCT.md adopts the
  Contributor Covenant 2.1
- ✅ All of MDM's Trendshift placements, not just the first: #1 Rust repository of the day and
  of the week, #3 repository of the week and #4 of the day among all languages; four badges in the
  README, and on the website's proof of delivery and press page, with the site's own stamp
- ✅ Tests: the check that a restart at the same place waits for its old files no longer fails
  now and then on a busy computer: it took a resume state gone for its download's files all
  gone, and looked before the part file after it was; it now waits for the deletes to finish
- ✅ The browser add-on's Download video button and its menu in the page's own look: dark on a
  dark site and light on a light one, whatever the system's setting, switching with the site's
  own theme switch ([#2168](https://github.com/anefzaoui/misterdownloadmanager/issues/2168), from
  [#949](https://github.com/anefzaoui/misterdownloadmanager/discussions/949))
- ✅ The browser add-on's Download video button outside the player by default, never over the
  picture: just above the video's top end corner, under its bottom end when there's no room above
  or the page's own controls or header are there, inside only where neither fits (full screen); a
  spot chosen for a site stays, and **Put the button back in its corner** returns it outside
  ([#2170](https://github.com/anefzaoui/misterdownloadmanager/issues/2170))
- ✅ TikTok videos downloading again: the cookies yt-dlp hands over sent as the site set them,
  not in the quotes Python writes them with, which TikTok's video servers refused
  ([#2204](https://github.com/anefzaoui/misterdownloadmanager/issues/2204))
- ✅ Downloads: a custom or browser-supplied `Referer` stays intact across HTTP redirects instead of
  being overwritten with the redirecting URL
  ([#2110](https://github.com/anefzaoui/misterdownloadmanager/issues/2110))
- ✅ Website: the [Contributors](https://misterdownloadmanager.com/contributors.html) page opens
  with the maintainer, his pull requests, issues and commits, and his links, read from GitHub at
  every build
- ✅ CI runs what a pull request affects: `tools/ci/affected.py` maps its files to the crates
  that own or read them and to every crate that depends on those, builds and tests them on Linux,
  adds Windows for the app's own files and Windows-only code and macOS for unix-only code, and
  runs Android, CodeQL, fuzzing, the extension and the translations check only when their inputs
  change; a file it doesn't know runs everything. Main, a new nightly run (every system and
  processor; a failure opens an issue) and manual runs still run everything, and one `CI passed`
  job gives the run's result
- ✅ Website: the home page names its maker above the contributors' photos, and every photo
  there opens the Contributors page
- ✅ Members-only YouTube videos of another signed-in Google account: with several Google
  accounts signed in to the browser, the Download video button and its menu look the video up as
  the account (or brand channel) the YouTube tab uses, not the browser's first account, which
  yt-dlp always picked and which YouTube answered "Join this channel"
- ✅ The browser add-on's button over a sound player a page draws itself (its `<audio>` kept out of
  sight, as Freesound's players do): the player gets the button, which downloads the sound's file,
  or the sound the tab loaded when the page fetched it and plays it from memory
  ([#2324](https://github.com/anefzaoui/misterdownloadmanager/issues/2324))
- ✅ Android, Google Play edition: yt-dlp 2026.11.23 built in (the other editions update their own)
- ✅ Members-only YouTube videos of another signed-in Google account: with several Google
  accounts signed in to the browser, the Download video button and its menu look the video up as
  the account (or brand channel) the YouTube tab uses, not the browser's first account, which
  yt-dlp always picked and which YouTube answered "Join this channel"
- ✅ Torrent files in right-to-left languages: file names and paths in the file tables are
  isolated left to right when drawn, so names such as `_CON.txt` stay `_CON.txt` instead of
  showing as `CON.txt_`
  ([#2197](https://github.com/anefzaoui/misterdownloadmanager/issues/2197))
- ✅ The browser add-on's button over a sound player a page draws itself (its `<audio>` kept out of
  sight, as Freesound's players do): the player gets the button, which downloads the sound's file,
  or the sound the tab loaded when the page fetched it and plays it from memory
  ([#2324](https://github.com/anefzaoui/misterdownloadmanager/issues/2324))
- ✅ Android, Google Play edition: yt-dlp 2026.11.23 built in (the other editions update their own)
- ✅ **Dia** found on macOS and Windows, with its browser link set up in its own folder on the Mac
  ([#2344](https://github.com/anefzaoui/misterdownloadmanager/issues/2344))
- ✅ Download File Info shows the free space where the file goes, red when it won't fit, and
  Start Download says so instead of starting a download that would be refused
  ([#2190](https://github.com/anefzaoui/misterdownloadmanager/issues/2190))
- ✅ **Android: MDM's own slim ffmpeg in the app**, built from the same recipe as Windows' for each
  phone processor, in place of a general-purpose one: the app is about 40 % smaller on a
  phone, and its ffmpeg is no longer unpacked a second time after an install; every video
  feature tested against it in an Android emulator
  ([#2349](https://github.com/anefzaoui/misterdownloadmanager/issues/2349))
- ✅ One-time download links handed over by the browser (a link the browser's own request
  already used, answering its site's own error code after): MDM goes on from where the browser's
  download ended, and Download File Info shows the file's own name
  ([#2358](https://github.com/anefzaoui/misterdownloadmanager/issues/2358))
- ✅ Videos served by a site's program (`.php`) with a quality not named by its type get their real
  type from yt-dlp's other fields (extension, HLS, codecs, picture size) instead of failing as
  "unusual" (more of [#695](https://github.com/anefzaoui/misterdownloadmanager/issues/695))
- ✅ Russian: the app's machine translations reviewed by a native speaker
  ([#2048](https://github.com/anefzaoui/misterdownloadmanager/pull/2048))
- ✅ A download or video look-up refused with 403 is asked once more with a browser's
  `Sec-Fetch-*` headers when its page or referrer is known
  ([#2294](https://github.com/anefzaoui/misterdownloadmanager/pull/2294))
- ✅ Downloads go on by themselves after a graphics driver reset (Windows' TDR) or a lost graphics
  card: MDM starts again and carries on the downloads that were running
  ([#2278](https://github.com/anefzaoui/misterdownloadmanager/issues/2278))
- ✅ Options: a translated page title too long for the room beside its icon takes two lines
  instead of running over the icon
  ([#2250](https://github.com/anefzaoui/misterdownloadmanager/issues/2250))
- ✅ Emoji in names (a video's title) drawn in colour with the system's emoji font, Apple Color
  Emoji on macOS, Segoe UI Emoji on Windows, Noto Color Emoji on Linux, instead of boxes
  ([#2240](https://github.com/anefzaoui/misterdownloadmanager/issues/2240))
- ✅ macOS and Linux: Download video trusts the certificates the computer trusts (a company's,
  an antivirus's) when yt-dlp is asked again with the system's: MDM gives yt-dlp the system's
  trusted roots in a file of its own, which macOS's Keychain reaches yt-dlp through
  ([#2330](https://github.com/anefzaoui/misterdownloadmanager/issues/2330))
- ✅ Download video: the size of a video whose site doesn't say it (Instagram's) asked of its
  server, so its qualities show a size instead of "size unknown"
  ([#2199](https://github.com/anefzaoui/misterdownloadmanager/issues/2199))
- ✅ Android: a settings change in the first instant after the app opens no longer ends it (the
  window library waits for its window instead)
  ([#2179](https://github.com/anefzaoui/misterdownloadmanager/issues/2179))
- ✅ Torrents: a file unticked while it downloads gets nothing more of its own pieces, only the
  parts of those it shares with a ticked file next to it
  ([#2247](https://github.com/anefzaoui/misterdownloadmanager/issues/2247))
- ✅ Less processor time while a download runs with the window open: the progress window's bar no
  longer draws the main window 12 times a second (4, as in 0.5.2, and 0.5.2's processor time)
  ([#2450](https://github.com/anefzaoui/misterdownloadmanager/issues/2450))
- ✅ Less memory during fast downloads: what waits for a disk slower than the server stays near
  32 MB, more only while the progress is saved, and never more than an eighth of the free memory
  (a 1 GiB download at full local speed: 394 MB at its peak, now 140 MB)
  ([#2449](https://github.com/anefzaoui/misterdownloadmanager/issues/2449))
- ✅ macOS: a window brought forward again (the browser's same address while its Download File
  Info is open, a progress window, an update notice) comes up alone; MDM's main window stays
  behind the browser ([#1825](https://github.com/anefzaoui/misterdownloadmanager/issues/1825))
- ✅ Mirrors for one download: other addresses of the same file in its Connection settings (and
  `get --mirror`), parts fetched from all of them at once, each used only once its size and
  its bytes at a few places match the download's own, none of the site's cookies, login or
  Referer sent to it, and one that fails or differs dropped while the download goes on (part
  of [#2066](https://github.com/anefzaoui/misterdownloadmanager/issues/2066); started by
  [@msnfull](https://github.com/msnfull))
- ✅ Tests: the category checks no longer fail now and then beside the command line's and the
  torrent window's: each takes categories of its own instead of changing the app's, which the
  others read at the same time ([#2389](https://github.com/anefzaoui/misterdownloadmanager/issues/2389);
  thanks to [@zhangkom](https://github.com/zhangkom))
- ✅ Android: Add a link looks an edited address up once typing stops (at once after Paste or Go),
  cancels the look-ups it no longer needs, and no longer calls a half-typed address invalid
  ([#2480](https://github.com/anefzaoui/misterdownloadmanager/issues/2480))
- ✅ Form downloads that lead on to the file (Post/Redirect/Get): a web page where the file was
  expected is an error, and MDM goes on from where the browser's download ended, without the
  form's data ([#2461](https://github.com/anefzaoui/misterdownloadmanager/issues/2461))
- ✅ Fewer threads: the downloads run on at most 4 worker threads, not one per processor core
  ([#2447](https://github.com/anefzaoui/misterdownloadmanager/issues/2447))
- ✅ Less memory while minimized, not only in the notification area, and again after the downloads
  end ([#2446](https://github.com/anefzaoui/misterdownloadmanager/issues/2446))
- ✅ Less memory on Windows: the system's fonts are mapped from the disk instead of copied
  ([#2448](https://github.com/anefzaoui/misterdownloadmanager/issues/2448))
- ✅ Less memory: MDM unpacks only the texts of the language it shows, not those of all 86 (about
  22 MB less) ([#2445](https://github.com/anefzaoui/misterdownloadmanager/issues/2445))
- ✅ A dialog whose window the graphics driver can't get ready at once (seen on Linux, opening
  Options on a busy computer) opens a moment later instead of ending MDM with "the user callback
  was never called" ([#2094](https://github.com/anefzaoui/misterdownloadmanager/issues/2094))
- ✅ Tests: the check that the browser's new link continues a download whose link expired no
  longer fails now and then on a busy computer: its old link is timed from its first request, as
  the video checks' are since [#1520](https://github.com/anefzaoui/misterdownloadmanager/pull/1520),
  not from when the test made it; and the update check's and the command line's tests keep the
  port that must refuse them bound for as long as they use it, so another test's server can't be
  given it ([#1575](https://github.com/anefzaoui/misterdownloadmanager/issues/1575))
- ✅ A Save to category limited to the sites it takes files from, matched by the page the
  download came from
  ([#385](https://github.com/anefzaoui/misterdownloadmanager/issues/385); thanks to
  [@Vhierly](https://github.com/Vhierly) and [@wohusaixing](https://github.com/wohusaixing))
- ✅ **Android: MDM's own slim ffmpeg in the app**, built from the same recipe as Windows' for each
  phone processor, in place of a general-purpose one: the app is about 40 % smaller on a
  phone, and its ffmpeg is no longer unpacked a second time after an install; every video
  feature tested against it in an Android emulator
  ([#2349](https://github.com/anefzaoui/misterdownloadmanager/issues/2349))
- ✅ Tests: three checks that failed now and then on busy CI runners hold there: the mirror that
  fails midway is always asked again, however slow the site's first answer; the Refresh download
  address check accepts a download that already finished when it looks; and the slow-flush check
  judges the disk it models, not the runner's own busy disk
- ✅ Tests: the check that a theme follows pywal's colour file when `wal` writes it again no
  longer fails now and then, when the theme-picking test ran beside it and cleared what it checks
- ✅ Website: the Themes page shows the themes as they look now (the title bars of each era, Aero's caption,\n  the icons), taken on a stock Windows with every window drawn as the focused one
- ✅ **Android: a Home dashboard**, a page of the bottom bar beside Downloads (the app still opens
  on Downloads, as the desktop on its list): the transfer rate of
  everything running with **Pause all**, four counts that open the downloads they count
  (downloading, unfinished, finished, failed, as the Downloads page's filters count them), and the
  phone's facts — the storage left, the connection and whether it is metered, when the next scheduled
  queue starts and the torrents' upload — with the downloads waiting in a queue said under them; every
  figure read from what the app already holds, and nothing drawn as a row that can't be tapped
- ✅ CI checks what review kept asking for: a pull request's description says what was verified
  and what wasn't, a change users see updates the roadmap (and the changelog, as a warning), and
  scripts and tests keep to the project's rules (no fixed sleeps in new tests, platform calls in
  their own files, test servers on 127.0.0.1 only, a test copy with its own data folder, deletes
  by full path, no secrets or conflict markers, no English copied in as a translation); a few
  scripts and a test fixed to match
- ✅ One command runs the standard verification: `tools/dev/verify.ps1` (and `verify.sh` on Linux
  and macOS) checks the format, lint, tests, review catches, translation catalog, add-on and
  website for what a change touches, makes a real download through the lab server and the real
  program, and prints the `Verified:` and `Not verified:` lines for the pull request
- ✅ More checks in CI: every translation keeps its English text's placeholders, no debugging
  left-overs in the program's code, no local paths in public files or pull requests, a reminder
  to word security fixes in the changelog vaguely, and the docs and the website checked for
  spelling and for links that lead nowhere (links to other sites weekly, as a report)
- ✅ Contributing: each change's changelog entry is a small file of its own in `changes/`, put
  together into CHANGELOG.md by `tools/release/changelog.py` where it is read and moved into the
  version's section at the release, so pull requests no longer collide on the changelog; CI
  checks every entry
- ✅ Contributing: a pull request that changes what people see (a window, the interface text, the add-on's popup,
  the website, the Android screens) must show it in a screenshot in its description, or say why there is
  nothing to see, and a new feature from a contributor links the issue where its design was
  agreed first; CI checks both and the messages say how to put them right
- ✅ macOS: when macOS asks whether MDM may use the local network (the first torrent asks, as it
  looks for peers nearby), the question says why MDM wants it and that downloads from the
  internet work without it, instead of macOS's generic text
  ([#2735](https://github.com/anefzaoui/misterdownloadmanager/issues/2735))
- ✅ CI catches flaky tests before they are merged: every Rust test a pull request adds or
  changes runs 10 times in a row, and one failure, named with its run, fails the check (never
  retried until it passes)
- ✅ The app's translations ready for Weblate, so native speakers can fix them in the browser (the
  Weblate project is being set up): the catalogs get a gettext copy Weblate reads and writes, its
  edits come back into the catalogs by themselves, a machine row approved there loses its
  machine mark, and a person's reviewed rows stay protected; pull requests on the catalogs still
  work
- ✅ Scheduler: select several files in **Files in the queue** with a box, as in File Explorer's details view: a drag from the empty part of a column other than the name, or from blank space, draws it (Ctrl adds); a drag on a file's name still moves the file
- ✅ Lab: the screenshot script (`tools/lab/docs-shots.ps1`) waits until the window reports a theme as drawn (and for the window to appear) instead of a fixed pause, and stops with an error naming the theme when the deadline passes, so a slow build no longer shoots the previous theme ([#2916](https://github.com/anefzaoui/misterdownloadmanager/issues/2916))
- ✅ Video: a video whose site gives only its streams' bitrate (many HLS sites) shows an estimated size from the start of its download instead of none until about halfway; the size the site or the server gives still replaces it ([#2980](https://github.com/anefzaoui/misterdownloadmanager/issues/2980))
- ✅ Batch download keeps the zeros typed in From and To (`01` to `12` gives `ep01` ... `ep12`), also when the number is stepped with the keys or the box's arrows before the box is left, and Wildcard size shows the width taken, on the phone page too ([#2977](https://github.com/anefzaoui/misterdownloadmanager/issues/2977))
- ✅ Lab: one helper for the Windows test machines (`tools/lab/windows-vm/guest.ps1`): starts a
  machine headless with its CPU cap, runs a program in it and returns its exit code and output,
  copies files in and out, and shuts it down; the machine's account stays in a private file that
  only the helper reads, never on a command line or on screen
- ✅ Tables: every list with columns (the Scheduler's files, Options' lists, the progress window's
  tables, Zip preview, Link grabber, Add torrent's files) is the main download list's table: its
  columns resize by dragging the line between their titles, a double-click fits a column to its
  longest entry, the widths are kept for the next start, and right to left mirrors; a check keeps
  a new window from drawing a table of its own
  ([#3000](https://github.com/anefzaoui/misterdownloadmanager/issues/3000))
- ✅ Tables: their column titles on the download list's line, a long connection number title
  whole in the progress window, and a column dragged or fitted very wide kept after a restart
  (from [#3005](https://github.com/anefzaoui/misterdownloadmanager/pull/3005), thanks @zahef;
  [#3000](https://github.com/anefzaoui/misterdownloadmanager/issues/3000))
- ✅ A server busy with MDM's own other downloads no longer makes a download give up: it waits
  and tries again (1, 2, 4, 8 and 15 seconds apart, then every 15 to 30, and right away when one
  of MDM's own connections to that server ends); a refused extra part no longer stops a download
  that is receiving; a server's own "try again in" time is followed up to a minute; and only a
  server busy for 5 minutes with nothing of MDM's open to it stops a download, which keeps what
  it has so it resumes ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730))
- ✅ Comments in the project's issues and discussions that try to make people run a program from
  the internet (a "paste this into PowerShell" fix, an encoded command, a password-protected
  archive) are hidden as soon as they are posted, with a note telling readers not to run it and
  what to do if they did (`tools/comment-guard/`)
- ✅ Browser add-on: the Download video button fades in a video's full screen after a key press
  on the player (F on YouTube), as it does after the mouse: a key on the player shows it for a
  moment, the next key brings it back, and Tab still reaches it and keeps it while it has the
  focus ([#3015](https://github.com/anefzaoui/misterdownloadmanager/issues/3015))
- ✅ Browser add-on: **Pause on** a site, a switch at the top of the toolbar button's popup, leaves
  that site's downloads to the browser's own download manager at once, without a reload, until it
  is switched off or the browser closes; the button shows **II** on that site's tabs (idea in
  [#2741](https://github.com/anefzaoui/misterdownloadmanager/issues/2741))
- ✅ A running download's number of connections changes from its progress window's Speed Limiter
  tab and takes effect at once, without starting it again: fewer close as soon as they have
  written what they received, more open within what the server allows; the number stays with
  the download ([#2687](https://github.com/anefzaoui/misterdownloadmanager/issues/2687), in
  [#2739](https://github.com/anefzaoui/misterdownloadmanager/issues/2739))
- ✅ The clipboard monitor no longer offers a link that is already in the download list, finished
  or not (a `#` part at its end doesn't count); **Add URL** still takes it
  ([#2666](https://github.com/anefzaoui/misterdownloadmanager/issues/2666), in
  [#2739](https://github.com/anefzaoui/misterdownloadmanager/issues/2739))
- ✅ Link grabber: magnet links listed next to web links (also from the browser's **Download all
  links** and Add URL's page files), each torrent once; the queue the links go to chosen in the
  window and remembered; Batch download is a tab of the same window, its addresses added to a
  queue or to the list
  ([#2676](https://github.com/anefzaoui/misterdownloadmanager/issues/2676),
  [#2678](https://github.com/anefzaoui/misterdownloadmanager/issues/2678), in
  [#2739](https://github.com/anefzaoui/misterdownloadmanager/issues/2739))
- ✅ Torrents: protocol encryption (**Torrent settings → Encryption**: prefer, require or off;
  prefer by default), and the Peers tab says which connections are encrypted; qBittorrent and
  the other libtorrent-based clients answer them too
  ([#2654](https://github.com/anefzaoui/misterdownloadmanager/issues/2654), in
  [#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738) and
  [#3131](https://github.com/anefzaoui/misterdownloadmanager/pull/3131))
- ✅ Torrents: web seeds (a `.torrent` file's `url-list`, a magnet link's `ws=`): pieces come from
  the web servers a torrent names too, checked like any peer's, and a web seed that sends bad
  data is dropped ([#2155](https://github.com/anefzaoui/misterdownloadmanager/issues/2155), in
  [#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Torrents: **Stop sharing once other seeds reach** a number, counted from the trackers and the
  peers ([discussion #2746](https://github.com/anefzaoui/misterdownloadmanager/discussions/2746))
- ✅ **Preview** plays a streamed video (HLS `.m3u8`, DASH) while it downloads: its pieces are
  joined in order into one file as they arrive, so the start is there first, nothing is stored
  twice and the end needs no second copy; Preview says why when a stream can't be played yet
  ([#2541](https://github.com/anefzaoui/misterdownloadmanager/issues/2541), in
  [#2737](https://github.com/anefzaoui/misterdownloadmanager/issues/2737))

## Version 0.6.1

Released on 2026-12-20: everything below is in version 0.6.1.

- ✅ Videos: **Subtitles only** in one click. Chosen in Download video, it picks a language at
  once when **Subtitles** says None (MDM's own language when the video has it, the uploader's
  before the automatic captions, else the video's own, else the first), so **Download Now** works
  at once, and a video chosen again puts Subtitles back; the browser's video button has
  **Subtitles only** in its menu when the video has subtitles, which saves them alone without
  opening the window. The same on Linux, macOS and Android's Download video
  ([#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ Download video: a playlist that lists only part of its videos (yt-dlp gave up on the site's
  next page without an error) says after how many it stopped and shows yt-dlp's warning, and
  **List the rest** stays offered; before, it stopped short with nothing said (in
  [#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ The browser's video button: its menu shows the video's subtitles again, as chips under the
  filters (None and each language, the one MDM would save checked); the one chosen goes with the
  quality clicked. Before, they never showed, so a quality from the menu always took Options'
  subtitles (in [#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ Options → Proxy / Socks: **No proxy/socks** connects directly for everything (downloads, look-ups,
  MDM's own requests and crash reports, torrents' HTTP trackers, yt-dlp and gallery-dl), never
  through the system's proxy or the proxy variables, whatever **Use proxy/socks from a browser's
  request…** says; the default is now **Use system settings**, and an earlier version's No
  proxy/socks that went through the system's proxy is switched to it once on update (and in its
  exported settings), so nothing changes until you choose No proxy/socks again
  ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730))
- ✅ Videos: an encrypted HLS stream whose server sends its key compressed (gzip or deflate) no
  longer stops with "the key is 36 bytes, not 16"; a playlist or pieces sent compressed are
  uncompressed too, as browsers and yt-dlp do
  ([#3430](https://github.com/anefzaoui/misterdownloadmanager/issues/3430), in
  [#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ macOS: Download status, Check for updates and the other dialogs have macOS's own title bar
  again; on macOS 26 and later their title and buttons floated over what was behind them and
  the bar didn't respond properly (in
  [#2735](https://github.com/anefzaoui/misterdownloadmanager/issues/2735))
- ✅ Progress and Download complete windows open where you last moved one of their kind (inside
  the screen, a step further for each one already there), with the stack of download windows on
  or off and after a restart too; a kind never moved still opens in the stack, and turning the
  stack on or off forgets those places (in [#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728))
- ✅ "Why MDM can't connect" no longer opens at start when nothing is downloading: an update
  check that fails before the internet is up stays in MDM's log, and the notice opens only when
  one of your downloads can't connect
  ([#3335](https://github.com/anefzaoui/misterdownloadmanager/issues/3335), in
  [#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730))
- ✅ Windows, Linux and macOS: a new window (Download complete, a progress window, a dialog)
  opens once the graphics card has finished MDM's earlier work, instead of holding MDM's window
  until then: a busy or held-up card no longer freezes MDM as a download finishes
  ([#3345](https://github.com/anefzaoui/misterdownloadmanager/issues/3345), in
  [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ Android: Helpers no longer lists Node.js, which has no build for Android and so could only
  fail to install; video pages run their JavaScript with the app's own QuickJS
  ([#3359](https://github.com/anefzaoui/misterdownloadmanager/issues/3359), in
  [#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ Android and computers: downloads paused by hand stay paused when a playlist, Batch download's
  or Link grabber's links are started in the same queue; only the new ones start
  ([#3241](https://github.com/anefzaoui/misterdownloadmanager/issues/3241), in
  [#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ Android and computers: a TikTok short link (`vm.tiktok.com`, `vt.tiktok.com`, `tiktok.com/t/`)
  or a Facebook reel's or video's share link (`facebook.com/share/r/`, `share/v/`) given to Add a
  link or shared to MDM goes to Download video, not downloaded as a file
  ([discussion #3269](https://github.com/anefzaoui/misterdownloadmanager/discussions/3269),
  [#3277](https://github.com/anefzaoui/misterdownloadmanager/issues/3277), in
  [#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ Android: downloads into a folder picked on an SD card or a USB drive work on Android 11 and
  later: MDM writes there through the access the folder picker grants (and keeps it across
  restarts) instead of the folder's path, which Android refuses; a file already there is never
  overwritten ([#3243](https://github.com/anefzaoui/misterdownloadmanager/issues/3243), in
  [#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ Torrents: a finished torrent whose files were deleted no longer downloads them again by itself
  when it is shared (Recheck, then Resume, does); one that finds pieces missing while shared stops
  and says so, and Resume downloads them
  ([#3308](https://github.com/anefzaoui/misterdownloadmanager/issues/3308), in
  [#2732](https://github.com/anefzaoui/misterdownloadmanager/issues/2732))
- ✅ Android: the APKs carry a v1 (JAR) signature too, for package installers that read only
  that kind; the release check requires v1, v2 and v3
  (in [#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ The download list survives going back to an older MDM: one that can't read it no longer
  costs it, as the next start of this version brings it back with what was added meanwhile
  ([#3370](https://github.com/anefzaoui/misterdownloadmanager/issues/3370), in
  [#3043](https://github.com/anefzaoui/misterdownloadmanager/issues/3043))
- ✅ Android browser: a page's "open in app" link that MDM itself would take opens in the
  tab, its file downloaded with the page's cookies and back to the page, instead of reaching
  MDM as if another app had shared it (in [#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ Android browser: the shield counts each page from its first request, an app-like site's
  pages too, and the address bar follows them; Close private tabs leaves the shown page's
  address in the bar
  (in [#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ Android browser: with the phone on its side, MDM's pages on a rail and the browser's
  buttons in its address bar, so the page keeps the screen's height (in [#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ Android: Firefox for Android offers MDM for its downloads again (its Download Settings →
  Manage downloads with another app), as it did before MDM had a browser of its own
  ([#3233](https://github.com/anefzaoui/misterdownloadmanager/issues/3233))
- ✅ Android: a download deleted just before leaving MDM stays deleted, instead of coming back
  when MDM is closed from the recent apps while its Undo is still offered
- ✅ Android: a downloaded .apk installs from MDM: the full edition hands it to Android's installer
  (which asks once to allow MDM under "Install unknown apps"); the Google Play edition, which may
  not install apps, opens its folder in Files instead
  ([#3248](https://github.com/anefzaoui/misterdownloadmanager/issues/3248), in
  [#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ Android and computers: downloads started together (a playlist's videos, a queue's files) no
  longer start beyond the free space: each one's check counts what the others on the same drive
  still need, and one refused for lack of space takes nothing from the others
  ([#3228](https://github.com/anefzaoui/misterdownloadmanager/issues/3228), in
  [#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ Android: a download added with Later isn't listed (or counted on Home) while the Download later
  sheet asks for its queue; Back cancels the add, so it no longer shows and then vanishes
  ([#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ Android: tapping or typing in a search box (Settings → Language → Find, for one) no longer
  risks closing the app ([#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ Android browser: the bottom bars and the page no longer flicker near the end of a page a
  little taller than the screen, such as Google's home page
  ([#3248](https://github.com/anefzaoui/misterdownloadmanager/issues/3248), in
  [#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ Android 8 and 9: the app starts again; 0.6.0 stopped before its first screen there, while
  it set up what screen readers read
  ([discussion #3281](https://github.com/anefzaoui/misterdownloadmanager/discussions/3281), in
  [#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ Android: the screen shown when the app can't start, and the name of its notification channel
  in Android's settings, are in every language MDM offers (only Arabic had them, in part); a
  release now checks that every language has them
  (in [#2736](https://github.com/anefzaoui/misterdownloadmanager/issues/2736))
- ✅ YouTube: `"The page needs to be reloaded"` is recognised as an out-of-date yt-dlp failure, and
  a Look up that fails on a system yt-dlp says so, offers **Use MDM's own copy** and looks the page
  up again once it is in; the browser's video menu shows the same note
  ([#2973](https://github.com/anefzaoui/misterdownloadmanager/issues/2973), in
  [#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ The texts added for 0.6 (Statistics, torrents, the link grabber, delete options) translated
  into every language, 250 to 300 per language (machine translations, marked for review); the
  release workflow now stops when any language lacks a text
  ([#3256](https://github.com/anefzaoui/misterdownloadmanager/issues/3256))
- ✅ Browser add-on: links to a download server from a paused or excluded site stay in the
  browser when it identifies the site even without a referrer
  ([#2741](https://github.com/anefzaoui/misterdownloadmanager/issues/2741))
- ✅ Help: what a download's error means and what to do (403 Forbidden, 404, an expired link, a
  busy server, a missing drive), why a download starts before Start Download, the two windows a
  download opens, and one Download complete window for many downloads
  ([the guides](docs/how-to.md), [#3154](https://github.com/anefzaoui/misterdownloadmanager/issues/3154))
- ✅ Website: the home page shows every system MDM runs on, in one row above "Created and
  maintained by", the same logos as the README's strip
  ([#3218](https://github.com/anefzaoui/misterdownloadmanager/issues/3218))
- ✅ Website: the What's new page's links to the project's own files (contributing, releasing,
  the Android notes) open their page on the site or the file on GitHub
- ✅ Website: 0.6.0's pages and the new help pages translated into all 21 languages (each 99.5% or
  more; the few texts left come with the next run)
- ✅ AI assistants (MCP): `add_download` given a video's page (YouTube, Vimeo, ...) opens the
  Download video window, with the folder, file name and sign-in it was given, for you to pick the
  quality, instead of saving the page as a file; MDM started without its window says it can't.
  MCP tools that look a video up and download it come next
  ([#3163](https://github.com/anefzaoui/misterdownloadmanager/issues/3163))
- ✅ Help: how-to guides that answer the questions people ask, each step by step with a picture of
  the window and the control to use ringed: catching or leaving downloads, magnet links and
  seeding, videos and playlists, connections, proxies and retries, queues, folders and archives,
  the phone, moving to a new computer, updating, language, starting and closing MDM; the website
  marks each guide's question and answer, and its steps, for search engines
  ([the guides](docs/how-to.md), [#3154](https://github.com/anefzaoui/misterdownloadmanager/issues/3154))
- ✅ Help: more answers in the words people search with: every category's folder inside one
  folder (General's), why a download went to another folder or the folder box is greyed,
  renaming or moving a download, and many links at once
  ([the guides](docs/how-to.md), [#556](https://github.com/anefzaoui/misterdownloadmanager/issues/556))
- ✅ Help: more questions in the words people search with: sequential torrent downloads, a black
  or blank window, Google Drive, a whole FTP folder or "Index of" page, Instagram and Facebook
  videos, Open folder's file manager on Linux, and less motion with Windows' Animation effects off
  ([the guides](docs/how-to.md), [#3154](https://github.com/anefzaoui/misterdownloadmanager/issues/3154))
- ✅ Website: the build reports impossible dates and times in the sitemap and structured data alongside the other page checks
- ✅ Tests: `tools/extension/e2e.mjs` writes a marker file when creating its `E2E_WORK` folder, refuses to delete a non-empty folder without it, and rejects drive roots, the repository and user folders ([#2639](https://github.com/anefzaoui/misterdownloadmanager/issues/2639))
- ✅ Lab: the screenshot script waits for the requested menu and submenu to appear and for the popup to close before the next shot ([#2916](https://github.com/anefzaoui/misterdownloadmanager/issues/2916))
- ✅ Tests: the Android emulator test installs the next edition only once Android has let go of the last one's files in the Download folder, so its first download is no longer refused at the end ("Operation not permitted") when Android gets to that late
- ✅ Website: a local build checks for Git history once, even in a shallow checkout or without Git
- ✅ Tests: the check that selectable read-only lines are named by their row compares the lines, not the order the accessibility update lists them in, which differs on 32-bit Windows
- ✅ Weblate imports stop before rewriting a catalog if a translation field or plural form is missing from an entry
- ✅ Firefox and Waterfox leave small downloads to the browser at the chosen minimum size even when the server explicitly says the file is uncompressed
- ✅ Browser add-on: downloading from the same address again uses the new page and leaves the previous form behind
- ✅ MediaFire: a file is looked up through MediaFire's public API (its name and size, always over
  https) instead of its page, which the site's bot check watches; a file the API doesn't know
  shows as not found, and a MediaFire link's row is named after its file, not `file`
  ([#2029](https://github.com/anefzaoui/misterdownloadmanager/issues/2029))
- ✅ Browser add-on: wildcards in File types also match PDFs, music and videos the browser would open
- ✅ Browser add-on: the copy from Microsoft Edge Add-ons (its own ID there) reaches MDM like the
  Chrome Web Store's and the app folder's
  ([#2742](https://github.com/anefzaoui/misterdownloadmanager/issues/2742))
- ✅ Release tools: a failed Cargo update restores the previous version in `Cargo.toml` unless the file changed while Cargo ran
- ✅ Website: the build follows relative links from each page and checks links to the site that omit the scheme
- ✅ Safari: links with a percent-encoded file extension follow the same file type settings as ordinary links
- ✅ Windows 7: the first secure connection no longer waits 20 seconds to over a minute (Check for
  updates failed): servers are checked with Mozilla's roots first, Windows' only for what those
  can't vouch for ([#2659](https://github.com/anefzaoui/misterdownloadmanager/issues/2659))
- ✅ Windows 7: MDM installs the Windows update its yt-dlp needs (KB3063858, Microsoft's own
  package, checked against a pinned SHA-256, with Windows' installer and administrator prompt)
  where it's missing, from the first start, Helpers and Download video ([#2657](https://github.com/anefzaoui/misterdownloadmanager/issues/2657))
- ✅ Windows 7: yt-dlp for video pages, built for Windows 7 from yt-dlp's source, with QuickJS for
  YouTube, installed and kept up to date only as MDM's signed list names them; the first start,
  Helpers and Download video offer it there again
  ([#2657](https://github.com/anefzaoui/misterdownloadmanager/issues/2657))
- ✅ Windows 7: Georgian, Gujarati and the other languages whose script Windows 7 draws with a font
  of its own show their names instead of boxes
  ([#2660](https://github.com/anefzaoui/misterdownloadmanager/issues/2660))
- ✅ Windows 7: Resume after Pause goes on with a torrent's own files instead of asking whether MDM
  made them ([#2648](https://github.com/anefzaoui/misterdownloadmanager/issues/2648))
- ✅ Several downloads at once: their progress and Download complete windows stack neatly in the
  bottom corner of the main window's screen, above the taskbar, each one whole, instead of opening
  on top of each other; windows you move stay put, and the next one takes a closed one's place;
  a box in Options turns it off
  ([#2741](https://github.com/anefzaoui/misterdownloadmanager/issues/2741), [idea](https://github.com/anefzaoui/misterdownloadmanager/discussions/3020))
- ✅ Download list backup: **Tasks → Export → Download list backup...** saves every download, the
  queues, categories and settings in one file, and **Tasks → Import → Download list backup...**
  adds what the list doesn't have yet, here or on another computer, never twice and without
  passwords or sign-ins; nothing imported starts by itself or saves into a system or startup
  folder
  ([#2723](https://github.com/anefzaoui/misterdownloadmanager/issues/2723))
- ✅ Linux: **Download File Info** and the other dialogs that can be resized float again on tiling
  window managers (Hyprland, sway, i3), and can still be resized
  ([#3615](https://github.com/anefzaoui/misterdownloadmanager/issues/3615),
  [#3341](https://github.com/anefzaoui/misterdownloadmanager/issues/3341))
- ✅ Take an unfinished download to another computer: right-click a stopped download → **Export
  unfinished download...** saves its data so far, its address, referrer and file name in one
  `.mdmpart` file, and **Tasks → Import → Unfinished download...** on the other computer goes on
  from where it stopped; request headers and cookies go only when ticked, a file that changed on
  the server since starts again from the beginning, and a damaged or wrong file is refused with
  the reason
  ([#2698](https://github.com/anefzaoui/misterdownloadmanager/issues/2698))
- ✅ Video helpers: MDM uses the yt-dlp, ffmpeg and gallery-dl it downloads and keeps up to date
  wherever it has a copy of its own for the system; one found on the computer is used only when
  picked in Helpers, or where MDM has none (an old yt-dlp on the `PATH` made every look-up fail)
  (in [#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ Videos in pieces (HLS, DASH): a piece gone for good from the site (404 or 410, in a new list
  too, or with no new list to be had) is skipped as yt-dlp skips it, and the download's log says
  which; the video finishes without those few seconds instead of failing at that piece. The first
  piece, or several gone one after another, still fail the download
  ([#3285](https://github.com/anefzaoui/misterdownloadmanager/issues/3285), in
  [#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ Videos behind a site's bot check: a playlist or first pieces the site refuses to MDM's own
  connection (403) are asked again the way a browser connects; refused that way too, yt-dlp
  downloads the video itself, as before 0.6.0, and the download's log says why. A look-up the
  bot check refuses is made once more as yt-dlp suggests, impersonating a browser
  ([#3370](https://github.com/anefzaoui/misterdownloadmanager/issues/3370), in
  [#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ Chinese and Japanese: a line no longer ends early, half empty, before a word that starts in
  Latin letters and runs into the text ("XZ；拆分压缩包…" in Options → Archives); the word starts
  on that line, and a file type in it such as .part1.rar is kept whole
  ([#3485](https://github.com/anefzaoui/misterdownloadmanager/discussions/3485), in
  [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ Website: every page in all 21 languages for 0.6.1, the download rows, the thanks to
  contributors and the Android page included; the pages no longer say the Android app is still
  to come, and a release now checks that every language has every text of the site (a reply
  from GitHub cut off mid-way is asked again instead of failing that check)
  ([#3154](https://github.com/anefzaoui/misterdownloadmanager/issues/3154))

## Done since 0.6.1

These ship in the next version.

- ✅ Files of deleted downloads no longer stay behind when MDM closes, or the computer shuts down,
  in the middle of the delete: the next start finishes it, and keeps any file changed or replaced
  meanwhile
- ✅ The same for deleted torrents, and for a file being replaced by a new download of it; a file the
  Recycle Bin refused no longer goes with a video of a similar name
- ✅ Add URL's page files: the window stays open while the page is read, a page without files
  adds nothing and says so there, a sign-in typed in Add URL goes with the page's files on the
  same site, and a file linked with different `#fragment`s is listed once
  ([#3091](https://github.com/anefzaoui/misterdownloadmanager/pull/3091))
- ✅ Thousands of finished downloads deleted at once, with their files, no longer freeze or crash
  MDM ([#3368](https://github.com/anefzaoui/misterdownloadmanager/issues/3368))
- ✅ Helpers: a portable copy whose folder was moved (to another drive, for example) finds the
  yt-dlp, ffmpeg, gallery-dl, Node.js and Mesa it brought along; before, it counted them as missing
  and offered to download them again
  ([#3273](https://github.com/anefzaoui/misterdownloadmanager/issues/3273), in
  [#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ Translations live in the repository only: Weblate is no longer used, its gettext copies and the
  tools for them are gone, and a translation is fixed in `i18n/<code>.tsv` with a pull request
  ([#3319](https://github.com/anefzaoui/misterdownloadmanager/issues/3319))
- ✅ A very quick click beside a scroll bar's handle, on its arrows or on a number box's arrows is
  never lost ([#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728))
- ✅ Translations by native speakers: Arabic's word for the browser is المتصفح everywhere (it was
  المستعرض), the progress window's last tab in Turkish is **Bitiş seçenekleri**, and the Persian and
  Swedish suggestions waiting on Weblate are in the app
  ([#3319](https://github.com/anefzaoui/misterdownloadmanager/issues/3319),
  [#2594](https://github.com/anefzaoui/misterdownloadmanager/issues/2594))
- ✅ Linux: the menu entry's search words name only MDM and "download manager"
- ✅ Site rules: a rule's headers and User-Agent follow the rule more closely
  ([#1778](https://github.com/anefzaoui/misterdownloadmanager/issues/1778))
- ✅ Help → Check for updates: the release notes' full list starts under its title (**All 806
  changes** in 0.6.0's), without the `<details>` and `<summary>` tags that fold it on GitHub's
  page ([#3246](https://github.com/anefzaoui/misterdownloadmanager/issues/3246), in
  [#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728))
- ✅ macOS: downloads to a network share (SMB) save their progress and finish instead of stopping
  after a few seconds with "Operation not supported"
  ([#3252](https://github.com/anefzaoui/misterdownloadmanager/issues/3252))
- ✅ Windows: **Open folder** brings the Explorer window already open on the folder to the front with
  the file selected, instead of opening one more window each time
  ([#3627](https://github.com/anefzaoui/misterdownloadmanager/issues/3627))
- ✅ macOS: the Delete key (⌫) removes the selected downloads, with Shift their files too (both ask
  first), and the menus show that key
  ([#3562](https://github.com/anefzaoui/misterdownloadmanager/issues/3562))
- ✅ CI: the job that runs a pull request's new tests 10 times also builds the example programs
  those tests start, as a plain `cargo test` does (it failed a good test for the missing program)
- ✅ The Download video button in Firefox: its ✕ is inside its frame again
  ([#3249](https://github.com/anefzaoui/misterdownloadmanager/issues/3249))
- ✅ Tests: the Android emulator checks no longer take a crash of Android's own screen-reading tool for
  a phone that hangs
- ✅ macOS: every shortcut MDM shows uses the Mac's own signs (⌘, ⇧, ⌥, ↩) in every language; in
  German and others they read as on a PC's keyboard
- ✅ Release: each release tag signs the Android app on GitHub's runners and puts its APKs and
  their checksums on the GitHub release by itself (the website's APK button follows), the Google
  Play bundle kept for its upload; the maintainer's computer signs only as a fallback
- ✅ Android: one APK to download, the universal one for any phone or tablet (no more APK per
  processor; Google Play still gets its bundle with every processor), and the website rebuilds
  itself as soon as a release's APK is attached, so its Android button links it at once
- ✅ Windows: a crash inside a graphics card's Direct3D 12 driver moves MDM to OpenGL from the next
  start; a crash in another program's overlay or recorder doesn't. When OpenGL failed too and only
  software drawing is left, the card is tried once more after 6 hours
  ([#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729))
- ✅ Windows: a window frozen waiting for the graphics card moves MDM to OpenGL from the next start
  too, once the crash report window has the release's symbols
  ([#3345](https://github.com/anefzaoui/misterdownloadmanager/issues/3345))
- ✅ Website: the new help guides, the **Is it safe?** page, installing on a Mac and the three comparisons translated into all 21 other languages
- ✅ **A declared video that is gone (404, 410)** (a stale player or a made-up address in the page's
  metadata) leaves the page's own find standing, so the look-up offers the video yt-dlp found on the
  page instead of failing
- ✅ Browser add-on: **Media on this page** lists the sounds a page played from MDM's Options →
  File types → **Don't take files smaller than**, 0 included, instead of a fixed 64 KB (short
  sound effects were missing); while MDM can't be reached it keeps 64 KB, so a page's clicks and
  chimes stay out ([#3572](https://github.com/anefzaoui/misterdownloadmanager/issues/3572),
  part of [#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ HLS pieces checked as they arrive: a piece answered with only a picture (or with nothing
  at all) is asked again instead of being saved as it is, a picture in front of a piece is
  taken off, and a piece that stays empty is left out as a piece gone for good is, the log
  saying which, instead of being saved as it came
  ([#3146](https://github.com/anefzaoui/misterdownloadmanager/issues/3146))
- ✅ Browser add-on: **Download selected links** also takes addresses written as text when the
  selection holds no link (web, FTP and magnet addresses, in a text box or a frame too), and the
  help page opens when there is nothing to download instead of nothing happening
  ([#3321](https://github.com/anefzaoui/misterdownloadmanager/issues/3321), part of
  [#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730))
- ✅ Idle: MDM hidden in the notification area with nothing to do stops waking the computer: its
  clock looks every 10 s instead of twice a second (a queue's start time still on time), the
  freeze watchdog rests between frames, and the crash monitor waits for the app instead of
  looking a hundred times a second (part of [#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729)
  and [#2735](https://github.com/anefzaoui/misterdownloadmanager/issues/2735))
- ✅ Videos: a download whose saved file holds no picture, though a video's quality was chosen
  (only its sound came), is no longer marked Complete: it says the file has no picture and keeps
  the file as it is ([#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ **Subtitles put into the video keep their names**: each embedded subtitle track carries its name
  (MP4's handler name, MKV's title) and a three-letter language code, so a player's subtitle menu
  lists "Turkish", "English"… instead of `mov_text` entries
- ✅ Windows: the mouse wheel reaches an open drop-down list under the pointer also when Windows'
  "Scroll inactive windows when I hover over them" is off, and on Windows 7, for the long lists that scroll
  ([#3628](https://github.com/anefzaoui/misterdownloadmanager/pull/3628))
- ✅ Clipboard: a copied link on a site or at an address that Options → File types leaves to the
  browser is no longer offered for download; the clipboard's check looked at the file type only
  ([#3245](https://github.com/anefzaoui/misterdownloadmanager/issues/3245), in
  [#3043](https://github.com/anefzaoui/misterdownloadmanager/issues/3043))
- ✅ Videos: when yt-dlp couldn't start the ffmpeg it was given (a library of it missing or
  blocked) and left the picture and the sound apart, the download says so and keeps both for
  Resume, instead of "yt-dlp said it saved the file, but it isn't there" at 99.9 % every time;
  an ffmpeg picked in Helpers under another name than `ffmpeg` is used
  ([#3540](https://github.com/anefzaoui/misterdownloadmanager/issues/3540))
- ✅ Android: a link site's **Click'n'Load** button works in MDM's own browser: its links open in
  Link grabber to tick, once you allow the site. Off by default (**Settings → Link grabber**); not
  in the Google Play version ([#2743](https://github.com/anefzaoui/misterdownloadmanager/issues/2743))
- ✅ Android: browsers that hand their downloads to another app can hand them to MDM: **Add link**
  opens with the address and the file name, and the page, cookies and User-Agent when the browser
  sends them; nothing starts before you say so. MDM is now in Kiwi's list, and what
  Kiwi and Vivaldi send no longer opens MDM's own browser ([#2173](https://github.com/anefzaoui/misterdownloadmanager/issues/2173),
  [#2743](https://github.com/anefzaoui/misterdownloadmanager/issues/2743))
- ✅ Click'n'Load: the last link of a package some sites encrypt no longer ends in stray characters
  ([#2743](https://github.com/anefzaoui/misterdownloadmanager/issues/2743))
- ✅ Videos: when MDM's own ffmpeg can't start (a file of it missing, damaged or blocked), MDM
  installs it again by itself, checked as the first time, and the download goes on; if the new
  copy can't start either, the download says so and which folder to allow in the security program;
  Windows' "DLL was not found" box no longer holds the download
  ([#3540](https://github.com/anefzaoui/misterdownloadmanager/issues/3540),
  part of [#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ Windows: browser integration is set up on PCs where Windows' registry tools are turned off
  (an organization's or a school's policy, some tuned copies of Windows) or stopped by security
  software: setup, **Set it up** and the repair at each start no longer go through them
  ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730),
  [#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- ✅ aria2 RPC: a `User-Agent` or `Referer` given as a header is the one sent when the
  `user-agent` or `referer` option is given too, as aria2 does; MDM sent the option's, and a site
  that wanted the header's answered 403 Forbidden
  ([#3278](https://github.com/anefzaoui/misterdownloadmanager/issues/3278), in
  [#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730))
- ✅ Videos: when a piece server answers 429 or 503, the connections it turned away wait out its pause
  and go on in parallel, half of them after each new pause and never fewer than two (no more last
  pieces crawling at 99 %); a busy moment counts as one pause, not one per connection
- ✅ A CDN whose servers each keep their own copy of a file, each under its own ETag and date, no
  longer stops a download with "the file changed on the server" part way through or on every
  Resume: the other copy's bytes are compared with the download's, as for copies without an ETag
  ([#3486](https://github.com/anefzaoui/misterdownloadmanager/issues/3486),
  [#3535](https://github.com/anefzaoui/misterdownloadmanager/issues/3535))
- ✅ Android: Browser settings opened from Settings → Browser (search engine, home page, clear
  browsing data) no longer load the home page under them, so they no longer freeze where the
  browser's page does (clearing the data itself still starts the browser's engine); Back returns
  to Settings ([#3532](https://github.com/anefzaoui/misterdownloadmanager/issues/3532))
- ✅ Videos: a player's **trick-play (I-frames only) preview playlist** is no longer taken for the video, and
  a master playlist stands for its own variants and sound playlists when the browser add-on picks the
  stream the button over a video sends or asks what the tab played (two players on a page stay two)
- ✅ Without a window (`--headless`), the browser's **Download video** button works: the quality
  picked in its menu downloads, and a video sent without one downloads in the best quality; it
  said "Sent" and nothing came (https://github.com/anefzaoui/misterdownloadmanager/discussions/3513)
- ✅ Android: the built-in browser's screen shows at once when it first opens, with a spinner until
  the page comes, instead of a black screen and the app freezing while Android's browser engine is
  read from a slow or busy storage; in dark mode a slow site's page area is no longer plain black
  ([#3532](https://github.com/anefzaoui/misterdownloadmanager/issues/3532),
  [#3266](https://github.com/anefzaoui/misterdownloadmanager/issues/3266))
- ✅ Browser add-on, Firefox: a download answering a form over about 1 MB stays with Firefox instead of
  being asked for with an empty form ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730))
- ✅ Browser add-on: a window a page fills or uses itself stays open when MDM takes the file its
  form is answered with; only a tab opened just for the download closes
  ([#3601](https://github.com/anefzaoui/misterdownloadmanager/issues/3601))
- ✅ Windows: MDM's notification area icon no longer freezes the window while Windows Explorer is
  busy or doesn't answer, nor does asking it whether pop-ups should wait; the icon is offered
  again until Windows takes it, and the line under the list says when there is none; a window
  closed, or started with Windows, meanwhile goes to the notification area once the icon is there
  ([#3183](https://github.com/anefzaoui/misterdownloadmanager/issues/3183),
  [#3409](https://github.com/anefzaoui/misterdownloadmanager/issues/3409))
- ✅ Browser add-on: signing in works again on forums that send their form into a hidden frame
  ([#3638](https://github.com/anefzaoui/misterdownloadmanager/issues/3638))
- ✅ Videos: a site rule's headers are handled more carefully when a video's server redirects

## Being worked on

These ship in a later version, when they're ready.

### Being built

- ✅ **Torrent settings** in tabs, as Options has them, instead of one long page: **General**
  (what opens magnet links and `.torrent` files, the watched folder), **Sharing** (where sharing
  stops, the upload speed), **Connection** (incoming connections, the port, the proxy),
  **Peers** (the DHT, local peers, encryption, the blocklist, Banned peers) and **Trackers** (the
  public tracker list, Own trackers); every setting kept, with the same defaults. On a phone the
  page has the same groups as sections
  ([#2738](https://github.com/anefzaoui/misterdownloadmanager/issues/2738))
- ✅ Large form downloads stay with the browser when encoding the fields would exceed the handoff limit.
- ✅ Videos: a YouTube link to a video opened from a playlist (`watch?v=…&list=…`,
  `youtu.be/…?list=…`, YouTube Music's), pasted into Add URL or shared with MDM on a phone, asks
  first, before anything is looked up: **This video** downloads it as before, **The whole
  playlist** lists the playlist as a link to the playlist does; a link to the playlist alone still
  opens it at once, and a video in one of YouTube's mixes stays the one video
  ([#2737](https://github.com/anefzaoui/misterdownloadmanager/issues/2737))
- ✅ Alt-click leaves a download in the browser even when the page drops the part after `#` from the link. ([#1494](https://github.com/anefzaoui/misterdownloadmanager/issues/1494))
- ✅ Download video: once Download is pressed, the download's window says "Starting the video's
  download…" beside a turning ring (the list says "Starting..."), instead of 0 % in its title,
  0 bytes and 0 speed with nothing said until the first byte. The start still takes the look-up
  the qualities were listed from, and no longer waits for a media server's alternative that
  doesn't answer while the server itself does. The same on Linux, macOS and Android
  ([#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))
- 🔄 Linux: MDM as a Flatpak. Its description for software centres and its desktop entry are
  ready, and a copy running as a Flatpak leaves its updates to Flatpak; the Flathub listing comes
  next ([#2742](https://github.com/anefzaoui/misterdownloadmanager/issues/2742))
- ✅ The benchmark chart and summary agree when a file ends up the wrong size. The report lists how many measured runs failed. ([#71](https://github.com/anefzaoui/misterdownloadmanager/issues/71))
- 🔄 Automatic crash, freeze and error reports, for those who agree: a relay files each problem
  as one GitHub issue, kept up to date, with nothing personal in it; the relay and the report MDM
  would send, with its checks, are done; the crash report window's **Send automatically** and
  "See what's sent", the Options switch and sending with retries are in review; putting the relay
  online comes next ([#2707](https://github.com/anefzaoui/misterdownloadmanager/issues/2707))
- ✅ Torrent downloads stay in the browser when requested even if the link encodes the extension and the server supplies a different name.
- 🔄 A file name typed too long for its folder (with the files saved beside it while it
  downloads), of any file type, is caught as it is typed, instead of the download failing at 0%
  with "the file name is too long": **Download video from a page**'s File name and **Download
  File Info**'s Save As go red and hold the download, the progress window's Rename too; and a
  download that failed so takes its Rename as it is resumed
  ([#1102](https://github.com/anefzaoui/misterdownloadmanager/issues/1102)): in review
- ✅ Sending a page's links to another MDM respects encoded extensions and an empty file type list.
- 🔄 A site whose bot check refused a download rests, not just that file: no other download of
  that site starts, and none is retried, for 2 minutes, then 5, 15 and 30 after each refusal in a
  row; a queue no longer runs through a site's files as fast as they are refused
  ([#2024](https://github.com/anefzaoui/misterdownloadmanager/issues/2024)): in review
- ✅ **The tray icon's downloads panel**: a click on the icon shows what is downloading, with the progress window's Pause/Resume (Stop and save for a recording) and Cancel for each download and a button for the main window; a double click opens the window; **Options → General → Show downloads when the notification area icon is clicked** (ticked in a new copy, unticked in one set up before it) ([#1365](https://github.com/anefzaoui/misterdownloadmanager/issues/1365))
- ✅ **Add torrent**: choose whether a multi-file torrent gets an outer folder, with shared-destination ownership and deletion safeguards ([discussion #965](https://github.com/anefzaoui/misterdownloadmanager/discussions/965), [PR #1121](https://github.com/anefzaoui/misterdownloadmanager/pull/1121))
- 🔄 **Add torrent**: a **Rename** row (main name and extension) to rename a single-file torrent or a multi-file torrent's folder before the download starts ([#517](https://github.com/anefzaoui/misterdownloadmanager/issues/517)): in review
- ✅ The changelog tool keeps its instructions and the release note when an entry is called README.
- 🔄 Windows builds signed through SignPath when its token is set: the programs, the installers
  and their uninstallers, in two signing requests per release, each in a job of its own before
  anything is published; in review
- ✅ The release tool stops when the workspace version is missing, leaving dependency versions alone.
- 🔄 Linux, what's left ([#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164)):
  screen readers (Orca) reading MDM's windows; browsers installed as a Flatpak (Firefox from
  Flathub may reach MDM through the desktop, as the Snap does: to check); Vulkan as the
  default renderer (below)
- ✅ Download all links and Download selected links also collect links inside inline SVG diagrams.
- 🔄 The Safari extension (in 0.5.2): still to check in Safari itself, signed with a Developer ID
- 🔄 **An Android app** on MDM's own engine and interface, landing in three parts
  ([PR #1259](https://github.com/anefzaoui/misterdownloadmanager/pull/1259)): the shared crates
  building for Android, the desktop unchanged (done,
  [#1765](https://github.com/anefzaoui/misterdownloadmanager/pull/1765)); the app itself, MDM's
  interface in a phone layout with its downloads kept running in the background (in review,
  from [@pavan-98](https://github.com/pavan-98)'s work: the download list with selection, search
  and sort, every window as a page laid out for a phone, the notifications kept up to date with
  the app in the background, links and `.torrent` files shared to MDM, Open / Open with / Share
  through Android's apps, Android's pickers, a full edition and a Google Play one); the
  phone's own design in MDM's colours (in review: the Downloads page with its summary, chips
  and bottom bar, Settings, Add a link as a sheet, a download's page with the segment bar,
  Download video's choices as rows, touch-sized everywhere, light and dark as the phone is;
  the Browser page waits for the phone's browser); the phone's own browser (in review: tabs
  in a grid or a list, private tabs, find in page, desktop site, history, the page's downloads
  and videos handed to MDM, never YouTube in the Google Play edition, and an ad and tracker
  blocker on by default, adblock-rust over EasyList and EasyPrivacy, with a shield per site,
  [#2211](https://github.com/anefzaoui/misterdownloadmanager/issues/2211));
  its release
  build and signing (in review: the Google Play edition's app bundle and the full edition's
  APKs for each processor, signed, their version code from git, checked as the stores read
  them, and built unsigned in CI); faster Android builds (in review: a test build for a phone
  in minutes, one edition and processor with no whole-program optimisation, and the release
  built by GitHub's runners, each edition and processor in parallel, then signed by the
  maintainer); what the first closed test's start-check found (in review:
  the screen coming back after Android starts it again, Add link's sheet above the keyboard,
  MDM's folders made without asking, the downloads' progress kept in the app's storage, a
  privacy policy link in the app, an emulator run on Android 16 in CI); the video tool started
  once in the background after the app's start, so a first look-up doesn't pay its cold start
  (in review); then its releases. With
  privacy policy link in the app, an emulator run on Android 16 in CI); the phone's interface
  rebuilt as a native Android app's, in three steps (in review: its shared parts first, as
  Material 3 measures them: full-width rows a thumb can hit, top and bottom bars, sheets,
  dialogs, a snackbar with Undo, and loaders that show only for a real wait; edge to edge
  behind the system bars; text that follows Android's font size; a launch screen in the app's
  own colours until its first frame; then Settings as pages of rows with a searchable language
  list, then the Downloads screens); then its releases. With
  privacy policy link in the app, an emulator run on Android 16 in CI); a video chosen in
  Download video starting from its look-up instead of reading the page again, its stages
  (getting the video, merging, finishing) for the phone's rows to name, and the video tool's
  errors in plain words (in review); what the 0.6.0 preview's test pass found (in review:
  downloads going on when the app is swiped away from Recents, nothing downloading before Start
  download, and Download later's queue panel cancelled leaving a download running as it was);
  the phone's interface rebuilt as a native Android app's, in three steps (in review: its shared
  parts first, as Material 3 measures them: full-width rows a thumb can hit, top and bottom
  bars, sheets, dialogs, a snackbar with Undo, and loaders that show only for a real wait; edge
  to edge behind the system bars; text that follows Android's font size; a launch screen in the
  app's own colours until its first frame; then Settings as pages of rows with a searchable
  language list, choices as dialogs and menus as sheets, the colours following the theme; then
  the Downloads list with honest stages, failed rows with Retry, and a torrent's tabs); CI
  checking what a fresh install shows first (the phone's own language page) and running the
  release build itself in an emulator before it is signed (in review); then
  every window left on the phone rebuilt from those parts, none of the desktop's drawn there,
  with a check that fails the emulator's test if one is (in review: every setting as a phone
  page, About, the language list's flags; Download video with all its options and its
  qualities as a sheet, Add torrent, Batch, Link grabber, galleries, playlists and the
  helpers, a video site's sign-in through MDM's browser; a download's Properties and
  forms, deleting with Undo, the notifications, the rows, filters, selection and menus; the
  queues as cards, the first start, updates, crash reports, the browser's bottom bar and Back,
  the notification permission asked at the first download, the screen turning); then its
  releases. With
  it, Send to device from and to the phone
  ([#2141](https://github.com/anefzaoui/misterdownloadmanager/issues/2141))
- ✅ The release check flags missing language files, empty translations and blank plural forms.
- 🔄 Windows 7 SP1, 64-bit and 32-bit: a build of its own (Rust's Windows 7
  targets), OpenGL only, its own update files, and a check on every build that Windows 7 has each
  function the programs use; tried on Windows 7 SP1 virtual machines, 64-bit and 32-bit, and a
  Windows 7 copy on Windows 10 or 11 offers the regular one. Still to do: real Windows 7 PCs; the
  browser extension on Windows 7's last browsers (Chrome 109, Firefox ESR 115)
  ([Windows 7](docs/windows-7.md))
- 🔄 Help: a guide with pictures for letting the browser extension work on every site and in
  private windows (Firefox's **Access your data for all websites** and **Run in Private Windows**,
  Chrome's, Edge's and Brave's **Site access** and **Allow in Incognito**), and what to do with a
  browser installed as a Snap or a Flatpak on Linux; linked from the add-on's install steps,
  troubleshooting and the questions
  ([#3154](https://github.com/anefzaoui/misterdownloadmanager/issues/3154)): in review
- ✅ The website checker identifies a broken sitemap and still reports on the remaining files.
- 🔄 **MDM's ffmpeg from its own repository,
  [mdm-ffmpeg](https://github.com/anefzaoui/mdm-ffmpeg)**: built in GitHub Actions from FFmpeg's
  release source (its signature checked), LGPL, for Windows (64-bit and 32-bit for Windows 7 SP1
  and later with no update, ARM64), Linux and macOS, each build tested on its own system, with
  checksums, its sources and a build attestation; a weekly check opens a pull request for each new
  FFmpeg release. On Windows 7, ffmpeg's HTTPS asks for TLS 1.2
  ([#2733](https://github.com/anefzaoui/misterdownloadmanager/issues/2733))
- ✅ Website: **Guides** in the menu and on the home page, for the how-to guides; What's new in 0.6
  and the questions no longer call the Android APK still to come; questions and how-to lines for
  recording a live stream, the JavaScript runtime YouTube needs, your own yt-dlp config file, a
  torrent's files without a folder of their own and the command line's private downloads
  ([#3154](https://github.com/anefzaoui/misterdownloadmanager/issues/3154))
- ✅ The website check catches incorrect language links and preview images pointing to a different site.
- ✅ Website: one **Is it safe?** page (what is in MDM, checking a download, antivirus false
  alarms, Windows' and macOS's warnings); installing on a Mac, step by step with macOS's own
  messages; Mister Download Manager compared with JDownloader 2, AB Download Manager and Xtreme
  Download Manager ([#3154](https://github.com/anefzaoui/misterdownloadmanager/issues/3154))
- ✅ Help: installing on Linux by distribution (Ubuntu, Mint and Debian; Fedora and openSUSE; Arch;
  the AppImage), each with connecting the browser; which video sites work and why a video fails or
  lists a lower quality than the browser plays; downloading from Facebook and Instagram
  ([#3154](https://github.com/anefzaoui/misterdownloadmanager/issues/3154))
- ✅ Video pieces: a site rule's headers and User-Agent reach a video's pieces and playlist on the
  host the rule names, so a host that refuses the page's Referer takes the rule's (reported in
  [#3285](https://github.com/anefzaoui/misterdownloadmanager/issues/3285), from
  [#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))

### Bugs being looked into

- 🔍 Android: the built-in browser's page stays black on some Android 15 and 16 phones (one with a
  Mali graphics chip); the black screen while the browser starts and while a page is on its way is
  fixed, and whether that was all of it is to be checked on those phones
  ([#3266](https://github.com/anefzaoui/misterdownloadmanager/issues/3266),
  [#3532](https://github.com/anefzaoui/misterdownloadmanager/issues/3532))
- 🔍 Options: page icons that came out crumpled at 125 % and 150 % in 0.5.2, and tab names cut
  with "..." in long languages such as Russian
  ([#2250](https://github.com/anefzaoui/misterdownloadmanager/issues/2250))
- 🔍 The system's automatic proxy settings beyond Windows' setup script: Windows'
  "Automatically detect settings" (WPAD), and the automatic configuration scripts of Linux
  desktops and macOS, aren't read yet
  ([#1448](https://github.com/anefzaoui/misterdownloadmanager/issues/1448))
- 🔍 A look-up that waits 20 s on a video server the network doesn't answer
  ([#1053](https://github.com/anefzaoui/misterdownloadmanager/issues/1053))
- 🔍 The main window's own looks at the disk on a drive slow to answer: starting or resuming a
  download that was already under way, a rename or move when one finishes, and links added
  without Download File Info still wait for it (follows
  [#743](https://github.com/anefzaoui/misterdownloadmanager/issues/743))
- 🔍 A site's bot check refusing MDM's request (testfile.org, a Cloudflare challenge): the
  message now says so ([#376](https://github.com/anefzaoui/misterdownloadmanager/issues/376)), and
  Alt+click on the link leaves it to the browser, which passes the check
  ([#1494](https://github.com/anefzaoui/misterdownloadmanager/issues/1494)); a way to hand back a
  download that wasn't started from a link (a pasted address) is still to decide
- 🔍 The browser-like connection's handshake is Chrome 149's, the newest its library has
  released; Chrome 150 and later add signature algorithms and an extension to theirs, which come
  with the library's next release
  ([#1494](https://github.com/anefzaoui/misterdownloadmanager/issues/1494))
- 🔍 The window not answering for up to half a minute just after the computer wakes, while MDM
  waits in the notification area ([#574](https://github.com/anefzaoui/misterdownloadmanager/issues/574),
  [#613](https://github.com/anefzaoui/misterdownloadmanager/issues/613),
  [#304](https://github.com/anefzaoui/misterdownloadmanager/issues/304)): no longer reported as
  a freeze; what it waits on is to be seen in a test build's log

## Planned

### Downloads

- 📋 Mirrors found by themselves: Metalink files (`.meta4`, `.metalink`) and the mirrors and
  checksums a server announces (RFC 6249), each piece checked as it comes
  ([#2066](https://github.com/anefzaoui/misterdownloadmanager/issues/2066))

### Look and performance

- 📋 Vulkan the default on Linux and Metal on macOS, once real graphics cards have tried them (AMD,
  Intel and NVIDIA, X11 and Wayland, older cards without Vulkan)
  ([#206](https://github.com/anefzaoui/misterdownloadmanager/issues/206))
- 📋 Benchmarks against other download managers
  ([#71](https://github.com/anefzaoui/misterdownloadmanager/issues/71))
