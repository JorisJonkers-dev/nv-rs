<!-- SPDX-License-Identifier: GPL-3.0-only -->
# The porting loop

`scripts/fork/porting_loop.py` runs one batch of typed-function work from the
ledger's queue, then reports the rate at which verified functions are delivered.
It is fork tooling; it does not change the engine. The rules it enforces are in
[`PORTING-RULEBOOK.md`](PORTING-RULEBOOK.md).

```sh
python3 -I scripts/fork/porting_loop.py batch --count 20 --name 2026-11-26
python3 -I scripts/fork/porting_loop.py shakedown --count 100
python3 -I scripts/fork/porting_loop.py weekly --days 7 --out target/porting-loop/weekly.md
python3 -I scripts/fork/porting_loop.py weekly --days 7 --since 2026-11-20
```

## What one batch does

1. It checks the checker hash (`private_integrity.py`) before doing any work.
2. It reads work only from `ledger queue`, through the build daemon's client
   command. Rows already marked `done`, and retired functions, are not work.
   A batch takes whole families: the queue keeps siblings together, so a
   family is never split across two batches.
3. It takes an exclusive claim per family and creates one git worktree for it.
   Claims live in the clone's common git directory, so worktrees of the same
   clone cannot take the same family; separate clones need `NV_PORT_CLAIM_DIR`.
   When `NV_PORT_CLAIM_REPO` and a claim command are configured, it also takes
   the remote claim `porting-<family>` for `NV_PORT_CLAIM_ISSUE` through
   `claim acquire`, so workers on different machines or clones cannot take the
   same family. The lease is renewed before every worker attempt and released
   when the batch ends; a failed acquire skips the family like a held local
   claim. `claim list <repo>` shows the remote claims. The local claim files are
   the fallback and still apply when no claim command is configured.
   The worker's checker files are verified in its worktree right after the
   worker, before the Diff run and the review. A claim records its owner, time and
   process; one older than `NV_PORT_CLAIM_AGE` seconds (3600 by default) is
   reclaimed. A family held by another worker is skipped, and both skipped and
   reclaimed families are listed in the report and the pull request body.
   A failed batch keeps the branches it already accepted.
4. Every worktree starts at the protected `fork` branch, never at the caller's
   checked-out commit. Branch names carry a fresh per-run token, so a rerun
   with the same `--name` does not collide with an earlier batch.
5. It runs the configured worker command in that worktree, then runs the
   family's `Diff` cases with `family_lab.py`, which sends cargo to the build
   daemon. A non-zero worker exit, a non-zero lab exit or a failing `Diff` case
   retries the family up to `NV_PORT_ATTEMPTS` times in total (3 by default).
   Every retry resets that worktree to the base ref (`git reset --hard` and
   `git clean -fd`) and runs the worker with `NV_PORT_ATTEMPT` and
   `NV_PORT_FAILURE_FILE`; the file carries the failing case names and the first
   40 lines of error output from the previous attempt. A family that fails every
   attempt is rejected with the failure class of the last attempt. It saves all
   command outputs beside the batch record. The JSON record and the pull request
   body have an `## Attempts` section with the count and failure class of each
   attempt per family.
6. It runs the configured review command on the attempt that passed the worker,
   the checker and the Diff lab. A changed checker fails the batch; a failed
   review keeps that family out of it.
7. It commits a batch report on a batch branch, merges the accepted family
   branches into it, writes a pull request body with pass counts and failure
   classes, pushes the batch branch and calls the configured pull request
   command if one is set.

The pull request body, the JSON record and the saved command outputs live
under `target/porting-loop/`, which is ignored by git. The batch branch carries
the report and the delivery log, which are repository artefacts.

## Configuration

Both worker and reviewer must be commands; no service is built into the tool.

| Variable | Meaning |
| --- | --- |
| `NV_PORT_WORKER` | Command run in each family worktree. Required. |
| `NV_PORT_REVIEW` | Independent review command, run after the worker. Required. |
| `NV_PORT_PR` | Optional pull request command; it receives `--title`, `--body` and `--head`. The tool pushes the batch branch before calling it. Without it the body is written and printed. |
| `NV_PORT_CLOSE` | Command required by `shakedown` to close the review unmerged; it receives `--batch`, `--reason` and `--branch` (the rulebook branch). |
| `NV_PORT_CLAIM_DIR` | One claim directory shared by every worker. Separate clones of one repository share no git directory, so set it to a path they all see to exclude them from each other too. |
| `NV_PORT_CLAIM_CMD` | Optional command for remote claims; when unset, `claim` is looked up on PATH. Used only together with `NV_PORT_CLAIM_REPO`. |
| `NV_PORT_CLAIM_REPO` | `owner/name` slug passed to `claim acquire/renew/release/list`. Without it (or a claim command) claims are local files only. |
| `NV_PORT_CLAIM_ISSUE` | Issue number passed to `claim acquire` and `claim release`; required when a remote claim repo is configured. |
| `NV_PORT_CLAIM_LEASE` | Optional lease in seconds passed as `--lease-seconds` to `claim acquire`. |
| `NV_PORT_ATTEMPTS` | Total worker attempts per family after a worker, Diff or lab failure (default 3). |
| `NV_PORT_BASE` | Ref every worktree starts at (default `fork`); set `origin/fork` when the local branch is stale. |
| `NV_PORT_EXCLUDE` | Comma-separated family patterns (`fnmatch`) the batch never takes, for families another worker owns outside this clone's claims. |
| `NV_PORT_CHUNK` | Most functions per chunk (default 5; 0 keeps a family whole). A family's chunks run one after another in its worktree, each with its own worker, `Diff` run and review; a failing chunk is dropped and ends the family, keeping the chunks before it. |
| `NV_PORT_CHUNKS` | Chunks of one family taken in a batch (default 0, all of them). |
| `NV_PORT_CLAIM_AGE` | Seconds before a family claim is treated as stale and reclaimed (default 3600). |

