"""No build of the fork can send a crash report to upstream's crash service (nv-rs#880).

The launcher sends a report only to the address in `crash-reports.txt` beside it (crates/nv-launcher/src/crash/send.rs),
and that file exists only when a packaging script puts it there. distribution/crash-reports.txt names upstream's
service, so: no packaging path of the fork copies that file or asks package-check for it, and the address is in no
other tracked file (an address built into a program would be sent to without the file).

Run: python3 -I -m unittest discover -s scripts/fork/tests -v        (no network, no cargo)
"""
import re
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
FILE = "distribution/crash-reports.txt"
# Every way the fork makes a package: the playtest scripts (upstream's, changed here), the fork's own packaging
# folders and the fork's workflows.
SCRIPTS = ["scripts/package-playtest.sh", "scripts/package-playtest.ps1"]
FOLDERS = ["packaging", "distribution/unix", "distribution/linux", "distribution/macos"]
COMMENT = re.compile(r"^\s*(#|//|<#|REM\b)")


def tracked(*paths):
    out = subprocess.run(["git", "-C", str(ROOT), "ls-files", "--", *paths], capture_output=True, text=True, check=True)
    return [p for p in out.stdout.splitlines() if p]


def code_lines(path):
    """The lines of a script that are not comments, with their numbers."""
    text = (ROOT / path).read_text(encoding="utf-8", errors="replace")
    return [(n, line) for n, line in enumerate(text.splitlines(), 1) if line.strip() and not COMMENT.match(line)]


def service():
    """(host, key) of the address in distribution/crash-reports.txt."""
    for line in (ROOT / FILE).read_text(encoding="utf-8").splitlines():
        m = re.match(r"^https://([^@\s]+)@([^/\s]+)/", line.strip())
        if m:
            return m.group(2), m.group(1)
    raise AssertionError(f"{FILE} holds no address")


class NoUpstreamCrashService(unittest.TestCase):
    def packaging_files(self):
        workflows = [p for p in tracked(".github/workflows") if Path(p).name.startswith("fork-") or Path(p).name == "release.yml"]
        return SCRIPTS + tracked(*FOLDERS) + workflows

    def test_the_file_still_names_a_service_so_this_test_reads_something(self):
        host, key = service()
        self.assertIn(".", host)
        self.assertTrue(key)

    def test_no_packaging_path_copies_the_crash_service_file_or_asks_for_it(self):
        files = self.packaging_files()
        for needed in SCRIPTS + [".github/workflows/fork-release-build.yml"]:
            self.assertIn(needed, files)
        for path in files:
            for n, line in code_lines(path):
                self.assertNotIn("crash-reports", line, f"{path}:{n} puts the crash service's file into a package: {line.strip()}")

    def test_the_playtest_scripts_say_why(self):
        for path in SCRIPTS:
            self.assertIn("nv-rs#880", (ROOT / path).read_text(encoding="utf-8"), path)

    def test_the_address_is_in_no_other_tracked_file(self):
        host, key = service()
        for needle in (host, key):
            out = subprocess.run(["git", "-C", str(ROOT), "grep", "-l", "-I", "-F", "-e", needle],
                                 capture_output=True, text=True, check=False)
            self.assertEqual(out.stdout.split(), [FILE], f"{needle} is also in {out.stdout.split()}")


if __name__ == "__main__":
    unittest.main()
