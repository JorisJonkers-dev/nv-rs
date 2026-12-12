// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's commands that answer an animation's attributes as an array, and the files an actor
//! plays for a group.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `commands_animation.cpp`:
//! `CreateAnimationObjectArray`, `GetAnimMult`, `GetAnimDataForAnim`, `GetNearestGroupID`,
//! `FindCustomAnimations` and the commands `CreateCommands` builds for
//! GetPlayingAnimBySequenceType, GetAnimationAttributes and GetAnimationsByAnimGroup; `main.cpp`:
//! `GetAnimTime`; `game_types.cpp`: `GetActorRealAnimGroup`, `TESAnimGroup::GetGroupInfo`. Their
//! opcodes are the builder's: `0x3929` plus the command's place in `CreateCommands`.

use crate::actions::{weapon_form, WEAPON_TYPE};
use crate::commands::{p, Command, INT, STRING};
use crate::playing::{
    anim_data, first_person_animation, group_id, is_actor, name_of, ANIMATION_SEQUENCES,
    SEQUENCE_LAST_SCALED_TIME, SEQUENCE_OFFSET, SEQUENCE_OWNER, SEQUENCE_STATE, SEQUENCE_TEXT_KEYS,
    SEQUENCE_WEIGHT,
};
use crate::seam::{ANIMATION_MANAGER, ANIMATION_MAP, GET_SEQUENCE_BY_INDEX, MAP_LOOKUP};
use crate::seam::{PLAYER_SINGLETON, SEQUENCE_NAME};
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::vars::{Key, Value};
use nvse::{handled, CommandArgs};

/// The opcodes (`0x3929` plus the place in `CreateCommands`).
pub const GET_PLAYING_ANIM_BY_SEQUENCE_TYPE: u32 = 0x3929;
pub const GET_ANIMATION_ATTRIBUTES: u32 = 0x392b;
pub const GET_ANIMATIONS_BY_ANIM_GROUP: u32 = 0x392c;

