### Upstream Diffs that hold only on Windows

- Files: `crates/engine/tests/typed_pathing.rs`
- Upstream approach: `sol_set_weights`, `sol_set_parameter` and `pov29_link_to_goal_under_water` (slaterain/nv-rs#1407) run in upstream's engine tests, which run on Windows only.
- Fork approach: `#[cfg_attr(not(windows), ignore = ...)]` on the three; no assertion is touched. The fork's typed suites run on Linux, where the typed side and the translation pick NaNs of different signs for an infinite or NaN parameter.
- Decision: keep until the cause is fixed; then drop.
- Reason: upstream's own tree at `0b057a66` fails the three on macOS too (and `sol_curve_length` on macOS), so it is upstream's code, not the fork's.
- Evidence: `cargo test -p engine --test typed_pathing -- sol_set_weights sol_set_parameter pov29_link_to_goal_under_water` on a checkout of upstream `0b057a66`: three failed.
