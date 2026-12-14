// SPDX-License-Identifier: GPL-3.0-only
//! The main thread serves the calls game threads hand to it (`crate::main_calls`) in every wait a
//! game thread can hold it in (#1386), and the list of the places a thread parks in these
//! modules is complete.

use super::tests::engine_with_imports;
use super::*;
use crate::main_calls::{self, Refused};
use crate::{args, Ret};

const THREAD: u32 = 0x0040_1000;
/// What the handed call answers for the words 3 and 4.
const SUM: u32 = 7;
/// The mark a refused call leaves in the answer's place.
const REFUSED: u32 = 0xdead;

/// The OS threads the handed call ran on, by key.
static RAN: Mutex<Vec<(u32, std::thread::ThreadId)>> = Mutex::new(Vec::new());

fn body(_: &mut Engine, key: u32, words: &[u32]) -> Ret {
    guard(&RAN).push((key, std::thread::current().id()));
    Ret {
        eax: words.iter().sum(),
        ..Ret::default()
    }
}

fn ran(key: u32) -> Vec<std::thread::ThreadId> {
    let ran = guard(&RAN);
    ran.iter().filter(|r| r.0 == key).map(|r| r.1).collect()
}

/// The words of the block a test hands its game thread.
const KEY: u32 = 0;
const ANSWER: u32 = 4;
const OBJECT: u32 = 8;
const IMPORT_A: u32 = 12;
const IMPORT_B: u32 = 16;
const READY: u32 = 20;
const FIRST: u32 = 24;
const SECOND: u32 = 28;

/// Hands `body(key, 3, 4)` to main and writes the answer (or [`REFUSED`]) into the block.
fn ask(e: &mut Engine, p: u32) {
    let key = e.mem.u32(p + KEY);
    let answer = match main_calls::run_on_main(e, body, key, &[3, 4]) {
        Ok(r) => r.eax,
        Err(Refused::NotServed(_)) => REFUSED,
        Err(_) => REFUSED + 1,
    };
    e.mem.set_u32(p + ANSWER, answer);
}

/// A real-threads engine whose calls wait `limit_ms` for main, and a block with `key`.
fn engine(key: u32, limit_ms: u64) -> (Engine, impl Fn(&str) -> u32, u32) {
    let (mut e, slot) = engine_with_imports();
    main_calls::install(&mut e);
    start(&mut e).expect("real threads on");
    main_calls::set_wait_limit(&mut e, Duration::from_millis(limit_ms));
    let p = e.mem.alloc(0x20);
    e.mem.zero(p, 0x20);
    e.mem.set_u32(p + KEY, key);
    (e, slot, p)
}

/// The shape of #1386: a game thread (an AI task thread) calls plugin code and releases a
/// semaphore afterwards; main waits on that semaphore meanwhile (`004424e0`, the counted
/// semaphore's `WaitForSingleObject(handle, INFINITE)`: the events' and semaphores' own path).
/// Main runs the call in that wait, on its own OS thread, and the thread gets the answer: it is
/// not left to its limit.
#[test]
fn main_serves_a_handed_call_while_it_waits_on_a_semaphore_the_asking_thread_releases() {
    fn helper(e: &mut Engine, a: &[u32]) -> Ret {
        let p = a[0];
        ask(e, p);
        let (semaphore, release) = (e.mem.u32(p + OBJECT), e.mem.u32(p + IMPORT_A));
        e.call(release, &args![semaphore, 1u32, 0u32]);
        Ret::default()
    }
    const K: u32 = 0x2000_1386;
    let (mut e, slot, p) = engine(K, 2_000);
    e.register(THREAD, helper);
    let semaphore = e
        .call(slot("CreateSemaphoreA"), &args![0u32, 0u32, 1u32, 0u32])
        .eax;
    e.mem.set_u32(p + OBJECT, semaphore);
    e.mem.set_u32(p + IMPORT_A, slot("ReleaseSemaphore"));
    let started = std::time::Instant::now();
    e.call(
        slot("CreateThread"),
        &args![0u32, 0u32, THREAD, p, 0u32, 0u32],
    );
    let wait = slot("WaitForSingleObject");
    assert_eq!(e.call(wait, &args![semaphore, 0xffff_ffffu32]).eax, 0);
    assert_eq!(e.mem.u32(p + ANSWER), SUM, "served, not refused");
    assert_eq!(ran(K), vec![std::thread::current().id()], "on main, once");
    assert_eq!(main_calls::counts(&e), (1, 0));
    assert!(
        started.elapsed() < Duration::from_millis(1_500),
        "the call did not wait out its limit: {:?}",
        started.elapsed()
    );
}

