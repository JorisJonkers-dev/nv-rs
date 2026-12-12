// SPDX-License-Identifier: GPL-3.0-only
//! Structured exceptions in plugin calls (#808, ADR-0018): one dispatcher for every exception a
//! plugin's code meets, written from the documented x86 Windows exception dispatch (the `fs:[0]`
//! registration chain, `EXCEPTION_RECORD`, `CONTEXT`, the handler's dispositions, `RtlUnwind`) and
//! the documented layout of Visual C++'s `__try` frames (`EH4_EXCEPTION_REGISTRATION_RECORD` and
//! its scope table, with the security cookie; the older `_except_handler3` frame).
//!
//! What raises: `RaiseException` (a plugin that links the C++ runtime into itself throws
//! through it), `_CxxThrowException` ([`crate::cxx_eh`]), and the faults of the interpreter: an
//! unmapped read or write (`EXCEPTION_ACCESS_VIOLATION` with the address), a divide error
//! (`EXCEPTION_INT_DIVIDE_BY_ZERO`, also for an overflowing divide, which the interpreter does
//! not tell apart) and a misaligned SSE operand (`EXCEPTION_ACCESS_VIOLATION` at address
//! `0xFFFFFFFF`, as the system reports the processor's general protection fault). The record and
//! a `CONTEXT` of the raising code's registers go on the stack below it; each registration's
//! handler, from `fs:[0]` outward, is called with them, through every nested call into plugin
//! code up to the registration the outermost call found. A handler answers "continue search",
//! "continue execution" (the thread goes on with the `CONTEXT`, as the handler may have changed
//! it), or takes the exception and goes on at its continuation: the host's own handlers (C++
//! catches, `__except` blocks) say so with [`Stop::Resume`]; a plugin's own handler (a linked-in
//! C++ runtime's) unwinds with `RtlUnwind` and moves its stack into the frame it goes on in,
//! which the interpreter notices when `esp` leaves the call ([`Cpu::frame_top`]). The
//! continuation is taken up by the call whose stack holds it: the nested calls in between end,
//! and the host functions they ran in are left as the system leaves a frame with no handler.
//! Nothing takes it: the call stops ([`Stop::Raised`], [`Stop::Thrown`], or the fault as before)
//! and the plugin is marked failed, as an unhandled exception would end the process.
//!
//! `__try`: `vcruntime140`'s `_except_handler4_common` (the plugin's `_except_handler4` stub
//! calls it with its cookie and check function) and `_except_handler3` run the filters with the
//! frame's `ebp` (`GetExceptionInformation` reads the `EXCEPTION_POINTERS` the handler stores in
//! the frame), unwind the frames above (`RtlUnwind`) and the frame's own `__finally` blocks
//! (`_local_unwind4`, `_local_unwind2`, also called by the plugin to leave a `__try` early), and
//! go on at the `__except` block. A C++ exception an `__except` takes is destroyed first, as
//! `vcruntime140` does.
//!
//! Not built: `_abnormal_termination`, the collided and nested unwind of an exception raised in
//! a handler while it unwinds (it goes to the chain as any other), the x87 and SSE state in the
//! `CONTEXT` (its integer and control registers only), vectored handlers, `SetUnhandledExceptionFilter`
//! and an `int3` (it is not built in the interpreter).

use super::*;
use crate::x86::{Resume, EBX, EDI, ESI};

