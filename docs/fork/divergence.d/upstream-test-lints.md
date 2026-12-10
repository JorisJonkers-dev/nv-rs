### Lints on upstream's tests

- Files: `crates/engine/tests/typed_archives_finder.rs`
- Upstream approach: `archive_list` (slaterain/nv-rs#1486) spells its directory list as `Vec<(u64, Vec<(u64, Vec<u8>)>)>`, which `clippy::type_complexity` rejects; upstream's own workspace job fails on it at `0b057a66`.
- Fork approach: the code is fixed, not the lint allowed: two named types, `HeldFile` and `Directory`, and nothing else changes. (The earlier `dead_code` allow on `typed_pathing.rs`'s `events_manager` went when upstream removed the helper.)
- Decision: keep; drop when upstream fixes the lint itself.
- Reason: the fork's pipeline runs `clippy --all-targets -D warnings`, and the fork fixes a lint rather than allowing it.
- Evidence: `cargo clippy -p engine --test typed_archives_finder -- -D warnings`.
