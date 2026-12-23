---
name: What's new in 0.6
title: What's new in Mister Download Manager 0.6
description: Everything new in Mister Download Manager 0.6, grouped by what it does for you: downloads that don't die, videos in the quality you pick, torrents, Android, Send to, site rules and more.
since: 0.6
---

<!-- Source text for the "What's new in 0.6" page. The builder PR reads this file (see the note at the end). -->

Version 0.6 is in the source code now and not in the download yet. Each item below is marked
**Coming in 0.6**, and the mark drops by itself on release day. Items that are what MDM already
is are marked **Already in MDM**. Nothing here is a promise
for every site: sites change.


## Downloads that never die {#never-die}

A download that stops is not lost.

### Other addresses for one file {#f01}

Give a download extra places to get the same file and MDM pulls from all of them at once, dropping any that turn out different or keep failing. You give the addresses yourself.

*Coming in 0.6* · Windows, macOS, Linux, command line · [Mirrors](/features/mirrors.html)

### Dead links, brought back {#f02}

When a link stops working (it expired), one click opens a small window that waits while you start the download again on the page, and MDM carries on from where it stopped.

*Coming in 0.6* · Windows, macOS, Linux, browser add-on · [Browser extension](/features/browser-extension.html)

### Links that work only once {#f03}

Links that vanish after one use, and downloads a site makes when you send a form, now come down instead of failing.

*Coming in 0.6* · Windows, macOS, Linux, browser add-on · [Acceleration and resume](/features/acceleration.html)

### Sites that turn programs away {#f04}

When a site's check turns MDM away, MDM asks again the way your browser does, with your browser's cookies for that site only, and downloads on.

*Coming in 0.6* · Windows, macOS, Linux · [Acceleration and resume](/features/acceleration.html)

### Stop and keep a never-ending download {#f05}

An internet radio or a camera feed that never says its size can now be stopped and kept as a finished file, instead of lost.

*Coming in 0.6* · Windows, macOS, Linux · [Live streams and parts of videos](/features/live-and-parts.html)

### Broken archives caught early {#f07}

Every ZIP, 7z and RAR is tested before its download counts as done, so a damaged file shows up now, not when you open it.

*Coming in 0.6* · Windows, macOS, Linux · [Archives](/features/archives.html)

### Move a paused download {#f52}

Move or rename a download that has not finished; it resumes in the new folder from where it stopped.

*Coming in 0.6* · Windows, macOS, Linux · [Acceleration and resume](/features/acceleration.html)

### Tries again by itself {#f101}

A download that fails because of the network or a busy server starts again, as many times as you choose. A server that is down is waited out for up to ten minutes.

*Coming in 0.6* · Windows, macOS, Linux · [Connections and speed](/help/connections-and-speed.html)

### Take an unfinished download to another computer {#f102}

Save a stopped download's data so far in one file, import it on another computer, and it goes on from the same percentage.

*Coming in 0.6* · Windows, macOS, Linux · [The download list (help)](/help/download-list.html)

### Why MDM can't connect, and the fix {#f103}

When your browser connects and MDM can't, MDM finds what is in the way (an antivirus, a firewall rule, a proxy, DNS or a VPN) and shows the steps for that very program.

*Coming in 0.6* · Windows, macOS, Linux · [Connection check](/features/connection-check.html)

## Any video, the quality you pick {#video}

Pick the quality, the sound and the part you want.

### Record a live stream and stop when you like {#f06}

A live stream is recorded as it plays, and Stop and save turns what was recorded into an MP4 you can keep.

*Coming in 0.6* · Windows, macOS, Linux · [Live streams and parts of videos](/features/live-and-parts.html)

### Quality list with codec and HDR {#f16}

The Download video window lists every quality with its file type, codec, frame rate and HDR, so you pick the one your player can open.

*Coming in 0.6* · Windows, macOS, Linux, browser add-on · [Video downloads](/features/video.html)

### One pick that plays everywhere {#f17}

A single choice, Most compatible (H.264 + AAC), gives an MP4 that editors, older TVs and phones open as it is.

*Coming in 0.6* · Windows, macOS, Linux, browser add-on · [Video downloads](/features/video.html)

### Choose the video's sound language {#f18}

