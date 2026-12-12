// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's commands that load an animation for an actor and change the loaded sequence.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `commands_animation.cpp`: the
//! three `FindOrLoadAnim` overloads and the commands `CreateCommands` builds for
//! SetAnimDestFrame, SetAnimCycleType and LoadAnimation; `nvse/nvse/NiNodes.h`:
//! `NiTextKeyExtraData::SetOrAddKey` and `FindFirstByName`; `actor_overrides.cpp`:
//! `Overrides::Load` ([`crate::seam::load`]). Their opcodes are the builder's: `0x3929` plus the
//! command's place in `CreateCommands`.

use crate::commands::{p, Command, FLOAT, INT, STRING};
use crate::playing::{
    anim_data, by_path, first_person_animation, is_actor, player_in_first_person,
    process_animation, with_fixed_string, ANIMATION_MANAGER, SEQUENCE_TEXT_KEYS,
};
use crate::seam::PLAYER_SINGLETON;
use crate::text_keys::{add_key, KEY_COUNT, KEY_ITEMS, KEY_SIZE};
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::{handled, CommandArgs};

/// The opcodes (`0x3929` plus the place in `CreateCommands`).
pub const SET_ANIM_DEST_FRAME: u32 = 0x3945;
pub const SET_ANIM_CYCLE_TYPE: u32 = 0x3950;
pub const LOAD_ANIMATION: u32 = 0x3956;

/// `Actor +0x68`: its process.
const ACTOR_PROCESS: u32 = 0x68;
/// `NiControllerSequence +0x24`: its cycle type; `MAX_CYCLE_TYPES` (LOOP, REVERSE, CLAMP).
const SEQUENCE_CYCLE_TYPE: u32 = 0x24;
const MAX_CYCLE_TYPES: u32 = 3;
/// The text key SetAnimDestFrame sets.
const DEST_FRAME_KEY: &[u8] = b"fDestFrame";
/// The longest path kNVSE's buffers take (`char[0x400]`, with the terminator).
const PATH_MAX: usize = 0x3ff;

/// `FindOrLoadAnim(animData, path)`: the sequence the animation's manager holds under the path,
/// else the one [`crate::seam::load`] makes for it; 0 without an animation or a manager.
pub(crate) fn find_or_load(e: &mut Engine, animation: u32, path: &[u8]) -> u32 {
    if animation == 0 || e.mem.u32(animation + ANIMATION_MANAGER) == 0 {
        return 0;
    }
    let anim = by_path(e, animation, path);
    if anim != 0 {
        return anim;
    }
    crate::seam::load(e, animation, &path.to_ascii_lowercase()).unwrap_or(0)
}

/// `FindOrLoadAnim(actor, path, firstPerson)`: in the player's first-person animation when asked,
/// else in the actor's process animation; 0 without a process.
pub(crate) fn find_or_load_for_actor(
    e: &mut Engine,
    actor: u32,
    path: &[u8],
    first_person: bool,
) -> u32 {
    if e.mem.u32(actor + ACTOR_PROCESS) == 0 {
        return 0;
    }
    let player: u32 = e.global(PLAYER_SINGLETON);
    let animation = if first_person && actor == player {
        first_person_animation(e, player)
    } else {
        process_animation(e, actor)
    };
    find_or_load(e, animation, path)
}

/// `FindOrLoadAnim(ref, path)`: without a reference the KF's own sequence; for an actor, in the
/// animation it shows; for another reference, the sequence its scene root's manager holds.
pub(crate) fn find_or_load_for_ref(e: &mut Engine, reference: u32, path: &[u8]) -> u32 {
    if reference != 0 && is_actor(e, reference) {
        let animation = anim_data(e, reference, -1);
        return find_or_load(e, animation, path);
    }
    crate::priorities::for_ref(e, reference, path)
}

/// `SetOrAddKey(name, time)`: the first key of that name gets the time, else a key is added.
pub(crate) fn set_or_add_key(e: &mut Engine, data: u32, name: &[u8], time: f32) {
    let found = with_fixed_string(e, name, |e, fixed| {
        let handle = e.mem.u32(fixed);
        let items = e.mem.u32(data + KEY_ITEMS);
        (0..e.mem.u32(data + KEY_COUNT))
            .map(|i| items + KEY_SIZE * i)
            .find(|&key| e.mem.u32(key + 4) == handle)
    });
    match found {
        Some(key) => e.mem.set_f32(key, time),
        None => add_key(e, data, name, time),
    }
}

