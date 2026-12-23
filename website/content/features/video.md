---
name: Video downloads
title: Download videos in the quality you choose: YouTube, Vimeo and a thousand more sites
headline: Paste a video's page. Pick the quality, the sound and the part.
line: Videos from YouTube, Vimeo, TikTok and well over a thousand other sites, in the quality you choose.
lede: MDM downloads videos from their web pages with yt-dlp, the open-source tool whose community keeps it working as sites change. You pick the quality, with its file type and codec, the sound language, and even just the part you want. The video joins your other downloads.
description: Download videos in the quality you choose with Mister Download Manager: every quality with its codec and HDR, the sound language, only a part of a video, chapters, subtitles, live streams. YouTube, Vimeo, TikTok and over a thousand sites.
group: downloading
order: 30
since: 0.1.0
shot: /assets/screens/video-light.webp
shot_alt: Download video from a page: the qualities on offer, from 2160p 60fps down, with their sizes
where: Tasks → Download video from a page...
help: video.md
---

## One window for any video page

Give a video's page address to **Add URL** (**Ctrl+N**) and MDM sees that it is a video page:
**Download video from a page** opens and looks it up. YouTube, Vimeo, Dailymotion, Twitch,
TikTok, Instagram, Reddit and well over a thousand other sites work. With the
[browser extension](/features/browser-extension.html), the button over a video opens the same
window.

The list shows each quality with its size, best first, and the sound alone at the end. Check
**Save to** and **File name**, then click **Download Now**, or **Later** to put it in the list
for later. The video gets its own row and progress window, like any other download.

## Two helpers, checked before use

MDM doesn't do this alone, and doesn't pretend to. **yt-dlp** reads the page and downloads the
video. **ffmpeg** joins the picture and the sound when a site keeps them apart, which most sites
do for their higher qualities. MDM offers both on its first start and downloads them from their
official releases, checked against what their publishers sign before it uses them. Its ffmpeg is
its own slim build, for Windows, Linux and macOS; one your system already has is used as it is.
On Windows that ffmpeg comes in the installer and the zips, ready at the first start: a video's
first download fetches only yt-dlp.

Without ffmpeg you still get the qualities that come with their sound.

## What it won't do

Videos protected with DRM, as most paid streaming services use, can't be downloaded, and MDM
doesn't try. Downloading may be against some sites' terms: checking that is up to you.

