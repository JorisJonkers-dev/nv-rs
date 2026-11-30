# SPDX-License-Identifier: GPL-3.0-only
"""Tests of the factory's batcher (scripts/fork/factory_batch.py).

Run: python3 -I scripts/fork/tests/test_factory_batch.py
Real git on temporary repositories with a local bare remote; the gate, the build daemon and gh are stand-ins.
"""
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from contextlib import redirect_stderr
from pathlib import Path
from typing import Any
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import factory_batch as fb

IDENTITY = {"GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.invalid", "GIT_COMMITTER_NAME": "t",
            "GIT_COMMITTER_EMAIL": "t@example.invalid", "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_SYSTEM": os.devnull}
SUITE = "crates/engine/tests/typed_things.rs"
OTHER_SUITE = "crates/engine/tests/typed_forms.rs"
SOURCE = "crates/engine-typed/src/things.rs"
OVERLAY = ".fork/overlay-paths"
MAP = "research/engine-map/engine_map.tsv"


def git(cwd: Path, *args: str) -> str:
    return subprocess.run(["git", *args], cwd=str(cwd), check=True, text=True, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT).stdout


def put(root: Path, name: str, text: str) -> None:
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def case(name: str, address: str) -> str:
    return f"\n#[test]\nfn {name}() {{\n    entry!(0x{address});\n}}\n"


def passing(families: list[str] | None = None) -> dict[str, Any]:
    return {"pass": True, "failures": [], "checks": [{"id": "fmt", "ok": True}, {"id": "review", "ok": True}]}


class Fake:
    """Real git; stand-ins for the gate (`verdict(worktree, family, argv)`), the build daemon and gh."""

    def __init__(self, verdict: Any = None, daemon: int = 0, gh: dict[str, tuple[int, str]] | None = None):
        self.verdict = verdict or (lambda worktree, family, argv: passing())
        self.daemon, self.gh, self.calls = daemon, gh or {}, []

    def __call__(self, argv: list[Any], cwd: Any = None, env: Any = None, timeout: Any = None) -> tuple[int, str]:
        words = [str(a) for a in argv]
        self.calls.append(words)
        if words[0] == "gh":
            return self.gh.get(" ".join(words[1:3]), (0, ""))
        if any(w.endswith("build_daemon.py") for w in words):
            return self.daemon, "cargo-llvm-cov 0.6\n"
        if any(w.endswith("port_check.py") for w in words):
            verdict = self.verdict(Path(str(cwd)), words[words.index("scripts/fork/port_check.py") + 1], words)
            if isinstance(verdict, str):
                return 2, verdict
            return (0 if verdict["pass"] else 1), "gate output\n" + json.dumps(verdict)
        return fb.sh(argv, cwd=cwd, env=env, timeout=timeout)


class Repo(unittest.TestCase):
    """A bare remote with `fork`, the main clone, and port branches cut from the fork."""

    def setUp(self) -> None:
        patcher = mock.patch.dict(os.environ, IDENTITY)
        patcher.start()
        self.addCleanup(patcher.stop)
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name)
        self.remote, self.repo, self.worktrees, self.state = root / "remote.git", root / "repo", root / "wt", root / "st"
        git(root, "init", "-q", "--bare", "-b", "fork", str(self.remote))
        git(root, "init", "-q", "-b", "fork", str(self.repo))
        put(self.repo, SUITE, "use lab::entry;\n")
        put(self.repo, OTHER_SUITE, "use lab::entry;\n")
        put(self.repo, SOURCE, "pub fn first() {}\n\npub fn shared() -> u32 {\n    1\n}\n")
        put(self.repo, OVERLAY, "crates/engine-typed\n")
        put(self.repo, MAP, "# map\n00a00010\t5\tThing::Ten\n00a00020\t5\tThing::Twenty\n00a00030\t5\tThing::Thirty\n")
        put(self.repo, "crates/engine-typed/src/done.rs", "// Typed from 00b00000\n")
        put(self.repo, "gone.rs", "fn gone() {}\n")
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-qm", "base")
        git(self.repo, "remote", "add", "origin", str(self.remote))
        git(self.repo, "push", "-q", "-u", "origin", "fork")
        self.base = git(self.repo, "rev-parse", "HEAD").strip()
        self.clock = 1000.0

    def port(self, address: str, family: str = "things", edits: dict[str, str | None] | None = None,
             appends: dict[str, str] | None = None, base: str | None = None, **extra: Any) -> dict[str, Any]:
        """A port branch from the base and its accepted worker-log record."""
        branch = f"factory/port-{address}-{len(git(self.repo, 'branch').splitlines()):06d}"
        git(self.repo, "branch", branch, base or self.base)
        git(self.repo, "checkout", "-q", branch)
        for name, text in (appends or {}).items():
            path = self.repo / name
            put(self.repo, name, (path.read_text(encoding="utf-8") if path.exists() else "") + text)
        for name, edited in (edits or {}).items():
            if edited is None:
                git(self.repo, "rm", "-q", name)
            else:
                put(self.repo, name, edited)
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "--allow-empty", "-m", f"port {address}: attempt 1")
        git(self.repo, "checkout", "-q", "fork")
        self.clock += 10
        return {"address": address, "family": family, "outcome": "accepted", "port_branch": branch,
                "base": base or self.base, "started": self.clock, **extra}

    def log(self, *records: dict[str, Any]) -> Path:
        path = Path(self.tmp.name) / "worker-log.jsonl"
        with open(path, "a", encoding="utf-8") as out:
            out.writelines(json.dumps(record) + "\n" for record in records)
        return path

    def advance(self, name: str, text: str) -> None:
        """The fork moves on after the ports were cut."""
        put(self.repo, name, text)
        git(self.repo, "commit", "-qam", "fork moves")
        git(self.repo, "push", "-q", "origin", "fork")

    def plan(self, *records: dict[str, Any], low: int = 1, high: int = 100) -> dict[str, Any]:
        return fb.plan([self.log(*records)], self.state, self.repo, "origin/fork", low, high, now=1796000000.0)

    def build(self, fake: Fake | None = None, rounds: int = 3, coverage: bool = True,
              tasks: Path | None = None) -> dict[str, Any]:
        return fb.build(self.state, self.repo, self.worktrees, {}, lambda: None,
                        tasks or Path(self.tmp.name) / "tasks.jsonl", rounds, coverage, fake or Fake())

    def worktree(self, record: dict[str, Any]) -> Path:
        return Path(record["worktree"])


