// SPDX-License-Identifier: GPL-3.0-only
//! Threads a plugin starts, on made-up guest code that calls the imports the way a plugin does
//! (`mov eax, thunk; call eax`): a handler that starts a thread, and thread bodies that return,
//! end themselves, wait, or spin.

use super::*;
use crate::{bind_import, plugins_loaded, reports, set_budget, Plugin};

const CODE: u32 = 0x0300_0000;
const BODY: u32 = 0x0300_0400;
const HELPER: u32 = 0x0300_0600;
const G_HANDLE: u32 = 0x0300_0800;
const G_ID: u32 = 0x0300_0804;
const G_DONE: u32 = 0x0300_0808;
const G_TID: u32 = 0x0300_080c;
const G_CODE0: u32 = 0x0300_0810;
const G_CODE1: u32 = 0x0300_0814;
const G_MTX: u32 = 0x0300_0840;
const PARAM: u32 = 0x1234_5678;

fn engine() -> Engine {
    let mut e = Engine::new();
    e.map(CODE, 0x1000);
    state(&mut e).plugins.push(Plugin {
        file: "thr.dll".into(),
        loaded: true,
        ..Plugin::default()
    });
    e
}

/// A few instructions, assembled.
#[derive(Default)]
struct Asm(Vec<u8>);

impl Asm {
    fn b(mut self, bytes: &[u8]) -> Self {
        self.0.extend_from_slice(bytes);
        self
    }
    fn push(mut self, v: u32) -> Self {
        self.0.push(0x68);
        self.0.extend(v.to_le_bytes());
        self
    }
    /// `mov eax, thunk; call eax` of `dll!name`.
    fn import(mut self, e: &mut Engine, dll: &str, name: &str) -> Self {
        let (at, known) = bind_import(e, dll, name);
        assert!(known, "{dll}!{name}");
        self.0.push(0xb8);
        self.0.extend(at.to_le_bytes());
        self.0.extend([0xff, 0xd0]);
        self
    }
    fn k32(self, e: &mut Engine, name: &str) -> Self {
        self.import(e, "kernel32.dll", name)
    }
    /// `mov [at], eax`
    fn store(mut self, at: u32) -> Self {
        self.0.push(0xa3);
        self.0.extend(at.to_le_bytes());
        self
    }
    /// `mov eax, [at]`
    fn load(mut self, at: u32) -> Self {
        self.0.push(0xa1);
        self.0.extend(at.to_le_bytes());
        self
    }
    /// `push dword [at]`
    fn push_mem(mut self, at: u32) -> Self {
        self.0.extend([0xff, 0x35]);
        self.0.extend(at.to_le_bytes());
        self
    }
    fn put(self, e: &mut Engine, at: u32) {
        e.mem.write(at, &self.0);
    }
}

/// `CreateThread(0, 0, BODY, PARAM, 0, &g_id)`, its handle kept in `g_handle`.
fn start_thread(e: &mut Engine, a: Asm) -> Asm {
    a.push(G_ID)
        .push(0)
        .push(PARAM)
        .push(BODY)
        .push(0)
        .push(0)
        .k32(e, "CreateThread")
        .store(G_HANDLE)
}

/// The usual body: `g_done = param; g_tid = GetCurrentThreadId(); return 7;` (`ret 4`).
fn body_returns_7(e: &mut Engine) {
    Asm::default()
        .b(&[0x8b, 0x44, 0x24, 0x04]) // mov eax,[esp+4]
        .store(G_DONE)
        .k32(e, "GetCurrentThreadId")
        .store(G_TID)
        .b(&[0xb8, 7, 0, 0, 0, 0xc2, 4, 0]) // mov eax,7; ret 4
        .put(e, BODY);
}

/// A helper the test calls afterwards: `WaitForSingleObject(g_handle, ms)`.
fn wait_helper(e: &mut Engine, ms: u32) {
    Asm::default()
        .push(ms)
        .push_mem(G_HANDLE)
        .k32(e, "WaitForSingleObject")
        .b(&[0xc3])
        .put(e, HELPER);
}

