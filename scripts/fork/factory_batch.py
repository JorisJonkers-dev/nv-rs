#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""The factory's batcher: accepted ports of the factory worker into one reviewed batch pull request against `fork`.

    python3 -I scripts/fork/factory_batch.py plan   [--log FILE ...] [--state DIR] [--min 30] [--max 100]
    python3 -I scripts/fork/factory_batch.py build  [--state DIR] [--env-file FILE] [--status FILE] [--no-coverage]
    python3 -I scripts/fork/factory_batch.py pr     [--state DIR] [--name NAME] [--part-of N] [--dry-run]
    python3 -I scripts/fork/factory_batch.py forget NAME [--state DIR]

Upstream takes native code in batches of 30 to 100 functions, one open pull request at a time (CONTRIBUTING.md). The
worker keeps every accepted port on its own branch (`factory/port-ADDRESS-TOKEN`), cut from `base`; ports of one
family all append to the same suite file, so merging the branches one by one conflicts. This tool:

1. `plan` reads the worker logs and takes the accepted ports that are not batched yet (`batched.json` in the state
   directory) and not dropped before (`dropped.jsonl`). A port whose whole-suite run did not pass, whose branch is
   gone, whose function is already typed on the base, or that a newer port of the same address replaces, is skipped
   with its reason. The rest are grouped by family; families go into the batch oldest first, whole while they fit
   in `--max`; a family larger than `--max` is split, its oldest ports first. Fewer than `--min` functions is no
   batch (exit 1). The plan is `plan.json`.
