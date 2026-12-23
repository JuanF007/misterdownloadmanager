#!/usr/bin/env python3
"""ROADMAP.md's coming lines, one file per change in roadmap/.

Every pull request used to write its line in ROADMAP.md, so nearly every merge put the others in
conflict there. Now each change brings its line as a small file of its own, `roadmap/<branch>.md`,
as changes/ does for the changelog, and a release puts the lines into ROADMAP.md:

    python tools/release/roadmap.py new <Section> [--replaces "<words>"]
                                               roadmap/<branch>.md to fill in
    python tools/release/roadmap.py check      every file, and every item one replaces
    python tools/release/roadmap.py show [--out F]   ROADMAP.md with the files' lines in place
    python tools/release/roadmap.py assemble   writes them into ROADMAP.md, deletes the files

A file is its section's heading, then the one entry, as ROADMAP.md will show it but without its
sign (the heading gives it):

    ### Done

    Replaces: Mirrors found by themselves

    - Mirrors found by themselves: Metalink files and the mirrors a server announces
      ([#2066](https://github.com/anefzaoui/misterdownloadmanager/issues/2066))

`Replaces:` is only for a line ROADMAP.md has already: it holds that item's first words, enough
to name one item, copied from the file or from the page. The item leaves its place and the entry
takes the one its heading says. Items of released versions can't be replaced. `assemble` writes
nothing at all when an item isn't found, when several fit, or when two files replace the same
one. A line ROADMAP.md has already (a run cut short) isn't added twice.

The files are read by changelog.py's reader. Standard library only, Python 3.10 or later.
Tests: tools/release/tests/test_roadmap.py.
"""

from __future__ import annotations

import argparse
import re
import sys
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import changelog  # noqa: E402  (tools/release/changelog.py: the fragments' reader)
from changelog import Fragment, FragmentError  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
ROADMAP = "ROADMAP.md"
# An entry's heading: its sign, and the headings in ROADMAP.md its line goes under.
PLACES = {
    "Done": ("✅", r"## Done since .+", None),
    "Being built": ("🔄", "## Being worked on", "### Being built"),
    "Bugs being looked into": ("🔍", "## Being worked on", "### Bugs being looked into"),
    "Planned: Downloads": ("📋", "## Planned", "### Downloads"),
    "Planned: Look and performance": ("📋", "## Planned", "### Look and performance"),
}
SIGNS = "✅🔄🔍📋"
KIND = changelog.Kind("roadmap", "the roadmap", tuple(PLACES), replaces=True)
ISSUE = re.compile(r"https://github\.com/anefzaoui/misterdownloadmanager/issues/\d+")
CODE = re.compile(r"(`+)(?:(?!\1).)+\1", re.S)
CUT = re.compile(r"(?:[,(\[]|(?:^|\s)(?:in|part of|and))$")


def parse_entry(name: str, text: str, kind: changelog.Kind = KIND) -> Fragment:
    """A file's section, replaced item and entry, or FragmentError saying what to write."""
    f = changelog.parse_fragment(name, text, kind)
    where = f"{kind.folder}/{name}"
    lines = text.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    first = next(n for n, line in enumerate(lines, 1) if line.startswith("- "))
    last = first + f.entry.count("\n")
    if f.entry[2:].lstrip()[0] in SIGNS:
        raise FragmentError(f"{where}:{first}: the entry starts with a sign; leave it out, "
                            f"`### {f.section}` gives it")
    plain = CODE.sub("", f.entry).rstrip()
    if CUT.search(plain) or plain.count("(") > plain.count(")") or plain.count("[") > plain.count("]"):
        raise FragmentError(f"{where}:{last}: the entry is cut short (it stops at "
                            f"`{f.entry[-30:].strip()}`, or a bracket stays open); write its end, "
                            "with its issue's link and the closing parenthesis")
    if not ISSUE.search(f.entry):
        raise FragmentError(
            f"{where}:{last}: no link to an issue; end the entry with the issue it belongs to, or "
            "its area's (the open issues named \"Bugs: ...\" and \"Ideas: ...\"): "
            "`([#2731](https://github.com/anefzaoui/misterdownloadmanager/issues/2731))`")
    return f


