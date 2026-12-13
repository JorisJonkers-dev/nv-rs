#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Fork-only. The cheap checks of the fork's CI, run locally before a push (docs/fork/CI.md, "Before a push").

    preflight.py [--base REF] [--title TITLE] [--quick] [--all] [--jobs N] [--list]

Runs, against the branch's changes from `--base` (default `origin/fork`; the merge base is used), every check of
the Pipeline and PR text workflows that compiles nothing or only a small tool: the divergence check (Verify sync),
the component map and its stored workspace graph (Build / Plan components), formatting, the script self-tests,
the repository's own checks (Repository checks), the generated reports a pull request must not carry, the progress
counts and the catalogue (Progress counts), the census tool, capabilities freshness, the nvinspect hygiene test
(repo-checks), and the title, commit and attribution rules (PR text, Hygiene). Each check prints one line, PASS, FAIL
or SKIP, and a failure prints the command that fixes it and the end of its output. Exit status 1 when any fails.

`--pr N` lists pull request N's failing CI checks and the preflight check for each.
`--no-cache` runs the checks whose inputs passed before too (they are kept by a hash of their inputs).
`--quick` leaves out the checks that run cargo (fmt stays: it compiles nothing). `--all` also runs the checks a change
does not reach (the script self-tests, the census, the window test). `--title` is the pull request's title (default:
the branch's first commit subject). Run it inside the checkout to check (a copy run from another worktree checks that one). Run it with the machine's cargo set-up (on the shared Mac:
`. ~/.config/mbx-agents.env` first). The progress check fetches the pinned outside sources once into
`$XDG_CACHE_HOME/nv-rs/preflight` (default `~/.cache/...`), and the title and attribution checks use the shared
workflows' scripts at the commit the Pipeline pins, fetched there too. The tree is left as it was: the ledger's
rewrite of docs/LEDGER.md is undone.

Stdlib only; Python 3.11 or newer; macOS, Linux and Windows (Git Bash or PowerShell with git and python on PATH).
"""
from __future__ import annotations

import argparse
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

ROOT = Path(__file__).resolve().parents[2]
SHARED_REPO = "https://github.com/JorisJonkers-dev/github-workflows.git"
# The commit-msg hook's rule (scripts/fork/hooks/commit-msg); PR text applies the same to the title.
CONVENTIONAL = re.compile(
    r"^(feat|fix|docs|style|refactor|perf|test|build|ci|chore|revert|upstream)(\([a-z0-9._/-]+\))?!?: .+"
)
EXEMPT_SUBJECT = re.compile(r"^(Merge |Revert |chore\(main\): release |Release )")
# Paths whose change reaches the script self-tests (they read the scripts, the fork's tables and the workspace).
SCRIPT_PATHS = re.compile(
    r"^(scripts/|\.fork/|\.github/|Taskfile\.yml$|Cargo\.toml$|Cargo\.lock$|crates/[^/]+/Cargo\.toml$|mise\.toml$)"
)
CENSUS_PATHS = re.compile(r"^research/component-census/")
# Generated on fork after the merge (the coverage reports by "Catalogue reports", the two reports that read all of
# crates/ by fork-progress.yml): a pull request that carries one fails, because it goes stale as other merges land.
GENERATED_REPORTS = ("docs/fork/coverage/", "docs/fork/COMPONENT-CENSUS.md", "docs/fork/EXTENDER-MOVE-INVENTORY.md",
                     "scripts/fork/tests/fixtures/workspace-graph.json", ".fork/capabilities.json")
# Lists every lane used to append to, now frozen: a new entry is a new file of the folder beside the list (the reader
# takes both), so two pull requests that each add an entry do not conflict. Removing a line is fine.
FROZEN_LISTS = {".fork/overlay-paths": ".fork/overlay-paths.d/<topic>",
                ".fork/allowed-divergence": ".fork/allowed-divergence.d/<change>"}
DEPENDENCY_PATHS = re.compile(r"(^|/)Cargo\.(toml|lock)$|^deny\.toml$")
WORKFLOW_PATHS = re.compile(r"^\.github/|\.sh$|^scripts/fork/local/|^packaging/")
# The inputs of the progress counts and the catalogue's check: the slowest check (minutes), so only when reached.
PROGRESS_PATHS = re.compile(
    r"^(\.fork/catalogue/|\.fork/capabilities\.json$|scripts/fork/progress/|scripts/ledger/|research/engine-map/|"
    r"docs/media/fork-progress|docs/fork/GRAPHICS\.md$|docs/LEDGER\.md$)"
)


@dataclass
class Result:
    status: str  # PASS, FAIL or SKIP
    detail: str = ""
    output: str = ""


@dataclass
class Context:
    root: Path
    base: str
    head: str
    changed: list[str]
    title: str
    cache: Path
    tmp: Path
    run_all: bool = False
    use_cache: bool = True
    env: dict = field(default_factory=lambda: dict(os.environ))

    def touches(self, pattern: re.Pattern) -> bool:
        return any(pattern.search(f) for f in self.changed)


@dataclass
class Check:
    name: str
    ci: str  # the CI job or step it stands for
    run: Callable[[Context], Result]
    fix: str
    cargo: bool = False
    # The files a PASS depends on (git pathspecs): a PASS is kept under a hash of their content and of this script,
    # and the same content passes again without running (`--no-cache` runs everything). None: never kept.
    inputs: list[str] | None = None
    # The check also reads files git does not track and does not ignore (the hygiene test reads every such file).
    untracked: bool = False


def sh(ctx: Context, cmd: list[str], cwd: Path | None = None) -> tuple[int, str]:
    """Runs `cmd` in the repository, output captured (stdout and stderr together)."""
    try:
        p = subprocess.run(
            cmd, cwd=cwd or ctx.root, env=ctx.env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
            encoding="utf-8", errors="replace",
        )
    except FileNotFoundError as e:
        return 127, f"{cmd[0]}: {e}"
    return p.returncode, p.stdout


def steps(ctx: Context, *cmds: list[str]) -> Result:
    """Runs commands in order; the first that fails is the result."""
    out = []
    for cmd in cmds:
        rc, text = sh(ctx, cmd)
        out.append(f"$ {' '.join(cmd)}\n{text}")
        if rc != 0:
            return Result("FAIL", f"`{' '.join(cmd)}` exited {rc}", "".join(out))
    return Result("PASS", output="".join(out))


def tool(name: str) -> str | None:
    return shutil.which(name)


def python() -> str:
    return sys.executable or "python3"


# ---- the checks ------------------------------------------------------------------------------------------------


def commit_messages(ctx: Context) -> list[tuple[str, str]]:
    """(sha, message) of the branch's own commits, merges left out, oldest first."""
    rc, out = sh(ctx, ["git", "log", "--no-merges", "--reverse", "--format=%H%x00%B%x01", f"{ctx.base}..{ctx.head}"])
    if rc != 0:
        raise RuntimeError(out)
    found = []
    for record in out.split("\x01"):
        record = record.strip("\n")
        if "\x00" in record:
            sha, message = record.split("\x00", 1)
            found.append((sha.strip(), message.strip()))
    return found


