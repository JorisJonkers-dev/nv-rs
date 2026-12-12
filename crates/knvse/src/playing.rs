// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's commands that read (and set the times and weights of) the animations an actor plays.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `commands_animation.cpp`: the
//! helpers `GetAnimData`, `IsPlayerInFirstPerson`, `FindActiveAnimationByPath` and
//! `FindActiveAnimationForActor`, and the commands `CreateCommands` builds for
//! GetPlayingAnimSequencePaths, SetAnimCurrentTime, IsAnimSequencePlaying, SetAnimWeight,
//! SetGlobalAnimTime, GetGlobalAnimTime, GetAnimCurrentTime, IsAnimPlayingAlt,
//! GetAnimPathBySequenceType, GetAnimHandType, GetAnimTextKeyTime, GetAnimWeight, GetActiveAnims,
//! GetAnimMovementSpeedMult and CloneAnimation. Their opcodes are the builder's: `0x3929` plus the
//! command's place in `CreateCommands`.
//!
//! An actor's animation (`AnimData`, the port's `Animation`) is the one its process answers
//! (`BaseProcess::GetAnimData`, virtual `+0x1b8`) or the one the reference answers
//! (`TESObjectREFR::GetAnimation`, virtual `+0x1e4`); the player's first-person one is
//! `PlayerCharacter +0x690`. A sequence is found by its path in the animation's controller
//! manager: kNVSE looks the text up in the manager's sequence map (`+0x50`); the port asks the
//! game's own lookup of that map (`0047a520`) with the text as a `NiFixedString`, which finds the
//! same entry.

use crate::commands::{p, Command, FLOAT, INT, STRING};
use crate::seam::{FORM_TYPE, PLAYER_SINGLETON, SEQUENCE_NAME};
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::{handled, CommandArgs};

/// The opcodes (`0x3929` plus the place in `CreateCommands`).
pub const GET_PLAYING_ANIM_SEQUENCE_PATHS: u32 = 0x392a;
pub const SET_ANIM_CURRENT_TIME: u32 = 0x3930;
pub const IS_ANIM_SEQUENCE_PLAYING: u32 = 0x3932;
pub const SET_ANIM_WEIGHT: u32 = 0x3938;
pub const SET_GLOBAL_ANIM_TIME: u32 = 0x3939;
pub const GET_GLOBAL_ANIM_TIME: u32 = 0x393a;
pub const GET_ANIM_CURRENT_TIME: u32 = 0x393b;
pub const IS_ANIM_PLAYING_ALT: u32 = 0x3944;
pub const GET_ANIM_PATH_BY_SEQUENCE_TYPE: u32 = 0x3946;
pub const GET_ANIM_HAND_TYPE: u32 = 0x3947;
pub const GET_ANIM_TEXT_KEY_TIME: u32 = 0x3948;
pub const GET_ANIM_WEIGHT: u32 = 0x394c;
pub const GET_ACTIVE_ANIMS: u32 = 0x394e;
pub const GET_ANIM_MOVEMENT_SPEED_MULT: u32 = 0x3952;
pub const CLONE_ANIMATION: u32 = 0x3953;

