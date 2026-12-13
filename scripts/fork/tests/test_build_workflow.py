"""Tests of the format check's place in fork-build.yml (nv-rs#1065; no YAML dependency, no network, no cargo).

Run: python3 -I -m unittest discover -s scripts/fork/tests -v
"""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
WORKFLOW = (ROOT / ".github/workflows/fork-build.yml").read_text(encoding="utf-8")


def job(key):
    """The text of the job `key` (from its line to the next job)."""
    m = re.search(rf"^  {re.escape(key)}:\n(.*?)(?=^  [\w-]+:\n|\Z)", WORKFLOW, re.S | re.M)
    return m.group(1) if m else None


class FormatTests(unittest.TestCase):
    def test_the_format_check_has_no_job_of_its_own(self):
        self.assertIsNone(job("fmt"))
        self.assertNotIn("fmt", re.search(r"needs: \[(.*?)\]", job("done")).group(1).split(", "))

    def test_the_whole_workspace_is_still_checked_once_and_in_a_job_the_build_result_needs(self):
        self.assertEqual(len(re.findall(r"cargo fmt --all -- --check \|\|", WORKFLOW)), 1)
        text = job("clippy")
        self.assertIn("cargo fmt --all -- --check ||", text)
        self.assertIn("clippy", re.search(r"needs: \[(.*?)\]", job("done")).group(1).split(", "))
        # Unconditional: no `needs`, no job-level `if`, not informational.
        head = text[:text.index("    steps:")]
        self.assertNotRegex(head, r"\n    (if|needs|continue-on-error):")
        self.assertIn("name: Format and Clippy (whole workspace)", head)

    def test_a_failed_format_check_fails_its_own_named_step_with_an_annotation(self):
        text = job("clippy")
        step = text[text.index("      - name: Format (cargo fmt --all -- --check)"):]
        step = step[:step.index("\n      - ", 1)]
        self.assertNotIn("continue-on-error", step)
        self.assertIn("::error title=Format::", step)
        self.assertIn("exit 1", step)
        self.assertIn("run cargo fmt --all", step)

    def test_clippy_and_its_cache_still_run_after_a_failed_format_check(self):
        text = job("clippy")
        fmt = text.index("- name: Format (cargo fmt")
        cache = text.index("- uses: Swatinem/rust-cache")
        clippy = text.index("- name: Clippy (cargo clippy")
        self.assertLess(fmt, cache)
        self.assertLess(cache, clippy)
        for at in (cache, clippy):
            step = text[at:text.index("\n      - ", at + 1)] if "\n      - " in text[at + 1:] else text[at:]
            self.assertIn("if: ${{ !cancelled() }}", step)
        self.assertIn("cargo clippy --locked --workspace --all-targets --message-format json -- -D warnings", text[clippy:])


if __name__ == "__main__":
    unittest.main()