/// Main waits for a critical section the asking thread holds across its call: served in that
/// wait.
#[test]
fn main_serves_a_handed_call_while_it_waits_for_a_section_the_asking_thread_holds() {
    fn helper(e: &mut Engine, a: &[u32]) -> Ret {
        let p = a[0];
        let (section, enter, leave) = (
            e.mem.u32(p + OBJECT),
            e.mem.u32(p + IMPORT_A),
            e.mem.u32(p + IMPORT_B),
        );
        e.call(enter, &args![section]);
        e.mem.set_u32(p + READY, 1);
        ask(e, p);
        e.call(leave, &args![section]);
        Ret::default()
    }
    const K: u32 = 0x2000_1387;
    let (mut e, slot, p) = engine(K, 2_000);
    e.register(THREAD, helper);
    let section = e.mem.alloc(0x18);
    e.call(slot("InitializeCriticalSection"), &args![section]);
    e.mem.set_u32(p + OBJECT, section);
    e.mem.set_u32(p + IMPORT_A, slot("EnterCriticalSection"));
    e.mem.set_u32(p + IMPORT_B, slot("LeaveCriticalSection"));
    e.call(
        slot("CreateThread"),
        &args![0u32, 0u32, THREAD, p, 0u32, 0u32],
    );
    let started = std::time::Instant::now();
    while e.mem.u32(p + READY) == 0 {
        assert!(started.elapsed() < Duration::from_secs(20), "a hang");
        std::thread::yield_now();
    }
    e.call(slot("EnterCriticalSection"), &args![section]);
    assert_eq!(e.mem.u32(p + ANSWER), SUM, "served, not refused");
    e.call(slot("LeaveCriticalSection"), &args![section]);
    assert_eq!(ran(K), vec![std::thread::current().id()], "on main, once");
    assert_eq!(main_calls::counts(&e), (1, 0));
}

/// Main sleeps in a loop until the asking thread is done (the game's own polling waits): the
/// `Sleep` import serves before it sleeps.
#[test]
fn main_serves_a_handed_call_where_it_sleeps() {
    fn helper(e: &mut Engine, a: &[u32]) -> Ret {
        ask(e, a[0]);
        Ret::default()
    }
    const K: u32 = 0x2000_1388;
    let (mut e, slot, p) = engine(K, 2_000);
    e.register(THREAD, helper);
    e.call(
        slot("CreateThread"),
        &args![0u32, 0u32, THREAD, p, 0u32, 0u32],
    );
    let started = std::time::Instant::now();
    while e.mem.u32(p + ANSWER) == 0 {
        assert!(started.elapsed() < Duration::from_secs(20), "a hang");
        e.call(slot("Sleep"), &args![1u32]);
    }
    assert_eq!(e.mem.u32(p + ANSWER), SUM, "served, not refused");
    assert_eq!(ran(K), vec![std::thread::current().id()], "on main, once");
}

/// #1406's shape: main runs a long stretch of game code with no wait, no sleep and no frame in it
/// (a load into a cell), only platform calls (its file reads; here `GetCurrentDirectoryA`, under the
/// kernel lock as they are), while a game thread hands it call after call. Every call is served at
/// main's next platform call, none is refused, and none waits anywhere near its limit.
#[test]
fn main_serves_handed_calls_at_its_platform_calls_in_a_long_stretch_without_waits() {
    const CALLS: u32 = 40;
    fn helper(e: &mut Engine, a: &[u32]) -> Ret {
        let p = a[0];
        let mut slowest = 0u32;
        for i in 0..CALLS {
            let asked = std::time::Instant::now();
            ask(e, p);
            slowest = slowest.max(asked.elapsed().as_millis() as u32);
            let answer = e.mem.u32(p + ANSWER);
            if answer == SUM {
                e.mem.set_u32(p + FIRST, i + 1);
            }
        }
        e.mem.set_u32(p + SECOND, slowest);
        e.mem.set_u32(p + READY, 1);
        Ret::default()
    }
    const K: u32 = 0x2000_1406;
    let (mut e, slot, p) = engine(K, 5_000);
    // In a frame, as the game's load runs: main's platform calls are outermost ones (the
    // start-up's hold of the kernel lock given back, as the first frame does).
    end_start_hold_for_tests(&e);
    e.register(THREAD, helper);
    e.call(
        slot("CreateThread"),
        &args![0u32, 0u32, THREAD, p, 0u32, 0u32],
    );
    let read = slot("GetCurrentDirectoryA");
    let started = std::time::Instant::now();
    while e.mem.u32(p + READY) == 0 {
        assert!(started.elapsed() < Duration::from_secs(60), "a hang");
        e.call(read, &args![0u32, 0u32]);
    }
    assert_eq!(e.mem.u32(p + FIRST), CALLS, "every call served");
    assert_eq!(
        main_calls::counts(&e),
        (u64::from(CALLS), 0),
        "none refused"
    );
    assert_eq!(ran(K).len(), CALLS as usize);
    assert!(
        ran(K).iter().all(|t| *t == std::thread::current().id()),
        "on main's OS thread"
    );
    let slowest = e.mem.u32(p + SECOND);
    assert!(
        slowest < 1_000,
        "a call waited {slowest} ms for main's next platform call"
    );
}

