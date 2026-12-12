### Archive reads made ahead
- Files: `crates/engine-platform/src/lib.rs` (the module line and one call in `units::funcs`)
- Upstream approach: the loading threads read each queued asset from its archive when they take its task; nothing reads ahead (checked at the base)
- Fork approach: the fork-owned `engine-platform/src/fork_read_ahead.rs` installs the loader's snapshot consumer (`engine_core::loader_jobs::set_snapshot`) when `NV_ARCHIVE_READ_AHEAD` is on; it hands the queued tasks' archive reads to the asset services pool, which reads them into the file cache. The game's own reads are unchanged
- Decision: keep, off by default until a cold-cache load is measured with it off and on (issue #1329)
- Reason: nv-rs#254 (file reads off the game's threads, the same bytes)
- Evidence: `fork_read_ahead::tests` (a synthetic archive read once on the pool, repeats, reads past the end, the bytes-in-flight bound, paths resolved once)
