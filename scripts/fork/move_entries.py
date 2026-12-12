#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Fork-only. Moves a branch's entries to where new entries go (AGENTS.md, "Where new entries go").

    python3 -I scripts/fork/move_entries.py TOPIC [--base origin/fork]

For a branch that was started before the lists became folders, after `git merge origin/fork`:

* the lines the branch added to the frozen list `.fork/overlay-paths` move to `.fork/overlay-paths.d/TOPIC` (the list
  goes back to the base's, minus the lines the branch removed);
* the files the progress bot writes on fork (the capabilities file, the stored workspace graph, the census, the extender
  move inventory) go back to the base's version, because a pull request that carries one fails.

It changes the work tree only: read `git diff`, then commit. A second run changes nothing.
"""
import argparse
import re
import subprocess
import sys
from pathlib import Path

FROZEN = ".fork/overlay-paths"
FOLDER = ".fork/overlay-paths.d"
GENERATED = (".fork/capabilities.json", "scripts/fork/tests/fixtures/workspace-graph.json",
             "docs/fork/COMPONENT-CENSUS.md", "docs/fork/EXTENDER-MOVE-INVENTORY.md")


def git(root, *args, check=True):
    done = subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True, check=False)
    if check and done.returncode != 0:
        raise SystemExit(f"move_entries: git {' '.join(args)}: {done.stderr.strip()}")
    return done.stdout


def move(root, topic, base):
    """What was done, as lines of text."""
    root = Path(root)
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]*", topic):
        raise SystemExit("move_entries: the topic is lower case letters, digits and `-` (it names the new file)")
    fork = git(root, "merge-base", base, "HEAD").strip()
    done = []
    old = git(root, "show", f"{fork}:{FROZEN}").splitlines()
    now = (root / FROZEN).read_text(encoding="utf-8").splitlines()
    added = [line for line in now if line.strip() and line not in old]
    if added:
        kept = [line for line in now if line in old]
        (root / FROZEN).write_text("\n".join(kept) + "\n", encoding="utf-8")
        target = root / FOLDER / topic
        target.parent.mkdir(parents=True, exist_ok=True)
        have = target.read_text(encoding="utf-8") if target.exists() else ""
        target.write_text(have + "".join(line + "\n" for line in added if line + "\n" not in have), encoding="utf-8")
        done.append(f"{len(added)} line(s) moved from {FROZEN} to {FOLDER}/{topic}")
    for name in GENERATED:
        if git(root, "diff", "--name-only", fork, "--", name).strip():
            git(root, "checkout", fork, "--", name)
            done.append(f"{name} put back to the base's version (the bot writes it on fork)")
    return done or ["nothing to move"]


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("topic", help="names the new file in .fork/overlay-paths.d/ (the feature or change, e.g. asset-pool)")
    ap.add_argument("--base", default="origin/fork")
    ap.add_argument("--root", default=".")
    a = ap.parse_args(argv)
    print("\n".join(move(a.root, a.topic, a.base)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
