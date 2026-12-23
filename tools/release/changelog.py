#!/usr/bin/env python3
"""CHANGELOG.md's coming release, one file per change in changes/.

Every pull request used to add its line at the top of CHANGELOG.md, so any two of them collided
there. Now each change is a small Markdown file of its own, `changes/<branch>.md`, and this
script puts them together where the changelog is read:

    python tools/release/changelog.py new <Section>    changes/<branch>.md to fill in
    python tools/release/changelog.py check            every fragment, and CHANGELOG.md's
                                                       [Unreleased] holding none of them
    python tools/release/changelog.py show [--out F]   CHANGELOG.md with the fragments in place
    python tools/release/changelog.py unreleased       only its [Unreleased] section
    python tools/release/changelog.py release X.Y.Z [--date YYYY-MM-DD] [--summary TEXT]
                                                       the fragments become ## [X.Y.Z] in
                                                       CHANGELOG.md, and are deleted
    python tools/release/changelog.py adopt [--number] entries written in CHANGELOG.md's
                                                       [Unreleased] (an older branch's) become
                                                       fragments

A fragment is the changelog's own words: its section's heading, then the one entry, exactly as
the changelog shows it (a `- ` line; its wrapped lines and sub-items indented):

    ### Fixed

    - **A short title** ([#123](https://github.com/anefzaoui/misterdownloadmanager/issues/123)):
      what changed, for users.

The sections, in this order: Added, Changed, Deprecated, Removed, Fixed, Security. Within a
section, entries follow their files' names (letters' case ignored), so a name never decides more
than its place. One change per file; another change gets a file of its own (`<branch>-2.md`).

tools/android/release-meta.mjs reads the fragments the same way (Node only); both are tested
against tools/release/changelog-cases.json. tools/release/roadmap.py reads the roadmap's files
(roadmap/) with this file's reader: a `Kind` says what differs. Standard library only, Python 3.10 or later.
Tests: tools/release/tests/test_changelog.py.
"""

from __future__ import annotations

import argparse
import datetime
import re
import subprocess
import sys
import unicodedata
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import version as mdm_version  # noqa: E402  (tools/release/version.py: the version's format)

ROOT = Path(__file__).resolve().parents[2]
FOLDER = "changes"
CHANGELOG = "CHANGELOG.md"
SECTIONS = ("Added", "Changed", "Deprecated", "Removed", "Fixed", "Security")
# Files in changes/ that aren't fragments.
NOT_FRAGMENTS = {"README.md"}
NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]*\.md")
UNRELEASED = re.compile(r"^## \[Unreleased\][^\n]*$", re.M | re.I)
NEXT_SECTION = re.compile(r"^## ", re.M)
HEADING = re.compile(r"^(#{1,6})[ \t]+(.*?)[ \t]*#*[ \t]*$")


class FragmentError(ValueError):
    """A fragment (or CHANGELOG.md's [Unreleased]) that can't be read, with where and why."""


@dataclass(frozen=True)
class Kind:
    """A folder of fragments: the changelog's, or the roadmap's (roadmap.py)."""
    folder: str
    page: str                   # what its entries end up in, for messages
    sections: tuple[str, ...]
    replaces: bool = False      # a `Replaces: <words>` line may stand before the entry


CHANGES = Kind(FOLDER, "the changelog", SECTIONS)
REPLACES = re.compile(r"Replaces:[ \t]*(.*?)[ \t]*")


@dataclass(frozen=True)
class Fragment:
    name: str      # the file's name in changes/
    section: str   # one of SECTIONS
    entry: str     # "- ..." with its indented lines, no trailing newline
    replaces: str = ""  # the first words of the item it replaces (the roadmap's only)


def sort_key(name: str) -> tuple[str, str]:
    return (name.lower(), name)


def fix_hint(kind: Kind = CHANGES) -> str:
    return f"one of {', '.join('`### ' + s + '`' for s in kind.sections)}"


