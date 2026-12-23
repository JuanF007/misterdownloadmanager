"""tools/ci/pr_body.py: a pull request's Verified / Not verified lines, ROADMAP.md and a
changelog entry (a file in changes/) for a change users see, and screenshots for one they see on screen; strict for the repository's own
branches, warnings for a fork (but screenshots and a feature's issue fail, saying they are
required), nothing for a bot; `--body-file`, the check before a pull request exists.
Run: python3 -m unittest discover -s tools/ci/tests -v
"""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools" / "ci"))

import pr_body  # noqa: E402

REPO = "owner/project"
GOOD = "What it does.\n\nVerified: real window, light and dark\nNot verified: macOS\n"
APP = ["crates/engine/src/http.rs"]  # users see it, but not on screen (pr-screenshots)


def event(body: str | None, *, fork: bool = False, login: str = "someone", kind: str = "User") -> dict:
    head = "someone/project" if fork else REPO
    return {"repository": {"full_name": REPO},
            "pull_request": {"body": body, "user": {"login": login, "type": kind},
                             "head": {"repo": {"full_name": head}}}}


def rules(results: list[pr_body.Result]) -> dict[str, str]:
    return {r.rule: r.level for r in results}


class Verified(unittest.TestCase):
    def test_both_lines_pass(self):
        self.assertEqual(pr_body.check(event(GOOD), ["tools/ci/x.py"]), [])

    def test_forms(self):
        for body in ("**Verified:** tests only\n**Not verified:** nothing left",
                     "- Verified: VM\n- Not verified: Windows 7", "verified: x\nnot verified: y"):
            with self.subTest(body=body):
                self.assertEqual(pr_body.check(event(body), []), [])

    def test_missing_or_empty_lines_fail(self):
        for body in (None, "", "Verified: real window", "Not verified: macOS",
                     "Verified:\nNot verified: x", "It was Verified: inline\nNot verified: x"):
            with self.subTest(body=body):
                self.assertEqual(rules(pr_body.check(event(body), [])), {"pr-verified": "error"})


class Roadmap(unittest.TestCase):
    def test_user_facing_change_needs_roadmap_and_warns_for_changelog(self):
        got = rules(pr_body.check(event(GOOD), APP))
        self.assertEqual(got, {"pr-roadmap": "error", "pr-changelog": "warning"})

    def test_both_files_pass(self):
        self.assertEqual(pr_body.check(event(GOOD), APP + ["ROADMAP.md", "CHANGELOG.md"]), [])

    def test_a_roadmap_file_counts_as_the_roadmap(self):
        self.assertEqual(pr_body.check(event(GOOD), APP + ["roadmap/fix-x.md", "changes/fix-x.md"]), [])
        for other in ("roadmap/README.md", "roadmap/sub/x.md", "roadmap/x.txt", "docs/roadmap/x.md"):
            with self.subTest(other=other):
                got = pr_body.check(event(GOOD), APP + [other, "changes/fix-x.md"])
                self.assertEqual(rules(got), {"pr-roadmap": "error"})
                self.assertIn("add a file roadmap/<branch>.md", got[0].message)

    def test_a_changelog_fragment_counts_as_the_changelog(self):
        for entry in ("changes/fix-video-names.md", "changes/Fix_2.x.md"):
            with self.subTest(entry=entry):
                self.assertEqual(pr_body.check(event(GOOD), APP + ["ROADMAP.md", entry]), [])
        # Its README, a file in a folder of it, or another kind of file isn't an entry.
        for other in ("changes/README.md", "changes/sub/x.md", "changes/x.txt", "docs/changes/x.md"):
            with self.subTest(other=other):
                got = rules(pr_body.check(event(GOOD), APP + ["ROADMAP.md", other]))
                self.assertEqual(got, {"pr-changelog": "warning"})

    def test_escape_lines(self):
        body = GOOD + "Roadmap: none (a refactor with nothing to tell)\nChangelog: none (same)\n"
        self.assertEqual(pr_body.check(event(body), APP), [])
        self.assertIn("pr-roadmap", rules(pr_body.check(event(GOOD + "Roadmap: none ()\n"), APP)))

    def test_what_users_see(self):
        self.assertEqual(pr_body.user_facing([
            "crates/app/src/a.rs", "extension/popup/popup.js", "android/app/src/main/x.kt",
            "crates/app/tests/x.rs", "crates/app/src/tests.rs", "crates/engine/src/sparse_tests.rs",
            "crates/labserver/src/main.rs", "crates/app/README.md", "extension/_locales/de/messages.json",
            "crates/app/Cargo.toml", "tools/ci/x.py", "website/index.html", "i18n/de.tsv"]),
            ["crates/app/src/a.rs", "extension/popup/popup.js", "android/app/src/main/x.kt"])


