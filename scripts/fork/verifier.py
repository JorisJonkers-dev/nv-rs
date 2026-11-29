#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""The sandboxed verifier: one throwaway container per run, a copy-on-write copy of a seed target, nothing left behind.

    python3 -I scripts/fork/verifier.py image
    python3 -I scripts/fork/verifier.py run --seed DIR [--memory 12g] [--cache DIR] [--out FILE] -- COMMAND...
    python3 -I scripts/fork/verifier.py cargo --seed DIR [--seed-lock FILE] [--log FILE] [--timeout S] -- CARGO-ARGS...
    python3 -I scripts/fork/verifier.py drop --root WORKTREE
    python3 -I scripts/fork/verifier.py sweep

`image` builds (when missing) the pinned image `nv-rs-verifier:<hash>`: the Rust image of the repository's toolchain
channel plus cargo-nextest, cargo-llvm-cov and sccache from pinned release archives with their SHA-256, the nightly
toolchain `fuzz_gate.FUZZ_NIGHTLY` and cargo-fuzz (built from source at a pinned version with its lock file), which the
scheduled fuzz runs need. The hash covers the Dockerfile text, Cargo.lock and rust-toolchain.toml, so the image is rebuilt when any of them changes. (cargo-fuzz
is installed with the pinned nightly toolchain, for the scheduled fuzz runs.)

`run` copies the seed target with `cp --reflink=always` (copy-on-write on btrfs: it costs no disk until a file is
written), starts one container with `--rm`, `--memory` and `--memory-swap` equal, no network, the repository mounted
at its own absolute path (so sccache and cargo fingerprints match), a fixed sccache directory, and runs COMMAND in it.
Afterwards the copy is removed and the container is made sure to be gone. One JSON record on stdout: the image, the
seconds of the copy and of the run, the command's exit status, the container's peak memory, sccache's hit counts, and
the disk used before and after (shared with whatever else runs on the machine) and the bytes the verifier's own
directory holds afterwards (the sccache directory: the copy is gone). The seed is only ever read.

Cargo hashes a path package relative to its workspace root, and a path package is fresh when no input file is newer
than its last build. So two worktrees of one clone share artifact names, and a worktree whose files are older than
another worktree's build into the same target reuses that build and its cached diagnostics (#1124). A copy of the seed
holds such builds too. After every copy of the seed the worktree is freshened: each file git lists (tracked, or
untracked and not ignored) gets the current time, so nothing the copy holds for a path package counts as fresh.
Registry crates are not checked by time and are still reused.

