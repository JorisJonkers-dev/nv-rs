#!/usr/bin/env python3
"""The component plan under `python3 -I`, as the workflow runs it.

Isolated mode leaves the script's own folder off the import path, so the sibling import of test_impact that the
plan makes when a test-impact map has per-binary entries must put that folder there itself. Every other test of
components.py imports it with the folder already on the path, which is why this needs its own process.

Run with: python3 scripts/fork/tests/test_components_isolated.py
"""

import subprocess
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
FORK = HERE.parent
REPO = FORK.parent.parent

PROGRAM = r"""
import importlib.util, json, subprocess, sys, tomllib
fork, repo, fixture = sys.argv[1:4]
assert fork not in sys.path, "the test must start without the scripts folder on the path"
spec = importlib.util.spec_from_file_location("components", fork + "/components.py")
c = importlib.util.module_from_spec(spec)
spec.loader.exec_module(c)
with open(repo + "/.fork/components.toml", "rb") as fh:
    cfg = tomllib.load(fh)
# This checkout's own graph when cargo is there, else the stored one (the progress bot rewrites it on fork).
try:
    meta = c.reduce_metadata(json.loads(subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"], cwd=repo, capture_output=True, text=True,
        timeout=300, check=True).stdout))
except (OSError, subprocess.SubprocessError, ValueError):
    with open(fixture, encoding="utf-8") as fh:
        meta = json.load(fh)
m = c.Model(cfg, meta, root=repo, overlay=c.read_lists(repo + "/.fork/overlay-paths"),
            linux_ok=c.read_list(repo + "/.fork/linux-ok.txt"))
m.check()
keys = {e["key"] for e in m.impact_jobs()}
assert keys, "the model lists no measured jobs"
impact = {key: {"files": [], "binaries": {}} for key in keys}
asked = 0
for name, comp in m.comps.items():
    for job in (comp.get("job") or [None]):
        if m.job_key(name, job) in impact:
            m.impact_files(name, job, impact)
            asked += 1
assert asked, "no job reached the per-binary path"
print("ok", asked)
"""


class Isolated(unittest.TestCase):
    def test_a_per_binary_map_is_read_without_the_scripts_folder_on_the_path(self):
        out = subprocess.run(
            [sys.executable, "-I", "-c", PROGRAM, str(FORK), str(REPO), str(HERE / "fixtures" / "workspace-graph.json")],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertTrue(out.stdout.startswith("ok "), out.stdout)


if __name__ == "__main__":
    unittest.main()
