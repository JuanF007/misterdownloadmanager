"""tools/ci/affected.py: its decisions on known changes, and the guards that keep it honest.

The guards: every tracked file is classified (a new folder can't be skipped silently), every file
a crate reads from outside its own folder is mapped to that crate, and the workflows use the
analyzer and gate on it. Run: python3 -m unittest discover -s tools/ci/tests -v (needs git and
cargo, for `cargo metadata`).
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools" / "ci"))

import affected  # noqa: E402

GRAPH: affected.Graph
META: dict
TRACKED: list[str]


def setUpModule() -> None:
    global GRAPH, META, TRACKED
    META = affected.load_metadata(None)
    GRAPH = affected.Graph.from_metadata(META)
    out = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, capture_output=True, text=True,
                         encoding="utf-8", check=True).stdout
    TRACKED = sorted(f for f in out.split("\0") if f)


def run(*files: str, event: str = "pull_request", diff: dict | None = None) -> affected.Decision:
    return affected.analyze(list(files), GRAPH, event, diff, affected.fuzz_crates())


class GoldenCases(unittest.TestCase):
    """The owner's cases: what a typical change runs."""

    def test_docs_alone_build_nothing(self):
        d = run("docs/index.md", "docs/images/help/view-theme.webp", "ROADMAP.md", "changes/x.md")
        self.assertEqual(d.mode, "scoped")
        self.assertFalse(d.rust())
        o = d.outputs()
        for flag in ("android", "fuzz", "extension", "translations"):
            self.assertEqual(o[flag], "false", flag)
        # With code beside them, the docs count again: the app's tests read them.
        d = run("docs/index.md", "LICENSE")
        self.assertIn("mdm-app", d.affected)
        # Elsewhere than on a pull request, everything runs.
        self.assertEqual(run("docs/index.md", event="schedule").mode, "full")

    def test_website_only_builds_no_rust(self):
        d = run("website/index.html", "website/main.js", "tools/website/build.py", "README.md")
        self.assertEqual(d.mode, "scoped")
        self.assertFalse(d.rust())
        self.assertEqual(d.affected, {})
        o = d.outputs()
        for flag in ("rust", "android", "fuzz", "extension", "translations"):
            self.assertEqual(o[flag], "false", flag)
        # The site's scripts are CodeQL's (JavaScript) all the same.
        self.assertEqual(d.codeql_languages(), ["javascript-typescript"])

    def test_mcp_only_is_mdm_mcp_on_linux(self):
        d = run("crates/mcp/src/lib.rs")
        self.assertEqual(d.mode, "scoped")
        self.assertEqual(d.cargo_args(), "-p mdm-mcp")
        self.assertEqual(d.legs(), [{"os": "ubuntu-24.04"}])
        o = d.outputs()
        self.assertEqual((o["android"], o["fuzz"], o["extension"]), ("false", "false", "false"))
        self.assertEqual(d.codeql_languages(), ["rust"])

    def test_app_ui_change_runs_app_on_linux_and_windows(self):
        d = run("crates/app/src/dialogs.rs")
        self.assertIn("mdm-app", d.affected)
        self.assertEqual(sorted(leg["os"] for leg in d.legs()), ["ubuntu-24.04", "windows-latest"])
        self.assertNotIn("mdm-engine", d.affected)
        self.assertEqual(d.outputs()["android"], "true")  # the phone app embeds the app

    def test_unix_rs_includes_macos(self):
        d = run("crates/app/src/unix.rs")
        self.assertIn("macos-latest", [leg["os"] for leg in d.legs()])
        # crates/crash/tests/in_frame.rs reads it.
        self.assertIn("mdm-crash", d.affected)

    def test_cargo_lock_is_full(self):
        d = run("Cargo.lock", "crates/mcp/src/lib.rs")
        self.assertEqual(d.mode, "full")
        self.assertEqual(d.cargo_args(), "--workspace")
        self.assertEqual(len(d.legs()), 3)
        o = d.outputs()
        self.assertEqual((o["android"], o["fuzz"], o["extension"], o["translations"]),
                         ("true", "true", "true", "true"))
        self.assertEqual(d.codeql_languages(), affected.CODEQL_LANGUAGES)

    def test_codeql_rust_only_for_rust_sources(self):
        # Rust's sources, manifests and toolchain, CodeQL's configuration and workflow: Rust.
        for f in ("crates/engine/src/lib.rs", "crates/app/build.rs", "crates/mcp/Cargo.toml",
                  "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo/config.toml",
                  ".github/codeql/codeql-config.yml", ".github/workflows/codeql.yml"):
            self.assertIn("rust", run(f).codeql_languages(), f)
        # A crate reached only through a file it reads, a crate's asset, another workflow or root
        # file (everything else runs): no Rust; JavaScript and the workflows as before.
        for f in ("i18n/de.tsv", "docs/index.md", "crates/app/assets/icons/app/mdm-256.png",
                  "android/app/build.gradle.kts", "tools/ci/affected.py"):
            self.assertNotIn("rust", run(f).codeql_languages(), f)
        self.assertEqual(run(".github/workflows/android.yml").codeql_languages(),
                         ["javascript-typescript", "actions"])
        self.assertEqual(run("crates/engine/src/lib.rs", "extension/popup.js").codeql_languages(),
                         ["rust", "javascript-typescript"])
        # Main, the weekly run and manual runs: every language; nothing judged: every language.
        for event in ("push", "schedule", "workflow_dispatch"):
            self.assertEqual(run(event=event).codeql_languages(), affected.CODEQL_LANGUAGES, event)
        d = affected.Decision()
        d.full("analyzer error: boom")
        self.assertEqual(d.codeql_languages(), affected.CODEQL_LANGUAGES)

    def test_a_catalog_runs_the_app(self):
        d = run("i18n/de.tsv")
        self.assertIn("mdm-app", d.changed_crates)
        self.assertEqual(d.outputs()["translations"], "true")
        self.assertEqual(d.outputs()["extension"], "true")  # its locale files come from the catalogs

    def test_an_unknown_path_is_full(self):
        d = run("somewhere-new/thing.txt")
        self.assertEqual(d.mode, "full")
        self.assertEqual(d.unmatched, ["somewhere-new/thing.txt"])
        self.assertIn("somewhere-new/thing.txt", d.reason)


