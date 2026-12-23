#!/usr/bin/env bash
# The Android app's smoke test in an emulator (.github/workflows/android.yml): both editions'
# debug APKs installed and started, a download from the lab server run with the app in the
# background, and its notification read twice to see it move; the screen turned and grown to a
# tablet's; a queue that goes on and finishes with the app in the background, each of its files
# then in the Download folder under its own name; the Play edition refusing YouTube addresses by
# each way a link comes in, and downloading into a folder it makes and one another app made; and
# neither edition letting a page's Click'n'Load in unless it may (the full one, turned on, asks); and
# its yt-dlp downloading a video from the lab server's HLS, its picture and sound merged into an
# MP4 and its sound made an MP3 by the APK's own ffmpeg (tools/ffmpeg/build.sh, #2349), checked
# with the host's ffprobe.
# The full edition then updates itself to a newer build from a test server (update-steps.sh).
# Each edition's first start, freshly installed, opens the phone's own Welcome page, never the
# desktop's setup window; neither edition crashes. Screenshots, the notifications and the app's
# log go to $OUT.
#
#   tools/android/smoke.sh [--release] <full.apk> <play.apk> <out folder>
#
# --release: the release build (.github/workflows/android-release.yml), with its own package
# (com.misterdownloadmanager.android, not .debug) and none of a debug build's test extras: each
# edition's first start, one download from the lab server handed over as a second launch of the
# app hands one to the running copy, and no crash.
#
# Needs adb with one emulator, the lab server (mdm-labserver's `labserver`) listening on the
# host's 127.0.0.1:8090 (the emulator's 10.0.2.2), and ffprobe on the host. --release needs root on the emulator (a
# google_apis image: `su`, else `adb root`) to read the app's storage: a release build isn't
# debuggable (no `run-as`).
set -euo pipefail

RELEASE=0
if [ "${1:-}" = "--release" ]; then
  RELEASE=1
  shift
fi
FULL_APK=$1
PLAY_APK=$2
OUT=$3
mkdir -p "$OUT"

PKG=com.misterdownloadmanager.android.debug
[ "$RELEASE" = 1 ] && PKG=com.misterdownloadmanager.android
# Every adb call bounded, `wait_for`, MDM's transfer job.
. "$(dirname "$0")/device.sh"
# The full edition's update to a newer build.
. "$(dirname "$0")/update-steps.sh"
# The app's own storage (getFilesDir()/mdm: the list, the settings, the logs, ipc.json).
APPDATA=/data/user/0/$PKG/files/mdm
ACTIVITY=com.misterdownloadmanager.android.MainActivity
TEST=com.misterdownloadmanager.android.TEST_DOWNLOAD
TEST_QUEUE=com.misterdownloadmanager.android.TEST_QUEUE
# 48 MB at 256 KB/s over one connection: still running for the steps that look at it (the
# notification, the turned and tablet screens), and over before the queue starts. The lab server's rate
# is per connection, so without max_conns MDM's several connections finished it in ~20 s, before
# the second look at the notification (CI run 46209215041). Its `&` must reach the device's shell
# quoted (`device_arg`): unquoted, that shell ended the command there and the address lost
# `max_conns=1` (CI run 46213153221: 16 MB in 8 s).
FILE_URL="http://10.0.2.2:8090/gen/48M/smoke.bin?rate=256K&max_conns=1"
# The queue's files: 4 MB at 64 KB/s a connection, several seconds each.
QUEUE_FILES=5
# Where the app saves (its category folders, made by the app as a download needs one).
DL=/sdcard/Download/MisterDownloadManager

shot() { adb exec-out screencap -p > "$OUT/$1.png"; }
fail() { echo "FAIL: $*" >&2; exit 1; }

# A command in the app's storage: as the app (`run-as`) for a debug build, as root for a release
# build.
ROOT=()
if [ "$RELEASE" = 1 ]; then
  if [ "$(adb shell su 0 id -u 2>/dev/null | tr -d '\r')" = 0 ]; then
    ROOT=(su 0)
  else
    adb root > /dev/null
    adb wait-for-device
    [ "$(adb shell id -u | tr -d '\r')" = 0 ] || fail "no root on this emulator: the release build's storage can't be read"
  fi
fi
as_app() {
  if [ "$RELEASE" = 1 ]; then
    adb shell "${ROOT[@]}" "$@"
  else
    adb shell run-as "$PKG" "$@"
  fi
}

# Whatever step fails, what the system and the app said is kept (the logs below were only saved
# at the end of each edition's part, so an early failure left none). Two failures seen in CI had
# nothing to read: `adb uninstall` answering "Failure calling service package: Broken pipe (32)"
# (Binder's DEAD_OBJECT, the package service gone in the middle of the call) after every check had
# passed, and a black screen 15 s after the start, the download never asked for.
keep_evidence() {
  local status=$?
  update_server_stop
  [ "$status" -eq 0 ] && return 0
  set +e
  echo "== the test failed (exit $status): keeping the evidence in $OUT/failed-*"
  sleep 5
  adb logcat -b all -d > "$OUT/failed-logcat.txt" 2>&1
  echo "-- the crash buffer:"
  adb logcat -b crash -d 2>&1 | tail -n 80
  as_app cat "$APPDATA/logs/mdm.log" > "$OUT/failed-app.log" 2>&1
  adb shell pidof "$PKG" > "$OUT/failed-state.txt" 2>&1
  {
    echo "-- boot completed / system_server pid"
    adb shell getprop sys.boot_completed
    adb shell pidof system_server
    echo "-- activities"
    adb shell dumpsys activity activities | grep -E 'mResumedActivity|topResumedActivity|mFocusedApp'
    echo "-- ANRs, kills and the activity in front, from the events log"
    adb logcat -d -b events | grep -E 'am_anr|am_kill|am_process_crashed|wm_set_resumed_activity|wm_destroy_activity' | tail -n 60
    echo "-- the app's jobs"
    adb shell dumpsys jobscheduler | grep -F -A 12 "$PKG"
    echo "-- the app's frames"
    adb shell dumpsys gfxinfo "$PKG" | head -40
  } >> "$OUT/failed-state.txt" 2>&1
  adb exec-out screencap -p > "$OUT/failed-screen.png" 2>/dev/null
  echo "-- the end of the app's log:"
  tail -n 40 "$OUT/failed-app.log"
}
trap keep_evidence EXIT

# MDM's transfer job (`transfer_job`, device.sh) ends itself a few seconds after its last
# download. Uninstalling the app while it still runs crashed the emulator's system process
# (Android 14, API 34): JobNotificationCoordinator.removeNotificationAssociation cancels the job's
# notification for a package already gone ("SecurityException: Caller ... cannot post for pkg
# ..."), so `adb uninstall` answered "Failure calling service package: Broken pipe (32)" (CI run
# 46252670770). An Android bug, not MDM's; the test waits as a user would for the job to end, and
# a job that never ends fails it.
#
# Then it waits for Android to let go of the edition's files in the shared Download folder. The
# two editions share a package name, and a file there belongs to a package name (MediaProvider's
# owner_package_name). Once a package is uninstalled, MediaProvider clears the owner of every file
# of that name ("Orphaned N items belonging to <pkg>"), in a job of its own queue that can run
# seconds later: behind the media scan that follows the emulator's boot, 11 s after the full
# edition's uninstall in CI run 47590443878. The Play edition, installed meanwhile, had started its
# download: its fresh .mdm.part lost its owner too, and the rename to its name at the end was
# refused, "disk: Operation not permitted (os error 1)", as any app is refused a file it doesn't
# own. So the next edition is installed only once MediaProvider's job for this uninstall is over
# (media-forgot.awk); one that never ends fails the run, with MediaProvider's lines kept.
uninstall_app() {
  local since
  wait_for 30 no_transfer_job || {
    adb shell dumpsys jobscheduler "$PKG" > "$OUT/$1-jobs-at-uninstall.txt" 2>&1 || true
    fail "MDM's transfer job still runs 30 s after the $1 edition's last download (see $1-jobs-at-uninstall.txt)"
  }
  # The device's clock, as logcat writes it: MediaProvider's lines from here on are this uninstall's.
  since=$(adb shell date "$(device_arg '+%m-%d %H:%M:%S.000')" | tr -d '\r')
  adb uninstall "$PKG" || fail "adb uninstall failed after the $1 edition's checks"
  wait_for 90 media_forgot "$since" || {
    media_log "$since" > "$OUT/$1-media-provider-at-uninstall.txt"
    fail "MediaProvider hadn't let go of the $1 edition's files 90 s after its uninstall (see $1-media-provider-at-uninstall.txt)"
  }
}

