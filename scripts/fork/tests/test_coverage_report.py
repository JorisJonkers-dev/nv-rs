"""Tests of coverage_report.py (fork-coverage.yml).

Run: python3 -I -m unittest discover -s scripts/fork/tests -v        (no network, no cargo)
"""
import argparse
import io
import json
import os
import subprocess
import sys
import tempfile
import tomllib
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import coverage_report as cr  # noqa: E402

LCOV = """SF:/home/runner/work/nv-rs/nv-rs/crates/esm/src/a.rs
DA:1,1
DA:2,0
DA:3,4
end_of_record
SF:/home/runner/work/nv-rs/nv-rs/crates/bsa/src/b.rs
DA:1,0
end_of_record
"""


class ParseTests(unittest.TestCase):
    def write(self, text):
        d = tempfile.mkdtemp()
        p = Path(d) / "lcov.info"
        p.write_text(text)
        return str(p)

    def test_paths_are_relative_to_the_repository(self):
        files = cr.parse_lcov(self.write(LCOV))
        self.assertEqual(sorted(files), ["crates/bsa/src/b.rs", "crates/esm/src/a.rs"])

    def test_totals(self):
        files = cr.parse_lcov(self.write(LCOV))
        self.assertEqual(cr.totals(files), (2, 4))

    def test_missing_file_is_none(self):
        self.assertIsNone(cr.parse_lcov("/nonexistent/lcov.info"))

    def test_repeated_line_keeps_the_best_count(self):
        files = cr.parse_lcov(self.write("SF:/x/crates/a.rs\nDA:1,0\nend_of_record\nSF:/x/crates/a.rs\nDA:1,3\nend_of_record\n"))
        self.assertEqual(files["crates/a.rs"][1], 3)


class GateTests(unittest.TestCase):
    MEASURED = {"crates/fork-log/src/a.rs": {1: 1, 2: 0, 3: 2, 4: 1}, "crates/esm/src/b.rs": {1: 0}}
    RANGES = {"crates/fork-log/src/a.rs": {1, 2, 3, 9}, "crates/esm/src/b.rs": {1}}

    def test_only_fork_owned_crates_count(self):
        total, miss, value, per = cr.gate_eval(self.MEASURED, self.RANGES, {"fork-log"}, 70.0)
        self.assertEqual((total, miss), (3, 1))
        self.assertAlmostEqual(value, 66.666, places=2)
        self.assertEqual(list(per), ["fork-log"])

    def test_nothing_to_gate(self):
        self.assertIsNone(cr.gate_eval(self.MEASURED, {"crates/esm/src/b.rs": {1}}, {"fork-log"}, 70.0)[2])

    def test_enforced_only_with_switch_and_nightly_baseline(self):
        result = cr.gate_eval(self.MEASURED, self.RANGES, {"fork-log"}, 70.0)
        nightly, own = {"the last nightly run, run 1"}, {"the base commit abc, measured in this run"}
        cfg = {"enforce": True, "min_changed_line_coverage": 70.0}
        self.assertEqual(cr.render_gate(cfg, ["fork-log"], nightly, result)[1:], ("below", True))
        self.assertEqual(cr.render_gate(cfg, ["fork-log"], own, result)[1:], ("below", False))
        off = dict(cfg, enforce=False)
        self.assertFalse(cr.render_gate(off, ["fork-log"], nightly, result)[2])

    def test_a_baseline_at_the_merge_base_enforces_and_the_one_without_a_nightly_does_not(self):
        result = cr.gate_eval(self.MEASURED, self.RANGES, {"fork-log"}, 70.0)
        cfg = {"enforce": True, "min_changed_line_coverage": 70.0}
        exact = {"the last nightly run, run 1, on the merge base abc"}
        measured = {"the merge base abc, measured in this run (the last nightly, run 1, was on def)"}
        self.assertTrue(cr.render_gate(cfg, ["fork-log"], exact, result)[2])
        self.assertTrue(cr.render_gate(cfg, ["fork-log"], measured, result)[2])

    def test_a_carried_or_unmeasured_base_beside_a_nightly_enforces(self):
        result = cr.gate_eval(self.MEASURED, self.RANGES, {"fork-log"}, 70.0)
        cfg = {"enforce": True, "min_changed_line_coverage": 70.0}
        carried = {"the nightly run 7 on def, formats unchanged up to the merge base abc"}
        unmeasured = {"not measured: formats changed between the nightly run 7 on def and the merge base abc"}
        self.assertTrue(cr.render_gate(cfg, ["fork-log"], carried, result)[2])
        self.assertTrue(cr.render_gate(cfg, ["fork-log"], unmeasured, result)[2])

    def test_gate_fails_when_the_plan_artifact_is_missing(self):
        d = tempfile.mkdtemp()
        args = argparse.Namespace(dir=d, plan=str(Path(d) / "cov-plan" / "plan.json"),
                                  base="HEAD", head="HEAD", out=None)
        with patch.object(cr, "changed_ranges", return_value={}):
            with self.assertRaises(SystemExit) as caught:
                cr.gate(args)
        self.assertNotEqual(caught.exception.code, 0)

    def test_gate_fails_when_the_plan_artifact_is_unreadable(self):
        d = Path(tempfile.mkdtemp())
        (d / "cov-plan").mkdir()
        (d / "cov-plan" / "plan.json").write_text("not json")
        args = argparse.Namespace(dir=str(d), plan=str(d / "cov-plan" / "plan.json"),
                                  base="HEAD", head="HEAD", out=None)
        with patch.object(cr, "changed_ranges", return_value={}):
            with self.assertRaises(SystemExit) as caught:
                cr.gate(args)
        self.assertNotEqual(caught.exception.code, 0)

    def test_fork_owned_crates_are_derived(self):
        d = tempfile.mkdtemp()
        (Path(d) / ".fork").mkdir()
        (Path(d) / ".fork/overlay-paths").write_text("crates/fork-log/\ncrates/x/src/f.rs\n.fork/\n")
        (Path(d) / ".fork/overlay-paths.d").mkdir()
        (Path(d) / ".fork/overlay-paths.d/assets").write_text("crates/fork-assets/  # its own file\n")
        (Path(d) / ".fork/components.toml").write_text('[[component]]\nname="w"\npurpose="A layer. Fork-owned"\ncrates=["fork-window"]\n'
                                                        '[[component]]\nname="c"\npurpose="Core"\ncrates=["engine-core"]\n')
        self.assertEqual(cr.fork_owned_crates(d), ["fork-assets", "fork-log", "fork-window"])