class Closure(unittest.TestCase):
    def test_labserver_reaches_its_testers(self):
        d = run("crates/labserver/src/lib.rs")
        for c in ("mdm-engine", "mdm-tools", "mdm-debrid", "mdm-app", "mdm-android", "mdm-cli"):
            self.assertIn(c, d.affected)
        self.assertNotIn("mdm-mcp", d.affected)
        self.assertEqual(d.affected["mdm-engine"], "depends on mdm-labserver")

    def test_ipc_reaches_mcp_and_nmhost(self):
        d = run("crates/ipc/src/lib.rs")
        for c in ("mdm-mcp", "mdm-nmhost", "mdm-aria2", "mdm-app"):
            self.assertIn(c, d.affected)

    def test_mcp_alone_is_itself(self):
        self.assertEqual(set(run("crates/mcp/Cargo.toml").affected), {"mdm-mcp"})

    def test_a_deleted_file_counts_by_its_path(self):
        d = run("crates/geo/src/gone.rs")
        self.assertIn("mdm-geo", d.changed_crates)

    def test_every_crate_is_in_the_graph(self):
        names = {p["name"] for p in META["packages"]}
        self.assertEqual(set(GRAPH.deps), names)
        self.assertGreaterEqual(len(names), 18)

    def test_the_fuzz_targets_crates(self):
        fuzz = affected.fuzz_crates()
        self.assertTrue(fuzz and fuzz <= set(GRAPH.deps), fuzz)
        self.assertEqual(run("crates/cnl/src/lib.rs").outputs()["fuzz"], "true")
        self.assertEqual(run("crates/engine/src/lib.rs").outputs()["fuzz"], "true")
        self.assertEqual(run("crates/geo/src/lib.rs").outputs()["fuzz"], "false")
        self.assertEqual(run("fuzz/fuzz_targets/hls.rs").outputs()["fuzz"], "true")


