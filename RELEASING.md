# Releasing

How MDM's version is set, and what a release changes. [GOVERNANCE.md](GOVERNANCE.md) says who
releases; [android/RELEASING.md](android/RELEASING.md) has the Android app's own steps.

## One version, in one place

The version is written once: `Cargo.toml`, `[workspace.package] version`. Everything else reads
it:

- the Rust programs through `env!("CARGO_PKG_VERSION")` and the `mdm-version` crate
  (`crates/version`): About, the window's title, the update check, crash reports;
- every script through [`tools/release/version.py`](tools/release/version.py): the Windows
  installer, the Linux packages, the macOS bundle, the browser add-on, the release workflows and
  the website;
- the Android app's versionName (`android/app/build.gradle.kts`).

It is `X.Y.Z` for a release, and `X.Y.Z-pre.N` on `main` between releases, where `X.Y.Z` is the
next release and `N` counts up from 1. Each number has at most four digits. No script, manifest
or installer file has a version of its own; `tools/release/tests` fails if one does.

Each system takes the version in the form it accepts. For `0.6.0-pre.1` and `0.6.0`:

| Form | `0.6.0-pre.1` | `0.6.0` | Where |
|---|---|---|---|
| display | `0.6.0-pre.1` | `0.6.0` | About, the title, `misterdownloadmanager-mcp --version`, the files' names, Apps & features, Android's versionName |
| win4 | `0.5.65535.1` | `0.6.0.0` | the programs' and the setup's Windows file version |
| deb, rpm | `0.6.0~pre.1` | `0.6.0` | the `.deb` and `.rpm` packages |
| addon | `0.5.65535.1` | `0.6.0` | the browser add-on's manifest `version` |
| addon_name | `0.6.0-pre.1` | (none) | its `version_name` (Chromium, Safari) |
| base, apple | `0.6.0` | `0.6.0` | the macOS bundle, the website's "Coming with version 0.6.0" |

A pre-release's numbers (win4, addon) are its release's predecessor with `N` as a fourth part, so
they sort after every earlier release and before their own. `python tools/release/version.py
json` prints them all; [`tools/release/version-cases.json`](tools/release/version-cases.json) is
the table every implementation is tested against.

A pre-release is never released: the release workflows refuse a tag that isn't `v` plus a
release version, so nothing marked `-pre` reaches GitHub's releases, the add-on stores, Docker,
winget, AUR or any other package.

## Releasing X.Y.Z

1. A pull request "Version X.Y.Z": `python tools/release/version.py set X.Y.Z` changes the
   `Cargo.toml` line and `Cargo.lock`. `python tools/release/changelog.py release X.Y.Z --date
   YYYY-MM-DD [--summary "<the release in a sentence or two>"]` writes `## [X.Y.Z] - YYYY-MM-DD`
   into [CHANGELOG.md](CHANGELOG.md), under `## [Unreleased]`, from the files in
   [`changes/`](changes) (one per change, [CONTRIBUTING.md](CONTRIBUTING.md#changelog-entries)),
   and deletes them: its sections in the order Added, Changed, Deprecated, Removed, Fixed,
   Security, and each section's entries in their files' names' order (rename a file to move its
   entry). Read the section through before merging.
   `python tools/release/roadmap.py assemble` puts the lines of [`roadmap/`](roadmap) into
   [ROADMAP.md](ROADMAP.md) and deletes their files; it changes nothing, and says which file to
   fix, when a line replaces an item it can't find. Then, by hand, "Done since" becomes the
   version's section, an empty `## Done since X.Y.Z` with its note takes its place, and the
   page's first lines name the version. The website's "Coming with version X.Y.Z" notes go by themselves.
2. Before the tag: on main, `python tools/i18n/translate.py --all` fills the texts the cycle added
   (it sends only the rows a catalog lacks; commit its catalogs in their own pull request).
   `python tools/i18n/complete_check.py` lists what is still missing per language; the release
   workflow runs it first and stops the release when any catalog lacks a row of `i18n/en.tsv`.
   The website likewise, after the version bump is merged (so release day's pages, with the new
   version and its changelog, are among the texts): `python tools/website/translate_site.py --all`
   with `GITHUB_TOKEN` (or `GH_TOKEN`) set, as GitHub's hourly limit without one leaves the
   contributors and the download rows out of the English build; then
   `python tools/website/site_complete_check.py`, which the release workflow runs too: every
   language must have every text the English site shows, today's and release day's.
   Pull requests are not gated: they add English only.
3. Once it is merged and verified, the tag `vX.Y.Z` on that commit. The release workflow checks
   the tag (`version.py check`), then builds, signs and publishes as before. The same tag builds
   the Android app (`.github/workflows/android-release.yml`), signs it with the release key on
   GitHub's runners and attaches its four APKs and their SHA256SUMS to the release by itself,
   whichever of the two workflows finishes last; the signed Google Play bundle is that run's
   artifact `android-release-play` ([android/RELEASING.md](android/RELEASING.md#making-a-release)
   has the steps, and the fallback on the maintainer's computer). Once the release is
   published it builds the Docker image (`.github/workflows/docker.yml`); when that didn't happen,
   `gh workflow run docker.yml -f tag=vX.Y.Z` builds it from the tag (`-f latest=false` for a
   release that isn't the newest).

## Opening the next cycle

Right after the release: a pull request "Main is X.Y.(Z+1)-pre.1" (or the next minor version's)
with `python tools/release/version.py set X.Y.Z-pre.1`. The changelog's `## [Unreleased]` stays
where it is (its note now names the coming version), and the cycle's changes gather in
`changes/` again. A later test build of the same
cycle is `-pre.2`, and so on.
