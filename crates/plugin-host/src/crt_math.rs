// SPDX-License-Identifier: GPL-3.0-only
//! The floating-point part of the C runtime a plugin imports (UCRT's `api-ms-win-crt-math`): the
//! `double` functions, which take their arguments on the stack and give their result in ST(0),
//! the compiler's helpers that take theirs on the x87 stack (`_CIpow`, `_CIsin` and the rest)
//! and the conversions to an integer (`_ftol`, `_ftol2`, `_ftol2_sse`, edx:eax). Written from
//! the functions' documented behaviour: a domain error gives the indefinite NaN and `EDOM`, a
//! pole or a range error an infinity (or 0) and `ERANGE`. The host function sees the plugin's
//! x87 registers through [`crate::crt::Rt::fpu`].

use crate::crt::rt;
use crate::x86::Stop;
use crate::HostFn;
use engine_core::prelude::*;

const EDOM: u32 = 33;
const ERANGE: u32 = 34;

/// The indefinite NaN the x86 C runtime gives for a domain error (`-nan(ind)`).
pub const INDEFINITE: f64 = f64::from_bits(0xfff8_0000_0000_0000);

fn arg(a: &[u32], i: usize) -> f64 {
    f64::from_bits(u64::from(a[i]) | (u64::from(a[i + 1]) << 32))
}

fn set_errno(e: &mut Engine, code: u32) -> Result<(), Stop> {
    let at = crate::crt::errno_addr(e, &[])?;
    e.mem.set_u32(at, code);
    Ok(())
}

/// The result in ST(0); `eax` is not part of it.
fn ret(e: &mut Engine, v: f64) -> Result<u32, Stop> {
    rt(e).fpu.push(X87Ext::load64(v));
    Ok(0)
}

/// A one-argument function: `domain` says where the argument is outside it (then the indefinite
/// and `EDOM`); a finite argument giving an infinity is a pole or overflow (`ERANGE`).
fn unary(e: &mut Engine, x: f64, f: fn(f64) -> f64, domain: fn(f64) -> bool) -> Result<f64, Stop> {
    if x.is_nan() {
        return Ok(x);
    }
    if domain(x) {
        set_errno(e, EDOM)?;
        return Ok(INDEFINITE);
    }
    let r = f(x);
    if x.is_finite() && r.is_infinite() {
        set_errno(e, ERANGE)?;
    }
    Ok(r)
}

fn any(_: f64) -> bool {
    false
}
fn outside_unit(x: f64) -> bool {
    x.abs() > 1.0
}
fn negative(x: f64) -> bool {
    x < 0.0
}
fn infinite(x: f64) -> bool {
    x.is_infinite()
}

macro_rules! unary_fn {
    ($name:ident, $f:expr, $domain:expr) => {
        fn $name(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
            let r = unary(e, arg(a, 0), $f, $domain)?;
            ret(e, r)
        }
    };
    // With the value function by name, for the callers that take the argument elsewhere (the
    // `xmm` helpers, [`crate::crt_rtti`]).
    ($name:ident, $of:ident, $f:expr, $domain:expr) => {
        pub(crate) fn $of(e: &mut Engine, x: f64) -> Result<f64, Stop> {
            unary(e, x, $f, $domain)
        }
        fn $name(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
            let r = $of(e, arg(a, 0))?;
            ret(e, r)
        }
    };
}

unary_fn!(sin, sin_of, f64::sin, infinite);
unary_fn!(cos, cos_of, f64::cos, infinite);
unary_fn!(tan, tan_of, f64::tan, infinite);
unary_fn!(asin, asin_of, f64::asin, outside_unit);
unary_fn!(acos, acos_of, f64::acos, outside_unit);
unary_fn!(atan, atan_of, f64::atan, any);
unary_fn!(exp, f64::exp, any);
unary_fn!(log, log_of, f64::ln, negative);
unary_fn!(log10, f64::log10, negative);
unary_fn!(sqrt, sqrt_of, f64::sqrt, |x| x < 0.0);
unary_fn!(floor, f64::floor, any);
unary_fn!(ceil, f64::ceil, any);
unary_fn!(fabs, f64::abs, any);
unary_fn!(round, f64::round, any);
unary_fn!(trunc, f64::trunc, any);
unary_fn!(sinh, f64::sinh, any);
unary_fn!(cosh, f64::cosh, any);
unary_fn!(tanh, f64::tanh, any);