def parse_fragment(name: str, text: str, kind: Kind = CHANGES) -> Fragment:
    """A fragment's section and entry, or FragmentError saying what is wrong and where."""
    where = f"{kind.folder}/{name}"
    if name in NOT_FRAGMENTS:
        raise FragmentError(f"{where}: not a fragment")
    if not NAME.fullmatch(name):
        raise FragmentError(
            f"{where}: a fragment's name is letters, digits, `.`, `_` and `-`, ending in `.md` "
            f"(the branch's name, `/` written `-`: {kind.folder}/fix-video-names.md)")
    lines = text.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    if lines and lines[0].startswith("﻿"):
        lines[0] = lines[0][1:]
    i = 0
    while i < len(lines) and not lines[i].strip():
        i += 1
    if i == len(lines):
        raise FragmentError(f"{where}: empty; a fragment is its section's heading ({fix_hint(kind)}) "
                            "and the entry under it")
    m = HEADING.match(lines[i])
    if not m:
        raise FragmentError(f"{where}:{i + 1}: a fragment starts with its section's heading, "
                            f"{fix_hint(kind)}; found `{lines[i].strip()[:60]}`")
    section = m.group(2)
    if len(m.group(1)) != 3 or section not in kind.sections:
        raise FragmentError(f"{where}:{i + 1}: `{lines[i].strip()[:60]}` isn't a section "
                            f"{kind.page} has: {fix_hint(kind)}")
    i += 1
    while i < len(lines) and not lines[i].strip():
        i += 1
    replaces = ""
    if kind.replaces and i < len(lines) and (m := REPLACES.fullmatch(lines[i])):
        replaces = m.group(1)
        if not replaces:
            raise FragmentError(f"{where}:{i + 1}: `Replaces:` names no item; write the first "
                                "words of the item this entry takes the place of")
        i += 1
        while i < len(lines) and not lines[i].strip():
            i += 1
    if i == len(lines):
        raise FragmentError(f"{where}: `### {section}` and no entry under it; write the change "
                            f"as {kind.page} will show it, a line starting with `- `")
    if not lines[i].startswith("- ") or not lines[i][2:].strip():
        raise FragmentError(f"{where}:{i + 1}: the entry is a line starting with `- ` and its "
                            f"text, as {kind.page} shows it; found `{lines[i].strip()[:60]}`")
    body = [lines[i]]
    i += 1
    for j in range(i, len(lines)):
        line = lines[j]
        if not line.strip():
            body.append("")
        elif line[0] in " \t":
            body.append(line)
        elif line.startswith("- "):
            raise FragmentError(f"{where}:{j + 1}: a second entry; one change per file (put this "
                                f"one in a file of its own, such as {kind.folder}/<branch>-2.md)")
        elif HEADING.match(line):
            raise FragmentError(f"{where}:{j + 1}: a second heading; a fragment has one section "
                                "and one entry (another section's change goes in a file of its own)")
        else:
            raise FragmentError(f"{where}:{j + 1}: text after the entry that isn't indented; an "
                                "entry's further lines start with two spaces")
    while body and not body[-1]:
        body.pop()
    # Past the trailing blank lines, a blank line inside the entry is followed by an indented
    # one (anything else failed above), so the entry stays one list item.
    return Fragment(name, section, "\n".join(body), replaces)


def fragment_paths(root: Path, kind: Kind = CHANGES) -> list[Path]:
    folder = root / kind.folder
    if not folder.is_dir():
        return []
    return sorted((p for p in folder.iterdir() if p.name not in NOT_FRAGMENTS),
                  key=lambda p: sort_key(p.name))


def taken_names(folder: Path) -> set[str]:
    """Reserve non-fragment names too: readme.md can overwrite README.md on Windows."""
    return {p.name.lower() for p in folder.iterdir()} | {name.lower() for name in NOT_FRAGMENTS}


def read_fragments(root: Path, kind: Kind = CHANGES, parse=parse_fragment) -> list[Fragment]:
    """Every fragment in the folder, in order; FragmentError lists every problem at once."""
    out, errors = [], []
    for p in fragment_paths(root, kind):
        if p.is_dir():
            errors.append(f"{kind.folder}/{p.name}: a folder; fragments sit directly in "
                          f"{kind.folder}/")
            continue
        try:
            text = p.read_bytes().decode("utf-8")
        except UnicodeDecodeError:
            errors.append(f"{kind.folder}/{p.name}: not UTF-8 text")
            continue
        try:
            out.append(parse(p.name, text, kind))
        except FragmentError as e:
            errors.append(str(e))
    if errors:
        raise FragmentError("\n".join(errors))
    return out


def ordered(fragments: list[Fragment]) -> dict[str, list[Fragment]]:
    """The fragments by section, in SECTIONS' order, each section by file name."""
    by = {s: [] for s in SECTIONS}
    for f in sorted(fragments, key=lambda f: sort_key(f.name)):
        by[f.section].append(f)
    return {s: fs for s, fs in by.items() if fs}


def sections_text(fragments: list[Fragment]) -> str:
    """`### Added` and its entries, then the next section's, ...; "" for none."""
    return "\n\n".join(f"### {s}\n\n" + "\n".join(f.entry for f in fs)
                       for s, fs in ordered(fragments).items())


