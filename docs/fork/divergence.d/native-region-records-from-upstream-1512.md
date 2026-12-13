### The region records taken from slaterain/nv-rs#1512 before upstream merges it

- Files: the files of `.fork/allowed-divergence.d/native-region-records-upstream-1512` and those of the earlier records' lists that #1512 changes too (upstream files), and `.fork/overlay-paths.d/native-region-records-upstream-1512` (the files it adds)
- Upstream approach: slaterain/nv-rs#1512 (Simon Gies), open upstream, types the `TESRegion` records in the `forms` family (env-012 and env-013, 157 functions) with their differential suite, and turns JIP LN NVSE's G113 wrap of `TESRegionDataSound::GetMediaSetBattle` (`004f4f90`) into a seam at the native function's entry
- Fork approach: taken on top of the earlier imports (author and dates kept). The player's imposter check (`004f2640`) stays on the fork's translation, which carries lStewieAl's Tweaks' row S0078 (`crates/engine-typed/src/kept.rs`); the `forms` family registers through `kept::registered` and the typed caller in the 3D load reaches the address. The suite's cases that stand in an `ai`, a `cell_refs` and an `interface` member the earlier imports type name those families without them; the suite runs in the aggregate `fork_typed_native_5`
- Decision: drop the entry and the overlay block when upstream merges slaterain/nv-rs#1512
- Reason: the region records native on the fork without losing the Tweaks row
- Evidence: the fork's CI runs the suite and every touched one; the registered members of every family were compared before and after (none lost, 156 gained, all `forms`)