/// `pow` as C99 Annex F gives it: `pow(x, ±0)` is 1 and `pow(1, y)` is 1 even for a NaN; a
/// negative finite base with a non-integer exponent is a domain error; zero to a negative power
/// a pole.
pub(crate) fn pow_of(e: &mut Engine, x: f64, y: f64) -> Result<f64, Stop> {
    if y == 0.0 || x == 1.0 {
        return Ok(1.0);
    }
    if x.is_nan() || y.is_nan() {
        return Ok(x + y);
    }
    if x < 0.0 && x.is_finite() && y.is_finite() && y.fract() != 0.0 {
        set_errno(e, EDOM)?;
        return Ok(INDEFINITE);
    }
    let r = x.powf(y);
    if x.is_finite() && y.is_finite() && (r.is_infinite() || (r == 0.0 && x != 0.0)) {
        set_errno(e, ERANGE)?;
    }
    Ok(r)
}

fn pow(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let r = pow_of(e, arg(a, 0), arg(a, 2))?;
    ret(e, r)
}

fn atan2(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    ret(e, arg(a, 0).atan2(arg(a, 2)))
}

fn fmod_of(e: &mut Engine, x: f64, y: f64) -> Result<f64, Stop> {
    if x.is_nan() || y.is_nan() {
        return Ok(x + y);
    }
    if x.is_infinite() || y == 0.0 {
        set_errno(e, EDOM)?;
        return Ok(INDEFINITE);
    }
    Ok(x % y)
}

fn fmod(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let r = fmod_of(e, arg(a, 0), arg(a, 2))?;
    ret(e, r)
}

fn hypot(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let r = arg(a, 0).hypot(arg(a, 2));
    if r.is_infinite() && arg(a, 0).is_finite() && arg(a, 2).is_finite() {
        set_errno(e, ERANGE)?;
    }
    ret(e, r)
}

/// `ldexp(x, n)`: `x * 2^n`, exactly until the result leaves the range.
fn ldexp(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let x = arg(a, 0);
    let n = (a[2] as i32).clamp(-2200, 2200);
    // Two steps keep the scale itself in range.
    let half = n / 2;
    let r = x * 2f64.powi(half) * 2f64.powi(n - half);
    if x.is_finite() && x != 0.0 && (r.is_infinite() || r == 0.0) {
        set_errno(e, ERANGE)?;
    }
    ret(e, r)
}

/// `frexp(x, &exp)`: a significand in [0.5, 1) and the power of two.
fn frexp(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let x = arg(a, 0);
    let (m, ex) = if x == 0.0 || !x.is_finite() {
        (x, 0)
    } else {
        // Subnormals scaled up first.
        let (x, bias) = if x.abs() < f64::MIN_POSITIVE {
            (x * 2f64.powi(64), -64)
        } else {
            (x, 0)
        };
        let bits = x.to_bits();
        let raw = ((bits >> 52) & 0x7ff) as i32;
        let m = f64::from_bits((bits & !(0x7ff << 52)) | (1022u64 << 52));
        (m, raw - 1022 + bias)
    };
    if a[2] != 0 {
        e.mem.set_u32(a[2], ex as u32);
    }
    ret(e, m)
}

/// `modf(x, &int)`: the fraction, the integer part stored; both keep the sign.
fn modf(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let x = arg(a, 0);
    let int = x.trunc();
    let frac = if x.is_infinite() {
        0.0f64.copysign(x)
    } else {
        (x - int).copysign(x)
    };
    if a[2] != 0 {
        let b = int.to_bits();
        e.mem.set_u32(a[2], b as u32);
        e.mem.set_u32(a[2] + 4, (b >> 32) as u32);
    }
    ret(e, frac)
}

fn copysign(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    ret(e, arg(a, 0).copysign(arg(a, 2)))
}

/// `lround`: to nearest, halves away from zero; out of range: the lowest `long` and `EDOM`.
fn lround(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let r = arg(a, 0).round();
    if r.is_nan() || r < f64::from(i32::MIN) || r > f64::from(i32::MAX) {
        set_errno(e, EDOM)?;
        return Ok(i32::MIN as u32);
    }
    Ok(r as i32 as u32)
}

fn isnan(_: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    Ok(u32::from(arg(a, 0).is_nan()))
}

fn finite(_: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    Ok(u32::from(arg(a, 0).is_finite()))
}

// ---- the helpers with their arguments on the x87 stack ----

/// ST(0) as a double, popped.
fn pop_st0(e: &mut Engine) -> f64 {
    let v = rt(e).fpu.st(0).store64();
    rt(e).fpu.pop();
    v
}

macro_rules! ci_unary {
    ($name:ident, $f:expr, $domain:expr) => {
        fn $name(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
            let x = pop_st0(e);
            let r = unary(e, x, $f, $domain)?;
            ret(e, r)
        }
    };
}

