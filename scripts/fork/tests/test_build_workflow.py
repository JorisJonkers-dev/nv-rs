"""Tests of the format check's place in fork-build.yml (nv-rs#1065) and of the debug level of the builds (no YAML
dependency, no network, no cargo).

Run: python3 -I -m unittest discover -s scripts/fork/tests -v
"""
import re
import tomllib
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


class DebugInformationTests(unittest.TestCase):
    """.cargo/config.toml gives every local build the same debug level, and CI keeps turning it off."""

    def test_the_dev_profile_has_line_tables_and_no_test_profile_overrides_ci(self):
        with open(ROOT / ".cargo/config.toml", "rb") as fh:
            profiles = tomllib.load(fh).get("profile", {})
        self.assertEqual(profiles.get("dev", {}).get("debug"), "line-tables-only")
        # The test profile inherits dev. Set here it would not follow CARGO_PROFILE_DEV_DEBUG=0 of the workflows.
        self.assertNotIn("debug", profiles.get("test", {}))

    def test_upstreams_manifest_sets_no_debug_level_for_dev_or_test(self):
        with open(ROOT / "Cargo.toml", "rb") as fh:
            profiles = tomllib.load(fh).get("profile", {})
        for name in ("dev", "test"):
            self.assertNotIn("debug", profiles.get(name, {}), name)

    def test_the_build_and_coverage_workflows_still_turn_debug_information_off(self):
        for name in ("fork-build.yml", "fork-coverage.yml", "fork-test-impact.yml"):
            text = (ROOT / ".github/workflows" / name).read_text(encoding="utf-8")
            self.assertRegex(text, r"(?m)^  CARGO_PROFILE_DEV_DEBUG: 0$", name)


if __name__ == "__main__":
    unittest.main()
