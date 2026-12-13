// SPDX-License-Identifier: GPL-3.0-only
//! Tests of `IsCrimeOrEnemy`, called through its record, over a player, a compass list and
//! references built in the test, with the game's crime question stood in.

use super::*;
use crate::commands::fn_gameplay::compass::{COMPASS_TARGETS, TARGET_IS_HOSTILE};
use crate::systems::test_forms::*;
use crate::test_support::{line, RESULT};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What the test's references share: the player, the answer of the crime question and the
/// references it was asked about.
struct World {
    player: u32,
    crime: Rc<Cell<bool>>,
    asked: Rc<RefCell<Vec<u32>>>,
}

fn world() -> (Engine, World) {
    let (mut e, _) = engine(true);
    if !e.mem.is_mapped(0x011d_e000) {
        e.map(0x011d_e000, 0x1000);
    }
    let player = e.mem.alloc(0xe00);
    e.mem.set_u32(PLAYER, player);
    let crime = Rc::new(Cell::new(false));
    let asked = Rc::new(RefCell::new(Vec::new()));
    let (answer, log) = (crime.clone(), asked.clone());
    e.register_double(IS_CRIME_TO_ACTIVATE, move |_, a| {
        log.borrow_mut().push(a[0]);
        u32::from(answer.get()).into_ret()
    });
    (
        e,
        World {
            player,
            crime,
            asked,
        },
    )
}

/// A reference of a class that is an actor or not, large enough for an actor's fields.
fn reference(e: &mut Engine, actor: bool) -> u32 {
    let vtable = class(e, true, actor);
    let reference = e.mem.alloc(0x200);
    e.mem.set_u32(reference, vtable);
    reference
}

/// The actor's combat targets: a `BSSimpleArray` of `targets` (`None`: an array with no buffer).
fn combat(e: &mut Engine, actor: u32, in_combat: bool, targets: Option<&[u32]>) {
    e.mem.set_u8(actor + IS_IN_COMBAT, u8::from(in_combat));
    let array = e.mem.alloc(0x10);
    if let Some(targets) = targets {
        let buffer = e.mem.alloc(4 * targets.len().max(1) as u32);
        for (i, &t) in targets.iter().enumerate() {
            e.mem.set_u32(buffer + 4 * i as u32, t);
        }
        e.mem.set_u32(array + ARRAY_BUFFER, buffer);
        e.mem.set_u32(array + ARRAY_SIZE, targets.len() as u32);
    } else {
        // A count with no buffer is never walked.
        e.mem.set_u32(array + ARRAY_SIZE, 3);
    }
    e.mem.set_u32(actor + COMBAT_TARGETS, array);
}

/// The player's compass: each actor with its hostile flag.
fn compass_of(e: &mut Engine, w: &World, targets: &[(u32, bool)]) {
    let entries: Vec<u32> = targets
        .iter()
        .map(|&(actor, hostile)| {
            let entry = e.mem.alloc(8);
            e.mem.set_u32(entry, actor);
            e.mem.set_u8(entry + TARGET_IS_HOSTILE, u8::from(hostile));
            entry
        })
        .collect();
    let head = list(e, &entries);
    e.mem.set_u32(w.player + COMPASS_TARGETS, head);
}

/// Calls the command on `this` over a result of 9; the result.
fn run(e: &mut Engine, this: u32) -> f64 {
    let mut words = line(e, IS_CRIME_OR_ENEMY, &[]);
    words[2] = this;
    e.mem.set_f64(RESULT, 9.0);
    let execute = e
        .mem
        .u32(nvse::table::record_of(e, IS_CRIME_OR_ENEMY) + 0x18);
    assert_eq!(e.call(execute, &words).eax & 0xff, 1);
    e.mem.f64(RESULT)
}

/// The opcode is its slot's command.
#[test]
fn the_opcode_is_its_slots_command() {
    assert_eq!(
        crate::table::slot(IS_CRIME_OR_ENEMY).unwrap().name,
        "IsCrimeOrEnemy"
    );
}

/// Something that is no actor: 1 exactly when activating it is a crime; the game is asked once
/// about the reference each time.
#[test]
fn a_thing_is_a_crime_or_nothing() {
    let (mut e, w) = world();
    compass_of(&mut e, &w, &[]);
    let door = reference(&mut e, false);
    assert_eq!(run(&mut e, door), 0.0);
    w.crime.set(true);
    assert_eq!(run(&mut e, door), 1.0);
    assert_eq!(w.asked.borrow().as_slice(), &[door, door]);
}

/// An actor whose activation is a crime: 1 unless it is a teammate; a teammate still answers 1
/// as an enemy (the second clause is asked after the first fails).
#[test]
fn a_teammates_crime_does_not_count_but_its_enmity_does() {
    let (mut e, w) = world();
    compass_of(&mut e, &w, &[]);
    let actor = reference(&mut e, true);
    combat(&mut e, actor, false, Some(&[]));
    w.crime.set(true);
    assert_eq!(run(&mut e, actor), 1.0);
    e.mem.set_u8(actor + IS_TEAMMATE, 1);
    assert_eq!(run(&mut e, actor), 0.0);
    compass_of(&mut e, &w, &[(actor, true)]);
    assert_eq!(run(&mut e, actor), 1.0);
}

/// An actor that is no crime to activate: 1 with the player among its combat targets while it
/// is in combat, or as a hostile on the player's compass; 0 out of combat, with other targets,
/// with an array that has no buffer or none at all, and as a compass target not marked hostile.
#[test]
fn an_actor_is_an_enemy_in_combat_with_the_player_or_hostile_on_the_compass() {
    let (mut e, w) = world();
    compass_of(&mut e, &w, &[]);
    let actor = reference(&mut e, true);
    let other = reference(&mut e, true);
    combat(&mut e, actor, true, Some(&[other, w.player]));
    assert_eq!(run(&mut e, actor), 1.0);
    combat(&mut e, actor, false, Some(&[other, w.player]));
    assert_eq!(run(&mut e, actor), 0.0, "not in combat");
    combat(&mut e, actor, true, Some(&[other]));
    assert_eq!(run(&mut e, actor), 0.0, "in combat with someone else");
    combat(&mut e, actor, true, None);
    assert_eq!(run(&mut e, actor), 0.0, "an array with no buffer");
    e.mem.set_u32(actor + COMBAT_TARGETS, 0);
    assert_eq!(run(&mut e, actor), 0.0, "no array");
    compass_of(&mut e, &w, &[(actor, false), (other, true)]);
    assert_eq!(run(&mut e, actor), 0.0, "on the compass, not hostile");
    compass_of(&mut e, &w, &[(other, true), (actor, true)]);
    assert_eq!(run(&mut e, actor), 1.0);
    assert_eq!(w.asked.borrow().len(), 7);
}
