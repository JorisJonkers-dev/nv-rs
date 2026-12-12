### xNVSE command tests
- Files: `crates/nvse/src/commands/mod.rs` (one `#[cfg(test)] mod fork_tests;` line), `crates/nvse/src/commands/fork_tests/`
- Upstream approach: upstream's tests run most built xNVSE commands; some built commands (weapon setters, console re-exports, Algohol's quaternion commands, the script-flow and inventory-reference commands) no test runs (checked 2026-12-12 against the coverage catalogue's tags)
- Fork approach: fork-owned test files in the crate call those commands through their opcode's record and check the answer or the effect, so the coverage catalogue tags them (`.fork/catalogue/covers.d/xnvse_fork.tsv`); the files use the crate's test support, so they sit in the crate, not in `tests/`
- Decision: keep; drop a test when upstream's own tests run that command (and move its tag to upstream's test)
- Reason: the README's extender rows are read from the catalogue; a built command without a tagged test shows as untested
- Evidence: the catalogue's tally report before and after (113 built xNVSE commands untagged before)
