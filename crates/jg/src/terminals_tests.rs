// SPDX-License-Identifier: GPL-3.0-only
//! The terminal commands through their records, on a terminal with two menu items, a second
//! terminal (the submenu), a note, and stand-ins for the game's string `Set`, the item's
//! constructor, destructor and `AddMenuItem`, and the terminal menu's `DisplayTerminal`.

use super::*;
use crate::test_support::{
    call, eax, engine_with_heap, form, form_result, n, node, r, s, set_script_ref, string_result,
    FREED,
};
use fork_catalogue::{covers, ids};

const ADD: u32 = 0x315b;
const GET_TEXT: u32 = 0x315c;
const SET_TEXT: u32 = 0x315d;
const GET_NOTE: u32 = 0x315e;
const SET_NOTE: u32 = 0x315f;
const GET_SUBMENU: u32 = 0x3160;
const SET_SUBMENU: u32 = 0x3161;
const COUNT: u32 = 0x3167;
const REMOVE: u32 = 0x316b;
const GET_FLAGS: u32 = 0x31b9;
const SET_FLAGS: u32 = 0x31ba;
const REFRESH: u32 = 0x31c5;

const TERMINAL: u32 = 0x0300_4000;
const SUBMENU: u32 = 0x0300_4100;
const NOTE: u32 = 0x0300_4200;
const ITEM_A: u32 = 0x0300_4300;
const ITEM_B: u32 = 0x0300_4400;
const NODE_2: u32 = 0x0300_4500;
const TEXTS: u32 = 0x0300_4600;
const MENU: u32 = 0x0300_4800;

/// The string `Set` stand-in: the text copied to `TEXTS + (string & 0xff) * 4`, its address and
/// length stored in the string.
fn string_set(e: &mut Engine, a: &[u32]) -> Ret {
    let text = nvse::table::guest_text(e, a[1]);
    let at = TEXTS + (a[0] & 0xff) * 4;
    e.mem.write(at, &text);
    e.mem.set_u8(at + text.len() as u32, 0);
    e.mem.set_u32(a[0], at);
    e.mem.set_u16(a[0] + 4, text.len() as u16);
    eax(1)
}

fn setup() -> Engine {
    let mut e = engine_with_heap();
    form(&mut e, TERMINAL, VTBL_TERMINAL, 23, 0x0001_0001);
    form(&mut e, SUBMENU, VTBL_TERMINAL, 23, 0x0001_0002);
    form(&mut e, NOTE, VTBL_NOTE, 49, 0x0001_0003);
    node(&mut e, TERMINAL + MENU_ITEMS, ITEM_A, NODE_2);
    node(&mut e, NODE_2, ITEM_B, 0);
    e.mem.set_u8(ITEM_A + ITEM_FLAGS, 4);
    e.mem.set_u32(ITEM_B + ITEM_SUBMENU, SUBMENU);
    e.mem.set_u32(ITEM_B + ITEM_NOTE, NOTE);
    e.register(0x0040_37f0, string_set);
    e.register(ITEM_CONSTRUCT, |e, a| {
        e.mem.set_u8(a[0] + ITEM_FLAGS, 0x80);
        eax(a[0])
    });
    e.register(ADD_MENU_ITEM, |e, a| {
        crate::support::list::add_tail(e, a[0] + MENU_ITEMS, a[1]);
        eax(0)
    });
    e.register(ITEM_DELETE, |e, a| {
        assert_eq!(a[1], 1, "the deleting destructor");
        e.mem.set_u32(FREED + 8, a[0]);
        eax(a[0])
    });
    e.register(DISPLAY_TERMINAL, |e, a| {
        assert_eq!(a[1], 0, "not added to the stack");
        e.mem.set_u32(MENU + 0x10, 1);
        eax(0)
    });
    set_script_ref(&mut e, 1, TERMINAL);
    set_script_ref(&mut e, 2, SUBMENU);
    set_script_ref(&mut e, 3, NOTE);
    e
}

fn run(e: &mut Engine, opcode: u32, args: &[Vec<u8>]) -> f64 {
    let (ok, v) = call(e, opcode, 0, args);
    assert_eq!(ok, 1);
    v
}

fn text(e: &mut Engine, kind: i32, entry: i32) -> String {
    let id = run(e, GET_TEXT, &[r(1), n(kind), n(entry)]);
    string_result(e, id)
}

#[test]
fn records_sit_at_their_opcodes() {
    let opcodes: Vec<u32> = COMMANDS.iter().map(|c| c.opcode).collect();
    assert_eq!(
        opcodes,
        [
            ADD,
            GET_TEXT,
            SET_TEXT,
            GET_NOTE,
            SET_NOTE,
            GET_SUBMENU,
            SET_SUBMENU,
            COUNT,
            REMOVE,
            GET_FLAGS,
            SET_FLAGS,
            REFRESH
        ]
    );
    assert_eq!(COMMANDS[11].short, "rtm");
}