Sites change often, and a newer yt-dlp usually fixes a video that stopped working. MDM keeps its
own yt-dlp up to date by itself; [the help](video.md#if-a-video-wont-download) shows how to get the
newest one at once.

## Playlists, subtitles and MP3

<!--@coming 0.5-->

![The video window listing a playlist's videos, each with its length and a box to tick, and one quality for all](images/help/video-playlist.webp)
*A playlist: every video ticked, one quality for all.*

- **Playlists and channels**: paste a playlist's or a channel's address and the window lists its
  videos, all ticked. One quality applies to all of them, and they go into a folder named after
  the list. A channel is listed 50 videos at a time, with **Load more**.
- **A video opened from a playlist**: paste a YouTube link that names both (`watch?v=…&list=…`)
  and MDM asks first, before looking anything up: **This video**, or **The whole playlist**.
- **A playlist's file names**: name every video from a template, its number in the list (with
  leading zeros, so the files sort in order), title, channel, upload date and id, such as
  `01 - Title`. The window shows the first file's name as you type.
- **A playlist's subtitles**: the same Subtitles row as for one video, applied to every video of
  the list, saved beside each one or put inside it.
- **Subtitles**: the uploader's languages first, then the site's automatic captions. They are
  saved beside the video, or put inside an MP4 or MKV file with ffmpeg. **Subtitles only** saves
  just the subtitle files, without the video, in one click: from the window, where it picks a
  language for you, or from the browser's video button.
- **The thumbnail alone**: **Thumbnail only** saves the video's picture, the largest the site has,
  as a JPEG named like the video, without the video. The browser's video button offers it too.
- **The sound alone**: **Audio only MP3** at its best variable bitrate or at 320, 256, 192 or
  128 kbps, **Audio only OPUS**, and **Audio only FLAC**, with an honest note that FLAC can't
  add quality the site's sound doesn't have.
- **Videos that need you signed in**: the button over the video hands MDM the page's own
  cookies, so you're signed in as in the browser. For pasted links and playlists, **Options →
  Sites Logins → Cookies for video sites** lets yt-dlp read a browser's cookies, from the
  profile you choose: a separate one with a spare account works well. Chrome, Edge and Brave
  lock theirs on Windows, and the window says so; Firefox works. Or choose **From a file**: a
  `cookies.txt` you exported, read only, each site given its own cookies alone, never sent
  anywhere else.
  [The help](video.md#sites-that-want-you-signed-in) says more.
- **Your own yt-dlp and ffmpeg**: **Helpers...** takes a copy you already have.

<!--@coming 0.6.0-->

## Pick the quality, and see what you get

Each quality in the list says its resolution, its file type, its picture code (AV1, VP9, H.264),
its frame rate and whether it is HDR, with the size of exactly what will download. AV1 makes the
smallest file. H.264 plays on the most devices.

Not sure? Choose **Most compatible (H.264 + AAC)**. It makes an MP4 that video editors, older
TVs and most phones open as it is. It says its resolution, and YouTube's usually goes up to
1080p there.

**MP4 or MKV**: the box after the file name chooses the file. MP4 plays on the most devices.
MKV keeps every stream as it comes, whatever its codec, with the sound and the subtitles as
tracks of their own: copied, never encoded again, so nothing is lost. A whole playlist can go
into MKV too, and the command line has `--container mkv`.

<!-- slot video/F16: shot video-qualities.webp, light and dark (Download video, the quality list). Alt: "Download video from a page: every quality with its file type, codec, frame rate, HDR and size" -->

## The sound's language

A video that comes with several sound languages lets you pick the one you want, and the
qualities shown are the ones that go with it. On the desktop, this is mostly a YouTube feature.

<!-- slot video/F18: shot sound-language.webp, light and dark (Download video, Sound set to German). Alt: "Download video from a page with Sound set to Deutsch · German, and the qualities that go with it" -->

## Only a part, chapters, and live streams

Type where a part starts and ends to download just that stretch, quick or exact. A video's
chapters go into the file so players list them, or you also get one file per chapter. A live
stream is recorded as it plays and kept when you stop. See [Live streams and parts of
videos](/features/live-and-parts.html).

## Subtitles from the page's player

Subtitles that a web player loads are offered as choices, and can be put inside the file or
saved beside it. Converting to `.srt` and embedding need ffmpeg.

## A cover for your music

When you save a video's sound alone, the video's picture becomes the cover that music players
show. It is on by default.

## Downloaded the fast way

A video's picture and sound come down through MDM's own downloader: many connections at once,
under your speed limit, and sites that send a video in small pieces too.

<!--@coming 0.6.0-->

## A video whose link expired

A site's video link often works for a few hours only. Right-click the stopped video and choose
**Refresh download address**: MDM reads the page you picked it on for the video's new link by
itself, and the download goes on from what it has. When the page doesn't give one, pick the same
video there again in the same quality, or paste its page's link, and the waiting download takes
it instead of starting over.

## Tools that keep themselves current

yt-dlp, gallery-dl and ffmpeg update themselves in the background, each new version checked
before use. A page that stopped working is often fixed without you doing anything. If yt-dlp,
ffmpeg or gallery-dl are already installed on your computer, MDM uses them, and **Helpers...**
can switch to MDM's own copies. One box makes yt-dlp's own config file apply to MDM's video
downloads too. Where a video can't be read, MDM says why in plain words.

## The limits, plainly

Sites change, so no site is a promise. Copy-protected videos (DRM) can't be saved. The sound
languages and some qualities depend on what the site offers. Speed depends on the site and your
line.

From the browser, [the video button](/features/video-button.html) does the same in one click.
