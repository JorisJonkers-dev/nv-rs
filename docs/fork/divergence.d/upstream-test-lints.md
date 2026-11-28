### Lints on upstream's tests
- Files: `crates/engine/tests/typed_ai_middle_low_process.rs`, `crates/engine/tests/typed_ai_process.rs`, `crates/engine/tests/typed_ai_low_process.rs`
- Upstream approach: its checks do not run clippy on test targets, so a comparison that is always true (`& 0xff != 0x100`, slaterain/nv-rs#1089) stays
- Fork approach: `#[allow(clippy::bad_bit_mask)]` on the test function; the test body is as upstream wrote it. Since the sync to `7d22c34e`: `#[allow(dead_code)]` on `process_and` (typed_ai_middle_low_process.rs) and `third_word` (typed_ai_process.rs), helpers upstream defines and nothing calls, and `seen` renamed `_seen` in an unused closure parameter of typed_ai_low_process.rs; no assertion is touched
- Decision: keep; drop when upstream fixes the comparison or lints its tests
- Reason: the fork's pipeline runs `clippy --all-targets -D warnings`
- Evidence: `cargo clippy -p engine --all-targets -- -D warnings` fails without it (`bad_bit_mask`, `dead_code` for the two helpers, `unused_variables` for `seen`); the same lines are on upstream's main at `7d22c34e`, where nothing lints test targets
