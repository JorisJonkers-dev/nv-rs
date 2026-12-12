### Depth Resolve
- Files: `crates/engine-core/src/depth_resolve.rs` (the switch), `crates/engine-core/src/lib.rs` (its module line), `crates/engine-fallout-misc/src/units/fallout_misc/main_p2.rs` (the water pass's first-person block in `00870bd0`)
- Upstream approach: the game's depth passes as the exe has them; the NVSE plugin Depth Resolve is not loaded (its DLL is read for the patch sites, not shipped)
- Fork approach: under the graphics setting `shaders.depth_resolve` (taken only with `shaders.reversed_depth`; next start; off by default and under every preset) the engine makes the plugin's changes at the same places, one so far: the water pass's first-person block of the world draw (`00870bd0`, the `jne` at `00870eb3` becomes `jmp 00870ee8`). The other seams are left out (GRAPHICS.md, "Readable depth")
- Decision: keep
- Reason: the Depth Resolve pack (nv-rs#520) reads the scene's depth through the plugin's changes; the installed mod list uses it
- Evidence: `depth_resolve_is_off_unless_the_host_turns_it_on`, `a_thread_s_choice_is_its_own`, `depth_resolve_is_used_only_when_chosen`, `depth_resolve_is_taken_only_with_the_reversed_depth`, `plain_world_frame_skips_the_water_first_person_block_under_depth_resolve`
