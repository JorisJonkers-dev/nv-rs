// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's commands on an actor's current animation action, its weapon and its idles.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `commands_animation.cpp`: the
//! commands `CreateCommands` builds for EraseCurrentAnimAction and ForceFireWeapon, and the
//! registered ForceStopIdle, CreateIdleAnimForm and EjectWeapon (with `GetAnimDataForPov`);
//! `game_types.cpp`: `Actor::FireWeapon`, `Actor::EjectFromWeapon`, `Actor::GetWeaponForm`,
//! `AnimData::GetNextAttackGroupID`, `TESObjectWEAP::IsMeleeWeapon`. The process layout is
//! kNVSE's `game_types.h` (`currentAction`, a 16-bit `AnimAction` at `+0x2ec`, and
//! `currentSequence` at `+0x2f0`; the same offsets `crates/jip` reads). The registered commands'
//! opcodes are `0x3920` plus their place in `RegisterCommands`; the builder's are `0x3929` plus
//! the place in `CreateCommands`.

use crate::commands::{p, Command, INT, STRING};
use crate::playing::{first_person_animation, is_actor, process_animation, REFR_GET_ANIMATION};
use crate::seam::{weapon_info, FORM_ID, PLAYER_SINGLETON};
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::{handled, CommandArgs};

/// The opcodes.
pub const FORCE_STOP_IDLE: u32 = 0x3924;
pub const CREATE_IDLE_ANIM_FORM: u32 = 0x3927;
pub const EJECT_WEAPON: u32 = 0x3928;
pub const FORCE_FIRE_WEAPON: u32 = 0x392d;
pub const ERASE_CURRENT_ANIM_ACTION: u32 = 0x392f;

/// `Actor +0x68` its process; the process's current action and sequence.
const ACTOR_PROCESS: u32 = 0x68;
pub(crate) const PROCESS_CURRENT_ACTION: u32 = 0x2ec;
pub(crate) const PROCESS_CURRENT_SEQUENCE: u32 = 0x2f0;
/// `kAnimAction_None`.
const ANIM_ACTION_NONE: i16 = -1;

/// `Actor +0x110`: the attack group the queued attack plays (`nextAttackAnimGroupId110`).
pub(crate) const ACTOR_NEXT_ATTACK_GROUP: u32 = 0x110;
/// `AnimData +0x4`: its actor.
const ANIMATION_ACTOR: u32 = 0x4;
/// `BaseProcess::SetQueuedIdleFlag` (virtual `+0x614`) and the flags kNVSE queues:
/// `kIdleFlag_FireWeapon`, `kIdleFlag_AttackEjectEaseInFollowThrough`.
pub(crate) const PROCESS_SET_QUEUED_IDLE_FLAG: u32 = 0x614;
pub(crate) const IDLE_FLAG_FIRE_WEAPON: u32 = 0x1;
pub(crate) const IDLE_FLAG_ATTACK_EJECT: u32 = 0x20000;
/// `Actor::HandleQueuedAnimFlags` (`008ba600`, thiscall).
pub(crate) const HANDLE_QUEUED_ANIM_FLAGS: u32 = 0x008b_a600;
/// The attack type the animation's next attack plays (`00495e40`, thiscall: the animation, 0; a
/// character: `'3'` to `'8'`, `'l'`, or another for the right-hand attack).
pub(crate) const NEXT_ATTACK_TYPE: u32 = 0x0049_5e40;
/// The weapon's inventory entry: `+0x8` the weapon. `TESObjectWEAP`: `+0xf4` its type (0 to 2
/// melee), `+0x11d` its attack animation (`0xff` the default).
const ENTRY_FORM: u32 = 0x8;
pub(crate) const WEAPON_TYPE: u32 = 0xf4;
pub(crate) const WEAPON_ATTACK_ANIM: u32 = 0x11d;
/// The attack groups `GetNextAttackGroupID` answers: `kAnimGroup_AttackLeft`,
/// `kAnimGroup_AttackRight`, `kAnimGroup_Attack3` to `kAnimGroup_Attack8`.
pub(crate) const ATTACK_LEFT: u32 = 0x1a;
pub(crate) const ATTACK_RIGHT: u32 = 0x20;
const ATTACK_3: u32 = 0x26;
/// `Animation::StopIdle`-like call kNVSE makes (`00498910`, thiscall: the animation, 1, 0).
pub(crate) const ANIMATION_STOP_IDLE: u32 = 0x0049_8910;
/// `FormHeap_Allocate` (`00401000`), the `TESIdleForm` constructor (`005fe040`) and its size;
/// `TESIdleForm +0x18` its `TESModelAnim`, whose `SetModelPath` is virtual `+0x18`; `+0x38` the
/// group flags.
pub(crate) const FORM_HEAP_ALLOCATE: u32 = 0x0040_1000;
pub(crate) const IDLE_FORM_CONSTRUCT: u32 = 0x005f_e040;
const IDLE_FORM_SIZE: u32 = 0x54;
const IDLE_MODEL: u32 = 0x18;
const MODEL_SET_PATH: u32 = 0x18;
pub(crate) const IDLE_GROUP_FLAGS: u32 = 0x38;
/// `kSequence_SpecialIdle`, and the flag kNVSE adds to it (`eIFgf_flagUnknown`).
const SEQUENCE_SPECIAL_IDLE: u32 = 7;
const IDLE_FLAG_UNKNOWN: u32 = 0x40;
/// The longest path kNVSE's buffer takes (`char path[0x1000]`, with its terminator).
const PATH_MAX: usize = 0xfff;