/// `Actor +0x68`: its process. `BaseProcess::GetAnimData` (virtual `+0x1b8`) and
/// `TESObjectREFR::GetAnimation` (virtual `+0x1e4`, `Actor::GetAnimation` `008b70d0`).
const ACTOR_PROCESS: u32 = 0x68;
pub(crate) const PROCESS_GET_ANIM_DATA: u32 = 0x1b8;
pub(crate) const REFR_GET_ANIMATION: u32 = 0x1e4;
/// `PlayerCharacter`: `+0x64c` third person (`thirdPersonConsistent`), `+0x690` the first-person
/// animation.
pub(crate) const PLAYER_THIRD_PERSON: u32 = 0x64c;
pub(crate) const PLAYER_FIRST_PERSON_ANIMATION: u32 = 0x690;
/// `AnimData`: `+0xd0` the time passed, `+0xd8` the controller manager, `+0xe0` the sequence of
/// each of the 8 sequence types, `+0x10c` the movement speed multiplier.
pub(crate) const ANIMATION_TIME_PASSED: u32 = 0xd0;
pub(crate) const ANIMATION_MANAGER: u32 = 0xd8;
pub(crate) const ANIMATION_SEQUENCES: u32 = 0xe0;
const ANIMATION_MOVEMENT_SPEED_MULT: u32 = 0x10c;
/// `NiControllerManager +0x44`: its active sequences (`NiTSet`: items, capacity, count).
const MANAGER_ACTIVE: u32 = 0x44;
/// `NiControllerSequence`: `+0x1c` weight, `+0x20` text keys, `+0x3c` last scaled time, `+0x40`
/// its manager, `+0x44` state, `+0x48` offset; `BSAnimGroupSequence +0x74` its `TESAnimGroup`,
/// whose `+0x10` is the group id (the base group in the low byte, the hand type in bits 8 to 11).
pub(crate) const SEQUENCE_WEIGHT: u32 = 0x1c;
pub(crate) const SEQUENCE_TEXT_KEYS: u32 = 0x20;
pub(crate) const SEQUENCE_LAST_SCALED_TIME: u32 = 0x3c;
pub(crate) const SEQUENCE_OWNER: u32 = 0x40;
pub(crate) const SEQUENCE_STATE: u32 = 0x44;
pub(crate) const SEQUENCE_OFFSET: u32 = 0x48;
pub(crate) const SEQUENCE_ANIM_GROUP: u32 = 0x74;
pub(crate) const ANIM_GROUP_ID: u32 = 0x10;
/// `NiControllerSequence::AnimState`: `INACTIVE`, `EASEOUT`.
pub(crate) const STATE_INACTIVE: u32 = 0;
pub(crate) const STATE_EASE_OUT: u32 = 3;
/// `NiTextKeyExtraData`: `+0xc` key count, `+0x10` keys (8 bytes each: time, `NiFixedString`).
const TEXT_KEY_COUNT: u32 = 0xc;
const TEXT_KEYS: u32 = 0x10;
/// The game's animation group table (`0x24` bytes a group, 245 groups; `+0x8` the sequence type).
const GROUP_INFOS: u32 = 0x0119_77d8;
const GROUP_INFO_SIZE: u32 = 0x24;
const GROUP_COUNT: u32 = 245;
const GROUP_INFO_SEQUENCE_TYPE: u32 = 0x8;
/// `kSequence_SpecialIdle`, the last sequence type an animation keeps a slot for.
const SEQUENCE_SPECIAL_IDLE: u32 = 7;
/// `NiFixedString` made from a text (`00438170`, thiscall), let go (`004381b0`, fastcall), and
/// `NiControllerManager::GetSequenceByName` (`0047a520`, thiscall: the name).
pub(crate) const FIXED_STRING_CONSTRUCT: u32 = 0x0043_8170;
pub(crate) const FIXED_STRING_DESTRUCT: u32 = 0x0043_81b0;
pub(crate) const MANAGER_SEQUENCE_BY_NAME: u32 = 0x0047_a520;

/// `kParamType_AnimationGroup`.
const ANIM_GROUP: u32 = 0x0a;

/// The reference is an actor (`Character` or `Creature`; the player is a `Character`).
pub(crate) fn is_actor(e: &Engine, reference: u32) -> bool {
    reference != 0 && matches!(e.mem.u8(reference + FORM_TYPE), 0x3b | 0x3c)
}

fn player(e: &Engine) -> u32 {
    e.global(PLAYER_SINGLETON)
}

/// The actor's process animation (`baseProcess->GetAnimData()`), 0 without a process.
pub(crate) fn process_animation(e: &mut Engine, actor: u32) -> u32 {
    let process = e.mem.u32(actor + ACTOR_PROCESS);
    if process == 0 {
        return 0;
    }
    e.vcall(process, PROCESS_GET_ANIM_DATA, &args![]).u32()
}

/// The player's first-person animation.
pub(crate) fn first_person_animation(e: &Engine, player: u32) -> u32 {
    e.mem.u32(player + PLAYER_FIRST_PERSON_ANIMATION)
}

/// `PlayerCharacter::IsThirdPerson`.
fn third_person(e: &Engine, player: u32) -> bool {
    e.mem.u8(player + PLAYER_THIRD_PERSON) != 0
}