class MergeTests(unittest.TestCase):
    def test_merge_reads_the_directory_it_is_given(self):
        d = Path(tempfile.mkdtemp())
        (d / "cov-formats").mkdir()
        (d / "cov-formats" / "lcov.info").write_text(LCOV)
        (d / "cov-formats" / "baseline.txt").write_text("nightly 123\n")
        plan_doc = {"include": [{"component": "formats"}, {"component": "core"}]}
        rows, merged_pr, merged_base, missing, baselines = cr.merge_dir(str(d), plan_doc, {"crates/esm/src/a.rs": {2}})
        self.assertEqual([r[0] for r in rows], ["formats"])
        self.assertEqual(rows[0][3], 1)
        self.assertEqual(sorted(merged_pr), ["crates/bsa/src/b.rs", "crates/esm/src/a.rs"])
        self.assertEqual(merged_base, {})
        self.assertEqual(missing, ["core"])
        self.assertEqual(baselines, {"nightly 123"})

    def test_the_compared_lcov_holds_only_the_components_with_a_base(self):
        d = Path(tempfile.mkdtemp())
        for comp, text in (("formats", LCOV), ("core", "SF:/w/crates/engine-core/src/c.rs\nDA:1,0\nend_of_record\n")):
            (d / f"cov-{comp}").mkdir()
            (d / f"cov-{comp}" / "lcov.info").write_text(text)
        (d / "cov-formats" / "base.info").write_text(LCOV)
        compared = {}
        rows, merged_pr, merged_base, _, _ = cr.merge_dir(
            str(d), {"include": [{"component": "formats"}, {"component": "core"}]}, {}, compared)
        self.assertEqual(sorted(compared), ["crates/bsa/src/b.rs", "crates/esm/src/a.rs"])
        self.assertIn("crates/engine-core/src/c.rs", merged_pr)
        self.assertEqual(totals_pct(compared), totals_pct(merged_base))
        self.assertIsNone(dict((r[0], r[2]) for r in rows)["core"])


