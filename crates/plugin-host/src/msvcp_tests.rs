// SPDX-License-Identifier: GPL-3.0-only
//! The host's own C++ library (`msvcp`): each function called as the plugins call it, on
//! objects laid out as the plugins lay theirs out, and a made-up DLL whose `Load` has the shape
//! of ShowOffNVSE.dll's own.

use super::*;
use crate::testdll as dll;
use crate::{
    bind_import, call_guest_regs, load, plugins_loaded, reports, set_enabled, state,
    supply_runtime, Plugin, MAIN_THREAD_ID,
};

fn engine() -> Engine {
    let mut e = Engine::new();
    state(&mut e).plugins.push(Plugin {
        file: "cxx.dll".into(),
        ..Plugin::default()
    });
    e
}

fn f(name: &str) -> HostFn {
    match lookup("MSVCP140.dll", name) {
        Some(Entry::Cdecl(f, _)) => f,
        _ => panic!("{name}"),
    }
}

fn call(e: &mut Engine, name: &str, args: &[u32]) -> u32 {
    f(name)(e, args).expect("answers")
}

/// A mutex as a plugin's static data has it: the type word, owner -1, everything else 0.
fn mutex(e: &mut Engine, ty: u32) -> u32 {
    let m = e.mem.alloc(MTX_SIZE);
    e.mem.zero(m, MTX_SIZE);
    e.mem.set_u32(m, ty);
    e.mem.set_u32(m + 40, u32::MAX);
    m
}

fn owner_and_count(e: &Engine, m: u32) -> (u32, u32) {
    (e.mem.u32(m + 40), e.mem.u32(m + 44))
}

#[test]
fn a_lock_takes_the_mutex_and_an_unlock_gives_it_back() {
    let mut e = engine();
    let m = mutex(&mut e, 2);
    for _ in 0..3 {
        assert_eq!(call(&mut e, "_Mtx_lock", &[m]), THRD_SUCCESS);
        // The count the plugins read after the lock, and the owner.
        assert_eq!(owner_and_count(&e, m), (MAIN_THREAD_ID, 1));
        assert_eq!(call(&mut e, "_Mtx_current_owns", &[m]), 1);
        assert_eq!(call(&mut e, "_Mtx_unlock", &[m]), THRD_SUCCESS);
        assert_eq!(owner_and_count(&e, m), (u32::MAX, 0));
        assert_eq!(call(&mut e, "_Mtx_current_owns", &[m]), 0);
    }
    // The other words of the object are the plugin's: untouched.
    assert_eq!(e.mem.u32(m), 2);
    assert!((4..40).step_by(4).all(|o| e.mem.u32(m + o) == 0));
    assert!(reports(&mut e).is_empty(), "{:?}", reports(&mut e));
}

#[test]
fn a_recursive_mutex_counts_its_levels() {
    let mut e = engine();
    let m = mutex(&mut e, MTX_RECURSIVE | 2);
    for level in 1..=3 {
        assert_eq!(call(&mut e, "_Mtx_lock", &[m]), THRD_SUCCESS);
        assert_eq!(owner_and_count(&e, m), (MAIN_THREAD_ID, level));
    }
    assert_eq!(call(&mut e, "_Mtx_trylock", &[m]), THRD_SUCCESS);
    assert_eq!(owner_and_count(&e, m), (MAIN_THREAD_ID, 4));
    for level in (0..4).rev() {
        assert_eq!(call(&mut e, "_Mtx_unlock", &[m]), THRD_SUCCESS);
        assert_eq!(e.mem.u32(m + 44), level);
    }
    assert_eq!(owner_and_count(&e, m), (u32::MAX, 0));
    assert!(reports(&mut e).is_empty(), "{:?}", reports(&mut e));
}

