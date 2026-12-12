//! The asset services pool (nv-rs#254, docs/fork/ASSET-POOL.md): a few persistent host threads that
//! the platform layer hands pure work to (an archive's bytes read ahead, a texture's levels made, a
//! sound decoded ahead) and joins. Fork-owned, std only.
//!
//! The pool never changes what a job computes: a job is a plain function of the bytes it was
//! given, so its answer is the same bytes whichever thread runs it and whenever. What the pool
//! changes is only where and when that work runs. Two shapes:
//!
//! - [`Pool::spawn`] queues one job and gives a [`Job`] back. [`Job::join`] waits for it; a job
//!   no worker has started yet is run by the joining thread itself, so a join never waits behind
//!   a busy pool and the answer comes from the same function either way. [`Job::try_take`]
//!   answers only a finished job. Dropping a [`Job`] that has not started drops its work unrun
//!   (work read or decoded ahead that nobody asked for after all). [`Pool::spawn_detached`]
//!   queues work nobody joins (a sound decoded ahead, batch after batch).
//! - [`Pool::bands`] runs `f(0)`, ..., `f(n - 1)` (the bands of one texture level) with the
//!   calling thread taking bands too, and returns when all are done: the same split the callers
//!   made with `std::thread::scope`, without starting threads for each level.
//!
//! A panic in a job comes out of its [`Job::join`]; one in a band comes out of [`Pool::bands`]
//! after every band ended. Neither stops a worker.
//!
//! `NV_ASSET_POOL` ([`setting`]): unset, `auto` or `on`: the machine's hardware threads less the
//! game's own busy ones ([`RESERVED`]), at least one; a number: that many workers (at most
//! [`MAX_WORKERS`]); `off`, `0`, `none` or `false`: no pool, and every consumer takes its
//! original path. Read once, when [`global`] is first called; the workers start then.

use std::any::Any;
use std::collections::VecDeque;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;

/// The game's own threads that are busy in play and that the pool's default size leaves their
/// cores to: the main thread, the device (recording) thread, the queue (submit) thread and one
/// loading thread, the four busy threads `NV_PERF`'s thread line shows in play (docs/fork/PERF.md).
/// A sizing choice, not a measured optimum: `NV_ASSET_POOL=N` sets another.
pub const RESERVED: usize = 4;

/// The most workers a number in `NV_ASSET_POOL` gives.
pub const MAX_WORKERS: usize = 64;

/// The workers [`global`] starts for an `NV_ASSET_POOL` value (`None`: unset) on a machine of
/// `cores` hardware threads; `None` is no pool.
pub fn setting(value: Option<&str>, cores: usize) -> Option<usize> {
    let auto = || Some(cores.saturating_sub(RESERVED).max(1));
    let Some(v) = value.map(str::trim) else {
        return auto();
    };
    match v.to_ascii_lowercase().as_str() {
        "" | "auto" | "on" | "1x" => auto(),
        "off" | "0" | "none" | "false" | "no" => None,
        n => match n.parse::<usize>() {
            Ok(n) => Some(n.min(MAX_WORKERS)),
            // An unreadable value is the default: the switch is a speed setting, the answers are
            // the same with and without the pool.
            Err(_) => auto(),
        },
    }
}

/// The process's pool, started on the first call from `NV_ASSET_POOL` ([`setting`]); `None` when
/// the pool is off.
pub fn global() -> Option<&'static Pool> {
    static GLOBAL: OnceLock<Option<Pool>> = OnceLock::new();
    GLOBAL
        .get_or_init(|| {
            let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
            let value = std::env::var("NV_ASSET_POOL").ok();
            setting(value.as_deref(), cores).map(Pool::new)
        })
        .as_ref()
}

/// How urgent a queued job is: workers take every [`Priority::Now`] job before any
/// [`Priority::Ahead`] one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    /// A thread will wait for it soon (a band of a level being made, a read that is next).
    Now,
    /// Work done in case it is asked for (read-ahead, decode-ahead).
    Ahead,
}

