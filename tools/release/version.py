#!/usr/bin/env python3
"""MDM's version, from its one source: Cargo.toml's `[workspace.package] version`.

Every script that needs the version (the installers, the add-on's packing, the release workflows,
the website) asks this file instead of reading Cargo.toml itself, and gets the form it needs:

    python tools/release/version.py get [form]      one form (default: display)
    python tools/release/version.py get <form> --of <version>   a form of another version
    python tools/release/version.py json             every form, as JSON
    python tools/release/version.py shell            every form as shell assignments (eval):
                                                     version_display=..., version_deb=...
    python tools/release/version.py check [--tag <tag>]   the line, Cargo.lock, and a tag
    python tools/release/version.py set <version>    a release or a new cycle (RELEASING.md)
    python tools/release/version.py decode <addon>   an add-on number back to its version

The format is `X.Y.Z` for a release and `X.Y.Z-pre.N` for main between releases (each number at
most four digits, no leading zeros; N from 1). The forms, the same in crates/version (Rust) and
extension/background.js (`displayVersion`), all tested against tools/release/version-cases.json:

    display     0.6.0-pre.1     About, the title, --version, file names, Android's versionName
    base        0.6.0           the release it leads to: CHANGELOG, the website's "Coming with"
    pre         1               the pre-release's number (empty for a release)
    tag         v0.6.0-pre.1    the git tag a release has (a pre is never tagged: `check --tag`)
    win4        0.5.65535.1     Windows' four numbers (the exe's and the setup's file version)
    apple       0.6.0           CFBundleVersion (Apple takes at most three numbers)
    deb, rpm    0.6.0~pre.1     the Linux packages (`~` sorts before the release)
    addon       0.5.65535.1     the browser add-on's manifest `version` (numbers only)
    addon_name  0.6.0-pre.1     its `version_name` (Chromium, Safari), empty for a release

A pre's numbers (win4, addon) are its release's predecessor with N as a fourth part: higher than
every earlier release, lower than its own release, each part at most 65535 (Chrome's limit). A
release keeps its own: addon X.Y.Z, win4 X.Y.Z.0. Standard library only, Python 3.10 or later.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CASES = Path(__file__).resolve().with_name("version-cases.json")
NUM = r"(0|[1-9][0-9]{0,3})"
FORMAT = re.compile(rf"{NUM}\.{NUM}\.{NUM}(?:-pre\.([1-9][0-9]{{0,3}}))?")
# The [workspace.package] table's version line (the only one this file reads or writes).
# Stop at the next table: a dependency can have its own version line.
LINE = re.compile(r'(?m)^\[workspace\.package\][ \t]*\r?\n'
                  r'(?:(?![ \t]*\[)[^\n]*\n)*?'
                  r'^version[ \t]*=[ \t]*"([^"\r\n]*)"')
FORMS = ("display", "base", "pre", "tag", "win4", "apple", "deb", "rpm", "addon", "addon_name")
TOP = 65535


class Version:
    """A version in MDM's format (X.Y.Z or X.Y.Z-pre.N)."""

    def __init__(self, text: str):
        m = FORMAT.fullmatch(text)
        if not m:
            raise ValueError(f"{text!r} isn't a version MDM uses: X.Y.Z or X.Y.Z-pre.N "
                             "(numbers of at most four digits, no leading zeros, N from 1)")
        self.major, self.minor, self.patch = (int(g) for g in m.groups()[:3])
        self.pre = int(m.group(4)) if m.group(4) else None
        if self.pre is not None and (self.major, self.minor, self.patch) == (0, 0, 0):
            raise ValueError("0.0.0 can't have a pre-release: nothing comes before it")

    @property
    def base(self) -> str:
        return f"{self.major}.{self.minor}.{self.patch}"

    @property
    def display(self) -> str:
        return self.base if self.pre is None else f"{self.base}-pre.{self.pre}"

    def _numbers(self) -> tuple[int, ...]:
        """win4 and addon: a release's own three numbers; a pre's predecessor plus N."""
        if self.pre is None:
            return (self.major, self.minor, self.patch)
        if self.patch:
            before = (self.major, self.minor, self.patch - 1)
        elif self.minor:
            before = (self.major, self.minor - 1, TOP)
        else:
            before = (self.major - 1, TOP, TOP)
        return before + (self.pre,)

    def forms(self) -> dict[str, str | int | None]:
        numbers = self._numbers()
        tilde = self.base if self.pre is None else f"{self.base}~pre.{self.pre}"
        return {
            "display": self.display,
            "base": self.base,
            "pre": self.pre,
            "tag": f"v{self.display}",
            "win4": ".".join(map(str, (numbers + (0,))[:4])),
            "apple": self.base,
            "deb": tilde,
            "rpm": tilde,
            "addon": ".".join(map(str, numbers)),
            "addon_name": None if self.pre is None else self.display,
        }


