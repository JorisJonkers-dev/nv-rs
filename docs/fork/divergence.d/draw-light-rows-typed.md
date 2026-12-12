### Draw light rows typed
- Files: `crates/engine-typed/src/draw/setups.rs`, `crates/engine-typed/src/draw/mod.rs`, `crates/engine/tests/typed_shader.rs`, `docs/FIXES.md`
- Upstream approach: the shadow light shader's set-ups of the types 0xca and 0xd1 call the translations of `00b7c850` and `00b7cb00` by address; checked against origin/main 0b057a66 (2026-12-08)
- Fork approach: both are typed in the draw family (`setups::light_rows`, `setups::light_rows_far`) and registered at their addresses: they read the rendered pass, its lights and the scene node through the value packet and write the light rows, the pixel entries' counts and the uploads as the draw's own state; the set-up tests run them (or stand them in when the draw family is not named)
- Decision: keep; offer upstream when its drawing thread posts frames with these classes
- Reason: nv-rs#812: on the drawing thread the translations read main's rendered pass in guest memory; an interior's first posted frame stopped (`read of unmapped memory at 1c000000` in `00b7cb00`)
- Evidence: `crates/engine/tests/draw_light_rows.rs` (Diff against both translations, POISON, and a real-thread test that stops with #812's message without the change)
