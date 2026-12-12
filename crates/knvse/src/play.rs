// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's commands that play, blend, stop and queue an actor's sequences.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `commands_animation.cpp`: the
//! registered ForcePlayIdle, PlayAnimationPath and PlayGroupAlt, the commands `CreateCommands`
//! builds for ActivateAnim, DeactivateAnim, CrossFadeAnims, BlendToAnimFromPose, BlendToAnim,
//! QueueNextAnim and IsAnimQueued, and `GetDefaultBlendTime`, `GetDefaultBlendOutTime`,
//! `GetIniFloat`; `nihooks.cpp`: `BSAnimGroupSequence::GetEaseInTime`, `GetEaseOutTime`,
//! `NiControllerSequence::Activate`; `hooks.h`: `GetDefaultBlendTime()`, `GetDefaultAnimMult()`;
//! `hooks.cpp`: `GetQueuedAnim` (the queued sequence plays at its group's next start, in the
//! port at the `StartGroup` seam: [`take_queued`]).
//!
//! Every command that changes the sequences runs through [`crate::queue`] (kNVSE's
//! `QueueScriptAnimOperation`) except BlendToAnim, ForcePlayIdle and PlayGroupAlt, which kNVSE
//! runs at once. Each switch it makes is declared to the Animation's current [`crate::switch`];
//! a play is tracked by [`crate::extra`].
//!
//! kNVSE replaces `NiControllerSequence::Deactivate` and the interpolator attach with its own
//! (`nihooks.cpp`); the port calls the game's. `ApplyFootIK` (ragdoll foot IK after
//! PlayAnimationPath, behind the game's `bUseRagdollAnimFootIK`) is not built.

use crate::commands::{p, Command, FLOAT, INT, STRING};
use crate::extra::{handle, Player};
use crate::playing::{
    anim_data, first_person_animation, for_actor, is_actor, player_in_first_person,
    process_animation, ANIMATION_MANAGER, REFR_GET_ANIMATION, SEQUENCE_ANIM_GROUP, SEQUENCE_OWNER,
    SEQUENCE_STATE, SEQUENCE_TEXT_KEYS, SEQUENCE_WEIGHT, STATE_INACTIVE,
};
use crate::queue::{actor_by_id, run_or_queue};
use crate::seam::{FORM_ID, PLAYER_SINGLETON};
use crate::State;
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::{handled, CommandArgs};

/// The opcodes: the registered ones (`0x3920` plus the place in `RegisterCommands`), then the
/// builder's (`0x3929` plus the place in `CreateCommands`).
pub const FORCE_PLAY_IDLE: u32 = 0x3920;
pub const PLAY_ANIMATION_PATH: u32 = 0x3923;
pub const PLAY_GROUP_ALT: u32 = 0x3926;
pub const ACTIVATE_ANIM: u32 = 0x3933;
pub const DEACTIVATE_ANIM: u32 = 0x3934;
pub const CROSS_FADE_ANIMS: u32 = 0x3935;
pub const BLEND_TO_ANIM_FROM_POSE: u32 = 0x3936;
pub const BLEND_TO_ANIM: u32 = 0x3937;
pub const QUEUE_NEXT_ANIM: u32 = 0x393d;
pub const IS_ANIM_QUEUED: u32 = 0x393e;