class ResolveTest(unittest.TestCase):
    def test_keep_both(self) -> None:
        self.assertEqual(fb.keep_both(["a\n"], [], ["b\n"]), ["a\n", "b\n"])
        self.assertEqual(fb.keep_both(["}\n", "a\n"], ["}\n"], ["}\n", "b\n"]), ["}\n", "a\n", "b\n"])
        self.assertEqual(fb.keep_both(["a\n", "}\n"], ["}\n"], ["b\n", "}\n"]), ["a\n", "b\n", "}\n"])
        self.assertIsNone(fb.keep_both(["x\n"], ["y\n"], ["z\n"]))
        self.assertEqual(fb.joined(["a"], [], ["b"]), ["a\n", "b"])

    def test_resolve(self) -> None:
        merged = "x\n<<<<<<< batch\na\n||||||| base\n=======\nb\n>>>>>>> port\ny\n"
        self.assertEqual(fb.resolve(merged), ("x\na\nb\ny\n", 1))
        self.assertEqual(fb.resolve("<<<<<<< batch\na\n||||||| base\nq\n=======\nb\n>>>>>>> port\n"), (None, 0))
        self.assertEqual(fb.resolve("<<<<<<< batch\na\n||||||| base\n=======\nb\n"), (None, 0))
        self.assertEqual(fb.resolve("no conflict\n"), ("no conflict\n", 0))


class PlanTest(Repo):
    def test_form(self) -> None:
        ports = [{"address": f"00a{i:05x}", "family": fam, "started": float(i)}
                 for i, fam in enumerate(["a", "b", "a", "c", "c", "c", "b"])]
        self.assertEqual([p["family"] for p in fb.form(ports, 1, 4)], ["a", "a", "b", "b"])
        self.assertEqual(len(fb.form(ports, 1, 1)), 1)  # the oldest family alone is too big: split
        self.assertEqual(fb.form(ports, 30, 100), [])  # too few functions

    def test_plan_skips_with_reasons(self) -> None:
        good = self.port("00a00010", appends={SUITE: case("ten", "00a00010")})
        old = self.port("00a00020", appends={SUITE: case("twenty", "00a00020")})
        new = self.port("00a00020", appends={SUITE: case("twenty_again", "00a00020")})
        failed = self.port("00a00030", full_suite={"state": "rejected"})
        typed = self.port("00b00000")
        gone = self.port("00a00040")
        git(self.repo, "branch", "-D", gone["port_branch"])
        broken = {"address": "00a00050", "outcome": "accepted"}
        rejected = {"address": "00a00060", "outcome": "rejected"}
        result = self.plan(good, old, new, failed, typed, gone, broken, rejected)
        self.assertEqual(result["status"], "ready")
        self.assertEqual([p["branch"] for p in result["ports"]], [good["port_branch"], new["port_branch"]])
        reasons = {s["reason"] for s in result["skipped"]}
        self.assertEqual(reasons, {"its whole-suite run ended rejected", "already typed on the base",
                                   "its branch is gone", "record without family, port_branch, base",
                                   f"replaced by the newer port {new['port_branch']}"})
        self.assertEqual(json.loads((self.state / "plan.json").read_text())["name"], result["name"])

    def test_families_go_in_by_their_oldest_port(self) -> None:
        ports = [{"address": "00a00001", "family": "a", "started": 1.0},
                 {"address": "00a00002", "family": "b", "started": 50.0},
                 {"address": "00a00003", "family": "a", "started": 100.0}]
        self.assertEqual([p["address"] for p in fb.form(ports, 1, 1)], ["00a00001"])
        self.assertEqual([p["address"] for p in fb.form(ports, 1, 2)], ["00a00001", "00a00003"])

    def test_plan_skips_malformed_records_and_unfinished_whole_suites(self) -> None:
        iso = self.port("00a00010", started="2026-11-30T10:00:00Z")
        flag = self.port("00a00020", started=True)
        none = self.port("00a00030", full_suite={"state": None})
        text = self.port("00a00040", full_suite="accepted")
        fine = self.port("00a00050", full_suite={"state": "accepted"})
        bare = self.port("00a00060")  # the worker ran without --full: the batch's own gate runs the suite
        unset = {k: v for k, v in self.port("00a00070").items() if k != "started"}
        result = self.plan(iso, flag, none, text, fine, bare, unset)
        self.assertEqual([p["address"] for p in result["ports"]], ["00a00050", "00a00060", "00a00070"])
        reasons = sorted(s["reason"] for s in result["skipped"])
        self.assertEqual(reasons, ["its whole-suite run ended None"] * 2 + ["record with a malformed started time"] * 2)

    def test_a_newer_port_of_a_batched_address_waits(self) -> None:
        old = self.port("00a00010")
        new = self.port("00a00010")
        fb.write_json(self.state / "batched.json", {old["port_branch"]: {"address": "00a00010", "batch": "x"}})
        result = self.plan(old, new)
        self.assertEqual(result["ports"], [])
        self.assertEqual([s["reason"] for s in result["skipped"]], ["its address is in batch x"])
        fb.write_json(self.state / "batched.json", {})  # forgotten: the newer port is free again
        self.assertEqual([p["branch"] for p in self.plan(old, new)["ports"]], [new["port_branch"]])

    def test_plan_leaves_batched_and_dropped_ports_out(self) -> None:
        one, two, three = (self.port(a) for a in ("00a00010", "00a00020", "00a00030"))
        fb.write_json(self.state / "batched.json", {one["port_branch"]: {"batch": "x"}})
        fb.append_lines(self.state / "dropped.jsonl", [{"branch": two["port_branch"]}])
        self.assertEqual([p["address"] for p in self.plan(one, two, three)["ports"]], ["00a00030"])
        self.assertEqual(self.plan(one, two, three, low=2)["status"], "waiting")
        with self.assertRaises(fb.BatchError):
            self.plan(one, low=5, high=2)