/// `NiControllerSequence`: `+0x24` cycle type, `+0x28` frequency, `+0x2c` and `+0x30` the begin
/// and end key times, `+0x34` last time, `+0x38` weighted last time, `+0x4c` start time, `+0x50`
/// end time, `+0x54` destination frame, `+0x5c` the accum root's name.
const SEQUENCE_CYCLE_TYPE: u32 = 0x24;
const SEQUENCE_FREQUENCY: u32 = 0x28;
const SEQUENCE_BEGIN_KEY_TIME: u32 = 0x2c;
const SEQUENCE_END_KEY_TIME: u32 = 0x30;
const SEQUENCE_LAST_TIME: u32 = 0x34;
const SEQUENCE_WEIGHTED_LAST_TIME: u32 = 0x38;
const SEQUENCE_START_TIME: u32 = 0x4c;
const SEQUENCE_END_TIME: u32 = 0x50;
pub(crate) const SEQUENCE_DEST_FRAME: u32 = 0x54;
const SEQUENCE_ACCUM_ROOT_NAME: u32 = 0x5c;
/// `NiControllerSequence::TRANSDEST`.
pub(crate) const STATE_TRANS_DEST: u32 = 5;
/// `NiTextKeyExtraData`: `+0xc` key count, `+0x10` keys (8 bytes each: time, `NiFixedString`).
pub(crate) const TEXT_KEY_COUNT: u32 = 0xc;
pub(crate) const TEXT_KEYS: u32 = 0x10;
pub(crate) const TEXT_KEY_SIZE: u32 = 8;
/// `AnimData`: `+0x10c` movement speed, `+0x110` rate of fire, `+0x118` reload speed, `+0x11c`
/// equip speed.
const ANIMATION_MOVEMENT_SPEED: u32 = 0x10c;
const ANIMATION_RATE_OF_FIRE: u32 = 0x110;
const ANIMATION_RELOAD_SPEED: u32 = 0x118;
const ANIMATION_EQUIP_SPEED: u32 = 0x11c;
/// The game's animation group table (`AnimGroupInfo`, `0x24` bytes, 245 groups: `+0x0` the
/// name, `+0x8` the sequence type, `+0xc` the action type).
const GROUP_INFOS: u32 = 0x0119_77d8;
const GROUP_INFO_SIZE: u32 = 0x24;
const GROUP_COUNT: u32 = 245;
const GROUP_INFO_SEQUENCE_TYPE: u32 = 0x8;
const GROUP_INFO_ACTION_TYPE: u32 = 0xc;
/// `kSequence_SpecialIdle`, the last sequence type an animation keeps a slot for.
const SEQUENCE_SPECIAL_IDLE: u32 = 7;
/// The groups `GetAnimMult` tells apart: `Forward` to `TurnRight` move, `Equip` and `Unequip`,
/// up to `Counter` the attacks, `ReloadA` to `ReloadZ`.
const GROUP_FORWARD: u32 = 0x03;
const GROUP_TURN_RIGHT: u32 = 0x10;
const GROUP_EQUIP: u32 = 0x18;
const GROUP_UNEQUIP: u32 = 0x19;
const GROUP_COUNTER: u32 = 0xa8;
const GROUP_RELOAD_A: u32 = 0xb1;
const GROUP_RELOAD_Z: u32 = 0xc7;
/// `Actor +0x68` its process, `+0x190` its mover (`GetMovementFlags`, virtual `+0x20`);
/// `MiddleHighProcess +0x135` the weapon is out; the weapon types' hand types (`0x118A838`, a
/// word each, `g_weaponTypeToAnim`); power armour checks (`008ba3e0`, `008ba410`, thiscall).
const ACTOR_PROCESS: u32 = 0x68;
const ACTOR_MOVER: u32 = 0x190;
const MOVER_GET_MOVEMENT_FLAGS: u32 = 0x20;
const PROCESS_WEAPON_OUT: u32 = 0x135;
const WEAPON_TYPE_TO_ANIM: u32 = 0x0118_a838;
const IS_POWER_ARMOR_A: u32 = 0x008b_a3e0;
const IS_POWER_ARMOR_B: u32 = 0x008b_a410;
/// `kAnimMoveType_Sneaking`, `_Swimming`, `_Flying`.
const MOVE_SNEAKING: u32 = 1;
const MOVE_SWIMMING: u32 = 2;
const MOVE_FLYING: u32 = 3;
/// `Animation::PickBestAnimation` (`00495740`, thiscall: the animation, the full group, no
/// recursion), kNVSE's `GameFuncs::GetNearestGroupID`.
const PICK_BEST_ANIMATION: u32 = 0x0049_5740;
/// `AnimSequenceBase::IsSingle` (virtual `+0xc`); `AnimSequenceMultiple +0x4` its list
/// (`DList`: first node at `+0x0`; a node's next at `+0x0`, its sequence at `+0x8`).
const SEQUENCE_BASE_IS_SINGLE: u32 = 0xc;
const MULTIPLE_LIST: u32 = 0x4;
const NODE_DATA: u32 = 0x8;

/// `kParamType_AnimationGroup`.
const ANIM_GROUP: u32 = 0x0a;

/// A float field of an object.
fn f(e: &Engine, at: u32) -> f64 {
    f64::from(e.mem.f32(at))
}

/// The text of a `NiFixedString` handle, empty for none.
fn fixed_text(e: &Engine, handle: u32) -> Vec<u8> {
    if handle == 0 {
        Vec::new()
    } else {
        e.mem.cstr(handle).to_vec()
    }
}

/// A packed list of `items` for the calling script (`NVSEArrayBuilder::Build`).
fn list(e: &mut Engine, a: &CommandArgs, items: Vec<Value>) -> u32 {
    let modi = nvse::vars::script_mod_index(e, a.script);
    let id = nvse::vars::create_array(e, nvse::vars::KEY_NUMBER, true, modi);
    for (i, item) in items.into_iter().enumerate() {
        nvse::vars::set_element(e, id, &Key::Number(i as f64), item);
    }
    id
}

