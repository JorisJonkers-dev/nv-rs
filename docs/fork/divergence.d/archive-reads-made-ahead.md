### Archive reads made ahead
- Files: `crates/engine-platform/src/lib.rs` (the module line and one call in `units::funcs`), `crates/engine-bs/src/units/bsmain/iomanager.rs` (`fn_00c3fb50`: one call of `loader_jobs::task_queued` after a successful insert)
- Upstream approach: the loading threads read each queued asset from its archive when they take its task; nothing reads ahead (checked at the base)
- Fork approach: the fork-owned `engine-platform/src/fork_read_ahead.rs` installs the loader's queue consumer (`engine_core::loader_jobs::set_on_queued`) when `NV_ARCHIVE_READ_AHEAD` is on; `00c3fb50` calls it as each task goes into the map (a snapshot at `UpdateQueue` never saw a queued task, nv-rs#1351); it hands each queued task's archive read to the asset services pool, which reads them into the file cache. The game's own reads are unchanged
- Decision: keep, off by default until a cold-cache load is measured with it off and on (issue #1329)
- Reason: nv-rs#254 (file reads off the game's threads, the same bytes)
- Evidence: `fork_read_ahead::tests` (and `iomanager::tests::a_queued_task_reaches_the_queue_consumer_before_the_signal`, `loader_jobs::tests::a_queued_task_gives_its_archive_read`; a synthetic archive read once on the pool, repeats, reads past the end, the bytes-in-flight bound, paths resolved once)