/// `NiControllerSequence::Activate` (`00a34f20`, thiscall: priority, start over, weight, ease-in,
/// time sync, transition).
pub(crate) const SEQUENCE_ACTIVATE: u32 = 0x00a3_4f20;
/// `NiControllerManager::DeactivateSequence` (`0047b220`: sequence, ease-out).
pub(crate) const DEACTIVATE_SEQUENCE: u32 = 0x0047_b220;
/// `NiControllerManager::CrossFade` (`00a2e280`: source, destination, duration, priority, start
/// over, weight, time sync).
pub(crate) const CROSS_FADE: u32 = 0x00a2_e280;
/// `NiControllerManager::BlendFromPose` (`00a2f800`: sequence, destination frame, duration,
/// priority, time sync).
pub(crate) const BLEND_FROM_POSE: u32 = 0x00a2_f800;
/// `NiControllerSequence::StartBlend` (`00a350d0`: destination, duration, destination frame,
/// priority, source weight, destination weight, time sync).
pub(crate) const START_BLEND: u32 = 0x00a3_50d0;
/// `Animation::PlayIdle` (`00497f20`, thiscall: idle, actor, group flags, 3) and
/// `BaseProcess::SetQueuedIdleForm` (virtual `+0x71c`).
pub(crate) const PLAY_IDLE: u32 = 0x0049_7f20;
pub(crate) const PROCESS_SET_QUEUED_IDLE_FORM: u32 = 0x71c;
/// `Actor::GetAnimGroupId`-like lookup kNVSE calls (`00897910`, thiscall: group, weapon info,
/// false, animation) and `Animation::PlayAnimGroup` (`00494740`: group, flags, -1, -1).
pub(crate) const GET_ACTOR_ANIM_GROUP_ID: u32 = 0x0089_7910;
pub(crate) const PLAY_ANIM_GROUP: u32 = 0x0049_4740;
/// `Setting::GetValue` (`00403e20`, thiscall on the setting: its value) and the settings
/// `fAnimationDefaultBlend`, `fAnimationMult`.
pub(crate) const SETTING_VALUE: u32 = 0x0040_3e20;
pub(crate) const ANIMATION_DEFAULT_BLEND: u32 = 0x011c_56fc;
pub(crate) const ANIMATION_MULT: u32 = 0x011c_5724;
/// `TESAnimGroup`: `blend`, `blendIn`, `blendOut` (frames at 30 a second).
const GROUP_BLEND: u32 = 0x29;
const GROUP_BLEND_IN: u32 = 0x2a;
const GROUP_BLEND_OUT: u32 = 0x2b;
/// `NiControllerSequence +0x24`: its cycle type (`LOOP` 0).
const SEQUENCE_CYCLE_TYPE: u32 = 0x24;
/// `NiTextKeyExtraData`: its key count (`+0xc`), keys (`+0x10`; 8 bytes: time, text).
const KEY_COUNT: u32 = 0xc;
const KEY_ITEMS: u32 = 0x10;
const KEY_SIZE: u32 = 8;
/// `Actor +0x68` its process; `TESForm +0x4` its type, `kFormType_TESIdleForm`.
const ACTOR_PROCESS: u32 = 0x68;
const FORM_TYPE_IDLE: u8 = 0x48;
/// `kParamType_AnimationGroup`.
const ANIM_GROUP: u32 = 0x0a;
/// The longest path kNVSE's buffers take (`char[0x400]`).
const PATH_MAX: usize = 0x3ff;
/// kNVSE's "not given": `INVALID_TIME` (`-NI_INFINITY`) and `FLT_MIN`.
const INVALID_TIME: f32 = -f32::MAX;
const UNSET: f32 = f32::MIN_POSITIVE;

/// `GetIniFloat(setting)`.
fn ini_float(e: &mut Engine, setting: u32) -> f32 {
    let value = e.call(SETTING_VALUE, &args![setting]).u32();
    if value == 0 {
        0.0
    } else {
        e.mem.f32(value)
    }
}

/// Whether the sequence's text keys have one named `noBlend` (`FindFirstByName`).
fn has_no_blend(e: &Engine, anim: u32) -> bool {
    let data = e.mem.u32(anim + SEQUENCE_TEXT_KEYS);
    if data == 0 {
        return false;
    }
    let items = e.mem.u32(data + KEY_ITEMS);
    (0..e.mem.u32(data + KEY_COUNT)).any(|i| {
        let text = e.mem.u32(items + KEY_SIZE * i + 4);
        text != 0 && e.mem.cstr(text) == b"noBlend"
    })
}

/// The group's blend fields (`blend`, `blendIn`, `blendOut`), none without a group.
fn blends(e: &Engine, anim: u32) -> Option<(u8, u8, u8)> {
    let group = e.mem.u32(anim + SEQUENCE_ANIM_GROUP);
    (group != 0).then(|| {
        (
            e.mem.u8(group + GROUP_BLEND),
            e.mem.u8(group + GROUP_BLEND_IN),
            e.mem.u8(group + GROUP_BLEND_OUT),
        )
    })
}

