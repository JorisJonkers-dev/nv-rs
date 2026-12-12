# Crate layout: what a change recompiles, and which moves would shrink it

A proposal, with numbers. The crate layout and every `Cargo.toml` of an upstream crate are upstream's (CI.md); a move the
fork makes alone must survive the weekly replay (KEEPING-IN-SYNC.md). Read on 2026-12-12 at `fork` 35495ceb from
`cargo metadata --no-deps` and the last 400 commits of `fork` (`git log -400 --name-only`).

## The graph today

69 workspace crates, 5.2 M lines of Rust under their `src/`. Normal dependencies only (test closures add the
dev-dependencies):

| Crate | Own lines | Crates that depend on it | Lines rebuilt when it changes | Owner |
| --- | ---: | ---: | ---: | --- |
| `fork-log` | 3 k | 45 | 5.09 M | fork |
| `qos` | 0.2 k | 43 | 5.09 M | upstream |
| `fork-hitch` | 3 k | 40 | 5.04 M | fork |
| `engine-core` | 144 k | 37 | 4.99 M | upstream |
| `engine-gamebryo` | 421 k | 21 | 3.90 M | upstream |
| `engine-havok` | 914 k | 19 | 3.14 M | upstream |
| `engine-bs` | 336 k | 19 | 2.56 M | upstream |
| `engine-speedtree` | 60 k | 19 | 2.29 M | upstream |
| `engine-fallout-facegen` | 57 k | 14 | 1.62 M | upstream |
| `engine-fallout-cell` | 314 k | 11 | 1.39 M | upstream |
| `engine-typed` | 482 k | 7 | 0.52 M | upstream |
| `engine` (the aggregate: 34 crates below it) | 1 k | 6 | 0.04 M | upstream |

Everything the game runs on sits on `engine-core`; `engine` assembles the 19 engine crates and registers every
function, and `host`, `play-patch`, `nv-viewer`, `fork-api` (feature `engine`), `fork-play` and `fork-scene-run`
sit on `engine`. Every typed Diff test is a test target of `engine`, so it links all 34 crates of its closure,
`engine-platform` and through it `d3d9-wgpu` and wgpu among them.

## The change pattern (last 400 commits of `fork`)

257 commits change a crate. By crate: `engine-typed` 170, `engine` (its tests) 162, `engine-core` 69 (`typed/diff.rs`
14 of them), `engine-fallout-cell` 34, `engine-platform` 32, `engine-bs` 28, `host` 24, `engine-fallout-forms` 23,
`engine-gamebryo` 20. Of the 170 `engine-typed` commits, 91 change one module of it (`src/<family>/`) and 47 two.
`fork-log`, `qos` and `fork-hitch`: none.

Replayed through `components.py matrix` (the current map, Linux jobs, each job's median duration and compile time of the
12 most recent runs): a commit runs 13.9 Linux jobs on average, 66 job-minutes, of which 31 are compiling; with the
test-impact map 13.0 jobs, 61 job-minutes, 28 compiling. The longest job averages 8.8 minutes. A typed job compiles
for 173 to 250 s before its first test, because `Swatinem/rust-cache` keeps only crates.io dependencies and every job
compiles the whole engine closure again. So compile is about half of the job time, and the slow path is shared by all
nine typed jobs.

## Candidate moves

"Saves" is the rebuild volume over the 400 commits (lines of the crates that recompile, normal reverse closure) and
the jobs a commit selects. Seconds are estimated with CI.md's model (about 4.6 s per 100 k lines of library at
opt-level 0).

| # | Move | Commits it helps | Saves | Divergence cost | Verdict |
| ---: | --- | ---: | --- | --- | --- |
| 1 | The differential harness (`engine-core/src/typed/{diff,leaf,backend_peer,backend_gaps}.rs`, behind `test-support`) into a dev-only crate | 17 touch it; 9 change no other `engine-core` file | 9 commits rebuild 4.7 M lines less each (42 M of 524 M rebuild lines in all, 8 %; about 3.6 min of compile each); selection unchanged (every typed job uses the harness) | Large: 249 files name `engine_core::typed::diff` (245 of them in `crates/engine/tests`); every upstream change to the harness or a test's `use` line conflicts in the replay | Offer upstream; not a fork move. Owned by the test-harness work, not this layout |
| 2 | `engine-typed` split by family (one crate per group of `src/<family>/`, `engine` depending on all) | 170 commits; 91 change one module | A one-family change rebuilds that family's crate (the largest, `pathing`, is 75 k lines; `animation` 49 k; `crt` 42 k) instead of 482 k lines, which the typed jobs compile at opt-level 1 | Large: ADR-0014 layout, upstream adds families weekly; a fork-only split conflicts on every new family | Offer upstream with these numbers |
| 3 | Typed tests against a smaller assembly than `engine` (FAMILY-LAB.md's per-family build: `engine-core`, `engine-typed` and the part crates the family reaches) | 11 change only `engine-platform` or `d3d9-*`; any change outside a family's parts | The 11 commits today select all 9 typed jobs (99 job runs, with or without the impact map: 60 of the 66 `engine-platform` files are executed by no measured job, so they select by crate); each typed job would compile neither `engine-platform` nor wgpu | Upstream's test files stay where they are; the fork would build them in generated crates (as the family lab does), a second way to run the same files that the replay must keep in step | Proposal: the largest gain that needs no upstream change; needs a proof run per family (an "open function" stop means a missing part) |
| 4 | `fork-log`, `qos`, `fork-hitch` off the bottom of the graph | 0 | nothing measured: they did not change in 400 commits | Medium (upstream's `Cargo.toml` names them) | Not worth it |
| 5 | Fork-owned crates (`fork-scene-run`, `fork-play`, `fork-api` with `engine`) on a narrower crate than `engine` | 5 (`fork-scene-run`), 0 (`fork-play`), 0 (`fork-api`) | None: each also needs `host`, which depends on `engine`; `fork-api` without `engine` already depends on readers only | none | No move |

## What follows for CI

No move that is both fork-owned and worth doing exists today: the fork-owned crates either never change (4) or need
the whole engine anyway (5). The rebuild volume is upstream's layout (1, 2), and the selection is the typed tests'
place in `engine` (3).

The fork's levers are therefore not crate moves:

- **Cache the workspace crates** between jobs and runs, so a typed job compiles only what the change touched instead
  of the 4 M lines of the engine closure every time (mbx, nv-rs#1268).
- **Proposal 3** as a CI-only build of the typed suites (family lab crates), once a proof run shows which families
  stay inside a reduced assembly.
- **Offer 1 and 2 upstream** as separate pull requests with the numbers above (not opened from here).

## Open questions

- Proposal 3 changes how upstream's typed suites are built in CI (a generated crate instead of `cargo test -p engine`):
  the owner decides whether the fork may run upstream's tests in a layout upstream does not use.
- Proposal 1 touches the harness the test work owns; it is listed here for the rebuild numbers only.
