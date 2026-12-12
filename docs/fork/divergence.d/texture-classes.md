### The live textures by size class in the log
- Files: `crates/d3d9-wgpu/src/budget.rs` (fork-owned: `SIZE_CLASSES`, `of_class`, `classes_report`), `crates/d3d9-wgpu/src/device.rs` (`publish_memstats`, one log line)
- Upstream approach: the layer's memory lines give the live bytes by kind and the textures by format, not by size
- Fork approach: every texture charged to the budget is also counted by its larger side (up to 512, 1024, 2048, 4096, over) and by whether the game draws into it; one info line gives the classes where the textures by format are logged; nothing drawn changes
- Decision: keep; the measurement nv-rs#699 asks for before any mip streaming
- Reason: nv-rs#699, docs/fork/MIP-STREAMING.md
- Evidence: `budget.rs` test `sampled_textures_count_by_size_class_and_give_their_bytes_back`
