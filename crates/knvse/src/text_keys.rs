// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's commands that add and remove a sequence's text keys.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `commands_animation.cpp`: the
//! commands `CreateCommands` builds for AddAnimTextKey and RemoveAnimTextKey; `nvse/nvse/NiNodes.h`:
//! `NiTextKeyExtraData::AddKey` and `RemoveKey`, `NiFixedArray` (its assignment and
//! `DeleteAll`); `nvse/nvse/Utilities.h`: `GameHeapAllocArray` and `GameHeapFreeArray` (a count
//! word before the items, on the game's heap). Their opcodes are the builder's: `0x3929` plus the
//! command's place in `CreateCommands`.
//!
//! A key array is replaced, never grown in place: a new block holds the keys that stay (their
//! `NiFixedString`s move over with their references), the old block is freed, a key that leaves
//! lets its string go (`004381b0`) and a new key's string is made from its text (`00438170`).

use crate::commands::{p, Command, FLOAT, INT, STRING};
use crate::playing::{FIXED_STRING_CONSTRUCT, FIXED_STRING_DESTRUCT, SEQUENCE_TEXT_KEYS};
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::{handled, CommandArgs};

/// The opcodes (`0x3929` plus the place in `CreateCommands`).
pub const ADD_ANIM_TEXT_KEY: u32 = 0x3941;
pub const REMOVE_ANIM_TEXT_KEY: u32 = 0x3942;

/// `NiTextKeyExtraData`: `+0xc` the key count, `+0x10` the keys (`NiTextKey`, 8 bytes: the time,
/// the `NiFixedString`).
pub(crate) const KEY_COUNT: u32 = 0xc;
pub(crate) const KEY_ITEMS: u32 = 0x10;
pub(crate) const KEY_SIZE: u32 = 8;
/// The game's heap and its allocate and free (`00aa3e40`, `00aa4060`, thiscall), what kNVSE's
/// `GameHeapAlloc` and `GameHeapFree` call.
pub(crate) const GAME_HEAP: u32 = 0x011f_6238;
pub(crate) const HEAP_ALLOCATE: u32 = 0x00aa_3e40;
pub(crate) const HEAP_FREE: u32 = 0x00aa_4060;
/// The longest text kNVSE's buffers take (`char[0x400]`, with the terminator).
const TEXT_MAX: usize = 0x3ff;

/// `GameHeapAllocArray<NiTextKey>(count)`: zeroed items after a count word.
fn alloc_keys(e: &mut Engine, count: u32) -> u32 {
    let size = KEY_SIZE * count + 4;
    let block = e.call(HEAP_ALLOCATE, &args![GAME_HEAP, size]).u32();
    for i in (0..size).step_by(4) {
        e.mem.set_u32(block + i, 0);
    }
    e.mem.set_u32(block, count);
    block + 4
}

/// `GameHeapFreeArray`: the block before the items, none for none.
fn free_keys(e: &mut Engine, items: u32) {
    if items != 0 {
        e.call(HEAP_FREE, &args![GAME_HEAP, items - 4]);
    }
}

/// The data's keys replaced by its keys from `from` on, plus one new key (`text` at `time`)
/// when given; the keys before `from` let their strings go.
fn replace_keys(e: &mut Engine, data: u32, from: u32, add: Option<(&[u8], f32)>) {
    let count = e.mem.u32(data + KEY_COUNT);
    let old = e.mem.u32(data + KEY_ITEMS);
    let kept = count - from;
    let new_count = kept + u32::from(add.is_some());
    let new = alloc_keys(e, new_count);
    for i in 0..from {
        e.call(FIXED_STRING_DESTRUCT, &args![old + KEY_SIZE * i + 4]);
    }
    for i in 0..kept {
        let (src, dst) = (old + KEY_SIZE * (from + i), new + KEY_SIZE * i);
        e.mem.set_u32(dst, e.mem.u32(src));
        e.mem.set_u32(dst + 4, e.mem.u32(src + 4));
    }
    if let Some((text, time)) = add {
        let key = new + KEY_SIZE * kept;
        e.mem.set_f32(key, time);
        let size = (text.len() as u32 + 4) & !3;
        e.with_stack(size, |e, at| {
            e.mem.write(at.addr(), text);
            e.mem.set_u8(at.addr() + text.len() as u32, 0);
            e.call(FIXED_STRING_CONSTRUCT, &args![key + 4, at.addr()]);
        });
    }
    free_keys(e, old);
    e.mem.set_u32(data + KEY_COUNT, new_count);
    e.mem.set_u32(data + KEY_ITEMS, new);
}