def totals_pct(files):
    return cr.pct(*cr.totals(files))

class FormatTests(unittest.TestCase):
    def test_spans(self):
        self.assertEqual(cr.spans({1, 2, 3, 7, 9, 10}), "1-3,7,9-10")

    def test_delta_without_a_base(self):
        self.assertEqual(cr.fmt_delta(50.0, None), "n/a")
        self.assertEqual(cr.fmt_delta(50.5, 50.0), "+0.50 pp")

    def test_percent_of_nothing(self):
        self.assertIsNone(cr.pct(0, 0))


class PlanTests(unittest.TestCase):
    def test_absent_plan_means_nothing_to_measure(self):
        d = tempfile.mkdtemp()
        doc = cr.load_plan(str(Path(d) / "nope" / "plan.json"), d)
        self.assertEqual(doc["include"], [])
        self.assertIn("nothing was measured", doc["reason"])

    def test_plan_is_found_beside_the_directory_root(self):
        d = tempfile.mkdtemp()
        (Path(d) / "plan.json").write_text('{"include": [{"component": "formats"}], "reason": "x"}')
        self.assertEqual(cr.load_plan(str(Path(d) / "missing.json"), d)["include"][0]["component"], "formats")

    def test_unreadable_plan_is_empty(self):
        d = tempfile.mkdtemp()
        (Path(d) / "plan.json").write_text("not json")
        self.assertEqual(cr.load_plan(str(Path(d) / "plan.json"), d)["include"], [])

    def test_a_required_plan_that_is_missing_or_broken_raises(self):
        d = Path(tempfile.mkdtemp())
        with self.assertRaises(FileNotFoundError):
            cr.load_plan(str(d / "cov-plan" / "plan.json"), str(d), required=True)
        (d / "plan.json").write_text("not json")
        with self.assertRaises(FileNotFoundError):
            cr.load_plan(str(d / "cov-plan" / "plan.json"), str(d), required=True)

class PickRunTests(unittest.TestCase):
    RUNS = [
        {"databaseId": 5, "headSha": "ccc", "event": "schedule", "conclusion": "success"},
        {"databaseId": 4, "headSha": "bbb", "event": "pull_request", "conclusion": "success"},
        {"databaseId": 3, "headSha": "bbb", "event": "schedule", "conclusion": "failure"},
        {"databaseId": 2, "headSha": "bbb", "event": "workflow_dispatch", "conclusion": "success"},
        {"databaseId": 1, "headSha": "aaa", "event": "schedule", "conclusion": "success"},
    ]

    def test_the_run_on_the_merge_base_is_found(self):
        self.assertEqual(cr.pick_run(self.RUNS, "aaa"), 1)
        self.assertEqual(cr.pick_run(self.RUNS, "ccc"), 5)

    def test_pull_request_and_failed_runs_do_not_count(self):
        self.assertEqual(cr.pick_run(self.RUNS, "bbb"), 2)
        self.assertIsNone(cr.pick_run(self.RUNS[1:3], "bbb"))

    def test_no_run_on_that_commit_is_none(self):
        self.assertIsNone(cr.pick_run(self.RUNS, "zzz"))
        self.assertIsNone(cr.pick_run([], "aaa"))


