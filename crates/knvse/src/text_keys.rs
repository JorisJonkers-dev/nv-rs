// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's commands that add, remove and replace a sequence's text keys.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `commands_animation.cpp`: the
//! commands `CreateCommands` builds for AddAnimTextKey, RemoveAnimTextKey and SetAnimTextKeys
//! (with `FindActiveAnimationForActor`'s point of view and `TESAnimGroup::Init`, `005f3a20`,
//! which parses the keys into the sequence's group); `nvse/nvse/NiNodes.h`:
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
pub const SET_ANIM_TEXT_KEYS: u32 = 0x392e;

/// `TESAnimGroup::Init(sequence, path)` (`005f3a20`, cdecl): a new group parsed from the
/// sequence's keys and name, 0 when the game refuses them.
pub(crate) const ANIM_GROUP_INIT: u32 = 0x005f_3a20;
/// The game's group infos (`g_animGroupInfos`, 0x24 bytes each, the name first).
const GROUP_INFOS: u32 = 0x0119_77d8;
const GROUP_INFO_SIZE: u32 = 0x24;
/// `NiControllerSequence +0x8`: its name (`NiFixedString`).
const SEQUENCE_NAME: u32 = 0x8;
/// `NiRefObject +0x4`: its reference count; the deleting destructor is virtual `+0`.
const REF_COUNT: u32 = 0x4;
/// `kNVSEParamType_String`, `_Array`, `_Number`.
const NV_STRING: u32 = 0x8004;
const NV_ARRAY: u32 = 0x8040;
const NV_NUMBER: u32 = 0x8001;
/// `POVSwitchState::POV1st`.
const POV_FIRST: i32 = 2;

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

/// A new key array of `keys` (each key's string made from its text), and its count.
fn make_keys(e: &mut Engine, keys: &[(f32, Vec<u8>)]) -> (u32, u32) {
    let count = keys.len() as u32;
    let items = alloc_keys(e, count);
    for (i, (time, text)) in keys.iter().enumerate() {
        let key = items + KEY_SIZE * i as u32;
        e.mem.set_f32(key, *time);
        let size = (text.len() as u32 + 4) & !3;
        e.with_stack(size, |e, at| {
            e.mem.write(at.addr(), text);
            e.mem.set_u8(at.addr() + text.len() as u32, 0);
            e.call(FIXED_STRING_CONSTRUCT, &args![key + 4, at.addr()]);
        });
    }
    (count, items)
}

/// A key array let go: each key's string, then its block (`NiFixedArray::DeleteAll`).
fn drop_keys(e: &mut Engine, count: u32, items: u32) {
    for i in 0..count {
        e.call(FIXED_STRING_DESTRUCT, &args![items + KEY_SIZE * i + 4]);
    }
    free_keys(e, items);
}

/// One reference more on an `NiRefObject`.
fn add_ref(e: &mut Engine, object: u32) {
    if object != 0 {
        let n = e.mem.u32(object + REF_COUNT);
        e.mem.set_u32(object + REF_COUNT, n + 1);
    }
}

/// One reference less; deleted at none.
fn release(e: &mut Engine, object: u32) {
    if object == 0 {
        return;
    }
    let n = e.mem.u32(object + REF_COUNT).saturating_sub(1);
    e.mem.set_u32(object + REF_COUNT, n);
    if n == 0 {
        e.vcall(object, 0, &args![1u32]);
    }
}

/// `FindActiveAnimationForActor(actor, path, pov)`: the player's first-person Animation when it
/// shows (no point of view asked) or first person is asked, else the process's; for the player
/// the other one when that has none.
fn for_actor_pov(e: &mut Engine, actor: u32, path: &[u8], pov: i32) -> u32 {
    use crate::playing::{by_path, first_person_animation, player_in_first_person};
    let player: u32 = e.global(crate::seam::PLAYER_SINGLETON);
    let is_player = actor == player;
    let animation =
        if is_player && ((pov == 0 && player_in_first_person(e, actor)) || pov == POV_FIRST) {
            first_person_animation(e, player)
        } else {
            crate::playing::process_animation(e, actor)
        };
    if animation == 0 {
        return 0;
    }
    let anim = by_path(e, animation, path);
    if anim != 0 || !is_player {
        return anim;
    }
    let other = if player_in_first_person(e, actor) {
        crate::playing::process_animation(e, player)
    } else {
        first_person_animation(e, player)
    };
    by_path(e, other, path)
}

/// The array's elements in key order.
fn elements(e: &Engine, array: u32) -> Option<Vec<nvse::vars::Data>> {
    use nvse::vars::Container;
    let a = nvse::vars::array(e, array)?;
    Some(match &a.elements {
        Container::Array(v) => v.iter().map(|x| x.data.clone()).collect(),
        Container::NumMap(v) => v.iter().map(|(_, x)| x.data.clone()).collect(),
        Container::StrMap(v) => v.iter().map(|(_, x)| x.data.clone()).collect(),
    })
}