# ---- CHANGELOG.md -------------------------------------------------------------------------------


@dataclass
class Changelog:
    """CHANGELOG.md cut around its [Unreleased] section (text with "\\n" line ends)."""
    head: str        # up to and including the "## [Unreleased]" line
    body: str        # the section's own text (its note), stripped
    tail: str        # from the next "## " on ("" when there is none)
    crlf: bool = False
    body_line: int = 0  # the body's first line in the file (1-based), for messages

    @classmethod
    def parse(cls, text: str) -> "Changelog":
        crlf = "\r\n" in text
        text = text.replace("\r\n", "\n")
        m = UNRELEASED.search(text)
        if not m:
            raise FragmentError(f"{CHANGELOG} has no `## [Unreleased]` section for the fragments")
        n = NEXT_SECTION.search(text, m.end())
        end = n.start() if n else len(text)
        raw = text[m.end(): end]
        heading_line = text.count("\n", 0, m.start()) + 1
        lead = len(raw) - len(raw.lstrip("\n"))
        return cls(text[: m.end()], raw.strip("\n"), text[end:], crlf, heading_line + lead)

    def body_entries(self) -> list[tuple[int, str]]:
        """Lines of the section's own text that are entries or headings (1-based line numbers)."""
        return [(self.body_line + k, line) for k, line in enumerate(self.body.split("\n"))
                if line.startswith("- ") or HEADING.match(line)]

    def render(self, sections: str) -> str:
        parts = [p for p in (self.body, sections) if p]
        middle = "\n\n" + "\n\n".join(parts) + "\n\n" if parts else "\n\n"
        text = self.head + middle + self.tail
        if not self.tail:
            text = text.rstrip("\n") + "\n"
        return text.replace("\n", "\r\n") if self.crlf else text


def read_changelog(root: Path) -> Changelog:
    return Changelog.parse((root / CHANGELOG).read_bytes().decode("utf-8"))


def assemble(changelog_text: str, fragments: list[Fragment]) -> str:
    """CHANGELOG.md's text with the fragments' sections at the end of [Unreleased]."""
    return Changelog.parse(changelog_text).render(sections_text(fragments))


def unreleased(changelog_text: str, fragments: list[Fragment]) -> str:
    """Only the assembled [Unreleased] section, its heading included."""
    log = Changelog.parse(changelog_text)
    heading = log.head[log.head.rfind("\n") + 1:]
    parts = [p for p in (log.body, sections_text(fragments)) if p]
    return heading + "\n\n" + "\n\n".join(parts) + "\n" if parts else heading + "\n"


def check(root: Path) -> list[str]:
    """What is wrong in changes/ and in CHANGELOG.md's [Unreleased]; [] when all is well."""
    errors = []
    try:
        read_fragments(root)
    except FragmentError as e:
        errors += str(e).split("\n")
    try:
        log = read_changelog(root)
    except FragmentError as e:
        errors.append(str(e))
    else:
        stray = log.body_entries()
        errors += [f"{CHANGELOG}:{n}: an entry written in [Unreleased] (`{line[:50]}`); a change "
                   f"is a file in {FOLDER}/ now: `python tools/release/changelog.py adopt` "
                   "moves it into one" for n, line in stray[:3]]
        if len(stray) > 3:
            errors.append(f"{CHANGELOG}: and {len(stray) - 3} more lines like these in [Unreleased]")
    return errors


# ---- the release --------------------------------------------------------------------------------


def release(root: Path, version: str, date: str, summary: str = "") -> tuple[str, list[Path]]:
    """Writes ## [version] - date (the summary, then the fragments' sections) under
    [Unreleased] in CHANGELOG.md, then deletes the fragments. Returns the section and the files
    deleted. Refuses a pre-release, a version already there, no fragments, or a bad fragment."""
    try:
        v = mdm_version.Version(version)
    except ValueError as e:
        raise FragmentError(str(e)) from None
    if v.pre is not None:
        raise FragmentError(f"{version} is a pre-release: a pre-release is never released "
                            "(RELEASING.md); its changes stay in changes/")
    if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", date):
        raise FragmentError(f"--date {date!r}: YYYY-MM-DD")
    datetime.date.fromisoformat(date)
    fragments = read_fragments(root)
    if not fragments:
        raise FragmentError(f"{FOLDER}/ has no fragments: nothing to release")
    path = root / CHANGELOG
    log = read_changelog(root)
    if re.search(rf"^## \[{re.escape(v.display)}\]", log.tail, re.M):
        raise FragmentError(f"{CHANGELOG} already has `## [{v.display}]`")
    stray = log.body_entries()
    if stray:
        raise FragmentError(f"{CHANGELOG}:{stray[0][0]}: [Unreleased] holds an entry; "
                            "`python tools/release/changelog.py adopt` first")
    parts = [p for p in (summary.strip(), sections_text(fragments)) if p]
    section = f"## [{v.display}] - {date}\n\n" + "\n\n".join(parts) + "\n"
    log.tail = section + ("\n" + log.tail if log.tail else "")
    path.write_bytes(log.render("").encode("utf-8"))
    gone = []
    for f in fragments:
        p = root / FOLDER / f.name
        p.unlink()
        gone.append(p)
    return section, gone