ci_unary!(ci_sin, f64::sin, infinite);
ci_unary!(ci_cos, f64::cos, infinite);
ci_unary!(ci_tan, f64::tan, infinite);
ci_unary!(ci_asin, f64::asin, outside_unit);
ci_unary!(ci_acos, f64::acos, outside_unit);
ci_unary!(ci_atan, f64::atan, any);
ci_unary!(ci_exp, f64::exp, any);
ci_unary!(ci_log, f64::ln, negative);
ci_unary!(ci_log10, f64::log10, negative);
ci_unary!(ci_sqrt, f64::sqrt, |x| x < 0.0);
ci_unary!(ci_sinh, f64::sinh, any);
ci_unary!(ci_cosh, f64::cosh, any);
ci_unary!(ci_tanh, f64::tanh, any);

/// `_CIpow`: ST(1) the base, ST(0) the exponent; both popped, the power pushed.
fn ci_pow(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    let y = pop_st0(e);
    let x = pop_st0(e);
    let r = pow_of(e, x, y)?;
    ret(e, r)
}

fn ci_atan2(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    let x = pop_st0(e);
    let y = pop_st0(e);
    ret(e, y.atan2(x))
}

fn ci_fmod(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    let y = pop_st0(e);
    let x = pop_st0(e);
    let r = fmod_of(e, x, y)?;
    ret(e, r)
}

/// `_ftol`, `_ftol2`, `_ftol2_sse`: ST(0) toward zero as a 64-bit integer in edx:eax, popped;
/// the integer indefinite for a NaN or a value out of range.
fn ftol(e: &mut Engine, _: &[u32]) -> Result<u32, Stop> {
    let x = rt(e).fpu.st(0);
    rt(e).fpu.pop();
    let v = x87_fistp64_chop(x) as u64;
    rt(e).hi = Some((v >> 32) as u32);
    Ok(v as u32)
}

const MATH: &str = "api-ms-win-crt-math";

/// (dll group, name, function, argument words).
pub const SHIMS: &[(&str, &str, HostFn, u32)] = &[
    (MATH, "sin", sin, 2),
    (MATH, "cos", cos, 2),
    (MATH, "tan", tan, 2),
    (MATH, "asin", asin, 2),
    (MATH, "acos", acos, 2),
    (MATH, "atan", atan, 2),
    (MATH, "atan2", atan2, 4),
    (MATH, "sinh", sinh, 2),
    (MATH, "cosh", cosh, 2),
    (MATH, "tanh", tanh, 2),
    (MATH, "exp", exp, 2),
    (MATH, "log", log, 2),
    (MATH, "log10", log10, 2),
    (MATH, "pow", pow, 4),
    (MATH, "sqrt", sqrt, 2),
    (MATH, "floor", floor, 2),
    (MATH, "ceil", ceil, 2),
    (MATH, "fabs", fabs, 2),
    (MATH, "fmod", fmod, 4),
    (MATH, "round", round, 2),
    (MATH, "trunc", trunc, 2),
    (MATH, "lround", lround, 2),
    (MATH, "hypot", hypot, 4),
    (MATH, "_hypot", hypot, 4),
    (MATH, "ldexp", ldexp, 3),
    (MATH, "frexp", frexp, 3),
    (MATH, "modf", modf, 3),
    (MATH, "copysign", copysign, 4),
    (MATH, "_copysign", copysign, 4),
    (MATH, "_isnan", isnan, 2),
    (MATH, "_finite", finite, 2),
    (MATH, "_CIsin", ci_sin, 0),
    (MATH, "_CIcos", ci_cos, 0),
    (MATH, "_CItan", ci_tan, 0),
    (MATH, "_CIasin", ci_asin, 0),
    (MATH, "_CIacos", ci_acos, 0),
    (MATH, "_CIatan", ci_atan, 0),
    (MATH, "_CIatan2", ci_atan2, 0),
    (MATH, "_CIsinh", ci_sinh, 0),
    (MATH, "_CIcosh", ci_cosh, 0),
    (MATH, "_CItanh", ci_tanh, 0),
    (MATH, "_CIexp", ci_exp, 0),
    (MATH, "_CIlog", ci_log, 0),
    (MATH, "_CIlog10", ci_log10, 0),
    (MATH, "_CIpow", ci_pow, 0),
    (MATH, "_CIsqrt", ci_sqrt, 0),
    (MATH, "_CIfmod", ci_fmod, 0),
    ("api-ms-win-crt-runtime", "_ftol", ftol, 0),
    ("vcruntime", "_ftol", ftol, 0),
    ("vcruntime", "_ftol2", ftol, 0),
    ("vcruntime", "_ftol2_sse", ftol, 0),
];

#[cfg(test)]
#[path = "crt_math_tests.rs"]
mod tests;
