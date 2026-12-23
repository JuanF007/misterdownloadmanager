# What the emulator's scripts share (tools/android/smoke.sh, tools/shots/android.sh), sourced by
# them: every adb call bounded, waits that say what they waited for, and MDM's transfer job.
#
# Every adb call has its own bound (#2547): an emulator whose system stops answering once made a
# step wait until its 40 minutes ran out, with nothing said of where. A call that runs past its
# bound now fails the run at once, naming the call, and keeps what the device was doing then in
# $OUT/hung-*.txt: its processes with their state (`D`, waiting in the kernel), the activities,
# MDM's jobs, and the end of its log.
#
# Needs $PKG (the app's package) and $OUT (the evidence folder) set by the script.

ADB_BIN=$(command -v adb) || { echo "FAIL: no adb on the PATH" >&2; exit 1; }
# Seconds an adb call may take: an install (an APK of 100 MB and more), then any other.
ADB_INSTALL_BOUND=300
ADB_BOUND=120

# A hang ends the whole script, also from inside `$(...)`: there it stops only the subshell, so
# the script is told too. Its EXIT trap (the evidence) runs as for any failure.
trap 'exit 1' TERM

adb() {
  local bound=$ADB_BOUND start=$SECONDS status
  case "${1:-}" in
    install | uninstall) bound=$ADB_INSTALL_BOUND ;;
  esac
  timeout --kill-after=10 "$bound" "$ADB_BIN" "$@" && return 0
  status=$?
  # timeout's own codes: 124 (ran past its bound), 137 (killed after it). Before the bound, they are
  # the device's: 137 is also a command that was killed there.
  if { [ "$status" -ne 124 ] && [ "$status" -ne 137 ]; } || [ $((SECONDS - start)) -lt "$bound" ]; then
    return "$status"
  fi
  echo "FAIL: \`adb $*\` didn't finish in $bound s (the device's state: $OUT/hung-*.txt)" >&2
  device_state "adb $*"
  kill -s TERM $$
  exit 1
}

# What the device is doing now, into $OUT/hung-<n>.txt (`$1`: what was waited for). Each look
# has its own bound too, outside `adb` (no look may hang this).
device_state() {
  local file n=1
  while [ -e "$OUT/hung-$n.txt" ]; do n=$((n + 1)); done
  file="$OUT/hung-$n.txt"
  {
    echo "== waited for: $1"
    date -u
    echo "-- devices"
    timeout 20 "$ADB_BIN" devices -l
    echo "-- boot completed, system_server"
    timeout 20 "$ADB_BIN" shell getprop sys.boot_completed
    timeout 20 "$ADB_BIN" shell pidof system_server
    echo "-- processes (S: R running, S sleeping, D waiting in the kernel)"
    timeout 30 "$ADB_BIN" shell ps -A -o PID,PPID,USER,S,WCHAN,TIME,NAME
    echo "-- activities"
    timeout 30 "$ADB_BIN" shell dumpsys activity activities | grep -E 'mResumedActivity|topResumedActivity|mFocusedApp|ActivityRecord'
    echo "-- the app's processes"
    timeout 30 "$ADB_BIN" shell dumpsys activity processes "$PKG"
    echo "-- the app's jobs"
    timeout 30 "$ADB_BIN" shell dumpsys jobscheduler "$PKG"
    echo "-- the log's end"
    timeout 60 "$ADB_BIN" logcat -b all -d -t 4000
  } > "$file" 2>&1
  echo "the device's state when it hung: $file" >&2
}

wait_for() { # seconds, then a command that must succeed
  local left=$1
  shift
  until "$@"; do
    left=$((left - 1))
    [ "$left" -gt 0 ] || return 1
    sleep 1
  done
}

# MDM's transfer job (a user-initiated data transfer job, TransferJob) runs while a download
# does and stays for a few seconds after the last one (IDLE_AFTER in
# crates/app/src/android/notices.rs). Only a registered job's own line counts
# (`JOB #u0a192/1: 3e8d627 <package>/<service>`): the same dump lists the job's history too, which
# names it long after it ended (CI run 46255814918). (Read whole first: `grep -q` ending the
# pipe early would fail it under pipefail.)
transfer_job() {
  local jobs
  jobs=$(adb shell dumpsys jobscheduler "$PKG")
  grep -qE "^ *JOB #[^ ]+: [0-9a-f]+ ${PKG//./\\.}/com\\.misterdownloadmanager\\.android\\.TransferJob" <<< "$jobs"
}
no_transfer_job() { ! transfer_job; }