`cargo` is what the build daemon runs instead of cargo (`NV_BUILD_CARGO`): it runs `cargo CARGO-ARGS` for the worktree
it is called from in one container, with that worktree's own target, copied from the seed (under `--seed-lock`, the
lock the seed's writer holds) and freshened on first use and kept for the next command of the same task. It prints the
whole output, exits with cargo's status and appends its record to `--log`. `drop` removes one worktree's target when
its task ends; `sweep` removes all of them.
"""
import argparse
import fcntl
import hashlib
import json
import os
import re
import shutil
import signal
import stat
import subprocess
import sys
import time
import uuid
from pathlib import Path

FORK = Path(__file__).resolve().parent
REPO = FORK.parent.parent
sys.path.insert(0, str(FORK))
import fuzz_gate

FUZZ_NIGHTLY = fuzz_gate.FUZZ_NIGHTLY  # the pinned nightly of the fuzz runs: one place names it
CARGO_FUZZ = "0.13.2"
TOOLS = (  # name, archive URL, SHA-256, member path inside the archive
    ("cargo-nextest", ("https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-0.9.152/"
                       "cargo-nextest-0.9.152-x86_64-unknown-linux-musl.tar.gz"),
     "521c5f790ed07ee69d0a88403d9d86a8c8ab27977f12fc73f22aa4e7e14a0f71", "cargo-nextest"),
    ("cargo-llvm-cov", ("https://github.com/taiki-e/cargo-llvm-cov/releases/download/v0.9.1/"
                        "cargo-llvm-cov-x86_64-unknown-linux-musl.tar.gz"),
     "3fca950394a3c49457657c158b1619cec8dfd2647ae5b48746734c0ab969a522", "cargo-llvm-cov"),
    ("sccache", ("https://github.com/mozilla/sccache/releases/download/v0.20.1/"
                 "sccache-v0.20.1-x86_64-unknown-linux-musl.tar.gz"),
     "c9f6c5a3ae84d9da0956b28c357a365827bda33f3383647fc0b67484c74a5ea9",
     "sccache-v0.20.1-x86_64-unknown-linux-musl/sccache"),
)
INNER = r"""
"$@"
rc=$?
echo "VERIFIER_EXIT=$rc"
echo "VERIFIER_PEAK=$(cat /sys/fs/cgroup/memory.peak /sys/fs/cgroup/memory/memory.max_usage_in_bytes 2>/dev/null | head -n 1)"
sccache --show-stats 2>/dev/null | sed -n 's/^\(Cache hits\|Cache misses\)  *\([0-9][0-9]*\)$/VERIFIER_SCCACHE \1=\2/p'
exit $rc
"""
FRESH = ".nv-freshened"  # written into a kept target once its worktree is freshened
PASS_ENV = ("CARGO_BUILD_JOBS", "RUSTFLAGS", "RUSTDOCFLAGS", "RUST_BACKTRACE")  # what cargo may hand the container
STAT = re.compile(r"^VERIFIER_(EXIT)=([0-9]+)$|^VERIFIER_(PEAK)=([0-9]*)$|^VERIFIER_SCCACHE (Cache hits|Cache misses)=([0-9]+)$",
                  re.MULTILINE)


class VerifierError(Exception):
    """A failure that ends the run."""


def run(argv, cwd=".", input=None, timeout=None):
    """(exit status, combined output); a missing program is status 127, one past `timeout` seconds 124."""
    try:
        done = subprocess.run([str(a) for a in argv], cwd=str(cwd), input=input, text=True, errors="replace",
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False, timeout=timeout)
    except OSError as exc:
        return 127, f"{argv[0]}: {exc}"
    except subprocess.TimeoutExpired as exc:
        out = exc.stdout.decode(errors="replace") if isinstance(exc.stdout, bytes) else (exc.stdout or "")
        return 124, f"{out}\nverifier: timed out after {timeout:g}s\n"
    return done.returncode, done.stdout


def channel(root):
    """The toolchain channel the repository pins."""
    text = (Path(root) / "rust-toolchain.toml").read_text(encoding="utf-8")
    found = re.search(r'^channel\s*=\s*"([^"]+)"', text, re.MULTILINE)
    if not found:
        raise VerifierError("rust-toolchain.toml names no channel")
    return found.group(1)


def dockerfile(chan):
    """The image's Dockerfile text: the toolchain's own Rust image and the pinned tools."""
    lines = [f"FROM rust:{chan}-slim", ("RUN apt-get update && apt-get install -y --no-install-recommends curl g++ "
              "&& rm -rf /var/lib/apt/lists/*"),
             "RUN rustup component add rustfmt clippy llvm-tools-preview",
             f"RUN rustup toolchain install {FUZZ_NIGHTLY} --profile minimal",
             # libfuzzer-sys builds libFuzzer's C++ (hence g++); cargo-fuzz itself is built by the pinned channel
             f"RUN cargo install --locked --root /usr/local cargo-fuzz@{CARGO_FUZZ} && rm -rf /usr/local/cargo/registry"]
    for name, url, digest, member in TOOLS:
        lines.append(f"RUN curl -fsSL -o /tmp/{name}.tgz {url} && echo '{digest}  /tmp/{name}.tgz' | sha256sum -c - "
                     f"&& tar -xzf /tmp/{name}.tgz -C /tmp && install -m 0755 /tmp/{member} /usr/local/bin/{name} "
                     f"&& rm -rf /tmp/{name}.tgz /tmp/{name} /tmp/sccache-v*")
    lines.append("ENV CARGO_INCREMENTAL=0 SCCACHE_DIR=/sccache")
    return "\n".join(lines) + "\n"


def image_tag(root):
    """`nv-rs-verifier:<hash>`: changes with the Dockerfile, Cargo.lock and rust-toolchain.toml."""
    digest = hashlib.sha256()
    for part in (dockerfile(channel(root)).encode(), (Path(root) / "Cargo.lock").read_bytes(),
                 (Path(root) / "rust-toolchain.toml").read_bytes()):
        digest.update(hashlib.sha256(part).digest())
    return f"nv-rs-verifier:{digest.hexdigest()[:12]}"


def ensure_image(root, runner=run):
    """Build the image unless its tag exists; returns (tag, whether it was built)."""
    tag = image_tag(root)
    if runner(["docker", "image", "inspect", tag])[0] == 0:
        return tag, False
    code, output = runner(["docker", "build", "-t", tag, "-"], input=dockerfile(channel(root)))
    if code:
        raise VerifierError(f"image build failed: {output.strip()[-400:]}")
    return tag, True


def used_bytes(path):
    """Bytes in use on the filesystem holding `path`."""
    usage = shutil.disk_usage(path)
    return usage.used


def tree_bytes(path):
    """Bytes of the files under `path` (what the verifier's own directory holds, apart from the host's noise)."""
    total = 0
    for folder, _, names in os.walk(path):
        for name in names:
            try:
                info = os.lstat(os.path.join(folder, name))
            except OSError:
                continue  # gone since the walk listed it
            if stat.S_ISREG(info.st_mode):
                total += info.st_size
    return total


def clone_seed(seed, dest, runner=run, lock=None):
    """A copy-on-write copy of the seed target; the seed is only read, under `lock` when one is given."""
    seed, dest = Path(seed), Path(dest)
    if not seed.is_dir():
        raise VerifierError(f"the seed {seed} is not a directory")
    if dest.exists():
        raise VerifierError(f"{dest} exists")
    dest.parent.mkdir(parents=True, exist_ok=True)
    with open(lock if lock else os.devnull, "a", encoding="utf-8") as held:
        if lock:
            fcntl.flock(held, fcntl.LOCK_EX)  # the seed's writer holds it for each build: never copy half a build
        code, output = runner(["cp", "-a", "--reflink=always", str(seed), str(dest)])
    if code:
        shutil.rmtree(dest, ignore_errors=True)
        raise VerifierError(f"copy-on-write copy failed (is the seed on btrfs?): {output.strip()[-300:]}")


def freshen(root, now=None):
    """Give every file git lists in the worktree (tracked, or untracked and not ignored) the time `now`; the count.

    Run after the worktree's target is copied from the seed: then nothing the copy holds for a path package is
    newer than the worktree's own sources, so cargo builds them again instead of replaying another worktree's build.
    """
    done = subprocess.run(["git", "-C", str(root), "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
                          capture_output=True, check=False)
    if done.returncode:
        raise VerifierError(f"cannot list the files of {root}: {done.stderr.decode(errors='replace').strip()[-200:]}")
    # stdout only (a warning on stderr would run into a file name), as bytes (a name need not be UTF-8)
    stamp = time.time() if now is None else now
    count = 0
    for name in sorted(set(filter(None, done.stdout.split(b"\0")))):
        path = Path(root) / os.fsdecode(name)
        if path.is_symlink() or not path.is_file():
            continue  # a link's target is listed itself; a deleted file has nothing to touch
        os.utime(path, (stamp, stamp))
        count += 1
    return count


def target_for(work, root):
    """The kept target of one worktree: never shared with another worktree."""
    key = hashlib.sha256(str(Path(root).resolve()).encode()).hexdigest()[:16]
    return Path(work) / "targets" / key


def target_lock(work, root):
    """The lock file held while a kept target is made, used or removed."""
    path = Path(work) / "locks" / f"{target_for(work, root).name}.lock"
    path.parent.mkdir(parents=True, exist_ok=True)
    return path


def drop(work, root):
    """Remove one worktree's kept target; whether there was one."""
    target = target_for(work, root)
    with open(target_lock(work, root), "a", encoding="utf-8") as held:
        fcntl.flock(held, fcntl.LOCK_EX)
        if not target.exists():
            return False
        shutil.rmtree(target)
        return True