/// A helper: `GetExitCodeThread(g_handle, &g_code1); return g_code1;`.
fn exit_code_helper(e: &mut Engine) {
    Asm::default()
        .push(G_CODE1)
        .push_mem(G_HANDLE)
        .k32(e, "GetExitCodeThread")
        .load(G_CODE1)
        .b(&[0xc3])
        .put(e, HELPER);
}

fn exit_code(e: &mut Engine) -> u32 {
    exit_code_helper(e);
    call_guest(e, 0, HELPER, &[]).expect("answers")
}

/// kNVSE.dll's case (nv-rs#1392): a message handler starts a thread and returns. The thread's
/// function has not run while the handler runs; it has run when the call into the plugin is
/// back, with an id of its own, and its handle is signalled.
#[test]
fn a_thread_a_handler_starts_runs_when_the_handler_returns() {
    let mut e = engine();
    body_returns_7(&mut e);
    // handler: start the thread; return g_done (what the handler itself sees of the body).
    start_thread(&mut e, Asm::default())
        .load(G_DONE)
        .b(&[0xc3])
        .put(&mut e, CODE);
    assert_eq!(
        call_guest(&mut e, 0, CODE, &[]),
        Ok(0),
        "not run in the handler"
    );
    assert_eq!(e.mem.u32(G_DONE), PARAM, "run when the handler returned");
    let id = e.mem.u32(G_ID);
    assert!(id != 0 && id != MAIN_THREAD_ID);
    assert_eq!(e.mem.u32(G_TID), id, "its own id while it runs");
    assert_eq!(current_id(&mut e), MAIN_THREAD_ID);
    assert_ne!(e.mem.u32(G_HANDLE), 0);
    wait_helper(&mut e, u32::MAX);
    assert_eq!(call_guest(&mut e, 0, HELPER, &[]), Ok(0), "WAIT_OBJECT_0");
    assert_eq!(exit_code(&mut e), 7);
    assert!(plugins_loaded(&mut e)[0].failed.is_none());
    let lines = reports(&mut e);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with("thr.dll: CreateThread(0x03000400): no second thread"),
        "{lines:?}"
    );
}

/// A `std::thread::join` right after the start: the wait on the handle runs the thread there.
#[test]
fn a_wait_on_a_thread_not_yet_run_runs_it_there() {
    let mut e = engine();
    body_returns_7(&mut e);
    // handler: start; GetExitCodeThread(h, &code0); WaitForSingleObject(h, INFINITE);
    // GetExitCodeThread(h, &code1); return g_done.
    start_thread(&mut e, Asm::default())
        .push(G_CODE0)
        .push_mem(G_HANDLE)
        .k32(&mut e, "GetExitCodeThread")
        .push(u32::MAX)
        .push_mem(G_HANDLE)
        .k32(&mut e, "WaitForSingleObject")
        .push(G_CODE1)
        .push_mem(G_HANDLE)
        .k32(&mut e, "GetExitCodeThread")
        .load(G_DONE)
        .b(&[0xc3])
        .put(&mut e, CODE);
    assert_eq!(
        call_guest(&mut e, 0, CODE, &[]),
        Ok(PARAM),
        "run at the wait"
    );
    assert_eq!(e.mem.u32(G_CODE0), STILL_ACTIVE);
    assert_eq!(e.mem.u32(G_CODE1), 7);
}

/// The C runtime's thread start ends in `ExitThread(code)`, not in a return.
#[test]
fn a_thread_that_calls_exit_thread_ends_with_that_code() {
    let mut e = engine();
    Asm::default()
        .b(&[0x8b, 0x44, 0x24, 0x04]) // mov eax,[esp+4]
        .store(G_DONE)
        .push(9)
        .k32(&mut e, "ExitThread")
        .b(&[0xcc])
        .put(&mut e, BODY);
    start_thread(&mut e, Asm::default())
        .b(&[0xc3])
        .put(&mut e, CODE);
    assert!(call_guest(&mut e, 0, CODE, &[]).is_ok());
    assert_eq!(e.mem.u32(G_DONE), PARAM);
    assert_eq!(exit_code(&mut e), 9);
    assert!(plugins_loaded(&mut e)[0].failed.is_none());
    // On the game's own thread there is nothing to end: the call stops, as before.
    Asm::default()
        .push(0)
        .k32(&mut e, "ExitThread")
        .b(&[0xc3])
        .put(&mut e, HELPER);
    assert!(matches!(
        call_guest(&mut e, 0, HELPER, &[]),
        Err(Stop::Missing(m)) if m.contains("ExitThread")
    ));
}

