#!/usr/bin/env python3
"""Which CI jobs a change needs: the crates it affects, the systems to build them on, and the
other workflows (Android, CodeQL, fuzzing, the browser extension, the translations guard).

    python3 tools/ci/affected.py --base <sha> [--head HEAD] [--event pull_request]
                                 [--files-from FILE] [--metadata FILE]
                                 [--github-output] [--summary]

Like Chromium's `gn analyze`: the changed files are mapped to the crates that own them or read
them, then to every crate that depends on those (cargo metadata, dev-dependencies included), and
anything it can't decide runs everything. A full run is chosen for every event but a pull
request (main's pushes, the nightly, manual runs), for a root file (Cargo.lock, the toolchain,
the workflows, this analyzer), for a file no rule knows, and for any error (a missing base, git
or cargo failing, a bug here). It never exits non-zero: a failure is a full run, said so.

Pull requests: Linux runs every affected crate; Windows only when the app's own files, a
Windows-only file or a `cfg(windows)` part of the diff changed; macOS only for unix.rs, a
`cfg(unix)` / `cfg(target_os = "macos")` part or the macOS build scripts. Main and the nightly
run every system and processor, which is what catches a break the scoped legs missed.

Standard library only (it runs before anything is installed). Its tests: tools/ci/tests.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# Events that always run everything: only a pull request is scoped.
SCOPED_EVENTS = {"pull_request"}

# A change here runs everything: the whole build, every workflow's inputs, or this analyzer.
ROOT_FULL = [
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "clippy.toml",
    ".cargo/**",
    ".gitattributes",
    ".github/workflows/**",
    ".github/actions/**",
    "tools/ci/**",
    # Windows 7's build: its toolchain and the windows-link fork's check (a patch in every build).
    "tools/win7/**",
    "deny.toml",
    # The version's forms for every build that isn't Rust's (the installers, the add-on's pack, the
    # release workflows): tools/release/version.py, Cargo.toml's one reader.
    "tools/release/version.py",
]

# Inputs outside a crate's own folder, and what they affect. Every rule that matches a file
# applies (a crate's own files get their crate as well). `crates` are package names; `flags`:
#   windows / macos - that system's leg (pull requests; full runs have every leg)
#   android, fuzz, extension, translations - those jobs
#   phone-shots - the phone's screens (android.yml's shots job), when android runs too
#   codeql - every CodeQL language
# A new file a crate reads (include_str!, include_bytes!, build.rs, a test reading a file) must be
# matched here or lie inside the crate: tools/ci/tests checks every such read.
@dataclass(frozen=True)
class Rule:
    pattern: str
    crates: tuple[str, ...] = ()
    flags: tuple[str, ...] = ()
    why: str = ""
    unless: tuple[str, ...] = ()  # paths this rule leaves to the others


RULES = [
    # The app itself: Windows is its main system, so any change to it runs there.
    Rule("crates/app/**", flags=("windows",), why="the app runs on Windows first"),
    # The phone's screens are drawn by mdm-app and mdm-android (Windows-only code aside).
    Rule("crates/app/**", flags=("phone-shots",), why="the phone's screens are the app's",
         unless=("**/win32.rs", "**/*.md")),
    Rule("crates/android/**", flags=("phone-shots",), why="the phone's screens are the app's",
         unless=("**/*.md",)),
    # Windows- and unix-only files, wherever they are.
    Rule("**/win32.rs", flags=("windows",), why="Windows-only code"),
    Rule("**/unix.rs", flags=("macos",), why="unix-only code (Linux and macOS)"),
    # A crate's manifest can add a dependency for one system only.
    Rule("crates/*/Cargo.toml", flags=("windows", "macos"), why="a crate's manifest"),
    Rule("crates/*/build.rs", flags=("windows",), why="a build script"),
    # The browser's native host: Windows' registry side, and the macOS leg runs Safari's relay.
    Rule("crates/nmhost/**", flags=("windows", "macos"), why="the native host (Windows, Safari)"),
    # crates/crash/tests/in_frame.rs reads the app's unix.rs; remote serves the app's icon.
    Rule("crates/app/src/unix.rs", crates=("mdm-crash",), why="read by mdm-crash's tests"),
    # minidumper, patched in from third_party/ (Cargo.toml's [patch.crates-io]): the crash
    # monitor's server, with code for each system.
    Rule("third_party/minidumper/**", crates=("mdm-crash",), flags=("windows", "macos"),
         why="minidumper, patched in: the crash monitor's server"),
    Rule("crates/app/assets/icons/app/mdm-256.png", crates=("mdm-remote",), why="mdm-remote serves it"),
    Rule("crates/app/assets/icons/app/mdm.ico", crates=("mdm-cli", "mdm-mcp", "mdm-nmhost"),
         why="the helper programs' build scripts embed it"),
    # The app's catalogs (build.rs packs them; theme.rs' tests read them; the extension's
    # locale files are made from them; the translations guard reads them).
    Rule("i18n/*.tsv", crates=("mdm-app",), flags=("extension", "translations", "phone-shots"),
         why="the app's catalogs"),
    Rule("i18n/style/**", flags=("translations",), why="the translators' style guides"),
    Rule("i18n/terms/**", flags=("translations",), why="the translators' terms"),
    Rule("tools/i18n/**", flags=("translations",), why="the catalog tools"),
    # include_str! of the issue templates (crash report, bug report).
    Rule(".github/ISSUE_TEMPLATE/bug.yml", crates=("mdm-app",), why="include_str! in help.rs"),
    Rule(".github/ISSUE_TEMPLATE/crash.yml", crates=("mdm-app",), why="include_str! in crashui.rs"),
    # The user's guide: help.rs' tests check every page and section the app links to.
    Rule("docs/**", crates=("mdm-app",), why="the app's help links are checked against docs/"),
    Rule("tools/website/sitei18n.py", crates=("mdm-app",), why="help.rs checks the site's languages"),
    Rule("docs/automation-api.schema.json", crates=("mdm-ipc",), why="mdm-ipc's tests read the schema"),
    # The engine's tests read the fuzz seeds of the zip reader.
    Rule("fuzz/seeds/zip_directory/**", crates=("mdm-engine",), why="mdm-engine's tests read them"),
    Rule("fuzz/**", flags=("fuzz",), why="the fuzz targets"),
    Rule(".clusterfuzzlite/**", flags=("fuzz",), why="the fuzzing build"),
    # The built-in User-Agent list a video look-up tries (#2559).
    Rule("data/user-agents.json", crates=("mdm-tools",), why="include_str! in agents.rs"),
    # mdm-tools reads the FFmpeg build list: the build its Windows installer brings (#2350), and its tests.
    Rule("tools/release/ffmpeg-builds.txt", crates=("mdm-tools",), why="include_str! in ffmpeg.rs and mesa.rs"),
    # The version's truth table: mdm-version's tests and the extension's (displayVersion) read it.
    Rule("tools/release/version-cases.json", crates=("mdm-version",), flags=("extension",),
         why="include_str! in mdm-version's tests; tools/extension/test.mjs"),
    # The changelog's fragments (changes/): the Play release notes read them as changelog.py
    # does, both tested against the same cases (tools/android/release-meta.test.mjs).
    Rule("tools/release/changelog.py", flags=("android",), why="release-meta.mjs reads changes/ the same way"),
    Rule("tools/release/changelog-cases.json", flags=("android",), why="release-meta.test.mjs reads it"),
    # Installers: their scripts name the files the updater looks for (mdm-tools' update.rs
    # reads them; the app's lib.rs reads Linux's); the rest is Windows' and macOS'.
    Rule("tools/installer/build-linux.sh", crates=("mdm-app", "mdm-tools"),
         why="include_str! in the app's lib.rs and mdm-tools' update.rs"),
    Rule("tools/installer/build.ps1", crates=("mdm-tools",), why="include_str! in update.rs and ffmpeg.rs"),
    Rule("tools/installer/mdm.iss", crates=("mdm-tools",), why="include_str! in update.rs and ffmpeg.rs"),
    Rule("tools/installer/build-macos.sh", crates=("mdm-app",), flags=("macos",), why="the macOS build"),
    Rule("tools/installer/**", crates=("mdm-app",), flags=("windows",), why="the Windows installer",
         unless=("tools/installer/build-linux.sh", "tools/installer/build-macos.sh")),
    Rule("tools/safari/**", crates=("mdm-nmhost",), flags=("macos",), why="Safari's relay, tested on macOS"),
    # Android: the Gradle project and its tools.
    # phonebrowser.rs' tests check every text the browser's Kotlin side shows is translated.
    Rule("android/app/src/main/java/com/misterdownloadmanager/android/*.kt", crates=("mdm-app",),
         flags=("android", "phone-shots"), why="phonebrowser.rs' tests read the browser's texts"),
    Rule("android/**", flags=("android", "phone-shots"), why="the Android project",
         unless=("**/*.md",)),
    Rule("tools/android/**", flags=("android",), why="the Android build tools"),
    Rule("tools/android/device.sh", flags=("phone-shots",), why="tools/shots/android.sh runs on it"),
    Rule("tools/shots/android.sh", flags=("android", "phone-shots"), why="the phone's screenshots"),
    # MDM's own ffmpeg: its recipe builds the APK's (android/app/build.gradle.kts, slimFfmpeg);
    # its Windows targets are checked by their own workflow (ffmpeg.yml); the ffmpeg MDM installs
    # on Windows comes from github.com/anefzaoui/mdm-ffmpeg.
    Rule("tools/ffmpeg/**", flags=("android",), why="the APK's ffmpeg is built from it"),
    # The browser extension and its tools.
    Rule("extension/**", flags=("extension",), why="the browser extension"),
    Rule("extension/manifest.json", crates=("mdm-app",),
         why="include_str! in extension.rs' tests (the Windows 7 offer needs its minimum)"),
    Rule("extension/manifest.firefox.json", crates=("mdm-app",),
         why="include_str! in extension.rs' tests (the Windows 7 offer needs its minimum)"),
    Rule("tools/extension/**", flags=("extension",), why="the extension's tools"),
    Rule("crates/ipc/src/extension.rs", flags=("extension",), why="tools/extension/check-pack.mjs reads it"),
    # CodeQL's own configuration: every language.
    Rule(".github/codeql/**", flags=("codeql",), why="CodeQL's configuration"),
]

# What Android's store compliance job (android.yml's `compliance`, advisory) reads: the release
# manifests as AGP merges them (the app's manifest, the Gradle files, the dependencies' manifests
# through the verified dependency list), the store policies' XML (network security, shared file
# paths), and the job itself. A pull request runs it only for these, even when everything else
# runs (a Cargo.lock bump); main and manual runs always do. Kotlin sources are left to main.
STORE = [
    "android/app/src/main/AndroidManifest.xml",
    "android/*.gradle.kts",
    "android/app/*.gradle.kts",
    "android/gradle.properties",
    "android/gradle/**",
    "android/app/src/main/res/xml/**",
    ".github/workflows/android.yml",
]

# What CodeQL's Rust analysis reads (build-mode none: the sources and the manifests, no build),
# and its own configuration and workflow. A pull request analyses Rust (~14 min) only when one
# of these changed, even when everything else runs (a workflow, a root file); a crate affected
# only through a file it reads (the docs, the catalogs) has no new Rust to analyse. Main, its
# weekly run and manual runs analyse every language.
CODEQL_RUST = [
    "**/*.rs",
    "**/Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    ".cargo/**",
    ".github/codeql/**",
    ".github/workflows/codeql.yml",
]

# A pull request of these alone builds nothing, though the app's tests read the docs: main's nightly
# checks those. ci.yml's `push` skips the same list (paths-ignore); a pull request must run, since
# main takes one only with ci.yml's "CI passed" result.
TEXT_ONLY = [
    "website/**",
    "tools/website/**",
    "tools/contributors.py",
    "i18n/site/**",
    "docs/**",
    "**/*.md",
]

# Read by nothing the pull request CI builds or tests (the website and its workflows, the docs
# already matched above, notes, the lab and screenshot scripts run by hand, the release-only
# scripts, the supply-chain scan with its own workflow on every pull request).
INERT = [
    "**/*.md",
    "website/**",
    "tools/website/**",
    "tools/contributors.py",
    "i18n/site/**",
    "art/**",
    ".well-known/**",
    ".claude/**",
    # Rules files AI coding agents read (tools/dev/ai_rules.py writes them): read by no build.
    ".aider.conf.yml",
    ".augment-guidelines",
    ".clinerules",
    ".cursorrules",
    ".windsurfrules",
    ".rules",
    ".amazonq/**",
    ".continue/**",
    ".cursor/**",
    ".grok/**",
    ".junie/**",
    ".kiro/**",
    ".openhands/**",
    ".roo/**",
    ".trae/**",
    ".windsurf/**",
    ".impeccable/**",
    ".github/CODEOWNERS",
    ".github/FUNDING.yml",
    ".github/dependabot.yml",
    ".github/ISSUE_TEMPLATE/**",
    # SignPath's artifact configuration: read by SignPath for release.yml's signing requests only.
    ".signpath/**",
    ".gitignore",
    ".dockerignore",
    # The docs' spelling words: read by the Docs workflow (docs.yml) only.
    ".typos.toml",
    "Dockerfile",
    "docker/**",
    "funding.json",
    "LICENSE",
    "tools/bench/**",
    "tools/dev/**",
    "tools/geo/**",
    "tools/icon/**",
    "tools/lab/**",
    "tools/pixel/**",
    "tools/readme/**",
    "tools/release/**",
    "tools/security/**",
    "tools/shots/**",
    # Rebuilds data/user-agents.json: run by its own workflow, read by no crate; its tests run in
    # ci.yml's checks job, which runs on every pull request.
    "tools/useragents/**",
    # The crash relay (a Cloudflare Worker): tested by its own workflow, crash-relay.yml, on every
    # pull request that touches it; read by no crate.
    "services/crash-relay/**",
    # The comment guard (hides "paste this" lures in issues and discussions): tested by its own
    # workflow, comment-guard.yml, on every pull request that touches it; read by no crate.
    "tools/comment-guard/**",
    "tools/demo-cli.ps1",
    "tools/ui-click.ps1",
    # The Linux desktop entry and AppStream metadata for a Flatpak: installed by its manifest,
    # read by no crate.
    "data/linux/**",
]

# Lines of a diff that change a help link: help.rs' test reads every crate's and the extension's
# sources for links to the guide, so such a line anywhere is the app's.
HELP_LINK = re.compile(r"misterdownloadmanager\.com/help/|open_page\(|HelpPage\(")
# A platform gate: #[cfg(...)], cfg!(...), #[cfg_attr(...)], [target.'cfg(...)'.dependencies].
CFG = re.compile(r"cfg(?:_attr)?!?\s*\(([^\n]*)")
GATED_MOD = re.compile(
    r"#\[cfg\(([^\]]*)\)\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;")
FILE_GATE = re.compile(r"#!\[cfg\(([^\]]*)\)\]")
# File types CodeQL's JavaScript analysis reads.
JS_EXT = {".js", ".mjs", ".cjs", ".ts", ".tsx", ".jsx", ".html", ".htm", ".vue"}
CODEQL_LANGUAGES = ["rust", "javascript-typescript", "actions"]
CRATE_NAME = re.compile(r"^[A-Za-z0-9_-]+$")

# Linux x64 on a named Ubuntu, not ubuntu-latest: the programs it builds need its glibc or a
# newer one, and a pull request's are tried in the 24.04 test machines (ci.yml's artifact).
LINUX = "ubuntu-24.04"
PR_LEGS = [
    {"os": "windows-latest"},
    {"os": LINUX},
    {"os": "macos-latest", "experimental": True},
]
EXTRA_LEGS = [
    {"os": "windows-11-arm", "name": "windows-arm64"},
    {"os": "ubuntu-24.04-arm", "name": "linux-arm64"},
    {"os": "windows-latest", "name": "windows-x86", "target": "i686-pc-windows-msvc"},
]


def glob_re(pattern: str) -> re.Pattern[str]:
    """A path glob: `**/` any folders (or none), `**` anything, `*` and `?` within one name."""
    out, i = "", 0
    while i < len(pattern):
        if pattern.startswith("**/", i):
            out += r"(?:.*/)?"
            i += 3
        elif pattern.startswith("**", i):
            out += r".*"
            i += 2
        elif pattern[i] == "*":
            out += r"[^/]*"
            i += 1
        elif pattern[i] == "?":
            out += r"[^/]"
            i += 1
        else:
            out += re.escape(pattern[i])
            i += 1
    return re.compile(out + r"\Z")


_GLOBS: dict[str, re.Pattern[str]] = {}


def matches(path: str, pattern: str) -> bool:
    if pattern not in _GLOBS:
        _GLOBS[pattern] = glob_re(pattern)
    return bool(_GLOBS[pattern].match(path))


# ---- the crate graph -------------------------------------------------------------------------


@dataclass
class Graph:
    dirs: dict[str, str]  # crate folder (relative, "crates/app") -> package name
    deps: dict[str, set[str]]  # package -> workspace packages it depends on (any kind)
    normal: dict[str, set[str]]  # package -> its normal and build dependencies

    @staticmethod
    def from_metadata(meta: dict) -> Graph:
        root = Path(meta["workspace_root"])
        members = set(meta.get("workspace_members", []))
        dirs: dict[str, str] = {}
        by_dir: dict[str, str] = {}
        for p in meta["packages"]:
            if members and p["id"] not in members:
                continue
            if not CRATE_NAME.match(p["name"]):
                raise ValueError(f"unexpected crate name {p['name']!r}")
            d = Path(p["manifest_path"]).parent
            rel = d.relative_to(root).as_posix()
            dirs[rel] = p["name"]
            by_dir[os.path.normcase(str(d))] = p["name"]
        deps = {n: set() for n in dirs.values()}
        normal = {n: set() for n in dirs.values()}
        for p in meta["packages"]:
            if p["name"] not in deps:
                continue
            for d in p["dependencies"]:
                if not d.get("path"):
                    continue
                dep = by_dir.get(os.path.normcase(str(Path(d["path"]))))
                if dep is None:
                    continue
                deps[p["name"]].add(dep)
                if d.get("kind") != "dev":
                    normal[p["name"]].add(dep)
        return Graph(dirs, deps, normal)

    def owner(self, path: str) -> str | None:
        best = None
        for d, name in self.dirs.items():
            if (path == d or path.startswith(d + "/")) and (best is None or len(d) > len(best[0])):
                best = (d, name)
        return best[1] if best else None

    def dependents(self, start: set[str]) -> dict[str, str]:
        """Every crate reached from `start` through reverse dependencies, with the crate through
        which it was reached (None for the start)."""
        rev: dict[str, set[str]] = {n: set() for n in self.deps}
        for n, ds in self.deps.items():
            for d in ds:
                rev.setdefault(d, set()).add(n)
        seen: dict[str, str | None] = {s: None for s in start}
        todo = sorted(start)
        while todo:
            cur = todo.pop(0)
            for n in sorted(rev.get(cur, ())):
                if n not in seen:
                    seen[n] = cur
                    todo.append(n)
        return seen

    def closure(self, start: set[str]) -> set[str]:
        """`start` and everything it builds with (normal and build dependencies)."""
        seen, todo = set(start), list(start)
        while todo:
            for d in self.normal.get(todo.pop(), ()):
                if d not in seen:
                    seen.add(d)
                    todo.append(d)
        return seen


def load_metadata(path: str | None) -> dict:
    if path:
        return json.loads(Path(path).read_text(encoding="utf-8"))
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps", "--offline", "--locked",
         "--manifest-path", str(ROOT / "Cargo.toml")],
        cwd=ROOT, capture_output=True, text=True, encoding="utf-8", check=True)
    return json.loads(out.stdout)


def fuzz_crates() -> set[str] | None:
    """The workspace crates fuzz/Cargo.toml builds its targets with (None: can't tell)."""
    try:
        import tomllib
        data = tomllib.loads((ROOT / "fuzz" / "Cargo.toml").read_text(encoding="utf-8"))
        return {n for n, v in data.get("dependencies", {}).items()
                if isinstance(v, dict) and "path" in v}
    except Exception:
        return None


# ---- the diff --------------------------------------------------------------------------------


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True,
                          encoding="utf-8", errors="replace", check=True).stdout