A video with several sound languages lets you pick the one you want, and the qualities shown go with that language. Mostly a YouTube feature.

*Coming in 0.6* · Windows, macOS, Linux · [Video downloads](/features/video.html)

### The thumbnail as an album cover {#f19}

When you save a video's sound alone, its picture becomes the cover that music players show.

*Coming in 0.6* · Windows, macOS, Linux · [Video downloads](/features/video.html)

### Only a part of a video {#f20}

Type where it starts and ends and download just that part of a video or a song, quick or exact.

*Coming in 0.6* · Windows, macOS, Linux, Android · [Live streams and parts of videos](/features/live-and-parts.html)

### Chapters kept or split {#f21}

A video's chapters go into the file so players list them, or the video is also saved as one file per chapter.

*Coming in 0.6* · Windows, macOS, Linux, command line · [Live streams and parts of videos](/features/live-and-parts.html)

### Subtitles from the page's player {#f22}

Subtitles a web player loads are offered as choices and can be embedded in the file or saved beside it.

*Coming in 0.6* · browser add-on · [Video downloads](/features/video.html)

### Pick a quality on the page {#f23}

Click the button over a video, see its qualities with their sizes in a menu, pick one and it downloads, with the main window left alone.

*Coming in 0.6* · browser add-on · [The video button](/features/video-button.html)

### The button works before you press play {#f25}

On many sites the qualities show and Download video works without starting the video first.

*Coming in 0.6* · browser add-on · [The video button](/features/video-button.html)

### Video tools that keep themselves current {#f27}

yt-dlp, gallery-dl and ffmpeg update themselves in the background, so a page that stopped working is often fixed without you doing anything.

*Coming in 0.6* · Windows, macOS, Linux · [Video downloads](/features/video.html)

### Tools you already have are found {#f28}

If yt-dlp, ffmpeg or gallery-dl are already installed on your PC, MDM uses them; Helpers can switch to MDM's own copy.

*Coming in 0.6* · Windows, macOS, Linux · [Video downloads](/features/video.html)

### Your own yt-dlp settings {#f29}

Tick one box and yt-dlp's own config file applies to MDM's video downloads too.

*Coming in 0.6* · Windows, macOS, Linux · [Video downloads](/features/video.html)

### YouTube look-ups use Node.js {#f30}

MDM installs Node.js, or uses yours, so YouTube look-ups are quick and list every quality.

*Coming in 0.6* · Windows, macOS, Linux · [Video downloads](/features/video.html)

### More sites work {#f32}

Videos from LuluStream, MediaFire links, WeTransfer transfers, TikTok, Instagram sizes, video links that end in .php and members-only videos now download. Sites change; no site is a promise.

*Coming in 0.6* · Windows, macOS, Linux · [Video downloads](/features/video.html)

### Video errors in plain words {#f33}

When a page cannot be read, MDM says why in words, not in a tool's message.

*Coming in 0.6* · Windows, macOS, Linux · [Video downloads](/features/video.html)

### Subtitles alone, MKV and named playlists {#f104}

Download only a video's subtitles, keep a video as MKV with every track as it comes, and name a playlist's files from a template such as 01 - Title.

*Coming in 0.6* · Windows, macOS, Linux · [Video downloads](/features/video.html)

### Videos that need you signed in {#f105}

MDM uses your browser's cookies for that site, or a cookies.txt you exported. They never leave your computer.

*Coming in 0.6* · Windows, macOS, Linux · [Video downloads](/features/video.html)

## Torrents, without a second program {#torrents}

Add a torrent, tick the files, keep it all in your list.

### Torrents never overwrite your files {#f08}

Before a torrent starts, MDM makes its files itself, and deleting a torrent removes only what MDM made.

*Coming in 0.6* · Windows, macOS, Linux · [Torrents](/features/torrents.html)

### Torrents that behave {#f09}

Torrents resume fast after Wi-Fi or sleep, unlock their files when paused, skip files you did not tick and read more magnet links.

*Coming in 0.6* · Windows, macOS, Linux · [Torrents](/features/torrents.html)

### Magnet links clicked in a page {#f10}

A magnet link you click in a web page reaches MDM and opens Add torrent.

