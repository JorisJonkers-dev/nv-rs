"""Tests of the files the Progress pictures workflow (fork-progress.yml) regenerates and commits (no YAML dependency,
no cargo).

Run: python3 -I -m unittest discover -s scripts/fork/tests -v
"""
import fnmatch
import posixpath
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
WORKFLOW = (ROOT / ".github/workflows/fork-progress.yml").read_text(encoding="utf-8")


def job(name):
    """The lines of one job, from its id to the next job."""
    found = re.search(r"^  " + name + r":\n(?P<body>(?:^    .*\n|^      .*\n|^ *\n)*)", WORKFLOW, re.M)
    return found.group("body") if found else ""


def progress_files():
    """The paths in the PROGRESS_FILES list: the only files the bot may commit."""
    block = WORKFLOW.split("PROGRESS_FILES: >-", 1)[1].split("\njobs:", 1)[0]
    return [line.strip() for line in block.splitlines() if line.strip() and not line.strip().startswith("#")]


def upload_paths():
    """The path patterns of the count job's artifact upload (a single value or a block)."""
    body = re.search(r"^      - uses: actions/upload-artifact@[^\n]*\n(?P<body>(?:^        .*\n|^\s*\n)*)",
                     job("count"), re.M).group("body")
    single = re.search(r"^          path: (\S.*)$", body, re.M)
    if single and single.group(1) not in ("|", ">-"):
        return [single.group(1)]
    block = re.search(r"^          path: \|\n(?P<paths>(?:^            .*\n)+)", body, re.M)
    return [line.strip() for line in block.group("paths").splitlines()]


def artifact_root(patterns):
    """The folder upload-artifact makes the artifact's root: the common folder of the patterns' fixed parts."""
    folders = [posixpath.dirname(p.split("*", 1)[0]) if "*" in p else posixpath.dirname(p) for p in patterns]
    return posixpath.commonpath(folders) or "."


def copied_from(path):
    """Where the commit job reads `path` inside the downloaded artifact, from its `cp` line."""
    line = re.search(r'^ *cp "\$RUNNER_TEMP/progress-files/(?P<src>.+)" "\$f"$', job("commit"), re.M).group("src")
    if line == '$(basename "$f")':
        return posixpath.basename(path)
    if line == "$f":
        return path
    prefix = re.fullmatch(r"\$\{f#(?P<prefix>[^}]+)\}", line)
    if prefix:
        cut = prefix.group("prefix")
        return path[len(cut):] if path.startswith(cut) else path
    raise AssertionError(f"unrecognised copy source: {line}")


class ProgressWorkflowTests(unittest.TestCase):
    def test_the_bot_may_commit_the_function_ledger(self):
        self.assertIn("docs/LEDGER.md", progress_files())

    def test_the_count_job_keeps_the_ledgers_rewrite(self):
        self.assertNotIn("git checkout -- docs/LEDGER.md", job("count"))

    def test_every_file_the_bot_commits_is_uploaded(self):
        patterns = upload_paths()
        for path in progress_files():
            with self.subTest(path=path):
                self.assertTrue(any(fnmatch.fnmatch(path, p) for p in patterns), patterns)

    def test_the_capabilities_file_and_the_stored_graph_are_written_before_the_counts_and_uploaded(self):
        count = job("count")
        caps = count.index("capabilities --out .fork/capabilities.json")
        self.assertLess(caps, count.index('"${tool[@]}" generate'))  # the generator reads the capabilities file
        self.assertIn("components.py fixture --write", count)
        for path in (".fork/capabilities.json", "scripts/fork/tests/fixtures/workspace-graph.json"):
            self.assertIn(path, progress_files())
        # .fork/ is a hidden folder, which upload-artifact leaves out unless told.
        self.assertIn("include-hidden-files: true", count)

    def test_the_commit_job_reads_each_file_where_the_artifact_puts_it(self):
        root = artifact_root(upload_paths())
        for path in progress_files():
            with self.subTest(path=path):
                self.assertEqual(copied_from(path), posixpath.relpath(path, root))


if __name__ == "__main__":
    unittest.main()