/// What the pool has done so far ([`Pool::stats`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// Jobs a worker ran.
    pub jobs_on_workers: u64,
    /// Jobs their joining thread ran because no worker had started them.
    pub jobs_joined_inline: u64,
    /// Jobs dropped before any thread started them.
    pub jobs_dropped: u64,
    /// [`Pool::bands`] calls.
    pub band_calls: u64,
    /// Bands a worker ran.
    pub bands_on_workers: u64,
    /// Bands the calling thread ran.
    pub bands_on_caller: u64,
}

#[derive(Default)]
struct Counters {
    jobs_on_workers: AtomicU64,
    jobs_joined_inline: AtomicU64,
    jobs_dropped: AtomicU64,
    band_calls: AtomicU64,
    bands_on_workers: AtomicU64,
    bands_on_caller: AtomicU64,
}

/// A unit of queued work: run once by a worker (or found already taken, then nothing).
trait Task: Send + Sync {
    fn run(&self, counters: &Counters);
}

#[derive(Default)]
struct Queues {
    now: VecDeque<Arc<dyn Task>>,
    ahead: VecDeque<Arc<dyn Task>>,
    stop: bool,
}

struct Shared {
    queues: Mutex<Queues>,
    ready: Condvar,
    counters: Counters,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic never happens while a pool lock is held (jobs run unlocked), so a poisoned lock
    // holds consistent state.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// The asset services pool (module documentation).
pub struct Pool {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl std::fmt::Debug for Pool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pool")
            .field("workers", &self.threads.len())
            .finish()
    }
}

impl Pool {
    /// A pool of `workers` threads (at least one), named `nv-assets-<i>`.
    pub fn new(workers: usize) -> Pool {
        let shared = Arc::new(Shared {
            queues: Mutex::new(Queues::default()),
            ready: Condvar::new(),
            counters: Counters::default(),
        });
        let threads = (0..workers.max(1))
            .map(|i| {
                let shared = Arc::clone(&shared);
                std::thread::Builder::new()
                    .name(format!("nv-assets-{i}"))
                    .spawn(move || worker(&shared))
                    .expect("a host thread for the asset pool")
            })
            .collect();
        Pool { shared, threads }
    }

    /// The pool's worker threads.
    pub fn workers(&self) -> usize {
        self.threads.len()
    }

    /// What the pool has done so far.
    pub fn stats(&self) -> Stats {
        let c = &self.shared.counters;
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        Stats {
            jobs_on_workers: get(&c.jobs_on_workers),
            jobs_joined_inline: get(&c.jobs_joined_inline),
            jobs_dropped: get(&c.jobs_dropped),
            band_calls: get(&c.band_calls),
            bands_on_workers: get(&c.bands_on_workers),
            bands_on_caller: get(&c.bands_on_caller),
        }
    }

    fn push(&self, priority: Priority, task: Arc<dyn Task>) {
        let mut q = lock(&self.shared.queues);
        match priority {
            Priority::Now => q.now.push_back(task),
            Priority::Ahead => q.ahead.push_back(task),
        }
        drop(q);
        self.shared.ready.notify_one();
    }

    /// Queues `f` and gives its [`Job`] back (module documentation).
    pub fn spawn<T, F>(&self, priority: Priority, f: F) -> Job<T>
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
    {
        let slot = Arc::new(Slot {
            state: Mutex::new(State::Queued(Box::new(f))),
            done: Condvar::new(),
            shared: Arc::clone(&self.shared),
        });
        self.push(priority, Arc::clone(&slot) as Arc<dyn Task>);
        Job { slot }
    }

    /// Queues `f` with no [`Job`]: it runs on a worker once one is free, and nothing waits for it
    /// (a sound decoded ahead in batches, each batch queueing the next). A panic in it ends it and
    /// is counted as a job on a worker; `f` reports its own end, by its own means, to whoever
    /// reads what it made.
    pub fn spawn_detached<F>(&self, priority: Priority, f: F)
    where
        F: FnOnce() + Send + 'static,
    {
        self.push(priority, Arc::new(Detached(Mutex::new(Some(Box::new(f))))));
    }

