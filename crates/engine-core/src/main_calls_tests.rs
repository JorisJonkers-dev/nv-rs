// SPDX-License-Identifier: GPL-3.0-only
//! A game thread's call handed to the main thread: served inside the switch with stepped
//! threads; with real threads in main's wait, in its sleep and at its safe point, and refused
//! within the limit when main serves nothing.

use super::*;
use crate::thread_host;

/// The thread function's address, and a block of guest memory it reports in.
const THREAD: u32 = 0x0040_9000;
const HANDLE: u32 = 0x0000_0a10;
/// Words of the block: the call's answer, 1 once the thread is past the call (2: refused), the
/// second call's mark (as the first's).
const ANSWER: u32 = 0;
const PAST: u32 = 4;
const SECOND: u32 = 8;

/// What the call saw on the thread that ran it: the engine's thread index, whether that OS thread
/// runs a game thread other than main, and the OS thread.
static SEEN: Mutex<Vec<(u32, usize, bool, std::thread::ThreadId)>> = Mutex::new(Vec::new());

/// The body, keyed by `addr` so tests that run side by side read their own rows: answers the sum
/// of its words.
fn body(e: &mut Engine, addr: u32, args: &[u32]) -> Ret {
    guard(&SEEN).push((
        addr,
        e.thread_index(),
        crate::real_threads::on_other_game_thread(),
        std::thread::current().id(),
    ));
    Ret {
        eax: args.iter().sum(),
        ..Ret::default()
    }
}

fn seen(addr: u32) -> Vec<(usize, bool, std::thread::ThreadId)> {
    guard(&SEEN)
        .iter()
        .filter(|r| r.0 == addr)
        .map(|r| (r.1, r.2, r.3))
        .collect()
}

/// A game thread: hands `body(key, 3, 4)` to main and writes the answer and that it is past the
/// call into its block (`[block]` is the key).
fn asks(e: &mut Engine, a: &[u32]) -> Ret {
    let block = a[0];
    let key = e.mem.u32(block + 12);
    assert!(!thread_host::on_main(e), "the asking thread is not main");
    match run_on_main(e, body, key, &[3, 4]) {
        Ok(r) => {
            e.mem.set_u32(block + ANSWER, r.eax);
            e.mem.set_u32(block + PAST, 1);
        }
        Err(_) => e.mem.set_u32(block + PAST, 2),
    }
    Ret::default()
}

/// [`asks`], then a second call (after the first was refused: it waits [`AFTER_WITHDRAWAL`] at
/// most), its time in ms at `+16`.
fn asks_twice(e: &mut Engine, a: &[u32]) -> Ret {
    asks(e, a);
    let block = a[0];
    let key = e.mem.u32(block + 12);
    let asked = Instant::now();
    let mark = match run_on_main(e, body, key, &[1]) {
        Err(Refused::NotServed(_)) => 3,
        Err(_) => 2,
        Ok(_) => 1,
    };
    e.mem
        .set_u32(block + 16, asked.elapsed().as_millis() as u32);
    e.mem.set_u32(block + SECOND, mark);
    Ret::default()
}

fn past(e: &Engine, block: u32) -> bool {
    e.mem.u32(block + PAST) != 0
}

fn block_of(e: &mut Engine, key: u32) -> u32 {
    let block = e.mem.alloc(0x20);
    e.mem.zero(block, 0x20);
    e.mem.set_u32(block + 12, key);
    block
}

/// The thread's handle is "signalled" once the thread is past its call (the block's address is
/// kept in the word the test maps at [`FLAG`]).
const FLAG: u32 = 0x0300_0000;
fn done(e: &Engine, _: u32) -> bool {
    past(e, e.mem.u32(FLAG))
}

/// Stepped threads: the thread's call runs on the main thread (index 0, the test's own OS
/// thread), inside the switch main made to it, and the thread goes on with the answer.
#[test]
fn a_stepped_threads_call_runs_on_main_inside_the_switch() {
    const KEY: u32 = 0x2000_0001;
    let mut e = Engine::new();
    e.register(THREAD, asks);
    let block = block_of(&mut e, KEY);
    thread_host::create(&mut e, HANDLE, THREAD, block, false);
    thread_host::run_threads(&mut e, |_, _| false);
    assert_eq!(e.mem.u32(block + ANSWER), 7);
    assert_eq!(e.mem.u32(block + PAST), 1);
    assert_eq!(
        seen(KEY),
        vec![(0, false, std::thread::current().id())],
        "on main, once"
    );
    assert!(thread_host::on_main(&e));
}

/// Stepped threads: main's stop inside the call goes on out of the switch (the run stops with
/// it), and the thread is not resumed into a call that never answered.
#[test]
fn a_stop_in_a_stepped_threads_call_stops_main() {
    fn stops(_: &mut Engine, _: u32, _: &[u32]) -> Ret {
        panic!("open function 20001000: stopped in the call");
    }
    fn asks_stop(e: &mut Engine, a: &[u32]) -> Ret {
        let _ = run_on_main(e, stops, 0x2000_1000, &[]);
        e.mem.set_u32(a[0] + PAST, 1);
        Ret::default()
    }
    let mut e = Engine::new();
    e.register(THREAD, asks_stop);
    let block = block_of(&mut e, 0);
    thread_host::create(&mut e, HANDLE, THREAD, block, false);
    let stop = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        thread_host::run_threads(&mut e, |_, _| false);
    }));
    let why = stop.expect_err("main stops");
    let text = why.downcast_ref::<&str>().map(|s| s.to_string());
    let text = text
        .or_else(|| why.downcast_ref::<String>().cloned())
        .unwrap_or_default();
    assert!(text.contains("stopped in the call"), "{text}");
    assert_eq!(e.mem.u32(block + PAST), 0, "the thread did not go on");
}