def diff_range(base: str, head: str) -> tuple[str, str]:
    git("cat-file", "-e", f"{base}^{{commit}}")
    git("cat-file", "-e", f"{head}^{{commit}}")
    try:
        mb = git("merge-base", base, head).strip()
    except subprocess.CalledProcessError:
        mb = base  # a shallow clone: the base itself (the merge commit's first parent)
    return mb, head


def changed_files(base: str, head: str) -> list[str]:
    out = git("diff", "--name-only", "--no-renames", "-z", base, head)
    return sorted({f for f in out.split("\0") if f})


def hunks(base: str, head: str, files: list[str]) -> dict[str, list[str]]:
    """Each file's diff lines (changed lines and 20 lines around them), for the gates."""
    wanted = [f for f in files if f.endswith((".rs", ".toml", ".js", ".mjs"))]
    if not wanted:
        return {}
    out: dict[str, list[str]] = {}
    for i in range(0, len(wanted), 200):
        text = git("diff", "--no-renames", "--no-color", "-U20", base, head, "--", *wanted[i:i + 200])
        cur = None
        for line in text.splitlines():
            if line.startswith("diff --git "):
                cur = None
            elif line.startswith("+++ ") or line.startswith("--- "):
                name = line[4:]
                if name != "/dev/null":
                    cur = name[2:] if name[:2] in ("a/", "b/") else name
                    out.setdefault(cur, [])
            elif cur is not None and line[:1] in ("+", "-", " "):
                out[cur].append(line)
    return out


