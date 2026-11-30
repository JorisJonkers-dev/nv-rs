#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Run the porting benchmark through the factory worker and record one row of the benchmark log.

    NV_BENCH_HIDDEN=DIR python3 -I scripts/fork/bench_run.py SET --pool POOL.json --label LABEL --log LOG.jsonl
        [--address A]... [--allow-paid MODEL]... [--n-impl 2] [--attempts 3] [--results OUT.json] [worker options]

SET is the frozen set (docs/fork/port-benchmark/set.json). Every chosen function (all of the set's by default) goes
through the worker's own attempt loop (`factory_worker.Worker`), `--n-impl` at a time under its memory floor, with
three differences from an ordinary task:

- the task is not checked by `port_tasks.py check`, which refuses the set's addresses for ordinary work;
- the worktree is made blind by `blind_workspace.build` and committed, and that commit is the attempt base; the hidden
  cases go to DIR/ADDRESS (DIR from NV_BENCH_HIDDEN, by default ~/.cache/nv-bench-hidden), outside every repository,
  and `factory_queue.py verify --hidden DIR/ADDRESS` scores each attempt on them;
- the task head gives only the address, the function, its stub signature, its source and its suite; an accepted
  branch is deleted, since a re-port is a measurement, not a change.

Each function's result (`passed`, `retries`, `seconds`, `cost`, its outcome, attempt classes, the gate each wrong
attempt failed and the pool each attempt ran on) goes to `--results`
(default WORK/bench-results.json), and `port_benchmark.record` appends the row to `--log`. Retries are the attempts a
model made past the first (a round no model could take is not one). The prompt of the row is the bench head template
plus the worker's implementer prompt, so a changed prompt is a different row. The work directory and the log are
added to the factory's run registry (`factory_registry.py`), where the progress page finds them.
"""
import argparse
import json
import os
import sys
import tempfile
from collections.abc import Callable
from pathlib import Path
from typing import Any, cast

FORK = Path(__file__).resolve().parent
sys.path.insert(0, str(FORK))
import blind_workspace
import factory_queue
import factory_registry
import factory_worker as fw
import model_pool
import port_benchmark as pb

HEAD = ("# Task: port function {address}\n\n"
        "The function `{function}` at {address} is a stub in {source}:\n\n"
        "    {signature} {{ todo!(...) }}\n\n"
        "1. Replace the `todo!` with the typed port, keeping the signature and its `// Typed from {address}` "
        "marker, and add a one-line doc comment. Read the original translation first: the `// Translated from "
        "{address}` marker under crates/engine-gamebryo/src.\n"
        "2. Add differential tests for it to {suite}, in the style of its other tests (`Diff::new(entry!({literal}, "
        "...))`). A case maps every static address it writes (`e.map(addr, len)`) and takes its objects from "
        "`e.mem.alloc`: nothing of the exe is mapped in a test engine. The suite's other tests and helpers stay as "
        "they are.\n"
        "3. Change only that function and its tests; never delete existing code or add other files. Do not run "
        "cargo: the verifier compiles and runs the tests, and adds hidden cases of its own.\n\n")

Entry = dict[str, Any]


def hidden_root(env: dict[str, str] | None = None) -> Path:
    """NV_BENCH_HIDDEN, or ~/.cache/nv-bench-hidden."""
    value = (os.environ if env is None else env).get(blind_workspace.ENV)
    return Path(value) if value else Path.home() / ".cache" / "nv-bench-hidden"


class BenchWorker(fw.Worker):
    """The worker on blind workspaces of the frozen set."""

    def __init__(self, config: fw.Config, frozen: dict[str, Any], hidden: Path, **kw: Any) -> None:
        super().__init__(config, **kw)
        self.frozen, self.hidden = frozen, hidden
        self.manifests: dict[str, Entry] = {}

    def check(self, task: fw.Task) -> fw.Task | str:
        """A set function is never sized by the selector, whose refusal of the set is for ordinary tasks."""
        entry = next((e for e in self.frozen["entries"] if e["address"] == task["address"]), None)
        if entry is None:
            return f"{task['address']} is not in the benchmark set"
        return {**task, "family": Path(entry["suites"][0]).stem.removeprefix("typed_")}

    def prepare(self, task: fw.Task, record: fw.Record, worktree: Path, base: str) -> tuple[fw.Task, str]:
        """Make the worktree blind for the task's function and commit it: the attempt base."""
        try:
            manifest = blind_workspace.build(self.frozen, task["address"], worktree, self.hidden)
        except (OSError, ValueError) as exc:
            raise fw.WorkerError(f"blind workspace: {exc}") from exc
        self.manifests[task["address"]] = manifest
        record["family"] = manifest["family"]
        fw.git(worktree, "add", "-A", runner=self.runner)
        fw.git(worktree, "commit", "-q", "-m", f"bench: blind workspace of {task['address']}", runner=self.runner)
        blind = fw.git(worktree, "rev-parse", "HEAD", runner=self.runner).strip()
        return {**task, "family": manifest["family"], "function": manifest["function"]}, blind

    def head(self, task: fw.Task, worktree: Path) -> str:
        manifest = self.manifests[task["address"]]
        address = task["address"]
        return HEAD.format(address=address, literal=f"0x{address[:4]}_{address[4:]}", function=manifest["function"],
                           source=manifest["source"], signature=manifest["signature"].strip(),
                           suite=manifest["suite"])

    def verify_extra(self, task: fw.Task) -> list[str]:
        return ["--hidden", str(self.hidden / task["address"])]

    def run_task(self, task: fw.Task) -> fw.Record:
        record = super().run_task(task)
        branch = record.get("port_branch")
        if branch:  # a measurement, not a change
            self.runner(["git", "branch", "-D", str(branch)], cwd=self.config.repo)
        return record


