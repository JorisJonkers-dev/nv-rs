// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's commands that play and time a sequence of any reference's controller manager.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `commands_animation.cpp`: the
//! commands `CreateCommands` builds for PlayAnimSequenceEx and SetAnimSequenceFrequencyAlt, with
//! `NiObjectNET::GetController` from kNVSE's `NiTypes.cpp` and `BSUtilities::GetObjectByName`
//! from its `game_types.h`. Their opcodes are the builder's: `0x3929` plus the command's place in
//! `CreateCommands`.
//!
//! The manager is the one on the reference's scene root (`TESObjectREFR::Get3D`, virtual
//! `+0x1d0`) or on the node of that name below it (`BSUtilities::GetObjectByName`, `004aae30`).
//! kNVSE's `GetController` takes the first controller whose type is exactly
//! `NiControllerManager` (`GetType()`, virtual `+0x8`, against the RTTI record `011f36ac`),
//! walking the object's controllers (`NiObjectNET +0xc`) by their next (`NiTimeController
//! +0x30`); the game's own `GetController` (`00a5c570`) takes a derived type too, so this port
//! walks the list itself.

use crate::commands::{p, Command, FLOAT, INT, STRING};
use crate::playing::{with_fixed_string, MANAGER_SEQUENCE_BY_NAME};
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::{handled, CommandArgs};

/// The opcodes (`0x3929` plus the place in `CreateCommands`).
pub const PLAY_ANIM_SEQUENCE_EX: u32 = 0x3954;
pub const SET_ANIM_SEQUENCE_FREQUENCY_ALT: u32 = 0x3955;

/// `TESObjectREFR::Get3D` (virtual `+0x1d0`).
pub(crate) const REFR_GET_3D: u32 = 0x1d0;
/// `BSUtilities::GetObjectByName` (cdecl: scene, name text).
pub(crate) const GET_OBJECT_BY_NAME: u32 = 0x004a_ae30;
/// `NiObjectNET +0xc` its first controller; `NiTimeController +0x30` the next one.
const OBJECT_CONTROLLERS: u32 = 0xc;
const CONTROLLER_NEXT: u32 = 0x30;
/// `NiObject::GetType` (virtual `+0x8`) and `NiControllerManager`'s RTTI record.
const OBJECT_GET_TYPE: u32 = 0x8;
pub(crate) const CONTROLLER_MANAGER_RTTI: u32 = 0x011f_36ac;
/// `NiControllerManager::ActivateSequence` (`0047aab0`, thiscall: sequence, priority, start
/// over, weight, ease-in time, time sync sequence).
pub(crate) const ACTIVATE_SEQUENCE: u32 = 0x0047_aab0;
/// `NiControllerSequence +0x28` its frequency (`m_fFrequency`).
pub(crate) const SEQUENCE_FREQUENCY: u32 = 0x28;

/// `NiObjectNET::GetController(&NiControllerManager::ms_RTTI)`: 0 for none.
pub(crate) fn controller_manager(e: &mut Engine, object: u32) -> u32 {
    let mut controller = e.mem.u32(object + OBJECT_CONTROLLERS);
    while controller != 0 {
        if e.vcall(controller, OBJECT_GET_TYPE, &args![]).u32() == CONTROLLER_MANAGER_RTTI {
            return controller;
        }
        controller = e.mem.u32(controller + CONTROLLER_NEXT);
    }
    0
}

/// The manager of the reference's scene root, or of its node named `node` (empty: the root).
fn manager_of(e: &mut Engine, reference: u32, node: &[u8]) -> u32 {
    let root = e.vcall(reference, REFR_GET_3D, &args![]).u32();
    if root == 0 {
        return 0;
    }
    let object = if node.is_empty() {
        root
    } else {
        if node.contains(&0) {
            return 0;
        }
        let size = (node.len() as u32 + 4) & !3;
        e.with_stack(size, |e, at| {
            e.mem.write(at.addr(), node);
            e.mem.set_u8(at.addr() + node.len() as u32, 0);
            e.call(GET_OBJECT_BY_NAME, &args![root, at]).u32()
        })
    };
    if object == 0 {
        return 0;
    }
    controller_manager(e, object)
}

/// `NiControllerManager::GetSequenceByName(text)`: 0 for none.
fn sequence_named(e: &mut Engine, manager: u32, name: &[u8]) -> u32 {
    if name.contains(&0) {
        return 0;
    }
    with_fixed_string(e, name, |e, fixed| {
        e.call(MANAGER_SEQUENCE_BY_NAME, &args![manager, fixed])
            .u32()
    })
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: PlayAnimSequenceEx.
/// `PlayAnimSequenceEx sequence [node] [priority] [easeInTime]`: the sequence of the manager on
/// the reference's scene root (or that node) activated from its start at its own weight; 1 when
/// the manager activated it.
fn play_anim_sequence_ex(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok || a.this_obj == 0 {
        return handled(true);
    }
    let name = read.text(0);
    let node = read.text(1);
    let priority = read.int(2, 0);
    let ease_in = read.float(3, 0.0);
    let manager = manager_of(e, a.this_obj, &node);
    if manager == 0 {
        return handled(true);
    }
    let sequence = sequence_named(e, manager, &name);
    if sequence == 0 {
        return handled(true);
    }
    let weight = e.mem.u32(sequence + crate::playing::SEQUENCE_WEIGHT);
    let ok = e
        .call(
            ACTIVATE_SEQUENCE,
            &args![
                manager,
                sequence,
                priority,
                1u32,
                weight,
                ease_in.to_bits(),
                0u32
            ],
        )
        .u32()
        & 0xff;
    a.set_result(e, f64::from(u8::from(ok != 0)));
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: SetAnimSequenceFrequencyAlt.
/// `SetAnimSequenceFrequencyAlt sequence frequency [node]`: the sequence's frequency.
fn set_anim_sequence_frequency_alt(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok || a.this_obj == 0 {
        return handled(true);
    }
    let name = read.text(0);
    let frequency = read.float(1, 1.0);
    let node = read.text(2);
    let manager = manager_of(e, a.this_obj, &node);
    if manager == 0 {
        return handled(true);
    }
    let sequence = sequence_named(e, manager, &name);
    if sequence != 0 {
        e.mem.set_f32(sequence + SEQUENCE_FREQUENCY, frequency);
        a.set_result(e, 1.0);
    }
    handled(true)
}

const PLAY_PARAMS: &[Param] = &[
    p("sequence name", STRING, false),
    p("node name", STRING, true),
    p("priority", INT, true),
    p("ease in time", FLOAT, true),
];
const FREQUENCY_PARAMS: &[Param] = &[
    p("sequence name", STRING, false),
    p("frequency", FLOAT, false),
    p("node name", STRING, true),
];

/// The commands of this file, for the table.
pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            opcode: PLAY_ANIM_SEQUENCE_EX,
            name: "PlayAnimSequenceEx",
            params: PLAY_PARAMS,
            execute: play_anim_sequence_ex,
            returns: Returns::Default,
        },
        Command {
            opcode: SET_ANIM_SEQUENCE_FREQUENCY_ALT,
            name: "SetAnimSequenceFrequencyAlt",
            params: FREQUENCY_PARAMS,
            execute: set_anim_sequence_frequency_alt,
            returns: Returns::Default,
        },
    ]
}

#[cfg(test)]
#[path = "sequences_tests.rs"]
mod tests;
