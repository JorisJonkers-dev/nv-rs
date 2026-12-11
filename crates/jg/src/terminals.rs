// SPDX-License-Identifier: GPL-3.0-only
//! JohnnyGuitar NVSE's terminal commands: the menu items of a terminal and the terminal menu's
//! refresh. Translated from JohnnyGuitar NVSE 5.28 (carxt/JohnnyGuitarNVSE at 6215c70, LGPL-2.1;
//! see `NOTICE`), `JG/functions/fn_terminal.cpp`, `provenance/06-books-regions-terminals-notes.md`.
//!
//! A terminal is a form whose vtable is `BGSTerminal`'s (`IS_TYPE`). Its menu items are a
//! `BSSimpleList<TERMINAL_MENU_ITEM *>` at +0x98 (engine-fallout-forms `bgsterminal.rs`); an item
//! holds the entry text (+0) and the result text (+8, both `BSStringT`), the note it displays
//! (+0x6C), the submenu (+0x70) and its flags byte (+0x74). An item is asked for by its index from
//! the head (`GetAt`); a missing item, or a form that is not a terminal, answers 0 and changes
//! nothing.
//!
//! `AddTerminalMenuItem` makes an item as `BSMemory::create<TERMINAL_MENU_ITEM, 0x500960>` does
//! (0x78 bytes of the game's heap, the game's constructor `00500960`) and adds it with the game's
//! `BGSTerminal::AddMenuItem` (`00501170`). `RemoveTerminalMenuItem` empties the item's node
//! (`RemoveHead` on it) and runs the item's deleting destructor (`005010c0` with 1).
//! `RefreshTerminalMenu` (`rtm`) asks the open terminal menu (`ComputersMenu`, `011d9334`) to
//! display its terminal again (`DisplayTerminal(false)`, `007586e0`).

use crate::commands::Cmd;
use crate::identity::OPCODE_BASE;
use crate::notes::VTBL_NOTE;
use crate::support::{
    self, bs_string, console_number, form_id, is_type, kind, list, p, set_bs_string, set_string,
};
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::{handled, CommandArgs};

const ONE_FORM: &[Param] = &[p("form", kind::ANY_FORM, false)];
const FORM_INT: &[Param] = &[p("form", kind::ANY_FORM, false), p("int", kind::INT, false)];
const FORM_TWO_INTS: &[Param] = &[
    p("form", kind::ANY_FORM, false),
    p("int", kind::INT, false),
    p("int", kind::INT, false),
];
const FORM_TWO_INTS_STRING: &[Param] = &[
    p("form", kind::ANY_FORM, false),
    p("int", kind::INT, false),
    p("int", kind::INT, false),
    p("string", kind::STRING, false),
];
const FORM_INT_FORM: &[Param] = &[
    p("Form", kind::ANY_FORM, false),
    p("Integer", kind::INT, false),
    p("Form", kind::ANY_FORM, false),
];

const fn cmd(
    offset: u32,
    name: &'static str,
    short: &'static str,
    params: &'static [Param],
    execute: AbiFn,
    returns: Returns,
) -> Cmd {
    Cmd {
        opcode: OPCODE_BASE + offset,
        name,
        short,
        params,
        execute,
        eval: None,
        needs_ref: false,
        returns,
    }
}

const NUM: Returns = Returns::Default;

/// The commands, in the order of their opcodes.
pub static COMMANDS: [Cmd; 12] = [
    cmd(0x5b, "AddTerminalMenuItem", "", ONE_FORM, add_item, NUM),
    cmd(
        0x5c,
        "GetTerminalMenuItemText",
        "",
        FORM_TWO_INTS,
        get_text,
        Returns::String,
    ),
    cmd(
        0x5d,
        "SetTerminalMenuItemText",
        "",
        FORM_TWO_INTS_STRING,
        set_text,
        NUM,
    ),
    cmd(
        0x5e,
        "GetTerminalMenuItemNote",
        "",
        FORM_INT,
        get_note,
        Returns::Form,
    ),
    cmd(
        0x5f,
        "SetTerminalMenuItemNote",
        "",
        FORM_INT_FORM,
        set_note,
        NUM,
    ),
    cmd(
        0x60,
        "GetTerminalMenuItemSubmenu",
        "",
        FORM_INT,
        get_submenu,
        Returns::Form,
    ),
    cmd(
        0x61,
        "SetTerminalMenuItemSubmenu",
        "",
        FORM_INT_FORM,
        set_submenu,
        NUM,
    ),
    cmd(
        0x67,
        "GetTerminalMenuItemCount",
        "",
        ONE_FORM,
        get_count,
        NUM,
    ),
    cmd(
        0x6b,
        "RemoveTerminalMenuItem",
        "",
        FORM_INT,
        remove_item,
        NUM,
    ),
    cmd(
        0xb9,
        "GetTerminalMenuItemFlags",
        "",
        FORM_INT,
        get_flags,
        NUM,
    ),
    cmd(
        0xba,
        "SetTerminalMenuItemFlags",
        "",
        FORM_TWO_INTS,
        set_flags,
        NUM,
    ),
    cmd(0xc5, "RefreshTerminalMenu", "rtm", &[], refresh_menu, NUM),
];