def result_of(record: fw.Record) -> Entry:
    """One function's entry for `port_benchmark.record`."""
    attempts = cast(list[Entry], record.get("attempts") or [])
    tried = [a for a in attempts if a.get("class") not in ("model-unavailable", None) and a.get("n") != "cleanup"]
    passed = record.get("outcome") == "accepted"
    costs = [float(a["cost_usd"]) for a in attempts if isinstance(a.get("cost_usd"), (int, float))]
    started = record.get("started")
    wall = record.get("wall")
    ended = float(started) + float(wall) if isinstance(started, (int, float)) and isinstance(wall, (int, float)) else None
    return {"address": record["address"], "passed": passed, "retries": max(0, len(tried) - (1 if passed else 0)),
            "seconds": float(wall or 0), "started": started if ended is not None else None, "ended": ended,
            "cost": sum(costs), "outcome": record.get("outcome"),
            "clean": record.get("clean"), "classes": [a.get("class") for a in attempts],
            "failed_gates": [a.get("gate") for a in attempts], "pools": [a.get("pool") for a in attempts]}


def prompt_identity(root: Path) -> str:
    """The text a row's prompt hash is taken over: the bench head template and the implementer prompt."""
    return HEAD + factory_queue.implementer_prompt(root, "{family}", None)


def main(argv: list[str] | None = None, out: Any = sys.stdout, env: dict[str, str] | None = None,
         worker_factory: Callable[..., BenchWorker] = BenchWorker,
         check: Callable[[dict[str, str], int], list[str]] = fw.preflight) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    parser.add_argument("set")
    parser.add_argument("--pool", required=True)
    parser.add_argument("--label", required=True)
    parser.add_argument("--log", required=True)
    parser.add_argument("--address", action="append", default=[])
    parser.add_argument("--allow-paid", action="append", default=[])
    parser.add_argument("--results")
    parser.add_argument("--health", default=str(model_pool.default_state()))
    clone = fw.main_clone()
    parser.add_argument("--repo", default=str(clone))
    parser.add_argument("--base", default="origin/fork")
    parser.add_argument("--worktrees", default=str(fw.default_worktrees(clone)))
    parser.add_argument("--work", default=str(Path(tempfile.gettempdir()) / "nv-bench-run"))
    parser.add_argument("--n-impl", type=int, default=fw.N_IMPL)
    parser.add_argument("--verify-slots", type=int, default=0)
    parser.add_argument("--attempts", type=int, default=fw.ATTEMPTS)
    parser.add_argument("--model-timeout", type=int, default=fw.MODEL_TIMEOUT)
    parser.add_argument("--lab-timeout", type=int, default=fw.LAB_TIMEOUT)
    parser.add_argument("--unavailable-waits", type=int, default=fw.UNAVAILABLE_WAITS)
    fw.last_attempt_options(parser)
    args = parser.parse_args(argv)
    work = Path(args.work)
    try:
        frozen = cast(dict[str, Any], json.loads(Path(args.set).read_text(encoding="utf-8")))
        problems = pb.check(frozen)
        if problems:
            raise ValueError("; ".join(problems))
        known = [e["address"] for e in frozen["entries"]]
        chosen = [pb.normal(a) for a in args.address] or known
        unknown = sorted(set(chosen) - set(known))
        if unknown:
            raise ValueError(f"not in the set: {', '.join(unknown)}")
        config = fw.Config(repo=Path(args.repo), worktrees=Path(args.worktrees), work=work, pool=Path(args.pool),
                           health=Path(args.health), log=work / "worker-log.jsonl", base=args.base,
                           n_impl=args.n_impl, verify_slots=args.verify_slots, attempts=args.attempts,
                           model_timeout=args.model_timeout,
                           lab_timeout=args.lab_timeout, unavailable_waits=args.unavailable_waits, full=False,
                           allow_paid=tuple(args.allow_paid), last_attempt=not args.no_last_attempt_pool,
                           last_pool=Path(args.last_attempt_pool) if args.last_attempt_pool else None)
        worker = worker_factory(config, frozen, hidden_root(env))
        fw.checked(worker, check)
        values = dict(os.environ if env is None else env)  # so the progress page finds this run and its rows
        factory_registry.register("work", work, "bench_run", env=values)
        factory_registry.register("bench-log", Path(args.log), "bench_run", env=values)
        results = [result_of(r) for r in worker.run_all([{"address": a} for a in chosen])]
        results_path = Path(args.results) if args.results else work / "bench-results.json"
        results_path.parent.mkdir(parents=True, exist_ok=True)
        results_path.write_text(json.dumps(results, indent=1) + "\n", encoding="utf-8")
        if worker.halted is not None:  # a broken harness measures nothing: no row
            print(f"bench_run: stopped, no row recorded: {worker.halted}", file=sys.stderr)
            return fw.HALTED
        row = pb.record(frozen, [{k: r[k] for k in ("address", "passed", "retries", "seconds", "started", "ended", "cost",
                                                    "failed_gates", "pools")}
                                 for r in results], args.label, prompt_identity(fw.REPO), args.n_impl)
        log = Path(args.log)
        log.parent.mkdir(parents=True, exist_ok=True)
        with open(log, "a", encoding="utf-8") as stream:
            stream.write(json.dumps(row, sort_keys=True) + "\n")
    except (OSError, ValueError, fw.WorkerError) as exc:
        print(f"bench_run: {exc}", file=sys.stderr)
        return 2
    for result in results:
        print(json.dumps({k: result[k] for k in ("address", "outcome", "passed", "retries", "seconds", "cost")}),
              file=out)
    print(json.dumps(row, sort_keys=True), file=out)
    return 0


if __name__ == "__main__":  # pragma: no cover - exercised by the subprocess test
    sys.exit(main())