*Coming in 0.6* · browser add-on · [Browser extension](/features/browser-extension.html)

### Pick, rename and place torrent files {#f11}

Before a torrent starts you choose its files, rename it, and can save it straight into a folder without an extra folder around it.

*Coming in 0.6* · Windows, macOS, Linux · [Torrents](/features/torrents.html)

### More peers for old torrents {#f12}

Old torrents whose own trackers went quiet find people again: add your own trackers or a public tracker list. Off by default.

*Coming in 0.6* · Windows, macOS, Linux · [Torrents](/features/torrents.html)

### Watch it while it downloads {#f13}

Open a video or song in your player while MDM is still downloading it, from the start, in order, with no waiting for the end. Videos and songs only.

*Coming in 0.6* · Windows, macOS, Linux · [Preview while downloading](/features/preview-while-downloading.html)

### Torrent upload speed column {#f14}

A column that shows how fast a torrent is sending to others.

*Coming in 0.6* · Windows, macOS, Linux · [Torrents](/features/torrents.html)

### Save .torrent links as plain files {#f15}

Optionally keep a link to a .torrent as an ordinary download instead of opening Add torrent. Off by default.

*Coming in 0.6* · Windows, macOS, Linux · [Torrents](/features/torrents.html)

### Priorities, search and several files at once {#f106}

Give each file or folder a priority, rename files inside a torrent while it runs, pick several files with Space, and find files by name, pattern or regular expression.

*Coming in 0.6* · Windows, macOS, Linux · [Torrents](/features/torrents.html)

### Encrypted connections and web seeds {#f107}

Torrents can use encrypted connections to peers and web seeds, and stop once enough other seeds share.

*Coming in 0.6* · Windows, macOS, Linux · [Torrents](/features/torrents.html)

### A watched folder, and peers and trackers by hand {#f108}

A folder MDM watches for .torrent files. Add or ban a peer by its address, and add, edit or remove a torrent's trackers.

*Coming in 0.6* · Windows, macOS, Linux · [Torrents](/features/torrents.html)

### Share limits for each torrent {#f109}

Each torrent can have its own share ratio, time shared and time without sending, and you choose what happens when one is reached.

*Coming in 0.6* · Windows, macOS, Linux · [Torrents](/features/torrents.html)

## Your phone, too {#phone}

The Android app, Send to, and the remote.

### An Android app {#f34}

MDM on your phone: downloads that keep going in the background, video, torrents, queues and a browser, laid out for a finger. Android 8.0 or later.

*Coming in 0.6* · Android · [Android](/android.html)

### Play edition and APK edition {#f35}

Two editions: the APK from GitHub, out now, downloads from YouTube too and keeps its own helpers current; the Google Play edition, which does not download from YouTube, comes later.

*Coming in 0.6* · Android · [Android](/android.html)

### A browser with ads blocked {#f36}

MDM's own browser on Android blocks ads and trackers, hands downloads to MDM with the right name and sign-in, and shows Video found on pages that play a video.

*Coming in 0.6* · Android · [Android](/android.html)

### Sign in once for videos that need it {#f37}

On the phone, Sign in with MDM's browser, then Signed in, try again looks the video up with that site's cookies, kept only in the app.

*Coming in 0.6* · Android · [Android](/android.html)

### Delete with undo, notifications that say what happened {#f38}

Deleting offers Undo, failed downloads notify with Retry, and a finished one rings like any Android notification.

*Coming in 0.6* · Android · [Android](/android.html)

### TalkBack and plain-language screens {#f39}

The phone app is read aloud by TalkBack and its text follows the system font size.

*Coming in 0.6* · Android · [Accessibility](/features/accessibility.html)

### Send a download to your phone or another PC {#f40}

Right-click a download, choose Send to, and it downloads on the other device instead, or hands over the finished file. Devices on the same network only.

*Coming in 0.6* · Windows, macOS, Linux, Android · [Send to](/features/send-to.html)

### Control MDM from your phone's browser {#f41}

Paste a link on your phone's browser and the computer downloads it; nothing is installed on the phone.

*Already in MDM* · Windows, macOS, Linux · [Remote control](/features/remote.html)

### The Android app on the website {#f42}

The website shows the app screen by screen with its two editions.

