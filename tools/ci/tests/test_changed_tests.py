"""tools/ci/changed_tests.py: which tests a change adds or edits (not its helpers), the test
program each lives in, its name in that program, and the runs: every run made, every failure
named with its run number, nothing retried, a hang a failure, the time cap said.
Run: python3 -m unittest discover -s tools/ci/tests -v
"""

from __future__ import annotations

import contextlib
import io
import os
import re
import signal
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools" / "ci"))

import changed_tests as C  # noqa: E402

UNIT = '''\
use std::time::Duration;

fn helper() -> u32 {
    2
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Doc comment with a #[test] in it.
    #[test]
    fn adds() {
        let s = "}"; // a brace in a string
        assert_eq!(helper(), 2);
    }

    #[cfg(windows)]
    #[tokio::test(flavor = "multi_thread")]
    async fn on_windows() {
        assert!(true);
    }

    #[test]
    #[ignore = "needs a network"]
    fn online() {}

    fn not_a_test() {}

    mod deeper {
        #[test]
        fn nested() {}
    }
}
'''


def names(tests: list[C.Test]) -> list[tuple[str, int, int]]:
    return [(t.full, t.first, t.last) for t in tests]


class FindTests(unittest.TestCase):
    def test_functions_ranges_and_modules(self):
        got = C.find_tests("crates/engine/src/net/dns.rs", UNIT)
        self.assertEqual(names(got), [
            ("net::dns::tests::adds", 12, 16),
            ("net::dns::tests::on_windows", 18, 22),
            ("net::dns::tests::online", 24, 26),
            ("net::dns::tests::deeper::nested", 31, 32)])
        self.assertEqual([t.ignored for t in got], [False, False, True, False])

    def test_module_of_a_file(self):
        for path, module in (("crates/a/src/lib.rs", ""), ("crates/a/src/main.rs", ""),
                             ("crates/a/src/x/mod.rs", "x"), ("crates/a/src/x/y.rs", "x::y"),
                             ("crates/a/src/bin/tool.rs", ""), ("crates/a/tests/it.rs", "")):
            with self.subTest(path=path):
                self.assertEqual(C.file_module(path), module)


class Changed(unittest.TestCase):
    def read(self, path: str) -> str | None:
        return {"crates/engine/src/dns.rs": UNIT, "crates/engine/tests/it.rs": "#[test]\nfn a() {}\n"}.get(path)

    def test_only_tests_whose_own_lines_changed(self):
        got = C.changed_tests({"crates/engine/src/dns.rs": {14, 31}}, self.read)
        self.assertEqual([t.name for t in got], ["adds", "nested"])

    def test_a_helper_change_alone_runs_nothing(self):
        for lines in ({3, 4}, {1}, {28}, {9}):  # helper, use, a non-test fn, a `use` in tests
            with self.subTest(lines=lines):
                self.assertEqual(C.changed_tests({"crates/engine/src/dns.rs": lines}, self.read), [])

    def test_an_attribute_change_counts(self):
        got = C.changed_tests({"crates/engine/src/dns.rs": {18}}, self.read)
        self.assertEqual([t.name for t in got], ["on_windows"])

    def test_deleted_and_outside_files_skipped(self):
        self.assertEqual(C.changed_tests({"crates/engine/src/gone.rs": {1},
                                          "tools/x/a.rs": {1}}, self.read), [])

    def test_diff_lines_including_deletions(self):
        diff = ("diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -1,0 +2,3 @@\n+a\n+b\n+c\n"
                "@@ -9,2 +12,0 @@\n-x\n-y\n")
        self.assertEqual(C.changed_lines(diff), {"x.rs": {2, 3, 4, 12, 13}})


class Programs(unittest.TestCase):
    FILES = {"crates/engine/Cargo.toml": '[package]\nname = "mdm-engine"\nversion = "1"\n[dependencies]\nname = "x"\n',
             "crates/engine/src/lib.rs": "", "crates/cli/Cargo.toml": '[package]\nname = "mdm-cli"\n',
             "crates/engine/tests/suite/main.rs": ""}

    def program(self, path: str) -> C.Program | None:
        return C.program_of(path, self.FILES.get, lambda p: p in self.FILES)

    def test_targets(self):
        for path, args in (("crates/engine/src/dns.rs", ("--lib",)),
                           ("crates/engine/tests/it.rs", ("--test", "it")),
                           ("crates/engine/tests/suite/cases.rs", ("--test", "suite")),
                           ("crates/engine/tests/common/mod.rs", ("--tests",)),
                           ("crates/engine/src/bin/probe.rs", ("--bin", "probe")),
                           ("crates/cli/src/main.rs", ("--bins",)),
                           ("crates/cli/src/args.rs", ("--bins",))):
            with self.subTest(path=path):
                p = self.program(path)
                self.assertEqual((p.package, p.args), ("mdm-cli" if "cli" in path else "mdm-engine", args))


