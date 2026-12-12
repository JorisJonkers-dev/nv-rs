# SPDX-License-Identifier: GPL-3.0-only
"""Tests of the cost ledger and its price table (scripts/fork/cost_ledger.py, scripts/fork/model-prices.json).

Run: python3 -I -m unittest discover -s scripts/fork/tests -p test_cost_ledger.py
Synthetic prices and runs; the real table is only checked for its shape.
"""
import io
import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import cost_ledger as cl

PRICES = {"version": "2026-01-01", "allowance_clients": ["claude"],
          "models": {"deep-flash": {"input": 1.0, "cached": 0.1, "output": 4.0, "aliases": ["deep-flash-1017"]},
                     "plain": {"input": 2.0, "output": 2.0}}}
MILLION = {"input": 1_000_000, "cached": 0, "output": 1_000_000}


class Prices(unittest.TestCase):
    def test_a_model_is_found_by_its_key_an_alias_or_a_route_prefixed_free_or_dotted_spelling(self):
        for name in ("deep-flash", "free/deep.flash", "opencode/deep-flash-free", "DEEP_FLASH", "deep-flash-1017"):
            self.assertEqual(cl.price_for(name, PRICES)[0], "deep-flash", name)
        self.assertIsNone(cl.price_for("unknown-model", PRICES))
        self.assertIsNone(cl.price_for(None, PRICES))

    def test_the_estimate_prices_uncached_input_cached_input_and_output_apart(self):
        self.assertEqual(cl.estimate("deep-flash", MILLION, PRICES), 5.0)
        half = {"input": 1_000_000, "cached": 500_000, "output": 0}
        self.assertEqual(cl.estimate("deep-flash", half, PRICES), 0.55)
        self.assertEqual(cl.estimate("deep-flash", {"input": 10, "cached": 50, "output": 0}, PRICES), 0.000001)
        # no cached price: cached input at the input price; no cached count: nothing cached
        self.assertEqual(cl.estimate("plain", {"input": 500_000, "cached": 500_000, "output": 0}, PRICES), 1.0)
        self.assertEqual(cl.estimate("deep-flash", {"input": 1_000_000, "output": 0}, PRICES), 1.0)

    def test_unknown_tokens_or_an_unpriced_model_is_unknown_never_zero(self):
        for tokens in (None, "many", {}, {"input": 5}, {"input": True, "output": 1}, {"input": -1, "output": 1},
                       {"input": 5, "output": 1, "cached": "lots"}, {"input": 5, "output": 1, "cached": -3}):
            self.assertIsNone(cl.estimate("deep-flash", tokens, PRICES), tokens)
            self.assertIsNone(cl.tokens_of(tokens), tokens)  # a bad cached count makes the record unknown, not 0
        self.assertIsNone(cl.estimate("unknown", MILLION, PRICES))

    def test_the_repository_table_is_versioned_marked_estimated_and_names_a_source_for_every_price(self):
        table = cl.load_prices()
        self.assertTrue(table["estimated"])
        self.assertRegex(table["version"], r"^\d{4}-\d{2}-\d{2}$")
        for name, entry in table["models"].items():
            self.assertEqual(name, cl.normal(name))
            self.assertGreater(entry["input"], 0, name)
            self.assertGreater(entry["output"], 0, name)
            self.assertGreaterEqual(entry["cached"], 0, name)
            self.assertRegex(entry["source"], r"\d{4}-\d{2}-\d{2}", name)
        # the Anthropic cache reads are the documented multiples: 0.1x on Haiku 5.5, 0.05x on Sonnet and Opus 5.5
        for name, ratio in (("claude-haiku-5-5", 0.1), ("claude-sonnet-5-5", 0.05), ("claude-opus-5-5", 0.05)):
            entry = table["models"][name]
            self.assertAlmostEqual(entry["cached"], entry["input"] * ratio)
            self.assertIn(f"{ratio}x", entry["source"])
        for model in ("deepseek-v4.1-flash", "free/deepseek-v4.1-flash", "glm-5.3-flash", "claude-haiku-5-5"):
            self.assertIsNotNone(cl.price_for(model, table), model)

    def test_a_table_without_models_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "p.json"
            path.write_text("[]", encoding="utf-8")
            with self.assertRaises(ValueError):
                cl.load_prices(path)