/// A thread that sleeps and looks again never returns: it is ended with a line, not run for
/// ever, and the plugin goes on.
#[test]
fn a_thread_that_loops_with_sleep_is_ended_with_a_line() {
    let mut e = engine();
    // body: for (;;) Sleep(10);
    let a = Asm::default().push(10).k32(&mut e, "Sleep");
    let back = -(a.0.len() as i32 + 2);
    a.b(&[0xeb, back as i8 as u8]).put(&mut e, BODY);
    start_thread(&mut e, Asm::default())
        .b(&[0xc3])
        .put(&mut e, CODE);
    assert!(call_guest(&mut e, 0, CODE, &[]).is_ok());
    assert!(plugins_loaded(&mut e)[0].failed.is_none());
    let lines = reports(&mut e);
    assert!(
        lines.iter().any(|l| l.contains("waits for another thread")
            && l.contains(&format!("Sleep called {SLEEP_LIMIT} times"))
            && l.contains("started at 0x03000400")),
        "{lines:?}"
    );
    // It never ended: still active; a finite wait times out, an endless one stops the call.
    assert_eq!(exit_code(&mut e), STILL_ACTIVE);
    wait_helper(&mut e, 50);
    assert_eq!(call_guest(&mut e, 0, HELPER, &[]), Ok(0x102));
    wait_helper(&mut e, u32::MAX);
    assert!(matches!(
        call_guest(&mut e, 0, HELPER, &[]),
        Err(Stop::Missing(m)) if m.contains("a thread that cannot end")
    ));
}

/// A worker that waits for work on a condition variable: ended at the wait.
#[test]
fn a_thread_that_waits_on_a_condition_variable_is_ended_there() {
    let mut e = engine();
    Asm::default()
        .b(&[0x8b, 0x44, 0x24, 0x04])
        .store(G_DONE)
        .push(0)
        .push(u32::MAX)
        .push(G_MTX)
        .push(G_MTX + 4)
        .k32(&mut e, "SleepConditionVariableSRW")
        .store(G_TID) // not reached
        .b(&[0xc2, 4, 0])
        .put(&mut e, BODY);
    start_thread(&mut e, Asm::default())
        .b(&[0xc3])
        .put(&mut e, CODE);
    assert!(call_guest(&mut e, 0, CODE, &[]).is_ok());
    assert_eq!(e.mem.u32(G_DONE), PARAM);
    assert_eq!(e.mem.u32(G_TID), 0);
    assert!(plugins_loaded(&mut e)[0].failed.is_none());
    assert!(
        reports(&mut e)
            .iter()
            .any(|l| l.contains("waits for another thread (SleepConditionVariableSRW)")),
        "{:?}",
        reports(&mut e)
    );
    // The game's own thread gets the answer it had before: FALSE at once.
    Asm::default()
        .push(0)
        .push(u32::MAX)
        .push(G_MTX)
        .push(G_MTX + 4)
        .k32(&mut e, "SleepConditionVariableSRW")
        .b(&[0xc3])
        .put(&mut e, HELPER);
    assert_eq!(call_guest(&mut e, 0, HELPER, &[]), Ok(0));
}

