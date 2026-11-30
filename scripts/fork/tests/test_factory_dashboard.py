# SPDX-License-Identifier: GPL-3.0-only
"""Tests of the factory's progress page (scripts/fork/factory_dashboard.py and its template).

Run: python3 -I -m unittest discover -s scripts/fork/tests -p test_factory_dashboard.py
Synthetic worker logs, status files, ledgers, /proc trees and docker output; nothing live is read.
"""
import io
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import urllib.error
import urllib.request
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import cost_ledger
import factory_dashboard as fd
import factory_registry

STATE = tempfile.TemporaryDirectory()  # the run registry of these tests, never the user's own
STATE_ENV = mock.patch.dict(os.environ, {"NV_FACTORY_STATE": STATE.name})


def setUpModule():
    STATE_ENV.start()


def tearDownModule():
    STATE_ENV.stop()
    STATE.cleanup()

NOW = 1_800_000_000.0  # on the hour
HOUR = 3600.0


def task(address, family="things", outcome="accepted", started=NOW - 1800, wall=600.0, attempts=None, **extra):
    return {"address": address, "family": family, "outcome": outcome, "started": started, "wall": wall,
            "queue_wait": 0.0, "attempts": attempts if attempts is not None else
            [{"n": 1, "class": "ok" if outcome == "accepted" else "model-wrong", "model": "m",
              "tries": [{"model": "m", "client": "c", "class": "ok", "seconds": 10}]}], **extra}


class Rates(unittest.TestCase):
    def test_rates_are_taken_over_the_span_the_window_covers(self):
        # the factory started ten minutes ago: two accepted are 12 an hour, not 2
        records = [task("a", started=NOW - 600, wall=300), task("b", started=NOW - 590, wall=400),
                   task("c", outcome="rejected", started=NOW - 500, wall=100)]
        out = fd.window(records, NOW, 1, NOW - 600)
        self.assertEqual((out["accepted"], out["attempted"], out["hours"]), (2, 3, round(600 / 3600, 3)))
        self.assertEqual((out["accepted_per_hour"], out["attempted_per_hour"]), (12.0, 18.0))
        self.assertEqual(fd.window([], NOW, 1, None), {"accepted": 0, "attempted": 0, "hours": 0.0,
                                                       "accepted_per_hour": 0.0, "attempted_per_hour": 0.0})
        # a whole day of history: the full 24 hours
        self.assertEqual(fd.window(records, NOW, 24, NOW - 3 * 86400)["hours"], 24)

    def test_the_tiles_count_acceptance_first_try_today_and_the_whole_log(self):
        unavailable_then_ok = [{"n": 1, "class": "model-unavailable"}, {"n": 1, "class": "ok"}]
        wrong_then_ok = [{"n": 1, "class": "model-wrong"}, {"n": 2, "class": "ok"}]
        records = [task("a", attempts=unavailable_then_ok, started=NOW - 2 * HOUR, wall=HOUR),
                   task("b", attempts=wrong_then_ok, started=NOW - 2 * HOUR, wall=1800),
                   task("c", outcome="rejected", started=NOW - 2 * HOUR, wall=HOUR),
                   task("d", outcome="deferred"), task("e", outcome="skipped")]
        out = fd.tiles(records, NOW, NOW - 1800)
        self.assertEqual((out["rate"], out["first_try"], out["today"]), (round(2 / 3, 4), round(1 / 3, 4), 0))
        self.assertEqual((out["span"]["attempted"], out["span"]["hours"], out["span"]["accepted_per_hour"]),
                         (3, 1.0, 2.0))
        self.assertEqual(out["per_day"], round(out["day"]["accepted_per_hour"] * 24, 1))
        empty = fd.tiles([], NOW, NOW)
        self.assertEqual((empty["rate"], empty["first_try"], empty["span"]["hours"]), (None, None, 0.0))


class Models(unittest.TestCase):
    def test_each_try_counts_for_its_route_and_shares_its_attempts_verdict_when_it_answered(self):
        attempts = [{"n": 1, "class": "model-unavailable", "tries": [
                        {"model": "a", "client": "x", "class": "model-unavailable", "seconds": 2, "cost_usd": 0.0}]},
                    {"n": 1, "class": "model-wrong", "model": "a", "tries": [
                        {"model": "a", "client": "x", "class": "ok", "seconds": 10},
                        {"model": "b", "class": "model-no-change", "seconds": 4}]},
                    {"n": 2, "class": "ok", "model": "a", "tries": [
                        {"model": "a", "client": "x", "class": "ok", "seconds": 30, "cost_usd": 0.5}]},
                    {"n": 3, "class": "model-timeout", "tries": [
                        {"model": "a", "client": "x", "class": "model-timeout", "seconds": "?"}]},
                    {"n": 3, "class": "model-unavailable", "tries": [
                        {"model": "a", "client": "x", "class": "ok"}]}]
        rows = {r["route"]: r for r in fd.model_stats([task("t", attempts=attempts)])}
        a = rows["x:a"]
        self.assertEqual(a["outcomes"], {"accepted": 1, "model-wrong": 1, "model-timeout": 1, "model-unavailable": 1,
                                         "infra": 1})
        self.assertEqual((a["tries"], a["success"], a["median_seconds"], a["cost_usd"]), (5, 0.25, 10.0, 0.5))
        self.assertEqual((rows["b"]["outcomes"]["model-wrong"], rows["b"]["cost_usd"]), (1, None))  # no client: model

    def test_classes_map_to_the_pages_outcomes(self):
        self.assertEqual([fd.outcome_of(k) for k in ("ok", "model-no-change", "model-error", "model-timeout", "weird")],
                         ["accepted", "model-wrong", "model-wrong", "model-timeout", "infra"])
        self.assertEqual(fd.try_outcome({"class": "ok"}, None), "infra")
        self.assertEqual(fd.try_outcome({"class": "infra"}, "ok"), "infra")


