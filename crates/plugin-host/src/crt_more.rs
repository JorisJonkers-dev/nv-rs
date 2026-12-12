// SPDX-License-Identifier: GPL-3.0-only
//! The Universal CRT and vcruntime imports Cloud Upgrade still asked for (#1335): `strtod`,
//! `localeconv` (the `C` locale), the floating-point classification functions, `_mbsicmp`,
//! `__stdio_common_vsnprintf_s`, `memchr` and `_invalid_parameter_noinfo_noreturn`. Written from
//! the functions' documented behaviour (cdecl, results in `eax` or ST(0)).

use crate::crt::{cstr, rd, rt, wr};
use crate::x86::Stop;
use crate::HostFn;
use engine_core::prelude::*;

const ERANGE: u32 = 34;
/// `CHAR_MAX` of a signed `char`: "not available in this locale".
const CHAR_MAX: u8 = 127;

fn set_errno(e: &mut Engine, code: u32) -> Result<(), Stop> {
    let at = crate::crt::errno_addr(e, &[])?;
    e.mem.set_u32(at, code);
    Ok(())
}

/// The longest prefix of `s` that is a C decimal floating-point number (after white space: a
/// sign, then `inf`, `infinity`, `nan`, or digits with one optional `.` and an optional exponent
/// with at least one digit), as (value, bytes used); none: (0, 0). Hexadecimal forms are read as
/// their leading `0`.
pub(crate) fn parse_double(s: &[u8]) -> (f64, usize) {
    let mut i = 0;
    while i < s.len() && matches!(s[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let start = i;
    if i < s.len() && matches!(s[i], b'+' | b'-') {
        i += 1;
    }
    let negative = s.get(start) == Some(&b'-');
    let rest = &s[i..];
    let lower: Vec<u8> = rest.iter().take(8).map(u8::to_ascii_lowercase).collect();
    let sign = if negative { -1.0 } else { 1.0 };
    if lower.starts_with(b"infinity") {
        return (sign * f64::INFINITY, i + 8);
    }
    if lower.starts_with(b"inf") {
        return (sign * f64::INFINITY, i + 3);
    }
    if lower.starts_with(b"nan") {
        return (sign * f64::NAN, i + 3);
    }
    let mut j = i;
    let mut digits = 0;
    while j < s.len() && s[j].is_ascii_digit() {
        j += 1;
        digits += 1;
    }
    if j < s.len() && s[j] == b'.' {
        j += 1;
        while j < s.len() && s[j].is_ascii_digit() {
            j += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return (0.0, 0);
    }
    if j < s.len() && matches!(s[j], b'e' | b'E') {
        let mut k = j + 1;
        if k < s.len() && matches!(s[k], b'+' | b'-') {
            k += 1;
        }
        if k < s.len() && s[k].is_ascii_digit() {
            while k < s.len() && s[k].is_ascii_digit() {
                k += 1;
            }
            j = k;
        }
    }
    let text = std::str::from_utf8(&s[start..j]).unwrap_or("0");
    // Rust does not take a trailing or leading `.` alone with nothing on one side ("5." is
    // fine, ".5" is fine); the grammar above never gives a bare ".".
    (text.parse::<f64>().unwrap_or(0.0), j)
}
/// `strtod(text, *end)`: [`parse_double`]; the end pointer past the number (the text itself when
/// there is none); an overflow gives ±infinity and an underflow to 0 from a non-zero digit
/// string 0, each with `ERANGE`.
fn strtod(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let s = cstr(e, a[0])?;
    let (v, used) = parse_double(&s);
    if a[1] != 0 {
        wr(e, a[1], &(a[0] + used as u32).to_le_bytes())?;
    }
    let digits_nonzero = s[..used].iter().any(|c| (b'1'..=b'9').contains(c));
    let lower: Vec<u8> = s[..used].iter().map(u8::to_ascii_lowercase).collect();
    let literal_inf = lower.windows(3).any(|w| w == b"inf");
    if (v.is_infinite() && !literal_inf) || (v == 0.0 && digits_nonzero) {
        set_errno(e, ERANGE)?;
    }
    rt(e).fpu.push(X87Ext::load64(v));
    Ok(0)
}
/// `localeconv()`: the `C` locale's `struct lconv`, made once: `decimal_point` ".", the other
/// strings empty, the eight `char` fields `CHAR_MAX`, then UCRT's eight wide-string pointers
/// (`L"."` and empty ones).
fn localeconv(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    if let Some(&p) = rt(e).kept.get("lconv") {
        return Ok(p);
    }
    let strings = e.mem.alloc(16);
    e.mem
        .write(strings, &[b'.', 0, 0, 0, b'.', 0, 0, 0, 0, 0, 0, 0]);
    let (dot, empty, wdot, wempty) = (strings, strings + 1, strings + 4, strings + 8);
    let mut s = Vec::with_capacity(80);
    s.extend_from_slice(&dot.to_le_bytes());
    for _ in 0..9 {
        s.extend_from_slice(&empty.to_le_bytes());
    }
    s.extend_from_slice(&[CHAR_MAX; 8]);
    s.extend_from_slice(&wdot.to_le_bytes());
    for _ in 0..7 {
        s.extend_from_slice(&wempty.to_le_bytes());
    }
    let p = e.mem.alloc(s.len() as u32);
    e.mem.write(p, &s);
    rt(e).kept.insert("lconv".into(), p);
    Ok(p)
}
/// The UCRT's class of a value: `FP_INFINITE` 1, `FP_NAN` 2, `FP_NORMAL` -1, `FP_SUBNORMAL` -2,
/// `FP_ZERO` 0.
fn class(v: f64) -> u32 {
    use std::num::FpCategory::*;
    match v.classify() {
        Infinite => 1,
        Nan => 2,
        Normal => u32::MAX,
        Subnormal => u32::MAX - 1,
        Zero => 0,
    }
}
fn double(a: &[u32]) -> f64 {
    f64::from_bits(u64::from(a[0]) | (u64::from(a[1]) << 32))
}
/// `_dclass(double)`, `_ldclass(long double)` (a `double` on this compiler).
fn dclass(_: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    Ok(class(double(a)))
}
/// `_fdclass(float)`: the class as a `float` (a subnormal `float` is classed as one).
fn fdclass(_: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    use std::num::FpCategory::*;
    Ok(match f32::from_bits(a[0]).classify() {
        Infinite => 1,
        Nan => 2,
        Normal => u32::MAX,
        Subnormal => u32::MAX - 1,
        Zero => 0,
    })
}
/// `_dsign(double)`: the sign bit as the UCRT gives it (0x8000 when set, of the high 16 bits).
fn dsign(_: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    Ok((a[1] >> 16) & 0x8000)
}
/// `_mbsicmp(a, b)`: as `_stricmp` in the single-byte code page 1252 (`GetCPInfo` answers no lead
/// bytes): letters A to Z folded, < 0, 0, > 0.
fn mbsicmp(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let x: Vec<u8> = cstr(e, a[0])?.iter().map(u8::to_ascii_lowercase).collect();
    let y: Vec<u8> = cstr(e, a[1])?.iter().map(u8::to_ascii_lowercase).collect();
    Ok(match x.cmp(&y) {
        std::cmp::Ordering::Less => u32::MAX,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    })
}
/// `__stdio_common_vsnprintf_s(options (two words), buffer, size, max_count, format, locale,
/// arguments)`: fits in `size - 1` and `max_count`: written with its NUL, its length; with
/// `max_count` `_TRUNCATE` (-1), cut to `size - 1` with a NUL, -1; else an empty buffer, -1 and
/// `ERANGE`.
fn vsnprintf_s(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let fmt = cstr(e, a[5])?;
    let mut out = crate::printf::format(e, &fmt, a[7])?;
    let (buf, size, max) = (a[2], a[3], a[4]);
    if buf == 0 || size == 0 {
        return Ok(u32::MAX);
    }
    let room = (size - 1).min(max);
    let n = out.len() as u32;
    if n <= room {
        out.push(0);
        wr(e, buf, &out)?;
        return Ok(n);
    }
    if max == u32::MAX {
        out.truncate((size - 1) as usize);
        out.push(0);
        wr(e, buf, &out)?;
        return Ok(u32::MAX);
    }
    wr(e, buf, &[0])?;
    set_errno(e, ERANGE)?;
    Ok(u32::MAX)
}
/// `memchr(block, byte, count)`: the first `byte` in `count` bytes, or null.
fn memchr(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let b = rd(e, a[0], a[2])?;
    Ok(b.iter()
        .position(|&c| c == a[1] as u8)
        .map_or(0, |i| a[0] + i as u32))
}
/// `_invalid_parameter_noinfo_noreturn()`: the C runtime's invalid-parameter handler, which ends
/// the process on Windows: the call stops as `abort` does.
fn invalid_parameter(_: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    Err(Stop::Exit)
}

/// (dll group, name, function, argument words), as `crt::SHIMS`.
pub const SHIMS: &[(&str, &str, HostFn, u32)] = &[
    ("api-ms-win-crt-convert", "strtod", strtod, 2),
    ("api-ms-win-crt-locale", "localeconv", localeconv, 0),
    ("api-ms-win-crt-math", "_dclass", dclass, 2),
    ("api-ms-win-crt-math", "_ldclass", dclass, 2),
    ("api-ms-win-crt-math", "_fdclass", fdclass, 1),
    ("api-ms-win-crt-math", "_dsign", dsign, 2),
    ("api-ms-win-crt-multibyte", "_mbsicmp", mbsicmp, 2),
    (
        "api-ms-win-crt-stdio",
        "__stdio_common_vsnprintf_s",
        vsnprintf_s,
        8,
    ),
    (
        "api-ms-win-crt-runtime",
        "_invalid_parameter_noinfo_noreturn",
        invalid_parameter,
        0,
    ),
    ("vcruntime", "memchr", memchr, 3),
];
