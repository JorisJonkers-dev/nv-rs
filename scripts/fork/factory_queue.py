#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""The factory's queue of attempts: implementers submit, one verifier takes the next and sends failures back.

    python3 -I scripts/fork/factory_queue.py submit FAMILY WORKTREE [--queue DIR] [--address ADDR ...]
    python3 -I scripts/fork/factory_queue.py verify [--queue DIR] [--hidden DIR] [--base REF] [--full] [--lab-timeout S]
                                                    [--no-gates]
    python3 -I scripts/fork/factory_queue.py list [--queue DIR]
    python3 -I scripts/fork/factory_queue.py prompt FAMILY [--feedback FILE]

An implementer writes code in its own worktree and checks it with `port_check.py --static` only: it never runs
cargo, because compiling belongs to the verifier. It submits the worktree. `verify` takes the oldest queued attempt,
runs the fast gate (`port_check.py`, from the attempt's own checkout, whose checker files the gate itself keeps
unchanged), then, when the gate passes, the hidden differential cases and the planted-bug control, then the coverage
gate (`port_check.py --coverage`: every changed executable line run by a case) and, only once the changed lines are
covered, the fuzz gate (`fuzz_gate.py check`: the family's saved regression cases; a family with none passes and the
record says so). Each stage runs only when every stage before it passed, and `gate` in the record names the stage
that failed (`fast`, `hidden`, `control`, `coverage`, `fuzz`); `verify --no-gates` stops after the control. A failure goes
back to the same attempt as one line per rule, and the implementer resubmits; after MAX_RETRIES failed retries the
attempt is rejected. A gate that gives no readable verdict is the verifier's fault, not the implementer's: the
attempt is queued again without using a retry, up to MAX_INFRA times.

An attempt that names its function (`--address`) is verified on that function's cases and the family lab's smoke
subset only: the gate's differential check, the hidden cases and the planted-bug control (which then changes only that
function) all run the selection. `verify --full` runs the whole suite instead, once per candidate before it joins a
batch. `--lab-timeout` bounds every lab run; a run past it is the rule `lab-timeout`.

The queue is a directory of one JSON file per attempt, written atomically, so it survives a reboot. A claim is a
file made with O_EXCL; a claim older than the lease (a killed verifier) is taken over.

