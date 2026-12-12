// SPDX-License-Identifier: GPL-3.0-only
//! The path commands through their records: what they register and disable, for whom, and what
//! they answer.

use super::*;
use crate::registry::Ident;
use crate::test_support::{call, engine, kf_file, n, r, s, set_script_ref, WORLD};
use fork_catalogue::{covers, ids};

const ACTOR: u32 = 0x0303_9000;
const ACTOR_ID: u32 = 0x0010_0abc;
const WEAPON: u32 = 0x0303_9800;
const WEAPON_ID: u32 = 0x0010_0f00;
const LAMBDA: u32 = 0x0303_c000;
const FORWARD: u16 = 0x0003;
const SPRINT: u16 = 0x0213;

fn setup() -> Engine {
    let e = engine();
    e.mem.set_u32(ACTOR + FORM_ID, ACTOR_ID);
    e.mem.set_u8(ACTOR + FORM_TYPE, 0x3b);
    e.mem.set_u32(WEAPON + FORM_ID, WEAPON_ID);
    e.mem.set_u8(WEAPON + FORM_TYPE, FORM_TYPE_WEAPON);
    e.mem.set_u8(LAMBDA + FORM_TYPE, FORM_TYPE_SCRIPT);
    e
}

fn stack(e: &mut Engine, first_person: bool, ident: Ident, group: u16) -> Vec<Vec<Vec<u8>>> {
    let r = &e.ext::<crate::State>().registry;
    r.stack(first_person, ident, group)
        .iter()
        .filter(|&&id| r.set(id).is_enabled())
        .map(|&id| r.set(id).anims.iter().map(|a| a.path.clone()).collect())
        .collect()
}

/// The records: the plugin's names at its opcodes with their parameter lists.
#[test]
fn the_commands_are_registered_at_the_plugins_opcodes() {
    let e = engine();
    for (opcode, name, count) in [
        (SET_WEAPON_ANIMATION_PATH, "SetWeaponAnimationPath", 4),
        (SET_ACTOR_ANIMATION_PATH, "SetActorAnimationPath", 6),
        (KNVSE_RESET, "kNVSEReset", 0),
    ] {
        let record = nvse::table::record_of(&e, opcode);
        assert_eq!(e.mem.cstr(e.mem.u32(record)), name.as_bytes());
        assert_eq!(e.mem.u16(record + 0x12), count, "{name}");
    }
}

/// On an actor the file goes on that actor's stack (its group from its name, or from the loaded
/// file); without a reference on every actor's; with first person and no reference on the
/// player's first-person stack. Disabling answers 1 and the set no longer plays.
#[test]
fn set_actor_animation_path_registers_for_the_actor_or_everyone() {
    covers(&[ids::extenders::knvse::SETACTORANIMATIONPATH]);
    let mut e = setup();
    e.set_global(crate::seam::PLAYER_SINGLETON, ACTOR);
    kf_file(&mut e, 1, "a\\_male\\sprint.kf", SPRINT);
    let (_, done) = call(
        &mut e,
        SET_ACTOR_ANIMATION_PATH,
        ACTOR,
        &[n(0), n(1), s("A\\_male\\Forward.kf")],
    );
    assert_eq!(done, 1.0);
    assert_eq!(
        stack(&mut e, false, Ident::form(ACTOR_ID), FORWARD),
        [[b"a\\_male\\forward.kf".to_vec()]]
    );
    call(
        &mut e,
        SET_ACTOR_ANIMATION_PATH,
        0,
        &[n(0), n(1), s("a\\_male\\sprint.kf")],
    );
    assert_eq!(
        stack(&mut e, false, Ident::EVERYONE, SPRINT).len(),
        1,
        "from the file"
    );
    call(
        &mut e,
        SET_ACTOR_ANIMATION_PATH,
        0,
        &[n(1), n(1), s("a\\_male\\forward.kf")],
    );
    assert_eq!(
        stack(&mut e, true, Ident::form(ACTOR_ID), FORWARD).len(),
        1,
        "the player"
    );
    let (_, off) = call(
        &mut e,
        SET_ACTOR_ANIMATION_PATH,
        ACTOR,
        &[n(0), n(0), s("a\\_male\\forward.kf")],
    );
    assert_eq!(off, 1.0);
    assert!(stack(&mut e, false, Ident::form(ACTOR_ID), FORWARD).is_empty());
    let (_, none) = call(
        &mut e,
        SET_ACTOR_ANIMATION_PATH,
        ACTOR,
        &[n(0), n(1), s("a\\_male\\missing.kf")],
    );
    assert_eq!(none, 0.0, "no group: nothing applied");
}