# ---- adopting entries written in CHANGELOG.md ----------------------------------------------------


def slug(entry: str) -> str:
    """A file name's words from an entry: its bold title, else its first words."""
    text = entry[2:] if entry.startswith("- ") else entry
    m = re.match(r"\*\*(.+?)\*\*", text)
    words = m.group(1) if m else " ".join(text.split()[:8])
    words = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", words)
    words = unicodedata.normalize("NFKD", words).encode("ascii", "ignore").decode()
    s = re.sub(r"[^a-z0-9]+", "-", words.lower()).strip("-")
    if len(s) > 48:
        s = s[:48].rsplit("-", 1)[0]
    return s or "entry"


def split_body(log: Changelog) -> tuple[str, list[tuple[str, str]]]:
    """[Unreleased]'s own text: its note (before the first heading) and its entries."""
    lines = log.body.split("\n")
    note, entries = [], []
    section = None
    first = log.body_line
    for k, line in enumerate(lines):
        m = HEADING.match(line)
        if m:
            section = m.group(2)
            if len(m.group(1)) != 3 or section not in SECTIONS:
                raise FragmentError(f"{CHANGELOG}:{first + k}: `{line}` isn't a section a "
                                    f"fragment can have: {fix_hint()}")
            continue
        if section is None:
            if line.startswith("- "):
                raise FragmentError(f"{CHANGELOG}:{first + k}: an entry before any section's "
                                    "heading")
            note.append(line)
        elif line.startswith("- "):
            entries.append((section, line))
        elif line.strip() and line[0] in " \t" and entries:
            entries[-1] = (entries[-1][0], entries[-1][1] + "\n" + line)
        elif line.strip() and line[0] in " \t":
            raise FragmentError(f"{CHANGELOG}:{first + k}: an indented line before any entry")
        elif line.strip():
            raise FragmentError(f"{CHANGELOG}:{first + k}: text under `### {section}` that "
                                "isn't an entry (`- `) or one's indented line")
        elif entries and k + 1 < len(lines) and lines[k + 1][:1] in (" ", "\t") \
                and lines[k + 1].strip():
            entries[-1] = (entries[-1][0], entries[-1][1] + "\n")
    return "\n".join(note).strip("\n"), entries


def adopt(root: Path, number: bool = False) -> tuple[list[Path], list[str]]:
    """Moves the entries written in CHANGELOG.md's [Unreleased] into fragments, each its own
    file named after its title (`--number`: with its place first, 001-..., to keep their order),
    and leaves [Unreleased] its note only. An entry the same as one already in changes/ (or
    adopted just before) is dropped, as a merge that kept both sides doubled it. Returns the
    files written and the entries dropped."""
    log = read_changelog(root)
    note, entries = split_body(log)
    existing = read_fragments(root)
    seen = {(f.section, f.entry) for f in existing}
    folder = root / FOLDER
    folder.mkdir(exist_ok=True)
    taken = taken_names(folder)
    width = max(3, len(str(len(entries))))
    written, dropped = [], []
    for k, (section, entry) in enumerate(entries, 1):
        entry = "\n".join(line.rstrip() for line in entry.split("\n")).rstrip("\n")
        if (section, entry) in seen:
            dropped.append(entry.split("\n")[0][:80])
            continue
        seen.add((section, entry))
        base = (f"{k:0{width}d}-" if number else "") + slug(entry)
        name, n = f"{base}.md", 2
        while name.lower() in taken:
            name, n = f"{base}-{n}.md", n + 1
        taken.add(name.lower())
        p = folder / name
        p.write_bytes(f"### {section}\n\n{entry}\n".encode("utf-8"))
        written.append(p)
    log.body = note
    (root / CHANGELOG).write_bytes(log.render("").encode("utf-8"))
    return written, dropped