# ---- the decision ----------------------------------------------------------------------------


@dataclass
class Decision:
    mode: str = "scoped"
    reason: str = ""
    files: dict[str, str] = field(default_factory=dict)  # file -> how it was classified
    changed_crates: dict[str, list[str]] = field(default_factory=dict)  # crate -> why
    affected: dict[str, str] = field(default_factory=dict)  # crate -> why
    flags: dict[str, list[str]] = field(default_factory=dict)  # flag -> why
    unmatched: list[str] = field(default_factory=list)
    event: str = "pull_request"

    def full(self, reason: str) -> None:
        if self.mode != "full":
            self.mode, self.reason = "full", reason

    def flag(self, name: str, why: str) -> None:
        self.flags.setdefault(name, [])
        if why not in self.flags[name]:
            self.flags[name].append(why)

    def crate(self, name: str, why: str) -> None:
        self.changed_crates.setdefault(name, [])
        if why not in self.changed_crates[name]:
            self.changed_crates[name].append(why)

    # What the workflows read.
    def rust(self) -> bool:
        return self.mode == "full" or bool(self.affected)

    def legs(self) -> list[dict]:
        if self.mode == "full":
            return PR_LEGS + ([] if self.event in SCOPED_EVENTS else EXTRA_LEGS)
        legs = [{"os": LINUX}]
        if "windows" in self.flags:
            legs.insert(0, {"os": "windows-latest"})
        if "macos" in self.flags:
            legs.append({"os": "macos-latest", "experimental": True})
        return legs

    def cargo_args(self) -> str:
        if self.mode == "full" or not self.affected:
            return "--workspace"
        names = sorted(self.affected)
        assert all(CRATE_NAME.match(n) for n in names), names
        return " ".join(f"-p {n}" for n in names)

    def on(self, flag: str) -> bool:
        if self.mode == "full":
            return flag != "translations" or self.event in SCOPED_EVENTS
        return flag in self.flags

    def store(self) -> bool:
        """Android's store compliance: on a pull request, only for what it reads (STORE)."""
        if self.event not in SCOPED_EVENTS:
            return True
        if self.mode == "full" and not self.files:
            return True  # nothing was judged (no base, an error): everything
        return "store" in self.flags

    def codeql_languages(self) -> list[str]:
        if self.mode == "full" or "codeql" in self.flags:
            out = list(CODEQL_LANGUAGES)
        else:
            out = []
            if "codeql-rust" in self.flags:
                out.append("rust")
            if "codeql-js" in self.flags:
                out.append("javascript-typescript")
        # Rust on a pull request only for its own sources (CODEQL_RUST); when nothing was judged
        # (no base, an error), every language.
        if self.event in SCOPED_EVENTS and self.files and "codeql-rust-src" not in self.flags:
            out = [lang for lang in out if lang != "rust"]
        return out

    def outputs(self) -> dict[str, str]:
        b = lambda v: "true" if v else "false"  # noqa: E731
        langs = self.codeql_languages()
        return {
            "mode": self.mode,
            "reason": re.sub(r"[\x00-\x1f\x7f]", " ", self.reason),
            "rust": b(self.rust()),
            "cargo_args": self.cargo_args(),
            "matrix": json.dumps(self.legs(), separators=(",", ":")),
            "android": b(self.on("android")),
            "phone_shots": b(self.on("android") and self.on("phone-shots")),
            "store": b(self.store()),
            "fuzz": b(self.on("fuzz")),
            "extension": b(self.on("extension")),
            "translations": b(self.on("translations")),
            "codeql": b(bool(langs)),
            # Never empty: a matrix of nothing is an error even in a skipped job.
            "codeql_languages": json.dumps(langs or ["actions"], separators=(",", ":")),
        }

    def as_json(self) -> dict:
        return {
            "mode": self.mode,
            "reason": self.reason,
            "event": self.event,
            "changed_crates": {k: v for k, v in sorted(self.changed_crates.items())},
            "affected_crates": {k: v for k, v in sorted(self.affected.items())},
            "cargo_args": self.cargo_args() if self.rust() else "",
            "legs": [leg.get("name", leg["os"]) for leg in self.legs()] if self.rust() else [],
            "flags": {k: v for k, v in sorted(self.flags.items())},
            "codeql_languages": self.codeql_languages(),
            "outputs": self.outputs(),
            "unmatched_files": self.unmatched,
            "files": self.files,
        }


