# SPDX-License-Identifier: GPL-3.0-only
"""Tests of preflight.py: the commit rule, which checks a change reaches, the restored ledger and the runner's lines."""
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import preflight as pf  # noqa: E402


def git(repo, *args):
    env = dict(os.environ, GIT_AUTHOR_NAME="A", GIT_AUTHOR_EMAIL="a@example.org",
               GIT_COMMITTER_NAME="A", GIT_COMMITTER_EMAIL="a@example.org")
    return subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True, text=True, env=env).stdout


class Repo(unittest.TestCase):
    """A scratch repository with a base commit and a branch on it."""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.repo = Path(self.dir.name)
        git(self.repo, "init", "-q", "-b", "fork")
        (self.repo / "a.txt").write_text("a\n")
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "--no-verify", "-m", "chore: base")
        self.base = git(self.repo, "rev-parse", "HEAD").strip()

    def tearDown(self):
        self.dir.cleanup()

    def commit(self, message, name="b.txt"):
        (self.repo / name).write_text(message)
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "--no-verify", "-m", message)

    def ctx(self, title=""):
        changed = pf.changed_files(self.repo, self.base, "HEAD")
        return pf.Context(self.repo, self.base, "HEAD", changed, title, self.repo / ".cache", self.repo / ".tmp")


class Commits(Repo):
    def test_conventional_commits_pass_and_others_are_named(self):
        self.commit("fix(engine): a thing")
        self.commit("did stuff", "c.txt")
        r = pf.check_commits(self.ctx())
        self.assertEqual(r.status, "FAIL")
        self.assertIn("did stuff", r.output)
        self.assertNotIn("a thing", r.output)

    def test_merge_and_release_subjects_are_exempt(self):
        self.commit("Merge remote-tracking branch 'origin/fork' into x")
        self.commit("chore(main): release 1.2.3", "c.txt")
        self.assertEqual(pf.check_commits(self.ctx()).status, "PASS")

    def test_a_title_that_is_not_conventional_fails(self):
        self.commit("feat(gfx): one")
        self.assertEqual(pf.check_commits(self.ctx(title="feat(gfx): one")).status, "PASS")
        r = pf.check_commits(self.ctx(title="Add things"))
        self.assertEqual(r.status, "FAIL")
        self.assertIn("title: Add things", r.output)

    def test_no_commits_is_a_skip(self):
        self.assertEqual(pf.check_commits(self.ctx()).status, "SKIP")


class Reach(Repo):
    def test_the_self_tests_run_only_for_scripts_and_the_forks_tables(self):
        self.commit("docs: x", "docs.md")
        self.assertEqual(pf.check_self_tests(self.ctx()).status, "SKIP")
        for path in ("scripts/fork/x.py", ".fork/components.toml", "Cargo.lock", "crates/k/Cargo.toml"):
            self.assertTrue(pf.SCRIPT_PATHS.search(path), path)
        self.assertFalse(pf.SCRIPT_PATHS.search("crates/k/src/lib.rs"))

    def test_the_test_files_a_change_reaches(self):
        sources = {
            "test_components.py": "import components\nFIXTURE = 'Cargo.lock'\n",
            "test_layout_gate.py": "import layout_gate as lg\n",
            "test_setup.py": "SCRIPT = ROOT / 'scripts/fork/setup-repo.sh'\n",
            "test_other.py": "nothing\n",
        }
        self.assertEqual(pf.reached_tests(["scripts/fork/components.py"], sources), ["test_components.py"])
        self.assertEqual(pf.reached_tests(["Cargo.lock"], sources), ["test_components.py"])
        self.assertEqual(pf.reached_tests(["scripts/fork/setup-repo.sh"], sources), ["test_setup.py"])
        self.assertEqual(pf.reached_tests(["scripts/fork/tests/test_other.py"], sources), ["test_other.py"])
        self.assertEqual(pf.reached_tests(["docs/fork/CI.md"], sources), [])

    def test_fmt_checks_the_changed_files_of_members_by_their_edition(self):
        for f in ("crates/a/src/lib.rs", "crates/a/b/src/lib.rs", "vendor/x/src/lib.rs", "crates/a/README.md"):
            (self.repo / f).parent.mkdir(parents=True, exist_ok=True)
            (self.repo / f).write_text("x")
        packages = [
            {"manifest_path": str(self.repo / "crates/a/Cargo.toml"), "edition": "2021"},
            {"manifest_path": str(self.repo / "crates/a/b/Cargo.toml"), "edition": "2024"},
        ]
        changed = ["crates/a/src/lib.rs", "crates/a/b/src/lib.rs", "vendor/x/src/lib.rs", "crates/a/README.md",
                   "crates/a/src/gone.rs"]
        self.assertEqual(pf.fmt_groups(self.repo, changed, packages),
                         {"2021": ["crates/a/src/lib.rs"], "2024": ["crates/a/b/src/lib.rs"]})

    def test_the_census_and_dependency_checks_need_their_files(self):
        self.commit("docs: x", "docs.md")
        self.assertEqual(pf.check_census(self.ctx()).status, "SKIP")
        self.assertEqual(pf.check_deny(self.ctx()).status, "SKIP")
        self.assertTrue(pf.CENSUS_PATHS.search("research/component-census/components.tsv"))
        self.assertFalse(pf.CENSUS_PATHS.search("docs/fork/COMPONENT-CENSUS.md"))
        self.assertTrue(pf.DEPENDENCY_PATHS.search("crates/x/Cargo.toml"))

    def test_a_generated_coverage_report_in_the_change_fails(self):
        (self.repo / "docs/fork/coverage").mkdir(parents=True)
        self.commit("docs: report", "docs/fork/coverage/tally.svg")
        r = pf.check_generated_reports(self.ctx())
        self.assertEqual(r.status, "FAIL")
        self.assertIn("docs/fork/coverage/tally.svg", r.output)

    def test_a_carried_census_or_inventory_fails(self):
        (self.repo / "docs/fork").mkdir(parents=True)
        self.commit("docs: census", "docs/fork/COMPONENT-CENSUS.md")
        self.commit("docs: inventory", "docs/fork/EXTENDER-MOVE-INVENTORY.md")
        r = pf.check_generated_reports(self.ctx())
        self.assertEqual(r.status, "FAIL")
        self.assertIn("docs/fork/COMPONENT-CENSUS.md", r.output)
        self.assertIn("docs/fork/EXTENDER-MOVE-INVENTORY.md", r.output)


