// SPDX-License-Identifier: GPL-3.0-only
//! AnhNVSE's math commands (`AnhNVSE/functions/fn_math.h`): angles, hyperbolic functions, and the
//! vector and quaternion commands that take and return xNVSE arrays. The vector and quaternion
//! arithmetic is Algohol's, which xNVSE carries and the built-in xNVSE already translates
//! ([`nvse::commands::algohol`]); AnhNVSE's copy of `algMath.cpp` differs from xNVSE 6.4.9's only in
//! `fromQuat`, which no command here uses.

use crate::arrays::{array_result, numbers};
use engine_core::prelude::*;
use nvse::args::Arg;
use nvse::commands::algohol::{from_axis_angle, nlerp, slerp, v3_cross, v3_normalize_math};
use nvse::commands::algohol::{Quat, Vector3};
use nvse::commands::Read;
use nvse::{handled, CommandArgs};

// Translated from AnhNVSE (anhatthezoo/AnhNVSE at b9d79b2), functions/fn_math.h:
// Cmd_DegToRad_Execute and Cmd_RadToDeg_Execute: the float argument times a double constant.
pub fn deg_to_rad(deg: f32) -> f64 {
    f64::from(deg) * 0.017_453_292_5
}
#[allow(clippy::excessive_precision)]
pub fn rad_to_deg(rad: f32) -> f64 {
    f64::from(rad) * 57.295_779_513_1
}

/// `(int)` of a float as x86's `cvttss2si` gives it: the integer toward zero, and `0x80000000`
/// for NaN or a value no `int` holds.
fn to_int(v: f32) -> i32 {
    if v.is_nan() || v >= 2_147_483_648.0 || v < -2_147_483_648.0 {
        i32::MIN
    } else {
        v as i32
    }
}

// Translated from AnhNVSE (b9d79b2), functions/fn_math.h: Cmd_GetAngleQuadrant_Execute.
/// The quadrant (1 to 4) of an angle in degrees: rounded up to an integer, taken modulo 360 into
/// 0 to 359, then 90 degrees a quadrant.
pub fn angle_quadrant(angle: f32) -> f64 {
    let mut a = to_int(angle.ceil()) % 360;
    if a < 0 {
        a += 360;
    }
    f64::from((a / 90) % 4 + 1)
}

/// A one-argument number command: `f` of the read argument, the result left alone when the read
/// fails (as AnhNVSE's commands that do not set `*result` first).
fn unary(e: &mut Engine, w: &[u32], f: impl Fn(&Arg) -> Option<f64>) -> Ret {
    let a = CommandArgs::new(w);
    let read = Read::of(e, &a);
    if read.ok {
        if let Some(v) = read.args.first().and_then(&f) {
            a.set_result(e, v);
        }
    }
    handled(true)
}

pub fn cmd_deg_to_rad(e: &mut Engine, w: &[u32]) -> Ret {
    unary(e, w, |x| x.float().map(deg_to_rad))
}
pub fn cmd_rad_to_deg(e: &mut Engine, w: &[u32]) -> Ret {
    unary(e, w, |x| x.float().map(rad_to_deg))
}
pub fn cmd_get_angle_quadrant(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    unary(e, w, |x| x.float().map(angle_quadrant))
}
// Cmd_Sinh_Execute reads a float and calls the float overload of `sinh`; Cosh and Tanh read a
// double (`kParams_OneDouble`) and use the double ones.
pub fn cmd_sinh(e: &mut Engine, w: &[u32]) -> Ret {
    unary(e, w, |x| x.float().map(|v| f64::from(v.sinh())))
}
pub fn cmd_cosh(e: &mut Engine, w: &[u32]) -> Ret {
    unary(e, w, |x| x.double().map(f64::cosh))
}
pub fn cmd_tanh(e: &mut Engine, w: &[u32]) -> Ret {
    unary(e, w, |x| x.double().map(f64::tanh))
}

