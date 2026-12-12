// SPDX-License-Identifier: GPL-3.0-only
//! Algohol's vector and quaternion commands (both the named and the `...Ex` forms) and the
//! degree and hyperbolic commands `Tanh`, `dTan` and `dTanh`, each called through its opcode's
//! record. The expected values come from the reference sources at xNVSE's pinned commit
//! 3ff1e21d: `nvse/Algohol/algMath.cpp`, `nvse/Algohol/algTypes.h`, `nvse/nvse/commands_Algohol.cpp`
//! and `nvse/nvse/Commands_Math.cpp`. Algohol's product and rotation use its own sign conventions
//! (see the individual tests), which are the game's behaviour, not a port's.

use crate::commands::test_support::*;
use engine_core::prelude::*;
use std::f64::consts::{FRAC_1_SQRT_2, PI};

/// Tolerance for the single-precision results of the quaternion and vector commands.
const TOL: f64 = 1e-5;
/// Tolerance in degrees for the Euler angles (single-precision `atan2` and `asin`).
const TOL_DEG: f64 = 1e-3;
/// The names of the script's locals for the named forms; the `...Ex` forms use their ids.
const NAMES: [&str; 7] = ["va", "vb", "vc", "vd", "ve", "vf", "vg"];
/// An Euler case: elevation, bank, heading, the actor flag (absent, or 1), and the quaternion.
type EulerCase = (f64, f64, f64, Option<i32>, [f64; 4]);

/// Adds `count` script locals (ids from 1) named as in [`NAMES`], each holding 9, and answers
/// their addresses.
fn script_locals(e: &mut Engine, count: usize) -> Vec<u32> {
    (0..count)
        .map(|i| add_local(e, i as u16 + 1, NAMES[i], 9.0))
        .collect()
}

/// The string arguments naming the first `count` locals of [`script_locals`].
fn names(count: usize) -> Vec<Vec<u8>> {
    NAMES[..count].iter().map(|name| s(name)).collect()
}

/// The local arguments for the first `count` locals of [`script_locals`] (the `...Ex` form).
fn vars(count: usize) -> Vec<Vec<u8>> {
    (1..=count).map(|id| local(id as u16)).collect()
}

/// `head` followed by `tail`.
fn cat(head: Vec<Vec<u8>>, tail: &[Vec<u8>]) -> Vec<Vec<u8>> {
    head.into_iter().chain(tail.iter().cloned()).collect()
}

/// The numbers as compiled double arguments.
fn zs(values: &[f64]) -> Vec<Vec<u8>> {
    values.iter().map(|v| z(*v)).collect()
}

/// Calls `opcode` with `args`, asserts the handler succeeded, and answers the values of `locals`.
fn run(e: &mut Engine, opcode: u32, args: &[Vec<u8>], locals: &[u32]) -> Vec<f64> {
    let (ok, _) = call(e, opcode, 0, args);
    assert_eq!(ok, 1, "{opcode:04x} must run its handler");
    locals.iter().map(|at| local_value(e, *at)).collect()
}

/// Asserts every value is within `tol` of the expected one.
fn assert_close(got: &[f64], want: &[f64], tol: f64) {
    assert_eq!(got.len(), want.len(), "got {got:?}, want {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(
            (g - w).abs() <= tol,
            "got {got:?}, want {want:?} (tolerance {tol})"
        );
    }
}

/// `V3Crossproduct` writes `vb x va` into the three named locals. Algohol's
/// `V3Crossproduct` (`algMath.cpp`) computes `out.x = vb.y*va.z - vb.z*va.y` and so on, which is
/// the usual cross product with its operands swapped. Checked against `Cmd_V3Crossproduct_Execute`
/// (`commands_Algohol.cpp`); the first case is the real game's answer for (1,2,3) and (4,5,6).
#[test]
fn v3_crossproduct_writes_the_algohol_product_by_name() {
    let mut e = engine_with_table();
    let out = script_locals(&mut e, 3);
    let swapped = [3.0, -6.0, 3.0];
    let args = cat(names(3), &zs(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]));
    assert_close(&run(&mut e, 0x15a4, &args, &out), &swapped, TOL);
    // i x j is -k in Algohol's order (the usual product is +k).
    let args = cat(names(3), &zs(&[1.0, 0.0, 0.0, 0.0, 1.0, 0.0]));
    assert_close(&run(&mut e, 0x15a4, &args, &out), &[0.0, 0.0, -1.0], TOL);
}