# MediaProvider's log since `$1` (the device's time, `MM-DD hh:mm:ss.mmm`).
media_log() { adb logcat -d -T "$1" -s MediaProvider:V 2>/dev/null | tr -d '\r' || true; }
# MediaProvider has let go of the uninstalled package's files since `$1` (media-forgot.awk).
media_forgot() { media_log "$1" | awk -v pkg="$PKG" -f "$(dirname "$0")/media-forgot.awk"; }

# Every file under the app's Download folder (paths), as the phone's shared storage has them.
dl_files() { adb shell find "$DL" -type f 2>/dev/null | tr -d '\r' || true; }

# Whether a file named `$1` is in the Download folder: the download reached its own name. (Read
# whole first: `grep -q` ending the pipe early would fail it under pipefail.)
in_downloads() {
  local files name
  files=$(dl_files)
  # The name's dots and the like taken as they are, not as a pattern's.
  name=$(printf '%s' "$1" | sed 's/[][\.*^$]/\\&/g')
  grep -q "/$name\$" <<< "$files"
}

# The resume states the app keeps in its own storage (files/mdm/states), one per line: none is
# left once its download is done.
states() { as_app ls "$APPDATA/states" 2>/dev/null | tr -d '\r' || true; }

# What a download keeps while it isn't done (its `.mdm.part`, a resume state, a save's staging
# file) left in the Download folder, but for the names given (downloads still running).
leftovers() {
  local keep=${1:-'^$'}
  dl_files | grep -E '\.mdm\.part$|\.mdm\.json$|\.craft_tmp$' | grep -Ev "$keep" || true
}