# The phone's home screen now: its package, as Android resolves Home (`resolve-activity --brief`
# ends with `package/activity`; the activity's name is written in full there, shortened in
# dumpsys, so the package is what's compared). Asked at each look, never kept: right after the
# boot, Home is first the setup's own activity (com.google.android.googlesdksetup), then the
# launcher, and a package kept from the first look never came in front again (CI run 49004401643).
home_package() {
  local home
  home=$(adb shell cmd package resolve-activity --brief -a android.intent.action.MAIN \
    -c android.intent.category.HOME | tr -d '\r' | tail -n 1)
  case "$home" in
    */*) printf '%s\n' "${home%%/*}" ;;
    *) return 1 ;;
  esac
}

# The activity Android has in front (its `topResumedActivity` and `mResumedActivity` lines).
top_resumed() {
  adb shell dumpsys activity activities | grep -E 'mResumedActivity|topResumedActivity' || true
}

# The home screen is the activity in front, and `$PKG` isn't. Read whole first: `grep -q` ending
# the pipe early would fail it under pipefail.
home_in_front() {
  local home top
  home=$(home_package) || return 1
  top=$(top_resumed)
  grep -qF " $home/" <<< "$top" && ! grep -qF " $PKG/" <<< "$top"
}

# An app that stopped responding before the test began. The emulator's runner presses Menu
# (`input keyevent 82`) as soon as the emulator says it has booted; Pixel Launcher, which had no
# window yet to take the key, was reported as not responding 5 s later (the events log's
# `am_anr ... Input dispatching timed out (Application does not have a focused window)`), and its
# "isn't responding" dialog came up about 10 s after that, over the app's first steps. The test's
# first Home closed the dialog, which ends the launcher ("user request after error"). Android,
# its home activity gone, put the app back in front for half a second until a new launcher
# started, and the look after Home fell in that half second (CI runs 48938658326 and 48999091729,
# Android 14). So such an app is settled first: once Android is done with its ANR (the dialog is
# up, or the process has ended), Home closes the dialog and the old process ends; then the test
# starts from the home screen in front, run by a launcher that answers.
# `anr_pids`: "pid package" of every ANR in the events log but the app's own (`$1`).
anr_pids() {
  adb logcat -d -b events 2>/dev/null | tr -d '\r' \
    | sed -nE 's/.* am_anr *: \[[0-9]+,([0-9]+),([^,]+),.*/\1 \2/p' \
    | awk -v own="$1" '$2 != own' | sort -u || true
}
running_pid() { # pid package: that process of the package is still there
  local pids
  pids=$(adb shell pidof "$2" | tr -d '\r') || return 1
  grep -qw "$1" <<< "$pids"
}
anr_dialog_up() { # package
  local windows
  windows=$(adb shell dumpsys window windows)
  grep -qF "Application Not Responding: $1" <<< "$windows"
}
anr_handled() { anr_dialog_up "$2" || ! running_pid "$1" "$2"; }
anr_ended() { ! anr_dialog_up "$2" && ! running_pid "$1" "$2"; }
# Then Home, and the home screen in front.
settle_home() {
  local pid pkg
  while read -r pid pkg; do
    [ -n "$pid" ] || continue
    echo "== $pkg (pid $pid) stopped responding before the test began: its dialog closed first"
    adb logcat -d -b events | grep -F "am_anr" > "$OUT/settle-anr.txt" || true
    wait_for 60 anr_handled "$pid" "$pkg" || {
      echo "FAIL: Android wasn't done with $pkg's ANR 60 s later (see settle-anr.txt)" >&2
      return 1
    }
    if running_pid "$pid" "$pkg"; then
      adb shell input keyevent KEYCODE_HOME
    fi
    wait_for 30 anr_ended "$pid" "$pkg" || {
      echo "FAIL: $pkg (pid $pid) or its dialog is still there 30 s after Home (see settle-anr.txt)" >&2
      return 1
    }
  done <<< "$(anr_pids "$PKG")"
  adb shell input keyevent KEYCODE_HOME
  wait_for 30 home_in_front || {
    top_resumed > "$OUT/settle-top-activity.txt"
    echo "FAIL: the home screen ($(home_package || echo none resolved)) isn't in front 30 s after Home, before the test (see settle-top-activity.txt)" >&2
    return 1
  }
}

# The middle ("x y") of the first view on screen whose text is `$1`, as uiautomator reads it: a
# button of a page in the browser, or of the browser itself. MDM's own screen is one view to
# uiautomator (its rows are read by TalkBack only). Fails when there is none.
# uiautomator can crash as it closes, its file written (Android 14: "Bad file descriptor", then
# exit code 137), so a file of this look's own is the answer, not how the tool ended.
view_at() {
  adb shell "rm -f /sdcard/mdm-views.xml; uiautomator dump /sdcard/mdm-views.xml" > /dev/null 2>&1 || true
  adb exec-out cat /sdcard/mdm-views.xml | python3 -I -c '
import re, sys
import xml.etree.ElementTree as tree
try:
    views = tree.fromstring(sys.stdin.buffer.read())
except tree.ParseError:  # no file, or half of one
    sys.exit(1)
for n in views.iter("node"):
    if sys.argv[1] in (n.get("text"), n.get("content-desc")):
        l, t, r, b = map(int, re.findall(r"-?\d+", n.get("bounds")))
        if r > l and b > t:
            print((l + r) // 2, (t + b) // 2)
            sys.exit(0)
sys.exit(1)' "$1"
}
view_there() { view_at "$1" > /dev/null; }
tap_view() {
  local at
  at=$(view_at "$1") || return 1
  # shellcheck disable=SC2086  # two numbers
  adb shell input tap $at
}

# The main button of a sheet of MDM's own (the last one across its foot): three quarters across
# the screen, 76 dp above its end. That is inside the button (48 dp tall, 16 dp from the foot)
# over the thin navigation bar (24 dp) and over the three buttons' (48 dp) alike.
# `$1` = rtl: a quarter across (the interface reads from the right).
tap_sheet_main() {
  local w h dpi across=3
  [ "${1:-}" = rtl ] && across=1
  read -r w h < <(adb shell wm size | tr -d '\r' | sed -n 's/.*: \([0-9]*\)x\([0-9]*\)$/\1 \2/p' | tail -n 1)
  dpi=$(adb shell wm density | tr -d '\r' | sed -n 's/.*: \([0-9]*\)$/\1/p' | tail -n 1)
  adb shell input tap $((w * across / 4)) $((h - ${2:-76} * dpi / 160))
}

# Start download on Add a link's sheet, whose foot has two buttons, one above the other (Download
# later is the last): 150 dp above the screen's end, inside it over either navigation bar.
tap_sheet_start() { tap_sheet_main ltr 150; }
