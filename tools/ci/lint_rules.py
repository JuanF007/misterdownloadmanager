#!/usr/bin/env python3
"""Review catches that kept coming back, checked by script instead of by a reviewer.

    python3 tools/ci/lint_rules.py [--base <commit>] [--only <rule>,...] [--list]

Every rule below was asked for in review more than once, or is a cheap tripwire for a mistake
that cost real time. The whole-tree rules read every tracked file (`git ls-files`); with `--base`
the diff rules also read the lines the change adds compared with that commit (CI: a pull
request's base). It exits 1 when a rule found something, and says for each finding what it
found, where, why the rule exists and how to fix it or mark an exception.

Exceptions, each with its reason:
  * on the line, or the line above it, a comment `<rule>-ok: <reason>` (`sleep-ok: ...`);
  * a line in tools/ci/lint_allowlist.txt: `<rule> | <path glob> | <text on the line> | <reason>`
    (an empty text covers the whole file). An entry that matches nothing fails too, so the list
    stays short and true.

A rule of level "warning" (security-wording) is reported and never fails the run.

The pull request's description (Verified / Not verified lines, ROADMAP.md, the changelog's
entry in changes/ and the roadmap's in roadmap/, no private path: private_paths() below) is checked by
tools/ci/pr_body.py; new rows of the translation catalogs that only copy the English
by tools/i18n/reviewed_guard.py. Standard library only. Tests: tools/ci/tests/test_lint_rules.py.
"""

from __future__ import annotations

import argparse
import fnmatch
import os
import posixpath
import re
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable, Iterable, Iterator

ROOT = Path(__file__).resolve().parents[2]
# The changelog's reader (tools/release/changelog.py, with version.py): beside this file when the
# PR description workflow runs the base branch's copies from its temporary folder, else in the
# checkout's tools/release.
sys.path[:0] = [str(Path(__file__).resolve().parent), str(ROOT / "tools" / "release")]
try:
    import changelog as mdm_changelog  # noqa: E402
except ImportError:  # only the changelog rule needs it, and says so
    mdm_changelog = None
try:
    import roadmap as mdm_roadmap  # noqa: E402  (tools/release/roadmap.py, found the same way)
except ImportError:  # only the roadmap rules need it, and say so
    mdm_roadmap = None

ALLOWLIST = "tools/ci/lint_allowlist.txt"
# The checker and its tests quote the very patterns they look for.
SELF = {"tools/ci/lint_rules.py", "tools/ci/tests/test_lint_rules.py",
        "tools/ci/tests/test_pr_body.py"}
MAX_BYTES = 4 << 20


@dataclass(frozen=True)
class Finding:
    rule: str
    path: str
    line: int  # 1-based; 0: the whole file
    what: str
    text: str = ""  # what an allowlist entry's text is looked for in (the line, a name)


@dataclass
class Tree:
    """The files a run reads: the checkout's tracked files, or a dict (the tests)."""

    files: dict[str, str] | None = None
    root: Path = ROOT
    # Lines the change adds, per file (1-based), when run with a base; None: whole-tree only.
    added: dict[str, set[int]] | None = None
    _paths: list[str] | None = field(default=None, repr=False)
    _cache: dict[str, str | None] = field(default_factory=dict, repr=False)

    def paths(self) -> list[str]:
        if self._paths is None:
            if self.files is not None:
                self._paths = sorted(self.files)
            else:
                out = git("ls-files", "-z", cwd=self.root)
                self._paths = sorted(p for p in out.split("\0") if p)
        return [p for p in self._paths if p not in SELF]

    def text(self, path: str) -> str | None:
        """The file's text; None for a binary, oversized, missing or non-UTF-8 file."""
        if self.files is not None:
            return self.files.get(path)
        if path not in self._cache:
            p = self.root / path
            try:
                if p.is_symlink() or p.stat().st_size > MAX_BYTES:
                    self._cache[path] = None
                else:
                    self._cache[path] = p.read_bytes().decode("utf-8")
            except (OSError, UnicodeDecodeError):
                self._cache[path] = None
        return self._cache[path]

    def lines(self, path: str) -> list[str]:
        t = self.text(path)
        return t.splitlines() if t is not None else []


def git(*args: str, cwd: Path = ROOT) -> str:
    return subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True,
                          encoding="utf-8", errors="replace", check=True).stdout


def glob(path: str, pattern: str) -> bool:
    """`**` any folders, `*` within one name."""
    rx = re.escape(pattern).replace(r"\*\*/", "(?:.*/)?").replace(r"\*\*", ".*")
    rx = rx.replace(r"\*", "[^/]*").replace(r"\?", "[^/]")
    return re.fullmatch(rx, path) is not None


def marked(lines: list[str], n: int, rule: str) -> bool:
    """`<rule>-ok: <reason>` on line n (1-based) or the line above it."""
    rx = re.compile(rf"\b{re.escape(rule)}-ok:\s*\S")
    return any(0 < i <= len(lines) and rx.search(lines[i - 1]) for i in (n, n - 1))


def code_part(line: str, comment: str = "//") -> str:
    """A line without its trailing comment (good enough for the patterns here)."""
    i = line.find(comment)
    return line if i < 0 else line[:i]


# ---- #5 fixed sleeps in new test code (diff) --------------------------------------------------

TEST_PATH = re.compile(
    r"(?:^|/)tests?/|(?:^|/)tests\.rs$|_tests?\.rs$|(?:^|/)test_[^/]*\.py$|_test\.py$"
    r"|\.test\.[cm]?js$|^tools/extension/(?:e2e|test)\.mjs$")
SLEEP = re.compile(
    r"\b(?:thread|time)::sleep\s*\("  # Rust: std::thread::sleep, tokio::time::sleep
    r"|(?<![\w.:])sleep\s*\(\s*(?:std::time::|tokio::time::)?Duration::"  # an imported sleep
    r"|\btime\.sleep\s*\(|(?<![\w.])sleep\s*\(\s*\d"  # Python
    r"|\bsetTimeout\s*\(\s*\w+\s*,\s*\d|\bawait\s+(?:sleep|delay|wait)\s*\(\s*\d"  # JavaScript
    r"|\bStart-Sleep\b|^\s*sleep\s+\d")  # PowerShell, shell