class FrozenLists(Repo):
    def test_a_new_line_in_a_frozen_list_fails_and_a_removed_line_or_a_file_of_the_folder_passes(self):
        (self.repo / ".fork/overlay-paths.d").mkdir(parents=True)
        (self.repo / ".fork/overlay-paths").write_text("a/\nb/\n")
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "--no-verify", "-m", "chore: lists")
        self.base = git(self.repo, "rev-parse", "HEAD").strip()
        self.assertEqual(pf.check_frozen_lists(self.ctx()).status, "SKIP")
        (self.repo / ".fork/overlay-paths").write_text("b/\n")
        (self.repo / ".fork/overlay-paths.d/new-thing").write_text("crates/new-thing/\n")
        git(self.repo, "add", ".")
        git(self.repo, "commit", "-q", "--no-verify", "-m", "feat: new thing")
        self.assertEqual(pf.check_frozen_lists(self.ctx()).status, "PASS")
        (self.repo / ".fork/overlay-paths").write_text("b/\ncrates/other/\n")
        git(self.repo, "commit", "-qa", "--no-verify", "-m", "feat: other")
        r = pf.check_frozen_lists(self.ctx())
        self.assertEqual(r.status, "FAIL")
        self.assertIn("crates/other/", r.output)
        self.assertIn(".fork/overlay-paths.d/<topic>", r.output)


class Cache(Repo):
    def test_a_pass_is_kept_for_the_same_inputs_and_dropped_when_they_change(self):
        runs = []

        def counted(_):
            runs.append(1)
            return pf.Result("PASS")

        check = pf.Check("kept", "", counted, "", inputs=["a.txt"])
        ctx = self.ctx()
        pf.run_checks([check], ctx, 1, lambda _: None)
        lines = []
        pf.run_checks([check], ctx, 1, lines.append)
        self.assertEqual(len(runs), 1)
        self.assertIn("cached", lines[0])
        (self.repo / "a.txt").write_text("changed, not committed\n")
        pf.run_checks([check], ctx, 1, lambda _: None)
        self.assertEqual(len(runs), 2)
        (self.repo / "b.txt").write_text("another file\n")
        pf.run_checks([check], ctx, 1, lambda _: None)
        self.assertEqual(len(runs), 2, "a file outside the inputs changes nothing")
        ctx.use_cache = False
        pf.run_checks([check], ctx, 1, lambda _: None)
        self.assertEqual(len(runs), 3)

    def test_a_failure_is_never_kept(self):
        runs = []

        def failing(_):
            runs.append(1)
            return pf.Result("FAIL")

        check = pf.Check("failing", "", failing, "", inputs=["a.txt"])
        ctx = self.ctx()
        pf.run_checks([check], ctx, 1, lambda _: None)
        pf.run_checks([check], ctx, 1, lambda _: None)
        self.assertEqual(len(runs), 2)

    def test_untracked_files_count_only_when_the_check_reads_them(self):
        ctx = self.ctx()
        tracked = pf.Check("t", "", None, "", inputs=["."])
        reads_all = pf.Check("u", "", None, "", inputs=["."], untracked=True)
        before = (pf.input_key(ctx, tracked), pf.input_key(ctx, reads_all))
        (self.repo / "new.txt").write_text("untracked\n")
        self.assertEqual(pf.input_key(ctx, tracked), before[0])
        self.assertNotEqual(pf.input_key(ctx, reads_all), before[1])


