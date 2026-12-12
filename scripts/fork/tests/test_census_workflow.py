"""Tests of the generated-report contract in fork-ci.yml and fork-progress.yml: the component census and the
extender move inventory are generated on fork, not carried by pull requests (no YAML dependency, no cargo).

Run: python3 -I -m unittest discover -s scripts/fork/tests -v
"""
import contextlib
import io
import posixpath
import re
import textwrap
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
WORKFLOW = (ROOT / ".github/workflows/fork-ci.yml").read_text(encoding="utf-8")
PROGRESS = (ROOT / ".github/workflows/fork-progress.yml").read_text(encoding="utf-8")


def job(name):
    """The lines of one job, from its id to the next top-level key."""
    found = re.search(r"^  " + name + r":\n(?P<body>(?:^    .*\n|^      .*\n|^ *\n)*)", WORKFLOW, re.M)
    return found.group("body") if found else ""


def step(name):
    """The lines of the step with this name, up to the next step."""
    found = re.search(r"^      - name: " + re.escape(name) + r"\n(?P<body>(?:^        .*\n|^\s*\n)*)", WORKFLOW, re.M)
    return found.group("body") if found else ""


def report_files(text=WORKFLOW):
    """The paths in a workflow's REPORT_FILES list."""
    block = text.split("REPORT_FILES: >-", 1)[1].split("\njobs:", 1)[0]
    return [line.strip() for line in block.splitlines() if line.strip() and not line.strip().startswith("#")]


def upload_paths():
    """The paths of the report-files upload in the catalogue job (single value or a block)."""
    body = re.search(r"^      - uses: actions/upload-artifact@[^\n]*\n(?P<body>(?:^        .*\n|^\s*\n)*)",
                     job("catalogue"), re.M).group("body")
    single = re.search(r"^          path: (\S.*)$", body, re.M)
    if single and single.group(1) not in ("|", ">-"):
        return [single.group(1)]
    block = re.search(r"^          path: \|\n(?P<paths>(?:^            .*\n)+)", body, re.M)
    return [line.strip() for line in block.group("paths").splitlines()]


