// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's commands on an actor's current animation action.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `commands_animation.cpp`: the
//! command `CreateCommands` builds for EraseCurrentAnimAction, with the process layout of
//! kNVSE's `game_types.h` (`currentAction`, a 16-bit `AnimAction` at `+0x2ec`, and
//! `currentSequence` at `+0x2f0`; the same offsets `crates/jip` reads). Its opcode is the
//! builder's: `0x3929` plus the command's place in `CreateCommands`.

use crate::commands::Command;
use crate::playing::is_actor;
use engine_core::prelude::*;
use nvse::table::Returns;
use nvse::{handled, CommandArgs};

/// The opcode (`0x3929` plus the place in `CreateCommands`).
pub const ERASE_CURRENT_ANIM_ACTION: u32 = 0x392f;

/// `Actor +0x68` its process; the process's current action and sequence.
const ACTOR_PROCESS: u32 = 0x68;
pub(crate) const PROCESS_CURRENT_ACTION: u32 = 0x2ec;
pub(crate) const PROCESS_CURRENT_SEQUENCE: u32 = 0x2f0;
/// `kAnimAction_None`.
const ANIM_ACTION_NONE: i16 = -1;

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: EraseCurrentAnimAction.
/// `EraseCurrentAnimAction`: the actor's process has no current action and no current sequence;
/// 1, or 0 without an actor or a process.
fn erase_current_anim_action(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    if !is_actor(e, a.this_obj) {
        return handled(true);
    }
    let process = e.mem.u32(a.this_obj + ACTOR_PROCESS);
    if process == 0 {
        return handled(true);
    }
    e.mem
        .set_u16(process + PROCESS_CURRENT_ACTION, ANIM_ACTION_NONE as u16);
    e.mem.set_u32(process + PROCESS_CURRENT_SEQUENCE, 0);
    a.set_result(e, 1.0);
    handled(true)
}

/// The commands of this file, for the table.
pub(crate) fn commands() -> Vec<Command> {
    vec![Command {
        opcode: ERASE_CURRENT_ANIM_ACTION,
        name: "EraseCurrentAnimAction",
        params: &[],
        execute: erase_current_anim_action,
        returns: Returns::Default,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{call, engine};
    use fork_catalogue::{covers, ids};

    const ACTOR: u32 = 0x0303_0000;
    const PROCESS: u32 = 0x0303_1000;

    /// The process's action is none and its sequence cleared, 1; nothing for a reference that is
    /// no actor or an actor without a process.
    #[test]
    fn erase_current_anim_action_clears_the_process() {
        covers(&[ids::extenders::knvse::ERASECURRENTANIMACTION]);
        let mut e = engine();
        e.mem.set_u8(ACTOR + crate::seam::FORM_TYPE, 0x3c);
        assert_eq!(call(&mut e, ERASE_CURRENT_ANIM_ACTION, ACTOR, &[]).1, 0.0);
        e.mem.set_u32(ACTOR + ACTOR_PROCESS, PROCESS);
        e.mem.set_u16(PROCESS + PROCESS_CURRENT_ACTION, 3);
        e.mem
            .set_u32(PROCESS + PROCESS_CURRENT_SEQUENCE, 0x0303_2000);
        e.mem.set_u8(PROCESS + 0x2f4, 1);
        assert_eq!(
            call(&mut e, ERASE_CURRENT_ANIM_ACTION, ACTOR, &[]),
            (1, 1.0)
        );
        assert_eq!(e.mem.u16(PROCESS + PROCESS_CURRENT_ACTION), 0xffff);
        assert_eq!(e.mem.u32(PROCESS + PROCESS_CURRENT_SEQUENCE), 0);
        assert_eq!(
            e.mem.u8(PROCESS + 0x2f4),
            1,
            "the bytes after are left alone"
        );
        e.mem.set_u8(ACTOR + crate::seam::FORM_TYPE, 0x3a);
        e.mem.set_u16(PROCESS + PROCESS_CURRENT_ACTION, 3);
        assert_eq!(call(&mut e, ERASE_CURRENT_ANIM_ACTION, ACTOR, &[]).1, 0.0);
        assert_eq!(e.mem.u16(PROCESS + PROCESS_CURRENT_ACTION), 3);
    }
}
