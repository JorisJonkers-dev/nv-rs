#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""The factory's worker: real port tasks end to end, from a sized task to a verified attempt, one JSON line per task.

    python3 -I scripts/fork/factory_worker.py run  --tasks TASKS.jsonl --pool POOL.json [options]
    python3 -I scripts/fork/factory_worker.py tick --tasks TASKS.jsonl --pool POOL.json [options]

TASKS.jsonl holds rows of `port_tasks.py list`. Each task is checked again with `port_tasks.py check` right before it
is dispatched (its size, and never an address of the frozen benchmark). Per task:

1. a worktree from `--base` (default origin/fork) under `--worktrees`, at a stable slot path (`factory-slot-N`, see
   `Worker.worktree_slot`: the verifier's build cache then serves the crates the task does not change), and a history-free export of the same tree for
   the model's write run, so the run never touches the clone;
2. the model pool (`model_pool.run_pool`: free models, and subsidised ones allowed by name) runs the implementer prompt (`factory_queue.py prompt` plus
   the task) in the export; a round where no model was available does not use up an attempt (up to
   `--unavailable-waits` such rounds, each waiting for the first parked model to come back);
3. the run's change is applied to the worktree, formatted (`porting_agent.format_rust`), its divergence declared
   (`port_divergence.py`) and committed: source changes only, so a stray file stays untracked for the gate to name;
4. `factory_queue.py submit` and `verify --lab-timeout` verify the attempt; their cargo goes wherever the caller's
   build-daemon variables send it (the sandboxed verifier, `verifier.py cargo`, see docs/fork/PORTING-LOOP.md);
5. a rejected attempt's feedback goes into the next prompt, up to `--attempts`, the code kept: the fast gate's lines,
   the coverage gate's uncovered lines or the fuzz gate's failing case (the verifier runs them in that order, each only
   when the one before passed, so an accepted attempt passed all three); an accepted one runs the whole suite once
   more (`verify --full --no-gates`, recorded, not gating) and keeps its branch. The last attempt runs on the
   last-attempt pool (`--last-attempt-pool`, default claude-haiku-5-5 through the claude client), or on the normal
   pool when that one cannot take it; `pool` in the attempt says which (`pool`, `last`, `last>pool`);
6. the export, the worktree, its kept verifier target and (unless accepted) its branch are removed, and the task fails
   as `infra` when a container, a sandbox or a target of its own is left.

Every attempt gets exactly one class: `ok`, `model-wrong` (the gate or the cases reject it, or the model changed
nothing; `gate` says which stage: `static`, `fast`, `hidden`, `control`, `coverage` or `fuzz`), `model-unavailable`, `model-timeout` or `infra` (a harness, gate, sandbox, cleanup or feedback fault: a
verdict the queue cannot read, a diff that does not apply, feedback that names no place or carries a home path). A
task is clean when none of its attempts is `infra`. A task that no model could take (every attempt
`model-unavailable`) is `deferred`, not rejected: `run` tries it again after the pool's first back-in time, and
`tick` leaves it off the done list, due again at that time (`deferred.json` beside it). The log (`--log`) gets one JSON line per task with the stage
times (queue wait, model, verifier wait, verify), the attempts (each with its start and end time and every try of the
pool: route, cost class, class, seconds, reported cost and tokens), the outcome and the disk. Every try also goes to the
cost ledger (`--cost-ledger`, default WORK/cost-ledger.jsonl, see `cost_ledger.py`) with its list-price estimate. The
live status file (`--status`, default WORK/status.json) is replaced atomically on every stage change: each task in
flight with its slot, stage (queued, setup, waiting-model, model, waiting-verify, verify, full-suite, cleanup),
attempt, route and times, and the loop's model and verify counts against its budget. It is written in-process, with no
extra process; while a model runs, its route is the pool's first healthy entry until the pool answers (`route_known`).
The work directory is added to the factory's run registry (`factory_registry.py`), where the progress page finds it.

Before the first task the build setup is checked (`preflight`), and BREAKER tasks in a row that fail as infra stop
the run (`halted`, exit HALTED) instead of failing the whole queue. `run` works through every task with `--n-impl`
tasks at a time. A task holds a model slot while its model runs and a
verify slot while its attempt is verified: at most `--verify-slots` verifies run at once (default: as many as the
memory allows, see `verify_slots_for`). A slot is taken only while the loop's estimate (MODEL_GB per model run going
on, VERIFY_PEAK_GB per verify going on; a task between the two holds neither) stays within LOOP_BUDGET_GB and the
machine keeps RESERVE_GB free beyond the new run, so model runs, which cost little memory, can be many while the
verifies, which cost much, are few. A slot not had within SLOT_WAIT makes the attempt an infra failure. Give the build daemon
at least as many slots (`NV_BUILD_SLOTS`) as there are verify slots, or the verifies queue there. `tick` is one round for `factory_service.py` (its
`--tick`): the next `--n-impl` tasks not in the done list (`--state`), printing `null` when none is left and exiting 3
when no model could take any of them, so the service backs off.
"""
import argparse
import contextlib
import fcntl
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import uuid
from collections.abc import Callable, Iterator
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from io import StringIO
from pathlib import Path
from typing import Any, cast

FORK = Path(__file__).resolve().parent
REPO = FORK.parent.parent
sys.path.insert(0, str(FORK))
import build_daemon
import cost_ledger
import factory_queue
import factory_registry
import model_pool
import port_divergence
import port_tasks
import porting_agent
import verifier

N_IMPL = 12  # tasks in flight: twelve model runs and two verifies fit the budget (see the porting loop docs)
ATTEMPTS = 3
MODEL_TIMEOUT = 660
LAB_TIMEOUT = 180
VERIFY_TIMEOUT = 1200
UNAVAILABLE_WAITS = 4
LOOP_BUDGET_GB = 40.0  # what the loop's own model runs and verifies may hold at once
MODEL_GB = 1.8  # one model run's sandbox (measured: ten took 16.75 GB, about 1.7 GB each)
VERIFY_PEAK_GB = 8.5  # one verify's container at its peak (measured: up to 8.0 GB, the test build)
RESERVE_GB = 6.0  # what the machine keeps free whatever the loop's estimate says
VERIFY_SLOTS_MAX = 6
SLOT_WAIT = 1800  # seconds a model or verify slot is waited for before the attempt is an infra failure
WORKTREE_SLOTS = 64  # stable worktree paths: at most this many tasks of all workers on the machine at once
LIMITED = 3
HALTED = 4  # the circuit breaker stopped the run: BREAKER tasks in a row failed as infra
BREAKER = 3  # tasks in a row whose every attempt is infra before the run stops
# A gate's output that is the harness failing, not the code: never feedback for a model
# Only forms the harness itself prints: a build's own "No such file or directory" or "Permission denied" (an
# include_str! of a missing file, a bad path in the code) is the model's to fix and stays feedback.
# The gate keeps one line of a failed tool's output, its last: for a traceback that is the exception line, so the
# header and the `File` lines rarely come along; each form is matched on its own line.
HARNESS = re.compile(r"python[0-9.]*: can't open file|(?:^|[\s:])(?:verifier|build daemon|build_daemon\.py): |"
                     r"build daemon did not start|Traceback \(most recent call last\).*scripts/fork/|"
                     r"File \"[^\"]*scripts/fork/|\b\w+(?:Error|Exception): .*scripts/fork/")
MISSING_MODULE = re.compile(r"ModuleNotFoundError: No module named '([\w.]+)'")
OUR_MODULES = frozenset(path.stem for path in FORK.glob("*.py"))  # a missing one is the harness's fault
DEFER_ROUNDS = 3  # `run` tries a deferred task again at most this often
HOME_PATH = re.compile(r"/home/|/Users/|~/|/tmp/")
PLACED = re.compile(r"^[a-z][a-z0-9-]* [^ /~][^ ]*:\d+: ")
SUMMARY = re.compile(r"could not compile .* due to \d+ previous error|aborting due to")
SOURCES = ("crates/engine-typed/src/", "crates/engine/tests/")
# The pool of a task's last attempt (`--last-attempt-pool` replaces it): Claude Haiku through the `claude` client, which
# runs on the Claude subscription login, never an API key. The owner allows this model by name for the last attempt.
LAST_ATTEMPT_POOL: tuple[dict[str, str], ...] = (
    {"client": "claude", "model": "claude-haiku-5-5", "family": "anthropic", "cost_class": "subsidised"},)
LAST_ATTEMPT_PAID = ("claude-haiku-5-5",)
REFUSED = ("invalid-input", "policy-refused")  # a gateway reason: it refused the request, not the model

Task = dict[str, Any]
Record = dict[str, Any]
Runner = Callable[..., tuple[int, str]]
ModelStep = Callable[[dict[str, Any]], tuple[int, dict[str, Any]]]


class WorkerError(Exception):
    """A harness step failed: the attempt is `infra`."""


def sh(argv: list[Any], cwd: str | Path | None = None, env: dict[str, str] | None = None,
       timeout: float | None = None, input: str | None = None) -> tuple[int, str]:
    """(exit status, combined output); 124 past `timeout`, 127 for a missing program."""
    try:
        done = subprocess.run([str(a) for a in argv], cwd=None if cwd is None else str(cwd), env=env, input=input,
                              text=True, errors="replace", stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                              timeout=timeout, check=False)
    except subprocess.TimeoutExpired as exc:
        out = exc.stdout
        return 124, out.decode(errors="replace") if isinstance(out, bytes) else (out or "")
    except OSError as exc:
        return 127, f"{argv[0]}: {exc}"
    return done.returncode, done.stdout


def git(cwd: Path, *args: str, runner: Runner = sh) -> str:
    """git's output; a failure is a WorkerError."""
    code, out = runner(["git", "-c", "user.name=factory", "-c", "user.email=factory@invalid", *args], cwd=cwd)
    if code:
        raise WorkerError(f"git {' '.join(args)}: {out.strip()[-300:]}")
    return out


