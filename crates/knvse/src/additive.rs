// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's additive animations: a sequence marked to be added on top of what plays, relative to
//! a reference pose, and the commands that mark it, ask for it and weigh its bones.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `additive_anims.cpp`
//! (`AdditiveManager::InitAdditiveSequence`, `IsAdditiveSequence`,
//! `RemoveAdditiveTransformsFlags`, `SetAdditiveInterpWeightMult`, `GetAdditiveInterpMetadata`),
//! `blend_smoothing.h` (`kAdditiveInterpMetadata`) and the commands `CreateCommands` builds for
//! SetAnimAdditive, IsAnimAdditive and SetAnimAdditiveInterpsWeightMult
//! (`commands_animation.cpp`); `hooks.cpp` (`GetAnimByGroupID`, the reference pose's default).
//!
//! What is not built: the blend that applies an additive sequence. kNVSE replaces
//! `NiControllerSequence::AttachInterpolators` (`00a30900`) to attach an additive sequence's
//! interpolators apart (`AttachInterpolatorsAdditive`, which also samples the reference pose:
//! `AddReferencePoseTransforms`, the only place an interpolator becomes additive) and
//! `NiBlendTransformInterpolator`'s blend to add them (`ApplyAdditiveTransforms`). Without those
//! a sequence marked additive plays as any other, and [`Interp`] records exist only where that
//! attach would have made them.

use crate::commands::{p, Command, FLOAT, INT, STRING};
use crate::playing::{
    anim_data, first_person_animation, for_actor, is_actor, player_in_first_person,
    with_fixed_string,
};
use crate::queue::{actor_by_id, run_or_queue};
use crate::seam::{FORM_ID, PLAYER_SINGLETON};
use crate::sequences::REFR_GET_3D;
use crate::State;
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::{handled, CommandArgs};

/// The opcodes (`0x3929` plus the place in `CreateCommands`).
pub const SET_ANIM_ADDITIVE: u32 = 0x3949;
pub const IS_ANIM_ADDITIVE: u32 = 0x394f;
pub const SET_ANIM_ADDITIVE_INTERPS_WEIGHT_MULT: u32 = 0x3951;

/// `NiControllerSequence`: its block count (`+0xc`) and blocks (`+0x14`, 0x10 bytes each: the
/// interpolator `+0`, the blend interpolator `+8`).
const SEQUENCE_ARRAY_SIZE: u32 = 0xc;
const SEQUENCE_INTERP_ARRAY: u32 = 0x14;
const INTERP_ITEM_SIZE: u32 = 0x10;
const ITEM_BLEND_INTERP: u32 = 0x8;
/// `NiBlendInterpolator +0xc`: its flags; kNVSE's own `HAS_ADDITIVE_TRANSFORMS_MASK`.
const BLEND_FLAGS: u32 = 0xc;
const HAS_ADDITIVE_TRANSFORMS: u8 = 0x08;
/// `AnimData +0xc`: the skeleton's `Bip01` node (`nBip01`).
const ANIMATION_BIP01: u32 = 0xc;
/// `NiAVObject`: its name (`+8`), `GetAsNiNode` (virtual `+0xc`), `GetObjectByName`
/// (virtual `+0x9c`, by `NiFixedString`); `NiNode +0x9c` its children (`NiTArray`: items `+4`,
/// the first free index, a `u16`, at `+0xa`).
const OBJECT_NAME: u32 = 0x8;
const OBJECT_AS_NODE: u32 = 0xc;
const OBJECT_BY_NAME: u32 = 0x9c;
const NODE_CHILDREN: u32 = 0x9c;
/// `kAnimGroup_Idle`.
const GROUP_IDLE: u8 = 0;
/// The longest path kNVSE's buffers take (`sv::stack_string<0x400>`).
const PATH_MAX: usize = 0x3ff;

/// `AdditiveSequenceMetadata`: what an additive sequence is added relative to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metadata {
    /// The reference pose's sequence and the time it is sampled at.
    pub reference: u32,
    pub time: f32,
    pub ignore_priorities: bool,
    pub manager: u32,
    pub first_person: bool,
}

/// `kAdditiveInterpMetadata` of an interpolator made additive on a node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interp {
    pub ignore_priorities: bool,
    /// How much of the additive transform the node takes (`weightMultiplier`).
    pub weight_mult: f32,
}

impl Default for Interp {
    fn default() -> Interp {
        Interp {
            ignore_priorities: false,
            weight_mult: 1.0,
        }
    }
}

/// `AdditiveManager::IsAdditiveSequence`.
pub fn is_additive(e: &mut Engine, sequence: u32) -> bool {
    crate::switch::data(e, sequence).is_some_and(|d| d.additive.is_some())
}