2. `build` makes a worktree and a branch `factory/batches/NAME` from the base and applies each port's change (`git
   diff BASE PORT_BRANCH`) in address order, one commit per port. A file both the batch and the port changed is
   merged three-way; its conflicts are resolved mechanically only where both sides add lines at the same place
   (both kept: the batch's first, so the lower addresses come first), and any other conflict drops the port, with
   its reason, back to the queue (`requeue.jsonl`). Then the batch's checks run once per touched family through the
   build daemon: `port_check.py FAMILY --all-cases` with every address of the batch (the static gate, verify-sync,
   clippy -D warnings on the touched crates, rustfmt and the family's whole differential suite), with `--full`
   (changed-line coverage and the quality scans) when the build daemon's cargo has `llvm-cov`. The review rules of
   `--full` are not judged here: the batch's reviews happen on the pull request. A failing line is traced with
   `git blame` to the port that wrote it (a line of the base is no port's; the only port that touched the file stands in
   only where blame cannot say); those ports are dropped and
   the batch is built again without them, up to `--rounds` times. A failure no port can be blamed for fails the
   batch, and nothing is dropped. Every check waits while the factory worker's loop estimate (its status file) plus
   one verify (VERIFY_PEAK_GB) would pass its budget, or the machine has less than that plus RESERVE_GB free.
3. `pr` pushes the batch branch and opens the pull request: title `feat(engine-typed): native FAMILIES, N
   functions`, every function by its engine-map name and address, the checks with their results, the mechanical
   conflict resolutions and the dropped ports. It refuses while another factory batch pull request is open. It never
   merges. `--dry-run` prints the title, labels and body instead.
4. `forget NAME` gives a batch's ports back to `plan` (a batch that will not be opened; refused once it has
   its pull request).

The checks use the build daemon variables of the worker's own environment file (`--env-file`, read, never written).
Exit status: 0 done; 1 nothing to do (plan: too few functions; build: the batch failed or emptied; pr: refused);
2 a usage, git or gh failure; 3 no room in the loop budget within `--budget-wait` seconds.
"""
import argparse
import json
import os
import re
import shlex
import signal
import subprocess
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any, cast

FORK = Path(__file__).resolve().parent
REPO = FORK.parent.parent
sys.path.insert(0, str(FORK))
import factory_queue
import factory_worker
import port_tasks

MIN_FUNCTIONS = 30
MAX_FUNCTIONS = 100
ROUNDS = 3
BRANCH_PREFIX = "factory/batches/"
SLUG = "JorisJonkers-dev/nv-rs"
CHECK_TIMEOUT = 7200
BUDGET_WAIT = 6 * 3600
POLL = 30.0
IGNORED_RULES = frozenset({"review", "review-absent"})  # the batch's reviews are on the pull request
NO_ROOM = 3
TAIL = 600
OPEN_LIMIT = 500
NOTHING = "the port changes nothing"
ALREADY = "its change is already on the base"
NOT_REQUEUED = frozenset({NOTHING, ALREADY})  # a retry would give the same: they do not go back to the worker
ADDRESS = re.compile(r"^[0-9a-f]{8}$")
TYPED = re.compile(r"Typed from ([0-9a-f]{8})")

Port = dict[str, Any]
Record = dict[str, Any]
Runner = Callable[..., tuple[int, str]]


class BatchError(Exception):
    """A git, gh or usage failure that ends the command."""


class NoRoom(Exception):
    """The loop budget had no room for a check within the wait."""


def sh(argv: list[Any], cwd: str | Path | None = None, env: dict[str, str] | None = None,
       timeout: float | None = None) -> tuple[int, str]:
    """(exit status, combined output) of one command; a missing program is 127, a timeout 124."""
    try:
        child = subprocess.Popen([str(a) for a in argv], cwd=None if cwd is None else str(cwd), env=env, text=True,
                                 errors="replace", stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                 start_new_session=True)
    except OSError as exc:
        return 127, f"{argv[0]}: {exc}"
    try:
        out, _ = child.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(child.pid, signal.SIGKILL)  # the whole group: a daemon's cargo and its children too
        except ProcessLookupError:
            pass
        out, _ = child.communicate()
        return 124, out or ""
    return child.returncode, out


def git(cwd: Path, *args: str, runner: Runner = sh) -> str:
    code, out = runner(["git", *args], cwd=cwd)
    if code:
        raise BatchError(f"git {' '.join(args)}: {out.strip()[-TAIL:]}")
    return out


def tail(text: str) -> str:
    return text.strip()[-TAIL:]


# The state directory


def production(env: dict[str, str] | None = None) -> Path:
    """The production factory's directory: XDG_STATE_HOME (or ~/.local/state) / nv-factory / prod."""
    found = (os.environ if env is None else env).get("XDG_STATE_HOME")
    home = found or str(Path.home() / ".local" / "state")
    return Path(home) / "nv-factory" / "prod"


def read_json(path: Path, default: Any) -> Any:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return default


def write_json(path: Path, data: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_name(f".{path.name}.tmp")
    temp.write_text(json.dumps(data, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    os.replace(temp, path)


def read_lines(path: Path) -> list[Record]:
    """The JSON objects of a JSON-lines file; a missing file or a broken line gives nothing."""
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        return []
    rows: list[Record] = []
    for line in text.splitlines():
        try:
            row = json.loads(line)
        except ValueError:
            continue
        if isinstance(row, dict):
            rows.append(cast(Record, row))
    return rows


def append_lines(path: Path, rows: list[Record]) -> None:
    if not rows:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "a", encoding="utf-8") as out:
        out.writelines(json.dumps(row, sort_keys=True) + "\n" for row in rows)


def batched(state: Path) -> dict[str, Record]:
    """Port branch -> {address, family, batch, pr}: the ports a batch holds."""
    return cast(dict[str, Record], read_json(state / "batched.json", {}))


def dropped_branches(state: Path) -> set[str]:
    return {str(row.get("branch")) for row in read_lines(state / "dropped.jsonl")}


# plan


def typed_on(repo: Path, base: str, runner: Runner = sh) -> set[str]:
    """Addresses with a typed marker on the base (crates only)."""
    code, out = runner(["git", "grep", "-h", "-o", "-E", "Typed from [0-9a-f]{8}", base, "--", "crates"], cwd=repo)
    return set(TYPED.findall(out)) if code == 0 else set()


def number(value: Any) -> float | None:
    """A JSON number (not a bool) as a float, None for anything else; a missing value is 0."""
    if value is None:
        return 0.0
    return float(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else None


def select(records: list[Record], taken: set[str], exists: Callable[[str], bool], typed: set[str],
           held: dict[str, str] | None = None) -> tuple[list[Port], list[Record]]:
    """(the ports that may be batched, newest per address; the skipped ones with their reason). `held` maps the
    addresses a batch holds already to that batch: a newer port of such an address waits until the batch is
    forgotten, it never goes into a second pull request."""
    latest: dict[str, Port] = {}
    skipped: list[Record] = []
    accepted = [r for r in records if r.get("outcome") == "accepted"]
    ordered: list[Record] = []
    for record in accepted:
        if number(record.get("started")) is None:
            skipped.append({"address": record.get("address"), "reason": "record with a malformed started time"})
        else:
            ordered.append(record)
    for record in sorted(ordered, key=lambda r: number(r.get("started")) or 0.0):
        missing = [key for key in ("address", "family", "port_branch", "base") if not record.get(key)]
        if missing:
            skipped.append({"address": record.get("address"), "reason": f"record without {', '.join(missing)}"})
            continue
        branch, address = str(record["port_branch"]), str(record["address"])
        if branch in taken:
            continue
        full = record.get("full_suite")
        state = cast(dict[str, Any], full).get("state") if isinstance(full, dict) else None
        # no `full_suite` at all: the worker ran without --full, and the batch's own gate runs the whole suite
        broken = "full_suite" in record and (not isinstance(full, dict) or state != "accepted")
        reason = (f"its whole-suite run ended {state}" if broken else
                  f"its address is in batch {held[address]}" if address in (held or {}) else
                  "already typed on the base" if address in typed else
                  "its branch is gone" if not exists(branch) else None)
        if reason:
            skipped.append({"address": address, "branch": branch, "reason": reason})
            continue
        if address in latest:
            skipped.append({"address": address, "branch": latest[address]["branch"],
                            "reason": f"replaced by the newer port {branch}"})
        latest[address] = {"address": address, "family": str(record["family"]), "branch": branch,
                           "base": str(record["base"]), "started": float(record.get("started") or 0)}
    return list(latest.values()), skipped


def form(ports: list[Port], low: int, high: int) -> list[Port]:
    """One batch: whole families oldest first while they fit in `high`; an oversized family alone is split, its
    oldest ports first. Empty when fewer than `low` functions are ready."""
    families: dict[str, list[Port]] = {}
    for port in sorted(ports, key=lambda p: (p["started"], p["address"])):
        families.setdefault(port["family"], []).append(port)
    chosen: list[Port] = []
    for members in families.values():  # in order of each family's oldest port
        if len(chosen) + len(members) <= high:
            chosen += members
        elif not chosen:
            chosen = members[:high]
            break
    return chosen if len(chosen) >= low else []


def plan(logs: list[Path], state: Path, repo: Path, base: str, low: int, high: int, runner: Runner = sh,
         now: float | None = None) -> Record:
    """Read the logs, form one batch and write it to STATE/plan.json; the plan."""
    if not 1 <= low <= high:
        raise BatchError("--min must be at least 1 and at most --max")
    git(repo, "fetch", "-q", base.partition("/")[0], runner=runner)
    records = [row for log in logs for row in read_lines(log)]
    rows = batched(state)
    taken = set(rows) | dropped_branches(state)
    held = {str(row.get("address")): str(row.get("batch")) for row in rows.values()}

    def exists(branch: str) -> bool:
        return runner(["git", "rev-parse", "-q", "--verify", f"refs/heads/{branch}"], cwd=repo)[0] == 0

    ports, skipped = select(records, taken, exists, typed_on(repo, base, runner), held)
    chosen = form(ports, low, high)
    stamp = time.time() if now is None else now
    families: dict[str, int] = {}
    for port in chosen:
        families[port["family"]] = families.get(port["family"], 0) + 1
    result: Record = {"name": time.strftime("%Y%m%d-%H%M%S", time.gmtime(stamp)), "created": round(stamp, 1),
                      "base": base, "status": "ready" if chosen else "waiting", "functions": len(chosen),
                      "families": families, "ready": len(ports), "min": low, "max": high,
                      "ports": sorted(chosen, key=lambda p: p["address"]), "skipped": skipped}
    write_json(state / "plan.json", result)
    return result


# build: applying the ports


def keep_both(ours: list[str], base: list[str], theirs: list[str]) -> list[str] | None:
    """One conflict's resolution when both sides only add lines at the same place: the batch's lines, then the
    port's. Base lines both sides kept unchanged at the start or at the end stay once. None for anything else."""
    n = len(base)
    if n == 0:
        return joined(ours, theirs)
    if ours[:n] == base and theirs[:n] == base:
        return joined(base, ours[n:], theirs[n:])
    if ours[len(ours) - n:] == base and theirs[len(theirs) - n:] == base:
        return joined(ours[:len(ours) - n], theirs[:len(theirs) - n], base)
    return None


def joined(*chunks: list[str]) -> list[str]:
    """The chunks one after the other; a chunk that ends without a newline gets one when more lines follow."""
    out: list[str] = []
    for chunk in chunks:
        if out and not out[-1].endswith("\n") and chunk:
            out[-1] += "\n"
        out += chunk
    return out


def resolve(merged: str) -> tuple[str | None, int]:
    """`git merge-file --diff3` output with its conflicts resolved by `keep_both`: (the text, conflicts resolved),
    or (None, n) when a conflict cannot be resolved mechanically."""
    lines = merged.splitlines(keepends=True)
    out: list[str] = []
    resolved = 0
    at = 0
    while at < len(lines):
        if not lines[at].startswith("<<<<<<< "):
            out.append(lines[at])
            at += 1
            continue
        parts: dict[str, list[str]] = {"ours": [], "base": [], "theirs": []}
        part = "ours"
        at += 1
        while at < len(lines) and not lines[at].startswith(">>>>>>> "):
            line = lines[at]
            if line.startswith("||||||| ") and part == "ours":
                part = "base"
            elif line.rstrip("\r\n") == "=======" and part == "base":
                part = "theirs"
            else:
                parts[part].append(line)
            at += 1
        both = keep_both(parts["ours"], parts["base"], parts["theirs"]) if at < len(lines) else None
        if both is None:
            return None, resolved
        out = joined(out, both)
        resolved += 1
        at += 1
    return "".join(out), resolved


def blob(cwd: Path, rev: str, path: str, runner: Runner = sh) -> str | None:
    """The blob id of `rev:path`, None when the path is not there."""
    code, out = runner(["git", "rev-parse", "-q", "--verify", f"{rev}:{path}"], cwd=cwd)
    return out.strip() if code == 0 and out.strip() else None


def merge_file(worktree: Path, port: Port, path: str, binary: bool, runner: Runner = sh) -> tuple[str | None, int]:
    """Apply the port's change of one file to the batch: (why it cannot be applied or None, conflicts resolved)."""
    base_id, theirs_id = blob(worktree, port["base"], path, runner), blob(worktree, port["branch"], path, runner)
    ours_id = blob(worktree, "HEAD", path, runner)
    if ours_id == theirs_id:
        return None, 0
    if ours_id == base_id:  # the batch has not changed it: the port's version as it is
        if theirs_id is None:
            git(worktree, "rm", "-q", "--", path, runner=runner)
        else:
            git(worktree, "checkout", port["branch"], "--", path, runner=runner)
        return None, 0
    if binary:
        return "a binary file the batch changed too", 0
    if theirs_id is None:
        return "the port deletes a file the batch changed", 0
    if ours_id is None:
        return "the port changes a file the batch deleted", 0
    if base_id is None:
        return "the batch and the port both add this file", 0
    code, merged = runner(["git", "merge-file", "-p", "--diff3", "-L", "batch", "-L", "base", "-L", "port",
                           "--object-id", ours_id, base_id, theirs_id], cwd=worktree)
    if code < 0 or code > 127:
        raise BatchError(f"git merge-file {path}: {tail(merged)}")
    text, resolved = resolve(merged) if code else (merged, 0)
    if text is None:
        return "a conflict that is not two additions at the same place", resolved
    (worktree / path).write_text(text, encoding="utf-8")
    git(worktree, "add", "--", path, runner=runner)
    return None, resolved


def apply_port(worktree: Path, port: Port, runner: Runner = sh) -> str | None:
    """Apply one port onto the batch and commit it; why it cannot be applied (the batch is left as it was) or None.
    Sets the port's `files`, `commit` and `resolved` (files whose conflicts were resolved by keeping both)."""
    rows = git(worktree, "diff", "--numstat", "-z", "--no-renames", port["base"], port["branch"], runner=runner)
    changes = [(row.split("\t", 2)[2], row.startswith("-\t-\t")) for row in rows.split("\0") if row.count("\t") >= 2]
    resolved_in: list[str] = []
    port["files"], port["resolved"] = [path for path, _ in changes], resolved_in
    if not changes:
        return NOTHING
    for path, binary in changes:
        why, resolved = merge_file(worktree, port, path, binary, runner)
        if why:
            git(worktree, "reset", "-q", "--hard", "HEAD", runner=runner)
            git(worktree, "clean", "-fdq", runner=runner)
            return f"conflict in {path}: {why}"
        if resolved:
            resolved_in.append(path)
    if runner(["git", "diff", "--cached", "--quiet"], cwd=worktree)[0] == 0:
        return ALREADY
    message = f"feat(engine-typed): native {port.get('name') or port['address']} ({port['address']})"
    body = f"Family {port['family']}, port branch {port['branch']}."
    if resolved_in:
        body += " Both sides kept where the batch and the port add at the same place: " + ", ".join(resolved_in)
    git(worktree, "commit", "-q", "-m", message, "-m", body, runner=runner)
    port["commit"] = git(worktree, "rev-parse", "HEAD", runner=runner).strip()
    return None


# build: the checks


def read_env(path: Path) -> dict[str, str]:
    """`KEY=VALUE` lines (an `export ` in front is allowed, the value is shell-quoted) of an environment file."""
    out: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.strip().removeprefix("export ").strip()
        key, sep, value = line.partition("=")
        if not sep or line.startswith("#") or not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", key):
            continue
        words = shlex.split(value) if value.strip() else [""]
        out[key] = words[0] if words else ""
    return out


def alive(pid: int) -> bool:
    if pid <= 0:
        return False
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def no_room(status: Path, need: float, is_alive: Callable[[int], bool] = alive,
            free: Callable[[], float] = factory_worker.available_gb) -> str | None:
    """Why a check of `need` GB may not start now, or None (free memory that cannot be read counts as none). The factory worker's loop estimate plus `need` must stay
    within its budget while it runs, and the machine must keep RESERVE_GB free beyond `need`."""
    data = read_json(status, None)
    if isinstance(data, dict):
        worker = cast(dict[str, Any], data)
        loop, budget = float(worker.get("loop_gb") or 0), float(worker.get("budget_gb") or factory_worker.LOOP_BUDGET_GB)
        if is_alive(int(worker.get("pid") or 0)) and loop + need > budget:
            return f"the factory worker holds {loop:g} GB of its {budget:g} GB budget"
    available = free()
    if available < need + factory_worker.RESERVE_GB:
        return f"{available:.1f} GB free, a check needs {need + factory_worker.RESERVE_GB:g}"
    return None


def waiter(status: Path, limit: float, sleep: Callable[[float], None] = time.sleep,
           check: Callable[[Path, float], str | None] = no_room, clock: Callable[[], float] = time.time
           ) -> Callable[[], None]:
    """A wait for room for one verify-sized check; NoRoom past `limit` seconds."""
    def wait() -> None:
        started = clock()
        while True:
            why = check(status, factory_worker.VERIFY_PEAK_GB)
            if why is None:
                return
            if clock() - started >= limit:
                raise NoRoom(why)
            print(f"factory_batch: waiting: {why}", file=sys.stderr)
            sleep(POLL)
    return wait


def coverage_available(worktree: Path, env: dict[str, str], runner: Runner = sh) -> bool:
    """Whether the build daemon's cargo has llvm-cov (what `port_check.py --full` needs)."""
    code, _ = runner([sys.executable, "-I", FORK / "build_daemon.py", "run", "--", "llvm-cov", "--version"],
                     cwd=worktree, env=env, timeout=600)
    return code == 0


def check_family(worktree: Path, family: str, base: str, addresses: list[str], full: bool, env: dict[str, str],
                 runner: Runner = sh) -> Record:
    """The batch's gate for one family: its result with the verdict (None when the gate printed none)."""
    argv: list[Any] = [sys.executable, "-I", "scripts/fork/port_check.py", family, "--base", base, "--all-cases"]
    argv += [item for address in addresses for item in ("--address", address)]
    argv += ["--full"] if full else []
    started = time.time()
    code, out = runner(argv, cwd=worktree, env=env, timeout=CHECK_TIMEOUT)
    verdict = factory_queue.read_verdict(out)
    result: Record = {"family": family, "mode": "full" if full else "fast", "exit": code,
                      "seconds": round(time.time() - started, 1), "verdict": verdict}
    if verdict is None:
        result["tail"] = tail(out)
    return result


def blame(worktree: Path, finding: dict[str, Any], ports: list[Port], runner: Runner = sh) -> Port | None:
    """The port a failing line came from: `git blame` of the line. A line blame gives to the base, or to no port, is
    nobody's (None). Only when there is no line, or blame itself fails, the only port that touched the file."""
    path, line = str(finding.get("file") or ""), int(finding.get("line") or 0)
    if path and line > 0:
        code, out = runner(["git", "blame", "--porcelain", "-L", f"{line},{line}", "HEAD", "--", path], cwd=worktree)
        if code == 0:
            commit = out.split(" ", 1)[0]
            return next((port for port in ports if port.get("commit") == commit), None)
    touching = [port for port in ports if path in port.get("files", [])]
    return touching[0] if len(touching) == 1 else None


def counted(verdict: dict[str, Any]) -> list[dict[str, Any]]:
    """The failures of a verdict that count here: not the review rules."""
    return [f for f in cast(list[dict[str, Any]], verdict["failures"]) if f.get("rule") not in IGNORED_RULES]


def inconsistent(result: Record) -> str | None:
    """Why a verdict with no counted failure still is no pass, or None. The gate's contract (port_check.verdict): pass
    is `no failures at all`, a check is ok when it found none, the exit status is 0 exactly when it passes. Only the
    review rules, which are judged on the pull request, may fail a batch's gate."""
    verdict = cast(dict[str, Any], result["verdict"])
    if counted(verdict):
        return None
    failed = [str(c.get("id")) for c in cast(list[dict[str, Any]], verdict.get("checks") or [])
              if c.get("id") != "review" and not c.get("ok", True)]
    if failed:
        return f"checks {', '.join(failed)} failed with no failure to blame"
    if verdict["failures"] == [] and not verdict["pass"]:
        return "the verdict is no pass and lists no failure"
    if (result["exit"] == 0) != verdict["pass"]:
        return f"exit {result['exit']} does not match the verdict (pass {verdict['pass']})"
    return None


def judge(worktree: Path, results: list[Record], ports: list[Port], runner: Runner = sh
          ) -> tuple[dict[str, str], list[str]]:
    """(port branch -> why it is dropped, failures no port can be blamed for) of one round's results."""
    culprits: dict[str, str] = {}
    orphans: list[str] = []
    for result in results:
        verdict = result["verdict"]
        if verdict is None:
            orphans.append(f"{result['family']}: the gate gave no verdict (exit {result['exit']}): {result['tail']}")
            continue
        odd = inconsistent(result)
        if odd:
            orphans.append(f"{result['family']}: {odd}")
        for finding in counted(verdict):
            where = f"{finding.get('rule')} {finding.get('file')}:{finding.get('line')}"
            what = f"{where}: {str(finding.get('message', ''))[:300]}"
            port = blame(worktree, finding, ports, runner)
            if port is None:
                orphans.append(f"{result['family']}: {what}")
            else:
                culprits.setdefault(port["branch"], f"check {what}")
    return culprits, orphans


def summary(result: Record) -> Record:
    """A check result for the record: the checks that ran and the failures that count."""
    verdict = result["verdict"]
    out: Record = {k: result[k] for k in ("family", "mode", "exit", "seconds")}
    if verdict is None:
        out.update({"pass": False, "tail": result["tail"]})
        return out
    failures = counted(verdict)
    checks = [c for c in cast(list[dict[str, Any]], verdict.get("checks") or []) if c.get("id") != "review"]
    out.update({"pass": not failures and inconsistent(result) is None, "checks": checks, "failures": failures[:20]})
    return out


def requeue_rows(dropped: list[Record], tasks: Path) -> list[Record]:
    """Task rows for the dropped ports: the row of the tasks file when it has one, else address and family."""
    rows = {str(row.get("address")): row for row in read_lines(tasks)} if dropped else {}
    out: list[Record] = []
    for drop in dropped:
        if drop["reason"] in NOT_REQUEUED:
            continue
        row = dict(rows.get(drop["address"]) or {"address": drop["address"], "family": drop["family"]})
        row["requeued"] = drop["reason"]
        out.append(row)
    return out


def build(state: Path, repo: Path, worktrees: Path, env: dict[str, str], wait: Callable[[], None], tasks: Path,
          rounds: int = ROUNDS, coverage: bool = True, runner: Runner = sh) -> Record:
    """Build the planned batch and check it; its record (STATE/batches/NAME.json). One build at a time: a lock
    file with the pid of the building process (a lock of a dead process is taken over)."""
    lock = state / "build.lock"
    lock.parent.mkdir(parents=True, exist_ok=True)
    # the lock appears with its pid already in it (written aside, then hard-linked into place), so a reader never
    # sees an empty lock of a live build
    mine = lock.with_name(f"build.lock.{os.getpid()}")
    mine.write_text(str(os.getpid()), encoding="utf-8")
    try:
        while True:
            try:
                os.link(mine, lock)
                break
            except FileExistsError:
                try:
                    seen = lock.read_text(encoding="utf-8")
                    holder = int(seen.strip() or 0)
                except (OSError, ValueError):
                    seen, holder = None, 0
                if alive(holder):
                    raise BatchError(f"another build is running (pid {holder})") from None
                try:  # take over only the stale lock just read, not one another build put there since
                    if lock.read_text(encoding="utf-8") == seen or seen is None:
                        lock.unlink()
                except FileNotFoundError:
                    pass
    finally:
        mine.unlink(missing_ok=True)
    try:
        return build_batch(state, repo, worktrees, env, wait, tasks, rounds, coverage, runner)
    finally:
        lock.unlink(missing_ok=True)


def build_batch(state: Path, repo: Path, worktrees: Path, env: dict[str, str], wait: Callable[[], None], tasks: Path,
                rounds: int, coverage: bool, runner: Runner) -> Record:
    planned = cast(Record, read_json(state / "plan.json", {}))
    if planned.get("status") != "ready" or not planned.get("ports"):
        raise BatchError("no ready plan: run `plan` first")
    name = str(planned["name"])
    record_path = state / "batches" / f"{name}.json"
    if record_path.exists():
        raise BatchError(f"batch {name} is built already: run `plan` again")
    branch, worktree = f"{BRANCH_PREFIX}{name}", worktrees / f"factory-batch-{name}"
    git(repo, "fetch", "-q", str(planned["base"]).partition("/")[0], runner=runner)
    base = git(repo, "rev-parse", str(planned["base"]), runner=runner).strip()
    # a build that died before it wrote its record left its worktree and branch behind: they are nobody's
    runner(["git", "worktree", "remove", "--force", str(worktree)], cwd=repo)
    runner(["git", "worktree", "prune"], cwd=repo)
    runner(["git", "branch", "-D", branch], cwd=repo)
    git(repo, "worktree", "add", "-q", "-b", branch, str(worktree), base, runner=runner)
    names = port_tasks.map_rows(worktree)
    ports: list[Port] = sorted((dict(p) for p in cast(list[Port], planned["ports"])), key=lambda p: p["address"])
    for port in ports:
        port["name"] = names.get(port["address"], (0, ""))[1]
    record: Record = {"name": name, "branch": branch, "worktree": str(worktree), "base": base,
                      "base_ref": planned["base"], "status": "failed", "rounds": [], "dropped": [], "coverage": None,
                      "pr": None}
    dropped: list[Record] = []

    def drop(port: Port, reason: str) -> None:
        dropped.append({"address": port["address"], "family": port["family"], "branch": port["branch"],
                        "batch": name, "reason": reason, "at": round(time.time(), 1)})

    for number in range(1, rounds + 1):
        git(worktree, "reset", "-q", "--hard", base, runner=runner)
        git(worktree, "clean", "-fdq", runner=runner)
        kept: list[Port] = []
        for port in ports:
            why = apply_port(worktree, port, runner)
            if why:
                drop(port, why)
            else:
                kept.append(port)
        ports = kept
        if not ports:
            record["status"] = "empty"
            break
        if record["coverage"] is None:
            wait()
            record["coverage"] = coverage and coverage_available(worktree, env, runner)
        addresses = sorted(p["address"] for p in ports)
        results: list[Record] = []
        for family in sorted({p["family"] for p in ports}):
            wait()
            results.append(check_family(worktree, family, base, addresses, bool(record["coverage"]), env, runner))
        culprits, orphans = judge(worktree, results, ports, runner)
        record["rounds"].append({"round": number, "functions": len(ports), "checks": [summary(r) for r in results],
                                 "blamed": culprits, "unblamed": orphans})
        if orphans:
            record["reason"] = "failures no port can be blamed for"
            break
        if not culprits:
            record["status"] = "ready"
            break
        for port in ports:
            if port["branch"] in culprits:
                drop(port, culprits[port["branch"]])
        ports = [p for p in ports if p["branch"] not in culprits]
    else:
        record["reason"] = f"still failing after {rounds} rounds"
    record["ports"] = ports
    record["dropped"] = dropped
    append_lines(state / "dropped.jsonl", dropped)
    append_lines(state / "requeue.jsonl", requeue_rows(dropped, tasks))
    if record["status"] == "ready":
        taken = batched(state)
        for port in ports:
            taken[port["branch"]] = {"address": port["address"], "family": port["family"], "batch": name, "pr": None}
        write_json(state / "batched.json", taken)
    write_json(record_path, record)
    return record


# pr


def title(ports: list[Port]) -> str:
    """`feat(engine-typed): native FAMILIES, N functions`, the largest families first."""
    counts: dict[str, int] = {}
    for port in ports:
        counts[port["family"]] = counts.get(port["family"], 0) + 1
    families = sorted(counts, key=lambda f: (-counts[f], f))
    if len(families) > 3:
        more = len(families) - 3
        named = f"{', '.join(families[:3])} and {more} more {'family' if more == 1 else 'families'}"
    elif len(families) > 1:
        named = f"{', '.join(families[:-1])} and {families[-1]}"
    else:
        named = families[0]
    noun = "function" if len(ports) == 1 else "functions"
    return f"feat(engine-typed): native {named}, {len(ports)} {noun}"


def size_label(count: int) -> str:
    return "size:S" if count < MIN_FUNCTIONS else "size:M" if count <= 50 else "size:L"


def body(record: Record, part_of: int | None) -> str:
    """The pull request's body: the functions, the checks with their results, the resolutions and the drops."""
    ports = sorted(cast(list[Port], record["ports"]), key=lambda p: p["address"])
    families = sorted({p["family"] for p in ports})
    noun = "family" if len(families) == 1 else "families"
    lines = ["## What", "", (f"{len(ports)} functions of the porting factory made native in {len(families)} {noun} "
                             f"({', '.join(families)}):"), "", "| Address | Engine-map name | Family |",
             "| --- | --- | --- |"]
    lines += [f"| `{p['address']}` | `{p.get('name') or 'unnamed'}` | {p['family']} |" for p in ports]
    lines += ["", "## Why", ""]
    if part_of:
        lines += [f"Part of #{part_of}.", ""]
    coverage = (", changed-line coverage and the quality scans" if record.get("coverage") else
                "; coverage was not available")
    lines += [("Each function was ported and verified on its own by the factory worker (its family's cases, then the "
               "whole suite). Upstream takes native code in batches of 30 to 100 functions, so the accepted ports are "
               f"applied here in address order on `fork` at `{str(record['base'])[:10]}`, one commit per function, "
               "and checked together."), "", "## How it was checked", "",
              ("The checks ran on the whole batch, once per round, through the build daemon: `port_check.py FAMILY "
               "--all-cases` with every address of the batch, per family (static gate, verify-sync, clippy -D "
               f"warnings on the touched crates, rustfmt, the family's whole differential suite{coverage}). A port "
               "whose lines failed was dropped and the batch built again without it."), ""]
    for round_ in cast(list[Record], record["rounds"]):
        lines.append(f"Round {round_['round']} ({round_['functions']} functions):")
        for check in cast(list[Record], round_["checks"]):
            ran = ", ".join(f"{c['id']} {'ok' if c['ok'] else 'failed'}"
                            for c in cast(list[Record], check.get("checks") or []))
            lines.append(f"- {check['family']} ({check['mode']}): {'pass' if check['pass'] else 'fail'}, "
                         f"{check['seconds']:g} s" + (f": {ran}" if ran else ""))
        for branch, why in cast(dict[str, str], round_["blamed"]).items():
            lines.append(f"  - dropped {branch.removeprefix('factory/port-').split('-')[0]}: {why}")
        lines.append("")
    resolved = [p for p in ports if p.get("resolved")]
    if resolved:
        lines += ["## Conflicts resolved", "", ("Where the batch and a port added lines at the same place, both "
                                                 "were kept, the lower address first:"), ""]
        lines += [f"- `{p['address']}`: {', '.join(p['resolved'])}" for p in resolved]
        lines.append("")
    drops = cast(list[Record], record["dropped"])
    if drops:
        lines += ["## Dropped", "", "These went back to the queue:", ""]
        lines += [f"- `{d['address']}` ({d['family']}): {d['reason']}" for d in drops]
        lines.append("")
    return "\n".join(lines)


