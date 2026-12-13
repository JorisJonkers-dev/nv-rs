# CI speed: measurements

Numbers only. Source: the 40 most recent `Pipeline` runs on 2026-11-15 (job timings of 6 of them, 4 pull request runs and 2 pushes to `fork`), read with `gh run view --json jobs`.

## Wall time of a whole run (created to updated)

| Run kind | Runs | Median | Min | Max |
| --- | ---: | ---: | ---: | ---: |
| push to `fork` | 9 | 22.1 min | 17.8 min | 23.8 min |
| pull request that builds | 5 | 21.3 min | 17.6 min | 23.2 min |
| pull request, documentation or fork-owned files only | 19 | 1.1 min | 0.9 min | 1.5 min |

Queue time of the first jobs: 0 to 2 s. The component jobs start 20 to 50 s after the run (they wait for `Plan components`, 17 to 25 s, plus the runner start). `Pipeline Complete` runs 1 to 12 s after the last job.

## Critical path (job durations in seconds, range over the 6 runs)

| Job | Seconds |
| --- | ---: |
| typed shader family (Windows) | 1004 to 1329 (compile 297 + tests 973 in run 43760013111) |
| typed draw, render, lights, particles | 630 to 808 |
| typed geometry and pathing | 393 to 744 |
| typed scene queries | 492 to 762 |
| typed runtime | 311 to 523 |
| typed animation | 270 to 471 |
| aggregator | 228 to 381 |
| Clippy (whole workspace, Windows) | 352 to 511 |
| Linux probe (informational) | 185 to 249 |
| every other component job | 17 to 334 |
| Format | 58 to 70 |
| Repository checks | 39 to 56 |
| Verify sync | 12 to 17 |

The slowest job is the typed shader family in every run; the run ends 1 to 5 s after it. The next slowest job is 40 to 55 % of it.

## Per-step cost inside a job (run 43760013111)

| Step | Seconds |
| --- | ---: |
| checkout | 10 to 21 |
| `rustup toolchain install` | 8 to 11 |
| Swatinem/rust-cache restore | 15 to 20 |
| rendering (Windows) test step | 57 |
| typed draw test step | 590 |
| typed shader test step | 1271 |
| Clippy step | 301 |

The rust-cache is saved only on `fork` pushes (`save-if`), keyed per component and OS; pull requests restore it.

## Counts

| | |
| --- | ---: |
| jobs in a full run | 33 |
| Windows jobs in a full run | 15 |
| test binary `typed_shader`: tests | 307 |

## After: typed shader family in three shards (PR 73 run, full build)

| | Seconds |
| --- | ---: |
| run wall time | 902 (15.0 min; before: median 21.3 min, range 17.6 to 23.2) |
| typed shader family shard 3/3 | 711 |
| typed shader family shard 2/3 | 522 |
| typed scene queries (now the slowest job) | 835 |
| typed draw | 638 |
| typed geometry and pathing | 574 |
| Clippy | 466 |

## Runs that are not in Pipeline Complete

The coverage run (`fork-coverage.yml`) is a job of the pipeline on pull requests, because its `coverage-gate` job blocks merges (docs/fork/COVERAGE.md); its measure jobs run in parallel with the builds and took about 13 minutes at most in the first nightly run. The divergence report (`fork-divergence.yml`) runs next to the pipeline and costs no pipeline time. The divergence report is one cheap job (a checkout and git diffs, about a minute) and posts one comment. The upstream sync runs once a week instead of every day (fewer runs of the replay, the capabilities build and the pipeline on `sync/upstream`).

## Runner slots per event (2026-12-12)

Source: the 300 most recent workflow runs (11 to 12 Dec), with the jobs of up to 20 runs per workflow and event read
with `gh run view --json jobs`. Runner-minutes are the sum of the job durations of a run (skipped jobs left out).

| Workflow | Event | Runs | Cancelled | Jobs (median) | Runner-min (median) | Runner-min (mean) |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Pipeline | push to `fork` | 14 | 0 | 17.5 | 58.0 | 68.3 |
| Pipeline | pull request | 35 | 10 | 16.5 | 17.4 | 41.0 |
| Test impact | pull request | 3 | 1 | 40 | 242.9 | 172.6 |
| PR text | pull request | 57 | 16 | 3 | 1.1 | 1.1 |
| Divergence | pull request | 40 | 3 | 2 | 0.4 | 0.5 |
| Security | pull request | 40 | 2 | 1 | 0.3 | 0.4 |
| CodeQL (default setup) | each push and pull request | 61 | 0 | 1 | 0.9 | 1.0 |
| Release | push to `fork` | 16 | 0 | 1 | 0.5 | 0.5 |
| Progress pictures | push to `fork` | 15 | 11 | 1 | 0.1 | 0.5 |
| Packages Dry Run | push to `fork` | 1 | 0 | 3 | 40.3 | 40.3 |
| Windows Package | pull request | 1 | 0 | 2 | 19.5 | 19.5 |

