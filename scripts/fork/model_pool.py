#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""The factory's model pool: one health table on disk, parked providers, and a run that moves on instead of retrying.

    python3 -I scripts/fork/model_pool.py run --pool POOL.json --request REQ.json [--state HEALTH.json]
        [--timeout 900] [--out RESULT.json] [--exclude-family F]... [--allow-paid MODEL]...
    python3 -I scripts/fork/model_pool.py status [--state HEALTH.json]
    python3 -I scripts/fork/model_pool.py park MODEL [--seconds N] [--reason TEXT] [--state HEALTH.json]
    python3 -I scripts/fork/model_pool.py clear [MODEL] [--state HEALTH.json]

Every gateway run ends in exactly one class:

- `ok`: the run finished.
- `model-unavailable`: the provider refused or failed it (429, a quota or free-usage limit, 402, a provider 5xx) or
  hung without producing a token. The model is parked with an exponential backoff (BACKOFF seconds, doubling per
  strike, at most BACKOFF_CAP, so a parked route is tried again at least every half hour; a provider's own time,
  "back in Ns", "try again in N minutes", "retry after N", is followed instead, however long) and the run moves to the next healthy model of
  the pool. A parked model is never retried in place.
- `model-timeout`: the provider streamed but the run did not finish within the limit. It is a model failure, never an
  infrastructure one: the model is parked for TIMEOUT_PARK seconds and the run ends.
- `model-error`: the run failed for another reason of the model's (no answer, an unreadable answer). Nothing is parked.
- `model-no-change`: a write run answered ok and staged nothing (a free model that prints its tool calls as text does
  this in seconds). The model is parked like an unavailable one and the next model runs; when every model answered so,
  the exit status is 1.

A success takes the model out of the table. The table (`--state`, else NV_MODEL_HEALTH, else
~/.cache/nv-workers/model-health.json) is written atomically, so a restart remembers parked providers; a missing or
unreadable table is an empty one. Every park and clear holds the table's lock file (`<table>.lock`) for its
read-modify-write, so concurrent runs never lose an update; a reader needs no lock, since the rename is atomic.
Its entries are keyed by model id; an older table of `{model: until}` numbers is read as one strike each.