/// A blocked main thread (#1386's other half): main is held in a wait that serves nothing (the
/// host's own, outside the game's waits) for longer than the limit. The asking thread's wait
/// ends at the limit on the wall clock, not on a clock main drives: its call is refused, and it
/// goes on. Main's next wait serves again.
#[test]
fn with_main_blocked_outside_the_games_waits_the_call_is_withdrawn_at_the_limit() {
    fn helper(e: &mut Engine, a: &[u32]) -> Ret {
        let p = a[0];
        ask(e, p);
        e.mem.set_u32(p + FIRST, e.mem.u32(p + ANSWER));
        e.mem.set_u32(p + READY, 1);
        // A second call, once main waits again: served. Until main is in that wait, a call is
        // refused after the short wait (main has not served since the withdrawal).
        e.mem.set_u32(p + KEY, e.mem.u32(p + KEY) + 1);
        let started = std::time::Instant::now();
        let second = loop {
            ask(e, p);
            let answer = e.mem.u32(p + ANSWER);
            let refused = answer == REFUSED || answer == REFUSED + 1;
            if !refused || started.elapsed() > Duration::from_secs(20) {
                break answer;
            }
            std::thread::yield_now();
        };
        e.mem.set_u32(p + SECOND, second);
        let (semaphore, release) = (e.mem.u32(p + OBJECT), e.mem.u32(p + IMPORT_A));
        e.call(release, &args![semaphore, 1u32, 0u32]);
        Ret::default()
    }
    const K: u32 = 0x2000_1390;
    let (mut e, slot, p) = engine(K, 100);
    e.register(THREAD, helper);
    let semaphore = e
        .call(slot("CreateSemaphoreA"), &args![0u32, 0u32, 1u32, 0u32])
        .eax;
    e.mem.set_u32(p + OBJECT, semaphore);
    e.mem.set_u32(p + IMPORT_A, slot("ReleaseSemaphore"));
    let started = std::time::Instant::now();
    e.call(
        slot("CreateThread"),
        &args![0u32, 0u32, THREAD, p, 0u32, 0u32],
    );
    // Main is blocked: a plain condition variable nobody signals, the engine's clock untouched.
    let nobody = (Mutex::new(()), Condvar::new());
    while e.mem.u32(p + READY) == 0 {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the withdrawal never came"
        );
        drop(wait_for(
            &nobody.1,
            guard(&nobody.0),
            Duration::from_millis(5),
        ));
    }
    assert_eq!(e.mem.u32(p + FIRST), REFUSED, "withdrawn at the limit");
    assert!(started.elapsed() >= Duration::from_millis(100));
    assert!(ran(K).is_empty(), "the withdrawn call is never run");
    main_calls::set_wait_limit(&mut e, Duration::from_secs(20));
    let wait = slot("WaitForSingleObject");
    assert_eq!(e.call(wait, &args![semaphore, 0xffff_ffffu32]).eax, 0);
    assert_eq!(e.mem.u32(p + SECOND), SUM, "main's next wait serves again");
    assert!(ran(K).is_empty());
    assert_eq!(ran(K + 1), vec![std::thread::current().id()]);
}

// ---------------------------------------------------------------------------------------------
// The list of the places a thread parks
// ---------------------------------------------------------------------------------------------

