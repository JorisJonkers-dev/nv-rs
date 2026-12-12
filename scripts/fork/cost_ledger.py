#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""The factory's cost ledger: one JSON line per model run, what it reported and what it would cost at list price.

    python3 -I scripts/fork/cost_ledger.py add --ledger LEDGER.jsonl --purpose review --subject nv-rs#1234
        --result RESULT.json [--client C] [--model M] [--cost-class CLASS] [--class CLASS] [--seconds N]
    python3 -I scripts/fork/cost_ledger.py estimate MODEL --input N --output N [--cached N]
    python3 -I scripts/fork/cost_ledger.py summary --ledger LEDGER.jsonl

The worker (`factory_worker.py`) appends a line for every try of the model pool to WORK/cost-ledger.jsonl; a review
script appends its own with `add`, from the gateway's result of the review run. The ledger is append-only: a line is
never changed, and a later price goes into a new version of the price table, not into old lines. A line holds:

- `at` (seconds since the epoch), `purpose` (`implement` or `review`), `subject` (a function address or a pull
  request, e.g. `nv-rs#1234`), `attempt` (implement only);
- the route: `client`, `model`, `cost_class` (`free`, `subsidised` or `paid`; null when the run did not say), the
  run's `class` and `seconds`;
- what the run reported: `cost_usd` and `tokens` {input, cached, output}, each null when the run did not say;
- `estimated_usd`: the tokens at the list prices of `model-prices.json` (`price_version` names the table), null when
  the tokens are unknown or the model has no price. Unknown is never written as 0: a subsidised route that reports
  `cost_usd` 0 keeps that 0, and its estimate says what the same tokens cost at list price;
- `allowance`: true when the client draws on a subscription allowance (`allowance_clients` in the table).

The gateway's `input` count includes the cached prompt tokens, so the estimate is
(input - cached) * input price + cached * cached price + output * output price, per million tokens. A run that reports
input and output but no cached count is priced as if nothing was cached.
"""
import argparse
import fcntl
import json
import math
import statistics
import sys
import time
from pathlib import Path
from typing import Any, cast

PRICES = Path(__file__).resolve().parent / "model-prices.json"
PURPOSES = ("implement", "review")
COST_CLASSES = ("free", "subsidised", "paid")
Prices = dict[str, Any]
Tokens = dict[str, int]


def load_prices(path: Path = PRICES) -> Prices:
    data: Any = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict) or not isinstance(cast(dict[str, Any], data).get("models"), dict):
        raise ValueError(f"{path.name}: not a price table (a `models` object)")
    return cast(Prices, data)


def normal(model: str) -> str:
    """A model id as the table keys it: no route prefix (`free/`, `opencode/`), no `-free` suffix, dots as dashes."""
    name = model.strip().lower().rsplit("/", 1)[-1]
    if name.endswith("-free"):
        name = name[:-len("-free")]
    return name.replace(".", "-").replace("_", "-")


def price_for(model: str | None, prices: Prices) -> tuple[str, dict[str, Any]] | None:
    """(table key, prices) of `model`, by its own key or an alias; None when the table has no price for it."""
    if not model:
        return None
    name = normal(model)
    models = cast(dict[str, dict[str, Any]], prices["models"])
    if name in models:
        return name, models[name]
    for key, entry in models.items():
        if name in {normal(str(a)) for a in cast(list[Any], entry.get("aliases") or [])}:
            return key, entry
    return None


def count(value: Any) -> int | None:
    """A token count, or None when the value is not a finite, non-negative number (an infinite or NaN count is
    unknown, never an error; a huge integer is kept as it is)."""
    if isinstance(value, bool) or not isinstance(value, (int, float)) or value < 0:
        return None
    if isinstance(value, float) and not math.isfinite(value):  # isfinite of a huge int would overflow
        return None
    return int(value)  # a finite float or any int converts


def tokens_of(value: Any) -> Tokens | None:
    """A run's {input, cached, output} counts, or None when it reported no input or no output count, or any count it
    reported is not a number of tokens (a bad `cached` is never read as 0)."""
    if not isinstance(value, dict):
        return None
    raw = cast(dict[str, Any], value)
    found = {k: count(raw.get(k)) for k in ("input", "cached", "output")}
    if found["input"] is None or found["output"] is None:
        return None
    if raw.get("cached") is not None and found["cached"] is None:
        return None
    return {k: v for k, v in found.items() if v is not None}


def money(value: Any) -> float | None:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    return float(value)


def estimate(model: str | None, tokens: Any, prices: Prices) -> float | None:
    """USD at list price of a run's tokens; None when the tokens are unknown or the model has no price."""
    used = tokens_of(tokens)
    found = price_for(model, prices)
    if used is None or found is None:
        return None
    rate = found[1]
    cached = min(used.get("cached", 0), used["input"])
    cost = ((used["input"] - cached) * float(rate["input"]) + cached * float(rate.get("cached", rate["input"]))
            + used["output"] * float(rate["output"])) / 1_000_000
    return round(cost, 6)


def allowance(client: str | None, prices: Prices) -> bool:
    return bool(client) and client in cast(list[str], prices.get("allowance_clients") or [])


