// SPDX-License-Identifier: GPL-3.0-only
//! Calls a game thread hands to the main thread (#1376, ADR-0018 "Plugin code off the main
//! thread").
//!
//! Plugin code runs on the game's main thread only: the plugin host keeps one x86 interpreter
//! state (one guest stack, one thread block with its SEH chain and thread-local storage, one C
//! runtime) on the main thread's engine. The game still calls plugin code from its other threads:
//! a function a plugin wrote into a game vtable is called by whichever thread makes the virtual
//! call (kNVSE.dll and Alpha Fixes.dll on a `BSThread` under `0078d490`, lStewieAl's Tweaks on a
//! loader thread). Such a call is handed over here: the calling thread posts it and waits, the
//! main thread runs it as its own and gives the answer back. The plugin's code so runs one call
//! at a time, on the thread whose state the host keeps, as a single-threaded apartment's calls
//! do.
//!
//! **Where the main thread serves.**
//! - Stepped threads ([`crate::thread_host`], the tests' and the scene runs' mode): a game
//!   thread runs only while main waits for it inside a switch, so the thread gives its turn back
//!   with the call, main runs it right there, at the depth it switched from, and switches back
//!   with the answer. Nothing can deadlock: whoever asks is the thread main is waiting on.
//! - Real threads ([`crate::real_threads`], the default in play): the call goes into a queue
//!   every thread's engine shares, and main is woken. Main serves the queue where it waits for
//!   the game's objects (`WaitForSingleObject`, `WaitForMultipleObjects`: each pass of the wait),
//!   where it sleeps, and once a frame at its safe point ([`serve`], the main loop's tick). A
//!   call so waits at most until main's next wait, sleep or frame.
//!
//! **Re-entrancy.** A call is served nested in whatever main was doing: in the middle of a wait
//! the game made, which may itself be inside plugin code (a plugin function that called a game
//! function that waits). The call served runs below main's live frames on the plugin host's guest
//! stack and returns before main goes on, so the nesting is the same as for a plugin function a
//! game function calls back. What it runs is main's: the game functions it calls run on the main
//! thread, with main's thread id, thread-local storage and held locks, not the asking thread's.
//!
//! **Never a hang** (real threads). The asking thread waits [`MainCalls::limit`] for main to
//! take the call up ([`WAIT_LIMIT`] unless set). When main does not (no frame is running: the
//! start-up before the first frame, the shut-down after the last; or main is blocked on something
//! the asking thread holds), the call is withdrawn and refused ([`Refused::NotServed`]), and
//! later calls are refused at once ([`Refused::NobodyServes`]) until main serves again. A call
//! main has taken up is waited for without a limit: main is running it. What is not covered: a
//! call main runs that needs a lock the asking thread holds waits for ever, as two threads that
//! take two locks in opposite orders do.

use crate::{Engine, Ret};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// What runs on the main thread: the main thread's engine, the address called and the argument
/// words (the uniform form of [`crate::foreign_code::Entry`]).
pub type Body = fn(&mut Engine, u32, &[u32]) -> Ret;

/// How long a call waits for the main thread to take it up before it is refused.
pub const WAIT_LIMIT: Duration = Duration::from_secs(10);

/// Why a call was not run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The main thread did not take the call up within the limit.
    NotServed(Duration),
    /// The main thread serves no calls: an earlier call ran into the limit and main has not
    /// served since, or the store was never made ([`install`]).
    NobodyServes,
    /// The main thread stopped while it ran the call.
    MainStopped,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::NotServed(limit) => write!(
                f,
                "the main thread did not take the call up within {} ms (no frame is running, or \
                 it waits for this thread)",
                limit.as_millis()
            ),
            Refused::NobodyServes => {
                f.write_str("the main thread serves no calls (no frame is running)")
            }
            Refused::MainStopped => f.write_str("the main thread stopped in the call"),
        }
    }
}

/// Where a posted call is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Posted,
    Running,
    Done(Ret),
    /// The asking thread gave up before main took it.
    Withdrawn,
    /// Main stopped (a panic) while it ran it.
    Failed,
}

/// One call handed to the main thread.
pub(crate) struct Call {
    body: Body,
    addr: u32,
    args: Vec<u32>,
    phase: Mutex<Phase>,
    moved: Condvar,
}

