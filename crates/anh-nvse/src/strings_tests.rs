// SPDX-License-Identifier: GPL-3.0-only
//! The string commands through their records (`fn_strings.h`).

use crate::math_tests::op;
use crate::test_support::{array, call, engine, int, s, string_of};
use fork_catalogue::{covers, ids};
use nvse::vars::Value;

/// A scan code's key name from the plugin's table; a code not in it gives the empty string.
#[test]
fn scancode_to_char_names_keys_and_mouse_buttons() {
    covers(&[ids::extenders::anh_nvse::SCANCODETOCHAR]);
    let mut e = engine();
    let mut name = |code: i32| {
        let (ok, id) = call(&mut e, op("ScancodeToChar"), &[int(code)]);
        assert_eq!(ok, 1);
        string_of(&e, id)
    };
    assert_eq!(name(1), "Escape");
    assert_eq!(name(30), "A");
    assert_eq!(name(57), "Spacebar");
    assert_eq!(name(181), "NUM_Slash");
    assert_eq!(name(256), "Left Mouse Button");
    assert_eq!(name(265), "Mouse Wheel Down");
    assert_eq!(name(84), "");
    assert_eq!(name(-1), "");
    assert_eq!(crate::strings::SCAN_CODES.len(), 109);
}

/// The mirror of `Sv_PadStart`: the pad appended, repeated and cut.
#[test]
fn sv_pad_end_pads_at_the_end() {
    covers(&[ids::extenders::anh_nvse::SV_PADEND]);
    let mut e = engine();
    let mut pad = |source: &str, length: i32, with: &str| {
        let (ok, id) = call(&mut e, op("Sv_PadEnd"), &[s(source), int(length), s(with)]);
        assert_eq!(ok, 1);
        string_of(&e, id)
    };
    assert_eq!(pad("Hello", 10, "*"), "Hello*****");
    assert_eq!(pad("Hello", 10, "foo"), "Hellofoofo");
    assert_eq!(pad("Hello", 3, "*"), "Hello");
    assert_eq!(pad("Hello", -1, "*"), "Hello");
    assert_eq!(pad("Hello", 10, ""), "Hello");
}

/// Only the first character, only `a` to `z`.
#[test]
fn sv_capitalize_upper_cases_the_first_letter() {
    covers(&[ids::extenders::anh_nvse::SV_CAPITALIZE]);
    let mut e = engine();
    let mut cap = |text: &str| {
        let id = call(&mut e, op("Sv_Capitalize"), &[s(text)]).1;
        string_of(&e, id)
    };
    assert_eq!(cap("hello world"), "Hello world");
    assert_eq!(cap("Hello"), "Hello");
    assert_eq!(cap("1abc"), "1abc");
    assert_eq!(cap(""), "");
}

/// Numbers in `%f` form, a string's first character only, forms and arrays nothing; an empty
/// string ends the text there.
#[test]
fn array_to_string_joins_numbers_and_first_characters() {
    covers(&[ids::extenders::anh_nvse::ARRAYTOSTRING]);
    let mut e = engine();
    let id = array(
        &mut e,
        &[
            Value::Number(1.0),
            Value::Str(b"abc".to_vec()),
            Value::Form(0x14),
            Value::Number(-2.5),
        ],
    );
    let out = call(&mut e, op("ArrayToString"), &[int(id as i32)]).1;
    assert_eq!(string_of(&e, out), "1.000000a-2.500000");
    let id = array(
        &mut e,
        &[
            Value::Str(b"x".to_vec()),
            Value::Str(Vec::new()),
            Value::Number(3.0),
        ],
    );
    let out = call(&mut e, op("ArrayToString"), &[int(id as i32)]).1;
    assert_eq!(string_of(&e, out), "x");
    let out = call(&mut e, op("ArrayToString"), &[int(9999)]).1;
    assert_eq!(string_of(&e, out), "");
    assert_eq!(crate::strings::to_string_f(f64::INFINITY), "inf");
    assert_eq!(crate::strings::to_string_f(-f64::NAN), "-nan(ind)");
}
