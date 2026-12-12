# SPDX-License-Identifier: GPL-3.0-only
"""Tests of the sandboxed verifier (scripts/fork/verifier.py).

Run: python3 -I -m unittest discover -s scripts/fork/tests -v
No docker and no network: the container runtime is a stand-in; the file copy runs for real (with a plain copy when
the temporary directory is not on a copy-on-write filesystem).
"""
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import verifier

TOOLCHAIN = '[toolchain]\nchannel = "1.100.0"\nprofile = "minimal"\n'
GOOD = ("test result: ok. 2 passed\nVERIFIER_EXIT=0\nVERIFIER_PEAK=5627412480\n"
        "VERIFIER_SCCACHE Cache hits=40\nVERIFIER_SCCACHE Cache misses=2\n")


class Docker:
    """A stand-in for the container runtime and for `cp`: it records calls and answers by command."""

    def __init__(self, image=True, build=0, run_output=GOOD, run_code=0, leaves_container=False, cp_code=0):
        self.calls, self.image, self.build = [], image, build
        self.run_output, self.run_code, self.leaves, self.cp_code = run_output, run_code, leaves_container, cp_code
        self.cloned_to = None

    def __call__(self, argv, cwd=".", input=None):
        argv = [str(a) for a in argv]
        self.calls.append((argv, input))
        if argv[:3] == ["docker", "image", "inspect"]:
            return (0 if self.image else 1), ""
        if argv[:2] == ["docker", "build"]:
            return self.build, "build output\n" if not self.build else "no space\n"
        if argv[0] == "cp":
            if self.cp_code:
                return self.cp_code, "cp: cannot clone\n"
            dest = Path(argv[-1])
            dest.mkdir(parents=True)
            (dest / "marker").write_text("x", encoding="utf-8")
            self.cloned_to = dest
            return 0, ""
        if argv[:2] == ["docker", "run"]:
            return self.run_code, self.run_output
        if argv[:3] == ["docker", "ps", "-a"]:
            return 0, "left\n" if self.leaves else ""
        return 0, ""


class Repo(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name) / "repo"
        self.root.mkdir()
        (self.root / "rust-toolchain.toml").write_text(TOOLCHAIN, encoding="utf-8")
        (self.root / "Cargo.lock").write_text("lock one\n", encoding="utf-8")
        import subprocess
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)  # the verified checkout is a worktree
        self.seed = Path(self.tmp.name) / "seed"
        self.seed.mkdir()
        self.work = Path(self.tmp.name) / "work"


