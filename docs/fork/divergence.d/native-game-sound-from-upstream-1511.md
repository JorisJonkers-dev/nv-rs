### The game sound family taken from slaterain/nv-rs#1511 before upstream merges it

- Files: `crates/engine-fallout-unplaced-b/src/units/unplaced/run_00aeabf0.rs`, `crates/engine-typed/src/lib.rs` and `crates/engine/tests/typed_interface.rs` (upstream files earlier records list already), and `.fork/overlay-paths.d/native-game-sound-upstream-1511` (the files it adds)
- Upstream approach: slaterain/nv-rs#1511 (Lau5555), open upstream, types `BSWin32GameSound` and its Ogg Vorbis reader (unplaced-b-011) in a new family `game_sound` with id 58, on by default, with its differential suite
- Fork approach: taken on top of the earlier imports (author and dates kept). The family takes id 68, since slaterain/nv-rs#1517's `sky` holds 58 on the fork. `BSWin32GameSound::Prepare` (`00aec530`) stays on the fork's translation, which carries lStewieAl's Tweaks' row S0155 (`crates/engine-typed/src/kept.rs`); the family registers through `kept::registered`. The suite runs in the aggregate `fork_typed_native_5`
- Decision: drop the entry and the overlay block when upstream merges slaterain/nv-rs#1511, and take upstream's family id then
- Reason: the game sound native on the fork without losing the Tweaks row and without two families on one id
- Evidence: the fork's CI runs the suite and every touched one; the registered members of every family were compared before and after (none lost, 36 gained, all `game_sound`)
