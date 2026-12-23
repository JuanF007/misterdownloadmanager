# How-to guides: questions answered step by step

[← Back to docs index](README.md)

Short answers to the questions people ask about Mister Download Manager, each with the steps to follow and a picture of the window, the control to use ringed. They are grouped by task. Every guide links to the full help page for the details.

## Catching browser downloads

- [How do I stop MDM from catching downloads from a site?](guide-stop-catching-downloads.md) Also: one file type, one browser, one click, copied links, or the browser integration as a whole.
- [How do I hide the Download video button over videos?](guide-hide-video-button.md) Everywhere, on one site, or smaller.
- [How do I start downloads without the Download File Info window?](guide-skip-download-windows.md) Also: the progress window and the Download complete window.
- [Why does a download start before I click Start Download?](guide-skip-download-windows.md#starts-before-start) Also: [two windows open when a download starts](guide-skip-download-windows.md#two-windows), [the progress window won't minimize to the taskbar](guide-skip-download-windows.md#progress-on-taskbar), [one Download complete window for a playlist or a batch](guide-skip-download-windows.md#download-complete).
- [Why doesn't MDM catch my downloads?](guide-mdm-not-catching-downloads.md) The checks, in order.
- [How do I let the extension work on every site and in private windows?](guide-browser-extension-permissions.md) Firefox's `about:addons`, Chrome's, Edge's and Brave's site access, and Snap or Flatpak browsers on Linux.
- [What does "this site lets only browsers through; &lt;key&gt;+click the link" mean?](guide-site-lets-only-browsers-through.md)
- [Tutorial: catch downloads from your browser](guide-catch-browser-downloads.md)

## Adding downloads

- [How do I download from Google Drive?](adding-downloads.md#google-drive-links) Also: Docs, Sheets and Slides, and "Google Drive won't give this file now".
- [How do I download every file in a folder (an FTP folder, an "Index of" page)?](link-grabber.md#folders)

## Torrents and magnet links

- [How do I stop MDM from catching magnet links?](guide-stop-magnet-links.md) Also: `.torrent` files, and making MDM open them.
- [How do I stop MDM from seeding after a torrent finishes?](guide-stop-seeding.md) Also: share limits and the upload speed.
- [How do I download only some files of a torrent?](guide-torrent-some-files.md)
- [Why does Windows Firewall ask about MDM when a torrent starts?](guide-torrent-firewall.md)
- [How do I put a torrent's files straight into my folder, without a folder of its own?](guide-torrent-some-files.md#no-folder) Also: why RSS and the command line still make one.
- [How do I watch a torrent's video while it downloads (sequential download)?](torrents.md#download-in-order)

## Video

- [Why can't MDM download a YouTube video?](guide-youtube-video-fails.md) Also: updating yt-dlp.
- [How do I download a video that needs me signed in?](guide-video-signed-in.md)
- [How do I choose a video's quality, MKV or only the sound?](guide-video-quality-format.md)
- [How do I download a video's subtitles?](guide-video-subtitles.md)
- [How do I download a whole YouTube playlist or channel?](guide-video-playlist.md) Also: numbered file names.
- [Why does MDM want Node.js or Deno for YouTube?](video.md#javascript-runtime) Also: using a runtime you already have.
- [How do I make MDM use my own yt-dlp settings (my config file)?](options-sites-logins.md#ytdlp-config)
- [How do I record a live stream, then stop and save it?](video.md#recording-a-live-stream)
- [Tutorial: download a video from a page](guide-video-from-page.md)
- [Which sites can MDM download videos from, and why does one fail or stop at a lower quality?](guide-video-sites.md) Also: signing in, a lower quality, DRM.
- [How do I download a video from Facebook?](guide-video-facebook.md) Also: reels, and a lower quality than in the browser.
- [How do I download a video from Instagram?](guide-video-instagram.md) Reels and posts, signed in.

## Speed and connections

- [How do I make MDM download faster with more connections?](guide-more-connections.md)
- [How do I use a proxy or my VPN with MDM?](guide-use-proxy.md)
- [How do I make MDM retry failed downloads by itself?](guide-retry-failed-downloads.md) Also: a download stuck at 99%.
- [Tutorial: keep some speed for everything else](guide-keep-speed-for-everything-else.md)
- [What does a download's error mean?](guide-download-error-messages.md) 403 Forbidden, 404 Not Found, the link expired, the server is busy, a missing drive.
- [Tutorial: resume a broken download](guide-resume-broken-download.md)

## Queues and scheduling

- [How do I make MDM shut down the computer when downloads finish?](guide-shut-down-when-done.md) Also: closing MDM when everything is done.
- [How do I download one file at a time?](guide-one-download-at-a-time.md)
- [Tutorial: download overnight](guide-download-overnight.md)

## Files and folders

- [How do I change where MDM saves downloads?](guide-change-download-folder.md) Also: one folder for everything, and categories of your own.
- [How do I keep every category's folder inside one folder?](guide-change-download-folder.md#one-parent-folder) Also: why a download went to another folder, and why the folder box is greyed.
- [How do I rename a download, or move it to another folder?](guide-rename-or-move-download.md) Also: where a download is while it downloads.
- [How do I download many links at once?](guide-download-many-links.md) Copied links, a text file, a whole page, numbered files.
- [What does MDM do when I download a file I already have?](guide-duplicate-downloads.md)
- [How do I delete a download and its file?](guide-delete-download-and-file.md)
- [How do I make MDM extract ZIP and RAR files by itself?](guide-extract-archives.md) Also: passwords, and testing an archive.
- [Tutorial: find a download in a long list](guide-find-in-long-list.md)
- [Tutorial: carry MDM on a USB stick](guide-usb-stick.md)
- [On Linux, why does Open folder use another file manager, without the file selected?](download-list.md#dragging-files-out-of-the-list)

## Phone and other computers

- [How do I send a download to my phone, or control MDM from it?](guide-send-to-phone.md)
- [How do I move MDM's settings and download list to a new computer?](guide-move-to-new-computer.md) Also: only the settings.

## Scripts and the command line

- [How do I add a download from a script or the command line?](command-line.md#misterdownloadmanager-cli) Also: `--private` for a private window's download, starting and stopping a queue.

## Installing on Linux

- [Which Linux file do I take for my distribution?](linux.md) Then: [Ubuntu, Mint and Debian](linux-ubuntu-debian.md), [Fedora and openSUSE](linux-fedora-opensuse.md), [Arch, Manjaro and CachyOS](linux-arch.md), [the AppImage](linux-appimage.md); each with connecting your browser.

## Starting, updating and closing MDM

- [How do I install MDM on a Mac and start it the first time?](guide-install-mac.md) Also: macOS's **Open Anyway**, and the welcome window.
- [How do I stop MDM from starting with Windows?](guide-start-with-windows.md)
- [Why doesn't MDM close when I click X?](guide-close-or-keep-running.md) Also: the tray, and minimizing to the taskbar.
- [How do I update MDM to the newest version?](guide-update-mdm.md) Also: which version you have.
- [How do I change MDM's language, or turn on dark mode?](guide-change-language.md) Also: the theme and the size.
- [Tutorial: download a file](guide-first-download.md)
- [MDM's window is black, blank, flickers or freezes](troubleshooting.md#the-window-freezes-or-draws-wrongly): draw it another way, with **View → Draw with**.
- [How do I stop MDM's windows from sliding and animating?](keyboard-shortcuts.md) Windows' Animation effects, followed.

## Something else?

- [Questions and answers](https://misterdownloadmanager.com/faq/): what MDM is, installing, browsers, privacy.
- [Troubleshooting](troubleshooting.md): what to check when a download fails or the browser doesn't hand it over.
- Not answered here? [Ask on GitHub](https://github.com/anefzaoui/misterdownloadmanager/discussions), or use **Help → Report a problem** in MDM.