/// `GetAnimTime`: a sequence blending in as the destination answers its destination frame less a
/// thousandth (0 when unset); else its last scaled time once it has played (0 before).
pub(crate) fn anim_time(e: &Engine, sequence: u32) -> f32 {
    let unset = -f32::MAX;
    if e.mem.u32(sequence + SEQUENCE_STATE) == STATE_TRANS_DEST {
        let dest = e.mem.f32(sequence + SEQUENCE_DEST_FRAME);
        return if dest != unset { dest - 0.001 } else { 0.0 };
    }
    if e.mem.f32(sequence + SEQUENCE_LAST_TIME) != unset {
        e.mem.f32(sequence + SEQUENCE_LAST_SCALED_TIME)
    } else {
        0.0
    }
}

/// `GetAnimMult(animData, group)`: the speed multiplier the animation plays the base group at.
pub(crate) fn anim_mult(e: &Engine, animation: u32, group: u8) -> f32 {
    let g = u32::from(group);
    let at = if (GROUP_FORWARD..=GROUP_TURN_RIGHT).contains(&g) {
        ANIMATION_MOVEMENT_SPEED
    } else if g == GROUP_EQUIP || g == GROUP_UNEQUIP {
        ANIMATION_EQUIP_SPEED
    } else if (GROUP_EQUIP..=GROUP_COUNTER).contains(&g) {
        ANIMATION_RATE_OF_FIRE
    } else if (GROUP_RELOAD_A..=GROUP_RELOAD_Z).contains(&g) {
        ANIMATION_RELOAD_SPEED
    } else {
        return 1.0;
    };
    e.mem.f32(animation + at)
}

/// `CreateAnimationObjectArray(anim, script, animData)`: a string map of the sequence's
/// attributes; the times, state and multiplier only with an animation.
fn object_array(e: &mut Engine, a: &CommandArgs, anim: u32, animation: u32) -> u32 {
    let mut m: Vec<(&str, Value)> = vec![
        ("sequenceName", Value::Str(name_of(e, anim))),
        ("seqWeight", Value::Number(f(e, anim + SEQUENCE_WEIGHT))),
        (
            "cycleType",
            Value::Number(f64::from(e.mem.u32(anim + SEQUENCE_CYCLE_TYPE))),
        ),
        ("frequency", Value::Number(f(e, anim + SEQUENCE_FREQUENCY))),
        (
            "beginKeyTime",
            Value::Number(f(e, anim + SEQUENCE_BEGIN_KEY_TIME)),
        ),
        (
            "endKeyTime",
            Value::Number(f(e, anim + SEQUENCE_END_KEY_TIME)),
        ),
    ];
    let group = group_id(e, anim);
    if animation != 0 {
        m.extend([
            ("lastTime", Value::Number(f(e, anim + SEQUENCE_LAST_TIME))),
            (
                "weightedLastTime",
                Value::Number(f(e, anim + SEQUENCE_WEIGHTED_LAST_TIME)),
            ),
            (
                "lastScaledTime",
                Value::Number(f(e, anim + SEQUENCE_LAST_SCALED_TIME)),
            ),
            (
                "state",
                Value::Number(f64::from(e.mem.u32(anim + SEQUENCE_STATE))),
            ),
            ("offset", Value::Number(f(e, anim + SEQUENCE_OFFSET))),
            ("startTime", Value::Number(f(e, anim + SEQUENCE_START_TIME))),
            ("endTime", Value::Number(f(e, anim + SEQUENCE_END_TIME))),
            (
                "calculatedTime",
                Value::Number(f64::from(anim_time(e, anim))),
            ),
        ]);
        if let Some(id) = group {
            let mult = anim_mult(e, animation, id as u8);
            m.push(("multiplier", Value::Number(f64::from(mult))));
        }
    }
    let accum = e.mem.u32(anim + SEQUENCE_ACCUM_ROOT_NAME);
    m.push(("accumRootName", Value::Str(fixed_text(e, accum))));
    if let Some(id) = group {
        m.push(("animGroupId", Value::Number(f64::from(id))));
        // `GetGroupInfo` indexes the table with the base group unchecked; the game makes no
        // group past the table, so a base group past it adds nothing here.
        let base = u32::from(id & 0xff);
        if base < GROUP_COUNT {
            let info = GROUP_INFOS + GROUP_INFO_SIZE * base;
            let kind = e.mem.u32(info + GROUP_INFO_SEQUENCE_TYPE);
            let action = e.mem.u32(info + GROUP_INFO_ACTION_TYPE);
            let name = fixed_text(e, e.mem.u32(info));
            m.push(("sequenceType", Value::Number(f64::from(kind))));
            m.push(("keyType", Value::Number(f64::from(action))));
            m.push(("animGroupName", Value::Str(name)));
        }
    }
    let keys = e.mem.u32(anim + SEQUENCE_TEXT_KEYS);
    if keys != 0 {
        let count = e.mem.u32(keys + TEXT_KEY_COUNT);
        let items = e.mem.u32(keys + TEXT_KEYS);
        let (mut times, mut values) = (Vec::new(), Vec::new());
        for i in 0..count {
            let key = items + TEXT_KEY_SIZE * i;
            times.push(Value::Number(f(e, key)));
            values.push(Value::Str(fixed_text(e, e.mem.u32(key + 4))));
        }
        let times = list(e, a, times);
        let values = list(e, a, values);
        m.push(("textKeyTimes", Value::Array(times)));
        m.push(("textKeyValues", Value::Array(values)));
    }
    let modi = nvse::vars::script_mod_index(e, a.script);
    let id = nvse::vars::create_array(e, nvse::vars::KEY_STRING, false, modi);
    for (key, value) in m {
        nvse::vars::set_element(e, id, &Key::Str(key.as_bytes().to_vec()), value);
    }
    id
}

