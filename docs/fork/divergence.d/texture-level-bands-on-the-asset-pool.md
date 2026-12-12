### Texture level bands on the asset pool
- Files: `crates/d3dx-tex/Cargo.toml` (`fork-assets`), `crates/d3dx-tex/src/lib.rs` (`mod fork_bands;`, a fork-only file), `crates/d3dx-tex/src/filter.rs` and `triangle.rs` (the `std::thread::scope` of `box_dxt` and `resample` replaced by one call of `fork_bands::split`), `Cargo.lock`
- Upstream approach: a large level's bands each start a scoped thread (`box_dxt`, `resample`), per level, per texture; checked at the base
- Fork approach: `fork_bands::split` gives the bands to the asset services pool (docs/fork/ASSET-POOL.md) when `NV_ASSET_POOL` is not off, else runs upstream's scoped threads unchanged; the band count still comes from upstream's helper budget (`set_max_threads`)
- Decision: keep; offer upstream a hook for the band runner if the pool shows a gain in play
- Reason: nv-rs#254 (texture decoding on persistent workers, no thread started per level)
- Evidence: `fork_bands::tests::a_level_split_on_the_pool_has_the_bytes_of_scoped_threads` (the 1920x1080 synthetic files, both precisions for DXT), `examples/fork_pool_textures.rs` (the same texture hashes with and without the pool)