@dataclass
class Config:
    """Where the worker works and how hard it tries."""
    repo: Path
    worktrees: Path
    work: Path
    pool: Path
    health: Path
    log: Path
    base: str = "origin/fork"
    n_impl: int = N_IMPL
    verify_slots: int = 0  # 0: sized from the memory budget when the worker starts
    attempts: int = ATTEMPTS
    model_timeout: int = MODEL_TIMEOUT
    lab_timeout: int = LAB_TIMEOUT
    verify_timeout: int = VERIFY_TIMEOUT
    unavailable_waits: int = UNAVAILABLE_WAITS
    full: bool = True
    allow_paid: tuple[str, ...] = ()  # subsidised models the pool may run (with NV_POOL_ALLOW_PAID's)
    last_attempt: bool = True  # the last attempt runs on the last-attempt pool first
    last_pool: Path | None = None  # that pool's file; None: LAST_ATTEMPT_POOL
    checkout: Path = REPO  # where the selector reads the sources and the benchmark set
    verifier_work: Path = field(default_factory=lambda: Path.home() / ".cache" / "nv-workers" / "verifier")
    status: Path | None = None  # the live status file (default WORK/status.json)
    ledger: Path | None = None  # the cost ledger (default WORK/cost-ledger.jsonl)

    def status_path(self) -> Path:
        return self.status or self.work / "status.json"

    def ledger_path(self) -> Path:
        return self.ledger or self.work / "cost-ledger.jsonl"


def task_head(task: Task, siblings: list[str]) -> str:
    """The task part of the implementer prompt: what to port, where it goes, and the rules of its tests."""
    address = task["address"]
    literal = f"0x{address[:4]}_{address[4:]}"
    where = ", ".join(siblings) if siblings else "the family's typed module"
    return (f"# Task: port function {address}\n\n"
            f"The function `{task['function']}` ({task.get('name') or 'unnamed in the engine map'}) at {address} has a "
            f"translation at {task['translation']}:{task['translation_line']} (the `// Translated from {address}` "
            f"marker) and no typed version yet. Its family is `{task['family']}`: the suite "
            f"crates/engine/tests/typed_{task['family']}.rs.\n\n"
            f"1. Add the typed port to the module that holds its siblings ({where}): `// Typed from {address}` above "
            "it, the translation's arguments, typed code, a one-line doc comment; register it as its siblings are.\n"
            f"2. Add a differential test to the suite in the style of its other tests (`Diff::new(entry!({literal}, "
            "...))`). A case maps every static address it writes (`e.map(addr, len)`) and takes its objects from "
            "`e.mem.alloc`: nothing of the exe is mapped in a test engine.\n"
            "3. Change only that function and its tests; never delete existing code or add other files. Do not run "
            "cargo: the verifier compiles and runs the tests.\n\n")


def typed_siblings(root: Path, task: Task) -> list[str]:
    """The typed sources holding functions translated in the task's translation file, most first."""
    text = (root / task["translation"]).read_text(encoding="utf-8", errors="replace")
    addresses = set(re.findall(r"// Translated from ([0-9a-f]{8})", text))
    hits: dict[str, int] = {}
    for path in sorted((root / "crates" / "engine-typed" / "src").rglob("*.rs")):
        found = addresses & set(re.findall(r"// Typed from ([0-9a-f]{8})", path.read_text(encoding="utf-8",
                                                                                        errors="replace")))
        if found:
            hits[path.relative_to(root).as_posix()] = len(found)
    return sorted(hits, key=lambda name: (-hits[name], name))[:3]


def harness_error(line: str) -> bool:
    """Whether a feedback line is a form only the harness prints (HARNESS), or a missing module of scripts/fork."""
    missing = MISSING_MODULE.search(line)
    return bool(HARNESS.search(line)) or (missing is not None and missing.group(1).split(".")[0] in OUR_MODULES)


def feedback_problems(lines: list[str]) -> list[str]:
    """What makes retry feedback a harness fault: a home path, a summary line, a compile finding with no place."""
    problems: list[str] = []
    for line in lines:
        if HOME_PATH.search(line):
            problems.append(f"home path: {line[:160]}")
        if SUMMARY.search(line):
            problems.append(f"summary line: {line[:160]}")
        if line.startswith(("clippy ", "diff ")) and not PLACED.match(line):
            problems.append(f"no file:line: {line[:160]}")
        if harness_error(line):
            problems.append(f"harness error: {line[:160]}")
    return problems