class CarryTests(unittest.TestCase):
    RUNS = PickRunTests.RUNS
    # History: aaa < bbb < ccc < mb (ccc is the newest nightly; zzz is on another line).
    ANCESTORS = {"aaa", "bbb", "ccc"}

    def carry(self, runs, component, affected):
        calls = []

        def aff(sha):
            calls.append(sha)
            return affected.get(sha, set())
        return cr.carry_run(runs, "mb", component, lambda s: s in self.ANCESTORS, aff), calls

    def test_an_unaffected_component_carries_the_newest_ancestor_nightly(self):
        found, calls = self.carry(self.RUNS, "formats", {"ccc": {"core"}})
        self.assertEqual(found, (5, "ccc"))
        self.assertEqual(calls, ["ccc"])

    def test_an_affected_component_carries_nothing_and_no_older_run_is_tried(self):
        found, calls = self.carry(self.RUNS, "core", {"ccc": {"core"}})
        self.assertIsNone(found)
        self.assertEqual(calls, ["ccc"])

    def test_runs_off_the_merge_base_history_pull_requests_and_failures_are_skipped(self):
        runs = [{"databaseId": 9, "headSha": "zzz", "event": "schedule", "conclusion": "success"}] + self.RUNS[1:]
        found, calls = self.carry(runs, "formats", {})
        self.assertEqual(found, (2, "bbb"))
        self.assertEqual(calls, ["bbb"])

    def test_a_run_on_the_merge_base_itself_is_pick_runs_not_carrys(self):
        runs = [{"databaseId": 8, "headSha": "mb", "event": "schedule", "conclusion": "success"}]
        self.assertEqual(self.carry(runs, "formats", {}), (None, []))
        self.assertEqual(self.carry([], "formats", {}), (None, []))


class CarryCmdTests(unittest.TestCase):
    """`carry` as the workflow calls it: one line with the verdict, and an error when the selection cannot be made."""
    RUNS = PickRunTests.RUNS

    def run_cmd(self, component, affected=None, ancestors=("aaa", "bbb", "ccc"), runs=None):
        d = Path(tempfile.mkdtemp())
        (d / "runs.json").write_text(json.dumps(self.RUNS if runs is None else runs))
        asked = []

        def git(cmd, **_):
            self.assertEqual(cmd[:3], ["git", "merge-base", "--is-ancestor"])
            self.assertEqual(cmd[4], "mb")
            return subprocess.CompletedProcess(cmd, 0 if cmd[3] in ancestors else 1)

        def aff(base, head):
            asked.append((base, head))
            if affected is None:
                sys.exit("components.py matrix failed")
            return affected
        args = argparse.Namespace(runs=str(d / "runs.json"), merge_base="mb", component=component)
        out = io.StringIO()
        with patch.object(cr.subprocess, "run", git), patch.object(cr, "affected_components", aff), redirect_stdout(out):
            cr.carry_cmd(args)
        return out.getvalue(), asked

    def test_an_unaffected_component_prints_carried_with_the_run_and_its_commit(self):
        self.assertEqual(self.run_cmd("formats", {"core"}), ("carried 5 ccc\n", [("ccc", "mb")]))

    def test_an_affected_component_prints_changed_with_the_run_it_was_compared_with(self):
        self.assertEqual(self.run_cmd("core", {"core"}), ("changed 5 ccc\n", [("ccc", "mb")]))

    def test_no_nightly_on_an_ancestor_prints_none_and_selects_nothing(self):
        self.assertEqual(self.run_cmd("core", {"core"}, ancestors=()), ("none\n", []))
        self.assertEqual(self.run_cmd("core", {"core"}, runs=[]), ("none\n", []))

    def test_a_selection_that_fails_is_an_error_and_prints_no_verdict(self):
        d = Path(tempfile.mkdtemp())
        (d / "runs.json").write_text(json.dumps(self.RUNS))
        args = argparse.Namespace(runs=str(d / "runs.json"), merge_base="mb", component="core")
        out = io.StringIO()

        def run(cmd, **_):
            # git answers "ancestor"; components.py fails.
            return subprocess.CompletedProcess(cmd, 0 if cmd[0] == "git" else 2, stdout="", stderr="no such commit")
        with patch.object(cr.subprocess, "run", run), redirect_stdout(out), self.assertRaises(SystemExit) as raised:
            cr.carry_cmd(args)
        self.assertIn("no such commit", str(raised.exception))
        self.assertEqual(out.getvalue(), "")