/// `kVtbl_BGSTerminal`; `BGSTerminal::kMenuItems`.
pub(crate) const VTBL_TERMINAL: u32 = 0x0102_5914;
pub(crate) const MENU_ITEMS: u32 = 0x98;
/// `TERMINAL_MENU_ITEM`: the entry and result texts, the displayed note, the submenu, the flags.
pub(crate) const ITEM_SIZE: u32 = 0x78;
pub(crate) const ITEM_ENTRY_TEXT: u32 = 0;
pub(crate) const ITEM_RESULT_TEXT: u32 = 8;
pub(crate) const ITEM_NOTE: u32 = 0x6c;
pub(crate) const ITEM_SUBMENU: u32 = 0x70;
pub(crate) const ITEM_FLAGS: u32 = 0x74;
/// The item's constructor and deleting destructor (`thiscall`); `BGSTerminal::AddMenuItem`.
pub(crate) const ITEM_CONSTRUCT: u32 = 0x0050_0960;
pub(crate) const ITEM_DELETE: u32 = 0x0050_10c0;
pub(crate) const ADD_MENU_ITEM: u32 = 0x0050_1170;
/// `ComputersMenu::GetSingleton` (the pointer at `011d9334`) and `DisplayTerminal`.
pub(crate) const COMPUTERS_MENU: u32 = 0x011d_9334;
pub(crate) const DISPLAY_TERMINAL: u32 = 0x0075_86e0;

/// The terminal argument (index 0) when it is a terminal, else 0.
fn terminal_arg(e: &mut Engine, a: &CommandArgs) -> (u32, Read) {
    a.set_result(e, 0.0);
    let read = Read::of(e, a);
    let terminal = if read.ok && is_type(e, read.form(0), VTBL_TERMINAL) {
        read.form(0)
    } else {
        0
    };
    (terminal, read)
}

/// The item at `index` of the terminal's menu, 0 for none.
fn item_at(e: &Engine, terminal: u32, index: u32) -> u32 {
    let node = list::node_at(e, terminal + MENU_ITEMS, index);
    if node == 0 {
        0
    } else {
        e.mem.u32(node)
    }
}

fn add_item(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (terminal, _) = terminal_arg(e, &a);
    if terminal != 0 {
        let item = support::allocate(e, ITEM_SIZE);
        if item != 0 {
            e.call(ITEM_CONSTRUCT, &args![item]);
            e.call(ADD_MENU_ITEM, &args![terminal, item]);
            a.set_result(e, 1.0);
        }
    }
    handled(true)
}

/// Text type 1 is the entry text, 2 the result text; the string is assigned (empty when there is
/// no such item or type) whenever the terminal and a type above 0 were read.
fn get_text(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (terminal, read) = terminal_arg(e, &a);
    let text_type = read.int(1, 0);
    if terminal == 0 || text_type == 0 {
        return handled(true);
    }
    let item = item_at(e, terminal, read.int(2, 0));
    let text = match (item, text_type) {
        (0, _) => Vec::new(),
        (_, 1) => bs_string(e, item + ITEM_ENTRY_TEXT),
        (_, 2) => bs_string(e, item + ITEM_RESULT_TEXT),
        _ => Vec::new(),
    };
    set_string(e, &a, &text);
    handled(true)
}

