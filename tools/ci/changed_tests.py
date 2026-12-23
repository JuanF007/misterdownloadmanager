#!/usr/bin/env python3
"""The Rust tests a pull request adds or changes, run many times in a row: a test that passes by
luck on a fast machine fails here before it is merged, not weeks later on a slow runner.

    python3 tools/ci/changed_tests.py --base <commit> [--find] [--runs 10] [--cap-minutes 25]
                                      [--run-timeout-minutes 5] [--build-timeout-minutes 20]
                                      [--github-output]

A test counts when the change adds or edits a line of its own function (its attributes, its
signature, its body): a `#[test]` or `#[tokio::test]` function, in a crate's src/ (unit tests) or
tests/ (integration tests). A change to a helper alone runs nothing here (the normal test job
runs every test once). Each test is found by its name in its test program's `--list`, so a test
built only on another system (`#[cfg(windows)]`) is skipped with a note, and an `#[ignore]`d one
too.

Each run is one `cargo test` per test program with the changed tests named exactly, the way CI
runs them (in parallel, in the package's folder). An integration test may start a program of its
crate's examples/ (crates/crash/tests/e2e.rs), which `cargo test -p` builds and a run of one named
test program doesn't: those are built first. Every run is made, and every failure is named
with its run number: one failure fails the job. Nothing is ever retried. A run that takes longer
than --run-timeout-minutes is a failure (a hang); runs stop starting once --cap-minutes have gone,
said so in a warning (the runs made all passed: a test that slow is its own problem). Building
and listing the test programs past --build-timeout-minutes (all of them together) fails too, with
the end of the output: the builds, the cap and one run (20 + 25 + 5 minutes) end before CI's
60-minute limit for the job, which would cancel it without a word.

--find only lists the tests (and writes `count=<n>` to $GITHUB_OUTPUT with --github-output):
CI's first step, before anything is built, so a pull request without changed tests costs a
checkout. Standard library only. Tests: tools/ci/tests/test_changed_tests.py.
"""

from __future__ import annotations

import argparse
import os
import posixpath
import re
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lint_rules import rust_blank, skip_brackets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]

TEST_FN_ATTR = re.compile(r"#\[\s*(?:\w+\s*::\s*)*test(?:\s*\([^\]]*\))?\s*\]")
ATTR = re.compile(r"\s*#\[")
FN = re.compile(r"\s*(?:pub(?:\s*\([^)]*\))?\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?"
                r"(?:extern\s+\"[^\"]*\"\s+)?fn\s+(\w+)")
MOD_OPEN = re.compile(r"(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+(\w+)\s*\{")
IGNORE = re.compile(r"#\[\s*ignore\b")


@dataclass(frozen=True)
class Test:
    path: str  # the file, relative to the repository
    name: str  # the function's name
    module: str  # its module path inside the test program ("" at the top), from the file alone
    first: int  # its first line (1-based, its first attribute)
    last: int  # its closing brace's line
    ignored: bool = False

    @property
    def full(self) -> str:
        return f"{self.module}::{self.name}" if self.module else self.name


def line_of(code: str, i: int) -> int:
    return code.count("\n", 0, i) + 1


def matching_brace(code: str, i: int) -> int:
    depth = 0
    for j in range(i, len(code)):
        if code[j] == "{":
            depth += 1
        elif code[j] == "}":
            depth -= 1
            if depth == 0:
                return j
    return len(code) - 1


def file_module(path: str) -> str:
    """The module path of a crate's file inside its test program (src/a/b.rs: a::b; lib.rs,
    main.rs, a test file: the top)."""
    m = re.match(r"crates/[^/]+/src/(.+)\.rs$", path)
    if not m or m.group(1) in ("lib", "main") or m.group(1).startswith("bin/"):
        return ""
    parts = m.group(1).split("/")
    if parts[-1] == "mod":
        parts.pop()
    return "::".join(parts)


def find_tests(path: str, text: str) -> list[Test]:
    """Every `#[test]`/`#[tokio::test]` function of a Rust file, with its line range."""
    code = rust_blank(text)
    # The inline modules (`mod tests { … }`) and their spans, for each test's module path.
    mods = []
    for m in MOD_OPEN.finditer(code):
        brace = m.end() - 1
        mods.append((brace, matching_brace(code, brace), m.group(1)))
    lines = code.split("\n")
    out = []
    for m in TEST_FN_ATTR.finditer(code):
        # The test's whole attribute block: the attribute lines right above it, and those after.
        first = line_of(code, m.start())
        while first > 1 and lines[first - 2].strip().startswith("#["):
            first -= 1
        i = m.end()
        while (a := ATTR.match(code, i)):
            i = skip_brackets(code, a.end() - 2)
        f = FN.match(code, i)
        if not f:
            continue
        brace = code.find("{", f.end())
        semi = code.find(";", f.end())
        if brace < 0 or (0 <= semi < brace):
            continue
        end = matching_brace(code, brace)
        attrs = "\n".join(lines[first - 1:line_of(code, f.start())])
        inside = [name for (a, b, name) in mods if a < m.start() < b]
        module = "::".join([p for p in [file_module(path)] if p] + inside)
        out.append(Test(path, f.group(1), module, first, line_of(code, end),
                        bool(IGNORE.search(attrs))))
    return out