class BuildTest(Repo):
    def test_appended_cases_are_both_kept_in_address_order(self) -> None:
        later = self.port("00a00020", appends={SUITE: case("twenty", "00a00020"), OVERLAY: "b.rs\n"})
        earlier = self.port("00a00010", appends={SUITE: case("ten", "00a00010"), OVERLAY: "a.rs\n"})
        other = self.port("00a00030", family="forms", appends={OTHER_SUITE: case("thirty", "00a00030")})
        self.advance("gone.rs", "fn gone() { moved }\n")
        self.plan(later, earlier, other)
        fake = Fake()
        record = self.build(fake)
        self.assertEqual(record["status"], "ready")
        wt = self.worktree(record)
        suite = (wt / SUITE).read_text()
        self.assertLess(suite.index("fn ten"), suite.index("fn twenty"))
        self.assertEqual((wt / OVERLAY).read_text(), "crates/engine-typed\na.rs\nb.rs\n")
        self.assertIn("moved", (wt / "gone.rs").read_text())
        self.assertEqual([p["name"] for p in record["ports"]], ["Thing::Ten", "Thing::Twenty", "Thing::Thirty"])
        self.assertEqual(record["ports"][1]["resolved"], [OVERLAY, SUITE])
        log = git(wt, "log", "--format=%s", f"{record['base']}..HEAD").splitlines()
        self.assertEqual(log[-1], "feat(engine-typed): native Thing::Ten (00a00010)")
        gates = [c for c in fake.calls if "scripts/fork/port_check.py" in c]
        self.assertEqual([c[c.index("scripts/fork/port_check.py") + 1] for c in gates], ["forms", "things"])
        self.assertIn("--full", gates[0])
        self.assertEqual(gates[0].count("--address"), 3)
        taken = fb.batched(self.state)
        self.assertEqual({row["batch"] for row in taken.values()}, {record["name"]})
        self.assertEqual(len(taken), 3)
        self.assertEqual(self.plan(later)["status"], "waiting")  # batched now
        with self.assertRaises(fb.BatchError):
            self.build()

    def test_conflicts_drop_the_port_and_requeue_it(self) -> None:
        keep = self.port("00a00010", edits={SOURCE: "pub fn first() {}\n\npub fn shared() -> u32 {\n    2\n}\n"})
        clash = self.port("00a00020", edits={SOURCE: "pub fn first() {}\n\npub fn shared() -> u32 {\n    3\n}\n"})
        self.plan(keep, clash)
        tasks = Path(self.tmp.name) / "tasks.jsonl"
        tasks.write_text(json.dumps({"address": "00a00020", "family": "things", "lines": 4}) + "\n")
        record = self.build(tasks=tasks)
        self.assertEqual(record["status"], "ready")
        self.assertEqual([p["address"] for p in record["ports"]], ["00a00010"])
        self.assertEqual(record["dropped"][0]["reason"],
                         f"conflict in {SOURCE}: a conflict that is not two additions at the same place")
        self.assertIn("2", (self.worktree(record) / SOURCE).read_text())
        self.assertEqual(git(self.worktree(record), "status", "--porcelain"), "")
        requeued = fb.read_lines(self.state / "requeue.jsonl")
        self.assertEqual(requeued, [{"address": "00a00020", "family": "things", "lines": 4,
                                     "requeued": record["dropped"][0]["reason"]}])
        self.assertEqual(fb.dropped_branches(self.state), {clash["port_branch"]})

    def test_conflict_kinds(self) -> None:
        self.advance("gone.rs", "fn gone() { changed }\n")
        git(self.repo, "rm", "-q", OVERLAY)
        git(self.repo, "commit", "-qm", "drop overlay")
        put(self.repo, "new.rs", "fork\n")
        put(self.repo, "blob.bin", "\0fork")
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-qm", "add files")
        git(self.repo, "push", "-q", "origin", "fork")
        ports = [self.port("00a00010", edits={"gone.rs": None}),
                 self.port("00a00020", appends={OVERLAY: "x\n"}),
                 self.port("00a00030", edits={"new.rs": "port\n"}),
                 self.port("00a00040", edits={"blob.bin": "\0port"}),
                 self.port("00a00050"),
                 self.port("00a00060", edits={"new.rs": "fork\n"}),
                 self.port("00a00070", edits={"crates/engine-typed/src/done.rs": None, "fresh.rs": "fresh\n"})]
        self.plan(*ports)
        record = self.build()
        reasons = {d["address"]: d["reason"] for d in record["dropped"]}
        self.assertEqual(reasons, {
            "00a00010": "conflict in gone.rs: the port deletes a file the batch changed",
            "00a00020": f"conflict in {OVERLAY}: the port changes a file the batch deleted",
            "00a00030": "conflict in new.rs: the batch and the port both add this file",
            "00a00040": "conflict in blob.bin: a binary file the batch changed too",
            "00a00050": "the port changes nothing",
            "00a00060": "its change is already on the base"})
        self.assertEqual([p["address"] for p in record["ports"]], ["00a00070"])
        wt = self.worktree(record)
        self.assertFalse((wt / "crates/engine-typed/src/done.rs").exists())
        self.assertEqual((wt / "fresh.rs").read_text(), "fresh\n")

    def test_a_failing_case_drops_its_port_and_the_batch_is_built_again(self) -> None:
        good = self.port("00a00010", appends={SUITE: case("ten", "00a00010")})
        bad = self.port("00a00020", appends={SUITE: case("twenty", "00a00020")})
        other = self.port("00a00030", family="forms", appends={OTHER_SUITE: case("thirty", "00a00030")})

        def verdict(worktree: Path, family: str, argv: list[str]) -> dict[str, Any]:
            lines = (worktree / SUITE).read_text().splitlines()
            if family == "things" and "fn twenty() {" in lines:
                line = lines.index("fn twenty() {") + 1
                return {"pass": False, "checks": [{"id": "differential", "ok": False}],
                        "failures": [{"rule": "diff", "file": SUITE, "line": line, "message": "differs", "fix": ""},
                                     {"rule": "review-absent", "file": "-", "line": 1, "message": "", "fix": ""}]}
            if family == "forms":
                return {"pass": False, "checks": [], "failures": [
                    {"rule": "fmt", "file": OTHER_SUITE, "line": 0, "message": "format", "fix": ""}]} \
                    if "--full" not in argv else {"pass": True, "checks": [], "failures": []}
            return passing()

        self.plan(good, bad, other)
        record = self.build(Fake(verdict, daemon=1))
        self.assertEqual(record["status"], "ready")
        self.assertFalse(record["coverage"])
        self.assertEqual([p["address"] for p in record["ports"]], ["00a00010"])
        reasons = {d["address"]: d["reason"] for d in record["dropped"]}
        self.assertTrue(reasons["00a00020"].startswith("check diff crates/engine/tests/typed_things.rs:"))
        self.assertTrue(reasons["00a00030"].startswith("check fmt crates/engine/tests/typed_forms.rs:0"))  # its file
        self.assertEqual(len(record["rounds"]), 2)
        self.assertNotIn("fn twenty", (self.worktree(record) / SUITE).read_text())
        text = fb.body(record, 1079)
        self.assertIn("dropped 00a00020", text)
        self.assertIn("## Dropped", text)
        self.assertIn("Part of #1079.", text)
        self.assertIn("coverage was not available", text)
        self.assertIn("| `00a00010` | `Thing::Ten` | things |", text)

    def test_unblamed_failures_fail_the_batch(self) -> None:
        one = self.port("00a00010", appends={SUITE: case("ten", "00a00010")})
        two = self.port("00a00020", appends={SUITE: case("twenty", "00a00020")})
        self.plan(one, two)
        shared = Fake(lambda w, f, a: {"pass": False, "checks": [], "failures": [
            {"rule": "clippy", "file": SUITE, "line": 1, "message": "base line", "fix": ""}]})
        record = self.build(shared)
        self.assertEqual((record["status"], record["reason"]), ("failed", "failures no port can be blamed for"))
        self.assertEqual(record["dropped"], [])
        self.assertEqual(fb.batched(self.state), {})

    def test_no_verdict_fails_the_batch(self) -> None:
        self.plan(self.port("00a00010", appends={SUITE: case("ten", "00a00010")}))
        record = self.build(Fake(lambda w, f, a: "Traceback: boom"), coverage=False)
        self.assertEqual(record["status"], "failed")
        self.assertIn("no verdict (exit 2): Traceback: boom", record["rounds"][0]["unblamed"][0])
        self.assertFalse(fb.summary({"family": "f", "mode": "fast", "exit": 2, "seconds": 1, "verdict": None,
                                     "tail": "x"})["pass"])

    def test_rounds_run_out(self) -> None:
        ports = [self.port(f"00a000{n}0", appends={SUITE: case(f"c{n}", f"00a000{n}0")}) for n in (1, 2)]
        self.plan(*ports)

        def first_case_fails(worktree: Path, family: str, argv: list[str]) -> dict[str, Any]:
            lines = (worktree / SUITE).read_text().splitlines()
            at = next(i for i, line in enumerate(lines, 1) if line.startswith("fn c"))
            return {"pass": False, "checks": [], "failures": [
                {"rule": "diff", "file": SUITE, "line": at, "message": "x", "fix": ""}]}

        record = self.build(Fake(first_case_fails), rounds=1)
        self.assertEqual((record["status"], record["reason"]), ("failed", "still failing after 1 rounds"))
        record2 = fb.read_json(self.state / "batches" / f"{record['name']}.json", {})
        self.assertEqual(record2["status"], "failed")

    def test_everything_dropped_is_an_empty_batch(self) -> None:
        self.plan(self.port("00a00010"))
        self.assertEqual(self.build()["status"], "empty")
        with self.assertRaisesRegex(fb.BatchError, "built already"):
            self.build()

    def test_ports_are_applied_in_address_order(self) -> None:
        later = self.port("00a00020", appends={SUITE: case("twenty", "00a00020")})
        earlier = self.port("00a00010", appends={SUITE: case("ten", "00a00010")})
        plan = self.plan(later, earlier)
        fb.write_json(self.state / "plan.json", {**plan, "ports": list(reversed(plan["ports"]))})
        record = self.build()
        suite = (self.worktree(record) / SUITE).read_text()
        self.assertLess(suite.index("fn ten"), suite.index("fn twenty"))

    def test_a_dead_build_leaves_nothing_in_the_way(self) -> None:
        self.plan(self.port("00a00010", appends={SUITE: case("ten", "00a00010")}))
        name = fb.read_json(self.state / "plan.json", {})["name"]
        git(self.repo, "worktree", "add", "-q", "-b", f"factory/batches/{name}", str(self.worktrees / f"factory-batch-{name}"))
        self.assertEqual(self.build()["status"], "ready")
        self.assertFalse((self.state / "build.lock").exists())

    def test_one_build_at_a_time(self) -> None:
        self.plan(self.port("00a00010", appends={SUITE: case("ten", "00a00010")}))
        lock = self.state / "build.lock"
        lock.parent.mkdir(parents=True, exist_ok=True)
        lock.write_text(str(os.getpid()))
        with self.assertRaisesRegex(fb.BatchError, "another build is running"):
            self.build()
        self.assertTrue(lock.exists())  # not the lock of this call: it stays
        for stale in ("2147483000", "", "junk"):  # a dead process, nothing, nonsense: taken over
            lock.write_text(stale)
            shutil.rmtree(self.state / "batches", ignore_errors=True)
            self.assertEqual(self.build()["status"], "ready")
            self.assertFalse(lock.exists())

    def test_a_lock_another_build_took_over_meanwhile_is_left_alone(self) -> None:
        self.plan(self.port("00a00010", appends={SUITE: case("ten", "00a00010")}))
        lock = self.state / "build.lock"
        lock.parent.mkdir(parents=True, exist_ok=True)
        lock.write_text("2147483000")
        calls = []

        def racing(pid: int) -> bool:  # a second build replaces the stale lock right after it was read
            calls.append(pid)
            if len(calls) == 1:
                lock.write_text(str(os.getpid()))
                return False
            return True

        with mock.patch.object(fb, "alive", racing), self.assertRaisesRegex(fb.BatchError, "another build"):
            self.build()
        self.assertEqual(lock.read_text(), str(os.getpid()))  # the newer lock was not removed
        self.assertEqual(sorted(p.name for p in self.state.glob("build.lock*")), ["build.lock"])

    def test_a_stale_lock_that_vanishes_meanwhile_is_no_error(self) -> None:
        self.plan(self.port("00a00010", appends={SUITE: case("ten", "00a00010")}))
        lock = self.state / "build.lock"
        lock.parent.mkdir(parents=True, exist_ok=True)
        lock.write_text("2147483000")

        def gone(_pid: int) -> bool:  # its owner removes it right after it was read
            lock.unlink()
            return False

        with mock.patch.object(fb, "alive", gone):
            self.assertEqual(self.build()["status"], "ready")
        self.assertFalse(lock.exists())

    def test_no_plan(self) -> None:
        with self.assertRaises(fb.BatchError):
            self.build()

    def test_blame_falls_back_to_the_only_port_of_the_file(self) -> None:
        port = {"commit": "x", "files": ["a.rs"], "branch": "b"}
        runner = Fake()
        self.assertIs(fb.blame(Path(self.tmp.name), {"file": "a.rs", "line": 0}, [port], runner), port)
        self.assertIsNone(fb.blame(Path(self.tmp.name), {"file": "b.rs", "line": 3}, [port], runner))
        failing = lambda argv, cwd=None: (128, "fatal")  # blame itself fails: the file's only port stands in
        self.assertIs(fb.blame(Path(self.tmp.name), {"file": "a.rs", "line": 3}, [port], failing), port)

    def test_a_base_line_blames_nobody(self) -> None:
        one = self.port("00a00010", appends={SUITE: case("ten", "00a00010")})
        self.plan(one)
        record = self.build()
        # line 1 of the suite is the base's; the only port touching the file must not take the blame for it
        finding = {"rule": "clippy", "file": SUITE, "line": 1, "message": "base"}
        self.assertIsNone(fb.blame(self.worktree(record), finding, record["ports"]))
        added = {"rule": "diff", "file": SUITE, "line": 4, "message": "port"}
        self.assertIs(fb.blame(self.worktree(record), added, record["ports"]), record["ports"][0])

    def test_a_failing_gate_without_failure_rows_fails_the_batch(self) -> None:
        cases = {
            "pass false": {"pass": False, "failures": [], "checks": []},
            "failed check": {"pass": True, "failures": [], "checks": [{"id": "fmt", "ok": False}]},
            "exit mismatch": {"pass": True, "failures": [], "checks": [], "exit": 1},
            "exit mismatch pass false": {"pass": False, "failures": [{"rule": "review", "file": "x", "line": 1}],
                                         "checks": [], "exit": 0},
        }
        for label, verdict in cases.items():
            with self.subTest(label):
                shutil.rmtree(self.state, ignore_errors=True)
                record = self.port("00a00010", appends={SUITE: case("ten", "00a00010")})
                fb.plan([self.log(record)], self.state, self.repo, "origin/fork", 1, 100, now=1796000000.0 + len(label))
                code = verdict.pop("exit", None)

                def gate(w: Path, f: str, a: list[str], v: dict[str, Any] = verdict) -> dict[str, Any]:
                    return v
                fake = Fake(gate)
                if code is not None:
                    inner = fake.__call__

                    def odd(argv: list[Any], cwd: Any = None, env: Any = None, timeout: Any = None,
                            inner: Any = inner, code: int = code) -> tuple[int, str]:
                        return (code, inner(argv, cwd, env, timeout)[1]) if "port_check.py" in " ".join(
                            map(str, argv)) else inner(argv, cwd, env, timeout)
                    fake = odd  # type: ignore[assignment]
                record = self.build(fake, coverage=False)
                self.assertEqual((record["status"], record["dropped"]), ("failed", []), label)
                self.assertFalse(record["rounds"][0]["checks"][0]["pass"], label)
                self.assertEqual(len(record["rounds"][0]["unblamed"]), 1, label)
                self.assertEqual(fb.batched(self.state), {})

    def test_review_failures_alone_are_no_failure(self) -> None:
        self.plan(self.port("00a00010", appends={SUITE: case("ten", "00a00010")}))
        verdict = {"pass": False, "failures": [{"rule": "review-absent", "file": ".", "line": 1}],
                   "checks": [{"id": "fmt", "ok": True}, {"id": "review", "ok": False}]}
        self.assertEqual(self.build(Fake(lambda w, f, a: verdict), coverage=False)["status"], "ready")

    def test_nothing_to_retry_is_not_requeued(self) -> None:
        empty = self.port("00a00010")
        twin = self.port("00a00020", appends={SUITE: case("twenty", "00a00020")})
        same = self.port("00a00030", appends={SUITE: case("twenty", "00a00020")})
        self.plan(empty, twin, same)
        record = self.build()
        reasons = {d["address"]: d["reason"] for d in record["dropped"]}
        self.assertEqual(reasons, {"00a00010": fb.NOTHING, "00a00030": fb.ALREADY})
        self.assertEqual(record["status"], "ready")
        self.assertEqual(fb.read_lines(self.state / "requeue.jsonl"), [])
        self.assertEqual({r["address"] for r in fb.read_lines(self.state / "dropped.jsonl")}, {"00a00010", "00a00030"})

    def test_paths_with_odd_characters(self) -> None:
        name = 'crates/engine-typed/src/caf\u00e9 "x".rs'
        self.plan(self.port("00a00010", edits={name: "pub fn odd() {}\n"}))
        record = self.build(coverage=False)
        self.assertEqual(record["status"], "ready")
        self.assertEqual(record["ports"][0]["files"], [name])
        self.assertTrue((self.worktree(record) / name).is_file())


class BudgetTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.status = Path(self.tmp.name) / "status.json"

    def test_no_room(self) -> None:
        free = lambda: 100.0
        self.assertIsNone(fb.no_room(self.status, 8.5, free=free))  # no worker
        self.status.write_text(json.dumps({"pid": 42, "loop_gb": 35.0, "budget_gb": 40.0}))
        self.assertEqual(fb.no_room(self.status, 8.5, lambda pid: True, free),
                         "the factory worker holds 35 GB of its 40 GB budget")
        self.assertIsNone(fb.no_room(self.status, 8.5, lambda pid: False, free))  # its worker is gone
        self.status.write_text(json.dumps({"pid": 42, "loop_gb": 30.0}))
        self.assertIsNone(fb.no_room(self.status, 8.5, lambda pid: True, free))
        self.assertEqual(fb.no_room(self.status, 8.5, lambda pid: True, lambda: 10.0), "10.0 GB free, a check needs 14.5")
        self.assertIn("0.0 GB free", fb.no_room(self.status, 8.5, lambda pid: True, lambda: 0.0) or "")  # none, or unreadable

    def test_alive(self) -> None:
        self.assertTrue(fb.alive(os.getpid()))
        self.assertFalse(fb.alive(0))
        self.assertFalse(fb.alive(2 ** 22 + 12345))
        with mock.patch.object(fb.os, "kill", side_effect=PermissionError):
            self.assertTrue(fb.alive(1))

    def test_waiter(self) -> None:
        answers = iter(["busy", None])
        slept: list[float] = []
        with redirect_stderr(io.StringIO()) as err:
            fb.waiter(self.status, 100, slept.append, lambda s, n: next(answers), lambda: 0.0)()
        self.assertEqual(slept, [fb.POLL])
        self.assertIn("waiting: busy", err.getvalue())
        times = iter([0.0, 200.0])
        with self.assertRaises(fb.NoRoom):
            fb.waiter(self.status, 100, slept.append, lambda s, n: "busy", lambda: next(times))()

    def test_read_env(self) -> None:
        path = Path(self.tmp.name) / "sandbox.env"
        path.write_text("# comment\nexport A=1\nexport B=\nexport C=\"x y --\"\nnot a line\n1X=2\nD='q'\n")
        self.assertEqual(fb.read_env(path), {"A": "1", "B": "", "C": "x y --", "D": "q"})


