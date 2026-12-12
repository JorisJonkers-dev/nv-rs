### Asset services pool
- Files: `Cargo.toml` (workspace member `fork-assets`), `Cargo.lock` (its package entry)
- Upstream approach: upstream has no shared worker pool for asset work; `d3dx-tex` starts scoped threads per texture level and `engine-platform`'s sound layer a thread per sound decoded ahead (checked at the base)
- Fork approach: the fork-only crate `fork-assets` (docs/fork/ASSET-POOL.md) holds persistent workers the consumers hand work to; each consumer is its own pull request with its own record
- Decision: keep; offer the crate upstream once a consumer shows a gain in play
- Reason: nv-rs#254 (file reads, texture and sound decoding off the game's threads, the same bytes)
- Evidence: `crates/fork-assets/src/tests.rs`; `cargo bench -p fork-assets --bench bands` (docs/fork/ASSET-POOL.md, "Measured")
