# Mister Download Manager — documentation

Mister Download Manager (MDM) is a free download manager for Windows, Linux, macOS and Android. It is laid out the way Internet Download Manager users expect: a toolbar, categories on the left, one list of downloads and a browser extension that hands downloads to it.

These pages explain each part of the program. The tutorials walk through the things people do most, one task each.

![The main window](images/main-light.webp)

## Start here

- **[Getting started](getting-started.md)** — install MDM (setup, portable or zip on Windows; the packages on Linux; the .dmg on a Mac), choose a language and find your way around the main window.
- **[Your first download](guide-first-download.md)** — a two-minute walk-through from copied link to opened file.
- **[Install on a Mac](guide-install-mac.md)** — the .dmg, macOS's Open Anyway, and the welcome window.
- **[Install on Linux](linux.md)** — which file for your distribution: [Ubuntu, Mint and Debian](linux-ubuntu-debian.md), [Fedora and openSUSE](linux-fedora-opensuse.md), [Arch](linux-arch.md), [the AppImage](linux-appimage.md).

## Downloading

- **[Adding downloads](adding-downloads.md)** — Add URL, the clipboard, the drop target, batch downloads and lists of links, and Start Download versus Download Later.
- **[Link grabber and archives](link-grabber.md)** — many links at once, in packages; zip, 7z and rar archives extracted when they are downloaded.
- **[Browser integration](browser-integration.md)** — the extension for Firefox (from addons.mozilla.org), Chrome, Edge, Brave, Opera, Vivaldi and Helium (from the Chrome Web Store), which downloads it takes, and what happens when MDM isn't running.
- **[MDM on Android](android.md)** — the app for phones and tablets, its files, and what is in it; its [web browser](android-browser.md) blocks ads.
- **[Run MDM on a server](server.md)** — MDM without a window on a home server or NAS (Docker, Unraid), downloading into its folders; send it downloads from your phone or browser.
- **[Control MDM from your phone](remote-control.md)** — add links, magnets and torrents from a phone or another computer at home, and watch and control the list.

## Organising

- **[The download list](download-list.md)** — columns, filters, the categories tree, selecting many downloads, finding one, and deleting downloads with or without their files.
- **[Queues and the Scheduler](queues-and-scheduler.md)** — run downloads a few at a time, start and stop them by the clock, and turn the computer off when they are done.

## Speed and connections

- **[Connections and speed](connections-and-speed.md)** — the progress window, how MDM splits a file over several connections, resuming, and the Speed Limiter.

## Video and torrents

- **[Video downloads](video.md)** — download a video from its page (YouTube, Vimeo and many more) with yt-dlp.
- **[Image galleries](galleries.md)** — download a gallery's pictures (Wikimedia Commons, Flickr, DeviantArt and many more) with gallery-dl.
- **[Torrents](torrents.md)** — magnet links and .torrent files, choosing files, and sharing.
- **[Torrent settings](torrent-settings.md)** — every setting for torrents and magnet links, one by one: sharing, magnet links, peers, trackers, a watched folder.
- **[Torrents and your security](torrent-security.md)** — what others can see, the network switches, blocklists, proxies.
- **[Debrid service accounts](debrid.md)** — Real-Debrid, AllDebrid, Premiumize, TorBox and Mega-Debrid: file-host links through your own account.

## Settings

