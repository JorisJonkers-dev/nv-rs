// SPDX-License-Identifier: GPL-3.0-only
//! The array commands through their records (`fn_arrays.h`).

use crate::math_tests::op;
use crate::test_support::{array, call, engine, int};
use fork_catalogue::{covers, ids};
use nvse::vars::Value;

/// The smallest, the largest and their difference over the numeric elements only (in floats);
/// an array without numbers, or none, answers 0.
#[test]
fn min_max_and_range_over_the_numbers() {
    covers(&[
        ids::extenders::anh_nvse::AR_MIN,
        ids::extenders::anh_nvse::AR_MAX,
        ids::extenders::anh_nvse::AR_RANGEMATH,
    ]);
    let mut e = engine();
    let id = array(
        &mut e,
        &[
            Value::Number(4.0),
            Value::Str(b"-100".to_vec()),
            Value::Number(-2.5),
            Value::Number(9.0),
            Value::Form(7),
        ],
    );
    let a = int(id as i32);
    assert_eq!(
        call(&mut e, op("Ar_Min"), std::slice::from_ref(&a)),
        (1, -2.5)
    );
    assert_eq!(call(&mut e, op("Ar_Max"), std::slice::from_ref(&a)).1, 9.0);
    assert_eq!(call(&mut e, op("Ar_RangeMath"), &[a]).1, 11.5);
    // Stored into floats first.
    let id = array(&mut e, &[Value::Number(0.1)]);
    assert_eq!(
        call(&mut e, op("Ar_Max"), &[int(id as i32)]).1,
        f64::from(0.1_f32)
    );
    let words = array(&mut e, &[Value::Str(b"a".to_vec())]);
    for name in ["Ar_Min", "Ar_Max", "Ar_RangeMath"] {
        assert_eq!(
            call(&mut e, op(name), &[int(words as i32)]).1,
            0.0,
            "{name}"
        );
        assert_eq!(call(&mut e, op(name), &[int(9999)]).1, 0.0, "{name}");
    }
}