// Translated from AnhNVSE (b9d79b2), functions/fn_math.h: Vector3FromNVSEArray,
// QuatFromNVSEArray.
/// An array of exactly three elements as a vector (each element's number, 0 for one that is not
/// a number); any other array, or none, the zero vector.
pub fn vector3(e: &mut Engine, id: u32) -> Vector3 {
    match numbers(e, id).as_slice() {
        &[x, y, z] => Vector3 {
            x: x as f32,
            y: y as f32,
            z: z as f32,
        },
        _ => Vector3::default(),
    }
}
/// An array of exactly four elements as a quaternion `x, y, z, w` (the order AnhNVSE reads; it
/// returns quaternions as `w, x, y, z`); any other, all zero.
pub fn quat(e: &mut Engine, id: u32) -> Quat {
    match numbers(e, id).as_slice() {
        &[x, y, z, w] => Quat {
            w: w as f32,
            x: x as f32,
            y: y as f32,
            z: z as f32,
        },
        _ => Quat::default(),
    }
}

fn v3_result(e: &mut Engine, a: &CommandArgs, v: Vector3) {
    array_result(e, a, &[v.x, v.y, v.z].map(f64::from));
}
fn quat_result(e: &mut Engine, a: &CommandArgs, q: Quat) {
    array_result(e, a, &[q.w, q.x, q.y, q.z].map(f64::from));
}

// `Vector3 V3Lerp(a, b, t)` (fn_math.h): `a * (1 - t) + b * t`, each product in floats.
pub fn v3_lerp(a: Vector3, b: Vector3, t: f32) -> Vector3 {
    let s = 1.0 - t;
    Vector3 {
        x: a.x * s + b.x * t,
        y: a.y * s + b.y * t,
        z: a.z * s + b.z * t,
    }
}

/// A command reading its arguments, answering 0 first and an array when the read succeeds.
fn with_read(e: &mut Engine, w: &[u32], f: impl FnOnce(&mut Engine, &CommandArgs, &Read)) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if read.ok {
        f(e, &a, &read);
    }
    handled(true)
}

// Translated from AnhNVSE (b9d79b2), functions/fn_math.h: Cmd_V3NormalizeAlt_Execute.
pub fn cmd_v3_normalize_alt(e: &mut Engine, w: &[u32]) -> Ret {
    with_read(e, w, |e, a, r| {
        let v = vector3(e, r.int(0, 0));
        v3_result(e, a, v3_normalize_math(v));
    })
}
// Cmd_V3CrossproductAlt_Execute.
pub fn cmd_v3_crossproduct_alt(e: &mut Engine, w: &[u32]) -> Ret {
    with_read(e, w, |e, a, r| {
        let (v1, v2) = (vector3(e, r.int(0, 0)), vector3(e, r.int(1, 0)));
        v3_result(e, a, v3_cross(v1, v2));
    })
}
// Cmd_QMultQuatQuatAlt_Execute.
pub fn cmd_q_mult_quat_quat_alt(e: &mut Engine, w: &[u32]) -> Ret {
    with_read(e, w, |e, a, r| {
        let (q1, q2) = (quat(e, r.int(0, 0)), quat(e, r.int(1, 0)));
        quat_result(e, a, q1.mul_quat(q2));
    })
}
// Cmd_QMultQuatVector3Alt_Execute.
pub fn cmd_q_mult_quat_vector3_alt(e: &mut Engine, w: &[u32]) -> Ret {
    with_read(e, w, |e, a, r| {
        let (q, v) = (quat(e, r.int(0, 0)), vector3(e, r.int(1, 0)));
        v3_result(e, a, q.rotate(v));
    })
}
// Cmd_QNormalizeAlt_Execute.
pub fn cmd_q_normalize_alt(e: &mut Engine, w: &[u32]) -> Ret {
    with_read(e, w, |e, a, r| {
        let q = quat(e, r.int(0, 0));
        quat_result(e, a, q.normalize());
    })
}
// Cmd_QFromAxisAngleAlt_Execute: the angle in degrees, as Algohol's fromAxisAngle takes it.
pub fn cmd_q_from_axis_angle_alt(e: &mut Engine, w: &[u32]) -> Ret {
    with_read(e, w, |e, a, r| {
        let axis = vector3(e, r.int(0, 0));
        quat_result(e, a, from_axis_angle(axis, r.float(1, 0.0)));
    })
}

/// `kParams_TwoArrays_OneFloat_OneInt` as AnhNVSE declares it: an array of four entries with
/// three written (`array`, `float`, `int`), so the fourth is the zeroed `{NULL, kParamType_String,
/// 0}`, and `QInterpolateAlt` registers all four. Its `ExtractArgsEx` then stores each argument by
/// that list into the command's variables `srcID1, srcID2, t, slerpFlag`: the second array id
/// receives a float's bits, the interpolation factor an integer's bits, and the flag a string's
/// first bytes. The command answers what those bits make (the original's behaviour, unchanged).
pub struct InterpolateBits {
    pub first: u32,
    pub second: u32,
    pub t: f32,
    pub slerp: bool,
}

