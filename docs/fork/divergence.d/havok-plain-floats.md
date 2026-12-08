### The Havok family keeps the host's NaN rule
- Files: `crates/engine-typed/src/havok/mod.rs`, `crates/engine-typed/src/havok/motion.rs`, `crates/engine-typed/src/havok/plain.rs` (fork-only)
- Upstream approach: the Havok family (slaterain/nv-rs#1284 and the physics batches after it) computes over `native::Real` as `f32` and `f64`, through `at_precision!` and the generic forces and accumulator steps; a NaN operand keeps the first operand's NaN, as the Havok translations it is tested against do on those paths
- Fork approach: the family computes over `havok::plain::Plain32` and `Plain64`, newtypes with the host's float arithmetic, so its NaNs are upstream's. The fork's `Single` and `Double` (native-float-nan-payload) are not used here: with them a NaN case took another branch than the translation's, and five `typed_havok` Diffs differed (`havok_apply_accumulators`, `havok_apply_hard_keyframe_edges`, `havok_bv_tree_process`, `havok_process_agent`, `havok_solve_constraints_others`)
- Decision: keep until the Havok translations give the x87's NaN; then the family moves to `Single` and `Double` and this record goes
- Reason: the Diffs compare the typed code with the translation; the x87's rule on one side only makes them disagree in NaN cases without bringing either closer to the game
- Evidence: the typed dispatch and collision jobs of the sync to `002c2955` (nv-rs#1231)
