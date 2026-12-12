// SPDX-License-Identifier: GPL-3.0-only
//! The tracked plays on the rig: a KF beside custom group files runs the scripts registered for
//! those groups every frame with `ThisAnim` naming it, and its clean-up scripts when the play
//! ends; a script's play owned to its end is eased out there.

use super::*;
use crate::registry::{File, Ident, Source};
use crate::test_support::rig::{self, calls, calls_of, run, sequence, ACTOR, ANIMATION};
use crate::test_support::{r, s, set_script_ref};
use fork_catalogue::{covers, ids};
use nvse::plugins::{dispatch, msg};

const SCRIPT: u32 = rig::R + 0x6100;
const CLEAN_UP: u32 = rig::R + 0x6200;
const NOT_A_SCRIPT: u32 = rig::R + 0x6300;

fn scripts(e: &mut Engine) {
    for (form, kind) in [(SCRIPT, 0x11), (CLEAN_UP, 0x11), (NOT_A_SCRIPT, 0x28)] {
        e.mem.set_u8(form + 4, kind);
    }
    set_script_ref(e, 1, SCRIPT);
    set_script_ref(e, 2, CLEAN_UP);
    set_script_ref(e, 3, NOT_A_SCRIPT);
}

/// A custom group file `idle__wave.kf` beside `idle.kf`, scripts registered for `Wave`, and the
/// sequence of `idle.kf` playing as the actor's idle (slot 0; group 3's type is 0).
fn world() -> (Engine, u32) {
    let mut e = rig::engine();
    scripts(&mut e);
    let source = Source {
        ident: Some(Ident::EVERYONE),
        ..Source::default()
    };
    let file = File {
        path: b"a\\_male\\idle__wave.kf".to_vec(),
        first_person: false,
    };
    assert_eq!(crate::register(&mut e, &source, &[file], true), 1);
    assert_eq!(
        run(&mut e, REGISTER_CUSTOM_ANIM_GROUP, &[s("Wave"), r(1), r(2)]),
        1.0
    );
    let seq = sequence(&mut e, 0, "a\\_male\\idle.kf", Some((3, [0, 0, 0])));
    e.mem.set_u32(seq + SEQUENCE_STATE, 1);
    e.mem.set_u32(0x0119_77d8 + 0x24 * 3 + 8, 0);
    e.mem.set_u32(ANIMATION + ANIMATION_SEQUENCES, seq);
    (e, seq)
}

/// A pair is registered once; a form that is no script is refused.
#[test]
fn register_custom_anim_group_registers_each_pair_once() {
    covers(&[ids::extenders::knvse::REGISTERCUSTOMANIMGROUP]);
    let mut e = rig::engine();
    scripts(&mut e);
    assert_eq!(
        run(&mut e, REGISTER_CUSTOM_ANIM_GROUP, &[s("Wave"), r(1)]),
        1.0
    );
    assert_eq!(
        run(&mut e, REGISTER_CUSTOM_ANIM_GROUP, &[s("WAVE"), r(1)]),
        0.0
    );
    assert_eq!(
        run(&mut e, REGISTER_CUSTOM_ANIM_GROUP, &[s("wave"), r(1), r(2)]),
        1.0
    );
    assert_eq!(
        run(&mut e, REGISTER_CUSTOM_ANIM_GROUP, &[s("x"), r(3)]),
        0.0
    );
    assert_eq!(
        run(&mut e, REGISTER_CUSTOM_ANIM_GROUP, &[s("x"), r(1), r(3)]),
        0.0
    );
    assert_eq!(
        e.ext::<State>().custom_groups[&b"wave".to_vec()],
        vec![(SCRIPT, 0), (SCRIPT, CLEAN_UP)]
    );
}