def latest_ready(state: Path, name: str | None) -> Record:
    paths = [state / "batches" / f"{name}.json"] if name else sorted((state / "batches").glob("*.json"))
    for path in reversed(paths):
        record = read_json(path, None)
        if isinstance(record, dict) and cast(Record, record).get("status") == "ready":
            return cast(Record, record)
    raise BatchError(f"no ready batch{' ' + name if name else ''}: run `build` first")


def open_batches(slug: str, runner: Runner = sh) -> list[str]:
    """The open factory batch pull requests (their URLs)."""
    code, out = runner(["gh", "pr", "list", "-R", slug, "--state", "open", "--limit", str(OPEN_LIMIT + 1), "--json",
                        "headRefName,url"])
    if code:
        raise BatchError(f"gh pr list: {tail(out)}")
    rows = cast(list[dict[str, str]], json.loads(out or "[]"))
    if len(rows) > OPEN_LIMIT:  # one more than asked for: the list is cut short, a batch could be missing from it
        raise BatchError(f"more than {OPEN_LIMIT} open pull requests: cannot tell whether a batch is open")
    return [row["url"] for row in rows if row.get("headRefName", "").startswith(BRANCH_PREFIX)]


def labels(slug: str, count: int, runner: Runner = sh) -> list[str]:
    """The labels of a batch pull request that the repository has."""
    code, out = runner(["gh", "label", "list", "-R", slug, "--limit", "500", "--json", "name"])
    if code:
        raise BatchError(f"gh label list: {tail(out)}")
    have = {row["name"] for row in cast(list[dict[str, str]], json.loads(out or "[]"))}
    return [label for label in ("enhancement", size_label(count)) if label in have]