def export_repo(source: Path, dest: Path, base: str, runner: Runner = sh) -> Path:
    """A one-commit copy of `base`'s tree at `dest`: the model's run happens there, never in the clone. It carries the
    clone's `origin` URL: the gateway sends a public repository's code only, and judges that by its remote."""
    code, remote = runner(["git", "remote", "get-url", "origin"], cwd=source)
    remote = remote.strip() if code == 0 else ""
    dest.mkdir(parents=True)
    archive = subprocess.run(["git", "archive", base], cwd=str(source), stdout=subprocess.PIPE, check=True).stdout
    subprocess.run(["tar", "-x", "-C", str(dest)], input=archive, check=True)
    git(dest, "init", "-q", "-b", "main", runner=runner)
    if remote:
        git(dest, "remote", "add", "origin", remote, runner=runner)
    git(dest, "add", "-A", runner=runner)
    git(dest, "commit", "-q", "-m", "snapshot", runner=runner)
    return dest


def gateway_diff(result: dict[str, Any], export: Path, base: str, runner: Runner = sh) -> str:
    """The write run's change against `base` in the export, as a binary diff ('' when it made none)."""
    worktree = result.get("worktree")
    if isinstance(worktree, str) and Path(worktree).is_dir():
        git(Path(worktree), "add", "-A", runner=runner)
        return git(Path(worktree), "diff", "--cached", "--binary", base, runner=runner)
    branch = result.get("branch")
    return git(export, "diff", "--binary", base, str(branch), runner=runner) if branch else ""


STATIC_FAILED = ("static-gate: the run's own `port_check.py --static` failed and printed no verdict "
                 "-> fix: run it in the working directory and fix what it names")


def static_feedback(result: dict[str, Any]) -> list[str]:
    """The lines of a write run's failed static gate (its `check` output), one per failed rule; a line that says the
    gate failed when its output holds no readable verdict."""
    check = cast(dict[str, Any], result.get("check") or {})
    path = check.get("output_path")
    try:
        text = Path(str(path)).read_text(encoding="utf-8", errors="replace") if path else ""
    except OSError:
        text = ""
    verdict = factory_queue.read_verdict(text)
    lines = factory_queue.feedback_lines(verdict) if verdict is not None else []
    return lines or [STATIC_FAILED]


def commit_attempt(worktree: Path, base: str, address: str, attempt: int, runner: Runner = sh) -> dict[str, Any]:
    """Format, declare and commit an applied attempt: source changes only, a stray file stays untracked."""
    staged = [n for n in git(worktree, "diff", "--name-only", runner=runner).split() if n.endswith(".rs")]
    staged += [n for n in git(worktree, "ls-files", "--others", "--exclude-standard", runner=runner).split()
               if n.endswith(".rs") and n.startswith(SOURCES)]
    formatted = cast(list[str], porting_agent.format_rust(worktree, staged))  # pyright: ignore[reportUnknownMemberType]
    declared = port_divergence.declare(worktree, base, [address], only=staged)
    git(worktree, "add", "-u", runner=runner)
    git(worktree, "add", "--", ".fork", runner=runner)
    new = [n for n in staged if n.startswith(SOURCES)]
    if new:
        git(worktree, "add", "--", *new, runner=runner)
    git(worktree, "commit", "-q", "--allow-empty", "-m", f"port {address}: attempt {attempt}", runner=runner)
    return {"formatted": formatted, "declared": declared["declared"], "overlay": declared["overlay"]}


def ended(record: Record) -> None:
    """Stamp the end time on the task's last attempt, once."""
    attempts = cast(list[dict[str, Any]], record.get("attempts") or [])
    if attempts and "started" in attempts[-1]:
        attempts[-1].setdefault("ended", round(time.time(), 1))


def lines_of(value: Any) -> list[str]:
    """A list of feedback lines from a queue record's field (anything else: none)."""
    return [str(line) for line in cast(list[Any], value)] if isinstance(value, list) else []


def verdict_class(record: dict[str, Any]) -> tuple[str, str]:
    """The class of one verification: ok, model-wrong, or infra with why."""
    state = record.get("state")
    feedback = lines_of(record.get("feedback"))
    if state == "accepted":
        return "ok", ""
    if state in ("retry", "rejected") and not record.get("infra") and feedback:
        problems = feedback_problems(feedback)
        return ("infra", "; ".join(problems)[:300]) if problems else ("model-wrong", feedback[0][:300])
    return "infra", f"verify state {state}: {str(record.get('history', record.get('output', '')))[-300:]}"