class PrTest(Repo):
    def ready(self) -> dict[str, Any]:
        ports = [self.port("00a00010", appends={SUITE: case("ten", "00a00010")}),
                 self.port("00a00020", appends={SUITE: case("twenty", "00a00020")})]
        self.plan(*ports)
        return self.build()

    def gh(self, open_prs: list[dict[str, str]] | None = None, create: tuple[int, str] = (0, "https://x/pull/9\n"),
           **extra: tuple[int, str]) -> Fake:
        labels = json.dumps([{"name": n} for n in ("enhancement", "size:S", "bug")])
        return Fake(gh={"pr list": (0, json.dumps(open_prs or [])), "label list": (0, labels), "pr create": create,
                        **extra})

    def test_pr_pushes_and_opens_once(self) -> None:
        record = self.ready()
        fake, out = self.gh(), io.StringIO()
        self.assertEqual(fb.pr(self.state, self.repo, None, "o/r", "someone", 1079, False, fake, out), 0)
        self.assertEqual(out.getvalue().strip(), "https://x/pull/9")
        create = next(c for c in fake.calls if c[1:3] == ["pr", "create"])
        self.assertEqual(create[create.index("--title") + 1], "feat(engine-typed): native things, 2 functions")
        self.assertEqual([create[i + 1] for i, w in enumerate(create) if w == "--label"], ["enhancement", "size:S"])
        self.assertEqual(create[create.index("--base") + 1], "fork")
        self.assertEqual(create[create.index("--assignee") + 1], "someone")
        self.assertIn(record["branch"], git(self.remote, "branch"))
        self.assertFalse(self.worktree(record).exists())
        self.assertEqual({r["pr"] for r in fb.batched(self.state).values()}, {"https://x/pull/9"})
        with self.assertRaises(fb.BatchError):  # the batch has its pull request
            fb.pr(self.state, self.repo, record["name"], "o/r", "someone", None, False, self.gh(), out)

    def test_pr_refuses_while_a_batch_pr_is_open(self) -> None:
        self.ready()
        fake = self.gh([{"headRefName": "factory/batches/older", "url": "https://x/pull/3"},
                        {"headRefName": "feat/other", "url": "https://x/pull/4"}])
        with redirect_stderr(io.StringIO()) as err:
            self.assertEqual(fb.pr(self.state, self.repo, None, "o/r", "a", None, False, fake, io.StringIO()), 1)
        self.assertIn("https://x/pull/3", err.getvalue())
        self.assertFalse(any(c[:2] == ["git", "push"] for c in fake.calls))

    def test_dry_run(self) -> None:
        self.ready()
        out = io.StringIO()
        self.assertEqual(fb.pr(self.state, self.repo, None, "o/r", "a", None, True, self.gh(), out), 0)
        self.assertIn('"title": "feat(engine-typed): native things, 2 functions"', out.getvalue())
        self.assertIn("## How it was checked", out.getvalue())

    def test_gh_failures(self) -> None:
        self.ready()
        for fake in (self.gh(create=(1, "denied")), Fake(gh={"label list": (1, "no")}),
                     Fake(gh={"label list": (0, "[]"), "pr list": (1, "no")})):
            with self.assertRaises(fb.BatchError):
                fb.pr(self.state, self.repo, None, "o/r", "a", None, False, fake, io.StringIO())

    def test_a_batch_without_functions_gets_no_pull_request(self) -> None:
        record = self.ready()
        path = self.state / "batches" / f"{record['name']}.json"
        path.write_text(json.dumps({**record, "ports": []}))
        with self.assertRaisesRegex(fb.BatchError, "holds no function"):
            fb.pr(self.state, self.repo, None, "o/r", "a", None, False, self.gh(), io.StringIO())

    def test_a_cut_short_pull_request_list_fails_closed(self) -> None:
        full = [{"headRefName": "x", "url": "u"}] * fb.OPEN_LIMIT
        self.assertEqual(fb.open_batches("o/r", self.gh(full)), [])  # exactly the limit: the whole list
        with self.assertRaisesRegex(fb.BatchError, "cannot tell"):
            fb.open_batches("o/r", self.gh(full + [{"headRefName": "y", "url": "v"}]))

    def test_no_ready_batch(self) -> None:
        with self.assertRaises(fb.BatchError):
            fb.pr(self.state, self.repo, "nope", "o/r", "a", None, False, self.gh(), io.StringIO())

    def test_forget(self) -> None:
        record = self.ready()
        self.assertEqual(fb.forget(self.state, record["name"]), 2)
        self.assertEqual(fb.read_json(self.state / "batches" / f"{record['name']}.json", {})["status"], "forgotten")
        self.assertEqual(fb.forget(self.state, "unknown"), 0)

    def test_forget_refuses_a_batch_with_its_pull_request(self) -> None:
        record = self.ready()
        path = self.state / "batches" / f"{record['name']}.json"
        path.write_text(json.dumps({**record, "pr": "https://example.test/pull/1"}))
        with self.assertRaisesRegex(fb.BatchError, "has its pull request"):
            fb.forget(self.state, record["name"])
        self.assertEqual(len(fb.batched(self.state)), 2)
        path.write_text(json.dumps(record))
        taken = fb.batched(self.state)
        for row in taken.values():
            row["pr"] = "https://example.test/pull/2"
        fb.write_json(self.state / "batched.json", taken)
        with self.assertRaisesRegex(fb.BatchError, "pull/2"):
            fb.forget(self.state, record["name"])

    def test_title(self) -> None:
        def ports(*families: str) -> list[dict[str, str]]:
            return [{"family": f} for f in families]
        self.assertEqual(fb.title(ports("a")), "feat(engine-typed): native a, 1 function")
        self.assertEqual(fb.title(ports("b", "a", "a")), "feat(engine-typed): native a and b, 3 functions")
        self.assertEqual(fb.title(ports("a", "b", "c", "d", "d")),
                         "feat(engine-typed): native d, a, b and 1 more family, 5 functions")
        self.assertEqual([fb.size_label(n) for n in (10, 40, 90)], ["size:S", "size:M", "size:L"])