- **[Options](options.md)** — every page of the Options window, and moving your settings to another computer.
- **[Options: General](options-general.md)** — how MDM starts and closes, the clipboard, the browsers, the tray icon and the show-or-hide shortcut.
- **[Options: File types](options-file-types.md)** — which downloads the browser hands to MDM, by type, site, address and size.
- **[Options: Save to](options-save-to.md)** — categories, their folders, one folder for everything, and the mark of the web.
- **[Options: Downloads](options-downloads.md)** — the progress and Download complete windows, queues, duplicates and the User-Agent.
- **[Options: Connection](options-connection.md)** — connections per download, site rules, retries, Download limits and the DNS.
- **[Options: Proxy / Socks](options-proxy.md)** — HTTP and SOCKS proxies, the browser's VPN, and the network adapter kill switch.
- **[Options: Sites Logins](options-sites-logins.md)** — passwords for sites, cookies for video sites, yt-dlp's config and trusted certificates.
- **[Options: Accounts](options-accounts.md)** — Real-Debrid, AllDebrid, Premiumize, TorBox and Mega-Debrid accounts.
- **[Options: Sounds](options-sounds.md)** — a sound when a download finishes or fails.
- **[Options: Regional](options-regional.md)** — date and time formats, speeds in Mbit/s, and a dubbed video's language.
- **[Options: Archives](options-archives.md)** — testing and extracting archives, 7-Zip, passwords and Link grabber.
- **[Options: Remote](options-remote.md)** — control MDM from your phone, send downloads to another MDM, aria2 RPC.
- **[Themes](themes.md)** — the built-in looks (Classic, Native, High contrast, Metro, Adwaita, Breeze, Luna, Aero, Aqua, Emerald), and how to make your own in a text file.
- **[Languages](languages.md)** — the 87 interface languages, numbers and dates, right-to-left layouts, and how to help translate.
- **[Portable mode](portable.md)** — run MDM from a folder or a USB stick without installing it.
- **[Windows 7](windows-7.md)** — the build for Windows 7 SP1: its files, what it needs and what differs there.
- **[Keyboard shortcuts](keyboard-shortcuts.md)** — every key the main window answers, and screen readers.
- **[Command line and automation](command-line.md)** — IDM's command-line switches, the `misterdownloadmanager-cli` tool, and the automation API other programs can use.
- **[Use MDM as an aria2 RPC server](aria2-rpc.md)** — AriaNg, browser add-ons made for aria2, NAS tools and scripts send their downloads to MDM over aria2's JSON-RPC.
- **[AI assistants (MCP)](ai-assistants.md)** — let Claude, Cursor, VS Code or another MCP assistant list, add, pause and remove your downloads.

## Tutorials

- **[Download a file](guide-first-download.md)** — copy a link, add it, open the file.
- **[Catch downloads from your browser](guide-catch-browser-downloads.md)** — set up the extension so clicked downloads go to MDM.
- **[Download overnight](guide-download-overnight.md)** — queue files and let the Scheduler start them at night.
- **[Resume a broken download](guide-resume-broken-download.md)** — continue after a cut connection, a crash or an expired link.
- **[Keep some speed for everything else](guide-keep-speed-for-everything-else.md)** — cap MDM so browsing and calls stay smooth.
- **[Download a video from a page](guide-video-from-page.md)** — pick a quality and save a video.
- **[Carry MDM on a USB stick](guide-usb-stick.md)** — the portable copy, with downloads saved to the stick.
- **[Find a download in a long list](guide-find-in-long-list.md)** — Find, Find Next and column filters.

## How-to guides