class Systems(unittest.TestCase):
    def test_windows_gated_lines(self):
        diff = {"crates/engine/src/net.rs": [" fn a() {}", "+#[cfg(windows)]", "+fn b() {}"]}
        d = run("crates/engine/src/net.rs", diff=diff)
        self.assertEqual([leg["os"] for leg in d.legs()], ["windows-latest", "ubuntu-24.04"])

    def test_macos_gated_lines(self):
        diff = {"crates/tools/src/x.rs": ['+#[cfg(target_os = "macos")]', "+fn b() {}"]}
        d = run("crates/tools/src/x.rs", diff=diff)
        self.assertEqual([leg["os"] for leg in d.legs()], ["ubuntu-24.04", "macos-latest"])

    def test_a_negated_gate_runs_both(self):
        diff = {"crates/tools/src/x.rs": ["+#[cfg(not(target_os = \"linux\"))]"]}
        self.assertEqual(len(run("crates/tools/src/x.rs", diff=diff).legs()), 3)

    def test_desktop_only_code_stays_on_linux(self):
        diff = {"crates/app/src/x.rs": ['+#[cfg(not(target_os = "android"))]']}
        self.assertEqual(run("crates/engine/src/x.rs", diff={"crates/engine/src/x.rs": diff["crates/app/src/x.rs"]})
                         .legs(), [{"os": "ubuntu-24.04"}])
        diff = {"crates/engine/src/x.rs": ['+#[cfg(not(target_os = "linux"))]']}
        self.assertEqual(len(run("crates/engine/src/x.rs", diff=diff).legs()), 3)

    def test_portable_lines_stay_on_linux(self):
        diff = {"crates/engine/src/net.rs": ["+fn b() {}", '+#[cfg(test)]']}
        self.assertEqual(run("crates/engine/src/net.rs", diff=diff).legs(), [{"os": "ubuntu-24.04"}])

    def test_win32_and_installer_and_nmhost(self):
        self.assertIn("windows", run("crates/nmhost/src/win32.rs").flags)
        self.assertIn("windows", run("tools/installer/mdm.iss").flags)
        self.assertNotIn("windows", run("tools/installer/build-linux.sh").flags)
        self.assertIn("macos", run("tools/installer/build-macos.sh").flags)
        self.assertIn("macos", run("tools/safari/selftest.sh").flags)

    def test_a_gated_module_file(self):
        # crates/app/src/lib.rs (or main.rs) declares win32 under cfg(windows); its file name is
        # enough even with no cfg in the diff.
        mods = affected.gated_modules(GRAPH, "crates/app")
        self.assertIn("windows", mods.get("win32", set()))

    def test_full_runs_every_processor_outside_pull_requests(self):
        for event in ("push", "schedule", "workflow_dispatch", "merge_group"):
            d = run("crates/mcp/src/lib.rs", event=event)
            self.assertEqual(d.mode, "full", event)
            self.assertEqual(len(d.legs()), 6, event)
            self.assertEqual(d.outputs()["translations"], "false", event)  # a pull request's guard