class AffectedComponentsTests(unittest.TestCase):
    MATRIX = {"include": [
        {"component": "formats", "os": "ubuntu-latest"},
        {"component": "formats", "os": "windows-latest"},
        {"component": "engine parts", "os": "ubuntu-latest"},
        {"component": "platform", "os": "windows-latest"},
    ]}

    def test_the_linux_components_of_the_pull_request_selection_between_the_two_commits(self):
        seen = []

        def sh(*cmd):
            seen.append(cmd)
            return json.dumps(self.MATRIX)
        with patch.object(cr, "sh", sh):
            self.assertEqual(cr.affected_components("old", "new", root="base"), {"formats", "engine parts"})
        cmd = seen[0]
        self.assertEqual(cmd[1:3], ("-I", os.path.join("base", "scripts/fork/components.py")))
        self.assertEqual(cmd[3:], ("matrix", "--event", "pull_request", "--base", "old", "--head", "new"))

    def test_nothing_selected_is_the_empty_set(self):
        with patch.object(cr, "sh", lambda *cmd: json.dumps({"include": []})):
            self.assertEqual(cr.affected_components("old", "new"), set())

    def test_a_failing_selection_exits_with_its_error(self):
        def run(cmd, **_):
            return subprocess.CompletedProcess(cmd, 1, stdout="", stderr="bad revision 'old'")
        with patch.object(cr.subprocess, "run", run), self.assertRaises(SystemExit) as raised:
            cr.affected_components("old", "new")
        self.assertIn("bad revision", str(raised.exception))


class BaseLineTests(unittest.TestCase):
    """What the comment says about a measured component that has no base."""

    def test_a_base_that_could_not_be_fetched_is_a_failure_with_its_reason_and_not_a_change(self):
        notes = {"formats": "base failed: the download of cov-formats from the nightly run 7 on abc failed"}
        text = "\n".join(cr.base_lines(["formats"], notes, True))
        self.assertIn("**Base failed**", text)
        self.assertIn("formats (the download of cov-formats from the nightly run 7 on abc failed)", text)
        self.assertNotIn("No base for", text)
        self.assertNotIn("changed", text.replace("not a change", ""))

    def test_a_component_without_a_base_gets_one_plain_line_that_names_the_label(self):
        notes = {"core": "not measured: core changed between the last nightly (run 7 on abc) and the merge base def"}
        for have_base in (True, False):
            lines = [line for line in cr.base_lines(["core", "scene"], notes, have_base) if line]
            self.assertEqual(len(lines), 1)
            self.assertIn("No base for: core, scene.", lines[0])
            self.assertIn("`ci:coverage-base`", lines[0])
            self.assertIn("a drop on lines this pull request does not change is not shown", lines[0])

    def test_failed_and_plain_components_are_told_apart_and_every_component_with_a_base_says_nothing(self):
        notes = {"formats": "base failed: the list of the nightly runs could not be read", "core": "not measured: x"}
        lines = [line for line in cr.base_lines(["formats", "core"], notes, True) if line]
        self.assertEqual(len(lines), 2)
        self.assertIn("formats (the list of the nightly runs could not be read)", lines[0])
        self.assertIn("No base for: core.", lines[1])
        self.assertEqual(cr.base_lines([], notes, True), [])

    def test_the_report_carries_the_line_also_when_no_component_has_a_base(self):
        d = Path(tempfile.mkdtemp())
        (d / "cov-formats").mkdir()
        (d / "cov-formats" / "lcov.info").write_text(LCOV)
        (d / "cov-formats" / "baseline.txt").write_text("not measured: formats changed between ...\n")
        (d / "plan.json").write_text(json.dumps({"include": [{"component": "formats"}], "reason": ""}))
        args = argparse.Namespace(dir=str(d), plan=str(d / "plan.json"), base="a", head="b", out=str(d / "c.md"), json=None)
        with patch.object(cr, "changed_ranges", lambda *_: {}), patch.object(cr, "changed_files", lambda *_: []), \
                redirect_stdout(io.StringIO()):
            cr.report(args)
        text = (d / "c.md").read_text()
        self.assertIn("No base for: formats. For these a drop", text)
        self.assertIn("`ci:coverage-base`", text)

    def test_a_failed_base_still_counts_as_a_nightly_baseline_so_the_gate_enforces(self):
        self.assertTrue(cr.has_nightly_baseline({"base failed: the list of the nightly runs could not be read"}))



