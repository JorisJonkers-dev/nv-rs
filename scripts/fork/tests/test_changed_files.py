"""Tests of scripts/fork/changed_files.py: which changes make fork-ci.yml run the Rust builds.

Run: python3 -I -m unittest discover -s scripts/fork/tests -v
"""
import contextlib
import io
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

FORK = Path(__file__).resolve().parents[1]
ROOT = FORK.parents[1]
sys.path.insert(0, str(FORK))

import changed_files  # noqa: E402

OVERLAY = ["crates/fork-window/", "crates/d3dx-tex/src/fork_modern_dds.rs", "crates/engine-core/tests/fork_seams/",
           "crates/host/tests/thread_races/", "scripts/fork/", ".fork/", "docs/fork/"]

# Pull request #1326: fork-owned test files and a fork-owned module of an upstream crate, the overlay list, docs.
PR_1326 = [
    ".fork/overlay-paths",
    "crates/d3dx-tex/src/fork_abgr_tests.rs",
    "crates/d3dx-tex/src/fork_modern_dds.rs",
    "crates/engine-core/tests/fork_seams/main.rs",
    "crates/host/tests/thread_races/main.rs",
    "docs/fork/TESTING.md",
    "scripts/fork/own_process.rs",
]


def code(changed, modified=()):
    return changed_files.outputs(changed, list(modified), changed, OVERLAY)["code"]


class CodeTests(unittest.TestCase):
    def test_fork_owned_files_under_crates_build(self):
        self.assertEqual(code(PR_1326), "true")
        self.assertEqual(changed_files.code_files(PR_1326, [], OVERLAY),
                         [f for f in PR_1326 if f.startswith("crates/")])

    def test_a_fork_owned_crate_alone_builds(self):
        self.assertEqual(code(["crates/fork-window/src/lib.rs"]), "true")
        self.assertEqual(code(["crates/host/tests/thread_races/row.rs"]), "true")

    def test_upstream_code_builds(self):
        self.assertEqual(code(["crates/engine-core/src/lib.rs"]), "true")
        self.assertEqual(code(["Cargo.lock"]), "true")

    def test_documentation_and_fork_files_outside_crates_skip(self):
        self.assertEqual(code(["docs/fork/TESTING.md", "README.md", ".fork/overlay-paths", "scripts/fork/runs.py"]), "false")
        self.assertEqual(code(["crates/engine/README.md"]), "false")
        self.assertEqual(code([]), "false")

    def test_steering_files_count_when_modified_only(self):
        self.assertEqual(code([".fork/components.toml"], modified=[".fork/components.toml"]), "true")
        self.assertEqual(code([".fork/components.toml"]), "false")

    def test_overlay_lists_in_the_topic_folder_count(self):
        with tempfile.TemporaryDirectory() as d:
            os.makedirs(os.path.join(d, ".fork/overlay-paths.d"))
            Path(d, ".fork/overlay-paths").write_text("docs/fork/\n", encoding="utf-8")
            Path(d, ".fork/overlay-paths.d/topic").write_text("# a topic\nfork-tools/  # comment\n", encoding="utf-8")
            self.assertEqual(changed_files.read_overlay(d), ["docs/fork/", "fork-tools/"])


class DepsTests(unittest.TestCase):
    def deps(self, changed):
        return changed_files.outputs(changed, [], changed, OVERLAY)["deps"]

    def test_the_lock_file_the_manifests_and_the_deny_config_count(self):
        for f in ("Cargo.lock", "Cargo.toml", "crates/host/Cargo.toml", "deny.toml", "scripts/fork/release-files/Cargo.toml"):
            with self.subTest(file=f):
                self.assertEqual(self.deps([f, "docs/x.md"]), "true")

    def test_other_changes_do_not(self):
        self.assertEqual(self.deps(["crates/host/src/lib.rs", "docs/Cargo.toml.md", "crates/host/Cargo.toml.orig"]), "false")


class GitTests(unittest.TestCase):
    """The command line on a real repository: a pull request's merge commit and a push to fork."""

    def git(self, *args):
        return subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", *args],
                              cwd=self.dir, capture_output=True, text=True, check=True).stdout.strip()

    def commit(self, files, msg):
        for f, text in files.items():
            p = Path(self.dir, f)
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text(text, encoding="utf-8")
        self.git("add", "-A")
        self.git("commit", "-q", "--no-verify", "-m", msg)
        return self.git("rev-parse", "HEAD")

    def run_cli(self, *args):
        out, cwd = io.StringIO(), os.getcwd()
        os.chdir(self.dir)
        try:
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
                changed_files.main(list(args))
        finally:
            os.chdir(cwd)
        return dict(line.split("=", 1) for line in out.getvalue().splitlines())

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = self.tmp.name
        self.git("init", "-q", "-b", "fork")
        self.base = self.commit({".fork/overlay-paths": "\n".join(OVERLAY) + "\n", "crates/host/src/lib.rs": "",
                                 "docs/fork/TESTING.md": ""}, "base")

    def tearDown(self):
        self.tmp.cleanup()

    def test_a_push_to_fork_of_fork_owned_tests_builds(self):
        head = self.commit({"crates/host/tests/thread_races/main.rs": "", "docs/fork/TESTING.md": "x"}, "tests")
        self.assertEqual(self.run_cli("--base", self.base, "--head", head)["code"], "true")

    def test_a_push_of_documentation_only_skips(self):
        head = self.commit({"docs/fork/TESTING.md": "y"}, "docs")
        self.assertEqual(self.run_cli("--base", self.base, "--head", head),
                         {"code": "false", "native": "false", "census": "false", "carried": "", "deps": "false"})

    def test_a_pull_request_merge_commit_of_fork_owned_tests_builds(self):
        self.git("switch", "-q", "-c", "topic")
        pr_head = self.commit({"crates/engine-core/tests/fork_seams/main.rs": ""}, "seams")
        self.git("switch", "-q", "fork")
        self.git("merge", "-q", "--no-ff", "-m", "merge", "topic")
        merge = self.git("rev-parse", "HEAD")
        out = self.run_cli("--base", self.base, "--head", merge, "--pr-head", pr_head)
        self.assertEqual(out["code"], "true")
        self.assertEqual(out["native"], "true")


if __name__ == "__main__":
    unittest.main()