class CensusWorkflowTests(unittest.TestCase):
    def test_the_pull_request_runs_the_tool_only_when_it_changes_and_compares_nothing(self):
        check = step("Component census")
        self.assertIn("github.event_name == 'pull_request'", check)
        self.assertIn("needs.changes.outputs.census == 'true'", check)
        self.assertNotIn("--check", check)
        self.assertIn('--out "$RUNNER_TEMP/', check)

    def test_the_changed_files_job_detects_the_tool_and_the_carried_reports(self):
        changes = job("changes")
        self.assertIn("census: ${{ steps.diff.outputs.census }}", changes)
        self.assertIn("carried: ${{ steps.diff.outputs.carried }}", changes)
        self.assertIn("PR_HEAD: ${{ github.event.pull_request.head.sha }}", changes)
        carried = step("Generated reports are not carried")
        self.assertIn("needs.changes.outputs.carried != ''", carried)
        self.assertIn("exit 1", carried)

    def selected(self, files):
        """The census and carried outputs of the diff rule for a pull request whose own changes are `files`."""
        block = WORKFLOW.split("          own = ", 1)[1].split("\n          '", 1)[0]
        code = textwrap.dedent("          own = " + block)
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            exec(code, {"os": type("os", (), {"environ": {"PR_HEAD": "head"}}), "changed_on_merge": lambda: files})
        return dict(line.split("=", 1) for line in out.getvalue().splitlines())

    def test_the_diff_rule_runs_the_tool_for_its_own_files_and_refuses_the_reports(self):
        self.assertEqual(self.selected(["research/component-census/src/main.rs"])["census"], "true")
        self.assertEqual(self.selected(["research/component-census/components.tsv"])["census"], "true")
        self.assertEqual(self.selected(["crates/engine-core/src/lib.rs"]), {"census": "false", "carried": ""})
        self.assertEqual(self.selected(["docs/fork/COMPONENT-CENSUS.md", "docs/fork/EXTENDER-MOVE-INVENTORY.md"]),
                         {"census": "false",
                          "carried": "docs/fork/COMPONENT-CENSUS.md docs/fork/EXTENDER-MOVE-INVENTORY.md"})
        self.assertEqual(self.selected([]), {"census": "false", "carried": ""})
        # The capabilities file and the stored workspace graph are the bot's too (fork-progress.yml).
        self.assertEqual(self.selected([".fork/capabilities.json", "scripts/fork/tests/fixtures/workspace-graph.json",
                                        ".fork/components.toml"])["carried"],
                         ".fork/capabilities.json scripts/fork/tests/fixtures/workspace-graph.json")

    def test_the_inventory_step_checks_the_rules_not_the_file(self):
        self.assertIn("extender_move_inventory.py --rules", step("Extender move inventory"))

    def test_the_census_tests_run_in_ci(self):
        self.assertIn("cargo test --locked --manifest-path research/component-census/Cargo.toml",
                      step("Census tool tests"))

    def test_the_reports_that_read_all_of_crates_are_regenerated_on_every_push_to_fork(self):
        count = PROGRESS.split("  count:", 1)[1].split("\n  commit:", 1)[0]
        census = next(l for l in count.splitlines() if "research/component-census/Cargo.toml" in l)
        self.assertNotIn("--check", census)
        self.assertIn('--out "$PWD/docs/fork/COMPONENT-CENSUS.md"', count)
        self.assertIn("extender_move_inventory.py --out docs/fork/EXTENDER-MOVE-INVENTORY.md", count)
        files = PROGRESS.split("PROGRESS_FILES: >-", 1)[1].split("\njobs:", 1)[0]
        for f in ("docs/fork/COMPONENT-CENSUS.md", "docs/fork/EXTENDER-MOVE-INVENTORY.md"):
            self.assertIn(f, files)
            self.assertIn(f, count.split("upload-artifact", 1)[1])
            self.assertNotIn(f, report_files())
            self.assertIn(f, job("reports").split("OTHER_BOT_FILES: >-", 1)[1].split("steps:", 1)[0])
        self.assertNotIn("component-census", job("catalogue"))

    def test_the_coverage_reports_are_committed_by_the_reports_job(self):
        self.assertIn("chore(catalogue): update the generated reports [skip ci]", WORKFLOW)
        reports = job("reports")
        self.assertIn("github.ref == 'refs/heads/fork' && (github.event_name == 'schedule' || github.event_name == 'workflow_dispatch')", reports)

    def test_the_artifact_publishes_every_report_at_the_path_the_reports_job_copies(self):
        # Model upload-artifact: files are stored relative to the common root of the upload paths.
        reports = job("reports")
        uploads = [p.replace("${{ runner.temp }}", "/runner") for p in upload_paths()]
        root = posixpath.commonpath(uploads)
        render = "/runner/render"
        prefix = re.search(r'cp "\$RUNNER_TEMP/report-files/\$\{f#([^}]*)\}"', reports).group(1)
        self.assertIn("for f in $REPORT_FILES; do", reports)
        self.assertIn('test -s "$f"', reports)
        self.assertIn('"${git[@]}" add -- $REPORT_FILES', reports)
        for f in report_files():
            in_artifact = posixpath.relpath(posixpath.join(render, f), root)
            published = any(
                # A folder that is the root itself holds every file at the artifact's top level.
                posixpath.relpath(p, root) in (".", in_artifact.split("/", 1)[0]) if p.endswith("/")
                else in_artifact == posixpath.relpath(p, root)
                for p in uploads
            )
            self.assertTrue(published, f"{f} is missing from the artifact (as {in_artifact})")
            self.assertEqual(f.removeprefix(prefix), in_artifact, f"the copy of {f} has the wrong artifact path")

    def test_the_progress_bot_accepts_the_reports_between_its_commit_and_the_head(self):
        # A reports commit replayed under a progress commit is not a reason to skip the latter.
        self.assertTrue(set(report_files()).issubset(set(report_files(PROGRESS))))


if __name__ == "__main__":
    unittest.main()