def entry(purpose: str, subject: str, run: dict[str, Any], prices: Prices, at: float | None = None,
          attempt: int | None = None) -> dict[str, Any]:
    """One ledger line from a run's record (a pool try or a gateway result): its route, class, time and costs."""
    if purpose not in PURPOSES:
        raise ValueError(f"purpose is one of {', '.join(PURPOSES)}, not {purpose!r}")
    model = run.get("model")
    client = run.get("client")
    cost_class = run.get("cost_class") or None  # never guessed: a run that does not say is unknown
    try:
        estimated = estimate(model, run.get("tokens"), prices)
    except OverflowError:  # a count too large to price: the line is kept, its estimate unknown
        estimated = None
    line: dict[str, Any] = {
        "at": round(time.time() if at is None else at, 3), "purpose": purpose, "subject": subject,
        "client": client, "model": model, "cost_class": cost_class, "class": run.get("class"),
        "seconds": money(run.get("seconds")), "cost_usd": money(run.get("cost_usd")),
        "tokens": tokens_of(run.get("tokens")), "estimated_usd": estimated,
        "price_version": prices.get("version"), "allowance": allowance(client, prices)}
    if attempt is not None:
        line["attempt"] = attempt
    return line


def append(path: Path, lines: list[dict[str, Any]]) -> None:
    """Append lines under the ledger's lock, so two workers never interleave a line: the text is written and flushed
    while the lock is held."""
    if not lines:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    text = "".join(json.dumps(line, sort_keys=True) + "\n" for line in lines)
    with open(path, "a", encoding="utf-8") as out:
        fcntl.flock(out, fcntl.LOCK_EX)
        try:
            out.write(text)
            out.flush()
        finally:
            fcntl.flock(out, fcntl.LOCK_UN)


def read(path: Path) -> list[dict[str, Any]]:
    """The ledger's lines; an unreadable line is skipped, a missing ledger is empty."""
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        return []
    lines: list[dict[str, Any]] = []
    for raw in text.splitlines():
        try:
            value: Any = json.loads(raw)
        except ValueError:
            continue
        if isinstance(value, dict):
            lines.append(cast(dict[str, Any], value))
    return lines


def total(values: list[float | None]) -> float | None:
    """The sum of the known values; None when none is known (unknown is never 0)."""
    known = [v for v in values if v is not None]
    return round(sum(known), 6) if known else None


def summary(lines: list[dict[str, Any]]) -> dict[str, Any]:
    """Per route (client:model): runs, reported and estimated USD, runs with unknown tokens, median seconds."""
    routes: dict[str, list[dict[str, Any]]] = {}
    for line in lines:
        routes.setdefault(f"{line.get('client') or '?'}:{line.get('model') or '?'}", []).append(line)
    out: dict[str, Any] = {}
    for route, runs in sorted(routes.items()):
        seconds = [float(r["seconds"]) for r in runs if isinstance(r.get("seconds"), (int, float))]
        out[route] = {"runs": len(runs), "cost_usd": total([money(r.get("cost_usd")) for r in runs]),
                      "estimated_usd": total([money(r.get("estimated_usd")) for r in runs]),
                      "unknown_tokens": sum(1 for r in runs if r.get("tokens") is None),
                      "median_seconds": statistics.median(seconds) if seconds else None}
    return out


def main(argv: list[str] | None = None, out: Any = sys.stdout, prices_path: Path = PRICES) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    add = sub.add_parser("add", help="append one run (a gateway result) to the ledger")
    add.add_argument("--ledger", required=True)
    add.add_argument("--purpose", choices=PURPOSES, required=True)
    add.add_argument("--subject", required=True, help="a function address or a pull request (nv-rs#1234)")
    add.add_argument("--result", required=True, help="the gateway's JSON result of the run")
    add.add_argument("--client")
    add.add_argument("--model")
    add.add_argument("--cost-class", choices=COST_CLASSES)
    add.add_argument("--class", dest="kind", help="the run's class (default: ok when its status is ok)")
    add.add_argument("--seconds", type=float)
    guess = sub.add_parser("estimate", help="the list-price estimate of a token count")
    guess.add_argument("model")
    guess.add_argument("--input", type=int, required=True)
    guess.add_argument("--output", type=int, required=True)
    guess.add_argument("--cached", type=int, default=0)
    show = sub.add_parser("summary", help="totals per route")
    show.add_argument("--ledger", required=True)
    args = parser.parse_args(argv)
    try:
        prices = load_prices(prices_path)
        if args.command == "estimate":
            value = estimate(args.model, {"input": args.input, "cached": args.cached, "output": args.output}, prices)
            print(json.dumps({"model": args.model, "estimated_usd": value, "price_version": prices.get("version")}),
                  file=out)
            return 0 if value is not None else 1
        if args.command == "summary":
            print(json.dumps(summary(read(Path(args.ledger))), indent=1, sort_keys=True), file=out)
            return 0
        result: Any = json.loads(Path(args.result).read_text(encoding="utf-8"))
        if not isinstance(result, dict):
            raise ValueError("the result is a JSON object")
        run = dict(cast(dict[str, Any], result))
        for key, value in (("client", args.client), ("model", args.model), ("cost_class", args.cost_class),
                           ("class", args.kind), ("seconds", args.seconds)):
            if value is not None:
                run[key] = value
        run.setdefault("class", "ok" if run.get("status") == "ok" else run.get("status"))
        line = entry(args.purpose, args.subject, run, prices)
        append(Path(args.ledger), [line])
        print(json.dumps(line, sort_keys=True), file=out)
    except (OSError, ValueError, OverflowError) as exc:
        print(f"cost_ledger: {exc}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":  # pragma: no cover - exercised by the subprocess test
    sys.exit(main())
