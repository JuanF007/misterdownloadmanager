"""tools/release/roadmap.py: the roadmap's coming lines (roadmap/, one file per change), checked,
and put into ROADMAP.md at a release. Run: python3 -m unittest discover -s tools/release/tests -v
"""

from __future__ import annotations

import io
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(HERE.parent))
import changelog  # noqa: E402
import roadmap  # noqa: E402

ISSUES = "https://github.com/anefzaoui/misterdownloadmanager/issues"
PAGE = f"""# Roadmap

✅ done · 🔄 being built · 📋 planned · 🔍 looking into it

## Version 0.1.0

- ✅ Old thing ([#1]({ISSUES}/1))

## Done since 0.1.0

These ship in the next version.

- ✅ First ([#2]({ISSUES}/2))

## Being worked on

### Being built

- 🔄 **A panel** with `rows`,
  on two lines ([#3]({ISSUES}/3))
- 🔄 A panel for phones ([#4]({ISSUES}/4))

### Bugs being looked into

- 🔍 A freeze ([#5]({ISSUES}/5))

## Planned

### Downloads

- 📋 Mirrors found by themselves
  ([#6]({ISSUES}/6))

### Look and performance

- 📋 Benchmarks ([#7]({ISSUES}/7))
"""


def entry(section: str, text: str, replaces: str = "", issue: int = 9) -> str:
    named = f"Replaces: {replaces}\n\n" if replaces else ""
    return f"### {section}\n\n{named}- {text}\n  ([#{issue}]({ISSUES}/{issue}))\n"


def repo(d: str, files: dict[str, str], page: str = PAGE) -> Path:
    root = Path(d)
    (root / "roadmap").mkdir()
    (root / "roadmap" / "README.md").write_bytes(b"# How\n")
    (root / "ROADMAP.md").write_bytes(page.encode("utf-8"))
    for name, text in files.items():
        (root / "roadmap" / name).write_bytes(text.encode("utf-8"))
    return root


def run(*argv: str) -> tuple[int, str, str]:
    out, err = io.StringIO(), io.StringIO()
    with redirect_stdout(out), redirect_stderr(err):
        code = roadmap.main(list(argv))
    return code, out.getvalue(), err.getvalue()


class Entries(unittest.TestCase):
    def refused(self, text: str, *says: str) -> None:
        with self.assertRaises(roadmap.FragmentError) as e:
            roadmap.parse_entry("x.md", text)
        for s in says:
            self.assertIn(s, str(e.exception))

    def test_good(self):
        f = roadmap.parse_entry("x.md", entry("Done", "A thing", "Mirrors found"))
        self.assertEqual((f.section, f.replaces), ("Done", "Mirrors found"))
        roadmap.parse_entry("x.md", entry("Planned: Downloads", "Text with `a (` in code"))

    def test_bad_heading_says_which_there_are(self):
        self.refused(entry("Finished", "A thing"), "roadmap/x.md:1:", "`### Finished`",
                     "`### Done`", "`### Being built`", "`### Planned: Downloads`")

    def test_missing_issue_link_says_what_to_write(self):
        self.refused("### Done\n\n- A thing\n  told here\n", "roadmap/x.md:4:", "no link to an issue",
                     f"`([#2731]({ISSUES}/2731))`")
        self.refused("### Done\n\n- A thing (#12)\n", "no link to an issue")

    def test_cut_short_says_to_write_the_end(self):
        for end in (", in", " (part of", ",", " ([#3](https://exam"):
            with self.subTest(end=end):
                self.refused(f"### Done\n\n- A thing ([#2]({ISSUES}/2)){end}\n",
                             "roadmap/x.md:3:", "cut short", "write its end")
        self.refused(f"### Done\n\n- A thing ([#2]({ISSUES}/2), in\n", "cut short")

    def test_sign_empty_replaces_and_second_entry(self):
        self.refused(entry("Done", "✅ A thing"), "leave it out")
        self.refused("### Done\n\nReplaces:\n\n- A thing\n", "roadmap/x.md:3:", "names no item")
        self.refused(entry("Done", "One") + entry("Done", "Two")[10:], "a second entry")

    def test_the_changelog_takes_no_replaces_line(self):
        with self.assertRaises(changelog.FragmentError):
            changelog.parse_fragment("x.md", "### Fixed\n\nReplaces: A\n\n- B\n")


