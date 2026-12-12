### A missing asset named with where it was looked for and the plugins that name it
- Files: `crates/engine-platform/src/fork_missing_assets.rs` (fork-owned), `crates/engine-platform/src/fork_platform.rs` (fork-owned, `note_opened` records the plugins opened), `crates/engine-platform/src/lib.rs`, `crates/engine-platform/src/files.rs` (`get_file_attributes_a`)
- Upstream approach: a model, texture or sound no archive holds and no loose file gives is passed over without a word, as the game does (a missing model or a purple texture in play)
- Fork approach: with `NV_MISSING_ASSETS=on`, the not-found answer of `GetFileAttributesA` (the file finder's last look, after the archives, under both translations of the finder) for an asset path under `Data` prints one line per path: the loose path looked for and the plugins whose bytes hold the path as a record stores it (found on a background thread; case ignored); the first 200 paths, then a count at the end
- Decision: keep, off by default until a long mod list shows how many lines it gives (issue #1329)
- Reason: a modded game that shows missing models gives the player no hint which mod asked for them; docs/MODS.md
- Evidence: `fork_missing_assets::tests` (4)
