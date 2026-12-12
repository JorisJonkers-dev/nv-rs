### The fog distance
- Files: `crates/engine-fallout-env/src/units/fallout_shared_sky/sky.rs` (`fog_distance`, the last step of `fn_0063bce0`), `crates/engine/src/lib.rs`, `crates/fork-gfx/src/builtin.rs`, `crates/host/src/fork_graphics.rs`
- Upstream approach: the fog's near and far distances are the weather's (outdoors), the cell's (indoors) or the default, pulled to the camera's far plane
- Fork approach: `world.fog` (nv-rs#544) multiplies both final distances; the water fog under water is not scaled. At its default of 1 nothing is written, so the distances are the exe's
- Decision: keep
- Reason: the maintainer's graphics plan (ADR-0019, atlas `fog`) asks for fog control, the role Simple Fog Remover has in the NVR stack
- Presets: every preset keeps 1
- Evidence: `the_fog_scale_moves_the_fog_off_and_one_keeps_the_game_s`, `the_fog_scale_leaves_the_water_fog_and_scales_after_the_far_plane`, `the_fog_is_the_game_s_unless_chosen` (fork-gfx and host)