/// `V3NormalizeEx` writes the unit vector into the three locals given as variables, and a zero
/// vector normalises to zero. Checked against `Cmd_V3NormalizeEx_Execute` and `V3Normalize`
/// (`algMath.cpp`: the length is inverted only when it is positive).
#[test]
fn v3_normalize_ex_writes_the_unit_vector_into_the_locals() {
    let mut e = engine_with_table();
    let out = script_locals(&mut e, 3);
    let args = cat(vars(3), &zs(&[3.0, 4.0, 12.0]));
    assert_close(
        &run(&mut e, 0x1682, &args, &out),
        &[3.0 / 13.0, 4.0 / 13.0, 12.0 / 13.0],
        TOL,
    );
    let args = cat(vars(3), &zs(&[0.0, 0.0, 0.0]));
    assert_close(&run(&mut e, 0x1682, &args, &out), &[0.0; 3], TOL);
}

/// `QFromEuler` and `QFromEulerEx` build the quaternion `(w, x, y, z)` of Algohol's `fromEuler`
/// (`algMath.cpp`): elevation turns about x, bank about y, heading about z, each by half its
/// angle, and the actor form ignores bank. Each case is a single-axis turn, so the expected
/// quaternion is the textbook one for that axis.
#[test]
fn q_from_euler_forms_turn_about_one_axis_at_a_time() {
    let mut e = engine_with_table();
    let out = script_locals(&mut e, 4);
    let c = FRAC_1_SQRT_2;
    // Elevation, bank, heading, the actor flag (absent, or 1), and the expected w, x, y, z.
    let cases: [EulerCase; 5] = [
        (0.0, 0.0, 90.0, None, [c, 0.0, 0.0, c]),
        (90.0, 0.0, 0.0, None, [c, c, 0.0, 0.0]),
        (0.0, 90.0, 0.0, None, [c, 0.0, c, 0.0]),
        (90.0, 0.0, 0.0, Some(1), [c, c, 0.0, 0.0]),
        (0.0, 90.0, 0.0, Some(1), [1.0, 0.0, 0.0, 0.0]),
    ];
    for (elevation, bank, heading, flag, want) in cases {
        let mut tail = zs(&[elevation, bank, heading]);
        tail.extend(flag.map(n));
        let named = cat(names(4), &tail);
        assert_close(&run(&mut e, 0x15a5, &named, &out), &want, TOL);
        let ex = cat(vars(4), &tail);
        assert_close(&run(&mut e, 0x1684, &ex, &out), &want, TOL);
    }
}

/// `QFromEuler` and `QFromEulerEx` agree with each other and invert with `QToEulerEx`: the Euler
/// angles (30, 45, 60) go to a quaternion and back to the same angles, and the actor form keeps
/// elevation and heading but drops bank (Algohol `fromEuler` and `fromQuat`, `algMath.cpp`).
#[test]
fn ex_euler_forms_round_trip_the_angles() {
    let mut e = engine_with_table();
    let out = script_locals(&mut e, 7);
    for (flag, want) in [(0, [30.0, 45.0, 60.0]), (1, [30.0, 0.0, 60.0])] {
        let mut args = cat(vars(4), &zs(&[30.0, 45.0, 60.0]));
        args.push(n(flag));
        let q = run(&mut e, 0x1684, &args, &out[..4]);
        let back_args: Vec<Vec<u8>> = [5u16, 6, 7]
            .iter()
            .map(|id| local(*id))
            .chain(zs(&q))
            .chain([n(flag)])
            .collect();
        let angles = run(&mut e, 0x168a, &back_args, &out[4..7]);
        assert_close(&angles, &want, TOL_DEG);
    }
}

/// `QFromAxisAngle` and `QFromAxisAngleEx` build `(cos(a/2), sin(a/2) * axis)` with the axis
/// normalised first and the angle in degrees (Algohol `fromAxisAngle`, `algMath.cpp`).
#[test]
fn q_from_axis_angle_forms_use_a_normalised_axis_and_degrees() {
    let mut e = engine_with_table();
    let out = script_locals(&mut e, 4);
    let c = FRAC_1_SQRT_2;
    let cases: [([f64; 3], f64, [f64; 4]); 3] = [
        // A length-2 axis is normalised, so this is a 90 degree turn about z.
        ([0.0, 0.0, 2.0], 90.0, [c, 0.0, 0.0, c]),
        ([1.0, 0.0, 0.0], 180.0, [0.0, 1.0, 0.0, 0.0]),
        ([0.0, 1.0, 0.0], 60.0, [3f64.sqrt() / 2.0, 0.0, 0.5, 0.0]),
    ];
    for (axis, angle, want) in cases {
        let mut tail = zs(&axis);
        tail.push(z(angle));
        let named = cat(names(4), &tail);
        assert_close(&run(&mut e, 0x15a6, &named, &out), &want, TOL);
        let ex = cat(vars(4), &tail);
        assert_close(&run(&mut e, 0x1685, &ex, &out), &want, TOL);
    }
}