class Resolve(unittest.TestCase):
    def test_exact_near_and_missing(self):
        tests = [C.Test("crates/a/src/x.rs", "adds", "x::tests", 1, 2),
                 C.Test("crates/a/src/y.rs", "moved", "y::tests", 3, 4),
                 C.Test("crates/a/src/z.rs", "on_windows", "z::tests", 5, 6),
                 C.Test("crates/a/src/z.rs", "online", "z::tests", 7, 8, ignored=True),
                 # Declared under another module (#[path]): found by its own module's name.
                 C.Test("crates/a/src/w.rs", "shifted", "w::tests", 9, 10)]
        listed = {"x::tests::adds", "other::tests::moved", "y::tests::moved", "x::tests::other",
                  "outer::w::tests::shifted", "elsewhere::shifted_too"}
        picked, notes = C.resolve(tests, listed)
        self.assertEqual(picked, ["outer::w::tests::shifted", "x::tests::adds", "y::tests::moved"])
        self.assertEqual(len(notes), 2)
        self.assertIn("isn't built on this system", notes[0])
        self.assertIn("ignore", notes[1])


class Repeat(unittest.TestCase):
    PROGRAM = C.Program("mdm-a", ("--lib",))

    def run_with(self, results: list[tuple[int, str]], runs: int = 4, cap: float = 1e9,
                 step: float = 1.0) -> tuple[C.Outcome, list[list[str]]]:
        calls: list[list[str]] = []
        now = [0.0]

        def clock() -> float:
            now[0] += step
            return now[0]

        def runner(cmd: list[str], cwd: Path, timeout: float) -> tuple[int, str]:
            calls.append(cmd)
            return results[len(calls) - 1]

        out = C.repeat({self.PROGRAM: ["x::tests::adds"]}, runs, cap, 60, runner, ROOT, clock,
                       say=lambda s: None)
        return out, calls

    def test_every_run_made_and_each_failure_named_with_its_run(self):
        ok = (0, "test x::tests::adds ... ok\n")
        bad = (101, "test x::tests::adds ... FAILED\n\nfailures:\n")
        out, calls = self.run_with([ok, bad, ok, bad])
        self.assertEqual(len(calls), 4)  # no stop at the first failure, no retry after it
        self.assertEqual(out.failures, [(2, "mdm-a --lib", "x::tests::adds"),
                                        (4, "mdm-a --lib", "x::tests::adds")])
        self.assertEqual(calls[0], ["cargo", "test", "-p", "mdm-a", "--lib", "--",
                                    "--exact", "x::tests::adds"])

    def test_failure_names_from_either_part_of_the_output(self):
        out = ("test a::x ... FAILED\ntest a::y ... ok\n\nfailures:\n\n---- a::z stdout ----\n"
               "thread 'a::z' panicked\n\nfailures:\n    a::x\n    a::z\n")
        self.assertEqual(C.failed_names(out), ["a::x", "a::z"])

    def test_a_hang_is_a_failure(self):
        out, _ = self.run_with([(0, ""), (C.TIMED_OUT, ""), (0, ""), (0, "")])
        self.assertEqual(out.failures, [(2, "mdm-a --lib", "timed out after 60 s")])

    def test_a_build_failure_is_named(self):
        out, _ = self.run_with([(101, "error[E0425]: cannot find value")] * 4)
        self.assertEqual(out.failures[0][2], "(the program failed before naming a test)")

    def test_a_real_hang_is_ended(self):
        # sleep-ok: the program under test hangs on purpose; the timeout is what is checked
        hang = [sys.executable, "-c", "import time; time.sleep(30)"]
        started = time.monotonic()
        code, _ = C.run_cmd(hang, ROOT, 1.0)
        self.assertEqual(code, C.TIMED_OUT)
        self.assertLess(time.monotonic() - started, 20)

    @unittest.skipUnless(os.name == "posix", "taskkill /T ends the whole tree on Windows")
    def test_a_hang_whose_program_left_the_group_is_ended(self):
        # A run that started a program in a session of its own (out of reach of the process
        # group's kill) that keeps the output open: the run still ends, and the program is named.
        # sleep-ok: the program left behind hangs on purpose; the timeout is what is checked
        hang = "import time; time.sleep(60)"
        code = ("import subprocess, sys\n"
                f"c = subprocess.Popen([sys.executable, '-c', {hang!r}], start_new_session=True)\n"
                "print('left', c.pid, flush=True)\n"
                f"{hang}\n")
        started = time.monotonic()
        result, out = C.run_cmd([sys.executable, "-c", code], ROOT, 1.0)
        took = time.monotonic() - started
        left = re.search(r"left (\d+)", out)
        if left:
            with contextlib.suppress(ProcessLookupError):  # it ended on its own
                os.kill(int(left.group(1)), signal.SIGKILL)
        self.assertEqual(result, C.TIMED_OUT)
        self.assertLess(took, 1.0 + C.KILLED_GRACE + 10)
        self.assertIn("outside its process group", out)

    def test_a_build_past_its_time_is_named(self):
        def runner(cmd: list[str], cwd: Path, timeout: float) -> tuple[int, str]:
            self.assertEqual(timeout, 600.0)
            return C.TIMED_OUT, "    Updating git repository `https://example.com/x`\n"
        with self.assertRaises(RuntimeError) as e:
            C.listed(self.PROGRAM, runner, ROOT, 600.0)
        self.assertIn("wasn't built and listed in the 10 minutes left", str(e.exception))
        self.assertIn("Updating git repository", str(e.exception))

    def test_cap_stops_new_runs_and_says_so(self):
        out, calls = self.run_with([(0, "")] * 4, runs=4, cap=5, step=2.0)
        self.assertTrue(out.capped)
        self.assertEqual(out.runs_made, len(calls))
        self.assertLess(len(calls), 4)
        self.assertEqual(out.failures, [])


