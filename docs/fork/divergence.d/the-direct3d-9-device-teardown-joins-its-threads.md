### The Direct3D 9 device's teardown joins its threads
- Files: `crates/d3d9-wgpu/src/lighting_ahead.rs` (`Worker`, its `Drop`, its tests), `crates/d3d9-wgpu/src/device.rs` (`sun_threads`, `Drop for Device`), `crates/d3d9-wgpu/src/cache.rs` (`PipelineCacheFile::writers`, its `Drop`)
- Upstream approach: upstream main leaves the `nv-wgpu-lighting` thread, the sun shadow pipeline threads and the pipeline cache writers detached; whichever ends last drops the wgpu device's last reference, possibly while the process is exiting. The fix is slaterain/nv-rs#1499 (pt3r), open upstream
- Fork approach: slaterain/nv-rs#1499 taken unchanged; the fork makes the lighting worker generic over what its thread holds so its teardown is tested without a GPU
- Decision: drop the #1499 part when upstream merges slaterain/nv-rs#1499; keep the generic worker and its tests until upstream tests the teardown itself
- Reason: quitting could abort in `vkDestroyDevice` with glibc's `double free or corruption (out)` and a 35-second core dump (Linux, NVIDIA 620.85.02)
- Evidence: slaterain/nv-rs#1499 (two core dumps: the lighting thread in `vkDestroyDevice` while main ran the driver's exit-time destructors); `lighting_ahead::tests::what_the_thread_held_is_dropped_where_the_worker_is`, `queued_jobs_are_not_started_once_the_worker_is_dropped`
