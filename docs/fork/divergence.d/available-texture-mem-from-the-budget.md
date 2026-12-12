### GetAvailableTextureMem answers the layer's budget
- Files: `crates/engine-platform/src/d3d9device.rs` (device slot 4, `register_code`), `crates/engine-platform/src/lib.rs`, `crates/engine-platform/src/fork_texture_mem.rs` (fork-owned), `crates/d3d9-wgpu/src/lib.rs`, `crates/d3d9-wgpu/src/budget.rs` (fork-owned, `layer_memory`)
- Upstream approach: upstream main leaves `IDirect3DDevice9::GetAvailableTextureMem` unregistered; a call stops the run as an open function
- Fork approach: the slot answers the wgpu layer's video-memory budget less what the layer has made (`NV_D3D9_TEXTURE_MEM_MB` replaces the budget), rounded down to a whole megabyte and at most `0xFFF00000`; with no budget, `0xFFF00000` less what is live
- Decision: keep while upstream has no handler; drop the slot entry if upstream registers one with the same documented semantics
- Reason: extenders and injected renderers size their loads by this call; the game's own code does not call it (docs/fork/MIP-STREAMING.md, nv-rs#700, nv-rs#250)
- Evidence: `fork_texture_mem::tests` (five tests, including that slot 4 is registered), `budget::tests::the_device_budget_is_published_while_it_lives`