def cfg_systems(text: str) -> set[str]:
    """The legs a cfg's condition concerns beyond Linux's, which always runs: Windows for
    `windows`, macOS for `unix`/`macos`/Apple, and both for a negation of a desktop system (its
    code builds everywhere but there). `not(target_os = "android")` is every desktop's code, which
    Linux builds and tests."""
    out = set()
    win = re.search(r"\bwindows\b", text)
    mac = re.search(r"\b(unix|macos|ios|apple|darwin)\b", text)
    linux = re.search(r"\blinux\b", text)
    if win:
        out.add("windows")
    if mac:
        out.add("macos")
    if "not(" in text.replace(" ", "") and (win or mac or linux):
        out |= {"windows", "macos"}
    return out


def gated_modules(graph: Graph, crate_dir: str) -> dict[str, set[str]]:
    """Modules a crate declares under a platform cfg: name -> systems."""
    out: dict[str, set[str]] = {}
    base = ROOT / crate_dir
    for rs in base.rglob("*.rs"):
        if "target" in rs.relative_to(base).parts:
            continue
        try:
            text = rs.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        for m in GATED_MOD.finditer(text):
            systems = cfg_systems(m.group(1))
            if systems:
                out.setdefault(m.group(2), set()).update(systems)
    return out


def classify(path: str, graph: Graph) -> tuple[str | None, list[Rule], bool, bool]:
    """(owning crate, matching rules, root-full, inert) for one path."""
    full = any(matches(path, p) for p in ROOT_FULL)
    owner = graph.owner(path)
    rules = [r for r in RULES
             if matches(path, r.pattern) and not any(matches(path, u) for u in r.unless)]
    inert = not full and owner is None and not rules and any(matches(path, p) for p in INERT)
    return owner, rules, full, inert


