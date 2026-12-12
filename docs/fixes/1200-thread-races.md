### Thread races

Found by lStewieAl's Tweaks (`ThreadSafeThreadScrapHeap`, `ConsolePrintMultithreadingFix`,
`patchFixFaceGenRaceDataRace`; none of the three depends on JIP LN or JohnnyGuitar), built here from
the exe (`crates/host/src/thread_races.rs`). In the original these are races between the game's own
threads on Windows; the port runs those threads side by side in play (`NV_THREADS`), so it has them
too. None has been seen in a port run: the evidence is the exe and a test with real threads
(`crates/host/tests/thread_races/`).

- **A new thread's scrap heap.** `MemoryManager::GetThreadScrapHeap` (`00aa42e0`) looks the calling
  thread's id up in a map of 37 buckets; on the first call of a thread it allocates a heap and inserts
  it with `SetAt` (`00aa4860`): read the bucket's head, link the new node in front of it, write the head
  back. No lock. Two threads inserting into one bucket at the same moment both read the old head, and
  one node is lost: that thread's next call makes a second heap, so a block taken from the first heap
  is freed into the second. In the port two ids share a bucket when they differ by a multiple of 37
  (game threads are numbered from 1, render helpers from 65,537), so it is rare today; the original's
  Windows ids collide more often. With the row each OS thread keeps the heap it found (for its run,
  its game thread, and until the next install or the memory manager's teardown, `00aa3a40`). The
  exe's own look-up and insert run under one lock, with the stepped host's time slice taken out
  around them (as the render helpers' fork does for its caller), so no turn ends while the lock is
  held. So the map is filled as in the original, and the teardown frees every heap. A heap looked up
  while a teardown runs is not kept. Not fixed: the teardown's own walk of the map, racing another
  thread's first call, is the original's race and stays.
  After its first call a thread pays one thread-local read, where the original makes an import call
  and a map look-up through three virtual calls.
- **The debug texts and the console.** The debug texts' queue is handled and timed out on the main
  thread (`DebugText::HandleQueuedPrints`, `00a0e770`; `00a0df80`), which take the critical section
  at `011f33dc` only while the debug texts are shown; `DebugText::Print` (`00a0f8b0`) and the console
  print (`0071d0a0`, which scripts and the script extender's commands print with) take none, from any
  thread. With the row the four run whole inside that section (it is recursive: their own takes inside
  stay). Two differences from the plugin: the console print is wrapped whole, its log-file write
  included, where the plugin takes the section from the line break on; and the functions' own
  takes, made only while the debug texts show, stay, where the plugin removes them.
- **The face-gen lock's count.** `00652140` takes the face-gen lock and counts its depth (`011d59dc`)
  up, `00652160` tries it and counts up when it got it, `00652190` releases it and only then counts
  down, outside the lock. A release and a take on two threads at once lose a count. The memory-freeing
  step (`00866a90`) empties the face-gen model cache only when the depth is exactly 1 after its own
  take: a depth that drifted up keeps the cache full for good (the plugin's author links it to endless
  loading on some saves), one that drifted down empties it while another thread uses it. With the row
  the counts are locked increments and decrements at the same points. Tweaks also takes the lock out
  of three of the model map's functions (`00650200`, `00650930`, `00650ba0`); the exe gives no reason
  why that is safe, so that part is not built.
- **The editor-marker pass of a loaded model** (from Psycho, `docs/model_postprocess_serialization_engine_fix.md`
  in its repository). `InitModel` (`0043ace0`) runs `RemoveEditorMarkers` (`004b5d10`) on each model it
  loads, at `0043afac`, the pass's only caller from outside (`004b5efb` is its recursion): on the IO
  thread for queued models, on the main thread for models loaded at once. The pass keeps its root
  (`011c6328`) and a controller value (`011c6324`) in globals, tests the value once and reads it again
  before each of its four virtual calls; a pass on another thread that ends meanwhile clears it, and
  the call goes through 0 (Psycho's crash dump, in the original: `004b5e11`). With the row the outer
  call runs whole inside a critical section of the row's own, made the game's way at start-up
  (`InitializeCriticalSection`; recursive, as Psycho's lock is), so the recursion is inside it and the
  lock is taken once per model. A thread waiting for it waits as on any of the game's sections, under
  either threads scheme.
- **Tested.** The real-thread tests (`crates/host/tests/thread_races/`) run four OS threads side
  by side (skipped below four cores): up to 20,000 rounds of first calls into a one-bucket map, so
  every insert meets another, and 100,000 takes and releases each of the face-gen lock. One test
  (in a process of its own) installs the row before the first fork; the other runs the original.
  In 10 runs of each on this machine (2026-11-10, commit b45bc457): with the row, 0 rounds lost a heap and the depth ended at 0
  every time. Without it, 72 to 248 of the 20,000 rounds lost a heap, and the depth ended between
  -3,161 and 4,513 after 400,000 takes and releases. A stepped-threads test (the reviewer's) ends a
  time slice at the map look-up; it finishes, where the first version hung. Single-thread tests
  install the row and drive all nine addresses: 200 engines in a row each find their own heap, a
  heap looked up during the teardown is not kept, and the debug-text section is taken first and left
  as often as taken. The editor-marker pass: with the row its outer call enters the run's section
  first and leaves it last, also when the pass stops; without it no section is taken. Not run with
  real threads: the race needs two models with editor markers loading at once.