# `$1` as one argument of a command `adb shell` hands the device's shell: in single quotes.
device_arg() { printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"; }

# The app's own notifications, as the system holds them (text and progress).
notes() {
  adb shell dumpsys notification --noredact \
    | awk -v pkg="$PKG" '/NotificationRecord/ { keep = index($0, "pkg=" pkg) > 0 } keep' \
    | grep -E 'android\.(title|text|progress|subText)=' || true
}

# The progress figure of the download's own notification (its title is the file's name), never the
# summary's or "Download complete"'s (both carry progress 0); 100 once that file's download is
# complete, so a download that finished in the background counts as moving.
progress() {
  notes | awk '
    /android\.title=/ { t = $0 }
    /android\.text=/ && t ~ /Download complete/ && $0 ~ /smoke\.bin/ { done = 1 }
    /android\.progress=/ && t ~ /smoke\.bin/ && p == "" { match($0, /[0-9]+/); p = substr($0, RSTART, RLENGTH) }
    END { if (done) print 100; else if (p != "") print p }'
}

# How many of the queue's files have their "Download complete" notification.
queue_done() {
  notes | awk '
    /android\.title=/ { t = $0 }
    /android\.text=/ && t ~ /Download complete/ && match($0, /queue[0-9]+\.bin/) { seen[substr($0, RSTART, RLENGTH)] = 1 }
    END { n = 0; for (k in seen) n++; print n }'
}

# The app's log (files/mdm/logs/mdm.log).
app_log() {
  as_app cat "$APPDATA/logs/mdm.log" 2>/dev/null || true
}

queue_started() { notes | grep -q 'queue1\.bin'; }
queue_finished() { [ "$(queue_done)" -ge "$QUEUE_FILES" ]; }
refusals() { app_log | grep -c "an address this edition doesn't download from" || true; }
refused_all() { [ "$(refusals)" -ge 3 ]; }

in_front() {
  local top
  top=$(adb shell dumpsys activity activities | grep -E 'mResumedActivity|topResumedActivity' || true)
  grep -q "$PKG" <<< "$top"
}

# The app's process is there.
app_running() { adb shell pidof "$PKG" > /dev/null; }
# The app has a notification.
app_notified() {
  local all
  all=$(adb shell dumpsys notification --noredact)
  grep -qF "pkg=$PKG" <<< "$all"
}

# A fresh install's first start (the edition's name): what it shows first is the phone's own
# Welcome page (the language a row on it), never the desktop's setup window (a small list, Back and Finish), which a
# fresh install on a phone once showed while every check here passed. The app logs which of the
# two it opened (app.rs `first_start_setup`), from the branch that chooses: that is the check.
# The screen is egui's drawing, one surface uiautomator can't read, so the screenshot is the
# evidence, not the test.
first_frame_drawn() { app_log | grep -q "first frame drawn"; }
first_start_said() { app_log | grep -qE "first start: (the phone's Welcome page|the setup window)"; }
first_start() {
  wait_for 60 first_frame_drawn || fail "the $1 edition drew no first frame in 60 s"
  wait_for 20 first_start_said \
    || fail "the $1 edition's first start opened neither the phone's Welcome page nor the setup window"
  # The page opened on that frame, drawn on the next ones.
  sleep 2
  shot "fresh-first-start-$1"
  app_log | grep -E "first frame drawn|first start" > "$OUT/fresh-first-start-$1.txt" || true
  cat "$OUT/fresh-first-start-$1.txt"
  if grep -q "first start: the setup window" "$OUT/fresh-first-start-$1.txt"; then
    fail "the $1 edition's first start showed the desktop's setup window, not the phone's Welcome page (fresh-first-start-$1.png)"
  fi
  grep -q "first start: the phone's Welcome page" "$OUT/fresh-first-start-$1.txt" \
    || fail "the $1 edition's first start didn't open the phone's Welcome page"
  echo "first start: the phone's Welcome page ($1 edition)"
}

# No crash of the app (the edition's name): none in the system's crash log (a Java exception's
# `Process: <package>, PID`, a native crash's `>>> <package> <<<`), no crash.log of a Rust panic
# in its storage, and its process still there.
no_crash() {
  local crashes
  crashes=$(adb logcat -b crash -d 2>/dev/null | grep -F -e "Process: $PKG, " -e ">>> $PKG <<<" || true)
  if [ -n "$crashes" ]; then
    adb logcat -b crash -d > "$OUT/$1-crash-buffer.txt" 2>&1 || true
    fail "the $1 edition crashed (see $1-crash-buffer.txt): $crashes"
  fi
  if as_app test -e "$APPDATA/crash.log"; then
    as_app cat "$APPDATA/crash.log" > "$OUT/$1-crash.log" 2>&1 || true
    fail "the $1 edition panicked (see $1-crash.log): $(head -n 1 "$OUT/$1-crash.log")"
  fi
  adb shell pidof "$PKG" > /dev/null || fail "the $1 edition's process ended"
}

# The release build takes no test extras: a download is handed over as a second launch of the
# app hands one to the running copy (mdm_ipc: one JSON line with the token from the app's
# ipc.json, to its loopback port, here through `adb forward`), with no Download File Info (`/n`).
HAND_OVER='
import json, socket, sys
endpoint = json.load(sys.stdin)
with socket.create_connection(("127.0.0.1", int(sys.argv[1])), timeout=10) as s:
    line = {"token": endpoint["token"], "url": sys.argv[2], "silent": True}
    s.sendall((json.dumps(line) + "\n").encode())
    print(s.makefile().readline().strip())
'
# A question to the app, as the browser's native host asks it (the quality menu over a video):
# one JSON command line with the token from the app's ipc.json, one JSON answer line back.
IPC_ASK='
import json, socket, sys
endpoint = json.load(sys.stdin)
cmd = dict(json.loads(sys.argv[2]), token=endpoint["token"])
with socket.create_connection(("127.0.0.1", int(sys.argv[1])), timeout=30) as s:
    s.sendall((json.dumps(cmd) + "\n").encode())
    print(s.makefile().readline().strip())
'
ipc_ask() {
  local endpoint port hostport reply
  endpoint=$(as_app cat "$APPDATA/ipc.json" 2>/dev/null | tr -d '\r')
  port=$(python3 -c 'import json, sys; print(json.load(sys.stdin)["port"])' <<< "$endpoint") \
    || fail "the app's ipc.json can't be read"
  hostport=$(adb forward tcp:0 "tcp:$port" | tr -d '\r')
  reply=$(python3 -c "$IPC_ASK" "$hostport" "$1" <<< "$endpoint" 2>&1 || true)
  adb forward --remove "tcp:$hostport" || true
  printf '%s' "$reply"
}
# A field of a JSON answer (`state`, `token`), or the place of the first choice that is a sound
# or not (`audio:true`, `audio:false`) with that file type (`audio:true:mp3`).
json_get() {
  python3 -c '
import json, sys
a = json.loads(sys.argv[1]); want = sys.argv[2]
if want.startswith("audio:"):
    _, audio, *ext = want.split(":")
    print(next((i for i, c in enumerate(a.get("choices", []))
                if c.get("audio") == (audio == "true") and (not ext or c.get("ext") == ext[0])), ""))
else:
    print(a.get(want, ""))' "$1" "$2" 2>/dev/null || true
}

# The browser's quality menu over the lab server's HLS video: looked up by the app's yt-dlp, then
# the first choice of the kind given (json_get's `audio:...`) downloaded. Its answers go to
# $OUT/video-<label>-*.json.
VIDEO_URL=http://10.0.2.2:8090/hls/master.m3u8
video_pick() {
  local label=$1 want=$2 answer token state place
  answer=$(ipc_ask "{\"video_lookup\":{\"address\":\"$VIDEO_URL\",\"title\":\"smoke video $label\"}}")
  token=$(json_get "$answer" token)
  [ -n "$token" ] || fail "the video's look-up didn't start: $answer"
  for _ in $(seq 1 90); do
    answer=$(ipc_ask "{\"video_poll\":\"$token\"}")
    state=$(json_get "$answer" state)
    [ "$state" = pending ] || break
    sleep 1
  done
  printf '%s\n' "$answer" > "$OUT/video-$label-lookup.json"
  [ "$state" = ready ] || fail "the video's look-up ended $state, not ready (video-$label-lookup.json)"
  place=$(json_get "$answer" "$want")
  [ -n "$place" ] || fail "the look-up offered no $want choice (video-$label-lookup.json)"
  # Silent (`/n`): the test is the download and its ffmpeg, not the Download video window (#2402).
  answer=$(ipc_ask "{\"silent\":true,\"video_pick\":{\"token\":\"$token\",\"choice\":$place}}")
  printf '%s\n' "$answer" > "$OUT/video-$label-pick.json"
  [ "$(json_get "$answer" state)" = started ] || fail "the video's choice wasn't started: $answer"
}
# The finished video's path, once the video download titled `$1` is over as `<$1>.<$2>`
# (`smoke video merge.mp4`): that file is there under its own name, and nothing else of its
# title is left beside it. yt-dlp downloads the picture and the sound as parts named after the
# title (`smoke video merge.f1280.mp4`, `smoke video merge.faud-English.mp4`, MDM's pieces of
# them), merges them into `.temp.mp4`, gives that its name and then removes the parts; an audio
# extraction encodes into the final name itself (`smoke video mp3.mp3`) and removes its source
# after. Waiting for "a file of that name" took a part for the result: the picture's part (its
# MPEG-TS read by ffprobe as `h264,,h264`) in 7 runs on 12-04 (#2547), and after the parts' own
# names were left out (#2470), the sound's part would have been next.
video_file() {
  local files final
  files=$(dl_files)
  final=$(awk -v f="/$1.$2" 'length($0) >= length(f) && substr($0, length($0) - length(f) + 1) == f' <<< "$files" | head -n 1)
  [ -n "$final" ] || return 1
  [ "$(grep -cF "/$1." <<< "$files")" = 1 ] || return 1
  printf '%s\n' "$final"
}
merged_there() { video_file "smoke video merge" mp4 > /dev/null; }
mp3_there() { video_file "smoke video mp3" mp3 > /dev/null; }
# The codecs of a file pulled from the phone, by the host's ffprobe: `h264,aac`.
codecs_of() {
  ffprobe -v error -show_entries stream=codec_name -of csv=p=0 "$1" | tr -d '\r' | paste -sd, -
}

hand_over() {
  local endpoint port hostport reply
  endpoint=$(as_app cat "$APPDATA/ipc.json" 2>/dev/null | tr -d '\r')
  port=$(python3 -c 'import json, sys; print(json.load(sys.stdin)["port"])' <<< "$endpoint") \
    || fail "the app's ipc.json can't be read"
  hostport=$(adb forward tcp:0 "tcp:$port" | tr -d '\r')
  reply=$(python3 -c "$HAND_OVER" "$hostport" "$1" <<< "$endpoint" 2>&1 || true)
  adb forward --remove "tcp:$hostport" || true
  [ "$reply" = ok ] || fail "the app didn't take the download handed over (it answered: $reply)"
}

# The release build's run for one edition (its name, its APK).
release_edition() {
  local name=$1 apk=$2 file="release-$1.bin" path size left
  echo "== the $name edition's release build"
  adb install -r "$apk"
  adb shell pm grant "$PKG" android.permission.POST_NOTIFICATIONS || true
  adb logcat -c
  adb shell am start -W -n "$PKG/$ACTIVITY"
  wait_for 60 app_running || fail "the $name edition didn't start"
  first_start "$name"
  # 8 MB at 1 MB/s a connection: a few seconds.
  hand_over "http://10.0.2.2:8090/gen/8M/$file?rate=1M"
  if ! wait_for 90 in_downloads "$file"; then
    dl_files > "$OUT/release-$name-download-folder.txt"
    fail "the $name edition's download didn't reach its name in 90 s (see release-$name-download-folder.txt)"
  fi
  path=$(dl_files | grep -F "/$file" | head -n 1)
  size=$(adb shell stat -c %s "$path" | tr -d '\r')
  [ "$size" = 8388608 ] || fail "$file is $size bytes, not 8388608"
  left=$(leftovers)
  [ -z "$left" ] || fail "the finished download left its files in the Download folder: $left"
  echo "release: $path, $size bytes"
  shot "release-$name-downloaded"
  app_log > "$OUT/release-$name-app.log"
  adb logcat -d > "$OUT/release-$name-logcat.txt" || true
  no_crash "$name"
  uninstall_app "$name"
  adb shell rm -f "$path"
}

# The home screen in front, and no other app's "isn't responding" dialog left from the emulator's
# boot (`settle_home`, device.sh): what Home does in the test is then Home's alone.
settle_home || exit 1

if [ "$RELEASE" = 1 ]; then
  release_edition full "$FULL_APK"
  release_edition play "$PLAY_APK"
  echo "smoke test of the release build passed"
  exit 0
fi

echo "== the full edition"
adb install -r "$FULL_APK"
adb shell pm grant "$PKG" android.permission.POST_NOTIFICATIONS || true
adb shell wm size > "$OUT/screen.txt"
adb shell wm density >> "$OUT/screen.txt"
cat "$OUT/screen.txt"
adb logcat -c
adb shell am start -W -n "$PKG/$ACTIVITY"
wait_for 60 app_running || fail "the app didn't start"
started=$SECONDS
first_start full
# The first frames (fonts, the list) before the first picture, 15 s after the start as before.
left=$((15 - (SECONDS - started)))
[ "$left" -le 0 ] || sleep "$left"
adb shell pidof "$PKG" >/dev/null || fail "the app ended after starting"
shot 01-started

echo "== relaunched by Android (a configuration change it doesn't hand over): the app comes back"
# An emulator just booted relaunched the activity 3 s after its start (a resource overlay
# installed: assetsPaths) and the app's thread, which can't run in a second activity, held the
# old one's destruction: a black screen, then "isn't responding" (CI run 46255789092). The
# debug build's TEST_RELAUNCH relaunches it as Android does (Activity.recreate).
first_pid=$(adb shell pidof "$PKG" | tr -d '
')
adb shell am start -n "$PKG/$ACTIVITY" --ez com.misterdownloadmanager.android.TEST_RELAUNCH true
relaunched() {
  local now
  now=$(adb shell pidof "$PKG" | tr -d '
')
  [ -n "$now" ] && [ "$now" != "$first_pid" ] && in_front
}
wait_for 60 relaunched || fail "the app didn't come back after Android relaunched its activity"
sleep 10
in_front || fail "the app isn't in front after its relaunch"
# (Its process's: the events log keeps what came before the test.)
adb logcat -d -b events | grep -F "am_anr" | grep -F "[0,$first_pid,$PKG,"   && fail "the app wasn't responding as Android relaunched it"
shot 01b-relaunched

echo "== a download, then the app in the background"
adb shell am start -n "$PKG/$ACTIVITY" --es "$TEST" "$(device_arg "$FILE_URL")"
wait_for 60 app_notified || fail "no notification for the download"
sleep 5
shot 02-downloading
# Home takes the app away: the home screen is the activity in front (waited for, not slept for),
# and the app doesn't come back on its own while its download goes on in the background.
adb shell input keyevent KEYCODE_HOME
wait_for 20 home_in_front || {
  top_resumed > "$OUT/top-activity.txt"
  fail "the home screen ($(home_package || echo none resolved)) isn't in front 20 s after Home: $(tr '\n' ' ' < "$OUT/top-activity.txt")"
}
first=$(progress)
notes > "$OUT/notification-1.txt"
sleep 8
second=$(progress)
notes > "$OUT/notification-2.txt"
top_resumed > "$OUT/top-activity.txt"
grep -qF "$PKG" "$OUT/top-activity.txt" && fail "the app came back to the front by itself while in the background"
echo "progress in the background: $first% then $second%"
[ -n "$first" ] && [ -n "$second" ] || fail "the notification shows no progress"
[ "$first" -lt 100 ] || fail "the download was already complete before the test looked (the test's file is too fast)"
[ "$second" -gt "$first" ] || fail "the notification didn't move while the app was in the background ($first -> $second)"
adb shell cmd statusbar expand-notifications
sleep 2
shot 03-notification-in-background
adb shell cmd statusbar collapse
adb shell dumpsys jobscheduler | grep -F -A4 "$PKG" > "$OUT/jobs.txt" || true
grep -qi "user-initiated\|USER_INITIATED\|ui=true\|isUserInitiated" "$OUT/jobs.txt" \
  && echo "a user-initiated data transfer job runs" \
  || echo "note: no user-initiated job line in dumpsys (see jobs.txt)"
# Back to the app: its list goes on from where it was.
adb shell am start -n "$PKG/$ACTIVITY"
sleep 5
shot 04-back-in-front

echo "== turned, and on a tablet's screen: the same app goes on (no restart, no crash)"
pid=$(adb shell pidof "$PKG" | tr -d '\r')
adb shell settings put system accelerometer_rotation 0
adb shell settings put system user_rotation 1
sleep 5
shot 05-landscape
adb shell settings put system user_rotation 0
# A 10-inch tablet's screen (800 x 1280 dp), as a large screen or an unfolded phone gives it.
adb shell wm size 1600x2560
adb shell wm density 320
sleep 6
shot 06-tablet
adb shell settings put system user_rotation 1
sleep 5
shot 07-tablet-landscape
adb shell settings put system user_rotation 0
adb shell wm size reset
adb shell wm density reset
sleep 4
now=$(adb shell pidof "$PKG" | tr -d '\r')
[ -n "$now" ] || fail "the app ended when the screen turned or grew"
[ "$now" = "$pid" ] || fail "the app was started again when the screen turned or grew ($pid -> $now)"
# Back at the phone's own density: every letter drawn, at the display's density.
sleep 3
shot 08-phone-density

echo "== the long download finishes on its own, then a queue, finished with the app in the background"
# The queue starts only once the long download is over. The lab server counts `max_conns` per
# client, not per file: while the queue's files were being served, the long download's next
# segment was refused ("server busy (503)") on every try, and after its fifth try the download
# failed and kept its `.mdm.part`, which Android leaves in the Download folder after an uninstall,
# as it does every file there (CI run 48680349563, Android 16: the Play edition's check found it).
# Whether a segment's end fell inside the queue's time was luck. Nothing else is asked of the long
# download from here on, so it is allowed to end first, as a user's would.
long_done() { in_downloads smoke.bin; }
wait_for 240 long_done || {
  dl_files > "$OUT/long-download-folder.txt"
  app_log | tail -n 20 > "$OUT/long-download-app.log"
  fail "the long download didn't finish: $(tr '\n' ' ' < "$OUT/long-download-folder.txt")"
}
echo "the long download finished: smoke.bin under its name"
urls=""
for n in $(seq "$QUEUE_FILES"); do
  urls="$urls http://10.0.2.2:8090/gen/4M/queue$n.bin?rate=64K"
done
adb shell am start -n "$PKG/$ACTIVITY" --es "$TEST_QUEUE" "$(device_arg "$urls")"
wait_for 60 queue_started || fail "the queue didn't start"
adb shell input keyevent KEYCODE_HOME
wait_for 20 home_in_front || fail "the home screen isn't in front for the queue 20 s after Home"
started_bg=$(queue_done)
echo "queue: $started_bg of $QUEUE_FILES complete when the app went to the background"
[ "$started_bg" -lt "$QUEUE_FILES" ] || fail "the queue was over before the app went to the background (its files are too fast)"
wait_for 300 queue_finished \
  || fail "the queue didn't finish in the background ($(queue_done) of $QUEUE_FILES complete)"
in_front && fail "the app came to the front during the queue"
notes > "$OUT/queue-notifications.txt"
echo "queue: all $QUEUE_FILES complete with the app in the background"
# The files themselves, under their own names, in the folder the app made: a download whose last
# step failed shows "Error · 100%" and keeps its `.mdm.part` (Android 16's MediaProvider refused
# replacing its resume state beside it in the shared storage).
dl_files > "$OUT/full-download-folder.txt"
cat "$OUT/full-download-folder.txt"
for n in $(seq "$QUEUE_FILES"); do
  in_downloads "queue$n.bin" || fail "queue$n.bin isn't in the Download folder under its name"
done
left=$(leftovers)
[ -z "$left" ] || fail "a finished download left its files in the Download folder: $left"
# Their resume states (in the app's own storage) went with them.
states > "$OUT/full-states.txt"
left=$(cat "$OUT/full-states.txt")
[ -z "$left" ] || fail "a finished download left its resume state in the app's storage: $left"
echo "queue: every file in $DL under its own name, nothing left beside them"
adb shell cmd statusbar expand-notifications
sleep 2
shot 09-queue-done-in-background
adb shell cmd statusbar collapse

# Browser settings opened alone, as Settings → Browser opens them (its search engine, home page,
# clear data): no page is made under them, so they never wait on WebView's start or a page's
# drawing (#3532). The browser hasn't been opened in this process yet: a page under the settings
# would start WebView in it (its library loaded, a page process started for the app).
browser_on() {
  adb shell dumpsys activity activities | grep -E 'mResumedActivity|topResumedActivity' \
    | grep -q "BrowserActivity"
}
app_on() { in_front && ! browser_on; }
webview_started() {
  local pid
  pid=$(adb shell pidof "$PKG" | tr -d '\r')
  adb logcat -d --pid "$pid" | grep -q "libwebviewchromium" \
    || adb logcat -d | grep -qE "webview:sandboxed_process.*$PKG"
}
echo "== Browser settings alone: no page under them"
adb logcat -c
adb shell am start -n "$PKG/$ACTIVITY" --es "$TEST" "show:browser-settings"
wait_for 30 browser_on || fail "Browser settings didn't open"
sleep 8
shot 10-browser-settings
if webview_started; then
  adb logcat -d | grep -E "libwebviewchromium|sandboxed_process|mdm-browser" | head -n 20 || true
  fail "Browser settings made a page under them: WebView started (above)"
fi
adb shell input keyevent KEYCODE_BACK
wait_for 15 app_on || fail "Back from Browser settings didn't return to MDM's screen"
echo "browser settings: shown alone, WebView not started; Back returned to MDM"

# The browser opened in a new process (#3532, #3266): WebView's start (its library, then its
# engine) runs once per process, on the main thread wherever the first page is made. Made in the
# browser screen's onCreate, it held the screen's first frame and the main thread for seconds
# after a phone started: a black page, then "isn't responding". Its library now loads in the
# background (BrowserStart, after the app's first frame), its files are read into memory there too
# (WebViewFiles: the main thread waited for the storage), and the page is made once WebView has
# started, after the screen has drawn. Fails if the library was loaded on the main thread as the
# browser opened, if a page was made before the start, or on an ANR.
echo "== the browser in a new process: WebView starts out of the screen's way"
adb shell am force-stop "$PKG"
adb shell am start -n "$PKG/$ACTIVITY" > /dev/null
wait_for 30 app_on || fail "MDM's screen didn't come back after a force-stop"
# Its first frame, then WebView's background part (2 s after it).
sleep 8
pid=$(adb shell pidof "$PKG" | tr -d '\r')
adb logcat -c
adb logcat -b events -c
adb shell am start -n "$PKG/$ACTIVITY" --ez com.misterdownloadmanager.android.OPEN_BROWSER true
wait_for 30 browser_on || fail "the browser didn't open"
webview_answered() { adb logcat -d | grep -qE "webview start \(whole\): (started|failed)"; }
wait_for 60 webview_answered || true
sleep 6
shot 10-browser-new-process
adb logcat -d -v threadtime | grep -E "WebViewFactory|webview start|page made before|Displayed $PKG" > "$OUT/browser-start-log.txt" || true
adb logcat -d -v threadtime | grep -F "webview files" >> "$OUT/browser-start-log.txt" || true
cat "$OUT/browser-start-log.txt"
# threadtime: date, time, pid, tid. The main thread's tid is the pid.
main_load=$(awk -v p="$pid" '$3 == p && $4 == p && /WebViewFactory/ && /Loading/' "$OUT/browser-start-log.txt")
[ -z "$main_load" ] || fail "WebView's library was loaded on the main thread as the browser opened: $main_load"
grep -qF "page made before WebView started" "$OUT/browser-start-log.txt" \
  && fail "the browser made a page before WebView started (its start ran on the main thread)"
adb logcat -d -b events | grep -F "am_anr" | grep -F "$PKG" && fail "the app wasn't responding as the browser opened"
grep -qE "webview start \(whole\): (started|failed)" "$OUT/browser-start-log.txt" \
  || fail "WebView's start was asked for and never answered (the page would wait for good)"
echo "browser in a new process: WebView's library not loaded on the main thread, the page made after its start, no ANR"

# A tab's first page, from a site slow to answer, on a dark phone (#3266, #3532): WebView draws the
# page's area plain black until the page comes. The browser keeps its own colour and a spinner there.
echo "== a slow site on a dark phone: the page's area isn't black while it's on its way"
adb shell cmd uimode night yes > /dev/null
SLOW_URL="http://10.0.2.2:8090/gen/1K/page.html?html=1&latency_ms=20000"
adb shell am start -n "$PKG/$ACTIVITY" --ez com.misterdownloadmanager.android.OPEN_BROWSER true \
  --es com.misterdownloadmanager.android.BROWSER_URL "$(device_arg "$SLOW_URL")"
slow_page_asked() { adb shell dumpsys window | grep -E "mCurrentFocus" | grep -qF BrowserActivity; }
wait_for 30 slow_page_asked || fail "the browser didn't open the slow page"
sleep 8
shot 10-browser-slow-page-dark
# The screen as raw pixels (width and height first, 4 bytes a pixel last): one in the page's area,
# left of its middle, where the spinner isn't.
pixel=$(adb exec-out screencap | python3 -c '
import struct, sys
raw = sys.stdin.buffer.read()
w, h = struct.unpack("<II", raw[:8])
at = len(raw) - w * h * 4 + ((h * 6 // 10) * w + w // 4) * 4
print(*raw[at:at + 3])')
adb shell cmd uimode night no > /dev/null
echo "the page's area while the site hasn't answered: rgb $pixel"
[ "$pixel" != "0 0 0" ] || fail "the page's area is black while the site hasn't answered"

# The phone's browser (BrowserActivity): it opens, and its ad blocker downloads EasyList and
# EasyPrivacy with MDM's engine and compiles them. Advisory: the lists come from easylist.to over
# the runner's network, which a test shouldn't fail on; the result is in the log either way
# (`the ad blocker: loaded in N ms (M rules compiled)`, or why the lists weren't downloaded).
echo "== the browser: it opens, and its block lists download (advisory)"
adb shell am start -n "$PKG/$ACTIVITY" --ez com.misterdownloadmanager.android.OPEN_BROWSER true
lists=""
for _ in $(seq 1 60); do
  lists=$(adb logcat -d | grep -E "the ad blocker: loaded in .* \([1-9][0-9]* rules compiled\)" | tail -n 1 || true)
  [ -n "$lists" ] && break
  sleep 2
done
shot 10-browser
adb logcat -d | grep -E "mdm-browser|the ad blocker" > "$OUT/browser-log.txt" || true
if [ -n "$lists" ]; then
  echo "browser: block lists downloaded and compiled: ${lists#*: }"
else
  echo "note: the block lists didn't load within 120 s (see browser-log.txt)"
fi
adb shell am start -n "$PKG/$ACTIVITY"
sleep 2

# A download another app hands over (#2173, HandedDownload.kt, crates/app/src/android/handed.rs): a
# browser whose download app is MDM starts it with the file's address and what it knows of the
# request. Add a link's sheet opens, filled in; nothing starts, and nothing is in the list, before
# Start download.
echo "== a browser's downloads handed to MDM: listed where browsers look, and nowhere else"
# Android's whole answer to each question is in handed-listed.txt. `offers <what> <MDM's activity, or
# nothing> <the question>`: the activities of MDM's in it are exactly that. For a web address with no
# type Android names the default browser alone (here Chrome), unless it is asked for every browser
# (131072, MATCH_ALL); a tapped link is asked about with 65536 (MATCH_DEFAULT_ONLY).
: > "$OUT/handed-listed.txt"
offers() {
  local what=$1 want=$2 answer got
  shift 2
  answer=$(adb shell cmd package query-activities --brief "$@" -a android.intent.action.VIEW | tr -d '\r')
  printf '== %s\n%s\n' "$what" "$answer" | tee -a "$OUT/handed-listed.txt"
  grep -qF "/" <<< "$answer" || fail "$what: Android named no app at all"
  got=$(grep -F "$PKG/" <<< "$answer" | sed 's/^ *//' || true)
  [ "$got" = "$want" ] || fail "$what offers MDM as: ${got:-nothing} (not: ${want:-nothing})"
}
offers "Kiwi's question (its address, no type)" "$PKG/$ACTIVITY" -d http://test.com/file.rar
offers "Firefox's question (the file's type)" "$PKG/com.misterdownloadmanager.android.DownloadLink" \
  -c android.intent.category.BROWSABLE -d http://test.example/file.rar -t application/octet-stream
offers "a file's link, no type" "" -d http://test.example/file.rar
offers "a file's link, tapped" "" --query-flags 65536 -c android.intent.category.BROWSABLE -d http://test.example/file.rar
offers "a page's link, tapped" "" --query-flags 65536 -c android.intent.category.BROWSABLE -d https://test.example/
offers "Kiwi's address, tapped as a link" "" --query-flags 65536 -c android.intent.category.BROWSABLE -d http://test.com/file.rar
offers "a page's link, every browser" "$PKG/$ACTIVITY" --query-flags 131072 -d https://test.example/

LINK=com.misterdownloadmanager.android.DownloadLink
HAND_LOG="another app's download: asked about, with"
handed_said() { app_log | grep -cF "$HAND_LOG $1" || true; }
handed_says() { [ "$(handed_said "$1")" -ge "$2" ]; }
# Nothing named `handed-` is in the list or the Download folder.
handed_nothing_added() {
  as_app cat "$APPDATA/downloads.json" > "$OUT/handed-list.json"
  python3 -I -c '
import json, sys
sys.exit(any("handed-" in json.dumps(i) for i in json.load(open(sys.argv[1], encoding="utf-8"))["items"]))' "$OUT/handed-list.json" \
    && ! dl_files | grep -q "/handed-"
}
view() { adb shell am start -a android.intent.action.VIEW "$@" > /dev/null; }

echo "== a download with only its name (no type, as Kiwi and Vivaldi send one)"
FILE="http://10.0.2.2:8090/gen/2M/handed-1.bin"
view -n "$PKG/$ACTIVITY" -d "$FILE" --es android.intent.extra.TEXT "$FILE" \
  --es com.android.extra.filename "$(device_arg "../handed-named.bin")" --es title handed-named.bin --es filename handed-named.bin
wait_for 30 handed_says '["a name"]' 1 || fail "a download handed over with its name wasn't asked about"
wait_for 20 app_on || fail "a download handed over opened MDM's browser"
sleep 4
shot 10-handed-name
handed_nothing_added || fail "a download handed over started, or was added, by itself"
adb shell input keyevent KEYCODE_BACK
sleep 2

echo "== a download with its cookies, Referer and User-Agent, on a server that wants them"
GUARDED="http://10.0.2.2:8090/gen/2M/handed-2.bin?require_cookie=sid=handed1&require_referer=http://10.0.2.2:8090/list"
view -n "$PKG/$LINK" -t application/octet-stream -d "$(device_arg "$GUARDED")" --es extra_filename handed-whole.bin \
  --es extra_cookies "$(device_arg "sid=handed1; own=kept77")" --es extra_useragent "$(device_arg "Browser/1 (Android)")" \
  --es extra_referer "http://10.0.2.2:8090/list?page=1"
wait_for 30 handed_says '["a name", "a Referer", "a User-Agent", "cookies"]' 1 || fail "a download handed over with its request wasn't asked about"
sleep 4
shot 10-handed-request
handed_nothing_added || fail "a download handed over with its request started, or was added, by itself"
tap_sheet_start
handed_done() { in_downloads handed-whole.bin; }
wait_for 60 handed_done || { shot failed-handed; fail "Start download didn't download it with its cookies and Referer"; }
sleep 2

echo "== headers in an array; then parts too long, on two lines, and addresses that aren't the web's"
view -n "$PKG/$LINK" -t application/zip -d "http://10.0.2.2:8090/gen/2M/handed-3.zip" \
  --esa headers "$(device_arg "Cookie,sid=handed1,Referer,http://10.0.2.2:8090/list,Range,bytes=1-")"
wait_for 30 handed_says '["a Referer", "cookies"]' 1 || fail "headers handed over in an array weren't read"
adb shell input keyevent KEYCODE_BACK
sleep 2
view -n "$PKG/$LINK" -t application/zip -d "http://10.0.2.2:8090/gen/2M/handed-4.zip" \
  --es extra_filename "$(printf 'n%.0s' $(seq 1025))" --es extra_cookies "$(printf 'c%.0s' $(seq 32769))" \
  --es extra_useragent "$(device_arg $'Browser/1\r\nX-Other: 1')" --es extra_referer "file:///sdcard/a"
wait_for 30 handed_says '[]' 1 || fail "parts too long or on two lines weren't left out"
sleep 3
shot 10-handed-parts-left-out
adb shell input keyevent KEYCODE_BACK
sleep 2
asked=$(handed_said "")
# Android 13 and later may refuse the start itself: no filter of MDM's takes these.
for address in "ftp://10.0.2.2/handed-5.zip" "javascript:handed" "file:///sdcard/handed-6.zip"; do
  view -n "$PKG/$LINK" -t application/zip -d "$(device_arg "$address")" --es filename handed-5.zip || true
done
sleep 4
[ "$(handed_said "")" = "$asked" ] || fail "an address that isn't the web's was taken as a download"
# Back to an empty screen: a sheet an ftp address opened (as a shared one does) closes.
adb shell input keyevent KEYCODE_BACK
sleep 2
# No value of what was handed over is in the app's log.
if app_log | grep -nE "kept77|Browser/1|list\?page"; then fail "what another app handed over is in the log (above)"; fi

echo "== a page's link (no type, no file name) still opens in the browser"
view -n "$PKG/$ACTIVITY" -d "http://10.0.2.2:8090/gen/1K/handed-page.html?html=1" --es title "handed"
wait_for 30 browser_on || fail "a page's link didn't open in MDM's browser"
[ "$(handed_said "")" = "$asked" ] || fail "a page's link was taken as a download"
adb shell am start -n "$PKG/$ACTIVITY" > /dev/null
wait_for 20 app_on || fail "MDM's screen didn't come back"
sleep 2
echo "handed over: asked about each time, started only on Start download, with its cookies and Referer; nothing of it logged"

# Click'n'Load in the browser (crates/cnl, ClickNLoad.kt): a link site's page posts its links to
# 127.0.0.1:9666; the browser hands them to MDM, no port opened. Off, nothing is taken. On (the
# setting written into the app's list, the app stopped), the site is asked about, Allow opens Link
# grabber with the links, and nothing is downloaded or added; Back returns to the page.
CNL_URL="http://10.0.2.2:8090/clicknload"
cnl_page() {
  adb shell am start -n "$PKG/$ACTIVITY" --ez com.misterdownloadmanager.android.OPEN_BROWSER true \
    --es com.misterdownloadmanager.android.BROWSER_URL "$(device_arg "$CNL_URL")" > /dev/null
  wait_for 60 view_there "Click'n'Load, fetch"
}
# How many lines of the app's log say `$1`.
cnl_said() { app_log | grep -cF "Click'n'Load: $1" || true; }
cnl_says() { [ "$(cnl_said "$1")" -ge "$2" ]; }
cnl_turn_on() {
  adb shell am force-stop "$PKG"
  as_app cat "$APPDATA/downloads.json" > "$OUT/.list.json"
  python3 -I -c '
import json, sys
d = json.load(open(sys.argv[1], encoding="utf-8"))
d["settings"]["cnl_on"] = True
json.dump(d, open(sys.argv[1], "w", encoding="utf-8"))' "$OUT/.list.json"
  adb push "$OUT/.list.json" /data/local/tmp/mdm-list.json > /dev/null
  adb shell chmod 644 /data/local/tmp/mdm-list.json
  as_app cp /data/local/tmp/mdm-list.json "$APPDATA/downloads.json"
  rm -f "$OUT/.list.json"
  adb shell am start -W -n "$PKG/$ACTIVITY" > /dev/null
  wait_for 30 app_on || fail "MDM's screen didn't come back with Click'n'Load turned on"
  sleep 5
}
# Nothing listens on port 9666 (25C2 in /proc/net/tcp, 0A: listening), for any app of the phone.
no_cnl_port() {
  local sockets
  sockets=$(adb shell cat /proc/net/tcp /proc/net/tcp6)
  grep -q "local_address" <<< "$sockets" || fail "the phone's sockets can't be read"
  ! grep -qE ":25C2 [0-9A-F]+:0000 0A" <<< "$sockets"
}
echo "== Click'n'Load, off: a page's button brings nothing to MDM"
cnl_page || fail "the browser didn't show the page with Click'n'Load buttons"
tap_view "Click'n'Load"
sleep 6
browser_on || fail "Click'n'Load is off, and a page's button brought MDM in front"
[ "$(cnl_said "")" = 0 ] || fail "Click'n'Load is off, and MDM took a page's links"

echo "== Click'n'Load, on: asked about the site, then Link grabber"
cnl_turn_on
no_cnl_port || fail "something listens on port 9666: MDM must open no port for Click'n'Load on a phone"
cnl_page || fail "the browser didn't show the page with Click'n'Load buttons (turned on)"
tap_view "Click'n'Load"
wait_for 20 cnl_says "3 links from a page" 1 || { shot failed-clicknload; fail "the encrypted form's links didn't reach MDM"; }
wait_for 20 app_on || fail "MDM didn't come in front to ask about the site"
sleep 3
shot 10-clicknload-asks
[ "$(cnl_said "3 links to Link grabber")" = 0 ] || fail "the links went to Link grabber before the site was allowed"
tap_sheet_main
wait_for 20 cnl_says "3 links to Link grabber" 1 || { shot failed-clicknload; fail "Allow didn't send the links to Link grabber"; }
sleep 3
shot 10-clicknload-link-grabber
adb shell input keyevent KEYCODE_BACK
wait_for 20 browser_on || fail "Back from Link grabber didn't return to the page"
# Allowed now, and within the minute: the page can't bring MDM in front again by itself.
for button in "Click'n'Load, from a script" "Click'n'Load, fetch" "Click'n'Load, XMLHttpRequest"; do
  before=$(cnl_said "1 links from a page")
  tap_view "$button" || fail "no button \"$button\" on the page"
  wait_for 20 cnl_says "1 links from a page" $((before + 1)) || { shot failed-clicknload; fail "\"$button\" didn't reach MDM"; }
  browser_on || fail "\"$button\" brought MDM in front twice in a minute"
done
wait_for 20 view_there "success" || { shot failed-clicknload; fail "the page's XMLHttpRequest got no answer"; }
shot 10-clicknload-again
tap_view "Click'n'Load, broken"
wait_for 20 view_there "failed: the links can't be read" || { shot failed-clicknload; fail "links that can't be read weren't answered"; }
shot 10-clicknload-unreadable
adb shell am start -n "$PKG/$ACTIVITY" > /dev/null
wait_for 30 cnl_says "1 links to Link grabber" 3 || fail "the links that waited didn't reach Link grabber"
sleep 2
shot 10-clicknload-waited
# Nothing was looked up, downloaded or added by any of it.
as_app cat "$APPDATA/downloads.json" > "$OUT/clicknload-list.json"
if python3 -I -c '
import json, sys
sys.exit(not any("files.example" in json.dumps(i) for i in json.load(open(sys.argv[1], encoding="utf-8"))["items"]))' "$OUT/clicknload-list.json"; then
  fail "Click'n'Load added a download nobody chose"
fi
no_cnl_port || fail "something listens on port 9666 after Click'n'Load"
adb shell input keyevent KEYCODE_BACK
sleep 2
echo "Click'n'Load: a form, a script's submit, fetch and XMLHttpRequest taken; the site asked about once; nothing added, no port open"

app_log > "$OUT/full-app.log"
adb logcat -d > "$OUT/full-logcat.txt" || true
no_crash full
# No desktop window may be drawn on the phone (phone.rs desktop_window): every screen the test
# opened is built from the phone's own parts. The line is in the app's log, not logcat.
app_log > "$OUT/full-guard.log"
if grep -F "desktop window on the phone:" "$OUT/full-guard.log"; then
  fail "a desktop window was drawn on the phone (above)"
fi
uninstall_app full

# The full edition updates itself (selfupdate.rs, SelfUpdate.kt): an older build finds a newer one
# on a test server on this computer's 127.0.0.1 (update-steps.sh), as a person meets it. What
# another key signed is refused; then the consent, Android's permission page (left once without
# the permission), a download that runs, Android's own question (refused once), and the new
# version with the list, the settings and that download kept. MDM's buttons are pressed on the
# screen, Android's found by their words.
echo "== the full edition updates itself"
update_server_start "$FULL_APK"
adb install -r "$UPDATE_DIR/older.apk"
adb shell pm grant "$PKG" android.permission.POST_NOTIFICATIONS || true
printf '{"next_id":1,"items":[],"settings":{"language":"en","language_asked":true,"helpers_asked":true,"extension_never_ask":true,"show_progress":false,"cnl_on":true,"update_check":false}}' > "$OUT/.seed.json"
adb push "$OUT/.seed.json" /data/local/tmp/mdm-seed.json > /dev/null
rm -f "$OUT/.seed.json"
adb shell chmod 644 /data/local/tmp/mdm-seed.json
as_app mkdir -p files/mdm
as_app cp /data/local/tmp/mdm-seed.json files/mdm/downloads.json
adb shell am start -W -n "$PKG/$ACTIVITY"
wait_for 60 first_frame_drawn || fail "the older build drew no first frame"
sleep 8
older=$(version_code)
read -r newer newer_name < "$UPDATE_DIR/version"
echo "installed: $older; on the server: $newer ($newer_name)"
[ "$older" -lt "$newer" ] || fail "the older build isn't older ($older, $newer)"
adb shell am start -n "$PKG/$ACTIVITY" --es "$TEST" "$(device_arg "http://10.0.2.2:8090/gen/1M/before-update.bin")"
wait_for 60 in_downloads before-update.bin || fail "the download before the update didn't finish"

# The page's main button; on a network Android calls metered, its question answered too.
stage_file_gone_apk() { ! as_app ls files/mdm/updates | grep -q "\.apk"; }
# Twice: after Android's question was refused, and in the new version.
update_resumed() { [ "$(app_log | grep -c "the update is over: 1 download(s) go on")" -ge 2 ]; }
update_go() {
  tap_sheet_main
  asked_or_going() { stage_is 'Metered*' || stage_is Downloading || stage_is Checking || stage_is Permission || stage_is 'Failed*'; }
  wait_for 60 asked_or_going || fail "the update didn't start (it is at \"$(update_stage)\")"
  if stage_is 'Metered*'; then
    sleep 2
    shot 20-update-metered
    tap_sheet_main
  fi
}
echo "-- signed with another key: refused before Android is asked"
update_open stranger
shot 20-update-offered
tap_sheet_main
stage_wait Consent
shot 20-update-consent
update_go
stage_wait 'Failed(OtherSigner)' 180
shot 20-update-other-signer
[ -z "$(as_app ls files/mdm/updates | tr -d '\r' | grep -v '^state.json$' || true)" ] || fail "the refused APK is still there"
[ "$(version_code)" = "$older" ] || fail "the build signed with another key went in"
# Close, then the page left.
tap_sheet_main
sleep 1
adb shell input keyevent KEYCODE_BACK
sleep 2

echo "-- the newer build, with a download running"
adb shell am start -n "$PKG/$ACTIVITY" --es "$TEST" "$(device_arg "http://10.0.2.2:8090/gen/24M/through-update.bin?rate=64K&max_conns=1")"
sleep 5
update_open newer
update_go
stage_wait Permission 180
shot 21-update-permission
tap_sheet_main
wait_for 30 settings_in_front || fail "Android's page for installing unknown apps didn't open"
sleep 2
shot 21-update-android-permission
# Back without it: what to do is said.
adb shell input keyevent KEYCODE_BACK
stage_wait NotAllowed 30
shot 21-update-not-allowed
tap_sheet_main
allow_source
shot 21-update-android-allowed
# Back with it: the app goes on by itself (in a new process where Android ended it).
if settings_in_front; then adb shell input keyevent KEYCODE_BACK; fi
if ! wait_for 20 mdm_in_front; then
  echo "Android ended the app as it was allowed: opened again"
  adb shell am start -W -n "$PKG/$ACTIVITY"
fi
stage_wait Running 60
shot 22-update-downloads-run
# Install now, the button at the start.
tap_sheet_main rtl
stage_wait Installing 60
wait_for 60 view_there Update || { shot failed-update-question; fail "Android's question didn't come"; }
shot 22-update-android-asks
update_log | grep -q "1 download(s) and 0 queue(s) paused for it" || fail "the running download wasn't paused for the install"
tap_view Cancel || fail "no Cancel in Android's question"
stage_wait 'Failed(Cancelled)' 30
shot 22-update-cancelled
update_log | grep -q "the update is over: 1 download(s) go on" || fail "the download didn't go on after Android's question was refused"
# Try again: no second download of the APK, the same choice, then yes.
tap_sheet_main
stage_wait Running 30
tap_sheet_main rtl
wait_for 60 view_there Update || { shot failed-update-question; fail "Android's question didn't come again"; }
[ "$(grep -c "GET /newer/.*\.apk" "$OUT/update-server.log" || true)" -ge 1 ] || fail "the APK never came from the test server"
tap_view Update || fail "no Update in Android's question"
updated() { [ "$(version_code)" = "$newer" ]; }
wait_for 180 updated || { shot failed-update; fail "the new version didn't go in ($(version_code), not $newer)"; }
told() { notes | grep -q "was updated to version"; }
wait_for 30 told || fail "nothing said that the app was updated"
notes | grep "was updated to version" | tee "$OUT/update-notice.txt"
wait_for 30 stage_file_gone_apk || fail "the update's APK is still there after it"
adb shell am start -W -n "$PKG/$ACTIVITY"
said_updated() { update_log | grep -q "updated from .* to $newer_name"; }
wait_for 60 said_updated || fail "the new version didn't say it was updated"
sleep 1
shot 23-updated
wait_for 60 update_resumed || fail "the download paused for the update didn't go on in the new version"
sleep 5
as_app cat "$APPDATA/downloads.json" > "$OUT/update-list.json"
python3 -I -c '
import json, sys
d = json.load(open(sys.argv[1], encoding="utf-8"))
names = json.dumps(d["items"])
assert "before-update.bin" in names and "through-update.bin" in names, "the list lost a download"
assert d["settings"].get("cnl_on") is True, "a setting was lost"' "$OUT/update-list.json" || fail "the list or the settings weren't kept"
wait_for 420 in_downloads through-update.bin || fail "the download that ran through the update didn't finish"
size=$(adb shell stat -c %s "$(dl_files | grep -F /through-update.bin | head -n 1)" | tr -d '\r')
[ "$size" = 25165824 ] || fail "the download that ran through the update is $size bytes, not 25165824"
app_log > "$OUT/update-app.log"
adb logcat -d > "$OUT/update-logcat.txt" || true
no_crash update
echo "update: $older to $newer_name, its list, settings and running download kept; another key's build refused"
uninstall_app full
adb reverse --remove "tcp:$UPDATE_PORT" || true
update_server_stop
adb shell rm -f "$DL/before-update.bin" "$DL/through-update.bin" || true

echo "== the Play edition holds no updater"
python3 -I "$UPDATE_LAB" no-updater "$FULL_APK" "$PLAY_APK" || fail "the Play edition isn't free of the updater (above)"

echo "== the Play edition: YouTube addresses refused, however they come in"
adb install -r "$PLAY_APK"
adb shell pm grant "$PKG" android.permission.POST_NOTIFICATIONS || true
adb shell am start -W -n "$PKG/$ACTIVITY"
wait_for 60 app_running || fail "the Play edition didn't start"
started=$SECONDS
first_start play
left=$((15 - (SECONDS - started)))
[ "$left" -le 0 ] || sleep "$left"
# The test extra, a Share of a text with the link, a link opened with MDM (with its type, as a
# browser hands a download over): three refusals, each said, nothing downloaded.
adb shell am start -n "$PKG/$ACTIVITY" --es "$TEST" "$(device_arg "https://www.youtube.com/watch?v=aqz-KE-bpKQ")"
adb shell am start -n "$PKG/$ACTIVITY" -a android.intent.action.SEND -t text/plain \
  --es android.intent.extra.TEXT "$(device_arg "Look at this https://youtu.be/aqz-KE-bpKQ")"
adb shell am start -n "$PKG/$ACTIVITY" -a android.intent.action.VIEW -t video/mp4 \
  -d "$(device_arg "https://rr1---sn-test.googlevideo.com/videoplayback?id=1")"
wait_for 30 refused_all \
  || fail "the Play edition didn't refuse every YouTube address ($(refusals) of 3 refused)"
sleep 2
shot 10-play-refuses-youtube
notes > "$OUT/play-notifications.txt"
[ -s "$OUT/play-notifications.txt" ] && fail "the Play edition started a download for YouTube"

echo "== the Play edition: downloads reach their names, in a folder it makes and one it found"
# A folder another app made before (as a person's phone has them): the PDF goes into it. The
# MP3's folder (Music) isn't there: the app makes it.
adb shell rm -rf "$DL/Music" "$DL/Documents"
adb shell mkdir -p "$DL/Documents"
adb shell am start -n "$PKG/$ACTIVITY" --es "$TEST" "$(device_arg "http://10.0.2.2:8090/gen/6M/play-tune.mp3?rate=1M")"
adb shell am start -n "$PKG/$ACTIVITY" --es "$TEST" "$(device_arg "http://10.0.2.2:8090/gen/3M/play-report.pdf?rate=1M")"
play_done() { in_downloads play-tune.mp3 && in_downloads play-report.pdf; }
if ! wait_for 120 play_done; then
  dl_files > "$OUT/play-download-folder.txt"
  fail "the Play edition's downloads didn't reach their names: $(tr '\n' ' ' < "$OUT/play-download-folder.txt")"
fi
dl_files > "$OUT/play-download-folder.txt"
cat "$OUT/play-download-folder.txt"
grep -q "^$DL/Music/play-tune\.mp3\$" "$OUT/play-download-folder.txt" \
  || fail "the MP3 isn't in the Music folder the app made"
grep -q "^$DL/Documents/play-report\.pdf\$" "$OUT/play-download-folder.txt" \
  || fail "the PDF isn't in the Documents folder another app made"
left=$(leftovers)
[ -z "$left" ] || fail "a finished download left its files in the Download folder: $left"
left=$(states)
[ -z "$left" ] || fail "a finished download left its resume state in the app's storage: $left"
echo "play: both downloads under their names, nothing left beside them or in the app's storage"
shot 11-play-downloads-done

echo "== the Play edition: a video, merged and made an MP3 by the APK's own ffmpeg"
# Its yt-dlp (the APK's) looks the HLS stream up; MDM downloads its picture and its sound; the
# APK's ffmpeg merges them into an MP4 (as on the desktop: yt-dlp's merger), then makes the sound
# of a second download an MP3 (yt-dlp's ExtractAudio: decoding AAC, encoding with LAME).
adb shell am start -n "$PKG/$ACTIVITY"
sleep 2
video_pick merge audio:false
wait_for 180 merged_there \
  || { dl_files > "$OUT/video-download-folder.txt"; fail "the merged video wasn't in the Download folder alone, its parts gone, in 180 s (video-download-folder.txt)"; }
merged=$(video_file "smoke video merge" mp4)
dl_files > "$OUT/video-download-folder.txt"
adb pull "$merged" "$OUT/video-merged.mp4" > /dev/null
got=$(codecs_of "$OUT/video-merged.mp4")
echo "video: $merged: $got"
[ "$got" = "h264,aac" ] || fail "the merged video holds $got, not h264,aac"
video_pick mp3 audio:true:mp3
wait_for 180 mp3_there \
  || { dl_files > "$OUT/video-download-folder.txt"; fail "the MP3 wasn't in the Download folder alone, its source gone, in 180 s (video-download-folder.txt)"; }
mp3=$(video_file "smoke video mp3" mp3)
dl_files > "$OUT/video-download-folder.txt"
adb pull "$mp3" "$OUT/video-sound.mp3" > /dev/null
got=$(codecs_of "$OUT/video-sound.mp3")
echo "video: $mp3: $got"
[ "$got" = "mp3" ] || fail "the sound holds $got, not mp3"
app_log | grep -iE "ffmpeg|merg" > "$OUT/video-ffmpeg-log.txt" || true
shot 12-play-video-done

echo "== the Play edition: no Click'n'Load, even with the setting on (imported from another MDM)"
cnl_turn_on
cnl_page || fail "the Play edition's browser didn't show the page with Click'n'Load buttons"
tap_view "Click'n'Load"
sleep 6
browser_on || fail "the Play edition came in front for a page's Click'n'Load"
[ "$(cnl_said "")" = 0 ] || fail "the Play edition took a page's Click'n'Load"
adb shell am start -n "$PKG/$ACTIVITY" > /dev/null
sleep 2
app_log > "$OUT/play-app.log"
adb logcat -d > "$OUT/play-logcat.txt" || true
if grep -F "desktop window on the phone:" "$OUT/play-app.log"; then
  fail "a desktop window was drawn on the phone (above)"
fi
adb shell pidof "$PKG" >/dev/null || fail "the Play edition ended"
no_crash play
uninstall_app play
echo "smoke test passed"
