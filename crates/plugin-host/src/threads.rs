// SPDX-License-Identifier: GPL-3.0-only
//! Threads a plugin starts (`CreateThread`, which a `std::thread` or `_beginthreadex` ends in):
//! nv-rs#1392, ADR-0018 "Threads a plugin starts".
//!
//! Plugin code runs on the game's main thread only (#1383): the host keeps one interpreter
//! state, and its Windows layer answers for one thread. So a thread a plugin starts is not a
//! second thread. It is a task the main thread runs to its end at a defined point:
//!
//! - **Created**: `CreateThread` answers a handle and a thread id of its own and runs nothing.
//! - **Run**: when the outermost call into plugin code that was running returns (the message
//!   handler, the command, the hook that started the thread), before the game goes on, the
//!   thread's function runs from its start to its return (or its `ExitThread`), as any call into
//!   the plugin does, with a call's instruction budget. If the starter waits for it first
//!   (`WaitForSingleObject` on its handle, which a `std::thread::join` ends in), it runs there.
//! - **Ended**: its handle is signalled and `GetExitCodeThread` answers its result; before
//!   that, `STILL_ACTIVE`.
//!
//! While it runs, `GetCurrentThreadId` answers its id, so the plugin's own "is this the thread
//! I am joining" checks and the mutex owner ([`crate::msvcp`]) see a thread of its own. Its
//! thread-local storage and its C runtime's per-thread block are the main thread's.
//!
//! What cannot work this way is a thread that does not return: a worker that waits for work,
//! a watcher that sleeps and looks again. Nothing else runs while it does, so nothing it waits
//! for can happen. It is detected and ended, never run for ever:
//!
//! - a wait that only another thread could end (`SleepConditionVariableSRW`, an endless
//!   `WaitForSingleObject` on an event that is not set, or [`SLEEP_LIMIT`] calls of `Sleep`) ends
//!   the thread there with one report line; the plugin goes on without it, and work handed to
//!   that thread later does not run;
//! - a body that uses up a call's instruction budget, faults or throws stops as any call into
//!   the plugin does: the plugin is marked failed.
//!
//! Read from kNVSE.dll (the one local DLL that starts a thread at a start): its handler of the
//! `DeferredInit` message starts a `std::thread` whose body loads the animation files once,
//! sets a "loaded" byte and returns; the C runtime linked into the DLL then calls `ExitThread`.

use crate::crt::rt;
use crate::winapi_more::who;
use crate::x86::Stop;
use crate::{call_guest, current, fail, report, state, MAIN_THREAD_ID};
use engine_core::prelude::*;

/// The exit code of a thread that has not ended (`STILL_ACTIVE`).
pub(crate) const STILL_ACTIVE: u32 = 259;
/// `CreateThread`'s flag for a thread that starts suspended.
const CREATE_SUSPENDED: u32 = 4;
const ERROR_NOT_SUPPORTED: u32 = 50;
/// Calls of `Sleep` after which a started thread counts as one that waits for another thread.
pub(crate) const SLEEP_LIMIT: u32 = 1000;
/// The most threads one hand-over to the game runs (a thread that starts a thread that starts a
/// thread ...): the rest stay for the next.
const RUNS_AT_ONCE: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Run {
    /// Made, its function not started.
    Pending,
    /// Its function runs now.
    Running,
    /// Its function returned (or called `ExitThread`) with this code.
    Done(u32),
    /// Stopped before its end: it waited for another thread, or its plugin failed.
    Ended,
}

#[derive(Clone, Debug)]
struct Thread {
    handle: u32,
    id: u32,
    start: u32,
    param: u32,
    plugin: usize,
    run: Run,
    sleeps: u32,
    /// `CloseHandle` was called on its handle (a detached `std::thread`): it still runs.
    closed: bool,
}

/// The threads plugins started, and the one whose function runs now.
#[derive(Default)]
pub(crate) struct Threads {
    list: Vec<Thread>,
    running: Option<usize>,
}

fn by_handle(e: &mut Engine, handle: u32) -> Option<usize> {
    state(e)
        .threads
        .list
        .iter()
        .position(|t| t.handle == handle && !t.closed)
}

/// The id of the thread whose code runs: a started thread's own while its function runs, else
/// the main thread's.
pub(crate) fn current_id(e: &mut Engine) -> u32 {
    let th = &state(e).threads;
    th.running.map_or(MAIN_THREAD_ID, |i| th.list[i].id)
}

/// Whether a started thread's function runs now.
pub(crate) fn in_thread(e: &mut Engine) -> bool {
    state(e).threads.running.is_some()
}

/// `CreateThread(security, stack_size, start, parameter, flags, id_out)`: the thread as a task
/// for the main thread (the module's text). A suspended thread is refused as before
/// (`ERROR_NOT_SUPPORTED`): `ResumeThread` is not offered.
pub(crate) fn create_thread(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let file = who(e);
    if a[4] & CREATE_SUSPENDED != 0 {
        report(
            e,
            format!(
                "{file}: CreateThread({:#010x}) refused: a thread that starts suspended is not \
                 offered (plugin code runs on the game's thread)",
                a[2]
            ),
        );
        rt(e).last_error = ERROR_NOT_SUPPORTED;
        return Ok(0);
    }
    let plugin = current(e)?;
    let handle = e.mem.alloc(4);
    let th = &mut state(e).threads;
    // Ids of their own: never the main thread's, never 0.
    let id = 0x1000 + 4 * th.list.len() as u32;
    th.list.push(Thread {
        handle,
        id,
        start: a[2],
        param: a[3],
        plugin,
        run: Run::Pending,
        sleeps: 0,
        closed: false,
    });
    if a[5] != 0 {
        crate::crt::wr(e, a[5], &id.to_le_bytes())?;
    }
    report(
        e,
        format!(
            "{file}: CreateThread({:#010x}): no second thread runs plugin code; its function \
             runs on the game's thread when the call that started it returns (thread {id:#x})",
            a[2]
        ),
    );
    Ok(handle)
}

