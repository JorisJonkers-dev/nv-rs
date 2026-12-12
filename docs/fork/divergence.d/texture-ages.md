### Sampled textures by time since their last bind
- Files: `crates/d3d9-wgpu/src/budget.rs` (fork-owned: `Stamp`, `Charge::mark_used`, `Budget::ages`, `ages_report`), `crates/d3d9-wgpu/src/device.rs` (`set_texture`, the present, the memory line)
- Upstream approach: the layer does not record when a texture was last used
- Fork approach: each sampled-only texture's charge carries a stamp; a bind (`SetTexture`) and each present for the textures still bound write the present's number; every sixtieth memory post logs the live sampled-only bytes by size class and presents since the last bind (under 60, 600, 3,600, more, never). Nothing reads the stamps to decide anything; nothing drawn changes
- Decision: keep while the mip-streaming measurement (#699, docs/fork/MIP-STREAMING.md) is owed
- Reason: nv-rs#699's third column, the measurement half of docs/fork/MIP-STREAMING.md
- Evidence: `budget::tests::sampled_textures_count_by_presents_since_their_last_bind`
