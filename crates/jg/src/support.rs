// SPDX-License-Identifier: GPL-3.0-only
//! What the groups translated from the plugin's source share: its parameter types, the checks its
//! commands make of a form, the game's `BSSimpleList` as JohnnyGuitar's headers implement it
//! (`JG/internal/Game/Bethesda/BSSimpleList.inl`), and the results it hands xNVSE (a form id, a
//! string, an array). Translated from JohnnyGuitar NVSE 5.28 (carxt/JohnnyGuitarNVSE at 6215c70,
//! LGPL-2.1; see `NOTICE`).

use engine_core::prelude::*;
use nvse::commands::string::assign_to_string_var;
use nvse::table::Param;
use nvse::vars::{self, Key, Value, KEY_NUMBER};
use nvse::CommandArgs;

/// xNVSE's parameter types (`ParamType`, nvse/CommandTable.h of the plugin's copy).
pub mod kind {
    pub const STRING: u32 = 0x00;
    pub const INT: u32 = 0x01;
    pub const FLOAT: u32 = 0x02;
    pub const GLOBAL: u32 = 0x13;
    pub const WEATHER_ID: u32 = 0x21;
    pub const ANY_FORM: u32 = 0x3d;
}

/// One parameter as the plugin declares it.
pub const fn p(name: &'static str, kind: u32, optional: bool) -> Param {
    Param {
        name,
        kind,
        optional,
    }
}

/// `TESForm::typeID` (+4) and `refID` (+0xC).
pub const FORM_TYPE: u32 = 4;
pub const FORM_ID: u32 = 0xc;

/// `IS_ID(form, type)` (JG's `TESForm.hpp`): the form's type byte.
pub fn is_id(e: &Engine, form: u32, kind: u8) -> bool {
    form != 0 && e.mem.u8(form + FORM_TYPE) == kind
}

/// `IS_TYPE(form, type)` (the plugin's `nvse/GameForms.h`): the form's vtable is exactly the
/// class's (`kVtbl_*`), so a subclass does not pass. A missing form does not pass either (the
/// plugin reads through it; the port answers as for a wrong form instead of stopping).
pub fn is_type(e: &Engine, form: u32, vtable: u32) -> bool {
    form != 0 && e.mem.u32(form) == vtable
}

/// The form's id, 0 for none.
pub fn form_id(e: &Engine, form: u32) -> u32 {
    if form == 0 {
        0
    } else {
        e.mem.u32(form + FORM_ID)
    }
}

/// The game's heap (`00401000` allocate, `00401030` free; `cdecl`), which `new` and `delete` of
/// the plugin's list nodes and `BSMemory::malloc` reach.
pub const ALLOCATE: u32 = 0x0040_1000;
pub const FREE: u32 = 0x0040_1030;

pub fn allocate(e: &mut Engine, size: u32) -> u32 {
    e.call(ALLOCATE, &args![size]).u32()
}

/// A `BSSimpleList<T *>` node: `m_item` (+0) and `m_pkNext` (+4). The list is its head node.
pub mod list {
    use super::*;

    const NEXT: u32 = 4;
    /// A walk stops after this many nodes: no list of the game holds more, and a broken one ends.
    const MAX_NODES: usize = 0x10_0000;

    /// `IsEmpty` (`008256d0`): no next node and no item.
    pub fn is_empty(e: &Engine, node: u32) -> bool {
        e.mem.u32(node + NEXT) == 0 && e.mem.u32(node) == 0
    }

    /// The nodes from `head` on.
    pub fn nodes(e: &Engine, head: u32) -> Vec<u32> {
        let mut out = Vec::new();
        let mut node = head;
        while node != 0 && out.len() < MAX_NODES {
            out.push(node);
            node = e.mem.u32(node + NEXT);
        }
        out
    }

    /// The items of the list as the plugin's loops read them (`while (iter && !iter->IsEmpty())`),
    /// a null item included where a node holds one.
    pub fn items(e: &Engine, head: u32) -> Vec<u32> {
        let mut out = Vec::new();
        for node in nodes(e, head) {
            if is_empty(e, node) {
                break;
            }
            out.push(e.mem.u32(node));
        }
        out
    }

    /// `GetAt(index)`: the node `index` steps from the head, 0 past the end.
    pub fn node_at(e: &Engine, head: u32, index: u32) -> u32 {
        nodes(e, head).get(index as usize).copied().unwrap_or(0)
    }

    /// `ItemsInList` (`005ae380`): the nodes holding an item.
    pub fn count(e: &Engine, head: u32) -> u32 {
        nodes(e, head)
            .into_iter()
            .filter(|&n| e.mem.u32(n) != 0)
            .count() as u32
    }

    /// A new node of the game's heap holding `item`.
    fn new_node(e: &mut Engine, item: u32, next: u32) -> u32 {
        let node = allocate(e, 8);
        e.mem.set_u32(node, item);
        e.mem.set_u32(node + NEXT, next);
        node
    }