/// `GetAnimDataForAnim(ref, anim)`: none without a reference; the player's first-person
/// animation when its manager owns the sequence; else an actor's process animation.
pub(crate) fn anim_data_for_anim(e: &mut Engine, reference: u32, anim: u32) -> u32 {
    if reference == 0 {
        return 0;
    }
    let player: u32 = e.global(PLAYER_SINGLETON);
    if reference == player {
        let first = first_person_animation(e, player);
        // kNVSE reads the first-person animation unchecked.
        if first != 0 && e.mem.u32(anim + SEQUENCE_OWNER) == e.mem.u32(first + ANIMATION_MANAGER) {
            return first;
        }
    }
    if is_actor(e, reference) && e.mem.u32(reference + ACTOR_PROCESS) != 0 {
        return crate::playing::process_animation(e, reference);
    }
    0
}

/// `GetActorRealAnimGroup(actor, group)`: the base group with the hand type of the weapon out
/// (arms without a weapon), the move type, and the power-armour bit.
fn real_anim_group(e: &mut Engine, actor: u32, group: u8) -> u16 {
    let process = e.mem.u32(actor + ACTOR_PROCESS);
    let weapon_out = process != 0 && e.mem.u8(process + PROCESS_WEAPON_OUT) != 0;
    let weapon = weapon_form(e, actor);
    let hand = if weapon != 0 && weapon_out {
        let kind = u32::from(e.mem.u8(weapon + WEAPON_TYPE));
        e.mem.u32(WEAPON_TYPE_TO_ANIM + 4 * kind) as u8
    } else if weapon_out {
        1
    } else {
        0
    };
    let mover = e.mem.u32(actor + ACTOR_MOVER);
    let flags = if mover == 0 {
        0
    } else {
        e.vcall(mover, MOVER_GET_MOVEMENT_FLAGS, &args![]).u32()
    };
    let move_type = if flags & 0x800 != 0 {
        MOVE_SWIMMING
    } else if flags & 0x2000 != 0 {
        MOVE_FLYING
    } else if flags & 0x400 != 0 {
        MOVE_SNEAKING
    } else {
        0
    };
    let power_armor = e.call(IS_POWER_ARMOR_A, &args![actor]).bool()
        || e.call(IS_POWER_ARMOR_B, &args![actor]).bool();
    ((move_type << 12) + (u32::from(power_armor) << 15) + (u32::from(hand) << 8) + u32::from(group))
        as u16
}

