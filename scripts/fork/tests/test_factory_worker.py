# SPDX-License-Identifier: GPL-3.0-only
"""Tests of the factory's worker (scripts/fork/factory_worker.py).

Run: python3 -I scripts/fork/tests/test_factory_worker.py
Real git in temporary repositories; the model pool, the queue's verification, docker and sbx are stand-ins.
"""
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import factory_registry
import factory_worker as fw

STATE = tempfile.TemporaryDirectory()  # the run registry of these tests, never the user's own
STATE_ENV = mock.patch.dict(os.environ, {"NV_FACTORY_STATE": STATE.name})


def setUpModule():
    STATE_ENV.start()


def tearDownModule():
    STATE_ENV.stop()
    STATE.cleanup()

ENV = {"GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.invalid", "GIT_COMMITTER_NAME": "t",
       "GIT_COMMITTER_EMAIL": "t@example.invalid", "PATH": os.environ["PATH"], "HOME": os.environ.get("HOME", "/")}
TRANSLATION = "crates/engine-gamebryo/src/units/thing.rs"
TASK = {"address": "00a00020", "function": "small_one", "name": "Thing::Small", "translation": TRANSLATION,
        "translation_line": 3, "family": "things", "lines": 5, "insns": 12}


def git(cwd, *args):
    return subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True, env=ENV).stdout


def make_clone(root):
    """A repository standing in for nv-rs: a translation, a typed sibling, the suite, the fork's lists."""
    files = {TRANSLATION: "// Translated from 00a00010\npub fn typed_one() {}\n// Translated from 00a00020\n"
                          "pub fn small_one() {}\n",
             "crates/engine-typed/src/thing.rs": "// Typed from 00a00010\npub fn typed_one() {}\n",
             "crates/engine-typed/src/other.rs": "// Typed from 00b00000\npub fn elsewhere() {}\n",
             "crates/engine/tests/typed_things.rs": "#[test]\nfn t() {}\n",
             "scripts/fork/factory_queue.py": "# stand-in\n",
             ".fork/overlay-paths": "# fork only\n", "docs/a.md": "a\n"}
    for name, text in files.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text, encoding="utf-8")
    git(root, "init", "-q", "-b", "fork")
    git(root, "remote", "add", "origin", "https://example.invalid/nv-rs.git")
    git(root, "add", "-A")
    git(root, "commit", "-qm", "base")
    return root


class Stand:
    """The outside world of one worker: real git and tar, scripted verification, docker and sbx."""

    def __init__(self, verdicts=(), containers="", boxes="No sandboxes found\n", leak=False):
        self.verdicts, self.containers, self.boxes, self.leak = list(verdicts), containers, boxes, leak
        self.calls, self.tree = [], ""

    def __call__(self, argv, cwd=None, env=None, timeout=None, input=None):
        argv = [str(a) for a in argv]
        self.calls.append(argv)
        if argv[0] == "git":
            if "worktree" in argv and argv[argv.index("worktree") + 1] == "add":
                self.tree = argv[argv.index("worktree") + 3]
            return fw.sh(argv, cwd, ENV, timeout, input)
        if argv[:2] == ["docker", "ps"]:
            return 0, self.containers + (f"nv-rs-verifier-1 {self.tree}\n" if self.leak else "")
        if argv[:2] == ["sbx", "ls"]:
            return 0, self.boxes + (f"mg-1 shell running {self.tree}\n" if self.leak else "")
        if argv[-2:-1] == ["--root"] or "drop" in argv:
            return 0, '{"dropped": false}'
        if "submit" in argv:
            queue = Path(argv[argv.index("--queue") + 1])
            queue.mkdir(parents=True, exist_ok=True)
            (queue / "attempt.json").write_text("{}", encoding="utf-8")
            return 0, "{}"
        if "verify" in argv:
            answer = self.verdicts.pop(0) if self.verdicts else {"state": "accepted"}
            return (124, "") if answer == "timeout" else (0, answer if isinstance(answer, str) else
                                                            "noise\n" + json.dumps(answer))
        return 0, ""


class Model:
    """The model pool: each answer is a class, or a callable that edits the export and returns its worktree."""

    def __init__(self, *answers):
        self.answers, self.requests = list(answers), []

    def __call__(self, request):
        self.requests.append(request)
        answer = self.answers.pop(0)
        if isinstance(answer, tuple):  # ("check-failed", an edit, the check's output): the run's static gate failed
            _, change, output = answer
            path = Path(tempfile.mkdtemp()) / "check.txt"
            if output is not None:
                path.write_text(output, encoding="utf-8")
            result = {"status": "failed", "reason": "check-failed", "worktree": str(change(request)),
                      "check": {"command": "python3 -I scripts/fork/port_check.py things --static", "exit_code": 1,
                                "output_path": str(path) if output is not None else None}}
            return 1, {"class": "model-error", "model": "free/m", "result": result,
                       "tries": [{"model": "free/m", "class": "model-error", "seconds": 1, "reason": "check-failed"}]}
        if callable(answer):
            return 0, {"class": "ok", "model": "free/m", "tries": [{"model": "free/m", "class": "ok", "seconds": 1}],
                       "result": {"status": "ok", "worktree": str(answer(request))}}
        code = {"model-unavailable": 3, "model-no-change": 1}.get(answer, 1)
        result = {"status": "ok", "staged_files": []} if answer == "ok-empty" else {}
        return code, {"class": "ok" if answer == "ok-empty" else answer, "model": "free/m", "result": result,
                      "tries": [{"model": "free/m", "class": answer, "seconds": 1}]}


def edit(text, name="crates/engine-typed/src/thing.rs"):
    """A model answer: a gateway worktree of the export at the request's base with `name` changed."""
    def change(request):
        gw = Path(tempfile.mkdtemp())
        shutil.rmtree(gw)
        subprocess.run(["git", "clone", "-q", "--branch", request["base"], request["repo"], str(gw)], check=True,
                       capture_output=True, env=ENV)
        (gw / name).write_text(text, encoding="utf-8")
        return gw
    return change


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        base = Path(self.tmp.name)
        self.clone = make_clone(base / "clone")
        (base / "trees").mkdir()
        self.config = fw.Config(repo=self.clone, worktrees=base / "trees", work=base / "work", pool=base / "pool.json",
                                health=base / "health.json", log=base / "work" / "log.jsonl", base="fork",
                                verifier_work=base / "verifier")
        (base / "pool.json").write_text(json.dumps([{"client": "c", "model": "free/m", "family": "f"}]),
                                        encoding="utf-8")
        check = mock.patch.object(fw.port_tasks, "main", side_effect=self.selector)
        check.start()
        self.addCleanup(check.stop)
        prompt = mock.patch.object(fw.factory_queue, "implementer_prompt",
                                   side_effect=lambda root, family, feedback: f"RULES {family} {feedback}\n")
        prompt.start()
        self.addCleanup(prompt.stop)
        self.refused = set()

    def selector(self, argv, root, out):
        address = argv[-1]
        if address in self.refused:
            print(json.dumps({"address": address, "refused": "in the frozen benchmark set"}), file=out)
            return 1
        print(json.dumps({**TASK, "address": address}), file=out)
        return 0

    def worker(self, stand, model, **kw):
        return fw.Worker(self.config, runner=stand, model=model, sleep=lambda s: None, memory=lambda: 40.0, env=ENV,
                         **kw)

    def log(self):
        return [json.loads(line) for line in self.config.log.read_text(encoding="utf-8").splitlines()]