Each worker and reviewer receives `NV_PORT_FAMILY`, `NV_PORT_BATCH`,
`NV_PORT_WORKTREE`, `NV_PORT_QUEUE_FILE` (that family's queue rows),
`NV_PORT_ADDRESSES`, `NV_PORT_SHAKEDOWN` and the caller's environment. A retry
also receives `NV_PORT_ATTEMPT` (1 for the first try) and, from the second try,
`NV_PORT_FAILURE_FILE` pointing at the previous attempt's failure. The build
limits come from the build daemon's `NV_BUILD_*` variables. A pull request
command may use `GITHUB_TOKEN` from its own environment; the tool never prints
it and never puts it in a report.

## Shakedown and weekly rate

`shakedown` runs the first batch with `NV_PORT_SHAKEDOWN=1`, records it as
`closed unmerged`, opens no pull request and merges no worker branch. It
requires `NV_PORT_CLOSE`. It writes a rule for each failure class and each
rejection the batch actually showed into the shakedown section of
`PORTING-RULEBOOK.md`, commits that update on a `porting/shakedown/<name>`
branch, and leaves the branch unmerged. The branch name is printed, written to
the batch record, passed to the close command as `--branch` and pushed when
`NV_PORT_PR` is set. The standing rules are edited by hand
from that evidence before scaling.

The delivery log is `docs/fork/porting-batches/delivered.jsonl`, committed on
each batch branch. An address is recorded only when an accepted family's worktree
shows it `reference-verified` and the queue at the start of the batch did not,
so a function verified earlier is never re-dated by a later batch. `weekly` reads the queue and that log and
prints a table of delivered verified functions per day for the last `--days`
days ending today. A verified address with no log entry is credited to the day
it is first seen; a log entry whose address is no longer in the queue is
reported as a dropped record. A clean checkout or a fresh clone keeps the
committed log and the same report. With `--since DATE` (an ISO date), the report also gains a
`## Rate before and after DATE` section: the span from DATE through today and the same number
of days immediately before DATE, each with its verified-function count, span in days and rate
per hour (count divided by days times 24). Both spans are counted from the same delivery records
as the daily table, including records older than the table's `--days` window. Without `--since`
the report is unchanged.

## Worker and reviewer commands

`scripts/fork/porting_agent.py` provides both commands for a model gateway:
`NV_PORT_WORKER="python3 -I /path/to/scripts/fork/porting_agent.py work"` and
`NV_PORT_REVIEW="python3 -I /path/to/scripts/fork/porting_agent.py review"`. The worker makes one
writing gateway run per family (the prompt is the rulebook, the family's queue rows and how to type
and register a function with its `Diff` case), applies the run's staged diff to `NV_PORT_WORKTREE`
and commits it. On a retry it appends the section `Your previous attempt failed with this output`
and the text of `NV_PORT_FAILURE_FILE` to the prompt, so the next attempt knows which Diff cases
failed. The reviewer judges that commit read-only, must be another model than the worker,
and exits 0 only on a `VERDICT: ACCEPT` line. Only public material is sent: queue rows are addresses
and names, never decompiled code. Models, the gateway command, the writing-run slot count
(`NV_PORT_SLOTS`, default 2) and the per-run metrics file (`NV_PORT_METRICS`, one JSON line per run
with model, seconds, status and outcome) are environment; see the script's docstring.

`porting_agent.py probe` asks every configured model one cheap question and parks the ones that fail for an hour (they sort last in the rotation); run it before a batch.

## Parallel families and the rate report

`NV_PORT_MODEL_SLOTS` (default 20) is how many families run at once: each family still goes worker,
`Diff` through the family lab, then review, but families run in a thread pool. Claims, the report and the
merge stay single-threaded in result, and the report lists families in queue order. `NV_PORT_MODEL_SLOTS=1`
runs one family at a time. `NV_PORT_FAMILIES` (default unlimited) caps how many families a batch takes, so a count of rows
does not end up in one large family. A failure that ends the batch stops families not yet started.

`NV_PORT_PROVIDER_LIMIT` (default 4) bounds concurrent worker and review runs per provider, the part of the
model name before `/`, with one lock set per provider under `NV_PORT_SLOT_DIR`. It stacks with `NV_PORT_SLOTS`,
the global bound on writing runs.

The batch record and the pull request body carry a `## Rate` section: model runs, family lab seconds
(build and `Diff` run as one command, so one figure covers both), wall seconds, and verified functions
per hour (delivered addresses over wall hours). `weekly` prints verified functions per hour for its window next
to the per-day table, and `--since` adds the before-and-after comparison described above.

## Counters

The `## Rate` section and the batch record's `rate` object also carry these counters, so a change to
the prompt, the number of slots or the models can be judged by numbers:

| Counter | Source |
| --- | --- |
| families attempted, accepted | the loop |
| retries | attempts after the first, per family chunk |
| wall seconds, lab seconds | the loop |
| build wait seconds | the `build daemon: waited Ns in the queue` line the daemon prints for each cargo job it starts; an older daemon prints none and counts as zero |
| model wait seconds | the time the worker and reviewer commands waited for a write slot or a provider slot (`wait_seconds` in the metrics file) |
| rate-limit hits per provider | metrics rows with outcome `limited`, grouped by the part of the model name before `/` |
| cost per accepted family | the summed `cost` of the batch's metrics rows divided by accepted families; `n/a` when none was accepted |

`NV_PORT_METRICS` names the metrics file. When it is unset the loop uses
`target/porting-loop/<name>/metrics.jsonl` and starts it empty, so the counters never mix two runs of
the same batch name.

### Measured on one workstation

Numbers that set the verifier's throughput (16 cores, 46 GB, one family: `facegen_sizes`, two cases; the build
daemon's target directory; times exclude the wait for the daemon's lock, which was 87 s behind other builds):

| Run | Wall | Peak memory |
| --- | --- | --- |
| lab run in a throwaway container with a 12 GB cap, first build in that checkout | 54.8 s | 5.6 GB |
| the same run again, nothing changed | 0.8 s | 0.12 GB |
| the same run after one typed source file changed | 4.2 s | 2.5 GB |
| `cargo llvm-cov` lab run through the daemon, instrumented build already warm | 16 s | not measured |
| the same after the report options changed (the whole dependency tree instrumented again, includes queue time) | 412 s | not measured |