pub(crate) const NONCONTINUABLE: u32 = 1;
pub(crate) const UNWINDING: u32 = 2;
const EXIT_UNWIND: u32 = 4;
/// The registration chain's end.
pub(crate) const CHAIN_END: u32 = 0xffff_ffff;
pub(crate) const ACCESS_VIOLATION: u32 = 0xc000_0005;
pub(crate) const INT_DIVIDE_BY_ZERO: u32 = 0xc000_0094;
const STATUS_UNWIND: u32 = 0xc000_0027;
/// `EXCEPTION_RECORD` (with its fifteen parameters) and the x86 `CONTEXT`.
const RECORD_SIZE: u32 = 0x50;
const CONTEXT_SIZE: u32 = 0x2cc;
/// `CONTEXT_i386 | CONTEXT_CONTROL | CONTEXT_INTEGER | CONTEXT_SEGMENTS`.
const CONTEXT_FULL: u32 = 0x0001_0007;
/// The `CONTEXT` fields: segments, the integer registers in its order, the control registers.
const CTX_SEGS: u32 = 0x8c;
const CTX_INT: u32 = 0x9c;
const CTX_ORDER: [usize; 6] = [EDI, ESI, EBX, EDX, ECX, EAX];
const CTX_EBP: u32 = 0xb4;
const CTX_EIP: u32 = 0xb8;
const CTX_CS: u32 = 0xbc;
const CTX_EFLAGS: u32 = 0xc0;
const CTX_ESP: u32 = 0xc4;
const CTX_SS: u32 = 0xc8;
/// The selectors a 32-bit thread runs with (`gs`, `fs`, `es`, `ds`; `cs`; `ss`).
const SEGS: [u32; 4] = [0, 0x3b, 0x23, 0x23];

pub(crate) fn rd(e: &Engine, a: u32) -> Result<u32, Stop> {
    let mut b = [0u8; 4];
    e.mem.try_read(a, &mut b).map_err(|_| Stop::Fault {
        addr: a,
        write: false,
    })?;
    Ok(u32::from_le_bytes(b))
}

pub(crate) fn wr(e: &mut Engine, a: u32, v: u32) -> Result<(), Stop> {
    e.mem
        .try_write(a, &v.to_le_bytes())
        .map_err(|_| Stop::Fault {
            addr: a,
            write: true,
        })
}

pub(crate) fn chain_head(e: &mut Engine) -> u32 {
    let teb = thread::thread_block(e);
    e.mem.u32(teb + thread::EXCEPTION_LIST)
}

pub(crate) fn set_chain_head(e: &mut Engine, node: u32) {
    let teb = thread::thread_block(e);
    e.mem.set_u32(teb + thread::EXCEPTION_LIST, node);
}

pub(crate) fn plugin(e: &mut Engine) -> usize {
    state(e).running.last().copied().unwrap_or(0)
}

/// The registration the outermost running call found: the search and the unwind go no further.
fn floor(e: &mut Engine) -> u32 {
    state(e).eh.floors.first().copied().unwrap_or(CHAIN_END)
}

fn chain_ends(e: &mut Engine, node: u32) -> bool {
    node == CHAIN_END || node == 0 || node == floor(e)
}

/// `n` bytes on the guest stack below where nested calls start; they go below it. For a host
/// function run from a thunk (its caller puts the stack back when it returns).
fn scratch(e: &mut Engine, n: u32) -> u32 {
    let st = state(e);
    let at = (st.sp - n) & !0xf;
    st.sp = at - 16;
    at
}

fn write_context(e: &mut Engine, at: u32, cpu: &Cpu, eip: u32, esp: u32) -> Result<(), Stop> {
    e.mem
        .try_write(at, &[0u8; CONTEXT_SIZE as usize])
        .map_err(|_| Stop::Fault {
            addr: at,
            write: true,
        })?;
    wr(e, at, CONTEXT_FULL)?;
    for (i, s) in SEGS.iter().enumerate() {
        wr(e, at + CTX_SEGS + 4 * i as u32, *s)?;
    }
    for (i, r) in CTX_ORDER.iter().enumerate() {
        wr(e, at + CTX_INT + 4 * i as u32, cpu.r[*r])?;
    }
    wr(e, at + CTX_EBP, cpu.r[EBP])?;
    wr(e, at + CTX_EIP, eip)?;
    wr(e, at + CTX_CS, 0x1b)?;
    wr(e, at + CTX_EFLAGS, cpu.eflags())?;
    wr(e, at + CTX_ESP, esp)?;
    wr(e, at + CTX_SS, 0x23)
}

/// The thread goes on as the `CONTEXT` says ("continue execution").
fn read_context(e: &Engine, at: u32, cpu: &mut Cpu) -> Result<(), Stop> {
    for (i, r) in CTX_ORDER.iter().enumerate() {
        cpu.r[*r] = rd(e, at + CTX_INT + 4 * i as u32)?;
    }
    cpu.r[EBP] = rd(e, at + CTX_EBP)?;
    cpu.r[ESP] = rd(e, at + CTX_ESP)?;
    cpu.eip = rd(e, at + CTX_EIP)?;
    cpu.set_eflags(rd(e, at + CTX_EFLAGS)?);
    Ok(())
}