# ---- the diff ---------------------------------------------------------------------------------

HUNK = re.compile(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@")


def changed_lines(diff: str) -> dict[str, set[int]]:
    """Per file, the new side's lines a diff adds or edits; a pure deletion marks the lines on
    both sides of where it was (a test that only lost lines changed too)."""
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
                lines = range(start, start + count) if count else (start, start + 1)
                out.setdefault(cur, set()).update(lines)
    return out


def git(*args: str, cwd: Path = ROOT) -> str:
    return subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True,
                          encoding="utf-8", errors="replace", check=True).stdout


def diff_of(base: str, root: Path = ROOT) -> dict[str, set[int]]:
    """The .rs lines changed since `base` (its merge base with HEAD), uncommitted edits to
    tracked files included (CI's checkout has none; before a push, they count)."""
    try:
        mb = git("merge-base", base, "HEAD", cwd=root).strip()
    except subprocess.CalledProcessError:
        mb = base  # a shallow clone: the base itself (the merge commit's first parent)
    return changed_lines(git("diff", "--no-color", "--no-renames", "--no-ext-diff", "-U0", mb,
                             "--", "*.rs", cwd=root))


def changed_tests(changed: dict[str, set[int]], read: Callable[[str], str | None]) -> list[Test]:
    out = []
    for path, lines in sorted(changed.items()):
        if not re.match(r"crates/[^/]+/(?:src|tests)/.+\.rs$", path):
            continue
        text = read(path)
        if text is None:
            continue  # deleted
        out += [t for t in find_tests(path, text) if any(t.first <= n <= t.last for n in lines)]
    return out


# ---- the test programs --------------------------------------------------------------------------


@dataclass(frozen=True)
class Program:
    package: str
    args: tuple[str, ...]  # cargo's target selection: ("--lib",), ("--test", "x"), ("--bins",)

    def label(self) -> str:
        return f"{self.package} {' '.join(self.args)}"


def package_name(crate_dir: str, read: Callable[[str], str | None]) -> str | None:
    text = read(f"{crate_dir}/Cargo.toml") or ""
    m = re.search(r'(?ms)^\[package\][^\[]*?^name\s*=\s*"([^"]+)"', text)
    return m.group(1) if m else None


def program_of(path: str, read: Callable[[str], str | None],
               exists: Callable[[str], bool]) -> Program | None:
    m = re.match(r"(crates/[^/]+)/(src|tests)/(.+)$", path)
    if not m:
        return None
    crate, kind, rest = m.groups()
    package = package_name(crate, read)
    if package is None:
        return None
    if kind == "tests":
        first = rest.split("/")[0]
        if "/" not in rest:
            return Program(package, ("--test", first[:-3]))
        if exists(f"{crate}/tests/{first}/main.rs"):
            return Program(package, ("--test", first))
        return Program(package, ("--tests",))  # a module shared by several test programs
    if rest.startswith("bin/"):
        name = rest[4:].split("/")[0]
        return Program(package, ("--bin", name[:-3] if name.endswith(".rs") else name))
    if rest == "main.rs" or not exists(f"{crate}/src/lib.rs"):
        return Program(package, ("--bins",))
    return Program(package, ("--lib",))


# ---- running ----------------------------------------------------------------------------------

FAILED = re.compile(r"^test (\S+) \.\.\. FAILED|^---- (\S+) stdout ----", re.M)


def failed_names(out: str) -> list[str]:
    return sorted({a or b for a, b in FAILED.findall(out)})


@dataclass
class Outcome:
    runs_made: int = 0
    failures: list[tuple[int, str, str]] = field(default_factory=list)  # run, program, test or why
    capped: bool = False


Runner = Callable[[list[str], Path, float], tuple[int, str]]


TIMED_OUT = -9
# Seconds the output of a run ended for its time is still read.
KILLED_GRACE = 10.0