fn path_of(read: &Read, i: usize) -> Vec<u8> {
    let mut path = read.text(i).to_ascii_lowercase();
    path.truncate(PATH_MAX);
    path
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: SetAnimDestFrame.
/// `SetAnimDestFrame path frame [firstPerson]`: the loaded sequence's `fDestFrame` key set to the
/// frame (added when missing); 1. A sequence without text keys does nothing here (kNVSE reads
/// them unchecked).
fn set_anim_dest_frame(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok || !is_actor(e, a.this_obj) {
        return handled(true);
    }
    let path = path_of(&read, 0);
    let frame = read.float(1, 0.0);
    let first_person = read.int(2, 0) != 0;
    let anim = find_or_load_for_actor(e, a.this_obj, &path, first_person);
    if anim == 0 {
        return handled(true);
    }
    let data = e.mem.u32(anim + SEQUENCE_TEXT_KEYS);
    if data == 0 {
        return handled(true);
    }
    set_or_add_key(e, data, DEST_FRAME_KEY, frame);
    a.set_result(e, 1.0);
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: SetAnimCycleType.
/// `SetAnimCycleType path type [firstPerson]`: the loaded sequence's cycle type (0 loop, 1
/// reverse, 2 clamp, 3 kNVSE lets through); -1 for the point of view the player shows.
fn set_anim_cycle_type(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok || a.this_obj == 0 {
        return handled(true);
    }
    let path = path_of(&read, 0);
    let cycle = read.int(1, 0);
    let mut first_person = read.int(2, u32::MAX);
    if cycle > MAX_CYCLE_TYPES || !is_actor(e, a.this_obj) {
        return handled(true);
    }
    if first_person == u32::MAX {
        first_person = u32::from(player_in_first_person(e, a.this_obj));
    }
    let anim = find_or_load_for_actor(e, a.this_obj, &path, first_person != 0);
    if anim == 0 {
        return handled(true);
    }
    e.mem.set_u32(anim + SEQUENCE_CYCLE_TYPE, cycle);
    a.set_result(e, 1.0);
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: LoadAnimation.
/// `LoadAnimation path firstPerson`: 1 when the sequence is found or loaded. kNVSE extracts the
/// second argument into its unused `frequency` and keeps `bFirstPerson` false, so an actor's is
/// always its process animation; another reference's is its scene root's manager's.
fn load_animation(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok || a.this_obj == 0 {
        return handled(true);
    }
    let path = path_of(&read, 0);
    let found = if is_actor(e, a.this_obj) {
        find_or_load_for_actor(e, a.this_obj, &path, false)
    } else {
        find_or_load_for_ref(e, a.this_obj, &path)
    };
    if found != 0 {
        a.set_result(e, 1.0);
    }
    handled(true)
}

const DEST_FRAME_PARAMS: &[Param] = &[
    p("anim path", STRING, false),
    p("dest frame", FLOAT, false),
    p("first person", INT, true),
];
const CYCLE_TYPE_PARAMS: &[Param] = &[
    p("anim sequence path", STRING, false),
    p("cycle type", INT, false),
    p("first person", INT, true),
];
const LOAD_PARAMS: &[Param] = &[
    p("sequence name", STRING, false),
    p("bFirstPerson", INT, false),
];

/// The commands of this file, for the table.
pub(crate) fn commands() -> Vec<Command> {
    let c = |opcode, name, params, execute| Command {
        opcode,
        name,
        params,
        execute,
        returns: Returns::Default,
    };
    vec![
        c(
            SET_ANIM_DEST_FRAME,
            "SetAnimDestFrame",
            DEST_FRAME_PARAMS,
            set_anim_dest_frame as AbiFn,
        ),
        c(
            SET_ANIM_CYCLE_TYPE,
            "SetAnimCycleType",
            CYCLE_TYPE_PARAMS,
            set_anim_cycle_type,
        ),
        c(LOAD_ANIMATION, "LoadAnimation", LOAD_PARAMS, load_animation),
    ]
}

#[cfg(test)]
#[path = "loading_tests.rs"]
mod tests;
