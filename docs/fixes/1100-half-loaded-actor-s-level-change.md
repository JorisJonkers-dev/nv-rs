### Half-loaded actor's level change

The maintainer's play run of 2026-11-09 ("moving too fast": a console speed change, crouch and stand,
then running across cells) stopped with `read of unmapped memory at 00154145 (in 00564db0 < 0091ea40 <
00907510 < 008d0660 < 00881d30 < 00931920)` on a loading thread (measure/crash-1109).

- **The gap.** When a cell loads with saved changes (`BGSSaveLoadGame::LoadCell`, `00849b10`, on a
  loading thread), each changed actor gets two passes: its `LoadGame` (`00932a00`, the process's own
  last) stores the references its AI process holds (the target `+0x40`, the furniture, its package's
  target, ...) as saved form ids, and its `InitLoadGame` (`00932b70`) a moment later looks them up.
  Between the two another loading thread can set the actor's animation (`00572e50`), which moves it to
  the high process (`00881d30`). A recording of the original on the same route shows exactly that
  interleaving for one actor (its target was empty that time).
- **What the original does with a saved target.** The move copies the process (`00907510` gives the
  target to `SetTarget`, which marks it targeted through the flags at `id + 8`), then
  `HighProcess::SetLastSeenLocation` (`008f6ea0`) takes the word at the id as the target's vtable and
  calls through it; for a follower the move also asks the target whether it is an actor the same way.
  For an id such as `0x0015413d` that is a call through low memory: the original's own crash. The port
  stops at the first read. Not reproduced in six fast runs of the port (the gap was met in every run,
  never with a saved target); the evidence is the exe, the recording of the interleaving and the
  engine-level test of the whole move.
- **The row.** The gap is tracked as it is: from the return of the actor's `LoadGame` to the start of
  its `InitLoadGame` (the form flag `0x200000` covers more: `LoadGame`'s own level change, `009319c0`,
  runs before any id is written). A level change of an actor in the gap takes the saved ids out of its
  process first (they read 0: the move runs as for an actor without a target, as in the recorded race),
  then puts each back where the original's copy would have put it: into the new process when the level
  copy carries that field (the target; the middle-high `+0x140`, `+0x158`, `+0x164`; a package's target
  and, for a created package, its id with its "still an id" flag, which `ActorPackage::MoveTo` leaves
  behind), nowhere when the copy drops it (as in the original), back into the same process when the move
  keeps it. The second pass then resolves them as in a load without the move: the target marked and its
  marker reserved once. If the second pass reaches the actor while the move runs, it puts the ids back
  first. Vanilla keeps the original's path (the port stops where the original crashes).
- **Not covered.** The id lists (`+0x6c`; middle-high `+0xc8`, the active effects, the queued items;
  high `+0x38c`, `+0x394`, the detection states) stay in place; the first pass still writing into the
  old process while the other thread replaces it is the original's own race.

