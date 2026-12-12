# SPDX-License-Identifier: GPL-3.0-only
"""Tests of the factory's model pool (scripts/fork/model_pool.py).

Run: python3 -I -m unittest discover -s scripts/fork/tests -v
The gateway is a stand-in and the clock is fake: no model, no network.
"""
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import model_pool

LIMITED = {"status": "failed", "reason": "rate-limited", "tokens": {"input": 0, "output": 0},
           "failure": {"kind": "harness-error", "reason": "the client reported: 429: {\"message\":\"RateLimitError\"}"}}
QUOTA = {"status": "failed", "reason": "rate-limited",
         "failure": {"kind": "harness-error", "reason": "the client reported: Free usage limit reached."}}
UNAVAILABLE_5XX = {"status": "failed", "reason": "client-error",
                   "failure": {"kind": "harness-error", "reason": "the client reported: 503: {\"message\":\"down\"}"}}
NO_DEPLOYMENT = {"status": "failed", "reason": "client-error",
                 "failure": {"kind": "harness-error", "reason": "429: No deployments available for selected model"}}
PAYMENT = {"status": "failed", "message": "HTTP 402 Payment Required"}
STREAMED_TIMEOUT = {"status": "failed", "reason": "time-limit", "tokens": {"input": 900, "output": 4000}}
SILENT_HANG = {"status": "failed", "reason": "stalled", "tokens": {"input": 900, "output": 0}}
CHECK_FAILED = {"status": "failed", "reason": "check-failed",
                "failure": {"reason": "check exited 1: crates/engine-typed/src/a.rs:503: error"}}
OK = {"status": "ok", "worktree": "/w", "tokens": {"output": 10}}


class Clock:
    def __init__(self, now=1000.0):
        self.now = now

    def __call__(self):
        return self.now


class Gateway:
    """Answers each run with the next of `answers` (a dict result, 'kill' for a timeout, or raw text)."""

    def __init__(self, *answers, clock=None, seconds=5.0):
        self.answers, self.calls, self.requests = list(answers), [], []
        self.clock, self.seconds = clock, seconds

    def __call__(self, argv, timeout):
        self.calls.append((argv, timeout))
        self.requests.append(json.loads(Path(argv[-1]).read_text(encoding="utf-8")))
        if self.clock:
            self.clock.now += self.seconds
        answer = self.answers.pop(0)
        if answer == "kill":
            return -9, "", True
        return 0, answer if isinstance(answer, str) else json.dumps(answer), False


POOL = [{"client": "pi-free", "model": "free/a", "family": "fa"},
        {"client": "pi-free", "model": "free/b", "family": "fb"},
        {"client": "opencode", "model": "free/c", "family": "fc"}]


PAID = [{"client": "pi-vibe", "model": "ds-flash", "family": "ds", "cost_class": "subsidised"},
        {"client": "pi-go", "model": "ds-flash", "family": "ds", "cost_class": "subsidised"}]


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        self.clock = Clock()
        self.health = model_pool.Health(self.dir / "health.json", self.clock)


class Classify(unittest.TestCase):
    def test_every_provider_refusal_is_unavailable(self):
        for result in (LIMITED, QUOTA, UNAVAILABLE_5XX, NO_DEPLOYMENT, PAYMENT, SILENT_HANG):
            self.assertEqual(model_pool.classify(result)[0], "model-unavailable", result)

    def test_a_provider_connection_that_drops_mid_stream_is_unavailable(self):
        dropped = {"status": "failed", "failure": {"reason": (
            "client-error the client reported: litellm.APIConnectionError: APIConnectionError: OpenAIException - "
            "Streaming failed")}}
        self.assertEqual(model_pool.classify(dropped)[0], "model-unavailable")
        reset = {"status": "failed", "failure": {"reason": "client-error: Connection reset by peer"}}
        self.assertEqual(model_pool.classify(reset)[0], "model-unavailable")

    def test_a_run_that_streamed_past_the_limit_is_a_timeout(self):
        self.assertEqual(model_pool.classify(STREAMED_TIMEOUT)[0], "model-timeout")

    def test_a_line_number_in_a_check_failure_is_no_status(self):
        self.assertEqual(model_pool.classify(CHECK_FAILED)[0], "model-error")

    def test_ok_and_other_failures(self):
        self.assertEqual(model_pool.classify(OK), ("ok", ""))
        self.assertEqual(model_pool.classify({"status": "failed"}), ("model-error", "failed"))
        self.assertEqual(model_pool.classify({"status": "failed", "failure": "plain text"}), ("model-error", "plain text"))
        self.assertFalse(model_pool.streamed({"tokens": "none"}))


