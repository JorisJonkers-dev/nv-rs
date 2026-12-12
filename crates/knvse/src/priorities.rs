// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's commands that read and change the priorities of a sequence's controlled blocks.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `commands_animation.cpp`: the
//! helpers `FindActiveAnimationForRef`, `GetAnimationByPath` and `FindAnimInterp`, and the
//! commands `CreateCommands` builds for GetAnimInterpPriority, SetAnimInterpPriority and
//! CopyAnimPriorities; `NiControllerSequence::GetControlledBlock` (by a name's text) from
//! kNVSE's `game_types.cpp`. Their opcodes are the builder's: `0x3929` plus the command's place
//! in `CreateCommands`.
//!
//! A sequence holds `m_uiArraySize` (`+0xc`) controlled blocks (`m_pkInterpArray`, `+0x14`,
//! `0x10` bytes each, the priority a signed byte at `+0xd`) and as many id tags
//! (`m_pkIDTagArray`, `+0x18`, five `NiFixedString`s each, the object's name first).

use crate::commands::{p, Command, INT, STRING};
use crate::playing::{for_actor, is_actor, with_fixed_string, MANAGER_SEQUENCE_BY_NAME};
use crate::sequences::{CONTROLLER_MANAGER_RTTI, REFR_GET_3D};
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::{handled, CommandArgs};

/// The opcodes (`0x3929` plus the place in `CreateCommands`).
pub const GET_ANIM_INTERP_PRIORITY: u32 = 0x393f;
pub const SET_ANIM_INTERP_PRIORITY: u32 = 0x3940;
pub const COPY_ANIM_PRIORITIES: u32 = 0x3943;

/// `NiControllerSequence`: `+0xc` the number of controlled blocks, `+0x14` the blocks, `+0x18`
/// their id tags.
const SEQUENCE_ARRAY_SIZE: u32 = 0xc;
const SEQUENCE_INTERP_ARRAY: u32 = 0x14;
const SEQUENCE_ID_TAGS: u32 = 0x18;
const INTERP_ITEM_SIZE: u32 = 0x10;
const INTERP_PRIORITY: u32 = 0xd;
const ID_TAG_SIZE: u32 = 0x14;
/// `NiObjectNET +0xc` its (first) controller; `NiObject::GetType` (virtual `+0x8`).
const OBJECT_CONTROLLER: u32 = 0xc;
const OBJECT_GET_TYPE: u32 = 0x8;

/// `GetAnimationByPath`: the KF's own sequence, the KF kept for the session (kNVSE's
/// `KFLoader::Pin`; the crate's [`crate::model`] keeps each KF it loads until a reset).
fn by_kf_path(e: &mut Engine, path: &[u8]) -> u32 {
    let kf = crate::model(e, &path.to_ascii_lowercase());
    if kf == 0 {
        return 0;
    }
    e.call(crate::seam::KF_MODEL_SEQUENCE, &args![kf]).u32()
}

/// `FindActiveAnimationForRef`: no reference, the KF's own sequence; an actor, the sequence of
/// the animation it shows ([`for_actor`]); any other reference, the sequence of the manager that
/// is the first controller of its scene root (exactly that type). 0 for none.
pub(crate) fn for_ref(e: &mut Engine, reference: u32, path: &[u8]) -> u32 {
    if reference == 0 {
        return by_kf_path(e, path);
    }
    if is_actor(e, reference) {
        return for_actor(e, reference, path);
    }
    let root = e.vcall(reference, REFR_GET_3D, &args![]).u32();
    if root == 0 {
        return 0;
    }
    let controller = e.mem.u32(root + OBJECT_CONTROLLER);
    if controller == 0 || path.contains(&0) {
        return 0;
    }
    if e.vcall(controller, OBJECT_GET_TYPE, &args![]).u32() != CONTROLLER_MANAGER_RTTI {
        return 0;
    }
    with_fixed_string(e, path, |e, name| {
        e.call(MANAGER_SEQUENCE_BY_NAME, &args![controller, name])
            .u32()
    })
}