def decode_addon(addon: str) -> str:
    """An add-on's manifest version back to the version it was packed from."""
    parts = [int(p) for p in addon.split(".")]
    if len(parts) != 4:
        return addon
    a, b, c, n = parts
    if c == TOP and b == TOP:
        return f"{a + 1}.0.0-pre.{n}"
    if c == TOP:
        return f"{a}.{b + 1}.0-pre.{n}"
    return f"{a}.{b}.{c + 1}-pre.{n}"


def sort_key(v: str) -> tuple:
    """SemVer precedence for any version a feed or a tag may name (`newer` in crates/version):
    the numbers (two are three with a zero), then a pre-release before its release, its parts
    numbers by value, words by ASCII, a number before a word, fewer parts first."""
    v = v.strip().lstrip("vV").split("+", 1)[0]
    main, _, pre = v.partition("-")
    nums = [int(p) if p.isdigit() else 0 for p in main.split(".")]
    # "1.0" is "1.0.0"; zeros past three never make a version newer.
    while len(nums) > 3 and nums[-1] == 0:
        nums.pop()
    nums += [0] * (3 - len(nums))
    ids = tuple((0, int(p), "") if p.isdigit() else (1, 0, p) for p in pre.split(".")) if pre else ()
    return (tuple(nums), not pre, ids)


def newer(a: str, b: str) -> bool:
    """`a` is a later version than `b` (SemVer's precedence, `sort_key`)."""
    return sort_key(a) > sort_key(b)


def cargo_toml(root: Path = ROOT) -> Path:
    return root / "Cargo.toml"


def source(root: Path = ROOT) -> str:
    """The version line's value, unchecked."""
    m = LINE.search(cargo_toml(root).read_text("utf-8"))
    if not m:
        raise SystemExit("no [workspace.package] version in Cargo.toml")
    return m.group(1)


def current(root: Path = ROOT) -> Version:
    try:
        return Version(source(root))
    except ValueError as e:
        raise SystemExit(f"Cargo.toml: {e}") from None


def workspace_crates(root: Path) -> set[str]:
    names = set()
    for manifest in (root / "crates").glob("*/Cargo.toml"):
        m = re.search(r'(?m)^name\s*=\s*"([^"]+)"', manifest.read_text("utf-8"))
        if m and re.search(r"(?m)^version\.workspace\s*=\s*true", manifest.read_text("utf-8")):
            names.add(m.group(1))
    return names


def lock_disagrees(root: Path, version: str) -> list[str]:
    """The workspace's crates whose Cargo.lock entry names another version."""
    lock = (root / "Cargo.lock").read_text("utf-8")
    entries = dict(re.findall(r'(?m)^\[\[package\]\]\nname = "([^"]+)"\nversion = "([^"]+)"', lock.replace("\r\n", "\n")))
    return sorted(f"{n} {entries.get(n, '(missing)')}" for n in workspace_crates(root) if entries.get(n) != version)