class HealthTable(Base):
    def test_backoff_doubles_per_strike_up_to_the_cap_and_success_resets(self):
        until = [self.health.park("free/a") - self.clock.now for _ in range(9)]
        self.assertEqual(until[:4], [300, 600, 1200, 1800])
        self.assertEqual(until[-1], model_pool.BACKOFF_CAP)
        self.health.clear("free/a")
        self.assertEqual(self.health.park("free/a") - self.clock.now, 300)

    def test_a_longer_back_in_hint_wins_and_a_timeout_parks_briefly(self):
        self.assertEqual(self.health.park("free/a", reason="limited; back in 20021s") - self.clock.now, 20021)
        self.assertEqual(self.health.park("free/b", "model-timeout") - self.clock.now, model_pool.TIMEOUT_PARK)

    def test_a_route_parked_without_a_time_is_tried_again_within_the_cap_however_many_strikes(self):
        reason = ("No deployments available for selected model, Try again in a moment: free limits [limiter refusal, "
                  "no provider was called]")
        waits = [self.health.park("free/deepseek", reason=reason) - self.clock.now for _ in range(12)]
        self.assertEqual(max(waits), model_pool.BACKOFF_CAP)
        self.assertLessEqual(model_pool.BACKOFF_CAP, 1800)  # the free route is probed again at least every half hour

    def test_every_form_of_a_providers_time_is_followed(self):
        forms = {"rate limited, try again in 2 minutes": 120, "Retry-After: 90": 90, "retry after 45 seconds": 60,
                 "quota: try again in 3h": 3 * 3600, "back in 75s": 75, "Try again in 400 sec": 400}
        for reason, seconds in forms.items():
            self.assertEqual(self.health.park("free/x", reason=reason) - self.clock.now, seconds, reason)
        self.assertIsNone(model_pool.back_in("try again in a moment"))

    def test_days_weeks_and_hours_are_read_as_such_and_a_providers_time_is_capped_at_a_day(self):
        cases = {"try again in 2 days": model_pool.HINT_CAP, "back in 1 week": model_pool.HINT_CAP,
                 "retry after 3 hrs": 3 * 3600, "try again in 1 hr": 3600, "try again in 5 mins": 300,
                 "Retry-After: 30, then": 30, "back in 26h": model_pool.HINT_CAP, "try again in 1d": model_pool.HINT_CAP}
        for reason, seconds in cases.items():
            self.assertEqual(model_pool.back_in(reason), seconds, reason)
        self.assertEqual(model_pool.HINT_CAP, 24 * 3600)
        self.assertIsNone(model_pool.back_in("try again in 2 dayz"))  # an unknown word after the number: no time
        self.assertIsNone(model_pool.back_in("back in 5x"))

    def test_a_short_back_in_hint_is_followed_however_many_strikes(self):
        # the free limiter answers "back in 38s" without calling a provider: hours of doubling parked the whole pool
        for _ in range(6):
            self.health.park("free/a")
        reason = "free limits [limiter refusal, no provider was called]: ... the first is back in 38s"
        self.assertEqual(self.health.park("free/a", reason=reason) - self.clock.now, model_pool.HINT_FLOOR)
        self.assertEqual(self.health.park("free/b", reason="back in 900s") - self.clock.now, 900)

    def test_a_restart_remembers_parked_models_and_they_come_back(self):
        self.health.park("free/a")
        again = model_pool.Health(self.health.path, self.clock)
        self.assertIn("free/a", again.parked())
        self.clock.now += 301
        self.assertEqual(again.parked(), {})

    def test_a_missing_or_corrupt_table_is_empty(self):
        self.assertEqual(self.health.load(), {})
        for text in ("{not json", "[1, 2]", json.dumps({"x": {"until": "soon"}, "y": True})):
            self.health.path.write_text(text, encoding="utf-8")
            self.assertEqual(self.health.load(), {}, text)

    def test_the_older_table_of_numbers_is_read(self):
        self.health.path.write_text(json.dumps({"free/a": 5000.0}), encoding="utf-8")
        self.assertEqual(self.health.parked(), {"free/a": 5000.0})
        self.assertEqual(self.health.park("free/a") - self.clock.now, 600)  # its one strike counts

    def test_the_write_is_atomic_and_leaves_no_temporary_file(self):
        self.health.park("free/a")
        with mock.patch.object(model_pool.os, "replace", side_effect=OSError("disk full")), \
                self.assertRaises(OSError):
            self.health.park("free/b")
        self.assertEqual(list(self.health.parked()), ["free/a"])  # the table is the old one, never half written
        self.assertEqual(sorted(p.name for p in self.dir.iterdir()), ["health.json", "health.json.lock"])

    def test_a_park_waits_for_the_tables_lock_so_no_update_is_lost(self):
        import fcntl
        import threading
        self.health.park("free/a")
        self.health.path.with_name(self.health.path.name + ".lock").touch()
        with open(self.health.path.with_name(self.health.path.name + ".lock"), "a") as held:
            fcntl.flock(held, fcntl.LOCK_EX)  # another process is between its read and its write
            worker = threading.Thread(target=self.health.park, args=("free/b",))
            worker.start()
            worker.join(0.3)
            self.assertTrue(worker.is_alive())
            self.assertEqual(list(self.health.load()), ["free/a"])
            self.health.save({**self.health.load(), "free/c": {"until": 9e9, "strikes": 1}})
            fcntl.flock(held, fcntl.LOCK_UN)
        worker.join(5)
        self.assertEqual(sorted(self.health.load()), ["free/a", "free/b", "free/c"])  # free/c was not overwritten

    def test_clear_one_none_or_all(self):
        self.health.park("free/a")
        self.health.park("free/b")
        self.health.clear("free/zzz")
        self.health.clear("free/a")
        self.assertEqual(list(self.health.parked()), ["free/b"])
        self.health.clear()
        self.assertEqual(self.health.load(), {})