class MainTest(Repo):
    def main(self, *argv: str, fake: Fake | None = None, wait: Any = None) -> tuple[int, str, str]:
        out, err = io.StringIO(), io.StringIO()
        common = ["--state", str(self.state), "--repo", str(self.repo), "--worktrees", str(self.worktrees)]
        with redirect_stderr(err):
            code = fb.main([*argv, *common], fake or Fake(), out,
                           wait or (lambda status, limit: (lambda: None)), lambda env, slots: ["slow daemon"])
        return code, out.getvalue(), err.getvalue()

    def test_commands(self) -> None:
        log = self.log(self.port("00a00010", appends={SUITE: case("ten", "00a00010")}))
        env = Path(self.tmp.name) / "sandbox.env"
        env.write_text("export NV_BUILD_SLOTS=4\n")
        code, out, _ = self.main("plan", "--log", str(log))
        self.assertEqual((code, json.loads(out)["status"]), (1, "waiting"))
        code, out, _ = self.main("plan", "--log", str(log), "--min", "1")
        self.assertEqual((code, json.loads(out)["functions"]), (0, 1))
        code, out, err = self.main("build", "--env-file", str(env))
        self.assertEqual((code, json.loads(out)["status"]), (0, "ready"))
        self.assertIn("warning: slow daemon", err)
        fake = Fake(gh={"pr list": (0, "[]"), "label list": (0, "[]"), "pr create": (0, "")})
        code, out, _ = self.main("pr", fake=fake)
        self.assertEqual((code, out.strip()), (0, "opened"))
        code, out, _ = self.main("forget", "unknown")
        self.assertEqual((code, json.loads(out)), (0, {"forgotten": 0}))

    def test_failures(self) -> None:
        code, _, err = self.main("forget")
        self.assertEqual(code, 2)
        self.assertIn("forget needs the batch name", err)
        self.assertEqual(self.main("build", "--env-file", os.devnull)[0], 2)  # no plan

        def no_room(status: Path, limit: float) -> Any:
            def wait() -> None:
                raise fb.NoRoom("full")
            return wait
        self.plan(self.port("00a00020", appends={SUITE: case("x", "00a00020")}))
        code, _, err = self.main("build", "--env-file", os.devnull, wait=no_room)
        self.assertEqual(code, fb.NO_ROOM)
        self.assertIn("no room in the loop budget: full", err)

    def test_failed_build_exit(self) -> None:
        self.plan(self.port("00a00010"))
        self.assertEqual(self.main("build", "--env-file", os.devnull)[0], 1)