impl std::fmt::Debug for Call {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Call({:08x})", self.addr)
    }
}

fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Call {
    fn new(body: Body, addr: u32, args: &[u32]) -> Arc<Call> {
        Arc::new(Call {
            body,
            addr,
            args: args.to_vec(),
            phase: Mutex::new(Phase::Posted),
            moved: Condvar::new(),
        })
    }

    /// On the main thread: runs the call unless it was withdrawn (then `false`), and tells the
    /// asking thread. If the body stops (a panic), the asking thread is told so and the stop
    /// goes on.
    pub(crate) fn run(&self, e: &mut Engine) -> bool {
        {
            let mut p = guard(&self.phase);
            if *p != Phase::Posted {
                return false;
            }
            *p = Phase::Running;
        }
        struct Tell<'a>(&'a Call, Phase);
        impl Drop for Tell<'_> {
            fn drop(&mut self) {
                *guard(&self.0.phase) = self.1;
                self.0.moved.notify_all();
            }
        }
        let mut tell = Tell(self, Phase::Failed);
        tell.1 = Phase::Done((self.body)(e, self.addr, &self.args));
        true
    }

    /// The answer of a call that was run.
    fn answer(&self) -> Result<Ret, Refused> {
        match *guard(&self.phase) {
            Phase::Done(r) => Ok(r),
            _ => Err(Refused::MainStopped),
        }
    }
}

/// The calls waiting for the main thread; one for the game, shared by every thread's engine.
pub struct MainCalls {
    queue: Mutex<VecDeque<Arc<Call>>>,
    waiting: AtomicUsize,
    /// The main thread's OS thread, once it has served at its safe point: unparked when a call
    /// is posted, so a wait it is parked in makes another pass.
    main: Mutex<Option<std::thread::Thread>>,
    /// A call ran into the limit and main has not served since.
    deaf: AtomicBool,
    limit_ms: AtomicU64,
    served: AtomicU64,
    refused: AtomicU64,
}

impl Default for MainCalls {
    fn default() -> Self {
        MainCalls {
            queue: Mutex::default(),
            waiting: AtomicUsize::new(0),
            main: Mutex::default(),
            deaf: AtomicBool::new(false),
            limit_ms: AtomicU64::new(WAIT_LIMIT.as_millis() as u64),
            served: AtomicU64::new(0),
            refused: AtomicU64::new(0),
        }
    }
}

impl MainCalls {
    /// How long a call waits for main to take it up.
    pub fn limit(&self) -> Duration {
        Duration::from_millis(self.limit_ms.load(Ordering::Relaxed))
    }

    fn post(&self, call: &Arc<Call>) {
        let mut q = guard(&self.queue);
        q.push_back(Arc::clone(call));
        self.waiting.store(q.len(), Ordering::Release);
        drop(q);
        if let Some(main) = guard(&self.main).as_ref() {
            main.unpark();
        }
    }

    fn take(&self) -> Option<Arc<Call>> {
        if self.waiting.load(Ordering::Acquire) == 0 {
            return None;
        }
        let mut q = guard(&self.queue);
        let call = q.pop_front();
        self.waiting.store(q.len(), Ordering::Release);
        call
    }

    /// The asking thread's wait: for main to take the call up until the limit, then for its end.
    fn wait(&self, call: &Call) -> Result<Ret, Refused> {
        let limit = self.limit();
        let until = Instant::now() + limit;
        let mut p = guard(&call.phase);
        loop {
            match *p {
                Phase::Done(r) => return Ok(r),
                Phase::Failed | Phase::Withdrawn => return Err(Refused::MainStopped),
                Phase::Running => {
                    p = call.moved.wait(p).unwrap_or_else(PoisonError::into_inner);
                }
                Phase::Posted => {
                    let left = until.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        *p = Phase::Withdrawn;
                        self.deaf.store(true, Ordering::Release);
                        return Err(Refused::NotServed(limit));
                    }
                    p = call
                        .moved
                        .wait_timeout(p, left)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                }
            }
        }
    }
}

/// The slot's value: the store behind a counted pointer, so a thread can wait on it without
/// borrowing its engine.
#[derive(Default)]
struct Slot(Arc<MainCalls>);

/// Makes the store (before the game's threads start, so every thread's engine shares it).
pub fn install(e: &mut Engine) {
    e.ext_free::<Slot>();
}