class Pieces(Base):
    def test_the_task_text_names_the_function_its_siblings_and_the_rules_of_a_test(self):
        text = fw.task_head(TASK, ["crates/engine-typed/src/thing.rs"])
        for needed in ("00a00020", "small_one", "Thing::Small", f"{TRANSLATION}:3", "typed_things.rs",
                       "crates/engine-typed/src/thing.rs", "0x00a0_0020", "e.map(addr, len)", "e.mem.alloc"):
            self.assertIn(needed, text)
        self.assertIn("the family's typed module", fw.task_head({**TASK, "name": ""}, []))

    def test_siblings_are_the_typed_sources_of_the_same_translation_file(self):
        self.assertEqual(fw.typed_siblings(self.clone, TASK), ["crates/engine-typed/src/thing.rs"])

    def test_feedback_with_a_home_path_a_summary_or_no_place_is_a_harness_fault(self):
        good = ["clippy crates/a.rs:3: error: x -> fix: y", "fmt crates/b.rs:1: not formatted -> fix: z"]
        self.assertEqual(fw.feedback_problems(good), [])
        bad = fw.feedback_problems(["diff /home/someone/x.rs:1: y",
                                    ("clippy a.rs: could not compile `x` due to 2 previous errors"), "diff no place"])
        self.assertEqual([p.split(":")[0] for p in bad], ["home path", "no file", "summary line", "no file", "no file"])

    def test_the_class_of_a_verdict(self):
        self.assertEqual(fw.verdict_class({"state": "accepted"}), ("ok", ""))
        self.assertEqual(fw.verdict_class({"state": "retry", "infra": 0, "feedback": ["diff a.rs:3: x"]}),
                         ("model-wrong", "diff a.rs:3: x"))  # the first line is the detail
        self.assertEqual(fw.verdict_class({"state": "retry", "feedback": ["diff /tmp/a.rs:3: x"]})[0], "infra")
        self.assertEqual(fw.verdict_class({"state": "queued", "infra": 1, "history": ["no-verdict"]})[0], "infra")
        self.assertEqual(fw.verdict_class({"state": "retry", "feedback": "not a list"})[0], "infra")

    def test_the_export_carries_the_clones_remote_so_the_gateway_may_send_it(self):
        # the gateway refused every write run in an export without a remote ("nothing is sent")
        export = fw.export_repo(self.clone, Path(self.tmp.name) / "export", "fork")
        self.assertEqual(git(export, "remote", "get-url", "origin").strip(), "https://example.invalid/nv-rs.git")
        git(self.clone, "remote", "remove", "origin")
        bare = fw.export_repo(self.clone, Path(self.tmp.name) / "export2", "fork")
        self.assertEqual(git(bare, "remote").strip(), "")

    def test_a_diff_is_read_from_the_run_worktree_or_its_branch_or_is_empty(self):
        export = fw.export_repo(self.clone, Path(self.tmp.name) / "export", "fork")
        gw = edit("changed\n")({"base": "main", "repo": str(export)})
        self.assertIn("+changed", fw.gateway_diff({"worktree": str(gw)}, export, "main"))
        git(gw, "checkout", "-q", "-b", "run")
        git(gw, "commit", "-qam", "run")
        git(export, "fetch", "-q", str(gw), "run:run")
        self.assertIn("+changed", fw.gateway_diff({"worktree": "/nowhere", "branch": "run"}, export, "main"))
        self.assertEqual(fw.gateway_diff({}, export, "main"), "")

    def test_an_attempt_is_formatted_declared_and_committed_with_sources_only(self):
        tree = Path(self.tmp.name) / "tree"
        git(self.clone, "worktree", "add", "-q", str(tree), "-b", "t", "fork")
        (tree / "crates/engine-typed/src/thing.rs").write_text("pub fn a( ) {}\n", encoding="utf-8")
        (tree / "crates/engine-typed/src/new_part.rs").write_text("pub fn b() {}\n", encoding="utf-8")
        (tree / "notes.partial").write_text("x", encoding="utf-8")
        head = git(tree, "rev-parse", "HEAD").strip()
        with mock.patch.object(fw.porting_agent, "format_rust", return_value=["crates/engine-typed/src/thing.rs"]):
            got = fw.commit_attempt(tree, head, "00a00020", 1)
        self.assertEqual(got["formatted"], ["crates/engine-typed/src/thing.rs"])
        self.assertEqual(got["declared"], ["crates/engine-typed/src/thing.rs"])
        self.assertEqual(got["overlay"], ["crates/engine-typed/src/new_part.rs"])
        committed = git(tree, "show", "--name-only", "--format=", "HEAD").split()
        self.assertIn(".fork/allowed-divergence.d/port-00a00020", committed)
        self.assertIn("crates/engine-typed/src/new_part.rs", committed)
        self.assertEqual(git(tree, "status", "--porcelain").strip(), "?? notes.partial")  # left for the gate

    def test_an_attempt_that_only_edits_is_committed_too(self):
        tree = Path(self.tmp.name) / "tree2"
        git(self.clone, "worktree", "add", "-q", str(tree), "-b", "t2", "fork")
        (tree / "crates/engine-typed/src/thing.rs").write_text("pub fn a() {}\n", encoding="utf-8")
        head = git(tree, "rev-parse", "HEAD").strip()
        self.assertEqual(fw.commit_attempt(tree, head, "00a00020", 2)["overlay"], [])
        self.assertEqual(git(tree, "status", "--porcelain"), "")
        self.assertEqual(fw.commit_attempt(tree, head, "00a00020", 3)["formatted"], [])  # nothing left: an empty commit

    def test_a_base_that_does_not_exist_ends_the_task_as_infra(self):
        self.config.base = "no-such-ref"
        record = self.worker(Stand(), Model()).run_task(TASK)
        self.assertEqual([a["class"] for a in record["attempts"]], ["infra"])
        self.assertIn("rev-parse", record["attempts"][0]["detail"])

    def test_sh_reports_a_timeout_and_a_missing_program(self):
        self.assertEqual(fw.sh([sys.executable, "-c", "print('x')"]), (0, "x\n"))
        self.assertEqual(fw.sh([sys.executable, "-c", "import time; time.sleep(5)"], timeout=0.2)[0], 124)
        self.assertEqual(fw.sh(["no-such-program-anywhere"])[0], 127)
        with self.assertRaises(fw.WorkerError):
            fw.git(self.clone, "rev-parse", "no-such-ref")

    def test_memory_is_read_from_the_kernel(self):
        self.assertGreaterEqual(fw.available_gb(), 0.0)
        with mock.patch.object(fw.Path, "read_text", side_effect=OSError):
            self.assertEqual(fw.available_gb(), 0.0)
        with mock.patch.object(fw.Path, "read_text", return_value="MemTotal: 1 kB\n"):
            self.assertEqual(fw.available_gb(), 0.0)