class OtherJobs(unittest.TestCase):
    def test_the_extensions_inputs(self):
        for f in ("extension/background.js", "tools/extension/test.mjs", "crates/ipc/src/extension.rs"):
            self.assertEqual(run(f).outputs()["extension"], "true", f)
        self.assertEqual(run("crates/engine/src/lib.rs").outputs()["extension"], "false")

    def test_android(self):
        for f in ("android/app/build.gradle.kts", "tools/android/smoke.sh", "crates/adblock/src/lib.rs",
                  "tools/ffmpeg/build.sh", "tools/ffmpeg/components.txt"):
            self.assertEqual(run(f).outputs()["android"], "true", f)
        self.assertEqual(run("crates/nmhost/src/main.rs").outputs()["android"], "false")

    def test_phone_shots(self):
        # What the phone's screens show: the app, the Android project, the catalogs, the script.
        for f in ("crates/app/src/phonekit.rs", "crates/app/src/theme.rs", "crates/android/src/lib.rs",
                  "android/app/src/main/res/values/colors.xml", "i18n/de.tsv",
                  "tools/shots/android.sh", "tools/android/device.sh", "Cargo.lock"):
            o = run(f).outputs()
            self.assertEqual((o["android"], o["phone_shots"]), ("true", "true"), f)
        # Android runs, its screens don't: the engine, the build and smoke tools, Windows-only code.
        for f in ("crates/engine/src/lib.rs", "tools/android/smoke.sh", "tools/android/build-android.mjs",
                  "tools/ffmpeg/build.sh", "crates/app/src/win32.rs"):
            o = run(f).outputs()
            self.assertEqual((o["android"], o["phone_shots"]), ("true", "false"), f)
        # No Android, no screens; main and manual runs take them.
        self.assertEqual(run("crates/nmhost/src/main.rs").outputs()["phone_shots"], "false")
        self.assertEqual(run("README.md", event="push").outputs()["phone_shots"], "true")

    def test_store_compliance(self):
        # What the merged release manifests are made of, and the job itself.
        for f in ("android/app/src/main/AndroidManifest.xml", "android/app/build.gradle.kts",
                  "android/build.gradle.kts", "android/gradle/verification-metadata.xml",
                  "android/app/src/main/res/xml/network_security_config.xml",
                  ".github/workflows/android.yml"):
            self.assertEqual(run(f).outputs()["store"], "true", f)
        # Android runs, the audit doesn't: Kotlin, the app's Rust, the build tools; nor a full run
        # for something else (a Cargo.lock bump, another workflow).
        for f in ("android/app/src/main/java/com/misterdownloadmanager/android/MainActivity.kt",
                  "android/app/src/main/res/values/colors.xml", "crates/app/src/phonekit.rs",
                  "tools/android/build-android.mjs", "Cargo.lock", ".github/workflows/ci.yml"):
            o = run(f).outputs()
            self.assertEqual((o["android"], o["store"]), ("true", "false"), f)
        self.assertEqual(run("README.md").outputs()["store"], "false")
        # Main and manual runs always; nothing judged (no base, an error) runs it.
        self.assertEqual(run("README.md", event="push").outputs()["store"], "true")
        d = affected.Decision()
        d.full("no base commit to compare with")
        self.assertEqual(d.outputs()["store"], "true")


class Content(unittest.TestCase):
    def test_a_help_link_anywhere_is_the_apps(self):
        diff = {"crates/mcp/src/lib.rs": ['+    let u = "https://misterdownloadmanager.com/help/x.html";']}
        self.assertIn("mdm-app", run("crates/mcp/src/lib.rs", diff=diff).affected)
        diff = {"extension/popup.js": ['+  open("https://misterdownloadmanager.com/help/");']}
        self.assertIn("mdm-app", run("extension/popup.js", diff=diff).affected)


