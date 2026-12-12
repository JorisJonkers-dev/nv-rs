<!-- SPDX-License-Identifier: GPL-3.0-only -->
# The loader and garbage collector jobs (nv-rs#941)

Fork-only. The main loop's three per-frame calls — `IOManager::UpdateQueue` (`00c3dbf0`, which walks
the model loader's queued references and finishes queued loads), `GarbageCollector::Update`
(`00868850`) and `GarbageCollector::ClearTempEffects` (`00868d10`) — go through
`engine_core::loader_jobs`.

With stepped threads and `NV_LOADER_JOBS=1`, each call is posted to the stepped component helper (the
one Havok's step uses) and its poster joins before the next game call. The job runs on a view of the
same guest memory with the poster's thread id, TLS values, x87 control word and virtual clock, so the
garbage collector's critical section and the model loader's lock keep the same owner and order as in
an inline call. The join is the poster's: no game thread runs between a post and its place in the
call order, and the uploads the loader finished are done before the frame's draw. A stop in a job
unwinds at the join with the helper's stopped calls put back on the poster's stack. The helper area's
layout (pool, scene helper, Havok helper, drawing helper) is unchanged: the loader and Havok jobs
share the Havok helper and never the scene helper's slot, so no slot is taken.

`NV_LOADER_JOBS` is read once at start-up. The default is off, so `vanilla` and `fixes` keep their
reference path. The variable is a test variable (`host::fixes::TEST_VARIABLES`, mirrored in
`game_profile::game_ini::TEST_SWITCHES`): a run that sets it is a test run, which without an
`NV_PRESET` runs vanilla, and a launcher's play run with it exported is taken as a test and reads no
`Fallout.ini` keys. Set `NV_PRESET` yourself when a comparison must pin the preset; the variable
then still decides whether the jobs run. With real threads, a per-call diagnostic, a typed family running dual, a busy
helper or a memory that cannot be shared, the call stays on the game thread. Real threads for these
jobs stay off by default until the race campaign below passes (ADR-0015). The job body forwards the
same words to the same translated function and adds no float arithmetic; typed code moved here later
must use f64 locals rounded at each f32 store (ADR-0014).

`crates/engine-core/tests/fork_seams/loader_job_stepped.rs` builds its own stand-ins and scratch memory. It
checks that the three calls and the upload stay in the same order, with the same words and control
word on both paths, that the jobs run on one helper OS thread that is not the poster's, that a job
already posted keeps the helper so the next call runs inline before the posted job's join, that no
job is left posted at the draw, that a diagnostic keeps the call inline, that a stop has the same
text and call stack on both paths, and that the Havok step uses the same helper thread. The rounded
f32 store is written by the test's stand-in, so it shows the two paths hand over the same bytes, not
that any translated float code is right.

## The queued archive reads (for reading ahead, nv-rs#254)

`loader_jobs::queued_reads(e, max)` answers the next `max` archive reads the loading threads have
still to make, as `QueuedRead { archive, offset, size }`: the `Archive` (guest address; its path
through `loader_jobs::archive_path`), the record's offset word and its stored size. The order is the
one the loading threads take tasks in (`BSTaskManagerThread::ThreadUpdate`, `00c410b0`: the
manager's task map bucket by bucket from 0, each bucket's list in order, the first task still in
state 1). Only file tasks count (`QueuedFileEntry` and the 16 classes derived from it, by vtable);
a task with no record (a loose file, read by name) and a record no listed archive holds are left
out.

The record is resolved when a task is made, not when it runs: each `QueuedFileEntry` subclass's
constructor calls `00c3cf60`, which finds the record (`00af6540`) and stores it as `pFileEntry`, and
the queue key (`GenerateKey`, `00c3d440`) is built from its offset. At run time `GetFile`
(`00c3cff0`) only looks up the archive that holds the record (`00af6340` through `00af6910`, a walk
of the listed archives' directory ranges) and makes the file object. The snapshot does that walk
the same way, read-only: no lock, no reference count, no pointer kept past the call.

The platform layer installs a consumer with `loader_jobs::set_snapshot`; it runs on main at each
`update_queue`, before the call is made or posted, and hands plain values on (fork-assets never
reads guest memory). With real threads the loading threads change the map while main reads it: a
removed node is only marked and its memory kept until the retired lists free it, so a snapshot can
list a task just taken or miss one just queued. Every read is checked to be mapped and the walk is
bounded; the answer is a hint for reading ahead. Tests: `loader_jobs::tests` (`engine-core`).

In the game the snapshot finds the map empty at every `UpdateQueue` (nv-rs#1351): the one loading
thread takes a task as soon as `00c3fb50` signals it, and main drains what is left itself
(`LoadQueuedPriority`, `00456520`) before its next `UpdateQueue`. So the read-ahead uses the queue
seam instead: `00c3fb50` calls `loader_jobs::task_queued(e, task)` after a successful insert and
before the signal, and the consumer installed with `loader_jobs::set_on_queued` runs on the queuing
thread and reads the task with `loader_jobs::task_read` (the same test as the walk's, one task).
Tests: `loader_jobs::tests::a_queued_task_gives_its_archive_read`,
`iomanager::tests::a_queued_task_reaches_the_queue_consumer_before_the_signal` (`engine-bs`).

## Stepped recording comparison

`NV_REPEATABLE` forces stepped threads, so this compares the same schedule with the jobs on and off.
The `=0` run is the reference, the `=1` run the candidate. Both streams must be byte-identical.

```
export NV_REPEATABLE=300 NV_SOUND=out
NV_LOADER_JOBS=1 NV_D3D9_RECORD=/tmp/loader-on.stream nv-rs-dev run
NV_LOADER_JOBS=0 NV_D3D9_RECORD=/tmp/loader-off.stream nv-rs-dev run
cmp /tmp/loader-on.stream /tmp/loader-off.stream
```

`NV_SOUND_RECORD=/tmp/loader-on.sound` and `=/tmp/loader-off.sound` in the same two runs gives the
same comparison for sound. A difference stops the change: check the call order, the x87 word and
the clock hand-off before using the helper.

## Race campaign before the switch goes on by default

Stepped mode stays the reference for tests, recordings and traces (ADR-0015). Keep each phase's
evidence under its label; triage a failure before starting the next phase.

1. **Stepped reference.** The two streams above agree byte for byte for the same frames and input;
   `loader_job_stepped` and the translated units' loader and collector tests pass.
2. **Shuffled schedules.** Run the same scene at `NV_THREADS=shuffle:1` through
   `NV_THREADS=shuffle:20` with `NV_LOADER_JOBS=1`. With `NV_THREADS=real` the jobs stay inline, so
   a real-thread run exercises nothing of them: real threads for these jobs are not implemented and
   are the work that comes before phases 3 to 5. Use `NV_RACE_CENSUS=/tmp/loader-races.tsv` where the census is needed and
   record every race between the loader's locks and the other components' readers. A race the
   original has belongs in `fixes`; one the port adds is a stop.
3. **Soaks.** Run `nv-rs-dev scene soak --places docs/fork/scenes/soak-far-moves.toml --out /tmp/loader-soak --frames 300 --game-lock "$GAME" --label loader-jobs` and the same with
   `docs/fork/scenes/soak-rivet-ne.toml`, with `NV_LOADER_JOBS=1` (stepped). A pass is
   every place reached, exit status 0, zero stops and zero error lines. Soak frame times are not a
   speed measurement. Repeat on Linux and Windows before calling a platform done.
4. **Distribution against the original.** Once real threads for these jobs exist, record several
   runs of the same route with `NV_THREADS=real` and compare the states the game exposes as
   distributions, not byte equality. The stepped recording above stays the reference for anything
   that must not move.
5. **Decision.** Real threads for these jobs go on by default only when phases 1 to 4 pass and no
   new tail appears. Until then `NV_LOADER_JOBS` stays off by default and the helper is opt-in.

## Join-point race census for the real-thread path (from the code, no game run)

The real-thread path would post `UpdateQueue` to a helper and join it later in `Main::OnIdle`
(`0086e650`). What the job writes, from the translations: the post-process tasks in the queue at
the manager's `+0x64` are the main-only half of loading (the loading threads already read files
and make textures and models beside main; the finishes wait for main by design), and the first
callback (`00446e40`) runs the model loader's drain (`00448c10`) and walk (`00448cc0`).

| Job write | Where (code) |
| --- | --- |
| A reference's 3D and the cell's node tree it joins; addon nodes | `QueuedReference::Attach` (`00440ba0`) through `TES` `00451ef0` and `ModelLoader::LoadAddonNodes` |
| The parent cell's queued-reference and critical counts; `00541ac0`/`00541ae0` on the cell | `00440ba0` |
| The loader's object at `loader + 8` | `00440ba0` through `004409e0` |
| The model loader's queue at `+0x1c` and its walk's queued references | `00448c10`, `00448cc0` (under the loader's lock) |
| The queue at `+0x64` and the running byte `01202dd8` | `00c3dbf0` (lock-free queue; loading threads push into it already) |
| The hitch log's main-thread timers | `00c3dbf0`'s `hitch::Timed::main` (port-side; would count on the wrong thread) |

What main runs between the post (`loader_jobs::update_queue`) and `GarbageCollector::Update`, in
order, and the verdict for a join after it. "Run" marks a row the code alone does not settle: it
needs `NV_RACE_CENSUS` in a game run (phase 2 above).

| # | Main's reader | Reads | Loader writer | Verdict |
| --- | --- | --- | --- | --- |
| 1 | `0086efa0`, `XUserInterface::XUIIsUp` (`0070edf0`), `Interface::IsInGameLoadingMenuOpen` (`00705ea0`) | the interface object `011daac0`, the loading menu pointer | none | safe |
| 2 | `LoadingMenu::SuspendBackgroundThread` (`0078cfc0`) | the loading menu's own thread | none | safe |
| 3 | `00457d70` with `show` 0 (hide the loading menu) | interface state, its deadline | none | safe |
| 4 | `0086efe0` (three float settings by world space) | the current world space (`004fd3e0`) | none (a finish does not change the world space) | safe |
| 5 | `00b6dd00` on `004a0ea0`'s object (`011f91a8`) | its list at `+0x78`, entries freed | not found in the finishes; the texture manager's lists are open (below) | run |
| 6 | `Main::OnIdle_HandleMenuBackground` | renders the menu background (`00871dc0`) while a menu is up | the scene's references and nodes (attach) | unsafe while a menu is up; run |
| 7 | `FaderManager::UpdateFaders` (`007011d0`) | the three faders | none | safe |
| 8 | `004e0110` (timed nodes of `011c786c`, removed when done) | those nodes and their extra data | not shown to be the attach's nodes | run |
| 9 | `004de600` (screen splatters) | `ScreenCustomSplatter`'s root | none | safe |
| 10 | `00683a60`, `00a81a20` | `011f5b04`'s byte `+0x1b0`; waits on the interface worker (`00714960`) | none | safe (a wait, not a race) |
| 11 | `00451530`, `TES::TestAllCells` (`004556d0`) | loads every cell in turn | the cells the finishes attach to | unsafe, only while the cell tests run (debug) |
| 12 | the World scene graph's slot `0x104` (`BSSceneGraph::SetViewDistanceBasedOnFrameRate`, `00c52590`; inline or on `nv-scene`) | the camera's far plane | none written; whether an attach reads the far distance is not settled | run |
| 13 | `00867a40` (calendar) | the game hour globals | none | safe |
| 14 | `00455640` (one processor only) | a pass over the loaded cells | the cells and references the finishes attach | unsafe (one-processor machines) |
| 15 | `00978550` under `011f11a0` (scripts of process level 0) | any reference a script touches; a script can enable, disable or place references, which queue loads | the references' 3D; the model loader's queues | unsafe |
| 16 | `009777a0` (radiation) | actors and radiation sources, their positions and 3D | references' 3D | run |
| 17 | `ProcessLists::ChangeProcessLevelTempList` (`0096eb40`), `0096e9b0` (`TempShouldMoveList`) | actors whose process level changes load or drop their 3D; actors move between cells | references' 3D, the cells' reference counts, the loader's queues | unsafe |
| 18 | `00878080` (`MemoryLevelManager`, when the memory manager's `+0x134` is set) | purges by level (`00866a90`) | what the finishes attach | unsafe when a level is set |
| 19 | `BSTexturePalette::PurgeUnusedTextures` (`00a61cd0`, when `011f4461` is set) | the texture palette | textures a finish binds | unsafe when set |

Decision from the census: the first row a join cannot pass by the code is row 5 or 6 (rows 5 and
8 need a run, row 6 is unsafe whenever a menu is up), and rows 15 and 17 are unsafe in every
frame of play. A join before row 5 is the only point the code proves safe, and it overlaps only
rows 1 to 4 (a few flag tests): no gain over the inline call. So the real-thread path stays
unimplemented; `NV_LOADER_JOBS` keeps real threads inline. A later join point needs the runs
marked above, first rows 5, 8 and 12 (they decide whether the job can overlap the scene update,
the larger part of the window before the process lists). The finishes' own split (attach on main,
the rest on a helper) is the other way to gain, and needs the same census for the attach alone.

## Cell-border and loading hitch measurements

Measure before and after on the same build, alternating the two settings (ABBA): `NV_LOADER_JOBS=0`
is before, `=1` after. The walk place streams cells in as a walking player does; a `cell.change`
inside a worldspace is play, while loading screens and world changes are loads (`docs/fork/HITCHES.md`).

```
nv-rs-scene bench --lock GAME.LOCK --viewer BIN --game DIR \
  --places docs/fork/scenes/bench-walk.toml --out /tmp/loader-after \
  --frames 300 --warmup 30 --passes 5
NV_LOADER_JOBS=1 NV_HITCH=on NV_HITCH_CSV=/tmp/loader-on.csv nv-rs-dev run --label loader-after
NV_LOADER_JOBS=0 NV_HITCH=on NV_HITCH_CSV=/tmp/loader-off.csv nv-rs-dev run --label loader-before
nv-rs-dev runs --json
nv-rs-dev hitches /path/to/run.jsonl
```

Record each ABBA pair (A and A' are `=0`, B and B' are `=1`):

| Run | `NV_LOADER_JOBS` | `hitches.loads` | worst `cell.change` frame | `by_cause` note |
| --- | --- | --- | --- | --- |
| A (before) | 0 | | | |
| B (after) | 1 | | | |
| B' (after) | 1 | | | |
| A' (before) | 0 | | | |

No game runs were available for this change, so the cells stay blank until the maintainer fills
them from `nv-rs-dev hitches`. Keep the run summaries' `hitches.loads` and `by_cause` and the worst
`cell.change` frames from each run. A gain outside the run-to-run spread is evidence; one inside it
is not. The catalogue rows
`real_threads_default`, `stage5_gates` and `race_soak_linux`
(`.fork/catalogue/features/threading.toml`) are updated by the lead when the campaign has evidence.