/// `IsPlayerInFirstPerson`: the actor is the player and the player is in first person.
pub(crate) fn player_in_first_person(e: &Engine, actor: u32) -> bool {
    let player = player(e);
    actor != 0 && actor == player && !third_person(e, player)
}

/// `GetAnimData(actor, firstPerson)`: -1 the one the actor shows (the player's by its point of
/// view), 0 the process's, any other the player's first-person one (another actor's own); 0 for
/// no actor or no process.
pub(crate) fn anim_data(e: &mut Engine, actor: u32, first_person: i32) -> u32 {
    if actor == 0 || e.mem.u32(actor + ACTOR_PROCESS) == 0 {
        return 0;
    }
    let player = player(e);
    match first_person {
        -1 if actor != player => e.vcall(actor, REFR_GET_ANIMATION, &args![]).u32(),
        -1 if !third_person(e, player) => first_person_animation(e, player),
        -1 => process_animation(e, player),
        0 => process_animation(e, actor),
        _ if actor == player => first_person_animation(e, player),
        _ => e.vcall(actor, REFR_GET_ANIMATION, &args![]).u32(),
    }
}

/// `FindActiveAnimationByPath`: the sequence named `path` in the animation's controller manager,
/// 0 for none (or no animation, no manager).
pub(crate) fn by_path(e: &mut Engine, animation: u32, path: &[u8]) -> u32 {
    if animation == 0 || path.contains(&0) {
        return 0;
    }
    let manager = e.mem.u32(animation + ANIMATION_MANAGER);
    if manager == 0 {
        return 0;
    }
    with_fixed_string(e, path, |e, name| {
        e.call(MANAGER_SEQUENCE_BY_NAME, &args![manager, name])
            .u32()
    })
}

/// `f` given a `NiFixedString` of `text` (the word that holds it), let go afterwards.
pub(crate) fn with_fixed_string<R>(
    e: &mut Engine,
    text: &[u8],
    f: impl FnOnce(&mut Engine, u32) -> R,
) -> R {
    let size = (text.len() as u32 + 8) & !3;
    e.with_stack(size, |e, at| {
        let fixed = at.addr();
        let chars = fixed + 4;
        e.mem.write(chars, text);
        e.mem.set_u8(chars + text.len() as u32, 0);
        e.mem.set_u32(fixed, 0);
        e.call(FIXED_STRING_CONSTRUCT, &args![fixed, chars]);
        let r = f(e, fixed);
        e.call(FIXED_STRING_DESTRUCT, &args![fixed]);
        r
    })
}

/// `FindActiveAnimationForActor(actor, path)`: the sequence in the animation the actor shows (the
/// player's by its point of view, else its process's); for the player, the other point of
/// view's when that has none. 0 for none.
pub(crate) fn for_actor(e: &mut Engine, actor: u32, path: &[u8]) -> u32 {
    let player = player(e);
    let is_player = actor == player;
    let first_person = is_player && !third_person(e, player);
    let animation = if first_person {
        first_person_animation(e, player)
    } else {
        process_animation(e, actor)
    };
    if animation == 0 {
        return 0;
    }
    let anim = by_path(e, animation, path);
    if anim != 0 || !is_player {
        return anim;
    }
    let other = if first_person {
        process_animation(e, player)
    } else {
        first_person_animation(e, player)
    };
    by_path(e, other, path)
}

/// The sequence's name (`m_kName`), empty for none.
pub(crate) fn name_of(e: &Engine, sequence: u32) -> Vec<u8> {
    let name = e.mem.u32(sequence + SEQUENCE_NAME);
    if name == 0 {
        Vec::new()
    } else {
        e.mem.cstr(name).to_vec()
    }
}

/// The group id of the sequence's `TESAnimGroup`, `None` without one.
pub(crate) fn group_id(e: &Engine, sequence: u32) -> Option<u16> {
    let group = e.mem.u32(sequence + SEQUENCE_ANIM_GROUP);
    (group != 0).then(|| e.mem.u16(group + ANIM_GROUP_ID))
}

/// An array (a packed list) of `items` for the calling script (`NVSEArrayBuilder::Build`).
fn text_array(e: &mut Engine, a: &CommandArgs, items: Vec<Vec<u8>>) -> u32 {
    let modi = nvse::vars::script_mod_index(e, a.script);
    let id = nvse::vars::create_array(e, nvse::vars::KEY_NUMBER, true, modi);
    for (i, item) in items.into_iter().enumerate() {
        nvse::vars::set_element(
            e,
            id,
            &nvse::vars::Key::Number(i as f64),
            nvse::vars::Value::Str(item),
        );
    }
    id
}

