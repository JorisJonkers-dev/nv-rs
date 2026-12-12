# SPDX-License-Identifier: GPL-3.0-only
"""Tests of the factory queue and verifier loop (scripts/fork/factory_queue.py).

Run: python3 -I -m unittest discover -s scripts/fork/tests -v
No cargo and no network: the gate and the family lab are scripted stand-ins; files live in temporary directories.
"""
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import factory_queue as fq

PASS = json.dumps({"family": "fx", "pass": True, "failures": [], "checks": []})
FAIL = json.dumps({"family": "fx", "pass": False, "checks": [], "failures": [
    {"rule": "typed-call-plain", "file": "crates/a.rs", "line": 7, "message": "plain call", "fix": "use typed_call!"},
    {"rule": "fmt", "file": "crates/b.rs", "line": 1, "message": "not formatted", "fix": "run rustfmt"}]})


FUZZ_SKIP = json.dumps({"family": "fx", "pass": True, "failures": [], "regression_cases": 0, "lab_exit": None,
                        "skipped": "the suite has no saved regression case"})
UNCOVERED = json.dumps({"family": "fx", "mode": "coverage", "pass": False, "checks": [], "failures": [
    {"rule": "coverage", "file": "crates/engine-typed/src/fx/mod.rs", "line": 12,
     "message": "changed executable lines 12-14: no test ran it", "fix": "add a differential case that reaches it"}]})
FUZZ_FAIL = json.dumps({"family": "fx", "pass": False, "regression_cases": 2, "lab_exit": 101, "failures": [
    {"rule": "fuzz-regression", "file": "crates/engine/tests/typed_fx.rs", "line": 1,
     "message": "saved case regression_aaaaaaaaaaaa fails: index out of bounds: the len is 3 but the index is 7",
     "fix": "fix the typed code; never edit the case"}]})


class Script:
    """A runner: the gate answers from `gates` in order, the coverage gate from `covers`, the fuzz gate from `fuzzes`
    and the family lab from `labs` (default: each passes; the fuzz gate has no saved case)."""

    def __init__(self, gates: list[tuple[int, str]], labs: list[int] | None = None,
                 covers: list[tuple[int, str]] | None = None, fuzzes: list[tuple[int, str]] | None = None) -> None:
        self.gates, self.labs = list(gates), list(labs or [])
        self.covers, self.fuzzes = list(covers or []), list(fuzzes or [])
        self.calls: list[list[str]] = []

    def __call__(self, argv: list[str], cwd: str | Path = ".") -> tuple[int, str]:
        self.calls.append([str(a) for a in argv])
        if argv[0] == "git":
            return 0, "crates/engine-typed/src/fx/mod.rs\n"
        if str(argv[1]).endswith("port_check.py") and "--coverage" in argv:
            return self.covers.pop(0) if self.covers else (0, PASS)
        if str(argv[1]).endswith("port_check.py"):
            return self.gates.pop(0) if self.gates else (0, PASS)
        if str(argv[1]).endswith("fuzz_gate.py"):
            return self.fuzzes.pop(0) if self.fuzzes else (0, FUZZ_SKIP)
        return (self.labs.pop(0) if self.labs else 0), "lab output\n"

    def stages(self) -> list[str]:
        """The stages the verification ran, in order."""
        names = {"port_check.py": "fast", "fuzz_gate.py": "fuzz", "family_lab.py": "lab"}
        return ["coverage" if "--coverage" in c else names[Path(c[1]).name] for c in self.calls if c[0] != "git"]


