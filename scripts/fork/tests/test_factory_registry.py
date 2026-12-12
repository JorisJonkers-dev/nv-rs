# SPDX-License-Identifier: GPL-3.0-only
"""Tests of the factory's run registry (scripts/fork/factory_registry.py).

Run: python3 -I -m unittest discover -s scripts/fork/tests -p test_factory_registry.py
Temporary directories only; the user's own state directory is never read or written.
"""
import io
import json
import os
import subprocess
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import factory_registry as fr


class Location(unittest.TestCase):
    def test_the_state_directory_is_the_variable_else_the_xdg_state_home_else_the_users_state(self):
        self.assertEqual(fr.state_dir({"NV_FACTORY_STATE": "/s/factory", "XDG_STATE_HOME": "/x"}),
                         Path("/s/factory"))
        self.assertEqual(fr.state_dir({"XDG_STATE_HOME": "/x"}), Path("/x/nv-factory"))
        self.assertEqual(fr.state_dir({"NV_FACTORY_STATE": "", "XDG_STATE_HOME": ""}),
                         Path.home() / ".local" / "state" / "nv-factory")
        self.assertEqual(fr.registry_path({"NV_FACTORY_STATE": "/s"}), Path("/s/runs.jsonl"))
        with mock.patch.dict(os.environ, {"NV_FACTORY_STATE": "/from/env"}):
            self.assertEqual(fr.registry_path(), Path("/from/env/runs.jsonl"))

    def test_with_no_home_the_state_directory_must_be_set_and_a_run_never_fails_on_it(self):
        with mock.patch.object(fr.Path, "home", side_effect=RuntimeError("Could not determine home directory")):
            with self.assertRaisesRegex(fr.NoStateDir, "set NV_FACTORY_STATE or XDG_STATE_HOME"):
                fr.state_dir({})
            self.assertEqual(fr.state_dir({"XDG_STATE_HOME": "/x"}), Path("/x/nv-factory"))
            self.assertEqual(fr.role_of("work", "/w", "factory_worker", {}), "trial")
            with mock.patch("sys.stderr", new_callable=io.StringIO) as err:
                self.assertFalse(fr.register("work", Path("/w"), "factory_worker", env={}))
            self.assertIn("factory_registry: the run registry: no home directory is known", err.getvalue())


class Roles(unittest.TestCase):
    def test_a_run_is_production_benchmark_or_trial_by_how_it_was_started(self):
        env = {"NV_FACTORY_STATE": "/s"}
        self.assertEqual(fr.role_of("work", "/s/prod/work", "factory_worker", env), "production")
        self.assertEqual(fr.role_of("work", "/s/production-ish/work", "factory_worker", env), "trial")
        self.assertEqual(fr.role_of("work", "/tmp/nv-factory-worker", "factory_worker", env), "trial")
        self.assertEqual(fr.role_of("work", "/s/prod/work", "bench_run", env), "benchmark")
        self.assertEqual(fr.role_of("bench-log", "/docs/log.jsonl", "hand", env), "benchmark")
        self.assertEqual(fr.role_of("work", "/tmp/w", "factory_worker", {**env, "NV_FACTORY_ROLE": "production"}),
                         "production")
        self.assertEqual(fr.role_of("work", "/tmp/w", "factory_worker", {**env, "NV_FACTORY_ROLE": "odd"}), "trial")
        with mock.patch.dict(os.environ, env):
            self.assertEqual(fr.role_of("work", "/s/prod/w", "x"), "production")

    def test_a_line_written_before_roles_gets_one_from_its_source_and_path(self):
        with tempfile.TemporaryDirectory() as tmp:
            registry = Path(tmp) / "runs.jsonl"
            registry.write_text(json.dumps({"kind": "work", "path": "/w", "source": "bench_run"}) + "\n" +
                                json.dumps({"kind": "work", "path": "/v", "role": "nonsense"}) + "\n", encoding="utf-8")
            self.assertEqual([e["role"] for e in fr.entries(registry)], ["benchmark", "trial"])
            # an older worker line takes its role under the real environment: its production directory and its role
            registry.write_text(json.dumps({"kind": "work", "path": "/s/prod/w", "source": "factory_worker"}) + "\n",
                                encoding="utf-8")
            with mock.patch.dict(os.environ, {"NV_FACTORY_STATE": "/s"}):
                self.assertEqual(fr.entries(registry)[0]["role"], "production")
            with mock.patch.dict(os.environ, {"NV_FACTORY_STATE": "/elsewhere", "NV_FACTORY_ROLE": "benchmark"}):
                self.assertEqual(fr.entries(registry)[0]["role"], "benchmark")
            self.assertEqual(fr.entries(registry, {"NV_FACTORY_STATE": "/t"})[0]["role"], "trial")