def run_cmd(cmd: list[str], cwd: Path, timeout: float) -> tuple[int, str]:
    """Exit code and output (stdout and stderr together); TIMED_OUT when it ran past `timeout`,
    and then the whole process group (cargo and the test program it started) is ended. A program
    it started outside the group (a session of its own) can keep the output open after that:
    the output is read for KILLED_GRACE seconds more at most, never waited on for ever."""
    posix = os.name == "posix"
    p = subprocess.Popen(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                         text=True, encoding="utf-8", errors="replace", start_new_session=posix)
    try:
        out, _ = p.communicate(timeout=timeout)
        return p.returncode, out
    except subprocess.TimeoutExpired:
        if posix:
            import signal
            os.killpg(p.pid, signal.SIGKILL)
        else:
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(p.pid)], capture_output=True)
        try:
            out, _ = p.communicate(timeout=KILLED_GRACE)
        except subprocess.TimeoutExpired as still:
            out = still.output or ""
            if isinstance(out, bytes):
                out = out.decode("utf-8", "replace")
            out += ("\n(a program it started outside its process group still held the output "
                    "open; not waited for)\n")
            p.stdout.close()
            p.wait()
        return TIMED_OUT, out


def cargo_test(program: Program, *after: str) -> list[str]:
    """Without cargo's -q, which makes the tests' own output terse (no `test x ... FAILED`)."""
    return ["cargo", "test", "-p", program.package, *program.args, "--", *after]


def build_examples(program: Program, run: Runner, root: Path, timeout: float) -> None:
    """The examples of `program`'s crate, as a plain `cargo test -p` builds them beside its tests."""
    code, out = run(["cargo", "build", "-p", program.package, "--examples"], root, timeout)
    if code == TIMED_OUT:
        raise RuntimeError(f"{program.package}'s examples weren't built in the "
                           f"{timeout / 60:.0f} minutes left:\n{out[-4000:]}")
    if code != 0:
        raise RuntimeError(f"{program.package}'s examples don't build:\n{out[-4000:]}")


def listed(program: Program, run: Runner, root: Path, timeout: float) -> set[str]:
    """The test names of `program`, built first; a build or listing past `timeout` is a failure
    (said with the end of its output), well before the job's own time limit ends it silently."""
    code, out = run(cargo_test(program, "--list", "--format", "terse"), root, timeout)
    if code == TIMED_OUT:
        raise RuntimeError(f"{program.label()} wasn't built and listed in the "
                           f"{timeout / 60:.0f} minutes left:\n{out[-4000:]}")
    if code != 0:
        raise RuntimeError(f"{program.label()} doesn't build or list its tests:\n{out[-4000:]}")
    return {ln[:-len(": test")] for ln in out.splitlines() if ln.endswith(": test")}


def resolve(tests: list[Test], names: set[str]) -> tuple[list[str], list[str]]:
    """The listed names of `tests`, and notes for those not found."""
    picked, notes = [], []
    for t in tests:
        if t.ignored:
            notes.append(f"{t.path}: {t.name} is #[ignore]d: not run")
            continue
        if t.full in names:
            picked.append(t.full)
            continue
        # A module path the file alone can't tell (#[path], a module declared elsewhere).
        near = sorted(n for n in names if n == t.name or n.endswith("::" + t.name))
        if t.module:
            near = [n for n in near if t.module.split("::")[-1] in n.split("::")] or near
        if near:
            picked += near
        else:
            notes.append(f"{t.path}: {t.name} isn't built on this system (a cfg) or not found: "
                         "not run")
    return sorted(set(picked)), notes


def repeat(groups: dict[Program, list[str]], runs: int, cap: float, run_timeout: float,
           run: Runner, root: Path, clock: Callable[[], float] = time.monotonic,
           say: Callable[[str], None] = print) -> Outcome:
    outcome = Outcome()
    deadline = clock() + cap
    for n in range(1, runs + 1):
        if n > 1 and clock() >= deadline:
            outcome.capped = True
            break
        for program, names in groups.items():
            started = clock()
            code, out = run(cargo_test(program, "--exact", *names), root, run_timeout)
            took = clock() - started
            if code == TIMED_OUT:
                outcome.failures.append((n, program.label(), f"timed out after {run_timeout:.0f} s"))
                say(f"run {n}: {program.label()}: TIMED OUT after {run_timeout:.0f} s")
            elif code != 0:
                failed = failed_names(out) or ["(the program failed before naming a test)"]
                for name in failed:
                    outcome.failures.append((n, program.label(), name))
                say(f"run {n}: {program.label()}: FAILED {', '.join(failed)} ({took:.1f} s)")
                say("\n".join("    " + ln for ln in out.strip().splitlines()[-40:]))
            else:
                say(f"run {n}: {program.label()}: {len(names)} passed ({took:.1f} s)")
        outcome.runs_made = n
    return outcome