*Coming in 0.6* · Android · [Android](/android.html)

### Sign in from a phone row {#f96}

On a phone a file that needs a user name offers Sign in on its row.

*Coming in 0.6* · Android · [Android](/android.html)

### A Home page {#f120}

The dashboard: the speed of everything running with Pause all, counts that open the downloads they count, the free space, the connection and when the next scheduled queue starts.

*Coming in 0.6* · Android · [Android](/android.html)

## Fast, and kind to your connection {#fast-polite}

Many connections, a speed limit that shows, pop-ups that wait.

### Videos downloaded the fast way {#f26}

A video's picture and sound come down through MDM's own downloader, many connections at once, under your speed limit; sites that send videos in pieces too. Speed depends on the site and your line.

*Coming in 0.6* · Windows, macOS, Linux · [Video downloads](/features/video.html)

### Smaller, faster video helpers {#f31}

MDM's own ffmpeg is about a tenth of the size and videos are looked up faster.

*Coming in 0.6* · Windows, Android · [Video downloads](/features/video.html)

### Many connections, kindly {#f43}

MDM asks a server only for what it needs, the end of a download no longer waits on a quiet connection, and a server that allows one connection keeps it.

*Coming in 0.6* · Windows, macOS, Linux · [Acceleration and resume](/features/acceleration.html)

### The speed limit shows its effect {#f44}

A held-back download says by how much, and the status bar and the tray say a limit is on.

*Coming in 0.6* · Windows, macOS, Linux · [Speed limiter](/features/speed-limiter.html)

### Pop-ups wait while you play {#f45}

While a full-screen game, video, presentation or the locked screen is on, MDM's windows wait and show when you are back. Full-screen detection differs from one system to the next.

*Coming in 0.6* · Windows, macOS, Linux · [Notification area](/features/tray.html)

### One summary, not twenty pop-ups {#f46}

Downloads added together end with one Downloads complete window, and Snooze silences it for a while.

*Coming in 0.6* · Windows, macOS, Linux · [Notification area](/features/tray.html)

### See and pause from the tray {#f47}

A click on the tray icon shows every running download with speed and time left, and Pause or Cancel on each.

*Coming in 0.6* · Windows, macOS, Linux · [Notification area](/features/tray.html)

### Progress on the dock {#f48}

Progress of all downloads shows on the icon in Linux docks that can draw it and in the macOS Dock. On macOS, and where the Linux dock can show it.

*Coming in 0.6* · Linux, macOS · [Windows, Mac and Linux](/features/systems.html)

### Quiet progress windows {#f49}

Progress windows can open minimized or not at all, and Windows' animation setting is followed.

*Coming in 0.6* · Windows, macOS, Linux · [Notification area](/features/tray.html)

### Light on the PC {#f50}

An idle MDM no longer redraws twice a second, uses less processor and memory in fast downloads, and does not freeze on slow disks.

*Coming in 0.6* · Windows, macOS, Linux · [Download manager news](/news.html)

### Drag to reorder a queue {#f51}

In the Scheduler, drag files to a new place in the running order and Apply.

*Coming in 0.6* · Windows, macOS, Linux · [Scheduler and queues](/features/scheduler.html)

### Mini mode {#f110}

A small window of the running downloads that stays on top while the main window waits in the notification area.

*Coming in 0.6* · Windows, macOS, Linux · [Download manager news](/news.html)

### Windows that stack in a corner {#f111}

When several downloads start together, their progress windows line up in a corner of the screen instead of piling up over each other. After 0.6.1 they open over each other, a step apart, and the corner is a choice in Options.

*Coming in 0.6* · Windows, macOS, Linux · [Download manager news](/news.html)

### Change a running download's connections {#f112}

Raise or lower a running download's number of connections without stopping it.

*Coming in 0.6* · Windows, macOS, Linux · [Connections and speed](/help/connections-and-speed.html)

## Works the way you do {#works-your-way}

Folders, Drive and GitHub, site rules, archives, browsers, your own list.

### A button that stays out of the way {#f24}

The video button sits beside the video, can be smaller or moved, hides in full screen and can be switched off for chosen sites.

*Coming in 0.6* · browser add-on · [The video button](/features/video-button.html)