/// The arguments read, the result zeroed first (`*result = 0`), `None` when the read failed.
fn read(e: &mut Engine, a: &CommandArgs, start: f64) -> Option<Read> {
    a.set_result(e, start);
    let read = Read::of(e, a);
    read.ok.then_some(read)
}

/// The calling actor, 0 when the reference is none or no actor (`DYNAMIC_CAST(thisObj, Actor)`).
fn actor_of(e: &Engine, a: &CommandArgs) -> u32 {
    if is_actor(e, a.this_obj) {
        a.this_obj
    } else {
        0
    }
}

/// A path argument lower-cased (`SetLowercase`).
fn lower_text(read: &Read, i: usize) -> Vec<u8> {
    read.text(i).to_ascii_lowercase()
}

/// An integer argument that defaults to -1 (`int firstPerson = -1`).
fn signed(read: &Read, i: usize) -> i32 {
    read.int(i, u32::MAX) as i32
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: GetPlayingAnimSequencePaths.
/// `GetPlayingAnimSequencePaths [firstPerson]`: the path of the sequence of each of the
/// animation's 8 sequence types, empty where none plays.
fn get_playing_anim_sequence_paths(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a, 0.0) else {
        return handled(true);
    };
    let actor = actor_of(e, &a);
    if actor == 0 {
        return handled(true);
    }
    let animation = anim_data(e, actor, signed(&read, 0));
    if animation != 0 {
        let paths = (0..=SEQUENCE_SPECIAL_IDLE)
            .map(|i| {
                let sequence = e.mem.u32(animation + ANIMATION_SEQUENCES + 4 * i);
                if sequence == 0 {
                    Vec::new()
                } else {
                    name_of(e, sequence)
                }
            })
            .collect();
        let id = text_array(e, &a, paths);
        a.set_result(e, f64::from(id));
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: SetAnimCurrentTime.
/// `SetAnimCurrentTime path time`: the sequence's offset set so that its time is `time` now (the
/// time passed of the animation whose manager holds it).
fn set_anim_current_time(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a, 0.0) else {
        return handled(true);
    };
    let path = lower_text(&read, 0);
    let time = read.float(1, 0.0);
    let actor = actor_of(e, &a);
    if actor == 0 || e.mem.u32(actor + ACTOR_PROCESS) == 0 {
        return handled(true);
    }
    let anim = for_actor(e, actor, &path);
    if anim == 0 {
        return handled(true);
    }
    let player = player(e);
    let first = if actor == player {
        first_person_animation(e, player)
    } else {
        0
    };
    let animation =
        if first != 0 && e.mem.u32(anim + SEQUENCE_OWNER) == e.mem.u32(first + ANIMATION_MANAGER) {
            first
        } else {
            process_animation(e, actor)
        };
    if animation == 0 {
        return handled(true);
    }
    let passed = e.mem.f32(animation + ANIMATION_TIME_PASSED);
    e.mem.set_f32(anim + SEQUENCE_OFFSET, time - passed);
    a.set_result(e, 1.0);
    handled(true)
}

/// The calling actor's sequence named by argument 0, 0 for none.
fn path_arg_sequence(e: &mut Engine, a: &CommandArgs, read: &Read) -> u32 {
    let path = lower_text(read, 0);
    let actor = actor_of(e, a);
    if actor == 0 {
        return 0;
    }
    for_actor(e, actor, &path)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: IsAnimSequencePlaying.
/// `IsAnimSequencePlaying path`: 1 while the sequence is active and not easing out.
fn is_anim_sequence_playing(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a, 0.0) else {
        return handled(true);
    };
    let anim = path_arg_sequence(e, &a, &read);
    if anim != 0 {
        let state = e.mem.u32(anim + SEQUENCE_STATE);
        if state != STATE_INACTIVE && state != STATE_EASE_OUT {
            a.set_result(e, 1.0);
        }
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: SetAnimWeight.
/// `SetAnimWeight path weight`: the sequence's weight.
fn set_anim_weight(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a, 0.0) else {
        return handled(true);
    };
    if a.this_obj == 0 {
        return handled(true);
    }
    let weight = read.float(1, 0.0);
    let anim = path_arg_sequence(e, &a, &read);
    if anim != 0 {
        e.mem.set_f32(anim + SEQUENCE_WEIGHT, weight);
        a.set_result(e, 1.0);
    }
    handled(true)
}

/// The animation `GetGlobalAnimTime` and `SetGlobalAnimTime` use: a first person of -1 is the
/// player's point of view (0 for any other actor).
fn global_time_animation(e: &mut Engine, actor: u32, first_person: i32) -> u32 {
    let first_person = if first_person == -1 {
        i32::from(player_in_first_person(e, actor))
    } else {
        first_person
    };
    anim_data(e, actor, first_person)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: SetGlobalAnimTime.
/// `SetGlobalAnimTime time [firstPerson]`: the animation's time passed.
fn set_global_anim_time(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a, 0.0) else {
        return handled(true);
    };
    let time = read.float(0, 0.0);
    let actor = actor_of(e, &a);
    if actor == 0 {
        return handled(true);
    }
    let animation = global_time_animation(e, actor, signed(&read, 1));
    if animation != 0 {
        e.mem.set_f32(animation + ANIMATION_TIME_PASSED, time);
        a.set_result(e, 1.0);
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: GetGlobalAnimTime.
/// `GetGlobalAnimTime [firstPerson]`: the animation's time passed.
fn get_global_anim_time(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a, 0.0) else {
        return handled(true);
    };
    let actor = actor_of(e, &a);
    if actor == 0 {
        return handled(true);
    }
    let animation = global_time_animation(e, actor, signed(&read, 0));
    if animation != 0 {
        let time = e.mem.f32(animation + ANIMATION_TIME_PASSED);
        a.set_result(e, f64::from(time));
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: GetAnimCurrentTime.
/// `GetAnimCurrentTime path`: the sequence's last scaled time.
fn get_anim_current_time(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a, 0.0) else {
        return handled(true);
    };
    let anim = path_arg_sequence(e, &a, &read);
    if anim != 0 {
        let time = e.mem.f32(anim + SEQUENCE_LAST_SCALED_TIME);
        a.set_result(e, f64::from(time));
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: IsAnimPlayingAlt.
/// `IsAnimPlayingAlt group`: 1 when the sequence of the group's sequence type is of that base
/// group and active.
fn is_anim_playing_alt(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a, 0.0) else {
        return handled(true);
    };
    let group = read.short(0, u32::MAX);
    let actor = actor_of(e, &a);
    if actor == 0 {
        return handled(true);
    }
    let player = player(e);
    let animation = if actor == player {
        if third_person(e, player) {
            process_animation(e, player)
        } else {
            first_person_animation(e, player)
        }
    } else {
        e.vcall(actor, REFR_GET_ANIMATION, &args![]).u32()
    };
    if animation == 0 || group >= GROUP_COUNT {
        return handled(true);
    }
    let kind = e
        .mem
        .u32(GROUP_INFOS + GROUP_INFO_SIZE * group + GROUP_INFO_SEQUENCE_TYPE);
    // kNVSE indexes the 8 slots with the type unchecked; no group of the table has a type past
    // them, so a type past them answers 0 here.
    if kind > SEQUENCE_SPECIAL_IDLE {
        return handled(true);
    }
    let anim = e.mem.u32(animation + ANIMATION_SEQUENCES + 4 * kind);
    if anim == 0 {
        return handled(true);
    }
    if let Some(id) = group_id(e, anim) {
        if u32::from(id & 0xff) == group && e.mem.u32(anim + SEQUENCE_STATE) != STATE_INACTIVE {
            a.set_result(e, 1.0);
        }
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: GetAnimPathBySequenceType.
/// `GetAnimPathBySequenceType type [firstPerson]`: the path of the sequence of that type, empty
/// for none.
fn get_anim_path_by_sequence_type(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    nvse::commands::string::assign_to_string_var(e, &a, b"");
    let read = Read::of(e, &a);
    if !read.ok {
        return handled(true);
    }
    let kind = read.int(0, u32::MAX);
    if kind > SEQUENCE_SPECIAL_IDLE {
        return handled(true);
    }
    let actor = actor_of(e, &a);
    if actor == 0 {
        return handled(true);
    }
    let animation = anim_data(e, actor, signed(&read, 1));
    if animation == 0 {
        return handled(true);
    }
    let anim = e.mem.u32(animation + ANIMATION_SEQUENCES + 4 * kind);
    if anim != 0 {
        let name = name_of(e, anim);
        nvse::commands::string::assign_to_string_var(e, &a, &name);
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: GetAnimHandType.
/// `GetAnimHandType path`: the hand type of the sequence's group (bits 8 to 11), -1 for none.
fn get_anim_hand_type(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a, -1.0) else {
        return handled(true);
    };
    let anim = path_arg_sequence(e, &a, &read);
    if anim != 0 {
        if let Some(id) = group_id(e, anim) {
            a.set_result(e, f64::from(id >> 8 & 0xf));
        }
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: GetAnimTextKeyTime.
/// `GetAnimTextKeyTime path key`: the time of the sequence's first text key of that text, -1 for
/// none.
fn get_anim_text_key_time(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a, -1.0) else {
        return handled(true);
    };
    let key = read.text(1);
    let anim = path_arg_sequence(e, &a, &read);
    if anim == 0 || group_id(e, anim).is_none() {
        return handled(true);
    }
    let keys = e.mem.u32(anim + SEQUENCE_TEXT_KEYS);
    if keys == 0 || key.contains(&0) {
        return handled(true);
    }
    // `FindFirstByName(NiFixedString)`: the key whose text is the same pooled string.
    let time = with_fixed_string(e, &key, |e, fixed| {
        let name = e.mem.u32(fixed);
        let count = e.mem.u32(keys + TEXT_KEY_COUNT);
        let items = e.mem.u32(keys + TEXT_KEYS);
        (0..count)
            .map(|i| items + 8 * i)
            .find(|&k| e.mem.u32(k + 4) == name)
            .map(|k| e.mem.f32(k))
    });
    if let Some(time) = time {
        a.set_result(e, f64::from(time));
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: GetAnimWeight.
/// `GetAnimWeight path`: the sequence's weight.
fn get_anim_weight(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a, 0.0) else {
        return handled(true);
    };
    let anim = path_arg_sequence(e, &a, &read);
    if anim != 0 {
        let weight = e.mem.f32(anim + SEQUENCE_WEIGHT);
        a.set_result(e, f64::from(weight));
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: GetActiveAnims.
/// `GetActiveAnims [firstPerson]`: the paths of the manager's active sequences that are not
/// inactive, in the set's order.
fn get_active_anims(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let Some(read) = read(e, &a, 0.0) else {
        return handled(true);
    };
    let actor = actor_of(e, &a);
    if actor == 0 {
        return handled(true);
    }
    let animation = anim_data(e, actor, signed(&read, 0));
    if animation == 0 {
        return handled(true);
    }
    let manager = e.mem.u32(animation + ANIMATION_MANAGER);
    if manager == 0 {
        return handled(true);
    }
    let items = e.mem.u32(manager + MANAGER_ACTIVE);
    let count = e.mem.u32(manager + MANAGER_ACTIVE + 8);
    let names = (0..count)
        .map(|i| e.mem.u32(items + 4 * i))
        .filter(|&s| s != 0 && e.mem.u32(s + SEQUENCE_STATE) != STATE_INACTIVE)
        .map(|s| name_of(e, s))
        .collect();
    let id = text_array(e, &a, names);
    a.set_result(e, f64::from(id));
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: GetAnimMovementSpeedMult.
/// `GetAnimMovementSpeedMult`: the process animation's movement speed multiplier.
fn get_anim_movement_speed_mult(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let actor = actor_of(e, &a);
    if actor == 0 {
        return handled(true);
    }
    let animation = process_animation(e, actor);
    if animation != 0 {
        let mult = e.mem.f32(animation + ANIMATION_MOVEMENT_SPEED_MULT);
        a.set_result(e, f64::from(mult));
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: CloneAnimation.
/// `CloneAnimation`: does nothing at the pinned version (its body only returns).
fn clone_animation(_: &mut Engine, _: &[u32]) -> Ret {
    handled(true)
}

const PATH: &[Param] = &[p("path", STRING, false)];
const FIRST_PERSON: &[Param] = &[p("bIsFirstPerson", INT, true)];
const SEQUENCE_TYPE_PARAMS: &[Param] =
    &[p("sequence id", INT, false), p("bIsFirstPerson", INT, true)];

const PARAMS_1: &[Param] = &[p("path", STRING, false), p("time", FLOAT, false)];
const PARAMS_2: &[Param] = &[
    p("anim sequence path", STRING, false),
    p("weight", FLOAT, false),
];
const PARAMS_3: &[Param] = &[p("timePassed", FLOAT, false), p("bFirstPerson", INT, true)];
const PARAMS_4: &[Param] = &[p("bFirstPerson", INT, true)];
const PARAMS_5: &[Param] = &[p("anim group", ANIM_GROUP, false)];
const PARAMS_6: &[Param] = &[p("sAnimPath", STRING, false)];
const PARAMS_7: &[Param] = &[p("sAnimPath", STRING, false), p("sTextKey", STRING, false)];
const PARAMS_8: &[Param] = &[p("anim sequence path", STRING, false)];

/// The commands of this file, for the table.
pub(crate) fn commands() -> Vec<Command> {
    let c = |opcode, name, params, execute, returns| Command {
        opcode,
        name,
        params,
        execute,
        returns,
    };
    vec![
        c(
            GET_PLAYING_ANIM_SEQUENCE_PATHS,
            "GetPlayingAnimSequencePaths",
            FIRST_PERSON,
            get_playing_anim_sequence_paths as AbiFn,
            Returns::Array,
        ),
        c(
            SET_ANIM_CURRENT_TIME,
            "SetAnimCurrentTime",
            PARAMS_1,
            set_anim_current_time,
            Returns::Default,
        ),
        c(
            IS_ANIM_SEQUENCE_PLAYING,
            "IsAnimSequencePlaying",
            PATH,
            is_anim_sequence_playing,
            Returns::Default,
        ),
        c(
            SET_ANIM_WEIGHT,
            "SetAnimWeight",
            PARAMS_2,
            set_anim_weight,
            Returns::Default,
        ),
        c(
            SET_GLOBAL_ANIM_TIME,
            "SetGlobalAnimTime",
            PARAMS_3,
            set_global_anim_time,
            Returns::Default,
        ),
        c(
            GET_GLOBAL_ANIM_TIME,
            "GetGlobalAnimTime",
            PARAMS_4,
            get_global_anim_time,
            Returns::Default,
        ),
        c(
            GET_ANIM_CURRENT_TIME,
            "GetAnimCurrentTime",
            PATH,
            get_anim_current_time,
            Returns::Default,
        ),
        c(
            IS_ANIM_PLAYING_ALT,
            "IsAnimPlayingAlt",
            PARAMS_5,
            is_anim_playing_alt,
            Returns::Default,
        ),
        c(
            GET_ANIM_PATH_BY_SEQUENCE_TYPE,
            "GetAnimPathBySequenceType",
            SEQUENCE_TYPE_PARAMS,
            get_anim_path_by_sequence_type,
            Returns::String,
        ),
        c(
            GET_ANIM_HAND_TYPE,
            "GetAnimHandType",
            PARAMS_6,
            get_anim_hand_type,
            Returns::Default,
        ),
        c(
            GET_ANIM_TEXT_KEY_TIME,
            "GetAnimTextKeyTime",
            PARAMS_7,
            get_anim_text_key_time,
            Returns::Default,
        ),
        c(
            GET_ANIM_WEIGHT,
            "GetAnimWeight",
            PARAMS_8,
            get_anim_weight,
            Returns::Default,
        ),
        c(
            GET_ACTIVE_ANIMS,
            "GetActiveAnims",
            FIRST_PERSON,
            get_active_anims,
            Returns::Array,
        ),
        c(
            GET_ANIM_MOVEMENT_SPEED_MULT,
            "GetAnimMovementSpeedMult",
            &[],
            get_anim_movement_speed_mult,
            Returns::Default,
        ),
        c(
            CLONE_ANIMATION,
            "CloneAnimation",
            &[],
            clone_animation,
            Returns::Default,
        ),
    ]
}

#[cfg(test)]
#[path = "playing_tests.rs"]
mod tests;
