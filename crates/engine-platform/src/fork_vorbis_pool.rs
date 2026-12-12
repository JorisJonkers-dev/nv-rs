//! Fork: a sound decoded ahead on the asset services pool (`fork-assets`, `NV_ASSET_POOL`,
//! docs/fork/ASSET-POOL.md) instead of on a host thread started for each opened sound. A child
//! module of `vorbisfile`, so it works on the same queue its reads take from.
//!
//! The decoder is run in batches: a pool job decodes until it has queued [`AHEAD_BATCH`] bytes,
//! then queues the next job for the same decoder and ends, so other work (a texture's bands) gets
//! the worker between batches. A job that finds the reads more than [`AHEAD_LIMIT`] behind parks
//! the decoder in the queue and ends; the read that takes the queue back under the limit queues a
//! job for it again. Only one job per sound exists at a time and each takes the decoder by value,
//! so the calls on the decoder and the chunks queued are in the same order as on the thread
//! worker, with the same room each, and the reads answer the same bytes
//! (`the_pool_and_the_thread_worker_answer_the_same_reads`). The ends are the thread worker's: a
//! cleared file (also one parked) or a panicking decoder marks the queue lost.

use super::{lock, Event, Pcm, Shared, AHEAD_BATCH, AHEAD_LIMIT, AHEAD_SAMPLES};
use fork_assets::{Pool, Priority};
use std::sync::mpsc::Receiver;
use std::sync::Arc;

#[cfg(test)]
thread_local! {
    /// Tests: the pool this thread's sounds decode on (`Some(None)`: a thread each), in place of
    /// the process's.
    static POOL: std::cell::Cell<Option<Option<&'static Pool>>> = const { std::cell::Cell::new(None) };
}

/// The pool sounds decode ahead on; `None` (`NV_ASSET_POOL=off`): a host thread each, as before.
pub(super) fn pool() -> Option<&'static Pool> {
    #[cfg(test)]
    if let Some(p) = POOL.with(std::cell::Cell::get) {
        return p;
    }
    fork_assets::global()
}

/// Queues the next batch of `pcm` (`frame` bytes a sample frame) behind `shared`; with `hold`,
/// the batch starts decoding once it receives (the tests).
pub(super) fn start(
    pool: &'static Pool,
    pcm: Box<dyn Pcm>,
    frame: usize,
    shared: Shared,
    hold: Option<Receiver<()>>,
) {
    pool.spawn_detached(Priority::Ahead, move || {
        batch(pool, pcm, frame, shared, hold)
    });
}

/// After a read took bytes from the queue (`q`, locked): the parked decoder, when the queue is
/// back under the limit; the caller hands it to [`resume`] once the lock is given back.
pub(super) fn unpark(q: &mut super::Queue) -> Option<Box<dyn Pcm>> {
    if q.queued <= AHEAD_LIMIT && !q.cancelled {
        q.parked.take()
    } else {
        None
    }
}

/// Queues a decoder [`unpark`] gave back.
pub(super) fn resume(pcm: Box<dyn Pcm>, frame: usize, shared: &Shared) {
    let pool = pool().expect("a decoder parked on the pool");
    start(pool, pcm, frame, Arc::clone(shared), None);
}

/// Marks the queue lost when a batch ends without handing its decoder on (a cleared file or a
/// panic), as the thread worker's guard does; disarmed when the decoder is parked or passed to
/// the next batch.
struct Guard {
    shared: Shared,
    armed: bool,
}

impl Drop for Guard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut q = lock(&self.shared);
        if !q.ended {
            q.lost = true;
        }
        drop(q);
        self.shared.1.notify_all();
    }
}

