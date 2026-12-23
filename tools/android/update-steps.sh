# The Android updater's steps on an emulator, shared by the smoke test (tools/android/smoke.sh)
# and the phone's pictures (tools/shots/android.sh), which source it after device.sh.
#
# The full debug APK signed with a throwaway key is the installed copy; the same program with a
# higher version, signed with that key (newer) and with another one (stranger), is what a release
# feed on this computer's 127.0.0.1 offers it, through `adb reverse`. The app takes that feed only
# as a debug build, from 127.0.0.1 (selfupdate.rs `set_test_feed`).
#
# Needs $PKG, $ACTIVITY, $TEST, $OUT, `fail` and `device_arg` set by the script.

UPDATE_LAB=$(dirname "${BASH_SOURCE[0]}")/update_lab.py
UPDATE_PORT=8099
UPDATE_SITE=http://127.0.0.1:$UPDATE_PORT
UPDATE_DIR=
UPDATE_SERVER=

# The APKs and feeds made from the full debug APK `$1`, and served (at most `$2` bytes/s).
update_server_start() {
  UPDATE_DIR=$(mktemp -d)
  python3 -I "$UPDATE_LAB" make "$1" "$UPDATE_DIR" "$UPDATE_SITE" || fail "the update's test APKs weren't made"
  python3 -I "$UPDATE_LAB" serve "$UPDATE_DIR" "$UPDATE_PORT" "${2:-0}" > "$OUT/update-server.log" 2>&1 &
  UPDATE_SERVER=$!
  wait_for 20 curl -fs -o /dev/null "$UPDATE_SITE/newer/latest.json" || fail "the update's test server didn't answer"
  adb reverse "tcp:$UPDATE_PORT" "tcp:$UPDATE_PORT" > /dev/null
}
update_server_stop() {
  [ -n "$UPDATE_SERVER" ] && kill "$UPDATE_SERVER" 2> /dev/null
  [ -n "$UPDATE_DIR" ] && rm -rf "$UPDATE_DIR"
  UPDATE_SERVER=
  UPDATE_DIR=
  return 0
}

update_log() { adb shell run-as "$PKG" cat files/mdm/logs/mdm.log 2> /dev/null | tr -d '\r' || true; }
# The updater's stage now, as the app's log last said it.
update_stage() { update_log | sed -n "s/.*the update's stage: //p" | tail -n 1; }
stage_is() {
  local now
  now=$(update_stage)
  # shellcheck disable=SC2254  # a pattern
  case "$now" in $1) return 0 ;; esac
  return 1
}
# Waits until the stage is like `$1`, then a moment for its page to be drawn.
stage_wait() {
  wait_for "${2:-60}" stage_is "$1" || fail "the update is at \"$(update_stage)\", not \"$1\""
  sleep 2
}
update_say() {
  adb shell am start -n "$PKG/$ACTIVITY" --es "$TEST" "$(device_arg "show:$1")" > /dev/null
}
# The feed `$1` (newer, stranger) taken, and Check for updates opened on it.
update_open() {
  local before
  before=$(update_log | grep -c "a test's update feed: taken" || true)
  update_say "update-feed:$UPDATE_SITE/$1/latest.json"
  feed_taken() { [ "$(update_log | grep -c "a test's update feed: taken" || true)" -gt "$before" ]; }
  wait_for 20 feed_taken || fail "the app didn't take the test's update feed"
  update_say updates
  sleep 5
}
# "Allow from this source" on Android's page for MDM turned on.
allow_source() {
  wait_for 30 settings_in_front || fail "Android's page for installing unknown apps didn't open"
  sleep 1
  tap_view "Allow from this source" || fail "Android's page has no \"Allow from this source\""
  sleep 2
}
settings_in_front() { grep -q "com.android.settings" <<< "$(top_resumed)"; }
mdm_in_front() { grep -qF "$PKG" <<< "$(top_resumed)"; }
version_code() {
  adb shell dumpsys package "$PKG" | tr -d '\r' | sed -n 's/.*versionCode=\([0-9]*\).*/\1/p' | head -n 1
}
