#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""The factory declares the divergence of a port, so the implementer never has to.

    python3 -I scripts/fork/port_divergence.py WORKTREE --address ADDR [--address ...] [--base REF]

`verify-sync.sh` fails a fork whose copy of an upstream file differs from upstream's unless the file is declared
in `.fork/allowed-divergence.d/`, and a fork-only file unless `.fork/overlay-paths` or `.fork/overlay-paths.d/` lists it. A typed port edits
upstream's typed modules and suites, and the implementer may edit only those, so the factory declares the change
when it turns the implementer's work into an attempt, as the benchmark's blind workspace does with `bench-ADDRESS`.

Every file the worktree changed against `--base` (committed, staged, unstaged or untracked and not ignored; the
`.fork/` lists themselves aside) that the base has and no list covers yet is written to
`.fork/allowed-divergence.d/port-ADDR` (the first address, sorted); every new file no list covers is written to
`.fork/overlay-paths.d/port-ADDR` (the old list `.fork/overlay-paths` is frozen). Each line carries the reason `# typed port of ADDR (porting factory)`. A rerun adds nothing
twice. One JSON object on stdout: the files declared, the files added to the overlay and the declaration file.
"""
import argparse
import json
import re
import subprocess
import sys
from pathlib import Path
from typing import Any

FORK_LISTS = Path(".fork")
OVERLAY = FORK_LISTS / "overlay-paths"
OVERLAY_DIR = FORK_LISTS / "overlay-paths.d"
ALLOWED = FORK_LISTS / "allowed-divergence"
ALLOWED_DIR = FORK_LISTS / "allowed-divergence.d"
ADDRESS = re.compile(r"^(?:0x)?([0-9a-f]{4})_?([0-9a-f]{4})$")


def git(root: Path, *args: str) -> tuple[int, str]:
    done = subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True, errors="replace",
                          check=False)
    return done.returncode, done.stdout


def normalise(address: str) -> str:
    found = ADDRESS.match(address.strip().lower())
    if not found:
        raise ValueError(f"not an address: {address!r}")
    return found.group(1) + found.group(2)


def entries(root: Path) -> list[str]:
    """The paths the lists already name (a folder ends in /)."""
    files = [root / OVERLAY, *sorted((root / OVERLAY_DIR).glob("*")), root / ALLOWED, *sorted((root / ALLOWED_DIR).glob("*"))]
    found: list[str] = []
    for path in files:
        if path.is_file():
            for line in path.read_text(encoding="utf-8").splitlines():
                text = line.split("#", 1)[0].strip()
                if text:
                    found.append(text)
    return found


def covered(path: str, listed: list[str]) -> bool:
    return any(path == entry or (entry.endswith("/") and path.startswith(entry)) for entry in listed)


def changed_files(root: Path, base: str) -> list[str]:
    code, diff = git(root, "diff", "--name-only", "--no-renames", "--diff-filter=AM", base)
    if code:
        raise ValueError(f"cannot compare the worktree with {base}")
    untracked = git(root, "ls-files", "--others", "--exclude-standard")[1]
    names = {line for line in diff.splitlines() + untracked.splitlines() if line}
    return sorted(name for name in names if not name.startswith(f"{FORK_LISTS.as_posix()}/"))


def append(path: Path, lines: list[str]) -> None:
    text = path.read_text(encoding="utf-8") if path.exists() else ""
    if text and not text.endswith("\n"):
        text += "\n"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text + "".join(line + "\n" for line in lines), encoding="utf-8")


def declare(root: str | Path, base: str, addresses: list[str], only: list[str] | None = None) -> dict[str, Any]:
    """Declare the worktree's changes against `base`; what was added. `only` limits it to those paths (the files the
    worker commits), so a stray file is never declared."""
    root = Path(root)
    wanted = sorted({normalise(a) for a in addresses})
    if not wanted:
        raise ValueError("at least one address is needed")
    reason = f"  # typed port of {', '.join(wanted)} (porting factory)"
    target = ALLOWED_DIR / f"port-{wanted[0]}"
    listed = entries(root)
    declared: list[str] = []
    overlay: list[str] = []
    for name in changed_files(root, base):
        if covered(name, listed) or (only is not None and name not in only):
            continue
        at_base = git(root, "cat-file", "-e", f"{base}:{name}")[0] == 0
        (declared if at_base else overlay).append(name)
    if declared:
        append(root / target, [name + reason for name in declared])
    if overlay:
        append(root / OVERLAY_DIR / f"port-{wanted[0]}", [name + reason for name in overlay])
    return {"declared": declared, "overlay": overlay, "file": target.as_posix()}


def main(argv: list[str] | None = None, out: Any = sys.stdout) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    parser.add_argument("worktree")
    parser.add_argument("--address", action="append", default=[])
    parser.add_argument("--base", default="origin/fork")
    args = parser.parse_args(argv)
    try:
        result = declare(args.worktree, args.base, args.address)
    except (ValueError, OSError) as exc:
        print(f"port_divergence: {exc}", file=sys.stderr)
        return 2
    print(json.dumps(result, sort_keys=True), file=out)
    return 0


if __name__ == "__main__":  # pragma: no cover - exercised by the subprocess test
    sys.exit(main())