class Assemble(unittest.TestCase):
    def put(self, files: dict[str, str], page: str = PAGE) -> str:
        with tempfile.TemporaryDirectory() as d:
            return roadmap.assemble(page, roadmap.read_entries(repo(d, files, page)))

    def test_added_at_the_end_of_each_section_by_file_name(self):
        got = self.put({"b.md": entry("Done", "Bee"), "A.md": entry("Done", "Ay"),
                        "c.md": entry("Bugs being looked into", "Sea")})
        tail = f"\n  ([#9]({ISSUES}/9))\n"
        first = f"- ✅ First ([#2]({ISSUES}/2))\n"
        freeze = f"- 🔍 A freeze ([#5]({ISSUES}/5))\n"
        self.assertEqual(got, PAGE.replace(first, f"{first}- ✅ Ay{tail}- ✅ Bee{tail}")
                         .replace(freeze, f"{freeze}- 🔍 Sea{tail}"))

    def test_a_planned_item_moves_to_done(self):
        got = self.put({"a.md": entry("Done", "Mirrors found by themselves, checked", "Mirrors found", 6)})
        first = f"- ✅ First ([#2]({ISSUES}/2))\n"
        old = f"- 📋 Mirrors found by themselves\n  ([#6]({ISSUES}/6))\n\n"
        self.assertEqual(got, PAGE.replace(old, "").replace(
            first, f"{first}- ✅ Mirrors found by themselves, checked\n  ([#6]({ISSUES}/6))\n"))
        # The emptied section takes its next item where the old one was.
        again = self.put({"b.md": entry("Planned: Downloads", "More")}, got)
        self.assertIn(f"### Downloads\n\n- 📋 More\n  ([#9]({ISSUES}/9))\n\n### Look", again)

    def test_same_section_keeps_its_place(self):
        got = self.put({"a.md": entry("Being built", "A panel, half done", "A panel with rows, on two", 3)})
        old = f"- 🔄 **A panel** with `rows`,\n  on two lines ([#3]({ISSUES}/3))\n"
        self.assertEqual(got, PAGE.replace(old, f"- 🔄 A panel, half done\n  ([#3]({ISSUES}/3))\n"))

    def test_first_item_of_a_section_and_crlf(self):
        page = PAGE.replace(f"- ✅ First ([#2]({ISSUES}/2))\n\n", "")
        got = self.put({"a.md": entry("Done", "New")}, page)
        self.assertIn(f"next version.\n\n- ✅ New\n  ([#9]({ISSUES}/9))\n\n## Being", got)
        crlf = self.put({"a.md": entry("Done", "New")}, page.replace("\n", "\r\n"))
        self.assertEqual(crlf, got.replace("\n", "\r\n"))


