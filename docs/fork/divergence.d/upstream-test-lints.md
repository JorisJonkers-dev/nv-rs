### Lints on upstream's tests
- Files: `crates/engine/tests/typed_pathing.rs`
- Upstream approach: a test helper nothing calls stays (`events_manager`, slaterain/nv-rs#1266)
- Fork approach: `#[allow(dead_code)]` on `events_manager`; no assertion is touched. Since the sync to `66660ef1`, upstream's own fix (slaterain/nv-rs#1258) replaces the fork's allows on `typed_ai_middle_low_process.rs`, `typed_ai_process.rs` and `typed_ai_low_process.rs`, which are upstream's again
- Decision: keep; drop when upstream removes or uses the helper
- Reason: the fork's pipeline runs `clippy --all-targets -D warnings`
- Evidence: `cargo clippy -p engine --all-targets -- -D warnings` fails without it (`dead_code` for `events_manager`); the same lines are on upstream's main at `66660ef1`