### Folders as downloads {#f53}

Give MDM an FTP folder or an Index of page and it lists every file in it, in a package that keeps the folder tree.

*Coming in 0.6* · Windows, macOS, Linux · [Folders, Drive, GitHub and ZIPs](/features/pick-files.html)

### Google Drive, Hugging Face, GitHub {#f54}

Paste a shared Drive folder, a Hugging Face model or a GitHub release and pick the files you want from one list.

*Coming in 0.6* · Windows, macOS, Linux · [Folders, Drive, GitHub and ZIPs](/features/pick-files.html)

### Only some files from inside a ZIP {#f55}

For a ZIP on a web server, tick just the files you need and MDM fetches only those, not the whole archive.

*Coming in 0.6* · Windows, macOS, Linux · [Folders, Drive, GitHub and ZIPs](/features/pick-files.html)

### Site rules {#f56}

Say once, per site, what to do: its own proxy or none, its User-Agent, headers, number of connections, and whether to connect like a browser.

*Coming in 0.6* · Windows, macOS, Linux, Android · [Site rules](/features/site-rules.html)

### A site's own certificate, allowed by you {#f57}

For a NAS or router with a self-made certificate, MDM asks Continue once or Always for this site, showing the certificate's fingerprint.

*Coming in 0.6* · Windows, macOS, Linux, Android · [Site rules](/features/site-rules.html)

### SOCKS5 and SOCKS4 {#f58}

Choose HTTP, HTTPS, SOCKS5 or SOCKS4 proxies, used for every kind of download including video, galleries and torrents.

*Coming in 0.6* · Windows, macOS, Linux · [DNS and proxies](/features/dns-proxies.html)

### Archive passwords {#f59}

Keep the passwords you use again and again; MDM tries them on an encrypted archive before asking.

*Coming in 0.6* · Windows, macOS, Linux, Android · [Archives](/features/archives.html)

### Extract in place {#f60}

With HatchZip, a big archive on a nearly full disk is extracted while it is removed, so you need room for the files only. Other 7-Zip builds (PeaZip, NanaZip, your own) are found too. Needs the separate HatchZip program. Off by default.

*Coming in 0.6* · Windows, macOS, Linux · [Archives](/features/archives.html)

### Click'n'Load {#f61}

A link site's Click'n'Load button sends its links, with their archive password, to Link grabber. Off by default.

*Coming in 0.6* · Windows, macOS, Linux · [Link grabber](/features/link-grabber.html)

### Links from the clipboard, any shape {#f62}

Copy a forum post or a list and MDM finds every link and opens them in Link grabber, ticked and sorted.

*Coming in 0.6* · Windows, macOS, Linux · [Batch downloads](/features/batch.html)

### Download all images on a page {#f63}

The add-on's Find images lists a page's pictures at their largest size, filtered by size, and downloads them.

*Coming in 0.6* · browser add-on · [Image galleries](/features/galleries.html)

### One folder for every download {#f64}

Optionally send everything to one folder; categories stay for sorting.

*Coming in 0.6* · Windows, macOS, Linux · [Categories](/features/categories.html)

### Categories by site {#f65}

A category can be limited to a site so the same MP4 goes to a different folder depending on where it came from; more file types are sorted for you.

*Coming in 0.6* · Windows, macOS, Linux · [Categories](/features/categories.html)

### Several File Info windows at once {#f66}

Each link opens its own window, so you can compare and start them side by side, with the free space shown.

*Coming in 0.6* · Windows, macOS, Linux · [The download list (help)](/help/download-list.html)

### A preview pane for the list {#f67}

Show the selected download's picture and details beside the list, as Explorer and Finder do.

*Coming in 0.6* · Windows, macOS, Linux · [The download list (help)](/help/download-list.html)

### A list with your columns {#f68}

Choose and order columns (including Save To and Download duration) in a Columns window that works with a keyboard and screen readers.

*Coming in 0.6* · Windows, macOS, Linux · [The download list (help)](/help/download-list.html)

### Your own font and size {#f69}

Draw all of MDM's text in a font file of your own at a size from 75 to 150 percent, apart from zooming windows.

*Coming in 0.6* · Windows, macOS, Linux · [Accessibility](/features/accessibility.html)

