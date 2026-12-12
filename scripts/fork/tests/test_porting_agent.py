# SPDX-License-Identifier: GPL-3.0-only
"""Tests of the porting loop's worker and reviewer commands (scripts/fork/porting_agent.py).

Run: python3 -I -m unittest discover -s scripts/fork/tests -v
The gateway is a stub; no model, network or cargo is used.
"""
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

FORK = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(FORK))

import porting_agent  # noqa: E402


def git(cwd, *args):
    return subprocess.run(["git", *args], cwd=cwd, check=True, text=True, stdout=subprocess.PIPE,
                          env={"GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.com",
                               "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.com",
                               "PATH": "/usr/bin:/bin:/run/current-system/sw/bin"}).stdout


class AllowedPathTest(unittest.TestCase):
    def test_only_the_typed_crate_and_typed_suites_are_allowed(self):
        for name in ("crates/engine-typed/src/lib.rs", "crates/engine/tests/typed_0086a830.rs"):
            self.assertTrue(porting_agent.allowed_path(name), name)
        for name in (".fork/components.toml", "crates/engine/tests/sub/typed_x.rs",
                     "crates/engine-core/src/typed/diff.rs", "crates/engine/tests/other.rs"):
            self.assertFalse(porting_agent.allowed_path(name), name)


class ProviderSlotTest(unittest.TestCase):
    def test_a_provider_never_has_more_runs_than_its_limit(self):
        import threading
        import time
        lock, active, peak = threading.Lock(), {"n": 0}, {"n": 0}
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(porting_agent.Slot, "POLL", 0.005):
            env = {"NV_PORT_SLOT_DIR": tmp, "NV_PORT_PROVIDER_LIMIT": "2"}

            def run():
                with porting_agent.provider_slot(env, "free/hy4-flash"):
                    with lock:
                        active["n"] += 1
                        peak["n"] = max(peak["n"], active["n"])
                    time.sleep(0.02)
                    with lock:
                        active["n"] -= 1

            threads = [threading.Thread(target=run) for _ in range(20)]
            for t in threads:
                t.start()
            for t in threads:
                t.join()
        self.assertEqual(peak["n"], 2)

    def test_providers_and_bad_limits(self):
        self.assertEqual(porting_agent.provider_of("free/x"), "free")
        self.assertEqual(porting_agent.provider_of("bare"), "bare")
        self.assertEqual(porting_agent.provider_of(None), "unknown")
        slot = porting_agent.provider_slot({"NV_PORT_PROVIDER_LIMIT": "x", "NV_PORT_SLOT_DIR": "/tmp/x"}, "a/b")
        self.assertEqual(slot.count, 4)
        self.assertEqual(porting_agent.provider_slot({"NV_PORT_PROVIDER_LIMIT": "0"}, "a").count, 1)


