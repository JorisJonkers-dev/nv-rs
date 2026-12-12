# SPDX-License-Identifier: GPL-3.0-only
"""Tests of fixes_doc.py: docs/FIXES.md is the index docs/fixes/ gives, and a whole fixes document splits into one
file per section and back."""
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import fixes_doc  # noqa: E402

DOC = """# The fixes preset

Intro, see [ADR](adr/0001.md) and [web](https://example.org).

## Choosing

Text.

### A fix

```
# not a heading
```

#### A part

More.
"""


class FixesDoc(unittest.TestCase):
    def test_the_repositorys_index_is_current(self):
        self.assertEqual(fixes_doc.main(["--check"]), 0, "run python3 -I scripts/fork/fixes_doc.py")

    def test_a_document_splits_by_section_and_back(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            fixes_doc.split(root, DOC)
            names = [p.name for p in fixes_doc.files(root)]
            self.assertEqual(names, ["0100-the-fixes-preset.md", "0200-choosing.md", "0300-a-fix.md"])
            joined = "".join(p.read_text() for p in fixes_doc.files(root))
            self.assertEqual(joined, DOC.replace("](adr/", "](../adr/"))
            index = fixes_doc.index(root)
            for heading in ("# The fixes preset", "## Choosing", "### A fix", "#### A part"):
                self.assertIn(heading + "\n", index)
            self.assertIn("[fixes/0300-a-fix.md](fixes/0300-a-fix.md)", index)
            self.assertNotIn("# not a heading\n\n[", index)

    def test_a_branchs_new_section_gets_a_number_between_its_neighbours_and_a_second_run_changes_nothing(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            fixes_doc.split(root, DOC)
            branch = DOC.replace("### A fix", "### New one\n\nNew.\n\n### A fix").replace("Text.", "Text, changed.")
            done = fixes_doc.split(root, branch)
            self.assertEqual(len(done), 2, done)
            self.assertIn("0250-new-one.md", [p.name for p in fixes_doc.files(root)])
            self.assertIn("Text, changed.", (root / "docs/fixes/0200-choosing.md").read_text())
            self.assertEqual(fixes_doc.split(root, branch), [])


if __name__ == "__main__":
    unittest.main()