def sweep(work):
    """Remove every kept target; the count."""
    folder = Path(work) / "targets"
    if not folder.is_dir():
        return 0
    found = sorted(folder.iterdir())
    for target in found:
        shutil.rmtree(target)
    return len(found)


def toplevel(directory):
    """The root of the worktree that holds `directory`."""
    code, output = run(["git", "-C", str(directory), "rev-parse", "--show-toplevel"])
    if code:
        raise VerifierError(f"{directory} is in no git worktree")
    return Path(output.strip()).resolve()


def exit_on_terminate():
    """Turn SIGTERM into SystemExit, so the cleanup in `verify` runs when the build daemon stops a command."""
    def stop(signum, frame):
        raise SystemExit(128 + signum)
    return signal.signal(signal.SIGTERM, stop)


def docker_run_args(root, tag, name, target, cache, memory, command, env=None):
    """The `docker run` argv: capped, offline, repository at its own path, one fixed sccache directory."""
    root = str(Path(root).resolve())
    config = Path.home() / ".cargo" / "config.toml"  # names the registry source the host's cache directories belong to
    source = ["-v", f"{config}:/usr/local/cargo/config.toml:ro"] if config.is_file() else []
    passed = [arg for key, value in sorted((env or {}).items()) for arg in ("-e", f"{key}={value}")]
    return ["docker", "run", "--rm", "--name", name, "--memory", memory, "--memory-swap", memory, "--network", "none",
            "-v", f"{root}:{root}", "-v", f"{target}:/target", "-v", f"{cache}:/sccache",
            "-v", f"{Path.home() / '.cargo' / 'registry'}:/usr/local/cargo/registry:ro", *source,
            "-e", "CARGO_TARGET_DIR=/target", "-e", "RUSTC_WRAPPER=sccache", "-e", "CARGO_NET_OFFLINE=true", *passed,
            "-w", root, tag, "bash", "-c", INNER, "verifier", *command]