class SlotLockTest(unittest.TestCase):
    """The slot limit is a real lock on both POSIX and Windows."""

    def test_posix_fake_moves_to_the_next_slot_when_the_first_is_locked(self):
        calls = []

        class FakeFcntl:
            LOCK_EX = 2
            LOCK_NB = 4

            def flock(self, handle, operation):
                calls.append((Path(handle.name).name, operation))
                if len(calls) == 1:
                    raise OSError("slot held")

        with tempfile.TemporaryDirectory() as tmp, \
                mock.patch.object(porting_agent, "fcntl", FakeFcntl()), \
                mock.patch.object(porting_agent, "msvcrt", None):
            with porting_agent.Slot(tmp, 2) as slot:
                self.assertEqual(Path(slot.handle.name).name, "slot1.lock")
            self.assertIsNone(slot.handle)  # closing the handle releases the flock
        self.assertEqual(calls, [("slot0.lock", FakeFcntl.LOCK_EX | FakeFcntl.LOCK_NB),
                                 ("slot1.lock", FakeFcntl.LOCK_EX | FakeFcntl.LOCK_NB)])

    def test_windows_fake_moves_to_the_next_slot_and_unlocks_on_exit(self):
        calls = []

        class FakeMsvcrt:
            LK_NBLCK = 1
            LK_UNLCK = 2

            def locking(self, fd, mode, length):
                # msvcrt locks from the current position; the release must seek to 0.
                calls.append((mode, length, os.lseek(fd, 0, os.SEEK_CUR)))
                if mode == self.LK_NBLCK and len(calls) == 1:
                    raise OSError("slot held")

        with tempfile.TemporaryDirectory() as tmp, \
                mock.patch.object(porting_agent, "fcntl", None), \
                mock.patch.object(porting_agent, "msvcrt", FakeMsvcrt()):
            with porting_agent.Slot(tmp, 2) as slot:
                self.assertEqual(Path(slot.handle.name).name, "slot1.lock")
                slot.handle.write("moved")
                slot.handle.seek(5)
            self.assertIsNone(slot.handle)
        self.assertEqual(calls, [(FakeMsvcrt.LK_NBLCK, 1, 0),
                                 (FakeMsvcrt.LK_NBLCK, 1, 0),
                                 (FakeMsvcrt.LK_UNLCK, 1, 0)])

    def test_neither_locking_module_refuses_to_claim_a_slot(self):
        with tempfile.TemporaryDirectory() as tmp, \
                mock.patch.object(porting_agent, "fcntl", None), \
                mock.patch.object(porting_agent, "msvcrt", None):
            slot = porting_agent.Slot(tmp, 2)
            with self.assertRaisesRegex(
                    RuntimeError,
                    "no file locking on this platform: the slot limit cannot be enforced"):
                slot.__enter__()
            self.assertIsNone(slot.handle)  # the failed claim left no open handle


class AgentTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name)
        self.wt = root / "wt"
        (self.wt / "docs" / "fork").mkdir(parents=True)
        (self.wt / "docs" / "fork" / "PORTING-RULEBOOK.md").write_text("RULES\n")
        (self.wt / "crates" / "engine" / "tests").mkdir(parents=True)
        (self.wt / "crates" / "engine" / "tests" / "typed_small.rs").write_text("x")
        git(self.wt, "init", "-q")
        for key, value in (("user.name", "t"), ("user.email", "t@example.com"), ("commit.gpgsign", "false"),
                           ("core.hooksPath", "/dev/null")):
            git(self.wt, "config", key, value)
        git(self.wt, "add", "-A")
        git(self.wt, "commit", "-qm", "chore: base")
        self.queue = root / "q.tsv"
        self.queue.write_text("1\t00401000\topen\tno\tsmall\tf\n")
        patcher = mock.patch.object(porting_agent, "clean")
        patcher.start()
        self.addCleanup(patcher.stop)
        self.env = {
            "NV_PORT_WORKTREE": str(self.wt), "NV_PORT_FAMILY": "small", "NV_PORT_BATCH": "b",
            "NV_PORT_QUEUE_FILE": str(self.queue), "NV_PORT_METRICS": str(root / "m.jsonl"),
            "NV_PORT_SLOT_DIR": str(root / "slots"), "NV_PORT_COOLDOWN": str(root / "cool.json"), "PATH": "/usr/bin:/bin:/run/current-system/sw/bin",
            "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.com",
            "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.com",
        }

    def test_missing_environment_is_refused(self):
        self.assertEqual(porting_agent.main(["work"], env={}), 2)
        self.assertEqual(porting_agent.main(["bogus"], env=self.env), 2)

    def test_work_applies_the_gateway_patch_and_commits(self):
        gw = Path(self.tmp.name) / "gw"
        subprocess.run(["git", "clone", "-q", "--no-hardlinks", str(self.wt), str(gw)], check=True,
                       env={"PATH": "/usr/bin:/bin:/run/current-system/sw/bin"})
        (gw / "crates/engine-typed/src").mkdir(parents=True, exist_ok=True)
        (gw / "crates/engine-typed/src/new.rs").write_text("// SPDX-License-Identifier: GPL-3.0-only\n")
        (gw / ".fork").mkdir()
        (gw / ".fork/components.toml").write_text("stray\n")
        git(gw, "add", "-A")
        seen = {}

        def fake(env, payload, sandbox=None):
            seen.update(payload)
            return {"status": "ok", "worktree": str(gw), "staged_files": ["crates/engine-typed/src/new.rs"]}

        with mock.patch.object(porting_agent, "gateway", fake):
            self.assertEqual(porting_agent.work(self.env), 0)
        self.assertEqual(seen["mode"], "write")
        self.assertIn("00401000", seen["prompt"])
        self.assertIn("RULES", seen["prompt"])
        self.assertTrue((self.wt / "crates/engine-typed/src/new.rs").is_file())
        self.assertIn("type the small family", git(self.wt, "log", "-1", "--format=%s"))
        record = json.loads(Path(self.env["NV_PORT_METRICS"]).read_text().splitlines()[-1])
        self.assertEqual(record["outcome"], "committed")
        self.assertFalse((self.wt / ".fork/components.toml").exists())
        self.assertEqual(record["stray"], [".fork/components.toml"])

    @unittest.skipUnless(__import__("shutil").which("rustfmt"), "needs rustfmt")
    def test_work_formats_the_rust_it_commits(self):
        # fmt was the most common failure of factory attempts, a missing final line break the usual one
        gw = Path(self.tmp.name) / "gw"
        subprocess.run(["git", "clone", "-q", "--no-hardlinks", str(self.wt), str(gw)], check=True,
                       env={"PATH": "/usr/bin:/bin:/run/current-system/sw/bin"})
        (gw / "crates/engine-typed/src").mkdir(parents=True, exist_ok=True)
        (gw / "crates/engine-typed/src/new.rs").write_text("pub fn a( x:u32 )->u32 { x+1 }")
        (gw / "crates/engine-typed/src/broken.rs").write_text("pub fn b( {")  # rustfmt cannot read it: kept as is
        git(gw, "add", "-A")

        def fake(env, payload, sandbox=None):
            return {"status": "ok", "worktree": str(gw), "staged_files": ["crates/engine-typed/src/new.rs"]}

        with mock.patch.object(porting_agent, "gateway", fake):
            self.assertEqual(porting_agent.work(self.env), 0)
        committed = git(self.wt, "show", "HEAD:crates/engine-typed/src/new.rs")
        self.assertEqual(committed, "pub fn a(x: u32) -> u32 {\n    x + 1\n}\n")
        self.assertEqual(git(self.wt, "show", "HEAD:crates/engine-typed/src/broken.rs"), "pub fn b( {")
        self.assertEqual(git(self.wt, "status", "--porcelain"), "")
        record = json.loads(Path(self.env["NV_PORT_METRICS"]).read_text().splitlines()[-1])
        self.assertEqual(record["formatted"], ["crates/engine-typed/src/new.rs"])

    def test_a_file_rustfmt_changed_counts_whatever_its_exit_status(self):
        (self.wt / "x.rs").write_text("fn a( ){}")

        def rewrite(cmd, cwd, env=None, check=False):  # wrote the file, then reported a problem
            (Path(cwd) / cmd[-1]).write_text("fn a() {}\n")
            return subprocess.CompletedProcess(cmd, 1, "", "warning")

        with mock.patch.object(porting_agent, "run", side_effect=rewrite):
            self.assertEqual(porting_agent.format_rust(self.wt, ["x.rs"]), ["x.rs"])

    def test_a_formatted_file_that_cannot_be_staged_is_not_recorded(self):
        def staging(cmd, cwd, env=None, check=False):
            return subprocess.CompletedProcess(cmd, 128 if cmd[:2] == ["git", "add"] else 0, "", "locked")

        with mock.patch.object(porting_agent, "run", side_effect=staging):
            self.assertEqual(porting_agent.stage_formatted(self.wt, ["a.rs", "b.rs"]), [])
        with mock.patch.object(porting_agent, "run",
                               return_value=subprocess.CompletedProcess([], 0, "", "")):
            self.assertEqual(porting_agent.stage_formatted(self.wt, ["a.rs"]), ["a.rs"])

    def test_staged_names_are_read_nul_separated(self):
        git(self.wt, "checkout", "-q", "-b", "spaces")
        (self.wt / "crates/engine-typed/src").mkdir(parents=True, exist_ok=True)
        (self.wt / "crates/engine-typed/src/a b.rs").write_text("fn a() {}\n")
        git(self.wt, "add", "-A")
        self.assertIn("crates/engine-typed/src/a b.rs", porting_agent.staged_names(self.wt))

    def test_formatting_without_rustfmt_changes_nothing(self):
        with mock.patch.object(porting_agent, "run", return_value=subprocess.CompletedProcess([], 127, "", "")):
            self.assertEqual(porting_agent.format_rust(self.wt, ["crates/engine-typed/src/a.rs"]), [])
        self.assertEqual(porting_agent.format_rust(self.wt, ["docs/a.md", "gone.rs"]), [])
        (self.wt / "x.rs").write_text("fn a(){}")
        with mock.patch.object(porting_agent, "run", side_effect=FileNotFoundError("rustfmt")):
            self.assertEqual(porting_agent.format_rust(self.wt, ["x.rs"]), [])

    def test_work_fails_on_gateway_failure_and_empty_change(self):
        with mock.patch.object(porting_agent, "gateway", lambda *a, **k: {"status": "failed"}):
            self.assertEqual(porting_agent.work(self.env), 1)
        gw = Path(self.tmp.name) / "gw"
        subprocess.run(["git", "clone", "-q", "--no-hardlinks", str(self.wt), str(gw)], check=True,
                       env={"PATH": "/usr/bin:/bin:/run/current-system/sw/bin"})
        ok = {"status": "ok", "worktree": str(gw)}
        with mock.patch.object(porting_agent, "gateway", lambda *a, **k: ok):
            self.assertEqual(porting_agent.work(self.env), 1)

    def test_review_needs_accept_and_a_different_model(self):
        (self.wt / "f.rs").write_text("a")
        git(self.wt, "add", "-A")
        git(self.wt, "commit", "-qm", "feat: f")
        seen = {}

        def fake(text):
            def run(env, payload, sandbox=None):
                seen["sandbox"], seen["mode"] = sandbox, payload["mode"]
                return {"status": "ok", "output": text}
            return run

        with mock.patch.object(porting_agent, "gateway", fake("fine\nVERDICT: ACCEPT\n")):
            self.assertEqual(porting_agent.review(self.env), 0)
        self.assertEqual(seen, {"sandbox": "sbx", "mode": "read-only"})
        with mock.patch.object(porting_agent, "gateway", fake("VERDICT: REJECT")):
            self.assertEqual(porting_agent.review(self.env), 1)
        with mock.patch.object(porting_agent, "gateway", fake("no verdict")):
            self.assertEqual(porting_agent.review(self.env), 1)
        same = dict(self.env, NV_PORT_REVIEW_CLIENT="pi-free", NV_PORT_REVIEW_MODEL="free/deepseek-v4.1-flash")
        self.assertEqual(porting_agent.review(same), 2)

    def test_parse_verdict_accepts_format_variants(self):
        pv = porting_agent.parse_verdict
        for text in ("VERDICT: ACCEPT", "**VERDICT:** accept", "verdict: Accept.", "> `VERDICT: ACCEPT`",
                     "- **Verdict**: ACCEPT", "x\nVERDICT: REJECT\nVERDICT: ACCEPT\n"):
            self.assertEqual(pv(text), "ACCEPT", text)
        self.assertEqual(pv("# VERDICT: reject"), "REJECT")
        for text in ("", None, "I would accept this", "VERDICT: ACCEPTABLE", "the verdict: unclear"):
            self.assertEqual(pv(text), "NONE", repr(text))

    def test_review_without_a_verdict_asks_the_next_reviewer_once(self):
        (self.wt / "f.rs").write_text("a")
        git(self.wt, "add", "-A")
        git(self.wt, "commit", "-qm", "feat: f")
        env = dict(self.env, NV_PORT_REVIEW_MODELS="opencode:a/glm-x,pi-free:free/minimax-m3,pi-free:free/qwen3.6-35b-a3b")
        asked = []

        def run(env_, payload, sandbox=None):
            asked.append(payload["model"])
            return {"status": "ok", "output": "VERDICT: ACCEPT" if len(asked) == 2 else "looks fine"}

        with mock.patch.object(porting_agent, "gateway", run):
            self.assertEqual(porting_agent.review(env), 0)
        self.assertEqual(len(asked), 2)
        asked.clear()
        with mock.patch.object(porting_agent, "gateway", lambda *a, **k: {"status": "ok", "output": "fine"}):
            self.assertEqual(porting_agent.review(env), 1)

    def test_a_limited_model_falls_over_to_the_next_and_cools_down(self):
        env = dict(self.env, NV_PORT_WORKER_MODELS="free/deepseek-v4.1-flash,opencode:opencode-go/hy4-flash-free",
                   NV_PORT_FAMILY="small")
        order = porting_agent.candidates(env, "NV_PORT_WORKER", porting_agent.DEFAULT_WORKER)
        self.assertEqual(len(order), 2)
        limited = {"status": "failed", "summary": "every free deployment is limited; back in 20021s"}
        self.assertTrue(porting_agent.is_limited(limited))
        self.assertFalse(porting_agent.is_limited({"status": "ok", "summary": "429 mentioned"}))
        porting_agent.mark_limited(env, order[0][1], json.dumps(limited))
        self.assertGreater(porting_agent.cooling(env)[order[0][1]], 20000 + __import__("time").time() - 5)
        again = porting_agent.candidates(env, "NV_PORT_WORKER", porting_agent.DEFAULT_WORKER)
        self.assertEqual(again[-1], order[0])
        self.assertEqual(sorted(p[0] for p in order), ["opencode", "pi-free"])

    def test_a_provider_5xx_is_limited_too(self):
        down = {"status": "failed", "reason": "client-error",
                "failure": {"reason": "the client reported: 503: {\"message\":\"ServiceUnavailableError\"}"}}
        self.assertTrue(porting_agent.is_limited(down))
        compile_error = {"status": "failed", "reason": "check-failed", "summary": "src/a.rs:503: error"}
        self.assertFalse(porting_agent.is_limited(compile_error))

    def test_the_cooldown_backs_off_exponentially_and_is_shared_with_the_pool(self):
        import model_pool
        env = dict(self.env, NV_PORT_COOLDOWN=str(Path(self.tmp.name) / "health.json"))
        now = __import__("time").time()
        porting_agent.mark_limited(env, "free/a-1", "429")
        first = porting_agent.cooling(env)["free/a-1"] - now
        porting_agent.mark_limited(env, "free/a-1", "429")
        second = porting_agent.cooling(env)["free/a-1"] - now
        self.assertAlmostEqual(second / first, 2.0, delta=0.05)
        self.assertIn("free/a-1", model_pool.Health(env["NV_PORT_COOLDOWN"]).parked())

    def test_an_unwritable_cooldown_table_is_reported_not_fatal(self):
        blocker = Path(self.tmp.name) / "blocker"
        blocker.write_text("a file, not a directory", encoding="utf-8")
        env = dict(self.env, NV_PORT_COOLDOWN=str(blocker / "health.json"), NV_PORT_WORKER_MODELS="free/a-1")
        with mock.patch("sys.stderr") as err:
            porting_agent.mark_limited(env, "free/a-1", "429")
            porting_agent.probe(env, runner=lambda e, p, sandbox=None: {"status": "failed"})
        self.assertEqual(porting_agent.cooling(env), {})
        self.assertIn("cooldown not written", "".join(str(c) for c in err.write.call_args_list))

    def test_work_never_retries_a_parked_model(self):
        models = []

        def fake(env, payload, sandbox=None):
            models.append(payload["model"])
            return {"status": "failed", "summary": "429 rate limited"}

        env = dict(self.env, NV_PORT_WORKER_MODELS="free/a-1,free/b-1", NV_PORT_FAMILY="x")
        porting_agent.mark_limited(env, "free/a-1", "429")
        with mock.patch.object(porting_agent, "gateway", fake):
            self.assertEqual(porting_agent.work(env), 1)
        self.assertEqual(models, ["free/b-1"])

    def test_work_tries_the_next_model_when_the_first_is_limited(self):
        gw = Path(self.tmp.name) / "gw"
        subprocess.run(["git", "clone", "-q", "--no-hardlinks", str(self.wt), str(gw)], check=True,
                       env={"PATH": "/usr/bin:/bin:/run/current-system/sw/bin"})
        (gw / "crates/engine-typed/src").mkdir(parents=True, exist_ok=True)
        (gw / "crates/engine-typed/src/new.rs").write_text("x\n")
        git(gw, "add", "-A")
        models, names = [], []

        def fake(env, payload, sandbox=None):
            models.append(payload["model"])
            names.append(payload["workflow"])
            if len(models) == 1:
                return {"status": "failed", "summary": "429 every free deployment is limited; back in 100s"}
            return {"status": "ok", "worktree": str(gw)}

        env = dict(self.env, NV_PORT_WORKER_MODELS="free/a-1,free/b-1")
        with mock.patch.object(porting_agent, "gateway", fake):
            self.assertEqual(porting_agent.work(env), 0)
        self.assertEqual(len(set(models)), 2)
        self.assertEqual(len(set(names)), 2)  # each run its own workflow: an ended one refuses new runs

    def test_work_appends_the_previous_failure_to_its_prompt(self):
        failure = Path(self.tmp.name) / "failure.txt"
        failure.write_text(
            "Failing cases: fade::bad_case\nerror[E0308]: mismatched types\n",
            encoding="utf-8",
        )
        gw = Path(self.tmp.name) / "gw-retry"
        subprocess.run(["git", "clone", "-q", "--no-hardlinks", str(self.wt), str(gw)],
                       check=True, env={"PATH": "/usr/bin:/bin:/run/current-system/sw/bin"})
        (gw / "crates/engine-typed/src").mkdir(parents=True, exist_ok=True)
        (gw / "crates/engine-typed/src/retry.rs").write_text("// SPDX-License-Identifier: GPL-3.0-only\n")
        git(gw, "add", "-A")
        seen = {}

        def fake(env, payload, sandbox=None):
            seen.update(payload)
            return {"status": "ok", "worktree": str(gw)}

        with mock.patch.object(porting_agent, "gateway", fake):
            self.assertEqual(porting_agent.work(dict(self.env, NV_PORT_FAILURE_FILE=str(failure))), 0)
        self.assertIn("Your previous attempt failed with this output", seen["prompt"])
        self.assertIn("fade::bad_case", seen["prompt"])
        self.assertIn("error[E0308]", seen["prompt"])

    def test_a_worker_records_how_long_it_waited_for_its_slots(self):
        gw = Path(self.tmp.name) / "gw"
        subprocess.run(["git", "clone", "-q", "--no-hardlinks", str(self.wt), str(gw)], check=True,
                       env={"PATH": "/usr/bin:/bin:/run/current-system/sw/bin"})
        (gw / "crates/engine-typed/src").mkdir(parents=True, exist_ok=True)
        (gw / "crates/engine-typed/src/new.rs").write_text("x\n")
        git(gw, "add", "-A")
        clock = iter([100.0, 100.0, 107.5, 107.5, 110.0, 110.0, 110.0, 110.0, 110.0])
        with mock.patch.object(porting_agent, "gateway",
                               lambda *a, **k: {"status": "ok", "worktree": str(gw)}), \
                mock.patch.object(porting_agent.time, "time", lambda: next(clock, 110.0)):
            self.assertEqual(porting_agent.work(self.env), 0)
        rows = [json.loads(x) for x in Path(self.env["NV_PORT_METRICS"]).read_text().splitlines()]
        self.assertTrue(all("wait_seconds" in r for r in rows))
        self.assertEqual(rows[-1]["wait_seconds"], 7.5)

    def test_each_row_records_its_own_wait_so_the_rows_sum_to_the_total(self):
        env = dict(self.env, NV_PORT_REVIEW_MODELS="free/a-1,free/b-1")
        Path(self.env["NV_PORT_QUEUE_FILE"] + ".worker").write_text("free/zzz-1\n")
        answers = iter([{"status": "failed", "summary": "429 limited; back in 5s"},
                        {"status": "ok", "output": "VERDICT: ACCEPT"}])
        clock, waits = [100.0], iter([3.0, 4.0])

        class Waiting:
            """Entering the slot takes as long as the next wait: a stand-in for a busy provider."""

            def __enter__(self):
                clock[0] += next(waits)

            def __exit__(self, *_):
                return False

        with mock.patch.object(porting_agent, "gateway", lambda *a, **k: next(answers)), \
                mock.patch.object(porting_agent, "provider_slot", lambda *a: Waiting()), \
                mock.patch.object(porting_agent.time, "time", lambda: clock[0]):
            self.assertEqual(porting_agent.review(env), 0)
        rows = [json.loads(x) for x in Path(self.env["NV_PORT_METRICS"]).read_text().splitlines()]
        self.assertEqual([r["wait_seconds"] for r in rows], [3.0, 4.0])

    def test_a_limited_reviewer_is_recorded_with_its_wait(self):
        env = dict(self.env, NV_PORT_REVIEW_MODELS="free/a-1,free/b-1")
        Path(self.env["NV_PORT_QUEUE_FILE"] + ".worker").write_text("free/zzz-1\n")
        answers = iter([{"status": "failed", "summary": "429 limited; back in 5s"},
                        {"status": "ok", "output": "VERDICT: ACCEPT"}])
        with mock.patch.object(porting_agent, "gateway", lambda *a, **k: next(answers)):
            self.assertEqual(porting_agent.review(env), 0)
        rows = [json.loads(x) for x in Path(self.env["NV_PORT_METRICS"]).read_text().splitlines()]
        self.assertEqual([r.get("outcome") for r in rows], ["limited", None])
        self.assertEqual(rows[1]["verdict"], "ACCEPT")
        self.assertIn("wait_seconds", rows[0])

    def test_a_parked_reviewer_is_skipped_and_all_parked_workers_end_the_run(self):
        env = dict(self.env, NV_PORT_REVIEW_MODELS="free/a-1,free/b-1", NV_PORT_WORKER_MODELS="free/c-1,free/d-1")
        Path(self.env["NV_PORT_QUEUE_FILE"] + ".worker").write_text("free/zzz-1\n")
        porting_agent.mark_limited(env, "free/a-1", "429")
        asked = []

        def run(env_, payload, sandbox=None):
            asked.append(payload["model"])
            return {"status": "ok", "output": "no verdict line"}

        with mock.patch.object(porting_agent, "gateway", run):
            self.assertEqual(porting_agent.review(env), 1)  # the parked one is never asked as the fallback
            self.assertEqual(asked, ["free/b-1"])
            for model in ("free/c-1", "free/d-1"):
                porting_agent.mark_limited(env, model, "429")
            self.assertEqual(porting_agent.work(env), 1)
        self.assertEqual(asked, ["free/b-1"])  # no worker ran
        rows = [json.loads(x) for x in Path(self.env["NV_PORT_METRICS"]).read_text().splitlines()]
        self.assertEqual(rows[-1]["outcome"], "limited")

    def test_rates_count_a_limited_reviewer_as_limited_not_as_a_review(self):
        path = Path(self.tmp.name) / "rl.jsonl"
        path.write_text(json.dumps({"role": "reviewer", "model": "r", "outcome": "limited"}) + "\n")
        row = porting_agent.rates(path)["r"]
        self.assertEqual((row["limited"], row["reviews"]), (1, 0))

    def test_rates_count_outcomes_per_model(self):
        path = Path(self.tmp.name) / "r.jsonl"
        path.write_text("\n".join(json.dumps(r) for r in [
            {"role": "worker", "model": "m", "outcome": "committed", "seconds": 2},
            {"role": "worker", "model": "m", "outcome": "limited"},
            {"role": "reviewer", "model": "r", "verdict": "ACCEPT"}]) + "\nnot json\n")
        table = porting_agent.rates(path)
        self.assertEqual((table["m"]["runs"], table["m"]["committed"], table["m"]["limited"]), (2, 1, 1))
        self.assertEqual(table["r"]["accepted"], 1)
        self.assertEqual(porting_agent.rates(Path(self.tmp.name) / "none"), {})
        self.assertEqual(porting_agent.main(["rates"], env={"NV_PORT_METRICS": str(path)}), 0)

    def test_probe_parks_failing_models_for_an_hour(self):
        env = dict(self.env, NV_PORT_WORKER_MODELS="free/a-1,free/b-1", NV_PORT_REVIEW_MODELS="free/c-1")

        names = []

        def stub(env, payload, sandbox=None):
            names.append(payload["workflow"])
            return {"status": "failed" if payload["model"] == "free/b-1" else "done"}

        outcome = porting_agent.probe(env, runner=stub)
        self.assertEqual(len(set(names)), 3)
        self.assertEqual(outcome, {"free/a-1": True, "free/b-1": False, "free/c-1": True})
        self.assertEqual(list(porting_agent.cooling(env)), ["free/b-1"])
        order = porting_agent.candidates({**env, "NV_PORT_FAMILY": "x"}, "NV_PORT_WORKER", porting_agent.DEFAULT_WORKER)
        self.assertEqual(order[-1][1], "free/b-1")
        porting_agent.probe(env, runner=lambda e, p, sandbox=None: {"status": "ok"})
        self.assertEqual(porting_agent.cooling(env), {})

    def test_a_foreign_worktree_notice_with_staged_work_is_taken(self):
        gw = Path(self.tmp.name) / "gw"
        subprocess.run(["git", "clone", "-q", "--no-hardlinks", str(self.wt), str(gw)], check=True,
                       env={"PATH": "/usr/bin:/bin:/run/current-system/sw/bin"})
        (gw / "crates/engine-typed/src").mkdir(parents=True, exist_ok=True)
        (gw / "crates/engine-typed/src/new.rs").write_text("x\n")
        result = {"status": "failed", "reason": "foreign-worktree-change", "worktree": str(gw),
                  "staged_files": ["crates/engine-typed/src/new.rs"]}
        self.assertTrue(porting_agent.is_foreign_only(result))
        self.assertFalse(porting_agent.is_foreign_only({**result, "staged_files": []}))
        self.assertFalse(porting_agent.is_foreign_only({**result, "reason": "timeout"}))
        with mock.patch.object(porting_agent, "gateway", lambda *a, **k: result):
            self.assertEqual(porting_agent.work(self.env), 0)
        self.assertTrue((self.wt / "crates/engine-typed/src/new.rs").is_file())

    def test_template_family_is_the_smallest_suite(self):
        self.assertEqual(porting_agent.template_family(self.wt), "small")


if __name__ == "__main__":
    unittest.main()
