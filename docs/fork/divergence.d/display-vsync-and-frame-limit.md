### Display vsync and frame limit
- Files: `crates/d3d9-wgpu/src/vsync.rs` (new), `crates/d3d9-wgpu/src/window.rs` (`PresentPref::from_env`, `PresentPref::chosen`), `crates/d3d9-wgpu/src/lib.rs`, `crates/fork-gfx/src/builtin.rs`, `crates/host/src/fork_graphics.rs`
- Upstream approach: the present mode comes from `NV_PRESENT` and the game's present interval; the frame limit from `iFrameLimit` and `NV_FPS_LIMIT`; neither is in the graphics settings
- Fork approach: the graphics module `display` (nv-rs#833): `display.vsync` (game, on, fast, off) wins over `NV_PRESENT` when chosen and is read whenever the swap chain is configured; `display.frame_limit` (live) sets the uncapped step's limit when chosen; left at their original values, both keep the older keys' choice
- Decision: keep
- Reason: the maintainer's graphics plan (nv-rs#591, nv-rs#833) puts the frame limit and vsync in the F10 overlay and raul's Settings page
- Evidence: `the_vsync_setting_picks_the_present_mode`, `the_display_settings_replace_the_older_keys_only_when_set`, `the_display_is_the_game_s_unless_chosen`
