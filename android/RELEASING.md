# Releasing the Android app

How the maintainer builds, signs and checks a release of Mister Download Manager for Android.
Building from source for yourself needs none of this: see [README.md](README.md).

## What a release is

| File | Edition | For |
|---|---|---|
| `MisterDownloadManager-<version>-android-play.aab` | `play` | Google Play (an app bundle: Play makes each phone's APK from it) |
| `MisterDownloadManager-<version>-android-universal.apk` | `full` | GitHub and the website: any phone, tablet, Chromebook or emulator (arm64-v8a, armeabi-v7a and x86_64 in one file) |
| `release-name.txt`, `release-notes.txt` | | the Play Console's release name and notes |
| `SHA256SUMS.txt` | | every file's SHA-256 |

All of them target API 36 and carry the same `versionName` and `versionCode`. The full edition
is one universal APK only (the owner's call, 2026-12-20: one file, no confusion); 0.6.0 and
0.6.1 also had an APK per ABI, which stay on their releases.

## The scripts

All in `tools/android/`, plain Node (20.12 or later) with no packages to install:

- **`preflight.mjs`**: checks this computer has what a build needs and says how to get what
  is missing: a JDK 17 to 24 (`JAVA_HOME`, else Android Studio's own), the Android SDK
  (`ANDROID_HOME`, `android/local.properties`, else its default folder) with the NDK
  `app/build.gradle.kts` names, Gradle 8.14.3, Rust's Android targets and cargo-ndk 4, and on
  Windows the SDK's CMake with Ninja (BoringSSL) and Git's `sh` (7-Zip's makefile).
  `--release` checks the signing key too; `--fix` downloads Gradle (checked against its
  published SHA-256) into `~/.gradle/mdm` and, on Linux and macOS, installs the NDK with
  `sdkmanager` (on Windows it says the command to type).
- **`build-android.mjs`**: runs Gradle in `android/` with that JDK and SDK, the same way on
  Windows, macOS, Linux and CI. `node tools/android/build-android.mjs assembleFullDebug` runs
  any Gradle tasks; `release` makes a whole release (below).
- **`release-meta.mjs`**: `release-name.txt` (`0.6.0 (478192)`) and `release-notes.txt`, from
  [CHANGELOG.md](../CHANGELOG.md): the version's section (a pre-release such as `0.6.0-pre.1`
  takes `0.6.0`'s, else `[Unreleased]`, read with the coming release's entries from
  [`changes/`](../changes) in place, as `tools/release/changelog.py show` prints it), its Android
  entries if it has any, else all, each by its bold title, in Play's 500 characters, whole lines
  only. Read them before pasting: they are the changelog's words, which the Play listing shows
  as they are.
- **`verify-release.mjs`**: checks a release's files (below).

## The version

- **versionName**: the workspace's version (`Cargo.toml`, the one source:
  [RELEASING.md](../RELEASING.md)): `0.6.0-pre.1` on `main` between releases, `0.6.0` for the
  release, by itself. `--version-name` is for exceptions only and must name the same release
  (its `X.Y.Z`); the build refuses another.
- **versionCode**: from git, nothing to bump or commit: the minutes from 2026-01-01 00:00 UTC
  to the committer time of the commit built. The same commit gives the same code everywhere;
  a later commit a higher one. Not the commit count: a pull request's branch counts each of
  its commits and its squash merge on `main` only one, so a build from a branch could
  outnumber `main`'s next builds, and Google Play refuses a code lower than one it already
  has. Build releases from `main` (or its tag). A release build without git history refuses
  to guess (`-Pmdm.versionCode=<n>` overrides).

## The signing key

One key signs every release: the full edition's APKs, and the Play edition's app bundle as
Google Play's **upload key** (Play App Signing keeps the key that signs what phones install).
It is an RSA 4096 key, alias `mdm-release`, valid 30 years, in a PKCS12 keystore.

- It lives in two places: on the maintainer's computer, in the keys folder git ignores (`k/` at
  the repository's root), and in the GitHub environment `android-release` (below). On the
  computer it sits beside a properties file:

  ```properties
  storeFile=<the keystore, absolute or relative to this file>
  storePassword=...
  keyAlias=mdm-release
  keyPassword=...
  ```

- The build reads that file only through the `MDM_ANDROID_KEYSTORE_PROPS` environment variable,
  never from the repository. `preflight.mjs --release` refuses a properties file or keystore
  inside the repository that git doesn't ignore.
- On GitHub, the environment `android-release` holds it as four secrets: `ANDROID_KEYSTORE_B64`
  (the keystore file in base64), `ANDROID_STORE_PASSWORD`, `ANDROID_KEY_ALIAS` and
  `ANDROID_KEY_PASSWORD`. Its deployment rule lets only tags `v*` use it, so only a pushed release
  tag's run of `.github/workflows/android-release.yml` can read them, in its `sign` job; no job
  of a pull request, a branch or a fork can. That job writes the keystore under the runner's
  temporary folder for its signing step only and deletes it right after, whatever happened; the
  passwords stay in that step's environment (`MDM_ANDROID_KEYSTORE`, `MDM_ANDROID_KEY_ALIAS`,
  `MDM_ANDROID_STORE_PASSWORD`, `MDM_ANDROID_KEY_PASSWORD`, read by `sign-release.mjs`), which
  `apksigner` and `jarsigner` read, never a command line. Replacing the key means replacing those
  secrets too (`gh secret set <name> --env android-release`).
- Pull requests build unsigned releases, to prove they build (`.github/workflows/android.yml`,
  the **Release build (unsigned)** job).
- Keep a copy of the keystore and its password somewhere safe and offline. A lost upload key
  can be replaced through Play's support (Play keeps the app signing key), but a lost key for
  the full edition means its users must uninstall it to install the next version.

### The certificate

Anyone can check a downloaded APK was signed with it: `apksigner verify --print-certs <apk>`
must print this certificate SHA-256 digest.

```
SHA-256: C6:E3:0C:28:EF:5A:F7:5F:9B:DE:5B:73:43:76:93:7C:69:65:15:5E:EC:E7:B5:AD:0F:49:C6:3B:6E:91:C3:62
SHA-1:   D8:FD:CF:B5:19:25:80:D2:52:E1:88:E0:59:D5:9B:1D:46:CF:2F:3D
Owner:   CN=Ahmed Nefzaoui, O=Mister Download Manager, C=AE
```

```
-----BEGIN CERTIFICATE-----
MIIFNTCCAx2gAwIBAgIINAg1ID9D4H4wDQYJKoZIhvcNAQEMBQAwSDELMAkGA1UE
BhMCQUUxIDAeBgNVBAoTF01pc3RlciBEb3dubG9hZCBNYW5hZ2VyMRcwFQYDVQQD
Ew5BaG1lZCBOZWZ6YW91aTAgFw0yNjExMjkwMjM3NTdaGA8yMDU2MTEyOTAyMzc1
N1owSDELMAkGA1UEBhMCQUUxIDAeBgNVBAoTF01pc3RlciBEb3dubG9hZCBNYW5h
Z2VyMRcwFQYDVQQDEw5BaG1lZCBOZWZ6YW91aTCCAiIwDQYJKoZIhvcNAQEBBQAD
ggIPADCCAgoCggIBALSuB+9U5qGd9Y99hOGL8JyeM1oka69529Dcf4OBvP9D1BRe
pShLITu0eIrZjiPn6z/OcSHmGlhFfMLDb8sf+hak/3fq3UbeCrTBmRUe2tWEF9X2
mDXMAN1f/ewcizscLJ+/8c7RHRXRuNek8JMefa+sftNJoABj4P0jbbZ/eLw55niG
45IHZQnz6s+ki5617vKnxXCw7xs+T5k06EktyCLwfJwnrmY0vupo21GPWGeNJuw5
hSR/6TBKRxM85OncQ1sD9hxppOuk+8G0dIIdrMlNZdbDGZ9zk3SondsnKJjibBRQ
znVjFHJf5bEOO4vPrXnJ9uLFof8MzaZle2Ea5wQ6QVk1en5cx0vIJCdI1AOPddZG
Yj5B/OG4Jv6VonRMEmVoNUbCQYZdmn3bt0WWMb3TPEyzpIYzNzV9CStzdLw5D4/t
OkODIavpgpyO7R2pTpa9iBJoeNZ03TD3YqL1eVhpgG0uI5vdTJNbEb1CbKYN842V
8ixIoG403wpRbxzJBiyBDRUUmtzmQSKnVwZ4LQlvvvaS0FqC1ODKowX22RUySsCD
Q7DXjgk/Ri75DBPkufD9LxoQGuampiR7GY70ib+4ZlqD5RCql2zJ7POS3oWQnQmK
D0PqRp1b2I77jJBM/P5ILqWzOHftLG3gXFMwPzusyNsEyBHsujEbZe5DRbpFAgMB
AAGjITAfMB0GA1UdDgQWBBTPGOdhCJg5WFh/Az9LXmO4+esibDANBgkqhkiG9w0B
AQwFAAOCAgEABEiFAUaSoHIMABAf2IEvQKzvww8rYv01LRcB0vZnxCwsMD01doYT
9XMK3p6UnIeuNNjB+zkXuqRkGiAQMePAGQlZCKb3JVEqB/6x6XtVvb6Eo7PHKxq7
ElXl+WlguBW4buqSVk6ALsK2CScd7bcXhPT21vATQmXXTcibyaxFWwa4cOwsbDwc
VmW2W2+L7caVdnPZi2GONCebk3CzFQYWxipH4ShDVEkt4sgBdTQxvvfZmkZbVGhY
nxrlpO+KRr8OGzFTQwQwpSzt+5tWAxQ/RRvXHbYlIACKJGSXqftQgNR9LHCKc9Ag
T+yB72AEAoseIDkNr0eEuEUaWHPX4ftuibJTsSZXZ5dF965m//EF5umC7Fd8Mn+r
5nYTVld12J/uljEvD/bEK6kc160slQ2ZlIxp1xqamSQnZuXJogj7Htkwin2dxBRE
pjfxHCZ6uUymxS/X340lgDUWUJKlBPmAm4IbuQQdsO5OoqAu15UK5Jd/5kwA0cZD
cljjj0PaxtsoFAmjoPB695mYDxeeLBW6Tmw/pUO9KvRRb3PGC/rtYWhDkdhRG2ti
Eh3dpTXgKEL4lxNrkRmZXTvv3iAxc+Oh3YFzcEMeEUEbPp73u/0ek50klUONQVA0
/PV9H0g3e+t8ahBAZCx7OZOw0cppC59lFIcWu24Rvt3GMKT0anAuqAk=
-----END CERTIFICATE-----
```

Copies of the Play edition installed from Google Play carry Play's app signing certificate
instead (shown in the Play Console under **Test and release → App integrity**).

## A test build for a phone

To try a change on a phone, build only what it needs: the Play edition, for arm64-v8a (most
phones), with `libmdm.so` in the `android-dev` profile (the CI build's optimisation without the
release's whole-program pass, built incrementally), the debug build type, signed with the
computer's own debug key:

```sh
node tools/android/build-android.mjs dev --install
```

It writes `target/android-dev/MisterDownloadManager-<version>-android-play-arm64-v8a-dev.apk`
and, with `--install`, puts it on the phone `adb` sees (USB debugging on; `--device <serial>`
picks one of several). Its app id ends in `.debug`, so it installs beside a release, never over
it. `--edition full`, `--abi x86_64` (the emulator) and `--cargo-profile` change what it builds;
`--daemon` keeps Gradle's daemon between builds (a few seconds less each time, and a Java
process left running for hours). On the maintainer's computer: 29 minutes from nothing (two
build jobs at idle priority), 3 minutes after a one-line change in `crates/app` (four jobs, below-normal priority).

