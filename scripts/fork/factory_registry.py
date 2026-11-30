#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""The factory's run registry: where every worker and benchmark run keeps its files, so the progress page finds them.

    python3 -I scripts/fork/factory_registry.py [--registry FILE] list
    python3 -I scripts/fork/factory_registry.py [--registry FILE] add {work,bench-log} PATH [--role ROLE]

The factory's state directory is `NV_FACTORY_STATE`, else `$XDG_STATE_HOME/nv-factory`, else
`~/.local/state/nv-factory`. Its registry, `runs.jsonl`, has one JSON line per run location:
{"at": seconds since the epoch, "kind": "work" or "bench-log", "path": absolute path, "source": who added it,
"role": "production", "benchmark" or "trial"}. `factory_worker.py` adds its work directory and `bench_run.py` its work
directory and benchmark log when they start; `factory_dashboard.py` reads the registry when it is given no `--work`.

The role says how the run was started: a benchmark run (`bench_run.py`, and every benchmark log) is `benchmark`; a
worker run is `NV_FACTORY_ROLE` when that is set, else `production` when its work directory is under STATE/prod (where
the production factory runs), else `trial`. A path is added once, with the role of its first run: a second run in the
same work directory adds nothing. Nothing is ever removed, so the page keeps the whole history across runs and
restarts. `--role` is for work directories; a benchmark log always has role benchmark, so `add bench-log --role` is
refused. Adding never fails a run: an error is one line on stderr.
"""
import argparse
import fcntl
import json
import os
import sys
import time
from pathlib import Path
from typing import Any, cast

KINDS = ("work", "bench-log")
ROLES = ("production", "benchmark", "trial")
PRODUCTION = "prod"  # the production factory's directory under the state directory
NAME = "runs.jsonl"


class NoStateDir(ValueError):
    """Neither NV_FACTORY_STATE nor XDG_STATE_HOME is set and no home directory is known."""


def state_dir(env: dict[str, str] | None = None) -> Path:
    """The factory's state directory (not created here); NoStateDir when there is none to name."""
    values = os.environ if env is None else env
    if values.get("NV_FACTORY_STATE"):
        return Path(values["NV_FACTORY_STATE"]).expanduser()
    if values.get("XDG_STATE_HOME"):
        return Path(values["XDG_STATE_HOME"]).expanduser() / "nv-factory"
    try:
        home = Path.home()
    except RuntimeError as exc:  # no HOME and no password entry: a bare container or service
        raise NoStateDir("no home directory is known: set NV_FACTORY_STATE or XDG_STATE_HOME") from exc
    return home / ".local" / "state" / "nv-factory"


def registry_path(env: dict[str, str] | None = None) -> Path:
    return state_dir(env) / NAME


def role_of(kind: str, path: str, source: str, env: dict[str, str] | None = None) -> str:
    """How a run was started: benchmark, production or trial (see the module's text)."""
    values = os.environ if env is None else env
    if kind == "bench-log" or source == "bench_run":
        return "benchmark"
    if values.get("NV_FACTORY_ROLE") in ROLES:
        return values["NV_FACTORY_ROLE"]
    try:
        production = state_dir(env) / PRODUCTION
    except NoStateDir:
        return "trial"  # no state directory, so no production directory in it
    return "production" if Path(path).is_relative_to(production) else "trial"


def entries(path: Path, env: dict[str, str] | None = None) -> list[dict[str, Any]]:
    """The registry's lines with a known kind and a path; a missing registry is empty, a bad line is skipped. A line
    written before roles gets its role from its source and path, under `env` (default: the process environment)."""
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        return []
    return parse(text, env)


def parse(text: str, env: dict[str, str] | None = None) -> list[dict[str, Any]]:
    """The lines of a registry's text, as `entries` reads them."""
    out: list[dict[str, Any]] = []
    for raw in text.splitlines():
        try:
            value: Any = json.loads(raw)
        except ValueError:
            continue
        if isinstance(value, dict):
            line = cast(dict[str, Any], value)
            if line.get("kind") in KINDS and isinstance(line.get("path"), str) and line["path"]:
                if line.get("role") not in ROLES:  # a line written before roles: by its source and path
                    line["role"] = role_of(line["kind"], line["path"], str(line.get("source")), env)
                out.append(line)
    return out