class Worker:
    """Runs tasks; every outside effect (commands, the model pool, the clock, memory) can be replaced in tests."""

    def __init__(self, config: Config, runner: Runner = sh, model: ModelStep | None = None,
                 sleep: Callable[[float], None] = time.sleep, memory: Callable[[], float] | None = None,
                 env: dict[str, str] | None = None, last_model: ModelStep | None = None) -> None:
        self.config, self.runner, self.sleep = config, runner, sleep
        self.model: ModelStep = model or self.pool_step
        # a model step that stands in for the pool leaves no last-attempt pool, unless one is given too
        self.last_model: ModelStep | None = last_model or (None if model else self.last_pool_step)
        self.memory: Callable[[], float] = memory or available_gb
        self.env = dict(env if env is not None else os.environ)
        self.lock = threading.Lock()
        self.running = 0  # tasks in flight
        self.modelling = 0  # model runs going on
        self.verifying = 0  # verifies going on
        self.verify_slots = config.verify_slots or verify_slots_for(self.memory())
        self.infra_streak = 0  # tasks in a row whose every attempt was infra
        self.halted: str | None = None  # why the circuit breaker stopped the run
        self.status_lock = threading.Lock()
        self.tasks: dict[str, dict[str, Any]] = {}  # address -> its live status (`stage`)
        self.since = time.time()
        try:
            self.prices: cost_ledger.Prices = cost_ledger.load_prices()
        except (OSError, ValueError):
            self.prices = {"models": {}}  # no table: every estimate is unknown, never 0

    def stage(self, address: str, **fields: Any) -> None:
        """Record a task's new stage (or other live fields) and rewrite the status file; `stage` restarts the clock."""
        with self.status_lock:
            task = self.tasks.setdefault(address, {"address": address})
            if "stage" in fields and fields["stage"] != task.get("stage"):
                fields["stage_started"] = round(time.time(), 1)
            task.update(fields)
            self.write_status()

    def unstage(self, address: str) -> None:
        with self.status_lock:
            self.tasks.pop(address, None)
            self.write_status()

    def write_status(self) -> None:
        """The live status file, replaced atomically: the tasks in flight and the loop's memory estimate. A write that
        fails is skipped: the status is for watching, never a reason to fail a task."""
        status = {"schema": 1, "pid": os.getpid(), "updated": round(time.time(), 1), "since": round(self.since, 1),
                  "work": str(self.config.work), "n_impl": self.config.n_impl, "attempts": self.config.attempts,
                  "verify_slots": self.verify_slots, "running": self.running, "modelling": self.modelling,
                  "verifying": self.verifying, "loop_gb": round(self.loop_gb(self.modelling, self.verifying), 2),
                  "budget_gb": LOOP_BUDGET_GB, "model_gb": MODEL_GB, "verify_peak_gb": VERIFY_PEAK_GB,
                  "halted": self.halted,
                  "tasks": sorted(self.tasks.values(), key=lambda t: (t.get("started") or 0, t["address"]))}
        path = self.config.status_path()
        temp = path.with_name(f".{path.name}.{uuid.uuid4().hex}.tmp")
        try:
            text = json.dumps(status, sort_keys=True) + "\n"
            path.parent.mkdir(parents=True, exist_ok=True)
            temp.write_text(text, encoding="utf-8")
            os.replace(temp, path)
        except (OSError, TypeError, ValueError, OverflowError) as exc:
            temp.unlink(missing_ok=True)
            print(f"factory_worker: status file skipped: {exc}", file=sys.stderr)

    def candidate(self) -> dict[str, Any]:
        """The pool entry the next model run tries first (the first healthy one), as far as it can be told now."""
        try:
            pool = model_pool.load_pool(self.config.pool, model_pool.allowed_paid(self.config.allow_paid))
            parked = model_pool.Health(self.config.health).parked()
        except (OSError, ValueError, TypeError):
            return {}
        for entry in pool:
            if model_pool.key(entry) not in parked:
                return {"model": entry["model"], "client": entry["client"]}
        return {}

    def record_costs(self, address: str, attempt: int, tries: list[dict[str, Any]]) -> None:
        """One cost-ledger line per try of the pool; a try whose line cannot be made, or lines that cannot be
        written, are said on stderr only: one bad try never drops the others."""
        lines: list[dict[str, Any]] = []
        for t in tries:
            try:
                lines.append(cost_ledger.entry("implement", address, t, self.prices, at=t.get("started"),
                                               attempt=attempt))
            except (OSError, TypeError, ValueError, OverflowError) as exc:
                print(f"factory_worker: cost ledger: {exc}", file=sys.stderr)
        try:
            cost_ledger.append(self.config.ledger_path(), lines)
        except (OSError, TypeError, ValueError, OverflowError) as exc:
            print(f"factory_worker: cost ledger: {exc}", file=sys.stderr)

    def pool_step(self, request: dict[str, Any]) -> tuple[int, dict[str, Any]]:
        """One request through the model pool."""
        pool = model_pool.load_pool(self.config.pool, model_pool.allowed_paid(self.config.allow_paid))
        return model_pool.run_pool(pool, request, model_pool.Health(self.config.health),
                                   timeout=self.config.model_timeout, workdir=self.config.work)

    def last_pool(self) -> list[dict[str, Any]]:
        """The last attempt's pool, checked; its subsidised models are allowed with LAST_ATTEMPT_PAID's."""
        allow = model_pool.allowed_paid((*self.config.allow_paid, *LAST_ATTEMPT_PAID))
        if self.config.last_pool is not None:
            return model_pool.load_pool(self.config.last_pool, allow)
        return model_pool.check_pool([dict(entry) for entry in LAST_ATTEMPT_POOL], allow)

    def last_pool_step(self, request: dict[str, Any]) -> tuple[int, dict[str, Any]]:
        """One request through the last attempt's pool."""
        return model_pool.run_pool(self.last_pool(), request, model_pool.Health(self.config.health),
                                   timeout=self.config.model_timeout, workdir=self.config.work)

    def run_model(self, request: dict[str, Any], attempt: int) -> tuple[int, dict[str, Any], str]:
        """(exit status, pool record, the pool it ran on: `pool`, `last`, or `last>pool` when the last attempt's pool
        could not take it). The last attempt tries the last-attempt pool first; when none of its models is available,
        it refuses the request, or it cannot be loaded, the attempt runs on the normal pool instead of failing."""
        last = self.last_model
        if attempt < self.config.attempts or not self.config.last_attempt or self.config.attempts < 2 or last is None:
            code, pool = self.model(request)
            return code, pool, "pool"
        try:
            code, pool = last(request)
        except (OSError, ValueError, TypeError) as exc:
            code, pool = LIMITED, {"class": "model-unavailable", "tries": [], "reason": str(exc)[:300]}
        if not unavailable(code, pool):
            return code, pool, "last"
        first = cast(list[dict[str, Any]], pool.get("tries") or [])
        code, pool = self.model(request)
        pool["tries"] = [*first, *cast(list[dict[str, Any]], pool.get("tries") or [])]
        return code, pool, "last>pool"

    def until_healthy(self) -> float:
        """Seconds until the first parked model of the pool is back, between 30 and 900."""
        parked = model_pool.Health(self.config.health).parked()
        names = {model_pool.key(e) for e in model_pool.load_pool(self.config.pool,
                                                                  model_pool.allowed_paid(self.config.allow_paid))}
        back = [until for model, until in parked.items() if model in names]
        return max(30.0, min(900.0, min(back) - time.time())) if back else 30.0

    def loop_gb(self, models: int, verifies: int) -> float:
        """The loop's estimated memory with `models` model runs and `verifies` verifies at once."""
        return models * MODEL_GB + verifies * VERIFY_PEAK_GB

    def room(self, need: float) -> bool:
        """Whether the machine has `need` GB free beyond the reserve; an unreadable reading (0) leaves it to the
        loop's own budget."""
        free = self.memory()
        return free <= 0 or free >= need + RESERVE_GB

    def dispatch(self) -> float:
        """Wait for a task slot; the seconds waited. A task's memory is taken when it runs a model or a verify."""
        started = time.time()
        while True:
            with self.lock:
                if self.running < self.config.n_impl:
                    self.running += 1
                    return round(time.time() - started, 1)
            self.sleep(15)

    def done(self) -> None:
        with self.lock:
            self.running -= 1

    def take(self, kind: str) -> float:
        """Wait for a model or a verify slot: the loop's estimate with one more stays within the budget, the machine
        keeps the reserve free beyond it, and (a verify) fewer than `verify_slots` run. The seconds waited; past
        SLOT_WAIT a WorkerError, so the attempt is an infra failure instead of a hang."""
        started = time.time()
        while True:
            with self.lock:
                models, verifies = self.modelling + (kind == "model"), self.verifying + (kind == "verify")
                free = kind == "model" or self.verifying < self.verify_slots
                need = MODEL_GB if kind == "model" else VERIFY_PEAK_GB
                if free and self.loop_gb(models, verifies) <= LOOP_BUDGET_GB and self.room(need):
                    self.modelling, self.verifying = models, verifies
                    return round(time.time() - started, 1)
            if time.time() - started > SLOT_WAIT:
                raise WorkerError(f"no {kind} slot within {SLOT_WAIT}s: the machine's memory stayed short")
            self.sleep(5)

    def give(self, kind: str) -> None:
        with self.lock:
            if kind == "model":
                self.modelling -= 1
            else:
                self.verifying -= 1

    def verify_slot(self) -> float:
        return self.take("verify")

    def verify_done(self) -> None:
        self.give("verify")

    def check(self, task: Task) -> Task | str:
        """The task as the selector sizes it now, or why it is refused."""
        out = StringIO()
        code = port_tasks.main(["check", task["address"]], root=self.config.checkout, out=out)
        lines = out.getvalue().strip().splitlines()
        verdict = cast(dict[str, Any], json.loads(lines[-1])) if lines else {}
        if code or "refused" in verdict or not verdict:
            return str(verdict.get("refused", f"selector exit {code}"))
        return {**task, **{k: verdict[k] for k in ("lines", "insns", "bytes", "family") if k in verdict}}

    def verify(self, task: Task, worktree: Path, base: str, queue: Path, full: bool = False,
               entry: dict[str, Any] | None = None) -> tuple[dict[str, Any], float]:
        """Verify the worktree's attempt in a verify slot; (the queue's record, seconds). The wait goes in `entry`."""
        self.stage(task["address"], stage="waiting-verify")
        waited = self.verify_slot()
        self.stage(task["address"], stage="full-suite" if full else "verify")
        if entry is not None:
            entry["verify_wait"] = waited
        try:
            return self.verify_now(task, worktree, base, queue, full)
        finally:
            self.verify_done()

    def verify_now(self, task: Task, worktree: Path, base: str, queue: Path, full: bool = False
                   ) -> tuple[dict[str, Any], float]:
        """Submit and verify the worktree's attempt; (the queue's record, seconds)."""
        fq = [sys.executable, "-I", worktree / "scripts" / "fork" / "factory_queue.py", "--queue", queue]
        code, out = self.runner([*fq, "submit", task["family"], worktree, "--address", task["address"]],
                                cwd=worktree, env=self.env)
        if code:
            return {"state": "submit-failed", "output": out[-400:]}, 0.0
        argv = [*fq, "verify", "--base", base, "--lab-timeout", str(self.config.lab_timeout), *self.verify_extra(task)]
        argv += ["--full", "--no-gates"] if full else []
        started = time.time()
        code, out = self.runner(argv, cwd=worktree, env=self.env, timeout=self.config.verify_timeout)
        seconds = round(time.time() - started, 1)
        for path in queue.glob("*.json"):
            path.unlink()  # the worker keeps the attempts; the queue only verifies the one at hand
        if code == 124:
            return {"state": "verify-timeout", "output": out[-400:]}, seconds
        start = out.rfind("\n{")
        try:
            return cast(dict[str, Any], json.loads(out[start + 1:] if start >= 0 else out)), seconds
        except ValueError:
            return {"state": "unparseable", "output": out[-400:]}, seconds

    def leaks(self, worktree: Path, task_dir: Path) -> list[str]:
        """What the task left behind: its containers, sandboxes or kept target."""
        problems: list[str] = []
        _, out = self.runner(["docker", "ps", "-a", "--no-trunc", "--filter", "name=nv-rs-verifier",
                              "--format", "{{.Names}} {{.Mounts}}"])
        mine = [line.split()[0] for line in out.splitlines() if str(worktree) in line]
        if mine:
            problems.append(f"containers left: {mine}")
        code, out = self.runner(["sbx", "ls"])
        boxes = [line.split()[0] for line in out.splitlines()[1:] if str(task_dir) in line or str(worktree) in line]
        if code == 0 and boxes:
            problems.append(f"sandboxes left: {boxes}")
        target: Path = verifier.target_for(self.config.verifier_work, worktree)  # pyright: ignore[reportUnknownMemberType]
        if target.exists():
            problems.append("kept target left")
        return problems

    def run_task(self, task: Task) -> Record:
        """One task end to end; its log record. Once the circuit breaker has stopped the run, a task is not started:
        its record is `halted`, with the reason."""
        if self.halted is not None:
            return {"address": task["address"], "outcome": "halted", "skipped": self.halted, "attempts": [],
                    "clean": True, "started": time.time()}
        checked = self.check(task)
        if isinstance(checked, str):
            record: Record = {"address": task["address"], "skipped": checked, "started": time.time(), "clean": True,
                              "outcome": "skipped", "attempts": []}
            self.write(record)
            return record
        task = checked
        record = {"address": task["address"], "family": task["family"], "lines": task.get("lines"),
                  "insns": task.get("insns"), "started": time.time(), "attempts": [], "outcome": "rejected"}
        self.stage(task["address"], family=task["family"], stage="queued", started=round(record["started"], 1),
                   attempts=self.config.attempts)
        record["queue_wait"] = self.dispatch()
        self.stage(task["address"], stage="setup")
        record["disk_used_before"] = shutil.disk_usage(self.config.worktrees).used
        try:
            self.attempts(task, record)
        finally:
            self.done()
            self.unstage(task["address"])
        record["disk_used_after"] = shutil.disk_usage(self.config.worktrees).used
        record["wall"] = round(time.time() - record["started"], 1)
        record["clean"] = not any(a["class"] == "infra" for a in record["attempts"])
        self.write(record)
        self.count_infra(record)
        return record

    def count_infra(self, record: Record) -> None:
        """The circuit breaker: BREAKER tasks in a row whose every attempt was infra stop the run, so a broken harness
        (a verifier path that is gone, a daemon with another configuration) does not fail the whole queue."""
        attempts = cast(list[dict[str, Any]], record["attempts"])
        with self.lock:
            if attempts and all(a.get("class") == "infra" for a in attempts):
                self.infra_streak += 1
                if self.infra_streak >= BREAKER and self.halted is None:
                    detail = next((str(a["detail"]) for a in reversed(attempts) if a.get("detail")), "no detail")
                    self.halted = f"{BREAKER} tasks in a row failed as infra; the last: {detail[:300]}"
            else:
                self.infra_streak = 0

    @contextlib.contextmanager
    def worktree_slot(self) -> Iterator[Path]:
        """A stable worktree path no other task on the machine holds, for as long as the task runs.

        The verifier mounts a worktree at its own path, and sccache keys a path package's build by that path, so a
        new path per task made every workspace crate a cache miss. A slot's path is the same for every task that
        holds it: the crates the task does not change come from the cache. The slot is a lock file beside the slot
        paths (WORKTREES/.factory-slot-locks), so every worker that uses the same worktrees root shares them. A
        worktree a killed task left at the path is removed first; a path that cannot be removed is skipped."""
        locks = self.config.worktrees / ".factory-slot-locks"
        locks.mkdir(parents=True, exist_ok=True)
        for index in range(WORKTREE_SLOTS):
            with open(locks / f"slot-{index}.lock", "a", encoding="utf-8") as handle:  # closing it releases the lock
                try:
                    fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except OSError:
                    continue
                path = self.config.worktrees / f"factory-slot-{index}"
                if path.exists():
                    self.runner(["git", "worktree", "remove", "--force", str(path)], cwd=self.config.repo)
                    shutil.rmtree(path, ignore_errors=True)
                if path.exists():
                    continue  # it could not be removed: another slot
                self.runner(["git", "worktree", "prune"], cwd=self.config.repo)
                yield path
                return
        raise WorkerError(f"no free worktree slot of {WORKTREE_SLOTS}")

    def attempts(self, task: Task, record: Record) -> None:
        """The attempts of one task, its cleanup and its leak check, into `record`."""
        with contextlib.ExitStack() as stack:
            try:
                worktree = stack.enter_context(self.worktree_slot())
            except WorkerError as exc:  # no slot: nothing was made
                record["attempts"].append({"n": 1, "class": "infra", "detail": str(exc)[:400]})
                return
            self.stage(task["address"], slot=worktree.name, worktree=str(worktree))
            self.attempts_in(task, record, worktree)

    def attempts_in(self, task: Task, record: Record, worktree: Path) -> None:
        """The attempts of one task in its worktree slot."""
        cfg = self.config
        token = uuid.uuid4().hex[:6]
        task_dir = cfg.work / "tasks" / f"{task['address']}-{token}"
        task_dir.mkdir(parents=True)
        self.stage(task["address"], task_dir=str(task_dir))
        branch = f"factory/port-{task['address']}-{token}"
        export = task_dir / "export"
        accepted = False
        try:
            base = git(cfg.repo, "rev-parse", cfg.base, runner=self.runner).strip()
            git(cfg.repo, "worktree", "add", "-q", str(worktree), "-b", branch, base, runner=self.runner)
            task, base = self.prepare(task, record, worktree, base)
            record["base"] = base
            export_repo(worktree, export, base, self.runner)
            head = self.head(task, worktree)
            accepted = self.loop(task, record, worktree, export, base, head, task_dir)
            ended(record)  # the whole-suite run below is the task's, not the attempt's
            attempts = cast(list[dict[str, Any]], record["attempts"])
            if not accepted and attempts and all(a["class"] == "model-unavailable" for a in attempts):
                # no model could take it: not a rejection; back in the queue after the pool's first back-in time
                record["outcome"], record["retry_after"] = "deferred", round(time.time() + self.until_healthy(), 1)
            if accepted and cfg.full:  # the gates passed on the attempt; this is the whole suite once more
                full, seconds = self.verify(task, worktree, base, task_dir / "queue", full=True)
                record["full_suite"] = {"state": full.get("state"), "seconds": seconds,
                                        "feedback": (full.get("feedback") or [])[:4]}
        except WorkerError as exc:
            attempts = cast(list[dict[str, Any]], record["attempts"])
            if attempts and "class" not in attempts[-1]:
                attempts[-1].update({"class": "infra", "detail": str(exc)[:400]})  # the attempt it broke
            else:
                attempts.append({"n": len(attempts) + 1, "class": "infra", "detail": str(exc)[:400]})
        finally:
            ended(record)
            self.stage(task["address"], stage="cleanup")
            self.runner([sys.executable, "-I", FORK / "verifier.py", "drop", "--root", worktree,
                         "--workdir", cfg.verifier_work])
            self.runner(["git", "worktree", "remove", "--force", str(worktree)], cwd=cfg.repo)
            if accepted:
                record["outcome"], record["port_branch"] = "accepted", branch
            else:
                self.runner(["git", "branch", "-D", branch], cwd=cfg.repo)
            shutil.rmtree(export, ignore_errors=True)
            problems = self.leaks(worktree, task_dir)
            if problems:
                record["attempts"].append({"n": "cleanup", "class": "infra", "detail": "; ".join(problems)})

    def prepare(self, task: Task, record: Record, worktree: Path, base: str) -> tuple[Task, str]:
        """The task and the attempt base once the worktree exists; an ordinary task uses both as they are."""
        return task, base

    def head(self, task: Task, worktree: Path) -> str:
        """The task part of the implementer prompt."""
        return task_head(task, typed_siblings(worktree, task))

    def verify_extra(self, task: Task) -> list[str]:
        """More arguments for `factory_queue.py verify` (an ordinary task needs none)."""
        return []

    def loop(self, task: Task, record: Record, worktree: Path, export: Path, base: str, head: str,
             task_dir: Path) -> bool:
        """The attempts; whether one was accepted."""
        cfg = self.config
        feedback: list[str] = []
        export_base = "main"
        attempt = waits = 0
        while attempt < cfg.attempts:
            attempt += 1
            ended(record)
            entry: dict[str, Any] = {"n": attempt, "started": round(time.time(), 1)}
            record["attempts"].append(entry)
            # the route shown while the model runs is the first healthy one; the pool's answer corrects it
            self.stage(task["address"], stage="waiting-model", attempt=attempt, model=None, client=None)
            prompt = head + factory_queue.implementer_prompt(export, task["family"], feedback or None)
            request = {"workflow": f"factory-{task['address']}", "mode": "write", "prompt": prompt,
                       "repo": str(export), "base": export_base, "escalate": False,
                       # the gateway refuses a write run without a check: the gate's cargo-free part
                       "check": f"python3 -I scripts/fork/port_check.py {task['family']} --static --base {export_base}"}
            started = time.time()
            entry["model_wait"] = self.take("model")
            self.stage(task["address"], stage="model", route_known=False, **self.candidate())
            try:
                code, pool, entry["pool"] = self.run_model(request, attempt)
            finally:
                self.give("model")
            entry["model_seconds"] = round(time.time() - started, 1)
            tries = cast(list[dict[str, Any]], pool.get("tries") or [])
            entry["model"] = pool.get("model")
            entry["client"] = pool.get("client")
            entry["cost_usd"] = pool.get("cost_usd")
            entry["tries"] = [dict(t) for t in tries]  # every field the pool keeps: route, class, time, cost, tokens
            self.record_costs(task["address"], attempt, tries)
            self.stage(task["address"], model=pool.get("model"), client=pool.get("client"), route_known=True)
            last = str(pool.get("class") or (tries[-1]["class"] if tries else "model-unavailable"))
            if tries and str(tries[-1].get("reason") or "").startswith(REFUSED):
                last = "infra"  # the gateway refused the request itself: the worker's fault, not the model's
            if code == LIMITED or last == "model-unavailable":
                entry["class"] = "model-unavailable"
                waits += 1
                if waits <= cfg.unavailable_waits:
                    attempt -= 1  # no model could try: the attempt is not used up
                    self.sleep(self.until_healthy())
                continue
            if last in ("model-timeout", "infra"):
                entry["class"] = last
                if last == "infra":
                    return False
                continue
            result = cast(dict[str, Any], pool.get("result") or {})
            static = last == "model-error" and result.get("reason") == "check-failed"
            diff = gateway_diff(result, export, export_base, self.runner) if last == "ok" or static else ""
            if not diff.strip():
                entry["class"], entry["detail"] = "model-wrong", ("no change" if last == "ok" else last)
                continue
            if static:
                # the run's own static gate failed: its code is kept for the next attempt, which gets the gate's lines
                lines = static_feedback(result)
                if feedback_problems(lines):
                    entry["class"], entry["detail"] = "infra", "; ".join(feedback_problems(lines))[:300]
                    return False
                (task_dir / f"attempt-{attempt}.diff").write_text(diff, encoding="utf-8")
                export_base = self.carry(export, export_base, attempt, diff)
                feedback = lines
                entry["feedback"] = lines[:6]
                entry["gate"] = "static"
                entry["class"], entry["detail"] = "model-wrong", f"static gate: {lines[0][:280]}"
                continue
            (task_dir / f"attempt-{attempt}.diff").write_text(diff, encoding="utf-8")
            export_base = self.carry(export, export_base, attempt, diff)
            cumulative = git(export, "diff", "--binary", "main", export_base, runner=self.runner)
            git(worktree, "reset", "-q", "--hard", base, runner=self.runner)
            git(worktree, "clean", "-qfd", runner=self.runner)
            code, out = self.runner(["git", "apply", "--binary", "-"], cwd=worktree, input=cumulative)
            if code:
                raise WorkerError(f"the attempt does not apply to the worktree: {out[-200:]}")
            entry.update(commit_attempt(worktree, base, task["address"], attempt, self.runner))
            verdict, seconds = self.verify(task, worktree, base, task_dir / "queue", entry=entry)
            entry["verify_seconds"] = seconds
            entry["state"] = verdict.get("state")
            feedback = lines_of(verdict.get("feedback"))
            entry["feedback"] = feedback[:6]
            entry["class"], detail = verdict_class(verdict)
            if verdict.get("gates"):
                entry["gates"] = verdict["gates"]
            if verdict.get("gate") and entry["class"] == "model-wrong":
                entry["gate"] = verdict["gate"]  # the stage that failed: fast, hidden, control, coverage or fuzz
                if verdict["gate"] in ("coverage", "fuzz"):
                    detail = f"{verdict['gate']} gate: {detail}"[:300]
            if detail:
                entry["detail"] = detail
            if entry["class"] == "ok":
                return True
            if entry["class"] == "infra":
                return False
        return False

    def carry(self, export: Path, export_base: str, attempt: int, diff: str) -> str:
        """Commit the attempt in the export, so the next attempt starts from the model's own code; the new base."""
        git(export, "checkout", "-q", "-B", f"attempt-{attempt}", export_base, runner=self.runner)
        code, out = self.runner(["git", "apply", "--index", "--binary", "-"], cwd=export, input=diff)
        if code:
            raise WorkerError(f"the attempt does not apply to the export: {out[-200:]}")
        git(export, "commit", "-q", "-m", f"attempt {attempt}", runner=self.runner)
        git(export, "checkout", "-q", "main", runner=self.runner)
        return f"attempt-{attempt}"

    def write(self, record: Record) -> None:
        with self.lock:
            self.config.log.parent.mkdir(parents=True, exist_ok=True)
            with open(self.config.log, "a", encoding="utf-8") as out:
                out.write(json.dumps(record, sort_keys=True) + "\n")

    def run_all(self, tasks: list[Task], rounds: int = DEFER_ROUNDS) -> list[Record]:
        """Every task, `n_impl` at a time, in order; a deferred task runs again after its retry time, `rounds` times."""
        with ThreadPoolExecutor(max_workers=max(1, self.config.n_impl)) as pool:
            records = list(pool.map(self.run_task, tasks))
        for _ in range(rounds):
            later = [i for i, r in enumerate(records) if r.get("outcome") == "deferred"]
            if not later or self.halted is not None:
                break
            self.sleep(max(0.0, min(float(records[i]["retry_after"]) for i in later) - time.time()))
            again = self.run_all([tasks[i] for i in later], rounds=0)
            for i, record in zip(later, again):
                records[i] = record
        return records