The container mounted the toolchain read-only and the build directory and lock file read-write, so it queued
with the daemon's own jobs. The coverage report of the lab crate lists the typed crate's sources (241 files, the
family's own files fully hit) only when `--ignore-filename-regex` is given: by default `cargo llvm-cov` drops files
outside the lab crate's own workspace, which leaves the typed crate out of the report. `--dep-coverage` does not help:
with it the report came out empty.

## The fast-path gate

`scripts/fork/port_check.py <family>` is the one entry point for the per-attempt checks; it prints one JSON
verdict and exits 0 only on a pass.

```sh
python3 -I scripts/fork/port_check.py facegen --static            # no cargo, no network: what a worker may run
python3 -I scripts/fork/port_check.py facegen --base origin/fork  # the verifier's fast path
```

| Check | What runs | Rule ids |
| --- | --- | --- |
| family | the family's suite `crates/engine/tests/typed_<family>.rs` exists | `family-suite` |
| components | `components.py check` | `components` |
| private-integrity | `private_integrity.py --check` | `private-integrity` |
| public-text | `public_text.py` | `public-text` |
| typed-calls | a qualified plain call of a function registered with `// Typed from` (outside `entry!`, `typed_call!` and `.call(`) and a `typed_call!` whose address is not a hexadecimal literal | `typed-call-plain`, `typed-call-address` |
| family-ids | `pub const FAMILY: FamilyId = FamilyId::new(N)` ids are unique; upstream's families (files not in `.fork/overlay-paths` or `.fork/overlay-paths.d/`) stay below 200, the fork's take 200 to 231 | `family-id-unique`, `family-id-cap`, `family-id-fork` |
| scope | from `git diff` against the merge base (working tree included): a deleted file, an item (`fn`, `struct`, `enum`, `const`, `static`, `mod`, `trait`, `type`, `macro_rules!`) of the base that is gone, or a file that loses more than 40 lines or more than half of them; the functions marked `// Typed from ADDR` for an address given with `--address` (repeatable) or `NV_PORT_ADDRESSES` are exempt | `scope-deletion` |
| untracked | an untracked, not ignored file other than a `.rs` file under `crates/engine-typed/src` or `crates/engine/tests` (a `*.partial`, `*.orig`, a note) | `untracked-junk` |
| fmt | `rustfmt --check` on the changed Rust files | `fmt` |
| verify-sync | `verify-sync.sh` (full mode only) | `verify-sync` |
| clippy | `cargo clippy -D warnings` on the touched crates, through the build daemon (full mode only) | `clippy` |
| differential | `family_lab.py run <family>` (full mode only); with `--address ADDR`, only that function's cases and the smoke subset | `diff`, `diff-no-cases`, `lab-timeout` |

`--static` runs the first nine; `--metadata FILE` hands `components.py check` a saved `cargo metadata --no-deps`, so
nothing runs cargo. A failure carries `rule`, `file`, `line`, `message` and `fix`. A tool that is
missing (`tool-missing`) or that cannot compare against `--base` (`git`) fails its check. The scans are a
cargo-free approximation of `repo_hygiene`, which still runs in CI; a bare call of a registered function
without a module path is left to it.


## The fuzz gate

`scripts/fork/fuzz_gate.py` has three commands.

- `check <family> [--timeout S]` is the per-attempt part; the factory's verifier runs it on every attempt whose
  changed lines the coverage gate found covered (see "The implementer and verifier split"). It runs the family's saved
  regression cases (the tests named `regression_*` in `crates/engine/tests/typed_<family>.rs`) through the family lab,
  and fails on a failing case (`fuzz-regression`, with the case's panic message) or on a corpus or crash artifact
  tracked in git (`fuzz-corpus`). A suite that defines no `replay_bytes` or saves no regression case passes without a
  build, and the verdict says why (`skipped`); `lab_exit` carries the lab's own status, so a build or a run past its
  limit can be told from a failing case. The deterministic comparison sweep is the suite's own `Diff` cases and float
  sweep, which `port_check.py` already runs.
- `to-test <family> <input>` turns one minimised crash input (at most 512 bytes; `cargo fuzz tmin` first) into a
  byte-literal test named after the input's hash and appends it to the suite; the same input is added once. The suite
  defines `pub fn replay_bytes(&[u8])`, which decodes the bytes as the fuzz target does and runs the comparison.
- `scaffold <family> <dir>` writes the family's fuzz crate: its own workspace (like `fuzz/`), path dependencies on
  engine-core with `test-support`, engine-typed and only the part crates the family's cases reach (the family lab's
  assembly: the suite's `use engine as _;`, which links every part, is replaced as the lab does), and a target that
  includes the rewritten copy of the suite and calls `replay_bytes`. It is built with the pinned nightly (`FUZZ_NIGHTLY`
  in the script, passed as `cargo +<nightly> fuzz run`); the repository's pin is left alone. A family can be fuzzed
  once its suite defines `replay_bytes` (`typed_004a4020.rs` does).

## The scheduled fuzz runs

`scripts/fork/fuzz_schedule.py` runs one family a night for a fixed length (600 s) in the verifier's container: capped
memory, no network, the image's pinned nightly and cargo-fuzz.

- `list` names the families with a `replay_bytes`; `next` the one whose last run is the oldest (a family never run comes
  first); `run [FAMILY]` writes the fuzz crate under `target/fuzz-families/FAMILY`, runs `cargo +nightly fuzz run` in the
  container, minimises the first crash input in the same container (`cargo fuzz tmin`; the build directory goes with the
  container, so a second container would build again) and removes the crate. The state file (default
  `~/.cache/nv-workers/fuzz/state.json`) keeps each family's last run.
- The build is `--dev --sanitizer none`: the release build with AddressSanitizer of the first family (`004a4020`, one
  part crate) was killed at a 20 GB cap, the dev build takes about a minute and 6.5 GB. The code under test is safe
  Rust, so memory errors are not what a differential run looks for, and the dev profile keeps overflow checks. First
  results: a 20 s run of `004a4020` was clean in 80 s; with the predicate changed from `> 0` to `>= 0` the run found
  the input (the empty one), minimised it and reported it as a byte-literal test, exit status 1.
- The report (JSON on stdout) says `clean`, `finding` or `failed`, and the exit status says it: 0, 1, 3. A finding holds
  the minimised input as the byte-literal test `fuzz_gate.py to-test` would append, so the case becomes a permanent
  regression test and no corpus is committed. With `--repo OWNER/NAME` a finding opens an issue with the test in its
  body and a run that could not run opens an issue of its own (the same title is not opened twice): a scheduled run
  that fails is reported, not silent.
- `systemd/nv-factory-fuzz.timer` starts `nv-factory-fuzz.service` at 02:30 every night (`Persistent=true`), inside
  the 40 GB slice; a finding exits 1, which the unit accepts, and a failed run exits 3, which marks the unit failed.
  `install-factory-service.sh` installs and enables it with the other timers.
- The image `nv-rs-verifier:<hash>` carries the pinned nightly and `cargo-fuzz` (built with `--locked` at a pinned
  version); `libfuzzer-sys` comes from the host's cargo registry, which the container mounts read-only.

## The integrator

`scripts/fork/integrate.py` is the queue until the repository has a merge queue, and it is a script, not a model:
the same inputs give the same batch.

```sh
python3 -I scripts/fork/integrate.py --name 2026-11-28 --task feat/a:1101 --task feat/b:1102 \
    --gate "python3 -I scripts/fork/port_check.py FAMILY --static" --push --pr --assignee LOGIN
```

Each task branch (`branch[:issue]`, at most `--max`, default 4, in the order given) is merged onto `batch/<name>`
and the gate command runs on the stacked result. A branch that conflicts, or whose gate fails, is taken off again
and listed with its reason and the gate's output; the rest lands. Because every addition is gated, the first
failing addition is the culprit, so a failing batch needs no separate bisection run. Before the push the batch is
rebased onto the base (`--base`, default `origin/fork`) and the gate runs again when the rebase changed the tree;
a rebase that conflicts or a gate that then fails stops the run with nothing pushed. The push is a lease-checked
force, because the batch branch belongs to the integrator. `--pr` opens one pull request (or edits the one the
branch has) whose body carries `Closes #N` for every accepted task. The result is JSON on stdout (and `--out`).
Exit status 0: at least one task accepted or nothing to do; 1: every task dropped; 2: a git, gh or usage failure.

## The full gate

`port_check.py <family> --full --review FILE` runs once per candidate, before it joins a batch, not on every
retry. It is the fast path plus three checks:

| Check | What runs | Rule ids |
| --- | --- | --- |
| coverage | `cargo llvm-cov` through the build daemon: the family's lab crate (`family_lab.py generate`, then `llvm-cov test --no-report --test typed_<family> --dep-coverage <each touched crate>` and `llvm-cov report` with an ignore pattern for the toolchain, the registry and test files) and, for every other touched crate, `llvm-cov -p <crate>`; the lcov files are merged. Every changed executable line of a crate source (`crates/*/src`) must have been run. | `coverage`, `coverage-missing`, `coverage-missing-baseline` |
| quality | on the changed lines of crate sources outside test modules: `unsafe` without a `SAFETY:` comment on or in the three lines above, `.unwrap()` and `.expect(` unless the line says `// port-check: allow unwrap (reason)`, a function longer than 150 lines; `ruff check` on the changed files of `scripts/fork` | `quality-unsafe`, `quality-unwrap`, `quality-size`, `ruff` |
| review | the JSON verdict of the two reviews: `{"verdict": "pass" or "fail", "findings": [{"file", "line", "issue", "fix"}]}` | `review` (fail), `review-absent` |

A run with no coverage data is a failure (`coverage-missing-baseline`), as is changed code in a file the run did
not measure (`coverage-missing`): the gate never reads "nothing measured" as covered. Uncovered changed lines with no
covered line between them are one finding (`changed executable lines 12-15: no test ran it`). `port_check.py <family>
--coverage` runs this check alone (after the family check): the factory's verifier runs it on every attempt, on the
attempt's functions' cases and the smoke subset when the attempt names its functions (`--address`, the selection of
`family_lab.py cases`), on the whole suite with `--all-cases`. The factory's gate is stricter
than the CI gate in `.fork/coverage-gate.toml` (70%, fork-owned crates), which is unchanged. `review-absent` (the
verdict is missing or unreadable, for example after a rate limit) means requeue with a backoff; `review` means send
the findings back to the implementer. `cargo-llvm-cov` must be on `PATH`, and the `cargo` found first must be the
toolchain's own when `PATH` has a version-manager shim of `cargo` before it.


## The implementer and verifier split

`scripts/fork/factory_queue.py` separates writing from compiling.

```sh
python3 -I scripts/fork/factory_queue.py prompt FAMILY [--feedback FILE]   # what an implementer is given
python3 -I scripts/fork/factory_queue.py submit FAMILY WORKTREE            # an implementer is done
python3 -I scripts/fork/factory_queue.py verify [--hidden DIR]             # the verifier takes the next attempt
python3 -I scripts/fork/factory_queue.py list
```

- An implementer works in its own worktree and checks it with `port_check.py FAMILY --static` only; it never runs cargo.
  Its prompt carries the rules, a frozen source-only excerpt of the Diff harness API (public items of `diff.rs`, with the
  hash of the file), the smallest typed suite as a worked example and the accepted `typed_call!` forms. Right after
  the build and lint rules (`COMPILE_RULES`) come two short ones for the later gates: `COVERAGE_RULES` (every new or
  changed executable line run by a test in the family's suite: Diff cases for each branch, error path and early
  return, no branch the original cannot take, no `#[cfg(not(test))]` or other exclusion) and `FUZZ_RULES` (no panic on
  any input, also bytes decoded by `replay_bytes`: every length and value the original handles, no `unwrap` or
  `expect` on an input-derived value, no out-of-range index). They stay short because the free routes cap the input.
- The queue is a directory of one JSON file per attempt, written atomically, so it survives a reboot. A claim is a file
  made with `O_EXCL`; a claim older than the lease (a killed verifier) is taken over.
- The verifier runs the fast gate from the attempt's own checkout, then the hidden differential cases (a directory the
  implementers never see, `typed_<family>.rs` per family, run as `<family>_hidden`) and the planted-bug control: one
  operator of the attempt's typed sources is changed in the working tree for one lab run and restored, and the family's
  cases must fail on it. A control that survives goes back as a failure that names the change.
- `submit --address ADDR` (repeatable) records the functions an attempt ports; the verifier passes them to the gate, so
  only their code may change.
- An attempt submitted with `--address ADDR` (repeatable) is verified on that function's cases only: the top-level
  `#[test]` items of the suite that name the address as a literal or call the typed function by name, plus a fixed smoke
  subset (the first two other tests in file order), run with libtest's `--exact`. `family_lab.py cases FAMILY --address
  ADDR` prints that selection without cargo. The gate's differential check, the hidden cases and the planted-bug control
  (which then changes an operator inside that function only) all run it; a function with no case is `diff-no-cases`.
  `verify --full` (the gate's `--all-cases`) runs the whole suite instead, once per candidate before it joins a batch. `verify --lab-timeout S` bounds
  every lab run: past it the lab kills cargo's process group, exits 124 and the gate reports `lab-timeout`.
- After the control the verifier runs two more gates, each only when everything before it passed: the coverage gate
  (`port_check.py --coverage`: every changed executable line of a crate source run by a case, 100%) and then the fuzz
  gate (`fuzz_gate.py check`: the family's saved regression cases; a family with none, or with no `replay_bytes`,
  passes and the record says so). An attempt is accepted only when the fast gate, the hidden cases, the control, the
  coverage gate and the fuzz gate all pass. The record's `gate` names the stage that failed (`fast`, `hidden`,
  `control`, `coverage`, `fuzz`), `gates` holds the coverage and fuzz outcomes, and the history has each gate's
  seconds. A coverage or fuzz gate that prints no verdict, or a fuzz lab build past its limit, is the verifier's fault,
  like the fast gate's. `verify --no-gates` stops after the control (the worker's whole-suite run of an accepted
  attempt).
- A failure goes back to the same attempt as one line per rule (`rule file:line: message -> fix: ...`): for the
  coverage gate, the uncovered file:line ranges; for the fuzz gate, the failing case and its panic message. The
  implementer resubmits it. After 3 failed retries the attempt is rejected. A gate that gives no readable verdict is the
  verifier's fault: the attempt is queued again without using a retry, and rejected after 3 such failures.

## The sandboxed verifier

`scripts/fork/verifier.py` runs one verification in a throwaway container.

```sh
python3 -I scripts/fork/verifier.py image
python3 -I scripts/fork/verifier.py run --seed ~/.cache/cargo-targets/nv-rs-shared -- \
    cargo test --manifest-path target/family-lab/FAMILY/Cargo.toml --test typed_FAMILY
```

- The image `nv-rs-verifier:<hash>` is the Rust image of the pinned channel plus cargo-nextest, cargo-llvm-cov and
  sccache from pinned release archives (SHA-256 checked). The hash covers the Dockerfile text, `Cargo.lock` and
  `rust-toolchain.toml`, so a change to any of them gives a new tag and a rebuild. The pinned nightly and cargo-fuzz are in the image too, for
  the scheduled fuzz runs.
- The seed target is copied with `cp --reflink=always`: on btrfs that is copy-on-write and costs no disk until a file
  is written. The seed is only read; the copy is removed after the run, also when the run fails.
- The container has `--rm`, `--memory` and `--memory-swap` equal (12g by default), no network, the repository at its
  own absolute path, one fixed sccache directory, the host's cargo registry read-only and the host's cargo `config.toml`
  (which names the registry source the cache directories belong to).
- The record (JSON) has the seconds of the copy and of the run, the exit status, the peak memory of the container,
  sccache's hits and misses, the disk used before and after, and the bytes the verifier's own directory holds.

Measured on one workstation, family `facegen_sizes`, a 71 GB seed of about 34,000 files:

| Run | Copy | Run | Peak memory | sccache | Left behind |
| --- | --- | --- | --- | --- | --- |
| first, empty sccache directory | 4.1 s | 55 s | 4.7 GB | 0 hits, 13 misses | 0.2 GB (the sccache directory) |
| second, same command, fresh copy of the seed | 4.5 s | 8.6 s | 2.2 GB | 13 hits, 0 misses | 0.1 GB (more cache) |

No container and no copy of the seed remained after either run. The seed was not rebuilt between the runs: the second
run is faster only because sccache held the compiles of the first.

## The porting benchmark

`scripts/fork/port_benchmark.py` measures the loop on a frozen set: 25 already-typed functions (`docs/fork/port-benchmark/set.json`),
chosen by a fixed rule (the lowest hashes of their addresses among the functions a test in one suite exercises, so a
blind workspace can be built and scored for each) and frozen with a hash over the entries. `check` fails when the set
no longer matches its hash: that is another benchmark.

The set was frozen again (hash `034771a2…`, replacing `404d0c70…`) when the rule learned to leave out a function no test
exercises: in the first set, `0092cd90` listed only `typed_ai_middle_low_process.rs`, which names the address outside
any test, so every run failed it as `infra` before a model saw it. Frozen again from the current tree, its entry now
lists `typed_ai_process.rs`, whose tests call it; two other entries changed with the tree (`004317c0` and `00a92470`
out, `00680050` and `007a31e0` in). Rows of the log carry the set's hash, so rows of the two sets are never compared. It was frozen once more (hash `8dea1fef…`) when `ported` learned to list a
suite once per address: `004330e0` and `004385a0` listed `typed_extra_nodes.rs` twice, because the suite spells the
address two ways (`0x004385a0` and `0x0043_85a0`). The 25 functions are the same; on the same tree the old rule gives
`034771a2…` again.

- A blind attempt sees only the address, the original-side harness and the rules. `hide SET ADDRESS` lists the files a blind
  workspace must not contain: the typed source with the function's `// Typed from` marker and every suite that names it.
  Scoring uses hidden differential cases that are kept outside the repository.
- `scripts/fork/blind_workspace.py build SET ADDRESS WORKSPACE` makes a checkout blind for one function: the function's
  accepted code becomes a stub (its `// Typed from` marker, its attributes, its signature and `todo!()`; the documentation above it is
  removed), and the tests that exercise it are cut out of the suite that holds them: top-level `#[test]` items that name
  the address as a literal or call the function by name. The rest of the family's suite (its other cases, helpers and
  call sites) stays, so the family lab and `port_check.py` still run and a blind attempt writes one function's tests, not
  a family's. The hidden copy, `$NV_BENCH_HIDDEN/ADDRESS/typed_FAMILY.rs`, holds the suite's imports, constants and
  helpers with the cut-out tests, and is outside any repository the attempt can read.
  `factory_queue.py verify --hidden $NV_BENCH_HIDDEN/ADDRESS` scores the attempt on it. The manifest (printed, and kept
  beside the hidden file) lists the tests cut out, how many times the suite still names the address (a table row, say) and how many times the
  function's name is still used in it (a nested test or a helper would show here). The source and the suite are read line by line, so a block comment or a raw string in either is refused rather than miscounted. Tests in more than one suite are refused: the queue scores one hidden suite per family. The workspace also gets
  `.fork/allowed-divergence.d/bench-ADDRESS` for the source and the suite: a re-port is never byte-equal to upstream's text,
  and verify-sync would otherwise fail every attempt on that rule alone.