/// Runs the pending thread `idx` to its end.
fn run(e: &mut Engine, idx: usize) {
    let (start, param, plugin, id) = {
        let t = &mut state(e).threads.list[idx];
        t.run = Run::Running;
        (t.start, t.param, t.plugin, t.id)
    };
    if state(e).plugins[plugin].failed.is_some() {
        state(e).threads.list[idx].run = Run::Ended;
        return;
    }
    let outer = state(e).threads.running.replace(idx);
    let r = call_guest(e, plugin, start, &[param]);
    state(e).threads.running = outer;
    let run = match r {
        Ok(code) | Err(Stop::ThreadExit(code)) => Run::Done(code),
        Err(Stop::ThreadWaits(what)) => {
            let file = state(e).plugins[plugin].file.clone();
            report(
                e,
                format!(
                    "{file}: thread {id:#x} (started at {start:#010x}) waits for another thread \
                     ({what}); no second thread runs plugin code, so it ends here: the plugin \
                     goes on without it and work handed to it later does not run"
                ),
            );
            Run::Ended
        }
        Err(stop) => {
            fail(e, plugin, &format!("thread {id:#x}"), &stop);
            Run::Ended
        }
    };
    state(e).threads.list[idx].run = run;
}

/// The defined point: the outermost call into plugin code has returned. Every thread started
/// and not yet run runs now, in the order they were started.
pub(crate) fn drain(e: &mut Engine) {
    let st = state(e);
    if st.threads.running.is_some() || !st.running.is_empty() {
        return;
    }
    for _ in 0..RUNS_AT_ONCE {
        let Some(idx) = state(e)
            .threads
            .list
            .iter()
            .position(|t| t.run == Run::Pending)
        else {
            return;
        };
        run(e, idx);
    }
}

/// `WaitForSingleObject(handle, ms)` on a thread's handle (`None`: not one). A thread not yet
/// run runs here; an ended one is signalled (`WAIT_OBJECT_0`). One that cannot end (it runs now:
/// it waits for itself, or for the thread that waits for it; or it was ended at a wait) times
/// out, and an endless wait on it stops the call, as an endless wait on an event nothing can set.
pub(crate) fn wait(e: &mut Engine, handle: u32, ms: u32) -> Option<Result<u32, Stop>> {
    let idx = by_handle(e, handle)?;
    if state(e).threads.list[idx].run == Run::Pending {
        run(e, idx);
    }
    Some(match state(e).threads.list[idx].run {
        Run::Done(_) => Ok(0),
        _ if ms == u32::MAX => Err(Stop::Missing(
            "an endless wait on a thread that cannot end (WaitForSingleObject)".into(),
        )),
        _ => Ok(0x102),
    })
}

/// `GetExitCodeThread(handle, code_out)` (`None`: not a thread's handle).
pub(crate) fn exit_code(e: &mut Engine, handle: u32, out: u32) -> Option<Result<u32, Stop>> {
    let idx = by_handle(e, handle)?;
    let code = match state(e).threads.list[idx].run {
        Run::Done(code) => code,
        _ => STILL_ACTIVE,
    };
    Some(crate::crt::wr(e, out, &code.to_le_bytes()).map(|()| 1))
}

/// `CloseHandle(handle)` on a thread's handle: whether it was one. The thread itself stays (a
/// detached thread still runs).
pub(crate) fn close(e: &mut Engine, handle: u32) -> bool {
    match by_handle(e, handle) {
        Some(idx) => {
            state(e).threads.list[idx].closed = true;
            true
        }
        None => false,
    }
}

/// `ExitThread(code)` (and `FreeLibraryAndExitThread`): ends the started thread whose function
/// runs. On the game's own thread there is nothing to end and the call stops, as before.
pub(crate) fn exit_thread(e: &mut Engine, code: u32) -> Result<u32, Stop> {
    if in_thread(e) {
        return Err(Stop::ThreadExit(code));
    }
    Err(Stop::Missing(
        "ExitThread on the game's thread (no plugin thread runs)".into(),
    ))
}

/// A started thread reached a wait only another thread could end: `Err` ends it there. On the
/// game's own thread `Ok` (the wait's own answer stands).
pub(crate) fn waits(e: &mut Engine, what: &str) -> Result<(), Stop> {
    if in_thread(e) {
        return Err(Stop::ThreadWaits(what.to_string()));
    }
    Ok(())
}

/// `Sleep(ms)` in a started thread: no time passes for anything it could wait for, so it
/// returns at once, and the [`SLEEP_LIMIT`]th call ends the thread ([`waits`]).
pub(crate) fn sleep(e: &mut Engine) -> Result<(), Stop> {
    let th = &mut state(e).threads;
    let Some(idx) = th.running else {
        return Ok(());
    };
    th.list[idx].sleeps += 1;
    if th.list[idx].sleeps >= SLEEP_LIMIT {
        return Err(Stop::ThreadWaits(format!(
            "Sleep called {SLEEP_LIMIT} times"
        )));
    }
    Ok(())
}

#[cfg(test)]
#[path = "threads_tests.rs"]
mod tests;
