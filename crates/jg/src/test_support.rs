// SPDX-License-Identifier: GPL-3.0-only
//! What the group tests share: an engine with xNVSE's table and the plugin installed, compiled
//! arguments, and a call through a command's record as `EvaluateLine` makes it.

use engine_core::prelude::*;

pub const DATA: u32 = 0x0300_0000;
pub const OFFSET: u32 = 0x0300_0f00;
pub const RESULT: u32 = 0x0300_0f08;
pub const SCRIPT: u32 = 0x0300_1000;
pub const LIST: u32 = 0x0300_2000;

/// An engine with xNVSE's table and the plugin answering "installed".
pub fn engine() -> Engine {
    let mut e = Engine::new();
    e.map(0x0118_e000, 0x9000);
    e.map(0x0300_0000, 0x10000);
    nvse::table::install(&mut e);
    crate::install_as(&mut e, true);
    e
}

/// Compiled arguments: an immediate double (`z`), a string.
pub fn z(v: f64) -> Vec<u8> {
    let mut b = vec![b'z'];
    b.extend_from_slice(&v.to_le_bytes());
    b
}
pub fn s(text: &str) -> Vec<u8> {
    let mut b = (text.len() as u16).to_le_bytes().to_vec();
    b.extend_from_slice(text.as_bytes());
    b
}

/// Calls `opcode` through its record with `this_obj` and `args`: the handler's answer (`al`) and
/// the result double (it starts at 0, as the seams zero it).
pub fn call(e: &mut Engine, opcode: u32, this_obj: u32, args: &[Vec<u8>]) -> (u32, f64) {
    e.mem.set_u16(DATA, opcode as u16);
    let bytes: Vec<u8> = args.concat();
    e.mem.set_u16(DATA + 2, bytes.len() as u16 + 2);
    e.mem.set_u16(DATA + 4, args.len() as u16);
    for (i, b) in bytes.iter().enumerate() {
        e.mem.set_u8(DATA + 6 + i as u32, *b);
    }
    e.mem.set_u32(OFFSET, 4);
    e.mem.set_f64(RESULT, 0.0);
    let record = nvse::table::record_of(e, opcode);
    assert_ne!(record, 0, "{opcode:04x}");
    let params = e.mem.u32(record + 0x14);
    let execute = e.mem.u32(record + 0x18);
    let ok = e
        .call(
            execute,
            &[params, DATA, this_obj, 0, SCRIPT, LIST, RESULT, OFFSET],
        )
        .eax;
    (ok & 0xff, e.mem.f64(RESULT))
}

/// Compiled arguments: an immediate integer (`n`), a reference of the script's list (`r` and its
/// index).
pub fn n(v: i32) -> Vec<u8> {
    let mut b = vec![b'n'];
    b.extend_from_slice(&v.to_le_bytes());
    b
}
pub fn r(index: u16) -> Vec<u8> {
    let mut b = vec![b'r'];
    b.extend_from_slice(&index.to_le_bytes());
    b
}

/// Makes `form` reference `index` (from 1) of the script's reference list.
pub fn set_script_ref(e: &mut Engine, index: u16, form: u32) {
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

/// The bump heap the game's allocator stands in on: `ALLOCATE` answers zeroed blocks from
/// [`HEAP`] on, `FREE` records the block freed at [`FREED`] (the last one) and counts them.
pub const HEAP: u32 = 0x0304_0000;
pub const FREED: u32 = 0x0303_fff0;

pub fn eax(v: u32) -> Ret {
    Ret {
        eax: v,
        ..Ret::default()
    }
}

/// [`engine`] with the game's heap answered by a bump allocator, the console's page mapped (the
/// console closed) and the data handler's and menus' pages mapped (empty).
pub fn engine_with_heap() -> Engine {
    let mut e = engine();
    e.map(0x0303_0000, 0x20000);
    e.map(0x011c_3000, 0x1000);
    e.map(0x011d_9000, 0x1000);
    e.map(0x011d_d000, 0x2000);
    e.register(crate::support::ALLOCATE, |e, a| {
        let at = e.mem.u32(HEAP).max(HEAP + 0x10);
        e.mem.set_u32(HEAP, at + a[0].next_multiple_of(0x10));
        for i in 0..a[0] {
            e.mem.set_u8(at + i, 0);
        }
        eax(at)
    });
    e.register(crate::support::FREE, |e, a| {
        e.mem.set_u32(FREED, a[0]);
        let n = e.mem.u32(FREED + 4);
        e.mem.set_u32(FREED + 4, n + 1);
        eax(0)
    });
    e
}

/// A form at `at` with the vtable `vtable`, the type byte `kind` and the id `id`.
pub fn form(e: &mut Engine, at: u32, vtable: u32, kind: u8, id: u32) {
    e.mem.set_u32(at, vtable);
    e.mem.set_u8(at + 4, kind);
    e.mem.set_u32(at + 0xc, id);
}

/// A list node at `at` holding `item`, followed by `next`.
pub fn node(e: &mut Engine, at: u32, item: u32, next: u32) {
    e.mem.set_u32(at, item);
    e.mem.set_u32(at + 4, next);
}

/// The text of the string variable a string command's result names.
pub fn string_result(e: &Engine, id: f64) -> String {
    String::from_utf8(nvse::vars::string(e, id as u32).expect("a string")).unwrap()
}

/// The elements of the array a command's result names, in key order.
pub fn array_result(e: &mut Engine, id: f64) -> Vec<nvse::vars::Data> {
    let id = id as u32;
    let keys = nvse::vars::array(e, id).expect("an array").keys();
    keys.iter()
        .map(|k| nvse::vars::get_element(e, id, k).unwrap().data)
        .collect()
}

/// The form id in a form result's low word.
pub fn form_result(v: f64) -> u32 {
    v.to_bits() as u32
}
