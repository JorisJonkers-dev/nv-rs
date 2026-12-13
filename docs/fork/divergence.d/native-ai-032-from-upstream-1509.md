### The combat utilities taken from slaterain/nv-rs#1509 before upstream merges it

- Files: the files of `.fork/allowed-divergence.d/native-ai-032-upstream-1509` and those of the earlier imports' lists that #1509 changes too (upstream files), and `.fork/overlay-paths.d/native-ai-032-upstream-1509` (the files it adds)
- Upstream approach: slaterain/nv-rs#1509 (Simon Gies), open upstream, types `CombatUtilities` in the `ai` family (ai-032, 55 functions: facing, line of sight, projection and sectors) with their differential suite
- Fork approach: taken on top of slaterain/nv-rs#1498, #1517, #1501 and #1507 (author and dates kept). The typed bodies are #1509's unchanged. The suite's cases that stand in nine `ai` members and one `cell_refs` member the stacked pull requests type name those families without them and reach them by address; the suite runs in the aggregate `fork_typed_native_5`
- Decision: drop the entry and the overlay block when upstream merges slaterain/nv-rs#1509
- Reason: the combat utilities native on the fork with the earlier imports' members in the same families
- Evidence: the fork's CI runs the suite and every touched one; the registered members of every family were compared before and after (none lost, 55 gained, all `ai`)
