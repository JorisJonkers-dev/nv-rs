# SPDX-License-Identifier: GPL-3.0-only
"""Tests of move_entries.py on a scratch repository: a branch's overlay lines move to a file of their own and the files
the bot writes go back to the base's."""
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import move_entries  # noqa: E402


def git(root, *args):
    return subprocess.run(["git", "-C", str(root), "-c", "user.name=t", "-c", "user.email=t@e", *args], check=True,
                          capture_output=True, text=True).stdout


class Move(unittest.TestCase):
    def test_added_lines_move_and_generated_files_go_back(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            git(root, "init", "-q", "-b", "fork")
            (root / ".fork").mkdir()
            (root / ".fork/overlay-paths").write_text("# old\n.fork/\ncrates/gone/\n")
            (root / ".fork/capabilities.json").write_text("{}\n")
            git(root, "add", "-A")
            git(root, "commit", "-qm", "base")
            git(root, "checkout", "-qb", "feature")
            (root / ".fork/overlay-paths").write_text("# old\n.fork/\ncrates/new/  # a crate\ndocs/new.md\n")
            (root / ".fork/capabilities.json").write_text('{"mine": 1}\n')
            git(root, "commit", "-qam", "feature")
            done = move_entries.move(root, "new-thing", "fork")
            self.assertEqual(len(done), 2, done)
            # The removed line stays removed, the added ones are in the topic's file, in their order.
            self.assertEqual((root / ".fork/overlay-paths").read_text(), "# old\n.fork/\n")
            self.assertEqual((root / ".fork/overlay-paths.d/new-thing").read_text(), "crates/new/  # a crate\ndocs/new.md\n")
            self.assertEqual((root / ".fork/capabilities.json").read_text(), "{}\n")
            git(root, "add", "-A")
            git(root, "commit", "-qm", "moved")
            self.assertEqual(move_entries.move(root, "new-thing", "fork"), ["nothing to move"])

    def test_a_line_the_branch_adds_again_moves_with_every_copy(self):
        """A comment the base list already has, added twice more by the branch (#1358's import): the base keeps its
        one copy and the topic's file gets both of the branch's, in their places."""
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            git(root, "init", "-q", "-b", "fork")
            (root / ".fork").mkdir()
            (root / ".fork/overlay-paths").write_text("# old\n# --- imported\n.fork/\n")
            git(root, "add", "-A")
            git(root, "commit", "-qm", "base")
            git(root, "checkout", "-qb", "feature")
            added = "# --- imported\ncrates/a/\n# --- imported\ncrates/b/\ncrates/a/\n"
            (root / ".fork/overlay-paths").write_text("# old\n# --- imported\n.fork/\n" + added)
            git(root, "commit", "-qam", "feature")
            move_entries.move(root, "imported", "fork")
            self.assertEqual((root / ".fork/overlay-paths").read_text(), "# old\n# --- imported\n.fork/\n")
            self.assertEqual((root / ".fork/overlay-paths.d/imported").read_text(), added)
            git(root, "add", "-A")
            git(root, "commit", "-qm", "moved")
            self.assertEqual(move_entries.move(root, "imported", "fork"), ["nothing to move"])
            self.assertEqual((root / ".fork/overlay-paths.d/imported").read_text(), added)

    def test_the_shared_fixture_merges_as_fork_tables_does(self):
        d = Path(__file__).resolve().parent / "fixtures/tables"
        frags = [(n, (d / n).read_text()) for n in ("a.tsv", "b.tsv")]
        self.assertEqual(move_entries.merge((d / "base.tsv").read_text(), frags), (d / "expected.tsv").read_text())

    def test_a_branchs_table_rows_move_to_fragments_and_merge_back_to_the_same_view(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            git(root, "init", "-q", "-b", "fork")
            ini = root / move_entries.GAME_INI
            ini.parent.mkdir(parents=True)
            ini.write_text("# t\nS\ta\t1\tA\nS\tb\t1\tB\n")
            settings = root / move_entries.SETTINGS
            settings.parent.mkdir(parents=True)
            settings.write_text('const PLAIN: [(&str, &str, &str); 1] = [\n    ("a", "A", "Text."),\n];\n')
            fixes = root / move_entries.FIXES
            fixes.parent.mkdir(parents=True, exist_ok=True)
            fixes.write_text("pub static FIXES: &[Fix] = &[\n    ONE,\n];\n")
            (root / move_entries.FORK_FIXES).write_text("pub const PLACED: &[(&str, Fix)] = &[\n];\n")
            git(root, "add", "-A")
            git(root, "commit", "-qm", "base")
            git(root, "checkout", "-qb", "feature")
            ini.write_text("# t\nS\ta\t1\tA\nS\tn\t1\tN\nS\tb\t1\tB changed\n")
            settings.write_text('const PLAIN: [(&str, &str, &str); 2] = [\n    ("a", "A", "Text."),\n'
                                '    ("n", "New \\"one\\"", "Its text."),\n];\n')
            fixes.write_text("pub static FIXES: &[Fix] = &[\n    ONE,\n    crate::two::FIX,\n];\n")
            git(root, "commit", "-qam", "feature")
            done = move_entries.move(root, "new-fix", "fork", tables_only=True)
            self.assertEqual(len(done), 3, done)
            self.assertEqual(ini.read_text(), "# t\nS\ta\t1\tA\nS\tb\t1\tB\n")
            frag = (root / move_entries.GAME_INI_D / "new-fix.tsv").read_text()
            self.assertEqual(move_entries.merge(ini.read_text(), [("new-fix.tsv", frag)]),
                             "# t\nS\ta\t1\tA\nS\tn\t1\tN\nS\tb\t1\tB changed\n")
            self.assertIn("const PLAIN: [(&str, &str, &str); 1] = [", settings.read_text())
            self.assertIn('n\tNew "one"\tIts text.\n', (root / move_entries.PLAIN_D / "new-fix.tsv").read_text())
            self.assertEqual(fixes.read_text(), "pub static FIXES: &[Fix] = &[\n    ONE,\n];\n")
            self.assertIn("    (ONE.name, crate::two::FIX),\n", (root / move_entries.FORK_FIXES).read_text())
            git(root, "add", "-A")
            git(root, "commit", "-qm", "moved")
            self.assertEqual(move_entries.move(root, "new-fix", "fork", tables_only=True), ["nothing to move"])

    def test_a_topic_that_is_no_file_name_is_refused(self):
        with self.assertRaises(SystemExit):
            move_entries.move(".", "Bad Name", "fork")


if __name__ == "__main__":
    unittest.main()