def preflight(env: dict[str, str], verify_slots: int, daemon: Any = build_daemon) -> list[str]:
    """Check the build setup before any task runs; the warnings. A WorkerError when it cannot work:

    - every script NV_BUILD_CARGO names (a `.py` word) exists, and its program is on the PATH;
    - NV_BUILD_SLOTS is a positive number;
    - a build daemon that is already running was started with the same configuration as the variables now say
      (every setting it reports: cargo command, wrappers, slots, jobs, memory, target, lock, sccache directory). One
      that differs is stopped while it is idle, so the first build starts one from the variables; one with builds in
      hand (perhaps another worker's) or one that does not stop is refused, as is a status without a configuration;
    - NV_BUILD_SLOTS below the verify slots is a warning: the verifies would queue in the daemon."""
    warnings: list[str] = []
    cargo = env.get("NV_BUILD_CARGO")
    if cargo:
        words = daemon.prefix(cargo)
        gone = [word for word in words if word.endswith(".py") and not Path(word).is_file()]
        if gone:
            raise WorkerError(f"NV_BUILD_CARGO names a script that does not exist: {', '.join(gone)}")
        if words and shutil.which(words[0], path=env.get("PATH")) is None:
            raise WorkerError(f"NV_BUILD_CARGO names a program that is not on the PATH: {words[0]}")
    raw = env.get("NV_BUILD_SLOTS", "3")
    try:
        slots = int(raw)
    except ValueError:
        slots = 0
    if slots < 1:  # the daemon would quietly take 3 (or 1): say so instead
        raise WorkerError(f"NV_BUILD_SLOTS={raw!r} is not a positive number of build slots")
    status = cast(dict[str, Any], daemon.daemon_status(env))
    if status.get("running") is False:
        pass  # none runs: the first build starts one from the variables
    elif not isinstance(status.get("config"), dict):
        raise WorkerError("the running build daemon gave a status without its configuration: stop it "
                          "(build_daemon.py stop) and run again")
    else:
        # Every setting the daemon reports except its derived warnings: each one changes what a build runs or where
        want = {k: v for k, v in daemon.Config(env).describe().items() if k != "warnings"}
        have = cast(dict[str, Any], status["config"])
        differ = [key for key in want if have.get(key) != want[key]]
        busy = int(status.get("active") or 0) + int(status.get("queued") or 0)
        if differ and busy:
            raise WorkerError(f"the running build daemon has another {', '.join(differ)} than the variables say and "
                              f"{busy} build(s) in hand, perhaps another worker's: let them end, stop it "
                              "(build_daemon.py stop) and run again")
        if differ and not daemon.stop_daemon(env):
            raise WorkerError(f"the running build daemon has another {', '.join(differ)} than the variables say, "
                              "and it did not stop: stop it (build_daemon.py stop) and run again")
        if differ:
            warnings.append(f"the running build daemon had another {', '.join(differ)}: it was idle and is stopped, "
                            "the first build starts one from the variables")
    if slots < verify_slots:
        warnings.append(f"NV_BUILD_SLOTS={slots} is below the {verify_slots} verify slots: the verifies queue in "
                        "the build daemon")
    return warnings