fn write_record(
    e: &mut Engine,
    rec: u32,
    code: u32,
    flags: u32,
    address: u32,
    params: &[u32],
) -> Result<(), Stop> {
    let n = params.len().min(15);
    let head = [code, flags, 0, address, n as u32];
    for (i, w) in head.iter().chain(&params[..n]).enumerate() {
        wr(e, rec + 4 * i as u32, *w)?;
    }
    Ok(())
}

/// Raises the exception `code` on the thread `cpu` runs (`address` where it happened; the
/// `CONTEXT` says the thread goes on at `eip` with `esp` if a handler continues it). `Ok`: a
/// handler continued it and `cpu` goes on; [`Stop::Resume`]: a handler took it; else nothing
/// did ([`Stop::Raised`], or [`Stop::Thrown`] for a C++ exception).
#[allow(clippy::too_many_arguments)]
pub(crate) fn raise(
    e: &mut Engine,
    cpu: &mut Cpu,
    code: u32,
    flags: u32,
    params: &[u32],
    address: u32,
    eip: u32,
    esp: u32,
) -> Result<(), Stop> {
    if code != cxx_eh::CXX_CODE {
        state(e).eh.raised = None;
    }
    // The record and the context on the stack below the raising code and below any frame of
    // the running calls, as the system puts them; the handlers run below them.
    let outer = state(e).sp;
    let below = cpu.r[ESP].wrapping_sub(256).min(outer);
    let rec = (below - RECORD_SIZE - CONTEXT_SIZE - 16) & !0xf;
    let ctx = rec + RECORD_SIZE;
    state(e).sp = rec - 64;
    let r = write_record(e, rec, code, flags, address, params)
        .and_then(|()| write_context(e, ctx, cpu, eip, esp))
        .and_then(|()| dispatch(e, cpu, rec, ctx));
    state(e).sp = outer;
    match r {
        Err(Stop::Raised { .. }) if code == cxx_eh::CXX_CODE && params.len() >= 3 => {
            Err(cxx_eh::uncaught(e, params[1], params[2]))
        }
        r => r,
    }
}

/// The search: each registration's handler from `fs:[0]` outward, as the system's dispatcher
/// calls them.
fn dispatch(e: &mut Engine, cpu: &mut Cpu, rec: u32, ctx: u32) -> Result<(), Stop> {
    let mut node = chain_head(e);
    for _ in 0..4096 {
        if chain_ends(e, node) {
            break;
        }
        let handler = rd(e, node + 4)?;
        let p = plugin(e);
        match call_guest(e, p, handler, &[rec, node, ctx, 0])? {
            // ExceptionContinueExecution.
            0 => {
                if rd(e, rec + 4)? & NONCONTINUABLE != 0 {
                    return Err(Stop::Missing(format!(
                        "to go on after the exception {:#010x}, which cannot be continued",
                        rd(e, rec)?
                    )));
                }
                return read_context(e, ctx, cpu);
            }
            // ExceptionContinueSearch, ExceptionNestedException, ExceptionCollidedUnwind.
            1..=3 => node = rd(e, node)?,
            v => {
                return Err(Stop::Missing(format!(
                    "an exception handler's answer {v} (an invalid disposition)"
                )))
            }
        }
    }
    Err(Stop::Raised {
        code: rd(e, rec)?,
        eip: rd(e, rec + 12)?,
    })
}