/// The variables of `Cmd_QInterpolateAlt_Execute` after its read (see [`InterpolateBits`]). The
/// flag holds the string's first four bytes with its terminating zero; bytes past the text and
/// its zero are what the variable held before, an uninitialised `int`, taken here as zero.
pub fn interpolate_bits(r: &Read) -> InterpolateBits {
    let text = r.text(3);
    let mut flag = [0u8; 4];
    for (slot, b) in flag.iter_mut().zip(text.iter()) {
        *slot = *b;
    }
    InterpolateBits {
        first: r.int(0, 0),
        second: r.float(1, 0.0).to_bits(),
        t: f32::from_bits(r.int(2, 0)),
        slerp: u32::from_le_bytes(flag) != 0,
    }
}

// Translated from AnhNVSE (b9d79b2), functions/fn_math.h: Cmd_QInterpolateAlt_Execute.
pub fn cmd_q_interpolate_alt(e: &mut Engine, w: &[u32]) -> Ret {
    with_read(e, w, |e, a, r| {
        let b = interpolate_bits(r);
        let (q1, q2) = (quat(e, b.first), quat(e, b.second));
        let out = if b.slerp {
            slerp(q1, q2, b.t)
        } else {
            nlerp(q1, q2, b.t)
        };
        quat_result(e, a, out);
    })
}

// Translated from AnhNVSE (b9d79b2), functions/fn_math.h: Cmd_V3Dotproduct_Execute (VDotproduct
// in floats).
pub fn cmd_v3_dotproduct(e: &mut Engine, w: &[u32]) -> Ret {
    with_read(e, w, |e, a, r| {
        let (v1, v2) = (vector3(e, r.int(0, 0)), vector3(e, r.int(1, 0)));
        let dot = v1.x * v2.x + v1.y * v2.y + v1.z * v2.z;
        a.set_result(e, f64::from(dot));
    })
}

/// The quadratic Bézier point at `t` of three control points: the lerp of the two lerps.
pub fn bezier(v1: Vector3, v2: Vector3, v3: Vector3, t: f32) -> Vector3 {
    v3_lerp(v3_lerp(v1, v2, t), v3_lerp(v2, v3, t), t)
}

// Translated from AnhNVSE (b9d79b2), functions/fn_math.h: Cmd_GenerateBezierPoint_Execute.
pub fn cmd_generate_bezier_point(e: &mut Engine, w: &[u32]) -> Ret {
    with_read(e, w, |e, a, r| {
        let v1 = vector3(e, r.int(0, 0));
        let v2 = vector3(e, r.int(1, 0));
        let v3 = vector3(e, r.int(2, 0));
        v3_result(e, a, bezier(v1, v2, v3, r.float(3, 0.0)));
    })
}
// Cmd_V3Lerp_Execute.
pub fn cmd_v3_lerp(e: &mut Engine, w: &[u32]) -> Ret {
    with_read(e, w, |e, a, r| {
        let (v1, v2) = (vector3(e, r.int(0, 0)), vector3(e, r.int(1, 0)));
        v3_result(e, a, v3_lerp(v1, v2, r.float(2, 0.0)));
    })
}
// Cmd_V3Mult_Execute: element by element (`operator*(Vector3, Vector3)`, common/ITypes.h).
pub fn cmd_v3_mult(e: &mut Engine, w: &[u32]) -> Ret {
    with_read(e, w, |e, a, r| {
        let (v1, v2) = (vector3(e, r.int(0, 0)), vector3(e, r.int(1, 0)));
        let out = Vector3 {
            x: v1.x * v2.x,
            y: v1.y * v2.y,
            z: v1.z * v2.z,
        };
        v3_result(e, a, out);
    })
}
// Cmd_V3MultByScalar_Execute.
pub fn cmd_v3_mult_by_scalar(e: &mut Engine, w: &[u32]) -> Ret {
    with_read(e, w, |e, a, r| {
        let v = vector3(e, r.int(0, 0));
        let t = r.float(1, 0.0);
        let out = Vector3 {
            x: v.x * t,
            y: v.y * t,
            z: v.z * t,
        };
        v3_result(e, a, out);
    })
}