#[test]
fn a_recursive_mutex_at_its_limit_stays_there_for_the_plugins_own_check() {
    let mut e = engine();
    let m = mutex(&mut e, MTX_RECURSIVE | 2);
    e.mem.set_u32(m + 40, MAIN_THREAD_ID);
    e.mem.set_u32(m + 44, i32::MAX as u32 - 1);
    assert_eq!(call(&mut e, "_Mtx_lock", &[m]), THRD_SUCCESS);
    assert_eq!(e.mem.u32(m + 44), i32::MAX as u32);
    assert_eq!(call(&mut e, "_Mtx_lock", &[m]), THRD_SUCCESS);
    assert_eq!(e.mem.u32(m + 44), i32::MAX as u32);
}

#[test]
fn a_trylock_on_a_held_plain_mutex_answers_busy_and_says_nothing() {
    let mut e = engine();
    let m = mutex(&mut e, 2);
    assert_eq!(call(&mut e, "_Mtx_trylock", &[m]), THRD_SUCCESS);
    assert_eq!(call(&mut e, "_Mtx_trylock", &[m]), THRD_BUSY);
    assert_eq!(owner_and_count(&e, m), (MAIN_THREAD_ID, 1));
    assert!(reports(&mut e).is_empty(), "{:?}", reports(&mut e));
}

#[test]
fn a_lock_that_would_wait_is_refused_with_a_line_and_does_not_hang() {
    let mut e = engine();
    // A plain mutex locked again by its owner.
    let m = mutex(&mut e, 2);
    assert_eq!(call(&mut e, "_Mtx_lock", &[m]), THRD_SUCCESS);
    assert_eq!(call(&mut e, "_Mtx_lock", &[m]), THRD_BUSY);
    assert_eq!(owner_and_count(&e, m), (MAIN_THREAD_ID, 1));
    // A mutex another thread holds (none can today): refused too, also when recursive.
    let other = mutex(&mut e, MTX_RECURSIVE | 2);
    e.mem.set_u32(other + 40, 0x77);
    e.mem.set_u32(other + 44, 1);
    assert_eq!(call(&mut e, "_Mtx_lock", &[other]), THRD_BUSY);
    assert_eq!(call(&mut e, "_Mtx_trylock", &[other]), THRD_BUSY);
    assert_eq!(call(&mut e, "_Mtx_current_owns", &[other]), 0);
    assert_eq!(owner_and_count(&e, other), (0x77, 1));
    let lines = reports(&mut e);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(
        lines[0].contains("_Mtx_lock(") && lines[0].contains("refused: it is held by this thread"),
        "{lines:?}"
    );
    assert!(
        lines[1].contains("refused: thread 0x77 holds it"),
        "{lines:?}"
    );
}

#[test]
fn an_unlock_of_a_mutex_not_held_changes_nothing_and_says_so() {
    let mut e = engine();
    let m = mutex(&mut e, 2);
    assert_eq!(call(&mut e, "_Mtx_unlock", &[m]), THRD_SUCCESS);
    assert_eq!(owner_and_count(&e, m), (u32::MAX, 0));
    let lines = reports(&mut e);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("_Mtx_unlock(") && lines[0].contains("does not hold it"));
}

#[test]
fn init_in_situ_makes_the_object_the_plugins_static_data_holds() {
    let mut e = engine();
    let m = e.mem.alloc(MTX_SIZE + 4);
    e.mem.write(m, &[0xaa; MTX_SIZE as usize + 4]);
    call(&mut e, "_Mtx_init_in_situ", &[m, 2]);
    let made: Vec<u32> = (0..MTX_SIZE).step_by(4).map(|o| e.mem.u32(m + o)).collect();
    assert_eq!(made, [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, u32::MAX, 0]);
    // 48 bytes and no more.
    assert_eq!(e.mem.u32(m + MTX_SIZE), 0xaaaa_aaaa);
    assert_eq!(call(&mut e, "_Mtx_lock", &[m]), THRD_SUCCESS);
    assert_eq!(call(&mut e, "_Mtx_unlock", &[m]), THRD_SUCCESS);
    call(&mut e, "_Mtx_destroy_in_situ", &[m]);
}

