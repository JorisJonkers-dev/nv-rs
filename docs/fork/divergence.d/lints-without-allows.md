### Lints fixed without allow attributes

- Files: `crates/engine-platform/src/d3d9real.rs`, `crates/engine-platform/src/window.rs`, `crates/d3d9-wgpu/src/window.rs`, `crates/ds-mix/src/sound_out.rs`, `crates/engine-typed/src/draw/capture.rs`, `viewer/src/main.rs`
- Upstream approach: upstream compiles all of this code on every system it builds; its winit window layer uses the stream setup in `d3d9real.rs` off Windows.
- Fork approach: off Windows, the fork's window layer (`fork_d3d9rec.rs`) makes the stream. So upstream's stream setup, its window thread, the face check and the F12 report's capture side are compiled only on Windows, or on Windows and in tests where the tests exercise them. Before, `allow(dead_code)` attributes hid them on the other systems. `hook_write` stores the low bytes it means without a truncating cast. `viewer/src/main.rs`'s `main` is public, so the play mode calls it instead of copying it.
- Decision: keep while the fork has its own window layer off Windows.
- Reason: the fork allows no lints in its own changes; each item is compiled exactly where something reads it.
- Evidence: `cargo clippy --locked --workspace --all-targets -- -D warnings` with `--target` `aarch64-apple-darwin`, `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc`: no warnings in the workspace's crates. The only finding is upstream's own `viewer/build.rs`, which clippy lints only when it is given `--target`.
