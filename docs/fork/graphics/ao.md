# Ambient occlusion (`ao`)

A soft shade in corners, creases and where things meet the ground; the port's GTAO step at half resolution
(`crates/d3d9-wgpu/src/scene_light.rs`). Not in the original game; Vulkan only.

| Setting | Values | Original | Applies |
| --- | --- | --- | --- |
| `enabled` | true, false | false | at the next start |
| `quality` | `low` (1 slice of 4 steps a side), `medium` (2 x 4), `high` (3 x 6) | `medium` | live |
| `strength` | 0.1 to 1.0 | 0.7 | live |