## Making a release

There are three ways, with the same files: a release tag builds, signs and attaches them on
GitHub's runners (the usual way, nothing to do); a run there signed on the maintainer's computer
(the fallback); or the maintainer's computer builds and signs it.

### Built and signed by GitHub, on the release tag

The tag `vX.Y.Z` ([RELEASING.md](../RELEASING.md)) starts `.github/workflows/android-release.yml`
beside the desktop release:

1. It builds `libmdm.so` with the release profile for each edition and ABI in six parallel jobs,
   then the AAB and the APK from them with `build-android.mjs release --unsigned --native` (the
   same Gradle runs, versionCode and file names as a release built here), checks them with
   `verify-release.mjs --unsigned`, and records each file's build provenance. Its artifact
   `android-release-unsigned` holds the unsigned release and `build-info.json` (the commit,
   version and profile). With no cache, a run took 23 minutes: the six `libmdm.so` jobs 13 to 17
   minutes side by side, then 5 minutes for the AAB and APK (the maintainer's computer takes
   hours for the same at two build jobs). Runs on `main` keep the dependencies' build in a cache
   per ABI, which a tag's run reads.
2. The `smoke` job tries the release on a device: it installs both editions (the full edition's
   universal APK, and the Play edition's universal APK made from its AAB by bundletool, as Play
   makes one) in an Android 14 emulator and runs `tools/android/smoke.sh --release` with
   each: a fresh install's first start opening the phone's own language page (never the
   desktop's setup window), a download from the lab server finishing under its own name, and no
   crash. They are the release's own files, minified as published, signed in that job with a
   throwaway key it makes (a phone installs only a signed APK). Its screenshots and logs are the
   artifact `android-release-smoke`. It adds about 3 minutes to the run.
3. The `sign` job, only once the smoke test passed, signs the release with the release key from
   the `android-release` environment (above) through `sign-release.mjs --from`: the same checks
   and signing as on the maintainer's computer (below), ending with `verify-release.mjs
   --expect-cert` and the release certificate. Any failure stops there: nothing unsigned or
   signed with another key goes further. It keeps the universal APK with
   `MisterDownloadManager-X.Y.Z-android-SHA256SUMS.txt` (artifact `android-release-signed`, 30
   days) and the signed `-play.aab` with `release-name.txt`, `release-notes.txt` and the whole
   release's `SHA256SUMS.txt` (artifact `android-release-play`, 90 days: download it for the Play
   Console, below).
4. The `attach` job puts the universal APK and its SHA256SUMS on the tag's GitHub release
   (`tools/android/attach-release.mjs`), then starts the website's rebuild (`pages.yml`, through
   `gh workflow run` with the job's own token: its APK button links the latest release's APK
   only once a build has seen it there). That release is published by `release.yml`, which may wait hours
   for the Windows signing's approval: if it isn't there yet, the job ends quietly, and
   `release.yml`'s publish job attaches the files from `android-release-signed` right after it
   publishes. Whichever comes second attaches them, so neither waits for the other. Before
   uploading, the files are checked again (names for the tag's version, the sums, the APK's
   `lib/<abi>/libmdm.so` for each of the three ABIs, every APK's signature and the release
   certificate); a file already on the release is left as it is when
   it has the same contents, and one with other contents stops the job (never replaced).

If the files are missing from a release anyway (both jobs failed, or the artifact expired), run
from a checkout of the tag: `node tools/android/attach-release.mjs --tag vX.Y.Z --find-run
<the tag's commit>` (with `--dir <folder>` instead, the files signed on the maintainer's
computer below: the universal APK and the SHA256SUMS file, as `--assets-from <signed folder> --out
<folder>` makes them). Whenever it adds a file it starts the website's rebuild too, wherever it
runs (`--no-pages` to skip it); never attach the APK by hand with `gh release upload`, which
leaves the site linking the releases page until its next build. `--dry-run` checks and says
what it would upload. If the files went up but starting `pages.yml` was refused (the job's log
says "rebuilding the website"), a rerun adds nothing and so starts nothing: start it by hand with
`gh workflow run pages.yml --repo anefzaoui/misterdownloadmanager --ref main` (or **Actions →
Website → Run workflow** on `main`).