class Image(Repo):
    def test_the_channel_comes_from_the_toolchain_file(self):
        self.assertEqual(verifier.channel(self.root), "1.100.0")
        (self.root / "rust-toolchain.toml").write_text("[toolchain]\n", encoding="utf-8")
        with self.assertRaises(verifier.VerifierError):
            verifier.channel(self.root)

    def test_the_dockerfile_pins_every_tool_with_its_digest(self):
        text = verifier.dockerfile("1.100.0")
        self.assertTrue(text.startswith("FROM rust:1.100.0-slim\n"))
        for name, url, digest, _ in verifier.TOOLS:
            self.assertIn(url, text)
            self.assertIn(f"{digest}  /tmp/{name}.tgz", text)
            self.assertRegex(digest, r"^[0-9a-f]{64}$")
        self.assertIn("sha256sum -c", text)
        self.assertIn("SCCACHE_DIR=/sccache", text)

    def test_the_image_carries_the_pinned_nightly_and_cargo_fuzz(self):
        text = verifier.dockerfile("1.100.0")
        self.assertIn(f"rustup toolchain install {verifier.FUZZ_NIGHTLY} --profile minimal", text)
        self.assertIn(f"cargo install --locked --root /usr/local cargo-fuzz@{verifier.CARGO_FUZZ}", text)
        self.assertRegex(verifier.CARGO_FUZZ, r"^\d+\.\d+\.\d+$")
        self.assertRegex(verifier.FUZZ_NIGHTLY, r"^nightly-\d{4}-\d{2}-\d{2}$")
        self.assertIn(" g++ ", text)  # libFuzzer's C++

    def test_the_tag_changes_with_the_lock_file_and_the_toolchain(self):
        first = verifier.image_tag(self.root)
        self.assertRegex(first, r"^nv-rs-verifier:[0-9a-f]{12}$")
        self.assertEqual(verifier.image_tag(self.root), first)
        (self.root / "Cargo.lock").write_text("lock two\n", encoding="utf-8")
        second = verifier.image_tag(self.root)
        self.assertNotEqual(second, first)
        (self.root / "rust-toolchain.toml").write_text(TOOLCHAIN.replace("1.100.0", "1.101.0"), encoding="utf-8")
        self.assertNotEqual(verifier.image_tag(self.root), second)

    def test_an_existing_image_is_not_built_again(self):
        docker = Docker(image=True)
        tag, built = verifier.ensure_image(self.root, docker)
        self.assertEqual((tag, built), (verifier.image_tag(self.root), False))
        self.assertFalse([c for c, _ in docker.calls if c[:2] == ["docker", "build"]])

    def test_a_missing_image_is_built_from_the_dockerfile_on_stdin(self):
        docker = Docker(image=False)
        tag, built = verifier.ensure_image(self.root, docker)
        self.assertTrue(built)
        argv, text = next(c for c in docker.calls if c[0][:2] == ["docker", "build"])
        self.assertEqual(argv[-3:], ["-t", tag, "-"])
        self.assertEqual(text, verifier.dockerfile("1.100.0"))

    def test_a_failing_build_is_an_error(self):
        with self.assertRaisesRegex(verifier.VerifierError, "no space"):
            verifier.ensure_image(self.root, Docker(image=False, build=1))


class Seed(Repo):
    def test_the_seed_is_copied_copy_on_write_and_never_written(self):
        docker = Docker()
        verifier.clone_seed(self.seed, self.work / "t", docker)
        argv = docker.calls[-1][0]
        self.assertEqual(argv[:3], ["cp", "-a", "--reflink=always"])
        self.assertEqual(argv[3], str(self.seed))

    def test_a_missing_seed_or_an_existing_target_is_refused(self):
        with self.assertRaises(verifier.VerifierError):
            verifier.clone_seed(self.seed / "nope", self.work / "t", Docker())
        (self.work / "t").mkdir(parents=True)
        with self.assertRaises(verifier.VerifierError):
            verifier.clone_seed(self.seed, self.work / "t", Docker())

    def test_a_failed_copy_names_the_filesystem_and_leaves_nothing(self):
        with self.assertRaisesRegex(verifier.VerifierError, "btrfs"):
            verifier.clone_seed(self.seed, self.work / "t", Docker(cp_code=1))
        self.assertFalse((self.work / "t").exists())

    def test_the_real_copy_command_copies_a_tree_where_reflinks_work(self):
        dest = Path(self.tmp.name) / "real"
        (self.seed / "a").write_text("1", encoding="utf-8")
        try:
            verifier.clone_seed(self.seed, dest)
        except verifier.VerifierError as exc:
            self.skipTest(f"no copy-on-write here: {exc}")
        self.assertEqual((dest / "a").read_text(encoding="utf-8"), "1")


