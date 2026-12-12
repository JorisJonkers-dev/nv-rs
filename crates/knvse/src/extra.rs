// SPDX-License-Identifier: GPL-3.0-only
//! The plays kNVSE tracks while they last, the custom animation groups' scripts that run for
//! them every frame, and the commands that register those scripts and name the play they run for.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`): `commands_animation.cpp`
//! (`HandleExtraOperations`, `AnimTime::~AnimTime`, `HandleOnAnimDataDelete`, the commands
//! `CreateCommands` builds for RegisterCustomAnimGroup, ThisAnim and ThisAnimDir),
//! `commands_animation.h` (`AnimTime`), `main.cpp` (`HandleCustomTextKeys`, `IsPlaying`,
//! `RunCustomAnimGroupScripts`, `SetThisAnimScriptPath`, `IsActorInvalid`, `g_customAnimGroups`).
//!
//! A play is tracked from when kNVSE starts a sequence (an override set's file, a queued
//! sequence, the script commands) while something must happen during it: here, a KF in a folder
//! that has custom group files (`<name>__<group>.kf` beside it) runs the scripts registered for
//! those groups every frame, with `ThisAnim` naming the sequence. Once a frame, on xNVSE's
//! `MainGameLoop` outside the menus, a play ends when its actor is gone, dead or without 3D, when
//! its sequence stopped (or, for a group's play, another took its section), or when a play a
//! script started to its end reached its end key; its clean-up scripts run, and a play a script
//! owns to its end is eased out (`~AnimTime`).
//!
//! What is not built (`HandleExtraOperations` reads them from the KF's text keys, through
//! `TextKeys`, and they need their own modules): the script lines and calls, sounds, ammo, burst,
//! spawn and allow-attack keys, `respectEndKey`, `interruptLoop`, `noBlend`, the looping reload
//! pause fix, the legacy time of `sLegacyAnimTimePaths` and the additive overlays an override set
//! plays (`AdditiveManager::PlayManagedAdditiveAnim`).

use crate::commands::{p, Command, STRING};
use crate::playing::{
    first_person_animation, is_actor, name_of, ANIMATION_SEQUENCES, SEQUENCE_ANIM_GROUP,
    SEQUENCE_STATE, STATE_INACTIVE,
};
use crate::seam::{FORM_ID, FORM_TYPE, PLAYER_SINGLETON};
use crate::switch::{EASE_IN, EASE_OUT, TRANS_DEST, TRANS_SOURCE};
use crate::State;
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::{handled, CommandArgs};
use std::collections::BTreeSet;

/// The opcodes (`0x3929` plus the place in `CreateCommands`).
pub const REGISTER_CUSTOM_ANIM_GROUP: u32 = 0x393c;
pub const THIS_ANIM: u32 = 0x394a;
pub const THIS_ANIM_DIR: u32 = 0x394b;

/// `Interface::IsInMenuMode` (`00702360`, cdecl).
const IS_IN_MENU_MODE: u32 = 0x0070_2360;
/// `TESObjectREFR::IsDead(notEssential)` (virtual `+0x22c`), `Get3D` (virtual `+0x1d0`);
/// `TESForm +0x8` its flags, `kFlags_Deleted`; `Actor +0x68` its process.
const REFR_IS_DEAD: u32 = 0x22c;
const REFR_GET_3D: u32 = 0x1d0;
const FORM_FLAGS: u32 = 0x8;
const FLAG_DELETED: u32 = 0x20;
const ACTOR_PROCESS: u32 = 0x68;
/// `NiControllerSequence +0x30`: its end key time; `Deactivate` (virtual `+0x8c`).
const SEQUENCE_END_KEY_TIME: u32 = 0x30;
pub(crate) const SEQUENCE_DEACTIVATE: u32 = 0x8c;
/// The game's group infos (`g_animGroupInfos`, 0x24 bytes each, the sequence type at `+8`).
const GROUP_INFOS: u32 = 0x0119_77d8;
const GROUP_INFO_SIZE: u32 = 0x24;
const GROUP_INFO_SEQUENCE_TYPE: u32 = 0x8;
/// `kFormType_Script`.
const FORM_TYPE_SCRIPT: u8 = 0x11;
/// The longest name kNVSE's buffer takes (`char name[0x400]`).
const NAME_MAX: usize = 0x3ff;