So a merge into `fork` costs about 60 runner-minutes in 20 jobs (Pipeline 58, CodeQL, Release, Progress pictures).
A push to a pull request costs about 20 runner-minutes in 23 jobs at the median (Pipeline 17, PR text, Divergence,
Security, CodeQL). The mean is about 44, because some pull requests run everything. Two items dominate: the Pipeline run
of every merge, which is never cancelled, and Test impact on a pull request that changes `components.py`.

### Changes (made)

- **Pipeline on `fork`: one push runs, the newest waits, older waiting pushes are dropped.** All pushes to `fork` share
  one concurrency group, with `cancel-in-progress` off. A run that has started always finishes, so the caches and
  reports of `fork` stay current. A replay of the 58 pushes from 30 Nov to 12 Dec, using their real durations, drops
  22 of them. That saves about 22 × 58 = 1,280 runner-minutes, about 105 a day. The nightly and manual runs keep one
  group per commit, so a push cannot drop them. The release build is started by `release.yml`, not by this run.
- **Test impact runs on a pull request only when the collector or its workflow changes**, not when only
  `components.py` changes. Such a run measures every job: 40 jobs and 243 runner-minutes at the median. The pipeline's
  Plan step already checks the job list, and the nightly measures the new jobs.
- **Security runs on a pull request only when a manifest or a workflow changes** (`Cargo.lock`, `Cargo.toml`,
  `deny.toml`, `.github/workflows`, `.github/actions`). Dependency review has nothing to read in any other pull
  request. The daily advisories run is unchanged.
- Already in place and checked: a newer push to a pull request cancels its older Pipeline run (and since #1278 its
  PR text and Packages Dry Run runs too). Documentation-only and fork-owned non-steering changes (such as
  `.fork/catalogue/**`) skip the builds (the `changes` job). A pull request runs macOS and Windows only with the label
  `ci:all-os` or a platform change (`components.py` `other_platforms`).

### Proposals (owner's decision; not made)

- **CodeQL default setup on a schedule: made (owner's decision, 12 Dec).** `fork-codeql.yml` (language `actions`, the
  default suite, as default setup had) runs weekly, on a pull request or fork push that changes a workflow or local
  action, and by hand; default setup is turned off in the repository settings once the file is on fork. Saves about
  60 slot starts per 300 runs.
- **Merge queue** (ruleset: require merge queue on `fork`, group size 3 to 5, `Pipeline Complete` as the required check;
  `fork-ci.yml` already runs on `merge_group` and reads its base). One run tests a batch of pull requests, so their merges into
  `fork` share one push run. With the batching above, the saving over today is the queue's own run in place of the
  separate post-merge run. That is worth it only if more than about 3 pull requests merge per hour. It also needs
  `on: merge_group` in the PR text workflow, whose three checks are required. Not enabled.
- **PR text in one job.** Its three jobs are separate required checks (their names are in the ruleset). Merging them
  saves 2 slot starts per pull-request event, but needs the ruleset changed at the same time. Waits for the owner's
  ruleset change; until then the three jobs stay (each also runs on `merge_group`).

## Committed generated files and the merge with `fork` (2026-12-12)