/// `AdditiveManager::RemoveAdditiveTransformsFlags`: every block's blend interpolator no longer
/// adds.
pub(crate) fn remove_flags(e: &mut Engine, sequence: u32) {
    let count = e.mem.u32(sequence + SEQUENCE_ARRAY_SIZE);
    let blocks = e.mem.u32(sequence + SEQUENCE_INTERP_ARRAY);
    for i in 0..count {
        let blend = e.mem.u32(blocks + INTERP_ITEM_SIZE * i + ITEM_BLEND_INTERP);
        if blend != 0 {
            let flags = e.mem.u8(blend + BLEND_FLAGS);
            e.mem
                .set_u8(blend + BLEND_FLAGS, flags & !HAS_ADDITIVE_TRANSFORMS);
        }
    }
}

/// `AdditiveManager::InitAdditiveSequence`: the sequence marked additive relative to the
/// reference at `time`; nothing for a sequence its manager let go.
pub(crate) fn init(
    e: &mut Engine,
    animation: u32,
    additive: u32,
    reference: u32,
    time: f32,
    ignore_priorities: bool,
) {
    let player: u32 = e.global(PLAYER_SINGLETON);
    let manager = e.mem.u32(animation + crate::playing::ANIMATION_MANAGER);
    let metadata = Metadata {
        reference,
        time,
        ignore_priorities,
        manager,
        first_person: player != 0 && animation == first_person_animation(e, player),
    };
    crate::switch::remember(e, animation, manager);
    crate::switch::with_data(e, additive, |d| d.additive = Some(metadata));
}

/// `AdditiveManager::SetAdditiveInterpWeightMult(node, interpolator, mult)`: only an
/// interpolator that is additive on the node.
pub(crate) fn set_weight_mult(e: &mut Engine, node: u32, interpolator: u32, mult: f32) {
    if let Some(item) = e.ext::<State>().interps.get_mut(&(node, interpolator)) {
        item.weight_mult = mult;
    }
}

/// `GetAnimByGroupID(animData, kAnimGroup_Idle)`: the sequence the Animation plays for its idle
/// (the nearest group it has, an override set's file first).
fn idle_sequence(e: &mut Engine, animation: u32) -> u32 {
    let nearest = crate::attributes::nearest_group(e, animation, GROUP_IDLE);
    if nearest == 0xffff {
        return 0;
    }
    crate::attributes::sequence_by_full_group(e, animation, nearest)
}

fn path_of(read: &Read, i: usize) -> Vec<u8> {
    let mut path = read.text(i).to_ascii_lowercase();
    path.truncate(PATH_MAX);
    path
}