#[test]
fn a_mutex_at_an_unmapped_address_stops_the_call_and_not_the_host() {
    let mut e = engine();
    assert!(matches!(
        f("_Mtx_lock")(&mut e, &[0x7000_0000]),
        Err(Stop::Fault { .. })
    ));
}

/// `_Lockit` is `thiscall`: the object in `ecx`, its one word taken off the stack by the callee.
#[test]
fn the_locale_lock_is_made_and_dropped_in_the_callers_object() {
    let mut e = engine();
    let obj = e.mem.alloc(16);
    e.mem.write(obj, &[0xff; 16]);
    let (ctor, known) = bind_import(&mut e, "MSVCP140.dll", "??0_Lockit@std@@QAE@H@Z");
    assert!(known);
    let (dtor, known) = bind_import(&mut e, "MSVCP140.dll", "??1_Lockit@std@@QAE@XZ");
    assert!(known);
    assert_eq!(call_guest_regs(&mut e, 0, ctor, &[0], (obj, 0)), Ok(obj));
    assert_eq!(e.mem.u32(obj), 0);
    assert_eq!(e.mem.u32(obj + 4), u32::MAX);
    assert!(call_guest_regs(&mut e, 0, dtor, &[], (obj, 0)).is_ok());
    assert!(reports(&mut e).is_empty(), "{:?}", reports(&mut e));
}

#[test]
fn a_helper_that_throws_ends_the_call_and_is_named() {
    let mut e = engine();
    let r = f("?_Throw_Cpp_error@std@@YAXH@Z")(&mut e, &[5]);
    let Err(stop) = r else {
        panic!("{r:?}");
    };
    let text = stop.to_string();
    assert!(
        text.contains("std::_Throw_Cpp_error(5) would throw a std::system_error"),
        "{text}"
    );
}

#[test]
fn only_the_cxx_librarys_own_file_name_is_answered() {
    assert!(lookup("msvcp140.dll", "_Mtx_lock").is_some());
    assert!(lookup("MSVCP140.DLL", "_Mtx_unlock").is_some());
    assert!(lookup("msvcp140_1.dll", "_Mtx_lock").is_none());
    assert!(lookup("kernel32.dll", "_Mtx_lock").is_none());
    assert!(lookup(
        "msvcp140.dll",
        "?cerr@std@@3V?$basic_ostream@DU?$char_traits@D@std@@@1@A"
    )
    .is_none());
}

fn loader_engine() -> Engine {
    let mut e = Engine::new();
    e.map(0x0118_e000, 0x9000);
    e.map(0x0300_0000, 0x1_0000);
    nvse::table::install(&mut e);
    set_enabled(&mut e, true);
    e
}

/// ShowOffNVSE.dll's whole `NVSEPlugin_Load` calls only `_Mtx_lock` and `_Mtx_unlock`, eight
/// calls alternating on one static mutex, and answers yes (in-game pass 6). A made-up DLL of
/// that shape loads with the host's own two functions and no runtime file.
#[test]
fn a_dll_whose_load_locks_and_unlocks_a_static_mutex_four_times_loads() {
    let mut e = loader_engine();
    let i = load(&mut e, "mutex.dll", &dll::build_mutex()).expect("loads");
    let p = plugins_loaded(&mut e)[i].clone();
    assert!(p.unresolved.is_empty(), "{:?}", p.unresolved);
    assert!(p.loaded && p.failed.is_none(), "{:?}", p.failed);
    let section = p.base + 0x1000;
    // Every lock answered 0, and the mutex is free again, as its static data had it.
    assert_eq!(e.mem.u32(section + dll::G_EXTRA), 1);
    assert_eq!(e.mem.u32(section + dll::G_MTX), 2);
    assert_eq!(owner_and_count(&e, section + dll::G_MTX), (u32::MAX, 0));
    assert!(reports(&mut e).is_empty(), "{:?}", reports(&mut e));
}