/// What a function that parks its thread does about the calls handed to main.
enum Site {
    /// Its own text serves ([`serve_parked`] or `main_calls::serve_in_wait`).
    Serves,
    /// It parks for the named function(s) of the same file, each of which serves.
    ServedBy(&'static str),
    /// Main is not held there by a thread that asks, for the reason given.
    Not(&'static str),
}

const HELPER: &str = "main waits for a helper that runs a job with main's own engine, on main's \
                      behalf: plugin code it reaches runs in place, nothing is handed over";
const HELPER_IDLE: &str = "a helper's own wait for its next job";
const KERNEL_LOCK: &str = "the kernel lock: a thread that asks gives it back for its wait \
                           (`main_calls::run_on_main`)";
const BARRIER: &str = "a barrier (the host's, between frames): a thread that asks has left the \
                       guest and is not waited for";

/// Every function of the real threads' modules that parks, sleeps or waits on a condition
/// variable, by file.
const SITES: &[(&str, &str, Site)] = &[
    (
        "real_threads.rs",
        "wait",
        Site::Not("the condition variable itself; its callers are here"),
    ),
    ("real_threads.rs", "wait_for", Site::Not("as `wait`")),
    ("real_threads.rs", "acquire_here", Site::Not(KERNEL_LOCK)),
    ("real_threads.rs", "wait_change", Site::Not(KERNEL_LOCK)),
    ("real_threads.rs", "enter_guest", Site::Not(BARRIER)),
    ("real_threads.rs", "barrier", Site::Not(BARRIER)),
    (
        "real_threads.rs",
        "wait_for_objects",
        Site::ServedBy("block"),
    ),
    ("real_threads.rs", "enter_critical_section", Site::Serves),
    (
        "real_threads.rs",
        "real_sleep_here",
        Site::ServedBy("sleep"),
    ),
    (
        "real_threads.rs",
        "watch_for_hangs",
        Site::Not("the watchdog's own thread"),
    ),
    (
        "real_threads.rs",
        "lock_briefly",
        Site::Not("the dump's try for a lock, 10 ms at most"),
    ),
    ("real_threads.rs", "drop", Site::Not(HELPER)),
    ("real_threads.rs", "run_helper", Site::Not(HELPER_IDLE)),
    ("real_threads.rs", "wait_draw", Site::Not(HELPER)),
    ("real_threads.rs", "finish_draw_at_exit", Site::Not(HELPER)),
    ("real_threads.rs", "run_draw_helper", Site::Not(HELPER_IDLE)),
    ("real_threads.rs", "wait_scene", Site::Not(HELPER)),
    (
        "real_threads.rs",
        "run_scene_helper",
        Site::Not(HELPER_IDLE),
    ),
    ("real_sync.rs", "wait", Site::Serves),
    ("real_threads/havok.rs", "join_havok", Site::Not(HELPER)),
    (
        "real_threads/havok.rs",
        "run_havok_helper",
        Site::Not(HELPER_IDLE),
    ),
];

/// The modules' own text, tests left out.
fn sources() -> [(&'static str, &'static str); 4] {
    [
        ("real_threads.rs", include_str!("../real_threads.rs")),
        ("real_sync.rs", include_str!("../real_sync.rs")),
        ("real_threads/havok.rs", include_str!("havok.rs")),
        ("real_threads/loader.rs", include_str!("loader.rs")),
    ]
}

/// The name a line declares a function with.
fn declared(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let t = t
        .strip_prefix("pub(crate) ")
        .or_else(|| t.strip_prefix("pub(super) "));
    let t = t
        .or_else(|| line.trim_start().strip_prefix("pub "))
        .unwrap_or(line.trim_start());
    let rest = t.strip_prefix("fn ")?;
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))?;
    Some(&rest[..end])
}

/// Whether a line of code parks, sleeps or waits on a condition variable.
fn parks(line: &str) -> bool {
    let t = line.trim_start();
    if t.starts_with("//") {
        return false;
    }
    [
        "thread::park(",
        "park_timeout(",
        "thread::sleep(",
        " wait(&",
        "wait_for(&",
        ".wait(",
        ".wait_timeout(",
        ".wait_while(",
    ]
    .iter()
    .any(|p| line.contains(p))
}

/// (function, its text) for every function of `text` before its tests, in order.
fn functions(text: &str) -> Vec<(&str, String)> {
    let mut out: Vec<(&str, String)> = Vec::new();
    for line in text.lines() {
        if line.starts_with("#[cfg(test)]") {
            break;
        }
        if let Some(name) = declared(line) {
            out.push((name, String::new()));
        }
        if let Some(last) = out.last_mut() {
            last.1.push_str(line);
            last.1.push('\n');
        }
    }
    out
}

fn serves(body: &str) -> bool {
    body.contains("serve_parked(") || body.contains("main_calls::serve_in_wait(")
}

