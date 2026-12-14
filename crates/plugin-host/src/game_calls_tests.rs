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
    // The rows by hand are the few the derivation cannot give; the table is both.
    assert!(table().len() > 40_000, "{} rows", table().len());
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
    // 00785ad3 is inside the game's code, in the middle of a function (ShowOffNVSE.dll jumps
    // back there from a patch): no row, derived or by hand.
    let at = stub(&mut e, &mov_eax_call(0x0078_5ad3));
    assert_eq!(
        call_guest(&mut e, 0, at, &[]),
        Err(Stop::Missing("the game's function 0x00785ad3".into()))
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

/// A made-up DLL that does what lStewieAl's Tweaks does to `AddItem` (#1400): it writes its own
/// function over the word of the game's table that held the command's handler `005b4be0`, and
/// that function hands its eight stack words on to the game's own.
fn command_hook_dll(e: &mut Engine, slot: u32) -> usize {
    const GAME_F: u32 = 0x005b_4be0;
    crate::set_enabled(e, true);
    e.mem.set_u32(slot, GAME_F);
    let mut code = vec![
        0xb8, 1, 0, 0, 0, 0xc2, 12, 0, // DllMain: mov eax,1; ret 12
    ];
    // +8, the hook: push [esp+0x20] eight times (each push moves esp, so the same operand walks
    // the words down); mov eax, GAME_F; call eax; add esp, 0x20; ret
    for _ in 0..8 {
        code.extend_from_slice(&[0xff, 0x74, 0x24, 0x20]);
    }
    code.push(0xb8);
    code.extend_from_slice(&GAME_F.to_le_bytes());
    code.extend_from_slice(&[0xff, 0xd0, 0x83, 0xc4, 0x20, 0xc3]);
    // the install: call next; pop eax; sub eax, N (back to the hook); mov [slot], eax; ret
    let install = code.len() as u32;
    let back = (install + 5 - 8) as u8;
    code.extend_from_slice(&[0xe8, 0, 0, 0, 0, 0x58, 0x83, 0xe8, back, 0x89, 0x05]);
    code.extend_from_slice(&slot.to_le_bytes());
    code.push(0xc3);
    let i = crate::load(e, "hooks.dll", &crate::testdll::build_with_entry(&code)).expect("loads");
    let entry = crate::plugins_loaded(e)[i].base + 0x1000 + crate::testdll::ENTRY;
    // The test calls the install through a table of the plugin's own.
    let own = e.mem.alloc(0x10);
    e.mem.set_u32(own, entry + install);
    let helper = e.mem.alloc(0x10);
    e.mem.set_u32(helper, own);
    e.vcall(helper, 0, &[]);
    assert_eq!(e.mem.u32(slot), entry + 8, "the plugin hooked the slot");
    i
}

/// An engine with the game's data mapped where the hooked word lies.
fn game_engine() -> Engine {
    let mut e = Engine::new();
    e.map(0x0118_e000, 0x9000);
    nvse::table::install(&mut e);
    e
}

/// A word of the game's data, mapped by the test's engine.
const HANDLER_SLOT: u32 = 0x0118_f018;

/// nv-rs#1400: the game calls the function a plugin put in a script command's handler slot with
/// the eight words of `COMMAND_ARGS`. The handler is `cdecl`: with the first word in `ecx` (as
/// for a method) the plugin read its arguments one word off and handed the game's own handler a
/// null where the offset pointer goes.
#[test]
fn a_plugins_stand_in_for_a_cdecl_game_function_gets_every_word_on_the_stack() {
    let mut e = game_engine();
    let seen = double(
        &mut e,
        0x005b_4be0,
        Ret {
            eax: 1,
            ..Ret::default()
        },
    );
    let i = command_hook_dll(&mut e, HANDLER_SLOT);
    let words = [11, 12, 13, 14, 15, 16, 17, 18];
    let handler = e.mem.u32(HANDLER_SLOT);
    assert_eq!(e.call(handler, &words).eax, 1);
    assert_eq!(*seen.borrow(), vec![words.to_vec()]);
    assert_eq!(crate::plugins_loaded(&mut e)[i].failed, None);
}

/// nv-rs#1400, the rule: a game function that stops inside a plugin's call (here it reads
/// through the null pointer the plugin handed it) ends that plugin's call. The plugin is marked
/// failed with a line that names the function and the stop, its table words go back, the game's
/// call answers 0 and the game goes on: the next call of the slot runs the game's own function.
#[test]
fn a_game_function_that_stops_in_a_plugins_call_fails_the_plugin_and_not_the_game() {
    let mut e = game_engine();
    // The game's function reads through its last word, inside a callee of its own.
    e.register(0x005a_ccb0, |e, a| Ret {
        eax: e.mem.u32(a[0]),
        ..Ret::default()
    });
    e.register(0x005b_4be0, |e, a| {
        e.with_stack(0x10, |e, _| e.call(0x005a_ccb0, &[a[7]]))
    });
    let i = command_hook_dll(&mut e, HANDLER_SLOT);
    let handler = e.mem.u32(HANDLER_SLOT);
    let cell = e.mem.alloc(4);
    e.mem.set_u32(cell, 0x55);
    assert_eq!(e.call(handler, &[1, 2, 3, 4, 5, 6, 7, cell]).eax, 0x55);
    let locals = e.guest_stack_mark();
    // The null: the game's function stops, the plugin's call ends, the game's call answers 0.
    assert_eq!(e.call(handler, &[1, 2, 3, 4, 5, 6, 7, 0]).eax, 0);
    let failed = crate::plugins_loaded(&mut e)[i]
        .failed
        .clone()
        .expect("failed");
    assert!(
        failed.contains(
            "the game's function 0x005b4be0 it called stopped: read of unmapped memory at \
             00000000 (in 005accb0 < 005b4be0)"
        ),
        "{failed}"
    );
    assert!(e.call_stack.is_empty(), "{:x?}", e.call_stack);
    assert_eq!(
        e.guest_stack_mark(),
        locals,
        "the stop's locals are given back"
    );
    assert_eq!(
        e.mem.u32(HANDLER_SLOT),
        0x005b_4be0,
        "the slot holds the game's again"
    );
    assert_eq!(e.call(0x005b_4be0, &[1, 2, 3, 4, 5, 6, 7, cell]).eax, 0x55);
}

/// `AddItem`'s opcode: its record in the host's command table.
const ADD_ITEM: u32 = 0x1002;

/// nv-rs#1405: lStewieAl's Tweaks reaches `AddItem`'s record through xNVSE's command table
/// (`GetByOpcode`): the host's table, the copy of the game's records the game reads (built-ins'
/// data, not the executable's image). When the plugin fails, the handler word it wrote there must
/// hold the game's handler again, or every later `AddItem` reaches the failed plugin, which
/// answers 0 without running anything: the command did nothing for the rest of the start.
#[test]
fn a_failed_plugins_hook_in_the_command_table_gives_the_command_its_handler_back() {
    let mut e = game_engine();
    e.register(0x005a_ccb0, |e, a| Ret {
        eax: e.mem.u32(a[0]),
        ..Ret::default()
    });
    e.register(0x005b_4be0, |e, a| {
        e.with_stack(0x10, |e, _| e.call(0x005a_ccb0, &[a[7]]))
    });
    let record = nvse::table::record_of(&e, ADD_ITEM);
    assert!(record != 0, "AddItem has a record");
    let slot = record + 0x18;
    assert!(
        !crate::patches::in_image(slot, 4),
        "the table the game reads is the host's copy"
    );
    let i = command_hook_dll(&mut e, slot);
    let handler = e.mem.u32(slot);
    let cell = e.mem.alloc(4);
    e.mem.set_u32(cell, 0x55);
    assert_eq!(e.call(handler, &[1, 2, 3, 4, 5, 6, 7, cell]).eax, 0x55);
    // The game's handler stops in the plugin's call: the plugin fails.
    assert_eq!(e.call(handler, &[1, 2, 3, 4, 5, 6, 7, 0]).eax, 0);
    assert!(crate::plugins_loaded(&mut e)[i].failed.is_some());
    assert_eq!(
        e.mem.u32(slot),
        0x005b_4be0,
        "the record's handler is the game's again"
    );
    let now = e.mem.u32(slot);
    assert_eq!(
        e.call(now, &[1, 2, 3, 4, 5, 6, 7, cell]).eax,
        0x55,
        "the command runs the game's handler"
    );
}