def pr(state: Path, repo: Path, name: str | None, slug: str, assignee: str, part_of: int | None, dry_run: bool,
       runner: Runner = sh, out: Any = sys.stdout) -> int:
    """Push the newest ready batch (or NAME) and open its pull request; 1 while another batch pull request is open."""
    record = latest_ready(state, name)
    if record.get("pr"):
        raise BatchError(f"batch {record['name']} has its pull request: {record['pr']}")
    ports = cast(list[Port], record["ports"])
    if not ports:
        raise BatchError(f"batch {record['name']} holds no function")
    head, text, wanted = title(ports), body(record, part_of), labels(slug, len(ports), runner)
    already = open_batches(slug, runner)
    if dry_run:
        print(json.dumps({"title": head, "labels": wanted, "branch": record["branch"], "open": already}, indent=2),
              file=out)
        print(text, file=out)
        return 0
    if already:
        print(f"factory_batch: a factory batch pull request is open: {', '.join(already)}", file=sys.stderr)
        return 1
    worktree = Path(record["worktree"])
    git(worktree, "push", "-q", "-u", "origin", record["branch"], runner=runner)
    argv = ["gh", "pr", "create", "-R", slug, "--base", str(record["base_ref"]).partition("/")[2] or "fork",
            "--head", record["branch"], "--title", head, "--body", text, "--assignee", assignee]
    for label in wanted:
        argv += ["--label", label]
    code, answer = runner(argv, cwd=worktree)
    if code:
        raise BatchError(f"gh pr create: {tail(answer)}")
    record["pr"] = answer.strip().splitlines()[-1] if answer.strip() else "opened"
    write_json(state / "batches" / f"{record['name']}.json", record)
    taken = batched(state)
    for port in ports:
        if port["branch"] in taken:
            taken[port["branch"]]["pr"] = record["pr"]
    write_json(state / "batched.json", taken)
    runner(["git", "worktree", "remove", "--force", worktree], cwd=repo)
    print(record["pr"], file=out)
    return 0


