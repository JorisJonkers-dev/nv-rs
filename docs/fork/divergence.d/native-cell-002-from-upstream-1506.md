### The animation family's idles taken from slaterain/nv-rs#1506 before upstream merges it

- Files: the files of `.fork/allowed-divergence.d/native-cell-002-upstream-1506` and those of the earlier records' lists that #1506 changes too (upstream files), and `.fork/overlay-paths.d/native-cell-002-upstream-1506` (the files it adds)
- Upstream approach: slaterain/nv-rs#1506 (Simon Gies), open upstream, types batch cell-002 (80 functions) in the `animation` family: the idle (`AnimIdle`) and its save, the special idles, the clears, the save game and its buffers, the BS anim group sequence and the sequence map; points the callers of the `ai`, `cell_refs`, `game_update` and `process` families at them with `typed_call!`, and fixes the translation's logged calls and the replay delay list's append
- Fork approach: taken on top of the earlier imports (author dates kept). `AnimIdle`'s detach (`00496a50`) stays on the fork's translation, which carries Tweaks' S0181 (`NULL_ANIM_REMOVE_RECURSE`): it joins `KEPT_ON_TRANSLATIONS` and its two typed callers reach it by address. The new suite's setups stand in 35 members of the fork's `animation`, `ai`, `cell_refs`, `forms` and `save` families: its cases name those families without them. The suite runs in `fork_typed_native_5`
- Decision: drop the entry and the overlay block when upstream merges slaterain/nv-rs#1506
- Reason: the batch native on the fork
- Evidence: the fork's CI runs every touched suite; the registered members of every family were compared before and after (none lost, 80 gained, of which 79 are registered)
