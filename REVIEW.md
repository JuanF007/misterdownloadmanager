# Review checklist

What to check in a pull request, by what its diff touches. Check only the items a diff
triggers; most PRs trigger a few. The reviewer reads this file from `main`, never from the PR
under review. A PR that changes this file, CI workflows, tests or the verify skill
(`.claude/skills/verify`) is reviewed against `main`'s copy, and more strictly.

An item is added when the same kind of miss has shown up in two pull requests and can be seen
from a diff. Items that stop earning their place are removed. An item a script can decide
becomes a CI rule instead (below), and leaves this list.

## Checked by CI

These no longer need a reviewer's eye; CI fails (or warns) with the place, the reason and the
fix. Exceptions are a `<rule>-ok: <reason>` comment on the line or the line above, or a line in
`tools/ci/lint_allowlist.txt`.

- `tools/ci/pr_body.py` (the PR description workflow, run from the base branch's copy): the
  description has `Verified:` and `Not verified:` lines; a change users see adds its
  roadmap line (a file in `roadmap/`, or an edit of ROADMAP.md) or says `Roadmap: none (<why>)`; a changelog entry (a file in `changes/`) likewise, as a warning;
  the description holds no local private path (`pr-private-path`); an agent's PR (Claude Code's
  footer) names issues with `Refs #N`, never `Fixes/Closes/Resolves #N` (`pr-refs`). A fork's PR
  is warned only, except for `pr-screenshots` and `pr-feature-issue`, which fail for forks too.
  It runs at once on every pull request, forks included (`pull_request_target`, through
  `tools/ci/pr_gate.py`, reading the pull request through the API only); an outside author's
  pull request that fails `pr-screenshots` is made a draft, labelled `needs-screenshots` and
  gets one comment listing what to capture.
- `tools/ci/lint_rules.py` (the `checks` job): a fixed sleep added to test code (`sleep`); a
  Windows API call outside `win32.rs` or a libc call outside `unix.rs` in the app
  (`platform-calls`); `allow(unsafe_code)` outside the files that own it (`unsafe-code`); a test
  or tool server listening beyond 127.0.0.1 (`loopback`); a script or test starting MDM without
  `MDM_DATA_DIR` (`data-dir`); a delete by a relative path or a wildcard (`delete-path`); a
  PowerShell function named after a built-in alias (`ps-alias`); a secret-shaped string
  (`secret`); an exported Android component not on the list (`android-exported`); an
  activity that opens web pages and also takes typed file links, which browsers then never offer
  as a download app (`android-download-target`); an `<activity-alias>` of a native activity
  without its `android.app.lib_name`, which then loads no library (`android-alias-lib-name`); a
  merge-conflict marker (`conflict-marker`); a changelog fragment in `changes/` that isn't one
  section's heading and one entry, or an entry written in CHANGELOG.md's `[Unreleased]`
  (`changelog`); a roadmap line in `roadmap/` with a wrong heading, no issue link or its end
  missing (`roadmap`), or one a pull request adds that replaces no item of ROADMAP.md, several,
  or one another file replaces (`roadmap-item`); a translation whose placeholders differ from its
  English (`translation-placeholders`: `i18n/*.tsv`, `extension/_locales`); `dbg!`, `todo!`,
  `unimplemented!`, or a `println!`/`eprintln!` outside a program's entry point in a crate that
  logs through tracing, in the crates' non-test code (`debug-code`); a local private path in a
  tracked file (`private-path`); a dead link to another page, heading or picture inside the docs
  and the website (`doc-links`); a CHANGELOG line, or a file of `changes/` or `roadmap/`, that names an attack
  (`security-wording`, a warning only); a new `format!` in the app that joins translated text
  to another value, unisolated, which turns in a right-to-left language (`bidi-join`).
