# SPDX-License-Identifier: GPL-3.0-only
"""Tests of the benchmark driver (scripts/fork/bench_run.py).

Run: python3 -I scripts/fork/tests/test_bench_run.py
Real git and the real blind-workspace builder in temporary repositories; the model pool and the queue's verification
are the worker tests' stand-ins.
"""
import io
import json
import subprocess
import sys
import unittest
from dataclasses import replace
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
sys.path.insert(0, str(HERE))

from test_factory_worker import ENV, Base, Model, Stand, edit, git

import bench_run
import factory_registry
import factory_worker as fw
import port_benchmark as pb

SOURCE = "crates/engine-typed/src/thing.rs"
SUITE = "crates/engine/tests/typed_things.rs"
TYPED = "// Typed from 00a00010\n/// What it does.\npub fn typed_one(a: u32) -> u32 {\n    a + 1\n}\n"
TESTS = ("use std::fmt;\n\n#[test]\nfn keeps() {}\n\n#[test]\nfn one() {\n    let _ = 0x00a0_0010;\n}\n")


def frozen_set():
    entries = [{"address": "00a00010", "source": SOURCE, "suites": [SUITE]}]
    entries += [{"address": f"00b{i:05x}", "source": SOURCE, "suites": [SUITE]} for i in range(19)]
    return {"version": 1, "hash": pb.set_hash(entries), "entries": entries}


class BenchBase(Base):
    def setUp(self):
        super().setUp()
        (self.clone / SOURCE).write_text(TYPED, encoding="utf-8")
        (self.clone / SUITE).write_text(TESTS, encoding="utf-8")
        git(self.clone, "commit", "-qam", "a typed function and its tests")
        self.hidden = Path(self.tmp.name) / "hidden"
        self.frozen = frozen_set()

    def bench(self, stand, model):
        return bench_run.BenchWorker(self.config, self.frozen, self.hidden, runner=stand, model=model,
                                     sleep=lambda s: None, memory=lambda: 40.0, env=ENV)


