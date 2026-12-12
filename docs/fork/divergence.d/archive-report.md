### The archives' order and the loose-file rule said at start
- Files: `crates/engine-fallout-forms/src/fork_archive_report.rs` (fork-owned), `crates/engine-fallout-forms/src/lib.rs`, `crates/engine-fallout-forms/src/units/fallout_shared/tesdatahandler.rs` (`fn_00463070`, one call after the plugins' archives open), `crates/engine-fallout-forms/Cargo.toml` (`esm`, for the official plugins' names)
- Upstream approach: the archive manager opens and orders the archives and reads the invalidation file without a word, as the game does
- Fork approach: once a run, the log gets `bUseArchives`, `bInvalidateOlderFiles`, the invalidation file's name and its file and folder entries (one entry gets a hint at bare line feeds), then each listed archive in lookup order with its rank by name (an archive the game ranks as a user's but named after an official plugin, `esm::load_order::OFFICIAL_FILES`, is labelled with that plugin) and whether a loose file wins over its copy. Read from the state the archive manager left, so one hook serves both translations of it (`engine-bs` and the typed `archives` family); nothing the game does changes
- Decision: keep; offer upstream if it wants the log lines
- Reason: a mod whose loose files or archive do not show gives the player nothing to look at; docs/MODS.md, "Archives"
- Evidence: `fork_archive_report::tests` (5)