class Tasks(Base):
    def test_a_rejected_attempt_feeds_the_next_and_an_accepted_one_keeps_its_branch(self):
        stand = Stand([{"state": "retry", "infra": 0, "feedback": ["diff crates/engine/tests/typed_things.rs:2: x"]},
                       {"state": "accepted"}, {"state": "accepted"}])
        model = Model(edit("pub fn one() {}\n"), edit("pub fn two() {}\n"))
        record = self.worker(stand, model).run_task(TASK)
        self.assertEqual(([a["class"] for a in record["attempts"]], record["outcome"], record["clean"]),
                         (["model-wrong", "ok"], "accepted", True))
        self.assertIn("typed_things.rs:2", model.requests[1]["prompt"])  # the verifier's lines reach the retry
        self.assertEqual(model.requests[1]["base"], "attempt-1")  # the retry edits its own code
        self.assertEqual(record["full_suite"]["state"], "accepted")
        self.assertIn(record["port_branch"], git(self.clone, "branch", "--list", "factory/port-*"))
        self.assertEqual(git(self.clone, "worktree", "list").count("factory-00a00020"), 0)
        self.assertEqual(self.log()[-1]["address"], "00a00020")
        verify = [c for c in stand.calls if "verify" in c]
        self.assertIn("--lab-timeout", verify[0])
        self.assertNotIn("--no-gates", verify[0])  # every attempt meets the coverage and fuzz gates
        self.assertEqual(verify[-1][-2:], ["--full", "--no-gates"])  # the whole suite once more, recorded
        self.assertEqual([a["pool"] for a in record["attempts"]], ["pool", "pool"])

    def test_coverage_and_fuzz_findings_feed_the_next_attempt_and_the_failed_gate_is_recorded(self):
        uncovered = "coverage crates/engine-typed/src/thing.rs:4: changed executable lines 4-6: no test ran it -> fix: x"
        panics = ("fuzz-regression crates/engine/tests/typed_things.rs:1: saved case regression_0123456789ab fails: "
                  "index out of bounds -> fix: y")
        stand = Stand([{"state": "retry", "infra": 0, "gate": "coverage", "gates": {"coverage": "fail"},
                        "feedback": [uncovered]},
                       {"state": "retry", "infra": 0, "gate": "fuzz", "gates": {"coverage": "pass", "fuzz": "fail"},
                        "feedback": [panics]},
                       {"state": "accepted", "gates": {"coverage": "pass", "fuzz": "pass"}}])
        model = Model(edit("pub fn one() {}\n"), edit("pub fn two() {}\n"), edit("pub fn three() {}\n"))
        record = self.worker(stand, model, last_model=model).run_task(TASK)
        attempts = record["attempts"]
        self.assertEqual([(a["class"], a.get("gate")) for a in attempts],
                         [("model-wrong", "coverage"), ("model-wrong", "fuzz"), ("ok", None)])
        self.assertTrue(attempts[0]["detail"].startswith("coverage gate: coverage crates/engine-typed/src/thing.rs:4"))
        self.assertTrue(attempts[1]["detail"].startswith("fuzz gate: fuzz-regression"))
        self.assertEqual(attempts[2]["gates"], {"coverage": "pass", "fuzz": "pass"})
        self.assertIn(uncovered, model.requests[1]["prompt"])  # the uncovered lines reach the next attempt
        self.assertIn(panics, model.requests[2]["prompt"])  # and the failing case with its message
        self.assertEqual([r["base"] for r in model.requests], ["main", "attempt-1", "attempt-2"])  # the code is kept
        self.assertEqual(record["outcome"], "accepted")

    def test_a_failed_static_gate_is_recorded_as_the_static_gate(self):
        self.config.attempts = 1
        record = self.worker(Stand(), Model(("check-failed", edit("x\n"), None))).run_task(TASK)
        self.assertEqual(record["attempts"][0]["gate"], "static")

    def test_unavailable_rounds_use_no_attempt_and_timeouts_and_empty_runs_do(self):
        self.config.attempts, self.config.unavailable_waits = 3, 1
        model = Model("model-unavailable", "model-timeout", "ok-empty", "model-unavailable", "model-error")
        record = self.worker(Stand(), model).run_task(TASK)
        self.assertEqual([a["class"] for a in record["attempts"]],
                         ["model-unavailable", "model-timeout", "model-wrong", "model-unavailable"])
        self.assertTrue(record["clean"])
        self.assertEqual(record["outcome"], "rejected")
        self.assertNotIn("factory/port-00a00020", git(self.clone, "branch"))

    def test_a_request_the_gateway_refuses_is_infra_and_every_request_names_a_check(self):
        refused = Model()
        refused.answers = []

        def answer(request):
            refused.requests.append(request)
            return 1, {"class": "model-error", "model": "free/m", "result": {},
                       "tries": [{"model": "free/m", "class": "model-error", "seconds": 0.0,
                                  "reason": "invalid-input a writing run must name its check"}]}

        record = self.worker(Stand(), answer).run_task(TASK)
        self.assertEqual([a["class"] for a in record["attempts"]], ["infra"])
        self.assertIn("port_check.py things --static --base main", refused.requests[0]["check"])

    def test_a_task_no_model_could_take_is_deferred_not_rejected(self):
        # a night without free capacity used up every attempt on 429s and counted good tasks as rejected
        self.config.attempts, self.config.unavailable_waits = 2, 1
        fw.model_pool.Health(self.config.health).park("free/m", seconds=600)
        record = self.worker(Stand(), Model("model-unavailable", "model-unavailable", "model-unavailable")).run_task(TASK)
        self.assertEqual(record["outcome"], "deferred")
        self.assertTrue(record["clean"])
        self.assertGreater(record["retry_after"], fw.time.time() + 500)
        self.assertNotIn("factory/port-00a00020", git(self.clone, "branch"))

    def test_a_task_a_model_did_try_is_judged_as_before(self):
        self.config.attempts, self.config.unavailable_waits = 2, 0
        record = self.worker(Stand(), Model("model-timeout", "model-unavailable")).run_task(TASK)
        self.assertEqual(record["outcome"], "rejected")
        self.assertNotIn("retry_after", record)

    def test_a_model_error_counts_as_a_wrong_attempt(self):
        self.config.attempts = 1
        record = self.worker(Stand(), Model("model-error")).run_task(TASK)
        self.assertEqual(record["attempts"][0]["detail"], "model-error")

    def test_harness_faults_end_the_task_as_infra(self):
        for verdict in ("timeout", "not json at all", {"state": "retry", "feedback": ["diff /home/someone/a.rs:1: y"]}):
            self.config.attempts = 2
            record = self.worker(Stand([verdict]), Model(edit("x\n"), edit("y\n"))).run_task(TASK)
            self.assertEqual([a["class"] for a in record["attempts"]], ["infra"], verdict)
            self.assertFalse(record["clean"])
        record = self.worker(Stand(), Model("infra")).run_task(TASK)
        self.assertEqual([a["class"] for a in record["attempts"]], ["infra"])

    def test_a_submit_failure_or_an_attempt_that_does_not_apply_is_infra(self):
        class NoSubmit(Stand):
            def __call__(self, argv, cwd=None, env=None, timeout=None, input=None):
                if "submit" in [str(a) for a in argv]:
                    return 2, "factory_queue: no"
                return super().__call__(argv, cwd, env, timeout, input)

        record = self.worker(NoSubmit(), Model(edit("x\n"))).run_task(TASK)
        self.assertEqual(record["attempts"][0]["detail"][:24], "verify state submit-fail")

        class NoApply(Stand):
            def __call__(self, argv, cwd=None, env=None, timeout=None, input=None):
                if [str(a) for a in argv][:2] == ["git", "apply"] and "export" not in str(cwd):
                    return 1, "patch does not apply"
                return super().__call__(argv, cwd, env, timeout, input)

        record = self.worker(NoApply(), Model(edit("x\n"))).run_task(TASK)
        self.assertIn("does not apply to the worktree", record["attempts"][-1]["detail"])

        class NoExport(Stand):
            def __call__(self, argv, cwd=None, env=None, timeout=None, input=None):
                if [str(a) for a in argv][:2] == ["git", "apply"] and "export" in str(cwd):
                    return 1, "no"
                return super().__call__(argv, cwd, env, timeout, input)

        record = self.worker(NoExport(), Model(edit("x\n"))).run_task(TASK)
        self.assertIn("does not apply to the export", record["attempts"][-1]["detail"])

    def test_something_left_behind_is_an_infra_failure_of_the_task(self):
        tree = self.config.worktrees / "factory-00a00020-x"
        stand = Stand(containers="other-1 /elsewhere\n", leak=True, boxes="SANDBOX AGENT STATUS\nmg-0 shell /elsewhere\n")
        record = self.worker(stand, Model(edit("x\n"))).run_task(TASK)
        self.assertEqual(record["attempts"][-1]["n"], "cleanup")
        self.assertIn("containers left", record["attempts"][-1]["detail"])
        self.assertIn("sandboxes left", record["attempts"][-1]["detail"])
        self.assertFalse(record["clean"])
        with mock.patch.object(fw.verifier, "target_for", return_value=self.config.work):
            self.assertEqual(self.worker(Stand(), Model()).leaks(tree, self.config.work), ["kept target left"])

    def test_a_refused_task_is_skipped_without_a_worktree(self):
        self.refused.add("00a00020")
        record = self.worker(Stand(), Model()).run_task(TASK)
        self.assertEqual((record["outcome"], record["skipped"]), ("skipped", "in the frozen benchmark set"))
        self.assertEqual(self.worker(Stand(), Model()).check({**TASK, "address": "00a00020"}),
                         "in the frozen benchmark set")

    def test_an_empty_selector_answer_refuses_the_task(self):
        with mock.patch.object(fw.port_tasks, "main", return_value=2):
            self.assertEqual(self.worker(Stand(), Model()).check(TASK), "selector exit 2")

    def test_dispatch_waits_only_for_a_task_slot(self):
        slept = []
        worker = fw.Worker(replace(self.config, n_impl=1), runner=Stand(), model=Model(), sleep=slept.append,
                           memory=lambda: 40.0, env=ENV)
        self.assertEqual(worker.verify_slots, 4)
        worker.running = 1
        worker.sleep = lambda s: (slept.append(s), setattr(worker, "running", 0))
        self.assertGreaterEqual(worker.dispatch(), 0)
        self.assertEqual((slept, worker.running), ([15], 1))
        worker.done()
        self.assertEqual(worker.running, 0)

    def test_a_model_slot_counts_only_the_model_runs_and_verifies_going_on(self):
        slept = []
        worker = fw.Worker(replace(self.config, verify_slots=2), runner=Stand(), model=Model(), sleep=slept.append,
                           memory=lambda: 40.0, env=ENV)
        worker.running = 30  # tasks waiting between their model run and their verify hold no memory
        worker.modelling, worker.verifying = 12, 2  # 21.6 GB and 17 GB: one more model run makes 40.4 GB
        worker.sleep = lambda s: (slept.append(s), setattr(worker, "verifying", 1))
        self.assertGreaterEqual(worker.take("model"), 0)
        self.assertEqual((slept, worker.modelling), ([5], 13))
        worker.give("model")
        self.assertEqual(worker.modelling, 12)

    def test_a_verify_slot_waits_for_a_free_slot_for_the_budget_and_for_memory(self):
        free = iter([12.0, 40.0])
        slept = []
        worker = fw.Worker(replace(self.config, verify_slots=2), runner=Stand(), model=Model(), sleep=slept.append,
                           memory=lambda: next(free), env=ENV)
        self.assertGreaterEqual(worker.verify_slot(), 0)  # 12 GB free is below one peak and the reserve
        self.assertEqual((slept, worker.verifying), ([5], 1))
        worker.verify_done()
        worker.verifying = 2  # both slots taken
        worker.memory = lambda: 40.0
        worker.sleep = lambda s: (slept.append(s), setattr(worker, "verifying", 1))
        worker.verify_slot()
        self.assertEqual((slept, worker.verifying), ([5, 5], 2))
        worker.verifying, worker.modelling, worker.verify_slots = 0, 18, 6  # 32.4 GB and a verify pass the budget
        worker.sleep = lambda s: (slept.append(s), setattr(worker, "modelling", 15))
        worker.verify_slot()
        self.assertEqual((slept[-1], worker.verifying), (5, 1))

    def test_a_slot_not_had_in_time_is_an_infra_failure_and_unreadable_memory_leaves_it_to_the_budget(self):
        clock = iter([0.0, 0.0, fw.SLOT_WAIT + 1.0])
        worker = fw.Worker(replace(self.config, verify_slots=1), runner=Stand(), model=Model(), sleep=lambda s: None,
                           memory=lambda: 3.0, env=ENV)
        with mock.patch.object(fw.time, "time", lambda: next(clock)), self.assertRaises(fw.WorkerError) as raised:
            worker.verify_slot()
        self.assertIn("no verify slot within", str(raised.exception))
        worker.memory = lambda: 0.0  # /proc/meminfo unreadable
        self.assertGreaterEqual(worker.verify_slot(), 0)
        self.assertEqual(fw.verify_slots_for(0.0), 4)  # the budget over one peak

    def test_a_model_slot_never_had_makes_the_attempt_infra(self):
        worker = self.worker(Stand(), Model(edit("x\n")))
        with mock.patch.object(worker, "take", side_effect=fw.WorkerError("no model slot within 1800s")):
            record = worker.run_task(TASK)
        self.assertEqual([(a["class"], a.get("detail")) for a in record["attempts"]],
                         [("infra", "no model slot within 1800s")])

    def test_the_verify_slots_follow_the_memory(self):
        self.assertEqual([fw.verify_slots_for(gb) for gb in (1.0, 13.5, 24.0, 34.0, 46.0, 200.0)], [1, 1, 2, 3, 4, 4])
        with mock.patch.object(fw, "VERIFY_PEAK_GB", 1.0):
            self.assertEqual(fw.verify_slots_for(200.0), fw.VERIFY_SLOTS_MAX)