class Bench(BenchBase):
    def test_a_function_is_ported_blind_scored_on_its_hidden_cases_and_its_branch_dropped(self):
        stand = Stand([{"state": "retry", "gate": "fast", "feedback": ["diff crates/engine/tests/typed_things.rs:3: x"]},
                       {"state": "accepted"}])
        model = Model(edit("// Typed from 00a00010\npub fn typed_one(a: u32) -> u32 {\n    a\n}\n", SOURCE),
                      edit("// Typed from 00a00010\npub fn typed_one(a: u32) -> u32 {\n    a + 1\n}\n", SOURCE))
        record = self.bench(stand, model).run_task({"address": "00a00010"})
        self.assertEqual((record["outcome"], record["family"], record["clean"]), ("accepted", "things", True))
        prompt = model.requests[0]["prompt"]
        for needed in ("00a00010", "typed_one", SOURCE, SUITE, "pub fn typed_one(a: u32) -> u32", "0x00a0_0010",
                       "RULES things"):
            self.assertIn(needed, prompt)
        # blind: the model's export holds the stub, not the port, and not the test that exercises it
        self.assertNotIn("a + 1", prompt)
        verifies = [c for c in stand.calls if "verify" in c]
        self.assertEqual(verifies[0][verifies[0].index("--hidden") + 1], str(self.hidden / "00a00010"))
        self.assertTrue((self.hidden / "00a00010" / "typed_things.rs").is_file())
        blind = record["base"]
        self.assertIn("todo!(", git(self.clone, "show", f"{blind}:{SOURCE}"))
        self.assertNotIn("fn one()", git(self.clone, "show", f"{blind}:{SUITE}"))
        self.assertEqual(git(self.clone, "branch", "--list", "factory/port-*").strip(), "")
        self.assertEqual(bench_run.result_of(record),
                         {"address": "00a00010", "passed": True, "retries": 1, "seconds": record["wall"], "cost": 0,
                          "started": record["started"], "ended": record["started"] + record["wall"],
                          "outcome": "accepted", "clean": True, "classes": ["model-wrong", "ok"],
                          "failed_gates": ["fast", None], "pools": ["pool", "pool"]})

    def test_a_function_outside_the_set_is_skipped_and_one_that_cannot_be_blinded_is_infra(self):
        worker = self.bench(Stand(), Model())
        self.assertEqual(worker.run_task({"address": "00c00000"})["outcome"], "skipped")
        record = worker.run_task({"address": "00b00001"})  # no test of the suite exercises it
        self.assertEqual(record["outcome"], "rejected")
        self.assertEqual([a["class"] for a in record["attempts"]], ["infra"])
        self.assertIn("blind workspace", record["attempts"][0]["detail"])

    def test_a_result_counts_the_models_tries_and_their_cost(self):
        record = {"address": "a", "outcome": "rejected", "wall": 9.5, "clean": True,
                  "attempts": [{"n": 1, "class": "model-unavailable"}, {"n": 1, "class": "model-wrong", "cost_usd": 0.5},
                               {"n": 2, "class": "model-timeout", "cost_usd": None}, {"n": 3},
                               {"n": "cleanup", "class": "infra"}]}
        result = bench_run.result_of(record)
        self.assertEqual((result["passed"], result["retries"], result["seconds"], result["cost"]),
                         (False, 2, 9.5, 0.5))
        self.assertEqual(bench_run.result_of({"address": "a", "outcome": "deferred"})["retries"], 0)
        self.assertEqual((result["started"], result["ended"]), (None, None))  # no start: no place on the wall clock
        timed = bench_run.result_of({**record, "started": 100.0})
        self.assertEqual((timed["started"], timed["ended"]), (100.0, 109.5))

    def test_the_hidden_root_comes_from_the_environment_or_the_cache(self):
        self.assertEqual(bench_run.hidden_root({"NV_BENCH_HIDDEN": "/x"}), Path("/x"))
        self.assertEqual(bench_run.hidden_root({}), Path.home() / ".cache" / "nv-bench-hidden")
        with mock.patch.dict("os.environ", {"NV_BENCH_HIDDEN": "/y"}):
            self.assertEqual(bench_run.hidden_root(), Path("/y"))

    def test_the_prompt_identity_holds_the_head_and_the_implementer_prompt(self):
        text = bench_run.prompt_identity(self.clone)
        self.assertTrue(text.startswith(bench_run.HEAD))
        self.assertIn("RULES {family}", text)


