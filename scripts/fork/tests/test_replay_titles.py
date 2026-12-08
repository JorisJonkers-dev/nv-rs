# SPDX-License-Identifier: GPL-3.0-only
"""Tests of the replayed commits' `upstream` type: rewrite_title.py, the commit-msg hook and the
release-please sections that list those commits apart from the fork's own.

Run: python3 -I -m unittest discover -s scripts/fork/tests -v        (no network, no cargo)
"""
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(HERE.parent))

import rewrite_title as rt  # noqa: E402

HOOK = ROOT / "scripts" / "fork" / "hooks" / "commit-msg"
CONFIG = ROOT / "release-please-config.json"
FORK_CI = ROOT / ".github" / "workflows" / "fork-ci.yml"


class AsUpstream(unittest.TestCase):
    def test_the_type_becomes_upstream_and_the_scope_stays(self):
        self.assertEqual(rt.as_upstream("fix(engine-fallout-ai): correct the pathing flag"),
                         "upstream(engine-fallout-ai): correct the pathing flag")

    def test_a_title_without_a_scope_keeps_its_subject(self):
        self.assertEqual(rt.as_upstream("chore: game update batch 4"), "upstream: game update batch 4")

    def test_a_breaking_mark_is_dropped(self):
        # Upstream's breaking changes are not the fork's major version.
        self.assertEqual(rt.as_upstream("feat(ai)!: new step"), "upstream(ai): new step")

    def test_a_long_title_is_cut_to_the_limit(self):
        out = rt.as_upstream("chore: " + "x" * 200)
        self.assertEqual(len(out), rt.MAX_TITLE)
        self.assertTrue(out.startswith("upstream: x"))

    def test_a_title_that_is_not_conventional_is_refused(self):
        with self.assertRaises(ValueError):
            rt.as_upstream("Game update batch 4")


class Main(unittest.TestCase):
    def run_main(self, subject, answer=None):
        def git(*args):
            return {"%s": subject + "\n", "%b": "body\n"}.get(args[2].split("=", 1)[1], "") if args[0] == "log" else ""

        out = []
        with mock.patch.object(rt, "git", side_effect=git), mock.patch.object(rt, "ask", return_value=answer), \
                mock.patch.object(sys, "argv", ["rewrite_title.py", "a" * 40]), \
                mock.patch("builtins.print", side_effect=lambda *a, **k: out.append(a[0]) if "file" not in k else None):
            rt.main()
        return out[-1]

    def test_the_rule_title_is_printed_as_upstream(self):
        self.assertEqual(self.run_main("Fix the pathing flag (#1300)"), "upstream: fix the pathing flag")

    def test_a_valid_model_title_is_printed_as_upstream(self):
        self.assertEqual(self.run_main("Batch 4 (#1300)", "feat(ai): the actor step native"),
                         "upstream(ai): the actor step native")

    def test_a_model_title_of_the_upstream_type_itself_is_refused_for_the_rule(self):
        # The model is asked for a standard type; its answer must match VALID before the type is replaced.
        self.assertEqual(self.run_main("Fix x (#1)", "upstream: x"), "upstream: fix x")


class Hook(unittest.TestCase):
    def verdict(self, first_line):
        with tempfile.NamedTemporaryFile("w", suffix=".msg", delete=False) as f:
            f.write(first_line + "\n")
        try:
            return subprocess.run(["bash", str(HOOK), f.name], capture_output=True, text=True).returncode
        finally:
            os.unlink(f.name)

    def test_the_hook_takes_a_replayed_commit(self):
        self.assertEqual(self.verdict("upstream(ai): the actor step native"), 0)
        self.assertEqual(self.verdict("upstream: game update batch 4"), 0)

    def test_the_hook_still_takes_the_standard_types_and_refuses_the_rest(self):
        self.assertEqual(self.verdict("fix(sync): read the last trailer"), 0)
        self.assertNotEqual(self.verdict("upstreams: x"), 0)
        self.assertNotEqual(self.verdict("Game update batch 4"), 0)


class ReleaseNotes(unittest.TestCase):
    def setUp(self):
        self.config = json.loads(CONFIG.read_text())
        self.sections = {s["type"]: s for s in self.config["changelog-sections"]}

    def test_the_notes_have_sections_not_the_flat_github_list(self):
        self.assertNotIn("changelog-type", self.config["packages"]["."])

    def test_upstream_changes_have_a_visible_section_of_their_own(self):
        upstream = self.sections["upstream"]
        self.assertEqual(upstream["section"], "Upstream Changes")
        self.assertFalse(upstream.get("hidden", False))
        others = [s["section"] for t, s in self.sections.items() if t != "upstream"]
        self.assertNotIn("Upstream Changes", others)

    def test_the_fork_keeps_features_fixes_performance_and_reverts_visible(self):
        for kind in ("feat", "fix", "perf", "revert"):
            self.assertFalse(self.sections[kind].get("hidden", False), kind)

    def test_every_type_the_hook_takes_has_a_section(self):
        types = rt.TYPES.split("|") + [rt.REPLAY_TYPE]
        self.assertEqual(sorted(self.sections), sorted(types))


class SyncCheck(unittest.TestCase):
    def test_the_sync_check_allows_the_replay_type(self):
        # Every commit of a sync pull request goes through pr_title_check.py; without the type it fails them all.
        lines = [l for l in FORK_CI.read_text().splitlines() if "pr_title_check.py --range" in l]
        self.assertEqual(len(lines), 1)
        self.assertIn(f"--extra-types {rt.REPLAY_TYPE}", lines[0])


if __name__ == "__main__":
    unittest.main()