def bad_subjects(messages: list[tuple[str, str]]) -> list[str]:
    """The commit subjects the commit-msg hook would refuse."""
    bad = []
    for sha, message in messages:
        subject = message.splitlines()[0] if message else ""
        if EXEMPT_SUBJECT.match(subject) or CONVENTIONAL.match(subject):
            continue
        bad.append(f"{sha[:10]} {subject}")
    return bad


def check_commits(ctx: Context) -> Result:
    messages = commit_messages(ctx)
    if not messages:
        return Result("SKIP", f"no commits in {ctx.base}..{ctx.head}")
    problems = bad_subjects(messages)
    if ctx.title and not (CONVENTIONAL.match(ctx.title) or EXEMPT_SUBJECT.match(ctx.title)):
        problems.insert(0, f"title: {ctx.title}")
    if problems:
        return Result("FAIL", f"{len(problems)} not a Conventional Commit", "\n".join(problems))
    return Result("PASS", f"{len(messages)} commit(s)")


def shared_scripts(ctx: Context) -> Path | None:
    """The shared workflows' scripts at the commit the Pipeline's hygiene job pins, fetched once into the cache."""
    text = (ctx.root / ".github/workflows/fork-ci.yml").read_text(encoding="utf-8")
    m = re.search(r"github-workflows/\.github/workflows/repository-hygiene-guard\.yml@([0-9a-f]{40})", text)
    if not m:
        return None
    sha = m.group(1)
    where = ctx.cache / "github-workflows"
    head = subprocess.run(["git", "-C", str(where), "rev-parse", "HEAD"], capture_output=True, text=True)
    if head.returncode != 0 or head.stdout.strip() != sha:
        where.mkdir(parents=True, exist_ok=True)
        for cmd in (
            ["git", "-C", str(where), "init", "-q"],
            ["git", "-C", str(where), "fetch", "-q", "--depth", "1", SHARED_REPO, sha],
            ["git", "-C", str(where), "checkout", "-q", "--detach", "FETCH_HEAD"],
        ):
            if subprocess.run(cmd, capture_output=True).returncode != 0:
                return None
    return where / "scripts"