def forget(state: Path, name: str) -> int:
    """Give a batch's ports back to `plan`; the number given back."""
    taken = batched(state)
    opened = {str(row["pr"]) for row in taken.values() if row.get("batch") == name and row.get("pr")}
    record = read_json(state / "batches" / f"{name}.json", None)
    if isinstance(record, dict) and cast(Record, record).get("pr"):
        opened.add(str(cast(Record, record)["pr"]))
    if opened:
        raise BatchError(f"batch {name} has its pull request ({', '.join(sorted(opened))}): close it first")
    kept = {branch: row for branch, row in taken.items() if row.get("batch") != name}
    write_json(state / "batched.json", kept)
    record_path = state / "batches" / f"{name}.json"
    if isinstance(record, dict):
        cast(Record, record)["status"] = "forgotten"
        write_json(record_path, record)
    return len(taken) - len(kept)


def main(argv: list[str] | None = None, runner: Runner = sh, out: Any = sys.stdout,
         wait_factory: Callable[[Path, float], Callable[[], None]] = waiter,
         check: Callable[[dict[str, str], int], list[str]] = factory_worker.preflight) -> int:
    prod = production()
    parser = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    parser.add_argument("command", choices=("plan", "build", "pr", "forget"))
    parser.add_argument("name", nargs="?", help="the batch (forget; pr: default the newest ready one)")
    parser.add_argument("--state", default=str(prod / "batch"), help="the batcher's state directory")
    parser.add_argument("--log", action="append", help="a worker log (repeatable; default the production one)")
    clone = factory_worker.main_clone(REPO, runner)
    parser.add_argument("--repo", default=str(clone), help="the main clone, which holds the port branches")
    parser.add_argument("--worktrees", default=str(factory_worker.default_worktrees(clone)))
    parser.add_argument("--base", default="origin/fork")
    parser.add_argument("--min", type=int, default=MIN_FUNCTIONS)
    parser.add_argument("--max", type=int, default=MAX_FUNCTIONS)
    parser.add_argument("--rounds", type=int, default=ROUNDS)
    parser.add_argument("--env-file", default=str(prod / "sandbox.env"), help="the worker's build daemon variables")
    parser.add_argument("--status", default=str(prod / "work" / "status.json"), help="the worker's live status")
    parser.add_argument("--tasks", default=str(prod / "tasks.jsonl"), help="task rows for the requeue file")
    parser.add_argument("--budget-wait", type=float, default=BUDGET_WAIT)
    parser.add_argument("--no-coverage", action="store_true", help="never run port_check --full")
    parser.add_argument("--slug", default=SLUG)
    parser.add_argument("--assignee", default="ExtraToast")
    parser.add_argument("--part-of", type=int, help="the tracking issue the pull request is part of")
    parser.add_argument("--dry-run", action="store_true", help="pr: print the title, labels and body only")
    args = parser.parse_args(argv)
    state = Path(args.state)
    try:
        if args.command == "plan":
            logs = [Path(p) for p in args.log or [str(prod / "work" / "worker-log.jsonl")]]
            result = plan(logs, state, Path(args.repo), args.base, args.min, args.max, runner)
            print(json.dumps({k: result[k] for k in ("name", "status", "functions", "families", "ready")}
                             | {"skipped": len(result["skipped"])}, sort_keys=True), file=out)
            return 0 if result["status"] == "ready" else 1
        if args.command == "build":
            env = {**os.environ, **read_env(Path(args.env_file))}
            for warning in check(env, 1):
                print(f"factory_batch: warning: {warning}", file=sys.stderr)
            record = build(state, Path(args.repo), Path(args.worktrees), env,
                           wait_factory(Path(args.status), args.budget_wait), Path(args.tasks), args.rounds,
                           not args.no_coverage, runner)
            print(json.dumps({"name": record["name"], "status": record["status"], "functions": len(record["ports"]),
                              "dropped": len(record["dropped"]), "branch": record["branch"]}, sort_keys=True), file=out)
            return 0 if record["status"] == "ready" else 1
        if args.command == "pr":
            return pr(state, Path(args.repo), args.name, args.slug, args.assignee, args.part_of, args.dry_run, runner, out)
        if not args.name:
            raise BatchError("forget needs the batch name")
        print(json.dumps({"forgotten": forget(state, args.name)}), file=out)
        return 0
    except NoRoom as exc:
        print(f"factory_batch: no room in the loop budget: {exc}", file=sys.stderr)
        return NO_ROOM
    except (OSError, ValueError, BatchError, factory_worker.WorkerError) as exc:
        print(f"factory_batch: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":  # pragma: no cover - exercised by the subprocess test
    sys.exit(main())