To try the workflow, run it by hand (**Actions → Android release → Run workflow**, on a branch)
or push the commit to a branch `android-release/<name>`: it builds and tests the same way, and
the `sign` job signs with a throwaway key it makes (no environment, no secret), checks the result
against that key's certificate, and keeps the files 3 days as `android-throwaway-signed` and
`android-throwaway-play`. Nothing is attached anywhere.

### Built by GitHub, signed here (the fallback)

If a tag's `sign` job can't run (the environment's secrets missing or replaced), a successful
run is signed on the maintainer's computer instead, with the same commit checked out:

```sh
MDM_ANDROID_KEYSTORE_PROPS=<the properties file> node tools/android/sign-release.mjs --run latest
```

(`--run <id>` for another run of this commit; `--out <dir>`, `target/android-release` by
default.) It checks that the run is this repository's `android-release.yml` on `main` or a tag,
for the commit checked out, and each file's provenance (`gh attestation verify`); that
`build-info.json` names this commit and its versionCode, `SHA256SUMS.txt` matches and the files
are a release's; then signs the APK with `apksigner` (v1, v2 and v3) and the AAB with
`jarsigner` (SHA-256, SHA384withRSA, as the Gradle build signs it), checks that signing changed
no entry of any file (the AAB only gains its signature's files), and runs `verify-release.mjs
--expect-cert` with the certificate above. The passwords reach `apksigner` and `jarsigner`
through their environment. Then attach the APK with `attach-release.mjs` (`--assets-from`, then
`--tag ... --dir`, above).

Optional: a quick look at the signed files on an emulator or a phone (the Play edition as below,
with bundletool). The `smoke` job is the release build's device run; signing changes no entry of
the files it ran (`sign-release.mjs` checks that), so this look is for the eye, not the only time
the release build starts on a device.

A run from a branch `android-release/<name>` is signed here only with `sign-release.mjs
--any-branch` (to test, never to publish).

### Why the release keeps fat LTO

`libmdm.so` for arm64-v8a (the Play edition), each built once from nothing on a GitHub runner
(4 processors), with the release profile's `lto` and `codegen-units` changed:

| lto, codegen-units | build | libmdm.so | stripped (as packed) | stripped, compressed |
|---|---|---|---|---|
| fat, 1 (the release) | 11 min | 177 MiB | **36.6 MiB** | **19.1 MiB** |
| thin, 1 | 8 min | 193 MiB | 40.2 MiB | 19.2 MiB |
| thin, 16 | 7 min | 227 MiB | 45.5 MiB | 20.9 MiB |
| off, 1 | 11 min | 239 MiB | 41.8 MiB | 19.8 MiB |
| off, 16 (`android-ci`) | 12 min | 274 MiB | 47.8 MiB | 21.7 MiB |

Fat LTO makes the smallest library (11 MiB less installed than `android-ci`, 2.6 MiB less to
download per ABI) for a build only a few minutes longer than thin LTO's, on the runners where
releases are now built. What made a release take hours was building it six times over on two
build jobs, not LTO; a test build uses `android-dev` (no LTO) anyway.

### Built and signed here

From a clean checkout of the commit to release:

```sh
node tools/android/preflight.mjs --release --fix
MDM_ANDROID_KEYSTORE_PROPS=<the properties file> \
  node tools/android/build-android.mjs release --out <folder> --version-name 0.6.0
node tools/android/verify-release.mjs <folder> --expect-cert c6e30c28ef5af75f9bde5b734376937c6965155eece7b5ad0f49c63b6e91c362
```

PowerShell: `$env:MDM_ANDROID_KEYSTORE_PROPS = "<the properties file>"` first. `release` takes
`--abis` (all three by default), `--cargo-profile` (`release`: fat LTO, the smallest and
fastest `libmdm.so`), `--unsigned` (no key: CI's; it adds `build-info.json`), `--native <dir>`
(each edition's `libmdm.so` already built, as `<dir>/<edition>/<abi>/`: CI's) and, after `--`,
more Gradle options
(`-- --max-workers=2`). It runs Gradle twice with the same version, `bundlePlayRelease` then
`assembleFullRelease` (one APK with every ABI's libraries: the build splits nothing per ABI;
it is named `universal` only when it holds all three; with `--abis` naming fewer, the APK is named
for the ABIs it holds, e.g. `x86_64` or `arm64-v8a+x86_64`, so it is never attached); each edition's Rust is built into its own folder
under `CARGO_TARGET_DIR` (else the repository's `target/`). A release build of all three ABIs
takes a few hours with two build jobs, as `libmdm.so` is optimised as one unit for each ABI
and edition. When it is done, it checks every file's signature (`apksigner`, `jarsigner`) and
that all carry one certificate, and writes the release's name, notes and `SHA256SUMS.txt`.

`verify-release.mjs` then checks what the stores and Android read:

- the AAB: `bundletool validate`; its manifest (as bundletool reads it) targets API 36, asks
  for no `REQUEST_INSTALL_PACKAGES` or `INSTALL_PACKAGES`, locks no orientation and refuses no
  resizing; no part of the full edition's updater is in its code, its manifest or its
  `libmdm.so`; every ABI has `libmdm.so` and the frozen yt-dlp;
- the APK: exactly one, with every ABI's libraries (the release's three), no frozen yt-dlp;
  API 36 and the AAB's version; its updater there; not debuggable (a debug build takes a test's
  update address);
- the signatures: v1 (JAR signing), APK Signature Scheme v2 and v3 on every APK, the AAB JAR-signed, one
  certificate for all, and with `--expect-cert` the one above.

To try the Play edition as Play would install it, on an emulator or a phone:

```sh
java -jar bundletool.jar build-apks --bundle=<the .aab> --output=play.apks --mode=universal
java -jar bundletool.jar install-apks --apks=play.apks
```

(Without `--ks`, bundletool signs that APK with the computer's debug key: for testing only.)

## Google Play: Play App Signing with this upload key

Once, when the app is created in the Play Console:

1. **Create app**, then **Test and release → Setup → App signing** (Play App Signing is
   required for new apps). Choose **Use Google-generated key**: Google keeps the key that
   signs what phones install; this key stays the upload key.
2. Upload the first `-play.aab` to a testing track (internal testing first). The key that
   signed that first upload becomes the upload key; the Console shows its certificate under
   **App integrity → Upload key certificate**: it must be the SHA-256 above.
3. Later uploads must be signed with the same key. If it is ever lost or exposed, ask for an
   upload key reset there (**Request upload key reset**) with a new key's certificate:
   `keytool -export -rfc -keystore <new keystore> -alias <alias> -file upload_certificate.pem`.

Each release then: upload the `-play.aab` (the tag's run's `android-release-play` artifact:
`gh run download <run> -n android-release-play`), paste `release-name.txt` as the release name and
`release-notes.txt` as its notes, and roll it out on the track.

The full edition's universal APK goes to the GitHub release with its SHA256SUMS (the tag's
`attach` job, above). Installed copies update themselves from those two files, found by their exact
names and signed with the same certificate, so neither may change. Its signing certificate is the one above, not Play's, so an APK from GitHub and the app from Play can't
update each other (Android asks to uninstall one first).
