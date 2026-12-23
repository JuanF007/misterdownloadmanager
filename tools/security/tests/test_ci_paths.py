"""A change to the website alone never runs the app's CI (Windows, Linux and macOS builds).

ci.yml skips a push whose files all match its paths-ignore list (website/**, tools/website/** ...),
and builds nothing for such a pull request (TEXT_ONLY in tools/ci/affected.py, the same list, which
tools/ci/tests checks). A helper the site's build imports from outside tools/website/ (as
tools/contributors.py) must be in that list too, and in the Website workflow's paths so a change
to it rebuilds the site: #2267, a website-only change, ran the desktop builds because
tools/contributors.py wasn't listed. This test reads the build's own imports, so a new helper
can't be forgotten.
"""

from __future__ import annotations

import fnmatch
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def listed(workflow: str, event: str, key: str) -> list[str]:
    """The quoted entries of `key:` under `event:` in a workflow's `on:` block."""
    lines = (ROOT / ".github" / "workflows" / workflow).read_text(encoding="utf-8").splitlines()
    out: list[str] = []
    in_event = in_key = False
    for line in lines:
        if re.match(rf"^  {re.escape(event)}:\s*$", line):
            in_event, in_key = True, False
            continue
        if in_event and re.match(r"^  \S", line):
            break
        if in_event and re.match(rf"^    {re.escape(key)}:\s*$", line):
            in_key = True
            continue
        if in_key:
            m = re.match(r'^      - "([^"]+)"', line)
            if m:
                out.append(m.group(1))
            elif line.strip():
                in_key = False
    return out


def site_helpers() -> list[str]:
    """tools/*.py files the site's build scripts import from outside tools/website/."""
    site = ROOT / "tools" / "website"
    names: set[str] = set()
    for py in site.glob("*.py"):
        for line in py.read_text(encoding="utf-8").splitlines():
            m = re.match(r"^(?:import|from)\s+(\w+)", line)
            if m:
                names.add(m.group(1))
    return sorted(f"tools/{n}.py" for n in names
                  if not (site / f"{n}.py").exists() and (ROOT / "tools" / f"{n}.py").exists())


def covered(path: str, globs: list[str]) -> bool:
    return any(fnmatch.fnmatch(path, g) for g in globs)


class SiteOnlyChangesSkipTheAppsCI(unittest.TestCase):
    def test_the_lists_are_read(self):
        self.assertIn("website/**", listed("ci.yml", "push", "paths-ignore"))
        self.assertIn("website/**", listed("pages.yml", "push", "paths"))

    def test_every_site_helper_is_skipped_by_ci_and_rebuilds_the_site(self):
        helpers = site_helpers()
        ignored = listed("ci.yml", "push", "paths-ignore")
        for path in helpers:
            self.assertTrue(covered(path, ignored),
                            f"{path} (imported by tools/website/) isn't in ci.yml's push paths-ignore: "
                            "a website-only change touching it would run the desktop builds")
        rebuild = listed("pages.yml", "push", "paths")
        for path in helpers:
            self.assertTrue(covered(path, rebuild),
                            f"{path} (imported by tools/website/) isn't in pages.yml's paths: a change to it "
                            "wouldn't rebuild the site")


if __name__ == "__main__":
    unittest.main()