/// `SetAnimTextKeys`' arguments evaluated, then the work: whether the keys were replaced.
fn set_keys(
    e: &mut Engine,
    ev: &nvse::expr::Eval,
    toks: &[nvse::expr::Tok],
    this_obj: u32,
) -> bool {
    use nvse::expr::Ty;
    use nvse::vars::Data;
    if toks.len() < 3
        || !ev.can_convert(e, &toks[0], Ty::String)
        || !ev.can_convert(e, &toks[1], Ty::Array)
        || !ev.can_convert(e, &toks[2], Ty::Array)
    {
        return false;
    }
    let path = ev.get_string(e, &toks[0]);
    let times = ev.get_array_id(e, &toks[1]);
    let values = ev.get_array_id(e, &toks[2]);
    let pov = toks.get(3).map_or(0, |t| ev.get_number(e, t) as i32);
    let (Some(times), Some(values)) = (elements(e, times), elements(e, values)) else {
        return false;
    };
    let lower = path.to_ascii_lowercase();
    let mut anim = if this_obj != 0 && crate::playing::is_actor(e, this_obj) {
        for_actor_pov(e, this_obj, &lower, pov)
    } else {
        crate::priorities::for_ref(e, this_obj, &lower)
    };
    if anim == 0 && this_obj != 0 && crate::playing::is_actor(e, this_obj) {
        anim = crate::loading::find_or_load_for_actor(e, this_obj, &lower, pov == POV_FIRST);
    }
    // "animation not found", "you can not call this function while the animation is playing",
    // "text key times and values arrays must be the same size" (kNVSE's error log).
    if anim == 0
        || e.mem.u32(anim + crate::playing::SEQUENCE_STATE) != crate::playing::STATE_INACTIVE
        || times.len() != values.len()
    {
        return false;
    }
    let data = e.mem.u32(anim + SEQUENCE_TEXT_KEYS);
    if data == 0 {
        return false;
    }
    let keys: Vec<(f32, Vec<u8>)> = times
        .iter()
        .zip(&values)
        .map(|(t, v)| {
            let time = if let Data::Number(n) = t {
                *n as f32
            } else {
                0.0
            };
            let text = if let Data::Str(s) = v {
                s.clone()
            } else {
                Vec::new()
            };
            (time, text)
        })
        .collect();
    let (new_count, new_items) = make_keys(e, &keys);
    let old_count = e.mem.u32(data + KEY_COUNT);
    let old_items = e.mem.u32(data + KEY_ITEMS);
    e.mem.set_u32(data + KEY_COUNT, new_count);
    e.mem.set_u32(data + KEY_ITEMS, new_items);
    let group_at = anim + crate::playing::SEQUENCE_ANIM_GROUP;
    let old_group = e.mem.u32(group_at);
    if old_group == 0 {
        drop_keys(e, old_count, old_items);
        return true;
    }
    // The game parses the keys again: the sequence named after its group, as the game first
    // names it, while `TESAnimGroup::Init` reads it.
    let id = u32::from(e.mem.u8(old_group + crate::playing::ANIM_GROUP_ID));
    let group_name = e.mem.u32(GROUP_INFOS + GROUP_INFO_SIZE * id);
    e.mem.set_u32(group_at, 0);
    let old_name = e.mem.u32(anim + SEQUENCE_NAME);
    e.call(
        FIXED_STRING_CONSTRUCT,
        &args![anim + SEQUENCE_NAME, group_name],
    );
    let mut c_path = path.clone();
    c_path.retain(|&b| b != 0);
    let size = (c_path.len() as u32 + 4) & !3;
    let group = e.with_stack(size, |e, at| {
        e.mem.write(at.addr(), &c_path);
        e.mem.set_u8(at.addr() + c_path.len() as u32, 0);
        e.call(ANIM_GROUP_INIT, &args![anim, at.addr()]).u32()
    });
    e.call(FIXED_STRING_DESTRUCT, &args![anim + SEQUENCE_NAME]);
    e.mem.set_u32(anim + SEQUENCE_NAME, old_name);
    if group == 0 {
        // "Game failed to parse text key data": the old keys and group back.
        drop_keys(e, new_count, new_items);
        e.mem.set_u32(data + KEY_COUNT, old_count);
        e.mem.set_u32(data + KEY_ITEMS, old_items);
        e.mem.set_u32(group_at, old_group);
        return false;
    }
    add_ref(e, group);
    e.mem.set_u32(group_at, group);
    release(e, old_group);
    drop_keys(e, old_count, old_items);
    true
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: SetAnimTextKeys.
/// `SetAnimTextKeys path times values [pov]` (expression arguments): the KF's keys (shared by
/// every clone of it) replaced by one key per time and text, while the sequence does not play;
/// a sequence of a group has the game parse them into a new group, and keeps its keys and group
/// when the game refuses them. What other modules read from the old keys (`TextKeys::Forget`,
/// `SpawnKeys`, `BlendCurves`) is not built, so nothing else is told.
fn set_anim_text_keys(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let mut ev = nvse::expr::Eval::new(e, &a);
    nvse::expr::with_evaluator(e, |e| {
        if let Some(toks) = ev.extract_args(e) {
            let done = set_keys(e, &ev, &toks, a.this_obj);
            a.set_result(e, f64::from(u8::from(done)));
        }
    });
    nvse::expr::report(e, &ev);
    handled(true)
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
const SET_PARAMS: &[Param] = &[
    p("anim path", NV_STRING, false),
    p("text key times", NV_ARRAY, false),
    p("text key values", NV_ARRAY, false),
    p("point of view", NV_NUMBER, true),
];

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
        Command {
            opcode: SET_ANIM_TEXT_KEYS,
            name: "SetAnimTextKeys",
            params: SET_PARAMS,
            execute: set_anim_text_keys,
            returns: Returns::Default,
        },
    ]
}

#[cfg(test)]
#[path = "text_keys_tests.rs"]
mod tests;