class StaticGate(Base):
    VERDICT = json.dumps({"family": "things", "pass": False, "checks": [], "failures": [
        {"rule": "typed-call-plain", "file": "crates/engine-typed/src/thing.rs", "line": 3, "message": "plain call",
         "fix": "use typed_call!"}]})

    def test_a_run_whose_static_gate_failed_keeps_its_code_and_the_next_prompt_gets_the_gates_lines(self):
        model = Model(("check-failed", edit("first\n"), "noise\n" + self.VERDICT), edit("first\nsecond\n"))
        record = self.worker(Stand(), model).run_task(TASK)
        first = record["attempts"][0]
        self.assertEqual((first["class"], first["feedback"]), ("model-wrong", [
            "typed-call-plain crates/engine-typed/src/thing.rs:3: plain call -> fix: use typed_call!"]))
        self.assertTrue(first["detail"].startswith("static gate: typed-call-plain"))
        self.assertIn("typed-call-plain crates/engine-typed/src/thing.rs:3", model.requests[1]["prompt"])
        self.assertEqual(model.requests[1]["base"], "attempt-1")  # the retry starts from its own code
        self.assertEqual(record["outcome"], "accepted")

    def test_a_static_gate_with_no_verdict_still_says_so_and_a_harness_error_in_it_is_infra(self):
        model = Model(("check-failed", edit("x\n"), "Segmentation fault\n"), ("check-failed", edit("y\n"), None),
                      edit("z\n"))
        record = self.worker(Stand(), model).run_task(TASK)
        self.assertEqual([a["feedback"] for a in record["attempts"][:2]], [[fw.STATIC_FAILED], [fw.STATIC_FAILED]])
        broken = json.dumps({"family": "things", "pass": False, "checks": [], "failures": [
            {"rule": "clippy", "file": "Cargo.toml", "line": 1, "message": "python3: can't open file 'x.py'",
             "fix": "fix the warning"}]})
        record = self.worker(Stand(), Model(("check-failed", edit("x\n"), broken))).run_task(TASK)
        self.assertEqual([a["class"] for a in record["attempts"]], ["infra"])
        self.assertEqual(fw.static_feedback({"check": {"output_path": "/nowhere/check.txt"}}), [fw.STATIC_FAILED])

    def test_a_failed_static_gate_that_changed_nothing_is_a_wrong_attempt_without_a_diff(self):
        def nothing(request):
            gw = Path(tempfile.mkdtemp())
            shutil.rmtree(gw)
            subprocess.run(["git", "clone", "-q", "--branch", request["base"], request["repo"], str(gw)], check=True,
                           capture_output=True, env=ENV)
            return gw
        record = self.worker(Stand(), Model(("check-failed", nothing, self.VERDICT), edit("x\n"))).run_task(TASK)
        self.assertEqual((record["attempts"][0]["class"], record["attempts"][0]["detail"]), ("model-wrong", "model-error"))


class Slots(Base):
    def test_every_task_of_a_slot_works_at_the_same_path_and_a_held_slot_is_skipped(self):
        stand = Stand()
        worker = self.worker(stand, Model(edit("x\n"), edit("y\n")))
        self.assertEqual(worker.run_task(TASK)["outcome"], "accepted")
        first = stand.tree
        self.assertEqual(worker.run_task({**TASK, "address": "00a00030"})["outcome"], "accepted")
        self.assertEqual((stand.tree, Path(first).name), (first, "factory-slot-0"))
        with worker.worktree_slot() as held, self.worker(Stand(), Model()).worktree_slot() as other:
            self.assertEqual((held.name, other.name), ("factory-slot-0", "factory-slot-1"))

    def test_a_worktree_a_killed_task_left_at_the_path_is_removed_first(self):
        left = self.config.worktrees / "factory-slot-0"
        git(self.clone, "worktree", "add", "-q", str(left), "-b", "left", "fork")
        (left / "junk.txt").write_text("x", encoding="utf-8")
        record = self.worker(Stand(), Model(edit("x\n"))).run_task(TASK)
        self.assertEqual((record["outcome"], record["clean"]), ("accepted", True))
        self.assertFalse((left / "junk.txt").exists())

    def test_a_slot_path_that_cannot_be_removed_is_skipped_and_the_locks_sit_beside_the_slots(self):
        stuck = self.config.worktrees / "factory-slot-0"
        stuck.mkdir()
        with mock.patch.object(fw.shutil, "rmtree"), self.worker(Stand(), Model()).worktree_slot() as path:
            self.assertEqual(path.name, "factory-slot-1")
        self.assertTrue((self.config.worktrees / ".factory-slot-locks" / "slot-1.lock").is_file())

    def test_a_harness_error_inside_the_slot_is_the_attempts_own_not_a_missing_slot(self):
        worker = self.worker(Stand(), Model())
        with mock.patch.object(worker, "attempts_in", side_effect=fw.WorkerError("inner")), \
                self.assertRaises(fw.WorkerError):
            worker.attempts(TASK, {"attempts": []})

    def test_no_free_slot_is_an_infra_failure_that_makes_nothing(self):
        with mock.patch.object(fw, "WORKTREE_SLOTS", 1), self.worker(Stand(), Model()).worktree_slot():
            stand = Stand()
            record = self.worker(stand, Model()).run_task(TASK)
        self.assertEqual([(a["class"], a["detail"]) for a in record["attempts"]],
                         [("infra", "no free worktree slot of 1")])
        self.assertFalse(any("add" in c for c in stand.calls if c[0] == "git"))