/// `GetNearestGroupID(animData, group)`: the group the animation would play for the base group
/// (`PickBestAnimation` on the actor's full group); none (`0xffff`) when it answers the idle for
/// another group.
pub(crate) fn nearest_group(e: &mut Engine, animation: u32, group: u8) -> u16 {
    let actor = e.mem.u32(animation + crate::seam::ANIMATION_ACTOR);
    let full = real_anim_group(e, actor, group);
    let nearest = e
        .call(
            PICK_BEST_ANIMATION,
            &args![animation, u32::from(full), 0u32],
        )
        .u16();
    if group != 0 && nearest == 0 {
        return 0xffff;
    }
    nearest
}

/// The arguments read, the result zeroed first, `None` when the read failed.
fn read(e: &mut Engine, a: &CommandArgs) -> Option<Read> {
    a.set_result(e, 0.0);
    let read = Read::of(e, a);
    read.ok.then_some(read)
}

fn actor_of(e: &Engine, a: &CommandArgs) -> u32 {
    if is_actor(e, a.this_obj) {
        a.this_obj
    } else {
        0
    }
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: GetPlayingAnimBySequenceType.
/// `GetPlayingAnimBySequenceType type [firstPerson]`: the attributes of the sequence of that type
/// the actor's animation plays; 0 for a type past the special idle or none playing.
fn get_playing_anim_by_sequence_type(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a) else {
        return handled(true);
    };
    let kind = read.int(0, u32::MAX);
    let first_person = read.int(1, u32::MAX) as i32;
    if kind > SEQUENCE_SPECIAL_IDLE {
        return handled(true);
    }
    let actor = actor_of(e, &a);
    if actor == 0 {
        return handled(true);
    }
    let animation = anim_data(e, actor, first_person);
    if animation == 0 {
        return handled(true);
    }
    let anim = e.mem.u32(animation + ANIMATION_SEQUENCES + 4 * kind);
    if anim != 0 {
        let id = object_array(e, &a, anim, animation);
        a.set_result(e, f64::from(id));
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: GetAnimationAttributes.
/// `GetAnimationAttributes path`: the attributes of the sequence of `path` the reference plays
/// (`FindActiveAnimationForRef`; without a reference the KF's own sequence, with no times).
fn get_animation_attributes(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a) else {
        return handled(true);
    };
    let path = read.text(0).to_ascii_lowercase();
    let anim = crate::priorities::for_ref(e, a.this_obj, &path);
    if anim == 0 {
        return handled(true);
    }
    let animation = anim_data_for_anim(e, a.this_obj, anim);
    let id = object_array(e, &a, anim, animation);
    a.set_result(e, f64::from(id));
    handled(true)
}

/// A sequence's name; empty for none (kNVSE reads the sequence unchecked).
fn name_or_empty(e: &Engine, anim: u32) -> Vec<u8> {
    if anim == 0 {
        Vec::new()
    } else {
        fixed_text(e, e.mem.u32(anim + SEQUENCE_NAME))
    }
}

/// `GetAnimByFullGroupID(animData, group)`: a file of the override set the actor plays for the
/// group (the first that loads: the port does not ask the set's variant order here, kNVSE's
/// `LoadNext` takes the variant that plays next), else the last sequence the Animation's map
/// holds for it (`GetSequenceByIndex(-1)`); 0 for none.
pub(crate) fn sequence_by_full_group(e: &mut Engine, animation: u32, group: u16) -> u32 {
    if let Some(files) = crate::seam::override_files(e, animation, group) {
        for path in files {
            if let Some(anim) = crate::seam::load(e, animation, &path) {
                return anim;
            }
        }
    }
    let map = e.mem.u32(animation + ANIMATION_MAP);
    if map == 0 {
        return 0;
    }
    let base = e.with_stack(4, |e, out| {
        e.mem.set_u32(out.addr(), 0);
        e.call(MAP_LOOKUP, &args![map, u32::from(group), out.addr()]);
        e.mem.u32(out.addr())
    });
    if base == 0 {
        return 0;
    }
    e.vcall(base, GET_SEQUENCE_BY_INDEX, &args![u32::MAX]).u32()
}

/// The names of the sequences the animation's map holds for the group, `None` for no entry.
fn map_sequences(e: &mut Engine, animation: u32, group: u16) -> Option<Vec<Vec<u8>>> {
    let map = e.mem.u32(animation + ANIMATION_MAP);
    if map == 0 {
        return None;
    }
    let base = e.with_stack(4, |e, out| {
        e.mem.set_u32(out.addr(), 0);
        e.call(MAP_LOOKUP, &args![map, u32::from(group), out.addr()]);
        e.mem.u32(out.addr())
    });
    if base == 0 {
        return None;
    }
    if e.vcall(base, SEQUENCE_BASE_IS_SINGLE, &args![]).bool() {
        let anim = e.vcall(base, GET_SEQUENCE_BY_INDEX, &args![0u32]).u32();
        return Some(vec![name_or_empty(e, anim)]);
    }
    let mut names = Vec::new();
    let list = e.mem.u32(base + MULTIPLE_LIST);
    let mut node = if list == 0 { 0 } else { e.mem.u32(list) };
    while node != 0 {
        let anim = e.mem.u32(node + NODE_DATA);
        names.push(name_or_empty(e, anim));
        node = e.mem.u32(node);
    }
    Some(names)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: GetAnimationsByAnimGroup.
/// `GetAnimationsByAnimGroup group [firstPerson]`: the files of the override set the actor plays
/// for the nearest group, else the paths of the sequences its animation holds for that group.
fn get_animations_by_anim_group(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a) else {
        return handled(true);
    };
    let group = read.short(0, u32::MAX);
    let first_person = read.int(1, u32::MAX) as i32;
    let actor = actor_of(e, &a);
    if actor == 0 {
        return handled(true);
    }
    let animation = anim_data(e, actor, first_person);
    if animation == 0 {
        return handled(true);
    }
    let nearest = nearest_group(e, animation, group as u8);
    if nearest == 0xffff {
        return handled(true);
    }
    let files = crate::seam::override_files(e, animation, nearest).unwrap_or_default();
    let names = if files.is_empty() {
        match map_sequences(e, animation, nearest) {
            Some(names) => names,
            None => return handled(true),
        }
    } else {
        files
    };
    let id = list(e, &a, names.into_iter().map(Value::Str).collect());
    a.set_result(e, f64::from(id));
    handled(true)
}

const SEQUENCE_TYPE_PARAMS: &[Param] =
    &[p("sequence id", INT, false), p("bIsFirstPerson", INT, true)];
const PATH_PARAMS: &[Param] = &[p("path", STRING, false)];
const GROUP_PARAMS: &[Param] = &[
    p("anim group id", ANIM_GROUP, false),
    p("bIsFirstPerson", INT, true),
];

/// The commands of this file, for the table.
pub(crate) fn commands() -> Vec<Command> {
    let c = |opcode, name, params, execute| Command {
        opcode,
        name,
        params,
        execute,
        returns: Returns::Array,
    };
    vec![
        c(
            GET_PLAYING_ANIM_BY_SEQUENCE_TYPE,
            "GetPlayingAnimBySequenceType",
            SEQUENCE_TYPE_PARAMS,
            get_playing_anim_by_sequence_type as AbiFn,
        ),
        c(
            GET_ANIMATION_ATTRIBUTES,
            "GetAnimationAttributes",
            PATH_PARAMS,
            get_animation_attributes,
        ),
        c(
            GET_ANIMATIONS_BY_ANIM_GROUP,
            "GetAnimationsByAnimGroup",
            GROUP_PARAMS,
            get_animations_by_anim_group,
        ),
    ]
}

#[cfg(test)]
#[path = "attributes_tests.rs"]
mod tests;