- The Docs workflow (`.github/workflows/docs.yml`, for changes to the docs and the website):
  spelling with typos (MDM's words in `.typos.toml`) and the `doc-links` rule; links to other
  sites weekly, as a report that never fails.
- `tools/ci/changed_tests.py` (the `flaky` job, pull requests): every Rust test the pull
  request adds or edits (`#[test]`, `#[tokio::test]`; not a helper's change alone) runs 10 times
  in a row on Linux; one failure fails the job, named with its run number, and nothing is
  retried.
- `tools/i18n/reviewed_guard.py` (the translations job): a new or rewritten row of a
  non-English catalog that is the English text without `#, machine` (`english-row`).

What is left to judge:

- **Triggered by:** a new `<rule>-ok:` comment or a new line in `tools/ci/lint_allowlist.txt`
  (CI prints the allowlist lines a PR adds).
  - [ ] Its reason is true, and the exception is as narrow as it can be (a line, not a file).

## Every PR

- [ ] It was run the way a user runs it, as the verify skill says, and its `Verified:` and
      `Not verified:` lines say truly what was and wasn't.
- [ ] Its roadmap line (`roadmap/<branch>.md`) and its changelog entry (`changes/<branch>.md`) say what changed for
      users, in public-safe words, and a `Roadmap: none` or `Changelog: none` reason holds.
- [ ] Every visible change has screenshots (light, dark, de, ar). CI enforces the floor (`pr-screenshots`
      in `tools/ci/pr_body.py`: a changed window, page, add-on popup, Android screen or `i18n/en.tsv`
      needs an embedded image or `Screenshots: none (<why>)`; an outside author's new feature links
      its issue, `pr-feature-issue`); the review checks the pictures show
      each changed state and the reason holds.
- [ ] The review and the merge are for the same commit (merge with that commit's SHA).
- **Triggered by:** a new feature or a new thing users can do.
  - [ ] It has its own issue (an existing one reused, never a duplicate), linked from the PR.
  - [ ] README.md (its feature list), the website (the feature's page or help, translated) and
        the docs under `docs/` describe it, in the same PR.

## Files and paths

- **Triggered by:** a path built from anything a server, page, file, torrent or yt-dlp sent
  (names, ids, format ids, titles), joined to a folder.
  - [ ] Only a plain file name gets through: no `/`, `\`, `..`, drive letters or device names,
        on Windows as well as Linux and macOS. Prefer matching a folder's own entries by exact
        name over building a name to open.
- **Triggered by:** removing, replacing or renaming a file.
  - [ ] It can only touch a file MDM made for this download. What if the file is the user's
        finished one, is open, or changed since?

## Translations

- **Triggered by:** a new or changed user-visible text in the app.
  - [ ] It goes through `crate::i18n`; `tools/i18n/extract.py` was run and the catalogs carry it.
- **Triggered by:** a change under `extension/` that adds or renames a text.
  - [ ] `en/messages.json`, the catalogs and every `extension/_locales/*/messages.json` agree:
        `python tools/extension/locales.py` leaves no diff.
- **Triggered by:** a diff to any non-English `i18n/*.tsv`.
  - [ ] It only adds the PR's own new rows (marked `#, machine` when machine-made), or changes
        rows the PR is about (a translation fix); it never removes or rewrites another row.
        After a merge of `main`, compare each catalog with `main`'s: rows `main` has must still
        be there.

## Windows and their sizes

- **Triggered by:** a window's or dialog's size, frame, title bar or scale code.
  - [ ] The size is measured on the real window, not only worked out: check a theme that draws
        its own title bar as well as Classic, at more than 100% display scale, and on Windows 10
        frames if the code differs by version.
- **Triggered by:** a theme file, a caption style, the title bar's or the window frame's painting.
  - [ ] The theme matrix (`python tools/shots/make.py matrix`, tools/shots/README.md) was run
        against origin/main's build, for every theme, light and dark, at 100% and 125%, and with
        the systems whose frame the change touches imported (Windows 7 Basic and Classic for a
        frame drawn without composition); every crop it lists as changed is meant, and the PR
        shows its sheets.

## Merges and conflicts

- **Triggered by:** a merge of `main` into a branch with conflicts.
  - [ ] Only ROADMAP.md is resolved by keeping both sides; code conflicts are resolved by hand,
        compared with `main`, and CI compiles the result before the merge. A branch that still
        wrote its line in CHANGELOG.md's `[Unreleased]` keeps both sides there, then
        `python tools/release/changelog.py adopt` moves the line into `changes/`.
        ROADMAP.md conflicts only for branches that edit it; a new line is a file in `roadmap/`.

## Tests

- **Triggered by:** a new or changed test that waits on time, a process or the network.
  - [ ] It doesn't pass by luck: it waits for the thing itself (a `sleep-ok:` pause is a poll
        interval or the point of the test), and a margin that holds on a slow CI runner. CI's
        `flaky` job runs it 10 times on Linux; a Windows- or macOS-only test was run several
        times by hand. A flaky test is fixed or removed with the reason, never retried.

## CI scope

- **Triggered by:** a diff that adds a file the website's build reads, or changes a workflow's
  `paths` / `paths-ignore`.
  - [ ] A website-only change still runs none of the app's CI (the Windows, Linux and macOS
        builds): what only the site uses lives under `tools/website/` or is in `ci.yml`'s
        `paths-ignore`, `TEXT_ONLY` in `tools/ci/affected.py` (the same list) and `pages.yml`'s `paths` (`tools/security/tests/test_ci_paths.py` checks
        the build's imports).
- **Triggered by:** a diff where a crate reads a new file from outside its own folder
  (`include_str!`, `include_bytes!`, `build.rs`, a test opening a file), adds a folder or a kind
  of file, or changes `tools/ci/`.
  - [ ] What CI runs is decided by `tools/ci/affected.py` (Chromium's `gn analyze` idea: changed
        files, then the crates that own or read them, then every crate depending on those; a
        file no rule knows runs everything). A new file a crate reads is mapped to that crate in
        its `RULES`, a new folder is classified, and `tools/ci/tests` passes (it checks every
        tracked file and every such read). A pull request is judged by `main`'s copy of the
        analyzer; a change to it, a workflow or a root file runs everything.

## Supply chain

- **Triggered by:** a diff that touches build or tool configs (`*.config.*`, `package.json`
  scripts), test bootstrap files (`conftest.py`), fonts, pictures or other binary assets, editor
  task files (`.vscode/`), CI workflows, or `tools/security/` (the scan, its indicators and its
  allowlist).
  - [ ] Each such file was read whole, including the ends of long lines: nothing runs on install,
        when a folder opens or from an encoded string, and an asset is the format its name says.
  - [ ] The supply-chain scan passed, and each line the PR adds to `tools/security/allowlist.txt`
        says why it is safe, and was checked to be.

## Outside contributions

- **Triggered by:** a PR from outside the maintainers that touches `.github/`, build scripts,
  `Cargo.toml`, a test's expectations, this file or the verify skill.
  - [ ] Read every line; nothing reaches the network, secrets or the release, and no check got
        looser. Its code runs only in CI or on the Linux test machine.
