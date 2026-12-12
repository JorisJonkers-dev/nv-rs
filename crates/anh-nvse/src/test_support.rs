// SPDX-License-Identifier: GPL-3.0-only
//! The unit tests' engine and calls: the commands run through their records, with compiled
//! arguments as the game's compiler writes them.

use engine_core::prelude::*;
use nvse::vars::{self, Key, Value};

pub const DATA: u32 = 0x0300_0000;
pub const OFFSET: u32 = 0x0300_0f00;
pub const RESULT: u32 = 0x0300_0f08;
pub const SCRIPT: u32 = 0x0300_1000;
pub const LIST: u32 = 0x0300_2000;

/// An engine with xNVSE's table and the plugin installed; `0x03000000..0x03100000` is free for
/// the tests' objects. `DYNAMIC_CAST` is stood in for by the form's type byte: weapon `0x28`,
/// armour `0x18`, encounter zone `0x61`, reference `0x3a`.
pub fn engine() -> Engine {
    let mut e = Engine::new();
    e.map(0x0118_e000, 0x9000);
    e.map(0x0300_0000, 0x10_0000);
    nvse::table::install(&mut e);
    crate::install(&mut e);
    e.register(0x00ec_43fb, |e, a| {
        use nvse::commands::rtti;
        let (form, to) = (a[0], a[3]);
        let kind = e.mem.u8(form + 4);
        let ok = (to == rtti::TES_OBJECT_WEAP && kind == 0x28)
            || (to == rtti::TES_OBJECT_ARMO && kind == 0x18)
            || (to == crate::forms::RTTI_ENCOUNTER_ZONE && kind == 0x61)
            || (to == rtti::TES_OBJECT_REFR && kind == 0x3a);
        Ret {
            eax: if ok && form != 0 { form } else { 0 },
            ..Ret::default()
        }
    });
    e
}

/// Compiled arguments: an integer (`n`), a number (`z`, a double), a string (its length, then
/// its bytes), a reference of the script's list (`r`, its index from 1).
pub fn int(v: i32) -> Vec<u8> {
    let mut b = vec![b'n'];
    b.extend_from_slice(&v.to_le_bytes());
    b
}
pub fn num(v: f64) -> Vec<u8> {
    let mut b = vec![b'z'];
    b.extend_from_slice(&v.to_le_bytes());
    b
}
pub fn s(text: &str) -> Vec<u8> {
    let mut b = (text.len() as u16).to_le_bytes().to_vec();
    b.extend_from_slice(text.as_bytes());
    b
}
pub fn r(index: u16) -> Vec<u8> {
    let mut b = vec![b'r'];
    b.extend_from_slice(&index.to_le_bytes());
    b
}

/// Makes `form` reference `index` (from 1) of the script's reference list.
pub fn set_ref(e: &mut Engine, index: u16, form: u32) {
    let i = u32::from(index);
    let ref_var = 0x0300_a000 + i * 0x10;
    e.mem.set_u32(ref_var + 8, form);
    e.mem.set_u32(ref_var + 0xc, 0);
    let mut node = SCRIPT + 0x44;
    for at in 1..i {
        let next = e.mem.u32(node + 4);
        node = if next == 0 {
            let made = 0x0300_b000 + (at + 1) * 8;
            e.mem.set_u32(node + 4, made);
            made
        } else {
            next
        };
    }
    e.mem.set_u32(node, ref_var);
}

/// Calls `opcode` through its record with `this_obj` and `args`: the handler's answer (`al`) and
/// the result double, which starts at `start`.
pub fn call_from(
    e: &mut Engine,
    opcode: u32,
    this_obj: u32,
    start: f64,
    args: &[Vec<u8>],
) -> (u32, f64) {
    e.mem.set_u16(DATA, opcode as u16);
    let bytes: Vec<u8> = args.concat();
    e.mem.set_u16(DATA + 2, bytes.len() as u16 + 2);
    e.mem.set_u16(DATA + 4, args.len() as u16);
    for (i, b) in bytes.iter().enumerate() {
        e.mem.set_u8(DATA + 6 + i as u32, *b);
    }
    e.mem.set_u32(OFFSET, 4);
    e.mem.set_f64(RESULT, start);
    let record = nvse::table::record_of(e, opcode);
    assert_ne!(record, 0, "{opcode:04x}");
    let params = e.mem.u32(record + 0x14);
    let execute = e.mem.u32(record + 0x18);
    let ok =
        e.call(
            execute,
            &[params, DATA, this_obj, 0, SCRIPT, LIST, RESULT, OFFSET],
        )
        .eax & 0xff;
    (ok, e.mem.f64(RESULT))
}

/// [`call_from`] with no calling reference and the result starting at -1.
pub fn call(e: &mut Engine, opcode: u32, args: &[Vec<u8>]) -> (u32, f64) {
    call_from(e, opcode, 0, -1.0, args)
}

/// The condition function of `opcode` with its two arguments: the result (it starts at 99).
pub fn eval(e: &mut Engine, opcode: u32, this_obj: u32, arg1: u32) -> f64 {
    let record = nvse::table::record_of(e, opcode);
    let eval = e.mem.u32(record + 0x20);
    assert_ne!(eval, 0);
    e.mem.set_f64(RESULT, 99.0);
    e.call(eval, &[this_obj, arg1, 0, RESULT]);
    e.mem.f64(RESULT)
}

/// The text of string variable `id`.
pub fn string_of(e: &Engine, id: f64) -> String {
    String::from_utf8(nvse::vars::string(e, id as u32).expect("a string")).unwrap()
}

/// A packed array of `values`, its id.
pub fn array(e: &mut Engine, values: &[Value]) -> u32 {
    let id = vars::create_array(e, vars::KEY_NUMBER, true, 0);
    for (i, v) in values.iter().enumerate() {
        vars::set_element(e, id, &Key::Number(i as f64), v.clone());
    }
    id
}
/// A packed array of numbers, its id as a compiled integer argument.
pub fn nums(e: &mut Engine, values: &[f64]) -> Vec<u8> {
    let v: Vec<Value> = values.iter().map(|x| Value::Number(*x)).collect();
    int(array(e, &v) as i32)
}
/// The numbers of the array a command answered.
pub fn numbers_of(e: &mut Engine, id: f64) -> Vec<f64> {
    assert!(vars::array_exists(e, id as u32), "array {id}");
    crate::arrays::numbers(e, id as u32)
}
/// Whether two lists of numbers agree to within a float's precision.
pub fn close(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
}