/// `QNormalize` and `QNormalizeEx` divide the quaternion by its length, and a zero quaternion
/// stays zero (Algohol `Quat::normalize`, `algMath.cpp`).
#[test]
fn q_normalize_forms_write_the_unit_quaternion() {
    let mut e = engine_with_table();
    let out = script_locals(&mut e, 4);
    let root30 = 30f64.sqrt();
    let cases: [([f64; 4], [f64; 4]); 2] = [
        (
            [1.0, 2.0, 3.0, 4.0],
            [1.0 / root30, 2.0 / root30, 3.0 / root30, 4.0 / root30],
        ),
        ([0.0; 4], [0.0; 4]),
    ];
    for (q, want) in cases {
        let named = cat(names(4), &zs(&q));
        assert_close(&run(&mut e, 0x15a7, &named, &out), &want, TOL);
        let ex = cat(vars(4), &zs(&q));
        assert_close(&run(&mut e, 0x1686, &ex, &out), &want, TOL);
    }
}

/// `QMultQuatQuat` and `QMultQuatQuatEx` compute Algohol's product `Quat::operator*=`
/// (`algTypes.h`), whose cross-product terms have the opposite sign to the usual Hamilton
/// product, so i * j = -k. The middle case is the real game's answer for its inputs.
#[test]
fn q_mult_quat_quat_forms_follow_the_algohol_product() {
    let mut e = engine_with_table();
    let out = script_locals(&mut e, 4);
    let c = FRAC_1_SQRT_2;
    let cases: [([f64; 4], [f64; 4], [f64; 4]); 3] = [
        (
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, -1.0],
        ),
        ([0.5; 4], [c, 0.0, c, 0.0], [0.0, c, c, 0.0]),
        (
            [1.0, 0.0, 0.0, 0.0],
            [1.0, 2.0, 3.0, 4.0],
            [1.0, 2.0, 3.0, 4.0],
        ),
    ];
    for (q1, q2, want) in cases {
        let mut tail = zs(&q1);
        tail.extend(zs(&q2));
        let named = cat(names(4), &tail);
        assert_close(&run(&mut e, 0x15a8, &named, &out), &want, TOL);
        let ex = cat(vars(4), &tail);
        assert_close(&run(&mut e, 0x1687, &ex, &out), &want, TOL);
    }
}

/// `QMultQuatVector3` and `QMultQuatVector3Ex` rotate a vector by Algohol's `operator*(Vector3)`
/// (`algTypes.h`), which is the transpose of the usual rotation matrix: a quaternion for 90
/// degrees about z sends (1,2,3) to (2,-1,3), the real game's answer. The identity leaves the
/// vector alone.
#[test]
fn q_mult_quat_vector3_forms_rotate_by_the_algohol_matrix() {
    let mut e = engine_with_table();
    let out = script_locals(&mut e, 3);
    let c = FRAC_1_SQRT_2;
    let cases: [([f64; 4], [f64; 3], [f64; 3]); 2] = [
        ([c, 0.0, 0.0, c], [1.0, 2.0, 3.0], [2.0, -1.0, 3.0]),
        ([1.0, 0.0, 0.0, 0.0], [1.0, 2.0, 3.0], [1.0, 2.0, 3.0]),
    ];
    for (q, v, want) in cases {
        let mut tail = zs(&q);
        tail.extend(zs(&v));
        let named = cat(names(3), &tail);
        assert_close(&run(&mut e, 0x15a9, &named, &out), &want, TOL);
        let ex = cat(vars(3), &tail);
        assert_close(&run(&mut e, 0x1688, &ex, &out), &want, TOL);
    }
}