def parse_stats(output):
    """exit status, peak memory and sccache hit counts from the container's marker lines."""
    stats: dict[str, int | None] = {"exit": None, "peak_bytes": None, "sccache_hits": None, "sccache_misses": None}
    for exit_kind, exit_number, peak_kind, peak_number, label, count in STAT.findall(output):
        if exit_kind:
            stats["exit"] = int(exit_number)
        elif peak_kind:
            stats["peak_bytes"] = int(peak_number) if peak_number else None
        else:
            stats["sccache_hits" if label == "Cache hits" else "sccache_misses"] = int(count)
    return stats


def verify(root, seed, command, memory="12g", cache=None, runner=run, workdir=None, keep=False, seed_lock=None,
           env=None, timeout=None):
    """One verifier run under the kept target's lock (see `run_one`)."""
    work = (Path(workdir) if workdir else Path.home() / ".cache" / "nv-workers" / "verifier").resolve()
    work.mkdir(parents=True, exist_ok=True)
    with open(target_lock(work, root) if keep else os.devnull, "a", encoding="utf-8") as held:
        if keep:
            fcntl.flock(held, fcntl.LOCK_EX)  # one command at a time per kept target, and never during a drop
        return run_one(root, seed, command, memory, cache, runner, work, keep, seed_lock, env, timeout)


def run_one(root, seed, command, memory, cache, runner, work, keep, seed_lock, env, timeout):
    """One verifier run; returns the record. Whatever it made is removed, also when it fails.

    With `keep` the run uses the worktree's own target (`target_for`), copied from the seed when it does not exist
    yet, and leaves it for the next run of the same task; `drop` removes it. The record's `output` is the whole
    output of the command. A run past `timeout` seconds is stopped (exit 124) and its container removed.
    """
    root = Path(root)
    cache = Path(cache).resolve() if cache else work / "sccache"
    cache.mkdir(parents=True, exist_ok=True)
    tag, built = ensure_image(root, runner)
    name = f"nv-rs-verifier-{uuid.uuid4().hex[:8]}"
    target = target_for(work, root) if keep else work / f"target-{name}"
    before = used_bytes(work)
    record = {"image": tag, "image_built": built, "container": name, "target_incomplete": False}
    if keep and target.exists() and not (target / FRESH).exists():
        shutil.rmtree(target)  # copied but never freshened (a killed run): it may replay another worktree's build
        record["target_incomplete"] = True
    record["target_cloned"] = not target.exists()
    started = time.time()
    if record["target_cloned"]:
        clone_seed(seed, target, runner, seed_lock)  # a refused or failed copy removes only what it made itself
    record["clone_seconds"] = round(time.time() - started, 2)
    try:
        if record["target_cloned"]:
            started = time.time()
            record["freshened_files"] = freshen(root)
            record["freshen_seconds"] = round(time.time() - started, 2)
            (target / FRESH).write_text(f"{root}\n", encoding="utf-8")
        started = time.time()
        argv = docker_run_args(root, tag, name, target, cache, memory, command, env)
        code, output = runner(argv, timeout=timeout) if timeout else runner(argv)
        record["run_seconds"] = round(time.time() - started, 2)
        record.update(parse_stats(output))
        record["docker_exit"] = code
        record["output_tail"] = output.strip()[-600:]
        record["output"] = output
    finally:
        runner(["docker", "rm", "-f", name])
        if not keep:
            shutil.rmtree(target, ignore_errors=True)
    left = runner(["docker", "ps", "-a", "--filter", f"name={name}", "--format", "{{.Names}}"])[1].split()
    record["container_left"] = bool(left)
    record["disk_used_before"], record["disk_used_after"] = before, used_bytes(work)
    record["disk_left_by_run"] = record["disk_used_after"] - before
    record["workdir_bytes_after"] = tree_bytes(work)
    return record


