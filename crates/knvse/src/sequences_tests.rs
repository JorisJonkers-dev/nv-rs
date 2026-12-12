// SPDX-License-Identifier: GPL-3.0-only
//! PlayAnimSequenceEx and SetAnimSequenceFrequencyAlt: which manager they find (the scene root's
//! or a named node's, the exact `NiControllerManager` type) and what they ask of it.

use super::*;
use crate::playing::{FIXED_STRING_CONSTRUCT, FIXED_STRING_DESTRUCT, SEQUENCE_WEIGHT};
use crate::test_support::{call, engine, n, s};
use fork_catalogue::{covers, ids};
use std::cell::RefCell;

const W: u32 = 0x0303_0000;
const REFERENCE: u32 = W;
const REFERENCE_VTABLE: u32 = W + 0x100;
const ROOT: u32 = W + 0x800;
const NODE: u32 = W + 0x900;
/// A controller of another type first, then the manager, on each object.
const OTHER: u32 = W + 0x400;
const ROOT_MANAGER: u32 = W + 0xb00;
const NODE_MANAGER: u32 = W + 0xc00;
const CONTROLLER_VTABLE: u32 = W + 0xd00;
const MANAGER_VTABLE: u32 = W + 0xd40;
const SEQUENCE: u32 = W + 0xe00;
const NAME_TEXT: u32 = W + 0xf00;
const GET_3D_FN: u32 = 0x0303_f000;
const OTHER_TYPE_FN: u32 = 0x0303_f010;
const MANAGER_TYPE_FN: u32 = 0x0303_f020;

thread_local! {
    /// Each `ActivateSequence` call's words after `this`.
    static ACTIVATED: RefCell<Vec<Vec<u32>>> = const { RefCell::new(Vec::new()) };
}

/// A reference whose root holds `ROOT_MANAGER` and whose node "Bip01" holds `NODE_MANAGER`, each
/// after a controller of another type; the manager of `manager_holds` has the sequence "Idle".
fn world(manager_holds: u32) -> Engine {
    ACTIVATED.with(|a| a.borrow_mut().clear());
    let mut e = engine();
    e.mem.set_u32(REFERENCE, REFERENCE_VTABLE);
    e.mem.set_u32(REFERENCE_VTABLE + REFR_GET_3D, GET_3D_FN);
    e.mem.set_u32(REFERENCE + 0x40, ROOT);
    e.register(GET_3D_FN, |e, a| e.mem.u32(a[0] + 0x40).into_ret());
    for (object, manager) in [(ROOT, ROOT_MANAGER), (NODE, NODE_MANAGER)] {
        e.mem.set_u32(object + 0xc, OTHER + (object & 0x100));
        e.mem.set_u32(OTHER + (object & 0x100), CONTROLLER_VTABLE);
        e.mem.set_u32(OTHER + (object & 0x100) + 0x30, manager);
        e.mem.set_u32(manager, MANAGER_VTABLE);
    }
    e.mem.set_u32(CONTROLLER_VTABLE + 0x8, OTHER_TYPE_FN);
    e.mem.set_u32(MANAGER_VTABLE + 0x8, MANAGER_TYPE_FN);
    e.register(OTHER_TYPE_FN, |_, _| 0x011f_0000u32.into_ret());
    e.register(MANAGER_TYPE_FN, |_, _| CONTROLLER_MANAGER_RTTI.into_ret());
    e.register(GET_OBJECT_BY_NAME, |e, a| {
        let found = e.mem.cstr(a[1]) == b"Bip01" && a[0] == ROOT;
        (if found { NODE } else { 0 }).into_ret()
    });
    e.mem.write(NAME_TEXT, b"Idle\0");
    e.register(FIXED_STRING_CONSTRUCT, |e, a| {
        let same = e.mem.cstr(a[1]) == b"Idle";
        e.mem
            .set_u32(a[0], if same { NAME_TEXT } else { NAME_TEXT + 0x40 });
        a[0].into_ret()
    });
    e.register(FIXED_STRING_DESTRUCT, |_, _| Ret::default());
    e.mem.set_u32(SEQUENCE + 0x50, manager_holds);
    e.register(MANAGER_SEQUENCE_BY_NAME, |e, a| {
        let held = e.mem.u32(SEQUENCE + 0x50) == a[0] && e.mem.u32(a[1]) == NAME_TEXT;
        (if held { SEQUENCE } else { 0 }).into_ret()
    });
    e.mem.set_f32(SEQUENCE + SEQUENCE_WEIGHT, 0.75);
    e.register(ACTIVATE_SEQUENCE, |_, a| {
        ACTIVATED.with(|x| x.borrow_mut().push(a[..7].to_vec()));
        1u32.into_ret()
    });
    e
}