- `record` appends one line to a versioned, append-only log: correct rate with a 95% Wilson interval, functions per hour
  (accepted, `functions_per_hour`, and attempted, `attempted_per_hour`, both over the run's wall span from the first
  start to the last end, `rate_basis: "wall span"`; older rows, whose results carry no times, took the accepted count
  over the summed per-function seconds, which undercounts concurrent runs, and say `"summed seconds"` or nothing),
  dollars per accepted function and retries per success, with the label of the run (model and route as the operator names
  them), the hash of the prompt, the number of implementers and the hash of the set. A function with no result counts as
  not correct.
- `compare` judges each run against the previous one with the same label and set: better or worse only when the intervals
  do not overlap; a difference of one function is noise. A prompt or parallelism change must not lower the benchmark.

## The two reviews

`scripts/fork/review_gate.py` runs the two reviews of a candidate: an ordinary one, then an adversarial one (evidence for
every finding), each a read-only `model-gateway run` capped at 3G with escalation off and a short answer that ends in the
JSON verdict.

```sh
python3 -I scripts/fork/review_gate.py --pool POOL.json --writer-family FAMILY --diff DIFF \
    --context TEXT --state STATE.json --out VERDICT.json
```

- The two reviewers are of two different families, neither the family that wrote the change, and the adversarial
  reviewer is never the one of the previous adversarial review (the state file keeps it across candidates).