class Examples(unittest.TestCase):
    """main() on a small workspace, cargo replaced: what is run, in which order."""

    TEST = "#[test]\nfn adds() {\n}\n"
    MANIFEST = '[package]\nname = "mdm-a"\n'
    INTEGRATION = {"crates/a/Cargo.toml": MANIFEST, "crates/a/tests/e2e.rs": TEST}
    EXAMPLE = {"crates/a/examples/crashy.rs": "fn main() {}\n"}

    def commands(self, files: dict[str, str], examples_code: int = 0) -> tuple[int, list[str]]:
        calls: list[str] = []

        def runner(cmd: list[str], cwd: Path, timeout: float) -> tuple[int, str]:
            calls.append(" ".join(cmd))
            if "--examples" in cmd:
                return examples_code, "error: no such module\n" if examples_code else ""
            return 0, "adds: test\nx::adds: test\n" if "--list" in cmd else ""

        with tempfile.TemporaryDirectory() as d:
            for path, text in files.items():
                at = Path(d, path)
                at.parent.mkdir(parents=True, exist_ok=True)
                at.write_text(text, encoding="utf-8")
            with (mock.patch.object(C, "diff_of", lambda base, root: {p: {2} for p in files}),
                  mock.patch.object(C, "run_cmd", runner),
                  contextlib.redirect_stdout(io.StringIO())):
                code = C.main(["--base", "x", "--runs", "2", "--root", d])
        return code, calls

    def test_built_once_before_an_integration_test_that_may_start_one(self):
        code, calls = self.commands(self.INTEGRATION | self.EXAMPLE)
        self.assertEqual(code, 0)
        self.assertEqual(calls[0], "cargo build -p mdm-a --examples")
        self.assertEqual(["--examples" in c for c in calls], [True, False, False, False])

    def test_not_built_without_examples_or_for_unit_tests(self):
        unit = {"crates/a/Cargo.toml": self.MANIFEST, "crates/a/src/lib.rs": "",
                "crates/a/src/x.rs": self.TEST}
        for files in (self.INTEGRATION, unit | self.EXAMPLE):
            code, calls = self.commands(files)
            self.assertEqual(code, 0)
            self.assertEqual(["--examples" in c for c in calls], [False, False, False], files)

    def test_an_example_that_does_not_build_is_named(self):
        with self.assertRaises(RuntimeError) as e:
            self.commands(self.INTEGRATION | self.EXAMPLE, examples_code=101)
        self.assertIn("mdm-a's examples don't build", str(e.exception))
        self.assertIn("no such module", str(e.exception))


if __name__ == "__main__":
    unittest.main()