def check_text(ctx: Context) -> Result:
    """PR text's title check and the Hygiene job's attribution guard, with the shared scripts."""
    scripts = shared_scripts(ctx)
    if scripts is None or not (scripts / "attribution_guard.py").exists():
        return Result("SKIP", "the shared workflows' scripts could not be fetched (offline?)")
    title = ctx.title or "chore: (no title)"
    cmds = [[python(), str(scripts / "attribution_guard.py"), "--title", title, "--range", f"{ctx.base}..{ctx.head}"]]
    if (scripts / "pr_title_check.py").exists():
        cmds.append([python(), str(scripts / "pr_title_check.py"), "--title", title, "--range", f"{ctx.base}..{ctx.head}"])
    # The AGENTS.md lint is left out: the Pipeline runs it in report mode, it fails no pull request.
    return steps(ctx, *cmds)


def check_verify_sync(ctx: Context) -> Result:
    if sh(ctx, ["git", "rev-parse", "--verify", "--quiet", "origin/main^{commit}"])[0] != 0:
        rc, out = sh(ctx, ["git", "fetch", "--no-tags", "origin", "main:refs/remotes/origin/main"])
        if rc != 0:
            return Result("FAIL", "origin/main (the upstream copy) is not fetched and the fetch failed", out)
    return steps(ctx, ["bash", "scripts/fork/verify-sync.sh"])


def check_components(ctx: Context) -> Result:
    return steps(
        ctx,
        [python(), "-I", "scripts/fork/components.py", "check"],
    )


def check_fmt(ctx: Context) -> Result:
    if not tool("cargo"):
        return Result("SKIP", "cargo not on PATH")
    if ctx.run_all or ctx.touches(re.compile(r"(^|/)(rustfmt|\.rustfmt)\.toml$|^rust-toolchain")):
        return steps(ctx, ["cargo", "fmt", "--all", "--", "--check"])
    # `cargo fmt --all` reads the whole workspace (a minute here); the changed files of the workspace's members,
    # each with its package's edition, are what a change can break.
    rc, out = sh(ctx, ["cargo", "metadata", "--no-deps", "--format-version", "1", "--locked"])
    if rc != 0:
        return Result("FAIL", "cargo metadata failed", out)
    groups = fmt_groups(ctx.root, ctx.changed, json.loads(out)["packages"])
    if not groups:
        return Result("SKIP", "no Rust file of the workspace changed")
    cmds = [["rustfmt", "--check", "--edition", ed, *files] for ed, files in sorted(groups.items())]
    r = steps(ctx, *cmds)
    if r.status == "PASS":
        r.detail = f"{sum(len(f) for f in groups.values())} changed file(s)"
    return r


def fmt_groups(root: Path, changed: list[str], packages: list[dict]) -> dict[str, list[str]]:
    """The changed `.rs` files that still exist and belong to a workspace member, by the member's edition (the
    deepest member folder holding the file wins)."""
    dirs = sorted(
        ((Path(p["manifest_path"]).resolve().parent, p.get("edition", "2021")) for p in packages),
        key=lambda d: len(d[0].parts),
        reverse=True,
    )
    groups: dict[str, list[str]] = {}
    for f in changed:
        path = (root / f).resolve()
        if not f.endswith(".rs") or not path.exists():
            continue
        for folder, edition in dirs:
            if folder in path.parents:
                groups.setdefault(edition, []).append(f)
                break
    return groups


def script_check(*cmd: str) -> Callable[[Context], Result]:
    """A check that is one of the fork's Python scripts."""
    return lambda ctx: steps(ctx, [python(), "-I", *cmd])


def check_agents_md(ctx: Context) -> Result:
    """The Hygiene job's AGENTS.md lint (report mode in CI: a dead path or symbol fails nothing there, so it is
    found here)."""
    scripts = shared_scripts(ctx)
    if scripts is None or not (scripts / "check_agents_md.py").exists():
        return Result("SKIP", "the shared workflows' scripts could not be fetched (offline?)")
    return steps(ctx, [python(), str(scripts / "check_agents_md.py"), "."])


def reached_tests(changed: list[str], sources: dict[str, str]) -> list[str]:
    """The test files (name -> text) a change reaches: a changed test file; the test of a changed script
    (`scripts/fork/x-y.py` -> `test_x_y.py`); a test whose text names a changed file (its path or its file name)."""
    reached = set()
    for path in changed:
        name = path.rsplit("/", 1)[-1]
        if path.startswith("scripts/fork/tests/") and name in sources:
            reached.add(name)
        if path.startswith("scripts/fork/") and path.endswith(".py"):
            own = "test_" + name[:-3].replace("-", "_") + ".py"
            if own in sources:
                reached.add(own)
        stem = name.rsplit(".", 1)[0]
        for test, text in sources.items():
            if path in text or name in text or (path.startswith("scripts/fork/") and re.search(
                    rf"\bimport {re.escape(stem)}\b|\bfrom {re.escape(stem)} import", text)):
                reached.add(test)
    return sorted(reached)