TEST_MOD = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{")


def rust_test_start(lines: list[str]) -> int | None:
    """The first line (1-based) of a `#[cfg(test)] mod … {` block: test code from there on."""
    for i, line in enumerate(lines):
        if line.strip() == "#[cfg(test)]":
            for j in range(i + 1, min(i + 4, len(lines))):
                if TEST_MOD.match(lines[j]):
                    return j + 1
                if not lines[j].strip().startswith("#["):
                    break
    return None


def check_sleep(tree: Tree) -> Iterator[Finding]:
    for path, added in sorted((tree.added or {}).items()):
        if path in SELF:
            continue
        lines = tree.lines(path)
        start = None
        if not TEST_PATH.search(path):
            if not (path.endswith(".rs") and "/src/" in path):
                continue
            start = rust_test_start(lines)
            if start is None:
                continue
        for n in sorted(added):
            if start is not None and n < start or n > len(lines):
                continue
            line = lines[n - 1]
            if SLEEP.search(code_part(line, "#" if path.endswith((".py", ".sh", ".ps1")) else "//")):
                yield Finding("sleep", path, n, "a fixed sleep added to test code", line)


# ---- #6 Windows calls in win32.rs, Linux/macOS calls in unix.rs ------------------------------

WINDOWS_API = re.compile(r"(?<![\w:])(?:windows_sys|winapi|windows)::")
LIBC = re.compile(r"(?<![\w:])libc::")


def owned_by(path: str, name: str) -> bool:
    return path.endswith("/" + name + ".rs") or f"/{name}/" in path


def check_platform_calls(tree: Tree) -> Iterator[Finding]:
    for path in tree.paths():
        if not (path.startswith("crates/app/src/") and path.endswith(".rs")):
            continue
        for n, line in enumerate(tree.lines(path), 1):
            code = code_part(line)
            if WINDOWS_API.search(code) and not owned_by(path, "win32"):
                yield Finding("platform-calls", path, n,
                              "a Windows API call outside crates/app/src/win32.rs", line)
            if LIBC.search(code) and not owned_by(path, "unix"):
                yield Finding("platform-calls", path, n,
                              "a libc call outside crates/app/src/unix.rs", line)


# ---- #7 #[allow(unsafe_code)] only where unsafe code is owned --------------------------------

ALLOW_UNSAFE = re.compile(r"(?:allow|expect)\s*\([^)]*\bunsafe_code\b")


def check_unsafe_code(tree: Tree) -> Iterator[Finding]:
    for path in tree.paths():
        if not path.endswith(".rs") or owned_by(path, "win32") or owned_by(path, "unix"):
            continue
        for n, line in enumerate(tree.lines(path), 1):
            if ALLOW_UNSAFE.search(code_part(line)):
                yield Finding("unsafe-code", path, n,
                              "unsafe code allowed outside the files that own it", line)


# ---- #8 test servers listen on 127.0.0.1 ------------------------------------------------------

LOOPBACK_SCOPE = re.compile(
    r"^crates/[^/]+/(?:tests|examples|benches)/|^crates/labserver/|^tools/|^services/[^/]+/test/")
SCRIPT_EXT = (".rs", ".py", ".mjs", ".js", ".cjs", ".ps1", ".psm1", ".sh")
LISTENS = re.compile(r"bind|listen|Listener|HTTPServer|TCPServer|UDPServer|http\.server"
                     r"|createServer|Prefixes\.Add|--host\b", re.I)
ANY_ADDRESS = re.compile(
    r"0\.0\.0\.0|\[::\]|[\"']::[\"']|UNSPECIFIED|IPAddress\]::(?:Any|IPv6Any)|IPv6Any"
    r"|https?://[+*]:|\blocalhost\b|\[\s*0\s*,\s*0\s*,\s*0\s*,\s*0\s*\]|\(\s*([\"'])\1\s*,")
# Node: `.listen(port)` or `.listen(port, callback)` listens on every address.
NODE_PORT_ONLY = re.compile(r"\.listen\(\s*[\w.]+\s*(?:\)|,\s*(?:\(|async\b|function\b|\w+\s*=>))")
PY_HTTP_SERVER = re.compile(r"-m\s+http\.server\b")


def check_loopback(tree: Tree) -> Iterator[Finding]:
    for path in tree.paths():
        if not (LOOPBACK_SCOPE.search(path) and path.endswith(SCRIPT_EXT)):
            continue
        hash_comments = path.endswith((".py", ".sh", ".ps1", ".psm1"))
        for n, line in enumerate(tree.lines(path), 1):
            code = code_part(line, "#" if hash_comments else "//")
            bad = (LISTENS.search(code) and ANY_ADDRESS.search(code)) \
                or (path.endswith((".mjs", ".js", ".cjs")) and NODE_PORT_ONLY.search(code)) \
                or (PY_HTTP_SERVER.search(code) and not re.search(r"(?:-b|--bind)\s+127\.0\.0\.1", code))
            if bad:
                yield Finding("loopback", path, n,
                              "a test or tool server that may listen beyond 127.0.0.1", line)


# ---- #9 a started MDM has its own data folder ------------------------------------------------

LAUNCH = re.compile(
    r"CARGO_BIN_EXE_misterdownloadmanager(?:-cli)?\b(?!-)"
    r"|cargo\s+run\b[^\n]*?-p\s+mdm-(?:app|cli)\b"
    r"|[\\/](?:debug|release)[\\/]misterdownloadmanager(?:-cli)?(?:\.exe)?\b(?!-)"
    r"|MacOS[\\/]misterdownloadmanager(?:-cli)?\b(?!-)")
DATA_DIR = re.compile(r"MDM_DATA_DIR|--data\b")
LAUNCH_EXT = (".rs", ".py", ".mjs", ".js", ".cjs", ".ps1", ".psm1", ".sh")


def check_data_dir(tree: Tree) -> Iterator[Finding]:
    for path in tree.paths():
        if not path.endswith(LAUNCH_EXT) or re.match(r"crates/[^/]+/src/", path):
            continue
        text = tree.text(path)
        if not text or DATA_DIR.search(text):
            continue
        for n, line in enumerate(text.splitlines(), 1):
            if LAUNCH.search(line):
                yield Finding("data-dir", path, n,
                              "starts MDM, and the file never sets MDM_DATA_DIR (or --data)", line)
                break


# ---- #11 deletes by rooted path, no wildcards ---------------------------------------------------

PS_REMOVE = re.compile(r"(?i)(?<![\w-])Remove-Item\b(.*)")
PS_TOKEN = re.compile(r'"[^"]*"|\'[^\']*\'|\([^()]*(?:\([^()]*\)[^()]*)*\)|[^\s,;|}]+')
PS_VALUE_PARAMS = {"-erroraction", "-ea", "-include", "-exclude", "-filter", "-credential",
                   "-stream", "-warningaction", "-informationaction"}
SH_REMOVE = re.compile(
    r"(?:^|[;&|({]|\bthen\b|\bdo\b|\belse\b|\bsudo\b|\bshell\b|-exec\b)\s*(rm|rmdir|unlink)\s+(.*)")
SH_FIND_DELETE = re.compile(r"(?:^|[;&|({])\s*find\s+(\S+).*\s-delete\b")
SH_END = re.compile(r"\s(?:;|&&|\|\||\||\d?>)|[;)}]|$")


def mask_quotes(line: str) -> str:
    """The line with what is inside quotes blanked, same length."""
    return re.sub(r'"[^"]*"|\'[^\']*\'',
                  lambda m: m.group(0)[0] + "_" * (len(m.group(0)) - 2) + m.group(0)[-1], line)


def ps_rooted(arg: str) -> bool:
    a = arg.strip("\"'")
    return bool(re.match(r"(?i)\$|\(|env:|[a-z]:[\\/]|\\\\", a)) or arg.startswith("(")


def sh_rooted(arg: str) -> bool:
    return bool(re.match(r"[\"']?[$/~]", arg))


def check_delete_path(tree: Tree) -> Iterator[Finding]:
    for path in tree.paths():
        is_ps = path.endswith((".ps1", ".psm1"))
        is_sh = path.endswith((".sh", ".bash"))
        if not (is_ps or is_sh):
            continue
        for n, line in enumerate(tree.lines(path), 1):
            if line.lstrip().startswith("#"):
                continue
            problems = []
            if is_ps:
                for m in PS_REMOVE.finditer(line):
                    rest = re.split(r"[;|}]", m.group(1), maxsplit=1)[0]
                    toks, skip = PS_TOKEN.findall(rest), False
                    for t in toks:
                        if skip:
                            skip = False
                            continue
                        low = t.lower()
                        if low in PS_VALUE_PARAMS:
                            skip = True
                            continue
                        if t.startswith("-"):
                            continue
                        if low.strip("\"'").startswith("env:"):
                            continue
                        if not ps_rooted(t):
                            problems.append(f"Remove-Item of a relative path ({t})")
                        elif re.search(r"[*?]", t) and not t.startswith("("):
                            problems.append(f"Remove-Item with a wildcard ({t})")
            else:
                # Commands are found with quoted text blanked out (`echo "then rm it"` runs no
                # rm); their arguments are read from the line itself.
                masked = mask_quotes(line)
                cut = masked.find(" #")
                masked, code = (masked, line) if cut < 0 else (masked[:cut], line[:cut])
                for m in SH_REMOVE.finditer(masked):
                    end = SH_END.search(masked.replace("{}", "__"), m.start(2)).start()
                    args = code[m.start(2):end].replace("{}", "\u2400")
                    for t in re.findall(r'"[^"]*"\S*|\'[^\']*\'\S*|\S+', args):
                        if t.startswith("-") or t in ("\u2400", "+", "\\;"):
                            continue
                        if not sh_rooted(t):
                            problems.append(f"{m.group(1)} of a relative path ({t})")
                        elif re.search(r"[*?]", t.replace('"$', "").replace("${", "")):
                            problems.append(f"{m.group(1)} with a wildcard ({t})")
                for m in SH_FIND_DELETE.finditer(masked):
                    start = code[m.start(1):].split()[0]
                    if not sh_rooted(start):
                        problems.append(f"find -delete under a relative path ({start})")
            for p in problems:
                yield Finding("delete-path", path, n, p, line)


# ---- #12 PowerShell functions aren't named after a built-in alias ----------------------------

# Windows PowerShell 5.1's aliases (`Get-Alias` without a profile), with PowerShell 7's gcb, scb.
PS_ALIASES = set("""
% ? ac asnp cat cd cfs chdir clc clear clhy cli clp cls clv cnsn compare copy cp cpi cpp curl
cvpa dbp del diff dir dnsn ebp echo epal epcsv epsn erase etsn exsn fc fhx fl foreach ft fw gal
gbp gc gcb gci gcm gcs gdr ghy gi gjb gl gm gmo gp gps gpv group gsn gsnp gsv gu gv gwmi h
history icm iex ihy ii ipal ipcsv ipmo ipsn irm ise iwmi iwr kill lp ls man md measure mi mount
move mp mv nal ndr ni nmo npssc nsn nv ogv oh popd ps pushd pwd r rbp rcjb rcsn rd rdr ren ri
rjb rm rmdir rmo rni rnp rp rsn rsnp rujb rv rvpa rwmi sajb sal saps sasv sbp sc scb select set
shcm si sl sleep sls sort sp spjb spps spsv start sujb sv swmi tee trcm type wget where wjb
write
""".split())
PS_FUNCTION = re.compile(r"(?i)^\s*(?:function|filter)\s+(?:(?:global|script|local|private):)?([\w-]+)")


def check_ps_alias(tree: Tree) -> Iterator[Finding]:
    for path in tree.paths():
        if not path.endswith((".ps1", ".psm1")):
            continue
        for n, line in enumerate(tree.lines(path), 1):
            m = PS_FUNCTION.match(line)
            if m and m.group(1).lower() in PS_ALIASES:
                yield Finding("ps-alias", path, n,
                              f"function `{m.group(1)}` has a built-in alias's name", line)


# ---- #13 no secret-shaped strings -------------------------------------------------------------

SECRETS = [
    ("a GitHub token", re.compile(r"\bgh[pousr]_[A-Za-z0-9]{36,}")),
    ("a GitHub token", re.compile(r"\bgithub_pat_[A-Za-z0-9_]{40,}")),
    ("an AWS access key", re.compile(r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b")),
    ("a private key", re.compile(r"-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY(?: BLOCK)?-----")),
    ("an API key", re.compile(r"\bsk-[A-Za-z0-9_-]{32,}")),
    ("a Slack token", re.compile(r"\bxox[abposr]-[A-Za-z0-9-]{10,}")),
    ("a Google API key", re.compile(r"\bAIza[0-9A-Za-z_-]{35}")),
    ("a payment key", re.compile(r"\b[rs]k_live_[0-9A-Za-z]{20,}")),
    ("an npm token", re.compile(r"\bnpm_[A-Za-z0-9]{36}\b")),
    ("a GitLab token", re.compile(r"\bglpat-[A-Za-z0-9_-]{20,}")),
    ("a webhook address", re.compile(r"hooks\.slack\.com/services/T[A-Z0-9]+/")),
]


def check_secret(tree: Tree) -> Iterator[Finding]:
    for path in tree.paths():
        for n, line in enumerate(tree.lines(path), 1):
            for what, rx in SECRETS:
                if rx.search(line):
                    yield Finding("secret", path, n, f"looks like {what}", line)
                    break


# ---- #14 Android components exported only when listed -----------------------------------------

COMPONENT = re.compile(r"<(activity|activity-alias|service|receiver|provider)\b([^>]*)>", re.S)
ATTR = re.compile(r'android:(name|exported)\s*=\s*"([^"]*)"')


def check_android_exported(tree: Tree) -> Iterator[Finding]:
    for path in tree.paths():
        if not path.endswith("AndroidManifest.xml"):
            continue
        text = tree.text(path) or ""
        for m in COMPONENT.finditer(text):
            attrs = dict(ATTR.findall(m.group(2)))
            name = attrs.get("name", "?")
            n = text.count("\n", 0, m.start()) + 1
            if "exported" not in attrs:
                yield Finding("android-exported", path, n,
                              f"{m.group(1)} {name} doesn't say android:exported", name)
            elif attrs["exported"] == "true":
                yield Finding("android-exported", path, n,
                              f"{m.group(1)} {name} is exported to every app", name)


# ---- a browser's activity is no download app --------------------------------------------------

# activity-alias first: `\b` holds between "activity" and "-alias".
COMPONENT_BLOCK = re.compile(r"<(activity-alias|activity)\b([^>]*?)(?:/>|>(.*?)</\1>)", re.S)
INTENT_FILTER = re.compile(r"<intent-filter\b[^>]*>(.*?)</intent-filter>", re.S)
WEB_SCHEME = re.compile(r'android:scheme\s*=\s*"https?"')
VIEW_ACTION = re.compile(r'android:name\s*=\s*"android\.intent\.action\.VIEW"')
MIME_TYPE = re.compile(r"android:mimeType\s*=")


def check_android_download_target(tree: Tree) -> Iterator[Finding]:
    for path in tree.paths():
        if not path.endswith("AndroidManifest.xml"):
            continue
        text = tree.text(path) or ""
        for m in COMPONENT_BLOCK.finditer(text):
            web = [f for f in INTENT_FILTER.findall(m.group(3) or "")
                   if VIEW_ACTION.search(f) and WEB_SCHEME.search(f)]
            typed = any(MIME_TYPE.search(f) for f in web)
            untyped = any(not MIME_TYPE.search(f) for f in web)
            if typed and untyped:
                name = dict(ATTR.findall(m.group(2))).get("name", "?")
                n = text.count("\n", 0, m.start()) + 1
                yield Finding("android-download-target", path, n,
                              f"{m.group(1)} {name} opens web pages and takes typed file links",
                              name)


# ---- an alias of a native activity names its library ------------------------------------------

LIB_NAME = re.compile(r'<meta-data\b[^>]*android:name\s*=\s*"android\.app\.lib_name"[^>]*>', re.S)
TARGET = re.compile(r'android:targetActivity\s*=\s*"([^"]*)"')


def check_android_alias_lib_name(tree: Tree) -> Iterator[Finding]:
    for path in tree.paths():
        if not path.endswith("AndroidManifest.xml"):
            continue
        text = tree.text(path) or ""
        blocks = list(COMPONENT_BLOCK.finditer(text))
        native = {dict(ATTR.findall(m.group(2))).get("name") for m in blocks
                  if m.group(1) == "activity" and LIB_NAME.search(m.group(3) or "")}
        for m in blocks:
            target = TARGET.search(m.group(2))
            if m.group(1) == "activity-alias" and target and target.group(1) in native \
                    and not LIB_NAME.search(m.group(3) or ""):
                name = dict(ATTR.findall(m.group(2))).get("name", "?")
                n = text.count("\n", 0, m.start()) + 1
                yield Finding("android-alias-lib-name", path, n,
                              f"activity-alias {name} of {target.group(1)} doesn't name its native library",
                              name)


# ---- #18 merge-conflict markers -----------------------------------------------------------------

CONFLICT = re.compile(r"^(?:<{7}|>{7}|\|{7})(?: |$)")


def check_conflict_marker(tree: Tree) -> Iterator[Finding]:
    for path in tree.paths():
        lines = tree.lines(path)
        hits = [n for n, line in enumerate(lines, 1) if CONFLICT.match(line)]
        if hits:
            hits += [n for n, line in enumerate(lines, 1) if line == "=" * 7]
        for n in sorted(hits):
            yield Finding("conflict-marker", path, n, "a merge-conflict marker", lines[n - 1])


# ---- #19 a translation keeps its English's placeholders ----------------------------------------

I18N_PLACEHOLDER = re.compile(r"\{[^{}]*\}")  # tools/i18n/translate.py's PLACEHOLDER, craft-i18n's
EXT_PLACEHOLDER = re.compile(r"\$[A-Za-z0-9_@]+\$")  # Chrome's `$name$` in messages.json
NOT_CATALOGS = {"i18n/en.tsv", "i18n/languages.tsv"}


def shown(tokens: list[str]) -> str:
    return " ".join(tokens) if tokens else "none"


def check_placeholders(tree: Tree) -> Iterator[Finding]:
    for path in tree.paths():
        if re.fullmatch(r"i18n/[^/]+\.tsv", path) and path not in NOT_CATALOGS:
            yield from catalog_placeholders(path, tree.lines(path))
        elif re.fullmatch(r"extension/_locales/[^/]+/messages\.json", path) \
                and path != "extension/_locales/en/messages.json":
            yield from locale_placeholders(tree, path)


def catalog_placeholders(path: str, lines: list[str]) -> Iterator[Finding]:
    """i18n/<code>.tsv: `context<TAB>source<TAB>translation`; a plural row's source is
    `one|other` and its translation one form per plural category, each holding `other`'s
    placeholders (what tools/i18n/translate.py checks before it writes a row)."""
    for n, line in enumerate(lines, 1):
        if line.startswith("#") or not line.strip():
            continue
        cols = line.split("\t")
        if len(cols) < 3 or cols[0] == "@id":
            continue
        source, translation = cols[1], cols[2]
        if cols[0] == "@plural":
            source, forms = source.split("|")[-1], translation.split("|")
        else:
            forms = [translation]
        want = sorted(I18N_PLACEHOLDER.findall(source))
        for form in forms:
            got = sorted(I18N_PLACEHOLDER.findall(form))
            if got != want:
                yield Finding("translation-placeholders", path, n,
                              f"the translation has placeholders {shown(got)} where the English "
                              f"has {shown(want)}", line)
                break


def locale_placeholders(tree: Tree, path: str) -> Iterator[Finding]:
    import json
    try:
        english = json.loads(tree.text("extension/_locales/en/messages.json") or "{}")
        ours = json.loads(tree.text(path) or "{}")
    except ValueError:
        return
    lines = tree.lines(path)
    for key, entry in ours.items():
        if key not in english or not isinstance(entry, dict):
            continue
        want = sorted(t.lower() for t in EXT_PLACEHOLDER.findall(english[key].get("message", "")))
        got = sorted(t.lower() for t in EXT_PLACEHOLDER.findall(entry.get("message", "")))
        if got != want:
            n = next((i for i, ln in enumerate(lines, 1) if f'"{key}"' in ln), 0)
            yield Finding("translation-placeholders", path, n,
                          f"message {key} has placeholders {shown(got)} where English has "
                          f"{shown(want)}", key)


# ---- #20 no leftover debug code in the crates -------------------------------------------------

RAW_STRING = re.compile(r'(?<![\w])[bc]?r(#*)"')
CHAR_LIT = re.compile(r"'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'")


def rust_blank(text: str) -> str:
    """Rust source with its comments, strings and character literals blanked (newlines kept, so
    line numbers hold): braces, attributes and macro names left are the code's own."""
    out = list(text)
    n = len(text)

    def blank(a: int, b: int) -> None:
        for k in range(a, min(b, n)):
            if out[k] != "\n":
                out[k] = " "

    i = 0
    while i < n:
        c = text[i]
        if c == "/" and text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
        elif c == "/" and text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
        elif c in "rbc" and (m := RAW_STRING.match(text, i)) and (i == 0 or not (
                text[i - 1].isalnum() or text[i - 1] == "_")):
            end = text.find('"' + m.group(1), m.end())
            j = n if end < 0 else end + 1 + len(m.group(1))
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            j += 1
        elif c == "'" and (m := CHAR_LIT.match(text, i)):
            j = m.end()
        else:
            i += 1
            continue
        blank(i, j)
        i = j
    return "".join(out)


TEST_ATTR = re.compile(
    r"#\[\s*(?:cfg\s*\(\s*(?:test|all\s*\([^\]]*\btest\b[^\]]*\))\s*\)"  # cfg(test), cfg(all(test, …))
    r"|(?:\w+\s*::\s*)*test(?:\s*\([^\]]*\))?)\s*\]")  # #[test], #[tokio::test(…)]
OUTER_ATTR = re.compile(r"\s*#\[")
GATED_MOD_DECL = re.compile(r"(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+(\w+)\s*;")
PATH_ATTR = re.compile(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]')


def skip_brackets(code: str, i: int) -> int:
    """From `#[` at i, the index after its closing `]`."""
    depth = 0
    for j in range(i, len(code)):
        if code[j] == "[":
            depth += 1
        elif code[j] == "]":
            depth -= 1
            if depth == 0:
                return j + 1
    return len(code)


def rust_test_lines(text: str) -> tuple[set[int], list[str], bool]:
    """The 1-based lines of a Rust file that are test-only (items under `#[cfg(test)]`,
    `#[cfg(all(test, …))]`, `#[test]`), the test modules it declares without a body
    (`#[cfg(test)] mod tests;`, a `#[path]` kept), and whether the whole file is test-only
    (`#![cfg(test)]`)."""
    code = rust_blank(text)
    if re.search(r"#!\[\s*cfg\s*\(\s*test\s*\)\s*\]", code):
        return set(), [], True
    lines: set[int] = set()
    mods: list[str] = []
    for m in TEST_ATTR.finditer(code):
        i = m.end()
        path_attr = None
        while (a := OUTER_ATTR.match(code, i)):
            end = skip_brackets(code, a.end() - 2)
            pm = PATH_ATTR.search(text[a.end() - 2:end])
            path_attr = pm.group(1) if pm else path_attr
            i = end
        brace, semi = code.find("{", i), code.find(";", i)
        if semi >= 0 and (brace < 0 or semi < brace):
            dm = GATED_MOD_DECL.match(code, i + len(code[i:]) - len(code[i:].lstrip()))
            if dm:
                mods.append(path_attr or dm.group(1))
            end = semi
        elif brace >= 0:
            depth, end = 0, len(code) - 1
            for j in range(brace, len(code)):
                if code[j] == "{":
                    depth += 1
                elif code[j] == "}":
                    depth -= 1
                    if depth == 0:
                        end = j
                        break
        else:
            continue
        first = code.count("\n", 0, m.start()) + 1
        lines.update(range(first, code.count("\n", 0, end) + 2))
    return lines, mods, False


def test_module_files(path: str, mods: list[str]) -> set[str]:
    """The files `mod name;` (or a `#[path]`) declared in `path` would be."""
    folder = posixpath.dirname(path)
    stem = posixpath.basename(path)[:-3]
    own = folder if stem in ("lib", "main", "mod") else posixpath.join(folder, stem)
    out = set()
    for m in mods:
        if m.endswith(".rs"):
            out.add(posixpath.normpath(posixpath.join(folder, m)))
        else:
            out.update({posixpath.join(own, m + ".rs"), posixpath.join(own, m, "mod.rs")})
    return out


DEBUG_MACRO = re.compile(r"(?<![\w:])(dbg|todo|unimplemented)!\s*[(\[{]")
PRINT_MACRO = re.compile(r"(?<![\w:])(e?print(?:ln)?)!\s*[(\[{]")
CRATE_SRC = re.compile(r"^(crates/[^/]+)/src/.+\.rs$")
LOGS = re.compile(r"(?m)^\s*tracing\s*(?:=|\.workspace)")


def crate_logs(tree: Tree, crate: str) -> bool:
    """The crate depends on tracing (its logging path), before any [dev-dependencies]."""
    text = tree.text(f"{crate}/Cargo.toml") or ""
    return bool(LOGS.search(text.split("[dev-dependencies]")[0]))


def check_debug_code(tree: Tree) -> Iterator[Finding]:
    files = [p for p in tree.paths() if CRATE_SRC.match(p) and not TEST_PATH.search(p)]
    parsed, test_files = {}, set()
    for path in files:
        lines, mods, whole = rust_test_lines(tree.text(path) or "")
        parsed[path] = (lines, whole)
        test_files |= test_module_files(path, mods)
    logs: dict[str, bool] = {}
    for path in files:
        tests, whole = parsed[path]
        if whole or path in test_files:
            continue
        crate = CRATE_SRC.match(path).group(1)
        # A program's own entry point prints to its terminal on purpose.
        binary = path.endswith("/src/main.rs") or "/src/bin/" in path
        if crate not in logs:
            logs[crate] = crate_logs(tree, crate)
        code_lines = rust_blank(tree.text(path) or "").splitlines()
        for n, code in enumerate(code_lines, 1):
            if n in tests:
                continue
            m = DEBUG_MACRO.search(code)
            if m:
                yield Finding("debug-code", path, n, f"`{m.group(1)}!` left in the program's code",
                              tree.lines(path)[n - 1])
                continue
            m = PRINT_MACRO.search(code)
            if m and logs[crate] and not binary:
                yield Finding("debug-code", path, n,
                              f"`{m.group(1)}!` in a crate that logs through tracing",
                              tree.lines(path)[n - 1])


# ---- #21 nothing private in public files -------------------------------------------------------

# Names a document uses for "some user": a path under one of them is an example, not someone's.
EXAMPLE_USERS = set("""
you your yourname your-name me u user username name someone somebody example ann alice bob carol
jane john joe foo bar test tester admin administrator public default runneradmin runner dev
""".split())
PROFILE = re.compile(r"(?i)(?<![\w$%])[a-z]:[\\/]{1,2}users[\\/]{1,2}([^\\/\s\"'`<>|:*?]+)[\\/]")
PRIVATE_PATHS = [
    ("a maintainer's scratch folder", re.compile(r"(?i)(?<![\w$%])[a-z]:[\\/]{1,2}mdm-wt\b")),
    ("a maintainer's private notes file", re.compile(r"(?i)\bnotes[\\/]CLAUDE\.private\b")),
    ("a developer key folder's absolute path",
     re.compile(r"(?i)(?:(?<![\w$%])[a-z]:|/home/[^/\s]+|/Users/[^/\s]+)[\\/][^\s\"'`]*?\.mdm-dev\b")),
    ("a file in the repository's git-ignored key folder",
     re.compile(r"(?:^|[\s\"'`(=,])(?:\.[\\/])?k[\\/](?=[\w.-])|misterdownloadmanager[\\/]k[\\/]")),
]


def private_paths(line: str) -> list[str]:
    """What kinds of local private path the line holds (none: an empty list)."""
    out = []
    for m in PROFILE.finditer(line):
        name = m.group(1)
        if len(name) > 2 and name.lower() not in EXAMPLE_USERS and not re.match(r"[%$<{\[]", name):
            out.append("a user's profile folder")
            break
    out += [what for what, rx in PRIVATE_PATHS if rx.search(line)]
    return out


VENDORED = re.compile(r"^website/vendor/|\.min\.(?:js|css)$")
# A file without any of these can't hold one (most files: skipped without reading each line).
PRIVATE_HINT = re.compile(r"(?i)users|mdm-wt|CLAUDE\.private|\.mdm-dev|(?<![\w.%$-])k[\\/]")


def check_private_path(tree: Tree) -> Iterator[Finding]:
    for path in tree.paths():
        if VENDORED.search(path):  # others' minified code: `(k/_)` is a division there
            continue
        if not PRIVATE_HINT.search(tree.text(path) or ""):
            continue
        for n, line in enumerate(tree.lines(path), 1):
            kinds = private_paths(line)
            if kinds:
                yield Finding("private-path", path, n,
                              f"a local private path ({', '.join(kinds)})", line)


# ---- #22 security fixes described vaguely (diff, a warning) ------------------------------------

SECURITY_WORDS = re.compile(
    r"(?i)\b(?:vulnerab\w*|exploit\w*|CVE-\d+-\d+|RCE|remote code execution|\w*injection"
    r"|bypass(?!\s+list)\w*|XSS|CSRF|SSRF|(?:path|directory) traversal|privilege escalation"
    r"|arbitrary (?:code|file))\b")
CHANGELOG_PATH = re.compile(r"^(?:CHANGELOG\.md|(?:changes|roadmap)/.+)$")


def check_security_wording(tree: Tree) -> Iterator[Finding]:
    for path, added in sorted((tree.added or {}).items()):
        if not CHANGELOG_PATH.match(path):
            continue
        lines = tree.lines(path)
        for n in sorted(added):
            if n <= len(lines) and (m := SECURITY_WORDS.search(lines[n - 1])):
                yield Finding("security-wording", path, n,
                              f"a changelog or roadmap line says \"{m.group(0)}\"", lines[n - 1])


# ---- #24 untranslated text joined to translated text keeps its direction (diff) -----------------

APP_SRC = re.compile(r"^crates/app/src/.+\.rs$")
FORMAT_LITERAL = re.compile(r"\bformat!\(\s*\"((?:[^\"\\]|\\.)*)\"")
TRANSLATED = re.compile(r"(?:\bi18n::|(?<![\w:.]))t[cn]?\(")
PLACEHOLDER = re.compile(r"(?<!\{)\{[^{}]*\}")
ISOLATED = re.compile(r"\b(?:isolate|ltr)\(")


def check_bidi_join(tree: Tree) -> Iterator[Finding]:
    for path, added in sorted((tree.added or {}).items()):
        if not APP_SRC.match(path):
            continue
        lines = tree.lines(path)
        start = rust_test_start(lines)
        for n in sorted(added):
            if n > len(lines) or (start is not None and n >= start):
                continue
            code = code_part(lines[n - 1])
            m = FORMAT_LITERAL.search(code)
            if (m and len(PLACEHOLDER.findall(m.group(1))) >= 2 and TRANSLATED.search(code)
                    and not ISOLATED.search(code)):
                yield Finding("bidi-join", path, n,
                              "translated text joined to another value with format!", lines[n - 1])


# ---- #23 links inside the docs and the website lead somewhere ----------------------------------

DOC_SCOPE = re.compile(r"^(?:docs/.+\.md|website/(?!vendor/).+\.(?:md|html)|README\.md|CHANGELOG\.md)$")
FENCE = re.compile(r"^\s{0,3}(```|~~~)")
CODE_SPAN = re.compile(r"(`+)(?:(?!\1).)+\1")
MD_LINK = re.compile(r"\]\(\s*<?([^)\s>]+)>?(?:\s+\"[^\"]*\")?\s*\)")
REF_LINK = re.compile(r"^\s{0,3}\[[^\]]+\]:\s*<?(\S+?)>?(?:\s|$)")
HTML_LINK = re.compile(r"\b(?:href|src)\s*=\s*\"([^\"]+)\"")
HEADING = re.compile(r"^\s{0,3}#{1,6}\s+(.*?)\s*#*\s*$")
HEADING_ID = re.compile(r"\s*\{[:\s]*#([\w-]+)[^}]*\}\s*$")
HTML_ID = re.compile(r"\b(?:id|name)\s*=\s*\"([^\"]+)\"")


def github_slug(text: str) -> str:
    """A heading's anchor as GitHub (and tools/website/build.py's github_slug) makes it."""
    text = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", text)  # a link's text
    text = re.sub(r"<[^>]+>|[`*~]", "", text)
    return re.sub(r"[^\w\- ]", "", text.strip().lower()).replace(" ", "-")


def anchors(path: str, text: str) -> set[str]:
    out: set[str] = set()
    seen: dict[str, int] = {}
    fenced = False
    for line in text.splitlines():
        if FENCE.match(line):
            fenced = not fenced
            continue
        if fenced:
            continue
        out.update(HTML_ID.findall(line))
        m = HEADING.match(line) if path.endswith(".md") else None
        if m:
            head = m.group(1)
            own = HEADING_ID.search(head)
            if own:
                out.add(own.group(1))
                head = head[:own.start()]
            slug = github_slug(head)
            k = seen.get(slug, 0)
            seen[slug] = k + 1
            out.add(slug if k == 0 else f"{slug}-{k}")
    return out


def site_file(url: str) -> str | None:
    """The source file of a website address tools/website/build.py makes from one (None: a page
    it builds from elsewhere, not checked here)."""
    if url in ("/help/", "/help/index.html"):
        return "docs/README.md"
    if m := re.fullmatch(r"/help/([\w.-]+)\.html", url):
        return f"docs/{m.group(1)}.md"
    if url.startswith("/help/images/"):
        return "docs/" + url[len("/help/"):]
    if m := re.fullmatch(r"/features/([\w.-]+)\.html", url):
        return f"website/content/features/{m.group(1)}.md"
    return None


def site_folder(path: str) -> str | None:
    """The address of the folder a website source page is served from."""
    if path.startswith("website/content/"):
        rest = posixpath.dirname(path[len("website/content/"):])
        return "/" + (rest + "/" if rest else "")
    if path.startswith("website/"):
        rest = posixpath.dirname(path[len("website/"):])
        return "/" + (rest + "/" if rest else "")
    return None


def link_targets(path: str, text: str) -> Iterator[tuple[int, str]]:
    fenced = False
    for n, line in enumerate(text.splitlines(), 1):
        if FENCE.match(line):
            fenced = not fenced
            continue
        if fenced:
            continue
        # An SVG <use href="#icon"> names a symbol the site's build adds to every page.
        bare = re.sub(r"<use\b[^>]*>", "", CODE_SPAN.sub("", line))
        found = HTML_LINK.findall(bare)
        if path.endswith(".md"):
            found += MD_LINK.findall(bare)
            if (r := REF_LINK.match(bare)):
                found.append(r.group(1))
        for target in found:
            yield n, target


def check_doc_links(tree: Tree) -> Iterator[Finding]:
    from urllib.parse import unquote
    paths = tree.paths()
    known = set(paths)
    folders = {posixpath.dirname(p) for p in paths}
    folders |= {f.rsplit("/", k)[0] for f in folders for k in range(1, f.count("/") + 1)}
    cache: dict[str, set[str]] = {}
    for path in paths:
        if not DOC_SCOPE.match(path):
            continue
        text = tree.text(path)
        if text is None:
            continue
        for n, target in link_targets(path, text):
            if re.match(r"(?i)[a-z][a-z0-9+.-]*:|//", target) or "{{" in target or "${" in target:
                continue
            ref, _, frag = target.partition("#")
            ref = unquote(ref.split("?")[0])
            folder = site_folder(path)
            if not ref:
                dest = path
            elif ref.startswith("/") or folder is not None:
                url = ref if ref.startswith("/") else posixpath.normpath(folder + ref) + (
                    "/" if ref.endswith("/") else "")
                dest = site_file(url)
                if dest is None:
                    continue
            else:
                dest = posixpath.normpath(posixpath.join(posixpath.dirname(path), ref))
                if dest.startswith("../"):
                    continue
            if dest not in known and dest.rstrip("/") not in folders:
                yield Finding("doc-links", path, n, f"the link {target} leads to no file ({dest})",
                              target)
                continue
            frag = unquote(frag)
            if frag and dest.endswith((".md", ".html")) and not re.fullmatch(r"L\d+(?:-L\d+)?", frag):
                if dest not in cache:
                    cache[dest] = {a.lower() for a in anchors(dest, tree.text(dest) or "")}
                if frag.lower() not in cache[dest]:
                    yield Finding("doc-links", path, n,
                                  f"the link {target}: {dest} has no heading or id #{frag}", target)


# ---- #24 the changelog's entries are files in changes/ ------------------------------------------

FRAGMENT_WHERE = re.compile(r"^(?:changes|roadmap)/[^:\s]+?:(?:(\d+):)?\s*")


def check_fragments(tree: Tree, rule: str, folder: str, parse: Callable) -> Iterator[Finding]:
    """The files of a folder of fragments, each read by `parse(name, text)`."""
    for path in tree.paths():
        if not path.startswith(folder):
            continue
        name = path[len(folder):]
        if name in mdm_changelog.NOT_FRAGMENTS:
            continue
        if "/" in name:
            yield Finding(rule, path, 0, f"a file in a folder of {folder}; fragments sit "
                          f"directly in {folder}", name)
            continue
        text = tree.text(path)
        if text is None:
            yield Finding(rule, path, 0, "not a UTF-8 text file", name)
            continue
        try:
            parse(name, text)
        except mdm_changelog.FragmentError as e:
            m = FRAGMENT_WHERE.match(str(e))
            n = int(m.group(1)) if m and m.group(1) else 0
            what = str(e)[m.end():] if m else str(e)
            yield Finding(rule, path, n, what, tree.lines(path)[n - 1] if n else name)


def check_changelog(tree: Tree) -> Iterator[Finding]:
    if mdm_changelog is None:
        yield Finding("changelog", "tools/release/changelog.py", 0,
                      "the changelog's reader isn't there (nor beside lint_rules.py)")
        return
    yield from check_fragments(tree, "changelog", mdm_changelog.FOLDER + "/",
                               mdm_changelog.parse_fragment)
    text = tree.text(mdm_changelog.CHANGELOG)
    if text is None:
        return
    try:
        log = mdm_changelog.Changelog.parse(text)
    except mdm_changelog.FragmentError as e:
        yield Finding("changelog", mdm_changelog.CHANGELOG, 0, str(e))
        return
    stray = log.body_entries()
    for n, line in stray[:3]:
        yield Finding("changelog", mdm_changelog.CHANGELOG, n,
                      "an entry written in CHANGELOG.md's [Unreleased]", line)
    if len(stray) > 3:
        yield Finding("changelog", mdm_changelog.CHANGELOG, 0,
                      f"and {len(stray) - 3} more lines like these in [Unreleased]")


# ---- a ROADMAP entry cut off before its area issue ----------------------------------------------

# Keeping both sides of two entries that end alike (`, in` and the same area issue) once kept the
# shared last line only once, so the first entry stopped at "in" (12-18: five entries).
def check_roadmap_cut(tree: Tree) -> Iterator[Finding]:
    lines = tree.lines("ROADMAP.md")
    for n, line in enumerate(lines, 1):
        nxt = lines[n] if n < len(lines) else ""
        if line.rstrip().endswith(", in") and not nxt.startswith("  "):
            yield Finding("roadmap-cut", "ROADMAP.md", n,
                          "an entry ends at \", in\": its area issue's line is missing", line)


# ---- the roadmap's new lines are files in roadmap/ -----------------------------------------------


def check_roadmap(tree: Tree) -> Iterator[Finding]:
    if mdm_roadmap is None:
        yield Finding("roadmap", "tools/release/roadmap.py", 0,
                      "the roadmap's reader isn't there (nor beside lint_rules.py)")
        return
    yield from check_fragments(tree, "roadmap", mdm_roadmap.KIND.folder + "/",
                               mdm_roadmap.parse_entry)


# Only for the files the change itself adds or edits: an item that another pull request moved
# meanwhile must not turn everyone else's checks red. `roadmap.py check` and the release read all.
def check_roadmap_item(tree: Tree) -> Iterator[Finding]:
    if mdm_roadmap is None:
        return  # check_roadmap says so
    folder = mdm_roadmap.KIND.folder + "/"
    entries = []
    for path in tree.paths():
        if path.startswith(folder) and path[len(folder):] not in mdm_changelog.NOT_FRAGMENTS:
            try:
                entries.append(mdm_roadmap.parse_entry(path[len(folder):], tree.text(path) or ""))
            except mdm_changelog.FragmentError:
                pass  # check_roadmap's
    _, problems = mdm_roadmap.resolve(tree.lines(mdm_roadmap.ROADMAP), entries)
    for name, what in problems:
        path = folder + name
        if path in (tree.added or {}):
            n = next((n for n, line in enumerate(tree.lines(path), 1)
                      if line.startswith("Replaces:")), 0)
            yield Finding("roadmap-item", path, n, what, name)


# ---- a test's App and its runtime end with the test --------------------------------------------

# An App never dropped, or a runtime leaked for it, keeps its threads to the end of the test run:
# some 200 of them were 900 threads, more than a 32-bit test program has room for (12-22: main's
# 32-bit Windows jobs, which pull requests don't run).
KEPT_APP = re.compile(
    r"\bManuallyDrop\s*<\s*(?:\w+\s*::\s*)*App\s*>"
    r"|\bManuallyDrop\s*::\s*new\s*\(\s*(?:\w+\s*::\s*)*App\s*::"
    r"|\bmem\s*::\s*forget\s*\(\s*app\s*\)")
KEPT_RUNTIME = re.compile(
    r"\bBox\s*::\s*leak\s*\(\s*Box\s*::\s*new\s*\(\s*(?:\w+\s*::\s*)*"
    r"(?:Runtime\s*::\s*new\b|Builder\s*::\s*new_(?:current|multi)_thread\b)")


def check_test_app(tree: Tree) -> Iterator[Finding]:
    for path in tree.paths():
        if not (path.startswith("crates/") and path.endswith(".rs")):
            continue
        text = tree.text(path) or ""
        lines = text.splitlines()
        for rx, what in ((KEPT_APP, "an App that is never dropped"),
                         (KEPT_RUNTIME, "a runtime leaked, its threads with it")):
            for m in rx.finditer(text):
                n = text.count("\n", 0, m.start()) + 1
                # Not in a comment (the match starts after one).
                if m.group(0)[:3] in code_part(lines[n - 1]):
                    yield Finding("test-app", path, n, what, lines[n - 1])


# ---- the rules --------------------------------------------------------------------------------


@dataclass(frozen=True)
class Rule:
    id: str
    check: Callable[[Tree], Iterable[Finding]]
    why: str
    fix: str
    diff: bool = False
    level: str = "error"  # "warning": reported, never fails the run


RULES = [
    Rule("sleep", check_sleep,
         "a test that waits a fixed time passes by luck and fails on a slow CI runner.",
         "wait for the condition itself (poll with a deadline, a channel, the process's exit); "
         "a pause between polls, or one that is the point of the test, is marked.",
         diff=True),
    Rule("platform-calls", check_platform_calls,
         "the app's Windows calls live in crates/app/src/win32.rs and its Linux and macOS calls "
         "in unix.rs, so the rest stays portable and the platform code is reviewed in one place.",
         "move the call behind a function in win32.rs or unix.rs and call that."),
    Rule("unsafe-code", check_unsafe_code,
         "the workspace denies unsafe code; only win32.rs, unix.rs and the few files listed in "
         "tools/ci/lint_allowlist.txt own it, so every unsafe block is in a known place.",
         "put the call in win32.rs or unix.rs; a new file that must own unsafe code is listed."),
    Rule("loopback", check_loopback,
         "a test or tool listening beyond 127.0.0.1 raises a firewall prompt over someone's work "
         "and exposes a test server to the network; `localhost` also reaches other programs' "
         "browser hooks.",
         "listen on 127.0.0.1 (Rust `127.0.0.1:0`, Node `.listen(port, \"127.0.0.1\")`, Python "
         "`(\"127.0.0.1\", port)`); an address that is only a value under test is marked."),
    Rule("data-dir", check_data_dir,
         "an MDM started without its own data folder reads and rewrites the real user's settings "
         "and download list.",
         "set MDM_DATA_DIR to a folder of the script's or test's own (or pass --data <folder>); "
         "a file that only names the program, or starts something else, is marked."),
    Rule("delete-path", check_delete_path,
         "a delete with a relative path or a wildcard removes whatever the current folder holds "
         "when a script runs from somewhere else.",
         "delete by a path rooted in a variable or an absolute path, without wildcards "
         "(`find \"$dir\" -maxdepth 1 -type f -delete`, `Get-ChildItem $dir | Remove-Item`)."),
    Rule("ps-alias", check_ps_alias,
         "a built-in alias wins over a function of the same name, so calling the helper runs "
         "the alias's command instead (`cli` is Clear-Item).",
         "give the function a Verb-Noun name."),
    Rule("secret", check_secret,
         "a key or token in the repository is public the moment it is pushed.",
         "remove it, revoke it, and read it from the environment or a git-ignored file; a "
         "made-up test value is marked."),
    Rule("android-exported", check_android_exported,
         "an exported Android component can be started by any app on the phone.",
         "set android:exported=\"false\"; a component that must be reachable from outside is "
         "listed."),
    Rule("android-download-target", check_android_download_target,
         "browsers list download apps without the activities that also open web pages (Firefox "
         "for Android's \"open the download with another app\" leaves out every browser, by "
         "package and activity name), so a typed file-link filter on the browser's activity is "
         "never offered.",
         "put the typed http(s) VIEW filter on an <activity-alias> of its own (.DownloadLink), "
         "not on the activity that opens web pages."),
    Rule("android-alias-lib-name", check_android_alias_lib_name,
         "NativeActivity and GameActivity read android.app.lib_name from the component they were "
         "started as: started through an alias without it, they load no library and the launch "
         "fails.",
         "repeat the target activity's <meta-data android:name=\"android.app.lib_name\"> in the "
         "<activity-alias>."),
    Rule("roadmap-cut", check_roadmap_cut,
         "a ROADMAP entry that stops at \"in\" has lost the area issue it belongs to (a merge "
         "kept two entries' identical last line once).",
         "end the entry with its area issue's link and the closing parenthesis."),
    Rule("conflict-marker", check_conflict_marker,
         "a merge-conflict marker left in a file breaks it, silently in Markdown and catalogs.",
         "resolve the conflict (only ROADMAP.md keeps both sides; new lines are files in changes/ "
         "and roadmap/, which don't collide)."),
    Rule("roadmap", check_roadmap,
         "pull requests that all wrote in ROADMAP.md collided there; each change's line is now a "
         "file of its own in roadmap/, which a release puts in place (tools/release/roadmap.py), "
         "so a line it can't place or that lost its end is caught here.",
         "write the line as roadmap/<branch>.md: its section's heading (`### Done`, `### Being "
         "built`...) and the one `- ` entry under it, without its sign, ending with its issue's "
         "link (`python tools/release/roadmap.py new <Section>`; roadmap/README.md)."),
    Rule("roadmap-item", check_roadmap_item,
         "a roadmap line that replaces an item must name one item of ROADMAP.md, and no other "
         "file may replace the same one, or the release can't put it in place.",
         "copy the item's first words from ROADMAP.md after `Replaces:`, enough to name one item; "
         "an item whose line is a file in roadmap/ is changed in that file.",
         diff=True),
    Rule("changelog", check_changelog,
         "pull requests that all wrote at the top of CHANGELOG.md collided there; each change is "
         "now a file of its own in changes/, which the changelog's readers put in place "
         "(tools/release/changelog.py), so two pull requests never touch the same lines.",
         "write the change as changes/<branch>.md: its section's heading (`### Added`, "
         "`### Changed`, `### Fixed`...) and the one `- ` entry under it, as the changelog will "
         "show it (`python tools/release/changelog.py new <Section>`); `changelog.py adopt` "
         "moves entries written in CHANGELOG.md's [Unreleased] into such files."),
    Rule("translation-placeholders", check_placeholders,
         "a translation that drops, adds or renames a placeholder ({n}, {name}, $site$) shows the "
         "wrong value, or none, in that language only, where no one reviewing English sees it.",
         "keep exactly the English text's placeholders, as many and spelled the same (their order "
         "may change); for a machine row, run tools/i18n/translate.py again for it."),
    Rule("debug-code", check_debug_code,
         "dbg!, todo! and unimplemented! are left-overs that print to a terminal no user sees or "
         "panic when reached; a crate that logs through tracing writes its messages there, where "
         "a log (and a crash report) keeps them.",
         "remove it, or log with tracing (tracing::debug!, info!, warn!); a program's own entry "
         "point (src/main.rs, src/bin/) and test code may print; output meant for the terminal "
         "(the command line's) is marked or listed."),
    Rule("private-path", check_private_path,
         "a local private path (someone's profile folder, a maintainer's scratch or key folder, "
         "private notes) says how one computer is set up, and the repository is public.",
         "write the path for anyone: %USERPROFILE%, $HOME, <folder>, or a made-up example user "
         "(you, someone); name what a key file is for, not where it is kept."),
    Rule("security-wording", check_security_wording,
         "security fixes are described vaguely in public (what got safer, not how it could be "
         "attacked) until users have had time to update.",
         "say what changed for users (\"links from pages are checked more strictly\"); a word "
         "used in another sense is fine, this is a reminder only.",
         diff=True, level="warning"),
    Rule("bidi-join", check_bidi_join,
         "in a right-to-left language, text MDM doesn't translate (a site's error, a name, an "
         "address, a size) joined to a translated sentence takes the sentence's direction: an "
         "English error's brackets move to its other end, a size's number to the wrong side of "
         "its unit.",
         "give the value a {placeholder} in the translated text and fill it with "
         "crate::i18n::fmt, which isolates each value; or wrap it in crate::i18n::isolate (a "
         "name, an error) or crate::i18n::ltr (a path, an address); a join of translated texts "
         "only, or of a bare number, is marked.",
         diff=True),
    Rule("doc-links", check_doc_links,
         "a link inside the docs or the website (another page, a heading, a picture) that leads "
         "nowhere is a dead end on GitHub and on the site.",
         "point it at the file's or heading's current name (a heading's anchor is its text in "
         "lower case, spaces as dashes, punctuation dropped); links to other sites are checked "
         "weekly by the Docs workflow, never here."),
    Rule("test-app", check_test_app,
         "a test's App or runtime that never ends keeps its threads until the last test: "
         "together they took all the address space of the 32-bit Windows test programs, which "
         "run on main only.",
         "make it with `TestApp` and `TestRuntime` (crates/app/src/testapp.rs), which end with "
         "the test and save nothing; a runtime that must outlive its test is marked."),
]
BY_ID = {r.id: r for r in RULES}


# ---- exceptions -------------------------------------------------------------------------------


@dataclass(frozen=True)
class Allow:
    rule: str
    path: str
    text: str
    reason: str
    line: int


def read_allowlist(text: str) -> tuple[list[Allow], list[str]]:
    entries, errors = [], []
    for n, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = [p.strip() for p in line.split("|", 3)]
        if len(parts) != 4 or not parts[3]:
            errors.append(f"{ALLOWLIST}:{n}: needs `<rule> | <path glob> | <text> | <reason>`")
            continue
        entries.append(Allow(parts[0], parts[1], parts[2], parts[3], n))
    return entries, errors


def allowed(f: Finding, entries: list[Allow]) -> Allow | None:
    for a in entries:
        if a.rule == f.rule and glob(f.path, a.path) and (not a.text or a.text in f.text):
            return a
    return None


def run(tree: Tree, rules: list[Rule], allow_text: str) -> tuple[list[Finding], list[str]]:
    """The findings left after the exceptions, and the allowlist's own errors."""
    entries, errors = read_allowlist(allow_text)
    ids = {r.id for r in rules}
    used: set[int] = set()
    left = []
    for rule in rules:
        if rule.diff and tree.added is None:
            continue
        for f in rule.check(tree):
            if f.line and marked(tree.lines(f.path), f.line, f.rule):
                continue
            a = allowed(f, entries)
            if a:
                used.add(a.line)
                continue
            left.append(f)
    for a in entries:
        if a.rule in ids and a.line not in used and not BY_ID[a.rule].diff:
            errors.append(f"{ALLOWLIST}:{a.line}: `{a.rule} | {a.path} | {a.text}` matches "
                          "nothing any more: remove it")
        elif a.rule not in BY_ID and a.rule != "english-row":
            errors.append(f"{ALLOWLIST}:{a.line}: no rule named `{a.rule}`")
    return left, errors


# ---- the diff ---------------------------------------------------------------------------------

HUNK = re.compile(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@")


def added_lines(diff: str) -> dict[str, set[int]]:
    out: dict[str, set[int]] = {}
    cur = None
    for line in diff.splitlines():
        if line.startswith("+++ "):
            name = line[4:]
            cur = None if name == "/dev/null" else name[2:] if name[:2] == "b/" else name
        elif line.startswith("@@") and cur is not None:
            m = HUNK.match(line)
            if m:
                start, count = int(m.group(1)), int(m.group(2) or "1")
                out.setdefault(cur, set()).update(range(start, start + count))
    return out


def diff_against(base: str, root: Path = ROOT) -> dict[str, set[int]]:
    try:
        mb = git("merge-base", base, "HEAD", cwd=root).strip()
    except subprocess.CalledProcessError:
        mb = base  # a shallow clone: the base itself (the merge commit's first parent)
    return added_lines(git("diff", "--no-color", "--no-renames", "--no-ext-diff", "-U0", mb,
                           cwd=root))


# ---- output -----------------------------------------------------------------------------------


def report(findings: list[Finding], errors: list[str], annotate: bool) -> str:
    out = []
    for f in findings:
        rule = BY_ID[f.rule]
        where = f"{f.path}:{f.line}" if f.line else f.path
        warn = " (a warning only)" if rule.level == "warning" else ""
        out.append(f"{where}: [{f.rule}] {f.what}{warn}")
        if f.text and f.line:
            out.append(f"    {f.text.strip()[:160]}")
        out.append(f"    why: {rule.why}")
        out.append(f"    fix: {rule.fix}")
        out.append(f"    exception (with its reason): `{f.rule}-ok: <reason>` in a comment on the "
                   f"line or the line above, or a line in {ALLOWLIST}")
        if annotate:
            msg = f"{f.what}. Why: {rule.why} Fix: {rule.fix}".replace("\n", " ")
            out.append(f"::{rule.level} file={f.path},line={max(f.line, 1)},title=lint: {f.rule}::{msg}")
    for e in errors:
        out.append(e)
        if annotate:
            out.append(f"::error file={ALLOWLIST},title=lint allowlist::{e}")
    return "\n".join(out)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--base", help="also check the lines added since this commit")
    ap.add_argument("--only", help="comma-separated rule ids")
    ap.add_argument("--list", action="store_true", help="list the rules and exit")
    ap.add_argument("--root", default=str(ROOT), help=argparse.SUPPRESS)
    args = ap.parse_args(argv)
    if args.list:
        for r in RULES:
            print(f"{r.id}{' (diff)' if r.diff else ''}"
                  f"{' (warning)' if r.level == 'warning' else ''}: {r.why}")
        return 0
    root = Path(args.root)
    rules = RULES
    if args.only:
        wanted = [w.strip() for w in args.only.split(",") if w.strip()]
        unknown = [w for w in wanted if w not in BY_ID]
        if unknown:
            ap.error(f"no rule named {', '.join(unknown)}")
        rules = [BY_ID[w] for w in wanted]
    tree = Tree(root=root)
    if args.base:
        tree.added = diff_against(args.base, root)
    allow_path = root / ALLOWLIST
    allow_text = allow_path.read_text(encoding="utf-8") if allow_path.exists() else ""
    findings, errors = run(tree, rules, allow_text)
    text = report(findings, errors, os.environ.get("GITHUB_ACTIONS") == "true")
    if text:
        print(text)
    ran = [r.id for r in rules if not r.diff or tree.added is not None]
    failing = [f for f in findings if BY_ID[f.rule].level == "error"]
    print(f"lint rules: {len(ran)} run ({', '.join(ran)}); {len(tree.paths())} files; "
          f"{len(failing)} finding(s), {len(findings) - len(failing)} warning(s), "
          f"{len(errors)} allowlist error(s)")
    if args.base:
        new = [ln for ln in git("diff", "--no-color", "-U0", args.base, "--", ALLOWLIST, cwd=root)
               .splitlines() if ln.startswith("+") and not ln.startswith("+++")
               and ln[1:].strip() and not ln[1:].lstrip().startswith("#")]
        if new:
            print("exceptions this change adds to the allowlist (a reviewer checks each reason):")
            print("\n".join("  " + ln[1:] for ln in new))
    return 1 if failing or errors else 0


if __name__ == "__main__":
    sys.exit(main())