class RunPool(Base):
    def run_pool(self, gateway, request=None, **kw):
        return model_pool.run_pool(POOL, request or {"workflow": "w", "prompt": "p", "mode": "write"},
                                   self.health, runner=gateway, **kw)

    def test_a_limited_model_is_parked_and_the_next_one_runs_never_the_same_again(self):
        gateway = Gateway(LIMITED, OK, clock=self.clock)
        code, record = self.run_pool(gateway)
        self.assertEqual(code, 0)
        self.assertEqual([r["model"] for r in gateway.requests], ["free/a", "free/b"])
        self.assertEqual([t["class"] for t in record["tries"]], ["model-unavailable", "ok"])
        self.assertEqual(record["model"], "free/b")
        self.assertIn("free/a", self.health.parked())
        # the next run skips the parked model: it is not retried in place
        gateway = Gateway(OK)
        self.assertEqual(self.run_pool(gateway)[1]["skipped"], ["free/a"])
        self.assertEqual([r["model"] for r in gateway.requests], ["free/b"])

    def test_a_write_run_that_changes_nothing_parks_the_model_and_the_next_one_runs(self):
        # a free model answered ok in 17 s with its tool calls as plain text and staged nothing, three times running
        nothing = {"status": "ok", "summary": "<tool_call>read</tool_call>", "staged_files": []}
        changed = {"status": "ok", "summary": "ported", "staged_files": ["crates/engine-typed/src/a.rs"]}
        self.assertEqual(model_pool.classify(nothing, "write")[0], "model-no-change")
        self.assertEqual(model_pool.classify(nothing, "read-only")[0], "ok")  # a review stages nothing by design
        gateway = Gateway(nothing, changed, clock=self.clock)
        code, record = self.run_pool(gateway)
        self.assertEqual((code, [t["class"] for t in record["tries"]]), (0, ["model-no-change", "ok"]))
        self.assertIn("free/a", self.health.parked())
        self.assertEqual(self.health.load()["free/a"]["class"], "model-no-change")
        code, record = self.run_pool(Gateway(nothing, nothing))  # free/a is parked: free/b and free/c answer
        self.assertEqual((code, record["class"]), (1, "model-no-change"))  # nobody left who changes anything
        self.assertEqual(sorted(self.health.parked()), ["free/a", "free/b", "free/c"])

    def test_a_model_that_changed_nothing_counts_whichever_model_was_tried_last(self):
        nothing = {"status": "ok", "summary": "done", "staged_files": []}
        for answers in ((nothing, LIMITED, LIMITED), (LIMITED, nothing, LIMITED), (LIMITED, LIMITED, nothing)):
            self.health.clear()
            code, record = self.run_pool(Gateway(*answers))
            self.assertEqual((code, record["class"]), (1, "model-no-change"), answers)

    def test_every_try_runs_under_a_workflow_name_of_its_own(self):
        # the gateway refuses a run that joins a workflow which already ended: a reused name came back empty
        gateway = Gateway(LIMITED, OK, clock=self.clock)
        self.run_pool(gateway, request={"workflow": "porting-x", "prompt": "p", "mode": "write"})
        names = [r["workflow"] for r in gateway.requests]
        self.assertEqual(len(set(names)), 2)
        self.assertTrue(all(n.startswith("porting-x-") for n in names))
        self.assertTrue(all(len(n) <= 80 for n in names + [model_pool.unique("y" * 200)]))

    def test_a_run_refused_for_an_ended_workflow_is_infra_and_parks_nothing(self):
        ended = {"status": "error", "code": "workflow-ended",
                 "message": "workflow w has ended: a run may not join it, so start a new workflow"}
        self.assertEqual(model_pool.classify(ended)[0], "infra")
        code, record = self.run_pool(Gateway(ended))
        self.assertEqual((code, record["class"]), (4, "infra"))
        self.assertEqual(self.health.parked(), {})

    def test_the_request_gets_the_model_and_never_escalates(self):
        gateway = Gateway(OK)
        self.run_pool(gateway, timeout=600)
        sent = gateway.requests[0]
        self.assertEqual((sent["client"], sent["model"], sent["escalate"], sent["time_limit_s"]),
                         ("pi-free", "free/a", False, 600))
        self.assertEqual(gateway.calls[0][1], 600 + model_pool.GRACE)
        with self.assertRaises(ValueError):
            self.run_pool(Gateway(OK), {"escalate": True})

    def test_a_timeout_is_a_model_failure_that_parks_and_ends_the_run(self):
        code, record = self.run_pool(Gateway(STREAMED_TIMEOUT))
        self.assertEqual((code, record["class"]), (1, "model-timeout"))
        self.assertEqual(self.health.load()["free/a"]["class"], "model-timeout")
        code, record = self.run_pool(Gateway("kill"))
        self.assertEqual((code, record["class"], record["model"]), (1, "model-timeout", "free/b"))

    def test_another_model_error_ends_the_run_and_parks_nothing(self):
        code, record = self.run_pool(Gateway("garbage"))
        self.assertEqual((code, record["class"]), (1, "model-error"))
        self.assertEqual(record["result"]["code"], "unparsable")
        self.assertEqual(self.health.load(), {})
        self.assertEqual(self.run_pool(Gateway("[1]"))[1]["result"]["code"], "unparsable")

    def test_every_model_unavailable_exits_3_and_excluded_families_are_skipped(self):
        code, record = self.run_pool(Gateway(QUOTA, UNAVAILABLE_5XX), exclude=("fa",))
        self.assertEqual(code, 3)
        self.assertEqual([t["model"] for t in record["tries"]], ["free/b", "free/c"])
        code, record = self.run_pool(Gateway(), exclude=("fa",))  # all parked or excluded: nothing to run
        self.assertEqual((code, record["class"], record["tries"]), (3, "model-unavailable", []))

    def test_two_routes_of_one_subsidised_model_are_parked_apart(self):
        self.assertEqual([model_pool.key(e) for e in [*PAID, POOL[0]]], ["pi-vibe:ds-flash", "pi-go:ds-flash", "free/a"])
        gateway = Gateway(LIMITED, OK)
        code, record = model_pool.run_pool(PAID, {"workflow": "w"}, self.health, runner=gateway)
        self.assertEqual(code, 0)
        self.assertEqual([(r["client"], r["model"]) for r in gateway.requests],
                         [("pi-vibe", "ds-flash"), ("pi-go", "ds-flash")])
        self.assertEqual(set(self.health.parked()), {"pi-vibe:ds-flash"})
        self.assertEqual(record["client"], "pi-go")
        # the parked route is skipped by its key, the other route runs
        gateway = Gateway(OK)
        self.assertEqual(model_pool.run_pool(PAID, {"workflow": "w"}, self.health, runner=gateway)[1]["skipped"],
                         ["pi-vibe:ds-flash"])
        self.assertEqual([r["client"] for r in gateway.requests], ["pi-go"])

    def test_every_try_records_its_cost_and_tokens_and_the_record_sums_the_cost(self):
        tokens = {"input": 5, "output": 7, "cached": 1}
        gateway = Gateway({**LIMITED, "cost_usd": 0.25}, {**OK, "cost_usd": 0.5, "tokens": tokens})
        _, record = self.run_pool(gateway)
        self.assertEqual([(t["cost_usd"], t["tokens"]) for t in record["tries"]], [(0.25, LIMITED["tokens"]), (0.5, tokens)])
        self.assertEqual(record["cost_usd"], 0.75)
        # no cost, a flag that is no number, or a zero cost
        _, record = self.run_pool(Gateway({**OK, "cost_usd": True, "tokens": "many"}))
        self.assertEqual((record["cost_usd"], record["tries"][0]["cost_usd"], record["tries"][0]["tokens"]),
                         (None, None, None))
        _, record = self.run_pool(Gateway({**OK, "cost_usd": 0}))
        self.assertEqual(record["cost_usd"], 0.0)

    def test_every_try_records_its_route_cost_class_start_and_any_allowance_the_route_reports(self):
        gateway = Gateway({**OK, "cost_usd": 0.0, "allowance_usd": 0.02, "litellm_cost_usd": "n/a"})
        pool = [{"client": "pi", "model": "glm", "family": "zhipu", "cost_class": "subsidised"}]
        _, record = model_pool.run_pool(pool, {"mode": "write"}, self.health, runner=gateway)
        tried = record["tries"][0]
        self.assertEqual((tried["client"], tried["cost_class"], tried["allowance_usd"]), ("pi", "subsidised", 0.02))
        self.assertNotIn("litellm_cost_usd", tried)  # not a number: left out, never guessed
        self.assertIsInstance(tried["started"], float)
        # an entry that names no cost class is admitted as free, but its try never guesses one
        _, record = model_pool.run_pool([{"client": "c", "model": "m", "family": "f"}], {"mode": "write"}, self.health,
                                        runner=Gateway(OK))
        self.assertIsNone(record["tries"][0]["cost_class"])

    def test_a_success_clears_the_models_strikes(self):
        self.health.park("free/a")
        self.clock.now += 400
        self.run_pool(Gateway(OK))
        self.assertEqual(self.health.load(), {})