fn real_engine() -> Engine {
    let mut e = Engine::new();
    e.mem.map(FLAG, 0x1000);
    install(&mut e);
    crate::real_threads::start(&mut e).expect("real threads on");
    e
}

/// Main's wait for the thread, at most `secs`: answers whether the thread got past its call.
fn wait_for_thread(e: &mut Engine, block: u32, secs: u64) -> bool {
    e.mem.set_u32(FLAG, block);
    let deadline = e.clock_now_us() + secs * 1_000_000;
    thread_host::host_for(e).block(e, &[HANDLE], false, Some(deadline), done)
}

/// Real threads: a game thread calls while main waits for that very thread. Main serves the call
/// in its wait (no deadlock), on its own OS thread and engine, and the thread gets the answer.
#[test]
fn a_real_threads_call_is_served_while_main_waits_for_that_thread() {
    const KEY: u32 = 0x2000_0002;
    let mut e = real_engine();
    e.register(THREAD, asks);
    let block = block_of(&mut e, KEY);
    // Main's safe point ran once (a frame's tick): a posted call wakes main from then on.
    assert_eq!(serve(&mut e), 0);
    thread_host::create(&mut e, HANDLE, THREAD, block, false);
    assert!(wait_for_thread(&mut e, block, 20), "the thread got past");
    assert_eq!(e.mem.u32(block + PAST), 1, "answered, not refused");
    assert_eq!(e.mem.u32(block + ANSWER), 7);
    assert_eq!(
        seen(KEY),
        vec![(0, false, std::thread::current().id())],
        "on main's OS thread and engine, once"
    );
    assert_eq!(counts(&e), (1, 0));
}

/// Real threads: a call that arrives while main serves nothing (no frame is running: main is
/// neither in a wait nor at its safe point) is refused within the limit, and the next within
/// [`AFTER_WITHDRAWAL`] (not at once: #1406); nothing hangs. Once main serves again, calls run
/// again.
#[test]
fn a_call_main_does_not_take_up_is_refused_within_the_limit() {
    const KEY: u32 = 0x2000_0003;
    let mut e = real_engine();
    set_wait_limit(&mut e, Duration::from_millis(400));
    e.register(THREAD, asks_twice);
    let block = block_of(&mut e, KEY);
    let started = Instant::now();
    thread_host::create(&mut e, HANDLE, THREAD, block, false);
    // Main does not wait, sleep or tick: it only looks at the thread's block.
    while e.mem.u32(block + SECOND) == 0 {
        assert!(started.elapsed() < Duration::from_secs(20), "a hang");
        std::thread::yield_now();
    }
    assert_eq!(e.mem.u32(block + PAST), 2, "the first call was refused");
    assert_eq!(e.mem.u32(block + SECOND), 3, "the second was refused too");
    let second = e.mem.u32(block + 16);
    assert!(
        (90..400).contains(&second),
        "the second waited the short wait, not the limit: {second} ms"
    );
    assert!(started.elapsed() >= Duration::from_millis(400));
    assert!(seen(KEY).is_empty(), "nothing ran");
    assert_eq!(counts(&e), (0, 2));
    // The withdrawn call is not run later, and a thread that asks while main serves is answered.
    assert_eq!(serve(&mut e), 0, "the withdrawn call is not run");
    assert!(seen(KEY).is_empty());
    set_wait_limit(&mut e, WAIT_LIMIT);
    e.register(THREAD + 0x10, asks);
    let again = block_of(&mut e, KEY);
    thread_host::create(&mut e, HANDLE + 4, THREAD + 0x10, again, false);
    let started = Instant::now();
    while !past(&e, again) {
        assert!(started.elapsed() < Duration::from_secs(20), "a hang");
        serve(&mut e);
        std::thread::yield_now();
    }
    assert_eq!(e.mem.u32(again + PAST), 1);
    assert_eq!(e.mem.u32(again + ANSWER), 7);
    assert_eq!(seen(KEY).len(), 1);
}

/// The answers [`Refused`] gives name the cause in plain words.
#[test]
fn a_refusal_says_why() {
    let text = Refused::NotServed(Duration::from_millis(50)).to_string();
    assert!(
        text.contains("50 ms") && text.contains("no frame"),
        "{text}"
    );
    assert!(Refused::NobodyServes.to_string().contains("no frame"));
}

/// `NV_MAIN_CALLS_LOG`'s line for a served call names the asking thread, the address, the wait
/// main served it in and the answer; the switch is off for nothing, `0` and `off`.
#[test]
fn the_log_line_names_thread_target_and_wait_site() {
    let call = Call::new(body, 0x2011_a2c0, &[1], 11);
    let line = served_line(&call, WaitSite::EventOrSemaphore, 7);
    assert!(
        line.starts_with(
            "main calls: game thread 11 handed 2011a2c0 to main; served in a wait for an event \
             or a semaphore after "
        ) && line.ends_with(" ms; answered 00000007"),
        "{line}"
    );
    let sites = [
        WaitSite::Objects,
        WaitSite::EventOrSemaphore,
        WaitSite::Section,
        WaitSite::Sleep,
        WaitSite::FrameTick,
    ];
    let words: std::collections::BTreeSet<_> = sites.iter().map(|s| s.words()).collect();
    assert_eq!(words.len(), sites.len(), "each site has its own words");
    assert!(log_value("1") && log_value("yes"));
    assert!(!log_value("") && !log_value("0") && !log_value(" off "));
}
