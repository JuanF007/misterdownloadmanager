# Mister Download Manager for Android

The Android app: MDM's own engine and interface (crates/app) in a GameActivity, laid out for a
phone. `crates/android` is the native library the activity loads (`libmdm.so`); this folder is
the Gradle project around it: the activity, what keeps downloads going in the background and
their notifications (`Transfers.kt`), Android's keystore, alarms, clipboard, pickers and intents
for the app (`Platform.kt`, `Picker.kt`), and the folders picked on a removable drive, which
Android lets MDM write only through the picker's grant (`Docs.kt`, `crates/engine/src/docs.rs`), and the helper programs the APK carries.

The full edition's APK is in the releases from version 0.6.0: one universal APK, every ABI's
libraries in it (0.6.0 and 0.6.1 also had one per ABI). Its release builds (the Google Play
edition's app bundle and the full edition's APK, signed by the maintainer) are made as
[RELEASING.md](RELEASING.md) says.

## Two editions

The Gradle build has two flavors, and they differ in few places: `editions` in
`app/build.gradle.kts`, `crates/app/src/edition.rs` for the app's code, the full edition's
`app/src/full` (its updater, its manifest with the install permission) beside `app/src/play`
(nothing in its place) and, for an .apk opened from MDM, `Opener` in `Platform.kt`.