/// What is wrong with `sites` for `sources`: a function that parks and is not listed, a listed
/// one that does not serve as it says, or a row for a function that no longer parks.
fn unserved(sources: &[(&str, &str)], sites: &[(&str, &str, Site)]) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut parking = std::collections::BTreeSet::new();
    for (file, text) in sources {
        let functions = functions(text);
        for (name, body) in &functions {
            if !body.lines().any(parks) {
                continue;
            }
            parking.insert((*file, *name));
            let Some((_, _, site)) = sites.iter().find(|s| s.0 == *file && s.1 == *name) else {
                wrong.push(format!(
                    "{file}: `{name}` parks its thread and is not in SITES: main may wait there \
                     for a thread that handed it a call; serve there (`serve_parked`) or say \
                     why not"
                ));
                continue;
            };
            match site {
                Site::Serves if !serves(body) => {
                    wrong.push(format!(
                        "{file}: `{name}` is listed as serving and does not"
                    ));
                }
                Site::ServedBy(by) => {
                    let callers: Vec<_> = functions.iter().filter(|f| f.0 == *by).collect();
                    if callers.is_empty() || callers.iter().any(|f| !serves(&f.1)) {
                        wrong.push(format!(
                            "{file}: `{name}` is served by `{by}`, and a `{by}` does not serve"
                        ));
                    }
                }
                Site::Not("") => {
                    wrong.push(format!("{file}: `{name}` gives no reason"));
                }
                _ => {}
            }
        }
    }
    for (file, name, _) in sites {
        if !parking.contains(&(*file, *name)) {
            wrong.push(format!("{file}: `{name}` is in SITES and does not park"));
        }
    }
    wrong
}

/// Every place a thread parks in the real threads' modules serves the calls handed to main, or
/// says why main is never held there by a thread that asks. A new wait fails here until it is
/// listed.
#[test]
fn main_wait_sites() {
    let wrong = unserved(&sources(), SITES);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The check catches what it is for: a wait that is not listed, and a listed one whose serving
/// was taken out.
#[test]
fn the_wait_site_check_names_an_unserved_wait() {
    let new = "fn fresh_wait(w: &World) {\n    std::thread::park();\n}\n";
    let wrong = unserved(&[("real_sync.rs", new)], &[]);
    assert!(
        wrong.len() == 1 && wrong[0].contains("`fresh_wait` parks"),
        "{wrong:?}"
    );
    let bare = "fn wait(e: &mut Engine) {\n    std::thread::park();\n}\n";
    let wrong = unserved(
        &[("real_sync.rs", bare)],
        &[("real_sync.rs", "wait", Site::Serves)],
    );
    assert!(
        wrong.len() == 1 && wrong[0].contains("does not"),
        "{wrong:?}"
    );
    let by = "fn block() {}\nfn inner() {\n    std::thread::park();\n}\n";
    let rows = [("real_sync.rs", "inner", Site::ServedBy("block"))];
    assert_eq!(unserved(&[("real_sync.rs", by)], &rows).len(), 1);
    let gone = unserved(&[("real_sync.rs", "fn wait() {}\n")], &rows);
    assert!(
        gone.len() == 1 && gone[0].contains("does not park"),
        "{gone:?}"
    );
}

/// The platform-call entries main's calls pass through: a function of the real threads' modules
/// that starts the hitch recorder's platform call (`fork_hitch::enter_call`, every kernel-locked and
/// device-locked call's entry). Each serves before it, so a long stretch of game code that makes
/// platform calls (a load: #1406) serves the calls handed to main.
fn platform_entries_unserved(sources: &[(&str, &str)]) -> (usize, Vec<String>) {
    let mut entries = 0;
    let mut wrong = Vec::new();
    for (file, text) in sources {
        for (name, body) in functions(text) {
            let Some(enter) = body.find("fork_hitch::enter_call(") else {
                continue;
            };
            entries += 1;
            match body.find("main_calls::serve_at_platform_call(") {
                Some(at) if at < enter => {}
                _ => wrong.push(format!(
                    "{file}: `{name}` is a platform call's entry and does not serve before it \
                     (`main_calls::serve_at_platform_call`)"
                )),
            }
        }
    }
    (entries, wrong)
}

#[test]
fn platform_call_entries_serve() {
    let (entries, wrong) = platform_entries_unserved(&sources());
    assert!(
        entries >= 2,
        "the kernel lock's and the device lock's entries: {entries}"
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let bare =
        "fn locked_call(e: &mut Engine) {\n    let _call = fork_hitch::enter_call(1, &[]);\n}\n";
    let (n, wrong) = platform_entries_unserved(&[("real_threads.rs", bare)]);
    assert!(n == 1 && wrong.len() == 1, "{wrong:?}");
}