def read_entries(root: Path) -> list[Fragment]:
    return changelog.read_fragments(root, KIND, parse_entry)


# ---- ROADMAP.md -----------------------------------------------------------------------------------


@dataclass(frozen=True)
class Item:
    start: int   # its first line (0-based) and the one after its last
    end: int
    h2: str      # the headings it is under
    h3: str
    text: str    # as written, "- " and its sign included


def words(text: str) -> str:
    """An item's words, the same from the file and from the page: no sign, no Markdown marks."""
    text = re.sub(rf"^\s*(?:- )?\s*[{SIGNS}]?\s*", "", text)
    text = re.sub(r"\[([^\]]*)\]\([^)\s]*\)", r"\1", text)
    return re.sub(r"\s+", " ", re.sub(r"[*`]", "", text)).strip().casefold()


def items(lines: list[str]) -> list[Item]:
    out, h2, h3, i = [], "", "", 0
    while i < len(lines):
        line = lines[i]
        if line.startswith("## "):
            h2, h3 = line.rstrip(), ""
        elif line.startswith("### "):
            h3 = line.rstrip()
        elif line.startswith("- "):
            end = i + 1
            for j in range(i + 1, len(lines)):
                if lines[j].strip():
                    if lines[j][0] not in " \t":
                        break
                    end = j + 1
            out.append(Item(i, end, h2, h3, "\n".join(lines[i:end])))
            i = end
            continue
        i += 1
    return out


def section_end(lines: list[str], section: str) -> int:
    """The line after the section's last one with text, where its next item goes."""
    _, h2, h3 = PLACES[section]
    at = [n for n, line in enumerate(lines) if re.fullmatch(h2, line.rstrip())]
    if len(at) == 1 and h3:
        stop = next((n for n in range(at[0] + 1, len(lines)) if lines[n].startswith("## ")), len(lines))
        at = [n for n in range(at[0] + 1, stop) if lines[n].rstrip() == h3]
    if len(at) != 1:
        want = " and under it ".join(f"`{h.replace('.+', 'X.Y.Z')}`" for h in (h2, h3) if h)
        raise FragmentError(f"{ROADMAP}: `### {section}` entries need the heading {want}, once; "
                            f"found {len(at) or 'none'}")
    end = next((n for n in range(at[0] + 1, len(lines)) if re.match(r"#{1,6} ", lines[n])), len(lines))
    while not lines[end - 1].strip():
        end -= 1
    return end


def in_section(item: Item, section: str) -> bool:
    _, h2, h3 = PLACES[section]
    return bool(re.fullmatch(h2, item.h2)) and item.h3 == (h3 or "")


def line_of(f: Fragment) -> str:
    return f"- {PLACES[f.section][0]} {f.entry[2:].lstrip()}"


def resolve(lines: list[str], entries: list[Fragment]) -> tuple[list[tuple[Fragment, Item | None]],
                                                                list[tuple[str, str]]]:
    """What to place, each entry with the item it replaces, and what is wrong (file, message).
    An entry whose line is in its section already is left out."""
    there = items(lines)
    todo: list[tuple[Fragment, Item | None]] = []
    problems: list[tuple[str, str]] = []
    claimed: dict[int, str] = {}
    seen: set[tuple[str, str]] = set()
    for f in entries:
        same = (f.section, f.entry)
        if same in seen or any(i.text == line_of(f) and in_section(i, f.section) for i in there):
            continue
        seen.add(same)
        if not f.replaces:
            todo.append((f, None))
            continue
        want = words(f.replaces)
        found = [i for i in there if want and words(i.text).startswith(want)
                 and not i.h2.startswith("## Version ")]
        if len(found) == 1:
            other = claimed.setdefault(found[0].start, f.name)
            if other != f.name:
                said = (f"{ROADMAP}:{found[0].start + 1} is replaced by {KIND.folder}/{other} and "
                        f"{KIND.folder}/{f.name}; keep one file for the item, with both changes")
                problems += [(other, said), (f.name, said)]
            todo.append((f, found[0]))
        elif found:
            at = ", ".join(str(i.start + 1) for i in found[:5])
            problems.append((f.name, f"`Replaces: {f.replaces}` fits {len(found)} items of {ROADMAP} "
                                     f"(lines {at}); add the item's next words"))
        else:
            waiting = [e.name for e in entries if e is not f and want
                       and words(e.entry).startswith(want)]
            hint = (f"its line is still in {KIND.folder}/{waiting[0]}: change that file instead"
                    if waiting else "copy the item's first words from there, or leave `Replaces:` "
                                    "out for a new item")
            problems.append((f.name, f"`Replaces: {f.replaces}` fits no item of {ROADMAP} outside "
                                     f"its released versions; {hint}"))
    return todo, problems