/// `RtlUnwind(target, ..., rec, ...)`: each registration above `target` (all of them up to the
/// outermost call's for 0), its handler called with the unwinding flag, then taken off the
/// chain. The record keeps the flag, as the system leaves it.
pub(crate) fn unwind(e: &mut Engine, rec: u32, ctx: u32, target: u32) -> Result<(), Stop> {
    let flags = rd(e, rec + 4)?;
    let exit = if target == 0 { EXIT_UNWIND } else { 0 };
    wr(e, rec + 4, flags | UNWINDING | exit)?;
    let mut node = chain_head(e);
    for _ in 0..4096 {
        if node == target {
            return Ok(());
        }
        if chain_ends(e, node) {
            if target == 0 {
                return Ok(());
            }
            return Err(Stop::Missing(format!(
                "an unwind to {target:#010x}, which is not in the registration chain"
            )));
        }
        let (next, handler) = (rd(e, node)?, rd(e, node + 4)?);
        let p = plugin(e);
        call_guest(e, p, handler, &[rec, node, ctx, 0])?;
        set_chain_head(e, next);
        node = next;
    }
    Err(Stop::Missing(
        "an unwind through a chain that does not end".into(),
    ))
}

/// A continuation the call that runs `cpu` takes up when its stack holds it; else it goes on
/// out of this call to the one that does.
pub(crate) fn settle(e: &mut Engine, cpu: &mut Cpu, t: Resume) -> Result<(), Stop> {
    if cpu.frame_top != 0 && t.esp > cpu.frame_top {
        return Err(Stop::Resume(Box::new(t)));
    }
    cpu.resume(&t);
    set_chain_head(e, t.head);
    state(e).eh.resume = None;
    Ok(())
}

/// A fault of the instruction at `at` raised through the handlers; unhandled, the fault stops
/// the call as before.
pub(crate) fn fault(e: &mut Engine, cpu: &mut Cpu, at: u32, stop: Stop) -> Result<(), Stop> {
    let (code, params) = match &stop {
        Stop::FaultAt { addr, write, .. } => (ACCESS_VIOLATION, vec![u32::from(*write), *addr]),
        Stop::Misaligned { .. } => (ACCESS_VIOLATION, vec![0, u32::MAX]),
        Stop::Divide { .. } => (INT_DIVIDE_BY_ZERO, Vec::new()),
        _ => return Err(stop),
    };
    if state(e).running.is_empty() {
        return Err(stop);
    }
    let esp = cpu.r[ESP];
    match raise(e, cpu, code, 0, &params, at, at, esp) {
        Ok(()) => Ok(()),
        Err(Stop::Resume(t)) => settle(e, cpu, *t),
        Err(Stop::Raised { .. }) => Err(stop),
        Err(x) => Err(x),
    }
}

// ---- imports ---------------------------------------------------------------------------------

/// The functions of this file a plugin imports: (function, argument words, stdcall).
pub(crate) fn lookup_cpu(dll: &str, name: &str) -> Option<(CpuFn, u32, bool)> {
    let dll = dll.to_ascii_lowercase();
    match (dll.as_str(), name) {
        ("kernel32.dll", "RaiseException") => Some((raise_exception, 4, true)),
        ("kernel32.dll" | "ntdll.dll", "RtlUnwind") => Some((rtl_unwind, 4, true)),
        (d, "_global_unwind2") if d.starts_with("vcruntime140") => Some((global_unwind2, 1, false)),
        _ => None,
    }
}

pub(crate) fn lookup_host(dll: &str, name: &str) -> Option<(HostFn, u32)> {
    if !dll.to_ascii_lowercase().starts_with("vcruntime140") {
        return None;
    }
    match name {
        "_except_handler4_common" => Some((except_handler4_common, 6)),
        "_except_handler3" => Some((except_handler3, 4)),
        "_local_unwind4" => Some((local_unwind4, 3)),
        "_local_unwind2" => Some((local_unwind2, 2)),
        _ => None,
    }
}

/// `RaiseException(code, flags, count, params)` (stdcall): the `CONTEXT` goes on after the call.
fn raise_exception(e: &mut Engine, cpu: &mut Cpu, a: &[u32]) -> Result<Option<u32>, Stop> {
    let sp = cpu.r[ESP];
    let ret = rd(e, sp)?;
    let n = a[2].min(15);
    let mut params = Vec::with_capacity(n as usize);
    for i in 0..n {
        params.push(rd(e, a[3].wrapping_add(4 * i))?);
    }
    raise(
        e,
        cpu,
        a[0],
        a[1] & NONCONTINUABLE,
        &params,
        ret,
        ret,
        sp.wrapping_add(4 + 16),
    )?;
    Ok(None)
}