fn set_text(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (terminal, read) = terminal_arg(e, &a);
    let text_type = read.int(1, 0);
    if terminal == 0 || text_type == 0 {
        return handled(true);
    }
    let item = item_at(e, terminal, read.int(2, 0));
    let at = match text_type {
        1 => ITEM_ENTRY_TEXT,
        2 => ITEM_RESULT_TEXT,
        _ => return handled(true),
    };
    if item != 0 {
        let text = nvse::commands::arg_in_buffer(e, &read, 3, 260, "SetTerminalMenuItemText");
        set_bs_string(e, item + at, &text);
        a.set_result(e, 1.0);
    }
    handled(true)
}

/// The id of the form the item's field at `at` points to, as a form result.
fn get_item_form(e: &mut Engine, w: &[u32], at: u32) -> Ret {
    let a = CommandArgs::new(w);
    let (terminal, read) = terminal_arg(e, &a);
    if terminal != 0 {
        let item = item_at(e, terminal, read.int(1, 0));
        if item != 0 {
            let form = e.mem.u32(item + at);
            if form != 0 {
                let id = form_id(e, form);
                a.set_form_result(e, id);
            }
        }
    }
    handled(true)
}

/// The item's field at `at` set to the third argument when its vtable is `vtable`.
fn set_item_form(e: &mut Engine, w: &[u32], at: u32, vtable: u32) -> Ret {
    let a = CommandArgs::new(w);
    let (terminal, read) = terminal_arg(e, &a);
    let form = read.form(2);
    if terminal != 0 && is_type(e, form, vtable) {
        let item = item_at(e, terminal, read.int(1, 0));
        if item != 0 {
            e.mem.set_u32(item + at, form);
            a.set_result(e, 1.0);
        }
    }
    handled(true)
}

fn get_note(e: &mut Engine, w: &[u32]) -> Ret {
    get_item_form(e, w, ITEM_NOTE)
}

fn set_note(e: &mut Engine, w: &[u32]) -> Ret {
    set_item_form(e, w, ITEM_NOTE, VTBL_NOTE)
}

fn get_submenu(e: &mut Engine, w: &[u32]) -> Ret {
    get_item_form(e, w, ITEM_SUBMENU)
}

fn set_submenu(e: &mut Engine, w: &[u32]) -> Ret {
    set_item_form(e, w, ITEM_SUBMENU, VTBL_TERMINAL)
}

/// `ItemsInList`: the nodes holding an item.
fn get_count(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (terminal, _) = terminal_arg(e, &a);
    if terminal != 0 {
        let count = f64::from(list::count(e, terminal + MENU_ITEMS));
        a.set_result(e, count);
        console_number(e, "GetTerminalMenuItemCount >> %.f", count);
    }
    handled(true)
}

fn remove_item(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (terminal, read) = terminal_arg(e, &a);
    if terminal != 0 {
        let node = list::node_at(e, terminal + MENU_ITEMS, read.int(1, 0));
        let item = if node == 0 { 0 } else { e.mem.u32(node) };
        if item != 0 {
            list::remove_head(e, node);
            e.call(ITEM_DELETE, &args![item, 1u32]);
            a.set_result(e, 1.0);
        }
    }
    handled(true)
}

fn get_flags(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (terminal, read) = terminal_arg(e, &a);
    if terminal != 0 {
        let entry = read.int(1, 0);
        let item = item_at(e, terminal, entry);
        if item != 0 {
            let flags = f64::from(e.mem.u8(item + ITEM_FLAGS));
            a.set_result(e, flags);
            if nvse::commands::is_console_mode(e) {
                let [lo, hi] = nvse::commands::double_words(flags);
                nvse::commands::console_print(
                    e,
                    "GetTerminalMenuItemFlags %d >> %.f",
                    &[entry, lo, hi],
                );
            }
        }
    }
    handled(true)
}

/// The flags byte takes the integer's low byte.
fn set_flags(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (terminal, read) = terminal_arg(e, &a);
    if terminal != 0 {
        let item = item_at(e, terminal, read.int(1, 0));
        if item != 0 {
            e.mem.set_u8(item + ITEM_FLAGS, read.int(2, 0) as u8);
            a.set_result(e, 1.0);
        }
    }
    handled(true)
}

fn refresh_menu(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let menu = e.mem.u32(COMPUTERS_MENU);
    if menu != 0 {
        e.call(DISPLAY_TERMINAL, &args![menu, 0u32]);
        a.set_result(e, 1.0);
    }
    handled(true)
}

#[cfg(test)]
#[path = "terminals_tests.rs"]
mod tests;