- A reviewer that is rate limited, or answers without a readable verdict, goes on a 15-minute cooldown and is replaced by
  another allowed one. With none left the verdict is `absent` (exit status 3): requeue the candidate with a backoff.
  `fail` (exit status 1) goes back to the implementer, with the findings.
- The verdict file is what `port_check.py --full --review` reads, plus the families used. The pool, a JSON list of
  `{client, model, family}` entries of the free cost class, belongs to the machine and is not in the repository.


## Running it as a service

`scripts/fork/systemd/` holds user units and `scripts/fork/install-factory-service.sh` installs them from a clone. The
script copies the units, writes `~/.config/nv-factory/env` (`NV_FACTORY_REPO`, the clone whose scripts run; an existing
file is kept) and reloads the user manager; it enables nothing unless given `--enable`. `--dry-run` prints the steps and
`--uninstall` removes everything it installed.

- `nv-factory.slice` caps everything in it at `MemoryMax=40G` (`MemoryHigh=36G`, no swap). The service, the watchdog and
  the summary run in it. A docker container is a child of the docker daemon, not of the unit, so the verifier's own
  `--memory` cap is what bounds it; size the caps so that the verifier's and the implementers' together stay under 40 GB.
- `nv-factory.service` runs `factory_service.py run`: the loop over the durable queue. After a reboot or a crash it puts
  attempts left `verifying` back in the queue and goes on. The tick is `factory_queue.py verify` (override with
  `NV_FACTORY_TICK`). An empty queue sleeps a minute; a tick that exits 3 (a review with no readable answer, the rate
  limited case) or fails backs off 1, 2, 4, ... minutes up to an hour, so the loop never spins. A crashed service waits a
  minute and stops restarting after five starts in an hour.