def register(kind: str, path: Path, source: str, registry: Path | None = None, at: float | None = None,
             env: dict[str, str] | None = None) -> bool:
    """Add a run location to the registry unless it is there; True when a line was added. Under the registry's lock,
    so two runs that start together add it once: the check reads the registry through the locked handle itself, and
    the line is written and flushed before the lock is released. Any error is said on stderr and never raised."""
    target: Path | str = registry or "the run registry"
    try:
        target = registry or registry_path(env)
        if kind not in KINDS:
            raise ValueError(f"kind is one of {', '.join(KINDS)}, not {kind!r}")
        where = str(Path(path).expanduser().absolute())
        target.parent.mkdir(parents=True, exist_ok=True)
        with open(target, "a+", encoding="utf-8") as handle:
            fcntl.flock(handle, fcntl.LOCK_EX)
            try:
                handle.seek(0)
                if any(e["kind"] == kind and e["path"] == where for e in parse(handle.read(), env)):
                    return False
                line = {"at": round(time.time() if at is None else at, 3), "kind": kind, "path": where,
                        "source": source, "role": role_of(kind, where, source, env)}
                handle.write(json.dumps(line, sort_keys=True) + "\n")
                handle.flush()
            finally:
                fcntl.flock(handle, fcntl.LOCK_UN)
        return True
    except (OSError, ValueError, TypeError) as exc:
        print(f"factory_registry: {target}: {exc}", file=sys.stderr)
        return False


def registered(registry: Path | None = None) -> tuple[list[tuple[Path, str]], list[Path]]:
    """(work directories with their roles, benchmark logs) of the registry, each once with its first role, in the
    order first added. Locations that are gone stay listed (the history is never pruned): they read as empty."""
    works: list[tuple[Path, str]] = []
    benches: list[Path] = []
    for line in entries(registry or registry_path()):
        path = Path(line["path"])
        if line["kind"] == "work" and path not in [w for w, _ in works]:
            works.append((path, str(line["role"])))
        elif line["kind"] == "bench-log" and path not in benches:
            benches.append(path)
    return works, benches


def main(argv: list[str] | None = None, out: Any = sys.stdout) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    parser.add_argument("--registry", help="the registry file (default: STATE/runs.jsonl)")
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("list", help="the registered work directories and benchmark logs that exist")
    add = sub.add_parser("add", help="add a run location by hand")
    add.add_argument("kind", choices=KINDS)
    add.add_argument("path")
    add.add_argument("--role", choices=ROLES, help="how the run was started (default: from its path)")
    args = parser.parse_args(argv)
    if args.command == "add" and args.kind == "bench-log" and args.role:
        parser.error("--role applies to work directories only: a benchmark log is always role benchmark")
    registry = Path(args.registry) if args.registry else registry_path()
    if args.command == "add":
        env = {**os.environ, **({"NV_FACTORY_ROLE": args.role} if args.role else {})}
        where = str(Path(args.path).expanduser().absolute())
        known = any(e["kind"] == args.kind and e["path"] == where for e in entries(registry, env))
        added = register(args.kind, Path(args.path), "hand", registry, env=env)
        result: dict[str, Any] = {"registry": str(registry), "added": added}
        if known and not added:
            result["note"] = f"already registered: {where}"
        print(json.dumps(result), file=out)
        return 0
    works, benches = registered(registry)
    print(json.dumps({"registry": str(registry), "work": [{"path": str(w), "role": r} for w, r in works],
                      "bench_log": [str(b) for b in benches]}, indent=1), file=out)
    return 0


if __name__ == "__main__":  # pragma: no cover - exercised by the subprocess test
    sys.exit(main())
