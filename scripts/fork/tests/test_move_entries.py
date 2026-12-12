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

    def test_a_topic_that_is_no_file_name_is_refused(self):
        with self.assertRaises(SystemExit):
            move_entries.move(".", "Bad Name", "fork")


if __name__ == "__main__":
    unittest.main()
