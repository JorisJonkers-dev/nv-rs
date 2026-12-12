//! Fork: where a large level's bands run (the box filter's DXT bands, `filter::box_dxt`, and the
//! triangle filter's, `triangle::resample`). With the asset services pool on (`fork-assets`,
//! `NV_ASSET_POOL`, docs/fork/ASSET-POOL.md) they go to its persistent workers and the calling
//! thread; with it off, to a scoped thread started per band, as before the pool. Each band
//! writes only its own chunk of the level from the same inputs, and the encoders set and restore
//! their rounding control within each call (`num::Rz`), so the bytes are the same on either path
//! and for any split (`a_level_split_on_the_pool_has_the_bytes_of_scoped_threads`).

use std::sync::Mutex;

#[cfg(test)]
thread_local! {
    /// Tests: the pool this thread's splits use (`Some(None)`: none, the scoped threads), in place
    /// of the process's.
    static POOL: std::cell::Cell<Option<Option<&'static fork_assets::Pool>>> =
        const { std::cell::Cell::new(None) };
}

fn pool() -> Option<&'static fork_assets::Pool> {
    #[cfg(test)]
    if let Some(p) = POOL.with(std::cell::Cell::get) {
        return p;
    }
    fork_assets::global()
}

/// The most helpers a split may count on: the pool's workers when the pool is on (more bands than
/// the workers and the caller can run at once would make a second round of equal bands, longer
/// than one), else no limit beyond the crate's own budget.
pub(crate) fn most_helpers() -> usize {
    pool().map_or(usize::MAX, fork_assets::Pool::workers)
}

/// `work(i, chunk)` for every `chunk_bytes` chunk `i` of `out` (the last may be shorter), the
/// first on this thread, all ended on return; a panic in one goes on here after that.
pub(crate) fn split(out: &mut [u8], chunk_bytes: usize, work: &(dyn Fn(usize, &mut [u8]) + Sync)) {
    if let Some(pool) = pool() {
        let chunks: Vec<Mutex<&mut [u8]>> = out.chunks_mut(chunk_bytes).map(Mutex::new).collect();
        pool.bands(chunks.len(), &|i| {
            let mut chunk = chunks[i].lock().unwrap_or_else(|p| p.into_inner());
            work(i, &mut chunk)
        });
        return;
    }
    std::thread::scope(|s| {
        let mut chunks = out.chunks_mut(chunk_bytes).enumerate();
        let own = chunks.next();
        for (i, chunk) in chunks {
            s.spawn(move || work(i, chunk));
        }
        if let Some((_, chunk)) = own {
            work(0, chunk);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{create_texture_from_file_in_memory, filter, synthetic, Caps, Precision};

    /// Runs `f` with this thread's splits on `pool` (`None`: scoped threads).
    fn with_pool<T>(pool: Option<&'static fork_assets::Pool>, f: impl FnOnce() -> T) -> T {
        POOL.with(|p| p.set(Some(pool)));
        let t = f();
        POOL.with(|p| p.set(None));
        t
    }

    /// The large synthetic files (1920x1080 DXT5 and A8R8G8B8, one level each: the top level
    /// resampled to 2048x2048 by the triangle filter, the chain made by the box filter, both split
    /// into bands) give the same texture on the pool as on scoped threads (the split itself
    /// against one thread is `triangle`'s `bands_give_the_bytes_of_one_thread`), at both
    /// precisions for the DXT file. Fails without the pool's hook (no band call on the pool).
    #[test]
    fn a_level_split_on_the_pool_has_the_bytes_of_scoped_threads() {
        let pool: &'static fork_assets::Pool = Box::leak(Box::new(fork_assets::Pool::new(3)));
        let caps = Caps::default();
        for file in synthetic::large_npot() {
            let precisions: &[Precision] = if file.name.starts_with("dxt") {
                &[Precision::Single, Precision::Double]
            } else {
                &[Precision::Single]
            };
            for &precision in precisions {
                let make = || {
                    create_texture_from_file_in_memory(&file.data, &caps, precision)
                        .expect("a texture")
                };
                let pooled = with_pool(Some(pool), make);
                let scoped = with_pool(None, make);
                assert!(
                    pooled == scoped,
                    "{} {precision:?}: pool and scoped threads differ",
                    file.name
                );
            }
        }
        assert!(
            pool.stats().band_calls > 0,
            "the levels were split on the pool"
        );
    }

    #[test]
    fn the_helpers_are_at_most_the_pools_workers() {
        let pool: &'static fork_assets::Pool = Box::leak(Box::new(fork_assets::Pool::new(2)));
        with_pool(Some(pool), || {
            assert_eq!(most_helpers(), 2);
            let h = filter::Helpers::take(100);
            assert!(h.0 <= 2, "{} helpers", h.0);
        });
        assert_eq!(with_pool(None, most_helpers), usize::MAX);
    }

    #[test]
    fn every_chunk_is_worked_once_with_its_index() {
        let pool: &'static fork_assets::Pool = Box::leak(Box::new(fork_assets::Pool::new(2)));
        for p in [Some(pool), None] {
            let mut out = vec![0u8; 1000];
            with_pool(p, || {
                split(&mut out, 64, &|i, chunk| {
                    for b in chunk.iter_mut() {
                        *b = b.wrapping_add(i as u8 + 1);
                    }
                })
            });
            for (k, b) in out.iter().enumerate() {
                assert_eq!(*b as usize, k / 64 + 1, "byte {k}, pool {}", p.is_some());
            }
        }
    }
}