/// Each frame the group's script runs on the actor with the custom file's path, `ThisAnim`
/// naming the sequence; once another sequence takes the section the clean-up script runs and the
/// play is no longer tracked.
#[test]
fn custom_group_scripts_run_every_frame_with_this_anim_set() {
    covers(&[
        ids::extenders::knvse::REGISTERCUSTOMANIMGROUP,
        ids::extenders::knvse::THISANIM,
    ]);
    let (mut e, seq) = world();
    assert!(handle(&mut e, ANIMATION, seq, Player::Group));
    for _ in 0..2 {
        dispatch(&mut e, msg::MAIN_GAME_LOOP, 0, 0);
        let got = super::calls();
        assert_eq!(got.len(), 1);
        assert_eq!(
            got[0],
            (
                SCRIPT,
                ACTOR,
                b"a\\_male\\idle__wave.kf".to_vec(),
                false,
                b"a\\_male\\idle.kf".to_vec()
            )
        );
    }
    assert!(
        e.ext::<State>().this_anim.is_empty(),
        "set only during the scripts"
    );
    e.mem.set_u32(ANIMATION + ANIMATION_SEQUENCES, 0x1234);
    dispatch(&mut e, msg::MAIN_GAME_LOOP, 0, 0);
    let got = super::calls();
    assert_eq!(got.len(), 2, "the script, then its clean-up");
    assert_eq!((got[1].0, got[1].1), (CLEAN_UP, ACTOR));
    assert!(e.ext::<State>().times.is_empty());
}

/// A dead actor ends the play at once (its clean-up runs, no script).
#[test]
fn a_dead_actor_ends_the_play() {
    let (mut e, seq) = world();
    handle(&mut e, ANIMATION, seq, Player::Group);
    dispatch(&mut e, msg::MAIN_GAME_LOOP, 0, 0);
    super::calls();
    rig::DEAD.with(|d| *d.borrow_mut() = true);
    dispatch(&mut e, msg::MAIN_GAME_LOOP, 0, 0);
    let got = super::calls();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, CLEAN_UP);
    assert!(e.ext::<State>().times.is_empty());
}

/// A script's play owned to its end (PlayAnimationPath, not looping) is eased out over its
/// blend out once its time reaches the end key.
#[test]
fn a_play_to_its_end_is_eased_out_at_its_end_key() {
    let mut e = rig::engine();
    let seq = sequence(&mut e, 0, "a\\wave.kf", Some((3, [0, 0, 3])));
    e.mem.set_u32(seq + SEQUENCE_STATE, 1);
    e.mem.set_f32(seq + 0x30, 2.0);
    e.mem.set_f32(seq + 0x34, 0.0);
    e.mem.set_f32(seq + 0x3c, 1.0);
    assert!(handle(&mut e, ANIMATION, seq, Player::ScriptToEnd));
    dispatch(&mut e, msg::MAIN_GAME_LOOP, 0, 0);
    assert!(e.ext::<State>().times.contains_key(&seq));
    e.mem.set_f32(seq + 0x3c, 2.0);
    dispatch(&mut e, msg::MAIN_GAME_LOOP, 0, 0);
    let d = calls_of(&calls(), SEQUENCE_DEACTIVATE);
    assert_eq!(d.len(), 1);
    assert_eq!((d[0][0], rig::fl(d[0][1])), (seq, 0.1));
    assert!(e.ext::<State>().times.is_empty());
}

/// `ThisAnim` and `ThisAnimDir`: the path and its folder while a play's scripts run, empty
/// otherwise.
#[test]
fn this_anim_and_its_folder() {
    covers(&[
        ids::extenders::knvse::THISANIM,
        ids::extenders::knvse::THISANIMDIR,
    ]);
    let mut e = rig::engine();
    let text = |e: &mut Engine, op| {
        let id = run(e, op, &[]);
        nvse::vars::string(e, id as u32).expect("a string")
    };
    assert_eq!(text(&mut e, THIS_ANIM), b"");
    assert_eq!(text(&mut e, THIS_ANIM_DIR), b"");
    e.ext::<State>().this_anim = b"a\\_male\\idle.kf".to_vec();
    assert_eq!(text(&mut e, THIS_ANIM), b"a\\_male\\idle.kf");
    assert_eq!(text(&mut e, THIS_ANIM_DIR), b"a\\_male\\");
    e.ext::<State>().this_anim = b"idle.kf".to_vec();
    assert_eq!(text(&mut e, THIS_ANIM_DIR), b"");
}
