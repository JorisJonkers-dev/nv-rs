### Chain pass times
- Files: `crates/d3d9-wgpu/src/gpu_times.rs` (`Kind::Pass`, the report's named lines), `crates/d3d9-wgpu/src/effect_chain.rs` (fork-only, `PassTimer`), `crates/d3d9-wgpu/src/device.rs` (`chain_frame`)
- Upstream approach: `NV_WGPU_GPU_TIMES=1` reports the card's time by fixed kinds; the fork's effect chain ran as one span of the copies' kind
- Fork approach: each pass of the effect chain is timed under its own pass name (`smaa`, `picture steps`, ...), listed after the fixed kinds; up to eight names, the rest counted as "other"
- Decision: keep; drop if upstream names its own passes in the report
- Reason: the cost of each graphics pass is what the graphics settings' cost table needs (nv-rs#609)
- Evidence: `the_chain_passes_are_listed_by_their_own_names`, `each_pass_of_a_run_is_timed_under_its_own_name`
