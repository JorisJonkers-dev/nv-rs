// SPDX-License-Identifier: GPL-3.0-only
//! The math commands through their records (`fn_math.h`).

use crate::test_support::{call, close, engine, int, num, numbers_of, nums, s};
use fork_catalogue::{covers, ids};
use nvse::vars::Value;

/// The opcode of the command named `name`.
pub fn op(name: &str) -> u32 {
    crate::commands::COMMANDS
        .iter()
        .find(|c| c.name == name)
        .unwrap()
        .opcode
}

/// The float argument times AnhNVSE's double constants.
#[test]
fn deg_to_rad_and_rad_to_deg_scale_by_the_plugins_constants() {
    covers(&[
        ids::extenders::anh_nvse::DEGTORAD,
        ids::extenders::anh_nvse::RADTODEG,
    ]);
    let mut e = engine();
    let (ok, v) = call(&mut e, op("DegToRad"), &[num(180.0)]);
    assert_eq!((ok, v), (1, 180.0 * 0.017_453_292_5));
    #[allow(clippy::excessive_precision)]
    let want = 1.5_f32 as f64 * 57.295_779_513_1;
    assert_eq!(call(&mut e, op("RadToDeg"), &[num(1.5)]).1, want);
    // The argument is read into a float first.
    assert_eq!(
        call(&mut e, op("DegToRad"), &[num(0.1)]).1,
        f64::from(0.1_f32) * 0.017_453_292_5
    );
}

/// Rounded up, taken modulo 360 into 0 to 359, 90 degrees a quadrant; negative angles wrap.
#[test]
fn get_angle_quadrant_rounds_up_and_wraps() {
    covers(&[ids::extenders::anh_nvse::GETANGLEQUADRANT]);
    let mut e = engine();
    for (angle, want) in [
        (0.0, 1.0),
        (89.0, 1.0),
        (89.5, 2.0),
        (90.0, 2.0),
        (180.0, 3.0),
        (270.0, 4.0),
        (359.0, 4.0),
        (360.0, 1.0),
        (-1.0, 4.0),
        (-90.0, 4.0),
        (-91.0, 3.0),
        (725.0, 1.0),
    ] {
        assert_eq!(
            call(&mut e, op("GetAngleQuadrant"), &[num(angle)]).1,
            want,
            "{angle}"
        );
    }
    // Out of an int's range `(int)` gives INT_MIN: -128 modulo 360, then 232 degrees.
    assert_eq!(crate::math::angle_quadrant(f32::NAN), 3.0);
    assert_eq!(crate::math::angle_quadrant(1e20), 3.0);
}

/// Sinh in floats, Cosh and Tanh in doubles (`kParams_OneDouble`).
#[test]
fn the_hyperbolic_functions() {
    covers(&[
        ids::extenders::anh_nvse::SINH,
        ids::extenders::anh_nvse::COSH,
        ids::extenders::anh_nvse::TANH,
    ]);
    let mut e = engine();
    assert_eq!(
        call(&mut e, op("Sinh"), &[num(1.0)]).1,
        f64::from(1.0_f32.sinh())
    );
    assert!((call(&mut e, op("Cosh"), &[num(1.0)]).1 - 1.0_f64.cosh()).abs() < 1e-12);
    assert!((call(&mut e, op("Tanh"), &[num(0.5)]).1 - 0.5_f64.tanh()).abs() < 1e-12);
    assert_eq!(call(&mut e, op("Cosh"), &[num(0.0)]).1, 1.0);
}

/// A three-element array normalised; any other array, or none, gives the zero vector.
#[test]
fn v3_normalize_alt_normalises_a_three_element_array() {
    covers(&[ids::extenders::anh_nvse::V3NORMALIZEALT]);
    let mut e = engine();
    let a = nums(&mut e, &[3.0, 0.0, 4.0]);
    let (ok, id) = call(&mut e, op("V3NormalizeAlt"), &[a]);
    assert_eq!(ok, 1);
    assert!(close(&numbers_of(&mut e, id), &[0.6, 0.0, 0.8]));
    let short = nums(&mut e, &[3.0, 4.0]);
    let id = call(&mut e, op("V3NormalizeAlt"), &[short]).1;
    assert_eq!(numbers_of(&mut e, id), [0.0, 0.0, 0.0]);
    let id = call(&mut e, op("V3NormalizeAlt"), &[int(9999)]).1;
    assert_eq!(numbers_of(&mut e, id), [0.0, 0.0, 0.0]);
}

/// Algohol's cross product (its own handedness: x cross y is -z).
#[test]
fn v3_crossproduct_alt() {
    covers(&[ids::extenders::anh_nvse::V3CROSSPRODUCTALT]);
    let mut e = engine();
    let (a, b) = (
        nums(&mut e, &[1.0, 0.0, 0.0]),
        nums(&mut e, &[0.0, 1.0, 0.0]),
    );
    let id = call(&mut e, op("V3CrossproductAlt"), &[a, b]).1;
    assert_eq!(numbers_of(&mut e, id), [0.0, 0.0, -1.0]);
}

/// Quaternions are read `x, y, z, w` and answered `w, x, y, z`.
#[test]
fn quaternion_products_read_xyzw_and_answer_wxyz() {
    covers(&[
        ids::extenders::anh_nvse::QMULTQUATQUATALT,
        ids::extenders::anh_nvse::QMULTQUATVECTOR3ALT,
    ]);
    let mut e = engine();
    let identity = nums(&mut e, &[0.0, 0.0, 0.0, 1.0]);
    let q = nums(&mut e, &[0.1, 0.2, 0.3, 0.9]);
    let id = call(&mut e, op("QMultQuatQuatAlt"), &[identity, q]).1;
    assert!(close(&numbers_of(&mut e, id), &[0.9, 0.1, 0.2, 0.3]));
    // A half turn about z (x, y, z, w = 0, 0, 1, 0) takes (1, 0, 0) to (-1, 0, 0).
    let half = nums(&mut e, &[0.0, 0.0, 1.0, 0.0]);
    let v = nums(&mut e, &[1.0, 0.0, 0.0]);
    let id = call(&mut e, op("QMultQuatVector3Alt"), &[half, v]).1;
    assert!(close(&numbers_of(&mut e, id), &[-1.0, 0.0, 0.0]));
}

