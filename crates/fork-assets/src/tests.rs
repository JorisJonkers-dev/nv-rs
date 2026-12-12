use super::*;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::time::Duration;

/// Holds every worker of `pool` in a job until the sender is dropped; returns once all of them
/// are held.
fn hold_workers(pool: &Pool) -> (mpsc::Sender<()>, Vec<Job<()>>) {
    let (tx, rx) = mpsc::channel::<()>();
    let rx = Arc::new(Mutex::new(rx));
    let (started_tx, started_rx) = mpsc::channel();
    let jobs = (0..pool.workers())
        .map(|_| {
            let rx = Arc::clone(&rx);
            let started = started_tx.clone();
            pool.spawn(Priority::Now, move || {
                started.send(()).unwrap();
                // Each held worker waits for the sender to go; the receiver is shared.
                loop {
                    let r = rx.lock().unwrap().recv_timeout(Duration::from_millis(1));
                    if let Err(mpsc::RecvTimeoutError::Disconnected) = r {
                        return;
                    }
                }
            })
        })
        .collect();
    for _ in 0..pool.workers() {
        started_rx.recv().unwrap();
    }
    (tx, jobs)
}

#[test]
fn the_setting_sizes_the_pool() {
    assert_eq!(setting(None, 16), Some(12));
    assert_eq!(setting(Some("auto"), 16), Some(12));
    assert_eq!(setting(Some(" On "), 8), Some(4));
    assert_eq!(setting(None, 4), Some(1), "at least one worker");
    assert_eq!(setting(None, 1), Some(1));
    assert_eq!(setting(Some("3"), 16), Some(3));
    assert_eq!(setting(Some("1000"), 16), Some(MAX_WORKERS));
    for off in ["off", "0", "none", "FALSE", "no"] {
        assert_eq!(setting(Some(off), 16), None, "{off}");
    }
    assert_eq!(
        setting(Some("lots"), 16),
        Some(12),
        "unreadable: the default"
    );
}

#[test]
fn a_job_answers_on_a_worker() {
    let pool = Pool::new(2);
    let caller = std::thread::current().id();
    let job = pool.spawn(Priority::Now, move || {
        (
            std::thread::current().id(),
            std::thread::current().name().map(String::from),
        )
    });
    // Let a worker take it before the join.
    while !job.is_done() {
        std::thread::yield_now();
    }
    let (ran_on, name) = job.join();
    assert_ne!(ran_on, caller);
    assert!(name.unwrap().starts_with("nv-assets-"));
    assert_eq!(pool.stats().jobs_on_workers, 1);
}

#[test]
fn many_jobs_give_the_same_answers_as_inline() {
    let pool = Pool::new(3);
    let work = |i: u64| {
        (0..1000u64).fold(i, |a, x| {
            a.wrapping_mul(6364136223846793005).wrapping_add(x)
        })
    };
    let jobs: Vec<_> = (0..200u64)
        .map(|i| pool.spawn(Priority::Ahead, move || work(i)))
        .collect();
    let got: Vec<u64> = jobs.into_iter().map(Job::join).collect();
    let want: Vec<u64> = (0..200u64).map(work).collect();
    assert_eq!(got, want);
    let s = pool.stats();
    assert_eq!(s.jobs_on_workers + s.jobs_joined_inline, 200);
}

#[test]
fn a_join_runs_a_job_no_worker_started_on_the_joining_thread() {
    let pool = Pool::new(1);
    let (release, held) = hold_workers(&pool);
    let caller = std::thread::current().id();
    let job = pool.spawn(Priority::Now, move || std::thread::current().id());
    assert_eq!(job.join(), caller);
    assert_eq!(pool.stats().jobs_joined_inline, 1);
    drop(release);
    held.into_iter().for_each(Job::join);
}

#[test]
fn now_jobs_go_before_ahead_jobs() {
    let pool = Pool::new(1);
    let (release, held) = hold_workers(&pool);
    let order = Arc::new(Mutex::new(Vec::new()));
    let push = |name: &'static str| {
        let order = Arc::clone(&order);
        move || order.lock().unwrap().push(name)
    };
    let a = pool.spawn(Priority::Ahead, push("ahead 1"));
    let b = pool.spawn(Priority::Ahead, push("ahead 2"));
    let c = pool.spawn(Priority::Now, push("now"));
    drop(release);
    held.into_iter().for_each(Job::join);
    for j in [a, b, c] {
        while !j.is_done() {
            std::thread::yield_now();
        }
    }
    assert_eq!(*order.lock().unwrap(), ["now", "ahead 1", "ahead 2"]);
}

#[test]
fn a_job_dropped_before_it_started_never_runs() {
    let pool = Pool::new(1);
    let (release, held) = hold_workers(&pool);
    let ran = Arc::new(AtomicBool::new(false));
    let r = Arc::clone(&ran);
    drop(pool.spawn(Priority::Ahead, move || r.store(true, Ordering::SeqCst)));
    drop(release);
    held.into_iter().for_each(Job::join);
    // A job queued after it runs, so the dropped one was passed by then.
    pool.spawn(Priority::Ahead, || ()).join();
    std::thread::sleep(Duration::from_millis(5));
    assert!(!ran.load(Ordering::SeqCst));
    assert_eq!(pool.stats().jobs_dropped, 1);
}

#[test]
fn try_take_answers_only_a_finished_job() {
    let pool = Pool::new(1);
    let (release, held) = hold_workers(&pool);
    let job = pool.spawn(Priority::Now, || 7);
    let job = job.try_take().expect_err("not started");
    drop(release);
    held.into_iter().for_each(Job::join);
    let mut job = job;
    loop {
        match job.try_take() {
            Ok(v) => break assert_eq!(v, 7),
            Err(j) => {
                job = j;
                std::thread::yield_now();
            }
        }
    }
}

