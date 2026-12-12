// SPDX-License-Identifier: GPL-3.0-only
//! The math runtime on synthetic inputs: known values, boundary cases, `errno`, and the results
//! in ST(0).

use super::*;

fn words(xs: &[f64]) -> Vec<u32> {
    xs.iter()
        .flat_map(|x| [x.to_bits() as u32, (x.to_bits() >> 32) as u32])
        .collect()
}

/// Calls `f` with the doubles `xs` (and `extra` words after them); the value it left in ST(0)
/// (popped) and errno.
fn call(f: HostFn, xs: &[f64], extra: &[u32]) -> (f64, u32) {
    let mut e = Engine::new();
    let mut a = words(xs);
    a.extend_from_slice(extra);
    f(&mut e, &a).unwrap();
    let v = rt(&mut e).fpu.st(0).store64();
    let errno = crate::crt::errno_addr(&mut e, &[]).unwrap();
    (v, e.mem.u32(errno))
}

#[test]
fn known_values_land_in_st0() {
    assert_eq!(call(sin, &[0.0], &[]), (0.0, 0));
    assert_eq!(call(cos, &[0.0], &[]), (1.0, 0));
    assert_eq!(call(pow, &[2.0, 10.0], &[]), (1024.0, 0));
    assert_eq!(call(sqrt, &[2.0], &[]).0, std::f64::consts::SQRT_2);
    assert_eq!(call(floor, &[-1.5], &[]).0, -2.0);
    assert_eq!(call(ceil, &[-1.5], &[]).0, -1.0);
    assert_eq!(call(fmod, &[7.5, 2.0], &[]).0, 1.5);
    assert_eq!(call(atan2, &[0.0, -1.0], &[]).0, std::f64::consts::PI);
    assert_eq!(call(ldexp, &[0.75], &[4]).0, 12.0);
    assert_eq!(call(log10, &[1000.0], &[]).0, 3.0);
}

#[test]
fn boundary_cases_set_errno() {
    let (v, err) = call(sqrt, &[-1.0], &[]);
    assert_eq!((v.to_bits(), err), (INDEFINITE.to_bits(), EDOM));
    let (v, err) = call(log, &[0.0], &[]);
    assert_eq!((v, err), (f64::NEG_INFINITY, ERANGE));
    let (v, err) = call(pow, &[0.0, -1.0], &[]);
    assert_eq!((v, err), (f64::INFINITY, ERANGE));
    let (v, err) = call(pow, &[-8.0, 0.5], &[]);
    assert_eq!((v.to_bits(), err), (INDEFINITE.to_bits(), EDOM));
    assert_eq!(call(pow, &[f64::NAN, 0.0], &[]), (1.0, 0));
    assert_eq!(call(exp, &[1000.0], &[]), (f64::INFINITY, ERANGE));
    let (v, err) = call(fmod, &[1.0, 0.0], &[]);
    assert_eq!((v.to_bits(), err), (INDEFINITE.to_bits(), EDOM));
    assert_eq!(call(acos, &[2.0], &[]).1, EDOM);
}

#[test]
fn frexp_and_modf_store_their_second_part() {
    let mut e = Engine::new();
    let out = e.mem.alloc(8);
    let mut a = words(&[48.0]);
    a.push(out);
    frexp(&mut e, &a).unwrap();
    assert_eq!(rt(&mut e).fpu.st(0).store64(), 0.75);
    assert_eq!(e.mem.u32(out), 6);
    let mut a = words(&[-3.25]);
    a.push(out);
    modf(&mut e, &a).unwrap();
    assert_eq!(rt(&mut e).fpu.st(0).store64(), -0.25);
    let int = u64::from(e.mem.u32(out)) | (u64::from(e.mem.u32(out + 4)) << 32);
    assert_eq!(f64::from_bits(int), -3.0);
}

/// `_CIpow` takes the base in ST(1) and the exponent in ST(0); `_ftol2` gives edx:eax toward zero.
#[test]
fn the_x87_stack_helpers() {
    let mut e = Engine::new();
    rt(&mut e).fpu.push(X87Ext::load64(3.0));
    rt(&mut e).fpu.push(X87Ext::load64(4.0));
    ci_pow(&mut e, &[]).unwrap();
    assert_eq!(rt(&mut e).fpu.st(0).store64(), 81.0);
    rt(&mut e).fpu.pop();
    assert_eq!(rt(&mut e).fpu.empty, 0xff);

    rt(&mut e).fpu.push(X87Ext::load64(-5_000_000_000.9));
    let lo = ftol(&mut e, &[]).unwrap();
    let hi = rt(&mut e).hi.take().unwrap();
    assert_eq!((u64::from(hi) << 32 | u64::from(lo)) as i64, -5_000_000_000);
    rt(&mut e).fpu.push(X87Ext::load64(f64::NAN));
    let lo = ftol(&mut e, &[]).unwrap();
    assert_eq!((rt(&mut e).hi.take(), lo), (Some(0x8000_0000), 0));
    assert_eq!(lround(&mut e, &words(&[2.5])).unwrap(), 3);
}
