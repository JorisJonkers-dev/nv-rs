// SPDX-License-Identifier: GPL-3.0-only
//! The game calls plugin code from a thread that is not main (#1376): the call is handed to the
//! main thread (`engine_core::main_calls`), which runs it while it waits for that thread; it
//! nests in plugin code main is already in; with real threads and no frame running it is
//! refused with a line, not left hanging.

use super::*;
use crate::testdll as dll;
use engine_core::{main_calls, real_threads, thread_host};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const DATA: u32 = 0x0300_0000;
/// Two functions of the game-call table (both `cdecl`, one word) that the plugin's code calls.
const GAME_A: u32 = 0x0040_1000;
const GAME_B: u32 = 0x0040_1030;
/// The game thread's function and handle.
const THREAD: u32 = 0x0040_9000;
const HANDLE: u32 = 0x0000_0a10;
/// The vtable slots the plugin's three functions are written into.
const SLOT_A: u32 = 0xa4;
const SLOT_B: u32 = 0xa8;
const SLOT_ADD: u32 = 0xac;
/// Words of the thread's block at [`DATA`]: the object, the answer, 1 once past the call.
const OBJECT: u32 = DATA;
const ANSWER: u32 = DATA + 4;
const PAST: u32 = DATA + 8;

/// A `thiscall` method `f(this, x)` that answers `game(x) + this`:
/// `push ecx; push [esp+8]; mov eax, game; call eax; add esp, 4; pop ecx; add eax, ecx; ret 4`.
fn method_calling(game: u32) -> Vec<u8> {
    let mut code = vec![0x51, 0xff, 0x74, 0x24, 0x08, 0xb8];
    code.extend_from_slice(&game.to_le_bytes());
    code.extend_from_slice(&[0xff, 0xd0, 0x83, 0xc4, 0x04, 0x59, 0x01, 0xc8, 0xc2, 4, 0]);
    code
}

/// The engine with a plugin loaded whose three functions sit in a game object's vtable: slot
/// [`SLOT_A`] calls [`GAME_A`], slot [`SLOT_B`] calls [`GAME_B`], slot [`SLOT_ADD`] answers
/// `this + x` without a call. Answers the engine and the object.
fn engine_with_methods() -> (Engine, u32) {
    let mut e = Engine::new();
    e.map(0x0118_e000, 0x9000);
    e.map(DATA, 0x1_0000);
    nvse::table::install(&mut e);
    set_enabled(&mut e, true);
    // DllMain: mov eax, 1; ret 12
    let mut code = vec![0xb8, 1, 0, 0, 0, 0xc2, 12, 0];
    let a = code.len() as u32;
    code.extend(method_calling(GAME_A));
    let b = code.len() as u32;
    code.extend(method_calling(GAME_B));
    let add = code.len() as u32;
    // mov eax, ecx; add eax, [esp+4]; ret 4
    code.extend_from_slice(&[0x89, 0xc8, 0x03, 0x44, 0x24, 0x04, 0xc2, 4, 0]);
    let i = load(&mut e, "hooks.dll", &dll::build_with_entry(&code)).expect("loads");
    let entry = plugins_loaded(&mut e)[i].base + 0x1000 + dll::ENTRY;
    let vtable = e.mem.alloc(0x100);
    e.mem.set_u32(vtable + SLOT_A, entry + a);
    e.mem.set_u32(vtable + SLOT_B, entry + b);
    e.mem.set_u32(vtable + SLOT_ADD, entry + add);
    let object = e.mem.alloc(0x20);
    e.mem.set_u32(object, vtable);
    e.mem.zero(DATA, 0x10);
    e.mem.set_u32(OBJECT, object);
    (e, object)
}

/// The game thread: the virtual call `object->slot_a(5)`, its answer written to the block.
fn game_thread(e: &mut Engine, _: &[u32]) -> Ret {
    let object = e.mem.u32(OBJECT);
    let answer = e.vcall(object, SLOT_A, &[5]).eax;
    e.mem.set_u32(ANSWER, answer);
    e.mem.set_u32(PAST, 1);
    Ret::default()
}

fn thread_ended(e: &Engine, handle: u32) -> bool {
    thread_host::thread_ended(e, handle) == Some(true)
}

/// What a game function the plugin called saw: the engine's thread index, how many plugin calls
/// were live, its argument.
type Seen = Rc<RefCell<Vec<(usize, usize, u32)>>>;

/// Registers the game function at `addr`: it notes where it runs, runs `then`, and answers
/// twice its word.
fn game_function(e: &mut Engine, addr: u32, then: impl Fn(&mut Engine, u32) + 'static) -> Seen {
    let seen = Seen::default();
    let s = seen.clone();
    e.register_double(addr, move |e, a| {
        let depth = state(e).running.len();
        s.borrow_mut().push((e.thread_index(), depth, a[0]));
        then(e, a[0]);
        Ret {
            eax: 2 * a[0],
            ..Ret::default()
        }
    });
    seen
}

/// A helper thread calls a plugin function through a game vtable while main waits for that very
/// thread: the call runs on the main thread (the game function the plugin calls sees thread
/// index 0), the helper gets the right answer, and nothing waits for ever.
#[test]
fn a_game_threads_call_into_plugin_code_runs_on_main_while_main_waits_for_the_thread() {
    let (mut e, object) = engine_with_methods();
    let seen = game_function(&mut e, GAME_A, |_, _| {});
    e.register(THREAD, game_thread);
    thread_host::create(&mut e, HANDLE, THREAD, 0, false);
    // Main waits for the thread's end.
    let ended = thread_host::host_for(&e).block(&mut e, &[HANDLE], false, None, thread_ended);
    assert!(ended);
    assert_eq!(e.mem.u32(PAST), 1);
    assert_eq!(e.mem.u32(ANSWER), object.wrapping_add(10));
    assert_eq!(
        *seen.borrow(),
        vec![(0, 1, 5)],
        "the plugin's code ran once, on the main thread"
    );
    assert!(thread_host::on_main(&e));
    assert!(plugins_loaded(&mut e)[0].failed.is_none());
    assert!(reports(&mut e).is_empty(), "{:?}", reports(&mut e));
}