class Pool(Base):
    def write(self, data):
        path = self.dir / "pool.json"
        path.write_text(json.dumps(data), encoding="utf-8")
        return path

    def test_only_free_complete_entries_are_accepted(self):
        self.assertEqual(model_pool.load_pool(self.write(POOL), frozenset()), POOL)
        for bad in ([], {"a": 1}, ["x"], [{"client": "c", "model": "m"}],
                    [{**POOL[0], "escalate": True}], [{**POOL[0], "cost_class": "subsidised"}]):
            with self.assertRaises((ValueError, TypeError), msg=bad):
                model_pool.load_pool(self.write(bad), frozenset())

    def test_a_subsidised_entry_needs_its_model_allowed_by_name(self):
        pool = [PAID[0], POOL[0]]
        path = self.write(pool)
        self.assertEqual(model_pool.load_pool(path, frozenset({"ds-flash"})), pool)
        for allow in (frozenset(), frozenset({"other"})):
            with self.assertRaises(ValueError):
                model_pool.load_pool(path, allow)
        for bad in ({**PAID[0], "cost_class": "paid"}, {**PAID[0], "escalate": True}):
            with self.assertRaises(ValueError, msg=bad):
                model_pool.load_pool(self.write([bad]), frozenset({"ds-flash"}))
        with mock.patch.dict(os.environ, {model_pool.PAID_ENV: "x, ds-flash,,"}):
            self.assertEqual(model_pool.load_pool(self.write(pool)), pool)

    def test_the_opencode_harness_route_and_the_free_then_paid_route_are_never_in_a_pool(self):
        for client in ("pi-opencode-go", "pi-auto"):
            for entry in ({**POOL[0], "client": client}, {**PAID[0], "client": client}):
                with self.assertRaisesRegex(ValueError, f"never runs {client}"):
                    model_pool.check_pool([entry], frozenset({"ds-flash"}))
        flash = [{"client": "pi-free", "model": "free/deepseek-v4.1-flash", "family": "deepseek"},
                 {"client": "pi-vibe", "model": "deepseek-v4.1-flash", "family": "deepseek", "cost_class": "subsidised"}]
        self.assertEqual(model_pool.check_pool(flash, frozenset({"deepseek-v4.1-flash"})), flash)

    def test_the_allowlist_joins_the_flag_and_the_environment(self):
        self.assertEqual(model_pool.allowed_paid(["a"], {model_pool.PAID_ENV: "b, c ,"}), {"a", "b", "c"})
        self.assertEqual(model_pool.allowed_paid((), {}), frozenset())