/// `NV_PLUGIN_RUNTIME` stays the user's option: a `msvcp140.dll` they supply answers the import
/// in the host's place.
#[test]
fn a_runtime_file_the_user_supplies_answers_in_the_hosts_place() {
    let mut e = loader_engine();
    // Its `_Mtx_lock` answers 7 and touches nothing.
    let rt = dll::build_runtime(&[
        ("_Mtx_lock", &[0xb8, 7, 0, 0, 0, 0xc3]),
        ("_Mtx_unlock", &[0x31, 0xc0, 0xc3]),
    ]);
    supply_runtime(&mut e, "msvcp140.dll", &rt).expect("runtime maps");
    let i = load(&mut e, "mutex.dll", &dll::build_mutex()).expect("loads");
    let p = plugins_loaded(&mut e)[i].clone();
    let section = p.base + 0x1000;
    assert_eq!(e.mem.u32(section + dll::G_EXTRA), 0);
    assert_eq!(owner_and_count(&e, section + dll::G_MTX), (u32::MAX, 0));
}

/// The helpers that throw: each ends the call with a line that names the helper, its message
/// and the exception the C++ standard has there.
#[test]
fn each_helper_that_throws_ends_the_call_with_its_name_and_message() {
    let mut e = engine();
    let text = e.mem.alloc(32);
    e.mem.write(text, b"vector too long\0");
    for (name, args, want) in [
        (
            "?_Xlength_error@std@@YAXPBD@Z",
            vec![text],
            "std::_Xlength_error(\"vector too long\") would throw a std::length_error",
        ),
        (
            "?_Xout_of_range@std@@YAXPBD@Z",
            vec![text],
            "std::_Xout_of_range(\"vector too long\") would throw a std::out_of_range",
        ),
        (
            "?_Xinvalid_argument@std@@YAXPBD@Z",
            vec![text],
            "std::_Xinvalid_argument(\"vector too long\") would throw a std::invalid_argument",
        ),
        (
            "?_Xbad_alloc@std@@YAXXZ",
            vec![],
            "std::_Xbad_alloc() would throw a std::bad_alloc",
        ),
        (
            "?_Xbad_function_call@std@@YAXXZ",
            vec![],
            "std::_Xbad_function_call() would throw a std::bad_function_call",
        ),
    ] {
        match f(name)(&mut e, &args) {
            Err(stop @ Stop::Runtime(_)) => {
                let line = stop.to_string();
                assert!(line.starts_with(want), "{line}");
                assert!(
                    line.ends_with("does not throw into plugin code yet"),
                    "{line}"
                );
            }
            r => panic!("{name}: {r:?}"),
        }
    }
    // A message at an unmapped address stops the call as any bad pointer does.
    assert!(matches!(
        f("?_Xlength_error@std@@YAXPBD@Z")(&mut e, &[0x7000_0000]),
        Err(Stop::Fault { .. })
    ));
}

/// A plugin whose code reaches such a helper is marked failed with that line.
#[test]
fn a_plugin_that_reaches_a_helper_that_throws_is_off_with_the_line() {
    let mut e = engine();
    e.map(0x0300_0000, 0x1000);
    let (at, known) = bind_import(&mut e, "MSVCP140.dll", "?_Xbad_alloc@std@@YAXXZ");
    assert!(known);
    // mov eax, thunk; call eax; ret
    let mut code = vec![0xb8];
    code.extend(at.to_le_bytes());
    code.extend([0xff, 0xd0, 0xc3]);
    e.mem.write(0x0300_0000, &code);
    assert_eq!(crate::guarded(&mut e, 0, "Execute", 0x0300_0000, &[]), None);
    let lines = reports(&mut e);
    assert_eq!(
        lines,
        [
            "cxx.dll: Execute: std::_Xbad_alloc() would throw a std::bad_alloc, and the host's \
          C++ library does not throw into plugin code yet"
        ],
    );
}