class JobsTests(unittest.TestCase):
    """How the plan puts components into measure jobs (.fork/coverage-jobs.toml)."""
    CFG = {"small_seconds": 60, "alone": ["window-layer"],
           "measure_seconds": {"formats": 1100, "core": 110, "window-layer": 45, "gfx": 33, "log": 2, "assets": 1}}

    @staticmethod
    def entries(*names):
        return [{"component": n, "name": f"Coverage: {n}", "args": f"-p {n}", "cache": f"c-{n}"} for n in names]

    def jobs(self, *names, slots=4):
        return cr.coverage_jobs(self.entries(*names), self.CFG, slots)

    def test_the_small_components_share_one_job_that_measures_them_in_plan_order(self):
        jobs = self.jobs("log", "formats", "gfx", "assets")
        small = [j for j in jobs if j["component"] == "small components"]
        self.assertEqual(len(small), 1)
        self.assertEqual(small[0]["name"], "Coverage: small components")
        self.assertEqual(small[0]["cache"], "small")
        self.assertEqual(small[0]["parts"], [{"component": n, "args": f"-p {n}"} for n in ("log", "gfx", "assets")])
        self.assertEqual(small[0]["slots"], ["log", "gfx", "assets", ""])

    def test_a_slow_an_untimed_and_an_alone_component_keep_their_own_job_name_and_cache(self):
        jobs = {j["component"]: j for j in self.jobs("core", "new-crate", "window-layer")}
        self.assertEqual(sorted(jobs), ["core", "new-crate", "window-layer"])
        for name, job in jobs.items():
            self.assertEqual((job["name"], job["cache"]), (f"Coverage: {name}", f"c-{name}"))
            self.assertEqual(job["parts"], [{"component": name, "args": f"-p {name}"}])
            self.assertEqual(job["slots"], [name, "", "", ""])

    def test_one_small_component_alone_still_uses_the_shared_job_and_its_cache(self):
        (job,) = self.jobs("log")
        self.assertEqual((job["name"], job["cache"], job["slots"]), ("Coverage: small components", "small", ["log", "", "", ""]))

    def test_every_component_is_in_exactly_one_job_and_no_job_has_more_parts_than_slots(self):
        names = ["formats", "core", "window-layer", "gfx", "log", "assets", "new-crate"]
        jobs = self.jobs(*names, slots=2)
        self.assertEqual(sorted(p["component"] for j in jobs for p in j["parts"]), sorted(names))
        self.assertTrue(all(len(j["parts"]) <= 2 and len(j["slots"]) == 2 for j in jobs))
        self.assertEqual(sorted(j["name"] for j in jobs if j["component"] == "small components"),
                         ["Coverage: small components", "Coverage: small components 2"])
        self.assertEqual(len({j["cache"] for j in jobs}), len(jobs))

    def test_the_longest_job_starts_first_and_an_untimed_one_before_all(self):
        order = [j["component"] for j in self.jobs("log", "gfx", "core", "window-layer", "new-crate", "formats")]
        self.assertEqual(order, ["new-crate", "formats", "core", "window-layer", "small components"])

    def test_no_configuration_is_one_job_per_component(self):
        cfg = {"small_seconds": 0, "alone": [], "measure_seconds": {}}
        jobs = cr.coverage_jobs(self.entries("log", "gfx"), cfg, 3)
        self.assertEqual([j["name"] for j in jobs], ["Coverage: log", "Coverage: gfx"])

    def test_the_repository_configuration_names_only_real_components_and_groups_some(self):
        root = HERE.parents[2]
        cfg = cr.load_jobs_config(str(root))
        with open(root / ".fork/components.toml", "rb") as fh:
            components = tomllib.load(fh)["component"]
        # A component is measured under its own name or under the name of its Linux group.
        known = {c["name"] for c in components} | {c["linux_group"] for c in components if "linux_group" in c}
        stale = set(cfg["measure_seconds"]) - known
        self.assertFalse(stale, f"{stale} in .fork/coverage-jobs.toml name no component")
        self.assertGreater(cfg["small_seconds"], 0)
        self.assertTrue(set(cfg["alone"]) <= known, set(cfg["alone"]) - known)
        small = [c for c, s in cfg["measure_seconds"].items() if s <= cfg["small_seconds"] and c not in cfg["alone"]]
        self.assertGreater(len(small), 1)
        self.assertIn("window-layer", cfg["alone"])


if __name__ == "__main__":
    unittest.main()
