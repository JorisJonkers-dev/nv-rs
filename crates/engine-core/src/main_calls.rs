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
//!   every thread's engine shares, and main is woken. Main serves the queue in every wait it can
//!   be held in by a game thread ([`WaitSite`]: each pass of a wait for the game's objects, on
//!   the kernel lock's path and on the events' and semaphores' own, each pass of a wait for a
//!   critical section, and before a sleep), and once a frame at its safe point ([`serve`], the
//!   main loop's tick). A call so waits at most until main's next wait, sleep or frame. All of
//!   them go through [`serve_in_wait`]; `real_threads`' test `main_wait_sites` lists every place
//!   a thread parks there and fails for one that neither serves nor says why it need not
//!   (#1386: the events' and semaphores' own path did not, so an AI task thread's call waited
//!   out its limit every frame while main waited for the AI threads on a counted semaphore).
//!
//! **Re-entrancy.** A call is served nested in whatever main was doing: in the middle of a wait
//! the game made, which may itself be inside plugin code (a plugin function that called a game
//! function that waits). The call served runs below main's live frames on the plugin host's guest
//! stack and returns before main goes on, so the nesting is the same as for a plugin function a
//! game function calls back. What it runs is main's: the game functions it calls run on the main
//! thread, with main's thread id, thread-local storage and held locks, not the asking thread's.
//!
//! - Main's platform calls (#1406): every call main makes into the platform layer under the
//!   kernel or the device lock (a file read through the host's file layer, a file's attributes,
//!   memory from the system, a texture made, the loading screen's own calls), at its entry and
//!   only as an outermost call (no platform lock held yet, so no platform function is part way
//!   through). A long load is a stretch of game code with no wait in it but many platform calls:
//!   before this a call handed during it waited until the load's end or its limit. The check
//!   costs one load of a process-wide count ([`ANY_WAITING`]) when no call waits.
//!
//! **Never a hang** (real threads). The asking thread waits [`MainCalls::limit`] for main to
//! take the call up ([`WAIT_LIMIT`] unless set). When main does not (no frame is running: the
//! start-up before the first frame, the shut-down after the last; or main is blocked on something
//! the asking thread holds), the call is withdrawn and refused ([`Refused::NotServed`]). Until
//! main serves again, later calls wait [`AFTER_WITHDRAWAL`] at most (not the whole limit, not
//! nothing): a refused call answers 0 to the game, which changes what the game does, so one
//! that main would take up soon is not refused for an earlier one's sake (#1406: refused at once,
//! 15 calls that waited out the limit became 53 refused ones), and a main that stays away costs each of them that
//! short wait only. A call main has taken up is waited for without a limit: main is running it.
//! What is not covered: a call main runs that needs a lock the asking thread holds waits for
//! ever, as two threads that take two locks in opposite orders do. `NV_HANG_DUMP` (or
//! `NV_REAL_DUMP`) prints every thread's state and calls at a withdrawal: where main was.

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

/// How long a call waits after an earlier one was withdrawn, until main serves again (at most
/// [`MainCalls::limit`]).
pub const AFTER_WITHDRAWAL: Duration = Duration::from_millis(100);

/// Calls posted and not yet taken off a queue, in the whole process: the cheap check of the
/// places main passes often ([`serve_at_platform_call`]). One game runs in a process; tests that
/// run side by side only make each other's checks take the full path, which answers for its own
/// engine.
static ANY_WAITING: AtomicUsize = AtomicUsize::new(0);

/// Why a call was not run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The main thread did not take the call up within the limit.
    NotServed(Duration),
    /// The main thread serves no calls: the store was never made ([`install`]).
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