/// A body that spins without waiting uses up a call's budget, as any call into the plugin.
#[test]
fn a_thread_that_spins_stops_at_the_budget_and_the_plugin_is_off() {
    let mut e = engine();
    set_budget(&mut e, 100_000);
    Asm::default().b(&[0xeb, 0xfe]).put(&mut e, BODY); // jmp $
    start_thread(&mut e, Asm::default())
        .b(&[0xb8, 1, 0, 0, 0, 0xc3])
        .put(&mut e, CODE);
    // The handler's own answer stands.
    assert_eq!(call_guest(&mut e, 0, CODE, &[]), Ok(1));
    let failed = plugins_loaded(&mut e)[0].failed.clone();
    assert!(
        failed
            .as_deref()
            .is_some_and(|f| f.contains("thread 0x1000") && f.contains("budget")),
        "{failed:?}"
    );
}

/// A mutex the thread took and did not give back is held by the thread, not by main.
#[test]
fn a_mutex_a_thread_holds_is_not_the_main_threads() {
    let mut e = engine();
    e.mem.set_u32(G_MTX, 2);
    e.mem.set_u32(G_MTX + 40, u32::MAX);
    Asm::default()
        .push(G_MTX)
        .import(&mut e, "msvcp140.dll", "_Mtx_lock")
        .b(&[0x83, 0xc4, 0x04, 0x31, 0xc0, 0xc2, 4, 0]) // add esp,4; xor eax,eax; ret 4
        .put(&mut e, BODY);
    start_thread(&mut e, Asm::default())
        .b(&[0xc3])
        .put(&mut e, CODE);
    assert!(call_guest(&mut e, 0, CODE, &[]).is_ok());
    let id = e.mem.u32(G_ID);
    assert_eq!((e.mem.u32(G_MTX + 40), e.mem.u32(G_MTX + 44)), (id, 1));
    Asm::default()
        .push(G_MTX)
        .import(&mut e, "msvcp140.dll", "_Mtx_lock")
        .b(&[0x83, 0xc4, 0x04, 0xc3])
        .put(&mut e, HELPER);
    assert_eq!(
        call_guest(&mut e, 0, HELPER, &[]),
        Ok(crate::msvcp::THRD_BUSY)
    );
    assert!(
        reports(&mut e)
            .iter()
            .any(|l| l.contains(&format!("thread {id:#x} holds it"))),
        "{:?}",
        reports(&mut e)
    );
}

/// A thread of a plugin that has failed meanwhile does not run.
#[test]
fn a_failed_plugins_thread_does_not_run() {
    let mut e = engine();
    body_returns_7(&mut e);
    // handler: start the thread, then read an unmapped address.
    start_thread(&mut e, Asm::default())
        .load(0x7000_0000)
        .b(&[0xc3])
        .put(&mut e, CODE);
    let r = call_guest(&mut e, 0, CODE, &[]);
    assert!(r.is_err(), "{r:?}");
    // What `guarded` does with that stop.
    crate::fail(&mut e, 0, "message", &r.unwrap_err());
    assert_eq!(
        e.mem.u32(G_DONE),
        PARAM,
        "the call's own threads ran when it came back"
    );
    // A second thread, started before the failure was recorded, would not: none is pending.
    state(&mut e).threads.list[0].run = Run::Pending;
    e.mem.set_u32(G_DONE, 0);
    drain(&mut e);
    assert_eq!(e.mem.u32(G_DONE), 0);
}

/// The C runtime linked into kNVSE.dll reads `TEB -> PEB -> ProcessParameters -> +8` when a
/// thread starts (the word's top bit): the blocks are there and the word is 0.
#[test]
fn the_process_parameters_a_runtime_reads_at_a_threads_start_are_there() {
    let mut e = engine();
    Asm::default()
        .b(&[0x64, 0xa1, 0x18, 0, 0, 0]) // mov eax,fs:[18h]
        .b(&[0x8b, 0x40, 0x30]) // mov eax,[eax+30h]
        .b(&[0x8b, 0x40, 0x10]) // mov eax,[eax+10h]
        .b(&[0x8b, 0x40, 0x08]) // mov eax,[eax+8]
        .b(&[0xc1, 0xe8, 0x1f, 0xc3]) // shr eax,1Fh; ret
        .put(&mut e, CODE);
    assert_eq!(call_guest(&mut e, 0, CODE, &[]), Ok(0));
}