fn f(v: f32) -> Vec<u8> {
    let mut b = vec![b'z'];
    b.extend_from_slice(&f64::from(v).to_le_bytes());
    b
}

fn activated() -> Vec<Vec<u32>> {
    ACTIVATED.with(|a| a.borrow().clone())
}

/// The root's manager (past a controller of another type): the sequence activated from its start
/// at its own weight with the priority and ease-in given; 1 as the manager answers.
#[test]
fn play_anim_sequence_ex_activates_on_the_roots_manager() {
    covers(&[ids::extenders::knvse::PLAYANIMSEQUENCEEX]);
    let mut e = world(ROOT_MANAGER);
    let got = call(
        &mut e,
        PLAY_ANIM_SEQUENCE_EX,
        REFERENCE,
        &[s("Idle"), s(""), n(5), f(0.5)],
    );
    assert_eq!(got, (1, 1.0));
    let want = vec![
        ROOT_MANAGER,
        SEQUENCE,
        5,
        1,
        0.75f32.to_bits(),
        0.5f32.to_bits(),
        0,
    ];
    assert_eq!(activated(), vec![want]);
}

/// A named node's manager; defaults priority 0 and ease-in 0; nothing without the node, the
/// sequence or a reference.
#[test]
fn play_anim_sequence_ex_finds_the_node() {
    covers(&[ids::extenders::knvse::PLAYANIMSEQUENCEEX]);
    let mut e = world(NODE_MANAGER);
    assert_eq!(
        call(&mut e, PLAY_ANIM_SEQUENCE_EX, REFERENCE, &[s("Idle")]).1,
        0.0
    );
    let got = call(
        &mut e,
        PLAY_ANIM_SEQUENCE_EX,
        REFERENCE,
        &[s("Idle"), s("Bip01")],
    )
    .1;
    assert_eq!(got, 1.0);
    assert_eq!(activated()[0][..4], [NODE_MANAGER, SEQUENCE, 0, 1]);
    assert_eq!(activated()[0][5], 0);
    let missing = &[s("Idle"), s("Bip02")];
    assert_eq!(
        call(&mut e, PLAY_ANIM_SEQUENCE_EX, REFERENCE, missing).1,
        0.0
    );
    let other = &[s("Walk"), s("Bip01")];
    assert_eq!(call(&mut e, PLAY_ANIM_SEQUENCE_EX, REFERENCE, other).1, 0.0);
    assert_eq!(call(&mut e, PLAY_ANIM_SEQUENCE_EX, 0, &[s("Idle")]).1, 0.0);
    assert_eq!(activated().len(), 1);
}

/// The sequence's frequency written, 1; nothing without the sequence.
#[test]
fn set_anim_sequence_frequency_alt_writes_the_frequency() {
    covers(&[ids::extenders::knvse::SETANIMSEQUENCEFREQUENCYALT]);
    let mut e = world(NODE_MANAGER);
    e.mem.set_f32(SEQUENCE + SEQUENCE_FREQUENCY, 1.0);
    let args = &[s("Idle"), f(2.5), s("Bip01")];
    assert_eq!(
        call(&mut e, SET_ANIM_SEQUENCE_FREQUENCY_ALT, REFERENCE, args).1,
        1.0
    );
    assert_eq!(e.mem.f32(SEQUENCE + SEQUENCE_FREQUENCY), 2.5);
    let root = &[s("Idle"), f(3.0)];
    assert_eq!(
        call(&mut e, SET_ANIM_SEQUENCE_FREQUENCY_ALT, REFERENCE, root).1,
        0.0
    );
    assert_eq!(e.mem.f32(SEQUENCE + SEQUENCE_FREQUENCY), 2.5);
}