MARKER = re.compile(r"^VERIFIER_(?:EXIT|PEAK|SCCACHE) .*$|^VERIFIER_(?:EXIT|PEAK)=.*$", re.MULTILINE)


def cargo(args, root, runner, out):
    """`cargo ARGS` for the worktree the command is called from, in the sandbox; cargo's exit status."""
    worktree = toplevel(Path.cwd())
    env = {key: os.environ[key] for key in PASS_ENV if os.environ.get(key)}
    previous = exit_on_terminate()
    try:
        record = verify(worktree, args.seed, ["cargo", *args.argv], args.memory, args.cache, runner, args.workdir,
                        keep=True, seed_lock=args.seed_lock, env=env, timeout=args.timeout)
    finally:
        signal.signal(signal.SIGTERM, previous)
    output = record.pop("output")
    print(MARKER.sub("", output).rstrip("\n"), file=out)
    record.pop("output_tail")
    record["root"], record["args"] = str(worktree), args.argv
    if args.log:
        with open(args.log, "a", encoding="utf-8") as log:
            log.write(json.dumps(record, sort_keys=True) + "\n")
    if record["container_left"]:
        print(f"verifier: the container {record['container']} was left behind", file=sys.stderr)
        return 1
    if record["exit"] is None:
        print(f"verifier: no exit status from the container (docker exit {record['docker_exit']})", file=sys.stderr)
        return record["docker_exit"] or 2
    return record["exit"]


def main(argv=None, root=REPO, runner=run, out=sys.stdout):
    parser = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("image")
    one = sub.add_parser("run")
    one.add_argument("--seed", required=True)
    one.add_argument("--memory", default="12g")
    one.add_argument("--cache")
    one.add_argument("--workdir")
    one.add_argument("--out")
    one.add_argument("argv", nargs=argparse.REMAINDER)
    build = sub.add_parser("cargo")
    build.add_argument("--seed", required=True)
    build.add_argument("--seed-lock")
    build.add_argument("--memory", default="12g")
    build.add_argument("--cache")
    build.add_argument("--workdir")
    build.add_argument("--log")
    build.add_argument("--timeout", type=float, help="stop the command and remove its container after SECONDS")
    build.add_argument("argv", nargs=argparse.REMAINDER)
    gone = sub.add_parser("drop")
    gone.add_argument("--root", required=True)
    gone.add_argument("--workdir")
    clean = sub.add_parser("sweep")
    clean.add_argument("--workdir")
    args = parser.parse_args(argv)
    work = Path(args.workdir) if getattr(args, "workdir", None) else Path.home() / ".cache" / "nv-workers" / "verifier"
    try:
        if args.command == "image":
            tag, built = ensure_image(root, runner)
            print(json.dumps({"image": tag, "built": built}), file=out)
            return 0
        if args.command == "drop":
            print(json.dumps({"dropped": drop(work, args.root)}), file=out)
            return 0
        if args.command == "sweep":
            print(json.dumps({"swept": sweep(work)}), file=out)
            return 0
        if args.argv[:1] == ["--"]:
            args.argv = args.argv[1:]
        if args.command == "cargo":
            return cargo(args, root, runner, out)
        command = args.argv
        if not command:
            raise VerifierError("a command is required after --")
        record = verify(root, args.seed, command, args.memory, args.cache, runner, args.workdir)
    except (VerifierError, OSError) as exc:
        print(f"verifier: {exc}", file=sys.stderr)
        return 2
    record.pop("output")
    text = json.dumps(record, indent=2, sort_keys=True)
    if args.out:
        Path(args.out).write_text(text + "\n", encoding="utf-8")
    print(text, file=out)
    return 0 if record.get("exit") == 0 and not record["container_left"] else 1


if __name__ == "__main__":  # pragma: no cover - exercised by the subprocess test
    sys.exit(main())