class Times(unittest.TestCase):
    def test_attempt_ends_are_their_own_or_rebuilt_from_the_stage_times(self):
        record = task("a", started=1000.0, wall=500.0, queue_wait=10.0, attempts=[
            {"n": 1, "model_wait": 5, "model_seconds": 100, "verify_wait": 0, "verify_seconds": 50},
            {"n": 2, "ended": 1400.0}, {"n": 3, "model_seconds": 900}])
        self.assertEqual([t for _, t in fd.attempt_times(record)], [1165.0, 1400.0, 1500.0])  # the last clamped
        open_ended = {"started": 1000.0, "attempts": [{"n": 1, "model_seconds": 5}]}
        self.assertEqual([t for _, t in fd.attempt_times(open_ended)], [1005.0])

    def test_a_task_that_ends_exactly_on_the_hour_counts_in_the_hour_it_ended_in(self):
        starts = fd.hour_starts(100 * HOUR)  # the window ends on the hour, at the task's end
        self.assertEqual((starts[-1], fd.bucket(starts, 100 * HOUR)), (99 * HOUR, 23))
        self.assertEqual((fd.bucket(starts, 99 * HOUR), fd.bucket(starts, 99 * HOUR + 1)), (22, 23))
        self.assertIsNone(fd.bucket(starts, 76 * HOUR))  # the window's own start is outside, as in the header
        ended = task("a", started=100 * HOUR - 600, wall=600)
        self.assertEqual(fd.replay([ended], fd.hour_starts(fd.replay_end([ended], 100 * HOUR)))["accepted"][23], 1)

    def test_hours_buckets_the_replay_window_and_ends_at_the_last_work_when_the_day_was_quiet(self):
        starts = fd.hour_starts(NOW - 10)
        self.assertEqual((len(starts), starts[0], starts[-1]), (24, NOW - 10 - 24 * HOUR, NOW - 10 - HOUR))
        self.assertEqual((fd.bucket(starts, NOW - HOUR), fd.bucket(starts, NOW), fd.bucket(starts, 0)), (23, None, None))
        self.assertIsNone(fd.bucket([], NOW))
        old = [task("a", started=NOW - 3 * 86400, wall=60)]
        self.assertEqual(fd.replay_end(old, NOW), NOW - 3 * 86400 + 60)
        self.assertEqual(fd.replay_end([task("b")], NOW), NOW)
        self.assertEqual(fd.replay_end([], NOW), NOW)

    def test_replay_failures_and_race_count_by_hour(self):
        starts = fd.hour_starts(NOW - 1)
        records = [task("a", family="x", started=NOW - 1800, wall=60),
                   task("b", family="x", outcome="rejected", started=NOW - 1700, wall=60,
                        attempts=[{"n": 1, "class": "model-wrong"}, {"n": 2, "class": "infra"}, {"n": 3}]),
                   task("c", family="y", started=NOW - 5 * HOUR, wall=60),
                   task("d", family="y", outcome="deferred", started=NOW - 1800, wall=60),
                   task("e", family="z", started=NOW - 30 * HOUR, wall=60)]
        out = fd.replay(records, starts)
        self.assertEqual((out["accepted"][23], out["attempted"][23], out["accepted"][19], sum(out["accepted"])),
                         (1, 2, 1, 2))
        self.assertEqual([e["address"] for e in out["events"]], ["c", "a"])
        fails = fd.failures_by_hour(records, starts)
        self.assertEqual((fails["accepted"][23], fails["model-wrong"][23], fails["infra"][23]), (1, 2, 1))  # d: deferred, its attempt still counts
        rows = {r["family"]: r["cells"] for r in fd.race(records, starts)}
        self.assertEqual((rows["x"][23], rows["y"][19], rows["y"][23]), ([1, 2], [1, 1], [0, 0]))
        self.assertNotIn("z", rows)

    def test_a_replay_port_merged_since_or_accepted_again_takes_nothing_off_the_functions_left(self):
        starts = fd.hour_starts(NOW)
        records = [task("a", family="x", started=NOW - 3 * HOUR, wall=60),
                   task("m", family="x", started=NOW - 2 * HOUR, wall=60),  # merged since: typed in the checkout
                   task("a", family="x", started=NOW - HOUR, wall=60)]  # the same function accepted again
        events = fd.replay(records, starts, typed={"m"})["events"]
        self.assertEqual([(e["address"], e["pending"]) for e in events], [("a", True), ("m", False), ("a", False)])
        self.assertTrue(all(e["pending"] for e in fd.replay(records[:2], starts)["events"]))