The planted-bug control copies the attempt's typed sources, mutates one operator in the copy and runs the family's
differential cases on it: they must fail. If they still pass, the cases do not see that operator and the attempt is
not accepted. `prompt` prints what an implementer is given: the rules, a frozen source-only excerpt of the Diff
harness API (with its hash), the smallest typed suite as a worked example and the accepted `typed_call!` forms.
"""
import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import time
import uuid
from collections.abc import Callable
from pathlib import Path
from typing import Any, cast

FORK = Path(__file__).resolve().parent
REPO = FORK.parent.parent
MAX_RETRIES = 3
MAX_INFRA = 3
LEASE_SECONDS = 3600
FEEDBACK_LINES = 20
FEEDBACK_WIDTH = 1100  # a finding's message is at most 1000 characters (port_check.CASE_MESSAGE); the rule,
# the place and the fix take the rest of the line
STATES = ("queued", "verifying", "retry", "accepted", "rejected")
FAMILY_NAME = re.compile(r"^[A-Za-z0-9_]+$")
ADDRESS = re.compile(r"^(?:0x)?([0-9a-fA-F_]{6,11})$")
TYPED_MARKER = re.compile(r"// Typed from ([0-9a-fA-F]{8})\b")
FN_LINE = re.compile(r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:unsafe\s+)?fn\s+\w+")
LAB_NO_CASES = 4  # family_lab.py: the function has no case in the suite
LAB_TIMED_OUT = 124  # family_lab.py: the run passed its time limit
LAB_BUILD_TIMED_OUT = 125  # family_lab.py: the lab crate's build passed its own limit; no case ran
BUILD_TIMEOUT = "lab-build-timeout"  # the rule of a build past its limit: the verifier's fault, so the attempt is infra
DIFF_API = Path("crates") / "engine-core" / "src" / "typed" / "diff.rs"
MACRO_DOC = Path("crates") / "engine-core" / "src" / "typed" / "mod.rs"
API_LINE = re.compile(r"^\s*pub (?:fn|struct|enum)\b.*")
STRING = re.compile(r'"(?:[^"\\]|\\.)*"')
MUTATIONS = (("wrapping_add(", "wrapping_sub("), ("wrapping_mul(", "wrapping_add("), (" == ", " != "),
             (" < ", " >= "), (" > ", " <= "), (" + ", " - "), (" & ", " | "), (" << ", " >> "))

Runner = Callable[..., tuple[int, str]]
Verdict = dict[str, Any]


def run(argv: list[str], cwd: str | Path = ".") -> tuple[int, str]:
    """(exit status, combined output); a missing program is status 127."""
    try:
        done = subprocess.run([str(a) for a in argv], cwd=str(cwd), text=True, errors="replace",
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False)
    except OSError as exc:
        return 127, f"{argv[0]}: {exc}"
    return done.returncode, done.stdout


class Queue:
    """A directory of attempts, one JSON file each."""

    def __init__(self, directory: str | Path) -> None:
        self.directory = Path(directory)
        self.directory.mkdir(parents=True, exist_ok=True)

    def path(self, attempt_id: str) -> Path:
        return self.directory / f"{attempt_id}.json"

    def save(self, attempt: dict[str, Any]) -> None:
        temp = self.directory / f".{attempt['id']}.{uuid.uuid4().hex}.tmp"
        temp.write_text(json.dumps(attempt, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        os.replace(temp, self.path(attempt["id"]))

    def load(self, attempt_id: str) -> dict[str, Any]:
        data: dict[str, Any] = json.loads(self.path(attempt_id).read_text(encoding="utf-8"))
        return data

    def all(self) -> list[dict[str, Any]]:
        found: list[dict[str, Any]] = []
        for path in sorted(self.directory.glob("*.json")):
            try:
                found.append(json.loads(path.read_text(encoding="utf-8")))
            except (OSError, ValueError):
                continue  # an unreadable file is not an attempt
        return sorted(found, key=lambda a: (a["submitted"], a["id"]))

    def submit(self, family: str, worktree: str | Path, now: float | None = None,
               addresses: list[str] | None = None) -> dict[str, Any]:
        """A new attempt, or the same one again after feedback (a family with an attempt waiting for a retry).

        `addresses` are the functions the attempt ports: the gate lets only their code change (`scope-deletion`)
        and runs only their cases; a resubmission without them keeps the ones it had.
        """
        if not FAMILY_NAME.match(family):
            raise ValueError(f"not a family name: {family!r}")
        named = [normal_address(a) for a in addresses or ()]
        stamp = time.time() if now is None else now
        for attempt in self.all():
            if attempt["family"] == family and attempt["state"] == "retry":
                attempt.update(state="queued", worktree=str(worktree), submitted=stamp)
                if addresses is not None:
                    attempt["addresses"] = named
                self.save(attempt)
                return attempt
            if attempt["family"] == family and attempt["state"] in ("queued", "verifying"):
                raise ValueError(f"{family} is already in the queue")
        fresh: dict[str, Any] = {"id": f"{family}-{uuid.uuid4().hex[:8]}", "family": family, "worktree": str(worktree),
                   "state": "queued", "retries": 0, "infra": 0, "feedback": [], "submitted": stamp, "history": []}
        if addresses is not None:
            fresh["addresses"] = named
        self.save(fresh)
        return fresh

    def claim_next(self, now: float | None = None, lease: float = LEASE_SECONDS) -> dict[str, Any] | None:
        """The oldest queued attempt, now `verifying`; a verifying one whose claim outlived the lease is taken over."""
        stamp = time.time() if now is None else now
        for attempt in self.all():
            stale = attempt["state"] == "verifying" and stamp - attempt.get("claimed", 0) > lease
            if attempt["state"] != "queued" and not stale:
                continue
            claim = self.directory / f"{attempt['id']}.claim"
            if stale:
                claim.unlink(missing_ok=True)
            try:
                os.close(os.open(claim, os.O_CREAT | os.O_EXCL | os.O_WRONLY))
            except FileExistsError:
                continue  # another verifier has it
            attempt.update(state="verifying", claimed=stamp)
            self.save(attempt)
            return attempt
        return None

    def release(self, attempt_id: str) -> None:
        (self.directory / f"{attempt_id}.claim").unlink(missing_ok=True)


def normal_address(value: str) -> str:
    """An exe address as eight lower-case hex digits; ValueError for anything else."""
    found = ADDRESS.match(value.strip())
    digits = found.group(1).replace("_", "").lower() if found else ""
    if not found or len(digits) > 8:
        raise ValueError(f"not an exe address: {value!r}")
    return digits.zfill(8)


def lab_arguments(addresses: list[str], timeout: int | None) -> list[str]:
    """`family_lab.py run` options: only these functions' cases, and the time limit."""
    args = [item for address in addresses for item in ("--address", address)]
    return args + (["--timeout", str(timeout)] if timeout else [])