def check_self_tests(ctx: Context) -> Result:
    if not (ctx.run_all or ctx.touches(SCRIPT_PATHS)):
        return Result("SKIP", "no change under scripts/, .fork/, .github/ or a Cargo file (--all runs them)")
    r = steps(
        ctx,
        [python(), "-I", "scripts/fork/public_text.py", "--selftest"],
        [python(), "-I", "scripts/fork/test_wif.py"],
        [python(), "-I", "scripts/fork/setup-anthropic-wif.py", "--selftest"],
        [python(), "-I", "scripts/fork/create-app.py", "--selftest"],
    )
    if r.status != "PASS":
        return r
    # `task scripts` runs the suite as one `unittest discover` (minutes); here one process per test file, in parallel,
    # and only the files the change reaches unless --all.
    tests = ctx.root / "scripts/fork/tests"
    files = sorted(p.name for p in tests.glob("test_*.py"))
    if not ctx.run_all:
        files = reached_tests(ctx.changed, {n: (tests / n).read_text(encoding="utf-8", errors="replace") for n in files})
        if not files:
            return Result("PASS", "no test file reaches the change (--all runs them all)")

    def module(name: str) -> tuple[str, int, str]:
        rc, out = sh(ctx, [python(), "-I", "-m", "unittest", "discover", "-s", "scripts/fork/tests", "-p", name])
        return name, rc, out

    with concurrent.futures.ThreadPoolExecutor(max_workers=os.cpu_count() or 4) as pool:
        failed = [(n, out) for n, rc, out in pool.map(module, files) if rc != 0]
    if failed:
        return Result("FAIL", f"{len(failed)} of {len(files)} test files: {', '.join(n for n, _ in failed)}",
                      "".join(out for _, out in failed))
    return Result("PASS", f"{len(files)} test files")


def check_generated_reports(ctx: Context) -> Result:
    carried = [f for f in ctx.changed if f.startswith(GENERATED_REPORTS)]
    if carried:
        return Result("FAIL", "generated on fork after the merge; leave it out", "\n".join(carried))
    return Result("PASS")


def check_frozen_lists(ctx: Context) -> Result:
    touched = [f for f in ctx.changed if f in FROZEN_LISTS]
    if not touched:
        return Result("SKIP", "no frozen list changed")
    found = []
    for name in touched:
        rc, out = sh(ctx, ["git", "diff", "--unified=0", f"{ctx.base}...{ctx.head}", "--", name])
        added = [line[1:] for line in out.splitlines() if line.startswith("+") and not line.startswith("+++")]
        # A comment is no entry.
        found += [f"{name}: {line}   (move it to {FROZEN_LISTS[name]})" for line in added if line.split("#")[0].strip()]
    if found:
        return Result("FAIL", "a frozen list got a new line; add a file to its folder instead", "\n".join(found))
    return Result("PASS", "lines removed only")


def check_workflow_lint(ctx: Context) -> Result:
    if not (ctx.run_all or ctx.touches(WORKFLOW_PATHS)):
        return Result("SKIP", "no workflow or shell script changed")
    missing = [t for t in ("actionlint", "shellcheck", "zizmor") if not tool(t)]
    if missing:
        return Result("SKIP", f"not installed: {', '.join(missing)} (mise install)")
    task = (ctx.root / "Taskfile.yml").read_text(encoding="utf-8")
    m = re.search(r"\n  lint:actions:\n(?:.*\n)*?    cmds:\n((?:      - .*\n)+)", task)
    if not m:
        return Result("FAIL", "Taskfile.yml has no lint:actions commands to run")
    cmds = [line.strip()[2:] for line in m.group(1).splitlines()]
    return steps(ctx, *[["bash", "-c", c] for c in cmds])


def check_secrets(ctx: Context) -> Result:
    if not tool("gitleaks"):
        return Result("SKIP", "gitleaks not installed (mise install)")
    return steps(
        ctx,
        ["gitleaks", "git", "--redact", "--no-banner", "--config", ".gitleaks.toml",
         f"--log-opts={ctx.base}..{ctx.head}", "."],
    )


def check_deny(ctx: Context) -> Result:
    if not (ctx.run_all or ctx.touches(DEPENDENCY_PATHS)):
        return Result("SKIP", "no Cargo.toml, Cargo.lock or deny.toml changed")
    if not tool("cargo-deny"):
        return Result("SKIP", "cargo-deny not installed (mise install)")
    return steps(ctx, ["cargo", "deny", "check"])


def check_hygiene_test(ctx: Context) -> Result:
    return steps(ctx, ["cargo", "test", "--locked", "--quiet", "-p", "nvinspect", "--test", "repo_hygiene"])


def check_census(ctx: Context) -> Result:
    """The census tool's tests and one run into a scratch file: the report is generated on fork, not compared."""
    if not (ctx.run_all or ctx.touches(CENSUS_PATHS)):
        return Result("SKIP", "the census tool is unchanged (CI runs it only then)")
    with tempfile.TemporaryDirectory() as tmp:
        return steps(
            ctx,
            ["cargo", "test", "--locked", "--quiet", "--manifest-path", "research/component-census/Cargo.toml"],
            ["cargo", "run", "--locked", "--quiet", "--manifest-path", "research/component-census/Cargo.toml", "--",
             "--out", str(Path(tmp) / "COMPONENT-CENSUS.md")],
        )


