// SPDX-License-Identifier: GPL-3.0-only
//! C++ exceptions in plugin calls (#808): `vcruntime140`'s `_CxxThrowException` and
//! `__CxxFrameHandler3` (and its older names) as host functions over the plugin's own exception
//! tables, written from the documented x86 layout of Visual C++'s exception data (`FuncInfo`,
//! the unwind and try-block maps, `HandlerType`, `ThrowInfo`, `CatchableType`) and the Windows
//! exception dispatch it rides on ([`crate::seh`]).
//!
//! A throw raises the `0xE06D7363` exception through the shared dispatcher, which calls each
//! registration's handler (the plugin's own code: the `mov eax, FuncInfo; jmp
//! __CxxFrameHandler3` thunk, with any cookie check in it, runs in the interpreter) from `fs:[0]`
//! outward, across nested calls into plugin code. The frame handler of a frame whose try block
//! encloses the frame's state and has a catch of the thrown type (by type name, `catch (...)` for
//! any) unwinds the frames above (`RtlUnwind`: each handler called again with the unwinding flag,
//! destructors run by each frame's unwind map, the frames of nested calls too), unwinds its own
//! frame to the try block, builds the catch object (by reference, a plain copy, or the copy
//! constructor), runs the catch block, destroys the exception object and goes on at the address
//! the catch block answers, with `esp` and `ebp` of that frame, in the call whose stack holds it.
//! A `throw;` in a catch block throws the exception being handled again; a new throw out of a
//! catch block destroys the one it ends.
//!
//! A throw nothing catches stops the outermost call ([`Stop::Thrown`], with the type's name and
//! a `std::exception`'s text) and the plugin is marked failed, as an uncaught exception would end
//! the process. A plugin that links the C++ runtime into itself throws through `RaiseException`
//! and handles with its own frame handler, both through [`crate::seh`]. Not built (they stop the
//! call): exception specifications and `noexcept` termination, and an exception thrown out of a
//! destructor during unwinding.

use super::*;
use crate::seh::{plugin, rd, set_chain_head, wr, NONCONTINUABLE};
use crate::x86::Resume;

/// The exception code of a C++ throw (`'msc' | 0xE0000000`) and the magic numbers of the
/// throw's parameters and of `FuncInfo`'s three versions.
pub(crate) const CXX_CODE: u32 = 0xE06D_7363;
const MAGIC_FIRST: u32 = 0x1993_0520;
const MAGIC_LAST: u32 = 0x1993_0522;
/// `EXCEPTION_UNWINDING | EXCEPTION_EXIT_UNWIND`.
const UNWINDING: u32 = 2 | 4;
/// `HandlerType::adjectives`: catch by reference.
const HT_REFERENCE: u32 = 8;
/// `CatchableType::properties`: a scalar type, catch only by reference, a virtual base.
const CT_SIMPLE: u32 = 1;
const CT_BY_REFERENCE_ONLY: u32 = 2;
const CT_VIRTUAL_BASE: u32 = 4;

/// The exceptions of the running calls.
#[derive(Default)]
pub(crate) struct Eh {
    /// The registration chain's head as each call from the host found it (innermost last).
    pub(crate) floors: Vec<u32>,
    /// The exceptions whose catch blocks run (innermost last): (object, throw information).
    current: Vec<(u32, u32)>,
    /// The C++ exception raised last, while it is the one being dispatched (none after another
    /// kind was raised).
    pub(crate) raised: Option<(u32, u32)>,
    /// A continuation on its way out of nested calls to the call that holds its frame
    /// ([`crate::seh::settle`]).
    pub(crate) resume: Option<Resume>,
}

/// The `vcruntime140` functions of this file: (function, argument words, stdcall).
pub(crate) fn lookup(dll: &str, name: &str) -> Option<(CpuFn, u32, bool)> {
    if !dll.to_ascii_lowercase().starts_with("vcruntime140") {
        return None;
    }
    match name {
        "_CxxThrowException" => Some((throw, 2, true)),
        "__CxxFrameHandler" | "__CxxFrameHandler2" | "__CxxFrameHandler3" => {
            Some((frame_handler, 4, false))
        }
        _ => None,
    }
}