def function_regions(worktree: Path, addresses: list[str]) -> dict[str, list[tuple[int, int]]]:
    """{typed source (relative path): [(first line, end line)]}: each function's marker through its closing brace."""
    wanted = set(addresses)
    regions: dict[str, list[tuple[int, int]]] = {}
    for source in sorted((Path(worktree) / "crates" / "engine-typed" / "src").rglob("*.rs")):
        lines = source.read_text(encoding="utf-8", errors="replace").splitlines()
        for start, line in enumerate(lines):
            marker = TYPED_MARKER.search(line)
            if not marker or marker.group(1).lower() not in wanted:
                continue
            # The function is the first item after the marker's doc comments and attributes; none there: the marker alone.
            head = next((i for i in range(start + 1, len(lines)) if lines[i].strip()
                         and not lines[i].lstrip().startswith(("//", "#["))), None)
            found = FN_LINE.match(lines[head]) if head is not None else None
            end = start + 1
            if head is not None and found:
                code = lines[head].split("//", 1)[0]
                if "{" in code and code.count("{") == code.count("}"):
                    end = head + 1  # the body closes on the signature's own line
                else:
                    closing = found.group(1) + "}"  # a comment after the brace still closes the function
                    end = next((i + 1 for i in range(head + 1, len(lines))
                                if lines[i].split("//", 1)[0].rstrip() == closing), len(lines))
            regions.setdefault(source.relative_to(worktree).as_posix(), []).append((start, end))
    return regions


def feedback_lines(verdict: Verdict) -> list[str]:
    """One line per failure, `rule file:line message -> fix`, short enough to paste into a prompt."""
    lines: list[str] = []
    for failure in verdict.get("failures", []):
        text = (f"{failure.get('rule', '?')} {failure.get('file', '?')}:{failure.get('line', 1)}: "
                f"{failure.get('message', '')} -> fix: {failure.get('fix', '')}")
        lines.append(" ".join(text.split())[:FEEDBACK_WIDTH])
    return lines[:FEEDBACK_LINES]


def read_verdict(output: str) -> Verdict | None:
    """The gate's JSON verdict from its output; None when there is none or it is not a verdict."""
    start = output.find("{")
    try:
        data: Any = json.JSONDecoder().raw_decode(output[start:])[0] if start >= 0 else None
    except ValueError:
        return None
    if not isinstance(data, dict):
        return None
    verdict = cast(Verdict, data)
    if not isinstance(verdict.get("pass"), bool) or not isinstance(verdict.get("failures"), list):
        return None
    return verdict