def check_capabilities(ctx: Context) -> Result:
    """The generator runs and its output is a file of the schema. The checked-in file is not compared: the progress bot
    rewrites it on fork after every merge, and a pull request that carries it fails (check coverage-reports)."""
    tool_ = ["cargo", "run", "--locked", "--quiet", "--manifest-path", "scripts/fork/release-files/Cargo.toml", "--"]
    out = str(ctx.tmp / "capabilities.json")
    return steps(
        ctx,
        tool_ + ["capabilities", "--out", out],
        tool_ + ["validate", "--schema", ".fork/schemas/nv-rs-capabilities.v1.json", out],
    )


def check_layout(ctx: Context) -> Result:
    rc, out = sh(ctx, [python(), "-I", "scripts/fork/layout_gate.py", "changed", "--base", ctx.base, "--head", ctx.head])
    if rc != 0:
        return Result("FAIL", "layout_gate.py failed", out)
    if not out.strip() and not ctx.run_all:
        return Result("SKIP", "no layout constant of engine-core's mem.rs changed")
    return steps(ctx, ["cargo", "test", "--locked", "--quiet", "-p", "engine-core", "--lib", "--", "mem::heap::tests::"])


def with_file_restored(path: Path, body: Callable[[], Result]) -> Result:
    """Runs `body` and puts `path`'s bytes back afterwards, whatever it wrote."""
    before = path.read_bytes() if path.exists() else None
    try:
        return body()
    finally:
        if before is not None and (not path.exists() or path.read_bytes() != before):
            path.write_bytes(before)


def check_progress(ctx: Context) -> Result:
    """The Progress counts job: the tool's tests, the counts against the base's summary, the catalogue's check."""
    if not (ctx.run_all or ctx.touches(PROGRESS_PATHS)):
        return Result("SKIP", "no catalogue, ledger, engine map or progress tool change (--all runs it: minutes)")
    progress = ["cargo", "run", "--locked", "--quiet", "--release", "--manifest-path", "scripts/fork/progress/Cargo.toml", "--"]
    ledger = ctx.tmp / "ledger.tsv"
    pins = ctx.cache / "pins"
    r = with_file_restored(
        ctx.root / "docs/LEDGER.md",
        lambda: steps(
            ctx,
            ["cargo", "run", "--locked", "--quiet", "--release", "--manifest-path", "scripts/ledger/Cargo.toml", "--",
             "--tsv", str(ledger)],
        ),
    )
    if r.status != "PASS":
        return r
    baseline = []
    rc, text = sh(ctx, ["git", "show", f"{ctx.base}:docs/media/fork-progress.json"])
    if rc == 0:
        (ctx.tmp / "baseline.json").write_text(text, encoding="utf-8")
        baseline = ["--baseline", str(ctx.tmp / "baseline.json")]

    def counted() -> Result:
        # The checked-in capabilities file is fork's (the bot writes it after each merge): the counts and the catalogue
        # read this change's own, written here from its command tables and put back afterwards.
        r = steps(
            ctx,
            ["cargo", "run", "--locked", "--quiet", "--manifest-path", "scripts/fork/release-files/Cargo.toml", "--",
             "capabilities", "--out", ".fork/capabilities.json"],
            ["cargo", "test", "--locked", "--quiet", "--release", "--manifest-path", "scripts/fork/progress/Cargo.toml"],
            progress + ["fetch", "--sources", str(pins)],
            progress + ["check", "--sources", str(pins), "--ledger", str(ledger), *baseline, "--allow-drop"],
            progress + ["catalogue", "--check", "--sources", str(pins), "--ledger", str(ledger),
                        "--evidence", str(ctx.tmp / "evidence.tsv")],
        )
        if r.status != "PASS" or not tool("tally"):
            if r.status == "PASS":
                r.detail = "tally not installed: its catalogue check is left to CI"
            return r
        t = steps(ctx, ["tally", "check", "--catalogue", ".fork/catalogue", "--base", ctx.base])
        t.output = r.output + t.output
        return t

    return with_file_restored(ctx.root / ".fork/capabilities.json", counted)