class PrivatePath(unittest.TestCase):
    def test_a_private_path_fails_and_says_where_not_what(self):
        body = GOOD + "Built in C:\\" + "mdm-wt\\task\\target.\n"
        got = pr_body.check(event(body), [])
        self.assertEqual(rules(got), {"pr-private-path": "error"})
        self.assertIn("line 5", got[0].message)
        self.assertNotIn("task", got[0].message)

    def test_fork_is_warned(self):
        body = GOOD + "Log: C:\\Users\\" + "Kimberly\\AppData\\Local\\x.log\n"
        self.assertEqual(rules(pr_body.check(event(body, fork=True), [])),
                         {"pr-private-path": "warning", "pr-body": "notice"})

    def test_examples_pass(self):
        body = GOOD + "Data in %APPDATA%\\misterdownloadmanager, e.g. C:\\Users\\you\\AppData.\n"
        self.assertEqual(pr_body.check(event(body), []), [])


class Who(unittest.TestCase):
    def test_fork_is_warned_with_a_note(self):
        got = rules(pr_body.check(event("", fork=True), APP))
        self.assertEqual(got, {"pr-verified": "warning", "pr-roadmap": "warning",
                               "pr-changelog": "warning", "pr-body": "notice"})

    def test_deleted_fork_counts_as_a_fork(self):
        e = event("")
        e["pull_request"]["head"]["repo"] = None
        self.assertEqual(rules(pr_body.check(e, []))["pr-verified"], "warning")

    def test_bot_is_skipped(self):
        for login, kind in (("dependabot[bot]", "Bot"), ("renovate", "Bot")):
            got = pr_body.check(event("", login=login, kind=kind), APP)
            self.assertEqual([r.level for r in got], ["notice"])


class Refs(unittest.TestCase):
    FOOTER = "\n🤖 Generated with [Claude Code](https://claude.com/claude-code)\n"

    def test_agent_closing_words_fail(self):
        for words in ("Fixes #12", "fixes: #12", "Closes #12", "closed #12", "Resolves #12",
                      "resolved owner/project#12", "Fix #12",
                      "fixes https://github.com/owner/project/issues/12"):
            with self.subTest(words=words):
                body = f"{GOOD}\n{words}\n{self.FOOTER}"
                self.assertEqual(rules(pr_body.check(event(body), [])), {"pr-refs": "error"})

    def test_agent_refs_and_prose_pass(self):
        for words in ("Refs #12", "the bug fixed in #12 came back", "a prefix #12",
                      "fixes the window (#12)", "Fixed: the title bar", "suffixes #12"):
            with self.subTest(words=words):
                body = f"{GOOD}\n{words}\n{self.FOOTER}"
                self.assertEqual(pr_body.check(event(body), []), [])

    def test_a_persons_pull_request_may_close_issues(self):
        self.assertEqual(pr_body.check(event(f"{GOOD}\nFixes #12\n"), []), [])


SHOT_MD = "![the dialog](https://raw.githubusercontent.com/anefzaoui/misterdownloadmanager/pr-shots/7/a.png)"
SHOT_IMG = '<img width="300" alt="x" src="https://github.com/user-attachments/assets/1234-abcd">'
SHOW = ["crates/app/src/dialogs.rs"]