class Registry(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.registry = self.root / "state" / "runs.jsonl"
        self.work = self.root / "work-a"
        self.work.mkdir()
        self.log = self.root / "bench.jsonl"
        self.log.write_text("", encoding="utf-8")

    def test_a_run_location_is_appended_once_with_its_time_kind_and_source(self):
        self.assertTrue(fr.register("work", self.work, "factory_worker", self.registry, at=12.0))
        self.assertFalse(fr.register("work", self.work, "factory_worker", self.registry, at=13.0))  # a second run
        self.assertTrue(fr.register("bench-log", self.log, "bench_run", self.registry, at=14.0))
        self.assertEqual(fr.entries(self.registry), [
            {"at": 12.0, "kind": "work", "path": str(self.work), "source": "factory_worker", "role": "trial"},
            {"at": 14.0, "kind": "bench-log", "path": str(self.log), "source": "bench_run", "role": "benchmark"}])

    def test_a_relative_path_is_kept_absolute(self):
        with mock.patch.object(fr.Path, "cwd", return_value=self.root):
            os.chdir(self.root)
            self.addCleanup(os.chdir, HERE)
            fr.register("work", Path("work-a"), "hand", self.registry)
        self.assertEqual(fr.registered(self.registry), ([(self.work, "trial")], []))

    def test_the_check_reads_the_registry_through_the_locked_handle(self):
        fr.register("work", self.work, "factory_worker", self.registry)
        locked = []
        real_flock = fr.fcntl.flock

        def flock(handle, op):
            locked.append(op)
            real_flock(handle, op)

        with mock.patch.object(fr.fcntl, "flock", side_effect=flock), \
                mock.patch.object(fr, "entries", side_effect=AssertionError("a second open of the registry")):
            self.assertFalse(fr.register("work", self.work, "factory_worker", self.registry))
            self.assertTrue(fr.register("work", self.root, "factory_worker", self.registry))
        self.assertEqual(locked, [fr.fcntl.LOCK_EX, fr.fcntl.LOCK_UN] * 2)

    def test_two_runs_that_start_together_add_their_shared_location_once(self):
        barrier = threading.Barrier(8)

        def add():
            barrier.wait()
            fr.register("work", self.work, "factory_worker", self.registry)

        threads = [threading.Thread(target=add) for _ in range(8)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        self.assertEqual(len(fr.entries(self.registry)), 1)

    def test_a_missing_registry_is_empty(self):
        self.assertEqual(fr.entries(self.root / "none.jsonl"), [])
        self.assertEqual(fr.registered(self.root / "none.jsonl"), ([], []))

    def test_reading_skips_bad_lines_and_duplicates_and_keeps_locations_that_are_gone(self):
        gone = self.root / "cleaned-tmp"
        lines = [{"kind": "work", "path": str(self.work)}, "not json", [1], {"kind": "other", "path": "/x"},
                 {"kind": "work", "path": ""}, {"kind": "work", "path": 3}, {"kind": "work", "path": str(gone)},
                 {"kind": "bench-log", "path": str(self.log)}, {"kind": "work", "path": str(self.work)},
                 {"kind": "bench-log", "path": str(self.work)}, {"kind": "work", "path": str(self.log)},
                 {"kind": "bench-log", "path": str(self.log)}]
        self.registry.parent.mkdir()
        self.registry.write_text("".join((l if isinstance(l, str) else json.dumps(l)) + "\n" for l in lines),
                                 encoding="utf-8")
        self.assertEqual(len(fr.entries(self.registry)), 7)
        # once each with its first role, in the order first added; a location that is gone stays (history)
        self.assertEqual(fr.registered(self.registry), ([(self.work, "trial"), (gone, "trial"), (self.log, "trial")],
                                                        [self.log, self.work]))

    def test_a_registry_that_cannot_be_written_never_fails_the_run(self):
        self.registry.parent.mkdir()
        self.registry.mkdir()  # a directory where the file goes
        with mock.patch("sys.stderr", new_callable=io.StringIO) as err:
            self.assertFalse(fr.register("work", self.work, "factory_worker", self.registry))
            self.assertFalse(fr.register("nonsense", self.work, "factory_worker", self.root / "r.jsonl"))
        self.assertEqual(err.getvalue().count("factory_registry:"), 2)
        self.assertIn("kind is one of work, bench-log", err.getvalue())
        self.assertFalse((self.root / "r.jsonl").exists())


class Command(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.registry = self.root / "runs.jsonl"

    def main(self, *argv):
        out = io.StringIO()
        return fr.main(list(argv), out=out), json.loads(out.getvalue())

    def test_add_and_list(self):
        code, out = self.main("--registry", str(self.registry), "add", "work", str(self.root))
        self.assertEqual((code, out), (0, {"registry": str(self.registry), "added": True}))
        self.assertEqual(fr.entries(self.registry)[0]["source"], "hand")
        code, out = self.main("--registry", str(self.registry), "list")
        self.assertEqual((code, out["work"], out["bench_log"]), (0, [{"path": str(self.root), "role": "trial"}], []))
        code, out = self.main("--registry", str(self.registry), "add", "work", str(self.root / "p"), "--role",
                              "production")
        self.assertEqual(fr.registered(self.registry)[0][1], (self.root / "p", "production"))
        with mock.patch.dict(os.environ, {"NV_FACTORY_STATE": str(self.root)}):
            self.assertEqual(self.main("list")[1]["registry"], str(self.registry))

    def test_a_benchmark_log_refuses_a_role_and_a_known_location_says_so(self):
        with mock.patch("sys.stderr", new_callable=io.StringIO) as err, self.assertRaises(SystemExit) as raised:
            self.main("--registry", str(self.registry), "add", "bench-log", str(self.root / "b.jsonl"), "--role",
                      "trial")
        self.assertEqual(raised.exception.code, 2)
        self.assertIn("--role applies to work directories only", err.getvalue())
        self.assertEqual(fr.entries(self.registry), [])
        args = ("--registry", str(self.registry), "add", "work", str(self.root))
        self.assertNotIn("note", self.main(*args)[1])
        out = self.main(*args)[1]
        self.assertEqual(out["added"], False)
        self.assertEqual(out["note"], f"already registered: {self.root}")

    def test_the_script_runs_as_a_command(self):
        done = subprocess.run([sys.executable, "-I", str(HERE.parent / "factory_registry.py"), "--registry",
                               str(self.registry), "list"], capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(json.loads(done.stdout)["work"], [])


if __name__ == "__main__":
    unittest.main()