class Cli(BenchBase):
    def main(self, *argv, factory=None, check=None):
        set_path = Path(self.tmp.name) / "set.json"
        set_path.write_text(json.dumps(self.frozen), encoding="utf-8")
        out, err = io.StringIO(), io.StringIO()
        with mock.patch("sys.stderr", err):
            code = bench_run.main([str(set_path), "--pool", str(self.config.pool), "--label", "lab", "--log",
                                   str(self.log_path), "--work", str(self.config.work), "--repo", str(self.clone),
                                   "--worktrees", str(self.config.worktrees), "--health", str(self.config.health),
                                   "--base", "fork", *argv], out=out, env={"NV_BENCH_HIDDEN": str(self.hidden),
                                                         "NV_FACTORY_STATE": str(self.state)},
                                  worker_factory=factory or self.factory, check=check or (lambda env, slots: []))
        return code, out.getvalue(), err.getvalue()

    def factory(self, config, frozen, hidden):
        self.seen = (config, hidden)
        config = replace(config, verifier_work=self.config.verifier_work)  # the worktree slot locks stay in the test
        return bench_run.BenchWorker(config, frozen, hidden, runner=Stand(),
                                     model=Model(edit("// Typed from 00a00010\npub fn typed_one(a: u32) -> u32 {\n"
                                                      "    a + 1\n}\n", SOURCE)),
                                     sleep=lambda s: None, memory=lambda: 40.0, env=ENV)

    def setUp(self):
        super().setUp()
        self.log_path = Path(self.tmp.name) / "docs" / "log.jsonl"
        self.state = Path(self.tmp.name) / "state"

    def test_a_run_writes_the_results_and_appends_one_row(self):
        code, out, err = self.main("--address", "0x00a0_0010", "--allow-paid", "ds-flash", "--n-impl", "1")
        self.assertEqual(code, 0, err)
        config, hidden = self.seen
        self.assertEqual((config.allow_paid, config.full, config.n_impl, hidden), (("ds-flash",), False, 1, self.hidden))
        self.assertEqual((config.last_attempt, config.last_pool), (True, None))  # Haiku on the last attempt
        results = json.loads((self.config.work / "bench-results.json").read_text(encoding="utf-8"))
        self.assertEqual([(r["address"], r["passed"]) for r in results], [("00a00010", True)])
        rows = [json.loads(line) for line in self.log_path.read_text(encoding="utf-8").splitlines()]
        self.assertEqual([(r["label"], r["correct"], r["attempted"], r["functions"], r["n_impl"]) for r in rows],
                         [("lab", 1, 1, 20, 1)])
        self.assertEqual(json.loads(out.splitlines()[-1])["set"], self.frozen["hash"])
        results_path = Path(self.tmp.name) / "r" / "res.json"
        self.assertEqual(self.main("--address", "00a00010", "--results", str(results_path))[0], 0)
        self.assertTrue(results_path.is_file())
        self.assertEqual(len(self.log_path.read_text(encoding="utf-8").splitlines()), 2)
        self.assertEqual(rows[0]["attempt_pools"], {"pool": 1})
        self.assertEqual(factory_registry.registered(self.state / "runs.jsonl"),
                         ([(self.config.work, "benchmark")], [self.log_path]))  # the progress page finds the run and its rows
        self.main("--address", "00a00010", "--last-attempt-pool", "last.json")
        self.assertEqual(self.seen[0].last_pool, Path("last.json"))
        self.main("--address", "00a00010", "--no-last-attempt-pool")
        self.assertFalse(self.seen[0].last_attempt)

    def test_a_run_the_breaker_stopped_records_no_row_and_a_refused_preflight_runs_nothing(self):
        def halting(config, frozen, hidden):
            worker = self.factory(config, frozen, hidden)
            worker.halted = "3 tasks in a row failed as infra; the last: python3: can't open file"
            return worker
        code, _, err = self.main("--address", "00a00010", factory=halting)
        self.assertEqual(code, fw.HALTED)
        self.assertIn("stopped, no row recorded: 3 tasks in a row", err)
        self.assertFalse(self.log_path.exists())
        code, _, err = self.main("--address", "00a00010",
                                 check=mock.Mock(side_effect=fw.WorkerError("NV_BUILD_CARGO names a script that "
                                                                            "does not exist: /gone/verifier.py")))
        self.assertEqual(code, 2)
        self.assertIn("bench_run: NV_BUILD_CARGO names a script", err)

    def test_every_function_of_the_set_runs_by_default(self):
        ran = []

        class Recorder(bench_run.BenchWorker):
            def run_all(self, tasks, rounds=fw.DEFER_ROUNDS):
                ran.extend(t["address"] for t in tasks)
                return [{"address": t["address"], "outcome": "rejected", "attempts": []} for t in tasks]

        def factory(config, frozen, hidden):
            return Recorder(config, frozen, hidden)

        self.assertEqual(self.main(factory=factory)[0], 0)
        self.assertEqual(ran, [e["address"] for e in self.frozen["entries"]])

    def test_a_bad_set_or_an_address_outside_it_exits_2(self):
        code, _, err = self.main("--address", "00c00000")
        self.assertEqual((code, "not in the set" in err), (2, True))
        self.frozen = {**self.frozen, "hash": "0"}
        code, _, err = self.main()
        self.assertEqual((code, "another benchmark" in err), (2, True))

    def test_the_script_runs_as_a_command(self):
        done = subprocess.run([sys.executable, "-I", str(HERE.parent / "bench_run.py"), "--help"],
                              capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("--allow-paid", done.stdout)


if __name__ == "__main__":
    unittest.main()