def mutate_sources(worktree: Path, scratch: Path, only: list[str] | None = None,
                   regions: dict[str, list[tuple[int, int]]] | None = None) -> str | None:
    """Copy one of the attempt's typed sources to `scratch`, mutate one operator in the copy; the mutation, or None.

    `only` limits the candidates to those paths (relative to the worktree): the files the attempt changed. `regions`
    limits them further to those line ranges: the functions the attempt ports, whose cases are the ones that run.
    """
    for source in sorted((worktree / "crates" / "engine-typed" / "src").rglob("*.rs")):
        relative = source.relative_to(worktree).as_posix()
        if only is not None and relative not in only:
            continue
        if regions is not None and relative not in regions:
            continue
        text = source.read_text(encoding="utf-8", errors="replace")
        offset = 0
        for number, line in enumerate(text.split("#[cfg(test)]", 1)[0].splitlines(keepends=True)):
            if regions is not None and not any(start <= number < end for start, end in regions[relative]):
                offset += len(line)
                continue
            masked = STRING.sub(lambda found: "_" * len(found.group(0)), line)  # same length: positions stay valid
            code = masked.split("//", 1)[0]  # an operator in a comment or a string is no operator
            for old, new in MUTATIONS:
                at = code.find(old)
                if at >= 0:
                    target = scratch / source.relative_to(worktree)
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_text(text[:offset + at] + new + text[offset + at + len(old):], encoding="utf-8")
                    return f"{source.relative_to(worktree).as_posix()}: `{old.strip()}` -> `{new.strip()}`"
            offset += len(line)
    return None


def planted_bug_control(worktree: Path, family: str, runner: Runner, base: str = "origin/fork",
                        addresses: list[str] | None = None, lab_args: list[str] | None = None) -> tuple[str, str]:
    """('failed'|'survived'|'skipped'|'timeout', detail): the family's cases must fail with one operator of the attempt
    changed. With `addresses` the operator is in one of those functions, and `lab_args` select their cases."""
    scratch = Path(worktree) / "target" / "planted-bug"
    shutil.rmtree(scratch, ignore_errors=True)
    code, listing = runner(["git", "diff", "--name-only", f"{base}...HEAD"], cwd=worktree)
    regions = function_regions(Path(worktree), addresses) if addresses else None
    mutation = mutate_sources(Path(worktree), scratch, None if code else listing.split("\n"), regions)
    if mutation is None:
        return "skipped", "no operator to change in the typed sources"
    originals: dict[Path, str] = {}
    try:
        for copy in scratch.rglob("*.rs"):
            real = Path(worktree) / copy.relative_to(scratch)
            originals[real] = real.read_text(encoding="utf-8")
            real.write_text(copy.read_text(encoding="utf-8"), encoding="utf-8")
        code, output = runner([sys.executable, "scripts/fork/family_lab.py", "run", family, *(lab_args or [])],
                              cwd=worktree)
    finally:
        for real, text in originals.items():
            real.write_text(text, encoding="utf-8")
        shutil.rmtree(scratch, ignore_errors=True)
    if code == LAB_TIMED_OUT:
        return "timeout", f"{mutation}: the lab run passed its time limit"
    if code == LAB_BUILD_TIMED_OUT:
        return "build-timeout", f"{mutation}: the lab build passed its own limit"
    if code == LAB_NO_CASES:
        return "skipped", f"{mutation}: no case names the function"
    if code and re.search(r"could not compile|error\[E[0-9]+\]", output):
        return "skipped", f"{mutation} did not build, so it says nothing about the cases"
    return ("failed" if code else "survived"), mutation


def run_hidden(worktree: Path, family: str, hidden: Path | None, runner: Runner,
               lab_args: list[str] | None = None) -> tuple[bool, str]:
    """Run the hidden differential cases of the family, kept outside what an implementer can see."""
    source = hidden / f"typed_{family}.rs" if hidden else None
    if source is None or not source.is_file():
        return True, "no hidden cases for this family"
    name = f"{family}_hidden"
    target = Path(worktree) / "crates" / "engine" / "tests" / f"typed_{name}.rs"
    shutil.copyfile(source, target)
    try:
        code, output = runner([sys.executable, "scripts/fork/family_lab.py", "run", name, *(lab_args or [])],
                              cwd=worktree)
    finally:
        target.unlink(missing_ok=True)
    if code == LAB_TIMED_OUT:
        return False, f"lab-timeout hidden-cases {family}: the hidden cases passed the lab's time limit"
    if code == LAB_BUILD_TIMED_OUT:
        return False, f"{BUILD_TIMEOUT} hidden-cases {family}: the lab build passed its own limit"
    if code == LAB_NO_CASES:
        return True, "no hidden case names this function"
    return code == 0, (output.strip().splitlines() or [""])[-1][:FEEDBACK_WIDTH]