class Ledger(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.path = Path(self.tmp.name) / "deep" / "ledger.jsonl"

    def test_a_line_keeps_the_route_and_what_it_reported_and_adds_the_estimate(self):
        run = {"model": "free/deep-flash", "client": "pi", "cost_class": "subsidised", "class": "ok", "seconds": 12,
               "cost_usd": 0, "tokens": MILLION}
        line = cl.entry("implement", "00a00020", run, PRICES, at=5.0, attempt=2)
        self.assertEqual((line["cost_usd"], line["estimated_usd"], line["price_version"], line["allowance"]),
                         (0.0, 5.0, "2026-01-01", False))  # a reported 0 stays 0 beside its estimate
        self.assertEqual((line["at"], line["attempt"], line["seconds"], line["cost_class"]), (5.0, 2, 12.0, "subsidised"))
        bare = cl.entry("review", "nv-rs#1", {"client": "claude", "model": "x"}, PRICES)
        self.assertEqual((bare["cost_usd"], bare["tokens"], bare["estimated_usd"], bare["allowance"], bare["cost_class"]),
                         (None, None, None, True, None))  # an unsaid cost class is unknown, never free
        self.assertNotIn("attempt", bare)
        with self.assertRaises(ValueError):
            cl.entry("lunch", "x", {}, PRICES)

    def test_the_lines_are_on_disk_before_the_lock_is_released(self):
        seen = []
        real = cl.fcntl.flock

        def flock(handle, op):
            if op == cl.fcntl.LOCK_UN:
                seen.append(self.path.read_text(encoding="utf-8"))
            real(handle, op)

        with mock.patch.object(cl.fcntl, "flock", side_effect=flock):
            cl.append(self.path, [{"a": 1}])
        self.assertEqual(seen, ['{"a": 1}\n'])

    def test_lines_are_appended_and_read_back_skipping_what_is_not_a_line(self):
        cl.append(self.path, [])
        self.assertFalse(self.path.exists())
        cl.append(self.path, [{"a": 1}])
        with open(self.path, "a", encoding="utf-8") as out:
            out.write("not json\n[1]\n")
        cl.append(self.path, [{"a": 2}])
        self.assertEqual(cl.read(self.path), [{"a": 1}, {"a": 2}])
        self.assertEqual(cl.read(self.path.with_name("none")), [])

    def test_the_summary_sums_known_costs_and_counts_unknown_tokens(self):
        lines = [cl.entry("implement", "a", {"client": "pi", "model": "deep-flash", "tokens": MILLION, "seconds": 2,
                                             "cost_usd": 0.0}, PRICES),
                 cl.entry("implement", "b", {"client": "pi", "model": "deep-flash", "seconds": 4}, PRICES),
                 cl.entry("review", "c", {"model": "q"}, PRICES)]
        out = cl.summary(lines)
        self.assertEqual(out["pi:deep-flash"], {"runs": 2, "cost_usd": 0.0, "estimated_usd": 5.0, "unknown_tokens": 1,
                                                "median_seconds": 3.0})
        self.assertEqual(out["?:q"]["cost_usd"], None)
        self.assertIsNone(out["?:q"]["median_seconds"])


class Cli(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.prices = self.root / "prices.json"
        self.prices.write_text(json.dumps(PRICES), encoding="utf-8")

    def test_an_infinite_or_nan_token_count_is_unknown_never_an_error(self):
        for bad in (float("inf"), float("-inf"), float("nan")):
            for key in ("input", "cached", "output"):
                tokens = {"input": 5, "output": 1, key: bad}
                self.assertIsNone(cl.count(bad))
                self.assertIsNone(cl.tokens_of(tokens), tokens)
                self.assertIsNone(cl.estimate("deep-flash", tokens, PRICES), tokens)
                self.assertIsNone(cl.entry("implement", "a", {"model": "deep-flash", "tokens": tokens},
                                           PRICES)["tokens"])
        self.assertEqual(cl.count(7.9), 7)
        huge = 10 ** 400  # an int too large for a float: kept, never an OverflowError that drops the line
        self.assertEqual(cl.count(huge), huge)
        self.assertEqual(cl.tokens_of({"input": huge, "output": 1})["input"], huge)
        line = cl.entry("implement", "a", {"model": "plain", "tokens": {"input": huge, "output": 1}}, PRICES)
        self.assertEqual(line["tokens"]["input"], huge)
        self.assertIsNone(line["estimated_usd"])  # too large to price: unknown

    def main(self, *argv):
        out = io.StringIO()
        return cl.main(list(argv), out=out, prices_path=self.prices), out.getvalue()

    def test_a_review_run_is_added_from_its_gateway_result(self):
        result = self.root / "result.json"
        result.write_text(json.dumps({"status": "ok", "client": "pi", "model": "deep-flash", "cost_usd": 0.01,
                                      "tokens": MILLION}), encoding="utf-8")
        ledger = self.root / "ledger.jsonl"
        code, out = self.main("add", "--ledger", str(ledger), "--purpose", "review", "--subject", "nv-rs#7",
                              "--result", str(result), "--seconds", "30", "--cost-class", "subsidised")
        self.assertEqual(code, 0)
        line = cl.read(ledger)[0]
        self.assertEqual(json.loads(out), line)
        self.assertEqual((line["purpose"], line["subject"], line["class"], line["seconds"], line["estimated_usd"]),
                         ("review", "nv-rs#7", "ok", 30.0, 5.0))
        result.write_text(json.dumps({"status": "failed"}), encoding="utf-8")
        self.main("add", "--ledger", str(ledger), "--purpose", "review", "--subject", "x", "--result", str(result),
                  "--model", "plain", "--client", "c", "--class", "model-error")
        self.assertEqual((cl.read(ledger)[1]["class"], cl.read(ledger)[1]["model"]), ("model-error", "plain"))
        result.write_text("[]", encoding="utf-8")
        self.assertEqual(self.main("add", "--ledger", str(ledger), "--purpose", "review", "--subject", "x",
                                   "--result", str(result))[0], 2)

    def test_estimate_and_summary(self):
        code, out = self.main("estimate", "deep-flash", "--input", "1000000", "--output", "1000000")
        self.assertEqual((code, json.loads(out)["estimated_usd"]), (0, 5.0))
        self.assertEqual(self.main("estimate", "nothing", "--input", "1", "--output", "1")[0], 1)
        ledger = self.root / "l.jsonl"
        cl.append(ledger, [cl.entry("implement", "a", {"client": "c", "model": "plain"}, PRICES)])
        code, out = self.main("summary", "--ledger", str(ledger))
        self.assertEqual(json.loads(out)["c:plain"]["runs"], 1)

    def test_a_count_too_large_to_price_is_an_error_line_not_a_traceback(self):
        with mock.patch("sys.stderr", new_callable=io.StringIO) as err:
            code, _ = self.main("estimate", "deep-flash", "--input", "1" + "0" * 400, "--output", "0")
        self.assertEqual(code, 2)
        self.assertIn("cost_ledger:", err.getvalue())

    def test_the_script_runs_as_a_command(self):
        done = subprocess.run([sys.executable, "-I", str(HERE.parent / "cost_ledger.py"), "estimate",
                               "claude-haiku-5-5", "--input", "0", "--output", "0"], capture_output=True, text=True,
                              check=False)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertTrue(re.search(r'"estimated_usd": 0\.0', done.stdout))


if __name__ == "__main__":
    unittest.main()
