// SPDX-License-Identifier: GPL-3.0-only
//! The game-call table and the bridge, on made-up guest code that calls a table address the way
//! a plugin does (`mov eax, address; call eax`), with a double registered at that address.

use super::*;
use crate::{call_guest, state, Plugin};
use std::cell::RefCell;
use std::rc::Rc;

const CODE: u32 = 0x0300_0000;
const OUT: u32 = 0x0300_0800;

fn engine() -> Engine {
    let mut e = Engine::new();
    e.map(CODE, 0x1000);
    state(&mut e).plugins.push(Plugin {
        file: "calls.dll".into(),
        ..Plugin::default()
    });
    e
}

/// Records each call's argument words and answers `ret`.
fn double(e: &mut Engine, addr: u32, ret: Ret) -> Rc<RefCell<Vec<Vec<u32>>>> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    e.register_double(addr, move |_, a| {
        s.borrow_mut().push(a.to_vec());
        ret
    });
    seen
}

/// Guest code: `mov esi, esp`, `body`, `sub esi, esp`, `add eax, esi`, `ret`: the answer is
/// `eax` plus how far `esp` moved over `body` (0 when the call left the stack as it found it).
fn stub(e: &mut Engine, body: &[u8]) -> u32 {
    let mut code = vec![0x89, 0xe6];
    code.extend_from_slice(body);
    code.extend_from_slice(&[0x29, 0xe6, 0x01, 0xf0, 0xc3]);
    e.mem.write(CODE, &code);
    CODE
}

fn mov_eax_call(addr: u32) -> Vec<u8> {
    let mut v = vec![0xb8];
    v.extend_from_slice(&addr.to_le_bytes());
    v.extend_from_slice(&[0xff, 0xd0]);
    v
}

#[test]
fn the_table_parses_and_every_row_agrees_with_its_functions_ret() {
    let rows = parse(TABLE).expect("parses");
    assert_eq!(check(&rows), Vec::<String>::new());
    assert!(rows.len() > 200, "{} rows", rows.len());
    // The Setting constructor MoonlightNVSE calls first (#1352): thiscall, two words, `ret 8`.
    let setting = &table()[&0x0040_c150];
    assert_eq!(
        (setting.conv, setting.stack_words, setting.ret),
        (Conv::Thiscall, 2, 8)
    );
}

#[test]
fn a_wrong_stack_word_count_is_caught_by_the_table_check() {
    let row = |words: u32, conv: &str, ret: u32| {
        format!("0040c150\t{conv}\t{words}\tint\t{ret}\tMoonlightNVSE\n")
    };
    // Three words where the function's `ret 8` removes two.
    let wrong = parse(&row(3, "thiscall", 8)).unwrap();
    assert_eq!(check(&wrong).len(), 1, "{:?}", check(&wrong));
    // A cdecl row for a function that removes its own words.
    let wrong = parse(&row(2, "cdecl", 8)).unwrap();
    assert_eq!(check(&wrong).len(), 1);
    // Outside the game's image, and listed twice.
    let wrong = parse("20000000\tcdecl\t0\tint\t0\tx\n00401000\tcdecl\t1\tint\t0\tx\n00401000\tcdecl\t1\tint\t0\tx\n").unwrap();
    assert_eq!(check(&wrong).len(), 2, "{:?}", check(&wrong));
    assert_eq!(check(&parse(&row(2, "thiscall", 8)).unwrap()).len(), 0);
    assert!(parse("0040c150\tpascal\t2\tint\t8\tx\n").is_err());
}

#[test]
fn a_thiscall_reaches_the_function_with_its_object_and_words_and_pops_them() {
    let mut e = engine();
    let seen = double(
        &mut e,
        0x0040_c150,
        Ret {
            eax: 0x1234,
            ..Ret::default()
        },
    );
    // push 0x22; push 0x11; mov ecx, 0x5555; mov eax, 0040c150; call eax
    let mut body = vec![0x6a, 0x22, 0x6a, 0x11, 0xb9, 0x55, 0x55, 0, 0];
    body.extend(mov_eax_call(0x0040_c150));
    let at = stub(&mut e, &body);
    assert_eq!(call_guest(&mut e, 0, at, &[]), Ok(0x1234));
    assert_eq!(*seen.borrow(), vec![vec![0x5555, 0x11, 0x22]]);
}