The pool is a JSON list of `{client, model, family}` entries of the free cost class, in the order they are tried. An
entry may carry `cost_class: "subsidised"` only when its model is allowed by name (`--allow-paid MODEL`, repeatable, or
NV_POOL_ALLOW_PAID, comma-separated); any other cost class is refused, and so is the client `pi-opencode-go` (kept
for the opencode harness) or `pi-auto` (free, then paid). A subsidised entry is kept in the health table
as `client:model`, so two routes of one model are parked apart. `run` writes the chosen client and model into the
request and forces `escalate` to false; it refuses a pool entry or a request that asks to escalate. Every try records
the gateway's `cost_usd` and `tokens` (null when absent), its start time, the entry's
own cost class (null when the entry names none: the pool admits such an entry as free, the record never guesses) and,
when the result carries them, `allowance_usd` and `litellm_cost_usd`; the record sums `cost_usd`. The gateway command is `capped 3G model-gateway` (NV_MODEL_GATEWAY_CMD overrides it, split like a shell
would). Exit status of `run`: 0 when a try ended `ok`, 3 when every model was unavailable (or parked), 4 when the
gateway refused the run as `infra` (a workflow that already ended), 1 otherwise, 2 for a usage error. Every try runs
under a workflow name of its own (`unique`), because the gateway refuses a run that names an ended workflow.
"""
import argparse
import contextlib
import fcntl
import json
import os
import re
import shlex
import subprocess
import sys
import time
import uuid
from collections.abc import Callable, Generator
from pathlib import Path
from typing import Any, cast

BACKOFF = 300
BACKOFF_CAP = 1800  # a parked route is tried again at least this often: free quotas come back by the minute
TIMEOUT_PARK = 900
DEFAULT_TIMEOUT = 900
GRACE = 120  # seconds past the gateway's own time limit before the run is killed
CLASSES = ("ok", "model-unavailable", "model-timeout", "model-error", "model-no-change", "infra")
# The gateway refuses a run that names a workflow which already ended: not the model's fault, and no reason to park
ENDED = re.compile(r"may not join|start a new workflow", re.IGNORECASE)
UNAVAILABLE = re.compile(  # a bare number is no status: a compiler's `lib.rs:503:` must not park a model
    r"rate.?limit|is limited|back in \d+s|quota|free usage|usage limit|payment required"
    r"|insufficient (?:credit|balance|funds)|no deployments available|service.?unavailable|overloaded|bad gateway"
    r"|gateway time-?out|APIConnectionError|streaming failed|connection (?:reset|refused|aborted|error)"
    r"|(?:reported|status|http|error|code)[\s:=\"\\]*(?:429|402|5\d\d)\b",
    re.IGNORECASE)
TIMED_OUT = re.compile(r"time.?limit|timed?.?out|stalled|deadline|hung", re.IGNORECASE)
# A provider's own word on when to come back: "back in 38s", "try again in 2 minutes", "retry after 90", "Retry-After: 30"
# A unit, or no letter at all after the number ("retry after 90", "Retry-After: 30"): "2 days" is never read as 2 s
BACK_IN = re.compile(r"(?:back in|try again in|retry[- ]after:?)\s*(\d+)"
                     r"(?:\s*(s|secs?|seconds?|m|mins?|minutes?|h|hrs?|hours?|d|days?|w|weeks?)\b|(?!\s*[a-z]))",
                     re.IGNORECASE)
UNIT = {"m": 60, "h": 3600, "d": 86400, "w": 7 * 86400}
HINT_CAP = 24 * 3600  # seconds: a provider's own time is followed up to a day; the route is tried again after that
EXTRA_COST = ("allowance_usd", "litellm_cost_usd")  # a Go allowance drawn, LiteLLM's own price of the run
HINT_FLOOR = 60  # seconds: a provider's own "back in Ns" is followed, but not sooner than this
Entry = dict[str, Any]
Runner = Callable[[list[str], float], tuple[int, str, bool]]


def default_state() -> Path:
    return Path(os.environ.get("NV_MODEL_HEALTH") or Path.home() / ".cache" / "nv-workers" / "model-health.json")


class Health:
    """The on-disk health table: model id -> {until, strikes, class, reason, client}."""

    def __init__(self, path: str | Path, clock: Callable[[], float] = time.time) -> None:
        self.path = Path(path)
        self.clock = clock

    def load(self) -> dict[str, Entry]:
        try:
            data: Any = json.loads(self.path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return {}
        if not isinstance(data, dict):
            return {}
        table: dict[str, Entry] = {}
        for model, value in cast(dict[Any, Any], data).items():
            if isinstance(value, (int, float)) and not isinstance(value, bool):  # the older {model: until} table
                table[str(model)] = {"until": float(value), "strikes": 1, "class": "model-unavailable", "reason": ""}
            elif isinstance(value, dict):
                entry = cast(Entry, value)
                until, strikes = entry.get("until"), entry.get("strikes", 1)
                if isinstance(until, (int, float)) and not isinstance(until, bool) and isinstance(strikes, int):
                    table[str(model)] = entry
        return table

    def save(self, table: dict[str, Entry]) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        temp = self.path.parent / f".{self.path.name}.{uuid.uuid4().hex}.tmp"
        try:
            temp.write_text(json.dumps(table, indent=1, sort_keys=True) + "\n", encoding="utf-8")
            os.replace(temp, self.path)
        finally:
            temp.unlink(missing_ok=True)  # gone after the rename; a failed write leaves nothing behind

    @contextlib.contextmanager
    def locked(self) -> Generator[None]:
        """Hold the table's lock for one read-modify-write, so two processes never lose each other's update."""
        self.path.parent.mkdir(parents=True, exist_ok=True)
        with open(self.path.with_name(self.path.name + ".lock"), "a", encoding="utf-8") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            try:
                yield
            finally:
                fcntl.flock(lock, fcntl.LOCK_UN)

    def parked(self) -> dict[str, float]:
        """Models parked now, with the time they come back."""
        now = self.clock()
        return {model: float(entry["until"]) for model, entry in self.load().items() if entry["until"] > now}

    def park(self, model: str, kind: str = "model-unavailable", reason: str = "", seconds: float | None = None,
             client: str = "") -> float:
        """Park `model`; returns the time it comes back. The backoff doubles with each strike since the last success."""
        with self.locked():
            return self._park(model, kind, reason, seconds, client)

    def _park(self, model: str, kind: str, reason: str, seconds: float | None, client: str) -> float:
        table = self.load()
        strikes = int(table.get(model, {}).get("strikes", 0)) + 1
        wait: float
        if seconds is not None:
            wait = seconds
        else:
            wait = TIMEOUT_PARK if kind == "model-timeout" else min(BACKOFF * 2 ** (strikes - 1), BACKOFF_CAP)
            hint = back_in(reason)
            if hint is not None:  # the provider says when: follow it, never less than a minute, longer than the cap too
                wait = max(hint, HINT_FLOOR)
        until = self.clock() + wait
        table[model] = {"until": until, "strikes": strikes, "class": kind, "reason": reason[:300], "client": client}
        self.save(table)
        return until

    def clear(self, model: str | None = None) -> None:
        """A model answered (or the operator cleared it): it leaves the table; no model clears the whole table."""
        with self.locked():
            self._clear(model)

    def _clear(self, model: str | None) -> None:
        table = self.load()
        if model is None:
            table = {}
        elif model in table:
            del table[model]
        else:
            return
        self.save(table)


def back_in(reason: str) -> int | None:
    """The seconds a provider's message says to wait, or None when it names no time ("try again in a moment")."""
    found = BACK_IN.search(reason)
    if not found:
        return None
    unit = (found.group(2) or "s").lower()[0]
    return min(int(found.group(1)) * UNIT.get(unit, 1), HINT_CAP)