class Release(unittest.TestCase):
    def refused(self, files: dict[str, str], *says: str, page: str = PAGE) -> None:
        with tempfile.TemporaryDirectory() as d:
            root = repo(d, files, page)
            for cmd in ("check", "assemble"):
                code, _, err = run("--root", d, cmd)
                self.assertEqual(code, 1, cmd)
                for s in says:
                    self.assertIn(s, err)
            self.assertEqual((root / "ROADMAP.md").read_bytes().decode("utf-8"), page)
            self.assertEqual(len(list((root / "roadmap").iterdir())), len(files) + 1)

    def test_item_not_found_changes_nothing(self):
        self.refused({"a.md": entry("Done", "X", "No such item"), "b.md": entry("Done", "Fine")},
                     "roadmap/a.md: `Replaces: No such item` fits no item", "copy the item's first words")
        self.refused({"a.md": entry("Done", "X", "Old thing")}, "outside its released versions")

    def test_item_still_a_file_is_named(self):
        self.refused({"a.md": entry("Being built", "A new tab"), "b.md": entry("Done", "X", "A new tab")},
                     "roadmap/b.md", "its line is still in roadmap/a.md")

    def test_words_that_fit_two_items(self):
        self.refused({"a.md": entry("Done", "X", "A panel")}, "fits 2 items", "lines 19, 21")

    def test_two_files_for_one_item(self):
        line = PAGE[:PAGE.index("- 📋 Benchmarks")].count("\n") + 1
        self.refused({"a.md": entry("Done", "X", "Benchmarks"), "b.md": entry("Being built", "Y", "Benchmarks")},
                     f"ROADMAP.md:{line} is replaced by roadmap/a.md and roadmap/b.md", "keep one file")

    def test_a_missing_heading_is_named(self):
        self.refused({"a.md": entry("Done", "X")}, "need the heading `## Done since X.Y.Z`",
                     page=PAGE.replace("## Done since 0.1.0", "## Version 0.1.1"))

    def test_twice_changes_nothing_more(self):
        files = {"a.md": entry("Done", "Benchmarks, run", "Benchmarks", 7), "b.md": entry("Done", "New"),
                 "same.md": entry("Done", "New")}
        with tempfile.TemporaryDirectory() as d:
            root = repo(d, files)
            self.assertEqual(run("--root", d, "assemble")[0], 0)
            once = (root / "ROADMAP.md").read_bytes()
            self.assertEqual(once.decode("utf-8").count("- ✅ New"), 1)
            self.assertEqual([p.name for p in (root / "roadmap").iterdir()], ["README.md"])
            self.assertEqual(run("--root", d, "assemble")[0], 0)
            self.assertEqual((root / "ROADMAP.md").read_bytes(), once)
            # Cut short after the page was written: the files are still there.
            for name, text in files.items():
                (root / "roadmap" / name).write_bytes(text.encode("utf-8"))
            self.assertEqual(run("--root", d, "assemble")[0], 0)
            self.assertEqual((root / "ROADMAP.md").read_bytes(), once)

    def test_new_writes_a_file_to_fill_in(self):
        with tempfile.TemporaryDirectory() as d:
            root = repo(d, {})
            code, out, _ = run("--root", d, "new", "done", "--name", "x", "--replaces", "Benchmarks")
            self.assertEqual((code, out.split(":")[0]), (0, "roadmap/x.md"))
            self.assertEqual((root / "roadmap" / "x.md").read_text("utf-8"),
                             "### Done\n\nReplaces: Benchmarks\n\n- \n")


class Merges(unittest.TestCase):
    def test_two_branches_with_a_line_each_merge_cleanly(self):
        """What the folder is for; the same two lines written in ROADMAP.md itself collide."""
        def git(*a: str, ok: bool = True) -> int:
            r = subprocess.run(["git", "-C", d, "-c", "user.name=t", "-c", "user.email=t@example.com",
                                "-c", "commit.gpgsign=false", "-c", "core.hooksPath=none", *a],
                               capture_output=True, text=True)
            if ok:
                self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            return r.returncode

        with tempfile.TemporaryDirectory() as d:
            root = repo(d, {})
            git("init", "-q", "-b", "main")
            git("add", "."), git("commit", "-qm", "base")
            for way in ("file", "page"):
                for b in ("one", "two"):
                    git("checkout", "-q", "-b", f"{way}-{b}", "main")
                    if way == "file":
                        (root / "roadmap" / f"{b}.md").write_bytes(entry("Done", b).encode("utf-8"))
                    else:
                        page = roadmap.assemble(PAGE, [roadmap.parse_entry("x.md", entry("Done", b))])
                        (root / "ROADMAP.md").write_bytes(page.encode("utf-8"))
                    git("add", "."), git("commit", "-qm", b)
            git("checkout", "-q", "file-one")
            git("merge", "-q", "--no-edit", "file-two")
            self.assertEqual(run("--root", d, "check")[0], 0)
            git("checkout", "-q", "page-one")
            self.assertEqual(git("merge", "-q", "--no-edit", "page-two", ok=False), 1)


class ThisRepository(unittest.TestCase):
    def test_every_heading_has_its_place_in_the_page(self):
        lines = (ROOT / "ROADMAP.md").read_text("utf-8").split("\n")
        for section in roadmap.PLACES:
            with self.subTest(section):
                self.assertGreater(roadmap.section_end(lines, section), 0)


if __name__ == "__main__":
    unittest.main()
