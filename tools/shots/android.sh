#!/usr/bin/env bash
# The phone's screens in an Android emulator, each in light and dark, in English, German (a long
# language) and Arabic (right to left), each again at Android's font size 1.3 (and English at
# 2.0, the largest), then on a tablet's screen in light and dark: the pictures a change to the
# phone's layout is looked at with (.github/workflows/android.yml uploads them; compare them
# with the design's screens). Every screen is reached as a person reaches it, or through the
# debug build's test extra (`show:<window>`, the desktop's `/show`); nothing is drawn by hand.
#
#   tools/shots/android.sh <full debug apk> <out folder>
#
# SHOT_LANGS picks the languages (default `en de ar`), so emulators can share them
# (android.yml's shots job): English brings its font size 2.0, the tablet's screen and what
# TalkBack reads.
#
# Needs adb with one emulator, and the lab server (mdm-labserver's `labserver`) listening on the
# host's 127.0.0.1:8090 (the emulator's 10.0.2.2). The app's data is its own and is cleared
# before each language.
set -euo pipefail

APK=$1
OUT=$2
LANGS=${SHOT_LANGS:-en de ar}
for lang in $LANGS; do
  case "$lang" in en|de|ar) ;; *) echo "SHOT_LANGS: unknown language $lang (en, de, ar)" >&2; exit 2 ;; esac
done
mkdir -p "$OUT"

PKG=com.misterdownloadmanager.android.debug
ACTIVITY=com.misterdownloadmanager.android.MainActivity
TEST=com.misterdownloadmanager.android.TEST_DOWNLOAD
LAB=http://10.0.2.2:8090
# Every adb call bounded, `wait_for`, MDM's transfer job.
. "$(dirname "$0")/../android/device.sh"
. "$(dirname "$0")/../android/update-steps.sh"
trap update_server_stop EXIT

fail() { echo "FAIL: $*" >&2; exit 1; }