def build_timed_out(queue: Queue, attempt: dict[str, Any], detail: str) -> dict[str, Any]:
    """A lab build passed its own limit: the verifier's fault, not the attempt's. Counted like a gate with no verdict
    (queued again, rejected after MAX_INFRA), never as feedback for the implementer."""
    attempt["infra"] += 1
    attempt["state"] = "rejected" if attempt["infra"] >= MAX_INFRA else "queued"
    attempt["history"].append({"event": "build-timeout", "detail": detail[:200]})
    queue.save(attempt)
    return attempt


def no_verdict(queue: Queue, attempt: dict[str, Any], code: int, output: str, gate: str) -> dict[str, Any]:
    """A gate that printed no readable verdict: the verifier's fault, queued again without using a retry, rejected
    after MAX_INFRA."""
    attempt["infra"] += 1
    attempt["state"] = "rejected" if attempt["infra"] >= MAX_INFRA else "queued"
    attempt["history"].append({"event": "no-verdict", "gate": gate, "exit": code, "tail": output.strip()[-200:]})
    queue.save(attempt)
    return attempt


def coverage_gate(worktree: Path, family: str, base: str, runner: Runner,
                  gate_args: list[str]) -> tuple[Verdict | None, str, float]:
    """The changed-line coverage gate (`port_check.py --coverage`): (its verdict or None, its output, seconds)."""
    started = time.time()  # the verdict says pass or fail; no verdict is the verifier's fault
    _, output = runner([sys.executable, "scripts/fork/port_check.py", family, "--coverage", "--base", base,
                        *gate_args], cwd=worktree)
    return read_verdict(output), output, round(time.time() - started, 1)


def fuzz_gate(worktree: Path, family: str, runner: Runner,
              lab_timeout: int | None) -> tuple[Verdict | None, str, float]:
    """The fuzz gate (`fuzz_gate.py check`): (its verdict or None, its output, seconds)."""
    started = time.time()
    limit = ["--timeout", str(lab_timeout)] if lab_timeout else []
    _, output = runner([sys.executable, "scripts/fork/fuzz_gate.py", "check", family, *limit], cwd=worktree)
    return read_verdict(output), output, round(time.time() - started, 1)


def later_gates(queue: Queue, attempt: dict[str, Any], runner: Runner, base: str, gate_args: list[str],
                lab_timeout: int | None) -> tuple[list[str], dict[str, Any] | None]:
    """The coverage gate, and only when it passes the fuzz gate: (feedback lines, or the attempt when a gate gave
    no verdict or a lab build passed its limit, which is the verifier's fault). Each gate's outcome goes in
    `attempt["gates"]`, and `attempt["gate"]` names the one that failed."""
    worktree, family = Path(attempt["worktree"]), attempt["family"]
    gates: dict[str, Any] = attempt.setdefault("gates", {})
    found, output, seconds = coverage_gate(worktree, family, base, runner, gate_args)
    if found is None:
        return [], no_verdict(queue, attempt, 0, output, "coverage")
    attempt["history"].append({"event": "coverage", "pass": found["pass"], "seconds": seconds})
    lines = feedback_lines(found) or ([] if found["pass"] else
                                      [("coverage: the coverage gate failed and named no line -> fix: run "
                                       f"port_check.py {family} --coverage and read its output")])
    gates["coverage"] = "pass" if not lines else "fail"
    if lines:
        attempt["gate"] = "coverage"
        return lines, None
    found, output, seconds = fuzz_gate(worktree, family, runner, lab_timeout)
    if found is None:
        return [], no_verdict(queue, attempt, 0, output, "fuzz")
    if found.get("lab_exit") == LAB_BUILD_TIMED_OUT:
        return [], build_timed_out(queue, attempt, f"{BUILD_TIMEOUT} fuzz {family}: the lab build passed its own limit")
    skipped = found.get("skipped")
    attempt["history"].append({"event": "fuzz", "pass": found["pass"], "seconds": seconds,
                               "cases": found.get("regression_cases"), **({"skipped": skipped} if skipped else {})})
    lines = feedback_lines(found)
    if found.get("lab_exit") == LAB_TIMED_OUT:
        lines = [(f"lab-timeout fuzz {family}: the saved regression cases passed the lab's time limit -> fix: make "
                 "the code finish on every input the original finishes on")]
    lines = lines or ([] if found["pass"] else
                      [f"fuzz: the fuzz gate failed and named no case -> fix: run fuzz_gate.py check {family}"])
    gates["fuzz"] = "fail" if lines else f"pass ({skipped})" if skipped else "pass"
    if lines:
        attempt["gate"] = "fuzz"
    return lines, None