/// A folder is one batch (its files of one group the variants of one set); the condition script
/// and the poll flag go with the set and the script's variables are saved.
#[test]
fn set_actor_animation_path_takes_a_folder_and_a_condition() {
    covers(&[ids::extenders::knvse::SETACTORANIMATIONPATH]);
    let mut e = setup();
    WORLD.with(|w| {
        w.borrow_mut().listed = vec![b"em\\forward_1.kf".to_vec(), b"em\\forward_2.kf".to_vec()]
    });
    set_script_ref(&mut e, 1, LAMBDA);
    let (_, done) = call(
        &mut e,
        SET_ACTOR_ANIMATION_PATH,
        ACTOR,
        &[n(0), n(1), s("em"), n(1), r(1)],
    );
    assert_eq!(done, 1.0);
    assert_eq!(
        stack(&mut e, false, Ident::form(ACTOR_ID), FORWARD)[0].len(),
        2
    );
    let r = &e.ext::<crate::State>().registry;
    let set = r.set(r.stack(false, Ident::form(ACTOR_ID), FORWARD)[0]);
    assert_eq!((set.condition, set.poll), (LAMBDA, true));
    assert_eq!(crate::SAVED.with(|s| s.take()), [(LAMBDA, true)]);
    assert_eq!(
        WORLD.with(|w| w.borrow().searched[0].clone()),
        (b"data\\meshes\\em\\*.kf".to_vec(), b"em\\*.kf".to_vec())
    );
}

/// On a weapon form: the weapon's stack; not a weapon: nothing.
#[test]
fn set_weapon_animation_path_registers_for_the_weapon() {
    covers(&[ids::extenders::knvse::SETWEAPONANIMATIONPATH]);
    let mut e = setup();
    set_script_ref(&mut e, 1, WEAPON);
    let (_, done) = call(
        &mut e,
        SET_WEAPON_ANIMATION_PATH,
        0,
        &[r(1), n(1), n(1), s("w\\_1stperson\\forward.kf")],
    );
    assert_eq!(done, 1.0);
    assert_eq!(
        stack(&mut e, true, Ident::form(WEAPON_ID), FORWARD).len(),
        1
    );
    set_script_ref(&mut e, 1, ACTOR);
    let (_, not) = call(
        &mut e,
        SET_WEAPON_ANIMATION_PATH,
        0,
        &[r(1), n(1), n(1), s("w\\_1stperson\\forward.kf")],
    );
    assert_eq!(not, 0.0);
}

/// kNVSEReset drops every set, gives the conditions' variables back and reads the folders again.
#[test]
fn knvse_reset_drops_every_set() {
    covers(&[ids::extenders::knvse::KNVSERESET]);
    let mut e = setup();
    set_script_ref(&mut e, 1, LAMBDA);
    call(
        &mut e,
        SET_ACTOR_ANIMATION_PATH,
        0,
        &[n(0), n(1), s("a\\_male\\forward.kf"), n(0), r(1)],
    );
    crate::SAVED.with(|s| s.take());
    call(&mut e, KNVSE_RESET, 0, &[]);
    assert!(e.ext::<crate::State>().registry.is_empty());
    assert_eq!(e.ext_free::<crate::Active>().count(), 0);
    assert_eq!(crate::SAVED.with(|s| s.take()), [(LAMBDA, false)]);
    assert!(e.ext::<crate::State>().files_loaded);
}