class Running(Repo):
    def verify(self, docker, **kw):
        return verifier.verify(self.root, self.seed, ["cargo", "test"], runner=docker, workdir=self.work, **kw)

    def test_the_container_is_capped_offline_and_sees_the_repository_at_its_own_path(self):
        docker = Docker()
        self.verify(docker, memory="12g")
        argv = next(c for c, _ in docker.calls if c[:2] == ["docker", "run"])
        self.assertIn("--rm", argv)
        self.assertEqual(argv[argv.index("--memory") + 1], "12g")
        self.assertEqual(argv[argv.index("--memory-swap") + 1], "12g")
        self.assertEqual(argv[argv.index("--network") + 1], "none")
        root = str(self.root.resolve())
        self.assertIn(f"{root}:{root}", argv)
        self.assertEqual(argv[argv.index("-w") + 1], root)
        # Compared by resolved path: on macOS the temporary folder `/var/...` is `/private/var/...`.
        self.assertIn(f"{self.work.resolve()}/sccache:/sccache", argv)
        self.assertTrue(any(a.endswith("/registry:/usr/local/cargo/registry:ro") for a in argv))
        self.assertEqual(argv[-2:], ["cargo", "test"])

    def test_the_record_has_times_peak_memory_hits_and_what_was_left(self):
        record = self.verify(Docker())
        self.assertEqual((record["exit"], record["peak_bytes"]), (0, 5627412480))
        self.assertEqual((record["sccache_hits"], record["sccache_misses"]), (40, 2))
        self.assertFalse(record["container_left"])
        self.assertEqual(set(record) >= {"clone_seconds", "run_seconds", "disk_left_by_run", "image", "container"}, True)
        self.assertEqual(record["disk_left_by_run"], record["disk_used_after"] - record["disk_used_before"])

    def test_the_copy_and_the_container_are_removed_after_a_failing_run_too(self):
        docker = Docker(run_code=1, run_output="VERIFIER_EXIT=1\n")
        record = self.verify(docker)
        self.assertEqual(record["exit"], 1)
        self.assertFalse(docker.cloned_to and docker.cloned_to.exists())
        self.assertTrue(any(c[:3] == ["docker", "rm", "-f"] for c, _ in docker.calls))

    def test_the_copy_is_removed_when_the_runtime_itself_blows_up(self):
        docker = Docker()

        def boom(argv, cwd=".", input=None):
            if argv[0] == "docker" and argv[1] == "run":
                raise RuntimeError("daemon gone")
            return docker(argv, cwd, input)

        with self.assertRaises(RuntimeError):
            verifier.verify(self.root, self.seed, ["x"], runner=boom, workdir=self.work)
        self.assertFalse(docker.cloned_to and docker.cloned_to.exists())

    def test_stats_come_from_the_marker_lines_only(self):
        self.assertEqual(verifier.parse_stats("noise\nVERIFIER_EXIT=3\nVERIFIER_PEAK=\n"),
                         {"exit": 3, "peak_bytes": None, "sccache_hits": None, "sccache_misses": None})
        self.assertEqual(verifier.parse_stats("")["exit"], None)

    def test_a_relative_workdir_and_cache_reach_docker_as_absolute_paths_and_are_created(self):
        docker = Docker()
        with tempfile.TemporaryDirectory() as cwd:
            import os
            old = os.getcwd()
            os.chdir(cwd)
            try:
                verifier.verify(self.root, self.seed, ["x"], runner=docker, workdir="w/deep", cache="c")
            finally:
                os.chdir(old)
            argv = next(c for c, _ in docker.calls if c[:2] == ["docker", "run"])
            mounts = [a for a in argv if a.endswith(":/sccache")]
            self.assertEqual(mounts, [f"{Path(cwd).resolve()}/c:/sccache"])
            self.assertTrue((Path(cwd) / "w" / "deep").is_dir())

    def test_a_refused_copy_never_removes_a_path_the_run_did_not_make(self):
        docker = Docker()
        keep = []

        def refuse(argv, cwd=".", input=None):
            if argv[0] == "cp":
                dest = Path(argv[-1])
                dest.mkdir(parents=True)
                (dest / "precious").write_text("x", encoding="utf-8")
                keep.append(dest)
                return 1, "no"
            return docker(argv, cwd, input)

        with mock.patch.object(verifier.shutil, "rmtree") as rmtree, self.assertRaises(verifier.VerifierError):
            verifier.verify(self.root, self.seed, ["x"], runner=refuse, workdir=self.work)
        for call in rmtree.call_args_list:  # only clone_seed's own cleanup of its failed copy
            self.assertEqual(call.args[0], keep[0])
        self.assertEqual(rmtree.call_count, 1)

    def test_the_workdir_holds_only_the_cache_after_a_run(self):
        record = self.verify(Docker())
        self.assertEqual(record["workdir_bytes_after"], 0)
        (self.work / "sccache" / "f").write_bytes(b"12345")
        link = self.work / "sccache" / "link"
        link.symlink_to(self.work / "sccache" / "f")
        self.assertEqual(verifier.tree_bytes(self.work), 5)
        self.assertEqual([p.name for p in self.work.iterdir()], ["sccache"])

    def test_an_empty_exit_marker_or_unicode_digits_are_not_a_status(self):
        got = verifier.parse_stats("VERIFIER_EXIT=\nVERIFIER_EXIT=\u0663\nVERIFIER_EXIT=7\n")
        self.assertEqual(got["exit"], 7)
        self.assertIsNone(verifier.parse_stats("VERIFIER_EXIT=\n")["exit"])

    def test_a_file_that_vanishes_during_the_walk_is_skipped(self):
        (self.work / "sccache").mkdir(parents=True)
        (self.work / "sccache" / "a").write_bytes(b"123")
        (self.work / "sccache" / "b").write_bytes(b"45")
        real = verifier.os.lstat

        def flaky(path):
            if str(path).endswith("/b"):
                raise FileNotFoundError(path)
            return real(path)

        with mock.patch.object(verifier.os, "lstat", flaky):
            self.assertEqual(verifier.tree_bytes(self.work), 3)

    def test_peak_memory_is_read_from_either_cgroup_layout(self):
        self.assertIn("/sys/fs/cgroup/memory.peak", verifier.INNER)
        self.assertIn("/sys/fs/cgroup/memory/memory.max_usage_in_bytes", verifier.INNER)

    def test_used_bytes_reads_the_filesystem(self):
        self.assertGreater(verifier.used_bytes(self.tmp.name), 0)

    def test_run_gives_127_for_a_missing_program(self):
        self.assertEqual(verifier.run([sys.executable, "-c", "print(1)"])[0], 0)
        self.assertEqual(verifier.run(["cat"], input="x")[1], "x")
        self.assertEqual(verifier.run(["no-such-program-here"])[0], 127)