| | `full` (GitHub, F-Droid) | `play` (Google Play) |
|---|---|---|
| Downloads from YouTube (youtube.com, youtu.be, music.youtube.com, m.youtube.com, youtube-nocookie.com, googlevideo.com) | yes | no: a shared, opened, copied or typed address there is refused with a short message, and a download from there in a list never starts |
| Video pages (the APK's Python, ffmpeg and QuickJS) | yes, with the yt-dlp MDM installs and keeps up to date | yes, with the yt-dlp the APK carries (2026.11.23, pinned by its SHA-256), updated only with the app |
| A downloaded .apk opened from MDM | Android's installer (the edition asks for `REQUEST_INSTALL_PACKAGES`; Android asks once to allow MDM under "Install unknown apps") | its folder in Files, which installs it: the edition asks for no install permission |
| Updating itself or its helpers from outside its store | yes, from the GitHub release ([below](#the-full-edition-updates-itself)) | never: the updater's code, texts, receiver and permission aren't in it, and no helper (yt-dlp, ffmpeg, gallery-dl, Node.js) is downloaded at all (`mdm_tools::freeze_helpers`), and Options has no Helpers |

Everything else is the same: files, torrents, queues, the Scheduler, the phone layout.

## The full edition updates itself

`crates/app/src/android/selfupdate.rs` decides, `crates/app/src/phoneupdate.rs` draws the page,
and `app/src/full/java/.../SelfUpdate.kt` asks Android. The check follows the setting **Check for
updates at every start**; nothing downloads before the person taps **Update now**.

1. The release's `MisterDownloadManager-<version>-android-universal.apk` and
   `...-android-SHA256SUMS.txt`, by those exact names. One missing (they come some time after the
   release itself): no offer.
2. The first time, a consent; on a metered connection, a question with the size.
3. The APK, compared with its SHA-256. The sums file isn't signed, so this finds damage, nothing
   more.
4. What makes the file trusted: MDM's package name, a higher versionCode, the full edition, and
   the signing certificate of the installed copy. Android checks the certificate again.
5. Android's permission to install apps, then a `PackageInstaller` session with Android's own
   question. Nothing is installed without it.
6. With downloads running: when they finish, or now, paused and resumed after.
7. The APK is deleted after the update, after a failure that makes it useless, and at a start
   that finds one left over.

A copy whose installer of record is Google Play is offered nothing. One from another store is
offered the update with a line that says where it comes from.

`tools/android/smoke.sh` does a real update in CI's emulators, from a test server on 127.0.0.1
(`tools/android/update-steps.sh`, `update_lab.py`: throwaway keys, made for that run). The app takes
another address than GitHub's only as a debug build and only on 127.0.0.1; `verify-release.mjs`
refuses a release that is debuggable.

## What you need

- Rust with the Android targets: `rustup target add aarch64-linux-android` (and
  `armv7-linux-androideabi`, `x86_64-linux-android` for those ABIs), and
  `cargo install cargo-ndk --version 4.1.2 --locked`
- JDK 21, and the Android SDK with NDK 28.2.13676358 (`sdkmanager "ndk;28.2.13676358"`);
  `ANDROID_HOME` (or `local.properties`' `sdk.dir`) set
- [Gradle 8.14.3](https://gradle.org/releases/) (its SHA-256,
  `bd71102213493060956ec229d946beee57158dbd89d0e62b91bca0fa2c5f3531`, is published at
  services.gradle.org beside it). The tree keeps no Gradle wrapper (no binaries in it); to make
  one for yourself: `gradle wrapper --gradle-version 8.14.3 --gradle-distribution-sha256-sum bd71102213493060956ec229d946beee57158dbd89d0e62b91bca0fa2c5f3531`
  (git ignores it)
- Nothing else: 7-Zip is built from its source with the NDK, Python and QuickJS come from
  Maven Central at build time, and the Play edition's yt-dlp from its GitHub release (see
  [third_party/README.md](third_party/README.md)); ffmpeg is MDM's own (below)
- MDM's own ffmpeg ([tools/ffmpeg](../tools/ffmpeg/build.sh), the Windows recipe built with the
  NDK): on Linux and macOS the build makes it itself the first time (with `nasm`, `meson`,
  `ninja`, `pkg-config`, `perl` and `zip`; some 20 minutes per ABI, then kept in
  `app/build/ffmpeg`); on Windows, or to skip that, give it CI's zips:
  `-Pmdm.ffmpeg=<folder>` (or `MDM_ANDROID_FFMPEG`) with the `ffmpeg-android-<abi>` artifacts of
  the *ffmpeg for Android* workflow's run for your commit
  (`gh run download <run> -p 'ffmpeg-android-*' -D <folder>`). A zip from another recipe than the
  checkout's is refused (its `recipe.sha256`)
- On Windows also the SDK's CMake (`sdkmanager "cmake;3.31.6"`, with Ninja: BoringSSL is built
  with them) and Git for Windows (its `sh` runs 7-Zip's makefile)

`node tools/android/preflight.mjs` checks all of this and says what is missing; `--fix`
downloads Gradle 8.14.3 (checked against the SHA-256 above) into `~/.gradle/mdm` and, on Linux
and macOS, installs the NDK with `sdkmanager` (on Windows it says the `sdkmanager` command to
type: it runs no batch file).

## Build

```sh
cd android
gradle assembleFullDebug                               # arm64-v8a, the phones most people have
gradle assemblePlayDebug -Pmdm.abis=x86_64             # the Play edition, for the emulator
gradle assembleFullDebug -Pmdm.abis=arm64-v8a,armeabi-v7a,x86_64
```

Or from the repository's root, with the JDK, the SDK and Gradle found for you (the same on
Windows, macOS and Linux): `node tools/android/build-android.mjs assembleFullDebug`. The
quickest build to try a change on a phone (the Play edition, arm64-v8a, the `android-dev`
profile, installed with adb): `node tools/android/build-android.mjs dev --install`
([RELEASING.md](RELEASING.md#a-test-build-for-a-phone)). A release
(both editions, every ABI, signed): `node tools/android/build-android.mjs release`, see
[RELEASING.md](RELEASING.md). A release build without the maintainer's key is unsigned, never
signed with the debug key.

The APKs are `app/build/outputs/apk/<edition>/debug/app-<edition>-debug.apk`; install one with
`adb install -r`. Other properties: `-Pmdm.cargoProfile=dev` (a quicker, larger `libmdm.so`;
CI uses `android-ci`, the release's optimisation without its whole-program pass),
`-Pmdm.skipCargo=true` (use the `libmdm.so` an earlier build left), `-Pmdm.sevenZipRar=false`
(7-Zip without its RAR code), `-Pmdm.versionName=<X.Y.Z…>` (another versionName of the workspace's release, for exceptions:
the workspace's own already says `0.6.0-pre.1` between releases). Each edition's Rust build has its own target folder (`android-<edition>` under
`CARGO_TARGET_DIR`, else under the repository's `target/`). The versionCode comes from git:
the minutes from 2026-01-01 to the commit's time ([RELEASING.md](RELEASING.md#the-version)).

CI builds both editions' debug APKs and runs them in an Android 14 emulator at a Pixel 6's
density, then in an Android 16 one (`.github/workflows/android.yml`, `tools/android/smoke.sh`):
the app starts, freshly installed, on the phone's own language page (never the desktop's setup
window), comes back when Android starts its screen again, downloads a file from the lab
server while it is in the background and its notification moves, turns and takes a tablet's
screen without restarting, finishes a queue of five downloads with the app in the background,
each then in the Download folder under its own name, and the Play edition refuses YouTube
addresses shared, opened and handed over, saves into a folder it makes and one another app
made, and downloads a video from the lab server's HLS through the quality menu's questions (as
the browser add-on asks them): its picture and sound merged into an MP4 and its sound made an
MP3 by the APK's own ffmpeg, each checked with ffprobe. Every command line MDM and yt-dlp run
with that ffmpeg is tested in the emulator too, whenever its recipe changes
(`.github/workflows/ffmpeg-android.yml`, `tools/ffmpeg/test.py --adb`). Its screenshots, notifications and logs are the run's artifacts. A debug build takes three
test extras for this, `com.misterdownloadmanager.android.TEST_DOWNLOAD` (an address downloaded
at once), `...TEST_QUEUE` (addresses added to the main queue, which starts) and
`...TEST_RELAUNCH` (the screen started again, as Android does for a change it doesn't hand
over); a release build ignores them. The release build runs in an emulator too, in the release
workflow (`smoke.sh --release`, [RELEASING.md](RELEASING.md#built-by-github-signed-here)): its
first start, a download handed over as a second launch of the app hands one, and no crash.

## Before a store submission

A checklist for part 3, from Google Play's rules and the rejection patterns collected by
[app-store-compliance](https://github.com/mjmirza/app-store-compliance) (its own licence, not
GPL-compatible: linked, never copied). CI runs its release audit over this folder and the merged
release manifests (`.github/workflows/android.yml`, the `android-store-compliance` artifact;
advisory for now). `tools/android/verify-release.mjs` checks a release's own files for the
target API, `REQUEST_INSTALL_PACKAGES`, an installer in the Play edition's code and locked
orientation or resizing, on every release ([RELEASING.md](RELEASING.md)).

- [ ] **Target API**: 36 (`targetSdk`), what Play asks of new apps and updates.
- [ ] **No YouTube in `play`**: youtube.com, youtu.be, music.youtube.com, m.youtube.com,
      youtube-nocookie.com and googlevideo.com refused everywhere an address comes in, the video
      page look-up included (`crates/app/src/edition.rs`), and the listing says so plainly.
- [ ] **No self-updating in `play`**: no updater, no `REQUEST_INSTALL_PACKAGES`, no executable
      code downloaded from outside Play (the full edition's updater isn't compiled in:
      `verify-release.mjs` and the smoke test look for it): its yt-dlp is frozen in the APK, and every download of a
      helper fails (`mdm_tools::freeze_helpers`). A new yt-dlp comes with an app update
      (`ytDlpVersion` and `ytDlpSha256` in `app/build.gradle.kts`).
- [ ] **Background work**: Android 14 and later keep downloads going with a user-initiated data
      transfer job (`RUN_USER_INITIATED_JOBS`); Android 13 and older with a `dataSync`
      foreground service, declared in the Play Console with a short video if asked. A queue
      the user scheduled runs in that `dataSync` service on every version, started from its
      exact alarm (`SCHEDULE_EXACT_ALARM`, the user's own start time) with MDM closed
      (`Alarms.kt`, #2515): Android lets no transfer job start from the background. Its alarm
      is set again after a restart (`RECEIVE_BOOT_COMPLETED`).
- [ ] **No `specialUse` foreground service, on purpose**: torrents *download* in the
      background as every download does (the transfer job, as long as one runs), and MDM keeps
      nothing running for *sharing* a completed torrent: once nothing downloads, the job ends and
      a torrent shares only while the app is in front (as on the desktop, where nothing holds
      the computer awake for sharing either). So no `specialUse` service, and nothing to declare
      for it. If one is added for sharing in the background, its `<service>` must declare the
      `android.app.PROPERTY_SPECIAL_USE_FGS_SUBTYPE` property, and the Play Console declaration
      would say: *"Mister Download Manager shares the BitTorrent downloads the user chose to keep
      sharing after they complete (seeding), as BitTorrent asks of every peer. The service runs
      only while such a torrent is being shared, shows an ongoing notification naming it with a
      Stop button, and ends when the user stops sharing or the share ratio or time limit the
      user set is reached. No other foreground service type fits: it is not a data sync, a media
      playback or a user-initiated transfer, and it lasts as long as the user keeps sharing."*
- [ ] **Native libraries read-only** (Android 17, API 37, for what an app loads itself):
      `libmdm.so`, the helpers' programs and the Play edition's yt-dlp are installed by the
      system from the APK (`nativeLibraryDir`, read-only), ffmpeg's libraries with them; what MDM
      unpacks itself (Python's standard library and its extension modules) is made read-only
      once unpacked (`crates/tools/src/android.rs`). The APK keeps `extractNativeLibs`
      (`useLegacyPackaging`): the helper programs must be files to run.
- [ ] **Large screens** (Play, from April 2027): no `screenOrientation` lock and no
      `resizeableActivity="false"` in the merged release manifests (CI checks both editions');
      the activity takes rotation, folding and multi-window as configuration changes, and the
      emulator test turns it and gives it a tablet's screen without a restart.
- [ ] **Data safety**: MDM collects and shares no data; the form must say what the app really
      does over the network (the downloads the user asks for, the debrid services the user
      signs in to, a crash report only when the user sends it).
- [ ] **Listing**: no site names, no "download any video", the FDM-style line that YouTube isn't
      supported and that the user answers for what they download.

## What the app does

- The phone's own layout (`crates/app/src/phone.rs`), in MDM's colours as the theme gives them
  (`palette.rs`'s `phone.*` roles and its green `go`: Windows 11's light window, MDM's navy
  board in dark, following the phone's light or dark setting): a bottom bar of five pages,
  Downloads (where the app opens), Home (the dashboard), Browser (the phone's own browser,
  below), Queues and Settings, the chosen one underlined in the accent. Home: the dashboard — the speed of
  everything running with **Pause all**, four counts (downloading, unfinished, finished, failed)
  that open the downloads they count, the free space left, the connection and whether it is
  metered, when the next scheduled queue starts and the torrents' upload, all read from what the app
  already holds. Downloads: a card of how the downloads go (their speed,
  **Pause all**, a meter of them together, how many run and are paused, how far, how long),
  the categories as chips with their counts, then rows for a finger with the file type's tile,
  the name and its Web or Torrent chip, a progress bar and the figures, each with its own Pause,
  Resume or folder button, and MDM's green **Add link** over the list's end. A tap opens a
  download (its page, or a finished one's file); a long press starts selection mode (check
  circles, "N selected", Select all, the picked downloads' menu, Resume / Stop / Delete at the
  bottom); the top bar searches the list (by file name) and its ⋮ has the rest of the commands
  (sorting first). Queues: the same with the queues as chips and Start / Stop queue. Settings:
  the settings a phone changes most, each opening where it is set
- **Add a link** and **Download File Info** rise from the bottom as a sheet: the address with
  **Paste**, the file's card (its type, name and size; the pencil renames it), Save to (a tap
  picks another category), Download later and the green Start download; a link already copied
  goes straight to it. **Add link** without one opens the sheet with the address box (and
  **Use authorization**) first: a link pasted goes straight on, a typed one with OK or the
  keyboard's Go. While the keyboard is up, everything is laid out above it (the window keeps its
  size; egui's content rect leaves the keyboard out): the phone's sheets and pages, and the
  windows of the desktop's layout on a tablet or a phone turned
- A download's page: a card of its figures, the classic segment bar of its connections over its
  progress bar, Pause (or the green Resume) and Cancel, its address (copied by a tap) and where
  it is saved, Properties / Open folder, its connections
- Every window (Add URL, Download File Info, the progress window, Options, Add torrent...) as a
  page over the list, its title in a top bar whose × closes it, laid out for the phone's width
  with big buttons at the bottom (a few rarely used ones, such as Torrent settings, are drawn a
  little smaller to fit); pages slide in, menus rise from the bottom; **Back** closes the page,
  menu or selection in front, and on the list sends the app to the background
- Downloads in `Download/MisterDownloadManager`, each type in its category's folder (made when
  a download first needs it, without asking; a folder elsewhere that isn't there is asked about);
  what a download needs to go on (its resume state) in the app's own storage, not beside the file
  (the phone's media database keeps a row for each file there and fought each save of it; one
  an earlier build left there is moved in at the start). Kept going in the background: on Android 14 and
  later by a user-initiated data transfer job (what Android gives a download the user started,
  with no time limit), on older ones by a data sync foreground service. Its notification says
  how they go ("2 downloading, 1.25 MB/sec") and has **Stop All**; each download has its own
  (a progress bar, its figures, **Stop**), and one that completes says so, with **Open**. The
  notifications are told once a second by a thread of their own in `libmdm.so`
  (`crates/app/src/android/notices.rs`), which reads the downloads themselves: they keep moving
  with the app in the background, when the interface draws nothing. **Stop** and **Stop All**
  stop the downloads at once there too. What the window does besides drawing (a queue's next
  download, a finished download's last steps, the Scheduler) goes on in the background too: a
  thread ticks the app while the activity is stopped (`android.rs`, `background`), and the job
  or service stays while a queue has downloads to start
- Drawn at the display's own density (Android's `DisplayMetrics`), followed when it changes (the
  screen turned, another display), with the font size set in Android's settings applied on top
  of MDM's interface size
- Links in: Share (text with links), a file's link opened with MDM (also a browser's "open the
  download with another app", such as Firefox for Android's), a download another app hands over
  with what it knows of the request (below), a magnet, a `.torrent` opened or shared; files out: **Open**, **Open with...**, **Share...** and **Open folder** through
  Android's apps
- Sign-ins in Android's keystore, the Scheduler's exact alarms, the clipboard
- The **...** buttons through Android's pickers: a folder on the phone's storage (or a card), a
  file to open copied into the app's cache (16 MB at most), a file to save in a folder picked
  there
- Video downloads with the APK's Python, QuickJS and MDM's own ffmpeg (and, in the Play
  edition, its own yt-dlp); 7z and RAR with its 7-Zip

## The browser

The bottom bar's **Browser** opens MDM's own web browser (`BrowserActivity.kt` and the files
beside it; the app's side is `crates/app/src/phonebrowser.rs`, its native calls
`crates/android/src/browser.rs`, the blocker `crates/adblock`). It can also be the phone's
browser: Android offers MDM for web links (a link with no type; a file's link handed over with
its type, or with a file name, still goes to Add link). What it does for a user: [docs/android-browser.md](../docs/android-browser.md).

- **Why an activity of its own:** Android's WebView in a second activity over the app's, in the
  same task, with its chrome in Android's own views in MDM's colours (the phone's design tokens,
  `@color/mdm_*`, as the rest of the phone's screens). A WebView laid over the
  GameActivity's surface would fight it for input, the keyboard and the window's insets, and
  egui can't draw inside a WebView. The tabs outlive the activity (`BrowserTabs`): when MDM's
  own screen comes in front, or Android makes the screen again, the next one takes the same
  pages. If Android ended the process while the browser was in front, the app starts first and
  opens the browser again with its tabs.
- **The screen:** the address bar (search or address, the security sign, the shield with the
  page's blocked count) with its loading bar (WebView's real progress, shown after 300 ms and
  for 500 ms at least), the page, then Back, Forward, Reload or Stop, the tabs and the menu at
  the bottom. The tab switcher shows the tabs as a grid or a list, the private ones apart, with
  New tab and Close all. The menu's sheet: New tab, New private tab, Home, Share, Find in page,
  Desktop site, Open in another app, Copy address, Add to MDM, History, Downloads and Settings.
  A long press on a link or a picture opens its sheet (new tab, private tab, copy, share,
  download with MDM). Back closes what is over the page, then goes back in the tab, then leaves
  the browser. Videos go full screen; file pickers, `intent:`, `mailto:` and store links open
  where Android sends them.
- **Downloads** a page starts (WebView's `DownloadListener`), and a link or picture chosen from
  its sheet, open a sheet with the file's name (its Content-Disposition's, RFC 6266) and size,
  then go to MDM's engine with the page's cookies, its user agent and the page as the Referer;
  they show in Downloads under that name and keep running in the background. A private tab's
  downloads aren't written to the saved list.
- **Videos:** a page that plays one (a `<video>` in it, or a stream or file it loads) shows a
  **Video found** chip, which opens MDM's Download video window for the page. The Google Play
  edition shows no chip, no download and no Add to MDM on YouTube (`edition.rs`, asked for the
  page and for each stream).
- **Downloads other browsers hand over** (`HandedDownload.kt`, `crates/app/src/android/handed.rs`;
  what they send: [docs/android.md](../docs/android.md#downloads-from-your-browser)). A typed
  address reaches `.DownloadLink`; one with no type reaches `MainActivity`, and its file name tells
  it from a page's link. Kiwi lists the apps Android names for one fixed address, and Android leaves
  every browser but the default one out of that answer, so `MainActivity` has a filter for that
  address alone; ordinary links offer MDM no more than before. Any app can send one, so the core checks each part,
  logs only which parts came, and always asks (`ipc::Command::ask_first`), whatever Settings say
  about the start window and duplicates.
- **Click'n'Load** (`ClickNLoad.kt`, off until Settings → Link grabber turns it on; the full
  edition only, `edition::CLICK_N_LOAD`): a script at each document's start takes what a page
  posts to `127.0.0.1:9666/flash/add` and `/flash/addcrypted2` (a form, `fetch`,
  `XMLHttpRequest`) and hands it over by WebView's message channel, which names the page's origin.
  `shouldInterceptRequest` can't: it isn't given what a request posts. `mdm_cnl::Intake` reads it
  under the desktop listener's limits, and MDM's screen asks about the site, then shows Link
  grabber. No port is opened. Another browser's pages aren't served: Android freezes or ends an
  app that isn't in front, a service kept running for this alone would need a permanent
  notification and a reason Google Play accepts, and any app on the phone could post to the port.
- **Ad and tracker blocking**, on by default: Brave's
  [adblock-rust](https://github.com/brave/adblock-rust) 0.13.6 (MPL-2.0) over
  [EasyList and EasyPrivacy](https://easylist.to/) (GPL-3.0 or CC BY-SA 3.0). The lists are not
  in the APK: the browser downloads them the first time it opens and every four days after, in
  the background, and the blocker compiles them once and keeps the result (`engine.dat` in the
  app's files), loaded in milliseconds at the next start. Every request a page makes is asked
  about from WebView's own threads (`shouldInterceptRequest`); the time the checks take is in
  the log (`mdm-browser`: `shield <site>: N of M requests blocked; check X µs on average, Y µs
  at most`). A page's own hiding rules and the generic ones for the classes and ids it has are
  injected as a style sheet when its document starts (cosmetic filtering). The shield beside the
  address shows the page's count; its sheet turns blocking off for the site (remembered), and
  the browser's settings turn it off everywhere.
- **Privacy:** private tabs keep no history and, where the phone's WebView has profiles
  (`MULTI_PROFILE`), their own cookies and storage, forgotten when the last private tab closes;
  on an older WebView they share the usual tabs' cookies. Third-party cookies are refused, pages
  get no location, camera or microphone, a certificate error is never passed (the page isn't
  shown), and WebView's usage statistics are off. Google is the search engine and the home page to begin
  with (DuckDuckGo, Startpage, Brave Search, Mojeek, Qwant, Ecosia and Bing to choose from; a
  choice made is kept); the home page is the search engine's or an address.
- **Settings:** the browser's own settings page (its menu) and the app's Settings → Browser read
  and change the same settings (`phonebrowser::setting`, `set_setting`, `act`): blocking on or
  off, the lists updated now, the search engine, the home page, clear the history, clear
  cookies and site data.
- **Start:** WebView starts once in each run of the app, partly on Android's main thread. Its
  library loads in the background two seconds after the app's first frame, and the browser's
  screen draws first (a spinner where the page goes), reads WebView's files into memory in the
  background (4 s at most, so its start doesn't wait for the storage on the main thread:
  `WebViewFiles.kt`), then makes the page once WebView has started (`BrowserStart.kt`,
  `WebViewGate.kt`, androidx.webkit's `startUpWebView`). The log says what it
  cost: `mdm-browser`: `webview start (whole): started in X ms, main thread Y ms`.
  The spinner stays until the tab's first page comes: WebView itself draws the area plain black
  on a dark phone until then.
- **Memory:** four tabs at most keep their page loaded; the others keep their history and place
  and load again when chosen. A page whose process ended loads again instead of taking the app
  with it.

## Not yet

- Controls inside the pages keep the desktop's size (21 point fields and check boxes; a touch
  near one reaches it); only the pages' main buttons are a finger's size
- A torrent shared after it completes isn't kept running in the background (no download
  runs then, so nothing keeps the app awake; Android would end it)
- If Android ends the app, its downloads stop where they were and go on at its next start;
  resuming after the phone restarts isn't there (Android doesn't let an app open its screen by
  itself then). The same when Android closes the app's screen or starts it again for a change it
  doesn't hand over (the manifest takes all it can in place), or when a change taken in place
  comes before its window exists (eframe ends its loop for a window event then): one process runs
  the app's window once (winit makes one event loop per process), so the app saves, ends and
  starts again
