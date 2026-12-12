//! Fork: the time to make textures whose levels are split into bands, with the asset services
//! pool (`NV_ASSET_POOL` unset) and without it (`NV_ASSET_POOL=off`: a scoped thread per band),
//! on synthetic files only (docs/fork/ASSET-POOL.md). Run it once each way and compare:
//!
//! ```sh
//! cargo run --release -p d3dx-tex --example fork_pool_textures
//! NV_ASSET_POOL=off cargo run --release -p d3dx-tex --example fork_pool_textures
//! ```
//!
//! Each line: milliseconds for one pass over the files, best of seven, for 1, 2 and 4 threads
//! making them at once (the game's loading threads), at single precision. Also a hash of every
//! texture made, which must be the same both ways.

use d3dx_tex::{create_texture_from_file_in_memory, synthetic, Caps, Precision};
use std::time::Instant;

fn pass(files: &[synthetic::File], caps: &Caps) -> u64 {
    let mut h = 0u64;
    for f in files {
        if let Ok(t) = create_texture_from_file_in_memory(&f.data, caps, Precision::Single) {
            for s in &t.surfaces {
                h = h.rotate_left(5) ^ synthetic::fnv(&s.bytes);
            }
        }
    }
    h
}

fn main() {
    let caps = Caps::default();
    let pool = match std::env::var("NV_ASSET_POOL") {
        Ok(v) => format!("NV_ASSET_POOL={v}"),
        Err(_) => "NV_ASSET_POOL unset".into(),
    };
    let workers = d3dx_tex_pool_workers();
    println!("{pool} ({workers}); milliseconds a pass, best of seven");
    let sets: [(&str, Vec<synthetic::File>); 2] = [
        (
            "two 1920x1080 files resampled to 2048x2048",
            synthetic::large_npot(),
        ),
        ("the synthetic set (small, few splits)", synthetic::files()),
    ];
    for (name, files) in &sets {
        let hash = pass(files, &caps);
        for threads in [1usize, 2, 4] {
            let best = (0..7)
                .map(|_| {
                    let t = Instant::now();
                    std::thread::scope(|s| {
                        for _ in 0..threads {
                            s.spawn(|| assert_eq!(pass(files, &caps), hash));
                        }
                    });
                    t.elapsed().as_secs_f64() * 1e3
                })
                .fold(f64::INFINITY, f64::min);
            println!("{name}: {threads} at once: {best:.2} ms (hash {hash:016x})");
        }
    }
}

fn d3dx_tex_pool_workers() -> String {
    // The same pool the crate's splits use.
    match fork_assets_workers() {
        Some(n) => format!("{n} workers"),
        None => "off".into(),
    }
}

fn fork_assets_workers() -> Option<usize> {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    fork_assets::setting(std::env::var("NV_ASSET_POOL").ok().as_deref(), cores)
}