def analyze(files: list[str], graph: Graph, event: str = "pull_request",
            diff: dict[str, list[str]] | None = None, fuzz: set[str] | None = None) -> Decision:
    d = Decision(event=event)
    if event not in SCOPED_EVENTS:
        d.full(f"a {event} event runs everything")
    if not files and d.mode != "full":
        d.reason = "no changed files"
    text_only = (event in SCOPED_EVENTS and bool(files)
                 and all(any(matches(f, p) for p in TEXT_ONLY) for f in files))
    if text_only:
        d.reason = "the website or the docs alone: nothing to build"

    for f in files:
        if any(matches(f, p) for p in STORE):
            d.flag("store", f)
        if any(matches(f, p) for p in CODEQL_RUST):
            d.flag("codeql-rust-src", f)
        if text_only:
            if Path(f).suffix in JS_EXT:
                d.flag("codeql-js", f)
            d.files[f] = "text"
            continue
        owner, rules, full, inert = classify(f, graph)
        if full:
            d.full(f"root file {f}")
            d.files[f] = "full run"
            continue
        if Path(f).suffix in JS_EXT:
            d.flag("codeql-js", f)
        notes = []
        if owner:
            d.crate(owner, f"changed: {f}")
            notes.append(owner)
        for r in rules:
            for c in r.crates:
                if c not in graph.deps:
                    d.full(f"rule for {r.pattern} names an unknown crate {c}")
                d.crate(c, f"reads {f} ({r.why})")
                notes.append(c)
            for fl in r.flags:
                d.flag(fl, f"{f}: {r.why}")
                notes.append(fl)
        if owner is None and not rules:
            if inert:
                d.files[f] = "inert"
                continue
            d.unmatched.append(f)
            d.full(f"no rule for {f}")
            d.files[f] = "unknown: full run"
            continue
        d.files[f] = ", ".join(dict.fromkeys(notes))
        if f.startswith("crates/"):
            d.flag("codeql-rust", f)

    # What the diff's lines say: platform gates and help links.
    for f, lines in (diff or {}).items():
        owner = graph.owner(f)
        changed = [ln[1:] for ln in lines if ln[:1] in "+-"]
        if f.endswith((".rs", ".js", ".mjs")) and (f.startswith("crates/") or f.startswith("extension/")):
            if any(HELP_LINK.search(ln) for ln in changed):
                d.crate("mdm-app", f"a help link changed in {f} (help.rs checks them)")
        systems: set[str] = set()
        for ln in lines:
            for m in CFG.finditer(ln[1:]):
                systems |= cfg_systems(m.group(1))
        if f.endswith(".rs") and owner:
            path = ROOT / f
            if path.exists():
                head = path.read_text(encoding="utf-8", errors="replace")
                for m in FILE_GATE.finditer(head):
                    systems |= cfg_systems(m.group(1))
            name = Path(f).stem if Path(f).name != "mod.rs" else Path(f).parent.name
            crate_dir = next(k for k, v in graph.dirs.items() if v == owner)
            systems |= gated_modules(graph, crate_dir).get(name, set())
        for s in sorted(systems):
            d.flag(s, f"{f}: a platform-gated part changed")

    # The fuzz targets read through these crates.
    if d.changed_crates:
        if fuzz is None:
            d.flag("fuzz", "fuzz/Cargo.toml couldn't be read")
        else:
            reached = graph.closure(fuzz & set(graph.deps))
            hit = sorted(set(d.changed_crates) & reached)
            if hit:
                d.flag("fuzz", f"the fuzz targets build with {', '.join(hit)}")

    reached = graph.dependents(set(d.changed_crates))
    for c, via in reached.items():
        d.affected[c] = "; ".join(d.changed_crates[c]) if via is None else f"depends on {via}"
    if "mdm-android" in d.affected:
        d.flag("android", "mdm-android is affected")
    if d.affected:
        d.flag("codeql-rust", "a crate is affected")
    if d.mode != "full" and not d.reason:
        d.reason = "scoped to the changed files"
    return d