class Screenshots(unittest.TestCase):
    def test_what_people_see_triggers(self):
        for f in ("i18n/en.tsv", "crates/app/src/dialogs.rs", "crates/app/src/options.rs",
                  "crates/app/src/winui.rs", "crates/app/src/app.rs", "crates/app/src/gallerydlg.rs",
                  "crates/app/src/videophone.rs", "crates/app/src/tray/picture.rs",
                  "crates/app/src/store.rs", "crates/app/src/pagefiles.rs",
                  "extension/popup.html", "extension/popup.css", "extension/options.html",
                  "website/index.html", "website/styles.css", "website/vitrine/vitrine.css",
                  "android/app/src/main/res/layout/startup_failed.xml",
                  "android/app/src/main/res/values/strings.xml",
                  "android/app/src/main/java/com/misterdownloadmanager/android/BrowserUi.kt"):
            with self.subTest(file=f):
                self.assertEqual(pr_body.visible([f]), [f])
                self.assertEqual(rules(pr_body.check(event(GOOD), [f, "ROADMAP.md", "changes/x.md"])),
                                 {"pr-screenshots": "error"})

    def test_everything_else_does_not(self):
        for f in ("docs/ARCHITECTURE.md", "README.md", "ROADMAP.md", "changes/x.md",
                  "crates/app/tests/dialogs.rs", "crates/app/src/tests.rs",
                  "crates/engine/src/lib.rs", "crates/app/Cargo.toml",
                  "i18n/de.tsv", "extension/_locales/de/messages.json",
                  "extension/background.js", "extension/test.mjs", "tools/ci/pr_body.py",
                  ".github/workflows/ci.yml", "website/content/faq.md", "website/vendor/fonts/jp.css",
                  "website/build.py", "android/app/src/main/res/xml/file_paths.xml",
                  "android/app/src/test/java/com/misterdownloadmanager/android/AlarmsTest.kt"):
            with self.subTest(file=f):
                self.assertEqual(pr_body.visible([f]), [])

    def test_docs_only_pull_request_is_not_triggered(self):
        files = ["README.md", "docs/ARCHITECTURE.md", "CONTRIBUTING.md", "i18n/de.tsv"]
        self.assertEqual(pr_body.check(event(GOOD), files), [])

    def test_images_pass(self):
        for shot in (SHOT_MD, SHOT_IMG, "![](https://user-images.githubusercontent.com/1/2.png)",
                     "![x]( <https://github.com/user-attachments/assets/1-2>)",
                     "<img src='https://raw.githubusercontent.com/anefzaoui/misterdownloadmanager/"
                     "pr-shots/7/b.png' width=200>"):
            with self.subTest(shot=shot):
                self.assertEqual(pr_body.check(event(f"{GOOD}\n{shot}\n"), SHOW + ["ROADMAP.md", "changes/x.md"]), [])

    def test_other_images_and_plain_links_do_not_count(self):
        for shot in ("![x](https://example.com/a.png)", "![x](https://raw.githubusercontent.com/"
                     "someone/else/pr-shots/1/a.png)", "https://github.com/user-attachments/assets/1-2",
                     "pr-shots/7/a.png", "<a href='https://github.com/user-attachments/x'>x</a>"):
            with self.subTest(shot=shot):
                got = rules(pr_body.check(event(f"{GOOD}\n{shot}\n"), SHOW + ["ROADMAP.md", "changes/x.md"]))
                self.assertEqual(got, {"pr-screenshots": "error"})

    def test_escape_line_needs_a_real_reason(self):
        files = SHOW + ["ROADMAP.md", "changes/x.md"]
        ok = GOOD + "Screenshots: none (CI check only; proof table below)\n"
        self.assertEqual(pr_body.check(event(ok), files), [])
        for line in ("Screenshots: none", "Screenshots: none ()", "Screenshots: none (n/a)",
                     "Screenshots: none (none)", "Screenshots: none (todo)", "Screenshots: none (-)",
                     "Screenshots: none (hidden)", "We have Screenshots: none (a good reason)"):
            with self.subTest(line=line):
                self.assertEqual(rules(pr_body.check(event(GOOD + line + "\n"), files)),
                                 {"pr-screenshots": "error"})

    def test_message_tells_how(self):
        msg = pr_body.check(event(GOOD), SHOW + ["ROADMAP.md", "changes/x.md"])[0].message
        for hint in ("dialogs.rs", "tools/shots/README.md", "pr-shots", "<pr number>/<name>.png",
                     "light", "dark", "(de)", "(ar)", "Screenshots: none (<why>)"):
            self.assertIn(hint, msg)

    def test_fork_fails_too(self):
        got = rules(pr_body.check(event(GOOD, fork=True), SHOW + ["ROADMAP.md", "changes/x.md"]))
        self.assertEqual(got, {"pr-screenshots": "error", "pr-body": "notice"})

    def test_our_own_agents_are_checked_others_bots_not(self):
        for login in ("mdm-fixer[bot]", "mdm-reviewer[bot]"):
            got = pr_body.check(event(GOOD, login=login, kind="Bot"), SHOW + ["ROADMAP.md", "changes/x.md"])
            self.assertEqual(rules(got), {"pr-screenshots": "error"})
        got = pr_body.check(event("", login="mdm-fixer[bot]", kind="Bot"), [])
        self.assertEqual(rules(got), {"pr-verified": "error"})
        got = pr_body.check(event(GOOD, login="dependabot[bot]", kind="Bot"), SHOW)
        self.assertEqual([r.level for r in got], ["notice"])