/// `GetDefaultBlendTime(dest, source)`: 0 for a `noBlend` key; the larger of the destination's
/// blend in and the source's blend out in frames, else the game's default blend, divided by
/// `fAnimationMult`.
pub(crate) fn default_blend_time(e: &mut Engine, dest: u32, source: u32) -> f32 {
    if has_no_blend(e, dest) {
        return 0.0;
    }
    let mult = ini_float(e, ANIMATION_MULT);
    let default = ini_float(e, ANIMATION_DEFAULT_BLEND) / mult;
    let Some((blend, blend_in, _)) = blends(e, dest) else {
        return default;
    };
    let source_out = if source == 0 {
        0.0
    } else {
        blends(e, source).map_or(0.0, |(b, _, out)| f32::from(b.max(out)))
    };
    let dest_in = f32::from(blend.max(blend_in));
    let value = if dest_in > source_out {
        dest_in
    } else if source_out > 0.0 {
        source_out
    } else {
        return default;
    };
    if value == 0.0 {
        return default;
    }
    value / 30.0 / mult
}

/// `GetDefaultBlendOutTime(dest)`: as [`default_blend_time`] with the group's blend out alone.
fn default_blend_out_time(e: &mut Engine, dest: u32) -> f32 {
    if has_no_blend(e, dest) {
        return 0.0;
    }
    let mult = ini_float(e, ANIMATION_MULT);
    let default = ini_float(e, ANIMATION_DEFAULT_BLEND) / mult;
    let Some((blend, _, blend_out)) = blends(e, dest) else {
        return default;
    };
    let out = blend.max(blend_out);
    if out == 0 {
        return default;
    }
    f32::from(out) / 30.0 / mult
}

/// `BSAnimGroupSequence::GetEaseInTime`.
pub(crate) fn ease_in_time(e: &mut Engine, anim: u32) -> f32 {
    default_blend_time(e, anim, 0)
}

/// `BSAnimGroupSequence::GetEaseOutTime`.
pub(crate) fn ease_out_time(e: &mut Engine, anim: u32) -> f32 {
    default_blend_out_time(e, anim)
}

/// `NiControllerSequence::Activate(priority, startOver, weight, easeIn, timeSync, false)`.
pub(crate) fn activate(
    e: &mut Engine,
    anim: u32,
    priority: i32,
    start_over: bool,
    weight: f32,
    ease_in: f32,
    time_sync: u32,
) -> bool {
    e.call(
        SEQUENCE_ACTIVATE,
        &args![
            anim,
            priority as u32,
            u32::from(start_over),
            weight.to_bits(),
            ease_in.to_bits(),
            time_sync,
            0u32
        ],
    )
    .bool()
}

/// `NiControllerManager::DeactivateSequence(manager, anim, easeOut)`.
fn deactivate_sequence(e: &mut Engine, manager: u32, anim: u32, ease_out: f32) -> bool {
    e.call(
        DEACTIVATE_SEQUENCE,
        &args![manager, anim, ease_out.to_bits()],
    )
    .u32()
        & 0xff
        != 0
}

fn path_of(read: &Read, i: usize) -> Vec<u8> {
    let mut path = read.text(i).to_ascii_lowercase();
    path.truncate(PATH_MAX);
    path
}

/// An `int` argument that defaults to -1.
fn signed(read: &Read, i: usize) -> i32 {
    read.int(i, u32::MAX) as i32
}

/// The calling actor (`DYNAMIC_CAST(thisObj, Actor)`), 0 for none.
fn actor_of(e: &Engine, a: &CommandArgs) -> u32 {
    if is_actor(e, a.this_obj) {
        a.this_obj
    } else {
        0
    }
}

/// `-1` resolved (`IsPlayerInFirstPerson`).
fn resolve_pov(e: &Engine, actor: u32, first_person: i32) -> i32 {
    if first_person == -1 {
        i32::from(player_in_first_person(e, actor))
    } else {
        first_person
    }
}

