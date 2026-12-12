# nv-rs: session instructions

Goal: Fallout: New Vegas running 1:1 in Rust from the user's own game installation:
FalloutNV.exe 1.4.0.525 translated function by function (the engine port), with a stable,
efficient runtime, mod support and an architecture that supports VR.

Read `docs/MILESTONES.md` first. Read only relevant source and reference
sections. For research work, `docs/METHODOLOGY.md` describes the method and
`research/*/README.md` the tools. `README.md` is the short front page (one line per system), `docs/STATUS.md` the detail behind each line, `docs/README.md` indexes the docs.
The earlier instructions (ENGINE_REFERENCE.md, now only in git history) were removed with the hand-written
layer on 2026-11-03 (ADR-0011; `docs/history/README.md`).

## Working rules

- Every system from the start (maintainer, 2026-11-17): no new code is written for one
  operating system only. A pull request works on Windows, Linux and macOS when it lands:
  - no new use of a Windows-only facility (GDI text, the registry, drive letters, 8.3 short
    names, Win32 windows and dialogs, a Windows-only crate) without the Linux and macOS path
    in the same pull request, and no new feature behind `cfg(windows)` alone;
  - where the game itself asks a Windows-only question, the port answers off Windows as a
    plain Windows machine would (the captured machine's answer, or "that feature is off"),
    says the real value in the log, and never stops the game over it;
  - new crates and new code compile for all three before the push
    (`cargo check --target aarch64-apple-darwin --tests -p <crate>` locally); GitHub's Linux
    job runs on every pull request and is read before the merge; a pull request touching
    what differs by system (files, windows, input, sound, drawing, the launcher, packaging)
    carries the `other-systems` label so the macOS job runs too;
  - tests of system-specific code have a part that runs on every system where that is
    possible, not only behind a `cfg`.
  Every stop on Linux until this rule (short names twice, a drive-letter rule, the shader
  level read from the graphics driver's Windows file name) was a Windows-only assumption found
  one volunteer report at a time.
- Derive behavior and values from game files, compiled shaders, Ghidra or
  recordings. No stand-ins or invented behavior; leave unsupported features
  out. Label unresolved guesses in code and topic findings.
- README's JIP counts (commands built, game patches built), the matching lines in
  `docs/STATUS.md` and the count lines in `docs/FIXES.md` are brought up to date by the lead once per batch of merges (maintainer,
  2026-11-16). A pull request that adds JIP commands or patches leaves those numbers as main
  has them: every pull request editing the one line made each merge a conflict for the next.
  The count test covers the README's command count only: it refuses a README that says more
  than is built or is more than 60 commands behind (the lead brings it up to date well before).
- Since 2026-10-05 (decisions in `docs/adr/`): names, types and layouts from
  the Xbox 360 prototype symbols may be used, marked `(Xbox PDB)` (ADR-0002),
  and decompiled logic may be translated into Rust, marked with its address
  (ADR-0003). This replaces the older reference-doc rule "never copy
  decompiled code into the project". Raw decompiler exports, databases and
  executable bytes are still never committed.
- Since 2026-11-02: the community's matching
  decompilation fnv_decomp (https://github.com/momusdigital/fnv_decomp) may be used for names, types,
  layouts and logic translated into Rust (ADR-0009). Read it alongside FNV's
  Ghidra decompilation, not instead of it: the exe stays the reference.
  Settle every difference in the disassembly; mark what came from it
  (`, read against fnv_decomp` after a translation marker, `(fnv_decomp)` on a
  name or layout's first use in a file); never commit its C++; don't adopt
  its placeholder names (about half its functions still have names made from
  their addresses, in every folder). Its comments were written by machine:
  check them against the exe before using them.
- For behavior investigations, start with FNV's Ghidra decompilation, then
  inspect the associated game data and verify in the original game. The user
  explicitly prefers this order over trial-and-error changes.
- Keep provenance: executable address/build, asset/record or recording,
  branch conditions and a regression test for each behavioral fix.
- The game's code lives in the engine crates (`crates/engine*`, docs/ENGINE_CRATE.md);
  `crates/host` starts it and runs its frames; `viewer/` (`nv-viewer`) is the thin program
  around the host. There is no hand-written game layer any more (ADR-0011).
- Preserve the player/camera, aim/head, action-input and per-view boundaries
  in `docs/VR.md`. VR feature adaptations there are proposals.
- Never redistribute game files or modify the user's installation.
- Focus on the active milestone. Small fixes come first only for milestone
  blockers, crashes/data loss or explicit user requests. Keep other work in
  the deferred list.
- Distinguish implemented, tested and compared against the original game.
  Module existence and coverage counts do not prove playable completeness.
- Update the milestone tracker after each batch with evidence, blockers and
  one next action. Detailed research belongs in topic files, not this file.
- Claude and Codex share this file and the milestone tracker. Record active
  processes, changed files and unfinished checks in the linked topic handoff;
  do not maintain competing backlogs. Use the checked-out branch and GitHub
  milestone issues as the shared queue. Use small, bounded agents only when useful;
  use a cheaper capable model and keep one owner for each edited file.
- Explain outcomes and uncertainties in plain English.

## Where new entries go

Lists and generated files every lane used to edit made each merge a conflict for the next pull request. A new entry
is a file of its own, and generated files are written on `fork` by the bot:

- A new fork-only path: one line in a new file `.fork/overlay-paths.d/<topic>` (never a line in `.fork/overlay-paths`,
  which is frozen; preflight refuses it). A changed upstream file: a new file `.fork/allowed-divergence.d/<change>` and
  its record `docs/fork/divergence.d/<area>.md`. Catalogue test tags: a TSV in `.fork/catalogue/covers.d/`.
- A new test file in `crates/engine/tests`: no line in `.fork/components.toml`. The job with `unlisted_tests` runs it;
  name it in another job only to move it. A new crate still needs its component there.
- Never commit these, the progress bot writes them on `fork` after each merge and a pull request that carries one fails:
  `.fork/capabilities.json`, `scripts/fork/tests/fixtures/workspace-graph.json`, `docs/fork/COMPONENT-CENSUS.md`,
  `docs/fork/EXTENDER-MOVE-INVENTORY.md`, `docs/fork/coverage/`, `docs/media/fork-progress*`, `docs/LEDGER.md`. Undo by
  checking the file out from the fork branch. `task catalogue` and preflight count with the change's own capabilities and
  put the file back.
- Rows of upstream-owned tables go in the fork-owned folder next to each (docs/fork/divergence.d/fork-rows-of-upstream-tables.md):
  a `Fallout.ini` key in `crates/host/data/game_ini.d/<topic>.tsv` (a new row under an `#after<TAB>KEY` line; a row with
  an existing key replaces it), its launcher text in `crates/nv-launcher/data/plain.d/<topic>.tsv`, a fix in its own
  module with one `(AFTER.name, FIX)` line in `PLACED` of `crates/host/src/fork_fixes.rs`. Then run
  `scripts/game-ini-sections.sh`. Never a row in `game_ini.tsv`, `PLAIN` or `FIXES`. `overridable.tsv` stays one table.
- `docs/FIXES.md` is generated: edit or add a file in `docs/fixes/` (`NNNN-<slug>.md`, one section, numbered between its
  neighbours), then `python3 -I scripts/fork/fixes_doc.py` (preflight `fixes-index`).
- README, `docs/STATUS.md` and `docs/fixes/` count lines: the lead's, once per batch (above).
- A branch started before this layout: `python3 -I scripts/fork/move_entries.py <topic>` after merging the fork branch
  moves its overlay lines to a file of their own, puts the bot's files back, moves its table rows to the folders and
  cuts an old whole `docs/FIXES.md` into `docs/fixes/` (on a conflict in a table or FIXES.md, run it before the merge).

## Machine and checking

Project: current checkout. Windows is the maintainer's tested platform; Linux is played by volunteers, macOS builds the play build and runs part of the crates' tests (nightly and on labelled pull requests; not yet a failing check).
Game Data: the contributor's own installed Data folder; never commit it.
Reference place: Doc Mitchell's house (Save 138). GPU: RTX 5070 Ti Laptop.
Research/tools: `%USERPROFILE%\nv-re`, especially findings and decomp.
Read the archive's Ghidra/recording sections when needed.

Inspect Git status before edits. Use a branch and pull request;
do not claim commits, merges or remote synchronization without verification.

For code batches run appropriate checks, including:

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all -- --check
cargo build --profile play -p nv-viewer
```

Before every push run `task preflight` (`python3 -I scripts/fork/preflight.py`): the fork CI's cheap checks against
the fork branch, one line each with the fix for a failure (docs/fork/CI.md, "Before a push").

Run the play build with `NV_D3D9=real NV_SOUND=out` and the Data path
(docs/PLAYTESTING.md); read its start-up line and the last line when it ends.
Tests build their inputs from scratch.

Play copy: `%USERPROFILE%\OneDrive\Desktop\nv-rs-play`. Reproduce what a player reports
in the original game and compare.
After merged code batches pass checks, the maintainer packages official builds
using `scripts/package-playtest.ps1`; see docs/MAINTAINING.md. A local play
copy may have its own publication helper outside the repository.
Documentation-only work does not require play publication.