/// A place the main thread waits in with real threads, where it serves the calls handed to it
/// ([`serve_in_wait`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WaitSite {
    /// `WaitForSingleObject`, `WaitForMultipleObjects` on the kernel lock's path (`Real::block`).
    Objects,
    /// The same on events and semaphores, off the kernel lock (`real_sync`'s `wait`): the game's
    /// counted semaphores (`004424e0`) come here.
    EventOrSemaphore,
    /// `EnterCriticalSection` on a section another thread holds.
    Section,
    /// `Sleep` (the import and the thread host's).
    Sleep,
    /// The main loop's tick ([`serve`]).
    FrameTick,
    /// The entry of a platform call main makes under the kernel or the device lock
    /// ([`serve_at_platform_call`]).
    PlatformCall,
}

impl WaitSite {
    fn words(self) -> &'static str {
        match self {
            WaitSite::Objects => "a wait for objects (kernel lock's path)",
            WaitSite::EventOrSemaphore => "a wait for an event or a semaphore",
            WaitSite::Section => "a wait for a critical section",
            WaitSite::Sleep => "a sleep",
            WaitSite::FrameTick => "the frame's tick",
            WaitSite::PlatformCall => "a platform call",
        }
    }
}

/// `NV_MAIN_CALLS_LOG` (a diagnostic, off unless set to anything but `0`): one line on the error
/// stream for each call handed to main, when it is served (the asking game thread, the address
/// called, where main served it and how long it waited) or withdrawn. Read once.
fn log_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("NV_MAIN_CALLS_LOG").is_ok_and(|v| log_value(&v)))
}

/// [`log_on`]'s reading of the switch's value.
fn log_value(v: &str) -> bool {
    !matches!(v.trim(), "" | "0" | "off")
}