class Cli(Base):
    def main(self, *argv, runner=None):
        out = io.StringIO()
        code = model_pool.main(list(argv), runner or Gateway(), out, self.clock)
        return code, out.getvalue()

    def test_run_writes_the_record_and_returns_the_exit_status(self):
        pool = self.dir / "pool.json"
        pool.write_text(json.dumps(POOL), encoding="utf-8")
        request = self.dir / "req.json"
        request.write_text(json.dumps({"workflow": "w"}), encoding="utf-8")
        result = self.dir / "out.json"
        code, text = self.main("run", "--pool", str(pool), "--request", str(request), "--state",
                               str(self.health.path), "--out", str(result), "--exclude-family", "fa",
                               runner=Gateway(OK))
        self.assertEqual(code, 0)
        self.assertEqual(json.loads(result.read_text(encoding="utf-8"))["model"], "free/b")
        self.assertEqual(json.loads(text)["class"], "ok")
        code, _ = self.main("run", "--pool", str(pool), "--request", str(request), "--state", str(self.health.path),
                            runner=Gateway(LIMITED, LIMITED, LIMITED))
        self.assertEqual(code, 3)
        pool.write_text(json.dumps(PAID[:1]), encoding="utf-8")
        with mock.patch.dict(os.environ, {model_pool.PAID_ENV: ""}):
            self.assertEqual(self.main("run", "--pool", str(pool), "--request", str(request), "--state",
                                       str(self.health.path), runner=Gateway(OK))[0], 2)
            code, text = self.main("run", "--pool", str(pool), "--request", str(request), "--state",
                                   str(self.health.path), "--allow-paid", "ds-flash", runner=Gateway(OK))
        self.assertEqual((code, json.loads(text)["client"]), (0, "pi-vibe"))

    def test_status_park_and_clear(self):
        state = ["--state", str(self.health.path)]
        self.assertEqual(self.main("park", "free/a", "--seconds", "60", *state)[0], 0)
        table = json.loads(self.main("status", *state)[1])
        self.assertEqual((table["free/a"]["parked"], table["free/a"]["back_in_s"]), (True, 60))
        self.assertEqual(self.main("clear", "free/a", *state)[0], 0)
        self.assertEqual(json.loads(self.main("status", *state)[1]), {})

    def test_usage_errors_exit_2(self):
        request = self.dir / "req.json"
        request.write_text("[1]", encoding="utf-8")
        self.assertEqual(self.main("run", "--pool", str(self.dir / "none.json"), "--request", str(request),
                                   "--state", str(self.health.path))[0], 2)
        pool = self.dir / "pool.json"
        pool.write_text(json.dumps(POOL), encoding="utf-8")
        self.assertEqual(self.main("run", "--pool", str(pool), "--request", str(request),
                                   "--state", str(self.health.path))[0], 2)

    def test_the_default_state_comes_from_the_environment(self):
        with mock.patch.dict(os.environ, {"NV_MODEL_HEALTH": str(self.dir / "h.json")}):
            self.assertEqual(model_pool.default_state(), self.dir / "h.json")
            self.assertEqual(self.main("status")[0], 0)
        with mock.patch.dict(os.environ, {"NV_MODEL_HEALTH": ""}):
            self.assertEqual(model_pool.default_state().name, "model-health.json")


