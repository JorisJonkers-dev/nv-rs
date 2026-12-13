// SPDX-License-Identifier: GPL-3.0-only
//! The C++ standard library the plugins import (`msvcp140.dll`), as host functions over guest
//! memory: the fork's own implementation (ADR-0018, owner's decision of 2026-12-13), written
//! from documented behaviour only: the C++ standard, Microsoft's public documentation, and what
//! the plugins themselves do with a name (their import lists, how they call it, the objects they
//! lay out themselves). Nothing here comes from Microsoft's library, its installer or its
//! sources. Where no document fixes a layout, the comment beside it says which plugin usage it
//! was read from.
//!
//! A name the host provides here answers a plugin's import unless the user supplied a
//! `msvcp140.dll` of their own (`NV_PLUGIN_RUNTIME`): then that file's export wins.
//!
//! Provided so far: the mutex group (`_Mtx_*`), the locale lock (`_Lockit`), and the helpers
//! that throw (`_Throw_Cpp_error`, `_X*`). The streams and locale groups are not built.
//!
//! **Mutexes.** Plugin code runs on the game's main thread only (#1383: a call from another
//! game thread is handed to main), so a mutex never has to block: it is a recursion count and an
//! owner in the plugin's own object. The owner is the id `GetCurrentThreadId` answers: the main
//! thread's, or a started thread's own while its function runs (`threads.rs`). A lock that would have to wait (held by another owner, or a
//! plain mutex locked again by its owner) cannot be waited for, so it is refused with one report
//! line and `_Thrd_busy`; it never hangs.
//!
//! The object (`_Mtx_internal_imp_t`, what a `std::mutex` holds), 48 bytes on x86. No document
//! fixes it; it is read from the plugins, which make it themselves as static data (they import
//! no `_Mtx_init_in_situ`):
//!
//! - `+0` the type word. ShowOffNVSE.dll's and johnnyguitar.dll's static `std::mutex` objects
//!   hold 2 there, every other byte 0 but the owner.
//! - `+40` the owner's thread id, `-1` in the static data of both DLLs (no owner).
//! - `+44` the recursion count. Both DLLs read it right after `_Mtx_lock` answered 0 and
//!   compare it with `INT_MAX` (their inlined level check), so the library counts there.
//! - the size: in both DLLs the next static object starts 48 bytes after the mutex.
//!
//! The recursion flag of the type word (`0x100`, a `std::recursive_mutex`) and the functions no
//! local plugin imports (`_Mtx_init_in_situ`, `_Mtx_destroy_in_situ`, `_Mtx_trylock`,
//! `_Mtx_current_owns`: a plugin built with an older toolset does) are from public descriptions
//! of the Visual C++ ABI, not from a plugin's usage: none of the 45 local DLLs exercises them.
//!
//! The calls, as both DLLs make them: `_Mtx_lock(mtx)` and `_Mtx_unlock(mtx)` are `cdecl` with
//! one word; a non-zero answer of `_Mtx_lock` makes the plugin call `_Throw_Cpp_error(5)`.

use crate::crt::{cstr, rd, wr};
use crate::threads::current_id;
use crate::winapi_more::who;
use crate::x86::{Cpu, Stop, ECX};
use crate::{report, CpuFn, HostFn};
use engine_core::prelude::*;

/// The thread functions' answers (`_Thrd_result`): success, and "the resource is held".
pub(crate) const THRD_SUCCESS: u32 = 0;
pub(crate) const THRD_BUSY: u32 = 3;

/// The mutex object's fields and size (the module's text says where each is read from).
const MTX_TYPE: u32 = 0;
const MTX_OWNER: u32 = 40;
const MTX_COUNT: u32 = 44;
pub(crate) const MTX_SIZE: u32 = 48;
/// The type word's flag of a recursive mutex.
pub(crate) const MTX_RECURSIVE: u32 = 0x100;
/// The owner word of a mutex nobody holds, as the plugins' static objects have it.
const NO_OWNER: u32 = u32::MAX;