/// Who plays a tracked sequence, which decides when the play ends (`AnimTime::Player`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Player {
    /// The engine's groups, or kNVSE in their place: until another sequence takes the section.
    #[default]
    Group,
    /// ActivateAnim, a looping PlayAnimationPath: until it is inactive.
    Script,
    /// PlayAnimationPath, not looping: until its end key, then deactivated.
    ScriptToEnd,
}

/// A tracked play (`AnimTime`, the fields built here).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AnimTime {
    pub actor_id: u32,
    /// The Animation it plays on; the entry goes with it.
    pub animation: u32,
    pub anim: u32,
    pub first_person: bool,
    pub player: Player,
    /// The KF's folder has custom group files.
    pub custom_groups: bool,
    /// The clean-up scripts to run when the play ends, with the custom group file each ran for.
    pub clean_up: BTreeSet<(u32, Vec<u8>)>,
}

/// `HandleExtraOperations(animData, anim, player)`: the play tracked when kNVSE has something to
/// do while it lasts; a player other than `Group` is noted (a group's start keeps who started
/// it). Whether it is tracked.
pub fn handle(e: &mut Engine, animation: u32, anim: u32, player: Player) -> bool {
    if anim == 0 || animation == 0 {
        return false;
    }
    let name = name_of(e, anim);
    let custom = {
        let base = crate::names::base_path(&name);
        e.ext::<State>().registry.has_custom_group_paths(base)
    };
    let tracked = e.ext::<State>().times.contains_key(&anim);
    if !custom && !tracked && player == Player::Group {
        return false;
    }
    let actor = e.mem.u32(animation + crate::seam::ANIMATION_ACTOR);
    let actor_id = if actor == 0 {
        0
    } else {
        e.mem.u32(actor + FORM_ID)
    };
    let pov: u32 = e.global(PLAYER_SINGLETON);
    let first_person = pov != 0 && animation == first_person_animation(e, pov);
    let times = &mut e.ext::<State>().times;
    let t = times.entry(anim).or_insert_with(|| AnimTime {
        actor_id,
        animation,
        anim,
        first_person,
        ..AnimTime::default()
    });
    if custom {
        t.custom_groups = true;
    }
    if player != Player::Group {
        t.player = player;
    }
    true
}

/// Calls `script` on `this_obj` with the custom group file's path (a text) and the point of view
/// (`g_script->CallFunctionAlt(script, actor, 2, path, firstPerson)`).
#[cfg(not(test))]
fn call_script(e: &mut Engine, script: u32, this_obj: u32, path: &[u8], first_person: bool) {
    let size = (path.len() as u32 + 4) & !3;
    e.with_stack(size, |e, text| {
        e.mem.write(text.addr(), path);
        e.mem.set_u8(text.addr() + path.len() as u32, 0);
        let args = vec![text.addr(), u32::from(first_person)];
        nvse::functions::call(
            e,
            nvse::functions::Caller::internal(script, this_obj, 0, args),
        );
    });
}

/// A script call the tests saw: the script, the reference, the path, the point of view and what
/// `ThisAnim` answered then.
#[cfg(test)]
pub(crate) type Called = (u32, u32, Vec<u8>, bool, Vec<u8>);