# ---- main -------------------------------------------------------------------------------------


def annotate(level: str, title: str, msg: str) -> None:
    if os.environ.get("GITHUB_ACTIONS") == "true":
        print(f"::{level} title={title}::{msg}")


def summary_table(groups: dict[Program, list[str]], outcome: Outcome, runs: int) -> str:
    rows = ["| Test | Program | Runs | Failed in run |", "|---|---|---|---|"]
    for program, names in groups.items():
        for name in names:
            bad = [str(r) for r, p, t in outcome.failures if p == program.label() and t == name]
            whole = [str(r) for r, p, t in outcome.failures if p == program.label() and t.startswith(("timed out", "("))]
            rows.append(f"| `{name}` | {program.label()} | {outcome.runs_made} of {runs} | "
                        f"{', '.join(bad + whole) or 'none'} |")
    return "\n".join(rows)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--base", required=True, help="the commit the change is compared with")
    ap.add_argument("--find", action="store_true", help="only list the changed tests")
    ap.add_argument("--runs", type=int, default=10)
    ap.add_argument("--cap-minutes", type=float, default=25)
    ap.add_argument("--run-timeout-minutes", type=float, default=5)
    ap.add_argument("--build-timeout-minutes", type=float, default=20,
                    help="the test programs' builds and listings, all of them together")
    ap.add_argument("--github-output", action="store_true")
    ap.add_argument("--root", default=str(ROOT), help=argparse.SUPPRESS)
    args = ap.parse_args(argv)
    root = Path(args.root)
    # Each line as it is printed, also into a pipe (CI's log): a step that runs long shows how
    # far it got, rather than nothing until the end.
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(line_buffering=True)

    def read(p: str) -> str | None:
        try:
            return (root / p).read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            return None

    tests = changed_tests(diff_of(args.base, root), read)
    by_program: dict[Program, list[Test]] = {}
    for t in tests:
        p = program_of(t.path, read, lambda q: (root / q).exists())
        if p:
            by_program.setdefault(p, []).append(t)
    print(f"{len(tests)} test(s) this change adds or edits:")
    for p, ts in by_program.items():
        for t in ts:
            print(f"  {p.label()}: {t.full} ({t.path}:{t.first}){' [ignored]' if t.ignored else ''}")
    if args.github_output and os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as f:
            f.write(f"count={len(tests)}\n")
    if args.find or not tests:
        return 0

    groups: dict[Program, list[str]] = {}
    builds_end = time.monotonic() + args.build_timeout_minutes * 60
    for p, ts in by_program.items():
        print(f"building and listing {p.label()}")
        crate = "/".join(ts[0].path.split("/")[:2])
        if p.args[0] in ("--test", "--tests") and (root / crate / "examples").is_dir():
            build_examples(p, run_cmd, root, max(builds_end - time.monotonic(), 1.0))
        left = max(builds_end - time.monotonic(), 1.0)
        names, notes = resolve(ts, listed(p, run_cmd, root, left))
        for note in notes:
            print(f"note: {note}")
            annotate("notice", "changed tests", note)
        if names:
            groups[p] = names
    if not groups:
        print("nothing to run on this system")
        return 0
    total = sum(len(v) for v in groups.values())
    print(f"running {total} test(s) {args.runs} times (cap {args.cap_minutes:g} min, "
          f"{args.run_timeout_minutes:g} min a run); nothing is retried")
    outcome = repeat(groups, args.runs, args.cap_minutes * 60, args.run_timeout_minutes * 60,
                     run_cmd, root)
    table = summary_table(groups, outcome, args.runs)
    print(table)
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write("### Changed tests, run again and again\n\n" + table + "\n")
    for n, program, what in outcome.failures:
        if what.startswith("timed out"):
            what = f"{program}'s run {what} (a hang)"
        else:
            what = f"{what} ({program}) failed"
        msg = (f"{what} in run {n} of {outcome.runs_made}. Why: a test that fails or hangs now "
               "and then passes by luck. Fix: wait for the thing itself, not a time, with a "
               "margin that holds on a slow runner; never rerun it until it passes "
               "(tools/ci/changed_tests.py)")
        print(f"error: {msg}")
        annotate("error", "flaky test", msg)
    if outcome.capped:
        msg = (f"stopped after {outcome.runs_made} of {args.runs} runs: the {args.cap_minutes:g} "
               "minute cap was reached (the runs made passed); tests this slow make every CI run "
               "slow, so consider making them quicker")
        print(f"warning: {msg}")
        annotate("warning", "changed tests", msg)
    return 1 if outcome.failures else 0


if __name__ == "__main__":
    sys.exit(main())