CHECKS = [
    Check("commits", "PR text: title and commits are Conventional Commits", check_commits,
          "reword before pushing: `git commit --amend` (last commit) or `git rebase -i` on unpushed commits"),
    Check("attribution", "Hygiene: Agent Attribution Guard, PR text title check", check_text,
          "remove the AI credit or trailer from the commit message, title or body (reword unpushed commits)"),
    Check("verify-sync", "Verify sync", check_verify_sync,
          "list the upstream file in .fork/allowed-divergence.d/ or a fork path in .fork/overlay-paths "
          "(docs/fork/DIVERGENCE.md)"),
    Check("components", "Build / Plan components", check_components,
          "name the new crate in a component of .fork/components.toml (the error says which); a new test file needs no line"),
    Check("fmt", "Build / Format and Clippy: step Format", check_fmt, "cargo fmt --all"),
    Check("agents-md", "Hygiene: AGENTS.md Lint (report mode in CI)", check_agents_md,
          "fix the dead path or symbol it names in AGENTS.md", inputs=["AGENTS.md"]),
    Check("data-gates", "Repository checks: Script self-tests (check_data_gates.py)",
          script_check("scripts/fork/check_data_gates.py"),
          "gate the read it names: crate::test_gate::require_data(..), or `.expect(..)` it under #[ignore]",
          inputs=["*.rs", "scripts/fork/check_data_gates.py"]),
    Check("integrity", "Repository checks: Script self-tests (private_integrity.py --check)",
          script_check("scripts/fork/private_integrity.py", "--check"),
          "re-pin the hash the message names (owner-reviewed; nv-rs#925)"),
    Check("public-text", "Repository checks: Script self-tests (public_text.py)",
          script_check("scripts/fork/public_text.py"), "reword the text it names",
          inputs=["."]),
    Check("inventory", "Repository checks: Extender move inventory",
          script_check("scripts/fork/extender_move_inventory.py", "--rules"),
          "keep the pinned id, or reach the moved field through its family's typed function (the message names both)",
          inputs=["crates", "scripts/fork/extender_move_inventory.py"]),
    Check("self-tests", "Repository checks: Script self-tests", check_self_tests,
          "python3 -I -m unittest discover -s scripts/fork/tests -v   (read the failing test)"),
    Check("coverage-reports", "Repository checks, Progress counts: generated reports", check_generated_reports,
          "git restore --source origin/fork -- docs/fork/coverage docs/fork/COMPONENT-CENSUS.md "
          "docs/fork/EXTENDER-MOVE-INVENTORY.md scripts/fork/tests/fixtures/workspace-graph.json .fork/capabilities.json"
          "   (then commit)"),
    Check("fixes-index", "Repository checks: Script self-tests (test_fixes_doc.py)",
          script_check("scripts/fork/fixes_doc.py", "--check"),
          "python3 -I scripts/fork/fixes_doc.py   (a branch with the old whole docs/FIXES.md: "
          "python3 -I scripts/fork/move_entries.py <topic>)",
          inputs=["docs/FIXES.md", "docs/fixes/*", "scripts/fork/fixes_doc.py"]),
    Check("frozen-lists", "no CI check: new entries go to the .d folders", check_frozen_lists,
          "move the new line into a file of its own: .fork/overlay-paths.d/<topic> or .fork/allowed-divergence.d/<change>"),
    Check("workflows", "Repository checks: Workflows (task lint:actions)", check_workflow_lint, "task lint:actions"),
    Check("secrets", "Repository checks: Secrets", check_secrets,
          "remove the secret from the commits (reword unpushed commits) and rotate it"),
    Check("deny", "Repository checks: Dependencies", check_deny, "cargo deny check   (deny.toml)"),
    Check("hygiene-test", "repo-checks: nvinspect repo_hygiene", check_hygiene_test,
          "cargo test -p nvinspect --test repo_hygiene   (it names the file)", cargo=True, inputs=["."],
          untracked=True),
    Check("census", "Repository checks: Component census", check_census,
          "cargo test --manifest-path research/component-census/Cargo.toml   (the tool's own error)", cargo=True),
    Check("capabilities", "release-files: the capabilities generator", check_capabilities,
          "read the generator's error (scripts/fork/release-files); the file itself is written on fork by the bot",
          cargo=True),
    Check("layout", "Layout window test", check_layout,
          "cargo test -p engine-core --lib -- mem::heap::tests::   (scripts/fork/layout_gate.py)", cargo=True),
    Check("progress", "Progress counts: counts and catalogue", check_progress,
          "task catalogue   (rewrites .fork/catalogue/ref and the pins); a count error names its file", cargo=True),
]


def checkout(cwd: Path) -> Path:
    """The checkout to check: the git work tree around `cwd` when it holds the fork's scripts (so a copy of this
    script run from another worktree checks that worktree), else the one this script is in."""
    top = subprocess.run(["git", "rev-parse", "--show-toplevel"], cwd=cwd, capture_output=True, text=True)
    if top.returncode == 0:
        found = Path(top.stdout.strip())
        if (found / "scripts/fork/verify-sync.sh").exists():
            return found
    return ROOT


def changed_files(root: Path, base: str, head: str) -> list[str]:
    out = subprocess.run(
        ["git", "diff", "--name-only", "--diff-filter=ACDMRT", f"{base}...{head}"],
        cwd=root, capture_output=True, text=True, check=True,
    ).stdout
    return [f for f in out.splitlines() if f]