def check(root: Path, tag: str | None) -> list[str]:
    """What is wrong: the line's format, Cargo.lock, and a release tag (never a pre)."""
    try:
        v = Version(source(root))
    except ValueError as e:
        return [f"Cargo.toml: {e}"]
    errors = [f"Cargo.lock: {e} (Cargo.toml says {v.display}; run `cargo update --workspace`)"
              for e in lock_disagrees(root, v.display)]
    if tag is not None:
        try:
            Version(tag[1:] if tag.startswith("v") else "")
        except ValueError:
            errors.append(f"tag {tag}: not a release tag (vX.Y.Z)")
        else:
            if v.pre is not None or "-" in tag:
                errors.append(f"tag {tag}: a pre-release is never released (RELEASING.md): "
                              "no GitHub release, store upload, Docker image or package")
            elif tag != f"v{v.display}":
                errors.append(f"tag {tag} but Cargo.toml says {v.display}")
    return errors


def set_version(root: Path, new: str, *, lock: bool = True) -> str:
    """Write `new` on the one line; Cargo.lock follows (cargo update --workspace)."""
    v = Version(new)
    path = cargo_toml(root)
    text = path.read_bytes().decode("utf-8")
    m = LINE.search(text)
    if not m:
        raise SystemExit("no [workspace.package] version in Cargo.toml")
    updated = (text[: m.start(1)] + v.display + text[m.end(1):]).encode("utf-8")
    path.write_bytes(updated)
    if lock:
        try:
            subprocess.run(["cargo", "update", "--workspace", "--offline"], cwd=root, check=True)
        except (OSError, subprocess.CalledProcessError, KeyboardInterrupt):
            # Undo only our own write. A local edit made while Cargo ran must survive.
            if path.is_file() and path.read_bytes() == updated:
                path.write_bytes(text.encode("utf-8"))
            else:
                print("warning: Cargo.toml changed during the update. Check its version.", file=sys.stderr)
            raise
    return v.display


def shell_line(k: str, val: object) -> str:
    # The values are checked by the format (digits, dots, "-pre.", "~pre.", "v"): safe unquoted,
    # quoted anyway.
    return f"{k}='{'' if val is None else val}'"


def main(argv: list[str]) -> int:
    root = ROOT
    cmd = argv[1] if len(argv) > 1 else "get"
    rest = argv[2:]
    if cmd == "get":
        of = None
        if "--of" in rest:
            i = rest.index("--of")
            of = rest[i + 1]
            rest = rest[:i] + rest[i + 2:]
        form = rest[0] if rest else "display"
        if form not in FORMS:
            raise SystemExit(f"no form {form!r}: {', '.join(FORMS)}")
        val = (Version(of) if of is not None else current(root)).forms()[form]
        print("" if val is None else val)
    elif cmd == "json":
        print(json.dumps(current(root).forms(), indent=2))
    elif cmd == "shell":
        for k, val in current(root).forms().items():
            print(shell_line(f"version_{k}", val))
    elif cmd == "check":
        tag = None
        if "--tag" in rest:
            tag = rest[rest.index("--tag") + 1]
        elif os.environ.get("GITHUB_REF_TYPE") == "tag":
            tag = os.environ.get("GITHUB_REF_NAME", "")
        errors = check(root, tag)
        for e in errors:
            print(f"error: {e}", file=sys.stderr)
        if errors:
            return 1
        print(f"version {source(root)} ok" + (f", tag {tag} ok" if tag else ""))
    elif cmd == "set":
        if len(rest) != 1:
            raise SystemExit("usage: version.py set <X.Y.Z | X.Y.Z-pre.N>")
        v = set_version(root, rest[0])
        print(f"Cargo.toml and Cargo.lock now say {v}. "
              + (f"The changelog: `python tools/release/changelog.py release {v} --date <date>` "
                 "(changes/ into ## [" + v + "]); " if "-" not in v else "")
              + "ROADMAP.md: `python tools/release/roadmap.py assemble`, then its version's "
                "section by hand; RELEASING.md has the rest.")
    elif cmd == "decode":
        print(decode_addon(rest[0]))
    else:
        print(__doc__, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
