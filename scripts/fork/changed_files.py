#!/usr/bin/env python3
"""What a pull request or a push to fork changes, for the `changes` job of fork-ci.yml.

  python3 -I scripts/fork/changed_files.py --base "$BASE" --head "$HEAD" [--pr-head "$PR_HEAD"] >>"$GITHUB_OUTPUT"

Prints `key=value` lines:
- code: run the Rust builds (fork-build.yml; its plan, components.py, picks the components). Every file under
  crates/ counts, the fork's own crates and test files included: they are built and tested like upstream's. Outside
  crates/, documentation and the fork's own files (.fork/overlay-paths, .fork/overlay-paths.d/) do not count; the
  files that steer the builds count when they are modified, renamed or deleted.
- native: run the macOS job's checks (it is still gated by the label ci:all-os): anything but documentation.
- census: the change touches the census tool (research/component-census/).
- carried: the generated reports the change itself carries (a pull request must not; the bot writes them on fork).
- deps: the change touches Cargo.lock, a Cargo.toml or deny.toml, so cargo-deny's advisories block it; on other pull
  requests a new advisory is a warning (it names the dependency tree, not the change).
Stdlib only.
"""
import argparse
import glob
import os
import re
import subprocess
import sys

STEERING = re.compile(r"^(\.fork/(linux-ok\.txt|components\.toml)|\.github/workflows/fork-build\.yml|scripts/fork/(linux_probe|components|libtest_summary|clippy_annotations|test_archive)\.py|scripts/fork/run-component\.sh)$")
DOCS = re.compile(r"^(docs/|LICENSE$|.*\.md$)")
DEPS = re.compile(r"^(Cargo\.lock|deny\.toml|(.*/)?Cargo\.toml)$")
GENERATED = ("docs/fork/COMPONENT-CENSUS.md", "docs/fork/EXTENDER-MOVE-INVENTORY.md",
             ".fork/capabilities.json", "scripts/fork/tests/fixtures/workspace-graph.json")


def read_overlay(root="."):
    """The fork's own paths: the old list and one file per topic in .fork/overlay-paths.d/."""
    lists = [os.path.join(root, ".fork/overlay-paths")] + sorted(glob.glob(os.path.join(root, ".fork/overlay-paths.d/*")))
    out = []
    for p in lists:
        if os.path.isfile(p):
            with open(p, encoding="utf-8") as fh:
                out += [l.split("#")[0].strip() for l in fh]
    return [o for o in out if o]


def fork_owned(f, overlay):
    return any(f == o or (o.endswith("/") and f.startswith(o)) for o in overlay)


def code_files(changed, modified, overlay):
    """The files that make the builds run. changed: added/copied/deleted/modified/renamed/type-changed files;
    modified: modified/deleted/renamed ones (a newly added steering file cannot change what an earlier run verified)."""
    code = [f for f in changed if not DOCS.match(f) and (f.startswith("crates/") or not fork_owned(f, overlay))]
    return code + [f for f in modified if STEERING.match(f) and f not in code]


def outputs(changed, modified, own, overlay):
    """{key: value} for $GITHUB_OUTPUT. own: what the pull request itself changes against the current fork."""
    return {
        "code": "true" if code_files(changed, modified, overlay) else "false",
        "native": "true" if any(not DOCS.match(f) for f in changed) else "false",
        "census": "true" if any(f.startswith("research/component-census/") for f in own) else "false",
        "carried": " ".join(f for f in own if f in GENERATED),
        "deps": "true" if any(DEPS.match(f) for f in changed) else "false",
    }


def git_names(*args):
    out = subprocess.run(["git", "diff", "--name-only", *args], capture_output=True, text=True, check=True).stdout
    return [f for f in out.splitlines() if f]


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--base", required=True)
    ap.add_argument("--head", required=True)
    ap.add_argument("--pr-head", default="", help="set on a pull request: HEAD is then the merge commit")
    a = ap.parse_args(argv)
    rng = a.base + "..." + a.head
    changed = git_names("--diff-filter=ACDMRT", rng)
    modified = git_names("--diff-filter=MDR", rng)
    # What the pull request itself changes against the current fork: HEAD is the merge commit and its first parent the
    # fork commit it merged into, so a file other pull requests or the bots changed on fork since BASE is not counted,
    # also when the branch has merged fork in since.
    own = git_names("--diff-filter=ACDMRT", a.head + "^1", a.head) if a.pr_head else changed
    overlay = read_overlay()
    code = code_files(changed, modified, overlay)
    print("code files:", ", ".join(code[:10]) or "none", file=sys.stderr)
    for k, v in outputs(changed, modified, own, overlay).items():
        print(f"{k}={v}")


if __name__ == "__main__":
    main()
