### Draw shadow pass set-ups typed
- Files: `crates/engine-typed/src/draw/setups.rs`, `crates/engine-typed/src/draw/mod.rs`, `crates/engine-typed/src/shader/state.rs`, `crates/engine-typed/src/shader/mod.rs`
- Upstream approach: `SetupGeometryConstants` calls the translations of the pass set-ups `00b7ad00` (types 4 and 5) and `00b7ce90` (0x250 and 0x251) by address; `00b7ce90` sends the blend states through the translation of `00e887d0`; checked against origin/main 0b057a66 (2026-12-08)
- Fork approach: the two set-ups are typed in the draw family (`setups::pass_setup_shadow`, `setups::pass_setup_special`) and `00e887d0` in the shader family (`state::set_blend_states`), registered at their addresses: the pass table, the stage textures and caches, the render states, the land values and the current pass are written as the draw's own state, the device calls go through the writer
- Decision: keep; offer upstream when its drawing thread posts frames with these classes
- Reason: nv-rs#811: on the drawing thread the translations wrote main's current pass `0126f74c` and main's stage textures in guest memory, and the draw's own copy kept the pass of before
- Evidence: `crates/engine/tests/draw_shadow_pass_setups.rs` (Diff against the three translations, POISON, and a real-thread test that fails with "the helper wrote main's current pass" without the change)