def decide(base: str | None, head: str, event: str, files_from: str | None,
           metadata: str | None) -> Decision:
    try:
        graph = Graph.from_metadata(load_metadata(metadata))
    except Exception as e:  # cargo missing or failing: everything
        d = Decision(event=event)
        d.full(f"cargo metadata failed: {type(e).__name__}: {e}")
        return d
    try:
        diff = None
        if files_from:
            files = [ln.strip() for ln in Path(files_from).read_text(encoding="utf-8").splitlines()
                     if ln.strip()]
        elif event not in SCOPED_EVENTS:
            files = []
        else:
            if not base or set(base) == {"0"}:
                d = Decision(event=event)
                d.full("no base commit to compare with")
                return d
            b, h = diff_range(base, head)
            files = changed_files(b, h)
            diff = hunks(b, h, files)
        return analyze(files, graph, event, diff, fuzz_crates())
    except Exception as e:
        d = Decision(event=event)
        d.full(f"analyzer error: {type(e).__name__}: {e}")
        return d


def summary(d: Decision) -> str:
    o = d.outputs()
    lines = ["## What this change runs (tools/ci/affected.py)", ""]
    lines.append(f"**{d.mode}**: {d.reason}")
    lines.append("")
    if d.rust():
        lines.append(f"- Rust: `cargo {{clippy,test}} {o['cargo_args']}` on "
                     + ", ".join(leg.get("name", leg["os"]) for leg in d.legs()))
    else:
        lines.append("- Rust: nothing to build")
    for flag in ("android", "phone_shots", "store", "fuzz", "extension", "translations"):
        lines.append(f"- {flag}: {'yes' if o[flag] == 'true' else 'no'}")
    langs = d.codeql_languages()
    lines.append(f"- CodeQL: {', '.join(langs) if langs else 'no'}")
    if d.mode != "full":
        sys_why = [f"{s}: {'; '.join(d.flags[s][:3])}" for s in ("windows", "macos") if s in d.flags]
        if sys_why:
            lines += ["", "Systems beyond Linux:", *[f"- {w}" for w in sys_why]]
    if d.affected:
        lines += ["", "| crate | why |", "|---|---|"]
        for c, why in sorted(d.affected.items()):
            lines.append(f"| {c} | {why.replace('|', '/')} |")
    if d.files:
        lines += ["", f"<details><summary>{len(d.files)} changed files</summary>", "",
                  "| file | classified as |", "|---|---|"]
        for f, how in list(d.files.items())[:500]:
            lines.append(f"| `{f}` | {how} |")
        if len(d.files) > 500:
            lines.append(f"| ... | {len(d.files) - 500} more |")
        lines += ["", "</details>"]
    return "\n".join(lines) + "\n"


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--base")
    ap.add_argument("--head", default="HEAD")
    ap.add_argument("--event", default="pull_request")
    ap.add_argument("--files-from")
    ap.add_argument("--metadata")
    ap.add_argument("--github-output", action="store_true")
    ap.add_argument("--summary", action="store_true")
    ap.add_argument("--repo", help="the checkout to judge (default: this file's): CI runs the "
                    "base branch's copy of this file on the pull request's checkout")
    args = ap.parse_args(argv)
    if args.repo:
        global ROOT
        ROOT = Path(args.repo).resolve()
    try:
        d = decide(args.base, args.head, args.event, args.files_from, args.metadata)
    except Exception as e:  # never fail silently, never fail the job: run everything
        d = Decision(event=args.event)
        d.full(f"analyzer error: {type(e).__name__}: {e}")
    print(json.dumps(d.as_json(), indent=2))
    if args.github_output and os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as fh:
            for k, v in d.outputs().items():
                fh.write(f"{k}={v}\n")
    if args.summary and os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as fh:
            fh.write(summary(d))
    return 0


if __name__ == "__main__":
    sys.exit(main())