def verify_next(queue: Queue, runner: Runner = run, hidden: Path | None = None, base: str = "origin/fork",
                control: bool = True, now: float | None = None, full: bool = False,
                lab_timeout: int | None = None, gates: bool = True) -> dict[str, Any] | None:
    """Verify the next attempt; returns its updated record, or None when the queue has nothing to verify.

    The attempt's own functions' cases only, unless `full` (the whole suite, once per candidate). In order, each only
    when everything before it passed: the fast gate, the hidden cases, the planted-bug control and, with `gates`,
    the coverage gate and the fuzz gate. `gate` in the record names the stage that failed.
    """
    attempt = queue.claim_next(now)
    if attempt is None:
        return None
    worktree = Path(attempt["worktree"])
    addresses: list[str] = list(attempt.get("addresses") or [])
    lab_args = lab_arguments([] if full else addresses, lab_timeout)  # the whole suite once per candidate
    gate_args = [item for address in addresses for item in ("--address", address)]  # the scope rule needs them always
    gate_args += ["--all-cases"] if full and addresses else []
    gate_args += ["--lab-timeout", str(lab_timeout)] if lab_timeout else []
    try:
        code, output = runner([sys.executable, "scripts/fork/port_check.py", attempt["family"], "--base", base,
                               *gate_args], cwd=worktree)
        verdict = read_verdict(output)
        failures: list[str] = []
        attempt.pop("gate", None)
        attempt["gates"] = {}
        if verdict is None:
            return no_verdict(queue, attempt, code, output, "fast")
        failures = feedback_lines(verdict)
        slow = [line for line in failures if line.startswith(BUILD_TIMEOUT)]
        if slow:
            return build_timed_out(queue, attempt, slow[0])
        if not verdict["pass"] and not failures:
            failures = ["gate: the gate failed and named no rule -> fix: run port_check.py and read its output"]
        if failures:
            attempt["gate"] = "fast"
        if verdict["pass"]:
            ok, detail = run_hidden(worktree, attempt["family"], hidden, runner, lab_args)
            if detail.startswith(BUILD_TIMEOUT):
                return build_timed_out(queue, attempt, detail)
            if not ok:
                attempt["gate"] = "hidden"
                failures = [detail if detail.startswith("lab-timeout") else
                            f"hidden-cases {attempt['family']}: a hidden differential case fails: {detail}"]
        if verdict["pass"] and not failures and control:
            outcome, detail = planted_bug_control(worktree, attempt["family"], runner, base, addresses or None, lab_args)
            if outcome == "build-timeout":
                return build_timed_out(queue, attempt, f"{BUILD_TIMEOUT} planted-bug {detail}")
            if outcome == "timeout":
                failures = [f"lab-timeout planted-bug {detail} -> fix: make the cases finish when the code is wrong"]
            if outcome == "survived":
                failures = [(f"planted-bug {detail}: the family's cases still pass with this operator changed "
                             "-> fix: add cases that tell the two apart")]
            if failures:
                attempt["gate"] = "control"
            attempt["history"].append({"event": "control", "outcome": outcome, "detail": detail})
        if verdict["pass"] and not failures and gates:
            coverage_args = [item for address in addresses for item in ("--address", address)]
            coverage_args += ["--all-cases"] if full and addresses else []
            coverage_args += ["--lab-timeout", str(lab_timeout)] if lab_timeout else []
            failures, stopped = later_gates(queue, attempt, runner, base, coverage_args, lab_timeout)
            if stopped is not None:
                return stopped
        if not failures:
            attempt["state"] = "accepted"
        else:
            attempt["feedback"] = failures
            attempt["retries"] += 1
            attempt["state"] = "rejected" if attempt["retries"] > MAX_RETRIES else "retry"
        attempt["history"].append({"event": "verdict", "pass": not failures, "failures": len(failures),
                                   "gate": attempt.get("gate")})
        queue.save(attempt)
        return attempt
    finally:
        queue.release(attempt["id"])