#[test]
fn a_panicking_job_panics_its_join_and_the_worker_goes_on() {
    let pool = Pool::new(1);
    let job = pool.spawn(Priority::Now, || -> u32 { panic!("a bad file") });
    while !job.is_done() {
        std::thread::yield_now();
    }
    let e = catch_unwind(AssertUnwindSafe(|| job.join())).unwrap_err();
    assert_eq!(e.downcast_ref::<&str>(), Some(&"a bad file"));
    let next = pool.spawn(Priority::Now, || 5);
    while !next.is_done() {
        std::thread::yield_now();
    }
    assert_eq!(next.join(), 5);
}

#[test]
fn bands_run_each_index_once_across_threads() {
    let pool = Pool::new(3);
    let n = 64;
    let hits: Vec<AtomicUsize> = (0..n).map(|_| AtomicUsize::new(0)).collect();
    let threads = Mutex::new(std::collections::HashSet::new());
    pool.bands(n, &|i| {
        hits[i].fetch_add(1, Ordering::Relaxed);
        threads.lock().unwrap().insert(std::thread::current().id());
        // Long enough that the workers get bands too.
        std::thread::sleep(Duration::from_millis(1));
    });
    assert!(hits.iter().all(|h| h.load(Ordering::Relaxed) == 1));
    assert!(threads.lock().unwrap().len() > 1, "the workers took bands");
    let s = pool.stats();
    assert_eq!(s.bands_on_workers + s.bands_on_caller, n as u64);
    assert_eq!(s.band_calls, 1);
}

#[test]
fn bands_write_the_bytes_one_thread_writes() {
    // The shape the texture callers use: an output split into chunks, one band per chunk.
    let make = |i: usize, chunk: &mut [u8]| {
        for (k, b) in chunk.iter_mut().enumerate() {
            *b = (i * 31 + k * 7) as u8;
        }
    };
    let mut one = vec![0u8; 4096];
    for (i, c) in one.chunks_mut(100).enumerate() {
        make(i, c);
    }
    let pool = Pool::new(4);
    let mut out = vec![0u8; 4096];
    let chunks: Vec<Mutex<&mut [u8]>> = out.chunks_mut(100).map(Mutex::new).collect();
    pool.bands(chunks.len(), &|i| make(i, &mut chunks[i].lock().unwrap()));
    drop(chunks);
    assert_eq!(out, one);
}

#[test]
fn bands_finish_on_the_caller_when_every_worker_is_busy() {
    let pool = Pool::new(2);
    let (release, held) = hold_workers(&pool);
    let sum = AtomicUsize::new(0);
    pool.bands(10, &|i| {
        sum.fetch_add(i, Ordering::Relaxed);
    });
    assert_eq!(sum.load(Ordering::Relaxed), 45);
    assert_eq!(pool.stats().bands_on_caller, 10);
    drop(release);
    held.into_iter().for_each(Job::join);
}

#[test]
fn a_panicking_band_panics_the_call_after_every_band_ended() {
    let pool = Pool::new(2);
    let ended = AtomicUsize::new(0);
    let e = catch_unwind(AssertUnwindSafe(|| {
        pool.bands(8, &|i| {
            if i == 3 {
                panic!("band 3");
            }
            std::thread::sleep(Duration::from_millis(1));
            ended.fetch_add(1, Ordering::SeqCst);
        })
    }))
    .unwrap_err();
    assert_eq!(e.downcast_ref::<&str>(), Some(&"band 3"));
    assert_eq!(ended.load(Ordering::SeqCst), 7);
    // The workers are still there.
    let sum = AtomicUsize::new(0);
    pool.bands(4, &|i| {
        sum.fetch_add(i, Ordering::Relaxed);
    });
    assert_eq!(sum.load(Ordering::Relaxed), 6);
}

#[test]
fn bands_inside_bands_finish() {
    let pool = Pool::new(2);
    let sum = AtomicUsize::new(0);
    pool.bands(4, &|i| {
        pool.bands(4, &|j| {
            sum.fetch_add(i * 4 + j, Ordering::Relaxed);
        })
    });
    assert_eq!(sum.load(Ordering::Relaxed), (0..16).sum());
}

#[test]
fn zero_and_one_band() {
    let pool = Pool::new(1);
    pool.bands(0, &|_| unreachable!());
    let caller = std::thread::current().id();
    pool.bands(1, &|_| assert_eq!(std::thread::current().id(), caller));
    assert_eq!(pool.stats().bands_on_caller, 1);
}

#[test]
fn dropping_the_pool_ends_its_threads() {
    let pool = Pool::new(3);
    let job = pool.spawn(Priority::Ahead, || 1);
    assert_eq!(job.join(), 1);
    drop(pool);
}

#[test]
fn a_detached_job_runs_and_a_panic_in_one_leaves_the_worker() {
    let pool = Pool::new(1);
    pool.spawn_detached(Priority::Ahead, || panic!("a detached panic"));
    let (tx, rx) = mpsc::channel();
    pool.spawn_detached(Priority::Ahead, move || {
        tx.send(std::thread::current().id()).unwrap()
    });
    let ran_on = rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_ne!(ran_on, std::thread::current().id());
    // Both counted: the panicking one too.
    while pool.stats().jobs_on_workers < 2 {
        std::thread::yield_now();
    }
}