A pull request's CI checks the merge of the pull request with the current `fork`. A committed file generated from
the whole tree is fresh on the branch and stale on that merge as soon as another pull request that changes its
inputs merges, and then every open pull request that carries it turns red in turn (#1309: "COMPONENT-CENSUS.md is
stale", fresh locally). Each generated file the pull-request checks compare, and what happens to it:

| File | Generated from | Stale from another pull request's merge? | Remedy |
| --- | --- | --- | --- |
| `docs/fork/COMPONENT-CENSUS.md` | field accesses in every file of `crates/` | yes, on any engine change | generated on `fork` after every push by the progress bot; pull requests run the tool into a scratch file and may not carry the file (made) |
| `docs/fork/EXTENDER-MOVE-INVENTORY.md` | source lines of every built-in extender crate | yes, on any change to an extender crate (several lanes at once) | the same: generated on `fork` by the progress bot; the pull-request step keeps the real rules (`--rules`: pinned ids, no direct access to a moved field) and drops the file comparison (made) |
| `docs/fork/coverage/*` | the nightly test results | no: already generated on `fork` and refused in pull requests | none needed |
| `docs/media/fork-progress*`, `docs/LEDGER.md` | the code and the pinned sources | no: already the progress bot's; "Progress counts" compares counts with the base's summary, not a committed copy | none needed |
| `scripts/fork/tests/fixtures/workspace-graph.json` | `cargo metadata --no-deps` (one sorted block per crate) | it conflicted: two pull requests that change one crate's manifest, or add crates side by side, both rewrote it (2 merges in 36 hours touched it) | generated on `fork` by the progress bot; not carried; the tests read the checkout's own graph when cargo is there |
| `.fork/capabilities.json` | the command tables (per-extender counts and name lists) | it conflicted: two changes to one extender's table meet on its count line (6 merges in 36 hours touched it) | generated on `fork` by the progress bot; not carried; "Progress counts" and `task catalogue` write the change's own copy before they count |
| `.fork/catalogue/ref/*`, pins | the pinned outside sources | no: inputs are pins, not other pull requests' code; two pin bumps conflict | none |
| `research/engine-map/frame_wiring.tsv` | frame-model's table (`frame_wiring_tsv_is_current`) | in principle; its inputs last changed in #282 | none now; move it to the bot if it starts changing |

The two reports moved to the progress bot run after every push to `fork` (job `count` of `fork-progress.yml`), and the Catalogue reports job no longer renders the census. Until the first push after this
change, `fork` holds the census of #972 (the nightly that was to regenerate it has not passed since).

## mbx through its action against rust-cache (2026-12-12, #1359): rejected

Trial: `jdx/mr-boxington-action` (pinned 3f106fb3) in place of `Swatinem/rust-cache` on two jobs, typed AI processes,
forms and the interface (Linux) and medium crates (Windows), each with a cache key of its own; every other job kept
rust-cache. The action saves Cargo's pruned `target/` keyed on a dependency digest, plus rustc's incremental state of
the workspace crates in a second entry, so it was expected to win when only a leaf crate changes. Seconds per job, read
from the step times of each run (`gh api .../runs/<id>/jobs`):

| Job | Cache | Run | Restore | Test step | Save | Job total |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| typed AI (Linux) | rust-cache | 49024584120 (push to `fork`) | 5 | 435 | 3 | 459 |
| typed AI (Linux) | mbx, cold | 49026151458 | 3 | 663 | 25 | 719 |
| typed AI (Linux) | mbx, warm (comment in a leaf crate) | 49027656555 | 28 | 635 | 24 | 716 |
| medium crates (Windows) | rust-cache | 48963183116 | 10 | 625 | 24 | 695 |
| medium crates (Windows) | mbx, cold | 49026151458 | - | 649 | 114 | 801 |
| medium crates (Windows) | mbx, warm (comment in a leaf crate) | 49027656555 | 68 | 797 | 174 | 1085 |

- mbx lost on both jobs, cold and warm: the warm run was 56 % (typed AI) and 56 % (medium crates) slower than
  rust-cache. A third run (a comment in `engine-core`) was not made: it only counts if the warm case had won somewhere.
- The warm run did not get a warm hit. A comment in `crates/engine/tests/fork_typed_ai.rs` and
  `crates/d3d9-replay/src/lib.rs` changed the action's dependency digest (typed AI `e82b7272` to `e8910bce`, medium
  crates `c6bb54aa` to `f77e7671`), so it restored run 1's entries through the prefix fallback, rebuilt, and saved a
  whole new set. On the Windows job, downloading and uploading the 2.6 GB set cost 242 s of the 1085.
- Size: one run saved 4.3 GB of entries for the two jobs (typed AI 636 MB + 1,147 MB incremental, medium crates
  809 MB + 1,693 MB incremental); after run 2 the pull request's scope held 8.6 GiB. rust-cache keeps one 307 MB
  `integration` entry for every typed job. Rolled out to all jobs, that would be several times the repository's 10 GB
  limit, and every pull request saves into its own scope.