SETTINGS = {"jobs": "4", "mem": "2G", "target_dir": "/t", "lock": "/l", "wrapper": "", "sccache_dir": "",
            "flock": True, "capped": True, "slots": 3}


class FakeDaemon:
    """The build daemon as preflight sees it: its status, and whether a stop works."""

    def __init__(self, status, stops=True):
        self.status, self.stops, self.stopped = status, stops, 0
        self.prefix = fw.build_daemon.prefix

    def daemon_status(self, env):
        return self.status

    def Config(self, env):
        return mock.Mock(describe=lambda: {**SETTINGS, "cargo": self.prefix(env.get("NV_BUILD_CARGO", "cargo")),
                                           "warnings": ["derived, never compared"]})

    def stop_daemon(self, env):
        self.stopped += 1
        return self.stops


class Preflight(Base):
    def env(self, cargo, slots="1"):
        return {"PATH": os.environ["PATH"], "NV_BUILD_CARGO": cargo, "NV_BUILD_SLOTS": slots}

    def test_a_cargo_script_that_is_gone_or_a_program_not_on_the_path_stops_the_run_before_any_task(self):
        with self.assertRaises(fw.WorkerError) as raised:
            fw.preflight(self.env(f"{sys.executable} /gone/bench-run/scripts/fork/verifier.py cargo --"), 1,
                         FakeDaemon({"running": False}))
        self.assertIn("/gone/bench-run/scripts/fork/verifier.py", str(raised.exception))
        with self.assertRaises(fw.WorkerError) as raised:
            fw.preflight(self.env("no-such-program-anywhere --x"), 1, FakeDaemon({"running": False}))
        self.assertIn("not on the PATH: no-such-program-anywhere", str(raised.exception))
        script = Path(self.tmp.name) / "verifier.py"
        script.write_text("", encoding="utf-8")
        self.assertEqual(fw.preflight(self.env(f"{sys.executable} {script} cargo --"), 1,
                                      FakeDaemon({"running": False})), [])
        self.assertEqual(fw.preflight({"PATH": os.environ["PATH"]}, 3, FakeDaemon({"running": False})), [])

    def test_slots_that_are_no_positive_number_are_refused_and_few_slots_are_a_warning(self):
        for raw in ("many", "0", "-2"):
            with self.assertRaises(fw.WorkerError) as raised:
                fw.preflight(self.env("cargo", raw), 1, FakeDaemon({"running": False}))
            self.assertIn(f"NV_BUILD_SLOTS={raw!r} is not a positive number", str(raised.exception))
        warnings = fw.preflight({"PATH": os.environ["PATH"], "NV_BUILD_SLOTS": "1"}, 4, FakeDaemon({"running": False}))
        self.assertEqual(warnings, [("NV_BUILD_SLOTS=1 is below the 4 verify slots: the verifies queue in the build "
                                     "daemon")])

    def test_a_running_daemon_is_compared_on_every_setting_and_stopped_only_when_idle(self):
        cargo = f"{sys.executable} -c pass"
        mine = {**SETTINGS, "cargo": fw.build_daemon.prefix(cargo), "warnings": ["other words"]}
        same = FakeDaemon({"config": mine, "active": 0, "queued": 0})
        self.assertEqual(fw.preflight(self.env(cargo), 1, same), [])  # the warnings are never compared
        self.assertEqual(same.stopped, 0)
        for key, other in (("cargo", ["python3", "/gone/verifier.py"]), ("sccache_dir", "/elsewhere"),
                           ("capped", False), ("wrapper", "sccache")):
            idle = FakeDaemon({"config": {**mine, key: other}, "active": 0, "queued": 0})
            warnings = fw.preflight(self.env(cargo), 1, idle)
            self.assertEqual(idle.stopped, 1, key)
            self.assertIn(f"another {key}: it was idle and is stopped", warnings[0])
        busy = FakeDaemon({"config": {**mine, "slots": 1}, "active": 1, "queued": 2})
        with self.assertRaises(fw.WorkerError) as raised:
            fw.preflight(self.env(cargo), 1, busy)
        self.assertIn("another slots than the variables say and 3 build(s) in hand", str(raised.exception))
        self.assertEqual(busy.stopped, 0)  # another worker's builds are never cut off
        stuck = FakeDaemon({"config": {**mine, "jobs": "8"}}, stops=False)
        with self.assertRaises(fw.WorkerError) as raised:
            fw.preflight(self.env(cargo), 1, stuck)
        self.assertIn("did not stop", str(raised.exception))
        for unknown in ({}, {"running": True}, {"config": "text"}):
            with self.assertRaises(fw.WorkerError) as raised:
                fw.preflight(self.env(cargo), 1, FakeDaemon(unknown))
            self.assertIn("a status without its configuration", str(raised.exception))


