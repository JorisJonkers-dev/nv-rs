#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""The porting factory's progress page: one self-contained HTML file built from the factory's own files.

    python3 -I scripts/fork/factory_dashboard.py build [--work WORK]... [--bench-log LOG]...
        [--health HEALTH.json]... [--repo CHECKOUT] [--target-per-day 1000] [--no-live] --out page.html
    python3 -I scripts/fork/factory_dashboard.py serve [--work WORK]... [--port 8765] [--bind 127.0.0.1]
    python3 -I scripts/fork/factory_dashboard.py snapshot [--registry FILE] --out page.html

Without `--work` the page reads the factory's run registry (`factory_registry.py`): every work directory and benchmark
log that `factory_worker.py` and `bench_run.py` registered when they started. `serve` reads it again on every request,
so a run that starts later shows up; `snapshot` writes the page of the registered runs atomically, for publishing.

What it reads, and what each part of the page shows:

- WORK/worker-log.jsonl (each worker's task log, `factory_worker.py`): accepted and attempted ports per hour over the
  last hour and day (the rate over the wall span the window covers, so a factory that started ten minutes ago is not
  read as idle for fifty), acceptance overall and on the first model attempt, per model (client:model) its tries,
  outcomes, success rate and median seconds, its resolution rate against cost (`resolution`: resolved functions
  per hour of its attempts' time, dollars and tokens per resolved function, failed attempts included), failure classes
  by hour, the day replay and the family race grid;
- WORK/status.json (the worker's live status): the worktree slots in flight with their stage, attempt, route and
  elapsed time, and the loop's memory estimate against its budget; a status whose worker is gone is shown as stopped;
- WORK/cost-ledger.jsonl (`cost_ledger.py`), else the tries of the worker log: cost per day, model, route and
  accepted function, reported and estimated at list price, with allowance routes called out;
- a pool health table (`--health`, else `health.json` beside a work directory, else the default table): parked
  routes, until when and why;
- benchmark logs (`--bench-log`, `port_benchmark.py` rows);
- the checkout (`--repo`): functions native out of the hand translations from docs/media/fork-progress.json (the
  progress counts CI keeps), and per family the typed and remaining functions by `port_tasks.py`'s family rule;
- live (unless `--no-live`): /proc/meminfo, each slot's processes (those whose working directory is in the slot's
  worktree or task directory, by /proc, their RSS summed) and `docker stats` of the containers that mount a slot's
  path, a path inside it or a parent of it (DOCKER_HOST, else the rootless socket of this user).

Everything the page needs is inside it: data as JSON, CSS and script inline, no fetch and no external font. `serve`
rebuilds it on every request and the page reloads itself every 30 seconds. Pure standard library.
"""
import argparse
import html
import http.server
import json
import os
import random
import re
import statistics
import subprocess
import sys
import time
from collections.abc import Callable, Iterable
from pathlib import Path
from typing import Any, cast

FORK = Path(__file__).resolve().parent
REPO = FORK.parent.parent
sys.path.insert(0, str(FORK))
import cost_ledger
import factory_registry
import port_tasks

TEMPLATE = FORK / "factory-dashboard.html"
PROGRESS = Path("docs") / "media" / "fork-progress.json"
TARGET_PER_DAY = 1000
OUTCOMES = ("accepted", "model-wrong", "model-timeout", "infra", "model-unavailable")  # the page's stacking order
MODEL_RAN = ("ok", "model-wrong", "model-timeout", "infra")  # an attempt in which a model answered or was judged
HOURS = 24
LONG_TASK = 15 * 60  # seconds: a slot past this is highlighted
REFRESH = 30
GIB = 1024 ** 3
Record = dict[str, Any]
Runner = Callable[[list[str]], tuple[int, str]]


def read_jsonl(path: Path) -> list[Record]:
    """The objects of a JSON-lines file; a missing file is empty and an unreadable line is skipped."""
    return cost_ledger.read(path)


def read_json(path: Path) -> Any:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None


def label_of(work: Path) -> str:
    """A work directory's name on the page: its own name, or its parent's when it is called `work`."""
    return work.parent.name if work.name == "work" and work.parent.name else work.name


def num(value: Any, default: float = 0.0) -> float:
    return float(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else default


def finished(record: Record) -> float:
    return num(record.get("started")) + num(record.get("wall"))


def attempts_of(record: Record) -> list[Record]:
    return [cast(Record, a) for a in cast(list[Any], record.get("attempts") or []) if isinstance(a, dict)]


def attempted(record: Record) -> bool:
    """A task a model worked on to a verdict: accepted or rejected (not skipped, halted or deferred)."""
    return record.get("outcome") in ("accepted", "rejected")


def accepted(record: Record) -> bool:
    return record.get("outcome") == "accepted"


def attempt_times(record: Record) -> list[tuple[Record, float]]:
    """Each attempt with its end time: its own `ended`, else rebuilt from the stage times after the queue wait."""
    start = num(record.get("started"))
    end = finished(record) if record.get("wall") is not None else None
    clock = start + num(record.get("queue_wait"))
    out: list[tuple[Record, float]] = []
    for attempt in attempts_of(record):
        clock += sum(num(attempt.get(k)) for k in ("model_wait", "model_seconds", "verify_wait", "verify_seconds"))
        at = num(attempt.get("ended"), clock) if attempt.get("ended") is not None else clock
        out.append((attempt, min(at, end) if end is not None else at))
    return out


def outcome_of(kind: Any) -> str:
    """An attempt class as an outcome of the page."""
    return {"ok": "accepted", "model-no-change": "model-wrong", "model-error": "model-wrong"}.get(
        str(kind), str(kind) if kind in OUTCOMES else "infra")


def try_outcome(tried: Record, attempt_class: Any) -> str:
    """What one try of the pool came to: an `ok` try shares its attempt's verdict, any other its own class."""
    kind = tried.get("class")
    if kind == "ok":
        return outcome_of(attempt_class) if attempt_class not in (None, "model-unavailable") else "infra"
    return outcome_of(kind)


def window(records: list[Record], now: float, hours: float, first: float | None) -> dict[str, Any]:
    """Accepted and attempted tasks that finished in the last `hours`, per hour of the span the window covers."""
    since = now - hours * 3600
    done = [r for r in records if attempted(r) and since < finished(r) <= now]
    span = 0.0 if first is None else max(0.0, min(hours, (now - first) / 3600))
    span = max(span, 1 / 60) if done else span
    got = sum(1 for r in done if accepted(r))
    return {"accepted": got, "attempted": len(done), "hours": round(span, 3),
            "accepted_per_hour": round(got / span, 2) if span else 0.0,
            "attempted_per_hour": round(len(done) / span, 2) if span else 0.0}


def first_model_attempt(record: Record) -> Record | None:
    return next((a for a in attempts_of(record) if a.get("class") in MODEL_RAN), None)


def tiles(records: list[Record], now: float, today_start: float) -> dict[str, Any]:
    """The header figures: rates over the last hour and day and the whole log, acceptance, today's count."""
    tried = [r for r in records if attempted(r)]
    first = min((num(r.get("started")) for r in tried), default=None)
    last = max((finished(r) for r in tried), default=None)
    span = (last - first) / 3600 if first is not None and last is not None and last > first else 0.0
    got = [r for r in tried if accepted(r)]
    first_try = sum(1 for r in tried if (first_model_attempt(r) or {}).get("class") == "ok")
    day = window(records, now, 24, first)
    return {"hour": window(records, now, 1, first), "day": day,
            "span": {"accepted": len(got), "attempted": len(tried), "hours": round(span, 3),
                     "accepted_per_hour": round(len(got) / span, 2) if span else 0.0,
                     "attempted_per_hour": round(len(tried) / span, 2) if span else 0.0},
            "rate": round(len(got) / len(tried), 4) if tried else None,
            "first_try": round(first_try / len(tried), 4) if tried else None,
            "today": sum(1 for r in got if finished(r) >= today_start),
            "per_day": round(day["accepted_per_hour"] * 24, 1)}


def model_stats(records: list[Record]) -> list[dict[str, Any]]:
    """Per route (client:model, or the model alone in an older log): tries, outcomes, success rate, seconds, cost."""
    routes: dict[str, dict[str, Any]] = {}
    for record in records:
        for attempt in attempts_of(record):
            for tried in cast(list[Record], attempt.get("tries") or []):
                model = str(tried.get("model") or attempt.get("model") or "?")
                client = tried.get("client")
                route = route_of(tried, attempt)
                row = routes.setdefault(route, {"route": route, "client": client, "model": model, "tries": 0,
                                                "outcomes": dict.fromkeys(OUTCOMES, 0), "seconds": [], "cost": []})
                row["tries"] += 1
                row["outcomes"][try_outcome(tried, attempt.get("class"))] += 1
                if isinstance(tried.get("seconds"), (int, float)):
                    row["seconds"].append(float(tried["seconds"]))
                row["cost"].append(cost_ledger.money(tried.get("cost_usd")))
    out: list[dict[str, Any]] = []
    for row in routes.values():
        ran = row["tries"] - row["outcomes"]["model-unavailable"]
        seconds = cast(list[float], row.pop("seconds"))
        row["cost_usd"] = cost_ledger.total(cast(list[float | None], row.pop("cost")))
        row["success"] = round(row["outcomes"]["accepted"] / ran, 4) if ran else None
        row["median_seconds"] = round(statistics.median(seconds), 1) if seconds else None
        out.append(row)
    return sorted(out, key=lambda r: (-r["outcomes"]["accepted"], -r["tries"], r["route"]))


def hour_starts(end: float, hours: int = HOURS) -> list[float]:
    """The starts of the `hours` one-hour buckets of the window that ends at `end`: the same rolling window as the
    header's "last 24 hours", so the replay and the header count the same ports."""
    return [end - (hours - i) * 3600 for i in range(hours)]


def bucket(starts: list[float], at: float) -> int | None:
    """The bucket of a time: each one runs (start, start + 1 h], as the header's window does, so a task that ended
    exactly at the window's end is in the last bucket and one that ended exactly at its start is outside."""
    if not starts:
        return None
    index = -int(-(at - starts[0]) // 3600) - 1
    return index if 0 <= index < len(starts) else None


def replay_end(records: list[Record], now: float) -> float:
    """Where the replay's day ends: now, or the last finish when nothing finished in the last day."""
    last = max((finished(r) for r in records if attempted(r)), default=None)
    return now if last is None or last > now - 24 * 3600 else last


def replay(records: list[Record], starts: list[float], typed: Iterable[str] = ()) -> dict[str, Any]:
    """Accepted and attempted per hour of the replay, and each accepted port's time and family in order. An event is
    `pending` (it takes one off its family's functions left) when its function is not typed in the checkout (a port
    merged since is counted in the checkout already) and no earlier event of the replay took the same function."""
    got, tried = [0] * len(starts), [0] * len(starts)
    events: list[dict[str, Any]] = []
    for record in records:
        index = bucket(starts, finished(record))
        if index is None or not attempted(record):
            continue
        tried[index] += 1
        if accepted(record):
            got[index] += 1
            events.append({"t": round(finished(record), 1), "family": record.get("family"),
                           "address": record.get("address")})
    events.sort(key=lambda e: e["t"])
    done = set(typed)
    for event in events:
        address = str(event.get("address"))
        event["pending"] = address not in done
        done.add(address)
    return {"accepted": got, "attempted": tried, "events": events}


def failures_by_hour(records: list[Record], starts: list[float]) -> dict[str, list[int]]:
    """Attempt outcomes per hour of the replay, by the time each attempt ended."""
    out = {kind: [0] * len(starts) for kind in OUTCOMES}
    for record in records:
        for attempt, at in attempt_times(record):
            index = bucket(starts, at)
            if index is not None and attempt.get("class") is not None:
                out[outcome_of(attempt.get("class"))][index] += 1
    return out


def race(records: list[Record], starts: list[float]) -> list[dict[str, Any]]:
    """Per family, per hour of the replay: [accepted, attempted] of the tasks that finished in it (the page paints
    an hour green when every one was accepted and red when one was not)."""
    rows: dict[str, list[list[int]]] = {}
    for record in records:
        index = bucket(starts, finished(record))
        if index is None or not attempted(record):
            continue
        cells = rows.setdefault(str(record.get("family") or "?"), [[0, 0] for _ in starts])
        cells[index][0] += int(accepted(record))
        cells[index][1] += 1
    return [{"family": family, "cells": cells} for family, cells in sorted(rows.items())]


def tries_of(attempt: Record) -> list[Record]:
    """An attempt's tries; an older log kept the cost on the attempt only, and it goes on the last try."""
    tries = [dict(cast(Record, t)) for t in cast(list[Any], attempt.get("tries") or []) if isinstance(t, dict)]
    if tries and all(t.get("cost_usd") is None for t in tries) and attempt.get("cost_usd") is not None:
        tries[-1]["cost_usd"] = attempt.get("cost_usd")
    return tries


def route_of(tried: Record, attempt: Record | None = None) -> str:
    model = str(tried.get("model") or (attempt or {}).get("model") or "?")
    return f"{tried['client']}:{model}" if tried.get("client") else model


def resolution(records: list[Record], prices: cost_ledger.Prices) -> list[dict[str, Any]]:
    """Per route, how fast and at what cost it resolves functions, failed attempts included.

    An attempt's time (model wait, model run, verify wait, verify) counts for the route of its last try: the one that
    answered, or was refused last. Each try's reported cost, list-price estimate and tokens count for its own route.
    A route resolves a function when its attempt is accepted; the time to resolve is from the task's first attempt to
    that attempt's end, whichever routes the earlier attempts ran on. A route's cost or tokens are known only when
    every one of its tries reported them; otherwise they stay unknown, never 0."""
    rows: dict[str, dict[str, Any]] = {}

    def row(route: str, tried: Record) -> dict[str, Any]:
        return rows.setdefault(route, {
            "route": route, "client": tried.get("client"), "model": tried.get("model"), "attempts": 0,
            "resolved": 0, "seconds": 0.0, "resolve_seconds": [], "tries": 0, "reported": [], "estimated": [],
            "tokens": {"input": 0, "cached": 0, "output": 0}, "unknown_tokens": 0})

    for record in records:
        begin = num(record.get("started")) + num(record.get("queue_wait"))
        for attempt, end in attempt_times(record):
            tries = tries_of(attempt)
            if not tries:
                continue  # a harness failure before any model ran: no route's time
            for tried in tries:
                own = row(route_of(tried, attempt), tried)
                own["tries"] += 1
                own["reported"].append(cost_ledger.money(tried.get("cost_usd")))
                own["estimated"].append(cost_ledger.estimate(tried.get("model"), tried.get("tokens"), prices))
                used = cost_ledger.tokens_of(tried.get("tokens"))
                if used is None:
                    own["unknown_tokens"] += 1
                else:
                    for key in ("input", "cached", "output"):
                        own["tokens"][key] += used.get(key, 0)
            last = row(route_of(tries[-1], attempt), tries[-1])
            last["attempts"] += 1
            last["seconds"] += sum(num(attempt.get(k)) for k in ("model_wait", "model_seconds", "verify_wait",
                                                                 "verify_seconds"))
            if attempt.get("class") == "ok":
                last["resolved"] += 1
                last["resolve_seconds"].append(max(0.0, end - begin))
    out: list[dict[str, Any]] = []
    for data in rows.values():
        resolved, hours = data["resolved"], data["seconds"] / 3600
        reported = None if None in data["reported"] else round(sum(cast(list[float], data["reported"])), 6)
        estimated = None if None in data["estimated"] else round(sum(cast(list[float], data["estimated"])), 6)
        tokens = None if data["unknown_tokens"] else {**data["tokens"], "total": data["tokens"]["input"]
                                                      + data["tokens"]["output"]}
        waits = cast(list[float], data["resolve_seconds"])

        def per(value: float | None) -> float | None:
            return round(value / resolved, 6) if value is not None and resolved else None

        def per_dollar(value: float | None) -> float | None:
            return round(resolved / value, 3) if value else None

        out.append({"route": data["route"], "client": data["client"], "model": data["model"],
                    "attempts": data["attempts"], "tries": data["tries"], "resolved": resolved,
                    "hours": round(hours, 3), "resolved_per_hour": round(resolved / hours, 3) if hours else None,
                    "mean_resolve_seconds": round(statistics.mean(waits), 1) if waits else None,
                    "reported": reported, "estimated": estimated,
                    "unknown_reported": sum(1 for v in data["reported"] if v is None),
                    "unknown_estimate": sum(1 for v in data["estimated"] if v is None),
                    "per_resolved_reported": per(reported), "per_resolved_estimated": per(estimated),
                    "resolved_per_dollar_reported": per_dollar(reported),
                    "resolved_per_dollar_estimated": per_dollar(estimated),
                    "tokens": tokens, "unknown_tokens": data["unknown_tokens"],
                    "tokens_per_resolved": {k: round(v / resolved) for k, v in tokens.items()}
                    if tokens is not None and resolved else None})
    return sorted(out, key=lambda r: (-r["resolved"], r["route"]))


CALLEE = re.compile(r"open function|not translated yet|untranslated function", re.IGNORECASE)
STATES = ("accepted", "model-wrong", "callee", "infra", "model-timeout", "unavailable", "in-flight", "queued")


def block_state(record: Record) -> tuple[str, str]:
    """What became of a function the factory tried, and why: accepted, the class of the last judged attempt (a
    rejection that names an untranslated callee is `callee`, waiting on that function), or `unavailable` when no
    model could take it."""
    if accepted(record):
        return "accepted", ""
    judged = [a for a in attempts_of(record) if a.get("class") in ("model-wrong", "model-timeout", "infra")]
    if not judged:
        return "unavailable", "no model could take it"
    last = judged[-1]
    lines = [str(x) for x in cast(list[Any], last.get("feedback") or [])]
    reason = str(last.get("detail") or (lines[0] if lines else "") or last.get("class"))
    if last.get("class") == "model-wrong" and any(CALLEE.search(line) for line in [reason, *lines]):
        return "callee", next((line for line in lines if CALLEE.search(line)), reason)[:200]
    return str(last.get("class")), reason[:200]


def blocks(records: list[Record], tasks: list[dict[str, Any]]) -> dict[str, Any]:
    """One block per function the factory tried, per family: its latest run's state, and the tasks in flight now."""
    latest: dict[str, Record] = {}
    for record in records:
        if record.get("outcome") in ("accepted", "rejected", "deferred"):
            address = str(record.get("address"))
            if address not in latest or num(record.get("started")) >= num(latest[address].get("started")):
                latest[address] = record
    cells: dict[str, dict[str, dict[str, Any]]] = {}
    for address, record in latest.items():
        state, reason = block_state(record)
        tried = [a for a in attempts_of(record) if a.get("class") in MODEL_RAN]
        cells.setdefault(str(record.get("family") or "?"), {})[address] = {
            "a": address, "s": state, "r": reason, "n": len(tried),
            "m": (tried[-1].get("model") if tried else None), "t": round(finished(record), 1)}
    for task in tasks:
        address = str(task.get("address"))
        family = str(task.get("family") or "?")
        if cells.get(family, {}).get(address, {}).get("s") == "accepted":
            continue
        cells.setdefault(family, {})[address] = {
            "a": address, "s": "queued" if task.get("stage") == "queued" else "in-flight",
            "r": str(task.get("stage") or ""), "n": task.get("attempt") or 0, "m": task.get("model"), "t": None}
    order = {state: i for i, state in enumerate(STATES)}
    rows: list[dict[str, Any]] = [
        {"family": family, "cells": sorted(row.values(), key=lambda c: (order[c["s"]], c["a"]))}
        for family, row in cells.items()]
    counts: dict[str, int] = dict.fromkeys(STATES, 0)
    for row in cells.values():
        for cell in row.values():
            counts[str(cell["s"])] += 1
    return {"rows": sorted(rows, key=lambda r: (-len(r["cells"]), r["family"])), "counts": counts,
            "states": list(STATES)}


def cumulative(records: list[Record], now: float) -> dict[str, Any]:
    """Accepted ports over the logs' span: each acceptance's time and the running count, from the first start."""
    tried = [r for r in records if attempted(r)]
    times = sorted(finished(r) for r in tried if accepted(r))
    start = min((num(r.get("started")) for r in tried), default=None)
    return {"start": start, "end": max([now if start is not None else 0.0, *times]),
            "points": [[round(t, 1), i + 1] for i, t in enumerate(times)]}


def merge_models(stats: list[dict[str, Any]], resolved: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """One row per route: its outcomes and success with its resolution rate, cost and tokens per resolved function."""
    by_route = {r["route"]: r for r in resolved}
    keep = ("resolved", "attempts", "hours", "resolved_per_hour", "mean_resolve_seconds", "per_resolved_reported",
            "per_resolved_estimated", "resolved_per_dollar_reported", "resolved_per_dollar_estimated",
            "tokens_per_resolved", "unknown_tokens")
    return [{**row, **{k: by_route.get(row["route"], {}).get(k) for k in keep}} for row in stats]


def cost_runs(records: list[Record], ledger: list[Record], prices: cost_ledger.Prices) -> list[Record]:
    """One work directory's runs as ledger lines: its ledger, else lines rebuilt from the tries of its log (an older
    log's attempt cost goes on the attempt's last try)."""
    if ledger:
        return ledger
    runs: list[Record] = []
    for record in records:
        for attempt, at in attempt_times(record):
            for tried in tries_of(attempt):
                runs.append(cost_ledger.entry("implement", str(record.get("address")), tried, prices,
                                              at=num(tried.get("started"), at),
                                              attempt=int(num(attempt.get("n"), 0)) or None))
    return runs


def strict(values: list[float | None]) -> float | None:
    """The sum when every value is known; None when any is unknown or there is none."""
    return None if not values or None in values else round(sum(cast(list[float], values)), 6)


def share(value: float | None, n: int) -> float | None:
    return round(value / n, 6) if value is not None and n else None


def local_day(at: float) -> str:
    return time.strftime("%Y-%m-%d", time.localtime(at))


def costs(runs: list[Record], records: list[Record]) -> dict[str, Any]:
    """Cost per day, route, client and accepted function, reported and estimated; allowance routes apart."""

    def sums(rows: list[Record]) -> dict[str, Any]:
        """A figure is known only when every run's is; `*_known` is the sum of the known ones (the page shows "at
        least" that, with the count of unknown runs)."""
        reported = [cost_ledger.money(r.get("cost_usd")) for r in rows]
        estimated = [cost_ledger.money(r.get("estimated_usd")) for r in rows]
        return {"runs": len(rows), "reported": strict(reported), "estimated": strict(estimated),
                "reported_known": cost_ledger.total(reported), "estimated_known": cost_ledger.total(estimated),
                "unknown_reported": sum(1 for v in reported if v is None),
                "unknown_estimate": sum(1 for v in estimated if v is None)}

    def by(key: Callable[[Record], str]) -> dict[str, list[Record]]:
        groups: dict[str, list[Record]] = {}
        for run in runs:
            groups.setdefault(key(run), []).append(run)
        return groups

    implement = [r for r in runs if r.get("purpose", "implement") == "implement"]
    got = [r for r in records if accepted(r)]
    per_day_accepted: dict[str, int] = {}
    for record in got:
        day = local_day(finished(record))
        per_day_accepted[day] = per_day_accepted.get(day, 0) + 1
    days: list[dict[str, Any]] = []
    for day, rows in sorted(by(lambda r: local_day(num(r.get("at")))).items()):
        landed = per_day_accepted.get(day, 0)
        row: dict[str, Any] = {"day": day, **sums(rows), "accepted": landed}
        work = sums([r for r in rows if r.get("purpose", "implement") == "implement"])
        for key in ("reported", "estimated"):
            row[f"per_accepted_{key}"] = share(work[key], landed)
            row[f"per_accepted_{key}_known"] = share(work[f"{key}_known"], landed)
        days.append(row)
    routes: list[dict[str, Any]] = [{"route": route, "client": rows[0].get("client"), "model": rows[0].get("model"),
               "cost_class": rows[0].get("cost_class"), "allowance": bool(rows[0].get("allowance")), **sums(rows)}
              for route, rows in by(lambda r: f"{r.get('client') or '?'}:{r.get('model') or '?'}").items()]
    clients: list[dict[str, Any]] = [{"client": client, "allowance": bool(rows[0].get("allowance")), **sums(rows)}
               for client, rows in by(lambda r: str(r.get("client") or "?")).items()]
    work = sums(implement)
    return {"total": sums(runs), "allowance": sums([r for r in runs if r.get("allowance")]),
            "reviews": sums([r for r in runs if r.get("purpose") == "review"]),
            "per_accepted": {"accepted": len(got), "reported": share(work["reported"], len(got)),
                             "estimated": share(work["estimated"], len(got)),
                             "reported_known": share(work["reported_known"], len(got)),
                             "estimated_known": share(work["estimated_known"], len(got)),
                             "unknown_reported": work["unknown_reported"],
                             "unknown_estimate": work["unknown_estimate"]},
            "days": days, "routes": sorted(routes, key=lambda r: (-(r["estimated"] or 0), -r["runs"], r["route"])),
            "clients": sorted(clients, key=lambda r: (-(r["estimated"] or 0), r["client"]))}


def health_rows(path: Path, now: float) -> list[dict[str, Any]]:
    """The routes of a pool health table, parked first."""
    table = read_json(path)
    if not isinstance(table, dict):
        return []
    rows: list[dict[str, Any]] = []
    for route, entry in cast(dict[str, Any], table).items():
        if not isinstance(entry, dict):
            continue
        value = cast(dict[str, Any], entry)
        until = num(value.get("until"))
        rows.append({"route": route, "client": value.get("client"), "class": value.get("class"),
                     "reason": str(value.get("reason") or "")[:200], "strikes": value.get("strikes"),
                     "until": until, "parked": until > now, "source": label_of(path.parent)})
    return sorted(rows, key=lambda r: (not r["parked"], -r["until"], r["route"]))


def parse_meminfo(text: str) -> dict[str, float] | None:
    """Total, available and used memory in GiB from /proc/meminfo's text; None without MemTotal."""
    values: dict[str, float] = {}
    for line in text.splitlines():
        found = re.match(r"(\w+):\s+(\d+)\s*kB", line)
        if found:
            values[found.group(1)] = int(found.group(2)) * 1024 / GIB
    if "MemTotal" not in values:
        return None
    available = values.get("MemAvailable", values.get("MemFree", 0.0))
    return {"total_gb": round(values["MemTotal"], 2), "available_gb": round(available, 2),
            "used_gb": round(values["MemTotal"] - available, 2)}


UNITS = {"b": 1, "kib": 1024, "mib": 1024 ** 2, "gib": GIB, "tib": 1024 ** 4,
         "kb": 1000, "mb": 1000 ** 2, "gb": 1000 ** 3, "tb": 1000 ** 4}


def parse_size(text: str) -> float | None:
    """GiB of a docker size such as `1.2GiB` or `512MB`; None when it is not one."""
    found = re.fullmatch(r"\s*([\d.]+)\s*([A-Za-z]+)\s*", text)
    if not found or found.group(2).lower() not in UNITS:
        return None
    try:
        return float(found.group(1)) * UNITS[found.group(2).lower()] / GIB
    except ValueError:
        return None


def parse_docker(ps: str, stats: str) -> list[dict[str, Any]]:
    """Containers with their memory (GiB) and mounts, from `docker ps` (ID|Names|Mounts) and `docker stats`
    (Name|MemUsage) lines."""
    mounts: dict[str, str] = {}
    for line in ps.splitlines():
        parts = line.split("|", 2)
        if len(parts) == 3:
            mounts[parts[1]] = parts[2]
    out: list[dict[str, Any]] = []
    for line in stats.splitlines():
        parts = line.split("|", 1)
        if len(parts) != 2:
            continue
        size = parse_size(parts[1].split("/")[0])
        if size is not None:
            out.append({"name": parts[0], "gb": round(size, 3), "mounts": mounts.get(parts[0], "")})
    return out


def docker_host(env: dict[str, str]) -> str | None:
    if env.get("DOCKER_HOST"):
        return env["DOCKER_HOST"]
    socket = Path(f"/run/user/{os.getuid()}/docker.sock")
    return f"unix://{socket}" if socket.exists() else None


def run_command(argv: list[str]) -> tuple[int, str]:
    try:
        done = subprocess.run(argv, capture_output=True, text=True, errors="replace", timeout=20, check=False)
    except (OSError, subprocess.TimeoutExpired) as exc:
        return 127, str(exc)
    return done.returncode, done.stdout


def containers(runner: Runner = run_command, env: dict[str, str] | None = None) -> tuple[list[dict[str, Any]], str]:
    """The containers' memory, and a note when docker could not be read."""
    host = docker_host(dict(os.environ if env is None else env))
    if host is None:
        return [], "no docker socket found (DOCKER_HOST unset)"
    base = ["env", f"DOCKER_HOST={host}", "docker"]
    code, ps = runner([*base, "ps", "--no-trunc", "--format", "{{.ID}}|{{.Names}}|{{.Mounts}}"])
    if code:
        return [], f"docker ps failed: {ps.strip()[-160:]}"
    code, stats = runner([*base, "stats", "--no-stream", "--format", "{{.Name}}|{{.MemUsage}}"])
    if code:
        return [], f"docker stats failed: {stats.strip()[-160:]}"
    return parse_docker(ps, stats), ""


def under(path: str, root: str) -> bool:
    """Whether `path` is `root` or inside it (factory-slot-3 is not inside factory-slot-30)."""
    return bool(root) and (path == root or path.startswith(root.rstrip("/") + "/"))


def process_rss(paths: dict[str, list[str]], proc: Path = Path("/proc")) -> dict[str, float]:
    """GiB of resident memory per key, summed over the processes whose working directory is under one of its paths."""
    out = dict.fromkeys(paths, 0.0)
    entries: list[Path] = sorted(proc.iterdir()) if proc.is_dir() else []
    for entry in entries:
        if not entry.name.isdigit():
            continue
        try:
            cwd = os.readlink(entry / "cwd")
            status = (entry / "status").read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        found = re.search(r"^VmRSS:\s+(\d+)\s*kB", status, re.MULTILINE)
        if not found:
            continue
        for key, roots in paths.items():
            if any(under(cwd, root) for root in roots):
                out[key] += int(found.group(1)) * 1024 / GIB
                break
    return {key: round(value, 3) for key, value in out.items()}


def alive(pid: Any) -> bool:
    if not isinstance(pid, int) or pid <= 0:
        return False
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def slots(statuses: list[tuple[str, Any]], now: float, live: bool,
          is_alive: Callable[[Any], bool] = alive) -> dict[str, Any]:
    """The workers and their tasks in flight; a stopped worker's tasks are not running."""
    workers: list[dict[str, Any]] = []
    tasks: list[dict[str, Any]] = []
    for label, status in statuses:
        if not isinstance(status, dict):
            continue
        data = cast(dict[str, Any], status)
        running = is_alive(data.get("pid")) if live else True
        workers.append({"label": label, "pid": data.get("pid"), "running": running, "updated": data.get("updated"),
                        "modelling": data.get("modelling", 0), "verifying": data.get("verifying", 0),
                        "loop_gb": num(data.get("loop_gb")), "budget_gb": num(data.get("budget_gb")),
                        "n_impl": data.get("n_impl"), "verify_slots": data.get("verify_slots"),
                        "halted": data.get("halted")})
        if not running:
            continue
        for task in cast(list[dict[str, Any]], data.get("tasks") or []):
            started = num(task.get("started"), now)
            tasks.append({**{k: task.get(k) for k in ("address", "family", "stage", "attempt", "attempts", "model",
                                                       "client", "route_known", "slot", "worktree", "task_dir")},
                          "worker": label, "age": round(now - started, 1),
                          "stage_age": round(now - num(task.get("stage_started"), started), 1),
                          "long": now - started > LONG_TASK})
    return {"workers": workers, "tasks": tasks,
            "active": sum(1 for t in tasks if t.get("slot") and t.get("stage") != "queued")}


def task_memory(tasks: list[dict[str, Any]], live: bool, proc: Path = Path("/proc"),
                runner: Runner = run_command, env: dict[str, str] | None = None) -> dict[str, Any]:
    """Per slot its processes' RSS and its containers' memory; the containers no slot claims, in total. A task is
    keyed by its worker and slot (an address can be queued again while it runs); one without a worktree holds none."""
    if not live:
        return {"containers": [], "unmapped_gb": None, "docker_note": "not measured (--no-live)"}
    held = {f"{t.get('worker')}/{t.get('slot')}": t for t in tasks if t.get("worktree")}
    paths = {key: [str(t["worktree"]), str(t.get("task_dir") or "")] for key, t in held.items()}
    rss = process_rss(paths, proc)
    found, note = containers(runner, env)
    unmapped = 0.0
    for task in tasks:
        task["rss_gb"] = task["containers_gb"] = None
    for key, task in held.items():
        task["rss_gb"], task["containers_gb"] = rss.get(key), 0.0
    for container in found:
        mounts = [m.strip() for m in str(container["mounts"]).split(",") if m.strip()]
        owner = next((t for key, t in held.items()  # a mount inside a slot's path, or a parent of it
                      if any(under(m, root) or under(root, m) for m in mounts for root in paths[key])), None)
        container["slot"] = owner.get("slot") if owner else None
        if owner:
            owner["containers_gb"] = round(owner["containers_gb"] + container["gb"], 3)
        else:
            unmapped += container["gb"]
    return {"containers": [{k: c[k] for k in ("name", "gb", "slot")} for c in found],
            "unmapped_gb": round(unmapped, 3), "docker_note": note}


def overall(repo: Path) -> dict[str, Any] | None:
    """Functions native (typed) out of the hand translations, from the progress summary the CI keeps."""
    data = read_json(repo / PROGRESS)
    native = cast(dict[str, Any], data).get("native_64bit") if isinstance(data, dict) else None
    if not isinstance(native, dict):
        return None
    values = cast(dict[str, Any], native)
    typed, total = values.get("typed"), values.get("translated_by_hand")
    if not isinstance(typed, int) or not isinstance(total, int) or total <= 0:
        return None
    return {"typed": typed, "total": total, "source": PROGRESS.as_posix()}


FamilyCounts = tuple[dict[str, dict[str, int]], set[str]]


def families(repo: Path, progress: Callable[[Path], FamilyCounts] = port_tasks.family_progress
             ) -> tuple[list[dict[str, Any]], set[str]] | None:
    """Per family the typed and remaining functions of the checkout, most remaining first, and the checkout's typed
    addresses; None when it cannot be counted."""
    try:
        counts, typed = progress(repo)
    except (OSError, ValueError, KeyError):
        return None
    rows = [{"family": family, "typed": c["typed"], "remaining": c["remaining"]} for family, c in counts.items()]
    return sorted(rows, key=lambda r: (-r["remaining"], r["family"])), set(typed)


PLACEHOLDER = re.compile(r"(?:fn|sub|fun|func|unk)_?[0-9a-f]{6,8}", re.IGNORECASE)  # a name that is only the address


def function_names(repo: Path, scan: Callable[[Path], Any] = port_tasks.scan,
                   rows: Callable[[Path], dict[str, tuple[int, str]]] = port_tasks.map_rows) -> dict[str, str]:
    """Address -> the best name the checkout has for the function: the original's name from the engine map
    (`Interface::IsInMenuMode`), else the translation's Rust function name; an address without either has none."""
    names: dict[str, str] = {}
    try:
        _, translations = scan(repo)
    except (OSError, ValueError):
        translations = {}
    for functions in cast(dict[str, list[Record]], translations).values():
        for function in functions:
            if not PLACEHOLDER.fullmatch(str(function["function"])):
                names.setdefault(str(function["address"]), str(function["function"]))
    try:
        mapped = rows(repo)
    except (OSError, ValueError):
        mapped = {}
    for address, (_, name) in mapped.items():
        if name.strip() and not PLACEHOLDER.fullmatch(name.strip()):
            names[address] = name.strip()
    return names


def named(data: dict[str, Any], names: dict[str, str]) -> dict[str, Any]:
    """The page's data with a name beside every function address it shows (tasks in flight, blocks, replay events);
    only the names in use go into the page."""
    for task in cast(list[dict[str, Any]], data["slots"]["tasks"]):
        task["name"] = names.get(str(task.get("address")))
    for row in cast(list[dict[str, Any]], data["blocks"]["rows"]):
        for cell in cast(list[dict[str, Any]], row["cells"]):
            cell["nm"] = names.get(str(cell["a"]))
    for event in cast(list[dict[str, Any]], data["replay"]["events"]):
        event["name"] = names.get(str(event.get("address")))
    return data


def with_accepted(rows: list[dict[str, Any]] | None, records: list[Record],
                  typed: Iterable[str] = ()) -> list[dict[str, Any]] | None:
    """The family rows with the functions the logs accepted for each that are not merged yet: each accepted address
    once, and none the checkout has typed (a merged port is in the typed count and out of the remaining one)."""
    if rows is None:
        return None
    merged = set(typed)
    landed: dict[str, set[str]] = {str(r["family"]): set() for r in rows}
    for record in records:
        address = str(record.get("address"))
        if accepted(record) and record.get("family") in landed and address not in merged:
            landed[str(record.get("family"))].add(address)
    return [{**r, "accepted": len(landed[str(r["family"])])} for r in rows]


def bench_rows(paths: Iterable[Path]) -> list[dict[str, Any]]:
    keys = ("label", "attempted", "correct", "correct_rate", "correct_low", "correct_high", "attempted_per_hour",
            "functions_per_hour", "n_impl", "prompt", "cost_per_function", "span_seconds", "rate_basis")
    return [{**{k: row.get(k) for k in keys}, "log": path.parent.name} for path in paths for row in read_jsonl(path)]


def dedupe(records: list[Record]) -> list[Record]:
    """One record per task run (address and start), the first seen."""
    seen: set[tuple[Any, Any]] = set()
    out: list[Record] = []
    for record in records:
        key = (record.get("address"), record.get("started"))
        if key not in seen:
            seen.add(key)
            out.append(record)
    return out


def health_paths(works: list[Path], given: list[Path]) -> list[Path]:
    if given:
        return given
    beside = [w.parent / "health.json" for w in works if (w.parent / "health.json").is_file()]
    if beside:
        return beside
    default = Path(os.environ.get("NV_MODEL_HEALTH") or Path.home() / ".cache" / "nv-workers" / "model-health.json")
    return [default] if default.is_file() else []


def source_row(label: str, role: str, own: list[Record], ledger: int, status: bool) -> dict[str, Any]:
    """One run on the Runs page: its role, tasks, accepted of attempted, and accepted per hour over its own span."""
    tried = [r for r in own if attempted(r)]
    got = sum(1 for r in tried if accepted(r))
    first = min((num(r.get("started")) for r in tried), default=None)
    last = max((finished(r) for r in tried), default=None)
    hours = (last - first) / 3600 if first is not None and last is not None and last > first else 0.0
    return {"label": label, "role": role, "records": len(own), "ledger": ledger, "status": status,
            "attempted": len(tried), "accepted": got, "first": first, "last": last,
            "accepted_per_hour": round(got / hours, 2) if hours else None}


def collect(works: list[Path], benches: list[Path], healths: list[Path], repo: Path, now: float, live: bool,
            target: int = TARGET_PER_DAY, family_cache: dict[str, Any] | None = None,
            proc: Path = Path("/proc"), runner: Runner = run_command,
            roles: dict[Path, str] | None = None) -> dict[str, Any]:
    """Everything the page shows, as one JSON-ready object. `roles` gives each work directory's role (production by
    default): the headline, progress and runs-by-hour count production runs only; models and cost count every run;
    every run, benchmarks and trials included, is listed on the Runs page."""
    prices = cost_ledger.load_prices()
    records: list[Record] = []
    every: list[Record] = []
    runs: list[Record] = []
    statuses: list[tuple[str, Any]] = []
    sources: list[dict[str, Any]] = []
    for work in works:
        role = (roles or {}).get(work, "production")
        own = read_jsonl(work / "worker-log.jsonl")
        ledger = read_jsonl(work / "cost-ledger.jsonl")
        status = read_json(work / "status.json")
        every += own
        if role == "production":
            records += own
        runs += cost_runs(own, ledger, prices)
        statuses.append((label_of(work), status))
        sources.append(source_row(label_of(work), role, own, len(ledger), isinstance(status, dict)))
    records, every = dedupe(records), dedupe(every)
    flight = slots(statuses, now, live)
    memory = task_memory(flight["tasks"], live, proc, runner)
    for task in flight["tasks"]:
        task.pop("worktree", None)
        task.pop("task_dir", None)
    meminfo = None
    if live:
        try:
            meminfo = parse_meminfo((proc / "meminfo").read_text(encoding="utf-8"))
        except OSError:
            meminfo = None
    cached = family_cache if family_cache is not None else {}
    counts: dict[str, Any] = cached
    if "rows" not in cached or now - cached.get("at", 0) > 300:  # counting the checkout takes a second or two
        counted = families(repo)
        counts = {"rows": counted[0] if counted else None, "typed": counted[1] if counted else set(),
                  "names": function_names(repo), "at": now}
        if counted is not None:  # an unreadable checkout is counted again on the next build, not kept for 300 s
            cached.update(counts)
    return named(assemble(records, runs, flight, {**(meminfo or {}), **memory}, counts["rows"], overall(repo),
                          [row for path in health_paths(works, healths) for row in health_rows(path, now)],
                          bench_rows(benches), sources, prices, now, live, target,
                          typed=counts.get("typed") or set(), every=every), counts.get("names") or {})


def assemble(records: list[Record], runs: list[Record], flight: dict[str, Any], ram: dict[str, Any],
             family_rows: list[dict[str, Any]] | None, native: dict[str, Any] | None, health: list[dict[str, Any]],
             bench: list[dict[str, Any]], sources: list[dict[str, Any]], prices: cost_ledger.Prices, now: float,
             live: bool, target: int = TARGET_PER_DAY, sample: bool = False,
             typed: Iterable[str] = (), every: list[Record] | None = None) -> dict[str, Any]:
    """The page's data from its inputs, whichever way they were read (the files, or `demo_inputs`). `typed` is the
    checkout's typed addresses: an accepted port among them is merged, not waiting on its branch. `records` are the
    production runs' tasks; `every` all runs' (benchmarks and trials too), for the routes and the cost."""
    every = records if every is None else every
    midnight = time.mktime(time.localtime(now)[:3] + (0, 0, 0, 0, 0, -1))
    starts = hour_starts(replay_end(records, now))
    running = [w for w in flight["workers"] if w["running"]]
    return {
        "schema": 1, "generated": round(now, 1), "live": live, "sample": sample, "target_per_day": target,
        "target_per_hour": round(target / 24, 1), "long_task": LONG_TASK, "sources": sources,
        "tiles": tiles(records, now, midnight), "overall": native, "families": with_accepted(family_rows, records, typed),
        "slots": flight,
        "ram": {**ram, "loop_gb": round(sum(w["loop_gb"] for w in running), 2),
                "budget_gb": max((w["budget_gb"] for w in running), default=40.0)},
        "models": merge_models(model_stats(every), resolution(every, prices)),
        "blocks": blocks(records, flight["tasks"]), "cumulative": cumulative(records, now),
        "health": health, "hours": starts, "replay": replay(records, starts, typed),
        "failures": failures_by_hour(records, starts), "race": race(records, starts), "cost": costs(runs, every),
        "bench": bench, "outcomes": list(OUTCOMES)}


# The sample data of `--demo`: a made-up factory, seeded, so the page can be shown and reviewed with every panel full.
# It goes through the same aggregation as real files (`assemble`) and the page marks it as sample data throughout.
DEMO_FAMILIES = {"interface": (719, 275), "forms": (561, 322), "cell_refs": (666, 566), "extra_nodes": (322, 186),
                 "pathing": (148, 1220), "lights": (85, 50), "shader": (284, 959), "dispatch": (109, 1928),
                 "crt": (61, 431), "culling": (28, 334), "draw": (43, 308), "ai_process": (72, 15),
                 "facegen": (14, 252), "save": (6, 123)}
DEMO_ROUTES = (  # client, model, cost class, chance an answered try is accepted, seconds, tokens in, share of runs
    ("pi-free", "free/deepseek-v4.1-flash", "free", 0.38, 240, 520_000, 0.40),  # the factory's own routes, no
    ("pi-vibe", "deepseek-v4.1-flash", "subsidised", 0.34, 260, 560_000, 0.22),  # OpenCode Go (that is the
    ("pi-vibe", "glm-5.3-flash", "subsidised", 0.26, 300, 900_000, 0.20),        # opencode harness's)
    ("claude", "claude-haiku-5-5", "subsidised", 0.30, 150, 1_600_000, 0.18))
DEMO_CLASSES = {"interface": "Interface", "forms": "TESForm", "cell_refs": "TESObjectREFR", "extra_nodes": "ExtraDataList",
                "pathing": "PathingRequest", "lights": "NiPointLight", "shader": "BSShaderProperty",
                "dispatch": "TESMain", "crt": "CRT", "culling": "BSCullingProcess", "draw": "BSRenderer",
                "ai_process": "MiddleHighProcess", "facegen": "BSFaceGenModel", "save": "BGSSaveGameManager"}
DEMO_VERBS = ("Get", "Set", "Is", "Update", "Find", "Clear", "Has", "Reset", "Apply", "Load")
DEMO_NOUNS = ("InMenuMode", "Count", "Flags", "Owner", "Bounds", "Target", "State", "Visible", "Parent", "Radius",
              "Weight", "Handle", "Path", "Color", "Level")
DEMO_STAGES = ("model", "model", "model", "waiting-model", "verify", "verify", "waiting-verify", "model", "setup",
               "model", "full-suite", "queued")
DEMO_WRONG = ("clippy crates/engine-typed/src/{f}/mod.rs:{n}: error[E0308]: mismatched types -> fix: return the field's type",
         "diff crates/engine/tests/typed_{f}.rs:{n}: case {f}_state differs at +0x14 -> fix: read the flag before the "
         "count", "static gate: scope-deletion crates/engine/tests/typed_{f}.rs:{n}: a test was removed")
DEMO_CALLEE = "lab crates/engine/tests/typed_{f}.rs:{n}: open function {a}: not translated yet -> fix: port that function"


def demo_inputs(now: float, seed: int = 7) -> dict[str, Any]:
    """`assemble`'s inputs for a made-up factory: three days with a rising rate, six routes, twelve tasks in flight."""
    rng = random.Random(seed)
    names = list(DEMO_FAMILIES)
    weights = [route[6] for route in DEMO_ROUTES]
    records: list[Record] = []
    start = now - 60 * 3600
    addresses = [f"{0x00500000 + rng.randrange(0x400000) & ~0xF:08x}" for _ in range(150)]
    tried: list[tuple[str, str]] = [(a, names[i % len(names)]) for i, a in enumerate(addresses)]
    at = start
    while at < now - 1800:
        rate = 1.0 + 5.0 * (at - start) / (now - start)  # tasks an hour, rising over the three days
        at += rng.expovariate(rate) * 3600
        address, family = tried[len(records) % len(tried)]  # every function once, then some again
        records.append(demo_task(rng, address, family, min(at, now - 1800), weights))
    statuses = [demo_status(rng, f"worker-{i + 1}", now, tried[i * 4:i * 4 + 4], weights) for i in range(3)]
    flight = slots(statuses, now, True, is_alive=lambda pid: True)
    for task in flight["tasks"]:
        task.pop("worktree", None)
        task.pop("task_dir", None)
        if task.get("stage") == "queued":
            task["rss_gb"] = task["containers_gb"] = None
            continue
        busy = task.get("stage") in ("verify", "full-suite")
        task["rss_gb"] = round(rng.uniform(0.3, 0.9) + (1.4 if busy else 0.0), 2)
        task["containers_gb"] = round(rng.uniform(5.5, 8.0) if busy else rng.uniform(1.4, 1.9), 2)
    containers_ = [{"name": f"nv-rs-verifier-{t['slot']}", "gb": t["containers_gb"], "slot": t["slot"]}
                   for t in flight["tasks"] if t.get("stage") in ("verify", "full-suite")]
    ram = {"total_gb": 62.7, "available_gb": 21.4, "used_gb": 41.3, "containers": containers_, "unmapped_gb": 0.4,
           "docker_note": ""}
    prices: cost_ledger.Prices = {**cost_ledger.load_prices(), "version": "sample"}
    runs = cost_runs(records, [], prices)
    runs += [cost_ledger.entry("review", f"nv-rs#{1300 + i}", {"client": "pi-vibe", "model": "glm-5.3-flash",
                                                               "cost_class": "subsidised", "class": "ok",
                                                               "seconds": 240, "cost_usd": 0.0,
                                                               "tokens": {"input": 380_000, "cached": 90_000,
                                                                          "output": 6_000}}, prices,
                                 at=now - i * 5400) for i in range(8)]
    health = [{"route": "pi-vibe:glm-5.3-flash", "client": "pi-vibe", "class": "model-unavailable",
               "reason": "429: No deployments available for selected model, try again in 3600 seconds", "strikes": 4,
               "until": now + 2400, "parked": True, "source": "sample"},
              {"route": "free/deepseek-v4.1-flash", "client": "pi-free", "class": "model-unavailable",
               "reason": "402: Free plan limit: 100 requests per UTC day, all used", "strikes": 2,
               "until": now + 900, "parked": True, "source": "sample"},
              {"route": "pi-vibe:deepseek-v4.1-flash", "client": "pi-vibe", "class": "model-timeout",
               "reason": "the client outlived its time limit and was stopped", "strikes": 1, "until": now - 3000,
               "parked": False, "source": "sample"},
              {"route": "claude:claude-haiku-5-5", "client": "claude", "class": "model-no-change",
               "reason": "the run answered ok and staged nothing", "strikes": 1, "until": now - 7200,
               "parked": False, "source": "sample"}]
    bench = [{"label": label, "attempted": 25, "correct": correct, "correct_rate": correct / 25,
              "correct_low": max(0.0, correct / 25 - 0.17), "correct_high": min(1.0, correct / 25 + 0.19),
              "attempted_per_hour": aph, "functions_per_hour": fph, "n_impl": n, "prompt": prompt,
              "cost_per_function": None, "span_seconds": 5400.0, "rate_basis": "wall span", "log": "sample"}
             for label, correct, aph, fph, n, prompt in (
                 ("free/deepseek-v4.1-flash, free route first, 10 at once", 9, 11.2, 4.0, 10, "6b3ead3fe3193df0"),
                 ("glm-5.3-flash, 8 at once", 7, 8.4, 2.4, 8, "6b3ead3fe3193df0"),
                 ("claude-haiku-5-5 on the allowance, 8 at once", 8, 9.1, 2.9, 8, "47fda805ce1b7ed5"))]
    family_rows = [{"family": f, "typed": t, "remaining": r} for f, (t, r) in DEMO_FAMILIES.items()]
    other = random.Random(seed + 1)  # a trial and a benchmark run beside the production one, for the Runs page
    trial = [demo_task(other, a, f, now - 30 * 3600 + i * 600, weights) for i, (a, f) in enumerate(tried[:12])]
    bench_tasks = [demo_task(other, a, f, now - 20 * 3600 + i * 300, weights) for i, (a, f) in enumerate(tried[:25])]
    names = {a: f"{DEMO_CLASSES[f]}::{rng.choice(DEMO_VERBS)}{rng.choice(DEMO_NOUNS)}" for a, f in tried
             if rng.random() < 0.9}  # a few keep only their address, as functions the map does not name
    return {"names": names, "records": records, "runs": runs, "flight": flight, "ram": ram, "family_rows": family_rows,
            "native": {"typed": 3586, "total": 47733, "source": "sample"}, "health": health, "bench": bench,
            "sources": [source_row("sample data", "production", records, len(runs), True),
                        source_row("sample trial", "trial", trial, 0, False),
                        source_row("sample benchmark", "benchmark", bench_tasks, 0, False)],
            "prices": prices}


def demo_try(rng: random.Random, route: tuple[Any, ...], at: float, cls: str) -> Record:
    client, model, cost_class, _, seconds, tokens, _ = route
    used = rng.uniform(0.7, 1.3) * seconds
    reported = 0.0 if client != "pi-vibe" else round(rng.uniform(0.002, 0.02), 4)
    return {"model": model, "client": client, "cost_class": cost_class, "class": cls, "started": round(at, 1),
            "seconds": round(used if cls != "model-unavailable" else rng.uniform(5, 40), 1), "reason": "",
            "cost_usd": reported, "tokens": {"input": int(tokens * rng.uniform(0.6, 1.4)),
                                             "cached": int(tokens * rng.uniform(0.1, 0.3)),
                                             "output": int(tokens * rng.uniform(0.01, 0.04))}
            if cls != "model-unavailable" else {"input": 0, "cached": 0, "output": 0}}


def demo_task(rng: random.Random, address: str, family: str, started: float, weights: list[float]) -> Record:
    """One made-up task: up to three attempts on weighted routes, with the classes and stage times a real one has."""
    attempts: list[Record] = []
    clock = started + rng.uniform(0, 60)
    outcome = "rejected"
    if rng.random() < 0.04:  # no model could take it
        route = rng.choices(DEMO_ROUTES, weights)[0]
        attempts.append({"n": 1, "class": "model-unavailable", "model": None, "model_seconds": 30.0,
                         "tries": [demo_try(rng, route, clock, "model-unavailable")]})
        return {"address": address, "family": family, "outcome": "deferred", "started": started, "wall": 60.0,
                "queue_wait": 0.0, "attempts": attempts}
    for n in (1, 2, 3):
        route = rng.choices(DEMO_ROUTES, weights)[0]
        tries = [demo_try(rng, rng.choices(DEMO_ROUTES, weights)[0], clock, "model-unavailable")] \
            if rng.random() < 0.15 else []
        roll = rng.random()
        if roll < route[3]:
            cls, feedback = "ok", []
        elif roll < route[3] + 0.08:
            cls, feedback = "model-timeout", []
        elif roll < route[3] + 0.10:
            cls, feedback = "infra", []
        else:
            line = (DEMO_CALLEE if rng.random() < 0.3 else rng.choice(DEMO_WRONG)).format(
                f=family, n=rng.randrange(40, 9000), a=f"{rng.randrange(0x400000, 0xA00000):08x}")
            cls, feedback = "model-wrong", [line]
        tries.append(demo_try(rng, route, clock, "model-timeout" if cls == "model-timeout" else "ok"))
        model_seconds = sum(t["seconds"] for t in tries)
        verify = 0.0 if cls == "model-timeout" else rng.uniform(90, 220)
        wait = rng.uniform(0, 120)
        clock += model_seconds + verify + wait
        attempt: Record = {"n": n, "class": cls, "model": route[1], "client": route[0], "tries": tries,
                           "model_seconds": round(model_seconds, 1), "verify_seconds": round(verify, 1),
                           "model_wait": 0.0, "verify_wait": round(wait, 1), "feedback": feedback,
                           "started": round(clock - model_seconds - verify - wait, 1), "ended": round(clock, 1)}
        if cls == "infra":
            attempt["detail"] = "verify state retry: the lab build daemon did not start"
        attempts.append(attempt)
        if cls == "ok":
            outcome = "accepted"
            break
        if cls == "infra":
            break
    return {"address": address, "family": family, "outcome": outcome, "started": started,
            "wall": round(clock - started + (rng.uniform(200, 400) if outcome == "accepted" else 30), 1),
            "queue_wait": 0.0, "attempts": attempts}


def demo_status(rng: random.Random, label: str, now: float, tasks: list[tuple[str, str]],
                weights: list[float]) -> tuple[str, dict[str, Any]]:
    """A made-up worker's live status with four tasks in flight at different stages."""
    flight: list[dict[str, Any]] = []
    for address, family in tasks:
        stage = DEMO_STAGES[len(flight) + 4 * int(label[-1]) - 4]
        route = rng.choices(DEMO_ROUTES, weights)[0]
        age = rng.uniform(120, 1500) if stage != "full-suite" else rng.uniform(900, 1400)
        index = int(label[-1]) * 4 + len(flight)
        flight.append({"address": address, "family": family, "stage": stage, "started": now - age,
                       "stage_started": now - rng.uniform(20, min(age, 400)), "attempt": rng.choice((1, 1, 2, 3)),
                       "attempts": 3, "model": route[1], "client": route[0],
                       "route_known": stage not in ("model", "waiting-model") or rng.random() < 0.5,
                       "slot": None if stage == "queued" else f"factory-slot-{index}",
                       "worktree": None if stage == "queued" else f"/sample/factory-slot-{index}",
                       "task_dir": None if stage == "queued" else f"/sample/task-{index}"})
    models = sum(1 for t in flight if t["stage"] == "model")
    verifies = sum(1 for t in flight if t["stage"] in ("verify", "full-suite"))
    return label, {"pid": 1000 + int(label[-1]), "updated": now - rng.uniform(1, 20), "modelling": models,
                   "verifying": verifies, "loop_gb": round(models * 1.8 + verifies * 8.5, 2), "budget_gb": 40.0,
                   "n_impl": 4, "verify_slots": 2, "halted": None, "tasks": flight}


def demo(now: float, seed: int = 7) -> dict[str, Any]:
    """The page's data for the sample factory."""
    data = demo_inputs(now, seed)
    return named(assemble(data["records"], data["runs"], data["flight"], data["ram"], data["family_rows"],
                          data["native"], data["health"], data["bench"], data["sources"], data["prices"], now,
                          live=True, sample=True), data["names"])


def render(data: dict[str, Any], refresh: int | None = None, template: Path = TEMPLATE) -> str:
    """The page: the template with the data inside it as JSON (no `<` that could end the script element)."""
    text = template.read_text(encoding="utf-8")
    payload = json.dumps(data, sort_keys=True, separators=(",", ":")).replace("<", "\\u003c")
    meta = f'<meta http-equiv="refresh" content="{refresh}">' if refresh else ""
    return text.replace("/*__DATA__*/null", payload, 1).replace("<!--__REFRESH__-->", meta, 1)


def inputs(args: argparse.Namespace) -> tuple[list[tuple[Path, str]], list[Path]]:
    """(work directories with their roles, benchmark logs) the page reads: the given `--work` (as production) and
    `--bench-log`, else the run registry's (read on every build, so a run that starts later shows up; never pruned, so
    the page keeps the whole history) and any `--bench-log` given beside it."""
    given = [Path(b) for b in args.bench_log]
    if args.work:
        return [(Path(w), "production") for w in args.work], given
    works, benches = factory_registry.registered(Path(args.registry) if args.registry else None)
    return works, benches + [b for b in given if b not in benches]


def build(args: argparse.Namespace, now: float | None = None, family_cache: dict[str, Any] | None = None,
          refresh: int | None = None) -> str:
    if args.demo:
        return render(demo(time.time() if now is None else now), refresh)
    works, benches = inputs(args)
    data = collect([w for w, _ in works], benches, [Path(h) for h in args.health], Path(args.repo),
                   time.time() if now is None else now, not args.no_live, args.target_per_day, family_cache,
                   roles=dict(works))
    return render(data, refresh)


def write_page(path: Path, page: str) -> None:
    """Replace the page atomically, so a server publishing the file never serves half of it."""
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_name(f".{path.name}.{os.getpid()}.tmp")
    try:
        temp.write_text(page, encoding="utf-8")
        os.replace(temp, path)
    finally:
        temp.unlink(missing_ok=True)


def error_page(exc: BaseException) -> str:
    """The short page `serve` answers with when the page cannot be built; it tries again on the next reload."""
    reason = html.escape(f"{type(exc).__name__}: {exc}"[:300])
    return ('<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Porting factory: error</title>'
            f'<meta http-equiv="refresh" content="{REFRESH}"></head><body style="background:#0F1216;color:#E6EAF0;'
            'font-family:system-ui,sans-serif;padding:24px"><h1>The progress page could not be built</h1>'
            f'<p>{reason}</p><p>It is built again on the next reload, in {REFRESH} s.</p></body></html>')


def make_server(args: argparse.Namespace) -> http.server.ThreadingHTTPServer:
    """The live page's server: the page rebuilt on every request (the registry read again), reloading itself."""
    cache: dict[str, Any] = {}

    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self) -> None:  # noqa: N802 - the http.server name
            if self.path not in ("/", "/index.html"):
                self.send_error(404)
                return
            try:
                body, code = build(args, family_cache=cache, refresh=REFRESH).encode("utf-8"), 200
            except Exception as exc:  # noqa: BLE001 - any failure is a 500 page, never a broken response
                print(f"factory_dashboard: the page could not be built: {exc!r}", file=sys.stderr)
                body, code = error_page(exc).encode("utf-8"), 500
            self.send_response(code)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, format: str, *args: Any) -> None:  # noqa: A002 - the http.server signature
            return

    return http.server.ThreadingHTTPServer((args.bind, args.port), Handler)


def serve(args: argparse.Namespace) -> None:  # pragma: no cover - blocks; make_server is what the tests run
    server = make_server(args)
    print(f"factory_dashboard: serving on http://{args.bind}:{server.server_address[1]}/", file=sys.stderr)
    server.serve_forever()


def parser() -> argparse.ArgumentParser:
    top = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    sub = top.add_subparsers(dest="command", required=True)
    common = argparse.ArgumentParser(add_help=False)
    common.add_argument("--registry", help="the run registry (default: the factory state directory's runs.jsonl)")
    common.add_argument("--bench-log", action="append", default=[], help="a benchmark log (repeatable)")
    common.add_argument("--health", action="append", default=[], help="a pool health table (repeatable)")
    common.add_argument("--repo", default=str(REPO), help="the checkout whose progress counts are shown")
    common.add_argument("--target-per-day", type=int, default=TARGET_PER_DAY)
    common.add_argument("--no-live", action="store_true", help="skip /proc, docker and the workers' pids")
    shared = argparse.ArgumentParser(add_help=False, parents=[common])
    shared.add_argument("--work", action="append", default=[],
                        help="a worker's work directory (repeatable; default: the run registry's)")
    shared.add_argument("--demo", action="store_true", help="sample data instead of files, marked as sample")
    make = sub.add_parser("build", parents=[shared], help="write the page once")
    make.add_argument("--out", required=True)
    make.add_argument("--now", type=float, help="the time the page is built for (seconds since the epoch)")
    snap = sub.add_parser("snapshot", parents=[common], help="write the page of the registered runs, atomically")
    snap.add_argument("--out", required=True)
    snap.add_argument("--now", type=float, help="the time the page is built for (seconds since the epoch)")
    snap.set_defaults(work=[], demo=False)
    show = sub.add_parser("serve", parents=[shared], help="serve the live page, rebuilt on every request")
    show.add_argument("--port", type=int, default=8765)
    show.add_argument("--bind", default="127.0.0.1")
    return top


def main(argv: list[str] | None = None, out: Any = sys.stdout) -> int:
    args = parser().parse_args(argv)
    if args.command == "serve":  # pragma: no cover - blocking
        serve(args)
        return 0
    try:
        page = build(args, now=args.now)
        write_page(Path(args.out), page)
    except (OSError, ValueError) as exc:
        print(f"factory_dashboard: {exc}", file=sys.stderr)
        return 2
    works = [] if args.demo else inputs(args)[0]
    print(json.dumps({"out": args.out, "bytes": len(page.encode("utf-8")),
                      "work": [{"path": str(w), "role": r} for w, r in works]}),
          file=out)
    return 0


if __name__ == "__main__":  # pragma: no cover - exercised by the subprocess test
    sys.exit(main())
