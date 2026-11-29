# SPDX-License-Identifier: GPL-3.0-only
"""Tests of the factory's divergence declaration (scripts/fork/port_divergence.py).

Run: python3 -I scripts/fork/tests/test_port_divergence.py
Synthetic git repositories; no cargo, no network.
"""
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import port_divergence

OVERLAY = "# fork-only paths\ncrates/fork-only/\ncrates/engine/tests/typed_fork.rs\n"


def git(cwd, *args):
    return subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", *args], cwd=cwd,
                          check=True, capture_output=True, text=True).stdout


class Repo(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        files = {".fork/overlay-paths": OVERLAY, ".fork/allowed-divergence": "README.md  # notice\n",
                 ".fork/allowed-divergence.d/old": "crates/engine-typed/src/covered.rs  # earlier\n",
                 "crates/engine-typed/src/a.rs": "pub fn a() {}\n", "crates/engine-typed/src/covered.rs": "x\n",
                 "crates/engine/tests/typed_a.rs": "#[test]\nfn t() {}\n", "crates/fork-only/x.rs": "1\n",
                 "crates/engine/tests/typed_fork.rs": "1\n"}
        for name, text in files.items():
            (self.root / name).parent.mkdir(parents=True, exist_ok=True)
            (self.root / name).write_text(text, encoding="utf-8")
        git(self.root, "init", "-q", "-b", "main")
        git(self.root, "add", "-A")
        git(self.root, "commit", "-qm", "base")
        self.base = git(self.root, "rev-parse", "HEAD").strip()

    def edit(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def declared(self, address="00a00010"):
        path = self.root / ".fork" / "allowed-divergence.d" / f"port-{address}"
        return path.read_text(encoding="utf-8") if path.exists() else None


class Declare(Repo):
    def test_a_changed_upstream_file_is_declared_once_with_its_reason(self):
        self.edit("crates/engine-typed/src/a.rs", "pub fn a() {}\n// Typed from 00a00010\npub fn b() {}\n")
        self.edit("crates/engine/tests/typed_a.rs", "#[test]\nfn t() {}\n#[test]\nfn u() {}\n")
        got = port_divergence.declare(self.root, self.base, ["00a00010"])
        self.assertEqual(got["declared"], ["crates/engine-typed/src/a.rs", "crates/engine/tests/typed_a.rs"])
        self.assertEqual(self.declared(), "crates/engine-typed/src/a.rs  # typed port of 00a00010 (porting factory)\n"
                                          "crates/engine/tests/typed_a.rs  # typed port of 00a00010 (porting factory)\n")
        again = port_divergence.declare(self.root, self.base, ["00a00010"])
        self.assertEqual(again["declared"], [])  # a rerun after a retry adds nothing twice
        self.assertEqual(self.declared().count("src/a.rs"), 1)

    def test_a_new_file_goes_to_the_overlay_and_a_covered_file_is_left_alone(self):
        self.edit("crates/engine-typed/src/new_part.rs", "pub fn n() {}\n")
        self.edit("crates/engine-typed/src/covered.rs", "y\n")
        self.edit("crates/fork-only/x.rs", "2\n")
        self.edit("crates/engine/tests/typed_fork.rs", "2\n")
        got = port_divergence.declare(self.root, self.base, ["00a00010"])
        self.assertEqual((got["declared"], got["overlay"]), ([], ["crates/engine-typed/src/new_part.rs"]))
        self.assertIsNone(self.declared())
        overlay = (self.root / ".fork" / "overlay-paths").read_text(encoding="utf-8")
        self.assertTrue(overlay.endswith("crates/engine-typed/src/new_part.rs  # typed port of 00a00010 "
                                         "(porting factory)\n"))
        self.assertEqual(port_divergence.declare(self.root, self.base, ["00a00010"])["overlay"], [])

    def test_committed_changes_count_and_the_lists_themselves_are_never_declared(self):
        self.edit("crates/engine-typed/src/a.rs", "changed\n")
        git(self.root, "commit", "-qam", "attempt")
        got = port_divergence.declare(self.root, self.base, ["0x00a0_0010"])
        self.assertEqual(got["declared"], ["crates/engine-typed/src/a.rs"])
        got = port_divergence.declare(self.root, self.base, ["00a00010"])
        self.assertEqual(got, {"declared": [], "overlay": [], "file": ".fork/allowed-divergence.d/port-00a00010"})

    def test_a_renamed_file_is_declared_as_the_new_file_it_is(self):
        git(self.root, "mv", "crates/engine-typed/src/a.rs", "crates/engine-typed/src/b.rs")
        git(self.root, "commit", "-qm", "rename")
        got = port_divergence.declare(self.root, self.base, ["00a00010"])
        self.assertEqual(got["overlay"], ["crates/engine-typed/src/b.rs"])

    def test_several_addresses_name_one_file_after_the_first(self):
        self.edit("crates/engine-typed/src/a.rs", "changed\n")
        got = port_divergence.declare(self.root, self.base, ["00a00020", "00a00010"])
        self.assertEqual(got["file"], ".fork/allowed-divergence.d/port-00a00010")
        self.assertIn("typed port of 00a00010, 00a00020", self.declared())

    def test_an_overlay_without_a_final_newline_gets_one_before_the_new_line(self):
        (self.root / ".fork" / "overlay-paths").write_text("crates/fork-only/", encoding="utf-8")
        git(self.root, "commit", "-qam", "no newline")
        base = git(self.root, "rev-parse", "HEAD").strip()
        self.edit("crates/engine-typed/src/n.rs", "1\n")
        port_divergence.declare(self.root, base, ["00a00010"])
        self.assertEqual((self.root / ".fork" / "overlay-paths").read_text(encoding="utf-8").splitlines()[:2],
                         ["crates/fork-only/", "crates/engine-typed/src/n.rs  # typed port of 00a00010 (porting factory)"])

    def test_a_missing_list_is_no_entry(self):
        (self.root / ".fork" / "allowed-divergence").unlink()
        self.edit("crates/engine-typed/src/a.rs", "changed\n")
        self.assertEqual(port_divergence.declare(self.root, self.base, ["00a00010"])["declared"],
                         ["crates/engine-typed/src/a.rs"])

    def test_only_the_files_the_worker_commits_are_declared(self):
        self.edit("crates/engine-typed/src/a.rs", "changed\n")
        self.edit("notes.partial", "stray\n")
        got = port_divergence.declare(self.root, self.base, ["00a00010"], only=["crates/engine-typed/src/a.rs"])
        self.assertEqual((got["declared"], got["overlay"]), (["crates/engine-typed/src/a.rs"], []))

    def test_bad_input_is_an_error(self):
        with self.assertRaises(ValueError):
            port_divergence.declare(self.root, self.base, [])
        with self.assertRaises(ValueError):
            port_divergence.declare(self.root, self.base, ["xyz"])
        with self.assertRaises(ValueError):
            port_divergence.declare(self.root, "no-such-ref", ["00a00010"])


class Command(Repo):
    def test_the_command_prints_what_it_declared(self):
        self.edit("crates/engine-typed/src/a.rs", "changed\n")
        out = io.StringIO()
        code = port_divergence.main([str(self.root), "--address", "00a00010", "--base", self.base], out=out)
        self.assertEqual((code, json.loads(out.getvalue())["declared"]), (0, ["crates/engine-typed/src/a.rs"]))
        err = io.StringIO()
        self.assertEqual(port_divergence.main([str(self.root), "--address", "bad"], out=err), 2)

    def test_the_script_runs_as_a_command(self):
        done = subprocess.run([sys.executable, "-I", str(HERE.parent / "port_divergence.py"), str(self.root),
                               "--address", "00a00010", "--base", self.base], capture_output=True, text=True,
                              check=False)
        self.assertEqual((done.returncode, json.loads(done.stdout)["declared"]), (0, []))


if __name__ == "__main__":
    unittest.main()