class Breaker(Base):
    def infra(self):
        return lambda request: (_ for _ in ()).throw(fw.WorkerError("python3: can't open file 'verifier.py'"))

    def test_three_tasks_in_a_row_that_fail_as_infra_stop_the_run_with_the_common_detail(self):
        worker = self.worker(Stand(), self.infra())
        records = [worker.run_task({**TASK, "address": f"00a000{i}0"}) for i in range(5)]
        self.assertEqual([r["outcome"] for r in records], ["rejected"] * 3 + ["halted"] * 2)
        self.assertIn("3 tasks in a row failed as infra; the last: python3: can't open file", worker.halted)
        self.assertEqual(records[3]["skipped"], worker.halted)
        self.assertEqual([r["outcome"] for r in worker.run_all([TASK])], ["halted"])  # and no deferred round

    def test_a_task_that_is_not_all_infra_resets_the_count(self):
        model = Model(edit("x\n"))
        worker = self.worker(Stand(), model)
        worker.infra_streak = 2
        self.assertEqual(worker.run_task(TASK)["outcome"], "accepted")
        self.assertEqual((worker.infra_streak, worker.halted), (0, None))
        worker.count_infra({"attempts": [{"class": "infra"}]})  # no detail at all
        worker.count_infra({"attempts": [{"class": "infra"}]})
        worker.count_infra({"attempts": [{"class": "infra"}]})
        self.assertEqual(worker.halted, "3 tasks in a row failed as infra; the last: no detail")

    def test_a_halted_tick_leaves_its_tasks_in_the_queue_and_the_commands_say_so(self):
        state = Path(self.tmp.name) / "done.txt"
        self.config = replace(self.config, n_impl=1)  # one at a time: the breaker trips before the fourth starts
        worker = self.worker(Stand(), self.infra())
        out = io.StringIO()
        worker.infra_streak = 2  # the next task's all-infra failure trips the breaker
        with mock.patch("sys.stderr", io.StringIO()) as err:
            code = fw.tick(worker, [{**TASK, "address": "00a00000"}], state, out)
            again = fw.tick(worker, [{**TASK, "address": "00a00010"}], state, out)
        self.assertEqual((code, again), (fw.HALTED, fw.HALTED))
        self.assertIn("stopped: 3 tasks in a row", err.getvalue())
        self.assertEqual(state.read_text(encoding="utf-8").split(), ["00a00000"])  # the halted one stays queued
        tasks = Path(self.tmp.name) / "tasks.jsonl"
        tasks.write_text("".join(json.dumps({**TASK, "address": a}) + "\n"
                                 for a in ("00a00030", "00a00040", "00a00050", "00a00060")), encoding="utf-8")
        args = ["--tasks", str(tasks), "--pool",
                str(self.config.pool), "--work", str(Path(self.tmp.name) / "w"), "--n-impl", "1"]
        with mock.patch("sys.stderr", io.StringIO()) as err:
            ran = io.StringIO()
            self.assertEqual(fw.main(["run", *args], out=ran,
                                     worker_factory=lambda c: self.worker(Stand(), self.infra()),
                                     check=lambda env, slots: ["few slots"]), fw.HALTED)
        self.assertIn("warning: few slots", err.getvalue())
        with mock.patch("sys.stderr", io.StringIO()) as err:
            refused = fw.main(["run", *args], out=io.StringIO(), worker_factory=lambda c: self.worker(Stand(), Model()),
                              check=mock.Mock(side_effect=fw.WorkerError("NV_BUILD_CARGO names a script that does not exist")))
        self.assertEqual(refused, 2)
        self.assertIn("does not exist", err.getvalue())

    def test_a_builds_own_missing_file_or_permission_error_stays_the_models_feedback(self):
        for line in (("clippy crates/engine-typed/src/a.rs:3: error: couldn't read `data.bin`: No such file or directory "
                      "(os error 2) -> fix: fix the warning at that line; do not allow it"),
                     ("diff crates/engine/tests/typed_fx.rs:9: case one differs from the original: Permission denied "
                      "-> fix: make the typed code return what the original does"),
                     "clippy crates/engine-typed/src/a.rs:4: sh: frob: command not found -> fix: fix the warning"):
            self.assertEqual(fw.verdict_class({"state": "retry", "feedback": [line]})[0], "model-wrong", line)
        for line in ("clippy Cargo.toml:1: verifier: no exit status from the container (docker exit 125) -> fix: x",
                     "clippy Cargo.toml:1: build daemon: request failed: OSError() -> fix: x",
                     ("diff crates/engine/tests/typed_fx.rs:1: Traceback (most recent call last): File "
                      "\"scripts/fork/family_lab.py\", line 3 -> fix: x")):
            self.assertEqual(fw.verdict_class({"state": "retry", "feedback": [line]})[0], "infra", line)

    def test_a_real_traceback_of_our_scripts_is_infra_as_the_gate_reports_it(self):
        import factory_queue
        import port_check
        # a script of ours that cannot import its sibling: the gate keeps only the last line of the output
        script = "import sys; sys.path.insert(0, '/nowhere/scripts/fork'); import verifier"
        done = subprocess.run([sys.executable, "-I", "-c", script], capture_output=True, text=True, check=False,
                              cwd=self.tmp.name)
        found = port_check.from_tool("clippy", 1, done.stderr, "fix the warning at that line; do not allow it",
                                     "Cargo.toml")
        lines = factory_queue.feedback_lines({"failures": found})
        self.assertIn("ModuleNotFoundError: No module named 'verifier'", lines[0])
        self.assertEqual(fw.verdict_class({"state": "retry", "feedback": lines})[0], "infra")

    def test_each_line_of_a_split_traceback_of_ours_is_infra_and_others_stay_feedback(self):
        ours = ["Traceback (most recent call last): File \"/x/scripts/fork/family_lab.py\", line 3",
                "clippy Cargo.toml:1: File \"/x/scripts/fork/port_check.py\", line 80, in run -> fix: x",
                ("clippy Cargo.toml:1: FileNotFoundError: [Errno 2] No such file or directory: '/x/scripts/fork/"
                 "verifier.py' -> fix: x"),
                "clippy Cargo.toml:1: ModuleNotFoundError: No module named 'build_daemon' -> fix: x",
                "clippy Cargo.toml:1: ModuleNotFoundError: No module named 'model_pool.sub' -> fix: x"]
        for line in ours:
            self.assertTrue(fw.harness_error(line), line)
        theirs = ["clippy crates/engine-typed/src/a.rs:3: Traceback (most recent call last): in a doc comment -> fix: x",
                  "clippy Cargo.toml:1: ModuleNotFoundError: No module named 'numpy' -> fix: x",
                  "clippy crates/engine-typed/src/a.rs:3: error: couldn't read `x`: No such file or directory -> fix: x"]
        for line in theirs:
            self.assertFalse(fw.harness_error(line), line)

    def test_a_harness_error_in_the_gate_output_is_infra_and_never_model_feedback(self):
        lines = [("clippy Cargo.toml:1: python3: can't open file 'scripts/fork/verifier.py': [Errno 2] No such file "
                  "or directory -> fix: fix the warning at that line; do not allow it")]
        self.assertEqual(fw.verdict_class({"state": "retry", "feedback": lines})[0], "infra")
        stand = Stand(verdicts=[{"state": "retry", "feedback": lines}])
        model = Model(edit("x\n"), edit("y\n"))
        record = self.worker(stand, model).run_task(TASK)
        self.assertEqual([a["class"] for a in record["attempts"]], ["infra"])
        self.assertEqual(len(model.requests), 1)  # no second prompt carries the harness's text


class Pool(Base):
    def test_the_pool_step_runs_the_free_pool_and_the_wait_follows_the_first_parked_model(self):
        with mock.patch.object(fw.model_pool, "run_pool", return_value=(0, {"class": "ok"})) as run_pool:
            self.assertEqual(self.worker(Stand(), None).pool_step({"workflow": "w"}), (0, {"class": "ok"}))
        self.assertEqual(run_pool.call_args.kwargs["timeout"], fw.MODEL_TIMEOUT)
        worker = self.worker(Stand(), None)
        self.assertEqual(worker.until_healthy(), 30.0)
        fw.model_pool.Health(self.config.health).park("free/m", seconds=600)
        self.assertGreater(worker.until_healthy(), 500)

    def test_an_allowed_subsidised_route_runs_and_its_park_counts_by_route(self):
        paid = {"client": "pi-vibe", "model": "ds-flash", "family": "ds", "cost_class": "subsidised"}
        self.config.pool.write_text(json.dumps([paid]), encoding="utf-8")
        worker = self.worker(Stand(), None)
        with mock.patch.dict(os.environ, {fw.model_pool.PAID_ENV: ""}), self.assertRaises(ValueError):
            worker.pool_step({"workflow": "w"})
        worker.config.allow_paid = ("ds-flash",)
        with mock.patch.object(fw.model_pool, "run_pool", return_value=(0, {"class": "ok"})) as run_pool:
            worker.pool_step({"workflow": "w"})
        self.assertEqual(run_pool.call_args.args[0], [paid])
        fw.model_pool.Health(self.config.health).park("pi-vibe:ds-flash", seconds=600)
        self.assertGreater(worker.until_healthy(), 500)


