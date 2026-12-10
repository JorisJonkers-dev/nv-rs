### Upstream Diffs that hold only on Windows

- Files: `crates/engine/tests/typed_pathing.rs`
- Upstream approach: `sol_set_weights`, `sol_set_parameter` and `pov29_link_to_goal_under_water` (slaterain/nv-rs#1407) run in upstream's engine tests, which run on Windows only.
- Fork approach: the three stay Diffs on every system. Off Windows they let NaN payloads differ (`.nan_payloads_off_windows()` in the chain, the judge's `allow_nan_payloads`): the fork's typed suites run on Linux, where the typed side and the translation store NaNs of different signs for an infinite or NaN parameter. Every other byte, and a NaN against a number, still compares exactly; on Windows NaNs compare exactly too.
- Decision: keep until the cause is fixed (nv-rs#1263); then drop.
- Reason: upstream's own tree at `0b057a66` fails the three on macOS too (and `sol_curve_length` on macOS), so it is upstream's code, not the fork's.
- Evidence: `cargo test -p engine --test typed_pathing -- sol_set_weights sol_set_parameter pov29_link_to_goal_under_water` on a checkout of upstream `0b057a66`: three failed.