def input_key(ctx: Context, check: Check) -> str:
    """A hash of what a check's PASS depends on: this script, the check's name, the index's blob ids of its inputs,
    the bytes of those inputs that differ from the index or HEAD (uncommitted work), and with `untracked` the
    untracked files too. Reads no file that git already hashed."""
    import hashlib

    specs = check.inputs or []
    h = hashlib.sha256()
    h.update(Path(__file__).read_bytes())
    h.update(check.name.encode())
    staged = subprocess.run(["git", "ls-files", "-s", "--", *specs], cwd=ctx.root, capture_output=True, check=True)
    h.update(staged.stdout)
    dirty = subprocess.run(["git", "diff", "--name-only", "HEAD", "--", *specs], cwd=ctx.root, capture_output=True,
                           text=True, check=True).stdout.split("\n")
    if check.untracked:
        dirty += subprocess.run(["git", "ls-files", "-o", "--exclude-standard", "--", *specs], cwd=ctx.root,
                                capture_output=True, text=True, check=True).stdout.split("\n")
    for name in sorted(set(f for f in dirty if f)):
        h.update(name.encode() + b"\0")
        path = ctx.root / name
        h.update(path.read_bytes() if path.is_file() else b"<gone>")
    return h.hexdigest()[:32]


def run_checks(checks: list[Check], ctx: Context, jobs: int, say: Callable[[str], None]) -> dict[str, Result]:
    """Runs the checks: the ones without cargo in parallel, the cargo ones one after another beside them (one
    cargo at a time: they share a build lock). Prints a line per check as it ends."""
    results: dict[str, Result] = {}

    def one(check: Check) -> Result:
        start = time.monotonic()
        kept = None
        try:
            if check.inputs is not None and ctx is not None and ctx.use_cache:
                kept = ctx.cache / "passed" / f"{check.name}-{input_key(ctx, check)}"
            if kept is not None and kept.exists():
                r = Result("PASS", "cached: its inputs passed before")
            else:
                r = check.run(ctx)
                if kept is not None and r.status == "PASS":
                    kept.parent.mkdir(parents=True, exist_ok=True)
                    kept.write_text(time.strftime("%Y-%m-%dT%H:%M:%S\n"))
        except Exception as e:  # a check that cannot run is a failure, never a pass
            r = Result("FAIL", f"the check itself failed: {e}")
        took = time.monotonic() - start
        line = f"{r.status:4}  {check.name:16} {took:5.1f}s"
        if r.detail:
            line += f"  {r.detail}"
        if r.status == "FAIL":
            line += f"\n      fix: {check.fix}"
            tail = [l for l in r.output.rstrip().splitlines() if l.strip()][-15:]
            line += "".join(f"\n      | {l}" for l in tail)
        say(line)
        return r

    def serial(cargo: list[Check]) -> None:
        for c in cargo:
            results[c.name] = one(c)

    plain = [c for c in checks if not c.cargo]
    cargo = [c for c in checks if c.cargo]
    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, jobs) + 1) as pool:
        lane = pool.submit(serial, cargo)
        futures = {pool.submit(one, c): c for c in plain}
        for f in concurrent.futures.as_completed(futures):
            results[futures[f].name] = f.result()
        lane.result()
    return results


# A CI check's name (as `gh pr checks` lists it) and the preflight checks that run the same thing; an empty list is a
# check preflight does not cover, with what to run instead.
CI_TO_PREFLIGHT = [
    (r"^Verify sync$", ["verify-sync"], ""),
    (r"Plan components", ["components"], ""),
    (r"^Build / Format and Clippy", ["fmt"], "and when its step Clippy failed: cargo clippy -p <the touched crates> "
                                             "--all-targets --locked -- -D warnings"),
    (r"^Repository checks$", ["data-gates", "integrity", "public-text", "inventory", "self-tests", "fixes-index",
                              "workflows", "secrets", "deny", "census", "coverage-reports"], ""),
    (r"^Progress counts$", ["progress", "coverage-reports"], ""),
    (r"repo-checks", ["hygiene-test"], ""),
    (r"^Layout window test$", ["layout"], ""),
    (r"^PR text$|PR title is a Conventional Commit|Commit messages", ["commits", "attribution"], ""),
    (r"Agent Attribution Guard", ["attribution"], ""),
    (r"AGENTS\.md Lint", ["agents-md"], ""),
    (r"release-files", ["capabilities"], "and: cargo test -p release-files"),
    (r"^PR text$|Upstream trailer|Progress-Drop", [], "the pull request's description: its Upstream: / Progress-Drop: line"),
    (r"Clippy", [], "cargo clippy -p <the touched crates> --all-targets --locked -- -D warnings"),
    (r"^Build / Component: |^macOS|^Facade crates|^Coverage", [], "cargo test -p <the component's crates> (compiles)"),
]