#[test]
fn texts_are_set_and_read_by_type() {
    covers(&[
        ids::extenders::johnnyguitar::GETTERMINALMENUITEMTEXT,
        ids::extenders::johnnyguitar::SETTERMINALMENUITEMTEXT,
    ]);
    let mut e = setup();
    assert_eq!(text(&mut e, 1, 0), "", "no text yet");
    assert_eq!(
        run(&mut e, SET_TEXT, &[r(1), n(1), n(0), s("Open door")]),
        1.0
    );
    assert_eq!(
        run(&mut e, SET_TEXT, &[r(1), n(2), n(0), s("Opening.")]),
        1.0
    );
    assert_eq!(text(&mut e, 1, 0), "Open door");
    assert_eq!(text(&mut e, 2, 0), "Opening.");
    assert_eq!(text(&mut e, 3, 0), "", "another type");
    assert_eq!(text(&mut e, 1, 5), "", "no such item");
    assert_eq!(run(&mut e, SET_TEXT, &[r(1), n(3), n(0), s("x")]), 0.0);
    assert_eq!(run(&mut e, SET_TEXT, &[r(1), n(0), n(0), s("x")]), 0.0);
    assert_eq!(run(&mut e, SET_TEXT, &[r(1), n(1), n(5), s("x")]), 0.0);
    assert_eq!(
        run(&mut e, GET_TEXT, &[r(3), n(1), n(0)]),
        0.0,
        "not a terminal"
    );
}

#[test]
fn note_and_submenu_are_read_and_set() {
    covers(&[
        ids::extenders::johnnyguitar::GETTERMINALMENUITEMNOTE,
        ids::extenders::johnnyguitar::SETTERMINALMENUITEMNOTE,
        ids::extenders::johnnyguitar::GETTERMINALMENUITEMSUBMENU,
        ids::extenders::johnnyguitar::SETTERMINALMENUITEMSUBMENU,
    ]);
    let mut e = setup();
    assert_eq!(form_result(run(&mut e, GET_NOTE, &[r(1), n(1)])), 0x10003);
    assert_eq!(
        form_result(run(&mut e, GET_SUBMENU, &[r(1), n(1)])),
        0x10002
    );
    assert_eq!(run(&mut e, GET_NOTE, &[r(1), n(0)]), 0.0);
    assert_eq!(run(&mut e, SET_NOTE, &[r(1), n(0), r(3)]), 1.0);
    assert_eq!(e.mem.u32(ITEM_A + ITEM_NOTE), NOTE);
    assert_eq!(run(&mut e, SET_SUBMENU, &[r(1), n(0), r(2)]), 1.0);
    assert_eq!(e.mem.u32(ITEM_A + ITEM_SUBMENU), SUBMENU);
    assert_eq!(
        run(&mut e, SET_NOTE, &[r(1), n(0), r(2)]),
        0.0,
        "not a note"
    );
    assert_eq!(
        run(&mut e, SET_SUBMENU, &[r(1), n(0), r(3)]),
        0.0,
        "not a terminal"
    );
    assert_eq!(
        run(&mut e, SET_NOTE, &[r(1), n(4), r(3)]),
        0.0,
        "no such item"
    );
}

#[test]
fn flags_are_read_and_set() {
    covers(&[
        ids::extenders::johnnyguitar::GETTERMINALMENUITEMFLAGS,
        ids::extenders::johnnyguitar::SETTERMINALMENUITEMFLAGS,
    ]);
    let mut e = setup();
    assert_eq!(run(&mut e, GET_FLAGS, &[r(1), n(0)]), 4.0);
    assert_eq!(run(&mut e, SET_FLAGS, &[r(1), n(1), n(0x103)]), 1.0);
    assert_eq!(run(&mut e, GET_FLAGS, &[r(1), n(1)]), 3.0);
    assert_eq!(run(&mut e, SET_FLAGS, &[r(1), n(2), n(1)]), 0.0);
    assert_eq!(run(&mut e, GET_FLAGS, &[r(2), n(0)]), 0.0, "an empty menu");
}

#[test]
fn items_are_counted_added_and_removed() {
    covers(&[
        ids::extenders::johnnyguitar::GETTERMINALMENUITEMCOUNT,
        ids::extenders::johnnyguitar::ADDTERMINALMENUITEM,
        ids::extenders::johnnyguitar::REMOVETERMINALMENUITEM,
    ]);
    let mut e = setup();
    assert_eq!(run(&mut e, COUNT, &[r(1)]), 2.0);
    assert_eq!(run(&mut e, ADD, &[r(1)]), 1.0);
    assert_eq!(run(&mut e, COUNT, &[r(1)]), 3.0);
    assert_eq!(run(&mut e, GET_FLAGS, &[r(1), n(2)]), 128.0, "constructed");
    assert_eq!(run(&mut e, REMOVE, &[r(1), n(0)]), 1.0);
    assert_eq!(e.mem.u32(FREED + 8), ITEM_A, "the item deleted");
    assert_eq!(
        e.mem.u32(TERMINAL + MENU_ITEMS),
        ITEM_B,
        "the next item moved up"
    );
    assert_eq!(run(&mut e, COUNT, &[r(1)]), 2.0);
    assert_eq!(run(&mut e, REMOVE, &[r(1), n(7)]), 0.0);
    assert_eq!(run(&mut e, ADD, &[r(3)]), 0.0, "not a terminal");
    assert_eq!(run(&mut e, COUNT, &[r(3)]), 0.0);
}

#[test]
fn refresh_needs_the_open_terminal_menu() {
    covers(&[ids::extenders::johnnyguitar::REFRESHTERMINALMENU]);
    let mut e = setup();
    assert_eq!(run(&mut e, REFRESH, &[]), 0.0, "no menu");
    e.mem.set_u32(COMPUTERS_MENU, MENU);
    assert_eq!(run(&mut e, REFRESH, &[]), 1.0);
    assert_eq!(e.mem.u32(MENU + 0x10), 1);
}