#[cfg(test)]
thread_local! {
    static CALLS: std::cell::RefCell<Vec<Called>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The tests' stand-in: the call recorded, with the sequence `ThisAnim` names during it.
#[cfg(test)]
fn call_script(e: &mut Engine, script: u32, this_obj: u32, path: &[u8], first_person: bool) {
    let this_anim = e.ext::<State>().this_anim.clone();
    CALLS.with(|c| {
        c.borrow_mut()
            .push((script, this_obj, path.to_vec(), first_person, this_anim))
    });
}

/// The script calls since the last look.
#[cfg(test)]
pub(crate) fn calls() -> Vec<Called> {
    CALLS.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

/// `NiControllerSequence::Deactivate(easeOut, transition)` (virtual).
pub(crate) fn deactivate(e: &mut Engine, anim: u32, ease_out: f32) -> bool {
    e.vcall(anim, SEQUENCE_DEACTIVATE, &args![ease_out.to_bits(), 0u32])
        .bool()
}

/// `~AnimTime`: a play a script owns to its end is eased out (its additive flags cleared first),
/// unless it is easing out already.
fn ended(e: &mut Engine, t: &AnimTime) {
    if t.player != Player::ScriptToEnd {
        return;
    }
    let state = e.mem.u32(t.anim + SEQUENCE_STATE);
    if state == EASE_OUT || state == TRANS_SOURCE {
        return;
    }
    if crate::additive::is_additive(e, t.anim) {
        crate::additive::remove_flags(e, t.anim);
    }
    let ease_out = crate::play::ease_out_time(e, t.anim);
    deactivate(e, t.anim, ease_out);
}

/// Every tracked play dropped (`g_timeTrackedAnims.clear()`, `kNVSEReset`): no clean-up scripts.
pub(crate) fn drop_all(e: &mut Engine) {
    let times = std::mem::take(&mut e.ext::<State>().times);
    for t in times.values() {
        ended(e, t);
    }
}

/// `HandleOnAnimDataDelete`: the plays of a torn-down Animation are no longer tracked (nothing
/// runs; the Animation's sequences go with it).
pub(crate) fn forget_animation(e: &mut Engine, animation: u32) {
    e.ext::<State>()
        .times
        .retain(|_, t| t.animation != animation);
}

/// `IsActorInvalid`: no actor, dead (counting the dying), deleted, no process or no 3D.
fn actor_invalid(e: &mut Engine, actor: u32) -> bool {
    actor == 0
        || e.vcall(actor, REFR_IS_DEAD, &args![1u32]).bool()
        || e.mem.u32(actor + FORM_FLAGS) & FLAG_DELETED != 0
        || e.mem.u32(actor + ACTOR_PROCESS) == 0
        || e.vcall(actor, REFR_GET_3D, &args![]).u32() == 0
}

/// `IsPlaying`: whoever started the sequence still plays it (it is active and, for a group's
/// play, still in its section).
fn is_playing(e: &Engine, t: &AnimTime) -> bool {
    if e.mem.u32(t.anim + SEQUENCE_STATE) == STATE_INACTIVE {
        return false;
    }
    if t.player != Player::Group {
        return true;
    }
    let group = e.mem.u32(t.anim + SEQUENCE_ANIM_GROUP);
    if group == 0 {
        return true;
    }
    let id = u32::from(e.mem.u8(group + crate::playing::ANIM_GROUP_ID));
    let kind = e
        .mem
        .u32(GROUP_INFOS + GROUP_INFO_SIZE * id + GROUP_INFO_SEQUENCE_TYPE);
    e.mem.u32(t.animation + ANIMATION_SEQUENCES + 4 * kind) == t.anim
}

/// `RunCustomAnimGroupScripts`: for each custom group file in the sequence's folder, the scripts
/// registered for its group; their clean-up scripts noted for the end of the play.
fn run_custom_group_scripts(e: &mut Engine, anim: u32, actor: u32) {
    let name = name_of(e, anim);
    let paths = {
        let base = crate::names::base_path(&name);
        e.ext::<State>().registry.custom_group_paths(base)
    };
    let first_person = e
        .ext::<State>()
        .times
        .get(&anim)
        .is_some_and(|t| t.first_person);
    for path in paths {
        let group = crate::names::custom_group(&path).to_ascii_lowercase();
        if group.is_empty() {
            continue;
        }
        let scripts = e
            .ext::<State>()
            .custom_groups
            .get(&group)
            .cloned()
            .unwrap_or_default();
        for (script, clean_up) in scripts {
            call_script(e, script, actor, &path, first_person);
            if clean_up != 0 {
                if let Some(t) = e.ext::<State>().times.get_mut(&anim) {
                    t.clean_up.insert((clean_up, path.clone()));
                }
            }
        }
    }
}

/// The play ends: its clean-up scripts, then it is dropped (`~AnimTime`), and a state it changed
/// joins its Animation's current switch.
fn erase(e: &mut Engine, anim: u32, actor: u32, animation_of_ease: u32) {
    let clean_up = e
        .ext::<State>()
        .times
        .get(&anim)
        .map(|t| t.clean_up.clone())
        .unwrap_or_default();
    for (script, path) in clean_up {
        let first_person = e
            .ext::<State>()
            .times
            .get(&anim)
            .is_some_and(|t| t.first_person);
        call_script(e, script, actor, &path, first_person);
    }
    let before = e.mem.u32(anim + SEQUENCE_STATE);
    if let Some(t) = e.ext::<State>().times.remove(&anim) {
        ended(e, &t);
    }
    if animation_of_ease != 0 && e.mem.u32(anim + SEQUENCE_STATE) != before {
        crate::switch::current(e, animation_of_ease).add(e, anim);
    }
}

/// `HandleCustomTextKeys`, once a frame outside the menus: every tracked play checked, its custom
/// groups' scripts run with `ThisAnim` naming its sequence.
pub fn update(e: &mut Engine) {
    if e.ext::<State>().times.is_empty() || e.call(IS_IN_MENU_MODE, &args![]).bool() {
        return;
    }
    let anims: Vec<u32> = e.ext::<State>().times.keys().copied().collect();
    for anim in anims {
        let Some(t) = e.ext::<State>().times.get(&anim).cloned() else {
            continue;
        };
        let form = e
            .call(crate::queue::LOOKUP_FORM_BY_ID, &args![t.actor_id])
            .u32();
        let actor = if is_actor(e, form) { form } else { 0 };
        e.ext::<State>().this_anim = name_of(e, anim);
        if actor_invalid(e, actor) {
            erase(e, anim, actor, 0);
        } else {
            if t.custom_groups {
                run_custom_group_scripts(e, anim, actor);
            }
            let end_key = e.mem.f32(anim + SEQUENCE_END_KEY_TIME);
            let state = e.mem.u32(anim + SEQUENCE_STATE);
            if !is_playing(e, &t)
                || (t.player == Player::ScriptToEnd
                    && crate::attributes::anim_time(e, anim) >= end_key
                    && state != EASE_IN
                    && state != TRANS_DEST)
            {
                erase(e, anim, actor, t.animation);
            }
        }
        e.ext::<State>().this_anim.clear();
    }
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: RegisterCustomAnimGroup.
/// `RegisterCustomAnimGroup name script [cleanUpScript]`: the script runs every frame for each
/// play of a KF whose folder has a file of the custom group `name`, the clean-up script once when
/// such a play ends. 1 when the pair was new.
fn register_custom_anim_group(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok {
        return handled(true);
    }
    let mut name = read.text(0);
    name.truncate(NAME_MAX);
    let script = read.form(1);
    let clean_up = read.form(2);
    let is_script = |e: &Engine, f: u32| f != 0 && e.mem.u8(f + FORM_TYPE) == FORM_TYPE_SCRIPT;
    // kNVSE reads `script` through `NOT_TYPE`, which answers "not a script" for none.
    if !is_script(e, script) || (clean_up != 0 && !is_script(e, clean_up)) {
        return handled(true);
    }
    let scripts = e
        .ext::<State>()
        .custom_groups
        .entry(name.to_ascii_lowercase())
        .or_default();
    if !scripts.contains(&(script, clean_up)) {
        scripts.push((script, clean_up));
        a.set_result(e, 1.0);
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: ThisAnim.
/// `ThisAnim`: the path of the sequence whose custom group scripts run now, empty elsewhere.
fn this_anim(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let path = e.ext::<State>().this_anim.clone();
    nvse::commands::string::assign_to_string_var(e, &a, &path);
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: ThisAnimDir.
/// `ThisAnimDir`: [`this_anim`]'s folder (`sv::get_file_directory`: up to and with its last
/// backslash or slash; empty without one).
fn this_anim_dir(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let path = e.ext::<State>().this_anim.clone();
    let dir = match path.iter().rposition(|&b| b == b'\\' || b == b'/') {
        Some(i) => path[..=i].to_vec(),
        None => Vec::new(),
    };
    nvse::commands::string::assign_to_string_var(e, &a, &dir);
    handled(true)
}

const ANY_FORM: u32 = 0x3d;
const REGISTER_PARAMS: &[Param] = &[
    p("name", STRING, false),
    p("script", ANY_FORM, false),
    p("clean up script", ANY_FORM, true),
];

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            opcode: REGISTER_CUSTOM_ANIM_GROUP,
            name: "RegisterCustomAnimGroup",
            params: REGISTER_PARAMS,
            execute: register_custom_anim_group,
            returns: Returns::Default,
        },
        Command {
            opcode: THIS_ANIM,
            name: "ThisAnim",
            params: &[],
            execute: this_anim,
            returns: Returns::String,
        },
        Command {
            opcode: THIS_ANIM_DIR,
            name: "ThisAnimDir",
            params: &[],
            execute: this_anim_dir,
            returns: Returns::String,
        },
    ]
}

#[cfg(test)]
#[path = "extra_tests.rs"]
mod tests;