class GatewayCommand(Base):
    def test_the_default_command_is_capped_and_overridable(self):
        with mock.patch.dict(os.environ, {"NV_MODEL_GATEWAY_CMD": ""}):
            self.assertEqual(model_pool.gateway_command(), ["capped", "3G", "model-gateway"])
        with mock.patch.dict(os.environ, {"NV_MODEL_GATEWAY_CMD": "env X=1 fake-gw"}):
            self.assertEqual(model_pool.gateway_command(), ["env", "X=1", "fake-gw"])

    def test_the_real_runner_reports_status_timeout_and_a_missing_program(self):
        self.assertEqual(model_pool.run_gateway([sys.executable, "-c", "print('{}')"], 30), (0, "{}\n", False))
        code, out, killed = model_pool.run_gateway(
            [sys.executable, "-c", "import sys,time; sys.stdout.write('part'); sys.stdout.flush(); time.sleep(30)"], 1)
        self.assertEqual((code, killed), (-9, True))
        self.assertIn(out, ("", "part"))
        code, out, killed = model_pool.run_gateway([str(self.dir / "no-such-gateway")], 5)
        self.assertEqual((code, json.loads(out)["code"], killed), (127, "gateway-missing", False))

    def test_the_command_line_end_to_end(self):
        fake = self.dir / "gw.py"
        fake.write_text("import json,sys\nprint(json.dumps({'status': 'ok'}))\n", encoding="utf-8")
        pool = self.dir / "pool.json"
        pool.write_text(json.dumps(POOL), encoding="utf-8")
        request = self.dir / "req.json"
        request.write_text("{}", encoding="utf-8")
        env = dict(os.environ, NV_MODEL_GATEWAY_CMD=f"{sys.executable} {fake}")
        done = subprocess.run([sys.executable, "-I", str(HERE.parent / "model_pool.py"), "run", "--pool", str(pool),
                               "--request", str(request), "--state", str(self.dir / "h.json")],
                              env=env, text=True, stdout=subprocess.PIPE, check=False)
        self.assertEqual((done.returncode, json.loads(done.stdout)["model"]), (0, "free/a"))


if __name__ == "__main__":
    unittest.main()