fn store(e: &Engine) -> Option<Arc<MainCalls>> {
    e.ext_get::<Slot>().map(|s| Arc::clone(&s.0))
}

/// Sets how long a call waits for the main thread to take it up ([`WAIT_LIMIT`] otherwise).
pub fn set_wait_limit(e: &mut Engine, limit: Duration) {
    install(e);
    if let Some(s) = store(e) {
        s.limit_ms
            .store(limit.as_millis() as u64, Ordering::Relaxed);
    }
}

/// (calls served, calls refused) with real threads so far.
pub fn counts(e: &Engine) -> (u64, u64) {
    store(e).map_or((0, 0), |s| {
        (
            s.served.load(Ordering::Relaxed),
            s.refused.load(Ordering::Relaxed),
        )
    })
}

/// Runs `body(main's engine, addr, args)` on the main thread and answers what it answered. On
/// the main thread it just runs. On another game thread the call is handed over and this thread
/// waits (module documentation); `Err` says why it was not run.
pub fn run_on_main(e: &mut Engine, body: Body, addr: u32, args: &[u32]) -> Result<Ret, Refused> {
    if crate::thread_host::on_main(e) {
        return Ok(body(e, addr, args));
    }
    let call = Call::new(body, addr, args);
    if e.real.is_none() {
        // Stepped: this thread runs because main switched to it; main takes the call with the
        // turn and switches back when it is done.
        crate::thread_host::hand_to_main(Arc::clone(&call));
        return call.answer();
    }
    let Some(store) = store(e) else {
        return Err(Refused::NobodyServes);
    };
    if store.deaf.load(Ordering::Acquire) {
        store.refused.fetch_add(1, Ordering::Relaxed);
        return Err(Refused::NobodyServes);
    }
    store.post(&call);
    // Not running game code while it waits: a barrier does not wait for it, and the shared
    // extension slots it holds go back (main may need them for the call).
    let answer = crate::real_threads::blocking(e.real.as_deref(), || store.wait(&call));
    if answer.is_err() {
        store.refused.fetch_add(1, Ordering::Relaxed);
    }
    answer
}

/// Runs every call that waits (real threads; on the main thread's engine). Answers how many.
fn serve_waiting(e: &mut Engine, store: &MainCalls) -> usize {
    store.deaf.store(false, Ordering::Release);
    let mut n = 0;
    while let Some(call) = store.take() {
        if call.run(e) {
            store.served.fetch_add(1, Ordering::Relaxed);
            n += 1;
        }
    }
    n
}

/// The main thread's safe point (the main loop's tick, once a frame): runs the calls that wait.
/// The first call here names the OS thread a posted call wakes. Nothing on another thread or
/// with stepped threads (their calls are served inside the switch).
pub fn serve(e: &mut Engine) -> usize {
    if e.real.is_none() || !on_main_os_thread(e) {
        return 0;
    }
    let Some(store) = store(e) else { return 0 };
    {
        let mut main = guard(&store.main);
        if main.is_none() {
            *main = Some(std::thread::current());
        }
    }
    serve_waiting(e, &store)
}

/// A wait or a sleep of the main thread with real threads (`Real::block`'s passes,
/// `Real::sleep`): runs the calls that wait, with the kernel lock given back as for game code a
/// platform function calls back. One load when none waits.
pub(crate) fn serve_in_wait(e: &mut Engine) {
    if !on_main_os_thread(e) {
        return;
    }
    let Some(store) = store(e) else { return };
    if store.waiting.load(Ordering::Acquire) == 0 {
        store.deaf.store(false, Ordering::Release);
        return;
    }
    crate::real_threads::without_kernel_lock_mut(e, |e| serve_waiting(e, &store));
}

/// Whether this is the main game thread itself: its engine, and not a helper that runs a job
/// with it (the drawing, scene, Havok and pool helpers) nor another game thread.
fn on_main_os_thread(e: &Engine) -> bool {
    crate::thread_host::on_main(e)
        && !crate::real_threads::on_other_game_thread()
        && !crate::real_threads::on_draw_helper()
        && !crate::real_threads::on_scene_helper()
        && !crate::real_threads::on_havok_helper()
        && !crate::real_threads::on_pool_helper()
}

#[cfg(test)]
#[path = "main_calls_tests.rs"]
mod tests;