    /// Runs `f(0)` to `f(n - 1)`, each exactly once, on the workers and this thread, and returns
    /// once every one has ended; a panic in one comes out here after that (the first one's).
    pub fn bands(&self, n: usize, f: &(dyn Fn(usize) + Sync)) {
        self.shared
            .counters
            .band_calls
            .fetch_add(1, Ordering::Relaxed);
        if n == 0 {
            return;
        }
        // SAFETY (the lifetime erased): the pointer is dereferenced only for a band claimed
        // below `n` (`Bands::take_all`), and this function returns only once all `n` claimed
        // bands have ended (the wait below, also when a band panicked), so `f` outlives every
        // use. A worker that finds the task after that claims nothing and never touches it.
        let f: *const (dyn Fn(usize) + Sync + 'static) = unsafe {
            std::mem::transmute::<
                *const (dyn Fn(usize) + Sync + '_),
                *const (dyn Fn(usize) + Sync + 'static),
            >(f)
        };
        let bands = Arc::new(Bands {
            f,
            n,
            next: AtomicUsize::new(0),
            ended: Mutex::new(0),
            all_ended: Condvar::new(),
            panic: Mutex::new(None),
        });
        for _ in 0..(n - 1).min(self.workers()) {
            self.push(Priority::Now, Arc::clone(&bands) as Arc<dyn Task>);
        }
        let mine = bands.take_all();
        self.shared
            .counters
            .bands_on_caller
            .fetch_add(mine, Ordering::Relaxed);
        let mut ended = lock(&bands.ended);
        while *ended < n {
            ended = bands
                .all_ended
                .wait(ended)
                .unwrap_or_else(|p| p.into_inner());
        }
        drop(ended);
        let panic = lock(&bands.panic).take();
        if let Some(p) = panic {
            resume_unwind(p);
        }
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        lock(&self.shared.queues).stop = true;
        self.shared.ready.notify_all();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

fn worker(shared: &Shared) {
    loop {
        let task = {
            let mut q = lock(&shared.queues);
            loop {
                if let Some(t) = q.now.pop_front().or_else(|| q.ahead.pop_front()) {
                    break t;
                }
                if q.stop {
                    return;
                }
                q = shared.ready.wait(q).unwrap_or_else(|p| p.into_inner());
            }
        };
        task.run(&shared.counters);
    }
}

/// A job nobody joins ([`Pool::spawn_detached`]).
struct Detached(Mutex<Option<Box<dyn FnOnce() + Send>>>);

impl Task for Detached {
    fn run(&self, counters: &Counters) {
        let Some(work) = lock(&self.0).take() else {
            return;
        };
        // Its panic was printed by the hook; the job's own guards (dropped in the unwind) tell its
        // readers.
        let _ = catch_unwind(AssertUnwindSafe(work));
        counters.jobs_on_workers.fetch_add(1, Ordering::Relaxed);
    }
}

type Work<T> = Box<dyn FnOnce() -> T + Send>;

enum State<T> {
    Queued(Work<T>),
    Running,
    Done(std::thread::Result<T>),
    /// Joined, or dropped unrun.
    Gone,
}

struct Slot<T> {
    state: Mutex<State<T>>,
    done: Condvar,
    shared: Arc<Shared>,
}

impl<T> Slot<T> {
    /// The work, when no thread has started it; the state is then `Running`.
    fn claim(&self) -> Option<Work<T>> {
        let mut s = lock(&self.state);
        match std::mem::replace(&mut *s, State::Running) {
            State::Queued(work) => Some(work),
            other => {
                *s = other;
                None
            }
        }
    }
}

impl<T: Send> Task for Slot<T> {
    fn run(&self, counters: &Counters) {
        let Some(work) = self.claim() else {
            return;
        };
        let answer = catch_unwind(AssertUnwindSafe(work));
        counters.jobs_on_workers.fetch_add(1, Ordering::Relaxed);
        let mut s = lock(&self.state);
        // A job dropped while it ran: nobody takes the answer.
        if matches!(*s, State::Running) {
            *s = State::Done(answer);
        }
        drop(s);
        self.done.notify_all();
    }
}

/// A job queued on the pool ([`Pool::spawn`]).
pub struct Job<T> {
    slot: Arc<Slot<T>>,
}

impl<T> std::fmt::Debug for Job<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match *lock(&self.slot.state) {
            State::Queued(_) => "queued",
            State::Running => "running",
            State::Done(_) => "done",
            State::Gone => "gone",
        };
        f.debug_tuple("Job").field(&s).finish()
    }
}

impl<T> Job<T> {
    /// The job's answer: run here when no worker has started it, else waited for; its panic, if it
    /// panicked, goes on here.
    pub fn join(self) -> T {
        if let Some(work) = self.slot.claim() {
            self.slot
                .shared
                .counters
                .jobs_joined_inline
                .fetch_add(1, Ordering::Relaxed);
            *lock(&self.slot.state) = State::Gone;
            return work();
        }
        let mut s = lock(&self.slot.state);
        loop {
            match std::mem::replace(&mut *s, State::Gone) {
                State::Done(Ok(t)) => return t,
                State::Done(Err(p)) => {
                    drop(s);
                    resume_unwind(p)
                }
                State::Running => {
                    *s = State::Running;
                    s = self.slot.done.wait(s).unwrap_or_else(|p| p.into_inner());
                }
                State::Queued(_) | State::Gone => unreachable!("claimed above, joined once"),
            }
        }
    }

    /// The answer when the job has finished (its panic goes on here), else the job back.
    pub fn try_take(self) -> Result<T, Job<T>> {
        let mut s = lock(&self.slot.state);
        match std::mem::replace(&mut *s, State::Gone) {
            State::Done(Ok(t)) => Ok(t),
            State::Done(Err(p)) => {
                drop(s);
                resume_unwind(p)
            }
            other => {
                *s = other;
                drop(s);
                Err(self)
            }
        }
    }

    /// Whether the job has finished (its answer is ready for [`Job::try_take`]).
    pub fn is_done(&self) -> bool {
        matches!(*lock(&self.slot.state), State::Done(_))
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        let mut s = lock(&self.slot.state);
        if matches!(*s, State::Queued(_)) {
            self.slot
                .shared
                .counters
                .jobs_dropped
                .fetch_add(1, Ordering::Relaxed);
        }
        // Not started: the work is dropped unrun. Running: the worker leaves its answer unkept.
        *s = State::Gone;
    }
}

struct Bands {
    /// The caller's function, valid while a claimed band runs ([`Pool::bands`]).
    f: *const (dyn Fn(usize) + Sync),
    n: usize,
    next: AtomicUsize,
    ended: Mutex<usize>,
    all_ended: Condvar,
    panic: Mutex<Option<Box<dyn Any + Send>>>,
}

// SAFETY: `f` points at a `Sync` function, called from several threads only while the caller of
// `Pool::bands` keeps it alive; the other fields are thread-safe.
unsafe impl Send for Bands {}
unsafe impl Sync for Bands {}

impl Bands {
    /// Claims and runs bands until none is left; how many this thread ran.
    fn take_all(&self) -> u64 {
        let mut ran = 0;
        loop {
            let i = self.next.fetch_add(1, Ordering::AcqRel);
            if i >= self.n {
                return ran;
            }
            // SAFETY: band `i < n` is claimed and not ended, so `Pool::bands` is still waiting.
            let f = unsafe { &*self.f };
            if let Err(p) = catch_unwind(AssertUnwindSafe(|| f(i))) {
                lock(&self.panic).get_or_insert(p);
            }
            ran += 1;
            let mut ended = lock(&self.ended);
            *ended += 1;
            if *ended == self.n {
                self.all_ended.notify_all();
            }
        }
    }
}

impl Task for Bands {
    fn run(&self, counters: &Counters) {
        let ran = self.take_all();
        counters.bands_on_workers.fetch_add(ran, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests;