/// The weapon in the actor's hand (`Actor::GetWeaponForm`), 0 for none.
pub(crate) fn weapon_form(e: &mut Engine, actor: u32) -> u32 {
    let info = weapon_info(e, actor);
    if info == 0 {
        0
    } else {
        e.mem.u32(info + ENTRY_FORM)
    }
}

/// `GetAnimDataForPov(pov, actor)`: for the player and a point of view, 1 the process's
/// animation, 2 the first-person one, any other none; else the animation the reference answers.
pub(crate) fn anim_data_for_pov(e: &mut Engine, pov: u32, actor: u32) -> u32 {
    let player: u32 = e.global(PLAYER_SINGLETON);
    if actor == player && pov != 0 {
        return match pov {
            1 => process_animation(e, player),
            2 => first_person_animation(e, player),
            _ => 0,
        };
    }
    e.vcall(actor, REFR_GET_ANIMATION, &args![]).u32()
}

/// `AnimData::GetNextAttackGroupID`: the group the attack type names, else the weapon's attack
/// animation unless it is the default, else the right-hand attack.
pub(crate) fn next_attack_group(e: &mut Engine, animation: u32) -> u32 {
    let kind = e.call(NEXT_ATTACK_TYPE, &args![animation, 0u32]).u8();
    match kind {
        b'3'..=b'8' => ATTACK_3 + 6 * u32::from(kind - b'3'),
        b'l' => ATTACK_LEFT,
        _ => {
            let actor = e.mem.u32(animation + ANIMATION_ACTOR);
            let weapon = if actor == 0 { 0 } else { weapon_form(e, actor) };
            if weapon != 0 {
                let anim = e.mem.u8(weapon + WEAPON_ATTACK_ANIM);
                if anim != 0xff {
                    return u32::from(anim);
                }
            }
            ATTACK_RIGHT
        }
    }
}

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

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: ForceFireWeapon;
// game_types.cpp: Actor::FireWeapon.
/// `ForceFireWeapon`: the actor's next attack group is the one its animation picks, its process
/// queues the fire-weapon flag and the actor handles its queued flags at once; 1. kNVSE reads the
/// animation and the process unchecked: without either the port does nothing and answers 0.
fn force_fire_weapon(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let actor = a.this_obj;
    if !is_actor(e, actor) {
        return handled(true);
    }
    let process = e.mem.u32(actor + ACTOR_PROCESS);
    let animation = e.vcall(actor, REFR_GET_ANIMATION, &args![]).u32();
    if process == 0 || animation == 0 {
        return handled(true);
    }
    let group = next_attack_group(e, animation);
    e.mem.set_u32(actor + ACTOR_NEXT_ATTACK_GROUP, group);
    e.vcall(
        process,
        PROCESS_SET_QUEUED_IDLE_FLAG,
        &args![IDLE_FLAG_FIRE_WEAPON],
    );
    e.call(HANDLE_QUEUED_ANIM_FLAGS, &args![actor]);
    a.set_result(e, 1.0);
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: EjectWeapon;
// game_types.cpp: Actor::EjectFromWeapon, TESObjectWEAP::IsMeleeWeapon.
/// `EjectWeapon`: for a weapon in hand that is not melee (type above 2), the process queues the
/// attack-eject flag and the actor handles its queued flags. The result is left as it is (kNVSE
/// does not set it). An actor without a process does nothing (kNVSE reads the process unchecked).
fn eject_weapon(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let actor = a.this_obj;
    if !is_actor(e, actor) {
        return handled(true);
    }
    let process = e.mem.u32(actor + ACTOR_PROCESS);
    if process == 0 {
        return handled(true);
    }
    let weapon = weapon_form(e, actor);
    if weapon != 0 && e.mem.u8(weapon + WEAPON_TYPE) > 2 {
        e.vcall(
            process,
            PROCESS_SET_QUEUED_IDLE_FLAG,
            &args![IDLE_FLAG_ATTACK_EJECT],
        );
        e.call(HANDLE_QUEUED_ANIM_FLAGS, &args![actor]);
    }
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: Cmd_ForceStopIdle_Execute.
/// `ForceStopIdle [pov]`: the animation of the point of view (`GetAnimDataForPov`) stops its
/// idle (`00498910` with 1, 0); 1, or 0 without an actor or an animation.
fn force_stop_idle(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok || !is_actor(e, a.this_obj) {
        return handled(true);
    }
    let pov = read.int(0, 0);
    let animation = anim_data_for_pov(e, pov, a.this_obj);
    if animation == 0 {
        return handled(true);
    }
    e.call(ANIMATION_STOP_IDLE, &args![animation, 1u32, 0u32]);
    a.set_result(e, 1.0);
    handled(true)
}

// Translated from kNVSE (korri123/kNVSE at 0777ffb), commands_animation.cpp: Cmd_CreateIdleAnimForm_Execute.
/// `CreateIdleAnimForm path [type]`: a new idle form (the game's heap, its constructor) whose
/// model is `path` and whose group flags are `0x40` plus the sequence type (default the special
/// idle); the result is its form id in the low word.
fn create_idle_anim_form(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok {
        return handled(true);
    }
    let mut path = read.text(0);
    path.truncate(PATH_MAX);
    let kind = read.int(1, SEQUENCE_SPECIAL_IDLE);
    let idle = e.call(FORM_HEAP_ALLOCATE, &args![IDLE_FORM_SIZE]).u32();
    e.call(IDLE_FORM_CONSTRUCT, &args![idle]);
    let size = (path.len() as u32 + 4) & !3;
    e.with_stack(size, |e, at| {
        e.mem.write(at.addr(), &path);
        e.mem.set_u8(at.addr() + path.len() as u32, 0);
        e.vcall(idle + IDLE_MODEL, MODEL_SET_PATH, &args![at.addr()]);
    });
    e.mem.set_u8(
        idle + IDLE_GROUP_FLAGS,
        IDLE_FLAG_UNKNOWN.wrapping_add(kind) as u8,
    );
    let id = e.mem.u32(idle + FORM_ID);
    a.set_form_result(e, id);
    handled(true)
}

/// `kParams_OneOptionalInt`, `kParams_CreateIdleAnimForm`.
const ONE_OPTIONAL_INT: &[Param] = &[p("int", INT, true)];
const CREATE_IDLE_PARAMS: &[Param] = &[p("path", STRING, false), p("type", INT, true)];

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
            FORCE_STOP_IDLE,
            "ForceStopIdle",
            ONE_OPTIONAL_INT,
            force_stop_idle as AbiFn,
        ),
        c(
            CREATE_IDLE_ANIM_FORM,
            "CreateIdleAnimForm",
            CREATE_IDLE_PARAMS,
            create_idle_anim_form,
        ),
        c(EJECT_WEAPON, "EjectWeapon", &[], eject_weapon),
        c(FORCE_FIRE_WEAPON, "ForceFireWeapon", &[], force_fire_weapon),
        c(
            ERASE_CURRENT_ANIM_ACTION,
            "EraseCurrentAnimAction",
            &[],
            erase_current_anim_action,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{call, engine, n, s};
    use fork_catalogue::{covers, ids};
    use std::cell::RefCell;

    const ACTOR: u32 = 0x0303_0000;
    const PROCESS: u32 = 0x0303_1000;
    const ACTOR_VTABLE: u32 = 0x0303_2000;
    const PROCESS_VTABLE: u32 = 0x0303_2800;
    const ANIMATION: u32 = 0x0303_3000;
    const FIRST: u32 = 0x0303_3400;
    const ENTRY: u32 = 0x0303_4000;
    const WEAPON: u32 = 0x0303_5000;
    const IDLE: u32 = 0x0303_6000;
    const MODEL_VTABLE: u32 = 0x0303_6800;
    /// Stand-ins: `GetAnimation` (the word at `ACTOR + 0x200`), `GetWeaponInfo` (`ENTRY` when the
    /// word at `PROCESS + 0x10` is set), `SetQueuedIdleFlag`, `SetModelPath`.
    const GET_ANIMATION_FN: u32 = 0x0303_f000;
    const GET_WEAPON_INFO_FN: u32 = 0x0303_f010;
    const SET_FLAG_FN: u32 = 0x0303_f020;
    const SET_PATH_FN: u32 = 0x0303_f030;

    thread_local! {
        /// What the stand-ins saw, in order.
        static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    fn seen(what: String) {
        SEEN.with(|s| s.borrow_mut().push(what));
    }

    fn taken() -> Vec<String> {
        SEEN.with(|s| std::mem::take(&mut *s.borrow_mut()))
    }

    /// An NPC with a process, an animation and a weapon entry (no weapon yet); the game's calls
    /// as stand-ins that record what they are given.
    fn world() -> Engine {
        taken();
        let mut e = engine();
        e.mem.set_u8(ACTOR + crate::seam::FORM_TYPE, 0x3b);
        e.mem.set_u32(ACTOR, ACTOR_VTABLE);
        e.mem
            .set_u32(ACTOR_VTABLE + REFR_GET_ANIMATION, GET_ANIMATION_FN);
        e.mem.set_u32(ACTOR + 0x200, ANIMATION);
        e.mem.set_u32(ACTOR + ACTOR_PROCESS, PROCESS);
        e.mem.set_u32(PROCESS, PROCESS_VTABLE);
        e.mem.set_u32(PROCESS_VTABLE + 0x148, GET_WEAPON_INFO_FN);
        e.mem
            .set_u32(PROCESS_VTABLE + PROCESS_SET_QUEUED_IDLE_FLAG, SET_FLAG_FN);
        e.mem.set_u32(PROCESS + 0x10, 1);
        e.mem.set_u32(ANIMATION + ANIMATION_ACTOR, ACTOR);
        e.register(GET_ANIMATION_FN, |e, a| e.mem.u32(a[0] + 0x200).into_ret());
        e.register(GET_WEAPON_INFO_FN, |e, a| {
            if e.mem.u32(a[0] + 0x10) != 0 {
                ENTRY
            } else {
                0
            }
            .into_ret()
        });
        e.register(SET_FLAG_FN, |_, a| {
            seen(format!("flag {:x} {:x}", a[0], a[1]));
            Ret::default()
        });
        e.register(HANDLE_QUEUED_ANIM_FLAGS, |_, a| {
            seen(format!("handle {:x}", a[0]));
            Ret::default()
        });
        e
    }

    /// The attack group: the type's own for `'3'` to `'8'` and `'l'`; else the weapon's attack
    /// animation, the right-hand attack for the default (`0xff`) or no weapon. The process
    /// queues the fire flag, the actor handles it; 1.
    #[test]
    fn force_fire_weapon_queues_the_next_attack() {
        covers(&[ids::extenders::knvse::FORCEFIREWEAPON]);
        let mut e = world();
        thread_local!(static KIND: std::cell::Cell<u8> = const { std::cell::Cell::new(b'5') });
        e.register(NEXT_ATTACK_TYPE, |_, a| {
            assert_eq!((a[0], a[1]), (ANIMATION, 0));
            u32::from(KIND.with(|k| k.get())).into_ret()
        });
        assert_eq!(call(&mut e, FORCE_FIRE_WEAPON, ACTOR, &[]), (1, 1.0));
        assert_eq!(e.mem.u32(ACTOR + ACTOR_NEXT_ATTACK_GROUP), 0x32);
        assert_eq!(
            taken(),
            vec![format!("flag {PROCESS:x} 1"), format!("handle {ACTOR:x}")]
        );
        for (kind, group) in [(b'3', 0x26), (b'8', 0x44), (b'l', 0x1a), (b'r', 0x20)] {
            KIND.with(|k| k.set(kind));
            call(&mut e, FORCE_FIRE_WEAPON, ACTOR, &[]);
            assert_eq!(e.mem.u32(ACTOR + ACTOR_NEXT_ATTACK_GROUP), group, "{kind}");
        }
        e.mem.set_u32(ENTRY + 8, WEAPON);
        e.mem.set_u8(WEAPON + WEAPON_ATTACK_ANIM, 0x2c);
        call(&mut e, FORCE_FIRE_WEAPON, ACTOR, &[]);
        assert_eq!(e.mem.u32(ACTOR + ACTOR_NEXT_ATTACK_GROUP), 0x2c);
        e.mem.set_u8(WEAPON + WEAPON_ATTACK_ANIM, 0xff);
        call(&mut e, FORCE_FIRE_WEAPON, ACTOR, &[]);
        assert_eq!(e.mem.u32(ACTOR + ACTOR_NEXT_ATTACK_GROUP), 0x20);
        taken();
        // No animation: nothing, 0.
        e.mem.set_u32(ACTOR + 0x200, 0);
        assert_eq!(call(&mut e, FORCE_FIRE_WEAPON, ACTOR, &[]).1, 0.0);
        assert!(taken().is_empty());
    }

    /// A weapon that is not melee queues the eject flag and is handled; a melee weapon (type 2)
    /// or none does nothing. The result is left alone.
    #[test]
    fn eject_weapon_queues_the_eject_for_a_ranged_weapon() {
        covers(&[ids::extenders::knvse::EJECTWEAPON]);
        let mut e = world();
        call(&mut e, EJECT_WEAPON, ACTOR, &[]);
        assert!(taken().is_empty(), "no weapon");
        e.mem.set_u32(ENTRY + 8, WEAPON);
        e.mem.set_u8(WEAPON + WEAPON_TYPE, 2);
        call(&mut e, EJECT_WEAPON, ACTOR, &[]);
        assert!(taken().is_empty(), "melee");
        e.mem.set_u8(WEAPON + WEAPON_TYPE, 3);
        assert_eq!(call(&mut e, EJECT_WEAPON, ACTOR, &[]), (1, 0.0));
        assert_eq!(
            taken(),
            vec![
                format!("flag {PROCESS:x} 20000"),
                format!("handle {ACTOR:x}")
            ]
        );
    }

    /// The animation of the point of view stops its idle (`00498910` with 1, 0); the player's
    /// pov 1 is its process's animation, 2 its first-person one, 3 none.
    #[test]
    fn force_stop_idle_stops_the_povs_animation() {
        covers(&[ids::extenders::knvse::FORCESTOPIDLE]);
        let mut e = world();
        e.register(ANIMATION_STOP_IDLE, |_, a| {
            seen(format!("stop {:x} {} {}", a[0], a[1], a[2]));
            Ret::default()
        });
        assert_eq!(call(&mut e, FORCE_STOP_IDLE, ACTOR, &[]), (1, 1.0));
        assert_eq!(taken(), vec![format!("stop {ANIMATION:x} 1 0")]);
        // The player.
        e.set_global(PLAYER_SINGLETON, ACTOR);
        e.mem
            .set_u32(ACTOR + crate::playing::PLAYER_FIRST_PERSON_ANIMATION, FIRST);
        e.mem.set_u32(
            PROCESS_VTABLE + crate::playing::PROCESS_GET_ANIM_DATA,
            GET_ANIMATION_FN,
        );
        e.mem.set_u32(PROCESS + 0x200, ANIMATION + 0x100);
        call(&mut e, FORCE_STOP_IDLE, ACTOR, &[n(2)]);
        call(&mut e, FORCE_STOP_IDLE, ACTOR, &[n(1)]);
        assert_eq!(
            taken(),
            vec![
                format!("stop {FIRST:x} 1 0"),
                format!("stop {:x} 1 0", ANIMATION + 0x100)
            ]
        );
        assert_eq!(call(&mut e, FORCE_STOP_IDLE, ACTOR, &[n(3)]).1, 0.0);
        assert!(taken().is_empty());
    }

    /// A new idle form from the heap and its constructor, its model path set, its group flags
    /// `0x40` plus the type (the special idle, 7, by default); the result its form id.
    #[test]
    fn create_idle_anim_form_makes_an_idle() {
        covers(&[ids::extenders::knvse::CREATEIDLEANIMFORM]);
        let mut e = world();
        e.register(FORM_HEAP_ALLOCATE, |_, a| {
            assert_eq!(a[0], 0x54);
            IDLE.into_ret()
        });
        e.register(IDLE_FORM_CONSTRUCT, |e, a| {
            e.mem.set_u32(a[0] + FORM_ID, 0xff00_0801);
            e.mem.set_u32(a[0] + 0x18, MODEL_VTABLE);
            Ret::default()
        });
        e.mem.set_u32(MODEL_VTABLE + 0x18, SET_PATH_FN);
        e.register(SET_PATH_FN, |e, a| {
            seen(format!(
                "path {:x} {}",
                a[0],
                String::from_utf8_lossy(&e.mem.cstr(a[1]).to_vec())
            ));
            Ret::default()
        });
        let (_, result) = call(&mut e, CREATE_IDLE_ANIM_FORM, 0, &[s("idles\\wave.kf")]);
        assert_eq!(result.to_bits() as u32, 0xff00_0801);
        assert_eq!(e.mem.u8(IDLE + IDLE_GROUP_FLAGS), 0x47);
        assert_eq!(
            taken(),
            vec![format!("path {:x} idles\\wave.kf", IDLE + 0x18)]
        );
        call(&mut e, CREATE_IDLE_ANIM_FORM, 0, &[s("a.kf"), n(1)]);
        assert_eq!(e.mem.u8(IDLE + IDLE_GROUP_FLAGS), 0x41);
    }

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