/// Re-entrancy both ways. Main is in plugin code (`slot_b`), which calls a game function that
/// starts a thread and waits for it; the thread calls plugin code (`slot_a`), which main runs
/// nested in its own live plugin call; that code calls a game function, which calls plugin code
/// again (`slot_add`). Every level answers, on main, and main's outer call goes on after.
#[test]
fn a_handed_call_nests_in_plugin_code_main_is_in_and_calls_plugin_code_again() {
    let (mut e, object) = engine_with_methods();
    let inner = Rc::new(RefCell::new(Vec::new()));
    let inner_seen = inner.clone();
    // The game function the thread's plugin call reaches: it makes a virtual call into plugin
    // code again.
    let seen_a = game_function(&mut e, GAME_A, move |e, x| {
        let object = e.mem.u32(OBJECT);
        let depth = state(e).running.len();
        let r = e.vcall(object, SLOT_ADD, &[x + 1]).eax;
        inner_seen.borrow_mut().push((depth, r));
    });
    // The game function main's plugin call reaches: it starts the thread and waits for its end.
    let seen_b = game_function(&mut e, GAME_B, |e, _| {
        thread_host::create(e, HANDLE, THREAD, 0, false);
        let ended = thread_host::host_for(e).block(e, &[HANDLE], false, None, thread_ended);
        assert!(ended);
    });
    e.register(THREAD, game_thread);
    let outer = e.vcall(object, SLOT_B, &[7]).eax;
    assert_eq!(outer, object.wrapping_add(14), "main's own call went on");
    assert_eq!(e.mem.u32(ANSWER), object.wrapping_add(10), "the thread's");
    assert_eq!(*seen_b.borrow(), vec![(0, 1, 7)]);
    assert_eq!(
        *seen_a.borrow(),
        vec![(0, 2, 5)],
        "on main, below main's live plugin call"
    );
    assert_eq!(*inner.borrow(), vec![(2, object.wrapping_add(6))]);
    assert_eq!(state(&mut e).running.len(), 0);
    assert!(plugins_loaded(&mut e)[0].failed.is_none());
    assert!(reports(&mut e).is_empty(), "{:?}", reports(&mut e));
}

/// Waits (not as a game wait: main serves nothing meanwhile) until the thread is past its call.
fn poll_past(e: &Engine) {
    let started = Instant::now();
    while e.mem.u32(PAST) == 0 {
        assert!(started.elapsed() < Duration::from_secs(30), "a hang");
        std::thread::yield_now();
    }
}

/// Real threads, no frame running (the start-up before the first frame, the shut-down after the
/// last): main neither waits nor reaches its safe point, so a game thread's call into plugin
/// code is refused within the limit. The game's call answers 0, one line says which plugin and
/// why, and nothing hangs. Once main serves (a wait for the thread), the same call runs on main.
#[test]
fn with_no_frame_running_a_game_threads_call_is_refused_with_a_line() {
    let (mut e, object) = engine_with_methods();
    // Registered on main's engine only (a test double stays with its engine): the plugin's call
    // of it can only succeed where main's engine runs the code.
    let seen = game_function(&mut e, GAME_A, |_, _| {});
    e.register(THREAD, game_thread);
    main_calls::set_wait_limit(&mut e, Duration::from_millis(50));
    real_threads::start(&mut e).expect("real threads on");
    e.mem.set_u32(ANSWER, 0xdead);
    thread_host::create(&mut e, HANDLE, THREAD, 0, false);
    poll_past(&e);
    assert_eq!(e.mem.u32(ANSWER), 0, "the refused call answers 0");
    assert!(seen.borrow().is_empty(), "no plugin code ran");
    let lines = reports(&mut e);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with("hooks.dll: the game's call into")
            && lines[0].contains("from game thread 2")
            && lines[0].contains("refused")
            && lines[0].contains("no frame is running"),
        "{lines:?}"
    );
    // The line as a reader greps it (#1386: a run of blanks sat in the middle of it).
    assert!(
        lines[0].contains("from game thread 2 is refused (it answers 0): the main thread did not"),
        "{lines:?}"
    );
    assert!(
        plugins_loaded(&mut e)[0].failed.is_none(),
        "the plugin is not marked failed: it did nothing wrong"
    );
    // A frame runs: main's safe point, then a wait for a second thread that makes the call.
    main_calls::set_wait_limit(&mut e, main_calls::WAIT_LIMIT);
    main_calls::serve(&mut e);
    e.mem.set_u32(PAST, 0);
    thread_host::create(&mut e, HANDLE + 4, THREAD, 0, false);
    let deadline = e.clock_now_us() + 30_000_000;
    let ended =
        thread_host::host_for(&e).block(&mut e, &[HANDLE + 4], false, Some(deadline), thread_ended);
    assert!(ended);
    assert_eq!(e.mem.u32(ANSWER), object.wrapping_add(10));
    assert_eq!(*seen.borrow(), vec![(0, 1, 5)], "on main's engine");
    assert_eq!(reports(&mut e).len(), 1, "no new line");
}