ADDED_ENTRY = "### Added\n\n- A new thing people can do.\n"
LINKED_ENTRY = ADDED_ENTRY + "  ([#9](https://github.com/anefzaoui/misterdownloadmanager/issues/9))\n"
FIXED_ENTRY = "### Fixed\n\n- A crash.\n"
FRAG = ["changes/new-thing.md", "ROADMAP.md"]


def reader(text: str):
    return lambda path: text if path.startswith("changes/") else ""


class FeatureIssue(unittest.TestCase):
    def run_check(self, text, *, login="someone", body=GOOD, fork=False, files=None):
        kind = "Bot" if login.endswith("[bot]") else "User"
        ev = event(body, login=login, kind=kind, fork=fork)
        return pr_body.check(ev, files or FRAG, reader(text))

    def test_outside_author_added_without_link_fails(self):
        got = self.run_check(ADDED_ENTRY)
        self.assertEqual(rules(got), {"pr-feature-issue": "error"})
        for hint in ("an issue where its design was agreed first", "/issues/<N>", "`#N`"):
            self.assertIn(hint, got[0].message)

    def test_link_in_the_entry_or_the_description_passes(self):
        self.assertEqual(self.run_check(LINKED_ENTRY), [])
        link = "https://github.com/anefzaoui/misterdownloadmanager/issues/9"
        self.assertEqual(self.run_check(ADDED_ENTRY, body=GOOD + f"Design agreed in {link}\n"), [])

    def test_short_reference_does_not_count(self):
        self.assertEqual(rules(self.run_check(ADDED_ENTRY, body=GOOD + "Refs #9\n")),
                         {"pr-feature-issue": "error"})
        other = "https://github.com/someone/else/issues/9"
        self.assertEqual(rules(self.run_check(ADDED_ENTRY, body=GOOD + other + "\n")),
                         {"pr-feature-issue": "error"})

    def test_maintainer_and_bots_pass(self):
        for login in ("anefzaoui", "mdm-fixer[bot]", "mdm-reviewer[bot]", "mdm-triager[bot]",
                      "dependabot[bot]"):
            with self.subTest(login=login):
                self.assertNotIn("pr-feature-issue", rules(self.run_check(ADDED_ENTRY, login=login)))

    def test_other_sections_and_no_entry_pass(self):
        self.assertEqual(self.run_check(FIXED_ENTRY), [])
        self.assertEqual(self.run_check(ADDED_ENTRY, files=["ROADMAP.md"]), [])
        # A removed or unreadable entry reads as empty.
        self.assertEqual(self.run_check(""), [])

    def test_fork_fails_too(self):
        self.assertEqual(rules(self.run_check(ADDED_ENTRY, fork=True)),
                         {"pr-feature-issue": "error", "pr-body": "notice"})

    def test_reads_the_checkout(self):
        with tempfile.TemporaryDirectory() as d:
            Path(d, "changes").mkdir()
            Path(d, "changes", "new-thing.md").write_text(ADDED_ENTRY, encoding="utf-8")
            self.assertEqual(pr_body.read_fragment(d, "changes/new-thing.md"), ADDED_ENTRY)
            self.assertEqual(pr_body.read_fragment(d, "changes/gone.md"), "")


class ForkNotice(unittest.TestCase):
    """A fork's failure says it is required, never that a maintainer finishes the description."""

    def notice(self, results):
        found = [r for r in results if r.rule == "pr-body"]
        self.assertEqual(len(found), 1)
        self.assertEqual(found[0].level, "notice")
        return found[0].message

    def test_required_failure_says_so_plainly(self):
        msg = self.notice(pr_body.check(event(GOOD, fork=True), SHOW + ["ROADMAP.md", "changes/x.md"]))
        for words in ("`pr-screenshots` is required and fails", "is not merged"):
            self.assertIn(words, msg)
        self.assertNotIn("maintainer", msg)

    def test_both_required_rules_are_named(self):
        got = pr_body.check(event(GOOD, fork=True), SHOW + FRAG, reader(ADDED_ENTRY))
        self.assertEqual(rules(got), {"pr-screenshots": "error", "pr-feature-issue": "error",
                                      "pr-body": "notice"})
        self.assertIn("`pr-screenshots` and `pr-feature-issue` are required and fail", self.notice(got))

    def test_warnings_alone_ask_for_a_fix_now(self):
        msg = self.notice(pr_body.check(event("", fork=True), APP))
        self.assertIn("fix them now", msg)
        self.assertNotIn("maintainer", msg)
        self.assertNotIn("closed", msg)

    def test_a_clean_fork_gets_no_notice(self):
        self.assertEqual(pr_body.check(event(GOOD, fork=True), ["tools/ci/x.py"]), [])