def preflight_for(name: str) -> tuple[list[str], str]:
    """The preflight checks for a CI check's name, and what else to run."""
    for pattern, checks, other in CI_TO_PREFLIGHT:
        if re.search(pattern, name):
            return checks, other
    return [], "not mapped: read its log (gh run view --log-failed)"


def explain_pr(number: int) -> int:
    """Prints pull request `number`'s failing checks, each with the preflight checks that would have caught it, and
    the preflight command running them. Exit 1 when one fails."""
    out = subprocess.run(["gh", "pr", "checks", str(number), "--json", "name,bucket"], capture_output=True, text=True)
    if out.returncode not in (0, 1, 8) or not out.stdout.strip():
        print(f"preflight: gh pr checks {number} failed: {out.stderr.strip()}", file=sys.stderr)
        return 2
    failing = sorted({c["name"] for c in json.loads(out.stdout) if c.get("bucket") == "fail"})
    if not failing:
        print(f"#{number}: no failing check")
        return 0
    wanted: list[str] = []
    for name in failing:
        checks, other = preflight_for(name)
        wanted += [c for c in checks if c not in wanted]
        print(f"FAIL  {name}" + (f"  -> preflight: {', '.join(checks)}" if checks else "") + (f"  ({other})" if other else ""))
    if wanted:
        print("run: python3 -I scripts/fork/preflight.py " + " ".join(f"--only {c}" for c in wanted))
    return 1


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--base", default="origin/fork", help="the branch the pull request goes into (default origin/fork)")
    parser.add_argument("--head", default="HEAD")
    parser.add_argument("--title", default=os.environ.get("PR_TITLE", ""), help="the pull request's title")
    parser.add_argument("--quick", action="store_true", help="leave out the checks that run cargo")
    parser.add_argument("--all", action="store_true", help="also the checks the change does not reach")
    parser.add_argument("--only", action="append", default=[], help="run only this check (repeatable)")
    parser.add_argument("--jobs", type=int, default=os.cpu_count() or 4)
    parser.add_argument("--list", action="store_true", help="list the checks and the CI job each stands for")
    parser.add_argument("--no-cache", action="store_true", help="run every check, also those whose inputs passed")
    parser.add_argument("--pr", type=int, metavar="N",
                        help="name pull request N's failing CI checks and the preflight check for each (needs gh)")
    args = parser.parse_args(argv)

    checks = [c for c in CHECKS if not (args.quick and c.cargo)]
    if args.only:
        unknown = set(args.only) - {c.name for c in CHECKS}
        if unknown:
            parser.error(f"unknown check: {', '.join(sorted(unknown))}")
        checks = [c for c in CHECKS if c.name in args.only]
    if args.list:
        for c in CHECKS:
            print(f"{c.name:16} {'cargo' if c.cargo else '     '}  {c.ci}")
        return 0
    if args.pr is not None:
        return explain_pr(args.pr)

    root = checkout(Path.cwd())
    base = subprocess.run(["git", "merge-base", args.base, args.head], cwd=root, capture_output=True, text=True)
    if base.returncode != 0:
        print(f"preflight: no merge base of {args.base} and {args.head} (git fetch origin?)", file=sys.stderr)
        return 2
    base_sha = base.stdout.strip()
    changed = changed_files(root, base_sha, args.head)
    messages_title = ""
    if not args.title:
        log = subprocess.run(["git", "log", "--no-merges", "--reverse", "--format=%s", f"{base_sha}..{args.head}"],
                             cwd=root, capture_output=True, text=True).stdout.splitlines()
        messages_title = log[0] if log else ""
    cache = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "nv-rs" / "preflight"
    cache.mkdir(parents=True, exist_ok=True)
    dirty = subprocess.run(["git", "status", "--porcelain", "--untracked-files=no"], cwd=root,
                           capture_output=True, text=True).stdout.strip()
    print(f"preflight: {len(changed)} changed file(s) from {args.base} ({base_sha[:10]}), {len(checks)} check(s)"
          + ("; uncommitted changes are checked too by fmt and the file checks" if dirty else ""))
    start = time.monotonic()
    with tempfile.TemporaryDirectory(prefix="nv-preflight-") as tmp:
        ctx = Context(root, base_sha, args.head, changed, args.title or messages_title, cache, Path(tmp), args.all,
                      not args.no_cache)
        results = run_checks(checks, ctx, args.jobs, lambda line: print(line, flush=True))
    failed = sorted(n for n, r in results.items() if r.status == "FAIL")
    took = time.monotonic() - start
    if failed:
        print(f"preflight: FAILED {', '.join(failed)} ({took:.0f}s): fix before pushing")
        return 1
    print(f"preflight: every check passed or does not apply ({took:.0f}s)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