/// `firstPerson` read as kNVSE's `int` (-1 when not given).
fn signed(read: &Read, i: usize) -> i32 {
    read.int(i, u32::MAX) as i32
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: SetAnimAdditive.
/// `SetAnimAdditive path [firstPerson] [referencePath] [time] [ignorePriorities]`: the sequence
/// (loaded when needed) marked additive relative to the reference's pose at `time` (by default
/// the Animation's idle); queued as the other animation operations.
fn set_anim_additive(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok {
        return handled(true);
    }
    let path = path_of(&read, 0);
    let mut first_person = signed(&read, 1);
    let reference_path = path_of(&read, 2);
    let time = read.float(3, 0.0);
    let ignore_priorities = read.int(4, 0) != 0;
    // kNVSE casts the reference without checking it is an actor (an odd one is caught here).
    if path.is_empty() || !is_actor(e, a.this_obj) {
        return handled(true);
    }
    let actor_id = e.mem.u32(a.this_obj + FORM_ID);
    if first_person == -1 {
        first_person = i32::from(player_in_first_person(e, a.this_obj));
    }
    let op = Box::new(move |e: &mut Engine| {
        let actor = actor_by_id(e, actor_id);
        if actor == 0 || e.vcall(actor, REFR_GET_3D, &args![]).u32() == 0 {
            return 0.0;
        }
        let animation = anim_data(e, actor, first_person);
        if animation == 0 {
            return 0.0;
        }
        let additive = crate::loading::find_or_load(e, animation, &path);
        if additive == 0 {
            return 0.0;
        }
        let reference = if reference_path.is_empty() {
            idle_sequence(e, animation)
        } else {
            crate::loading::find_or_load(e, animation, &reference_path)
        };
        if reference == 0 {
            return 0.0;
        }
        init(e, animation, additive, reference, time, ignore_priorities);
        1.0
    });
    run_or_queue(e, a.this_obj, &a, op);
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: IsAnimAdditive.
/// `IsAnimAdditive path`: 1 when the actor's sequence of that path is marked additive.
fn is_anim_additive(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok || !is_actor(e, a.this_obj) {
        return handled(true);
    }
    let anim = for_actor(e, a.this_obj, &path_of(&read, 0));
    if anim != 0 && is_additive(e, anim) {
        a.set_result(e, 1.0);
    }
    handled(true)
}

/// The node's children (`NiNode::m_children`), when it is a node.
fn children(e: &mut Engine, object: u32) -> Vec<u32> {
    let node = e.vcall(object, OBJECT_AS_NODE, &args![]).u32();
    if node == 0 {
        return Vec::new();
    }
    let items = e.mem.u32(node + NODE_CHILDREN + 4);
    let count = u32::from(e.mem.u16(node + NODE_CHILDREN + 0xa));
    (0..count)
        .map(|i| e.mem.u32(items + 4 * i))
        .filter(|&c| c != 0)
        .collect()
}

/// The node's name (`m_pcName`).
fn object_name(e: &Engine, object: u32) -> Vec<u8> {
    let name = e.mem.u32(object + OBJECT_NAME);
    if name == 0 {
        Vec::new()
    } else {
        e.mem.cstr(name).to_vec()
    }
}

/// The weight multiplier given to the sequence's interpolator of `node`, and its children's
/// when `recursive` (`setNodeWeightMult`).
fn set_node_weight_mult(e: &mut Engine, anim: u32, node: u32, mult: f32, recursive: bool) {
    let name = object_name(e, node);
    if let Some(block) = crate::priorities::controlled_block(e, anim, &name) {
        let interpolator = e.mem.u32(block);
        set_weight_mult(e, node, interpolator, mult);
    }
    if recursive {
        for child in children(e, node) {
            set_node_weight_mult(e, anim, child, mult, recursive);
        }
    }
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp:
// SetAnimAdditiveInterpsWeightMult.
/// `SetAnimAdditiveInterpsWeightMult path node weight recursive [firstPerson]`: the additive
/// sequence's interpolator of the skeleton's node (and its children's when `recursive`) weighed
/// by `weight`; queued as the other animation operations.
fn set_anim_additive_interps_weight_mult(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok || a.this_obj == 0 || !is_actor(e, a.this_obj) {
        return handled(true);
    }
    let path = path_of(&read, 0);
    let mut node_name = read.text(1);
    node_name.truncate(PATH_MAX);
    let weight = read.float(2, 1.0);
    let recursive = read.int(3, 0) != 0;
    // kNVSE leaves -1 as it is here (no `IsPlayerInFirstPerson`): `GetAnimData` then takes the
    // Animation the actor shows, `FindOrLoadAnim` the first-person one (any non-zero value).
    let first_person = signed(&read, 4);
    let actor_id = e.mem.u32(a.this_obj + FORM_ID);
    let op = Box::new(move |e: &mut Engine| {
        let actor = actor_by_id(e, actor_id);
        if actor == 0 {
            return 0.0;
        }
        let animation = anim_data(e, actor, first_person);
        if animation == 0 {
            return 0.0;
        }
        let bip01 = e.mem.u32(animation + ANIMATION_BIP01);
        if bip01 == 0 {
            return 0.0;
        }
        let anim = crate::loading::find_or_load_for_actor(e, actor, &path, first_person != 0);
        if anim == 0 || !is_additive(e, anim) {
            return 0.0;
        }
        let bone = if node_name.contains(&0) {
            0
        } else {
            with_fixed_string(e, &node_name, |e, name| {
                e.vcall(bip01, OBJECT_BY_NAME, &args![name]).u32()
            })
        };
        if bone == 0 {
            return 0.0;
        }
        set_node_weight_mult(e, anim, bone, weight, recursive);
        1.0
    });
    run_or_queue(e, a.this_obj, &a, op);
    handled(true)
}

const SET_PARAMS: &[Param] = &[
    p("additive anim path", STRING, false),
    p("first person", INT, true),
    p("reference pose anim path", STRING, true),
    p("reference pose time point", FLOAT, true),
    p("ignore priorities", INT, true),
];
const IS_PARAMS: &[Param] = &[p("anim sequence path", STRING, false)];
const WEIGHT_PARAMS: &[Param] = &[
    p("anim sequence path", STRING, false),
    p("root node name", STRING, false),
    p("weight", FLOAT, false),
    p("recursive", INT, false),
    p("first person", INT, true),
];

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            opcode: SET_ANIM_ADDITIVE,
            name: "SetAnimAdditive",
            params: SET_PARAMS,
            execute: set_anim_additive,
            returns: Returns::Default,
        },
        Command {
            opcode: IS_ANIM_ADDITIVE,
            name: "IsAnimAdditive",
            params: IS_PARAMS,
            execute: is_anim_additive,
            returns: Returns::Default,
        },
        Command {
            opcode: SET_ANIM_ADDITIVE_INTERPS_WEIGHT_MULT,
            name: "SetAnimAdditiveInterpsWeightMult",
            params: WEIGHT_PARAMS,
            execute: set_anim_additive_interps_weight_mult,
            returns: Returns::Default,
        },
    ]
}

#[cfg(test)]
#[path = "additive_tests.rs"]
mod tests;