/// An `RtlUnwind` record when the caller gives none.
fn unwind_record(e: &mut Engine, cpu: &Cpu, rec: u32) -> Result<(u32, u32), Stop> {
    let area = scratch(e, RECORD_SIZE + CONTEXT_SIZE);
    let ctx = area + RECORD_SIZE;
    let ret = rd(e, cpu.r[ESP])?;
    write_context(e, ctx, cpu, ret, cpu.r[ESP])?;
    if rec != 0 {
        return Ok((rec, ctx));
    }
    write_record(e, area, STATUS_UNWIND, 0, ret, &[])?;
    Ok((area, ctx))
}

/// `RtlUnwind(target, ip, rec, value)` (stdcall): returns to its caller with `value`, as on x86.
fn rtl_unwind(e: &mut Engine, cpu: &mut Cpu, a: &[u32]) -> Result<Option<u32>, Stop> {
    let (rec, ctx) = unwind_record(e, cpu, a[2])?;
    unwind(e, rec, ctx, a[0])?;
    Ok(Some(a[3]))
}

/// `_global_unwind2(node)` (cdecl): `RtlUnwind(node, ..., NULL, 0)`.
fn global_unwind2(e: &mut Engine, cpu: &mut Cpu, a: &[u32]) -> Result<Option<u32>, Stop> {
    let (rec, ctx) = unwind_record(e, cpu, 0)?;
    unwind(e, rec, ctx, a[0])?;
    Ok(Some(0))
}

/// A `__try` frame's kind: `_except_handler3`'s (scope table as is, no try level -1) or
/// `_except_handler4`'s (scope table encoded with the cookie at `cookie`, a header of the
/// cookies' offsets, no try level -2, `check` the cookie check function, 0 for none).
#[derive(Clone, Copy)]
enum Scope {
    Eh3,
    Eh4 { cookie: u32, check: u32 },
}

/// The frame of a registration `node`: `ebp` at `node + 0x10`; the saved `esp` at `node - 8`, the
/// `EXCEPTION_POINTERS` pointer at `node - 4`, the scope table at `node + 8`, the try level at
/// `node + 0xc`.
const FRAME: u32 = 0x10;
const SAVED_ESP: u32 = 8;
const POINTERS: u32 = 4;
const TABLE: u32 = 8;
const LEVEL: u32 = 0xc;

impl Scope {
    fn none(self) -> u32 {
        match self {
            Scope::Eh3 => u32::MAX,
            Scope::Eh4 { .. } => u32::MAX - 1,
        }
    }

    fn table(self, e: &Engine, node: u32) -> Result<u32, Stop> {
        let t = rd(e, node + TABLE)?;
        match self {
            Scope::Eh3 => Ok(t),
            Scope::Eh4 { cookie, .. } => Ok(t ^ rd(e, cookie)?),
        }
    }

    /// A scope record: (enclosing level, filter, handler or `__finally` block).
    fn record(self, e: &Engine, table: u32, level: u32) -> Result<(u32, u32, u32), Stop> {
        let base = match self {
            Scope::Eh3 => table,
            Scope::Eh4 { .. } => table + 16,
        };
        let at = base.wrapping_add(level.wrapping_mul(12));
        Ok((rd(e, at)?, rd(e, at + 4)?, rd(e, at + 8)?))
    }

    /// `ValidateLocalCookies`: the GS cookie (when the frame has one) and the EH cookie, each
    /// given to the plugin's check function.
    fn check(self, e: &mut Engine, table: u32, fp: u32) -> Result<(), Stop> {
        let Scope::Eh4 { check, .. } = self else {
            return Ok(());
        };
        if check == 0 {
            return Ok(());
        }
        let p = plugin(e);
        let gs = rd(e, table)?;
        if gs != u32::MAX - 1 {
            let c = rd(e, fp.wrapping_add(gs))? ^ fp.wrapping_add(rd(e, table + 4)?);
            call_guest_regs(e, p, check, &[], (c, 0))?;
        }
        let c = rd(e, fp.wrapping_add(rd(e, table + 8)?))? ^ fp.wrapping_add(rd(e, table + 12)?);
        call_guest_regs(e, p, check, &[], (c, 0))?;
        Ok(())
    }
}

