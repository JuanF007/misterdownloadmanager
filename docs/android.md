# MDM on Android

[← Back to docs index](README.md)

MDM runs on Android phones and tablets (Android 8.0 or later) from version 0.6.0, with the same
download engine as on a computer and an interface laid out for a finger.

## Get it

The Android app is one file on the [Releases](https://github.com/anefzaoui/misterdownloadmanager/releases)
page, ending in `-android-universal.apk`: it works on any phone or tablet. (0.6.0 and 0.6.1 also
had a smaller APK for each kind of processor; from the next release there is only the universal
one.)

Open the file on the phone and let Android install it. The APK is the **full edition**. A
**Google Play edition** is coming to Google Play; it never downloads from YouTube or its video
servers, and never updates itself or its helper programs (the store updates the app). Everything
else is the same. How the computer treats the two editions when you send a download:
[Control MDM from your phone](remote-control.md#editions).

## Update it

After 0.6.1, the APK from GitHub updates itself in the app. When a newer version is out, a notice
over your downloads says so, and **Settings → About → Check for updates** looks at any time.
**Update now** downloads the new version from GitHub, checks it and hands it to Android, which asks
you before it installs anything. Your list, settings and downloads stay.

- The first time, MDM asks whether it may update from GitHub, and Android asks you to allow MDM to
  install apps: turn on **Allow from this source**, then come back.
- On mobile data MDM asks first, and says the size.
- With downloads running, the update waits for them, or pauses them and resumes them after.
- MDM refuses a file that isn't signed by the same publisher as the copy you have.
- **Later** asks again another time; **Skip this version** waits for the next one. To stop the
  look at every start, turn off **Check for updates at every start** on the same page.

A copy from an app store such as F-Droid is best updated there: Android can't update it with
GitHub's file when the store signed it with its own key. The Google Play edition updates through
Google Play only.

## What is there

- **Home**, the dashboard: the speed of everything running with **Pause all**, four counts that
  open the downloads they count (**Downloading**, **Unfinished**, **Finished**, **Failed**), the
  free space where downloads are saved, the connection (metered or not) and when the next
  scheduled queue starts.
- **Downloads**: the list with each file's type, name, source, progress and its own Pause, Resume
  or folder button. **Add link** rises from the bottom with the address, **Paste**, the file name
  and where it goes. A long press picks several downloads. Deleting can be undone.
- **Download video** lists a video's qualities and sounds, as on the computer
  ([Video downloads](video.md)). A site that needs you signed in works from the phone's browser.
- **Torrents**: magnet links and `.torrent` files, with their files shown by folder.
- **Queues** and the **Scheduler**: a scheduled queue starts even while MDM is closed.
- **Browser**: MDM's own web browser, with tabs, private tabs and an ad and tracker blocker
  ([The browser on Android](android-browser.md)).
- **Settings**: every setting as a phone page, in the light or dark look the phone is set to, with **Export and import settings** ([Options](options.md#export-and-import-settings)).
- **Send to**: send a download to a paired computer, or receive one from it
  ([Send downloads to a phone or another computer](remote-control.md#send-downloads-to-a-phone-or-another-computer)).

Downloads can go to a folder on an SD card or a USB drive: choose it with the folder button and
allow MDM to use it when Android asks. MDM keeps that permission after a restart; a folder on such
a drive that was chosen before MDM could do this needs to be chosen again once. Not yet in such a
folder: video downloads (they need yt-dlp and ffmpeg), torrents, moving or renaming a finished
download, and **Repair**; and **Replace existing** saves a numbered copy there instead of replacing
the file.

Downloads go on in the background. The notification says how they are going ("2 downloading,
1.25 MB/sec") and has **Stop All**; each finished or failed download gets one that says what
happened. **Back** on the list sends MDM to the background, as Android's apps do. TalkBack reads
the screens.

## Links shared to MDM

In any app, **Share** a link and choose MDM: its **Add link** sheet opens with the address filled in.
MDM can also be the phone's browser (see [The browser on Android](android-browser.md)).

## Downloads from your browser

Some Android browsers can hand their downloads to another app. After version 0.6.1, MDM takes them
with what the browser sends: the address, and when it gives them the file name, the page it came
from (the Referer), the browser's User-Agent and its cookies, for that one download. **Add link**
opens filled in, and nothing downloads until you tap **Start download**, even with **Ask before each
download** off.

- **Kiwi Browser**: in its **Settings → Downloads**, turn on **External download manager** and pick
  MDM.
- **Vivaldi**: **Settings → Content Settings → Downloads → External download manager**, then pick MDM.
- **Firefox**: turn on its external download manager setting, then pick MDM when it asks what to
  download a file with.

These browsers send the address, and Kiwi and Vivaldi the file name, but no cookies: a file only
signed-in people get may be refused. For those, use MDM's own [browser](android-browser.md).

Other browsers build their list in their own way. X Browser lists only the apps it knows, and so
does Via: only their makers can add MDM. Where MDM isn't offered, **Share** the link to MDM.

### For browser makers

Start MDM with an `ACTION_VIEW` intent: the file's `http` or `https` address as its data, and its
type (`application/octet-stream` when you don't know it). Android lists MDM for it
(`com.misterdownloadmanager.android`, activity `com.misterdownloadmanager.android.DownloadLink`).
With an app list of your own, that package and activity are the ones to add. All of these extras
are optional:

| What | Extra |
|---|---|
| File name | `filename`, `com.android.extra.filename` or `extra_filename`: a text |
| Request headers | `android.media.intent.extra.HTTP_HEADERS`, `com.android.browser.headers`, `headers` or `extra_headers`: a `Bundle` of texts, or a `String[]` of names and values in turn. MDM reads `Cookie`, `Referer` and `User-Agent`, and no other header |
| The same, one by one | `extra_cookies`, `extra_referer`, `extra_useragent`: a text each |
| The page it came from | Android's own `Intent.EXTRA_REFERRER`, when there is no Referer above |

An address with no type opens as a web page, unless a file name comes with it. An address over
32 KB isn't taken; a name over 1 KB, a User-Agent over 1 KB, a Referer over 8 KB, cookies over
32 KB and any header value with a line break are left out.

## Build it yourself

The app's source and how to build it are in [android/README.md](../android/README.md).