class PullRequest(unittest.TestCase):
    def test_ci_checks_map_to_the_preflight_checks_that_run_them(self):
        self.assertEqual(pf.preflight_for("Verify sync")[0], ["verify-sync"])
        self.assertEqual(pf.preflight_for("Build / Plan components")[0], ["components"])
        checks, other = pf.preflight_for("Build / Format and Clippy (whole workspace)")
        self.assertEqual(checks, ["fmt"])
        self.assertIn("cargo clippy", other)
        self.assertIn("cargo clippy", pf.preflight_for("Build / Clippy (Windows crates)")[1])
        self.assertEqual(pf.preflight_for("Build / Component: repo-checks (Linux)")[0], ["hygiene-test"])
        self.assertIn("data-gates", pf.preflight_for("Repository checks")[0])
        self.assertEqual(pf.preflight_for("Build / Component: play (Linux)")[0], [])
        self.assertIn("not mapped", pf.preflight_for("Something new")[1])

    def test_every_mapped_name_is_a_preflight_check(self):
        names = {c.name for c in pf.CHECKS}
        for _, checks, _ in pf.CI_TO_PREFLIGHT:
            self.assertTrue(set(checks) <= names, checks)


class Restore(unittest.TestCase):
    def test_a_rewritten_file_gets_its_bytes_back(self):
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "LEDGER.md"
            f.write_bytes(b"mine\r\n")

            def body():
                f.write_text("generated\n")
                return pf.Result("PASS")

            self.assertEqual(pf.with_file_restored(f, body).status, "PASS")
            self.assertEqual(f.read_bytes(), b"mine\r\n")

    def test_the_file_comes_back_when_the_body_raises(self):
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "LEDGER.md"
            f.write_text("mine")

            def body():
                f.write_text("half")
                raise RuntimeError("stop")

            with self.assertRaises(RuntimeError):
                pf.with_file_restored(f, body)
            self.assertEqual(f.read_text(), "mine")


class Runner(unittest.TestCase):
    def test_one_line_per_check_with_the_fix_and_the_end_of_a_failure(self):
        checks = [
            pf.Check("good", "", lambda c: pf.Result("PASS"), "nothing"),
            pf.Check("bad", "", lambda c: pf.Result("FAIL", "exited 1", "line 1\nthe error\n"), "do this"),
            pf.Check("skipped", "", lambda c: pf.Result("SKIP", "not reached"), "", cargo=True),
            pf.Check("broken", "", lambda c: 1 / 0, "repair it", cargo=True),
        ]
        lines = []
        results = pf.run_checks(checks, None, 2, lines.append)
        self.assertEqual({n: r.status for n, r in results.items()},
                         {"good": "PASS", "bad": "FAIL", "skipped": "SKIP", "broken": "FAIL"})
        self.assertEqual(len(lines), 4)
        bad = next(l for l in lines if " bad " in l)
        self.assertIn("fix: do this", bad)
        self.assertIn("| the error", bad)
        self.assertIn("the check itself failed", next(l for l in lines if " broken " in l))

    def test_the_cargo_checks_run_one_at_a_time(self):
        import threading
        import time
        busy = threading.Lock()
        clashes = []

        def cargo(_):
            if not busy.acquire(blocking=False):
                clashes.append(1)
                return pf.Result("FAIL")
            time.sleep(0.05)
            busy.release()
            return pf.Result("PASS")

        checks = [pf.Check(f"c{i}", "", cargo, "", cargo=True) for i in range(4)]
        pf.run_checks(checks, None, 8, lambda _: None)
        self.assertEqual(clashes, [])

    def test_every_check_has_a_fix_and_a_unique_name(self):
        names = [c.name for c in pf.CHECKS]
        self.assertEqual(len(names), len(set(names)))
        self.assertTrue(all(c.fix for c in pf.CHECKS))

    def test_the_checkout_is_the_work_tree_around_the_working_directory(self):
        with tempfile.TemporaryDirectory() as d:
            other = Path(d)
            git(other, "init", "-q")
            self.assertEqual(pf.checkout(other), pf.ROOT)  # not the fork's tree: the script's own
            (other / "scripts/fork").mkdir(parents=True)
            (other / "scripts/fork/verify-sync.sh").write_text("")
            (other / "sub").mkdir()
            self.assertEqual(pf.checkout(other / "sub").resolve(), other.resolve())

    def test_the_hygiene_guard_pin_is_found_in_the_pipeline(self):
        text = (pf.ROOT / ".github/workflows/fork-ci.yml").read_text(encoding="utf-8")
        self.assertRegex(text, r"repository-hygiene-guard\.yml@[0-9a-f]{40}")


if __name__ == "__main__":
    unittest.main()