class LastAttempt(Base):
    """The third attempt of a task runs on the last-attempt pool (Claude Haiku), or on the normal pool."""

    def wrong(self):
        return {"state": "retry", "infra": 0, "gate": "fast", "feedback": ["diff crates/engine/tests/typed_things.rs:2: x"]}

    def test_the_third_attempt_runs_on_haiku_and_the_first_two_on_the_pool(self):
        pool = Model(edit("pub fn one() {}\n"), edit("pub fn two() {}\n"))
        haiku = Model(edit("pub fn three() {}\n"))
        record = self.worker(Stand([self.wrong(), self.wrong(), {"state": "accepted"}]), pool,
                             last_model=haiku).run_task(TASK)
        self.assertEqual([a["pool"] for a in record["attempts"]], ["pool", "pool", "last"])
        self.assertEqual((len(pool.requests), len(haiku.requests)), (2, 1))
        self.assertIn("typed_things.rs:2", haiku.requests[0]["prompt"])  # Haiku gets the feedback too
        self.assertEqual(record["outcome"], "accepted")

    def test_haiku_unavailable_or_refusing_falls_back_to_the_pool(self):
        for haiku in (Model("model-unavailable"), lambda request: (fw.model_pool.GATEWAY_INFRA, {
                "class": "infra", "tries": [{"model": "claude-haiku-5-5", "class": "infra",
                                             "reason": "policy-refused the route"}]})):
            self.config.attempts = 2
            pool = Model("model-timeout", edit("pub fn one() {}\n"))
            record = self.worker(Stand(), pool, last_model=haiku).run_task(TASK)
            self.assertEqual([(a["pool"], a["class"]) for a in record["attempts"]],
                             [("pool", "model-timeout"), ("last>pool", "ok")])
            self.assertEqual(len(pool.requests), 2)
            self.assertEqual(len(record["attempts"][1]["tries"]), 2)  # both pools' tries are kept

    def test_a_last_pool_that_cannot_be_loaded_falls_back_and_none_can_be_asked_for(self):
        self.config.last_pool = Path(self.tmp.name) / "missing.json"
        worker = self.worker(Stand(), Model("model-error"))
        worker.last_model = worker.last_pool_step
        self.assertEqual(worker.run_model({"workflow": "w"}, 3)[2], "last>pool")
        haiku = Model("model-error")
        worker = self.worker(Stand(), Model(*["model-error"] * 4), last_model=haiku)
        self.assertEqual([worker.run_model({}, n)[2] for n in (1, 2)], ["pool", "pool"])  # only the last attempt
        self.config.last_attempt = False
        self.assertEqual(worker.run_model({}, 3)[2], "pool")
        self.config.last_attempt, self.config.attempts = True, 1
        self.assertEqual(worker.run_model({}, 1)[2], "pool")  # a single attempt is no last attempt to fall back on
        self.assertEqual(haiku.requests, [])

    def test_a_bad_last_pool_file_fails_the_preflight_instead_of_falling_back_on_every_task(self):
        worker = self.worker(Stand(), None)
        fw.checked(worker, lambda env, slots: [])  # the default pool is fine
        for text in ("{not json", "[]", '["x"]'):
            bad = Path(self.tmp.name) / "bad.json"
            bad.write_text(text, encoding="utf-8")
            worker.config.last_pool = bad
            with self.assertRaisesRegex(fw.WorkerError, "--last-attempt-pool"):
                fw.checked(worker, lambda env, slots: [])
        worker.config.last_pool = Path(self.tmp.name) / "missing.json"
        with self.assertRaises(fw.WorkerError):
            fw.checked(worker, lambda env, slots: [])
        worker.config.last_attempt = False  # no last attempt: the file is never read
        fw.checked(worker, lambda env, slots: [])

    def test_a_wrong_answer_from_haiku_is_its_own_attempt_not_a_fallback(self):
        self.config.attempts = 2
        pool, haiku = Model("model-timeout"), Model("model-no-change")
        record = self.worker(Stand(), pool, last_model=haiku).run_task(TASK)
        self.assertEqual([(a["pool"], a["class"]) for a in record["attempts"]],
                         [("pool", "model-timeout"), ("last", "model-wrong")])
        self.assertEqual(len(pool.requests), 1)

    def test_the_default_last_pool_is_haiku_on_the_claude_client_allowed_by_name(self):
        worker = self.worker(Stand(), None)
        with mock.patch.dict(os.environ, {fw.model_pool.PAID_ENV: ""}):
            self.assertEqual(worker.last_pool(), [{"client": "claude", "model": "claude-haiku-5-5",
                                                   "family": "anthropic", "cost_class": "subsidised"}])
            with mock.patch.object(fw.model_pool, "run_pool", return_value=(0, {"class": "ok"})) as run_pool:
                self.assertEqual(worker.last_pool_step({"workflow": "w"}), (0, {"class": "ok"}))
        self.assertEqual(run_pool.call_args.args[0][0]["model"], "claude-haiku-5-5")
        other = Path(self.tmp.name) / "last.json"
        other.write_text(json.dumps([{"client": "pi-free", "model": "free/x", "family": "x"}]), encoding="utf-8")
        worker.config.last_pool = other
        self.assertEqual(worker.last_pool()[0]["model"], "free/x")
        other.write_text(json.dumps([{"client": "pi-auto", "model": "free/x", "family": "x"}]), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "never runs pi-auto"):
            worker.last_pool()

    def test_the_options_choose_the_last_pool(self):
        made = []

        def factory(config):
            made.append(config)
            raise ValueError("stop here")

        tasks = Path(self.tmp.name) / "tasks.jsonl"
        tasks.write_text("", encoding="utf-8")
        base = ["run", "--tasks", str(tasks), "--pool", str(self.config.pool)]
        for extra, want in (([], (True, None)), (["--last-attempt-pool", "p.json"], (True, Path("p.json"))),
                            (["--no-last-attempt-pool"], (False, None))):
            self.assertEqual(fw.main([*base, *extra], out=io.StringIO(), worker_factory=factory), 2)
            self.assertEqual((made[-1].last_attempt, made[-1].last_pool), want)


class Defaults(Base):
    def test_a_worktree_finds_its_main_clone_so_task_worktrees_go_beside_it(self):
        tree = Path(self.tmp.name) / "worktrees" / "clone" / "lead"
        git(self.clone, "worktree", "add", "-q", str(tree), "-b", "lead", "fork")
        self.assertEqual(fw.main_clone(tree), self.clone.resolve())
        self.assertEqual(fw.main_clone(self.clone), self.clone.resolve())
        self.assertEqual(fw.default_worktrees(self.clone), Path(self.tmp.name) / "worktrees" / "clone")
        outside = Path(self.tmp.name) / "plain"
        outside.mkdir()
        self.assertEqual(fw.main_clone(outside, runner=lambda argv, cwd=None: (128, "fatal")), outside)
        bare = fw.main_clone(outside, runner=lambda argv, cwd=None: (0, "/srv/repo.git\n"))
        self.assertEqual(bare, Path("/srv/repo.git"))


class Commands(Base):
    def tasks_file(self, *addresses):
        path = Path(self.tmp.name) / "tasks.jsonl"
        path.write_text("".join(json.dumps({**TASK, "address": a}) + "\n" for a in addresses), encoding="utf-8")
        return path

    def test_a_tick_takes_the_next_tasks_and_says_null_when_none_is_left(self):
        state = Path(self.tmp.name) / "done.txt"
        worker = self.worker(Stand(), Model(edit("x\n"), edit("y\n")))
        out = io.StringIO()
        self.assertEqual(fw.tick(worker, fw.load_tasks(self.tasks_file("00a00020", "00a00030")), state, out), 0)
        self.assertEqual(state.read_text(encoding="utf-8").split(), ["00a00020", "00a00030"])
        out = io.StringIO()
        self.assertEqual(fw.tick(worker, fw.load_tasks(self.tasks_file("00a00020")), state, out), 0)
        self.assertEqual(out.getvalue().strip(), "null")

    def test_a_deferred_task_waits_for_its_retry_time_and_is_never_marked_done(self):
        self.config.attempts, self.config.unavailable_waits = 1, 0
        state = Path(self.tmp.name) / "done.txt"
        tasks = fw.load_tasks(self.tasks_file("00a00020"))
        worker = self.worker(Stand(), Model("model-unavailable", edit("x\n")))
        self.assertEqual(fw.tick(worker, tasks, state, io.StringIO()), fw.LIMITED)
        self.assertFalse(state.is_file() and "00a00020" in state.read_text(encoding="utf-8"))
        deferred = json.loads((state.parent / "deferred.json").read_text(encoding="utf-8"))
        self.assertIn("00a00020", deferred)
        out = io.StringIO()
        self.assertEqual(fw.tick(worker, tasks, state, out, now=deferred["00a00020"] - 1), 0)
        self.assertEqual(out.getvalue().strip(), "null")  # not before its time
        out = io.StringIO()
        self.assertEqual(fw.tick(worker, tasks, state, out, now=deferred["00a00020"] + 1), 0)
        self.assertEqual(json.loads(out.getvalue())["outcome"], "accepted")
        self.assertNotIn("00a00020", json.loads((state.parent / "deferred.json").read_text(encoding="utf-8")))
        self.assertIn("00a00020", state.read_text(encoding="utf-8"))

    def test_run_tries_deferred_tasks_again_after_the_wait(self):
        self.config.attempts, self.config.unavailable_waits = 1, 0
        slept = []
        worker = fw.Worker(self.config, runner=Stand(), model=Model("model-unavailable", edit("x\n")),
                           sleep=slept.append, memory=lambda: 40.0, env=ENV)
        records = worker.run_all([TASK])
        self.assertEqual([r["outcome"] for r in records], ["accepted"])
        self.assertTrue(slept)
        worker = fw.Worker(self.config, runner=Stand(), model=Model(*["model-unavailable"] * 9),
                           sleep=lambda s: None, memory=lambda: 40.0, env=ENV)
        self.assertEqual([r["outcome"] for r in worker.run_all([TASK])], ["deferred"])  # bounded rounds

    def test_a_tick_where_no_model_could_try_exits_limited(self):
        self.config.unavailable_waits = 0
        self.config.attempts = 1
        worker = self.worker(Stand(), Model("model-unavailable", "model-unavailable"))
        state = Path(self.tmp.name) / "done.txt"
        self.assertEqual(fw.tick(worker, fw.load_tasks(self.tasks_file("00a00020", "00a00030")), state,
                                 io.StringIO()), fw.LIMITED)

    def test_the_command_line_runs_and_ticks_with_the_chosen_tuning(self):
        seen = []

        def factory(config):
            seen.append(config)
            return self.worker(Stand(), Model(edit("x\n")))

        args = ["--tasks", str(self.tasks_file("00a00020")), "--pool", str(self.config.pool),
                "--work", str(Path(self.tmp.name) / "w")]
        out = io.StringIO()
        self.assertEqual(fw.main(["run", *args], out=out, worker_factory=factory), 0)
        self.assertEqual(json.loads(out.getvalue())["outcome"], "accepted")
        self.assertEqual((seen[0].n_impl, seen[0].attempts, seen[0].model_timeout, seen[0].lab_timeout),
                         (12, 3, 660, 180))
        self.assertEqual(seen[0].verify_slots, 0)
        self.assertEqual(fw.main(["tick", *args, "--no-full"], out=io.StringIO(), worker_factory=factory), 0)
        self.assertFalse(seen[1].full)
        self.assertEqual(seen[0].allow_paid, ())
        self.assertEqual(fw.main(["run", *args, "--allow-paid", "ds-flash"], out=io.StringIO(),
                                 worker_factory=factory), 0)
        self.assertEqual(seen[2].allow_paid, ("ds-flash",))
        self.assertEqual((seen[0].status, seen[0].ledger), (None, None))
        self.assertEqual(fw.main(["run", *args, "--status", "/nowhere/s.json", "--cost-ledger", "/nowhere/l.jsonl"],
                                 out=io.StringIO(), worker_factory=factory), 0)
        self.assertEqual((seen[3].status, seen[3].ledger), (Path("/nowhere/s.json"), Path("/nowhere/l.jsonl")))
        self.assertEqual(fw.main(["run", "--tasks", "/nowhere", "--pool", "p"], worker_factory=factory), 2)
        works = factory_registry.registered(factory_registry.registry_path())[0]
        mine = [w for w in works if w[0] == Path(self.tmp.name) / "w"]
        self.assertEqual(mine, [(Path(self.tmp.name) / "w", "trial")])  # registered once, however many runs

    def test_the_script_runs_as_a_command(self):
        done = subprocess.run([sys.executable, "-I", str(HERE.parent / "factory_worker.py"), "run", "--tasks",
                               "/nowhere", "--pool", "/nowhere"], capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 2)