class Main(Repo):
    def go(self, *args, docker=None):
        out = io.StringIO()
        with mock.patch.object(verifier, "used_bytes", return_value=10):
            code = verifier.main(list(args), root=self.root, runner=docker or Docker(), out=out)
        return code, out.getvalue()

    def test_image_prints_the_tag(self):
        code, out = self.go("image")
        self.assertEqual((code, json.loads(out)["built"]), (0, False))

    def test_run_prints_the_record_and_exits_by_the_command(self):
        target = Path(self.tmp.name) / "rec.json"
        code, out = self.go("run", "--seed", str(self.seed), "--workdir", str(self.work), "--out", str(target),
                            "--", "cargo", "test")
        self.assertEqual((code, json.loads(out)["exit"]), (0, 0))
        self.assertEqual(json.loads(target.read_text(encoding="utf-8"))["image"], json.loads(out)["image"])
        failing = Docker(run_code=1, run_output="VERIFIER_EXIT=1\n")
        self.assertEqual(self.go("run", "--seed", str(self.seed), "--workdir", str(self.work), "--", "x", docker=failing)[0], 1)

    def test_a_leftover_container_is_a_failure_even_when_the_command_passed(self):
        code, _ = self.go("run", "--seed", str(self.seed), "--workdir", str(self.work), "--", "x",
                          docker=Docker(leaves_container=True))
        self.assertEqual(code, 1)

    def test_errors_exit_with_two(self):
        self.assertEqual(self.go("run", "--seed", str(self.seed), "--workdir", str(self.work))[0], 2)
        self.assertEqual(self.go("run", "--seed", str(self.seed / "none"), "--workdir", str(self.work), "--", "x")[0], 2)

    def test_the_script_runs_as_a_command(self):
        import subprocess
        done = subprocess.run([sys.executable, "-I", str(HERE.parent / "verifier.py"), "run", "--seed", "/none"],
                              capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 2)