fn copy(e: &mut Engine, to: u32, from: u32, n: u32) -> Result<(), Stop> {
    let mut b = vec![0u8; n as usize];
    e.mem.try_read(from, &mut b).map_err(|_| Stop::Fault {
        addr: from,
        write: false,
    })?;
    e.mem.try_write(to, &b).map_err(|_| Stop::Fault {
        addr: to,
        write: true,
    })
}

/// A type descriptor's name (`.?AVruntime_error@std@@`).
fn type_name(e: &Engine, td: u32) -> String {
    if td == 0 {
        return String::new();
    }
    String::from_utf8_lossy(&e.mem.cstr(td + 8)).into_owned()
}

/// The catchable types of a throw, most derived first.
fn catchable(e: &Engine, info: u32) -> Result<Vec<u32>, Stop> {
    let cta = rd(e, info + 12)?;
    let n = rd(e, cta)?.min(64);
    (0..n).map(|i| rd(e, cta + 4 + 4 * i)).collect()
}

/// The stop of a throw nothing caught: the thrown type's name, and the text of a
/// `std::exception` (its `_What` pointer at offset 4).
pub(crate) fn uncaught(e: &Engine, object: u32, info: u32) -> Stop {
    let types = catchable(e, info).unwrap_or_default();
    let names: Vec<String> = types
        .iter()
        .map(|&ct| type_name(e, rd(e, ct + 4).unwrap_or(0)))
        .collect();
    let mut name = names.first().cloned().unwrap_or_else(|| "(no type)".into());
    if names.iter().any(|n| n == ".?AVexception@std@@") {
        if let Ok(what) = rd(e, object + 4) {
            if what != 0 {
                let text = String::from_utf8_lossy(&e.mem.cstr(what)).into_owned();
                name = format!("{name} (\"{text}\")");
            }
        }
    }
    Stop::Thrown { object, info, name }
}

/// `_CxxThrowException(object, info)` (stdcall); both null: `throw;`, the exception being
/// handled again. Raised as `RaiseException(0xE06D7363, EXCEPTION_NONCONTINUABLE, 3, ...)` from
/// the call's site.
fn throw(e: &mut Engine, cpu: &mut Cpu, a: &[u32]) -> Result<Option<u32>, Stop> {
    let (object, info) = if a[0] == 0 && a[1] == 0 {
        state(e).eh.current.last().copied().ok_or_else(|| {
            Stop::Missing("an exception to throw again (throw; outside a catch)".into())
        })?
    } else {
        (a[0], a[1])
    };
    state(e).eh.raised = Some((object, info));
    let sp = cpu.r[ESP];
    let ret = rd(e, sp)?;
    let params = [MAGIC_FIRST, object, info];
    seh::raise(
        e,
        cpu,
        CXX_CODE,
        NONCONTINUABLE,
        &params,
        ret,
        ret,
        sp.wrapping_add(12),
    )?;
    Ok(None)
}

/// `FuncInfo` as the frame handler reads it.
struct FuncInfo {
    max_state: i32,
    unwind_map: u32,
    tries: u32,
    try_map: u32,
}

fn func_info(e: &Engine, at: u32) -> Result<FuncInfo, Stop> {
    let magic = rd(e, at)? & 0x1fff_ffff;
    if !(MAGIC_FIRST..=MAGIC_LAST).contains(&magic) {
        return Err(Stop::Missing(format!(
            "a C++ frame's FuncInfo with magic {magic:#x} at {at:#010x}"
        )));
    }
    Ok(FuncInfo {
        max_state: rd(e, at + 4)? as i32,
        unwind_map: rd(e, at + 8)?,
        tries: rd(e, at + 12)?.min(1024),
        try_map: rd(e, at + 16)?,
    })
}

