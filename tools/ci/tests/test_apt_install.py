"""tools/ci/apt-install.sh: a slow or dead Ubuntu mirror is left for the next one in a set time.

The script runs with a made-up `sudo` and `apt-get` (no network, nothing installed): apt-get reads
the first mirror of the list, and hangs, fails or succeeds as the test says for that mirror. Linux
only, as the script. Run: python3 -m unittest discover -s tools/ci/tests -v
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
SCRIPT = ROOT / "tools" / "ci" / "apt-install.sh"

# The list on GitHub's x64 runners.
RUNNER_LIST = (
    "http://azure.archive.ubuntu.com/ubuntu/\tpriority:1\n"
    "https://archive.ubuntu.com/ubuntu/\tpriority:2\n"
    "https://security.ubuntu.com/ubuntu/\tpriority:3\n"
)

# A hang is a read that never gets a byte, as from a mirror that stopped sending.
APT = """#!/bin/bash
first=$(sort -t "$(printf '\\t')" -k2,2 "$MDM_APT_MIRRORS" 2>/dev/null | head -n 1 | cut -f 1)
echo "$first $*" >> "$CALLS"
case "$first" in
  *azure*) what=$AZURE ;;
  *) what=$UBUNTU ;;
esac
case "$what" in
  hang) echo "Get:1 $first noble/main amd64 cmake"; exec tail -f /dev/null ;;
  missing) case " $* " in *" update "*) ;; *) echo "E: Unable to locate package nosuch" >&2; exit 100 ;; esac ;;
esac
"""

# What calls apt-get itself: the ffmpeg recipe's own checks, which run only when it changes.
OWN_APT = {".github/workflows/ffmpeg.yml", ".github/workflows/ffmpeg-android.yml"}


@unittest.skipUnless(sys.platform == "linux", "the script is for Ubuntu runners")
class AptInstall(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.dir = Path(folder.name)
        self.bin = self.dir / "bin"
        self.bin.mkdir()
        self.program("sudo", '#!/bin/bash\nexec "$@"\n')
        self.program("apt-get", APT)
        self.mirrors = self.dir / "apt-mirrors.txt"
        self.mirrors.write_text(RUNNER_LIST)
        self.calls = self.dir / "calls"
        self.calls.write_text("")

    def program(self, name: str, text: str):
        path = self.bin / name
        path.write_text(text)
        path.chmod(0o755)

    def run_script(self, *packages: str, azure="ok", ubuntu="ok", limits="20 20"):
        env = {
            **os.environ,
            "PATH": f"{self.bin}:/usr/bin:/bin",
            "MDM_APT_MIRRORS": str(self.mirrors),
            "MDM_APT_LIMITS": limits,
            "CALLS": str(self.calls),
            "AZURE": azure,
            "UBUNTU": ubuntu,
        }
        start = time.monotonic()
        done = subprocess.run(["bash", str(SCRIPT), *packages], env=env, capture_output=True, text=True, timeout=60)
        self.took = time.monotonic() - start
        return done.returncode, done.stdout + done.stderr

    def asked(self) -> list[tuple[str, str]]:
        """Each apt-get call: the mirror it asked first, and update, download or install."""
        out = []
        for line in self.calls.read_text().splitlines():
            words = line.split()
            verb = "update" if "update" in words else "download" if "--download-only" in words else "install"
            out.append((words[0].split("/")[2], verb))
        return out

    def test_a_good_mirror_is_asked_once(self):
        code, out = self.run_script("libgtk-3-dev", "--no-install-recommends")
        self.assertEqual(code, 0, out)
        azure = "azure.archive.ubuntu.com"
        self.assertEqual(self.asked(), [(azure, "update"), (azure, "download"), (azure, "install")])
        self.assertEqual(self.calls.read_text().count("--no-install-recommends"), 2)

    def test_a_mirror_that_hangs_is_left_at_the_limit(self):
        code, out = self.run_script("libgtk-3-dev", azure="hang", limits="1 20")
        self.assertEqual(code, 0, out)
        ubuntu = "archive.ubuntu.com"
        self.assertEqual(
            self.asked(),
            [("azure.archive.ubuntu.com", "update"), (ubuntu, "update"), (ubuntu, "download"), (ubuntu, "install")],
        )
        self.assertIn("azure.archive.ubuntu.com/ubuntu/: not done in 1 s", out)
        self.assertLess(self.took, 15)

    def test_no_mirror_answers_the_job_fails_with_the_host(self):
        code, out = self.run_script("libgtk-3-dev", azure="hang", ubuntu="hang", limits="1 1")
        self.assertEqual(code, 1, out)
        error = [line for line in out.splitlines() if line.startswith("::error")]
        self.assertEqual(len(error), 1, out)
        self.assertIn("libgtk-3-dev", error[0])
        self.assertIn("//archive.ubuntu.com/", error[0])
        self.assertNotIn("install", [verb for _, verb in self.asked()])

    def test_a_package_that_is_not_there_fails_with_its_name(self):
        code, out = self.run_script("nosuch", azure="missing", ubuntu="missing")
        self.assertEqual(code, 1, out)
        self.assertIn("::error title=apt::Could not get nosuch in 2 tries. E: Unable to locate package nosuch", out)

    def test_a_runner_without_the_list_tries_again(self):
        self.mirrors.unlink()
        code, out = self.run_script("libgtk-3-dev", ubuntu="hang", limits="1 1")
        self.assertEqual(code, 1, out)
        self.assertIn("Try 2 of 2", out)
        self.assertFalse(self.mirrors.exists())

    def test_the_runners_own_cmake_is_kept(self):
        self.program("cmake", "#!/bin/bash\n")
        code, out = self.run_script("cmake", "libclang-dev")
        self.assertEqual(code, 0, out)
        self.assertNotIn(" cmake", self.calls.read_text())
        self.assertIn("libclang-dev", self.calls.read_text())


class Workflows(unittest.TestCase):
    def test_workflows_install_through_the_script(self):
        found = []
        for path in sorted((ROOT / ".github").rglob("*.yml")):
            name = path.relative_to(ROOT).as_posix()
            if name not in OWN_APT and "sudo apt-get" in path.read_text(encoding="utf-8"):
                found.append(name)
        self.assertEqual(found, [], "use tools/ci/apt-install.sh: apt-get alone waits on a slow mirror")


if __name__ == "__main__":
    unittest.main()