def result_text(result: dict[str, Any]) -> str:
    """The parts of a gateway result that say why it failed."""
    parts = [result.get(k) for k in ("reason", "code", "message", "stderr_tail", "summary")]
    failure = result.get("failure")
    if isinstance(failure, dict):
        parts += [cast(dict[str, Any], failure).get(k) for k in ("reason", "output_tail")]
    elif failure:
        parts.append(failure)
    return " ".join(str(p) for p in parts if p)


def streamed(result: dict[str, Any]) -> bool:
    tokens = result.get("tokens")
    if not isinstance(tokens, dict):
        return False
    output = cast(dict[str, Any], tokens).get("output")
    return isinstance(output, int) and output > 0


def classify(result: dict[str, Any], mode: str = "") -> tuple[str, str]:
    """(class, reason) of one gateway result; `mode` is the request's (a write run must stage a change)."""
    if result.get("status") == "ok":
        if mode == "write" and result.get("staged_files") == []:
            return "model-no-change", "the run answered ok and staged nothing"
        return "ok", ""
    text = result_text(result)
    reason = " ".join(text.split())[:300]
    if ENDED.search(text):
        return "infra", reason
    if UNAVAILABLE.search(text):
        return "model-unavailable", reason
    if TIMED_OUT.search(text):
        return ("model-timeout" if streamed(result) else "model-unavailable"), reason
    return "model-error", reason or str(result.get("status"))


def unique(name: str) -> str:
    """`name` with a random suffix, at most 80 characters: every gateway run gets a workflow of its own."""
    return f"{(name or 'run')[:71]}-{uuid.uuid4().hex[:8]}"


def gateway_command() -> list[str]:
    value = os.environ.get("NV_MODEL_GATEWAY_CMD")
    return shlex.split(value) if value else ["capped", "3G", "model-gateway"]


def run_gateway(argv: list[str], timeout: float) -> tuple[int, str, bool]:
    """(exit status, stdout, killed by the timeout)."""
    try:
        done = subprocess.run(argv, text=True, errors="replace", capture_output=True, timeout=timeout,
                              check=False)
    except subprocess.TimeoutExpired as exc:
        out = exc.stdout
        return -9, out.decode(errors="replace") if isinstance(out, bytes) else (out or ""), True
    except OSError as exc:
        return 127, json.dumps({"status": "error", "code": "gateway-missing", "message": str(exc)}), False
    return done.returncode, done.stdout, False


PAID_ENV = "NV_POOL_ALLOW_PAID"
GATEWAY_INFRA = 4  # run's exit status when the gateway refused the run as infra
# Clients a factory pool never names, whatever the model: they belong elsewhere or cost more than they say
RESERVED_CLIENTS = {"pi-opencode-go": "it is reserved for the opencode harness",
                    "pi-auto": "its cost class is free, then paid"}