- Decision: keep rust-cache. The trial wiring is reverted; its cache entries were deleted. Local builds keep mbx
  (the shared cache across worktrees is where it pays).

## Repository cache: one rust-cache set at a time (2026-12-12)

On 12 Dec the repository cache held 11.1 GB in 91 entries, over the 10 GB limit, so GitHub was evicting by least
recent use. Most rust-cache names had two or three entries: rust-cache ends its key with a hash of the toolchain and
of `Cargo.lock` plus the manifests (`v0-rust-<name>-<os>-a9cc5218-<hash>`), and #1346, #1340 and #1355 each changed a
manifest, so each push to `fork` after them saved a full new set (about 5 GB, hashes `1c211946`, `0b89195a`,
`a7c7a790`) next to the older ones. No run restores an older set: the exact key misses and the prefix fallback takes
the newest entry. The old sets only pushed out entries still in use (the Windows ones, which are restored least often).

Made: `fork-cache-prune.yml` runs after every Pipeline run of `fork` (and by hand), lists the `v0-rust-` entries of
`refs/heads/fork` and deletes all but the newest per name (the key without its last two parts). It checks out nothing
and runs no code of the repository (`actions: write` only; zizmor's `dangerous-triggers` is ignored for that file with
the reason in `.github/zizmor.yml`). On the list of the evening of 12 Dec it would delete 5 entries (791 MB); before
GitHub's own eviction it was about 5 GB.

## Coverage baseline: carried from the nightly, not measured again (2026-12-13)

Source: every job of the pull-request Pipeline runs 49025370845, 49025054077, 49019075629, 49018993808 and 49013575687 (all
reach the engine) and the smaller 49027378103 and 49029904384, plus the push run 49028315176, read with
`gh api .../runs/<id>/jobs` and the run logs (compile seconds = the `compile:` log groups of `run-component.sh`).

Runner seconds of run 49025370845 (11 546 in all, 20 min wall):

| Jobs | Runner s | Build s | Test s |
| --- | ---: | ---: | ---: |
| integration (9 jobs: typed families, host) | 4396 | about 2200 | about 2300 |
| Coverage measure (25 jobs) | 3188 | (instrumented build and run in one step) | |
| other component jobs | 2989 | engine parts 572 | engine parts 234 |
| Clippy (whole workspace) | 298 | 273 | |
| everything else (format, checks, plan, hygiene) | about 680 | | |

Which job ends the run (seconds after the run was created):

| Run | Last build job ends | Coverage report ends | Run ends | Baseline step, all jobs (runner s) | Share of the run |
| --- | ---: | ---: | ---: | ---: | ---: |
| 49025370845 | 878 | 1178 | 1196 | 1268 | 11 % |
| 49025054077 | 885 | 1114 | 1133 | 1182 | 11 % |
| 49019075629 | 788 | 1121 | 1151 | 1204 | 12 % |
| 49018993808 | 1322 | 1300 | 1337 | 1069 | 10 % |
| 49013575687 | 790 | 1142 | 1161 | 1143 | 11 % |

The coverage jobs run three at a time and end the run in four of the five. Half of each coverage job was the step
`Baseline`: with no nightly run on the exact merge base (`fork` takes about 100 commits a day, the nightly measures one),
every job checked out the merge base and ran `cargo llvm-cov` on it again. Only 1 of 8 such runs found a nightly on its
merge base (49017634609, 44 s). The repeated compile of the engine closure in the integration jobs (about 2200 s) is
larger but not avoidable this way: the shared test archive was measured slower (docs/fork/CI.md, "Compile once, run sharded").