def api_excerpt(root: Path) -> str:
    """The Diff harness's public items, source only, with the hash of the file they came from."""
    text = (Path(root) / DIFF_API).read_text(encoding="utf-8")
    lines = [m.group(0).strip() for line in text.splitlines() if (m := API_LINE.match(line))]
    return f"// diff.rs sha256 {hashlib.sha256(text.encode()).hexdigest()[:16]}\n" + "\n".join(lines)


def worked_example(root: Path, limit: int = 140) -> str:
    """The smallest typed suite, as the pattern to copy."""
    suites = sorted((Path(root) / "crates" / "engine" / "tests").glob("typed_*.rs"), key=lambda p: (p.stat().st_size, p.name))
    if not suites:
        return ""
    return f"// {suites[0].name}\n" + "\n".join(suites[0].read_text(encoding="utf-8").splitlines()[:limit])


def typed_call_forms(root: Path) -> str:
    """The doc comment of the `typed_call!` macro: the accepted forms."""
    lines = (Path(root) / MACRO_DOC).read_text(encoding="utf-8").splitlines()
    at = next((i for i, text in enumerate(lines) if text.startswith("macro_rules! typed_call")), len(lines))
    doc: list[str] = []
    for text in reversed(lines[:at]):
        if not text.startswith("///") and not text.startswith("#["):
            break
        if text.startswith("///"):
            doc.append(text[3:].strip())
    return "\n".join(reversed(doc))


# The verifier builds with `clippy -D warnings`. These are the mistakes that failed most attempts of the second full
# benchmark (28 of 53 wrong attempts were build or lint errors): mismatched types, names that do not exist, items a
# change left unused, and casts or conversions to the type a value already has.
COMPILE_RULES = (
    "The verifier builds the crate and its suite with `clippy -D warnings`, so the change must compile without one "
    "warning: keep the ported function's signature exactly as it is (the suite and the rest of the crate call it); "
    "give each new test the argument and return types the function has; call only functions, constants and imports "
    "that exist (look each one up before you use it, and add a callee you need with its own `// Typed from` marker); "
    "remove every import you added or your change leaves unused, and every function or constant you added that "
    "nothing calls; leave existing functions and constants in place even when your port stops calling them "
    "(deleting one fails `scope-deletion`), and if a private one is then unused, put `#[allow(dead_code)]` on the "
    "line above it; never cast or convert a value to the type it already has (`x as u32` "
    "of a `u32`, `.into()` to the same type); keep private items private and define each name once.")


# After the build, the lint and the cases pass, the verifier runs two more gates, in this order: coverage (every new
# or changed executable line run by a case of the family's suite) and fuzz (the suite's saved regression cases).
COVERAGE_RULES = (
    "Once the build, the lint and the cases pass, the verifier measures coverage: every executable line you add or "
    "change must be run by a test in the family's suite, or the attempt fails with the uncovered lines. Add Diff "
    "cases whose inputs reach each branch, each error path and each early return; write no branch the original "
    "cannot take; never hide a line from the measurement (`#[cfg(not(test))]`, `#[coverage(off)]`, an exclusion).")