def main_clone(start: Path = REPO, runner: Runner = sh) -> Path:
    """The main clone of `start`'s repository (a worktree's clone), or `start` when git cannot say."""
    code, out = runner(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"], cwd=start)
    common = Path(out.strip()) if code == 0 and out.strip() else None
    if common is None:
        return start
    return common.parent if common.name == ".git" else common


def default_worktrees(clone: Path) -> Path:
    """Where task worktrees go by default: ~/Projects/OWNER/worktrees/REPO beside the main clone."""
    return clone.parent / "worktrees" / clone.name


def verify_slots_for(available: float) -> int:
    """Verify slots the memory allows: the budget or the machine's free memory less the reserve, whichever is
    smaller, over one verify's peak; between 1 and VERIFY_SLOTS_MAX. An unreadable reading (0) sizes by the budget."""
    room = LOOP_BUDGET_GB if available <= 0 else min(LOOP_BUDGET_GB, available - RESERVE_GB)
    return max(1, min(VERIFY_SLOTS_MAX, int(room // VERIFY_PEAK_GB)))


def available_gb() -> float:
    """MemAvailable in GB (0 when it cannot be read)."""
    try:
        for line in Path("/proc/meminfo").read_text(encoding="utf-8").splitlines():
            if line.startswith("MemAvailable:"):
                return int(line.split()[1]) / 1024 / 1024
    except OSError:
        pass
    return 0.0


def load_tasks(path: Path) -> list[Task]:
    return [cast(Task, json.loads(line)) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def deferred_path(state: Path) -> Path:
    return state.with_name("deferred.json")


def load_deferred(state: Path) -> dict[str, float]:
    """Address -> the time a deferred task may run again; empty when there is none or it is unreadable."""
    try:
        data = json.loads(deferred_path(state).read_text(encoding="utf-8"))
        return {str(k): float(v) for k, v in cast(dict[Any, Any], data).items()}
    except (OSError, ValueError, AttributeError, TypeError):
        return {}


def pending(tasks: list[Task], state: Path, now: float | None = None) -> list[Task]:
    """The tasks the done list (one address per line) does not hold, without the deferred ones not due yet."""
    done: set[str] = set(state.read_text(encoding="utf-8").split()) if state.is_file() else set()
    later = load_deferred(state)
    stamp = time.time() if now is None else now
    return [t for t in tasks if t["address"] not in done and later.get(t["address"], 0.0) <= stamp]


def tick(worker: Worker, tasks: list[Task], state: Path, out: Any, now: float | None = None) -> int:
    """One round for the factory service: the next tasks; `null` when none is due, 3 when no model took any.

    A deferred task (no model could take it) is not done: it goes back in the queue, due at its retry time."""
    batch = pending(tasks, state, now)[:worker.config.n_impl]
    if not batch:
        print("null", file=out)
        return 0
    records = worker.run_all(batch, rounds=0)
    state.parent.mkdir(parents=True, exist_ok=True)
    later = load_deferred(state)
    with open(state, "a", encoding="utf-8") as done:
        for record in records:
            if record.get("outcome") == "halted":
                continue  # never started: it stays in the queue
            if record.get("outcome") == "deferred":
                later[record["address"]] = float(record["retry_after"])
            else:
                later.pop(record["address"], None)
                done.write(f"{record['address']}\n")
    deferred_path(state).write_text(json.dumps(later, sort_keys=True), encoding="utf-8")
    for record in records:
        print(json.dumps({k: record.get(k) for k in ("address", "outcome", "clean", "wall")}), file=out)
    if worker.halted is not None:
        print(f"factory_worker: stopped: {worker.halted}", file=sys.stderr)
        return HALTED
    unavailable = all(a["class"] == "model-unavailable" for r in records for a in r["attempts"])
    return LIMITED if unavailable and any(r["attempts"] for r in records) else 0


def checked(worker: Worker, check: Callable[[dict[str, str], int], list[str]]) -> None:
    """The preflight of a run: its warnings on stderr; a WorkerError when the setup cannot work."""
    for warning in check(worker.env, worker.verify_slots):
        print(f"factory_worker: warning: {warning}", file=sys.stderr)
    if worker.config.last_attempt and worker.config.last_pool is not None:
        try:
            worker.last_pool()  # a bad pool file fails the run here, not as a silent fall-back on every task
        except (OSError, ValueError, TypeError) as exc:
            raise WorkerError(f"--last-attempt-pool {worker.config.last_pool}: {exc}") from exc


def last_attempt_options(parser: argparse.ArgumentParser) -> None:
    """The options of the last attempt's pool (the worker's and the benchmark run's)."""
    parser.add_argument("--last-attempt-pool", help="the pool of a task's last attempt (default: claude-haiku-5-5 "
                        "through the claude client); when it cannot take the attempt, the normal pool does")
    parser.add_argument("--no-last-attempt-pool", action="store_true", help="every attempt on the normal pool")


def unavailable(code: int, pool: dict[str, Any]) -> bool:
    """Whether a pool run found no model to take the request: every model unavailable or parked, or the gateway
    refused the request itself (an infra exit, an invalid or refused request)."""
    tries = cast(list[dict[str, Any]], pool.get("tries") or [])
    refused = bool(tries) and str(tries[-1].get("reason") or "").startswith(REFUSED)
    return code in (LIMITED, model_pool.GATEWAY_INFRA) or pool.get("class") in ("model-unavailable", "infra") or refused


def main(argv: list[str] | None = None, out: Any = sys.stdout, worker_factory: Callable[[Config], Worker] = Worker,
         check: Callable[[dict[str, str], int], list[str]] = preflight) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    parser.add_argument("command", choices=("run", "tick"))
    parser.add_argument("--tasks", required=True)
    parser.add_argument("--pool", required=True)
    parser.add_argument("--health", default=str(model_pool.default_state()))
    clone = main_clone()
    parser.add_argument("--repo", default=str(clone))
    parser.add_argument("--base", default="origin/fork")
    parser.add_argument("--worktrees", default=str(default_worktrees(clone)))
    parser.add_argument("--work", default=str(Path(tempfile.gettempdir()) / "nv-factory-worker"))
    parser.add_argument("--log", help="the task log (default WORK/worker-log.jsonl)")
    parser.add_argument("--state", help="the done list of `tick` (default WORK/done.txt)")
    parser.add_argument("--n-impl", type=int, default=N_IMPL)
    parser.add_argument("--verify-slots", type=int, default=0, help="verifies at once (default: from memory)")
    parser.add_argument("--attempts", type=int, default=ATTEMPTS)
    parser.add_argument("--model-timeout", type=int, default=MODEL_TIMEOUT)
    parser.add_argument("--lab-timeout", type=int, default=LAB_TIMEOUT)
    parser.add_argument("--unavailable-waits", type=int, default=UNAVAILABLE_WAITS)
    parser.add_argument("--no-full", action="store_true", help="skip the whole-suite run of an accepted attempt")
    parser.add_argument("--allow-paid", action="append", default=[], help="a subsidised model the pool may run")
    parser.add_argument("--status", help="the live status file (default WORK/status.json)")
    parser.add_argument("--cost-ledger", help="the cost ledger (default WORK/cost-ledger.jsonl)")
    last_attempt_options(parser)
    args = parser.parse_args(argv)
    work = Path(args.work)
    config = Config(repo=Path(args.repo), worktrees=Path(args.worktrees), work=work, pool=Path(args.pool),
                    health=Path(args.health), log=Path(args.log) if args.log else work / "worker-log.jsonl",
                    base=args.base, n_impl=args.n_impl, verify_slots=args.verify_slots, attempts=args.attempts,
                    model_timeout=args.model_timeout,
                    lab_timeout=args.lab_timeout, unavailable_waits=args.unavailable_waits, full=not args.no_full,
                    allow_paid=tuple(args.allow_paid), status=Path(args.status) if args.status else None,
                    ledger=Path(args.cost_ledger) if args.cost_ledger else None, last_attempt=not args.no_last_attempt_pool,
                    last_pool=Path(args.last_attempt_pool) if args.last_attempt_pool else None)
    try:
        tasks = load_tasks(Path(args.tasks))
        worker = worker_factory(config)
        checked(worker, check)
        factory_registry.register("work", work, "factory_worker")  # so the progress page finds this run
        if args.command == "tick":
            return tick(worker, tasks, Path(args.state) if args.state else work / "done.txt", out)
        for record in worker.run_all(tasks):
            print(json.dumps({k: record.get(k) for k in ("address", "outcome", "clean", "wall")}), file=out)
    except (OSError, ValueError, WorkerError) as exc:
        print(f"factory_worker: {exc}", file=sys.stderr)
        return 2
    if worker.halted is not None:
        print(f"factory_worker: stopped: {worker.halted}", file=sys.stderr)
        return HALTED
    return 0


if __name__ == "__main__":  # pragma: no cover - exercised by the subprocess test
    sys.exit(main())
