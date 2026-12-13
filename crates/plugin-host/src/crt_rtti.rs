// SPDX-License-Identifier: GPL-3.0-only
//! Three runtime imports in-game pass 7 stopped at (#1401), each written from its documented
//! behaviour (ADR-0018: the fork's own implementation, never from the vendor's code or binary):
//!
//! - `__RTDynamicCast` (`vcruntime140`): `dynamic_cast` over the run-time type records the
//!   compiler emits, as the published descriptions of the MSVC x86 ABI give them. A plugin casts
//!   the game's objects with it (forms, extra data), so the records are the game's, read from
//!   guest memory.
//! - `___lc_codepage_func` (`api-ms-win-crt-locale`): the code page of the current C locale.
//! - `_libm_sse2_*_precise` (`api-ms-win-crt-math`): the compiler's helpers for `double` math
//!   under `/arch:SSE2`, argument and result in `xmm0` (`pow`: `xmm0` and `xmm1`), no stack
//!   words.
//!
//! The run-time type records, 32-bit:
//!
//! ```text
//! vtable[-1]                     -> complete object locator
//! complete object locator        { signature, offset, cd_offset, type descriptor, class hierarchy }
//!   offset                         of this vtable's subobject in the complete object
//! class hierarchy descriptor     { signature, attributes, base count, base class array }
//! base class array               pointers to base class descriptors, the class itself first,
//!                                then every base depth-first
//! base class descriptor          { type descriptor, contained bases, mdisp, pdisp, vdisp, attributes }
//!   mdisp                          the base's offset in the object (after the step below)
//!   pdisp, vdisp                   -1, or: the base is virtual; the word at object + pdisp is a
//!                                  table whose word at vdisp is the offset to add to object + pdisp
//!   attributes                     1 not visible (a private base), 2 ambiguous
//! type descriptor                { type_info vtable, spare, decorated name ... }
//! ```
//!
//! What the cast does here: the complete object is `in - offset`; the target is the first base
//! class descriptor of the complete class whose type is the target type (the same descriptor,
//! or the same decorated name: a plugin has its own copy of a descriptor for a class it
//! declares) and that is neither hidden nor ambiguous; the answer is that base's address. A
//! class that is not a base of the object's class answers null (a reference cast then ends the
//! call: the host cannot throw `std::bad_cast` into plugin code yet). Not done: the check that
//! the source subobject and the target lie on one public path when the same base class appears
//! twice without the ambiguous flag (a cross cast between two copies); no class of the game or
//! of the plugins seen is shaped so.

use crate::x86::{Cpu, Stop};
use crate::{CpuFn, HostFn};
use engine_core::prelude::*;

/// The code page of the host's C locale: the game's (and the host's `GetACP`): Windows-1252.
pub const CODE_PAGE: u32 = 1252;

fn read(e: &Engine, at: u32) -> Result<u32, Stop> {
    let mut b = [0u8; 4];
    e.mem.try_read(at, &mut b).map_err(|_| Stop::Fault {
        addr: at,
        write: false,
    })?;
    Ok(u32::from_le_bytes(b))
}

/// A type descriptor's decorated name (`.?AVTESForm@@`), up to 256 bytes.
fn name(e: &Engine, td: u32) -> Result<Vec<u8>, Stop> {
    let mut out = Vec::new();
    for i in 0..256 {
        let mut b = [0u8; 1];
        e.mem
            .try_read(td + 8 + i, &mut b)
            .map_err(|_| Stop::Fault {
                addr: td + 8 + i,
                write: false,
            })?;
        if b[0] == 0 {
            break;
        }
        out.push(b[0]);
    }
    Ok(out)
}

