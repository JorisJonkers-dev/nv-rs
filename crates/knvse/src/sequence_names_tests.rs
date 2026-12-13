// SPDX-License-Identifier: GPL-3.0-only
use super::*;
use crate::play::{IS_ANIM_QUEUED, QUEUE_NEXT_ANIM};
use crate::test_support::rig::{self, pooled, run, sequence};
use crate::test_support::s;
use std::cell::RefCell;

thread_local! {
    static ASKED: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
}

/// The sequence's name (`+8`), as text.
fn name_of(e: &Engine, seq: u32) -> Vec<u8> {
    e.mem.cstr(e.mem.u32(seq + 8)).to_vec()
}

/// The stand-in for `NiControllerSequence::SetName`: the handle is stored.
fn with_set_name(e: &mut Engine) {
    e.register(SEQUENCE_SET_NAME, |e, a| {
        let handle = e.mem.u32(a[1]);
        e.mem.set_u32(a[0] + 8, handle);
        a[1].into_ret()
    });
}

/// What the KF model's finish does at its last call (`0043b7e0`): the seam is asked, and when
/// nobody takes it the sequence is named `name` as it is spelled.
fn game_names(e: &mut Engine, seq: u32, name: &str) {
    with_fixed_string(e, name.as_bytes(), |e, fixed| {
        if e.site(SEQUENCE_NAMED.addr(), &[seq, fixed]).is_none() {
            e.call(SEQUENCE_SET_NAME, &args![seq, fixed]);
        }
    });
}

/// nv-rs#1365: the game loaded the file first and named its sequence with its own spelling of
/// the path. QueueNextAnim then finds that sequence, and IsAnimQueued asked in the same frame
/// (nothing runs in between) answers 1.
#[test]
fn a_sequence_the_game_loaded_is_queued_and_seen_queued_in_the_same_frame() {
    let mut e = rig::engine();
    with_set_name(&mut e);
    let seq = sequence(&mut e, 0, "JumpLandBackward", Some((0x0312, [0, 0, 0])));
    let path = "Characters\\_Male\\MTJumpLandBackward.kf";
    game_names(&mut e, seq, path);
    assert_eq!(
        name_of(&e, seq),
        b"characters\\_male\\mtjumplandbackward.kf"
    );
    assert_eq!(run(&mut e, QUEUE_NEXT_ANIM, &[s(path)]), 1.0);
    assert_eq!(run(&mut e, IS_ANIM_QUEUED, &[s(path)]), 1.0);
    let queued = e.ext::<crate::State>().anims[&rig::ANIMATION]
        .queued
        .clone();
    assert_eq!(queued, vec![(0x0312, seq)], "the game's own sequence");
}

/// Only a name that ends `.kf` is changed; any other is the exe's to store.
#[test]
fn only_a_kf_name_is_lowered() {
    let mut e = rig::engine();
    with_set_name(&mut e);
    let seq = sequence(&mut e, 0, "x", None);
    game_names(&mut e, seq, "Meshes\\A\\Walk.KF");
    assert_eq!(name_of(&e, seq), b"meshes\\a\\walk.kf");
    game_names(&mut e, seq, "JumpLand");
    assert_eq!(name_of(&e, seq), b"JumpLand");
    let fixed = rig::R + 0x1e000;
    for name in ["JumpLand", "a\\lower.kf", "Open.kfx", "kf"] {
        let handle = pooled(&mut e, name.as_bytes());
        e.mem.set_u32(fixed, handle);
        assert_eq!(sequence_named(&mut e, &[seq, fixed]), None, "{name}");
    }
    e.mem.set_u32(fixed, 0);
    assert_eq!(sequence_named(&mut e, &[seq, fixed]), None, "no name");
}

/// The manager's sequence by name asks its map in lower case for a `.kf` name and answers what
/// the map answers; any other name is the exe's to look up.
#[test]
fn a_kf_name_is_asked_for_in_lower_case() {
    let mut e = rig::engine();
    ASKED.with(|a| a.borrow_mut().clear());
    e.register(MAP_GET_AT, |e, a| {
        let key = e.mem.cstr(a[1]).to_vec();
        let found = key == b"a\\walk.kf";
        ASKED.with(|l| l.borrow_mut().push(key));
        if found {
            e.mem.set_u32(a[2], 0x1234);
        }
        // The game's lookup answers in `al`.
        (0xabcd_ef00 | u32::from(found)).into_ret()
    });
    let (map, out) = (rig::R + 0x1e100, rig::R + 0x1e200);
    let key = pooled(&mut e, b"A\\Walk.KF");
    assert_eq!(sequence_by_name(&mut e, &[map, key, out]), Some(1));
    assert_eq!(e.mem.u32(out), 0x1234);
    let key = pooled(&mut e, b"A\\Run.kf");
    assert_eq!(sequence_by_name(&mut e, &[map, key, out]), Some(0));
    for name in ["Open", "a\\walk.kf"] {
        let key = pooled(&mut e, name.as_bytes());
        assert_eq!(sequence_by_name(&mut e, &[map, key, out]), None, "{name}");
    }
    assert_eq!(sequence_by_name(&mut e, &[map, 0, out]), None);
    assert_eq!(
        ASKED.with(|a| a.borrow().clone()),
        vec![b"a\\walk.kf".to_vec(), b"a\\run.kf".to_vec()]
    );
}

/// The locomotion check's pieces ("Hurt\", "Female\") are found in a lower-case name.
#[test]
fn a_piece_is_found_in_a_name_without_case() {
    let mut e = rig::engine();
    let text = pooled(&mut e, b"characters\\_male\\hurt\\mtidle.kf");
    let hurt = pooled(&mut e, b"Hurt\\");
    let female = pooled(&mut e, b"Female\\");
    let empty = pooled(&mut e, b"");
    assert_eq!(name_searched(&mut e, &[text, hurt]), Some(text + 17));
    assert_eq!(name_searched(&mut e, &[text, female]), Some(0));
    assert_eq!(name_searched(&mut e, &[text, empty]), Some(text));
    assert_eq!(
        name_searched(&mut e, &[hurt, text]),
        Some(0),
        "longer piece"
    );
}

/// The three seams are in only while kNVSE answers "installed".
#[test]
fn the_seams_are_in_only_with_the_switch() {
    let mut e = crate::test_support::engine_as(false);
    e.map(rig::R, 0x1000);
    e.mem.set_u32(rig::R, 0);
    for slot in [SEQUENCE_NAMED, SEQUENCE_BY_NAME, NAME_SEARCHED] {
        assert_eq!(e.site(slot.addr(), &[rig::R, rig::R, rig::R]), None);
    }
    let mut e = rig::engine();
    let text = pooled(&mut e, b"Hurt\\x");
    assert_eq!(e.site(NAME_SEARCHED.addr(), &[text, text]), Some(text));
}