def allowed_paid(names: list[str] | tuple[str, ...] = (), env: dict[str, str] | None = None) -> frozenset[str]:
    """The subsidised models allowed by name: the flag's and NV_POOL_ALLOW_PAID's (comma-separated)."""
    value = (os.environ if env is None else env).get(PAID_ENV, "")
    return frozenset([*names, *(n.strip() for n in value.split(",") if n.strip())])


def key(entry: Entry) -> str:
    """The entry's health-table key: the model id, or `client:model` for a subsidised route."""
    if entry.get("cost_class", "free") == "free":
        return str(entry["model"])
    return f"{entry['client']}:{entry['model']}"


def load_pool(path: str | Path, allow_paid: frozenset[str] | None = None) -> list[Entry]:
    """The pool in a JSON file, checked (`check_pool`)."""
    return check_pool(json.loads(Path(path).read_text(encoding="utf-8")), allow_paid)


def check_pool(data: Any, allow_paid: frozenset[str] | None = None) -> list[Entry]:
    """The entries of a pool, in order; a ValueError or TypeError for a pool the factory may not run: not a list, an
    entry without client, model and family, a cost class other than free (or subsidised and allowed by name), an
    entry that escalates, or a client in RESERVED_CLIENTS."""
    allow = allowed_paid() if allow_paid is None else allow_paid
    if not isinstance(data, list) or not data:
        raise ValueError("the pool is a non-empty JSON list of {client, model, family}")
    pool: list[Entry] = []
    for item in cast(list[Any], data):
        if not isinstance(item, dict):
            raise TypeError(f"not a pool entry: {item!r}")
        entry = cast(Entry, item)
        if not all(isinstance(entry.get(k), str) and entry.get(k) for k in ("client", "model", "family")):
            raise ValueError(f"a pool entry needs client, model and family: {entry!r}")
        if entry["client"] in RESERVED_CLIENTS:
            raise ValueError(f"the factory never runs {entry['client']}: {RESERVED_CLIENTS[entry['client']]}")
        cost = entry.get("cost_class", "free")
        if entry.get("escalate") or not (cost == "free" or (cost == "subsidised" and entry["model"] in allow)):
            raise ValueError(f"only free entries, or subsidised ones allowed by name, that never escalate belong in "
                             f"the pool: {entry['model']}")
        pool.append(entry)
    return pool