/// `GetControlledBlock(text)`: the block whose id tag names the object `name` (the first), none
/// when no tag does.
pub(crate) fn controlled_block(e: &Engine, sequence: u32, name: &[u8]) -> Option<u32> {
    let count = e.mem.u32(sequence + SEQUENCE_ARRAY_SIZE);
    let tags = e.mem.u32(sequence + SEQUENCE_ID_TAGS);
    let blocks = e.mem.u32(sequence + SEQUENCE_INTERP_ARRAY);
    (0..count)
        .find(|&i| {
            let text = e.mem.u32(tags + ID_TAG_SIZE * i);
            text != 0 && e.mem.cstr(text) == name
        })
        .map(|i| blocks + INTERP_ITEM_SIZE * i)
}

/// `FindAnimInterp`: the block of `interp` in the reference's sequence of `path`.
fn find_interp(e: &mut Engine, reference: u32, path: &[u8], interp: &[u8]) -> Option<u32> {
    let anim = for_ref(e, reference, path);
    if anim == 0 {
        return None;
    }
    controlled_block(e, anim, interp)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: GetAnimInterpPriority.
/// `GetAnimInterpPriority path interp`: the block's priority (a signed byte), -1 for none.
fn get_anim_interp_priority(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, -1.0);
    let read = Read::of(e, &a);
    if !read.ok {
        return handled(true);
    }
    let path = read.text(0).to_ascii_lowercase();
    if let Some(block) = find_interp(e, a.this_obj, &path, &read.text(1)) {
        let priority = e.mem.u8(block + INTERP_PRIORITY) as i8;
        a.set_result(e, f64::from(priority));
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: SetAnimInterpPriority.
/// `SetAnimInterpPriority path interp priority`: the block's priority (0 to 255), 1 when set.
fn set_anim_interp_priority(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    let priority = read.int(2, 0);
    if !read.ok || priority > 255 {
        return handled(true);
    }
    let path = read.text(0).to_ascii_lowercase();
    if let Some(block) = find_interp(e, a.this_obj, &path, &read.text(1)) {
        e.mem.set_u8(block + INTERP_PRIORITY, priority as u8);
        a.set_result(e, 1.0);
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: CopyAnimPriorities.
/// `CopyAnimPriorities source dest`: each block of the source whose object the destination
/// controls gives the destination's block its priority; the number copied.
fn copy_anim_priorities(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok || a.this_obj == 0 {
        return handled(true);
    }
    let source = for_ref(e, a.this_obj, &read.text(0).to_ascii_lowercase());
    let dest = for_ref(e, a.this_obj, &read.text(1).to_ascii_lowercase());
    if source == 0 || dest == 0 {
        return handled(true);
    }
    let count = e.mem.u32(source + SEQUENCE_ARRAY_SIZE);
    let tags = e.mem.u32(source + SEQUENCE_ID_TAGS);
    let blocks = e.mem.u32(source + SEQUENCE_INTERP_ARRAY);
    let mut copied = 0u32;
    for i in 0..count {
        let text = e.mem.u32(tags + ID_TAG_SIZE * i);
        // `CStr()` of an empty name is "", which a tag of the destination can match.
        let name = if text == 0 {
            Vec::new()
        } else {
            e.mem.cstr(text).to_vec()
        };
        if let Some(block) = controlled_block(e, dest, &name) {
            let priority = e.mem.u8(blocks + INTERP_ITEM_SIZE * i + INTERP_PRIORITY);
            e.mem.set_u8(block + INTERP_PRIORITY, priority);
            copied += 1;
        }
    }
    a.set_result(e, f64::from(copied));
    handled(true)
}

const PRIORITY_PARAMS: &[Param] = &[
    p("sAnimPath", STRING, false),
    p("sInterpName", STRING, false),
];
const SET_PRIORITY_PARAMS: &[Param] = &[
    p("sAnimPath", STRING, false),
    p("sInterpName", STRING, false),
    p("iPriority", INT, false),
];
const COPY_PARAMS: &[Param] = &[
    p("sSourceAnimPath", STRING, false),
    p("sDestAnimPath", STRING, false),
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
            GET_ANIM_INTERP_PRIORITY,
            "GetAnimInterpPriority",
            PRIORITY_PARAMS,
            get_anim_interp_priority as AbiFn,
        ),
        c(
            SET_ANIM_INTERP_PRIORITY,
            "SetAnimInterpPriority",
            SET_PRIORITY_PARAMS,
            set_anim_interp_priority,
        ),
        c(
            COPY_ANIM_PRIORITIES,
            "CopyAnimPriorities",
            COPY_PARAMS,
            copy_anim_priorities,
        ),
    ]
}

#[cfg(test)]
#[path = "priorities_tests.rs"]
mod tests;
