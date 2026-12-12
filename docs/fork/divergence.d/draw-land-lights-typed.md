### Draw land lights typed
- Files: `crates/engine-typed/src/draw/lighting30.rs`, `crates/engine-typed/src/draw/mod.rs`
- Upstream approach: lighting 3.0's geometry set-up of the pass types 0x1e0 and 0x1e1 calls the translation of `00bbde20` by address; checked against origin/main 0b057a66 (2026-12-08)
- Fork approach: typed in the draw family (`lighting30::land_lights`) and registered at its address: group C's land and fog constants (`01200be8` to `01200c44`) are written as the draw's own state and the fog property is read through the value packet
- Decision: keep; offer upstream when its drawing thread posts frames with this class
- Reason: nv-rs#811: on the drawing thread the translation wrote main's land constants in guest memory and read main's fog index
- Evidence: `crates/engine/tests/draw_land_lights.rs` (Diff against the translation, POISON, and a real-thread test that fails with "the helper wrote main's land constants" without the change)