class FailsSafe(unittest.TestCase):
    def test_no_base_is_full(self):
        for base in (None, "", "0" * 40):
            d = affected.decide(base, "HEAD", "pull_request", None, None)
            self.assertEqual(d.mode, "full", base)

    def test_a_real_diff_with_nothing_in_it(self):
        d = affected.decide("HEAD", "HEAD", "pull_request", None, None)
        self.assertEqual((d.mode, d.reason, d.rust()), ("scoped", "no changed files", False))

    def test_an_unknown_base_is_full(self):
        d = affected.decide("1234567890abcdef1234567890abcdef12345678", "HEAD", "pull_request", None, None)
        self.assertEqual(d.mode, "full")
        self.assertIn("analyzer error", d.reason)

    def test_metadata_failing_is_full(self):
        d = affected.decide("HEAD", "HEAD", "pull_request", None, str(ROOT / "no-such-metadata.json"))
        self.assertEqual(d.mode, "full")
        self.assertIn("cargo metadata failed", d.reason)

    def test_the_command_writes_outputs_and_summary(self):
        with tempfile.TemporaryDirectory() as tmp:
            files, out, summ = (Path(tmp) / n for n in ("files.txt", "out.txt", "summary.md"))
            files.write_text("crates/mcp/src/lib.rs\n", encoding="utf-8")
            env = {**os.environ, "GITHUB_OUTPUT": str(out), "GITHUB_STEP_SUMMARY": str(summ)}
            r = subprocess.run([sys.executable, str(ROOT / "tools/ci/affected.py"), "--files-from",
                                str(files), "--github-output", "--summary"], cwd=ROOT, env=env,
                               capture_output=True, text=True, encoding="utf-8")
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertEqual(json.loads(r.stdout)["cargo_args"], "-p mdm-mcp")
            lines = dict(ln.split("=", 1) for ln in out.read_text(encoding="utf-8").splitlines())
            self.assertEqual(lines["cargo_args"], "-p mdm-mcp")
            self.assertEqual(json.loads(lines["matrix"]), [{"os": "ubuntu-24.04"}])
            self.assertEqual(lines["rust"], "true")
            text = summ.read_text(encoding="utf-8")
            self.assertIn("mdm-mcp", text)
            self.assertIn("ubuntu-24.04", text)

    def test_outputs_are_single_lines(self):
        d = run("bad\nname=x")
        for k, v in d.outputs().items():
            self.assertNotIn("\n", v, k)
            self.assertNotIn("\r", v, k)

    def test_a_matrix_is_never_empty(self):
        self.assertTrue(json.loads(run("website/index.html").outputs()["matrix"]))
        self.assertTrue(json.loads(run("website/index.html").outputs()["codeql_languages"]))


class EveryFileIsClassified(unittest.TestCase):
    """A file no rule knows makes every pull request touching it a full run: fine as a safety
    net, but every file of today has a rule (inert, a crate, an input or a full run), so a new
    folder shows here first and gets one."""

    def test_every_tracked_file(self):
        unknown = []
        for f in TRACKED:
            owner, rules, full, inert = affected.classify(f, GRAPH)
            if not (owner or rules or full or inert):
                unknown.append(f)
        self.assertEqual(unknown, [], "add these to tools/ci/affected.py's RULES or INERT")


# Reads of whole folders that a content rule covers instead of a path rule: help.rs' test walks
# every crate's and the extension's sources for links to the guide; a changed line with such a
# link anywhere is the app's (affected.HELP_LINK; Content above).
CONTENT_COVERED = {
    ("crates/app/src/help.rs", "crates"),
    ("crates/app/src/help.rs", "extension"),
}

# Folders a crate reads only some files of: (source, folder) -> the files' glob, and a word the
# source must still contain for that to hold.
NARROWED = {
    ("crates/app/build.rs", "i18n"): ("i18n/*.tsv", '"tsv"'),
    ("crates/app/src/theme.rs", "i18n"): ("i18n/*.tsv", ".tsv"),
    ("crates/app/src/i18n.rs", "i18n"): ("i18n/*.tsv", ".tsv"),
}
# Names the scan finds that aren't the repository's file: (source, path) -> why.
NOT_READS = {
    ("crates/app/src/help.rs", "CHANGELOG.md"): "a test's own temporary release folder",
}

INCLUDE = re.compile(r'include_(?:str|bytes)!\(\s*"([^"]+)"')
INCLUDE_CONCAT_DIR = re.compile(
    r'include_(?:str|bytes)!\(\s*concat!\(\s*env!\(\s*"CARGO_MANIFEST_DIR"\s*\)\s*,\s*"([^"]+)"')
INCLUDE_CONCAT = re.compile(r'include_(?:str|bytes)!\(\s*concat!\(\s*"([^"]+)"')
MANIFEST_JOIN = re.compile(r'env!\(\s*"CARGO_MANIFEST_DIR"\s*\)\s*\)?\s*\.join\(\s*"([^"]+)"')
MANIFEST_CONCAT = re.compile(r'concat!\(\s*env!\(\s*"CARGO_MANIFEST_DIR"\s*\)\s*,\s*"([^"]+)"')
PATH_ATTR = re.compile(r'#\[path\s*=\s*"([^"]+)"\]')
RERUN = re.compile(r'rerun-if-changed=([^"\s{}]+)')
UP_LITERAL = re.compile(r'"((?:\.\./)+[\w.][^"\\]*)"')
JOIN = re.compile(r'\.join\(\s*"([^"]+)"')