/// The address of the `target` base of the object `object` points into, or 0.
pub(crate) fn dynamic_cast(e: &Engine, object: u32, target: u32) -> Result<u32, Stop> {
    if object == 0 {
        return Ok(0);
    }
    let vtable = read(e, object)?;
    let locator = read(e, vtable.wrapping_sub(4))?;
    let complete = object.wrapping_sub(read(e, locator + 4)?);
    let hierarchy = read(e, locator + 16)?;
    let count = read(e, hierarchy + 8)?;
    let bases = read(e, hierarchy + 12)?;
    let wanted = name(e, target)?;
    // A hierarchy has a handful of bases; a count past this is not a hierarchy record.
    if count > 4096 {
        return Ok(0);
    }
    for i in 0..count {
        let base = read(e, bases + 4 * i)?;
        let ty = read(e, base)?;
        if ty != target && name(e, ty)? != wanted {
            continue;
        }
        if read(e, base + 20)? & 3 != 0 {
            continue;
        }
        let (mdisp, pdisp, vdisp) = (read(e, base + 8)?, read(e, base + 12)?, read(e, base + 16)?);
        let mut at = complete;
        if pdisp != u32::MAX {
            at = at.wrapping_add(pdisp);
            let table = read(e, at)?;
            at = at.wrapping_add(read(e, table.wrapping_add(vdisp))?);
        }
        return Ok(at.wrapping_add(mdisp));
    }
    Ok(0)
}

/// `__RTDynamicCast(object, vf_delta, source_type, target_type, is_reference)`.
fn rt_dynamic_cast(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let to = dynamic_cast(e, a[0], a[3])?;
    if to == 0 && a[0] != 0 && a[4] != 0 {
        let wanted = String::from_utf8_lossy(&name(e, a[3])?).into_owned();
        return Err(Stop::Runtime(format!(
            "std::bad_cast (a reference cast to {wanted} of an object that is not one)"
        )));
    }
    Ok(to)
}

/// `___lc_codepage_func()`.
fn lc_codepage(_: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    Ok(CODE_PAGE)
}

pub const SHIMS: &[(&str, &str, HostFn, u32)] = &[
    ("vcruntime140", "__RTDynamicCast", rt_dynamic_cast, 5),
    (
        "api-ms-win-crt-locale",
        "___lc_codepage_func",
        lc_codepage,
        0,
    ),
];

fn low(cpu: &Cpu, i: usize) -> f64 {
    f64::from_bits(cpu.sse.xmm[i] as u64)
}

/// The result in the low half of `xmm0`; the high half stays (`movsd` between registers).
fn set(cpu: &mut Cpu, v: f64) -> Result<Option<u32>, Stop> {
    cpu.sse.xmm[0] = (cpu.sse.xmm[0] & !u128::from(u64::MAX)) | u128::from(v.to_bits());
    // `eax` is not part of the result: it stays what it was.
    Ok(Some(cpu.r[crate::x86::EAX]))
}

macro_rules! sse2_fn {
    ($name:ident, $f:path) => {
        fn $name(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Result<Option<u32>, Stop> {
            let r = $f(e, low(cpu, 0))?;
            set(cpu, r)
        }
    };
}

sse2_fn!(sse2_sin, crate::crt_math::sin_of);
sse2_fn!(sse2_cos, crate::crt_math::cos_of);
sse2_fn!(sse2_tan, crate::crt_math::tan_of);
sse2_fn!(sse2_asin, crate::crt_math::asin_of);
sse2_fn!(sse2_acos, crate::crt_math::acos_of);
sse2_fn!(sse2_atan, crate::crt_math::atan_of);
sse2_fn!(sse2_log, crate::crt_math::log_of);
sse2_fn!(sse2_sqrt, crate::crt_math::sqrt_of);

fn sse2_pow(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Result<Option<u32>, Stop> {
    let r = crate::crt_math::pow_of(e, low(cpu, 0), low(cpu, 1))?;
    set(cpu, r)
}

/// The `xmm` helpers a plugin imports: the ones the local DLLs do (#1401), no others.
pub(crate) fn lookup_cpu(dll: &str, name: &str) -> Option<(CpuFn, u32, bool)> {
    if !dll.to_ascii_lowercase().starts_with("api-ms-win-crt-math") {
        return None;
    }
    let f: CpuFn = match name {
        "_libm_sse2_sin_precise" => sse2_sin,
        "_libm_sse2_cos_precise" => sse2_cos,
        "_libm_sse2_tan_precise" => sse2_tan,
        "_libm_sse2_asin_precise" => sse2_asin,
        "_libm_sse2_acos_precise" => sse2_acos,
        "_libm_sse2_atan_precise" => sse2_atan,
        "_libm_sse2_log_precise" => sse2_log,
        "_libm_sse2_sqrt_precise" => sse2_sqrt,
        "_libm_sse2_pow_precise" => sse2_pow,
        _ => return None,
    };
    Some((f, 0, false))
}

#[cfg(test)]
#[path = "crt_rtti_tests.rs"]
mod tests;
