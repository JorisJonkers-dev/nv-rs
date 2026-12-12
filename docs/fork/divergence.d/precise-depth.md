### Precise depth
- Files: `crates/d3d9-wgpu/src/format.rs` (`format`, `precise_depth`, `deep`), `crates/d3d9-wgpu/src/device.rs` (the device's feature check), `crates/host/src/fork_graphics.rs`
- Upstream approach: `D24X8` is `Depth24Plus` and `D24S8` and `INTZ` are `Depth24PlusStencil8` on wgpu, whose precision depends on the card
- Fork approach: the graphics setting `textures.precise_depth` (nv-rs#831, next start, off by default and under every preset) makes them `Depth32Float` and `Depth32FloatStencil8`, as DXVK's `d3d9.useD32forD24` does; the game sees its own format; without 32-bit float depth with stencil on the card the setting is turned off with a log line
- Decision: keep
- Reason: the maintainer wants what DXVK adds for this game as engine settings; far land z-fights differently by card with true 24-bit depth
- Evidence: `twenty_four_bit_depth_is_made_float_and_nothing_else`, `depth_is_made_float_only_when_chosen`, `depth_stays_as_the_game_makes_it_unless_precise_depth_is_chosen`
