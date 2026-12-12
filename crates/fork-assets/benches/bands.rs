//! The cost of splitting work into bands: `std::thread::scope` (a thread started per band, what the
//! texture callers do today) against [`fork_assets::Pool::bands`] (persistent workers), for a few
//! band counts and amounts of work per band. Std only, no harness: best of five runs, microseconds
//! a call. `cargo bench -p fork-assets --bench bands`.

use fork_assets::Pool;
use std::hint::black_box;
use std::time::Instant;

/// Work for one band: `units` rounds of a multiply-add over a 1 KB chunk.
fn band(chunk: &mut [u8], units: usize) {
    for _ in 0..units {
        for b in chunk.iter_mut() {
            *b = b.wrapping_mul(31).wrapping_add(7);
        }
    }
}

fn scoped(out: &mut [u8], bands: usize, units: usize) {
    let per = out.len() / bands;
    std::thread::scope(|s| {
        let mut chunks = out.chunks_mut(per);
        let own = chunks.next();
        for chunk in chunks {
            s.spawn(move || band(chunk, units));
        }
        if let Some(chunk) = own {
            band(chunk, units);
        }
    });
}

fn pooled(pool: &Pool, out: &mut [u8], bands: usize, units: usize) {
    let per = out.len() / bands;
    let chunks: Vec<std::sync::Mutex<&mut [u8]>> =
        out.chunks_mut(per).map(std::sync::Mutex::new).collect();
    pool.bands(chunks.len(), &|i| {
        band(&mut chunks[i].lock().unwrap(), units)
    });
}

fn time(mut f: impl FnMut(), calls: usize) -> f64 {
    (0..5)
        .map(|_| {
            let t = Instant::now();
            for _ in 0..calls {
                f();
            }
            t.elapsed().as_secs_f64() * 1e6 / calls as f64
        })
        .fold(f64::INFINITY, f64::min)
}

fn main() {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let workers = fork_assets::setting(None, cores).unwrap_or(1);
    let pool = Pool::new(workers);
    println!("{cores} hardware threads, pool of {workers}; microseconds a call, best of five");
    println!("| bands | work a band | scoped threads | pool | one thread |");
    println!("| ---: | ---: | ---: | ---: | ---: |");
    for bands in [2usize, 4, 8] {
        for units in [1usize, 16, 128] {
            let mut out = vec![1u8; bands * 1024];
            let calls = 2000 / units.max(1) + 20;
            let s = time(|| scoped(black_box(&mut out), bands, units), calls);
            let p = time(|| pooled(&pool, black_box(&mut out), bands, units), calls);
            let one = time(|| band(black_box(&mut out), units), calls);
            println!("| {bands} | {units} KB passes | {s:.1} | {p:.1} | {one:.1} |");
        }
    }
}
