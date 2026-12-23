"""Fail when a change undoes a person's translation work in the app's catalogs (i18n/<code>.tsv).

    python tools/i18n/reviewed_guard.py [--base origin/main]

A row without a `#, machine` line above it was checked by a person (a native speaker removed the
line, e.g. the Italian review of #150). Compared with the base, the working tree must keep every
such row whose English is still in i18n/en.tsv:
  * the row is still there (dropping it would lose the person's text);
  * it isn't marked `#, machine` again (tools/i18n/translate.py would then be free to replace it);
  * its text is unchanged, unless the new text is unmarked too (a person improving it).
A row whose English left en.tsv may go: the text it translated is gone.
CI runs this on pull requests. translate.py itself never resends a reviewed row.

A `#, fuzzy` line marks a person's row to look at again: a person's row still, never
`#, machine`. So that a reviewer sees them, every reviewed row whose text changed and every
reviewed row newly marked `#, fuzzy` is listed (without failing).

It also fails a row the change adds or rewrites (or a whole new catalog) whose "translation" is
the English text itself without a `#, machine` line: an untranslated row that looks reviewed, so
translate.py would never fill it in (English shipped as a translation in several pull requests).
Names and texts that stay the same in a language are listed in tools/ci/lint_allowlist.txt as
`english-row | i18n/<code>.tsv | <the English text> | <reason>` (a glob covers several catalogs).
"""

import argparse
import fnmatch
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
I18N = ROOT / "i18n"
NOT_CATALOGS = {"en.tsv", "languages.tsv"}
ALLOWLIST = ROOT / "tools" / "ci" / "lint_allowlist.txt"


def english_allowed(text):
    """(catalog glob, English text) pairs the allowlist keeps as they are."""
    out = []
    for line in text.splitlines():
        parts = [p.strip() for p in line.split("|", 3)]
        if len(parts) == 4 and parts[0] == "english-row" and parts[3]:
            out.append((parts[1], parts[2]))
    return out


def plain(s):
    """A text without its keyboard accelerators (`&File`) and placeholders (`{name}`)."""
    return re.sub(r"\{[^}]*\}", "", s.replace("&&", "\0").replace("&", "").replace("\0", "&"))


def english_copy(source, translation):
    """The translation is the English itself, and the English has words in it to translate."""
    return plain(translation) == plain(source) and re.search(r"[A-Za-z]{3}", plain(source))


def english_rows(name, old, new, allowed):
    """Rows of catalog `name` added or rewritten since `old` that only copy the English."""
    problems = []
    for key, (text, machine) in new.items():
        if machine or not english_copy(key[1], text):
            continue
        if key in old and old[key][0] == text:
            continue  # not this change's row
        if any(fnmatch.fnmatchcase(f"i18n/{name}", g) and src == key[1] for g, src in allowed):
            continue
        problems.append(f"{name}: new row is the English text, not marked '#, machine': "
                        f"{key[1][:70]!r} (translate it, mark it '#, machine' for translate.py, "
                        f"or list it in tools/ci/lint_allowlist.txt as english-row with a reason)")
    return problems


def rows(text):
    """(context, source) -> (translation, machine) of a catalog's text."""
    out, machine = {}, False
    for line in text.splitlines():
        if line.startswith("#, machine"):
            machine = True
            continue
        if line.startswith("#") or not line.strip():
            continue
        cols = line.split("\t")
        if len(cols) >= 3 and cols[0] != "@id":
            out[(cols[0], cols[1])] = (cols[2], machine)
        machine = False
    return out


def flagged(text):
    """The rows of a catalog's text with a `#, fuzzy` line: a person's, to look at again."""
    out, fuzzy = set(), False
    for line in text.splitlines():
        if line.startswith("#, fuzzy"):
            fuzzy = True
            continue
        if line.startswith("#") or not line.strip():
            continue
        cols = line.split("\t")
        if fuzzy and len(cols) >= 3:
            out.add((cols[0], cols[1]))
        fuzzy = False
    return out


def at_base(base, path):
    try:
        return subprocess.run(["git", "show", f"{base}:{path}"], cwd=ROOT, capture_output=True,
                              check=True).stdout.decode("utf-8")
    except subprocess.CalledProcessError:
        return None  # the catalog is new on this side


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", default="origin/main", help="the commit to compare with")
    args = ap.parse_args()

    english = set(rows((I18N / "en.tsv").read_text(encoding="utf-8")).keys())
    allowed = english_allowed(ALLOWLIST.read_text(encoding="utf-8")) if ALLOWLIST.exists() else []
    problems, changed = [], []
    for f in sorted(I18N.glob("*.tsv")):
        if f.name in NOT_CATALOGS:
            continue
        old_text = at_base(args.base, f"i18n/{f.name}")
        new_text = f.read_text(encoding="utf-8") if f.exists() else ""
        new = rows(new_text)
        old = rows(old_text) if old_text is not None else {}
        problems += english_rows(f.name, old, new, allowed)
        if old_text is None:
            continue
        was_flagged, now_flagged = flagged(old_text), flagged(new_text)
        for key, (text, machine) in old.items():
            if machine or key not in english:
                continue
            got = new.get(key)
            src = key[1][:70]
            if got is None:
                problems.append(f"{f.name}: reviewed row dropped: {src!r}")
            elif got[1]:
                what = "replaced by a machine one" if got[0] != text else "marked machine again"
                problems.append(f"{f.name}: reviewed row {what}: {src!r}")
            else:
                if got[0] != text:
                    changed.append(f"{f.name}: reviewed row rewritten: {src!r}")
                if key in now_flagged and key not in was_flagged:
                    changed.append(f"{f.name}: reviewed row marked Needs editing (#, fuzzy): {src!r}")
    if changed:
        print(f"{len(changed)} reviewed row(s) changed by a person (allowed; check them in the diff):")
        for c in changed:
            print(f"  {c}")
    for p in problems:
        print(p)
    if problems:
        sys.exit(f"{len(problems)} catalog problem(s): keep the person's rows, and never ship "
                 "the English as a reviewed translation (see tools/i18n/reviewed_guard.py)")
    print("reviewed translations kept; no new row copies the English")


if __name__ == "__main__":
    main()