/// `NiTextKeyExtraData::AddKey(name, time)`: the keys with one more at the end.
pub(crate) fn add_key(e: &mut Engine, data: u32, text: &[u8], time: f32) {
    replace_keys(e, data, 0, Some((text, time)));
}

/// `NiTextKeyExtraData::RemoveKey(index)`: false past the last key; else the keys become those
/// from `index` on (kNVSE drops the first `index` keys: `std::views::drop(index)`).
pub(crate) fn remove_key(e: &mut Engine, data: u32, index: u32) -> bool {
    if index >= e.mem.u32(data + KEY_COUNT) {
        return false;
    }
    replace_keys(e, data, index, None);
    true
}

/// The text keys of the sequence of `path` the reference plays (`FindActiveAnimationForRef`), 0
/// for no sequence or no keys.
fn keys_of(e: &mut Engine, reference: u32, path: &[u8]) -> u32 {
    let anim = crate::priorities::for_ref(e, reference, &path.to_ascii_lowercase());
    if anim == 0 {
        0
    } else {
        e.mem.u32(anim + SEQUENCE_TEXT_KEYS)
    }
}

fn clipped(mut text: Vec<u8>) -> Vec<u8> {
    text.truncate(TEXT_MAX);
    text
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: AddAnimTextKey.
/// `AddAnimTextKey path time text`: a key `text` at `time` added after the sequence's keys; 1,
/// or 0 without a sequence or keys.
fn add_anim_text_key(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok {
        return handled(true);
    }
    let path = clipped(read.text(0));
    let time = read.float(1, 0.0);
    let text = clipped(read.text(2));
    let data = keys_of(e, a.this_obj, &path);
    if data == 0 {
        return handled(true);
    }
    add_key(e, data, &text, time);
    a.set_result(e, 1.0);
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: RemoveAnimTextKey.
/// `RemoveAnimTextKey path index`: `RemoveKey(index)`'s answer, 0 without a sequence or keys.
fn remove_anim_text_key(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok {
        return handled(true);
    }
    let path = clipped(read.text(0));
    let index = read.int(1, 0);
    let data = keys_of(e, a.this_obj, &path);
    if data == 0 {
        return handled(true);
    }
    let removed = remove_key(e, data, index);
    a.set_result(e, f64::from(u8::from(removed)));
    handled(true)
}

const ADD_PARAMS: &[Param] = &[
    p("sAnimPath", STRING, false),
    p("fTime", FLOAT, false),
    p("sTextKey", STRING, false),
];
const REMOVE_PARAMS: &[Param] = &[p("sAnimPath", STRING, false), p("iIndex", INT, false)];

/// The commands of this file, for the table.
pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            opcode: ADD_ANIM_TEXT_KEY,
            name: "AddAnimTextKey",
            params: ADD_PARAMS,
            execute: add_anim_text_key,
            returns: Returns::Default,
        },
        Command {
            opcode: REMOVE_ANIM_TEXT_KEY,
            name: "RemoveAnimTextKey",
            params: REMOVE_PARAMS,
            execute: remove_anim_text_key,
            returns: Returns::Default,
        },
    ]
}

#[cfg(test)]
#[path = "text_keys_tests.rs"]
mod tests;