### Drag finished files out {#f70}

Drag finished downloads from the list to a folder, a player or a chat. Windows only.

*Coming in 0.6* · Windows · [The download list (help)](/help/download-list.html)

### A shortcut to show or hide MDM {#f71}

Press a key combination to bring MDM to the front or hide it. Windows and macOS only.

*Coming in 0.6* · Windows, macOS · [Notification area](/features/tray.html)

### Rename after it finishes {#f72}

Type the new name while a download runs and it is applied when it completes.

*Coming in 0.6* · Windows, macOS, Linux · [The download list (help)](/help/download-list.html)

### Clearer icons and logos {#f73}

Status icons, category icons and browsers' own logos in the lists, in every look, and error marks that do not rely on colour alone.

*Coming in 0.6* · Windows, macOS, Linux · [Accessibility](/features/accessibility.html)

### The add-on's recent downloads {#f74}

The add-on's popup lists MDM's newest downloads with progress and a search, and remembers paired servers.

*Coming in 0.6* · browser add-on · [Browser extension](/features/browser-extension.html)

### More browsers {#f75}

Cra, Dia and Helium are recognised with their own logo and set-up. On macOS too.

*Coming in 0.6* · macOS, Windows, Linux · [Browser extension](/features/browser-extension.html)

### aria2 RPC {#f76}

Programs made for aria2 (AriaNg, add-ons, NAS dashboards, scripts) send their downloads to MDM unchanged.

*Coming in 0.6* · Windows, macOS, Linux, server · [aria2 RPC](/features/aria2-rpc.html)

### Debrid: Mega-Debrid and TorBox {#f77}

Sign in to Mega-Debrid or TorBox and their unlocked file-host links, torrents and magnets download through your account. Experimental: built from the services' public documentation. Mega-Debrid does not take torrents yet.

*Coming in 0.6* · Windows, macOS, Linux · [Debrid accounts](/features/debrid.html)

### Import lists with their names {#f78}

An IDM export list is read with its file names and categories.

*Coming in 0.6* · Windows, macOS, Linux · [Moving from IDM](/features/import-idm.html)

### Commands for scripts and assistants {#f79}

The command line gains add, start-queue, stop-queue and more resume options; the assistant (MCP) tools can pick a queue and a category.

*Coming in 0.6* · command line, server · [Command line](/features/command-line.html)

### Server settings for categories {#f80}

A headless or Docker MDM can be given custom categories through a setting.

*Coming in 0.6* · server · [Server mode](/features/server.html)

### The menu bar on the Mac {#f81}

With launch at login MDM waits in the Mac's menu bar; a right-click lists downloads with their percentage. On macOS, not yet tried on a real Mac.

*Coming in 0.6* · macOS · [Windows, Mac and Linux](/features/systems.html)

### Runs on more computers {#f82}

Files for Windows on ARM, 32-bit Windows 10 and Linux on ARM, and MDM starts on the very first Windows 10 and on older graphics cards. Files for these computers; still new.

*Coming in 0.6* · Windows, Linux · [Windows, Mac and Linux](/features/systems.html)

### Works without a graphics card {#f83}

On a server or virtual machine MDM offers a lighter software renderer instead of a busy processor.

*Coming in 0.6* · Windows · [Windows, Mac and Linux](/features/systems.html)

### The setup checks MDM can run {#f84}

The Windows setup tests MDM and, if a Microsoft component is missing, says so in plain words and offers Microsoft's own installer.

*Coming in 0.6* · Windows · [Windows, Mac and Linux](/features/systems.html)

### A first start in one window {#f85}

Language, video helpers and the browser add-on are steps of one Welcome window.

*Coming in 0.6* · Windows, macOS, Linux · [Windows, Mac and Linux](/features/systems.html)

### Luna looks more like Windows XP {#f98}

The Luna look is closer to XP's bright title bar, buttons and progress blocks.

*Coming in 0.6* · Windows, macOS, Linux · [Themes](/themes.html)

### Statistics {#f113}

How much, how fast, from which sites and how reliably MDM downloaded, today, this month or all time. It stays on your computer.

*Coming in 0.6* · Windows, macOS, Linux · [The download list (help)](/help/download-list.html)