def git_repo(path, files):
    """A git repository at `path` with `files` committed; returns the path."""
    import subprocess
    path.mkdir(parents=True)
    for name, text in files.items():
        (path / name).parent.mkdir(parents=True, exist_ok=True)
        (path / name).write_text(text, encoding="utf-8")
    for argv in (["init", "-q", "-b", "main"], ["add", "-A"],
                 ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-qm", "base"]):
        subprocess.run(["git", *argv], cwd=path, check=True, capture_output=True)
    return path


class Freshen(Repo):
    """Defect: a worktree older than another worktree's build into the same target reuses that build (#1124)."""

    def test_every_tracked_and_untracked_file_is_newer_than_the_seed_after_freshening(self):
        import os
        repo = git_repo(Path(self.tmp.name) / "wt", {"src/lib.rs": "pub fn a() {}\n", "Cargo.toml": "[package]\n"})
        (repo / "new.rs").write_text("x", encoding="utf-8")  # untracked, not ignored
        (repo / ".gitignore").write_text("ignored/\n", encoding="utf-8")
        (repo / "ignored").mkdir()
        (repo / "ignored" / "big").write_text("x", encoding="utf-8")
        for name in ("src/lib.rs", "Cargo.toml", "new.rs", "ignored/big"):
            os.utime(repo / name, (1000, 1000))
        count = verifier.freshen(repo, now=5000)
        self.assertEqual(count, 4)  # src/lib.rs, Cargo.toml, new.rs, .gitignore
        for name in ("src/lib.rs", "Cargo.toml", "new.rs"):
            self.assertEqual(os.stat(repo / name).st_mtime, 5000)
        self.assertEqual(os.stat(repo / "ignored" / "big").st_mtime, 1000)  # ignored: the lab crate, the target

    def test_a_listed_file_that_is_gone_or_a_link_is_left_alone(self):
        import os
        repo = git_repo(Path(self.tmp.name) / "wt", {"a.rs": "1", "b.rs": "2"})
        (repo / "b.rs").unlink()  # deleted in the worktree, still tracked
        (repo / "l.rs").symlink_to(repo / "a.rs")
        os.utime(repo / "a.rs", (1000, 1000))
        self.assertEqual(verifier.freshen(repo, now=5000), 1)
        self.assertEqual(os.stat(repo / "a.rs").st_mtime, 5000)

    def test_a_warning_git_prints_on_stderr_never_joins_the_file_list(self):
        import os
        import shutil
        repo = git_repo(Path(self.tmp.name) / "wt", {"a.rs": "1", "b.rs": "2"})
        for name in ("a.rs", "b.rs"):
            os.utime(repo / name, (1000, 1000))
        bin_dir = Path(self.tmp.name) / "bin"
        bin_dir.mkdir()
        wrapper = bin_dir / "git"
        wrapper.write_text(f"#!/bin/sh\nprintf 'warning: noise' >&2\nexec {shutil.which('git')} \"$@\"\n",
                           encoding="utf-8")
        wrapper.chmod(0o755)
        with mock.patch.dict(os.environ, {"PATH": f"{bin_dir}:{os.environ['PATH']}"}):
            self.assertEqual(verifier.freshen(repo, now=5000), 2)
        for name in ("a.rs", "b.rs"):
            self.assertEqual(os.stat(repo / name).st_mtime, 5000)

    def test_a_file_name_that_is_not_utf8_is_freshened_too(self):
        import os
        repo = git_repo(Path(self.tmp.name) / "wt", {"a.rs": "1"})
        odd = os.fsencode(str(repo)) + b"/caf\xe9.rs"
        try:
            handle = open(odd, "wb")
        except OSError as exc:
            # APFS (macOS) refuses a file name that is not UTF-8 (EILSEQ); ext4 and NTFS take it.
            self.skipTest(f"this filesystem refuses the name: {exc}")
        with handle:
            handle.write(b"x")
        os.utime(odd, (1000, 1000))
        self.assertEqual(verifier.freshen(repo, now=5000), 2)
        self.assertEqual(os.stat(odd).st_mtime, 5000)

    def test_a_directory_that_is_not_a_worktree_is_an_error(self):
        with self.assertRaisesRegex(verifier.VerifierError, "cannot list"):
            verifier.freshen(Path(self.tmp.name), now=1)

    def test_a_cloned_target_freshens_the_worktree_before_the_container_runs(self):
        order = []
        docker = Docker()

        def runner(argv, cwd=".", input=None):
            if argv[:2] == ["docker", "run"]:
                order.append("run")
            return docker(argv, cwd, input)

        with mock.patch.object(verifier, "freshen", side_effect=lambda root, **_: order.append(("freshen", root)) or 1):
            verifier.verify(self.root, self.seed, ["cargo", "clippy"], runner=runner, workdir=self.work)
        self.assertEqual(order, [("freshen", self.root), "run"])


class OwnTarget(Repo):
    """One target per verified worktree, kept for the task, removed by `drop`."""

    def run_kept(self, docker, root=None):
        with mock.patch.object(verifier, "freshen", return_value=1) as fresh:
            record = verifier.verify(root or self.root, self.seed, ["cargo", "test"], runner=docker,
                                     workdir=self.work, keep=True)
        return record, fresh

    def test_a_kept_target_is_cloned_and_freshened_once_and_reused(self):
        docker = Docker()
        first, fresh = self.run_kept(docker)
        target = verifier.target_for(self.work, self.root)
        self.assertTrue(target.is_dir())
        self.assertEqual(fresh.call_count, 1)
        self.assertTrue(first["target_cloned"])
        argv = next(c for c, _ in docker.calls if c[:2] == ["docker", "run"])
        self.assertIn(f"{target.resolve()}:/target", argv)
        second, fresh = self.run_kept(Docker())
        self.assertEqual(fresh.call_count, 0)  # its own target only ever saw this worktree
        self.assertFalse(second["target_cloned"])
        self.assertTrue(target.is_dir())

    def test_a_target_left_without_its_freshened_marker_is_copied_and_freshened_again(self):
        self.run_kept(Docker())
        target = verifier.target_for(self.work, self.root)
        (target / verifier.FRESH).unlink()  # a run killed between the copy and the freshening
        (target / "stale").write_text("x", encoding="utf-8")
        record, fresh = self.run_kept(Docker())
        self.assertEqual((record["target_cloned"], record["target_incomplete"], fresh.call_count), (True, True, 1))
        self.assertFalse((target / "stale").exists())
        self.assertTrue((target / verifier.FRESH).exists())

    def test_a_kept_target_is_locked_while_its_command_runs(self):
        import fcntl
        held = []

        def runner(argv, cwd=".", input=None):
            if argv[:2] == ["docker", "run"]:
                with open(verifier.target_lock(self.work, self.root), "a", encoding="utf-8") as probe:
                    try:
                        fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
                        held.append(False)
                    except BlockingIOError:
                        held.append(True)
            return Docker()(argv, cwd, input)

        self.run_kept(runner)
        self.assertEqual(held, [True])
        self.assertTrue(verifier.drop(self.work, self.root))  # free again once the command is done

    def test_two_worktrees_never_share_a_target(self):
        other = Path(self.tmp.name) / "other"
        other.mkdir()
        self.assertNotEqual(verifier.target_for(self.work, self.root), verifier.target_for(self.work, other))
        self.assertEqual(verifier.target_for(self.work, self.root), verifier.target_for(self.work, self.root / "."))

    def test_drop_removes_the_target_of_one_worktree_and_sweep_all(self):
        self.run_kept(Docker())
        other = Path(self.tmp.name) / "other"
        other.mkdir()
        for name in ("rust-toolchain.toml", "Cargo.lock"):
            (other / name).write_text((self.root / name).read_text(encoding="utf-8"), encoding="utf-8")
        self.run_kept(Docker(), root=other)
        self.assertTrue(verifier.drop(self.work, self.root))
        self.assertFalse(verifier.target_for(self.work, self.root).exists())
        self.assertFalse(verifier.drop(self.work, self.root))
        self.assertTrue(verifier.target_for(self.work, other).exists())
        self.assertEqual(verifier.sweep(self.work), 1)
        self.assertEqual(list((self.work / "targets").iterdir()), [])
        self.assertEqual(verifier.sweep(Path(self.tmp.name) / "nowhere"), 0)

    def test_the_seed_is_copied_under_the_seed_lock(self):
        import fcntl
        lock = Path(self.tmp.name) / "seed.lock"
        held = []

        def runner(argv, cwd=".", input=None):
            if argv[0] == "cp":
                with open(lock, "a", encoding="utf-8") as probe:
                    try:
                        fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
                        held.append(False)
                    except BlockingIOError:
                        held.append(True)
            return Docker()(argv, cwd, input)

        verifier.clone_seed(self.seed, self.work / "t", runner, lock=lock)
        self.assertEqual(held, [True])


class CargoCommand(Repo):
    """`verifier.py cargo -- ARGS`: what the build daemon runs instead of cargo."""

    def go(self, *args, docker=None, cwd=None):
        out = io.StringIO()
        with mock.patch.object(verifier, "used_bytes", return_value=10), \
                mock.patch.object(verifier, "freshen", return_value=1), \
                mock.patch.object(verifier, "toplevel", return_value=cwd or self.root):
            code = verifier.main(list(args), root=self.root, runner=docker or Docker(), out=out)
        return code, out.getvalue()

    def test_cargo_runs_in_the_worktree_it_is_called_from_with_its_own_kept_target(self):
        docker = Docker(run_output="   Compiling x\nerror[E0425]: cannot find value\nVERIFIER_EXIT=101\n", run_code=101)
        log = Path(self.tmp.name) / "log.jsonl"
        code, out = self.go("cargo", "--seed", str(self.seed), "--workdir", str(self.work), "--log", str(log),
                            "--", "clippy", "-p", "engine-typed", docker=docker)
        self.assertEqual(code, 101)
        self.assertIn("error[E0425]: cannot find value", out)  # the whole output, for the gate to read
        self.assertNotIn("VERIFIER_EXIT", out)
        argv = next(c for c, _ in docker.calls if c[:2] == ["docker", "run"])
        self.assertEqual(argv[-3:], ["clippy", "-p", "engine-typed"])
        self.assertEqual(argv[-4], "cargo")
        self.assertTrue(verifier.target_for(self.work, self.root).is_dir())
        record = json.loads(log.read_text(encoding="utf-8").splitlines()[-1])
        self.assertEqual((record["exit"], record["root"]), (101, str(self.root)))
        self.assertNotIn("output", record)

    def test_a_run_with_no_exit_marker_or_a_left_container_fails(self):
        self.assertEqual(self.go("cargo", "--seed", str(self.seed), "--workdir", str(self.work), "--", "test",
                                 docker=Docker(run_output="killed\n", run_code=137))[0], 137)
        self.assertEqual(self.go("cargo", "--seed", str(self.seed), "--workdir", str(self.work), "--", "test",
                                 docker=Docker(leaves_container=True))[0], 1)
        self.assertEqual(self.go("cargo", "--seed", str(self.seed), "--workdir", str(self.work), "--", "test",
                                 docker=Docker(run_output="", run_code=0))[0], 2)

    def test_drop_and_sweep_commands(self):
        self.go("cargo", "--seed", str(self.seed), "--workdir", str(self.work), "--", "test")
        code, out = self.go("drop", "--root", str(self.root), "--workdir", str(self.work))
        self.assertEqual((code, json.loads(out)), (0, {"dropped": True}))
        code, out = self.go("sweep", "--workdir", str(self.work))
        self.assertEqual((code, json.loads(out)), (0, {"swept": 0}))

    def test_flags_that_cargo_needs_reach_the_container(self):
        docker = Docker()
        with mock.patch.dict(verifier.os.environ, {"RUSTFLAGS": "-Cdebuginfo=0", "SECRET_TOKEN": "x",
                                                    "CARGO_BUILD_JOBS": "4"}):
            self.go("cargo", "--seed", str(self.seed), "--workdir", str(self.work), "--", "test", docker=docker)
        argv = next(c for c, _ in docker.calls if c[:2] == ["docker", "run"])
        self.assertIn("RUSTFLAGS=-Cdebuginfo=0", argv)
        self.assertIn("CARGO_BUILD_JOBS=4", argv)  # the build daemon's job limit holds in the container too
        self.assertFalse(any("SECRET_TOKEN" in a for a in argv))

    def test_a_cargo_command_past_its_timeout_is_stopped_and_its_container_removed(self):
        docker = Docker()
        seen = {}

        def slow(argv, cwd=".", input=None, timeout=None):
            if argv[:2] == ["docker", "run"]:
                seen["timeout"] = timeout
                return 124, "   Compiling x\nverifier: timed out after 7s\n"
            return docker(argv, cwd, input)

        code, out = self.go("cargo", "--seed", str(self.seed), "--workdir", str(self.work), "--timeout", "7",
                            "--", "test", docker=slow)
        self.assertEqual((code, seen["timeout"]), (124, 7.0))
        self.assertIn("verifier: timed out after 7s", out)
        self.assertTrue(any(c[:3] == ["docker", "rm", "-f"] for c, _ in docker.calls))

    def test_run_stops_a_command_at_its_timeout(self):
        code, out = verifier.run(["sleep", "5"], timeout=0.2)
        self.assertEqual(code, 124)
        self.assertIn("timed out after 0.2s", out)
        code, out = verifier.run([sys.executable, "-c", "print('partial', flush=True); import time; time.sleep(5)"],
                                 timeout=1)
        self.assertEqual(code, 124)
        self.assertIn("partial", out)

    def test_toplevel_is_the_worktree_root(self):
        repo = git_repo(Path(self.tmp.name) / "wt", {"a/b.rs": "1"})
        self.assertEqual(verifier.toplevel(repo / "a"), repo.resolve())
        with self.assertRaises(verifier.VerifierError):
            verifier.toplevel(Path(self.tmp.name))

    def test_a_terminated_cargo_command_still_removes_its_container(self):
        import signal
        handler = verifier.exit_on_terminate()
        try:
            with self.assertRaises(SystemExit) as stop:
                signal.getsignal(signal.SIGTERM)(signal.SIGTERM, None)
            self.assertEqual(stop.exception.code, 143)
        finally:
            signal.signal(signal.SIGTERM, handler)


@unittest.skipUnless(__import__("shutil").which("cargo") and __import__("shutil").which("git"), "needs cargo and git")
class SharedTargetCollision(unittest.TestCase):
    """The reproduction of #1124 with real cargo: a seed built by another worktree replays its diagnostics."""

    def test_a_freshened_worktree_is_checked_again_and_gets_its_own_diagnostics(self):
        import os
        import subprocess
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        base = Path(tmp.name)
        manifest = '[package]\nname = "collide"\nversion = "0.1.0"\nedition = "2021"\n[lib]\npath = "lib.rs"\n'
        wt_b = git_repo(base / "b", {"Cargo.toml": manifest, "lib.rs": "pub fn which() -> &'static str { \"B\" }\n"})
        os.utime(wt_b / "lib.rs", (1000, 1000))  # B's files are older than A's build
        wt_a = git_repo(base / "a", {"Cargo.toml": manifest,
                                     "lib.rs": "pub fn which() -> &'static str { let unused_in_a = 1; \"A\" }\n"})
        env = dict(os.environ, CARGO_TARGET_DIR=str(base / "seed"), CARGO_BUILD_JOBS="1", CARGO_NET_OFFLINE="true")

        def check(worktree):
            return subprocess.run(["cargo", "check", "--quiet"], cwd=worktree, env=env, capture_output=True,
                                  text=True, check=False).stderr

        self.assertIn("unused_in_a", check(wt_a))
        self.assertIn("unused_in_a", check(wt_b))  # the collision: A's warning replayed for B
        verifier.freshen(wt_b)
        self.assertNotIn("unused_in_a", check(wt_b))


if __name__ == "__main__":
    unittest.main()