**Change.** A component's base is the nightly lcov on the merge base, or the nightly lcov on an ancestor when no commit
between them reaches the component (`components.py`'s own selection, run in a checkout of the merge base), or not
measured (no delta for that component). The label `ci:coverage-base` measures the merge base as before. The gate is
unchanged: it reads only the pull request's coverage of its changed lines, and it enforces whenever a nightly exists.

**Expected, from the same jobs** (a three-lane replay of the coverage jobs with the Baseline step at 5 s):

| Run | Coverage lane, now (replay) | Without the re-measure | Run ends, now | Run ends, after (max of build and coverage, +30 s) | Runner s saved |
| --- | ---: | ---: | ---: | ---: | ---: |
| 49025370845 | 1143 | 724 | 1196 | about 910 | 1143 |
| 49025054077 | 1072 | 695 | 1133 | about 915 | 1057 |
| 49019075629 | 1073 | 690 | 1151 | about 820 | 1084 |
| 49018993808 | 1029 | 665 | 1337 | 1337 (build-bound) | 949 |
| 49013575687 | 1103 | 757 | 1161 | about 820 | 1023 |

So an engine pull request run uses about 1000 to 1150 runner seconds less (10 to 12 %) and ends 4 to 5 minutes earlier
(about 19.5 to about 14.5 min); the slowest build job (`engine parts`, about 830 s) is the end of the run again.

## Coverage: the small components in one job (2026-12-13)

Source: the jobs of the nightly coverage run 49013181819 (12 Dec, 24 measure jobs, 3720 runner s) and of the engine
pull-request run 49025370845 (25 measure jobs), read with `gh api .../runs/<id>/jobs`; per job the step that measures
(`Measure this commit`), the step `Baseline`, and the rest (checkout, toolchain, cache, `cargo-llvm-cov`, upload).

| Run | Components measured in at most 60 s | Their jobs (runner s) | Measuring | Baseline | Everything else |
| --- | ---: | ---: | ---: | ---: | ---: |
| 49013181819 (nightly) | 18 | 1602 | 189 | 0 | 1413 (30 to 91 s a job) |
| 49025370845 (pull request, before #1368) | 19 | 906 | 111 | 222 | 573 (23 to 65 s a job) |

So these components measured for 1 to 48 s each and paid 5 to 8 times that to start a job; behind `max-parallel: 3`
the last of them started up to 1003 s after the run. In the nightly most of the start was `cargo install
cargo-llvm-cov` (33 to 55 s in 21 of the 24 jobs: the restored caches did not hold the binary).

**Change.** The components whose measuring took at most 60 s in the nightly (`.fork/coverage-jobs.toml`: 19 today,
`window-layer` excepted because of its display) share the job `Coverage: small components`, which measures them one
after the other and uploads one `cov-<component>` artifact each (docs/fork/COVERAGE.md, "Jobs"). The jobs start
longest first.

**Expected, from the same jobs** (one start instead of 18 or 19, the measuring unchanged):

| Run | Before (runner s) | After, expected | Saved |
| --- | ---: | ---: | ---: |
| nightly (18 jobs, 1602 s) | 1602 | about 190 + 90 = 280 | about 1300 |
| engine pull request (19 jobs, 906 s; 684 s without the old Baseline step) | 684 | about 110 + 60 = 170 | about 500 |

The shared job has a new cache (`cov-small-Linux`), which only a run on `fork` saves: until the first nightly after
the merge it starts cold (it installs `cargo-llvm-cov` and builds every dependency).

## Debug information of local builds is set in the repository (2026-12-13)

`mbx explain` showed that builds of this repository on one machine did not share cache entries: sessions that
exported `CARGO_PROFILE_DEV_DEBUG=line-tables-only` and `CARGO_PROFILE_TEST_DEBUG=line-tables-only` passed rustc
`-C debuginfo=line-tables-only`, every other build of the same sources the dev profile's full `-C debuginfo=2`, so
each compiled everything for itself. `.cargo/config.toml` (fork-owned) now has `[profile.dev] debug =
"line-tables-only"`: every build gets the same flag without an environment variable. Upstream's `Cargo.toml` sets no
debug level for dev or test.

Checked with Cargo 1.100.1 on a one-crate workspace (`cargo test --no-run -v`, the `-C debuginfo` of the rustc lines):

| `.cargo/config.toml` | Environment | Test build |
| --- | --- | --- |
| `[profile.dev]` only | none | `line-tables-only` (the test profile inherits dev) |
| `[profile.dev]` only | `CARGO_PROFILE_DEV_DEBUG=0` (every CI workflow) | none, as before |
| `[profile.dev]` and `[profile.test]` | `CARGO_PROFILE_DEV_DEBUG=0` | `line-tables-only`: CI would build with debug information again |

So only `[profile.dev]` is set: CI is unchanged (seven workflow files, upstream's `ci.yml` among them, set only the
dev variable) and local test builds get the same flag the two variables gave. Nothing reads the full information:
CI builds and tests with none, `cargo llvm-cov` adds its own instrumentation flags and needs no debug information,
and a panic message's file and line come from the compiled-in location, not from debug information. A backtrace
keeps file and line. What is lost locally is variables in a debugger: `CARGO_PROFILE_DEV_DEBUG=full` for that session.
