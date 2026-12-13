// SPDX-License-Identifier: GPL-3.0-only
//! `JG/functions/fn_gameplay.cpp` (JohnnyGuitar NVSE 5.28): `IsCrimeOrEnemy`, whether activating
//! the calling reference is a crime, or it is an enemy of the player (in combat with them, or a
//! hostile on their compass), with its helper `IsCombatTarget`. Fork-owned: the one slot of 5.28's
//! table slaterain/nv-rs#1464 leaves unbuilt.

use super::{compass, PLAYER};
use crate::commands::console_echo;
use engine_core::prelude::*;
use nvse::{handled, CommandArgs};

// The opcode (pinned to its slot's name by a test); its handler is listed in
// [`compass::COMMANDS`].
pub(crate) const IS_CRIME_OR_ENEMY: u32 = 0x31a5;

/// The game function JohnnyGuitar calls at `0x579690` (`thiscall`, a `bool`): whether activating
/// the reference is a crime (`TESObjectREFR::IsCrimeToActivate` in its later sources).
const IS_CRIME_TO_ACTIVATE: u32 = 0x0057_9690;
/// `TESForm::IsActor`, the virtual slot at `+0x100`.
const IS_ACTOR_SLOT: u32 = 0x100;
/// `Actor::isInCombat` (+0x104), `combatTargets` (+0x12C, a `BSSimpleArray<Actor*>*`) and
/// `isTeammate` (+0x18D) (`nvse/nvse/GameObjects.h`); a `BSSimpleArray`'s `pBuffer` (+4, after
/// its vtable) and `uiSize` (+8).
const IS_IN_COMBAT: u32 = 0x104;
const COMBAT_TARGETS: u32 = 0x12c;
const IS_TEAMMATE: u32 = 0x18d;
const ARRAY_BUFFER: u32 = 4;
const ARRAY_SIZE: u32 = 8;

// Translated from JohnnyGuitar NVSE 5.28 (0eaeb5f), JG/functions/fn_gameplay.cpp: IsCombatTarget.
/// Whether `to_search` is among the combat targets of `source`, an actor in combat: false out of
/// combat, with no array, or with an array that has no buffer.
fn combat_target(e: &Engine, source: u32, to_search: u32) -> bool {
    if e.mem.u8(source + IS_IN_COMBAT) == 0 {
        return false;
    }
    let targets = e.mem.u32(source + COMBAT_TARGETS);
    if targets == 0 {
        return false;
    }
    let buffer = e.mem.u32(targets + ARRAY_BUFFER);
    if buffer == 0 {
        return false;
    }
    let count = e.mem.u32(targets + ARRAY_SIZE);
    (0..count).any(|i| e.mem.u32(buffer + 4 * i) == to_search)
}

// Translated from JohnnyGuitar NVSE 5.28 (0eaeb5f), JG/functions/fn_gameplay.cpp:
// Cmd_IsCrimeOrEnemy_Execute.
/// 1 when activating the calling reference is a crime and it is not a teammate (anything that
/// is no actor counts), or when it is an actor that has the player among its combat targets or is
/// a hostile on the player's compass ([`compass::hostile_compass_target`]); else 0. The calls
/// are made in the plugin's order and only as far as its `&&` and `||` reach. Echoed
/// `IsCrimeOrEnemy >> %.f` in the console.
pub(crate) fn is_crime_or_enemy(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let this = a.this_obj;
    let crime_of_a_stranger = e.call(IS_CRIME_TO_ACTIVATE, &args![this]).bool()
        && (!e.vcall(this, IS_ACTOR_SLOT, &[]).bool() || e.mem.u8(this + IS_TEAMMATE) == 0);
    let enemy = crime_of_a_stranger
        || e.vcall(this, IS_ACTOR_SLOT, &[]).bool() && {
            let player = e.mem.u32(PLAYER);
            combat_target(e, this, player) || compass::hostile_compass_target(e, this)
        };
    let result = f64::from(u8::from(enemy));
    a.set_result(e, result);
    console_echo(e, "IsCrimeOrEnemy >> %.f", &args![result]);
    handled(true)
}

#[cfg(test)]
#[path = "crime_tests.rs"]
mod tests;