    /// `AddHead` (`00631540`): a null item adds nothing; the head's item moves to a new second
    /// node when it holds one.
    pub fn add_head(e: &mut Engine, head: u32, item: u32) {
        if item == 0 {
            return;
        }
        let first = e.mem.u32(head);
        if first != 0 {
            let next = e.mem.u32(head + NEXT);
            let node = new_node(e, first, next);
            e.mem.set_u32(head + NEXT, node);
        }
        e.mem.set_u32(head, item);
    }

    /// `AddTail`: a null item adds nothing; the tail takes it when empty, else a new node does.
    pub fn add_tail(e: &mut Engine, head: u32, item: u32) {
        if item == 0 {
            return;
        }
        let tail = *nodes(e, head).last().unwrap_or(&head);
        if e.mem.u32(tail) != 0 {
            let node = new_node(e, item, 0);
            e.mem.set_u32(tail + NEXT, node);
        } else {
            e.mem.set_u32(tail, item);
        }
    }

    /// `RemoveHead` (`00b99730`) on `node`: the next node's item and link move into it and the
    /// next node is freed; without one the item is cleared.
    pub fn remove_head(e: &mut Engine, node: u32) {
        let next = e.mem.u32(node + NEXT);
        if next != 0 {
            e.mem.set_u32(node + NEXT, e.mem.u32(next + NEXT));
            e.mem.set_u32(node, e.mem.u32(next));
            e.mem.set_u32(next + NEXT, 0);
            e.call(FREE, &args![next]);
        } else {
            e.mem.set_u32(node, 0);
        }
    }

    /// `Remove` (`00905330`): the first node holding `item` taken out; nothing for a null item or
    /// an empty list.
    pub fn remove(e: &mut Engine, head: u32, item: u32) {
        if item == 0 || is_empty(e, head) {
            return;
        }
        let all = nodes(e, head);
        let Some(at) = all.iter().position(|&n| e.mem.u32(n) == item) else {
            return;
        };
        if at == 0 {
            remove_head(e, head);
        } else {
            let (prev, node) = (all[at - 1], all[at]);
            e.mem.set_u32(prev + NEXT, e.mem.u32(node + NEXT));
            e.mem.set_u32(node + NEXT, 0);
            e.call(FREE, &args![node]);
        }
    }
}

/// `g_strInterface->Assign`: the command's string result (a null text is the empty string).
pub fn set_string(e: &mut Engine, a: &CommandArgs, text: &[u8]) {
    assign_to_string_var(e, a, text);
}

/// The C string at `at` (empty for 0).
pub fn c_text(e: &Engine, at: u32) -> Vec<u8> {
    if at == 0 {
        Vec::new()
    } else {
        nvse::table::guest_text(e, at)
    }
}

/// `CreateArray(nullptr, 0, scriptObj)`, `AppendElement` of each form and
/// `AssignCommandResult`: an array of the calling script's mod holding `forms` (their ids), its
/// id the result.
pub fn set_form_array(e: &mut Engine, a: &CommandArgs, forms: &[u32]) {
    let ids: Vec<Value> = forms.iter().map(|&f| Value::Form(form_id(e, f))).collect();
    set_array(e, a, ids);
}

/// An array of numbers as [`set_form_array`] makes one of forms.
pub fn set_number_array(e: &mut Engine, a: &CommandArgs, numbers: &[f64]) {
    let values = numbers.iter().map(|&v| Value::Number(v)).collect();
    set_array(e, a, values);
}

fn set_array(e: &mut Engine, a: &CommandArgs, values: Vec<Value>) {
    let modi = vars::script_mod_index(e, a.script);
    let id = vars::create_array(e, KEY_NUMBER, true, modi);
    for (i, v) in values.into_iter().enumerate() {
        vars::set_element(e, id, &Key::Number(i as f64), v);
    }
    a.set_result(e, f64::from(id));
}

/// `BSStringT<char>::Set` (`004037f0`, `thiscall`: the text and a length, 0 for its own).
const STRING_SET: u32 = 0x0040_37f0;

/// The game's string at `at` set to `text`, through the game's own `Set`.
pub fn set_bs_string(e: &mut Engine, at: u32, text: &[u8]) {
    let size = (text.len() as u32 + 1).next_multiple_of(4);
    e.with_stack(size, |e, buffer| {
        e.mem.write(buffer.addr(), text);
        e.mem.set_u8(buffer.addr() + text.len() as u32, 0);
        e.call(STRING_SET, &args![at, buffer.addr(), 0u32]);
    });
}

/// A `BSStringT<char>`'s text (`pString` at +0; empty for none).
pub fn bs_string(e: &Engine, at: u32) -> Vec<u8> {
    c_text(e, e.mem.u32(at))
}

/// `Script::GetConsoleOuput` and `Interface::PrintLine(format, value)`: in console mode the
/// console prints the line with one double.
pub fn console_number(e: &mut Engine, format: &str, value: f64) {
    if nvse::commands::is_console_mode(e) {
        nvse::commands::console_print(e, format, &nvse::commands::double_words(value));
    }
}

#[cfg(test)]
#[path = "support_tests.rs"]
mod tests;