class Base(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.queue = fq.Queue(self.root / "queue")
        self.worktree = self.root / "wt"
        src = self.worktree / "crates" / "engine-typed" / "src" / "fx"
        src.mkdir(parents=True)
        (src / "mod.rs").write_text("pub fn f(a: u32, b: u32) -> u32 {\n    a.wrapping_add(b)\n}\n", encoding="utf-8")

    def verify(self, script: Script, **kw: Any) -> dict[str, Any] | None:
        return fq.verify_next(self.queue, script, control=kw.pop("control", False), **kw)


class QueueTest(Base):
    def test_a_submission_is_a_queued_attempt_on_disk(self) -> None:
        attempt = self.queue.submit("fx", self.worktree, now=5.0)
        self.assertEqual((attempt["state"], attempt["retries"], attempt["submitted"]), ("queued", 0, 5.0))
        self.assertEqual(self.queue.load(attempt["id"]), attempt)
        self.assertEqual(fq.Queue(self.root / "queue").all()[0]["id"], attempt["id"])

    def test_bad_family_names_and_a_family_already_in_the_queue_are_refused(self) -> None:
        for name in ("../x", "a b", ""):
            with self.assertRaises(ValueError):
                self.queue.submit(name, self.worktree)
        self.queue.submit("fx", self.worktree)
        with self.assertRaisesRegex(ValueError, "already"):
            self.queue.submit("fx", self.worktree)

    def test_the_oldest_attempt_is_taken_first_and_only_once(self) -> None:
        first = self.queue.submit("aa", self.worktree, now=1.0)
        second = self.queue.submit("bb", self.worktree, now=2.0)
        got = self.queue.claim_next(now=10.0)
        self.assertEqual((got or {})["id"], first["id"])
        self.assertEqual((self.queue.claim_next(now=11.0) or {})["id"], second["id"])
        self.assertIsNone(self.queue.claim_next(now=12.0))

    def test_a_claim_that_outlived_its_lease_is_taken_over_and_a_fresh_one_is_not(self) -> None:
        self.queue.submit("fx", self.worktree)
        self.queue.claim_next(now=100.0)
        self.assertIsNone(self.queue.claim_next(now=100.0 + fq.LEASE_SECONDS - 1))
        again = self.queue.claim_next(now=100.0 + fq.LEASE_SECONDS + 1)
        self.assertEqual((again or {})["state"], "verifying")

    def test_a_held_claim_file_keeps_a_second_verifier_out(self) -> None:
        attempt = self.queue.submit("fx", self.worktree)
        (self.queue.directory / f"{attempt['id']}.claim").write_text("", encoding="utf-8")
        self.assertIsNone(self.queue.claim_next())

    def test_an_unreadable_file_is_not_an_attempt(self) -> None:
        (self.queue.directory / "junk.json").write_text("{not json", encoding="utf-8")
        self.queue.submit("fx", self.worktree)
        self.assertEqual(len(self.queue.all()), 1)
        self.assertFalse(list(self.queue.directory.glob(".*.tmp")))

    def test_a_family_waiting_for_a_retry_is_resubmitted_as_the_same_attempt(self) -> None:
        attempt = self.queue.submit("fx", self.worktree)
        attempt["state"] = "retry"
        self.queue.save(attempt)
        again = self.queue.submit("fx", self.root / "other", now=9.0)
        self.assertEqual((again["id"], again["state"], again["worktree"]), (attempt["id"], "queued", str(self.root / "other")))
        self.assertEqual(len(self.queue.all()), 1)


class Pieces(Base):
    @staticmethod
    def survivor(argv: list[str], cwd: str | Path = ".") -> tuple[int, str]:
        return (0, "crates/engine-typed/src/fx/mod.rs\n") if argv[0] == "git" else (0, "ok\n")

    def test_feedback_is_one_short_line_per_failure(self) -> None:
        lines = fq.feedback_lines(json.loads(FAIL))
        self.assertEqual(lines[0], "typed-call-plain crates/a.rs:7: plain call -> fix: use typed_call!")
        self.assertEqual(len(lines), 2)
        many = {"failures": [{"rule": "r", "message": "x" * 2000}] * 30}
        shown = fq.feedback_lines(many)
        self.assertEqual((len(shown), max(len(x) for x in shown)), (fq.FEEDBACK_LINES, fq.FEEDBACK_WIDTH))
        self.assertEqual(fq.feedback_lines({}), [])

    def test_a_verdict_is_read_from_the_gates_output_or_not_at_all(self) -> None:
        self.assertEqual((fq.read_verdict("note\n" + PASS) or {})["pass"], True)
        for bad in ("", "no json", "{broken", "[]", json.dumps({"pass": "yes", "failures": []}),
                    json.dumps({"pass": True}), '{"pass": true, "failures": 3}'):
            self.assertIsNone(fq.read_verdict(bad), bad)

    def test_the_mutation_changes_one_operator_in_a_copy_only(self) -> None:
        scratch = self.root / "scratch"
        mutation = fq.mutate_sources(self.worktree, scratch)
        self.assertIn("wrapping_add", mutation or "")
        copy = (scratch / "crates" / "engine-typed" / "src" / "fx" / "mod.rs").read_text(encoding="utf-8")
        self.assertIn("a.wrapping_sub(b)", copy)
        self.assertIn("wrapping_add", (self.worktree / "crates/engine-typed/src/fx/mod.rs").read_text(encoding="utf-8"))

    def test_an_operator_in_a_comment_or_a_string_is_not_mutated(self) -> None:
        source = self.worktree / "crates/engine-typed/src/fx/mod.rs"
        source.write_text('// a == b\nconst S: &str = "x + y";\npub fn f(a: u32) -> bool { a < 2 }\n', encoding="utf-8")
        mutation = fq.mutate_sources(self.worktree, self.root / "s")
        self.assertIn("`<` -> `>=`", mutation or "")
        copy = (self.root / "s/crates/engine-typed/src/fx/mod.rs").read_text(encoding="utf-8")
        self.assertIn("// a == b", copy)
        self.assertIn('"x + y"', copy)
        self.assertIn("a >= 2", copy)

    def test_a_verdict_with_text_around_it_is_still_read(self) -> None:
        self.assertEqual((fq.read_verdict("warning\n" + PASS + "\ntrailing words") or {})["pass"], True)

    def test_a_mutation_that_does_not_build_says_nothing_about_the_cases(self) -> None:
        def broken(argv: list[str], cwd: str | Path = ".") -> tuple[int, str]:
            return (0, "crates/engine-typed/src/fx/mod.rs\n") if argv[0] == "git" else (101, "error[E0308]: mismatched\n")

        outcome, detail = fq.planted_bug_control(self.worktree, "fx", broken)
        self.assertEqual(outcome, "skipped")
        self.assertIn("did not build", detail)

    def test_when_git_cannot_say_what_changed_any_typed_source_may_be_mutated(self) -> None:
        def no_git(argv: list[str], cwd: str | Path = ".") -> tuple[int, str]:
            return (1, "fatal") if argv[0] == "git" else (1, "case failed\n")

        self.assertEqual(fq.planted_bug_control(self.worktree, "fx", no_git)[0], "failed")

    def test_code_after_the_test_module_is_not_mutated(self) -> None:
        source = self.worktree / "crates/engine-typed/src/fx/mod.rs"
        source.write_text("pub fn f() {}\n#[cfg(test)]\nmod t { fn g(a: u32) -> bool { a == 1 } }\n", encoding="utf-8")
        self.assertIsNone(fq.mutate_sources(self.worktree, self.root / "s"))

    def test_the_control_fails_when_the_cases_see_the_change_and_restores_the_sources(self) -> None:
        source = self.worktree / "crates/engine-typed/src/fx/mod.rs"
        before = source.read_text(encoding="utf-8")
        seen: list[str] = []

        def runner(argv: list[str], cwd: str | Path = ".") -> tuple[int, str]:
            if argv[0] == "git":
                return 0, "crates/engine-typed/src/fx/mod.rs\ndocs/x.md\n"
            seen.append(source.read_text(encoding="utf-8"))
            return 1, "case failed\n"

        self.assertEqual(fq.planted_bug_control(self.worktree, "fx", runner)[0], "failed")
        self.assertIn("wrapping_sub", seen[0])
        self.assertEqual(source.read_text(encoding="utf-8"), before)
        self.assertFalse((self.worktree / "target" / "planted-bug").exists())

    def test_the_control_only_changes_files_the_attempt_changed(self) -> None:
        def other_files(argv: list[str], cwd: str | Path = ".") -> tuple[int, str]:
            return (0, "crates/engine-typed/src/other/mod.rs\n") if argv[0] == "git" else (1, "")

        self.assertEqual(fq.planted_bug_control(self.worktree, "fx", other_files)[0], "skipped")
        self.assertEqual(fq.mutate_sources(self.worktree, self.root / "s", ["nothing.rs"]), None)

    def test_the_control_reports_a_survivor_and_a_skip(self) -> None:
        self.assertEqual(fq.planted_bug_control(self.worktree, "fx", self.survivor)[0], "survived")
        (self.worktree / "crates/engine-typed/src/fx/mod.rs").write_text("pub fn f() {}\n", encoding="utf-8")
        self.assertEqual(fq.planted_bug_control(self.worktree, "fx", self.survivor)[0], "skipped")

    def test_hidden_cases_run_from_a_copy_that_is_removed_afterwards(self) -> None:
        hidden = self.root / "hidden"
        hidden.mkdir()
        (hidden / "typed_fx.rs").write_text("// hidden\n", encoding="utf-8")
        (self.worktree / "crates/engine/tests").mkdir(parents=True)
        script = Script([], labs=[0])
        self.assertEqual(fq.run_hidden(self.worktree, "fx", hidden, script)[0], True)
        self.assertEqual(script.calls[0][-1], "fx_hidden")
        self.assertFalse((self.worktree / "crates/engine/tests/typed_fx_hidden.rs").exists())
        self.assertEqual(fq.run_hidden(self.worktree, "fx", hidden, Script([], labs=[1]))[0], False)

    def test_no_hidden_cases_is_not_a_failure(self) -> None:
        self.assertEqual(fq.run_hidden(self.worktree, "fx", None, Script([])), (True, "no hidden cases for this family"))
        self.assertTrue(fq.run_hidden(self.worktree, "fx", self.root / "none", Script([]))[0])

    def test_run_gives_127_for_a_missing_program(self) -> None:
        self.assertEqual(fq.run([sys.executable, "-c", "print(1)"])[0], 0)
        self.assertEqual(fq.run(["no-such-program-here"])[0], 127)


class Verifying(Base):
    def test_an_empty_queue_has_nothing_to_verify(self) -> None:
        self.assertIsNone(self.verify(Script([])))

    def test_a_passing_gate_accepts_and_runs_from_the_attempts_own_checkout(self) -> None:
        self.queue.submit("fx", self.worktree)
        script = Script([(0, PASS)])
        done = self.verify(script)
        self.assertEqual((done or {})["state"], "accepted")
        self.assertEqual(script.calls[0][1:], ["scripts/fork/port_check.py", "fx", "--base", "origin/fork"])
        self.assertFalse(list(self.queue.directory.glob("*.claim")))
        self.assertEqual(script.stages(), ["fast", "coverage", "fuzz"])
        self.assertEqual((done or {})["gates"], {"coverage": "pass",
                                                  "fuzz": "pass (the suite has no saved regression case)"})
        self.assertNotIn("gate", done or {})

    def test_coverage_runs_only_after_the_fast_path_and_fuzz_only_after_coverage(self) -> None:
        self.queue.submit("fx", self.worktree)
        script = Script([(1, FAIL)])
        self.assertEqual(((self.verify(script) or {})["gate"], script.stages()), ("fast", ["fast"]))
        self.queue.submit("fx", self.worktree)
        script = Script([(0, PASS)], labs=[0])
        done = self.verify(script, control=True)
        self.assertEqual(((done or {})["gate"], script.stages()), ("control", ["fast", "lab"]))
        self.queue.submit("fx", self.worktree)
        script = Script([(0, PASS)], covers=[(1, UNCOVERED)])
        done = self.verify(script) or {}
        self.assertEqual((done["state"], done["gate"], script.stages()), ("retry", "coverage", ["fast", "coverage"]))
        self.assertEqual(done["gates"], {"coverage": "fail"})
        self.queue.submit("fx", self.worktree)
        script = Script([(0, PASS)], fuzzes=[(1, FUZZ_FAIL)])
        done = self.verify(script) or {}
        self.assertEqual((done["state"], done["gate"], script.stages()),
                         ("rejected", "fuzz", ["fast", "coverage", "fuzz"]))  # the fourth failure of one attempt
        self.assertEqual([h.get("gate") for h in done["history"] if h["event"] == "verdict"],
                         ["fast", "control", "coverage", "fuzz"])

    def test_coverage_and_fuzz_findings_go_back_as_the_next_attempts_feedback(self) -> None:
        self.queue.submit("fx", self.worktree)
        done = self.verify(Script([(0, PASS)], covers=[(1, UNCOVERED)])) or {}
        self.assertEqual(done["feedback"], ["coverage crates/engine-typed/src/fx/mod.rs:12: changed executable lines "
                                            "12-14: no test ran it -> fix: add a differential case that reaches it"])
        self.queue.submit("fx", self.worktree)
        done = self.verify(Script([(0, PASS)], fuzzes=[(1, FUZZ_FAIL)])) or {}
        self.assertIn("fuzz-regression crates/engine/tests/typed_fx.rs:1: saved case regression_aaaaaaaaaaaa fails: "
                      "index out of bounds", done["feedback"][0])
        self.assertIn(done["feedback"][0], fq.implementer_prompt(prompt_fixture(self.root), "fx", done["feedback"]))

    def test_the_coverage_gate_gets_the_addresses_and_the_fuzz_gate_the_time_limit(self) -> None:
        self.queue.submit("fx", self.worktree, addresses=["00123450"])
        script = Script([(0, PASS)])
        fq.verify_next(self.queue, script, control=False, lab_timeout=90)
        cover = next(c for c in script.calls if "--coverage" in c)
        self.assertEqual(cover[2:], ["fx", "--coverage", "--base", "origin/fork", "--address", "00123450",
                                    "--lab-timeout", "90"])
        fuzz = next(c for c in script.calls if c[1].endswith("fuzz_gate.py"))
        self.assertEqual(fuzz[2:], ["check", "fx", "--timeout", "90"])
        self.queue.submit("other", self.worktree, addresses=["00123450"])
        script = Script([(0, PASS)])
        fq.verify_next(self.queue, script, control=False, full=True)
        self.assertEqual(next(c for c in script.calls if "--coverage" in c)[-1], "--all-cases")

    def test_no_gates_stops_after_the_control(self) -> None:
        self.queue.submit("fx", self.worktree)
        script = Script([(0, PASS)])
        self.assertEqual((self.verify(script, gates=False) or {})["state"], "accepted")
        self.assertEqual(script.stages(), ["fast"])

    def test_a_later_gate_with_no_verdict_or_a_slow_build_is_the_verifiers_fault(self) -> None:
        self.queue.submit("fx", self.worktree)
        done = self.verify(Script([(0, PASS)], covers=[(0, "Traceback: boom")])) or {}
        self.assertEqual((done["state"], done["retries"], done["infra"], done["history"][-1]["gate"]),
                         ("queued", 0, 1, "coverage"))
        done = self.verify(Script([(0, PASS)], fuzzes=[(0, "nothing")])) or {}
        self.assertEqual((done["state"], done["infra"], done["history"][-1]["gate"]), ("queued", 2, "fuzz"))
        slow = json.dumps({"pass": False, "failures": [], "lab_exit": fq.LAB_BUILD_TIMED_OUT})
        done = self.verify(Script([(0, PASS)], fuzzes=[(1, slow)])) or {}
        self.assertEqual((done["state"], done["infra"], done["history"][-1]["event"]), ("rejected", 3, "build-timeout"))

    def test_a_fuzz_run_past_its_limit_or_a_gate_naming_nothing_is_still_a_failure(self) -> None:
        self.queue.submit("fx", self.worktree)
        late = json.dumps({"pass": False, "failures": [{"rule": "fuzz-regression", "file": "a", "line": 1,
                                                         "message": "timed out", "fix": "x"}], "lab_exit": 124})
        done = self.verify(Script([(0, PASS)], fuzzes=[(1, late)])) or {}
        self.assertTrue(done["feedback"][0].startswith("lab-timeout fuzz fx:"))
        self.queue.submit("fx", self.worktree)
        silent = json.dumps({"pass": False, "failures": []})
        done = self.verify(Script([(0, PASS)], covers=[(1, silent)])) or {}
        self.assertIn("named no line", done["feedback"][0])
        self.queue.submit("fx", self.worktree)
        done = self.verify(Script([(0, PASS)], fuzzes=[(1, silent)])) or {}
        self.assertIn("named no case", done["feedback"][0])

    def test_the_addresses_of_an_attempt_go_to_the_gate(self) -> None:
        attempt = self.queue.submit("fx", self.worktree, addresses=["00401280", "00867d60"])
        self.assertEqual(attempt["addresses"], ["00401280", "00867d60"])
        script = Script([(1, FAIL)])
        self.verify(script)
        self.assertEqual(script.calls[0][2:], ["fx", "--base", "origin/fork", "--address", "00401280",
                                               "--address", "00867d60"])
        again = self.queue.submit("fx", self.worktree, addresses=["00401280"])
        self.assertEqual((again["id"], again["addresses"]), (attempt["id"], ["00401280"]))

    def test_a_verification_leaves_no_file_behind_in_the_worktree(self) -> None:
        hidden = self.root / "hidden"
        hidden.mkdir()
        (hidden / "typed_fx.rs").write_text("// hidden\n", encoding="utf-8")
        (self.worktree / "crates/engine/tests").mkdir(parents=True)
        before = sorted(p.relative_to(self.worktree) for p in self.worktree.rglob("*") if p.is_file())
        self.queue.submit("fx", self.worktree)
        done = fq.verify_next(self.queue, Script([(0, PASS)], labs=[0, 1]), hidden=hidden, control=True)
        self.assertEqual((done or {})["state"], "accepted")
        after = sorted(p.relative_to(self.worktree) for p in self.worktree.rglob("*") if p.is_file())
        self.assertEqual(after, before)

    def test_a_failing_gate_sends_one_line_per_rule_back_to_the_same_attempt(self) -> None:
        attempt = self.queue.submit("fx", self.worktree)
        done = self.verify(Script([(1, FAIL)]))
        self.assertEqual(((done or {})["id"], (done or {})["state"], (done or {})["retries"]), (attempt["id"], "retry", 1))
        self.assertEqual(len((done or {})["feedback"]), 2)
        self.assertIn("typed-call-plain", (done or {})["feedback"][0])

    def test_an_attempt_that_keeps_failing_is_rejected_after_the_retries(self) -> None:
        self.queue.submit("fx", self.worktree)
        states: list[str] = []
        for _ in range(fq.MAX_RETRIES + 1):
            done = self.verify(Script([(1, FAIL)]))
            states.append((done or {})["state"])
            if states[-1] == "retry":
                self.queue.submit("fx", self.worktree)
        self.assertEqual(states, ["retry"] * fq.MAX_RETRIES + ["rejected"])

    def test_a_gate_with_no_readable_verdict_requeues_without_using_a_retry(self) -> None:
        self.queue.submit("fx", self.worktree)
        for expected in ("queued", "queued", "rejected"):
            done = self.verify(Script([(0, "Traceback: boom")]))
            self.assertEqual(((done or {})["state"], (done or {})["retries"]), (expected, 0))
        self.assertEqual((done or {})["infra"], fq.MAX_INFRA)

    def test_a_failing_hidden_case_goes_back_to_the_implementer(self) -> None:
        hidden = self.root / "hidden"
        hidden.mkdir()
        (hidden / "typed_fx.rs").write_text("// h\n", encoding="utf-8")
        (self.worktree / "crates/engine/tests").mkdir(parents=True)
        self.queue.submit("fx", self.worktree)
        done = self.verify(Script([(0, PASS)], labs=[1]), hidden=hidden)
        self.assertEqual((done or {})["state"], "retry")
        self.assertIn("hidden-cases", (done or {})["feedback"][0])

    def test_a_gate_that_failed_without_naming_a_rule_still_fails_the_attempt(self) -> None:
        self.queue.submit("fx", self.worktree)
        done = self.verify(Script([(1, json.dumps({"pass": False, "failures": []}))]))
        self.assertEqual((done or {})["state"], "retry")
        self.assertIn("named no rule", (done or {})["feedback"][0])

    def test_a_planted_bug_the_cases_do_not_see_goes_back_with_what_was_changed(self) -> None:
        self.queue.submit("fx", self.worktree)
        done = self.verify(Script([(0, PASS)], labs=[0]), control=True)
        self.assertEqual((done or {})["state"], "retry")
        self.assertIn("planted-bug", (done or {})["feedback"][0])
        self.assertIn("wrapping_add", (done or {})["feedback"][0])

    def test_a_planted_bug_the_cases_do_see_lets_the_attempt_through(self) -> None:
        self.queue.submit("fx", self.worktree)
        done = self.verify(Script([(0, PASS)], labs=[1]), control=True)
        self.assertEqual((done or {})["state"], "accepted")
        self.assertEqual([h["outcome"] for h in (done or {})["history"] if h["event"] == "control"], ["failed"])

    def test_a_verifier_killed_mid_run_leaves_an_attempt_the_next_one_takes_over(self) -> None:
        self.queue.submit("fx", self.worktree)
        self.queue.claim_next(now=1.0)  # the verifier dies here: state verifying, claim held
        self.assertIsNone(fq.verify_next(self.queue, Script([(0, PASS)]), control=False, now=2.0))
        done = fq.verify_next(self.queue, Script([(0, PASS)]), control=False, now=1.0 + fq.LEASE_SECONDS + 5)
        self.assertEqual((done or {})["state"], "accepted")

    def test_end_to_end_two_failures_feedback_to_the_prompt_then_acceptance(self) -> None:
        self.queue.submit("fx", self.worktree)
        script = Script([(1, FAIL), (1, FAIL), (0, PASS)])
        done: dict[str, Any] = {}
        for _ in range(3):
            done = self.verify(script) or {}
            if done["state"] == "retry":
                self.assertIn("typed-call-plain crates/a.rs:7", "\n".join(done["feedback"]))
                self.queue.submit("fx", self.worktree)
        self.assertEqual((done["state"], done["retries"]), ("accepted", 2))
        self.assertEqual([a["state"] for a in self.queue.all()], ["accepted"])


def prompt_fixture(root: Path) -> Path:
    """A tiny checkout with the files the prompt reads."""
    diff = root / "crates/engine-core/src/typed"
    diff.mkdir(parents=True)
    (diff / "diff.rs").write_text(
        "//! docs\npub enum Input {\n    Word,\n}\n    pub fn run(&self) -> Report {\n}\nfn hidden() {}\n", encoding="utf-8")
    (diff / "mod.rs").write_text(
        "/// intro\n/// `typed_call!(FAMILY, ADDR, f(e))` form\n#[macro_export]\nmacro_rules! typed_call {\n}\n",
        encoding="utf-8")
    tests = root / "crates/engine/tests"
    tests.mkdir(parents=True)
    (tests / "typed_big.rs").write_text("big\n" * 50, encoding="utf-8")
    (tests / "typed_small.rs").write_text("small\nsuite\n", encoding="utf-8")
    return root


class Prompt(Base):
    def fixture(self) -> Path:
        return prompt_fixture(self.root)

    def test_the_harness_excerpt_has_the_public_items_and_the_hash_of_its_source(self) -> None:
        excerpt = fq.api_excerpt(self.fixture())
        self.assertRegex(excerpt.splitlines()[0], r"^// diff\.rs sha256 [0-9a-f]{16}$")
        self.assertIn("pub enum Input {", excerpt)
        self.assertIn("pub fn run(&self) -> Report {", excerpt)
        self.assertNotIn("hidden", excerpt)

    def test_the_example_is_the_smallest_suite_and_is_cut_to_the_limit(self) -> None:
        self.assertEqual(fq.worked_example(self.fixture()), "// typed_small.rs\nsmall\nsuite")
        self.assertEqual(len(fq.worked_example(self.root, limit=1).splitlines()), 2)
        with tempfile.TemporaryDirectory() as empty:
            self.assertEqual(fq.worked_example(Path(empty)), "")

    def test_the_forms_are_the_macros_doc_comment(self) -> None:
        self.assertEqual(fq.typed_call_forms(self.fixture()), "intro\n`typed_call!(FAMILY, ADDR, f(e))` form")

    def test_the_prompt_says_never_cargo_names_the_static_check_and_carries_the_feedback(self) -> None:
        prompt = fq.implementer_prompt(self.fixture(), "fx", ["fmt a.rs:1: x -> fix: y"])
        self.assertIn("port_check.py fx --static", prompt)
        self.assertIn("Never run cargo", prompt)
        self.assertIn("scope-deletion", prompt)
        self.assertIn("crates/engine/tests/typed_fx.rs: a new file under crates/engine/tests", prompt)
        self.assertIn("clippy -D warnings", prompt)  # the build and lint rules the model broke most
        for rule in ("keep the ported function's signature", "remove every import you added or your change leaves unused",
                     "leave existing functions and constants in place",
                     "put `#[allow(dead_code)]` on the line above it",
                     "never cast or convert a value to the type it already has", "call only functions"):
            self.assertIn(rule, prompt)
        self.assertIn("fmt a.rs:1: x -> fix: y", prompt)
        self.assertNotIn("## The verifier's lines", fq.implementer_prompt(self.root, "fx"))

    def test_the_prompt_says_how_to_pass_the_coverage_and_fuzz_gates_right_after_the_compile_rules(self) -> None:
        prompt = fq.implementer_prompt(self.fixture(), "fx")
        at = prompt.index(fq.COMPILE_RULES) + len(fq.COMPILE_RULES)
        self.assertEqual(prompt[at:].lstrip().index(fq.COVERAGE_RULES), 0)
        self.assertLess(prompt.index(fq.COVERAGE_RULES), prompt.index(fq.FUZZ_RULES))
        for rule in ("every executable line you add or change must be run by a test in the family's suite",
                     "each branch, each error path and each early return", "write no branch the original cannot take",
                     "`#[cfg(not(test))]`", "Once every changed line is covered", "`regression_*`", "`replay_bytes`",
                     "decoded from arbitrary bytes", "Handle every length and value the original handles",
                     "never `unwrap` or `expect` a value that comes from the input", "never index out of range"):
            self.assertIn(rule, prompt)
        self.assertLess(len(fq.COVERAGE_RULES) + len(fq.FUZZ_RULES), 1000)  # the free routes cap the input

    def test_the_prompt_for_this_checkout_has_every_part(self) -> None:
        prompt = fq.implementer_prompt(fq.REPO, "facegen_sizes")
        for part in ("pub struct Diff", "## A worked example", "typed_call!(FAMILY, ADDR", "Never run cargo"):
            self.assertIn(part, prompt)


TWO_FUNCTIONS = ("// Typed from 00123450\npub fn target(a: u32, b: u32) -> u32 {\n    a.wrapping_add(b)\n}\n\n"
                 "impl X {\n    // Typed from 00999990\n    pub fn other(a: u32) -> bool {\n        a == 1\n    }\n}\n\n"
                 "// Typed from 00777770\npub fn last(a: u32) -> bool {\n    a < 2\n}\n")


class Selection(Base):
    """An attempt names its function: every lab run of its verification runs only that function's cases."""

    def setUp(self) -> None:
        super().setUp()
        (self.worktree / "crates/engine-typed/src/fx/mod.rs").write_text(TWO_FUNCTIONS, encoding="utf-8")

    def labs(self, script: Script) -> list[list[str]]:
        return [c for c in script.calls if c[1].endswith("family_lab.py")]

    def test_a_submission_records_its_addresses_and_a_resubmission_keeps_them(self) -> None:
        attempt = self.queue.submit("fx", self.worktree, addresses=["0x0012_3450"])
        self.assertEqual(attempt["addresses"], ["00123450"])
        attempt.update(state="retry")
        self.queue.save(attempt)
        self.assertEqual(self.queue.submit("fx", self.worktree)["addresses"], ["00123450"])
        attempt = self.queue.load(attempt["id"])
        attempt.update(state="retry")
        self.queue.save(attempt)
        self.assertEqual(self.queue.submit("fx", self.worktree, addresses=["00999990"])["addresses"], ["00999990"])
        with self.assertRaisesRegex(ValueError, "address"):
            self.queue.submit("other", self.worktree, addresses=["nope"])

    def test_the_gate_the_hidden_run_and_the_control_get_the_address_and_the_time_limit(self) -> None:
        hidden = self.root / "hidden"
        hidden.mkdir()
        (hidden / "typed_fx.rs").write_text("// hidden\n", encoding="utf-8")
        (self.worktree / "crates/engine/tests").mkdir(parents=True)
        self.queue.submit("fx", self.worktree, addresses=["00123450"])
        script = Script([(0, PASS)], labs=[0, 1])
        done = fq.verify_next(self.queue, script, hidden=hidden, lab_timeout=180)
        self.assertEqual((done or {})["state"], "accepted")
        gate = next(c for c in script.calls if c[1].endswith("port_check.py"))
        self.assertEqual(gate[gate.index("--address"):], ["--address", "00123450", "--lab-timeout", "180"])
        hidden_run, control_run = self.labs(script)
        self.assertEqual(hidden_run[2:], ["run", "fx_hidden", "--address", "00123450", "--timeout", "180"])
        self.assertEqual(control_run[2:], ["run", "fx", "--address", "00123450", "--timeout", "180"])

    def test_a_full_verification_runs_the_whole_suite_whatever_the_attempt_names(self) -> None:
        self.queue.submit("fx", self.worktree, addresses=["00123450"])
        script = Script([(0, PASS)], labs=[1])
        fq.verify_next(self.queue, script, full=True)
        gate = next(c for c in script.calls if c[1].endswith("port_check.py"))
        self.assertEqual(gate[gate.index("--address"):], ["--address", "00123450", "--all-cases"])  # scope still applies
        self.assertEqual(self.labs(script)[0][2:], ["run", "fx"])

    def test_the_control_mutates_only_the_named_function(self) -> None:
        def git(argv: list[str], cwd: str | Path = ".") -> tuple[int, str]:
            return 0, "crates/engine-typed/src/fx/mod.rs\n"

        for address, expected in (("00999990", "`==` -> `!=`"), ("00777770", "`<` -> `>=`"), ("00123450", "wrapping_add")):
            outcome, detail = fq.planted_bug_control(self.worktree, "fx", self.fails_with(git), addresses=[address])
            self.assertEqual(outcome, "failed")
            self.assertIn(expected, detail)
        self.assertEqual(fq.planted_bug_control(self.worktree, "fx", self.fails_with(git), addresses=["00555550"])[0],
                         "skipped")

    def fails_with(self, git: Any) -> Any:
        def runner(argv: list[str], cwd: str | Path = ".") -> tuple[int, str]:
            return git(argv, cwd) if argv[0] == "git" else (1, "case failed\n")
        return runner

    def test_a_function_region_ends_at_its_own_closing_brace(self) -> None:
        regions = fq.function_regions(self.worktree, ["00999990", "00777770", "00555550"])
        self.assertEqual(regions, {"crates/engine-typed/src/fx/mod.rs": [(6, 10), (12, 16)]})
        (self.worktree / "crates/engine-typed/src/fx/mod.rs").write_text("// Typed from 00555550\npub fn cut(", encoding="utf-8")
        self.assertEqual(fq.function_regions(self.worktree, ["00555550"]),
                         {"crates/engine-typed/src/fx/mod.rs": [(0, 2)]})
        (self.worktree / "crates/engine-typed/src/fx/mod.rs").write_text("// Typed from 00555550\n", encoding="utf-8")
        self.assertEqual(fq.function_regions(self.worktree, ["00555550"]),
                         {"crates/engine-typed/src/fx/mod.rs": [(0, 1)]})
        (self.worktree / "crates/engine-typed/src/fx/mod.rs").write_text(
            "// Typed from 00555550\nconst X: u32 = 1;\npub fn later(a: u32) -> bool {\n    a == 1\n}\n", encoding="utf-8")
        self.assertEqual(fq.function_regions(self.worktree, ["00555550"]),
                         {"crates/engine-typed/src/fx/mod.rs": [(0, 1)]})

    def test_a_function_whose_body_closes_on_its_own_line_ends_there(self) -> None:
        (self.worktree / "crates/engine-typed/src/fx/mod.rs").write_text(
            "// Typed from 00555550\npub fn empty() {}\n\npub fn next(a: u32) -> bool {\n    a == 1\n}\n", encoding="utf-8")
        self.assertEqual(fq.function_regions(self.worktree, ["00555550"]),
                         {"crates/engine-typed/src/fx/mod.rs": [(0, 2)]})
        with self.assertRaisesRegex(ValueError, "address"):
            fq.normal_address("0x1234_5678_9")

    def test_a_closing_brace_with_a_comment_after_it_still_ends_the_function(self) -> None:
        (self.worktree / "crates/engine-typed/src/fx/mod.rs").write_text(
            "// Typed from 00555550\npub fn a(x: u32) -> bool {\n    x == 1\n} // the end\n\npub fn b(x: u32) -> bool {\n"
            "    x < 2\n}\n", encoding="utf-8")
        self.assertEqual(fq.function_regions(self.worktree, ["00555550"]),
                         {"crates/engine-typed/src/fx/mod.rs": [(0, 4)]})

    def test_lab_time_limits_and_missing_cases_are_named(self) -> None:
        hidden = self.root / "hidden"
        hidden.mkdir()
        (hidden / "typed_fx.rs").write_text("// hidden\n", encoding="utf-8")
        (self.worktree / "crates/engine/tests").mkdir(parents=True)
        ok, detail = fq.run_hidden(self.worktree, "fx", hidden, Script([], labs=[124]), ["--address", "00123450"])
        self.assertEqual((ok, detail.split(" ")[0]), (False, "lab-timeout"))
        ok, detail = fq.run_hidden(self.worktree, "fx", hidden, Script([], labs=[4]), ["--address", "00123450"])
        self.assertEqual((ok, detail), (True, "no hidden case names this function"))
        outcome, detail = fq.planted_bug_control(self.worktree, "fx", Script([], labs=[124]), addresses=["00123450"],
                                                 lab_args=["--timeout", "1"])
        self.assertEqual(outcome, "timeout")
        outcome, _ = fq.planted_bug_control(self.worktree, "fx", Script([], labs=[4]), addresses=["00123450"])
        self.assertEqual(outcome, "skipped")

    def test_a_control_past_its_time_limit_fails_the_attempt_with_the_rule(self) -> None:
        self.queue.submit("fx", self.worktree, addresses=["00123450"])
        done = fq.verify_next(self.queue, Script([(0, PASS)], labs=[124]), lab_timeout=5)
        self.assertEqual((done or {})["state"], "retry")
        self.assertTrue((done or {})["feedback"][0].startswith("lab-timeout planted-bug"))

    def test_a_lab_build_past_its_own_limit_is_the_verifiers_fault_wherever_it_happens(self) -> None:
        slow = json.dumps({"pass": False, "failures": [{"rule": "lab-build-timeout", "file": "crates/engine/tests/typed_fx.rs",
                                                        "line": 1, "message": "the build passed its own limit", "fix": "-"}]})
        self.queue.submit("fx", self.worktree, addresses=["00123450"])
        done = fq.verify_next(self.queue, Script([(1, slow)]), lab_timeout=5)  # in the gate's own lab run
        self.assertEqual(((done or {})["state"], (done or {})["infra"], (done or {}).get("feedback")), ("queued", 1, []))
        self.assertEqual((done or {})["history"][-1]["event"], "build-timeout")
        done = fq.verify_next(self.queue, Script([(0, PASS)], labs=[125]), lab_timeout=5)  # in the planted-bug control
        self.assertEqual(((done or {})["state"], (done or {})["infra"]), ("queued", 2))
        hidden = self.root / "hidden"
        hidden.mkdir()
        (hidden / "typed_fx.rs").write_text("// hidden\n", encoding="utf-8")
        (self.worktree / "crates/engine/tests").mkdir(parents=True, exist_ok=True)
        done = fq.verify_next(self.queue, Script([(0, PASS)], labs=[125]), hidden=hidden, lab_timeout=5)  # hidden cases
        self.assertEqual(((done or {})["state"], (done or {})["infra"]), ("rejected", fq.MAX_INFRA))
        self.assertEqual(fq.LAB_BUILD_TIMED_OUT, 125)

    def test_the_commands_take_addresses_full_and_the_time_limit(self) -> None:
        queue = str(self.root / "q5")
        out = io.StringIO()
        self.assertEqual(fq.main(["submit", "fx", str(self.worktree), "--queue", queue, "--address", "00123450"],
                                 root=self.root, out=out), 0)
        self.assertEqual(json.loads(out.getvalue())["addresses"], ["00123450"])
        script = Script([(0, PASS)])
        out = io.StringIO()
        self.assertEqual(fq.main(["verify", "--queue", queue, "--full", "--no-control", "--lab-timeout", "60"],
                                 root=self.root, runner=script, out=out), 0)
        gate = next(c for c in script.calls if c[1].endswith("port_check.py"))
        self.assertEqual(gate[gate.index("--address"):], ["--address", "00123450", "--all-cases", "--lab-timeout", "60"])


class Command(Base):
    def go(self, *args: str, script: Script | None = None) -> tuple[int, str]:
        out = io.StringIO()
        code = fq.main(["--queue", str(self.root / "q2"), *args], root=self.root, runner=script or Script([]), out=out)
        return code, out.getvalue()

    def test_queue_can_follow_the_subcommand_as_documented(self) -> None:
        queue = str(self.root / "q4")
        out = io.StringIO()
        self.assertEqual(fq.main(["submit", "fx", str(self.worktree), "--queue", queue], root=self.root, out=out), 0)
        out = io.StringIO()
        self.assertEqual(fq.main(["list", "--queue", queue], root=self.root, out=out), 0)
        self.assertEqual(json.loads(out.getvalue())[0]["family"], "fx")

    def test_submit_verify_and_list(self) -> None:
        code, out = self.go("submit", "fx", str(self.worktree))
        self.assertEqual((code, json.loads(out)["state"]), (0, "queued"))
        code, out = self.go("verify", "--no-control", script=Script([(0, PASS)]))
        self.assertEqual((code, json.loads(out)["state"]), (0, "accepted"))
        self.assertEqual(json.loads(self.go("list")[1])[0]["state"], "accepted")
        self.assertEqual(json.loads(self.go("verify")[1]), None)

    def test_submit_takes_the_addresses_an_attempt_ports(self) -> None:
        code, out = self.go("submit", "fx", str(self.worktree), "--address", "00401280")
        self.assertEqual((code, json.loads(out)["addresses"]), (0, ["00401280"]))

    def test_the_prompt_command_reads_a_feedback_file(self) -> None:
        feedback = self.root / "fb.txt"
        feedback.write_text("fmt a.rs:1: bad -> fix: format\n", encoding="utf-8")
        prompt_fixture(self.root)
        code, out = self.go("prompt", "fx", "--feedback", str(feedback))
        self.assertEqual(code, 0)
        self.assertIn("fmt a.rs:1: bad -> fix: format", out)

    def test_errors_exit_with_two(self) -> None:
        self.assertEqual(self.go("submit", "../x", str(self.worktree))[0], 2)
        self.assertEqual(self.go("prompt", "fx", "--feedback", str(self.root / "missing"))[0], 2)

    def test_the_script_runs_as_a_command(self) -> None:
        done = subprocess.run([sys.executable, "-I", str(HERE.parent / "factory_queue.py"), "--queue", str(self.root / "q3"), "list"],
                              capture_output=True, text=True, check=False)
        self.assertEqual((done.returncode, json.loads(done.stdout)), (0, []))


if __name__ == "__main__":
    unittest.main()