def rel(p: Path) -> str | None:
    """`p` relative to the repository, or None outside it."""
    try:
        return Path(os.path.normpath(p)).relative_to(ROOT).as_posix()
    except ValueError:
        return None


def reads() -> list[tuple[str, str, str]]:
    """(reading crate, source file, path it names) for each file or folder a crate's code names."""
    out = []
    for crate_dir, name in GRAPH.dirs.items():
        cdir = ROOT / crate_dir
        for f in TRACKED:
            if not f.startswith(crate_dir + "/") or not f.endswith(".rs"):
                continue
            src = ROOT / f
            text = src.read_text(encoding="utf-8", errors="replace")
            found: list[Path] = []
            found += [src.parent / m for m in INCLUDE.findall(text)]
            found += [src.parent / m for m in INCLUDE_CONCAT.findall(text)]
            found += [cdir / m.lstrip("/") for m in INCLUDE_CONCAT_DIR.findall(text)]
            found += [src.parent / m for m in PATH_ATTR.findall(text)]
            bases = [cdir / m.lstrip("/") for m in MANIFEST_JOIN.findall(text) + MANIFEST_CONCAT.findall(text)]
            found += bases
            if src.name == "build.rs":
                found += [cdir / m for m in RERUN.findall(text)]
            for m in UP_LITERAL.findall(text):
                found += [cdir / m, src.parent / m]
            # A base outside the crate (the repository's root): the file's other joins on it.
            for b in bases:
                rb = rel(b)
                if rb is not None and not (rb + "/").startswith(crate_dir + "/") and (ROOT / rb).is_dir():
                    found += [ROOT / rb / m for m in JOIN.findall(text)]
            for p in found:
                r = rel(p)
                if r is None or r in ("", "."):
                    continue
                if r == crate_dir or r.startswith(crate_dir + "/"):
                    continue
                if (ROOT / r).exists():
                    out.append((name, f, r))
    return sorted(set(out))


class EveryReadIsMapped(unittest.TestCase):
    """A file a crate reads from outside its folder (include_str!, include_bytes!, build.rs, a
    test's read) must make that crate affected when it changes, or the crate's tests would skip a
    change that breaks them."""

    def test_the_scan_finds_the_known_reads(self):
        found = {(c, r) for c, _, r in reads()}
        for want in [("mdm-app", "i18n"), ("mdm-app", ".github/ISSUE_TEMPLATE/bug.yml"),
                     ("mdm-app", "tools/installer/build-linux.sh"), ("mdm-app", "docs"),
                     ("mdm-crash", "crates/app/src/unix.rs"),
                     ("mdm-ipc", "docs/automation-api.schema.json"),
                     ("mdm-tools", "tools/release/ffmpeg-builds.txt"),
                     ("mdm-tools", "tools/installer/mdm.iss"),
                     ("mdm-engine", "fuzz/seeds/zip_directory/classic")]:
            self.assertIn(want, found)

    def test_every_read_is_mapped(self):
        tracked = set(TRACKED)
        missing = []
        for crate, src, target in reads():
            if (src, target) in CONTENT_COVERED or (src, target) in NOT_READS:
                continue
            files = [target] if target in tracked else [f for f in TRACKED if f.startswith(target + "/")]
            if (src, target) in NARROWED:
                glob, word = NARROWED[(src, target)]
                self.assertIn(word, (ROOT / src).read_text(encoding="utf-8"), (src, target))
                files = [f for f in files if affected.matches(f, glob)]
                self.assertTrue(files, (src, target))
            for f in files:
                # Beside a file nothing reads: docs alone build nothing (TEXT_ONLY).
                d = run(f, "LICENSE")
                if d.mode != "full" and crate not in d.affected:
                    missing.append(f"{f} (read by {src})")
        self.assertEqual(missing, [], "map these in tools/ci/affected.py's RULES to the crate that reads them")

    def test_content_covered_reads_are_still_whole_folder_walks(self):
        found = {(s, r) for _, s, r in reads()}
        for pair in [*CONTENT_COVERED, *NARROWED, *NOT_READS]:
            self.assertIn(pair, found, "no longer found: drop it from this file's tables")