FUZZ_RULES = (
    "Once every changed line is covered, the verifier runs the suite's saved fuzz regression cases (`regression_*`, "
    "which call `replay_bytes` where the suite has it): the port must not panic on any input, including ones decoded "
    "from arbitrary bytes. Handle every length and value the original handles, never `unwrap` or `expect` a value "
    "that comes from the input, and never index out of range (use `.get()` or check the length first).")


def implementer_prompt(root: Path, family: str, feedback: list[str] | None = None) -> str:
    """What an implementer is given for one family: the rules, the frozen harness excerpt, an example, the forms."""
    parts = [
        f"Port the `{family}` family. Edit only crates/engine-typed/src and its typed_* suite.",
        (f"Add the tests to the family's own suite, crates/engine/tests/typed_{family}.rs: a new file under "
         "crates/engine/tests (a draft or a second suite) fails the `components` rule, and editing "
         ".fork/components.toml to register one is outside the change."),
        "Check your work with `python3 -I scripts/fork/port_check.py " + family + " --static` until it passes.",
        "Never run cargo: compiling belongs to the verifier, which sends back one line per failed rule.",
        ("Change only the function you are porting (its `// Typed from` marker and body) and add its tests: deleting or "
         "rewriting other existing code fails the gate's `scope-deletion` rule, and a stray file (a `.new` or `.bak` "
         "copy too) fails `untracked-junk`."),
        COMPILE_RULES,
        COVERAGE_RULES,
        FUZZ_RULES,
        "## The differential harness (public items of diff.rs, frozen)", api_excerpt(root),
        "## A worked example", worked_example(root),
        "## typed_call! forms", typed_call_forms(root),
    ]
    if feedback:
        parts += ["## The verifier's lines about your last attempt", *feedback]
    return "\n\n".join(parts) + "\n"


def main(argv: list[str] | None = None, root: Path = REPO, runner: Runner = run, out: Any = sys.stdout) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    default_queue = str(Path.home() / ".cache" / "nv-workers" / "factory-queue")
    parser.add_argument("--queue", default=default_queue)
    sub = parser.add_subparsers(dest="command", required=True)
    shared = argparse.ArgumentParser(add_help=False)  # --queue after the subcommand too
    shared.add_argument("--queue", default=argparse.SUPPRESS)
    one = sub.add_parser("submit", parents=[shared])
    one.add_argument("family")
    one.add_argument("worktree")
    one.add_argument("--address", action="append",
                     help="an address the attempt ports (repeatable): its code may change, its cases are verified")
    check = sub.add_parser("verify", parents=[shared])
    check.add_argument("--full", action="store_true", help="the whole suite, once per candidate before a batch")
    check.add_argument("--lab-timeout", type=int, help="seconds one family lab run may take")
    check.add_argument("--hidden")
    check.add_argument("--base", default="origin/fork")
    check.add_argument("--no-control", action="store_true")
    check.add_argument("--no-gates", action="store_true",
                       help="skip the coverage and fuzz gates (the whole-suite run of an accepted attempt)")
    sub.add_parser("list", parents=[shared])
    ask = sub.add_parser("prompt", parents=[shared])
    ask.add_argument("family")
    ask.add_argument("--feedback")
    args = parser.parse_args(argv)
    try:
        queue = Queue(args.queue)
        if args.command == "submit":
            print(json.dumps(queue.submit(args.family, args.worktree, addresses=args.address), sort_keys=True), file=out)
        elif args.command == "verify":
            done = verify_next(queue, runner, Path(args.hidden) if args.hidden else None, args.base, not args.no_control,
                               full=args.full, lab_timeout=args.lab_timeout, gates=not args.no_gates)
            print(json.dumps(done, sort_keys=True), file=out)
        elif args.command == "list":
            print(json.dumps([{k: a[k] for k in ("id", "family", "state", "retries")} for a in queue.all()]), file=out)
        else:
            lines = Path(args.feedback).read_text(encoding="utf-8").splitlines() if args.feedback else None
            print(implementer_prompt(root, args.family, lines), file=out, end="")
    except (ValueError, OSError) as exc:
        print(f"factory_queue: {exc}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":  # pragma: no cover - exercised by the subprocess test
    sys.exit(main())