def assemble(text: str, entries: list[Fragment]) -> str:
    """ROADMAP.md with the entries in place; FragmentError (every problem) places none."""
    crlf = "\r\n" in text
    lines = text.replace("\r\n", "\n").split("\n")
    todo, problems = resolve(lines, entries)
    if problems:
        raise FragmentError("\n".join(f"{KIND.folder}/{name}: {what}" for name, what in problems))
    put: dict[int, list[str]] = {}      # before this line, these
    gone: set[int] = set()
    for f, old in sorted(todo, key=lambda t: changelog.sort_key(t[0].name)):
        at = old.start if old and in_section(old, f.section) else section_end(lines, f.section)
        new = line_of(f).split("\n")
        if not lines[at - 1].startswith(("- ", " ", "\t")) and lines[at - 1].strip() and at not in put:
            new.insert(0, "")           # the section's first item, after its heading or note
        put.setdefault(at, []).extend(new)
        if old:
            gone.update(range(old.start, old.end))
    out: list[str] = []
    for n in range(len(lines) + 1):
        out += put.get(n, [])
        if n == len(lines) or n in gone:
            continue
        # A section's only item gone: one blank line stays, not two.
        if not lines[n].strip() and n - 1 in gone and out and not out[-1].strip():
            continue
        out.append(lines[n])
    return ("\r\n" if crlf else "\n").join(out)


def check(root: Path) -> list[str]:
    try:
        assemble((root / ROADMAP).read_bytes().decode("utf-8"), read_entries(root))
    except FragmentError as e:
        return str(e).split("\n")
    return []


def write(root: Path) -> list[Path]:
    """The entries into ROADMAP.md, then their files deleted (the files deleted)."""
    entries = read_entries(root)
    if not entries:
        return []
    path = root / ROADMAP
    path.write_bytes(assemble(path.read_bytes().decode("utf-8"), entries).encode("utf-8"))
    gone = [root / KIND.folder / f.name for f in entries]
    for p in gone:
        p.unlink()
    return gone


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--root", default=str(ROOT), help="the repository (a scratch copy, tests)")
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("check", help="every file in roadmap/, and every item one replaces")
    s = sub.add_parser("show", help="ROADMAP.md with the files' lines in place")
    s.add_argument("--out")
    sub.add_parser("assemble", help="write the lines into ROADMAP.md and delete the files")
    s = sub.add_parser("new", help="roadmap/<branch>.md with its section's heading, to fill in")
    s.add_argument("section", help="; ".join(PLACES))
    s.add_argument("--replaces", default="", help="the first words of the item it replaces")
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
            print(f"roadmap: {len(changelog.fragment_paths(root, KIND))} file(s) in {KIND.folder}/ ok")
        elif args.cmd == "show":
            text = (root / ROADMAP).read_bytes().decode("utf-8")
            changelog.write_out(assemble(text, read_entries(root)), args.out)
        elif args.cmd == "assemble":
            gone = write(root)
            print(f"{ROADMAP}: {len(gone)} file(s) of {KIND.folder}/ put in place and deleted")
        elif args.cmd == "new":
            p = changelog.new(root, args.section, args.name, KIND, args.replaces)
            print(f"{p.relative_to(root).as_posix()}: write the line after `- `, without its sign")
    except FragmentError as e:
        for line in str(e).split("\n"):
            print(f"error: {line}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