class Workflows(unittest.TestCase):
    WF = ROOT / ".github" / "workflows"
    # Pull-request workflows that build or test the code, each gated by the analyzer.
    GATED = ["ci.yml", "android.yml", "codeql.yml", "cflite_pr.yml"]

    def test_gated_workflows_run_the_analyzer(self):
        action = (ROOT / ".github" / "actions" / "affected" / "action.yml").read_text(encoding="utf-8")
        self.assertIn("tools/ci/affected.py", action)
        # The base branch's copy judges a pull request.
        self.assertIn('git show "HEAD^1:$analyzer"', action)
        for out in affected.Decision().outputs():
            self.assertIn(f"steps.decide.outputs.{out} }}}}", action, out)
        for wf in self.GATED:
            text = (self.WF / wf).read_text(encoding="utf-8")
            self.assertIn("uses: ./.github/actions/affected", text, wf)
            self.assertIn("fetch-depth: 2", text, wf)
            # Every job but the plan waits for it and is gated on it.
            jobs = re.findall(r"^  ([\w-]+):\s*$", text.split("\njobs:\n", 1)[1], re.M)
            for job in jobs:
                # ci-ok and the nightly's issue follow every job; checks runs on every run.
                if job in ("plan", "ci-ok", "nightly-issue", "checks"):
                    continue
                block = text.split(f"\n  {job}:\n", 1)[1].split("\n\n  ", 1)[0]
                # `needs: plan`, or a list that starts with it.
                self.assertRegex(block, r"needs: (?:plan|\[plan(?:, [\w-]+)*\])\n\s+(?:#.*\n\s+)*if: "
                                 r".*needs\.plan\.outputs\.", f"{wf}: {job}")

    def test_no_other_pull_request_workflow_builds_the_code(self):
        for wf in sorted(self.WF.glob("*.yml")):
            text = wf.read_text(encoding="utf-8")
            if wf.name in self.GATED or not re.search(r"^  pull_request:", text, re.M):
                continue
            self.assertNotRegex(text, r"\bcargo (build|test|clippy)|build_fuzzers|gradle ",
                                f"{wf.name} builds on pull requests without tools/ci/affected.py")

    def test_ci_ok_needs_every_job(self):
        text = (self.WF / "ci.yml").read_text(encoding="utf-8")
        jobs_block = text.split("\njobs:\n", 1)[1]
        jobs = re.findall(r"^  ([\w-]+):\s*$", jobs_block, re.M)
        self.assertIn("ci-ok", jobs)
        block = jobs_block.split("\n  ci-ok:\n", 1)[1].split("\n  nightly-issue:", 1)[0]
        self.assertRegex(block, r"if: always\(\)")
        needs = re.search(r"needs: \[([^\]]*)\]", block).group(1)
        listed = {n.strip() for n in needs.split(",")}
        self.assertEqual(listed, set(jobs) - {"ci-ok", "nightly-issue"})

    def test_text_only_and_paths_ignore_agree(self):
        # What a push skips (ci.yml's paths-ignore) is what a pull request builds nothing for
        # (TEXT_ONLY): inert, or the app's docs (read by the nightly): never a root file.
        sys.path.insert(0, str(ROOT / "tools" / "security" / "tests"))
        import test_ci_paths
        self.assertEqual(test_ci_paths.listed("ci.yml", "push", "paths-ignore"), affected.TEXT_ONLY)
        for g in affected.TEXT_ONLY:
            self.assertFalse(any(affected.matches(g, p) for p in affected.ROOT_FULL), g)

    def test_ci_runs_on_every_pull_request(self):
        # main takes a pull request only with ci.yml's "CI passed" result: a filter on the paths
        # would leave some without one, and they could never be merged.
        text = (self.WF / "ci.yml").read_text(encoding="utf-8")
        self.assertRegex(text, r"(?m)^  pull_request:\n(?!    )")
        self.assertIn("\n    name: CI passed\n    if: always()\n", text)


if __name__ == "__main__":
    unittest.main()