def run_pool(pool: list[Entry], request: dict[str, Any], health: Health, timeout: float = DEFAULT_TIMEOUT,
             exclude: tuple[str, ...] = (), runner: Runner = run_gateway, workdir: Path | None = None
             ) -> tuple[int, dict[str, Any]]:
    """Try the healthy models in pool order; returns (exit status, record)."""
    if request.get("escalate"):
        raise ValueError("the request asks to escalate; the pool never escalates")
    parked = health.parked()
    tries: list[dict[str, Any]] = []
    record: dict[str, Any] = {"tries": tries, "model": None, "client": None, "family": None, "class": None,
                              "result": None, "cost_usd": None,
                              "skipped": sorted(key(m) for m in pool if key(m) in parked)}
    workdir = workdir or health.path.parent
    workdir.mkdir(parents=True, exist_ok=True)
    for entry in pool:
        name = key(entry)
        if name in parked or entry["family"] in exclude:
            continue
        payload = {**request, "client": entry["client"], "model": entry["model"], "escalate": False,
                   "time_limit_s": int(timeout), "workflow": unique(str(request.get("workflow", "")))}
        path = workdir / f".pool-request-{uuid.uuid4().hex}.json"
        path.write_text(json.dumps(payload), encoding="utf-8")
        started = health.clock()
        try:
            code, out, killed = runner([*gateway_command(), "run", "--input", str(path)], timeout + GRACE)
        finally:
            path.unlink(missing_ok=True)
        seconds = round(health.clock() - started, 1)
        if killed:
            result: dict[str, Any] = {"status": "failed", "reason": "time-limit", "message": "killed past the limit"}
            kind, reason = "model-timeout", f"killed after {seconds}s"
        else:
            try:
                parsed: Any = json.loads(out)
            except ValueError:
                parsed = None
            result = (cast(dict[str, Any], parsed) if isinstance(parsed, dict)
                      else {"status": "error", "code": "unparsable", "message": f"exit {code}: {out.strip()[-300:]}"})
            kind, reason = classify(result, str(request.get("mode", "")))
        cost = result.get("cost_usd")
        cost = float(cost) if isinstance(cost, (int, float)) and not isinstance(cost, bool) else None
        tokens = result.get("tokens")
        tried: dict[str, Any] = {"model": entry["model"], "client": entry["client"], "family": entry["family"],
                                 "cost_class": entry.get("cost_class"), "started": round(started, 3),
                                 "class": kind, "seconds": seconds, "reason": reason, "cost_usd": cost,
                                 "tokens": tokens if isinstance(tokens, dict) else None}
        for extra in EXTRA_COST:  # what a route reports beyond cost_usd, only when it does
            value = result.get(extra)
            if isinstance(value, (int, float)) and not isinstance(value, bool):
                tried[extra] = float(value)
        tries.append(tried)
        if cost is not None:
            record["cost_usd"] = (record["cost_usd"] or 0.0) + cost
        record.update(model=entry["model"], client=entry["client"], family=entry["family"], result=result)
        record["class"] = kind
        if kind == "ok":
            health.clear(name)
            return 0, record
        if kind in ("model-unavailable", "model-no-change"):
            # a model that answers without changing anything is as unhealthy as one that does not answer
            health.park(name, kind, reason, client=entry["client"])
            continue  # never retried in place: the next healthy model
        if kind == "model-timeout":
            health.park(name, kind, reason, client=entry["client"])
        return (GATEWAY_INFRA if kind == "infra" else 1), record
    if not tries:
        record["class"] = "model-unavailable"
    if any(t["class"] == "model-no-change" for t in tries):
        record["class"] = "model-no-change"
        return 1, record  # a model answered and changed nothing: a model failure, whichever model was tried last
    return 3, record


def main(argv: list[str] | None = None, runner: Runner = run_gateway, out: Any = sys.stdout,
         clock: Callable[[], float] = time.time) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    shared = argparse.ArgumentParser(add_help=False)
    shared.add_argument("--state")
    go = sub.add_parser("run", parents=[shared])
    go.add_argument("--pool", required=True)
    go.add_argument("--request", required=True)
    go.add_argument("--timeout", type=float, default=DEFAULT_TIMEOUT)
    go.add_argument("--out")
    go.add_argument("--exclude-family", action="append", default=[])
    go.add_argument("--allow-paid", action="append", default=[], help="a subsidised model the pool may run")
    sub.add_parser("status", parents=[shared])
    stop = sub.add_parser("park", parents=[shared])
    stop.add_argument("model")
    stop.add_argument("--seconds", type=float)
    stop.add_argument("--reason", default="parked by hand")
    free = sub.add_parser("clear", parents=[shared])
    free.add_argument("model", nargs="?")
    args = parser.parse_args(argv)
    health = Health(args.state or default_state(), clock)
    try:
        if args.command == "status":
            now = clock()
            table = {m: {**e, "parked": e["until"] > now, "back_in_s": max(0, round(e["until"] - now))}
                     for m, e in health.load().items()}
            print(json.dumps(table, indent=1, sort_keys=True), file=out)
            return 0
        if args.command == "park":
            print(json.dumps({"model": args.model, "until": health.park(args.model, "model-unavailable",
                                                                       args.reason, args.seconds)}), file=out)
            return 0
        if args.command == "clear":
            health.clear(args.model)
            return 0
        request: Any = json.loads(Path(args.request).read_text(encoding="utf-8"))
        if not isinstance(request, dict):
            raise TypeError("the request is a JSON object")
        code, record = run_pool(load_pool(args.pool, allowed_paid(args.allow_paid)), cast(dict[str, Any], request), health, args.timeout,
                                tuple(args.exclude_family), runner)
    except (OSError, ValueError, TypeError) as exc:
        print(f"model_pool: {exc}", file=sys.stderr)
        return 2
    text = json.dumps(record, indent=1, sort_keys=True)
    if args.out:
        Path(args.out).write_text(text + "\n", encoding="utf-8")
    print(text, file=out)
    return code


if __name__ == "__main__":  # pragma: no cover - exercised by the subprocess test
    sys.exit(main())
