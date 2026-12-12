### JIP LN command tests
- Files: `crates/jip/src/lib.rs` (one `#[cfg(test)] mod fork_command_tests;`), `crates/jip/src/fork_command_tests.rs`
- Upstream approach: no test runs `SetOnControlDownEventHandler` (its tests use the control-up twin) or `UpdateMiniMap` through its opcode (the minimap tests call the Rust update function directly); checked 2026-12-12
- Fork approach: a fork-owned test file calls both through their record and checks the effect against JIP LN 57.30 (`jip_fn_input.h`, `lutana.h` `SetInputEventHandler`, `jip_fn_minimap.h` `Cmd_UpdateMiniMap_Execute`), so the coverage catalogue tags them (`.fork/catalogue/covers.d/jip_ln_fork.tsv`)
- Decision: keep; drop a test when upstream's own tests run that command
- Reason: the README's extender rows are read from the catalogue; a built command without a tagged test shows as untested
- Evidence: the catalogue's tally report (7 built JIP LN commands untagged before)
