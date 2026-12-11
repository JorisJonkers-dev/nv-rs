// SPDX-License-Identifier: GPL-3.0-only
//! JohnnyGuitar NVSE's book commands: `GetBookFlags`, `SetBookFlags`, `GetBookSkill` and
//! `SetBookSkill`. Translated from JohnnyGuitar NVSE 5.28 (carxt/JohnnyGuitarNVSE at 6215c70,
//! LGPL-2.1; see `NOTICE`), `JG/functions/fn_book.cpp`, `provenance/06-books-regions-terminals-notes.md`.
//!
//! A book is a form of type `TESObjectBOOK` (`IS_ID`, type 25). Its data is two bytes at +0xC0:
//! the flags (bit 0 scroll, bit 1 can't take) and the skill it teaches as an index into the
//! skills (-1 for none; engine-fallout-forms `tesobjectbook.rs`). The skill is read through the
//! game's `TESObjectBOOK::GetTeaches` (`00514fd0`: the actor value, -1 for none) and written as
//! `SetTeaches` does (inlined in the plugin): the actor value turned into the skill index by
//! `ActorValue::ToArrayIndex(SKILL, value)` (`0066ec80`, `cdecl`). Every command answers 0 for a
//! form that is not a book; the setters answer 1 when they wrote.

use crate::commands::Cmd;
use crate::identity::OPCODE_BASE;
use crate::support::{console_number, is_id, kind, p};
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::{handled, CommandArgs};

const ONE_FORM: &[Param] = &[p("form", kind::ANY_FORM, false)];
const FORM_INT: &[Param] = &[p("form", kind::ANY_FORM, false), p("int", kind::INT, false)];

const fn cmd(offset: u32, name: &'static str, params: &'static [Param], execute: AbiFn) -> Cmd {
    Cmd {
        opcode: OPCODE_BASE + offset,
        name,
        short: "",
        params,
        execute,
        eval: None,
        needs_ref: false,
        returns: Returns::Default,
    }
}

/// The commands, in the order of their opcodes.
pub static COMMANDS: [Cmd; 4] = [
    cmd(0xc0, "GetBookFlags", ONE_FORM, get_book_flags),
    cmd(0xc1, "SetBookFlags", FORM_INT, set_book_flags),
    cmd(0xc2, "GetBookSkill", ONE_FORM, get_book_skill),
    cmd(0xc3, "SetBookSkill", FORM_INT, set_book_skill),
];

/// `FORM_TYPE::TESObjectBOOK`.
pub(crate) const TYPE_BOOK: u8 = 25;
/// `TESObjectBOOK::kData`: `ucFlags` and `eTeaches`.
pub(crate) const BOOK_FLAGS: u32 = 0xc0;
pub(crate) const BOOK_TEACHES: u32 = 0xc1;
/// `TESObjectBOOK::GetTeaches` (`thiscall`) and `ActorValue::ToArrayIndex` (`cdecl`).
pub(crate) const GET_TEACHES: u32 = 0x0051_4fd0;
pub(crate) const TO_ARRAY_INDEX: u32 = 0x0066_ec80;
/// `ActorValue::Section::SKILL` and `ActorValue::Index::COUNT`.
const SECTION_SKILL: u32 = 2;
const ACTOR_VALUE_COUNT: i32 = 77;

/// The book argument when it is a book, else 0 (the result stays 0).
fn book_arg(e: &mut Engine, a: &CommandArgs) -> (u32, Read) {
    a.set_result(e, 0.0);
    let read = Read::of(e, a);
    let book = if read.ok && is_id(e, read.form(0), TYPE_BOOK) {
        read.form(0)
    } else {
        0
    };
    (book, read)
}

fn get_book_flags(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (book, _) = book_arg(e, &a);
    if book != 0 {
        let flags = f64::from(e.mem.u8(book + BOOK_FLAGS));
        a.set_result(e, flags);
        console_number(e, "GetBookFlags >> %.f", flags);
    }
    handled(true)
}

/// The flags byte takes the integer's low byte.
fn set_book_flags(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (book, read) = book_arg(e, &a);
    if book != 0 {
        e.mem.set_u8(book + BOOK_FLAGS, read.int(1, 0) as u8);
        a.set_result(e, 1.0);
    }
    handled(true)
}

fn get_book_skill(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (book, _) = book_arg(e, &a);
    if book != 0 {
        let skill = f64::from(e.call(GET_TEACHES, &args![book]).i32());
        a.set_result(e, skill);
        console_number(e, "GetBookSkill >> %.f", skill);
    }
    handled(true)
}

/// `ScriptUtils::InRange`: an actor value above -1 and below the count; any other answers 0.
fn set_book_skill(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (book, read) = book_arg(e, &a);
    let value = read.int(1, u32::MAX) as i32;
    if book != 0 && value > -1 && value < ACTOR_VALUE_COUNT {
        let index = e
            .call(TO_ARRAY_INDEX, &args![SECTION_SKILL, value as u32])
            .u32() as u8;
        e.mem.set_u8(book + BOOK_TEACHES, index);
        a.set_result(e, 1.0);
    }
    handled(true)
}

#[cfg(test)]
#[path = "books_tests.rs"]
mod tests;