class ShTest(unittest.TestCase):
    def test_sh(self) -> None:
        self.assertEqual(fb.sh(["true"]), (0, ""))
        self.assertEqual(fb.sh(["sh", "-c", "echo hi; sleep 5"], timeout=0.5)[0], 124)
        self.assertEqual(fb.sh(["/nonexistent/program"])[0], 127)

    def test_timeout_kills_the_whole_group(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            pid_file = Path(tmp) / "grandchild"
            code, _ = fb.sh(["sh", "-c", f"sleep 30 & echo $! > {pid_file}; wait"], timeout=1)
            self.assertEqual(code, 124)
            pid = int(pid_file.read_text())
            for _ in range(50):
                if not fb.alive(pid):
                    break
                time.sleep(0.1)
            try:
                os.waitpid(pid, os.WNOHANG)
            except ChildProcessError:
                pass
            self.assertFalse(fb.alive(pid))

    def test_timeout_when_the_group_is_gone(self) -> None:
        with mock.patch.object(fb.os, "killpg", side_effect=ProcessLookupError):
            self.assertEqual(fb.sh(["sh", "-c", "sleep 1"], timeout=0.2)[0], 124)

    def test_git_error(self) -> None:
        with self.assertRaises(fb.BatchError):
            fb.git(Path("/"), "rev-parse", "--verify", "nothing-here")

    def test_files(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "log.jsonl"
            path.write_text('{"a": 1}\nnot json\n[1]\n')
            self.assertEqual(fb.read_lines(path), [{"a": 1}])
            self.assertEqual(fb.read_lines(Path(tmp) / "missing"), [])
            fb.append_lines(path, [])
            self.assertEqual(fb.read_json(Path(tmp) / "missing", 5), 5)
        self.assertEqual(fb.production({"XDG_STATE_HOME": "/state"}), Path("/state/nv-factory/prod"))
        with mock.patch.object(fb.Path, "home", return_value=Path("/h")):
            self.assertEqual(fb.production({}), Path("/h/.local/state/nv-factory/prod"))

    def test_merge_file_error(self) -> None:
        port = {"base": "b", "branch": "t"}

        def runner(argv: list[Any], cwd: Any = None, env: Any = None, timeout: Any = None) -> tuple[int, str]:
            if argv[1] == "rev-parse":
                return 0, {"b:f": "1", "t:f": "2", "HEAD:f": "3"}[argv[-1]] + "\n"
            return 255, "fatal"
        with self.assertRaises(fb.BatchError):
            fb.merge_file(Path("/"), port, "f", False, runner)

    def test_typed_on_without_matches(self) -> None:
        self.assertEqual(fb.typed_on(Path("/"), "x", lambda argv, cwd=None: (1, "")), set())


class SubprocessTest(unittest.TestCase):
    def test_help(self) -> None:
        done = subprocess.run([sys.executable, "-I", str(HERE.parent / "factory_batch.py"), "--help"],
                              capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 0)
        self.assertIn("plan", done.stdout)


if __name__ == "__main__":
    unittest.main()