fn batch(
    pool: &'static Pool,
    mut pcm: Box<dyn Pcm>,
    frame: usize,
    shared: Shared,
    hold: Option<Receiver<()>>,
) {
    let mut guard = Guard {
        shared: Arc::clone(&shared),
        armed: true,
    };
    if let Some(hold) = hold {
        let _ = hold.recv();
    }
    let mut buffer = vec![0u8; AHEAD_SAMPLES * frame];
    let mut made = 0;
    loop {
        {
            let mut q = lock(&shared);
            if q.cancelled {
                return;
            }
            if q.queued > AHEAD_LIMIT {
                q.parked = Some(pcm);
                guard.armed = false;
                return;
            }
        }
        if made >= AHEAD_BATCH {
            guard.armed = false;
            start(pool, pcm, frame, shared, None);
            return;
        }
        let n = pcm.read(&mut buffer);
        assert!(
            n < buffer.len() as i64,
            "the sound decoder gave {n} bytes at once: more than a block can hold"
        );
        let mut q = lock(&shared);
        if n > 0 {
            q.queued += n as usize;
            made += n as usize;
            q.events
                .push_back(Event::Chunk(buffer[..n as usize].to_vec()));
        } else {
            q.ended = true;
            q.events.push_back(Event::End(n as i32, pcm));
            drop(q);
            shared.1.notify_all();
            return;
        }
        drop(q);
        shared.1.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Ahead, Read};
    use super::*;

    /// A decoder of `blocks` blocks of `samples` sample frames each (`channels` 16-bit samples a
    /// frame, values from a counter), then the end; one block a call, as the decoder fetches.
    struct Blocks {
        left: usize,
        samples: usize,
        channels: usize,
        ready: usize,
        n: u16,
    }

    impl Pcm for Blocks {
        fn read(&mut self, buffer: &mut [u8]) -> i64 {
            if self.ready == 0 {
                if self.left == 0 {
                    return 0;
                }
                self.left -= 1;
                self.ready = self.samples;
            }
            let frame = 2 * self.channels;
            let frames = self.ready.min(buffer.len() / frame);
            for b in buffer[..frames * frame].chunks_mut(2) {
                self.n = self.n.wrapping_mul(31).wrapping_add(7);
                b.copy_from_slice(&self.n.to_le_bytes());
            }
            self.ready -= frames;
            (frames * frame) as i64
        }
    }

    /// Every `ov_read` answer (and its bytes) of reads of `length` until the end.
    fn read_all(mut ahead: Ahead, length: usize) -> Vec<(i32, Vec<u8>)> {
        let mut out = Vec::new();
        let mut got = Vec::new();
        loop {
            match ahead.read(&mut out, length) {
                Read::Done(n) => got.push((n, out[..n.max(0) as usize].to_vec())),
                Read::End(n, _) => {
                    got.push((n, Vec::new()));
                    return got;
                }
                Read::Pending => std::thread::yield_now(),
            }
        }
    }

    fn with_pool<T>(pool: Option<&'static Pool>, f: impl FnOnce() -> T) -> T {
        POOL.with(|p| p.set(Some(pool)));
        let t = f();
        POOL.with(|p| p.set(None));
        t
    }

    /// The same reads on the pool and on the thread worker, for a short sound and for one far
    /// past the limit ahead (24 MB of samples: the pool's job parks and is queued again).
    #[test]
    fn the_pool_and_the_thread_worker_answer_the_same_reads() {
        let pool: &'static Pool = Box::leak(Box::new(Pool::new(2)));
        for (blocks, samples, channels, length) in
            [(50, 1024, 1, 4096), (100, 60000, 2, 1 << 16), (3, 7, 2, 5)]
        {
            let make = || {
                Box::new(Blocks {
                    left: blocks,
                    samples,
                    channels,
                    ready: 0,
                    n: 1,
                })
            };
            let frame = 2 * channels;
            let on_pool = with_pool(Some(pool), || {
                read_all(Ahead::start(make(), frame, None), length)
            });
            let on_thread = with_pool(None, || read_all(Ahead::start(make(), frame, None), length));
            assert!(on_pool == on_thread, "{blocks} blocks of {samples}");
            let bytes: usize = on_pool.iter().map(|(_, b)| b.len()).sum();
            assert_eq!(bytes, blocks * samples * frame);
        }
        assert!(pool.stats().jobs_on_workers > 2, "batches ran on the pool");
    }

    /// A sound read slowly parks its decoder at the limit (no job, no worker held) and goes on
    /// when the reads take the queue back under it.
    #[test]
    fn a_decoder_far_ahead_parks_and_resumes() {
        let pool: &'static Pool = Box::leak(Box::new(Pool::new(1)));
        let ahead = with_pool(Some(pool), || {
            Ahead::start(
                Box::new(Blocks {
                    left: 100,
                    samples: 60000,
                    channels: 2,
                    ready: 0,
                    n: 1,
                }),
                4,
                None,
            )
        });
        let shared = Arc::clone(&ahead.shared);
        while lock(&shared).parked.is_none() {
            std::thread::yield_now();
        }
        assert!(lock(&shared).queued > AHEAD_LIMIT);
        // The worker is free meanwhile.
        assert_eq!(pool.spawn(Priority::Now, || 3).join(), 3);
        let got = with_pool(Some(pool), || read_all(ahead, 1 << 16));
        let bytes: usize = got.iter().map(|(_, b)| b.len()).sum();
        assert_eq!(bytes, 100 * 60000 * 4);
    }
}