/// `FindOrLoadAnim(actor, path, firstPerson)` for an optional path: `Some(0)` for none given,
/// `None` when one is given and does not load.
fn optional(e: &mut Engine, actor: u32, path: &[u8], first_person: i32) -> Option<u32> {
    if path.is_empty() {
        return Some(0);
    }
    match crate::loading::find_or_load_for_actor(e, actor, path, first_person != 0) {
        0 => None,
        anim => Some(anim),
    }
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: ForcePlayIdle.
/// `ForcePlayIdle idle [pov]`: the idle queued on the process (so `IsIdlePlayingEx` sees it) and
/// played on the Animation of the point of view (`GetAnimDataForPov`), with its group flags and
/// 3, as the game plays a queued idle.
fn force_play_idle(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    // kNVSE reads the actor's process without checking the reference is one.
    if !read.ok || !is_actor(e, a.this_obj) {
        return handled(true);
    }
    let actor = a.this_obj;
    let process = e.mem.u32(actor + ACTOR_PROCESS);
    let idle = read.form(0);
    if process == 0 || idle == 0 || e.mem.u8(idle + crate::seam::FORM_TYPE) != FORM_TYPE_IDLE {
        return handled(true);
    }
    let pov = read.int(1, 0);
    e.vcall(process, PROCESS_SET_QUEUED_IDLE_FORM, &args![idle]);
    let animation = crate::actions::anim_data_for_pov(e, pov, actor);
    if animation == 0 {
        return handled(true);
    }
    let flags = e.mem.u32(idle + crate::actions::IDLE_GROUP_FLAGS) & 0x3f;
    e.call(PLAY_IDLE, &args![animation, idle, actor, flags, 3u32]);
    a.set_result(e, 1.0);
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: PlayAnimationPath.
/// `PlayAnimationPath path [firstPerson]`: the sequence (loaded when needed) started over from
/// its beginning with its own weight and ease-in; a looping one plays until something stops it, any
/// other until its end key, then it is eased out.
fn play_animation_path(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    let actor = actor_of(e, &a);
    if !read.ok || actor == 0 {
        return handled(true);
    }
    let path = path_of(&read, 0);
    let first_person = signed(&read, 1);
    let actor_id = e.mem.u32(actor + FORM_ID);
    let op = Box::new(move |e: &mut Engine| {
        let actor = actor_by_id(e, actor_id);
        let animation = if actor == 0 {
            0
        } else {
            anim_data(e, actor, first_person)
        };
        if animation == 0 {
            return 0.0;
        }
        let anim = crate::loading::find_or_load(e, animation, &path);
        if anim == 0 {
            return 0.0;
        }
        if e.mem.u32(anim + SEQUENCE_STATE) != STATE_INACTIVE {
            let manager = e.mem.u32(animation + ANIMATION_MANAGER);
            deactivate_sequence(e, manager, anim, 0.0);
        }
        let ease_in = ease_in_time(e, anim);
        let weight = e.mem.f32(anim + SEQUENCE_WEIGHT);
        if !activate(e, anim, 0, true, weight, ease_in, 0) {
            return 0.0;
        }
        crate::switch::current(e, animation).add(e, anim);
        let player = if e.mem.u32(anim + SEQUENCE_CYCLE_TYPE) != 0 {
            Player::ScriptToEnd
        } else {
            Player::Script
        };
        handle(e, animation, anim, player);
        // `startInReloadTargets` (read by kNVSE's reload fixes, not built) is not kept.
        1.0
    });
    run_or_queue(e, actor, &a, op);
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: PlayGroupAlt.
/// `PlayGroupAlt group [flags]`: the actor's full group for the base group played with the flags
/// (1 by default).
fn play_group_alt(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    let actor = actor_of(e, &a);
    if !read.ok || actor == 0 {
        return handled(true);
    }
    // kNVSE reads the group into an `int` it never set: its 16 bits, the rest left as found.
    let minor = read.short(0, 0);
    let flags = read.int(1, 1);
    let group = e
        .call(
            GET_ACTOR_ANIM_GROUP_ID,
            &args![actor, minor, 0u32, 0u32, 0u32],
        )
        .u16();
    if group == 0xff {
        return handled(true);
    }
    let animation = e.vcall(actor, REFR_GET_ANIMATION, &args![]).u32();
    let played = e
        .call(
            PLAY_ANIM_GROUP,
            &args![animation, u32::from(group), flags, u32::MAX, u32::MAX],
        )
        .u32();
    if played != 0 {
        a.set_result(e, 1.0);
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: ActivateAnim.
/// `ActivateAnim path [firstPerson] [priority] [startOver] [weight] [easeIn] [timeSyncPath]`:
/// the sequence (loaded when needed) activated in its manager; by default with its own weight and
/// its group's ease-in (0 when its group gives no blend), deactivated first when it plays.
fn activate_anim(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    let actor = actor_of(e, &a);
    if !read.ok || actor == 0 {
        return handled(true);
    }
    let path = path_of(&read, 0);
    let first_person = resolve_pov(e, actor, signed(&read, 1));
    let priority = read.int(2, 0) as i32;
    let start_over = read.int(3, 1) != 0;
    let weight = read.float(4, INVALID_TIME);
    let ease_in = read.float(5, INVALID_TIME);
    let sync_path = path_of(&read, 6);
    let actor_id = e.mem.u32(actor + FORM_ID);
    let op = Box::new(move |e: &mut Engine| {
        let actor = actor_by_id(e, actor_id);
        if actor == 0 {
            return 0.0;
        }
        let anim = crate::loading::find_or_load_for_actor(e, actor, &path, first_person != 0);
        if anim == 0 {
            return 0.0;
        }
        let weight = if weight == INVALID_TIME {
            e.mem.f32(anim + SEQUENCE_WEIGHT)
        } else {
            weight
        };
        let ease_in = if ease_in != INVALID_TIME {
            ease_in
        } else if blends(e, anim).is_some_and(|(b, i, _)| i != 0 || b != 0) {
            ease_in_time(e, anim)
        } else {
            0.0
        };
        let Some(sync) = optional(e, actor, &sync_path, first_person) else {
            return 0.0;
        };
        let animation = anim_data(e, actor, first_person);
        let manager = e.mem.u32(anim + SEQUENCE_OWNER);
        if e.mem.u32(anim + SEQUENCE_STATE) != STATE_INACTIVE {
            deactivate_sequence(e, manager, anim, 0.0);
        }
        let ok = e
            .call(
                crate::sequences::ACTIVATE_SEQUENCE,
                &args![
                    manager,
                    anim,
                    priority as u32,
                    u32::from(start_over),
                    weight.to_bits(),
                    ease_in.to_bits(),
                    sync
                ],
            )
            .u32()
            & 0xff
            != 0;
        crate::switch::current(e, animation).add(e, anim);
        if ok {
            handle(e, animation, anim, Player::Script);
        }
        f64::from(u8::from(ok))
    });
    run_or_queue(e, actor, &a, op);
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: DeactivateAnim.
/// `DeactivateAnim path [easeOut]`: the actor's playing sequence of that path deactivated in its
/// manager; by default over its group's ease-out (0 when its group gives no blend). An additive
/// sequence's blend interpolators stop adding first.
fn deactivate_anim(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    let actor = actor_of(e, &a);
    if !read.ok || actor == 0 {
        return handled(true);
    }
    let path = path_of(&read, 0);
    let ease_out = read.float(1, INVALID_TIME);
    let actor_id = e.mem.u32(actor + FORM_ID);
    let op = Box::new(move |e: &mut Engine| {
        let actor = actor_by_id(e, actor_id);
        if actor == 0 {
            return 0.0;
        }
        let anim = for_actor(e, actor, &path);
        if anim == 0 {
            return 0.0;
        }
        let ease_out = if ease_out != INVALID_TIME {
            ease_out
        } else if blends(e, anim).is_some_and(|(b, _, o)| o != 0 || b != 0) {
            ease_out_time(e, anim)
        } else {
            0.0
        };
        if crate::additive::is_additive(e, anim) {
            crate::additive::remove_flags(e, anim);
        }
        let manager = e.mem.u32(anim + SEQUENCE_OWNER);
        let done = deactivate_sequence(e, manager, anim, ease_out);
        let animation = crate::attributes::anim_data_for_anim(e, actor, anim);
        crate::switch::current(e, animation).add(e, anim);
        f64::from(u8::from(done))
    });
    run_or_queue(e, actor, &a, op);
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: CrossFadeAnims.
/// `CrossFadeAnims source dest [firstPerson] [easeIn] [priority] [startOver] [weight]
/// [timeSyncPath]`: the manager cross-fades from the source to the destination (deactivated
/// first when it plays); by default with the destination's weight over the default blend.
fn cross_fade_anims(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    let actor = actor_of(e, &a);
    if !read.ok || actor == 0 {
        return handled(true);
    }
    let source_path = path_of(&read, 0);
    let dest_path = path_of(&read, 1);
    let first_person = resolve_pov(e, actor, signed(&read, 2));
    let ease_in = read.float(3, UNSET);
    let priority = read.int(4, 0) as i32;
    let start_over = read.int(5, 1) != 0;
    let weight = read.float(6, UNSET);
    let sync_path = path_of(&read, 7);
    let actor_id = e.mem.u32(actor + FORM_ID);
    let op = Box::new(move |e: &mut Engine| {
        let actor = actor_by_id(e, actor_id);
        if actor == 0 {
            return 0.0;
        }
        let fp = first_person != 0;
        let source = crate::loading::find_or_load_for_actor(e, actor, &source_path, fp);
        let dest = crate::loading::find_or_load_for_actor(e, actor, &dest_path, fp);
        let Some(sync) = optional(e, actor, &sync_path, first_person) else {
            return 0.0;
        };
        if source == 0 || dest == 0 {
            return 0.0;
        }
        let weight = if weight == UNSET {
            e.mem.f32(dest + SEQUENCE_WEIGHT)
        } else {
            weight
        };
        let ease_in = if ease_in == UNSET {
            default_blend_time(e, dest, source)
        } else {
            ease_in
        };
        let manager = e.mem.u32(source + SEQUENCE_OWNER);
        if e.mem.u32(dest + SEQUENCE_STATE) != STATE_INACTIVE {
            let owner = e.mem.u32(dest + SEQUENCE_OWNER);
            deactivate_sequence(e, owner, dest, 0.0);
        }
        let ok = e
            .call(
                CROSS_FADE,
                &args![
                    manager,
                    source,
                    dest,
                    ease_in.to_bits(),
                    priority as u32,
                    u32::from(start_over),
                    weight.to_bits(),
                    sync
                ],
            )
            .u32()
            & 0xff
            != 0;
        let animation = anim_data(e, actor, first_person);
        let switch = crate::switch::current(e, animation);
        switch.add(e, source);
        switch.add(e, dest);
        f64::from(u8::from(ok))
    });
    run_or_queue(e, actor, &a, op);
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: BlendToAnimFromPose.
/// `BlendToAnimFromPose path [firstPerson] [duration] [destFrame] [priority] [timeSyncPath]`:
/// the manager blends from the pose the skeleton has into the sequence at the destination frame
/// (deactivated first when it plays); by default over the default blend.
fn blend_to_anim_from_pose(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    let actor = actor_of(e, &a);
    if !read.ok || actor == 0 {
        return handled(true);
    }
    let path = path_of(&read, 0);
    let first_person = resolve_pov(e, actor, signed(&read, 1));
    let duration = read.float(2, UNSET);
    let dest_frame = read.float(3, 0.0);
    let priority = read.int(4, 0) as i32;
    let sync_path = path_of(&read, 5);
    let actor_id = e.mem.u32(actor + FORM_ID);
    let op = Box::new(move |e: &mut Engine| {
        let actor = actor_by_id(e, actor_id);
        if actor == 0 {
            return 0.0;
        }
        let anim = crate::loading::find_or_load_for_actor(e, actor, &path, first_person != 0);
        if anim == 0 {
            return 0.0;
        }
        let Some(sync) = optional(e, actor, &sync_path, first_person) else {
            return 0.0;
        };
        let duration = if duration == UNSET {
            default_blend_time(e, anim, 0)
        } else {
            duration
        };
        let manager = e.mem.u32(anim + SEQUENCE_OWNER);
        if e.mem.u32(anim + SEQUENCE_STATE) != STATE_INACTIVE {
            deactivate_sequence(e, manager, anim, 0.0);
        }
        let animation = anim_data(e, actor, first_person);
        handle(e, animation, anim, Player::Group);
        let ok = e
            .call(
                BLEND_FROM_POSE,
                &args![
                    manager,
                    anim,
                    dest_frame.to_bits(),
                    duration.to_bits(),
                    priority as u32,
                    sync
                ],
            )
            .u32()
            & 0xff
            != 0;
        f64::from(u8::from(ok))
    });
    run_or_queue(e, actor, &a, op);
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: BlendToAnim.
/// `BlendToAnim source dest [firstPerson] [duration] [destFrame] [sourceWeight] [destWeight]
/// [priority] [timeSyncPath]`: the source blends into the destination (deactivated first when it
/// plays), at once (kNVSE does not queue this one); by default over the default blend with each
/// sequence's own weight.
fn blend_to_anim(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    let actor = actor_of(e, &a);
    if !read.ok || actor == 0 {
        return handled(true);
    }
    let first_person = resolve_pov(e, actor, signed(&read, 2));
    let fp = first_person != 0;
    let source = crate::loading::find_or_load_for_actor(e, actor, &path_of(&read, 0), fp);
    let dest = crate::loading::find_or_load_for_actor(e, actor, &path_of(&read, 1), fp);
    if source == 0 || dest == 0 {
        return handled(true);
    }
    let Some(sync) = optional(e, actor, &path_of(&read, 8), first_person) else {
        return handled(true);
    };
    let mut duration = read.float(3, UNSET);
    let dest_frame = read.float(4, 0.0);
    let mut source_weight = read.float(5, UNSET);
    let mut dest_weight = read.float(6, UNSET);
    let priority = read.int(7, 0) as i32;
    if duration == UNSET {
        duration = default_blend_time(e, dest, source);
    }
    if source_weight == UNSET {
        source_weight = e.mem.f32(source + SEQUENCE_WEIGHT);
    }
    if dest_weight == UNSET {
        dest_weight = e.mem.f32(dest + SEQUENCE_WEIGHT);
    }
    if e.mem.u32(dest + SEQUENCE_STATE) != STATE_INACTIVE {
        let owner = e.mem.u32(dest + SEQUENCE_OWNER);
        deactivate_sequence(e, owner, dest, 0.0);
    }
    let animation = anim_data(e, actor, first_person);
    handle(e, animation, dest, Player::Group);
    let ok = e
        .call(
            START_BLEND,
            &args![
                source,
                dest,
                duration.to_bits(),
                dest_frame.to_bits(),
                priority as u32,
                source_weight.to_bits(),
                dest_weight.to_bits(),
                sync
            ],
        )
        .u32()
        & 0xff
        != 0;
    a.set_result(e, f64::from(u8::from(ok)));
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: QueueNextAnim.
/// `QueueNextAnim path [firstPerson]`: the sequence (loaded when needed) plays in place of its
/// group's next start on that Animation. 1 when queued (a sequence without a group is not).
fn queue_next_anim(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    let actor = actor_of(e, &a);
    if !read.ok || actor == 0 {
        return handled(true);
    }
    let path = path_of(&read, 0);
    let first_person = resolve_pov(e, actor, signed(&read, 1));
    let actor_id = e.mem.u32(actor + FORM_ID);
    let op = Box::new(move |e: &mut Engine| {
        let actor = actor_by_id(e, actor_id);
        if actor == 0 {
            return 0.0;
        }
        let animation = anim_data(e, actor, first_person);
        if animation == 0 {
            return 0.0;
        }
        let anim = crate::loading::find_or_load(e, animation, &path);
        let Some(group) = (anim != 0)
            .then(|| crate::playing::group_id(e, anim))
            .flatten()
        else {
            return 0.0;
        };
        e.ext::<State>()
            .anims
            .entry(animation)
            .or_default()
            .queued
            .push((group, anim));
        crate::sync_queued(e);
        1.0
    });
    run_or_queue(e, actor, &a, op);
    handled(true)
}

/// `GetQueuedAnim(animData, group)`: the oldest sequence queued for the full group, taken off
/// the queue.
pub(crate) fn take_queued(e: &mut Engine, animation: u32, group: u16) -> Option<u32> {
    if e.ext_free::<crate::Active>().queued() == 0 {
        return None;
    }
    let anim = {
        let queued = &mut e.ext::<State>().anims.get_mut(&animation)?.queued;
        let at = queued.iter().position(|&(g, _)| g == group)?;
        queued.remove(at).1
    };
    crate::sync_queued(e);
    Some(anim)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: IsAnimQueued.
/// `IsAnimQueued path`: 1 when the actor's sequence of that path is queued on its Animation (the
/// process's, or for the player the first-person one when that owns it).
fn is_anim_queued(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    let actor = actor_of(e, &a);
    if !read.ok || actor == 0 || e.mem.u32(actor + ACTOR_PROCESS) == 0 {
        return handled(true);
    }
    let anim = for_actor(e, actor, &path_of(&read, 0));
    if anim == 0 || e.mem.u32(anim + SEQUENCE_ANIM_GROUP) == 0 {
        return handled(true);
    }
    let owner = e.mem.u32(anim + SEQUENCE_OWNER);
    let mut animation = process_animation(e, actor);
    if e.mem.u32(animation + ANIMATION_MANAGER) != owner {
        let player: u32 = e.global(PLAYER_SINGLETON);
        let first = first_person_animation(e, player);
        if actor != player || owner != e.mem.u32(first + ANIMATION_MANAGER) {
            return handled(true);
        }
        animation = first;
    }
    let queued = e
        .ext::<State>()
        .anims
        .get(&animation)
        .is_some_and(|s| s.queued.iter().any(|&(_, q)| q == anim));
    if queued {
        a.set_result(e, 1.0);
    }
    handled(true)
}

/// `kParams_OneForm_OneOptionalInt`, `kParams_PlayAnimationPath`, `kParams_PlayGroupAlt`.
const IDLE_PARAMS: &[Param] = &[p("form", 0x3d, false), p("int", INT, true)];
const PATH_PARAMS: &[Param] = &[p("path", STRING, false), p("first person", INT, true)];
const GROUP_PARAMS: &[Param] = &[
    p("anim group", ANIM_GROUP, false),
    p("play immediately", INT, true),
];
const ACTIVATE_PARAMS: &[Param] = &[
    p("anim sequence path", STRING, false),
    p("bIsFirstPerson", INT, true),
    p("iPriority", INT, true),
    p("bStartOver", INT, true),
    p("fWeight", FLOAT, true),
    p("fEaseInTime", FLOAT, true),
    p("time sync sequence path", STRING, true),
];
const DEACTIVATE_PARAMS: &[Param] = &[
    p("anim sequence path", STRING, false),
    p("fEaseOutTime", FLOAT, true),
];
const CROSS_FADE_PARAMS: &[Param] = &[
    p("source sequence path", STRING, false),
    p("dest sequence path", STRING, false),
    p("bFirstPerson", INT, true),
    p("fEaseInTime", FLOAT, true),
    p("iPriority", INT, true),
    p("bStartOver", INT, true),
    p("fWeight", FLOAT, true),
    p("time sync sequence path", STRING, true),
];
const FROM_POSE_PARAMS: &[Param] = &[
    p("sequence path", STRING, false),
    p("bFirstPerson", INT, true),
    p("fDuration", FLOAT, true),
    p("fDestFrame", FLOAT, true),
    p("iPriority", INT, true),
    p("time sync sequence path", STRING, true),
];
const BLEND_PARAMS: &[Param] = &[
    p("source sequence path", STRING, false),
    p("dest sequence path", STRING, false),
    p("bFirstPerson", INT, true),
    p("fDuration", FLOAT, true),
    p("fDestFrame", FLOAT, true),
    p("fSourceWeight", FLOAT, true),
    p("fDestWeight", FLOAT, true),
    p("iPriority", INT, true),
    p("time sync sequence path", STRING, true),
];
const QUEUE_PARAMS: &[Param] = &[p("sAnimPath", STRING, false), p("bFirstPerson", INT, true)];
const IS_QUEUED_PARAMS: &[Param] = &[p("sAnimPath", STRING, false)];

pub(crate) fn commands() -> Vec<Command> {
    let c = |opcode, name, params, execute: AbiFn| Command {
        opcode,
        name,
        params,
        execute,
        returns: Returns::Default,
    };
    vec![
        c(
            FORCE_PLAY_IDLE,
            "ForcePlayIdle",
            IDLE_PARAMS,
            force_play_idle,
        ),
        c(
            PLAY_ANIMATION_PATH,
            "PlayAnimationPath",
            PATH_PARAMS,
            play_animation_path,
        ),
        c(PLAY_GROUP_ALT, "PlayGroupAlt", GROUP_PARAMS, play_group_alt),
        c(
            ACTIVATE_ANIM,
            "ActivateAnim",
            ACTIVATE_PARAMS,
            activate_anim,
        ),
        c(
            DEACTIVATE_ANIM,
            "DeactivateAnim",
            DEACTIVATE_PARAMS,
            deactivate_anim,
        ),
        c(
            CROSS_FADE_ANIMS,
            "CrossFadeAnims",
            CROSS_FADE_PARAMS,
            cross_fade_anims,
        ),
        c(
            BLEND_TO_ANIM_FROM_POSE,
            "BlendToAnimFromPose",
            FROM_POSE_PARAMS,
            blend_to_anim_from_pose,
        ),
        c(BLEND_TO_ANIM, "BlendToAnim", BLEND_PARAMS, blend_to_anim),
        c(
            QUEUE_NEXT_ANIM,
            "QueueNextAnim",
            QUEUE_PARAMS,
            queue_next_anim,
        ),
        c(
            IS_ANIM_QUEUED,
            "IsAnimQueued",
            IS_QUEUED_PARAMS,
            is_anim_queued,
        ),
    ]
}

#[cfg(test)]
#[path = "play_tests.rs"]
mod tests;