class Resolution(unittest.TestCase):
    PRICES = {"version": "v1", "models": {"a": {"input": 1.0, "cached": 1.0, "output": 1.0},
                                          "b": {"input": 1.0, "cached": 0.1, "output": 2.0}}}
    M = 1_000_000

    def records(self):
        m = self.M
        # x: route pi:a fails, then pi:a is refused and vibe:b resolves it; y: vibe:b fails once, then resolves it
        x = task("x", started=1000.0, wall=500.0, attempts=[
            {"n": 1, "class": "model-wrong", "model_seconds": 100, "verify_seconds": 50, "tries": [
                {"model": "a", "client": "pi", "class": "ok", "cost_usd": 0.1,
                 "tokens": {"input": m, "cached": 0, "output": 0}}]},
            {"n": 2, "class": "ok", "model_seconds": 205, "verify_seconds": 60, "tries": [
                {"model": "a", "client": "pi", "class": "model-unavailable", "cost_usd": 0.0,
                 "tokens": {"input": 0, "output": 0}},
                {"model": "b", "client": "vibe", "class": "ok", "cost_usd": 0.0,
                 "tokens": {"input": 2 * m, "cached": m, "output": m}}]}])
        y = task("y", started=2000.0, wall=200.0, attempts=[
            {"n": 1, "class": "model-wrong", "model_seconds": 50, "verify_seconds": 10, "tries": [
                {"model": "b", "client": "vibe", "class": "ok", "cost_usd": 0.02,
                 "tokens": {"input": m, "cached": 0, "output": 0}}]},
            {"n": 2, "class": "ok", "model_seconds": 40, "verify_seconds": 10, "tries": [
                {"model": "b", "client": "vibe", "class": "ok", "cost_usd": 0.02,
                 "tokens": {"input": m, "cached": 0, "output": 0}}]}])
        z = task("z", outcome="rejected", attempts=[{"n": 1, "class": "infra", "detail": "no slot"}])
        return [x, y, z]

    def test_time_cost_and_tokens_per_resolved_function_count_the_failed_attempts(self):
        rows = {r["route"]: r for r in fd.resolution(self.records(), self.PRICES)}
        self.assertEqual(set(rows), {"pi:a", "vibe:b"})  # the infra attempt ran no model
        b = rows["vibe:b"]
        self.assertEqual((b["attempts"], b["tries"], b["resolved"], b["hours"]), (3, 3, 2, round(375 / 3600, 3)))
        self.assertEqual(b["resolved_per_hour"], round(2 / (375 / 3600), 3))
        self.assertEqual(b["mean_resolve_seconds"], (415.0 + 110.0) / 2)  # x's resolve includes pi:a's attempt
        self.assertEqual((b["reported"], b["per_resolved_reported"], b["resolved_per_dollar_reported"]),
                         (0.04, 0.02, 50.0))
        self.assertEqual((b["estimated"], b["per_resolved_estimated"], b["resolved_per_dollar_estimated"]),
                         (5.1, 2.55, round(2 / 5.1, 3)))
        self.assertEqual(b["tokens"], {"input": 4 * self.M, "cached": self.M, "output": self.M, "total": 5 * self.M})
        self.assertEqual(b["tokens_per_resolved"], {"input": 2 * self.M, "cached": self.M // 2, "output": self.M // 2,
                                                    "total": 5 * self.M // 2})
        a = rows["pi:a"]
        self.assertEqual((a["attempts"], a["tries"], a["resolved"], a["resolved_per_hour"]), (1, 2, 0, 0.0))
        self.assertEqual((a["reported"], a["estimated"], a["per_resolved_reported"], a["mean_resolve_seconds"]),
                         (0.1, 1.0, None, None))

    def test_unknown_cost_or_tokens_stay_unknown(self):
        records = self.records()
        records[1]["attempts"][1]["tries"][0].pop("tokens")
        records[1]["attempts"][0]["tries"][0]["cost_usd"] = None
        b = {r["route"]: r for r in fd.resolution(records, self.PRICES)}["vibe:b"]
        self.assertEqual((b["tokens"], b["tokens_per_resolved"], b["unknown_tokens"]), (None, None, 1))
        self.assertEqual((b["estimated"], b["per_resolved_estimated"], b["resolved_per_dollar_estimated"]),
                         (None, None, None))
        self.assertEqual((b["reported"], b["unknown_reported"]), (None, 1))
        free = [task("f", attempts=[{"n": 1, "class": "ok", "tries": [{"model": "a", "class": "ok", "cost_usd": 0}]}])]
        row = fd.resolution(free, self.PRICES)[0]
        self.assertEqual((row["resolved_per_dollar_reported"], row["resolved_per_hour"]), (None, None))  # no time


class SameWindow(unittest.TestCase):
    def test_the_replay_counts_the_same_ports_as_the_headers_last_24_hours(self):
        records = [task(f"a{i}", started=NOW - i * 997.0, wall=300.0) for i in range(100)]
        day = fd.tiles(records, NOW, NOW - 6 * HOUR)["day"]["accepted"]
        self.assertEqual(sum(fd.replay(records, fd.hour_starts(fd.replay_end(records, NOW)))["accepted"]), day)


class Blocks(unittest.TestCase):
    def test_a_functions_state_is_its_last_judged_attempt_and_a_missing_callee_is_told_apart(self):
        self.assertEqual(fd.block_state(task("a")), ("accepted", ""))
        self.assertEqual(fd.block_state(task("b", outcome="deferred", attempts=[{"n": 1, "class": "model-unavailable"}])),
                         ("unavailable", "no model could take it"))
        wrong = task("c", outcome="rejected", attempts=[
            {"n": 1, "class": "model-timeout"},
            {"n": 2, "class": "model-wrong", "feedback": ["diff crates/a.rs:3: case x differs", "y"]}])
        self.assertEqual(fd.block_state(wrong), ("model-wrong", "diff crates/a.rs:3: case x differs"))
        callee = task("d", outcome="rejected", attempts=[{"n": 1, "class": "model-wrong", "feedback": [
            "diff a.rs:1: case x", "lab a.rs:2: open function 00a00099: not translated yet"]}])
        self.assertEqual(fd.block_state(callee), ("callee", "lab a.rs:2: open function 00a00099: not translated yet"))
        detail = task("e", outcome="rejected", attempts=[{"n": 1, "class": "infra", "detail": "no slot"}])
        self.assertEqual(fd.block_state(detail), ("infra", "no slot"))
        bare = task("f", outcome="rejected", attempts=[{"n": 1, "class": "model-wrong"}])
        self.assertEqual(fd.block_state(bare), ("model-wrong", "model-wrong"))
        named = task("g", outcome="rejected", attempts=[{"n": 1, "class": "model-wrong",
                                                          "detail": "untranslated function 00a00010"}])
        self.assertEqual(fd.block_state(named)[0], "callee")

    def test_blocks_keep_each_functions_latest_run_per_family_and_add_the_tasks_in_flight(self):
        records = [task("a", family="x", outcome="rejected", started=1.0),
                   task("a", family="x", started=2.0),
                   task("b", family="x", outcome="rejected", started=5.0),
                   task("b", family="x", outcome="deferred", started=1.0,
                        attempts=[{"n": 1, "class": "model-unavailable"}]),
                   task("c", family="y", outcome="skipped")]
        flight = [{"address": "a", "family": "x", "stage": "model", "attempt": 1},  # accepted already: kept
                  {"address": "d", "family": "x", "stage": "verify", "attempt": 2, "model": "m"},
                  {"address": "e", "family": "z", "stage": "queued"}]
        out = fd.blocks(records, flight)
        rows = {r["family"]: [(c["a"], c["s"]) for c in r["cells"]] for r in out["rows"]}
        self.assertEqual(rows, {"x": [("a", "accepted"), ("b", "model-wrong"), ("d", "in-flight")],
                                "z": [("e", "queued")]})
        self.assertEqual([r["family"] for r in out["rows"]], ["x", "z"])
        self.assertEqual((out["counts"]["accepted"], out["counts"]["queued"], out["counts"]["callee"]), (1, 1, 0))
        self.assertEqual(out["states"][0], "accepted")

    def test_cumulative_accepted_runs_from_the_first_start(self):
        records = [task("a", started=100.0, wall=50.0), task("b", outcome="rejected", started=90.0, wall=5.0),
                   task("c", started=200.0, wall=10.0), task("d", outcome="deferred", started=10.0)]
        self.assertEqual(fd.cumulative(records, 1000.0), {"start": 90.0, "end": 1000.0,
                                                          "points": [[150.0, 1], [210.0, 2]]})
        self.assertEqual(fd.cumulative([], 1000.0), {"start": None, "end": 0.0, "points": []})

    def test_one_row_per_route_holds_its_outcomes_and_its_resolution(self):
        stats = [{"route": "c:a", "tries": 3}, {"route": "b", "tries": 1}]
        rows = fd.merge_models(stats, [{"route": "c:a", "resolved": 2, "resolved_per_hour": 4.0, "extra": 1}])
        self.assertEqual((rows[0]["resolved"], rows[0]["resolved_per_hour"], rows[0]["tries"]), (2, 4.0, 3))
        self.assertNotIn("extra", rows[0])
        self.assertIsNone(rows[1]["resolved"])


class Costs(unittest.TestCase):
    PRICES = {"version": "v1", "allowance_clients": ["claude"], "models": {"m": {"input": 1.0, "output": 1.0}}}

    def test_the_ledger_is_preferred_and_an_older_logs_attempt_cost_goes_on_its_last_try(self):
        self.assertEqual(fd.cost_runs([task("a")], [{"x": 1}], self.PRICES), [{"x": 1}])
        old = task("a", attempts=[{"n": 1, "class": "ok", "cost_usd": 0.3, "tries": [
            {"model": "m", "class": "model-unavailable"}, {"model": "m", "class": "ok"}]}])
        runs = fd.cost_runs([old], [], self.PRICES)
        self.assertEqual([(r["cost_usd"], r["attempt"], r["estimated_usd"]) for r in runs],
                         [(None, 1, None), (0.3, 1, None)])

    def test_costs_per_day_route_client_and_accepted_function_with_allowance_and_reviews_apart(self):
        million = {"input": 1_000_000, "output": 0}
        runs = [cost_ledger.entry("implement", "a", {"client": "pi", "model": "m", "tokens": million, "cost_usd": 0},
                                  self.PRICES, at=NOW - 600),
                cost_ledger.entry("implement", "b", {"client": "claude", "model": "m", "tokens": million},
                                  self.PRICES, at=NOW - 500),
                cost_ledger.entry("review", "nv-rs#1", {"client": "pi", "model": "q", "cost_usd": 0.2}, self.PRICES,
                                  at=NOW - 400)]
        out = fd.costs(runs, [task("a", started=NOW - 900, wall=300), task("b", outcome="rejected")])
        # one run's cost and one run's tokens are unknown: the sums are unknown, never the known part alone
        self.assertEqual(out["total"], {"runs": 3, "reported": None, "estimated": None, "reported_known": 0.2,
                                        "estimated_known": 2.0, "unknown_reported": 1, "unknown_estimate": 1})
        self.assertEqual((out["allowance"]["runs"], out["allowance"]["estimated"]), (1, 1.0))
        self.assertEqual((out["reviews"]["runs"], out["reviews"]["reported"]), (1, 0.2))
        self.assertEqual(out["per_accepted"], {"accepted": 1, "reported": None, "estimated": 2.0, "reported_known": 0.0,
                                               "estimated_known": 2.0, "unknown_reported": 1, "unknown_estimate": 0})
        day = out["days"][0]
        self.assertEqual((day["day"], day["accepted"], day["per_accepted_estimated"], day["per_accepted_reported"]),
                         (fd.local_day(NOW - 600), 1, 2.0, None))
        self.assertEqual(day["per_accepted_reported_known"], 0.0)
        self.assertEqual([r["route"] for r in out["routes"]], ["claude:m", "pi:m", "pi:q"])
        self.assertTrue(out["routes"][0]["allowance"])
        self.assertEqual({c["client"] for c in out["clients"]}, {"claude", "pi"})
        none = fd.costs([], [])
        self.assertEqual((none["total"]["reported"], none["per_accepted"]["reported"], none["days"]),
                         (None, None, []))


class Machine(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)

    def test_meminfo_sizes_and_docker_output_are_parsed(self):
        text = "MemTotal:       49152000 kB\nMemFree:  1000 kB\nMemAvailable:   36864000 kB\nbad line\n"
        info = fd.parse_meminfo(text)
        self.assertEqual(info, {"total_gb": round(49152000 / 1024 / 1024, 2),
                                "available_gb": round(36864000 / 1024 / 1024, 2),
                                "used_gb": round((49152000 - 36864000) / 1024 / 1024, 2)})
        self.assertEqual(fd.parse_meminfo("MemTotal: 1048576 kB\nMemFree: 524288 kB\n")["available_gb"], 0.5)
        self.assertIsNone(fd.parse_meminfo("nothing"))
        self.assertEqual([fd.parse_size(s) for s in ("1.5GiB", "512MiB", "1GB", "x", "1.2.3GiB", "3 parsecs")],
                         [1.5, 0.5, 1e9 / fd.GIB, None, None, None])
        ps = "abc|nv-rs-verifier-1|/w/factory-slot-3,cache\nbroken line\n"
        stats = "nv-rs-verifier-1|1GiB / 46GiB\nother|512MiB / 46GiB\nnot a line\nodd|-- / --\n"
        self.assertEqual(fd.parse_docker(ps, stats), [
            {"name": "nv-rs-verifier-1", "gb": 1.0, "mounts": "/w/factory-slot-3,cache"},
            {"name": "other", "gb": 0.5, "mounts": ""}])

    def test_docker_is_read_through_its_socket_and_a_failure_is_a_note(self):
        calls = []

        def runner(argv):
            calls.append(argv)
            return (0, "id|c1|/w/slot\n") if "ps" in argv else (0, "c1|2GiB / 4GiB\n")

        found, note = fd.containers(runner, {"DOCKER_HOST": "unix:///s"})
        self.assertEqual((found[0]["gb"], note, calls[0][:2]), (2.0, "", ["env", "DOCKER_HOST=unix:///s"]))
        self.assertIn("ps failed", fd.containers(lambda a: (1, "denied"), {"DOCKER_HOST": "x"})[1])
        self.assertIn("stats failed",
                      fd.containers(lambda a: (0, "") if "ps" in a else (1, "no"), {"DOCKER_HOST": "x"})[1])
        with mock.patch.object(fd.Path, "exists", return_value=False):
            self.assertEqual(fd.containers(runner, {})[0], [])
            self.assertIsNone(fd.docker_host({}))
        with mock.patch.object(fd.Path, "exists", return_value=True):
            self.assertTrue(fd.docker_host({}).startswith("unix:///run/user/"))
        self.assertEqual(fd.run_command([sys.executable, "-c", "print('x')"]), (0, "x\n"))
        self.assertEqual(fd.run_command(["no-such-program-anywhere"])[0], 127)

    def proc(self, pid, cwd, rss_kb=None):
        entry = self.root / "proc" / str(pid)
        entry.mkdir(parents=True)
        os.symlink(cwd, entry / "cwd")
        (entry / "status").write_text(f"Name: x\nVmRSS:  {rss_kb} kB\n" if rss_kb else "Name: kernel\n",
                                      encoding="utf-8")

    def test_slot_memory_sums_the_processes_working_in_its_paths(self):
        self.proc(10, "/w/factory-slot-3/crates", 1048576)
        self.proc(11, "/w/factory-slot-3", 524288)
        self.proc(12, "/w/factory-slot-30", 1048576)  # another slot whose name starts alike
        self.proc(13, "/t/task-1/export", 262144)
        self.proc(14, "/w/factory-slot-3")  # a kernel thread: no RSS
        (self.root / "proc" / "self").mkdir()
        (self.root / "proc" / "99").mkdir()  # gone between the listing and the read
        out = fd.process_rss({"a": ["/w/factory-slot-3", "/t/task-1"], "b": ["", ""]}, self.root / "proc")
        self.assertEqual(out, {"a": 1.75, "b": 0.0})
        self.assertEqual(fd.process_rss({"a": ["/x"]}, self.root / "none"), {"a": 0.0})

    def test_tasks_get_their_slot_memory_and_unclaimed_containers_are_counted_apart(self):
        self.proc(10, "/w/factory-slot-3", 1048576)
        # the same address queued again (no worktree) must not take the running task's paths
        tasks = [{"address": "a", "worker": "w", "slot": "factory-slot-3", "worktree": "/w/factory-slot-3",
                  "task_dir": "/t/1"},
                 {"address": "a", "worker": "w", "slot": None, "worktree": None, "task_dir": None},
                 {"address": "b", "worker": "w", "slot": None, "worktree": None, "task_dir": None}]
        # a container of slot 30 or of task 10 is not slot 3's or task 1's
        runner = lambda argv: ((0, "1|v|/w/factory-slot-3/crates,cache\n2|o|/elsewhere\n3|s30|/w/factory-slot-30\n"
                                   "4|t10|/t/10/export\n5|t1|cache, /t/1/export\n") if "ps" in argv
                               else (0, "v|2GiB / 9GiB\no|1GiB / 9GiB\ns30|1GiB / 9GiB\nt10|1GiB / 9GiB\n"
                                        "t1|0.5GiB / 9GiB\n"))
        out = fd.task_memory(tasks, True, self.root / "proc", runner, {"DOCKER_HOST": "x"})
        self.assertEqual((tasks[0]["rss_gb"], tasks[0]["containers_gb"]), (1.0, 2.5))
        self.assertEqual((tasks[1]["rss_gb"], tasks[1]["containers_gb"], tasks[2]["containers_gb"]), (None, None, None))
        self.assertEqual([c["slot"] for c in out["containers"]], ["factory-slot-3", None, None, None, "factory-slot-3"])
        self.assertEqual(out["unmapped_gb"], 3.0)
        self.assertEqual(fd.task_memory([], False)["unmapped_gb"], None)

    def test_a_container_that_mounts_a_parent_of_a_slots_path_is_the_slots(self):
        tasks = [{"address": "a", "worker": "w", "slot": "factory-slot-3", "worktree": "/w/factory-slot-3",
                  "task_dir": "/t/1"}]
        # the parent of the worktree, the parent of the task directory; a sibling whose name starts alike is not
        runner = lambda argv: ((0, "1|up|/w\n2|tasks|/t/\n3|s30|/w/factory-slot-30\n4|t10|/t/10\n") if "ps" in argv
                               else (0, "up|1GiB / 9GiB\ntasks|2GiB / 9GiB\ns30|4GiB / 9GiB\nt10|8GiB / 9GiB\n"))
        out = fd.task_memory(tasks, True, self.root / "proc", runner, {"DOCKER_HOST": "x"})
        self.assertEqual([c["slot"] for c in out["containers"]], ["factory-slot-3", "factory-slot-3", None, None])
        self.assertEqual((tasks[0]["containers_gb"], out["unmapped_gb"]), (3.0, 12.0))
        self.assertTrue(fd.under("/w/factory-slot-3", "/w") and not fd.under("/w/factory-slot-30", "/w/factory-slot-3"))

    def test_a_worker_is_running_while_its_pid_is(self):
        self.assertTrue(fd.alive(os.getpid()))
        self.assertFalse(fd.alive(0))
        self.assertFalse(fd.alive("1"))
        with mock.patch.object(fd.os, "kill", side_effect=ProcessLookupError):
            self.assertFalse(fd.alive(12345))
        with mock.patch.object(fd.os, "kill", side_effect=PermissionError):
            self.assertTrue(fd.alive(1))


class Slots(unittest.TestCase):
    def test_tasks_of_running_workers_with_their_ages_and_a_long_one_marked(self):
        status = {"pid": 5, "modelling": 1, "verifying": 0, "loop_gb": 1.8, "budget_gb": 40.0, "tasks": [
            {"address": "a", "family": "f", "stage": "model", "slot": "factory-slot-1", "started": NOW - 1000,
             "stage_started": NOW - 100, "attempt": 1, "attempts": 3, "route_known": False},
            {"address": "b", "stage": "queued", "started": NOW - 10}]}
        out = fd.slots([("w1", status), ("w2", {**status, "pid": 6}), ("w3", None)], NOW, True,
                       is_alive=lambda pid: pid == 5)
        self.assertEqual([(w["label"], w["running"]) for w in out["workers"]], [("w1", True), ("w2", False)])
        self.assertEqual([(t["address"], t["age"], t["stage_age"], t["long"]) for t in out["tasks"]],
                         [("a", 1000.0, 100.0, True), ("b", 10.0, 10.0, False)])
        self.assertEqual(out["active"], 1)  # the queued one holds no slot
        self.assertEqual(len(fd.slots([("w2", {**status, "pid": 6})], NOW, False)["tasks"]), 2)  # not checked


class Repository(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)

    def test_native_progress_comes_from_the_progress_summary(self):
        self.assertIsNone(fd.overall(self.root))
        path = self.root / fd.PROGRESS
        path.parent.mkdir(parents=True)
        path.write_text(json.dumps({"native_64bit": {"typed": 30, "translated_by_hand": 120}}), encoding="utf-8")
        self.assertEqual(fd.overall(self.root), {"typed": 30, "total": 120, "source": "docs/media/fork-progress.json"})
        path.write_text(json.dumps({"native_64bit": {"typed": 30, "translated_by_hand": 0}}), encoding="utf-8")
        self.assertIsNone(fd.overall(self.root))
        path.write_text("[]", encoding="utf-8")
        self.assertIsNone(fd.overall(self.root))

    def test_family_rows_sort_by_remaining_and_carry_the_logs_accepted_ports(self):
        rows, typed = fd.families(self.root, lambda root: ({"x": {"typed": 3, "remaining": 1},
                                                            "y": {"typed": 0, "remaining": 9}}, {"m"}))
        self.assertEqual(([r["family"] for r in rows], typed), (["y", "x"], {"m"}))

        def broken(root):
            raise OSError("no checkout")

        self.assertIsNone(fd.families(self.root, broken))
        out = fd.with_accepted(rows, [task("a", family="x"), task("b", family="x", outcome="rejected"),
                                      task("c", family="elsewhere")])
        self.assertEqual({r["family"]: r["accepted"] for r in out}, {"x": 1, "y": 0})
        self.assertIsNone(fd.with_accepted(None, []))

    def test_an_accepted_port_merged_since_is_not_counted_as_waiting_on_its_branch(self):
        rows = [{"family": "x", "typed": 3, "remaining": 2}]
        records = [task("a", family="x"), task("a", family="x", started=NOW - 100),  # accepted twice: one function
                   task("m", family="x")]  # merged since: typed in the checkout
        self.assertEqual(fd.with_accepted(rows, records, {"m"})[0]["accepted"], 1)
        self.assertEqual(fd.with_accepted(rows, records)[0]["accepted"], 2)

    def test_health_benchmarks_labels_and_duplicates(self):
        health = self.root / "trial" / "health.json"
        health.parent.mkdir()
        health.write_text(json.dumps({"a": {"until": NOW + 60, "class": "model-unavailable", "reason": "429",
                                            "strikes": 2, "client": "c"},
                                      "b": {"until": NOW - 60}, "junk": 3}), encoding="utf-8")
        rows = fd.health_rows(health, NOW)
        self.assertEqual([(r["route"], r["parked"], r["source"]) for r in rows], [("a", True, "trial"),
                                                                                  ("b", False, "trial")])
        self.assertEqual(fd.health_rows(self.root / "none.json", NOW), [])
        work = self.root / "trial" / "work"
        work.mkdir()
        self.assertEqual(fd.health_paths([work], []), [health])
        self.assertEqual(fd.health_paths([work], [Path("/given")]), [Path("/given")])
        with mock.patch.dict(os.environ, {"NV_MODEL_HEALTH": str(health)}):
            self.assertEqual(fd.health_paths([self.root], []), [health])
        with mock.patch.dict(os.environ, {"NV_MODEL_HEALTH": str(self.root / "missing.json")}):
            self.assertEqual(fd.health_paths([self.root], []), [])
        log = self.root / "bench" / "bench-log.jsonl"
        log.parent.mkdir()
        log.write_text(json.dumps({"label": "L", "correct": 1, "attempted": 2, "extra": 1}) + "\n", encoding="utf-8")
        self.assertEqual((fd.bench_rows([log])[0]["label"], fd.bench_rows([log])[0]["log"]), ("L", "bench"))
        self.assertEqual((fd.label_of(work), fd.label_of(self.root / "w2"), fd.label_of(Path("work"))),
                         ("trial", "w2", "work"))
        self.assertEqual(len(fd.dedupe([task("a"), task("a"), task("a", started=1.0)])), 2)


class Names(unittest.TestCase):
    def test_the_engine_maps_name_wins_then_the_translations_and_a_bare_address_name_is_none(self):
        def scan(root):
            return set(), {"a.rs": [{"address": "00a00010", "function": "interface_is_in_menu_mode"},
                                    {"address": "00a00020", "function": "fn_00a00020"},
                                    {"address": "00a00030", "function": "draw_frame"}]}

        def rows(root):
            return {"00a00010": (12, "Interface::IsInMenuMode"), "00a00030": (9, " "), "00a00040": (5, "sub_00a00040"),
                    "00a00050": (5, "TESForm::GetFormID")}

        self.assertEqual(fd.function_names(Path("/repo"), scan, rows),
                         {"00a00010": "Interface::IsInMenuMode", "00a00030": "draw_frame",
                          "00a00050": "TESForm::GetFormID"})

        def broken(root):
            raise OSError("no checkout")

        self.assertEqual(fd.function_names(Path("/repo"), broken, broken), {})

    def test_the_page_names_the_functions_it_shows_and_only_those(self):
        data = {"slots": {"tasks": [{"address": "a"}, {"address": "z"}]},
                "blocks": {"rows": [{"cells": [{"a": "a"}, {"a": "b"}]}]},
                "replay": {"events": [{"address": "b"}]}}
        out = fd.named(data, {"a": "A::One", "b": "B::Two", "c": "C::Unused"})
        self.assertEqual([t["name"] for t in out["slots"]["tasks"]], ["A::One", None])
        self.assertEqual([c["nm"] for c in out["blocks"]["rows"][0]["cells"]], ["A::One", "B::Two"])
        self.assertEqual(out["replay"]["events"][0]["name"], "B::Two")
        self.assertNotIn("C::Unused", json.dumps(out))


class Demo(unittest.TestCase):
    def test_the_sample_is_deterministic_marked_and_fills_every_panel(self):
        data = fd.demo(NOW)
        self.assertEqual(json.dumps(data, sort_keys=True), json.dumps(fd.demo(NOW), sort_keys=True))
        self.assertNotEqual(json.dumps(fd.demo(NOW, seed=8)), json.dumps(data))
        self.assertTrue(data["sample"])
        self.assertEqual(data["sources"][0]["label"], "sample data")
        self.assertGreater(data["tiles"]["day"]["accepted"], 0)
        self.assertGreater(data["tiles"]["span"]["hours"], 48)  # two to three days of history
        early = sum(1 for r in fd.demo_inputs(NOW)["records"] if r["started"] < NOW - 40 * HOUR)
        late = sum(1 for r in fd.demo_inputs(NOW)["records"] if r["started"] > NOW - 20 * HOUR)
        self.assertGreater(late, early)  # the rate rises
        self.assertEqual((len(data["slots"]["tasks"]), len(data["slots"]["workers"])), (12, 3))
        self.assertTrue(all(t["rss_gb"] for t in data["slots"]["tasks"] if t["stage"] != "queued"))
        routes = {m["route"] for m in data["models"]}
        self.assertEqual(routes, {"pi-free:free/deepseek-v4.1-flash", "pi-vibe:deepseek-v4.1-flash",
                                  "pi-vibe:glm-5.3-flash", "claude:claude-haiku-5-5"})  # no OpenCode Go route
        self.assertTrue(all(m["per_resolved_estimated"] is not None and m["resolved"] for m in data["models"]))
        self.assertTrue(any(h["parked"] for h in data["health"]))
        tried = sum(len(r["cells"]) for r in data["blocks"]["rows"])
        self.assertGreaterEqual((tried, len(data["blocks"]["rows"])), (140, 10))
        self.assertTrue(all(data["blocks"]["counts"][s] for s in ("accepted", "model-wrong", "callee", "in-flight")))
        self.assertTrue(data["bench"] and data["race"] and data["cumulative"]["points"] and data["families"])
        self.assertTrue(sum(sum(v) for v in data["failures"].values()))
        cost = data["cost"]
        self.assertTrue(cost["total"]["estimated"] and cost["allowance"]["runs"] and cost["reviews"]["runs"])
        self.assertGreaterEqual(len(cost["days"]), 3)
        self.assertTrue(data["ram"]["containers"] and data["ram"]["total_gb"])
        cells = [c for r in data["blocks"]["rows"] for c in r["cells"]]
        named_cells = [c for c in cells if c["nm"]]
        self.assertTrue(len(cells) > len(named_cells) > len(cells) * 0.8)  # most named, a few by address only
        self.assertTrue(all("::" in c["nm"] for c in named_cells))
        self.assertTrue(any(t["name"] for t in data["slots"]["tasks"]))

    def test_the_command_builds_the_sample(self):
        out_path = Path(tempfile.mkdtemp()) / "demo.html"
        out = io.StringIO()
        self.assertEqual(fd.main(["build", "--demo", "--now", str(NOW), "--out", str(out_path)], out=out), 0)
        found = re.search(r'<script id="data" type="application/json">(.*?)</script>',
                          out_path.read_text(encoding="utf-8"), re.S)
        self.assertTrue(json.loads(found.group(1))["sample"])
        self.assertEqual(json.loads(out.getvalue())["work"], [])


class Page(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.work = self.root / "run" / "work"
        self.work.mkdir(parents=True)
        lines = [task("00a00010", started=NOW - 1800, wall=600), task("00a00020", outcome="rejected")]
        (self.work / "worker-log.jsonl").write_text("".join(json.dumps(l) + "\n" for l in lines), encoding="utf-8")
        (self.work / "status.json").write_text(json.dumps({"pid": os.getpid(), "tasks": [
            {"address": "00a00030", "stage": "model", "slot": "factory-slot-0", "started": NOW - 60,
             "worktree": str(self.root / "slot"), "task_dir": str(self.root / "task")}]}), encoding="utf-8")
        progress = self.root / fd.PROGRESS
        progress.parent.mkdir(parents=True)
        progress.write_text(json.dumps({"native_64bit": {"typed": 1, "translated_by_hand": 4}}), encoding="utf-8")

    def test_the_template_is_self_contained(self):
        text = fd.TEMPLATE.read_text(encoding="utf-8")
        self.assertIn("SPDX-License-Identifier: GPL-3.0-only", text)
        self.assertIn("/*__DATA__*/null", text)
        self.assertIsNone(re.search(r"src\s*=|href\s*=\s*[\"'](?!#)|@import|url\((?!#)|fetch\(|https?://|XMLHttpRequest", text))
        self.assertIn("prefers-reduced-motion", text)
        self.assertIn("could not be read", text)  # unreadable data shows an error line, never an empty page
        self.assertIn("<th>Task</th>", text)  # a task in flight is a sentence: what it ports, its family, attempt, stage
        self.assertNotIn("<th>Slot</th><th>Function</th>", text)
        pages = re.findall(r'data-page="([a-z]+)"', text)
        self.assertEqual(pages, ["overview", "progress", "slots", "models", "cost", "runs"])
        for page in pages:  # every page has its tab, and the router knows it
            self.assertIn(f'<a class="tchip" href="#{page}">', text)
            self.assertIn(f"'{page}'", text)
        for token in ("--accent:#3DD6C6", "--brand:#F59E3B", "--raise:#181C22"):  # raul's own tokens
            self.assertIn(token, text)
        self.assertIn('id="sample-chip"', text)
        self.assertIn("[hidden]{display:none!important}", text)  # the sample chip stays hidden on real data
        self.assertIn("color-scheme:dark", text)  # dark only, as raul's own site

    def test_the_data_goes_inside_the_page_and_cannot_close_its_script(self):
        page = fd.render({"x": "</script><b>"}, refresh=30)
        self.assertNotIn("</script><b>", page)
        found = re.search(r'<script id="data" type="application/json">(.*?)</script>', page, re.S)
        self.assertEqual(json.loads(found.group(1)), {"x": "</script><b>"})
        self.assertIn('<meta http-equiv="refresh" content="30">', page)
        self.assertNotIn("http-equiv", fd.render({}))

    def test_collect_reads_logs_status_ledger_and_checkout(self):
        cache = {}
        data = fd.collect([self.work], [], [], self.root, NOW, live=True, family_cache=cache, proc=self.root / "proc",
                          runner=lambda argv: (1, "no docker"))
        self.assertEqual((data["tiles"]["span"]["attempted"], data["tiles"]["day"]["accepted"]), (2, 1))
        self.assertEqual(data["overall"]["typed"], 1)
        self.assertEqual([t["address"] for t in data["slots"]["tasks"]], ["00a00030"])
        self.assertNotIn("worktree", data["slots"]["tasks"][0])  # paths stay out of the page
        self.assertEqual(data["sources"], [{"label": "run", "role": "production", "records": 2, "ledger": 0,
                                            "status": True, "attempted": 2, "accepted": 1, "first": NOW - 1800,
                                            "last": NOW - 1200, "accepted_per_hour": 6.0}])
        self.assertEqual(data["cost"]["total"]["runs"], 2)
        self.assertIn("rows", cache)
        self.assertEqual(json.loads(json.dumps(data)), data)
        quiet = fd.collect([self.work], [], [], self.root, NOW, live=False)
        self.assertEqual((quiet["ram"].get("total_gb"), quiet["ram"]["docker_note"]), (None, "not measured (--no-live)"))
        (self.root / "proc").mkdir()
        (self.root / "proc" / "meminfo").write_text("MemTotal: 1048576 kB\nMemAvailable: 524288 kB\n",
                                                    encoding="utf-8")
        live = fd.collect([self.work], [], [], self.root, NOW, live=True, family_cache={"rows": None, "at": NOW},
                          proc=self.root / "proc", runner=lambda argv: (1, ""))
        self.assertEqual((live["ram"]["total_gb"], live["families"]), (1.0, None))

    def test_the_headline_counts_production_runs_and_every_run_is_listed_with_its_role(self):
        trial = self.root / "try" / "work"
        trial.mkdir(parents=True)
        lines = [task("00b00010", started=NOW - 900, wall=300), task("00b00020", started=NOW - 800, wall=300)]
        (trial / "worker-log.jsonl").write_text("".join(json.dumps(l) + "\n" for l in lines), encoding="utf-8")
        gone = self.root / "cleaned" / "work"  # a run whose directory is gone still has its row
        data = fd.collect([self.work, trial, gone], [], [], self.root, NOW, live=False,
                          roles={trial: "trial", gone: "benchmark"})
        self.assertEqual((data["tiles"]["span"]["attempted"], data["tiles"]["day"]["accepted"]), (2, 1))
        self.assertEqual(sum(r["tries"] for r in data["models"]), 4)  # routes count every run
        self.assertEqual(data["cost"]["per_accepted"]["accepted"], 3)
        self.assertEqual([(s["label"], s["role"], s["accepted"], s["accepted_per_hour"]) for s in data["sources"]],
                         [("run", "production", 1, 6.0), ("try", "trial", 2, 18.0), ("cleaned", "benchmark", 0, None)])
        self.assertEqual(fd.demo(NOW)["sources"][1]["role"], "trial")

    def test_an_unreadable_checkout_is_counted_again_on_the_next_build(self):
        cache = {}
        counted = iter([None, ([{"family": "x", "typed": 1, "remaining": 2}], {"00a00010"})])
        with mock.patch.object(fd, "families", side_effect=lambda repo: next(counted)), \
                mock.patch.object(fd, "function_names", return_value={}):
            first = fd.collect([self.work], [], [], self.root, NOW, live=False, family_cache=cache)
            self.assertEqual((first["families"], cache), (None, {}))  # nothing kept
            second = fd.collect([self.work], [], [], self.root, NOW + 1, live=False, family_cache=cache)
            third = fd.collect([self.work], [], [], self.root, NOW + 2, live=False, family_cache=cache)  # cached
        self.assertEqual(second["families"], [{"family": "x", "typed": 1, "remaining": 2, "accepted": 0}])
        self.assertEqual((third["families"], cache["typed"], cache["at"]), (second["families"], {"00a00010"}, NOW + 1))
        self.assertEqual([e["pending"] for e in second["replay"]["events"]], [False])  # 00a00010 is typed: merged

    def test_the_replay_plays_only_what_its_clock_reached_and_counts_down_unmerged_ports(self):
        text = fd.TEMPLATE.read_text(encoding="utf-8")
        tooltip = re.search(r"const landedHere = (.*);", text).group(1)
        self.assertIn("e.t <= clockAt", tooltip)  # a bar's tooltip lists only the ports already played
        self.assertEqual(text.count("e.pending !== false"), 2)  # the countdown and the race stamp

    def test_the_command_builds_a_page(self):
        out_path = self.root / "out" / "page.html"
        out = io.StringIO()
        code = fd.main(["build", "--work", str(self.work), "--repo", str(self.root), "--no-live", "--now", str(NOW),
                        "--out", str(out_path)], out=out)
        self.assertEqual(code, 0)
        self.assertEqual(json.loads(out.getvalue())["out"], str(out_path))
        self.assertIn("Porting factory", out_path.read_text(encoding="utf-8"))
        with mock.patch.object(fd, "collect", side_effect=OSError("disk")):
            self.assertEqual(fd.main(["build", "--work", str(self.work), "--out", str(out_path)], out=out), 2)

    def registry(self):
        """The runs these tests register: self.work, and a benchmark log."""
        registry = self.root / "state" / "runs.jsonl"
        bench = self.root / "bench" / "bench-log.jsonl"
        bench.parent.mkdir()
        bench.write_text(json.dumps({"label": "L", "correct": 1, "attempted": 2}) + "\n", encoding="utf-8")
        factory_registry.register("work", self.work, "test", registry)
        factory_registry.register("bench-log", bench, "test", registry)
        return registry, bench

    def page_data(self, text):
        return json.loads(re.search(r'<script id="data" type="application/json">(.*?)</script>', text, re.S).group(1))

    def test_without_work_the_page_reads_the_run_registry(self):
        registry, bench = self.registry()
        args = fd.parser().parse_args(["build", "--registry", str(registry), "--out", "x"])
        self.assertEqual(fd.inputs(args), ([(self.work, "trial")], [bench]))
        extra = self.root / "extra.jsonl"
        args = fd.parser().parse_args(["build", "--registry", str(registry), "--bench-log", str(extra),
                                       "--bench-log", str(bench), "--out", "x"])
        self.assertEqual(fd.inputs(args), ([(self.work, "trial")], [bench, extra]))  # given logs join, once
        args = fd.parser().parse_args(["build", "--registry", str(registry), "--work", str(self.root), "--out", "x"])
        self.assertEqual(fd.inputs(args), ([(self.root, "production")], []))  # explicit: no registry
        with mock.patch.dict(os.environ, {"NV_FACTORY_STATE": str(registry.parent)}):  # the default registry
            out_path, out = self.root / "out" / "page.html", io.StringIO()
            code = fd.main(["build", "--repo", str(self.root), "--no-live", "--now", str(NOW), "--out", str(out_path)],
                           out=out)
        self.assertEqual((code, json.loads(out.getvalue())["work"]), (0, [{"path": str(self.work), "role": "trial"}]))
        data = self.page_data(out_path.read_text(encoding="utf-8"))
        self.assertEqual(([s["label"] for s in data["sources"]], [b["label"] for b in data["bench"]]), (["run"], ["L"]))
        empty = self.root / "empty" / "runs.jsonl"  # no run registered yet: a page with no source, not an error
        self.assertEqual(fd.main(["build", "--registry", str(empty), "--no-live", "--out", str(out_path)],
                                 out=io.StringIO()), 0)
        self.assertEqual(self.page_data(out_path.read_text(encoding="utf-8"))["sources"], [])

    def test_a_snapshot_writes_the_registered_runs_page_atomically(self):
        registry, _ = self.registry()
        out_path = self.root / "public" / "factory.html"
        code = fd.main(["snapshot", "--registry", str(registry), "--repo", str(self.root), "--no-live", "--now",
                        str(NOW), "--out", str(out_path)], out=io.StringIO())
        self.assertEqual(code, 0)
        self.assertEqual([s["label"] for s in self.page_data(out_path.read_text(encoding="utf-8"))["sources"]], ["run"])
        self.assertEqual([p.name for p in out_path.parent.iterdir()], ["factory.html"])  # no temporary file left
        with mock.patch("sys.stderr", new_callable=io.StringIO), self.assertRaises(SystemExit):
            fd.main(["snapshot", "--work", str(self.work), "--out", str(out_path)])  # a snapshot is the registry's
        before = out_path.read_text(encoding="utf-8")
        with mock.patch.object(fd.os, "replace", side_effect=OSError("read-only")), \
                mock.patch("sys.stderr", new_callable=io.StringIO) as err:
            self.assertEqual(fd.main(["snapshot", "--registry", str(registry), "--no-live", "--out", str(out_path)],
                                     out=io.StringIO()), 2)
        self.assertIn("read-only", err.getvalue())
        self.assertEqual((out_path.read_text(encoding="utf-8"), [p.name for p in out_path.parent.iterdir()]),
                         (before, ["factory.html"]))  # the old page stays whole

    def test_the_live_server_reads_the_registry_on_every_request(self):
        registry = self.root / "state" / "runs.jsonl"
        args = fd.parser().parse_args(["serve", "--registry", str(registry), "--repo", str(self.root), "--no-live",
                                       "--port", "0"])
        self.assertEqual(args.bind, "127.0.0.1")  # local by default
        server = fd.make_server(args)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        url = f"http://127.0.0.1:{server.server_address[1]}"
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))  # straight to the local server

        def page():
            with opener.open(url + "/", timeout=30) as response:
                self.assertEqual(response.headers["Cache-Control"], "no-store")
                return response.read().decode("utf-8")

        first = page()
        self.assertIn('<meta http-equiv="refresh" content="30">', first)
        self.assertEqual(self.page_data(first)["sources"], [])  # nothing registered yet
        factory_registry.register("work", self.work, "test", registry)  # a run starts: no restart needed
        self.assertEqual([s["label"] for s in self.page_data(page())["sources"]], ["run"])
        with opener.open(url + "/index.html", timeout=30) as response:
            self.assertEqual(response.status, 200)
        with self.assertRaises(urllib.error.HTTPError) as caught:
            opener.open(url + "/other", timeout=30)
        self.assertEqual(caught.exception.code, 404)
        caught.exception.close()
        with mock.patch.object(fd, "build", side_effect=RuntimeError("<checkout> gone")), \
                mock.patch("sys.stderr", new_callable=io.StringIO) as err, \
                self.assertRaises(urllib.error.HTTPError) as caught:
            opener.open(url + "/", timeout=30)
        body = caught.exception.read().decode("utf-8")
        caught.exception.close()
        self.assertEqual(caught.exception.code, 500)  # a whole error page, not a broken response
        self.assertIn("The progress page could not be built", body)
        self.assertIn("RuntimeError: &lt;checkout&gt; gone", body)  # escaped
        self.assertIn('http-equiv="refresh"', body)  # it tries again
        self.assertIn("could not be built", err.getvalue())
        self.assertEqual([s["label"] for s in self.page_data(page())["sources"]], ["run"])  # and recovers

    def test_the_script_runs_as_a_command(self):
        done = subprocess.run([sys.executable, "-I", str(HERE.parent / "factory_dashboard.py"), "build", "--work",
                               str(self.work), "--repo", str(self.root), "--no-live", "--out",
                               str(self.root / "p.html")], capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertGreater((self.root / "p.html").stat().st_size, 10_000)


if __name__ == "__main__":
    unittest.main()