/// `_except_handler4_common(cookie, check, rec, node, ctx, dispatcher)` (cdecl).
fn except_handler4_common(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let scope = Scope::Eh4 {
        cookie: a[0],
        check: a[1],
    };
    scoped(e, scope, a[2], a[3], a[4])
}

/// `_except_handler3(rec, node, ctx, dispatcher)` (cdecl).
fn except_handler3(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    scoped(e, Scope::Eh3, a[0], a[1], a[2])
}

/// `_local_unwind4(cookie, node, level)` (cdecl).
fn local_unwind4(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let scope = Scope::Eh4 {
        cookie: a[0],
        check: 0,
    };
    local_unwind(e, scope, a[1], a[2])?;
    Ok(0)
}

/// `_local_unwind2(node, level)` (cdecl).
fn local_unwind2(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    local_unwind(e, Scope::Eh3, a[0], a[1])?;
    Ok(0)
}

/// The `__try` frame's handler: in the search, the filters of the try levels that enclose the
/// frame's, innermost first; in an unwind, its `__finally` blocks.
fn scoped(e: &mut Engine, scope: Scope, rec: u32, node: u32, ctx: u32) -> Result<u32, Stop> {
    let table = scope.table(e, node)?;
    let fp = node + FRAME;
    scope.check(e, table, fp)?;
    if rd(e, rec + 4)? & (UNWINDING | EXIT_UNWIND) != 0 {
        if rd(e, node + LEVEL)? != scope.none() {
            local_unwind(e, scope, node, scope.none())?;
            scope.check(e, table, fp)?;
        }
        return Ok(1);
    }
    let ep = scratch(e, 8);
    wr(e, ep, rec)?;
    wr(e, ep + 4, ctx)?;
    wr(e, node - POINTERS, ep)?;
    let mut level = rd(e, node + LEVEL)?;
    for _ in 0..1024 {
        if level == scope.none() {
            return Ok(1);
        }
        let (enclosing, filter, handler) = scope.record(e, table, level)?;
        if filter != 0 {
            let p = plugin(e);
            let v = call_guest_regs(e, p, filter, &[], (0, fp))? as i32;
            if v < 0 {
                // EXCEPTION_CONTINUE_EXECUTION.
                return Ok(0);
            }
            if v > 0 {
                // EXCEPTION_EXECUTE_HANDLER: a C++ exception is destroyed, the frames above
                // unwound, then this frame's own blocks inside the try; the __except block runs
                // with the frame's ebp and esp.
                if rd(e, rec)? == cxx_eh::CXX_CODE {
                    cxx_eh::destroy_raised(e, rec)?;
                }
                unwind(e, rec, ctx, node)?;
                if rd(e, node + LEVEL)? != level {
                    local_unwind(e, scope, node, level)?;
                }
                wr(e, node + LEVEL, enclosing)?;
                scope.check(e, table, fp)?;
                return Err(Stop::Resume(Box::new(Resume {
                    esp: rd(e, node - SAVED_ESP)?,
                    ebp: fp,
                    eip: handler,
                    head: node,
                    all: None,
                })));
            }
        }
        level = enclosing;
    }
    Err(Stop::Missing(
        "a scope table whose levels do not end".into(),
    ))
}

/// The frame's `__finally` blocks from its try level down to `target`, each with the frame's
/// `ebp`, the level set to the enclosing one before each runs.
fn local_unwind(e: &mut Engine, scope: Scope, node: u32, target: u32) -> Result<(), Stop> {
    let table = scope.table(e, node)?;
    let fp = node + FRAME;
    for _ in 0..1024 {
        let level = rd(e, node + LEVEL)?;
        if level == target || level == scope.none() {
            return Ok(());
        }
        let (enclosing, filter, handler) = scope.record(e, table, level)?;
        wr(e, node + LEVEL, enclosing)?;
        if filter == 0 {
            let p = plugin(e);
            call_guest_regs(e, p, handler, &[], (0, fp))?;
        }
    }
    Err(Stop::Missing(
        "a scope table whose levels do not end".into(),
    ))
}

#[cfg(test)]
#[path = "seh_tests.rs"]
mod tests;
