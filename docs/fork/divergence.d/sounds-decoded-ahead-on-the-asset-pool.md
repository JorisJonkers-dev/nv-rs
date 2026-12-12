### Sounds decoded ahead on the asset pool
- Files: `crates/engine-platform/Cargo.toml` (`fork-assets`), `crates/engine-platform/src/vorbisfile.rs` (`mod fork_pool`, a fork-only file `fork_vorbis_pool.rs`; `Ahead::start` takes the pool when it is on; `Queue::parked`; `Ahead::read` queues a parked decoder again; `Drop for Ahead` drops it)
- Upstream approach: each sound opened with the real clock running starts a host thread (`nv-vorbis-ahead`) that decodes it ahead and waits at 16 MB ahead; checked at the base
- Fork approach: with `NV_ASSET_POOL` not off the decoder runs in pool jobs of 256 KB each, one job per sound at a time, parked (no job, no worker) at the same limit; off, upstream's thread unchanged
- Decision: keep; offer upstream once a gain in play is measured
- Reason: nv-rs#254 (sound decoding on a bounded set of workers, no thread started per sound; a cell load opens many sounds at once)
- Evidence: `fork_pool::tests::the_pool_and_the_thread_worker_answer_the_same_reads`, `a_decoder_far_ahead_parks_and_resumes`; vorbisfile's own Ahead tests run on the pool (the default)