/// `QInterpolate` and `QInterpolateEx` blend two quaternions by normalised linear interpolation
/// (flag 0) or spherical interpolation (flag 1), as Algohol's `nlerp` and `slerp` (`algMath.cpp`).
/// Between the identity and the quaternion (0,0,0,1) at 0.25, nlerp normalises (0.75, 0, 0, 0.25),
/// and slerp gives sin(3pi/8) and sin(pi/8).
#[test]
fn q_interpolate_forms_blend_by_nlerp_or_slerp() {
    let mut e = engine_with_table();
    let out = script_locals(&mut e, 4);
    let c = FRAC_1_SQRT_2;
    let (q1, q2) = ([1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]);
    let nlerp_quarter = [0.75 / 0.625f64.sqrt(), 0.0, 0.0, 0.25 / 0.625f64.sqrt()];
    let slerp_quarter = [(3.0 * PI / 8.0).sin(), 0.0, 0.0, (PI / 8.0).sin()];
    let cases: [(f64, Option<i32>, [f64; 4]); 4] = [
        (0.5, None, [c, 0.0, 0.0, c]),
        (0.5, Some(1), [c, 0.0, 0.0, c]),
        (0.25, None, nlerp_quarter),
        (0.25, Some(1), slerp_quarter),
    ];
    for (t, flag, want) in cases {
        let mut tail = zs(&q1);
        tail.extend(zs(&q2));
        tail.push(z(t));
        tail.extend(flag.map(n));
        let named = cat(names(4), &tail);
        assert_close(&run(&mut e, 0x15ab, &named, &out), &want, TOL);
        let ex = cat(vars(4), &tail);
        assert_close(&run(&mut e, 0x1689, &ex, &out), &want, TOL);
    }
}

/// `QToEuler` and `QToEulerEx` read Euler angles out of a quaternion (Algohol `fromQuat`,
/// `algMath.cpp`). A single-axis quaternion gives that axis's angle back. A quaternion at a pole
/// (bank 90, which is `(c, 0, c, 0)`) reports bank 90 and heading 0; the legacy `QToEuler` and
/// `QToEulerEx` both do so here. The actor flag keeps the elevation at zero for a heading turn.
#[test]
fn q_to_euler_forms_read_the_angles_back() {
    let mut e = engine_with_table();
    let out = script_locals(&mut e, 3);
    let c = FRAC_1_SQRT_2;
    let cases: [([f64; 4], Option<i32>, [f64; 3]); 4] = [
        ([c, 0.0, 0.0, c], None, [0.0, 0.0, 90.0]),
        ([c, c, 0.0, 0.0], None, [90.0, 0.0, 0.0]),
        ([c, 0.0, c, 0.0], None, [0.0, 90.0, 0.0]),
        ([c, 0.0, 0.0, c], Some(1), [0.0, 0.0, 90.0]),
    ];
    for (q, flag, want) in cases {
        let mut tail = zs(&q);
        tail.extend(flag.map(n));
        let named = cat(names(3), &tail);
        assert_close(&run(&mut e, 0x15aa, &named, &out), &want, TOL_DEG);
        let ex = cat(vars(3), &tail);
        assert_close(&run(&mut e, 0x168a, &ex, &out), &want, TOL_DEG);
    }
}

/// `Tanh` answers the hyperbolic tangent of its argument, in radians (xNVSE `Commands_Math.cpp`,
/// `Cmd_Tanh_Execute`: `tanh(arg)`). Checked against the double-precision value.
#[test]
fn tanh_returns_the_hyperbolic_tangent() {
    let mut e = engine_with_table();
    for x in [0.5f64, -2.0] {
        let (ok, got) = call(&mut e, 0x160d, 0, &[z(x)]);
        assert_eq!(ok, 1);
        assert!((got - x.tanh()).abs() <= 1e-6, "tanh({x}) gave {got}");
    }
}

/// `dTan` answers the tangent of its argument in degrees (xNVSE `Commands_Math.cpp`,
/// `Cmd_dTan_Execute`: `tan(arg*DEGTORAD)`, with `DEGTORAD` 0.01745329252f).
#[test]
fn d_tan_takes_its_argument_in_degrees() {
    let mut e = engine_with_table();
    for (deg, want) in [
        (45.0f64, 1.0),
        (60.0, 3f64.sqrt()),
        (-30.0, -1.0 / 3f64.sqrt()),
    ] {
        let (ok, got) = call(&mut e, 0x1610, 0, &[z(deg)]);
        assert_eq!(ok, 1);
        assert!(
            (got - want).abs() <= TOL,
            "dTan({deg}) gave {got}, want {want}"
        );
    }
}

/// `dTanh` answers the hyperbolic tangent of its argument converted from degrees to radians
/// (xNVSE `Commands_Math.cpp`, `Cmd_dTanh_Execute`: `tanh(arg*DEGTORAD)`). The real game's
/// answer for 30 is tanh(pi/6).
#[test]
fn d_tanh_takes_its_argument_in_degrees() {
    let mut e = engine_with_table();
    for deg in [30.0f64, 60.0] {
        let (ok, got) = call(&mut e, 0x1617, 0, &[z(deg)]);
        assert_eq!(ok, 1);
        let want = deg.to_radians().tanh();
        assert!(
            (got - want).abs() <= TOL,
            "dTanh({deg}) gave {got}, want {want}"
        );
    }
}
