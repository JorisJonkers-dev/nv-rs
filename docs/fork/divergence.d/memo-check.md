### Memo check
- Files: `crates/engine-core/src/memo_check.rs` and `crates/host/src/memo_check.rs` (fork-owned); a module line in `crates/engine-core/src/lib.rs` and one line and a module line in `crates/host/src/lib.rs`; the comparisons in `crates/engine-typed/src/render/draw.rs`, `crates/engine-typed/src/shader/accumulator.rs` and `crates/engine-typed/src/shader/geometry.rs`
- Upstream approach: none of these memos (see "Memoised geometry constants" and "per-draw invariants").
- Fork approach: `NV_MEMO_CHECK` (on in a debug build, a soak and a sweep) makes a kept answer again and logs an error when it differs; the kept answer is still used. Off, it costs one relaxed load for each kept answer.
- Decision: keep as long as the fork keeps the memos.
- Reason: the world-view product's key left out the world origin. No test or sweep saw it, and parts of objects followed the camera in play.
- Evidence: docs/fork/MEMO-CHECK.md lists the tests. Taking the origin out of the product's key, and the camera out of the inverse's, each fails one of them.
