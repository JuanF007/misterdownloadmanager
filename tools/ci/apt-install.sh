#!/usr/bin/env bash
# Ubuntu packages for a CI job, without waiting on a slow mirror.
#
#   tools/ci/apt-install.sh [--no-install-recommends] <package>...
#
# GitHub's runners ask Azure's Ubuntu mirror first. Some connections to it carry 50 to 200 kB/s for
# as long as they last, while other jobs get 10 MB/s from it in the same minute. apt's own timeout
# never ends them: it counts only the seconds in which nothing arrives. So each try here has a time
# limit, and the next one starts on new connections, with Ubuntu's own mirror
# (archive.ubuntu.com) first every second time. What a try downloaded is kept: a package file cut
# in the middle goes on from there. The mirrors are the ones in the runner's own list, and apt
# checks signatures and hashes as always.
#
# The tries end after 15 minutes at most (the steps' own limit is 20), with the packages and apt's
# last error in the message.
set -euo pipefail

# The runner's mirror list (its apt sources name this file). ARM's 24.04 and 22.04 runners don't use
# it: they have ports.ubuntu.com only, so a new try there is a new connection.
mirrors=${MDM_APT_MIRRORS:-/etc/apt/apt-mirrors.txt}
# Each try's seconds, the index and the downloads together (usually under 20).
read -ra limits <<< "${MDM_APT_LIMITS:-60 120 240 480}"

args=()
names=()
for arg in "$@"; do
  case "$arg" in
    -*) args+=("$arg"); continue ;;
    cmake)
      # The runner's image has a newer CMake ahead of /usr/bin on PATH: Ubuntu's would be
      # downloaded (13 MB) and never run.
      found=$(command -v cmake || true)
      case "$found" in
        "" | /usr/bin/* | /bin/*) ;;
        *) echo "cmake: the runner's own, $found"; continue ;;
      esac ;;
  esac
  names+=("$arg")
done
[ "${#names[@]}" -gt 0 ] || { echo "nothing to install"; exit 0; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Two tries for one host, 15 seconds without a byte each: the next mirror comes soon.
apt=(apt-get -y -o Acquire::Retries=1 -o Acquire::http::Timeout=15 -o Acquire::https::Timeout=15)

switch=
if [ -f "$mirrors" ] && grep -q '//archive\.ubuntu\.com/' "$mirrors"; then
  switch=1
  cp "$mirrors" "$work/runner"
  awk '!NF || /^#/ { next }
       { first = /\/\/archive\.ubuntu\.com\//; print $1 "\tpriority:" (first ? 1 : ++n + 1) }' \
    "$work/runner" > "$work/ubuntu"
fi

# apt-get, stopped at the try's end.
bounded() {
  local left=$((end - SECONDS))
  [ "$left" -gt 0 ] || return 124
  sudo timeout -k 10 "$left" "${apt[@]}" "$@" 2>&1 | tee -a "$work/log"
}

count=${#limits[@]}
for ((try = 1; try <= count; try++)); do
  limit=${limits[try - 1]}
  if [ -n "$switch" ]; then
    order=runner
    [ $((try % 2)) -eq 1 ] || order=ubuntu
    sudo tee "$mirrors" < "$work/$order" > /dev/null
    from=$(sort -t "$(printf '\t')" -k2,2 "$work/$order" | head -n 1 | cut -f 1)
  else
    from="the runner's mirror"
  fi
  echo "Try $try of $count: $from first, up to $limit s"
  : > "$work/log"
  end=$((SECONDS + limit))
  status=0
  { bounded update && bounded install --download-only "${args[@]}" "${names[@]}"; } || status=$?
  if [ "$status" -eq 0 ]; then
    # Everything is here: nothing is left to wait for.
    sudo "${apt[@]}" install "${args[@]}" "${names[@]}"
    exit 0
  fi
  if [ "$status" -eq 124 ] || [ "$status" -eq 137 ]; then
    why="$from: not done in $limit s; last: $(grep -E '^(Get|Hit|Ign|Err):' "$work/log" | tail -n 1 || true)"
  else
    why=$(grep -E '^E: ' "$work/log" | head -n 1 || true)
    why=${why:-"apt-get ended with $status"}
  fi
  echo "::warning title=apt::Try $try of $count: $why"
done

echo "::error title=apt::Could not get ${names[*]} in $count tries. $why"
exit 1