### Back up your download list {#f114}

Save every download, queue, category and setting in one file and bring them back on another computer, never twice.

*Coming in 0.6* · Windows, macOS, Linux · [Download list backup](/features/list-backup.html)

### Take your settings along {#f115}

Export your settings to a file or copy them as text, import them on another computer or phone, and tick what comes in. Passwords never leave the computer.

*Coming in 0.6* · Windows, macOS, Linux, Android · [Settings transfer](/features/settings-transfer.html)

### The Recycle Bin, or delete for good {#f116}

A finished file deleted with its download goes to the Recycle Bin (the Trash on macOS and Linux), so you can restore it. Or delete it for good, without the bin.

*Coming in 0.6* · Windows, macOS, Linux · [The download list (help)](/help/download-list.html)

### A Scheduler you can resize, and exit when done {#f117}

The Scheduler window resizes and selects files with a box. MDM can exit when all downloads finish, after a countdown you can cancel.

*Coming in 0.6* · Windows, macOS, Linux · [Scheduler and queues](/features/scheduler.html)

### Speeds in bits per second {#f118}

Kbit/s, Mbit/s and Gbit/s instead of KB/sec and MB/sec, everywhere a speed shows, if you like.

*Coming in 0.6* · Windows, macOS, Linux · [Options (help)](/help/options.html)

## Free, open, no catch {#free-open}

No ads, no account, no trial. Open source, in 87 languages.

### 87 languages {#f86}

MDM speaks 87 languages, with Sinhala new and Russian, Chinese and Bangla read over by native speakers. Sinhala is machine translated for now.

*Coming in 0.6* · Windows, macOS, Linux, Android · [Languages](/features/languages.html)

### Free, no catch {#f87}

No ads, no account, no trial, no sign-up.

*Already in MDM* · Windows, macOS, Linux, Android · [Questions and answers](/faq/#is-it-free)

### Open source (GPL-3.0) {#f88}

The code is public, and downloads can be checked against the release's signed checksums.

*Already in MDM* · Windows, macOS, Linux, Android · [Licence](/license.html)

### Measured, not claimed {#f89}

A public, repeatable benchmark against IDM 6.42 for seven scenarios.

*Already in MDM* · Windows · [Benchmark](/benchmark.html)

### Contributors are credited {#f90}

About links to a page thanking everyone who sent a pull request, reported a problem or joined a conversation.

*Coming in 0.6* · Windows, macOS, Linux · [Download manager news](/news.html)

### A privacy policy link in the app {#f91}

Help > About and the phone's Settings link to the website's policy in your language.

*Coming in 0.6* · Windows, macOS, Linux, Android · [Privacy policy](/privacy.html)

### Help for the common stops {#f95}

The FAQ and Troubleshooting explain a helper install that times out, and why an antivirus can flag a new unsigned program.

*Coming in 0.6* · other · [Questions and answers](/faq/)

### Crash reports, sent for you if you want {#f122}

MDM can send a crash report by itself, only if you choose that.

*Coming in 0.6* · Windows, macOS, Linux · [Crash reports](/features/crash-reports.html)

## Site and developer items {#other}

Small things about the website and builds, listed for completeness.

### Pre-release builds name themselves {#f92}

Builds made between releases say 0.6.0-pre.1, not the last release's number.

*Coming in 0.6* · Windows, macOS, Linux, Android · [Download manager news](/news.html)

### The site for AI tools {#f93}

Every site page has a Markdown version and llms.txt names them, for assistants that read the site.

*Coming in 0.6* · other · [AI assistants](/features/ai-assistants.html)

### Live counters and ratings {#f94}

The site shows live download counts and the stores' and its own star ratings.

*Coming in 0.6* · other · [Home](/)

### The film on the site {#f97}

The home page and README show MDM's one-minute film.

*Coming in 0.6* · other

<!--
Note for the builder PR:
- Each "### title {#fNN}" block is one item (id = INVENTORY.tsv). The line under it is the plain promise; the
  italic line is the tag, the platforms and the link.
- "Coming in 0.6" is the site's usual coming mark (tag dropped when UPCOMING is out); "Already in MDM" never gets one.
- Group order is the home blocks' order; the last group holds site and developer items.
-->