#[test]
fn a_cdecl_call_leaves_its_words_for_the_caller() {
    let mut e = engine();
    let seen = double(
        &mut e,
        0x0040_1000,
        Ret {
            eax: 0x2000_0040,
            ..Ret::default()
        },
    );
    // push 0x40; mov eax, 00401000; call eax; add esp, 4
    let mut body = vec![0x6a, 0x40];
    body.extend(mov_eax_call(0x0040_1000));
    body.extend_from_slice(&[0x83, 0xc4, 0x04]);
    let at = stub(&mut e, &body);
    assert_eq!(call_guest(&mut e, 0, at, &[]), Ok(0x2000_0040));
    assert_eq!(*seen.borrow(), vec![vec![0x40]]);
}

#[test]
fn a_float_result_comes_back_in_st0() {
    let mut e = engine();
    let row = table()
        .values()
        .find(|r| r.returns == Returns::Float && r.conv == Conv::Thiscall && r.stack_words == 0)
        .expect("a thiscall float row with no stack words")
        .clone();
    let seen = double(
        &mut e,
        row.addr,
        Ret {
            st0: 2.5,
            ..Ret::default()
        },
    );
    // mov ecx, 0x7777; mov eax, row; call eax; fstp dword [OUT]; xor eax, eax
    let mut body = vec![0xb9, 0x77, 0x77, 0, 0];
    body.extend(mov_eax_call(row.addr));
    body.extend_from_slice(&[0xd9, 0x1d]);
    body.extend_from_slice(&OUT.to_le_bytes());
    body.extend_from_slice(&[0x31, 0xc0]);
    let at = stub(&mut e, &body);
    assert_eq!(call_guest(&mut e, 0, at, &[]), Ok(0));
    assert_eq!(e.mem.f32(OUT), 2.5);
    assert_eq!(*seen.borrow(), vec![vec![0x7777]]);
}

#[test]
fn an_address_not_in_the_table_or_not_registered_is_refused_by_name() {
    let mut e = engine();
    // 00401010 is inside the game's code and in no row.
    let at = stub(&mut e, &mov_eax_call(0x0040_1010));
    assert_eq!(
        call_guest(&mut e, 0, at, &[]),
        Err(Stop::Missing("the game's function 0x00401010".into()))
    );
    // In the table, but nothing registered there in this engine.
    let at = stub(&mut e, &mov_eax_call(0x0040_c150));
    let r = call_guest(&mut e, 0, at, &[]);
    assert!(
        matches!(&r, Err(Stop::Missing(m)) if m.contains("0x0040c150") && m.contains("nothing registered")),
        "{r:?}"
    );
}

/// nv-rs#1393: four DLLs loaded and were marked failed in the first frames, each at its first
/// call of a game function the table did not have. Each row is the translation's own signature;
/// a call made as the row says reaches the function with those words and leaves the stack as
/// the function's own `ret` does.
#[test]
fn the_four_functions_of_in_game_pass_6_are_called_as_their_translations_take_them() {
    // (address, convention, stack words, ret, the caller removes its words)
    let rows = [
        (0x004a_4020u32, Conv::Thiscall, 0u32, 0u32),
        (0x005b_4be0, Conv::Cdecl, 8, 0),
        (0x0063_4110, Conv::Thiscall, 2, 8),
        (0x00b9_7fa0, Conv::Cdecl, 2, 0),
    ];
    for (addr, conv, words, ret) in rows {
        let row = table()
            .get(&addr)
            .unwrap_or_else(|| panic!("{addr:08x} has no row"));
        assert_eq!(
            (row.conv, row.stack_words, row.ret, row.returns),
            (conv, words, ret, Returns::Int),
            "{addr:08x}"
        );
        let mut e = engine();
        let seen = double(
            &mut e,
            addr,
            Ret {
                eax: 0x77,
                ..Ret::default()
            },
        );
        // push words..1; mov ecx, 0x5555; mov eax, addr; call eax; (cdecl: add esp, 4 * words)
        let mut body = Vec::new();
        for w in (1..=words as u8).rev() {
            body.extend([0x6a, w]);
        }
        body.extend([0xb9, 0x55, 0x55, 0, 0]);
        body.extend(mov_eax_call(addr));
        if !conv.callee_cleans() {
            body.extend([0x83, 0xc4, 4 * words as u8]);
        }
        let at = stub(&mut e, &body);
        assert_eq!(call_guest(&mut e, 0, at, &[]), Ok(0x77), "{addr:08x}");
        let mut want: Vec<u32> = Vec::new();
        if conv == Conv::Thiscall {
            want.push(0x5555);
        }
        want.extend(1..=words);
        assert_eq!(*seen.borrow(), vec![want], "{addr:08x}");
    }
}