- **[All how-to guides, by task](how-to.md)** — the questions people ask, each answered step by step with a picture:
  - [Stop catching a site's downloads](guide-stop-catching-downloads.md) — a site, a file type, a browser or one click left to the browser.
  - [Stop catching magnet links](guide-stop-magnet-links.md) — leave magnet links and `.torrent` files to another program.
  - [Hide the Download video button](guide-hide-video-button.md) — everywhere, on one site, or smaller.
  - [Start downloads without windows](guide-skip-download-windows.md) — no Download File Info, progress or Download complete window; why one starts before Start Download.
  - [Stop seeding torrents](guide-stop-seeding.md) — stop sharing after a torrent finishes, or limit it.
  - [Download some files of a torrent](guide-torrent-some-files.md) — untick what you don't want.
  - [Torrents and Windows Firewall](guide-torrent-firewall.md) — why MDM asks, and what each answer does.
  - [A YouTube video won't download](guide-youtube-video-fails.md) — update yt-dlp, add Node.js, pass your sign-in on.
  - [Videos that need a sign-in](guide-video-signed-in.md) — your browser's cookies, or a cookie file.
  - [Video quality, MKV or only the sound](guide-video-quality-format.md) — 1080p, 4K, MP3, MKV.
  - [A video's subtitles](guide-video-subtitles.md) — with the video, inside it, or alone.
  - [More connections, faster downloads](guide-more-connections.md) — for every download, one running download or one server.
  - [A proxy or your VPN](guide-use-proxy.md) — HTTP, SOCKS5, Tor, and the VPN's adapter as a kill switch.
  - [Shut down when downloads finish](guide-shut-down-when-done.md) — turn the computer off, or close MDM, when done.
  - [One download at a time](guide-one-download-at-a-time.md) — a queue that runs one file after the other.
  - [Change the download folder](guide-change-download-folder.md) — each category's folder, one folder for all, your own categories.
  - [Every category inside one folder](guide-change-download-folder.md#one-parent-folder) — set General's folder; the categories' folders follow it.
  - [Rename or move a download](guide-rename-or-move-download.md) — before it starts, after it finishes, or stopped part-way.
  - [Download many links at once](guide-download-many-links.md) — copied links, a text file, a whole page, numbered files.
  - [Duplicate downloads](guide-duplicate-downloads.md) — what MDM does with a link it already has.
  - [Delete a download and its file](guide-delete-download-and-file.md) — with the file, or only from the list.
  - [Stop MDM starting with Windows](guide-start-with-windows.md) — or start it with Windows.
  - [Close MDM with X](guide-close-or-keep-running.md) — quit, keep running in the tray, or minimize to the taskbar.
  - [MDM doesn't catch downloads](guide-mdm-not-catching-downloads.md) — what to check, in order.
  - [The extension on every site and in private windows](guide-browser-extension-permissions.md) — Firefox's permissions, Chrome's site access, Snap and Flatpak browsers.
  - ["This site lets only browsers through"](guide-site-lets-only-browsers-through.md) — click with the key chosen in Keys... (Alt by default), or a site rule.
  - [A whole playlist or channel](guide-video-playlist.md) — every video, one quality, numbered names.
  - [Retry failed downloads](guide-retry-failed-downloads.md) — start again by itself, and a download stuck at 99%.
  - [What a download's error means](guide-download-error-messages.md) — 403 Forbidden, 404, the link expired, a busy server, a missing drive.
  - [Extract archives by themselves](guide-extract-archives.md) — ZIP, RAR, 7z, with their passwords.
  - [Send a download to your phone](guide-send-to-phone.md) — or control MDM from the phone's browser.
  - [Move MDM to a new computer](guide-move-to-new-computer.md) — the list and the settings, or the settings only.
  - [Update MDM](guide-update-mdm.md) — Update now, and which version you have.
  - [Language and dark mode](guide-change-language.md) — the language, dark mode, the theme and the size.

## Help

- **[Crash reports](crash-reports.md)** — what the crash report window shows when MDM closes unexpectedly or stops responding, what a report contains, and how to send it.
- **[Troubleshooting](troubleshooting.md)** — what to check when a download fails, the browser doesn't hand over a download, or a schedule doesn't start.
- **[The browser and MDM aren't connected](browser-help.md)** — what the extension's red **!** means, reason by reason, and how to fix each.
- **[Releases](https://github.com/anefzaoui/misterdownloadmanager/releases)** — download the latest version.
- **[Rate MDM](https://misterdownloadmanager.com/#rate)** — one to five stars on the website's home or download page; pick again to change your rating, or remove it.
- **[Report a problem](https://github.com/anefzaoui/misterdownloadmanager/issues/new/choose)** — or use **Help → Report a problem** in MDM, which fills in your version, system and how MDM was installed for you.

---

> Screenshots in these docs show Windows and the light theme unless noted; on the website each has its dark version beside it. MDM follows the system's dark mode: when Windows (or your desktop) is set to dark, MDM is dark too.