/// The line [`log_on`] writes for a call main served.
fn served_line(call: &Call, site: WaitSite, eax: u32) -> String {
    format!(
        "main calls: game thread {} handed {:08x} to main; served in {} after {} ms; answered {:08x}",
        call.thread,
        call.addr,
        site.words(),
        call.posted.elapsed().as_millis(),
        eax
    )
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
    /// The asking game thread's id and when it asked (for [`log_on`]'s lines).
    thread: u32,
    posted: Instant,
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
    fn new(body: Body, addr: u32, args: &[u32], thread: u32) -> Arc<Call> {
        Arc::new(Call {
            body,
            addr,
            args: args.to_vec(),
            thread,
            posted: Instant::now(),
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

    /// What the call answered, once it was run.
    fn eax(&self) -> Option<u32> {
        match *guard(&self.phase) {
            Phase::Done(r) => Some(r.eax),
            _ => None,
        }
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
    /// [`MainCalls::main`] is set.
    main_known: AtomicBool,
    /// A call ran into the limit and main has not served since: later calls wait
    /// [`AFTER_WITHDRAWAL`] at most.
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
            main_known: AtomicBool::new(false),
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

    /// On the main thread's own OS thread: a posted call unparks it from now on. Set before the
    /// queue is looked at, so a call posted before this is seen by that look, and one posted
    /// after it unparks.
    fn know_main(&self) {
        if !self.main_known.load(Ordering::Acquire) {
            *guard(&self.main) = Some(std::thread::current());
            self.main_known.store(true, Ordering::SeqCst);
        }
    }

    fn post(&self, call: &Arc<Call>) {
        let mut q = guard(&self.queue);
        q.push_back(Arc::clone(call));
        self.waiting.store(q.len(), Ordering::Release);
        ANY_WAITING.fetch_add(1, Ordering::SeqCst);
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
        if call.is_some() {
            ANY_WAITING.fetch_sub(1, Ordering::SeqCst);
        }
        call
    }

    /// The asking thread's wait: for main to take the call up until the limit, then for its end.
    fn wait(&self, call: &Call) -> Result<Ret, Refused> {
        let limit = if self.deaf.load(Ordering::Acquire) {
            self.limit().min(AFTER_WITHDRAWAL)
        } else {
            self.limit()
        };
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
    let call = Call::new(body, addr, args, crate::thread_host::current_id(e));
    if e.real.is_none() {
        // Stepped: this thread runs because main switched to it; main takes the call with the
        // turn and switches back when it is done.
        crate::thread_host::hand_to_main(Arc::clone(&call));
        return call.answer();
    }
    let Some(store) = store(e) else {
        return Err(Refused::NobodyServes);
    };
    store.post(&call);
    // Not running game code while it waits: a barrier does not wait for it, and the shared
    // extension slots it holds go back (main may need them for the call). The kernel lock goes
    // back too (a call made from under a platform function): main takes it for its own platform
    // calls, in the call and on its way to the wait that serves.
    let answer = crate::real_threads::without_kernel_lock(e, || {
        crate::real_threads::blocking(e.real.as_deref(), || store.wait(&call))
    });
    if let Err(why) = &answer {
        store.refused.fetch_add(1, Ordering::Relaxed);
        if matches!(why, Refused::NotServed(_)) {
            crate::real_threads::dump_threads_of(e, || {
                format!(
                    "main calls: game thread {}'s call into {:08x} withdrawn: {why}",
                    call.thread, call.addr
                )
            });
        }
        if log_on() {
            eprintln!(
                "main calls: game thread {} handed {:08x} to main; not served: {why}",
                call.thread, call.addr
            );
        }
    }
    answer
}

/// Runs every call that waits (real threads; on the main thread's engine). Answers how many.
fn serve_waiting(e: &mut Engine, store: &MainCalls, site: WaitSite) -> usize {
    store.deaf.store(false, Ordering::Release);
    let mut n = 0;
    while let Some(call) = store.take() {
        if call.run(e) {
            store.served.fetch_add(1, Ordering::Relaxed);
            n += 1;
            if log_on() {
                eprintln!("{}", served_line(&call, site, call.eax().unwrap_or(0)));
            }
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
    store.know_main();
    serve_waiting(e, &store, WaitSite::FrameTick)
}

/// Whether calls wait for the main thread, asked on the thread that is about to wait or sleep
/// (real threads): `false` on any thread but main's own. Names main's OS thread as the one a
/// posted call unparks, so a wait it parks in makes another pass. Two loads when none waits.
pub(crate) fn calls_wait(e: &Engine) -> bool {
    if !on_main_os_thread(e) {
        return false;
    }
    let Some(store) = e.ext_get::<Slot>().map(|s| &s.0) else {
        return false;
    };
    store.know_main();
    if store.waiting.load(Ordering::SeqCst) == 0 {
        // Main is at a place that serves: calls are taken again.
        store.deaf.store(false, Ordering::Release);
        return false;
    }
    true
}

/// A wait or a sleep of the main thread with real threads, the one way every such place serves
/// ([`WaitSite`]): runs the calls that wait, as game code (this thread runs game code here; a
/// wait that parked gives that up and takes it again around this, `real_threads`'
/// `serve_parked`), with the kernel lock given back as for game code a platform function calls
/// back.
pub(crate) fn serve_in_wait(e: &mut Engine, site: WaitSite) {
    if !calls_wait(e) {
        return;
    }
    let Some(store) = store(e) else { return };
    crate::real_threads::without_kernel_lock_mut(e, |e| serve_waiting(e, &store, site));
}

/// The entry of a platform call (real threads' kernel-locked and device-locked calls, before
/// either lock is taken): main serves the calls that wait when this is an outermost platform call
/// (#1406: a load runs no wait for a long time, but many file reads and other platform calls).
/// One load of [`ANY_WAITING`] when none waits; nothing on any other thread, nor inside another
/// platform call (it may be part way through a change of the platform's state).
#[inline]
pub(crate) fn serve_at_platform_call(e: &mut Engine) {
    if ANY_WAITING.load(Ordering::Relaxed) == 0 {
        return;
    }
    serve_at_platform_call_slow(e);
}

#[cold]
#[inline(never)]
fn serve_at_platform_call_slow(e: &mut Engine) {
    if crate::real_threads::platform_lock_held(e) {
        return;
    }
    serve_in_wait(e, WaitSite::PlatformCall);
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