/// `__CxxFrameHandler3(record, node, context, dispatcher)` (cdecl, `FuncInfo` in `eax`).
fn frame_handler(e: &mut Engine, cpu: &mut Cpu, a: &[u32]) -> Result<Option<u32>, Stop> {
    let fi = func_info(e, cpu.r[EAX])?;
    let (rec, node) = (a[0], a[1]);
    let flags = rd(e, rec + 4)?;
    if flags & UNWINDING != 0 {
        unwind_to(e, node, &fi, -1)?;
        return Ok(Some(1));
    }
    let magic = rd(e, rec + 20)?;
    if rd(e, rec)? != CXX_CODE
        || rd(e, rec + 16)? != 3
        || !(MAGIC_FIRST..=MAGIC_LAST).contains(&magic)
    {
        return Ok(Some(1));
    }
    let (object, info) = (rd(e, rec + 24)?, rd(e, rec + 28)?);
    let state_now = rd(e, node + 8)? as i32;
    for t in 0..fi.tries {
        let entry = fi.try_map + 20 * t;
        let (low, high) = (rd(e, entry)? as i32, rd(e, entry + 4)? as i32);
        if state_now < low || state_now > high {
            continue;
        }
        let (catches, handlers) = (rd(e, entry + 12)?.min(256), rd(e, entry + 16)?);
        for h in 0..catches {
            let ht = handlers + 16 * h;
            if let Some(ct) = matching(e, ht, info)? {
                let r = catch_it(e, rec, a[2], node, &fi, (low, high), ht, ct, object, info);
                return r.map(|_| None);
            }
        }
    }
    Ok(Some(1))
}

/// The catchable type a handler catches (`Some(0)` for `catch (...)`).
fn matching(e: &Engine, ht: u32, info: u32) -> Result<Option<u32>, Stop> {
    let adjectives = rd(e, ht)?;
    let td = rd(e, ht + 4)?;
    if td == 0 || type_name(e, td).is_empty() {
        return Ok(Some(0));
    }
    let want = type_name(e, td);
    for ct in catchable(e, info)? {
        let ctd = rd(e, ct + 4)?;
        if ctd != td && type_name(e, ctd) != want {
            continue;
        }
        if rd(e, ct)? & CT_BY_REFERENCE_ONLY != 0 && adjectives & HT_REFERENCE == 0 {
            continue;
        }
        return Ok(Some(ct));
    }
    Ok(None)
}

/// Runs a frame's unwind actions from its state down to `target` (the destructors of what the
/// try left alive), each with the frame's `ebp`.
fn unwind_to(e: &mut Engine, node: u32, fi: &FuncInfo, target: i32) -> Result<(), Stop> {
    let mut cur = rd(e, node + 8)? as i32;
    while cur > target {
        if cur >= fi.max_state {
            return Err(Stop::Missing(format!(
                "a C++ frame in state {cur} of {} (the unwind map)",
                fi.max_state
            )));
        }
        let entry = fi.unwind_map + 8 * cur as u32;
        let next = rd(e, entry)? as i32;
        let action = rd(e, entry + 4)?;
        wr(e, node + 8, next as u32)?;
        if action != 0 {
            let p = plugin(e);
            call_guest_regs(e, p, action, &[], (0, node + 0xc))?;
        }
        cur = next;
    }
    Ok(())
}

/// A catch: the frames above unwound, this one unwound to the try, the catch object built, the
/// catch block run, the exception object destroyed; then [`Stop::Resume`] to its continuation.
#[allow(clippy::too_many_arguments)]
fn catch_it(
    e: &mut Engine,
    rec: u32,
    ctx: u32,
    node: u32,
    fi: &FuncInfo,
    (low, high): (i32, i32),
    ht: u32,
    ct: u32,
    object: u32,
    info: u32,
) -> Result<(), Stop> {
    // The frames above this one, each handler called with the unwinding flag (RtlUnwind), in
    // this call and in the nested calls between.
    let flags = rd(e, rec + 4)?;
    seh::unwind(e, rec, ctx, node)?;
    wr(e, rec + 4, flags)?;
    set_chain_head(e, node);
    unwind_to(e, node, fi, low)?;
    wr(e, node + 8, (high + 1) as u32)?;
    build_catch_object(e, node, ht, ct, object)?;
    let block = rd(e, ht + 12)?;
    state(e).eh.current.push((object, info));
    let p = plugin(e);
    let r = call_guest_regs(e, p, block, &[], (0, node + 0xc));
    state(e).eh.current.pop();
    match r {
        Ok(cont) => {
            destroy(e, object, info)?;
            // The frame's esp as its prologue saved it (`[ebp - 0x10]`), its ebp, its
            // registration the chain's head again.
            Err(Stop::Resume(Box::new(Resume {
                esp: rd(e, node.wrapping_sub(4))?,
                ebp: node + 0xc,
                eip: cont,
                head: node,
                all: None,
            })))
        }
        // The catch block threw and another catch took that one, or nothing did: a new
        // exception ends this one; `throw;` goes on with it.
        Err(x @ (Stop::Resume(_) | Stop::Thrown { .. })) => {
            if state(e).eh.raised.map(|r| r.0) != Some(object) {
                destroy(e, object, info)?;
            }
            Err(x)
        }
        Err(x) => Err(x),
    }
}

