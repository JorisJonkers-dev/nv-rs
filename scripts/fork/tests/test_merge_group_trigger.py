# SPDX-License-Identifier: GPL-3.0-only
"""The pipeline runs for a merge queue's merge group (.github/workflows/fork-ci.yml, fork-build.yml).

Run: python3 -I -m unittest discover -s scripts/fork/tests -v
The workflows are read as text: no YAML library, no network.
"""
import re
import unittest
from pathlib import Path

WORKFLOWS = Path(__file__).resolve().parents[3] / ".github" / "workflows"
PR_BASE = "github.event.pull_request.base.sha"
MERGE_BASE = "github.event.merge_group.base_sha"


def read(name):
    return (WORKFLOWS / name).read_text(encoding="utf-8")


def triggers(text):
    """The top-level keys of the `on:` block."""
    block = re.search(r"^on:\n((?:[ \t#].*\n|\n)+)", text, re.MULTILINE).group(1)
    return re.findall(r"^  ([a-z_]+):", block, re.MULTILINE)


class MergeGroupTrigger(unittest.TestCase):
    def test_the_pipeline_runs_on_a_merge_group(self):
        text = read("fork-ci.yml")
        self.assertIn("merge_group", triggers(text))
        self.assertRegex(text, r"merge_group:\n    types: \[checks_requested\]")

    OLD_NAMES = ["PR title is a Conventional Commit", "Upstream trailer in description", "Progress-Drop in description"]

    def text_jobs(self):
        text = read("pr-text.yml")
        bodies = re.split(r"^  [a-z-]+:\n", text.split("\njobs:\n", 1)[1], flags=re.MULTILINE)[1:]
        return {re.search(r"^    name: (.+)$", b, re.MULTILINE).group(1): b for b in bodies}

    def test_one_job_named_pr_text_makes_the_three_checks_and_runs_on_a_merge_group(self):
        text = read("pr-text.yml")
        self.assertEqual(triggers(text), ["pull_request", "merge_group"])
        self.assertRegex(text, r"merge_group:\n    types: \[checks_requested\]")
        jobs = self.text_jobs()
        # `PR text` is the name the ruleset is to require; the three old names stay until it does.
        self.assertEqual(list(jobs), ["PR text"] + self.OLD_NAMES)
        job = jobs["PR text"]
        self.assertNotRegex(job[:job.index("    steps:")], r"\n    (if|needs|continue-on-error):")
        steps = re.findall(r"^      - (?:name: (.+)|uses: .+)\n(?:        id: (.+)\n)?        if: (.+)$", job, re.MULTILINE)
        # Every step is conditional: one passes a merge group (no title or description there), the others need the pull request.
        self.assertEqual(len(re.findall(r"^      - ", job, re.MULTILINE)), len(steps), job)
        self.assertEqual([s[2] for s in steps if "merge_group" in s[2]], ["${{ github.event_name == 'merge_group' }}"])
        checks = [s for s in steps if s[1]]
        # The three checks, each under its old name, each run whatever an earlier one found, none allowed to fail quietly.
        self.assertEqual([s[0] for s in checks], self.OLD_NAMES)
        self.assertEqual([s[1] for s in checks], ["title", "trailer", "progress"])
        for s in checks:
            self.assertEqual(s[2], "${{ !cancelled() && github.event_name == 'pull_request' }}")
        self.assertNotIn("continue-on-error", job)
        for script in ("scripts/pr_title_check.py", "scripts/fork/sync_trailer.py", "scripts/fork/progress/Cargo.toml"):
            self.assertIn(script, job)

    def test_the_three_old_names_only_repeat_the_outcome_of_their_step(self):
        jobs = self.text_jobs()
        for name, step in zip(self.OLD_NAMES, ("title", "trailer", "progress")):
            job = jobs[name]
            self.assertIn("    needs: text\n    if: ${{ !cancelled() }}\n", job)
            self.assertIn(f"OUTCOME: ${{{{ github.event_name == 'merge_group' && needs.text.result || needs.text.outputs.{step} }}}}", job)
            self.assertIn('[ "$OUTCOME" = success ]', job)
            self.assertEqual(len(re.findall(r"^      - ", job, re.MULTILINE)), 1, job)
            self.assertNotIn("uses:", job)
            self.assertNotIn("continue-on-error", job)
        self.assertIn(f"      title: ${{{{ steps.title.outcome }}}}\n      trailer: ${{{{ steps.trailer.outcome }}}}\n"
                      f"      progress: ${{{{ steps.progress.outcome }}}}\n", jobs["PR text"])

    def test_every_workflow_that_gives_a_required_check_runs_on_a_merge_group(self):
        # The required checks: `Pipeline Complete` (fork-ci.yml) and `PR text` (pr-text.yml). A required check that no
        # workflow reports for a merge group would leave the queue waiting for ever.
        for name, check in (("fork-ci.yml", "Pipeline Complete"), ("pr-text.yml", "PR text")):
            text = read(name)
            self.assertIn("merge_group", triggers(text), name)
            self.assertRegex(text, rf"(?m)^    name: {check}$")
        complete = read("fork-ci.yml")
        complete = complete[complete.index("  pipeline-complete:"):]
        self.assertRegex(complete.split("    steps:")[0], r"if: \$\{\{ always\(\) \}\}|if: \$\{\{ !cancelled\(\) \}\}")

    def test_the_existing_triggers_stay(self):
        self.assertEqual(triggers(read("fork-ci.yml")),
                         ["pull_request", "merge_group", "push", "workflow_dispatch", "schedule"])

    def test_every_base_that_falls_back_to_a_push_also_reads_the_merge_groups(self):
        for name in ("fork-ci.yml", "fork-build.yml"):
            lines = [x for x in read(name).splitlines() if "BASE:" in x and PR_BASE in x and "github.event.before" in x]
            self.assertTrue(lines, name)
            for line in lines:
                self.assertIn(MERGE_BASE, line, f"{name}: {line.strip()}")

    def test_the_build_plans_a_merge_group_like_a_pull_request(self):
        text = read("fork-build.yml")
        self.assertIn('if [ "$EVENT" = merge_group ]; then EVENT=pull_request; fi', text)
        self.assertLess(text.index("EVENT=pull_request"), text.index("components.py matrix --event"))

    def test_jobs_that_need_the_pull_request_itself_do_not_run_in_a_merge_group(self):
        text = read("fork-ci.yml")
        hygiene = text[text.index("  hygiene:"):]
        self.assertIn("if: ${{ github.event_name == 'pull_request' }}", hygiene.split("\n\n")[0])


if __name__ == "__main__":
    unittest.main()