#[test]
fn q_normalize_alt_and_q_from_axis_angle_alt() {
    covers(&[
        ids::extenders::anh_nvse::QNORMALIZEALT,
        ids::extenders::anh_nvse::QFROMAXISANGLEALT,
    ]);
    let mut e = engine();
    let q = nums(&mut e, &[0.0, 0.0, 0.0, 2.0]);
    let id = call(&mut e, op("QNormalizeAlt"), &[q]).1;
    assert_eq!(numbers_of(&mut e, id), [1.0, 0.0, 0.0, 0.0]);
    // 180 degrees about an unnormalised z axis.
    let axis = nums(&mut e, &[0.0, 0.0, 5.0]);
    let id = call(&mut e, op("QFromAxisAngleAlt"), &[axis, num(180.0)]).1;
    assert!(close(&numbers_of(&mut e, id), &[0.0, 0.0, 0.0, 1.0]));
}

/// The registered list makes the second array id a float's bits, the factor an integer's bits
/// and the flag a string's first bytes: what the original computes with them.
#[test]
fn q_interpolate_alt_reads_its_arguments_by_the_registered_list() {
    covers(&[ids::extenders::anh_nvse::QINTERPOLATEALT]);
    let mut e = engine();
    let q1 = nums(&mut e, &[0.0, 0.0, 0.0, 1.0]);
    // The second argument is a float parameter: an id 5.0 there is the word 0x40A00000, no array.
    let t_bits = 0.5_f32.to_bits() as i32;
    let (ok, id) = call(
        &mut e,
        op("QInterpolateAlt"),
        &[q1.clone(), num(5.0), int(t_bits), s("")],
    );
    assert_eq!(ok, 1);
    // nlerp (empty flag string) of the identity and the zero quaternion at 0.5, normalised.
    assert!(close(&numbers_of(&mut e, id), &[1.0, 0.0, 0.0, 0.0]));
    let id = call(
        &mut e,
        op("QInterpolateAlt"),
        &[q1, num(5.0), int(t_bits), s("1")],
    )
    .1;
    assert_eq!(numbers_of(&mut e, id).len(), 4);
}

/// The dot product in floats; a missing array counts as the zero vector.
#[test]
fn v3_dotproduct() {
    covers(&[ids::extenders::anh_nvse::V3DOTPRODUCT]);
    let mut e = engine();
    let (a, b) = (
        nums(&mut e, &[1.0, 2.0, 3.0]),
        nums(&mut e, &[4.0, -5.0, 6.0]),
    );
    assert_eq!(call(&mut e, op("V3Dotproduct"), &[a.clone(), b]).1, 12.0);
    assert_eq!(call(&mut e, op("V3Dotproduct"), &[a, int(9999)]).1, 0.0);
}

/// Lerp `a (1 - t) + b t`, the Bézier point of three, and the two products.
#[test]
fn lerp_bezier_and_the_vector_products() {
    covers(&[
        ids::extenders::anh_nvse::V3LERP,
        ids::extenders::anh_nvse::GENERATEBEZIERPOINT,
        ids::extenders::anh_nvse::V3MULT,
        ids::extenders::anh_nvse::V3MULTBYSCALAR,
    ]);
    let mut e = engine();
    let a = nums(&mut e, &[0.0, 0.0, 0.0]);
    let b = nums(&mut e, &[10.0, 20.0, -4.0]);
    let id = call(&mut e, op("V3Lerp"), &[a.clone(), b.clone(), num(0.25)]).1;
    assert_eq!(numbers_of(&mut e, id), [2.5, 5.0, -1.0]);
    let c = nums(&mut e, &[20.0, 0.0, 0.0]);
    let id = call(
        &mut e,
        op("GenerateBezierPoint"),
        &[a, b.clone(), c, num(0.5)],
    )
    .1;
    // lerp(lerp(a, b), lerp(b, c)) at 0.5: (5, 10, -2) and (15, 10, -2), then (10, 10, -2).
    assert_eq!(numbers_of(&mut e, id), [10.0, 10.0, -2.0]);
    let d = nums(&mut e, &[2.0, 0.5, 3.0]);
    let id = call(&mut e, op("V3Mult"), &[b.clone(), d]).1;
    assert_eq!(numbers_of(&mut e, id), [20.0, 10.0, -12.0]);
    let id = call(&mut e, op("V3MultByScalar"), &[b, num(-0.5)]).1;
    assert_eq!(numbers_of(&mut e, id), [-5.0, -10.0, 2.0]);
}

/// A non-number element reads as 0 (`NVSEArrayElement::Number`).
#[test]
fn a_vectors_non_number_element_reads_as_zero() {
    covers(&[ids::extenders::anh_nvse::V3MULTBYSCALAR]);
    let mut e = engine();
    let id = crate::test_support::array(
        &mut e,
        &[
            Value::Number(1.0),
            Value::Str(b"x".to_vec()),
            Value::Number(3.0),
        ],
    );
    let id = call(&mut e, op("V3MultByScalar"), &[int(id as i32), num(2.0)]).1;
    assert_eq!(numbers_of(&mut e, id), [2.0, 0.0, 6.0]);
}