class LiveStatus(Base):
    """The status file a dashboard reads, and the cost of every try."""

    def status(self):
        return json.loads((self.config.work / "status.json").read_text(encoding="utf-8"))

    def test_the_status_file_follows_each_stage_and_empties_when_the_task_ends(self):
        seen = {}

        class Watching(Stand):
            def __call__(inner, argv, cwd=None, env=None, timeout=None, input=None):
                if "verify" in [str(a) for a in argv] and "verify" not in seen:
                    seen["verify"] = self.status()
                return super().__call__(argv, cwd, env, timeout, input)

        tokens = {"input": 2_000_000, "cached": 1_000_000, "output": 1_000_000}

        def answer(request):
            seen["model"] = self.status()
            change = edit("pub fn one() {}\n")(request)
            return 0, {"class": "ok", "model": "free/m", "client": "c", "result": {"status": "ok", "worktree": str(change)},
                       "tries": [{"model": "free/m", "client": "c", "cost_class": "free", "class": "ok", "seconds": 3,
                                  "reason": "", "cost_usd": 0.0, "tokens": tokens, "started": 100.0}]}

        record = self.worker(Watching(), answer).run_task(TASK)
        self.assertEqual(record["outcome"], "accepted")
        model = seen["model"]
        task = model["tasks"][0]
        self.assertEqual((task["address"], task["family"], task["stage"], task["attempt"], task["attempts"]),
                         ("00a00020", "things", "model", 1, 3))
        self.assertTrue(task["slot"].startswith("factory-slot-"))
        self.assertEqual((task["model"], task["client"], task["route_known"]), ("free/m", "c", False))  # the pool's first
        self.assertEqual((model["modelling"], model["verifying"], model["loop_gb"]), (1, 0, fw.MODEL_GB))
        self.assertEqual((model["budget_gb"], model["pid"]), (fw.LOOP_BUDGET_GB, os.getpid()))
        verify = seen["verify"]["tasks"][0]
        self.assertEqual((verify["stage"], verify["route_known"], seen["verify"]["verifying"]), ("verify", True, 1))
        self.assertEqual(self.status()["tasks"], [])
        # the log keeps every field of the try, and each attempt its times
        attempt = self.log()[0]["attempts"][0]
        self.assertEqual((attempt["client"], attempt["tries"][0]["tokens"], attempt["tries"][0]["cost_class"]),
                         ("c", tokens, "free"))
        self.assertLessEqual(attempt["started"], attempt["ended"])
        # one ledger line per try, with what the free route reported and its estimate at list price (none for `m`)
        ledger = [json.loads(line) for line in (self.config.work / "cost-ledger.jsonl").read_text().splitlines()]
        self.assertEqual([(l["purpose"], l["subject"], l["attempt"], l["cost_usd"], l["at"]) for l in ledger],
                         [("implement", "00a00020", 1, 0.0, 100.0)])
        self.assertIsNone(ledger[0]["estimated_usd"])

    def test_the_route_shown_is_the_first_healthy_pool_entry_and_none_when_every_one_is_parked(self):
        worker = self.worker(Stand(), Model())
        self.assertEqual(worker.candidate(), {"model": "free/m", "client": "c"})
        fw.model_pool.Health(self.config.health).park("free/m")
        self.assertEqual(worker.candidate(), {})
        self.config.pool.write_text("not json", encoding="utf-8")
        self.assertEqual(worker.candidate(), {})

    def test_a_status_or_ledger_that_cannot_be_written_never_fails_the_task(self):
        self.config.work.mkdir(parents=True)
        (self.config.work / "status.json").mkdir()  # a directory where the file goes
        (self.config.work / "cost-ledger.jsonl").mkdir()
        worker = self.worker(Stand(), Model())
        with mock.patch("sys.stderr", new_callable=io.StringIO) as err:
            worker.stage("00a00020", stage="setup")
            worker.record_costs("00a00020", 1, [{"model": "free/m", "class": "ok"}])
        self.assertIn("cost ledger", err.getvalue())
        self.assertEqual([p.name for p in self.config.work.iterdir() if p.name.endswith(".tmp")], [])

    def test_a_status_or_ledger_line_that_cannot_be_serialized_is_skipped_with_a_line_on_stderr(self):
        worker = self.worker(Stand(), Model())
        with mock.patch("sys.stderr", new_callable=io.StringIO) as err:
            worker.stage("00a00020", stage="setup", odd=object())  # not JSON: a TypeError
            worker.record_costs("00a00020", 1, [{"model": "free/m", "class": object()}])
            worker.record_costs("00a00020", 1, [{"model": "free/m", "class": "ok", "started": "soon"}])
            worker.record_costs("00a00020", 1, [{"model": "free/m", "class": "ok",
                                                 "tokens": {"input": float("inf"), "output": float("nan")}}])
        self.assertIn("status file skipped", err.getvalue())
        self.assertEqual(err.getvalue().count("cost ledger"), 2)
        self.assertFalse((self.config.work / "status.json").exists())
        self.assertEqual([p.name for p in self.config.work.iterdir() if p.name.endswith(".tmp")], [])
        lines = [json.loads(l) for l in (self.config.work / "cost-ledger.jsonl").read_text().splitlines()]
        self.assertEqual([l["tokens"] for l in lines], [None])  # an infinite count is unknown, and the line is kept
        with mock.patch.object(fw.json, "dumps", side_effect=OverflowError("too big")), \
                mock.patch("sys.stderr", new_callable=io.StringIO) as err:
            worker.stage("00a00020", stage="model")
        self.assertIn("too big", err.getvalue())

    def test_one_bad_try_does_not_drop_the_good_tries_of_the_same_attempt(self):
        worker = self.worker(Stand(), Model())
        with mock.patch("sys.stderr", new_callable=io.StringIO) as err:
            worker.record_costs("00a00020", 1, [{"model": "free/a", "class": "ok"},
                                                {"model": "free/b", "class": "ok", "started": "soon"},
                                                {"model": "free/c", "class": "ok"}])
        self.assertEqual(err.getvalue().count("cost ledger"), 1)
        lines = [json.loads(l) for l in (self.config.work / "cost-ledger.jsonl").read_text().splitlines()]
        self.assertEqual([l["model"] for l in lines], ["free/a", "free/c"])

    def test_a_missing_price_table_makes_every_estimate_unknown(self):
        with mock.patch.object(fw.cost_ledger, "load_prices", side_effect=OSError):
            worker = self.worker(Stand(), Model())
        self.assertEqual(worker.prices, {"models": {}})

    def test_the_status_and_ledger_paths_follow_the_options(self):
        config = replace(self.config, status=Path("/s.json"), ledger=Path("/l.jsonl"))
        self.assertEqual((config.status_path(), config.ledger_path()), (Path("/s.json"), Path("/l.jsonl")))
        self.assertEqual(self.config.status_path(), self.config.work / "status.json")


if __name__ == "__main__":
    unittest.main()
