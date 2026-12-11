### Picture steps at present
- Files: `crates/d3d9-wgpu/src/present_fx.rs` (new), `crates/d3d9-wgpu/src/device.rs` (`present_fx_frame`, `dithered_frame`, `present`, `open`), `crates/d3d9-wgpu/src/lib.rs`, `crates/fork-gfx/src/builtin.rs`, `crates/host/src/fork_graphics.rs`
- Upstream approach: the back buffer is shown as the game drew it (through the dithered last step when the fork's `textures.dither` is on)
- Fork approach: the graphics module `post` (live, every value 0 by default and in every preset) draws the finished back buffer through one full-screen pass at `Present` before the dithered last step: `post.sharpen` is AMD FidelityFX CAS (MIT); while every value is 0 nothing is drawn and the frame is the game's
- Decision: keep; move onto the named pass slots of nv-rs#609 when they exist
- Reason: the maintainer's graphics plan (ADR-0019, nv-rs#591) asks for sharpening (nv-rs#643) and later picture steps at the present
- Evidence: `the_shader_sharpens_as_this_module_works_out`, `a_flat_patch_stays_flat`, `a_soft_edge_gets_steeper_and_stays_in_range`, `strong_contrast_is_sharpened_less_than_soft_detail`, `the_original_values_leave_the_step_out`, `sharpening_reaches_the_picture_steps_only_when_chosen`, `sharpening_is_the_game_s_picture_unless_chosen`
