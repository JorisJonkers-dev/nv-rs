### Cell entry waits for its own cell

Crossing a cell border outdoors made main wait 45 to 82 ms in one frame, where frames take 12, and 68
to 150 ms with YUP and SR556 loaded: the largest regular pause in play. Measured with a log of the wait
and of the loading thread's tasks (measure/smooth-200/BORDERS.md, runs fd-dg1, fd-dg2 and ce-dg-*,
2026-11-10).

- **The wait.** When the player's cell changes and the new cell still has references queued for
  loading (`00447950`), `PlayerCharacter::Update` (`0094391c`..`00943964`) gives every queued
  reference its priority again (`00446b50`: 0 for the entered cell's 3D-critical ones, else
  `TES::GetCellPriority`, 1 near and 3 far) and waits in the IO manager until the priority-0 work is
  loaded and post-processed (`00c3dfa0`).
- **The cells ahead.** At the same crossing `TES::UpdateCurrentGridCell` queues the row of cells
  three cells ahead of the cell just left (`004528ba`, `00452920`, `0045294a`): a pre-load into the
  cell buffer, so that the grid's next shift finds them loaded. The exterior cell loader makes each
  of these tasks at priority 0 (`00527c00`), and the walk above knows only the model loader's
  references. So the wait takes the row too. The one loading thread runs its cells one after
  another (5.5 to 7.5 ms each in the base game, 14 to 25 ms with YUP, which has no cell offset
  table), and in the priority-0 order the entered cell's own loads come after them: in the
  measured crossing 29 small file loads, 1.5 ms in all.
- **Nothing needs the row there.** The entered cell is loaded and in the grid already. The cells
  ahead are outside the grid until it shifts, half a cell further on; at the shift the game cancels
  the cell loads still queued (`005281f0`) and loads what is missing itself. And when the entered
  cell has no queued references there is no wait at all, so the code after the wait never had a
  promise about them.
- **The row.** Registered over the walk (`crates/host/src/cell_entry_wait.rs`). After the
  translation's walk, at a cell entry, it walks the exterior cell loader's tasks (`011c9618`, as
  `00528110` walks them) and requeues each whose priority differs from its cell's, through the
  task's own requeue (`00440660`, `IOManager::RequeueTask`), as the walk does for references. A
  queued cell task has no cell object yet (the task makes or finds it when it runs), so the
  priority is `TES::GetCellPriority`'s arithmetic on the task's coordinates, 1 or 3 (a test holds
  the two together over the grid); the function's cache of the last cell asked is left alone. A
  task at the entered cell's own coordinates stays at 0. The requeue refuses a running or finished
  task (`00c3e690`), so a cell load already running when the player crosses is waited for, one at
  most. The walk's other caller (`0094cfd6`) passes no cell and waits for nothing: there the cell
  tasks stay as they are.
- **What stays the original's.** The wait itself: it post-processes whatever has finished, of any
  priority, and sleeps a turn while fewer tasks have finished than are in flight (50 ms in the
  original; the IO wait row ends a turn as soon as that is no longer so). The row's cells load at
  the priority of their own references, so each cell's task is still post-processed before its
  references' tasks, and the loads, their results and what is in the cell buffer afterwards are
  the same; the order of loading differs.
- **Measured** (2026-11-10, one run each; the smoothness route with the game's threads side by side
  and the render thread, the PR's exe with a log of the wait added; a check run, not a quiet timing
  sitting):

  | | Base game, row off | Row on | YUP and SR556, row off | Row on |
  | --- | --- | --- | --- | --- |
  | The cell-entry wait | 82.3 ms | 20.3 ms | 67.9 ms | 3.8 ms |
  | The frame it falls in | 121.7 ms | 55.3 ms | 102.4 ms | 31.1 ms |
  | The crossing's longest frame (3 before to 40 after) | 121.7 ms | 69.9 ms (the next) | 102.4 ms | 64.7 ms (two after) |
  | Cells ahead loaded inside the wait | all five | the one already running | all five | none |

  With the row on, the wait is the entered cell's finished loads post-processed (3.7 ms with YUP,
  7.7 ms in the base game) and, in the base game, the one cell ahead that was already running when
  the player crossed (12 ms). The other cells ahead ran at priority 3, starting up to 72 ms after the
  wait began. All of them loaded before the next row was queued. Row off and on loaded the same
  cells (40 in each base run; with YUP the 40 the shorter run reached), in the same order apart from
  the row's own. The frames next to the wait keep the border's other work (the grid's shift,
  terrain points, the renderer's lock, post-processing), so the crossing still has one long frame,
  about half as long as before. In the vanilla preset a recorded run is byte-identical to main's. In
  repeatable runs (stepped threads) the loading thread keeps up and the entered cell never has
  queued loads at the crossing: there is no wait, and the row changes nothing (the same state every
  frame, the same loading tasks in the same order).