# ---- new ------------------------------------------------------------------------------------------


def branch_name(root: Path) -> str:
    try:
        out = subprocess.run(["git", "rev-parse", "--abbrev-ref", "HEAD"], cwd=root,
                             capture_output=True, text=True, check=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        out = ""
    name = re.sub(r"[^A-Za-z0-9._-]+", "-", out).strip("-.")
    return "" if name in ("", "HEAD", "main") else name


def new(root: Path, section: str, name: str = "", kind: Kind = CHANGES,
        replaces: str = "") -> Path:
    match = [s for s in kind.sections if s.lower() == section.lower()]
    if not match:
        raise FragmentError(f"no section {section!r}: {', '.join(kind.sections)}")
    base = name or branch_name(root)
    if not base:
        raise FragmentError("on main or no branch: give the fragment a name with --name")
    base = base[:-3] if base.endswith(".md") else base
    folder = root / kind.folder
    folder.mkdir(exist_ok=True)
    taken = taken_names(folder)
    file, n = f"{base}.md", 2
    while file.lower() in taken:
        file, n = f"{base}-{n}.md", n + 1
    if not NAME.fullmatch(file):
        raise FragmentError(f"{file}: letters, digits, `.`, `_` and `-` only")
    p = folder / file
    named = f"Replaces: {replaces}\n\n" if replaces else ""
    p.write_bytes(f"### {match[0]}\n\n{named}- \n".encode("utf-8"))
    return p


# ---- the command line -----------------------------------------------------------------------------


def write_out(text: str, out: str | None) -> None:
    if out:
        Path(out).write_bytes(text.encode("utf-8"))
    else:
        sys.stdout.buffer.write(text.encode("utf-8"))
        sys.stdout.flush()


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--root", default=str(ROOT), help="the repository (a scratch copy, tests)")
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("show", help="CHANGELOG.md with the fragments in [Unreleased]")
    s.add_argument("--out")
    s = sub.add_parser("unreleased", help="only the assembled [Unreleased] section")
    s.add_argument("--out")
    sub.add_parser("check", help="every fragment, and no entry left in CHANGELOG.md's [Unreleased]")
    s = sub.add_parser("release", help="the fragments become ## [X.Y.Z], and are deleted")
    s.add_argument("version")
    s.add_argument("--date", default=datetime.date.today().isoformat())
    s.add_argument("--summary", default="", help="the release's opening paragraph")
    s = sub.add_parser("adopt", help="entries written in CHANGELOG.md's [Unreleased] become fragments")
    s.add_argument("--number", action="store_true", help="name them 001-..., in their order")
    s = sub.add_parser("new", help="changes/<branch>.md with its section's heading, to fill in")
    s.add_argument("section", help=", ".join(SECTIONS))
    s.add_argument("--name", default="", help="the file's name (default: the branch's)")
    args = ap.parse_args(argv)
    root = Path(args.root)
    try:
        if args.cmd == "check":
            errors = check(root)
            for e in errors:
                print(f"error: {e}", file=sys.stderr)
            if errors:
                return 1
            n = len(fragment_paths(root))
            print(f"changelog: {n} fragment(s) in {FOLDER}/ ok, [Unreleased] in {CHANGELOG} holds none")
        elif args.cmd in ("show", "unreleased"):
            text = (root / CHANGELOG).read_bytes().decode("utf-8")
            fragments = read_fragments(root)
            write_out((assemble if args.cmd == "show" else unreleased)(text, fragments), args.out)
        elif args.cmd == "release":
            section, gone = release(root, args.version, args.date, args.summary)
            heads = re.findall(r"(?m)^### (.+)$", section)
            entries = sum(1 for line in section.split("\n") if line.startswith("- "))
            print(f"{CHANGELOG}: ## [{args.version}] - {args.date}, {entries} entries "
                  f"({', '.join(heads)}); {len(gone)} file(s) deleted from {FOLDER}/")
        elif args.cmd == "adopt":
            written, dropped = adopt(root, args.number)
            for d in dropped:
                print(f"dropped, already in {FOLDER}/: {d}")
            print(f"{len(written)} fragment(s) written in {FOLDER}/, {len(dropped)} doubled "
                  f"entr{'y' if len(dropped) == 1 else 'ies'} dropped; [Unreleased] keeps its note")
        elif args.cmd == "new":
            p = new(root, args.section, args.name)
            print(f"{p.relative_to(root).as_posix()}: write the change after `- `, as the "
                  "changelog will show it")
    except FragmentError as e:
        for line in str(e).split("\n"):
            print(f"error: {line}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
