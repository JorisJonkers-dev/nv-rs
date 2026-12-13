# The fork's CI: one job per engine component

Upstream's gate (`.github/workflows/ci.yml`) is one Windows job that compiles and tests the whole workspace one
step after another: about 2.5 hours. Nearly all of it is one crate: the `engine` crate's `typed_*` differential
tests are 93 % of the test time (7,032 of 7,569 s in upstream's log). The fork's pipeline therefore verifies the
same things as **components**: a coherent area of the engine, with its own tests, built without compiling the
rest of the workspace.

The crate layout and every `Cargo.toml` are upstream's and stay untouched. The map of which crates form which
component is fork-owned: [`.fork/components.toml`](../../.fork/components.toml). [`scripts/fork/components.py`](../../scripts/fork/components.py)
checks it against `cargo metadata` and turns it into the job matrix of [`fork-build.yml`](../../.github/workflows/fork-build.yml).

## Before a push

`task preflight` (or `python3 -I scripts/fork/preflight.py`) runs every check of the Pipeline and PR text workflows
that compiles nothing or only a small tool, against the branch's change from `origin/fork`, and prints one line per
check: PASS, SKIP (the change does not reach it, or a tool is missing) or FAIL with the command that fixes it and the
end of its output. It exits 1 when one fails. A failure here is a failure in CI, found in seconds instead of a
20-minute round trip.

| Check | Stands for (CI) | Runs when |
| --- | --- | --- |
| `commits` | PR text: Conventional Commit title and commits (the commit-msg hook's rule) | always |
| `attribution` | Hygiene: Agent Attribution Guard; PR text's title check (the shared workflows' scripts at the pinned commit) | always (needs the network once) |
| `verify-sync` | Verify sync (`scripts/fork/verify-sync.sh`; fetches `origin/main` when missing) | always |
| `components` | Build / Plan components (`components.py check`) | always |
| `fmt` | Build / Format and Clippy, step Format (`rustfmt --check` on the changed files of the workspace's members; `cargo fmt --all -- --check` with `--all` or a formatter setting change) | a Rust file changed |
| `data-gates`, `integrity`, `public-text`, `inventory` | Repository checks: `check_data_gates.py`, `private_integrity.py --check`, `public_text.py`, `extender_move_inventory.py --check` | always (kept when their inputs passed) |
| `self-tests` | Repository checks: Script self-tests (the scripts' own self-tests, then the test files the change reaches: a changed test, the test of a changed script, a test naming a changed file; one process each, in parallel) | a change under `scripts/`, `.fork/`, `.github/` or a Cargo file |
| `agents-md` | Hygiene: AGENTS.md Lint (report mode in CI, so a dead path is found only here) | always |
| `coverage-reports` | Progress counts: `docs/fork/coverage/` is not in the change | always |
| `workflows` | Repository checks: Workflows (`task lint:actions`) | a workflow or shell script changed |
| `secrets` | Repository checks: Secrets (gitleaks on the branch's commits) | always |
| `deny` | Repository checks: Dependencies (licences, bans and sources block everywhere; advisories block the nightly, pushes and a pull request that changes a Cargo file or `deny.toml`, and are a warning annotation on other pull requests) | a Cargo file or `deny.toml` changed |
| `hygiene-test` | the `repo-checks` component (`nvinspect` `repo_hygiene`) | always (cargo; kept when its inputs passed) |
| `census` | Repository checks: Component census | the census tool or its report changed (cargo) |
| `capabilities` | the capabilities generator runs and its output is a file of the schema (the file itself is the bot's) | always (cargo) |
| `layout` | Layout window test | a layout constant of `mem.rs` changed (cargo) |
| `progress` | Progress counts: the counts and `catalogue --check` (tally too when installed) | the catalogue, ledger, engine map or progress tool changed (cargo; minutes) |

The checks without cargo run in parallel; the cargo ones run one after another beside them. `--quick` leaves the cargo
ones out, `--all` runs every check whatever the change reaches (the progress check takes minutes), `--only NAME` runs one,
`--title "..."` checks the pull request's title (default: the first commit's subject), `--list` lists them. Each line gives the check's seconds. A check with known inputs (the file
checks, the hygiene test, the AGENTS.md lint) keeps its pass under a hash of those inputs (git's blob ids of the
committed and staged files, the bytes of uncommitted ones, untracked files for the hygiene test, and the script itself):
the same inputs pass again at once, `cached` on its line; `--no-cache` runs everything.

A pull request whose CI failed: `python3 -I scripts/fork/preflight.py --pr <number>` lists its failing checks, the
preflight check that runs each (or what to run for a check preflight does not cover: a component's tests, clippy, the
description's lines) and the command that runs them. The ledger's
rewrite of `docs/LEDGER.md` is undone; the pinned sources and the shared scripts are kept in
`$XDG_CACHE_HOME/nv-rs/preflight`. Not covered: the builds and tests of the components, clippy, the description's
`Upstream:` and `Progress-Drop:` lines (pr-text.yml).

## The component map

| Layer | Component | Crates | What it verifies | Runs on |
| ---: | --- | ---: | --- | --- |
| 0 | `core` | 3 | memory model, Engine, exe mapping, CRT, typed re-implementations, frame model | Windows (and a Linux twin) |
| 0 | `formats` | 7 | plugins, archives, saves, Bink, MP3, Vorbis, D3DX textures (also the software-truncation path) | both |
| 0 | `repo-checks` | 1 | what must never be committed (`nvinspect`); runs on every pull request that builds | both |
| 0 | `launcher-and-ledger` | 0 (own workspaces) | Play.exe with Settings.cmd, the typed-marker ledger | Windows |
| 1 | `engine-base` | 4 | Gamebryo, Havok, SpeedTree, the Bethesda units | both |
| 0 | `game-profile` | 1 | nv-rs's sections of Fallout.ini and the play lines of FalloutPrefs.ini (Play.exe and the first start off Windows) | both |
| 1 | `facade` | 1 | the typed in-process facade a linking program depends on (readers re-exported, save summary, capabilities, version) | both |
| 1 | `play` | 1 | the play-mode entry point of the engine (the viewer's loop behind `play_main`, the stop file, the exit codes, the drift guard on the viewer's dependencies); builds the whole engine closure | both |
| 0 | `fomod` | 1 | FOMOD installers read and the files they plan | both |
| 0 | `mod-archive` | 1 | zip and 7z archives of mods listed and unpacked into a folder | both |
| 0 | `mod-install` | 1 | the port's mods folders and the game folder "Play with mods" plays from | both |
| 0 | `mod-chooser` | 1 | the mod installer's text front end: lists, asks the FOMOD questions, unpacks into the mod installs folder | both |
| 1 | `rendering` | 4 | the Direct3D 9 call stream and the wgpu backend, the shader compiler seam, the replay-bench | Windows (and a Linux twin) |
| 1 | `scripting` | 7 | xNVSE and JIP LN NVSE commands, and the other built-in plugins | both, Windows required (the `tan` and `tanh` cases of the recorded math results) |
| 2 | `fallout-world` | 4 | forms, cells, land, sky, FaceGen | both |
| 2 | `platform` | 1 | window, Direct3D 9 / D3DX entry points, input, sound, loader | Windows |
| 3 | `fallout-gameplay` | 4 | scripts, quests, magic, pathfinding, AI | both |
| 4 | `fallout-front` | 4 | menus, dialogue, main loop, audio, unplaced runs | both |
| 5 | `integration` | 4 | the assembled engine: six jobs and a Windows aggregator, see below | Linux |

`python3 -I scripts/fork/components.py graph` prints the same table with each component's closure (what
`cargo test -p` compiles) and an estimate of its compile cost; the `Plan components` job puts it in the run summary.

**`integration`** holds the engine crate, which links all 19 engine crates, and is split inside the component along
the typed families (the test files of `crates/engine/tests` already mirror `engine-typed`'s modules; the jobs group
families by subject, not by size): typed shader; draw, render, lights, particles and the scene queries (culling,
dispatch, collision); geometry, pathing and animation; runtime (crt, process, lock-free, leaves, the AI queries,
FaceGen, saves); the AI processes and the forms; the interface binary in two shards; typed Havok with the engine
crate's own tests (its lib tests and `par_render` and the rest); and one Windows aggregator (`host`, `play-patch`,
`nv-viewer`, the doctests, and the engine tests that stay on Windows). `components.py check` fails when a file
in `crates/engine/tests` is in no job, so a new upstream test file cannot be lost; one job per crate may say `unlisted_tests = ["engine"]` (the Havok job does), and then every file no job names runs there, so a pull request that adds a test file adds no line to the map (`check` lists them as a warning; name a file in another job to move it). A file that upstream is about to add can be listed first under the job's `optional_tests` (`"engine/name"`): it is run once the file exists and ignored until then, which lets the map be fixed on `fork` before the replay that brings the file. `check` fails on an entry that could never run: one that is not `"crate/test"`, names a crate the workspace does not have, or names a crate no command of the job runs with a `--test` list. It also fails on a name in `.fork/linux-skip.txt` that matches no test (read from the sources: a function, a module or a file of a workspace crate for each `::` part of the name), so a renamed test does not leave a line that skips nothing.

The three `fallout-*` components have the same large test closure (18 crates) because every fallout crate
dev-depends on every other (upstream's "Phase A"). That is a property of upstream's crates, not of the map; when upstream
finishes "Phase B" the closures shrink without any change here.

## What a job does

A job is named after its component: `Component: fallout-world (Windows)`, `Component: integration / typed shader family
(Windows)`, `Component: core (Linux, informational)`. It runs what `cargo test --locked -p <crates>` runs, so cargo builds
only the closure, in steps: the unit tests first (`-p <crates with a library> --lib --bins`), then the integration test
binaries and the examples' build of the crates that have them (`--test '*'`, `--examples`), then the doctests (`--doc`)
(`components.py` `crate_commands`). The unit tests' result is in the log before any integration binary of the component
is compiled, and the unit and integration compile times are numbers of their own. A component with `[[component.job]]` entries
runs its jobs' commands as written. Because `-p` unifies only the selected packages' features, `components.py` adds `--features crate/feature` for
every feature some other workspace member switches on (today `engine-core/test-support`, which `engine-core`'s
`tests/typed_seam.rs` needs); this keeps the tests of a component equal to what `cargo test --workspace` runs.
[`run-component.sh`](../../scripts/fork/run-component.sh) builds first (`--no-run`, so compile time is its own number), groups the
log (`::group::` per compile and per test binary), annotates failed tests, and writes its timings to `$RUNNER_TEMP`
(not into the checkout: `nvinspect`'s hygiene test reads every file git does not ignore).

Where a component runs: Windows is authoritative (upstream's gate). A component marked `runs_on = "both"` also gets a
Linux twin that is **informational** (it cannot fail the run) until every crate of the component is in
[`.fork/linux-ok.txt`](../../.fork/linux-ok.txt); then the component runs on Linux only, required, and its Windows job goes away,
unless the component says `windows = "required"` (it holds `cfg(windows)` code). A component without crates (only `commands`) that says `linux = "required"` has a required Linux job and no Windows job: `native-saves` (the save test of the native build, `crates/host/tests/linux_saves.rs`). `Linux probe` lists which crates build on Linux; promote its
artifact to `linux-ok.txt` once the twins pass.

## Adding or moving a crate

A new workspace crate that `.fork/components.toml` does not list **fails the `Plan components` job** (and the unit
tests), unless a `[[rule]]` claims it (`engine-fallout-*` goes to `fallout-front`, `d3d9-*` to `rendering`,
`engine-*` to `engine-base`); a rule-claimed crate is tested, with a warning annotation asking for an entry. To add one:
put the crate name in the `crates` of the component it belongs to, and check that the component's `requires` cover the crate's
dependencies (the check says exactly which are missing). A crate in two components, an unknown component, a cycle in
`requires` and a dependency that no required component provides are errors. Locally: `task components`, or
`python3 -I scripts/fork/components.py check`.

## Which components run

- **The nightly schedule (03:17 UTC) and a manual run:** every component, every OS, the macOS and Linux tagged-engine tests, and
  "Catalogue results" with the report commit. This is the only full run of `fork`. When it fails, the job "Nightly failure
  issue" opens one issue labelled `nightly-failure` (or comments on the open one).
- **Push to `fork`:** the same selection as a pull request (the changed files between the push's `before` and its head), on
  Linux only, as a pull request. A push with no usable base runs every component, on Linux. The catalogue, the tagged-engine tests and the
  report commit are nightly only, because they need every test log.
- **Pull request (and push):** a change of only documentation or fork-owned files outside `crates/` skips the build (the
  `changes` job, `scripts/fork/changed_files.py`); every file under `crates/` counts, fork-owned crates and test files
  included (#1326's moved fork tests were never compiled on their pull request before). Otherwise a
  component runs when a crate of its **test closure** changed (the crates, their dev-dependencies and all their normal
  dependencies), or one of its `paths` (the launcher and ledger also own `distribution/`); `pr = "always"` components
  (`repo-checks`) always run. Changes to `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.cargo/`, a vendored crate's
  users (`vendor/wgpu-hal` reaches the crates that use `wgpu`) or a file that steers the build (`.fork/components.toml`,
  `fork-build.yml` and the scripts it runs) run everything; a file outside every crate and every ignored area runs
  everything too, never nothing.
- **Which OS a run tests on (nv-rs#1242):** Linux is the gate and runs the suite, on every pull request and push. Windows and
  macOS run only when asked for: the nightly schedule, a manual run, or a pull request that carries the label `ci:all-os` as its
  run starts (a label added afterwards counts from the next push; adding it does not start a run). A pull request or a push
  that changes platform code (`d3d9-*`, `engine-platform`, `fork-window`, a `cfg` on `windows` or `macos`) still runs Linux
  only: add the label when the change needs Windows or macOS before it merges. The rule is `components.py other_platforms`,
  and `fork-ci.yml`'s `changes` job applies the same rule to the macOS job. The Windows-only components (`integration`'s
  aggregator, `launcher-and-ledger`) are then tested in the nightly; a Linux twin that is informational still runs on Linux.
  The platform jobs repeat the Linux suite, take long and wait for runners (macOS runners can stay unassigned until the job
  is cancelled), so no change waits on them.
- **A changed test file selects its own job:** a file `crates/<crate>/tests/<name>.rs` that a component job lists with
  `--test <name>` reaches that job only (the mapping is `.fork/components.toml`, the same one the coverage plan reads); a
  change to the crate's source or to a dependency reaches every job that links it.
- **The typed jobs run on Linux only (nv-rs#1242):** the `integration` component is `runs_on = "both"` with no
  `windows` attribute: its typed Diff jobs run on Linux on every pull request and push, because a Diff test compares two Rust
  implementations and needs no Windows. There are no Windows twins; the one `os = "windows"` job (the aggregator: host
  and Play, the doctests, the two engine tests that drive `engine-platform`, the eight tagged engine files) is the
  component's only Windows job and runs in the nightly, a manual run and with the label `ci:all-os`. The tests of the program crates
  (`host`, `play-patch`, `nv-viewer`, `fork-scene-run`) also run on Linux in a job of their own on every pull request that
  reaches them: before, only the aggregator ran them, so a host test that fails on every system reached `fork` unseen
  (#1264, found by the nightly). Move a family back
  to Windows only by naming `os = "windows"` on its job and listing why here: none is known.
- **Small components share a Windows job:** a component with `group = "..."` in `.fork/components.toml` runs in the group's one
  Windows job (`Component: small crates (Windows)`, `Component: medium crates (Windows)`), only the members the change reaches,
  one after the other: a Windows job costs about 50 s before its first test. Linux jobs stay one per component.
- **Components of one closure share a Linux job:** a component with `linux_group = "..."` runs in its group's one required
  Linux job, only the members the change reaches, one after the other, so the members after the first reuse the first
  one's compile instead of compiling the same closure in a job of their own. `engine parts` holds `engine-base` and the
  three `fallout-*` components (the fallout crates dev-depend on each other, so each compiled the same 18 crates for
  about 200 s before 47 to 56 s of tests); `engine programs` holds `facade`, `play` and `native-saves` (each compiled
  the engine and `host` for 159 to 167 s). An informational twin, a split job and a shard keep their own job.
- **Slots and wall time:** the component matrix runs at most 16 jobs of a run at a time (`max-parallel`), the coverage matrix 3, and the
  long typed jobs start first. A new commit on a pull request cancels the run still going (`concurrency` of `fork-ci.yml`), which
  frees its runners. `typed_interface` (once two shards) runs whole in the AI job: its tests take under 3 minutes.
- The Linux probe runs in the schedule and manual runs only. "Repository checks" also runs the `nvinspect`
  hygiene test, so it runs when the builds are skipped.
- Measured on the last 300 upstream commits (simulation of the rule): 253 of 283 code commits reach the five slow typed
  jobs, because `engine` depends on nearly everything. So "affected only" helps the other 11 % and the small components; the slow
  path is shortened by the split, not by selection.

## One test binary per typed job

Each typed job runs one fork-owned aggregate test target, `crates/engine/tests/fork_typed_<job>.rs`, that compiles the job's
upstream `typed_*.rs` files as modules (`#[path = "typed_x.rs"] mod typed_x;`), instead of one test binary per file. The
upstream files are not changed. A binary per file linked the engine once per file and ran the files one after another,
each in a process of its own; the aggregate links once and runs all its tests in one libtest pool.

- **Measured locally** (the 23 files of the first native-code job, mbx, Apple M-series): 23 binaries build in 58 s wall
  (482 s of unit time) and their tests run in 236 s wall (37.5 s of libtest time, the rest is the start of 23 processes);
  the aggregate builds in 21 s and its 799 tests run in 13 s.
- **What stays a binary of its own:** a file that names `crate::` (12 files, among them typed_geometry, typed_pathing,
  typed_trees, typed_magic): inside an aggregate, `crate` is the aggregate, not the file; and typed_lockfree, which runs
  one of its tests again in a child process by its exact name (`forms::race_child`); and the files the coverage catalogue
  tags (`.fork/catalogue/covers.d`), whose results `tally ingest --libtest` reads by file and test name. The non-typed engine tests stay
  binaries too (several test process-wide publication and pools), and so do typed_shader, typed_interface (sharded) and
  typed_havok, each alone in its job.
- **Test names** gain the file as prefix (`typed_crt::stat::...`); `.fork/linux-skip.txt` matches by substring, so its
  entries still apply. `components.py` reads an aggregate's modules: the coverage check counts them as in the job, a change
  to one of the files reaches the job that runs its aggregate, and the timings of `.fork/test-timings.json` still add up per
  job. A file in two aggregates fails the check. The test-impact map learns the aggregate binaries at the next nightly; until
  then their jobs select by crate.
- **A new upstream typed file** lands in a job as a binary of its own (the check names the missing file); add it to the
  job's aggregate when it does not name `crate::`.

## Compile once, run sharded

**Opt-in (`archive = true` on a component), and off for `integration`.** Measured on the typed jobs (run 46066259144 against
46059551659): the engine tests compile in about 4 to 6 minutes, but the archive of 46 binaries was 16.9 GB (each links the
engine): upload 192 s, then 94 to 151 s of download in each of the 20 jobs. The phase took 27 min instead of 19.5 and
used 199 runner minutes instead of 169. Stripping symbols and running in place did not change the download enough (a second run,
119 s download). Turn it on for a component whose compile is much longer than moving its binaries.

The jobs of a component with `archive = true` that run `-p <one crate> --test ...` commands with the same `--config` (the typed Diff jobs of
`integration`: 20 of them, each of which used to compile the engine closure for about 8 minutes) share one build:

- `scripts/fork/components.py matrix` gives the matrix entries an `archive` id and lists the builds (`builds`). A group is the
  jobs of one component, OS, crate and `config`; a group of one job compiles for itself.
- The `archive` job (`Build: integration engine tests (Ubuntu|Windows)`) runs `scripts/fork/test_archive.py build`: one
  `cargo test --no-run` for the union of the group's test binaries, with the group's `--config`, and uploads every
  executable (test binaries and binaries, at their workspace paths) with `archive.json` as the artifact `archive-<id>`
  (retention one day, compression level 1).
- The `partition` jobs download it and `run-component.sh` (`ARCHIVE` set)
  runs each `--test` binary in place from the downloaded folder, from its package folder as cargo does, with the log format of `cargo test`: the job summary,
  the test logs and the catalogue read the same lines. No partition job compiles. `SHARD=i/n` splits the tests of all of a
  job's binaries together, so a sharded job may name several `--test` binaries (`check_jobs` only requires that it be an
  archivable job: one crate, only `--test` runs).
- The binaries run where they were built: the same runner image and checkout path (`env!("CARGO_MANIFEST_DIR")` is absolute).
- `scripts/fork/tagged-engine-tests.sh` (macOS and Linux tagged engine tests) builds with the same `test_archive.py`.
- A job that cannot be archived (`--lib`, `--doc`, several crates: the aggregator) compiles for itself, as a `component` job.
- The archive job's rust-cache key is `engine-closure-<os>`, not the component's, so every group of the engine closure
  restores the same crates.io dependencies.

`Format and Clippy (whole workspace)` runs on Linux (docs/fork/LINUX.md: green): its first step is `cargo fmt --all -- --check`, which was a job of its own until 13 Dec 2026 (a 72 s job for a 47 s check, run 49025370845; nv-rs#1065); it fails the job with its own error annotation, and the clippy step still runs after it. `Clippy (Windows crates)` lints only the crates of the
components that stay `windows = "required"` (`components.py windows-crates`), and runs when the run has Windows jobs.

## Test impact

"If a file did not change, skip its tests." A nightly map says which source files each job's tests execute; a pull request
runs a job only when a changed file is one of them.

- **The map** (`.github/workflows/fork-test-impact.yml`, 04:37 UTC, also a manual run and a pull request that changes the
  collector): `components.py impact-plan` lists one job per component job (a sharded job is one entry per shard, whose files merge unions back into one entry for the job; the aggregator and the jobs
  that need the Nix shell, a display or a sound server are not measured). Each runs on Linux under `cargo llvm-cov`, one test
  binary at a time (`scripts/fork/test_impact.py collect`, with the Linux skips of `.fork/linux-skip.txt`), and keeps the
  repository files with a line hit. `merge` writes `test-impact.json` (the artifact `test-impact`): the files each job and
  binary execute, every tracked `.rs` file (`known`), the hashes of `Cargo.lock` and `components.toml`, and the jobs it left out
  (a binary failed or gave no coverage, or a shard of the job is missing): those are selected by crate, as before.
- **Using it:** the `Plan components` step downloads the map of the last successful run on `fork`
  (`actions: read`; `gh run download`) and passes `--impact` to `components.py matrix`. A changed `.rs` file the map knows
  selects the jobs whose set holds it; the rest of the changed files select by crate as before. A job's set is the union of
  the files of the test binaries it runs now, as the map recorded them under whichever job measured them: a binary moved to
  another job, or a renamed job, keeps selecting by the map; a job with a binary the map has not measured selects by crate.
- **Fallbacks, all of which run by crate or everything:** no map or an unreadable one, a map of another format version, a map
  older than 3 days, a map whose commit this commit does not descend from; a new file (not in `known`), a deleted or renamed
  one, a file no job executed (types and constants only, a `cfg` the Linux build leaves out), a build script, a file with a
  macro; a Cargo or toolchain change (everything); the label `ci:all-tests` (everything). The plan summary says whether
  the map was used and why not.
- **A file with a `cfg` on `windows`, `unix`, `macos` or `target_*`** selects the Linux jobs by the map and the Windows and
  macOS jobs by crate. The map is measured on Linux: it holds what the Linux build compiles and runs of the file, and what
  the `cfg` leaves out of that build cannot change a Linux test.
- **Test files** keep selecting their own job by name; a changed non-Rust file selects by crate.
- **Replay:** `python3 scripts/fork/test_impact.py replay --map test-impact.json --prs 25` runs the last merged pull
  requests through both selections and prints jobs, peak concurrency and modelled wall time and runner minutes of each.

Engine-typed modules with no unit tests in the module itself (their tests are the `engine` crate's Diff tests), by size and
git churn (`git log --format= --name-only -- crates/engine-typed/src/<module>`, counting file changes): `extra_data`
(10,551 lines, 32), `geometry` (4,231, 23), `process` (3,624, 16), `lockfree` (3,551, 34), `pathing` (3,359, 19).
They are where a unit test would let the map skip a Diff job.

## Generated reports

Five kinds of committed files are generated, not edited by hand, and pull requests do not carry them:

- the coverage catalogue reports under `docs/fork/coverage/`, rendered from the test results of the nightly run;
- the component census (`docs/fork/COMPONENT-CENSUS.md`, written by `research/component-census`), which counts field
  accesses in every file of `crates/`;
- the extender move inventory (`docs/fork/EXTENDER-MOVE-INVENTORY.md`, written by
  `scripts/fork/extender_move_inventory.py`), which names a source line in every built-in extender crate;
- the capabilities file (`.fork/capabilities.json`, written by `scripts/fork/release-files` from the extenders' command
  tables): every pull request that adds a command rewrote the same count lines, so two open ones conflicted;
- the stored workspace graph of the scripts' tests (`scripts/fork/tests/fixtures/workspace-graph.json`), which two
  pull requests that each add a crate or a dependency both rewrote.

The census and the inventory read all of `crates/`, so a committed copy goes stale as soon as another pull request
merges: a pull request's CI checks the merge with the current `fork`, and a report that matched the branch no longer
matches that merge (#965, #1309). So:

- **After every push to `fork`,** the progress bot (`fork-progress.yml`, job `count`) regenerates the census, the
  inventory, the capabilities file and the stored graph with the progress pictures and the ledger, and job `commit` commits whichever changed as
  raul-progress-bot with `chore(progress): update the progress pictures, the function ledger and the generated
  reports [skip ci]`.
- **In the nightly run,** "Catalogue results" renders the coverage reports in a clean worktree of the tested commit;
  after `Pipeline Complete` passes, "Catalogue reports" commits them with
  `chore(catalogue): update the generated reports [skip ci]`. Each bot accepts the other's files between its tested
  commit and the branch head.
- **On a pull request,** "Repository checks" runs the census tool's tests; when the pull request changes
  `research/component-census/` it also runs the tool, into a scratch file. The inventory step runs
  `extender_move_inventory.py --rules`: the pinned opcode bases and co-save ids, and no direct access to a moved
  field. Neither compares a committed report. The step "Generated reports are not carried" fails a pull request whose
  own changes (from where it left `fork` to its head) touch the census, the inventory, the capabilities file or the
  stored graph, and "Progress counts" fails
  one that touches `docs/fork/coverage/`. The fix: `git checkout origin/fork -- <file>`. Preflight runs the same
  checks.

## What is measured and what is estimated

Measured (read from logs and the API): upstream's single job, 147 minutes, of which 117 minutes are the engine
crate's tests (upstream run 43417602878, warm cache); the fork's old cold jobs (every job except `engine` 1 to 10
minutes); the engine closure compiles in 495 s cold; per test binary seconds and test counts in [`.fork/test-timings.json`](../../.fork/test-timings.json)
(the fork's nightly run 48858624853 on Linux, read as TEST-REDESIGN.md section 10 says).

Estimated, labelled as such wherever it appears: the compile seconds of `graph` (a model: about 4.6 s per 100 k lines of
library, 18 s per 100 k lines under test, fitted to the cold runs), the critical path before a run has measured it, and
every number for Linux. The shader job (2,446 s of tests) bounds the new layout at about 41 minutes
of tests plus the engine compile (about 8 minutes) plus setup (under 1 minute), times 1.0 to 1.3 for the runner. After a run, the
pipeline summary replaces the estimate with the measured number.

What remains unmeasured on purpose: whether `opt-level` 1 or 2 for `engine-core` and `engine-typed` makes the typed tests several times faster,
the linker, `target/` sizes and the Linux test results. `fork-ci-measure.yml` of the study answers them in one manual run; it is not
part of the pipeline.

## Reading a run

- **`Plan components`** (top of the run summary): why these components run, which are "not affected", and the graph.
- **Each component job's summary:** test binaries, passed, failed, ignored, measured compile minutes, measured test
  minutes and the sum of libtest's own times, the failed tests and the slowest binaries. Failed tests are also annotations.
  A failing binary's group is closed at its `failures:` section, so the panic message is visible.
- **`Format and Clippy (whole workspace)`, step Clippy:** one line per diagnostic in a group, the first ten as annotations, a count per lint
  in the summary.
- **`Pipeline Complete`:** the only required check. It passes when every needed job passed (a skipped job fails, except
  the two pull-request-only jobs and the build when only documentation changed). Its summary lists each component's
  result, the longest job of the component and the duration, then every job with queue and run time, the job that finished
  last (the critical path of this run) and the failed steps. A Linux twin that failed is shown as "failed (informational)".
  A title or description edit does not start this workflow at all (see below), so only the run of the commits ever
  creates a `Pipeline Complete` check run.
- **Title and description checks (`pr-text.yml`, workflow "PR text"):** run on opened, edited, synchronize and
  reopened, in about a minute (the progress check builds a small tool), and wait for nothing. One job, `PR text`,
  makes the three checks, each a step under its own name that runs whatever the others found and fails only on its
  own rule: `PR title is a Conventional Commit` (the title and the description are conventional and credit no coding
  agent), `Upstream trailer in description` (a replay pull request ends its description with the newest
  `Upstream-Commit:` or `Upstream-Late-Commit:` line, `scripts/fork/sync_trailer.py`) and `Progress-Drop in
  description` (a count that goes down needs a `Progress-Drop: <reason>` line). `PR text` is the check the ruleset is
  to require beside `Pipeline Complete`. Until the owner has changed the ruleset it still requires the three old
  names, so three thin jobs with those names repeat the outcome of their step (they check nothing themselves and
  start after `PR text`); they are removed in a follow-up once the ruleset requires `PR text`, never before, or every
  pull request would wait for a check nobody reports. The pipeline's own `Progress counts` job only reports a drop.
  Individual commit messages are not checked: pull requests are squash merged, so the title is the commit on fork.
  The exception is an upstream sync pull request (branch `sync/*`), which is merged by rebase so every replayed commit
  lands as it is: the pipeline's `Commit messages (sync branches)` job checks them, and is skipped for every other branch.
- **Merge queue:** both workflows that give a required check run on `merge_group` too (`test_merge_group_trigger.py`
  holds that). The pipeline runs its builds for the merge group's commits (BASE is the queue's base; the jobs that
  read the pull request itself, hygiene, coverage and the progress counts, are skipped and `Pipeline Complete` accepts
  that); `PR text` and the three old names report success at once in a merge group (it has no title or description;
  the pull request's own run passed before it was queued). The required checks for a queue are `Pipeline Complete`
  and `PR text` (the three old names until the ruleset is changed: they report in a merge group as well, so either
  set works). The queue is a rule of the ruleset "Fork line" and is the owner's to turn on. The bots that write
  generated files to `fork` after a merge (fork-progress.yml, the `reports` job of fork-ci.yml) push with the progress
  App's token, and that App is a bypass actor of the ruleset, so a queue rule does not stop their push; the ruleset
  must keep that bypass actor. Their commit moves `fork` while later groups are in the queue, and GitHub then builds
  those groups again on the new head: expect one rebuild of the waiting groups after each merge that changes a
  generated file.
- **Changing the base branch** neither starts the pipeline nor the text checks' rebuild. The ruleset does not turn on
  "require branches to be up to date before merging", so a retarget can keep a green `Pipeline Complete` from the old
  base. Turning that setting on makes GitHub ask for a fresh run after the base moves.
- **Test-count check (acceptance for a change to the map):** the component summaries together must equal what
  `cargo test --workspace` ran (upstream's log: 57,444 passed, 53 ignored). A feature a job misses would silently skip tests;
  the counts reveal it.

## Where the pieces are

| Piece | File |
| --- | --- |
| the map | `.fork/components.toml` |
| check, graph, matrix | `scripts/fork/components.py` |
| the build workflow | `.github/workflows/fork-build.yml` |
| the log, groups, annotations, timings | `scripts/fork/run-component.sh`, `libtest_summary.py`, `clippy_annotations.py` |
| the run summary | `scripts/fork/pipeline_summary.py` |
| the census tool and its generated report | `research/component-census/`, `docs/fork/COMPONENT-CENSUS.md` |
| tests of all of the above (`task scripts`) | `scripts/fork/tests/` (a stored graph of the workspace: `fixtures/workspace-graph.json`) |

The stored graph is the live `cargo metadata --no-deps`, reduced as the fixture's `_note` says (workspace dependencies keep
`kind` and `features`, external ones only name and kind). The progress bot rewrites it on `fork` after every merge
(`components.py fixture --write` in `fork-progress.yml`) and a pull request does not carry it. The tests of the real map read
the checkout's own graph when cargo is there and the stored one only without cargo, and the Plan job's check uses the live
metadata, so a stale file cannot hide a new crate.

## What upstream could change (not done here: upstream's files)

Finish "Phase B" (drop the fallout crates' dev-dependencies on each other: smaller closures); one `#[cfg(windows)]` at
`engine-platform/src/lib.rs:214` (the engine then builds on Linux); split `crates/engine/tests/typed_shader.rs` along
`engine-typed/src/shader/*` (removes the 41-minute floor); move each `typed_*` test next to its family.
[`CRATE-LAYOUT.md`](CRATE-LAYOUT.md) measures what each crate move would save in rebuilds and jobs, and what it costs in the replay.

## Upstream offers (the fork's changes to upstream's files)

Each is small, separable and worth offering as a pull request of its own; none is made by contacting upstream from
here. The files are listed in `.fork/allowed-divergence`. A sync that conflicts on one of them keeps upstream's version
and the change is redone on top.

| Change | Files | What it does | Measured effect |
| --- | --- | --- | --- |
| A test build collects and hashes the 47,733-entry function table once per thread; `Engine::new_untyped` copies it | `engine-core/src/engine.rs` | the differential tests build three engines per case; building the table was 41 % of a case | see `TEST-REDESIGN.md` |
| A differential case runs under its second control word only when the first run read or loaded the word (`Diff::all_words` and `NV_DIFF_ALL_WORDS` run them all; the nightly run does) | `engine-core/src/typed/diff.rs`, `x87.rs`, `units/crt.rs` | code that never reads the word gives the same result under every word | see `TEST-REDESIGN.md` |