fn word(e: &mut Engine, at: u32) -> Result<u32, Stop> {
    let b = rd(e, at, 4)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn set_word(e: &mut Engine, at: u32, v: u32) -> Result<(), Stop> {
    wr(e, at, &v.to_le_bytes())
}

/// What a lock attempt found.
enum Held {
    /// Free, or held by this thread and recursive: taken, the count one higher.
    Taken,
    /// Held by this thread and not recursive.
    Again,
    /// Held by another owner (the id).
    Other(u32),
}

fn take(e: &mut Engine, m: u32) -> Result<Held, Stop> {
    let me = current_id(e);
    let count = word(e, m + MTX_COUNT)?;
    if count == 0 {
        set_word(e, m + MTX_OWNER, me)?;
        set_word(e, m + MTX_COUNT, 1)?;
        return Ok(Held::Taken);
    }
    let owner = word(e, m + MTX_OWNER)?;
    if owner != me {
        return Ok(Held::Other(owner));
    }
    if word(e, m + MTX_TYPE)? & MTX_RECURSIVE == 0 {
        return Ok(Held::Again);
    }
    // The plugin's own level check reads the count and refuses at `INT_MAX`: no wrap here.
    set_word(
        e,
        m + MTX_COUNT,
        count.saturating_add(1).min(i32::MAX as u32),
    )?;
    Ok(Held::Taken)
}

/// `int _Mtx_lock(_Mtx_t mtx)`: takes the mutex, `_Thrd_success`. A lock that would have to
/// wait is refused (`_Thrd_busy`, one report line): no other thread runs plugin code, so the
/// wait would never end. The C++ standard leaves a second `lock` of a `std::mutex` by its owner
/// undefined and names `resource_deadlock_would_occur` for an implementation that detects it;
/// the plugins throw exactly that (`_Throw_Cpp_error(5)`) on a non-zero answer.
fn mtx_lock(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let m = a[0];
    let why = match take(e, m)? {
        Held::Taken => return Ok(THRD_SUCCESS),
        Held::Again => "it is held by this thread already and is not recursive".to_string(),
        Held::Other(owner) => format!("thread {owner:#x} holds it"),
    };
    let file = who(e);
    report(
        e,
        format!(
            "{file}: _Mtx_lock({m:#010x}) refused: {why}, and plugin code runs on the game's \
             thread only, so the wait would not end"
        ),
    );
    Ok(THRD_BUSY)
}

/// `int _Mtx_trylock(_Mtx_t mtx)`: as [`mtx_lock`] without waiting: `_Thrd_busy` when the mutex
/// is held and cannot be taken again (`std::mutex::try_lock` answers false), no report line.
fn mtx_trylock(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    Ok(match take(e, a[0])? {
        Held::Taken => THRD_SUCCESS,
        Held::Again | Held::Other(_) => THRD_BUSY,
    })
}

/// `int _Mtx_unlock(_Mtx_t mtx)`: one level given back; at the last the mutex has no owner.
/// The standard requires the caller to own the mutex; one that does not is reported and nothing
/// changes.
fn mtx_unlock(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let m = a[0];
    let count = word(e, m + MTX_COUNT)?;
    let owner = word(e, m + MTX_OWNER)?;
    if count == 0 || owner != current_id(e) {
        let file = who(e);
        report(
            e,
            format!("{file}: _Mtx_unlock({m:#010x}): this thread does not hold it, nothing done"),
        );
        return Ok(THRD_SUCCESS);
    }
    set_word(e, m + MTX_COUNT, count - 1)?;
    if count == 1 {
        set_word(e, m + MTX_OWNER, NO_OWNER)?;
    }
    Ok(THRD_SUCCESS)
}

/// `void _Mtx_init_in_situ(_Mtx_t mtx, int type)`: a free mutex of that type in the caller's
/// storage, as the plugins' static objects are laid out.
fn mtx_init_in_situ(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    wr(e, a[0], &[0u8; MTX_SIZE as usize])?;
    set_word(e, a[0] + MTX_TYPE, a[1])?;
    set_word(e, a[0] + MTX_OWNER, NO_OWNER)?;
    Ok(0)
}

/// `void _Mtx_destroy_in_situ(_Mtx_t mtx)`: nothing to give back, the state is the object.
fn mtx_destroy_in_situ(_: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    Ok(0)
}

/// `bool _Mtx_current_owns(_Mtx_t mtx)`: whether the calling thread holds it.
fn mtx_current_owns(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let held = word(e, a[0] + MTX_COUNT)? != 0 && word(e, a[0] + MTX_OWNER)? == current_id(e);
    Ok(u32::from(held))
}

/// `std::_Lockit::_Lockit(int kind)` (`thiscall`, one word, as johnnyguitar.dll's inlined
/// `std::use_facet` calls it: the object in `ecx`, `push 0`): the library's own lock around its
/// locale tables. One thread runs plugin code, so there is nothing to wait for; the kind is kept
/// in the object's first word (the plugins give it a stack slot of at least one word).
fn lockit_ctor(e: &mut Engine, cpu: &mut Cpu, a: &[u32]) -> Result<Option<u32>, Stop> {
    let this = cpu.r[ECX];
    set_word(e, this, a[0])?;
    Ok(Some(this))
}

/// `std::_Lockit::~_Lockit()` (`thiscall`, no word).
fn lockit_dtor(_: &mut Engine, _: &mut Cpu, _: &[u32]) -> Result<Option<u32>, Stop> {
    Ok(Some(0))
}

/// `[[noreturn]] void std::_Throw_Cpp_error(int code)`: throws a `std::system_error` for one of
/// the library's own thread errors (the plugins pass 5 after a refused lock and 6 when the
/// recursion count is at its limit). The host's runtime cannot throw into plugin code yet (the
/// exception's type lives in the library that is not built), so the call ends there, named.
fn throw_cpp_error(_: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    Err(Stop::Runtime(format!(
        "std::_Throw_Cpp_error({}) would throw a std::system_error",
        a[0] as i32
    )))
}

/// The helpers the plugins' inlined containers and strings call where the C++ standard says an
/// exception is thrown (`void __cdecl std::_X...`, as their decorated names say; none returns):
/// `std::length_error`, `std::out_of_range` and `std::invalid_argument` with the caller's
/// message, `std::bad_alloc` and `std::bad_function_call` without one. The exception types live
/// in the library that is not built, so the host cannot throw them into plugin code yet: the
/// call ends there with the helper and its message named, and the plugin is marked failed with
/// that line, as for any call that stops.
fn x_with_message(e: &mut Engine, helper: &str, thrown: &str, text: u32) -> Result<u32, Stop> {
    let message = String::from_utf8_lossy(&cstr(e, text)?).into_owned();
    Err(Stop::Runtime(format!(
        "std::{helper}(\"{message}\") would throw a {thrown}"
    )))
}
fn x_length_error(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    x_with_message(e, "_Xlength_error", "std::length_error", a[0])
}
fn x_out_of_range(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    x_with_message(e, "_Xout_of_range", "std::out_of_range", a[0])
}
fn x_invalid_argument(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    x_with_message(e, "_Xinvalid_argument", "std::invalid_argument", a[0])
}
fn x_bad_alloc(_: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    Err(Stop::Runtime(
        "std::_Xbad_alloc() would throw a std::bad_alloc".into(),
    ))
}
fn x_bad_function_call(_: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    Err(Stop::Runtime(
        "std::_Xbad_function_call() would throw a std::bad_function_call".into(),
    ))
}

/// How an import of the library is answered.
#[derive(Clone, Copy)]
pub(crate) enum Entry {
    /// `cdecl`: the function and its argument words.
    Cdecl(HostFn, u32),
    /// `thiscall`: the object in `ecx`, the callee takes its argument words off the stack.
    This(CpuFn, u32),
}

const CDECL: &[(&str, HostFn, u32)] = &[
    ("_Mtx_lock", mtx_lock, 1),
    ("_Mtx_unlock", mtx_unlock, 1),
    ("_Mtx_trylock", mtx_trylock, 1),
    ("_Mtx_init_in_situ", mtx_init_in_situ, 2),
    ("_Mtx_destroy_in_situ", mtx_destroy_in_situ, 1),
    ("_Mtx_current_owns", mtx_current_owns, 1),
    ("?_Throw_Cpp_error@std@@YAXH@Z", throw_cpp_error, 1),
    ("?_Xlength_error@std@@YAXPBD@Z", x_length_error, 1),
    ("?_Xout_of_range@std@@YAXPBD@Z", x_out_of_range, 1),
    ("?_Xinvalid_argument@std@@YAXPBD@Z", x_invalid_argument, 1),
    ("?_Xbad_alloc@std@@YAXXZ", x_bad_alloc, 0),
    ("?_Xbad_function_call@std@@YAXXZ", x_bad_function_call, 0),
];

const THISCALL: &[(&str, CpuFn, u32)] = &[
    ("??0_Lockit@std@@QAE@H@Z", lockit_ctor, 1),
    ("??1_Lockit@std@@QAE@XZ", lockit_dtor, 0),
];

/// The host's own answer for an import of `msvcp140.dll`, if it has one.
pub(crate) fn lookup(dll: &str, name: &str) -> Option<Entry> {
    if !dll.eq_ignore_ascii_case("msvcp140.dll") {
        return None;
    }
    if let Some(s) = CDECL.iter().find(|s| s.0 == name) {
        return Some(Entry::Cdecl(s.1, s.2));
    }
    THISCALL
        .iter()
        .find(|s| s.0 == name)
        .map(|s| Entry::This(s.1, s.2))
}

#[cfg(test)]
#[path = "msvcp_tests.rs"]
mod tests;