# `$1` as one argument of a command `adb shell` hands the device's shell: in single quotes.
device_arg() { printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"; }

# The test extra: an address downloaded at once, or `show:<window>`.
send() { adb shell am start -n "$PKG/$ACTIVITY" --es "$TEST" "$(device_arg "$1")" > /dev/null; }
show() { send "show:$1"; sleep "${2:-3}"; }
back() { adb shell input keyevent KEYCODE_BACK; sleep 2; }
# A system dialog over the app (an emulator's "isn't responding") is closed first.
shot() {
  adb shell am broadcast -a android.intent.action.CLOSE_SYSTEM_DIALOGS > /dev/null 2>&1 || true
  sleep 1
  adb exec-out screencap -p > "$OUT/$1.png"
  echo "shot $1"
}
night() { adb shell cmd uimode night "$1" > /dev/null; sleep 4; }

# A link handed to MDM as a browser's Share hands it: the "Add a link" sheet opens for it.
share() {
  adb shell am start -n "$PKG/$ACTIVITY" -a android.intent.action.SEND -t text/plain \
    --es android.intent.extra.TEXT "$(device_arg "$1")" > /dev/null
  sleep 4
}

# Whether no screen of the app is still to stop: each of its activities (a `* Hist` record of the
# full dump, which ends at the next `* ` line) has told the system it stopped (`mAppStopped=true`),
# or it has none.
screens_stopped() {
  local dump
  dump=$(adb shell dumpsys activity -a activities)
  awk -v pkg="$PKG" '
    /^ *\* / { mine = /\* Hist / && index($0, " u0 " pkg "/") > 0; if (mine) { n++; stopped[n] = 0 } next }
    mine && /mAppStopped=true/ { stopped[n] = 1 }
    END { for (i = 1; i <= n; i++) if (!stopped[i]) exit 1; exit 0 }' <<< "$dump"
}

# The app with its data cleared, in language `$1` (the first start's setup already answered),
# started on an empty list.
#
# The home screen first, and the app's screen stopped, before the app is stopped and cleared
# (#2547). Stopped while its screen was still showing, the app's task is removed with a kill of
# the package's processes put off for a second, until the screen has had its chance to stop
# (Android's ActivityTaskSupervisor: KILL_TASK_PROCESSES_TIMEOUT_MS). The start below came within
# that second, and the kill took its process as it was being made ("Destroy timeout of
# remove-task, attempt to kill Task", then "start not valid, killing pid"): nothing started it
# again, and `am start -W` waited for a screen without a process until the step's 40 minutes ran
# out (CI runs 47294681273, 47401825662, 47420436793, 47443504739; never after the first
# language's teardown, which follows a fresh install and has no screen to remove). With the
# screen stopped first, that kill comes at once, during the teardown.
fresh_in() {
  local lang=$1
  adb shell am start -W -a android.intent.action.MAIN -c android.intent.category.HOME > /dev/null
  if ! wait_for 30 screens_stopped; then
    adb shell dumpsys activity -a activities > "$OUT/$lang-activities-at-teardown.txt" 2>&1 || true
    fail "MDM's screen didn't stop 30 s after the home screen came ($lang; see $lang-activities-at-teardown.txt)"
  fi
  adb shell am force-stop "$PKG" || true
  adb shell pm clear "$PKG" > /dev/null
  # The last language's files, so these keep their names (and the emulator its room).
  adb shell rm -rf /sdcard/Download/MisterDownloadManager
  adb shell pm grant "$PKG" android.permission.POST_NOTIFICATIONS || true
  printf '{"next_id":1,"items":[],"settings":{"language":"%s","language_asked":true,"helpers_asked":true,"extension_never_ask":true,"show_progress":false,"cnl_on":true,"update_check":%s}}' "$lang" "${2:-false}" > "$OUT/.seed.json"
  adb push "$OUT/.seed.json" /data/local/tmp/mdm-seed.json > /dev/null
  adb shell chmod 644 /data/local/tmp/mdm-seed.json
  adb shell run-as "$PKG" mkdir -p files/mdm
  adb shell run-as "$PKG" cp /data/local/tmp/mdm-seed.json files/mdm/downloads.json
  rm -f "$OUT/.seed.json"
  adb shell am start -W -n "$PKG/$ACTIVITY" > /dev/null
  sleep 12
}

# The app fresh in language `$1`, and six downloads from the lab server: three finished, one
# paused, two running.
start_in() {
  fresh_in "$1"
  # Finished ones first (fast), then one to pause, then two that run through the pictures.
  send "$LAB/gen/34M/blender-5.0-linux-x64.tar.xz"
  send "$LAB/gen/6M/podcast-episode-142.mp3"
  send "$LAB/gen/3M/annual-report-2026.pdf"
  sleep 10
  send "$LAB/gen/700M/big-buck-bunny.mkv?rate=512K&max_conns=2"
  sleep 6
  send "$LAB/gen/1G/ubuntu-26.04-desktop-amd64.iso?rate=128K"
  send "$LAB/gen/1500M/sintel-4k.mp4?rate=192K"
  sleep 12
}

# Every screen in the mode the phone is in now, named `<lang>-<mode>-<screen>`.
screens() {
  local tag=$1
  # Home, the dashboard, with the downloads start_in added already counted.
  show phone-tab:home 3
  shot "$tag-home"
  show phone-tab:downloads 4
  shot "$tag-main"
  share "$LAB/gen/352M/blender-5.0-linux-x64-copy.tar.xz"
  shot "$tag-addlink"
  back
  show progress 5
  shot "$tag-details"
  back
  show video-subs 5
  shot "$tag-video"
  back
  show phone-tab:browser 3
  shot "$tag-browser"
  show phone-tab:settings 3
  shot "$tag-settings"
  show phone-tab:downloads 2
}

# A download a browser hands MDM, its download app (#2173, docs/android.md): Add a link's sheet
# with the name the browser gave, in light and dark.
handed() {
  local lang=$1
  night no
  show phone-tab:downloads 2
  adb shell am start -n "$PKG/$ACTIVITY" -a android.intent.action.VIEW -d "$LAB/gen/48M/get" \
    --es com.android.extra.filename field-recordings-2026.zip > /dev/null
  sleep 5
  shot "$lang-light-handed"
  night yes
  shot "$lang-dark-handed"
  night no
  back
}

# Click'n'Load (docs/android-browser.md), in light and dark: its switch in Settings → Link
# grabber, the question about the site whose page sent links, and Link grabber with them. The page
# is opened once: a site brings MDM in front once a minute.
click_n_load() {
  local lang=$1 mode m
  for mode in yes no; do
    night "$mode"
    [ "$mode" = yes ] && m=dark || m=light
    show phone-settings:grabber 3
    shot "$lang-$m-clicknload-settings"
  done
  show phone-tab:downloads 2
  adb shell am start -n "$PKG/$ACTIVITY" --ez com.misterdownloadmanager.android.OPEN_BROWSER true \
    --es com.misterdownloadmanager.android.BROWSER_URL "$(device_arg "$LAB/clicknload")" > /dev/null
  wait_for 60 view_there "Click'n'Load, fetch" || fail "the browser didn't show the page with Click'n'Load buttons ($lang)"
  tap_view "Click'n'Load"
  sleep 5
  shot "$lang-light-clicknload-asks"
  night yes
  shot "$lang-dark-clicknload-asks"
  # The main button is at the reading's end: on the left in Arabic.
  if [ "$lang" = ar ]; then tap_sheet_main rtl; else tap_sheet_main; fi
  sleep 4
  shot "$lang-dark-clicknload-list"
  night no
  shot "$lang-light-clicknload-list"
  back
  show phone-tab:downloads 2
}

adb install -r "$APK" > /dev/null
adb shell settings put system accelerometer_rotation 0
adb shell settings put system user_rotation 0
adb shell settings put system font_scale 1.0
adb shell wm size > "$OUT/screen.txt"
adb shell wm density >> "$OUT/screen.txt"

for lang in $LANGS; do
  echo "== $lang"
  start_in "$lang"
  # The download at 512K paused, as its own Pause does (it ran first: its bar is partly there).
  show pause:big-buck-bunny.mkv 2
  for mode in no yes; do
    night "$mode"
    [ "$mode" = yes ] && m=dark || m=light
    screens "$lang-$m"
  done
  # Android's font size (Settings → Display → Font size) at 1.3, and in English at its largest,
  # 2.0: text grows, so rows, bars and sheets must make room, nothing overlapping or cut
  # (`<lang>-<mode>-font130-<screen>`, `en-<mode>-font200-<screen>`).
  for scale in 1.3 2.0; do
    [ "$scale" = 2.0 ] && [ "$lang" != en ] && continue
    adb shell settings put system font_scale "$scale"
    sleep 3
    [ "$scale" = 1.3 ] && f=font130 || f=font200
    for mode in no yes; do
      night "$mode"
      [ "$mode" = yes ] && m=dark || m=light
      screens "$lang-$m-$f"
    done
  done
  adb shell settings put system font_scale 1.0
  sleep 3
  night no
  handed "$lang"
  click_n_load "$lang"
  if [ "$lang" = en ]; then
    echo "== en, a tablet's screen (800 x 1280 dp)"
    adb shell wm size 1600x2560
    adb shell wm density 320
    sleep 6
    for mode in no yes; do
      night "$mode"
      [ "$mode" = yes ] && m=dark || m=light
      show phone-tab:home 3
      shot "tablet-$m-home"
      show phone-tab:downloads 3
      shot "tablet-$m-main"
      share "$LAB/gen/352M/blender-5.0-linux-x64-copy.tar.xz"
      shot "tablet-$m-addlink"
      back
    done
    night no
    adb shell wm size reset
    adb shell wm density reset
    sleep 4
  fi
  adb shell run-as "$PKG" cat files/mdm/logs/mdm.log > "$OUT/$lang-app.log" 2> /dev/null || true
done
# What TalkBack reads (#2492): the app fresh on its empty Downloads screen and on Settings, with
# TalkBack on, their accessibility trees as uiautomator reads them (the tree TalkBack reads),
# kept as `talkback-<screen>.xml`, Settings after a trip to the home screen and back. The
# navigation bar's five tabs and the Add link button must be named there: the app's screen once
# read as one unlabelled view. On an empty list nothing moves, so the tree settles for
# uiautomator. Skipped (said so) where the image has no TalkBack.
TALKBACK=com.google.android.marvin.talkback
talkback() {
  if ! adb shell pm list packages "$TALKBACK" | grep -q "package:$TALKBACK\$"; then
    echo "::warning::this emulator image has no TalkBack: the screen reader check was skipped"
    return 0
  fi
  fresh_in en
  # TalkBack's own first-start question (its notifications) answered, so it covers nothing.
  adb shell pm grant "$TALKBACK" android.permission.POST_NOTIFICATIONS || true
  adb shell settings put secure enabled_accessibility_services "$TALKBACK/$TALKBACK.TalkBackService"
  adb shell settings put secure accessibility_enabled 1
  sleep 8
  local missing="" pid
  pid=$(adb shell pidof "$PKG" | tr -d '
')
  # Settings is read after the app has been behind the home screen and back: its window is made
  # again then, with a new AccessKit adapter (which once crashed the app, and could have left it
  # unreadable).
  for screen in downloads settings; do
    if [ "$screen" = settings ]; then
      adb shell input keyevent KEYCODE_HOME
      sleep 3
      adb shell am start -n "$PKG/$ACTIVITY" > /dev/null
      sleep 4
      [ "$(adb shell pidof "$PKG" | tr -d '
')" = "$pid" ] || missing="$missing (the app ended when it came back from the home screen)"
    fi
    show "phone-tab:$screen" 4
    adb shell uiautomator dump /sdcard/mdm-a11y.xml > /dev/null
    adb shell cat /sdcard/mdm-a11y.xml > "$OUT/talkback-$screen.xml"
    adb shell rm /sdcard/mdm-a11y.xml
    shot "talkback-$screen"
    for name in Home Downloads Browser Queues Settings "Add link"; do
      [ "$screen" = settings ] && [ "$name" = "Add link" ] && continue
      grep -qE "(text|content-desc)=\"$name\"" "$OUT/talkback-$screen.xml" || missing="$missing $screen:'$name'"
    done
  done
  adb shell settings delete secure enabled_accessibility_services > /dev/null
  adb shell settings put secure accessibility_enabled 0
  if [ -n "$missing" ]; then
    echo "TalkBack can't read the app: no node named$missing (see talkback-*.xml)" >&2
    exit 1
  fi
  echo "TalkBack reads the Downloads and Settings screens"
}
# In the emulator that takes English (it reads the app in English).
case " $LANGS " in *" en "*) talkback ;; esac

# The full edition's own update (update-steps.sh), each step in light and dark: the notice over the
# downloads, the version offered, the consent, the question on mobile data, the download,
# Android's permission page and coming back without it, downloads that run, Android's own
# question, its no, and a build another key signed. The buttons are pressed by name (their places
# change with the language).
both() {
  local mode m
  for mode in no yes; do
    night "$mode"
    [ "$mode" = yes ] && m=dark || m=light
    shot "$1-$m-update-$2"
  done
  night no
}
update_pictures() {
  local lang=$1
  adb shell appops set "$PKG" REQUEST_INSTALL_PACKAGES default
  adb shell svc wifi disable
  fresh_in "$lang" true
  send "$LAB/gen/3M/annual-report-2026.pdf"
  sleep 5
  update_say "update-feed:$UPDATE_SITE/newer/latest.json"
  sleep 2
  update_say update-auto
  sleep 4
  show phone-tab:downloads 3
  both "$lang" notice
  update_open newer
  both "$lang" offered
  update_say update-main
  stage_wait Consent
  both "$lang" consent
  update_say update-main
  stage_wait 'Metered*'
  both "$lang" metered
  update_say update-main
  stage_wait Downloading
  both "$lang" downloading
  stage_wait Permission 180
  both "$lang" permission
  update_say update-main
  wait_for 30 settings_in_front || fail "Android's page for installing unknown apps didn't open ($lang)"
  sleep 2
  shot "$lang-light-update-android-permission"
  adb shell input keyevent KEYCODE_BACK
  stage_wait NotAllowed 30
  both "$lang" not-allowed
  send "$LAB/gen/1G/ubuntu-26.04-desktop-amd64.iso?rate=128K"
  sleep 4
  adb shell appops set "$PKG" REQUEST_INSTALL_PACKAGES allow
  mdm_in_front || adb shell am start -W -n "$PKG/$ACTIVITY" > /dev/null
  update_say update-main
  sleep 2
  settings_in_front && adb shell input keyevent KEYCODE_BACK
  stage_wait Running 60
  both "$lang" downloads-run
  update_say update-main
  stage_wait Waiting
  both "$lang" waiting
  update_say update-main
  stage_wait Installing
  wait_for 60 view_there Update || fail "Android's question didn't come ($lang)"
  adb exec-out screencap -p > "$OUT/$lang-light-update-android-asks.png"
  tap_view Cancel
  stage_wait 'Failed(Cancelled)' 30
  both "$lang" cancelled
  update_say update-second
  sleep 2
  back
  update_open stranger
  update_say update-main
  stage_wait 'Metered*'
  update_say update-main
  stage_wait 'Failed(OtherSigner)' 180
  both "$lang" other-signer
  update_log > "$OUT/$lang-update-app.log"
  adb shell svc wifi enable
}
echo "== the full edition's own update"
# On an empty list and with MDM's transfer job over first: uninstalled while that job still ran, the
# app took Android's system process with it (smoke.sh `uninstall_app`; CI run 51236249231).
fresh_in "${LANGS%% *}"
wait_for 30 no_transfer_job || fail "MDM's transfer job still runs 30 s after its list was cleared"
adb uninstall "$PKG" > /dev/null || fail "adb uninstall failed before the update's pictures"
# Slow enough for the download's pictures.
update_server_start "$APK" 2000000
adb install -r "$UPDATE_DIR/older.apk" > /dev/null
for lang in $LANGS; do
  update_pictures "$lang"
done

adb logcat -d > "$OUT/shots-logcat.txt" || true
adb uninstall "$PKG" > /dev/null || true
ls "$OUT"