def git(cwd, *args):
    import subprocess
    subprocess.run(["git", "-C", str(cwd), "-c", "user.name=t", "-c", "user.email=t@example.invalid",
                    "-c", "commit.gpgsign=false", *args], check=True, capture_output=True)


class BodyFile(unittest.TestCase):
    """`--body-file`: a description checked before the pull request exists."""

    def test_judged_as_a_fork_by_an_outside_author(self):
        e = pr_body.local_event("x", "", False)
        self.assertNotEqual(e["pull_request"]["head"]["repo"]["full_name"], e["repository"]["full_name"])
        got = rules(pr_body.check(e, SHOW + FRAG, reader(ADDED_ENTRY)))
        self.assertEqual(got["pr-screenshots"], "error")
        self.assertEqual(got["pr-feature-issue"], "error")
        e = pr_body.local_event("x", "anefzaoui", True)
        self.assertEqual(rules(pr_body.check(e, FRAG, reader(ADDED_ENTRY)))["pr-verified"], "error")

    def test_files_from_the_branch_and_entries_from_the_checkout(self):
        with tempfile.TemporaryDirectory() as d:
            repo = Path(d, "repo")
            (repo / "crates/app/src").mkdir(parents=True)
            (repo / "changes").mkdir()
            (repo / "README.md").write_text("x\n", encoding="utf-8")
            git(repo, "init", "-q", "-b", "main")
            git(repo, "add", "-A")
            git(repo, "commit", "-q", "-m", "base")
            git(repo, "checkout", "-q", "-b", "topic")
            (repo / "crates/app/src/dialogs.rs").write_text("// a status text\n", encoding="utf-8")
            (repo / "changes/topic.md").write_text(ADDED_ENTRY, encoding="utf-8")
            (repo / "ROADMAP.md").write_text("x\n", encoding="utf-8")
            git(repo, "add", "-A")
            git(repo, "commit", "-q", "-m", "topic")
            # Uncommitted work isn't in the pull request.
            (repo / "crates/app/src/other.rs").write_text("x\n", encoding="utf-8")
            self.assertEqual(sorted(pr_body.branch_files("main", str(repo))),
                             ["ROADMAP.md", "changes/topic.md", "crates/app/src/dialogs.rs"])

            body = Path(d, "body.md")
            body.write_text(GOOD + "No screenshots: the window's only change is the status text.\n",
                            encoding="utf-8")
            args = ["--body-file", str(body), "--base", "main", "--root", str(repo)]
            self.assertEqual(pr_body.main(args), 1)  # pr-screenshots and pr-feature-issue
            link = "https://github.com/anefzaoui/misterdownloadmanager/issues/9"
            body.write_text(f"{GOOD}\n{SHOT_MD}\nDesign agreed in {link}\n", encoding="utf-8")
            self.assertEqual(pr_body.main(args), 0)

    def test_files_from_still_works_with_a_body_file(self):
        with tempfile.TemporaryDirectory() as d:
            body, files = Path(d, "body.md"), Path(d, "files.txt")
            body.write_text(GOOD, encoding="utf-8")
            files.write_text("tools/ci/x.py\n", encoding="utf-8")
            self.assertEqual(pr_body.main(["--body-file", str(body), "--files-from", str(files)]), 0)
            files.write_text("crates/app/src/dialogs.rs\nROADMAP.md\n", encoding="utf-8")
            self.assertEqual(pr_body.main(["--body-file", str(body), "--files-from", str(files)]), 1)

    def test_an_event_still_needs_its_file_list(self):
        with self.assertRaises(SystemExit):
            pr_body.main(["--event", "x.json"])


class Main(unittest.TestCase):
    def test_exit_codes(self):
        with tempfile.TemporaryDirectory() as d:
            ev, files = Path(d, "event.json"), Path(d, "files.txt")
            files.write_text("crates/engine/src/a.rs\nROADMAP.md\n", encoding="utf-8")
            ev.write_text(json.dumps(event(GOOD)), encoding="utf-8")
            self.assertEqual(pr_body.main(["--event", str(ev), "--files-from", str(files)]), 0)
            ev.write_text(json.dumps(event("no lines")), encoding="utf-8")
            self.assertEqual(pr_body.main(["--event", str(ev), "--files-from", str(files)]), 1)
            ev.write_text(json.dumps(event("no lines", fork=True)), encoding="utf-8")
            self.assertEqual(pr_body.main(["--event", str(ev), "--files-from", str(files)]), 0)


if __name__ == "__main__":
    unittest.main()
