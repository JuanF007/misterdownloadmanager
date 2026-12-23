---
name: verify
description: How to verify a change to Mister Download Manager for real before it's called done or merged - build, tests, run the app in isolation, the browser add-on in real browsers, the Linux test machine, screenshots, and cleaning up. Use before every commit you call finished, before opening or merging a PR, and in every agent brief ("follow the verify skill").
---

# Verify a change to MDM

Unit tests aren't proof that a feature works. A change is verified when it ran the way a user
runs it, on the systems it touches, and the evidence (numbers, logs, screenshots) is written in
the PR. Check what the diff touches against [REVIEW.md](../../../REVIEW.md) as well.

## 0. Isolation first

- Work in your own git worktree (`git worktree add <dir> -b <branch> origin/main`), never in a
  checkout someone else is using. Never `git stash` there: the stash list is shared by every
  worktree of the repo.
- A test copy of MDM gets its own data folder and its own download folder:
  `MDM_DATA_DIR=<empty folder>` (or `--data <folder>` headless), and a download folder of its
  own. Never run tests against an installed MDM, a real user's list, Downloads or clipboard.
- Outside contributors' code runs only in CI or on the Linux test machine, never on a
  maintainer's own computer.
- Tests and test copies listen on `127.0.0.1` only, never on `0.0.0.0`, `::` or a network
  address: on Windows, a program listening there makes the firewall ask, in a window over the
  user's work. A copy started with `MDM_OFFSCREEN=1` (or `MDM_LOOPBACK_ONLY=1`) keeps its
  remote control and discovery to `127.0.0.1` by itself; a test calls
  `mdm_remote::loopback_only(true)`, which fails it on any other bind. Real network binding
  (the remote control on the local network, multicast DNS) is tested on the Linux test
  machine.

## 1. Cheap checks (before any push)

Run `tools/dev/verify.ps1` first (`tools/dev/verify.sh` on Linux and macOS): one command that does
the steps below for the crates the diff touches, takes a build slot, runs the add-on and website checks
when their files changed, makes a real download through the lab server and the real program, and
prints a `Verified:` / `Not verified:` block to paste into the PR. `-Base <ref>` (default
`origin/main`), `-Fast` (no tests, no smoke test), `-Only <step>` (changes, fmt, clippy, test, rules,
catalog, addon, website, smoke). It stops at the first failure and never leaves a server or MDM
running. What it cannot do stays manual, in section 2 and after: a window or dialog in the app,
screenshots, the Linux test machine and the macOS runner, real browsers (`tools/extension/e2e.mjs`),
installers, Android. Its summary names those under `Not verified:`; add what you ran by hand.

The steps one by one, when you need to run one yourself:

```
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test -p <every crate the diff touches>
python tools/ci/lint_rules.py --base origin/main   # review catches as rules (CI runs it too)
typos website docs README.md CHANGELOG.md   # docs and website spelling (the Docs workflow; words in .typos.toml)
python tools/release/changelog.py check   # the changelog entry: a file in changes/, never CHANGELOG.md
python tools/release/roadmap.py check     # the roadmap line: a file in roadmap/, never ROADMAP.md
python tools/i18n/extract.py            # after any new user-visible text; then translate
python tools/extension/locales.py       # after any add-on text; git diff --exit-code -- extension/_locales
node tools/extension/test.mjs           # any change under extension/
tools/dev/check-cross.ps1               # clippy for Linux and macOS from Windows
```

A test that fails now and then is a bug: never rerun it until it passes, never add a sleep or
skip it. Find why, or delete it and say why in the PR. A new or changed test is run 10 times
before the push, as CI's `flaky` job will (it runs on Linux):
`python tools/ci/changed_tests.py --base origin/main --runs 10`.

## 2. Run it for real

Pick what the diff touches:

| The change touches | Run |
|---|---|
| the engine, protocols, errors | `cargo run -p mdm-labserver -- --faults "<fault>"` (GET / lists them) and a real download through it: `cargo run -p mdm-app -- --cli get <url> -o <dir>` and the app's window |
| a window, a dialog, a theme | the app with `MDM_DATA_DIR`, the window opened with `/show <window>` (as `tools/shots/make.py` does), in light and dark, a long language (de) and right to left (ar), at more than one interface size; Classic and a theme that draws its own title bar |
| the browser add-on | `tools/extension/pack.ps1`, then `node tools/extension/e2e.mjs <browsers> --only=<cases>` (real headless browsers, their own profiles, free ports); add a case for the new behaviour. Beside another run: its own `E2E_WORK`, `E2E_HOST_NAME` and `CARGO_TARGET_DIR` |
| Linux or macOS code, fonts, the desktop | the Linux test machine (`tools/lab/linux-vm/vm.ps1`, its guest scripts `build.sh`, `restart-lab.sh`, `shots.sh`); macOS on GitHub's macOS runners (below) |
| videos, live streams | a local stream (ffmpeg to HLS, a local http server) through the real yt-dlp and ffmpeg |
| the aria2 RPC (`crates/aria2`, the app's `aria2.rs`) | `cargo test -p mdm-aria2` and `cargo test -p mdm-app --test aria2_rpc` (a headless MDM driven over HTTP and WebSocket); then real clients against an off-screen copy with it on: AriaNg's release files served from `127.0.0.1` and an aria2 add-on (unpacked, `Extensions.loadUnpacked`) in headless Chrome with a profile of their own. Real local network binding on the Linux test machine |
| the website | `python tools/website/build.py --serve`, checked at phone width and desktop |
| anything the window runs (a frame, a window, a command it handles) | a debug build logs each file call the window thread makes after its first frame (`disk watch: the window thread made a file call`, Windows); `MDM_TEST_SLOW_DISK=1500 MDM_TEST_FRAME_STATS=1` in an off-screen copy makes every file call slow and logs the frames' times (`MDM_TEST_SLOW_HELPERS=8000` holds the first read of the helpers back, for a browser look-up or a window that comes before it); `cargo test -p mdm-app --test disk_beside_window -- --ignored`. Linux: the app under `strace -f -ff -e trace=%file`, the main thread's file after the first frame |
| the website's lightbox or dialogs (`website/vitrine/`) | they are Vitrine: change them upstream ([anefzaoui/vitrine](https://github.com/anefzaoui/vitrine), [anefzaoui/vitrine-modal](https://github.com/anefzaoui/vitrine-modal)), where `node test/e2e.mjs` runs them in Chromium and Firefox; then `python tools/website/vitrine.py fetch --lightbox=<sha> --modal=<sha>` and the built site in both browsers |

Write down what you ran and what you saw: commands, numbers, log lines, before and after.

| The change touches | Run |
|---|---|
| the changelog's tools (`tools/release/changelog.py`, `changes/`, their readers) | `python -I -m unittest discover -s tools/release/tests` and `node --test tools/android/release-meta.test.mjs` (both against `changelog-cases.json`); `changelog.py show` before and after compared; `changelog.py release <X.Y.Z> --root <a scratch copy>` on a copy of the repository's `CHANGELOG.md` and `changes/`, never the checkout; the website (`MDM_SITE_PREVIEW=1 python tools/website/build.py`), its news page |
| the roadmap's tool (`tools/release/roadmap.py`, `roadmap/`) | `python -I -m unittest discover -s tools/release/tests`; `roadmap.py show` compared with `ROADMAP.md`; `roadmap.py --root <a scratch copy> assemble` on a copy of `ROADMAP.md` and `roadmap/`, never the checkout |
| the version, the installers, the packages (`tools/release/`, `tools/installer/`, `Cargo.toml`'s version) | the sections below: the installer, the Linux packages, the add-on, Android and the update check, each with the version it should say (`python tools/release/version.py json`) |
| the update check, Update now | a fake release feed (below) |
| CI's checkers and workflows (`tools/ci/`, `.github/workflows/`) | `python -I -m unittest discover -s tools/ci/tests`; the checker run by hand against a real pull request's data, read only: `python tools/ci/pr_gate.py --pr <N>` (a dry run: it prints the comment, the label and the draft it would write) and `python tools/ci/pr_body.py --body-file <description.md>`; `actionlint` on the workflow. A `pull_request_target` workflow runs only from the default branch, so its first real run is after the merge: say so in `Not verified:` |
| the Android app | an emulator (below) |
| torrents: downloading, sharing, limits | a local swarm (below) |

### Torrents: a local swarm

Everything on `127.0.0.1`, nothing from the internet. `cargo build -p mdm-torrent --example swarm
--example leech`; `swarm <folder> <MB> <seeders> <tracker port>` makes a torrent and seeds it (its
first lines: the `.torrent`, the hash, `peers 127.0.0.1:…`). An off-screen copy (`MDM_OFFSCREEN=1`,
its own `MDM_DATA_DIR`) with `MDM_LAB_PEERS=<those peers>` tries them first (DHT, local peers and
UPnP off in its settings); off-screen it listens on loopback only. `leech <torrent> <folder>
<seconds> 127.0.0.1:<MDM's port> [KB/s]` downloads from MDM alone (stop the swarm first) and prints
its rate each second: the upload cap and the share-ratio stop show there. `MDM_LAB_METERED=<file>`
(off-screen only) makes the connection metered while the file starts with `1`.

### The Windows installer

`tools/installer/build.ps1 -Arch x64` (Inno Setup 6) builds `target/dist/`. Check the setup's
file version (`(Get-Item <setup>).VersionInfo`: FileVersion `version.py get win4`, ProductVersion
the display form) and `python tools/installer/smoke.py <release folder> x64` with `MDM_DATA_DIR`
set. Installing it changes the computer's MDM (its AppId is the real one): only where that copy
may be replaced (a test machine, a GitHub Windows runner, or a maintainer who said so). There, the
upgrade path: the last release's setup, then this build's, then a later version's (made in a
throwaway worktree with `python tools/release/version.py set <next>`), each run with
`/VERYSILENT /SUPPRESSMSGBOXES /NORESTART` (the copy's own privileges: an all-users copy asks for
elevation; if a prompt blocks, stop and say so). After each: the programs' version
(`--version` with `MDM_DATA_DIR`, and About), Apps & features (`DisplayVersion` under
`...\Uninstall\{667DB4D8-32C2-4487-A0E5-5825BF29778C}_is1`, one entry), the settings and list
kept, nothing left of the old files. Start the installed copy only with the user's consent: it
uses their data.

### Linux packages

On the Linux test machine: `tools/installer/build-linux.sh`, then `dpkg-deb -f <deb> Version`
and `rpm -qp --qf '%{VERSION}' <rpm>` against `version.py get deb` / `rpm`, the order with
`dpkg --compare-versions` and `rpmdev-vercmp`, and an upgrade: `apt install ./<older>.deb`, then
this build's `.deb`, then a later version's, `dpkg -s misterdownloadmanager` after each.

### Android: an emulator

`node tools/android/build-android.mjs dev --edition full --abi x86_64` (no `--version-name`:
the build says the workspace's version), then `aapt2 dump badging <apk>`: `versionName` is the
display form, `versionCode` git's. Install and drive it with the emulator's own adb only
(`adb -s <serial> install -r`, `shell am start`, `shell input`, `exec-out screencap -p`,
`shell uiautomator dump`), never the computer's mouse or keyboard; Settings → About shows the
version. `tools/android/smoke.sh` is CI's whole smoke test (`.github/workflows/android.yml`).

### The update check: a fake release feed

As [tools/lab/update/README.md](../../../tools/lab/update/README.md) says: a release build with
`--features test-update` and the lab server, a fake release per version with
`tools/lab/update/mkrel.py --version <v>` served on `127.0.0.1` (`labserver --files`), and an
off-screen copy started with `MDM_DATA_DIR`, `MDM_UPDATE_FEED=http://127.0.0.1:<port>/latest.json`
and `/show updates`: an older or the same version says it is the latest, a newer one is offered.
Update now end to end: `upd-win.ps1` (portable zip) and, on the Linux test machine, `upd-lin.sh`.

### macOS: the runner

Nobody here has a Mac; GitHub's macOS runners are the Mac. The **macOS showcase** workflow
(`.github/workflows/macos-showcase.yml`, scripts in `tools/lab/macos/`) builds a commit on Apple
Silicon (`macos-latest`) and Intel (`macos-15-intel`) and runs it there as a person would: its
own data folder and download folder, the lab server at `http://downloads.example`, windows opened
with `/show`, pictures taken with `screencapture`. A run builds only the commit it runs on; to
check a pull request, push its head commit to a branch of its own and the push starts it:

```
git push origin <head sha>:refs/heads/macos-showcase/pr-<n>
gh run list --workflow macos-showcase.yml --branch macos-showcase/pr-<n>
gh run watch <run id>; gh run download <run id> -n macos-arm64 -n macos-x86_64
git push origin --delete macos-showcase/pr-<n>          # when done
```

Never give it a ref of other code to build on `main` (it has no such input on purpose): a run on
`main` shares main's caches, and an outside contributor's code there could plant something in
them that main's builds would read. On its own branch it can't: main never reads that branch's
caches. By hand on a branch: `gh workflow run macos-showcase.yml --ref <branch> -f jobs=verify`.

A push runs everything. `jobs=verify` (about 12 minutes on Apple Silicon, 20 on Intel) starts
MDM, runs a 200 MB download over 8 connections to its end and checks its SHA-256 against the server's, asks the
automation API about it, checks `--cli get` the same way, takes the main and progress windows
(`verify/*.png`), keeps MDM's log (`verify/logs/`) and quits with `/exit`, timed, twice (main
window only; a dialog open and the main window minimized, #1651). `verify/verify.txt` has a
`PASS` or `FAIL` line for each; the job fails if any failed. A change to a window adds
`jobs=all` (or `showcase`): light and dark, every style theme, Options, the menu bar item and a
recording, under `showcase/`. `jobs=dmg` installs the latest release's `.dmg` files and checks
them (`dmg_from_commit=true`: this commit's too, as the release builds them). To try changes to
the scripts themselves, push them to a `macos-showcase/<name>` branch: that runs everything
(`macos-showcase/dmg<name>`: the `.dmg` jobs only, with the commit's own).

The PR then says `Verified: macOS runner (Apple Silicon, Intel; run <link>)`. What a runner can't
show stays under `Not verified:` — a real GPU (runners draw with Apple's software OpenGL), a
Retina panel (the showcase's HiDPI screen is a virtual display), Gatekeeper's first-start
question (an unsigned app is started with its quarantine removed), Safari itself, and the menu bar
item's panel and menu (a click posted there opens neither on a runner).

## 3. Screenshots

Every visible change: before and after, light and dark, de and ar, phone width for the website.
Neutral test file names and folders, no other download manager's artwork. They go on the
`pr-shots` branch as `<pr>/<name>.png`, embedded in the PR from
`raw.githubusercontent.com/anefzaoui/misterdownloadmanager/pr-shots/`. A change with nothing to
see shows its proof (tables, logs) instead and says so.

## 4. Say what was and wasn't verified

The PR body ends its verification part with two lines:

```
Verified: <how: real window / e2e in Chrome, Firefox / Linux test machine / labserver / tests only>
Not verified: <what wasn't: an OS, a setup, a screen reader, a real site> (or "nothing left")
```

An agent's PR names its issues with `Refs #N`, never `Fixes #N`, `Closes #N` or `Resolves #N`:
those close the issue at the merge, before the fix is checked with its reporter. The maintainer
closes it after merging, with a note. CI fails an agent's PR that uses them (`pr-refs`).

## 5. Three strikes

If the same check fails three rounds in a row, stop: report what you tried, what you saw and
what you think is wrong, and ask. No fourth blind attempt.

One build folder per worktree: never point two worktrees at the same `CARGO_TARGET_DIR`. Cargo
reuses the app's build script from the other worktree, and the build then packs that worktree's
translation catalogs (screenshots in other languages come out stale or in English).

## 6. Clean up

Quit every MDM you started properly (`/exit`, File → Exit), close the browsers and windows you
opened, stop lab servers and stray ffmpeg/yt-dlp, release any lock you took, delete your build's
`target/` folder when done (keep the worktree), and leave the test machine as you found it.