- `nv-factory-watchdog.timer` (every 10 minutes) runs `factory_service.py watchdog`: attempts waiting and no change to any
  attempt for an hour is a stall. It writes a diagnosis (queue counts, the service's last tick, the disk) under
  `~/.local/state/nv-factory/diagnosis/`, runs `NV_FACTORY_NOTIFY` with the message once per six hours and exits 1. It does
  not restart the service.
- `nv-factory-summary.timer` (08:00) runs `factory_service.py summary`: accepted, rejected, retries, blocked attempts with
  their first feedback line, the queue and the disk, written to `~/.local/state/nv-factory/summary/DATE.txt`.

## The worker

`scripts/fork/factory_worker.py` drives real port tasks through the factory, from a sized task to a verified attempt.

```sh
python3 -I scripts/fork/port_tasks.py list --limit 20 > tasks.jsonl
python3 -I scripts/fork/factory_worker.py run --tasks tasks.jsonl --pool POOL.json --work ~/.cache/nv-workers/worker
```

For each task:

1. `port_tasks.py check` sizes it again and refuses an address of the frozen benchmark.
2. The worker makes a worktree from `--base` (default `origin/fork`) and a one-commit export of the same tree, so the
   model's write run never touches the clone.
3. The model pool (`model_pool.py`) runs the implementer prompt in the export. A round in which no model was
   available does not use up an attempt; the worker waits for the first parked model to come back, at most
   `--unavailable-waits` times.
4. The run's change is applied to the worktree, formatted with rustfmt, its divergence declared (`port_divergence.py`)
   and committed. Only source changes are committed, so a stray file stays untracked for the gate to name.
5. `factory_queue.py submit` and `verify --lab-timeout` judge the attempt: the fast gate, the hidden cases and the
   control, then the coverage gate, then the fuzz gate, each only when the one before passed. A rejection's lines
   (a gate's findings, the uncovered lines, the failing regression case) go into the next prompt, and the next
   attempt starts from the model's own code. An accepted attempt has passed all of them; it runs the whole suite once
   more (`verify --full --no-gates`, recorded in `full_suite`, not gating) and keeps its branch
   `factory/port-ADDRESS-TOKEN`.
6. The export, the worktree, its kept verifier target and (unless accepted) its branch are removed. A container, a
   sandbox or a target the task leaves behind makes the task fail as `infra`.

Every attempt gets one class: `ok`, `model-wrong`, `model-unavailable`, `model-timeout` or `infra`. A `model-wrong`
attempt also says which stage failed it in `gate` (`static`, `fast`, `hidden`, `control`, `coverage`, `fuzz`); a
coverage or fuzz failure's `detail` starts with `coverage gate:` or `fuzz gate:`, and `gates` holds the coverage and
fuzz outcomes the verifier reported. `bench_run.py` keeps `gates` and `pools` per function, and the benchmark row
counts them (`gate_failures`, `attempt_pools`).

The last attempt of a task (the third by default) runs on the last-attempt pool: by default Claude Haiku,
`{"client": "claude", "model": "claude-haiku-5-5", "family": "anthropic", "cost_class": "subsidised"}`, which the
owner allows for this attempt and which runs on the Claude subscription login, never an API key. The worker allows
`claude-haiku-5-5` for that pool only; `--last-attempt-pool FILE` replaces the pool (its other subsidised models still
need `--allow-paid`), `--no-last-attempt-pool` runs every attempt on the normal pool. When the last-attempt pool cannot
take the attempt (every model unavailable or parked, the gateway refuses the request, or the file cannot be loaded),
the attempt runs on the normal pool instead of failing. A wrong answer from Haiku is its own attempt, not a fallback.
Each attempt records `pool`: `pool`, `last`, or `last>pool`, and its `tries` hold both pools' tries. `infra` covers a
verdict the queue cannot read, a diff that does not apply, and feedback with a home path, a summary line or no place.
A task is clean when no attempt is `infra`. A task no model could take (every attempt `model-unavailable`) is
`deferred`, not rejected: it goes back in the queue with its attempts untouched and is due again at the pool's first
back-in time, so a night without free capacity neither loses tasks nor counts them as rejections. The log (`--log`, default `WORK/worker-log.jsonl`) has one JSON line per
task: the stage times (queue wait, model, verify), every attempt, the outcome and the disk before and after.

The defaults are the shakedown's measurements:

| Option | Default | Why |
| --- | --- | --- |
| `--n-impl` | 12 | Tasks in flight. A task holds memory only while its model runs or while it is verified. Measured with ten at once (ten functions of the set, 1486 s): the ten model sandboxes held 16.75 GB together (about 1.7 GB each, MODEL_GB 1.8), a verify at most 7.6 GB, at most 3 verifies ran at once, the longest verify wait was 210 s, and free memory never fell below 22 GB of 46. Twelve model runs (21.6 GB) and two verifies (17 GB) fit the 40 GB budget; a third verify waits for a model run to end. Earlier, six tasks with two verify slots made about 25 functions an hour with a full queue, against about 8.4 at two tasks. On the free routes alone more writers meet more refusals: there the pool parks the model and falls to the next one. |
| `--verify-slots` | from memory | Verifies at once: the loop budget (40 GB) or the free memory less a 6 GB reserve, whichever is smaller, over one verify's peak (8.5 GB; up to 8.0 GB was measured). With the 40 GB budget that is at most 4 (VERIFY_SLOTS_MAX, 6, only bounds a larger budget). An unreadable free-memory reading sizes by the budget. Give the build daemon as many slots (`NV_BUILD_SLOTS`). |
| `--model-timeout` | 660 s | Successful write runs took 291 to 584 s. Every run that timed out ran to the limit, so a shorter limit costs nothing. |
| `--lab-timeout` | 180 s | The longest per-attempt lab run took 123 s. |
| `--attempts` | 3 | The last one runs on the last-attempt pool (Claude Haiku) when it can. |
| `--unavailable-waits` | 4 | |

A task works in a stable worktree path, `factory-slot-N` beside the clone, held through a lock file under the
verifier's directory that every worker on the machine shares. The verifier mounts the worktree at its own path and
sccache keys a workspace crate's build by that path, so with a new path per task a task's first test build missed the
cache for every workspace crate (2 hits, 21 misses, 110 to 124 s); in a slot used before it takes 14 to 19 s. Over the
same 6 benchmark functions at six tasks and two verify slots the first verify of a task went from 208 s to 140 s on
average and the run from 1606 s to 1316 s.

Before the first task, `run`, `tick` and `bench_run.py` check the build setup (`factory_worker.preflight`): every
script `NV_BUILD_CARGO` names must exist and its program must be on the PATH; `NV_BUILD_SLOTS` must be a positive
number; a build daemon that is already running must have the configuration the variables say (every setting it
reports: cargo command, wrappers, slots, jobs, memory, target, lock and sccache directory). One that differs is stopped
if it is idle, so the first build starts one from the variables; one with builds in hand, perhaps another worker's, one
that does not stop and one whose status carries no configuration are refused. `NV_BUILD_SLOTS` below the verify slots
is a warning. A run also has a circuit breaker: after 3 tasks in a row whose every attempt failed as
`infra`, no further task starts. `run` and `tick` exit 4 with the common detail, the tasks not started stay in the
queue, and `bench_run.py` records no row. A gate line that only the harness prints (python's "can't open file", a
`verifier:` or `build daemon:` error, a `File` line or an exception line under `scripts/fork`, a missing module of
`scripts/fork`; the gate keeps only the last line of a tool's output, so each form is matched on its own) makes the
attempt `infra`, so it never reaches a
model's prompt; a build's own "No such file or directory" or "Permission denied" stays the model's feedback.

Verification goes wherever the build daemon's variables send cargo. For the sandboxed verifier, start the daemon with
its own directory and `NV_BUILD_CARGO` naming `verifier.py cargo`:

```sh
export NV_BUILD_DAEMON_DIR=~/.cache/nv-workers/sandbox-daemon NV_BUILD_SLOTS=3 NV_BUILD_MEM=2G NV_BUILD_JOBS=4
export NV_BUILD_LOCK=~/.cache/nv-workers/cargo-sandbox.lock NV_BUILD_WRAPPER=
export NV_BUILD_CARGO="env DOCKER_HOST=$DOCKER_HOST python3 -I $REPO/scripts/fork/verifier.py cargo \
  --seed ~/.cache/cargo-targets/nv-rs-shared --seed-lock ~/.cache/nv-workers/cargo.lock --timeout 300 --"
```

`tick` is one round for the service: the next `--n-impl` tasks that are not in the done list (`--state`, default
`WORK/done.txt`). It prints `null` when no task is left and exits 3 when no model could take any task, so
`factory_service.py` backs off. To run the factory end to end as a service, set

```sh
NV_FACTORY_TICK="python3 -I $REPO/scripts/fork/factory_worker.py tick --tasks TASKS.jsonl --pool POOL.json --work WORK"
```

in `~/.config/nv-factory/env`, along with the daemon variables above.

### Live status and the cost ledger

Each worker replaces `WORK/status.json` (`--status`) atomically on every stage change, in-process with no extra
process. It holds each task in flight: address, family, worktree slot, stage (`queued`, `setup`, `waiting-model`,
`model`, `waiting-verify`, `verify`, `full-suite`, `cleanup`), the stage's start time, attempt n of N and the route
(client and model). While a model runs, its route is the pool's first healthy entry (`route_known: false`) until the
pool answers. The file also holds the loop's model and verify counts, its memory estimate against `LOOP_BUDGET_GB`,
the worker's pid and the time of the last write. A write that fails, or a status that cannot be serialized, is skipped
with one line on stderr; it never fails a task. The same holds for a ledger line.

Every try of the pool keeps all that the pool records in the worker log: client, model, cost class, class, seconds,
start time, reported `cost_usd` and `tokens`. Each attempt gets its start and end time. Every try also gets a line in
the append-only cost ledger, `WORK/cost-ledger.jsonl` (`--cost-ledger`, `scripts/fork/cost_ledger.py`). A line holds
the time, the purpose (`implement` or `review`), the subject (the address, or a pull request such as `nv-rs#1234`),
the route, the class and seconds, and what the run reported. It also holds `estimated_usd`: the tokens at the list
prices of `scripts/fork/model-prices.json`, a versioned table marked as estimated that names a source and date for
every price. Unknown tokens or an unpriced model leave the estimate null, never 0. A subsidised route that reports 0
keeps its 0, and the estimate beside it says what the same tokens cost at list price. Routes that draw on a
subscription allowance (the table's `allowance_clients`) are marked `allowance: true`. A review run goes into the same
ledger from its gateway result:

```sh
python3 -I scripts/fork/cost_ledger.py add --ledger WORK/cost-ledger.jsonl --purpose review --subject nv-rs#1234 \
  --result review-result.json --cost-class subsidised
python3 -I scripts/fork/cost_ledger.py summary --ledger WORK/cost-ledger.jsonl
```

### The progress page

`scripts/fork/factory_dashboard.py` turns the factory's own files into one self-contained HTML page: data as JSON, CSS
and script inline, no fetch and no external font. It is dark only, like Raul's Toolbox site, and works at phone width.

```sh
python3 -I scripts/fork/factory_dashboard.py serve                      # the registered runs, on 127.0.0.1:8765
python3 -I scripts/fork/factory_dashboard.py snapshot --out page.html   # the same page, written atomically
python3 -I scripts/fork/factory_dashboard.py build --work WORK [--work WORK2] [--bench-log LOG] --out page.html
python3 -I scripts/fork/factory_dashboard.py build --demo --out demo.html    # sample data, for showing the page
```

`serve` rebuilds the page on every request, and the page reloads every 30 s. It binds 127.0.0.1 unless `--bind` says
otherwise. `snapshot` replaces its file atomically, so a server that publishes the file never serves half of it.

**The run registry.** Without `--work`, the page reads the factory's run registry (`scripts/fork/factory_registry.py`).
The registry is `runs.jsonl` in the factory's state directory: `NV_FACTORY_STATE`, else `$XDG_STATE_HOME/nv-factory`,
else `~/.local/state/nv-factory`. When it starts, `factory_worker.py` (`run` and `tick`) adds its work directory there.
`bench_run.py` adds its work directory and its benchmark log. Each location is added once, with its time, its source
and its role, and nothing is ever removed. The page therefore keeps the whole history across runs and restarts. A
location that is gone stays listed and reads as empty. `serve` reads the registry again on every request, so a run
that starts later shows up without a restart. Adding never fails a run: an error is one line on stderr.

```sh
python3 -I scripts/fork/factory_registry.py list
python3 -I scripts/fork/factory_registry.py add work DIR --role trial   # an older run, by hand
```

A run's role is how it was started:

| Role | Run |
| --- | --- |
| `benchmark` | `bench_run.py`, and every benchmark log |
| `production` | a worker run whose work directory is under `STATE/prod`, where the production factory runs, or one started with `NV_FACTORY_ROLE=production` |
| `trial` | any other worker run (`NV_FACTORY_ROLE` can also say `trial` or `benchmark`) |

The overview, the progress page and the charts of the Runs page count production runs only. The Runs page lists every
run in a table with its role, tasks, accepted of attempted, rate and time span. The Models and Cost pages count every
run, since a route's results and the money spent are real whichever run they came from. `--work` directories given by
hand are read as production.

**Always on.** `scripts/fork/systemd/nv-factory-dashboard.service` runs `serve` on 127.0.0.1:8765 from the clone that
`NV_FACTORY_REPO` names (`~/.config/nv-factory/env`). Set `NV_FACTORY_STATE` there too if the registry is somewhere
else. `install-factory-service.sh` copies the unit but never enables it. To run it:

```sh
systemctl --user enable --now nv-factory-dashboard.service
```

`--demo` draws the page from a made-up factory instead of files: seeded, so every build is the same. It shows three
days with a rising rate, three workers with twelve tasks in flight, four routes (pi-free's free DeepSeek, pi-vibe's DeepSeek and GLM, and
Haiku on the claude allowance) with tokens and costs, parked routes,
about 150 tried functions in fourteen families, and benchmark rows. It goes through the same aggregation as real data,
and the navbar and footer mark it "Sample data"; it never reads a work directory. The page takes the look of Raul's
Toolbox site (its tokens, top bar of chips, raised cards); like that site it is dark only.

The page has six pages behind a navbar (`#overview`, `#progress`, `#slots`, `#models`, `#cost`, `#runs`). Every
figure, table and chart lives on one page only; the overview links each headline figure to the page with its detail.

| Page | Shows | From |
| --- | --- | --- |
| Overview | production runs: accepted per hour (last hour, last day) and per day against 42/h and 1000/day; attempted per hour; accepted of attempted; slots running; cost reported. Also the day replay: accepted per hour growing over 30 s, with per-family countdowns of the functions left | worker logs, status files, cost ledger, checkout |
| Progress | functions native (typed of hand-translated) and today against 1000, as two bars; accepted ports over time against the 1000-a-day line; every family in one chart (typed, accepted by the factory but not merged, remaining); one block per function the factory tried, by state: accepted, model wrong, waiting on a callee, timeout, infra, no model available, in flight, queued | worker logs, status files; `docs/media/fork-progress.json`; `port_tasks.family_progress` |
| Slots | workers and their loop estimate; each task in flight as a sentence (the function it ports, family, attempt n of N, stage) with its route, elapsed time, time in stage and RAM, marked past 15 min; machine memory and containers by slot | `WORK/status.json`, /proc, `docker stats` |
| Models | resolved functions per hour against dollars per resolved function (list price or reported), one point per route; one table per route with tries by outcome, success, median try, resolution rate, time to resolve, dollars and tokens per resolved function; pool health | worker logs, price table, health tables |
| Cost | totals reported and at list price, per accepted function, allowance routes and reviews; per day; per route | cost ledger, else worker-log tries |
| Runs | attempt outcomes by the hour each attempt ended; the family race (per family and hour, green when every finished port was accepted, red when one was not); every run with its role; benchmark runs | worker logs, benchmark logs, run registry |

A function is shown by its name, with its address beside it in small type: the original's name from the engine map
(`research/engine-map/engine_map.tsv`, such as `Interface::IsInMenuMode`), else the translation's Rust function name,
else the address alone. Names are looked up when the page is built (cached with the family counts), and only the
names of functions the page shows go into it. A task in flight reads as one sentence: "Port Interface::IsInMenuMode
· interface · attempt 2 of 3 · verifying".

A port the factory accepted counts as "accepted, not merged" only while its function is untyped in the checkout: once
its branch is merged, it is in the typed count. The replay's countdown and the family race's NATIVE stamp use the same
rule, and a function accepted twice counts once.

A block is "waiting on a callee" when its last judged attempt was rejected with a line naming a function that is not
translated yet (the family lab's `open function ...: not translated yet`).

Rates are taken over the wall span the window covers, so a factory that started ten minutes ago is not read as idle
for the rest of the hour. For resolution, an attempt's time (model wait, model run, verify wait, verify) counts for
the route of its last try: the one that answered, or was refused last. Each try's cost and tokens count for its own
route, so a route's dollars and tokens per resolved function include its failed tries. The time to resolve a function
runs from its first attempt to the accepted one, whichever routes ran the earlier attempts. Cost or tokens that any
try did not report leave the figure unknown, never 0. A slot's RAM is the RSS of the processes whose working
directory is in the slot's worktree or task directory, plus the containers that mount one of them, a path inside one
or a parent of one (`DOCKER_HOST`,
else the user's rootless socket). Containers no slot claims are summed apart. `--no-live` skips /proc, docker and
the workers' pids.

### From accepted ports to a batch pull request

`scripts/fork/factory_batch.py` turns the worker's accepted ports into one batch pull request against `fork`. Upstream
takes native code in batches of 30 to 100 functions, one open pull request at a time (CONTRIBUTING.md), and every port
of a family appends to the same suite file, so the port branches are not merged one by one.

```sh
python3 -I scripts/fork/factory_batch.py plan               # the next batch from the worker logs
python3 -I scripts/fork/factory_batch.py build              # apply, check, drop what fails
python3 -I scripts/fork/factory_batch.py pr --dry-run       # the title, labels and body
python3 -I scripts/fork/factory_batch.py pr --part-of N     # push and open it; never merges
```

The defaults are the production factory's files under its state directory (`$XDG_STATE_HOME/nv-factory/prod`, else
`~/.local/state/nv-factory/prod`): the worker log `work/worker-log.jsonl` (`--log`, repeatable), the status file
`work/status.json` (`--status`), the build daemon variables `sandbox.env` (`--env-file`, only read) and the task rows
`tasks.jsonl` (`--tasks`). The batcher keeps its own state in `batch/` (`--state`).

**plan** takes every `accepted` record with a `port_branch` and a `base` that no batch holds (`batched.json`) and that
was not dropped before (`dropped.jsonl`). A port is skipped, with its reason in `plan.json`, when its whole-suite run
did not pass, its branch is gone, its function is already typed on `origin/fork`, or a newer port of the same address
replaces it. The ports are grouped by family, and families go into the batch in the order of their oldest port, whole
while the batch stays within `--max` (100). A family larger than `--max` is split, its oldest ports first. Fewer than
`--min` (30) functions is no batch: `plan` exits 1 and the ports wait.

**build** cuts `factory/batches/NAME` from `origin/fork` in a worktree beside the clone (`factory-batch-NAME`) and
applies the ports in address order, one commit per port, each from `git diff BASE PORT_BRANCH`:

| The file | What happens |
| --- | --- |
| the batch has not changed it since the port's base | the port's version |
| the port and the batch have the same version | nothing |
| both changed it | a three-way merge (`git merge-file --diff3`); a conflict where both sides only add lines at the same place keeps both, the batch's first (so the lower address comes first); base lines both sides kept at the start or the end of the conflict stay once |
| any other conflict, a binary file, a file one side deleted and the other changed, a file both added | the port is dropped |

A dropped port leaves the batch as it was. Its reason goes to `dropped.jsonl`, and its task row (from `--tasks`, else
its address and family) with the reason to `requeue.jsonl`, a tasks file for `factory_worker.py run`.

The checks then run once per family the batch touches, through the build daemon with the worker's variables:
`port_check.py FAMILY --base BASE --all-cases` with every address of the batch. That is the static gate,
verify-sync, clippy -D warnings on the touched crates, rustfmt and the family's whole differential suite. When the
daemon's cargo has `llvm-cov`, `--full` adds the changed-line coverage gate and the quality scans. The review rules of
`--full` are not judged, because the batch's reviews happen on its pull request. Each failure is traced to a port by
`git blame` of its line, or by the only port that touched its file. Those ports are dropped like conflicts, and the
batch is built again from the base without them, up to `--rounds` (3) rounds. A failure no port can be blamed for (a
gate that gives no verdict, a line of the base) fails the batch, and nothing is dropped. A ready batch's ports go into
`batched.json`. The record of the batch, with each round's checks, is `batches/NAME.json`. A failed or empty batch
keeps its worktree and branch so they can be read; `git worktree remove` and `git branch -D` clear them.

Before each check, `build` waits until the worker's loop estimate (`loop_gb` in its status file, while its process
lives) plus one verify (8.5 GB) fits the 40 GB loop budget, and the machine has that verify plus the 6 GB reserve
free. Past `--budget-wait` seconds (6 hours) it stops with exit status 3. It checks the build daemon as the worker
does (`factory_worker.preflight`).

**pr** opens the pull request of the newest ready batch (or NAME). It refuses (exit 1) while another pull request
from a `factory/batches/` branch is open. It pushes the branch without force and opens the pull request against
`fork`:

- title `feat(engine-typed): native FAMILIES, N functions`, the largest families first;
- labels `enhancement` and a size label, where the repository has them;
- assignee `--assignee`;
- body: each function's engine-map name and address, `Part of #N` (`--part-of`), the checks of every round with
  their results, the files where conflicts were resolved, and the dropped ports with their reasons.

It never merges. `forget NAME` gives a batch's ports back to `plan` when that batch will not be opened.

## The benchmark run

`scripts/fork/bench_run.py` runs the frozen set (`docs/fork/port-benchmark/set.json`) through the worker's own attempt
loop and appends one row to the benchmark log:

```sh
NV_BENCH_HIDDEN=~/.cache/nv-bench-hidden python3 -I scripts/fork/bench_run.py docs/fork/port-benchmark/set.json \
  --pool POOL.json --label "LABEL" --log BENCH-LOG.jsonl [--address ADDRESS]... [--allow-paid MODEL]...
```

Per function it makes a worktree from `--base`, makes it blind with `blind_workspace.build` and commits that as the
attempt base, keeps the hidden cases under `NV_BENCH_HIDDEN` (outside every repository), gives the model only the
address, the function, its stub signature, its source and its suite, and verifies each attempt with
`factory_queue.py verify --hidden`. The selector's refusal of the set stays for ordinary tasks. An accepted branch is
deleted: a re-port is a measurement. The results (one entry per function: passed, retries, seconds, cost, outcome,
attempt classes, the gate each wrong attempt failed and the pool each attempt ran on) go to `--results`, and
`port_benchmark.py record` takes them into the row. `--last-attempt-pool` and `--no-last-attempt-pool` work as for the
worker.

The pool runs free models. A subsidised model runs only when its entry says `"cost_class": "subsidised"` and the model
is allowed by name (`--allow-paid MODEL`, or `NV_POOL_ALLOW_PAID`, comma-separated); its health is kept per route
(`client:model`), and each try records the gateway's `cost_usd` and tokens. A factory pool never names the client
`pi-opencode-go` (kept for the opencode harness) or `pi-auto` (its cost class is free, then paid): `model_pool.py`
refuses both. The flash pool is `pi-free free/deepseek-v4.1-flash` first, then `pi-vibe deepseek-v4.1-flash`:

```json
[{"client": "pi-free", "model": "free/deepseek-v4.1-flash", "family": "deepseek"},
 {"client": "pi-vibe", "model": "deepseek-v4.1-flash", "family": "deepseek", "cost_class": "subsidised"}]
```

with `--allow-paid deepseek-v4.1-flash`.

## Claims across machines

`scripts/fork/factory_claims.py` is a `NV_PORT_CLAIM_CMD` command (`acquire`, `renew`, `release`, `list`, with the
issue from `--issue` or `NV_PORT_CLAIM_ISSUE`). A claimed issue carries the label `factory:claimed` and is assigned to
the account `gh` is signed in as. Every machine uses that account, so the lock itself is the lease comment: a comment
with a hidden JSON marker (key, machine id, expiry). The earliest unexpired lease comment of a key wins; a machine that
posts later reads the comments again, deletes its own and backs off (exit 1). A lease past its expiry is stale: the next
`acquire` deletes it and claims. `renew` moves the expiry and reports a lost claim (exit 1); `release` deletes the
machine's lease and frees the label and the assignee when no unexpired lease is left on the issue. An API failure exits 2.
The two-machine race is tested against a fake of the GitHub API behind `gh api`, with threads and with forced
interleavings.