/// A C++ exception an `__except` block takes: its object destroyed ([`crate::seh`]).
pub(crate) fn destroy_raised(e: &mut Engine, rec: u32) -> Result<(), Stop> {
    if rd(e, rec + 16)? < 3 || !(MAGIC_FIRST..=MAGIC_LAST).contains(&rd(e, rec + 20)?) {
        return Ok(());
    }
    let (object, info) = (rd(e, rec + 24)?, rd(e, rec + 28)?);
    if object != 0 && info != 0 {
        destroy(e, object, info)?;
    }
    Ok(())
}

/// `ThrowInfo::pmfnUnwind`, the thrown object's destructor (`thiscall`), when it has one.
fn destroy(e: &mut Engine, object: u32, info: u32) -> Result<(), Stop> {
    let dtor = rd(e, info + 4)?;
    if dtor != 0 {
        let p = plugin(e);
        call_guest_regs(e, p, dtor, &[], (object, 0))?;
    }
    Ok(())
}

/// A pointer to the thrown object moved to the caught base (`PMD`: member, vbtable and vbase
/// displacements).
fn adjust(e: &Engine, p: u32, ct: u32) -> Result<u32, Stop> {
    let mdisp = rd(e, ct + 8)?;
    let pdisp = rd(e, ct + 12)? as i32;
    let vdisp = rd(e, ct + 16)?;
    let mut r = p.wrapping_add(mdisp);
    if pdisp >= 0 {
        let vbtable = rd(e, p.wrapping_add(pdisp as u32))?;
        r = r
            .wrapping_add(rd(e, vbtable.wrapping_add(vdisp))?)
            .wrapping_add(pdisp as u32);
    }
    Ok(r)
}

/// The catch block's parameter in the frame (`ebp + dispCatchObj`).
fn build_catch_object(
    e: &mut Engine,
    node: u32,
    ht: u32,
    ct: u32,
    object: u32,
) -> Result<(), Stop> {
    let disp = rd(e, ht + 8)?;
    if ct == 0 || disp == 0 {
        return Ok(());
    }
    let dest = (node + 0xc).wrapping_add(disp);
    let props = rd(e, ct)?;
    let size = rd(e, ct + 20)?;
    let copy_ctor = rd(e, ct + 24)?;
    if rd(e, ht)? & HT_REFERENCE != 0 {
        let p = adjust(e, object, ct)?;
        return wr(e, dest, p);
    }
    if props & CT_SIMPLE != 0 {
        copy(e, dest, object, size)?;
        // A pointer is moved to the caught base too.
        if size == 4 {
            let p = rd(e, dest)?;
            if p != 0 {
                let p = adjust(e, p, ct)?;
                wr(e, dest, p)?;
            }
        }
        return Ok(());
    }
    let src = adjust(e, object, ct)?;
    if copy_ctor == 0 {
        return copy(e, dest, src, size);
    }
    let p = plugin(e);
    let args: &[u32] = if props & CT_VIRTUAL_BASE != 0 {
        &[src, 1]
    } else {
        &[src]
    };
    call_guest_regs(e, p, copy_ctor, args, (dest, 0))?;
    Ok(())
}

#[cfg(test)]
#[path = "cxx_eh_tests.rs"]
mod tests;
