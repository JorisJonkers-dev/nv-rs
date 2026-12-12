// SPDX-License-Identifier: GPL-3.0-only
//! The commands that read and set the playing animations, through their records: which
//! animation and sequence they find for an actor and the player, and what they answer or write.

use super::*;
use crate::test_support::{call, engine, n, s};
use fork_catalogue::{covers, ids};
use std::cell::RefCell;

const W: u32 = 0x0302_8000;
const ACTOR: u32 = W;
const ACTOR_VTABLE: u32 = W + 0x800;
const PROCESS: u32 = W + 0x900;
const PROCESS_VTABLE: u32 = W + 0xa00;
/// The stand-ins of `TESObjectREFR::GetAnimation` (the word at `+0x200` of the reference) and
/// `BaseProcess::GetAnimData` (the word at `+0x10` of the process).
const REFR_ANIMATION_FN: u32 = 0x0302_f000;
const PROCESS_ANIMATION_FN: u32 = 0x0302_f010;
/// The process's (third-person) animation and the player's first-person one, with their
/// managers.
const THIRD: u32 = W + 0x1000;
const FIRST: u32 = W + 0x1400;
const THIRD_MANAGER: u32 = W + 0x2000;
const FIRST_MANAGER: u32 = W + 0x2200;
const ACTIVE_ITEMS: u32 = W + 0x2400;
const TEXT_KEYS: u32 = W + 0x2800;
const POOL: u32 = W + 0x6000;

thread_local! {
    /// The pooled strings (`NiFixedString`s), and every (manager, sequence) the managers hold.
    static POOLED: RefCell<Vec<(Vec<u8>, u32)>> = const { RefCell::new(Vec::new()) };
    static HELD: RefCell<Vec<(u32, u32)>> = const { RefCell::new(Vec::new()) };
}

/// The pooled string of `text` (one address per text, as the game's string table gives).
fn pooled(e: &mut Engine, text: &[u8]) -> u32 {
    POOLED.with(|p| {
        let mut p = p.borrow_mut();
        if let Some(&(_, at)) = p.iter().find(|(t, _)| t == text) {
            return at;
        }
        let at = POOL + 0x80 * p.len() as u32;
        e.mem.write(at, text);
        e.mem.set_u8(at + text.len() as u32, 0);
        p.push((text.to_vec(), at));
        at
    })
}

/// An NPC (not the player) whose process answers [`THIRD`]; the managers and the stand-ins.
fn world() -> Engine {
    POOLED.with(|p| p.borrow_mut().clear());
    HELD.with(|h| h.borrow_mut().clear());
    let mut e = engine();
    e.mem.set_u8(ACTOR + crate::seam::FORM_TYPE, 0x3b);
    e.mem.set_u32(ACTOR, ACTOR_VTABLE);
    e.mem
        .set_u32(ACTOR_VTABLE + REFR_GET_ANIMATION, REFR_ANIMATION_FN);
    e.mem.set_u32(ACTOR + 0x200, THIRD);
    e.mem.set_u32(ACTOR + 0x68, PROCESS);
    e.mem.set_u32(PROCESS, PROCESS_VTABLE);
    e.mem
        .set_u32(PROCESS_VTABLE + PROCESS_GET_ANIM_DATA, PROCESS_ANIMATION_FN);
    e.mem.set_u32(PROCESS + 0x10, THIRD);
    e.mem.set_u32(THIRD + ANIMATION_MANAGER, THIRD_MANAGER);
    e.mem.set_u32(FIRST + ANIMATION_MANAGER, FIRST_MANAGER);
    e.register(REFR_ANIMATION_FN, |e, a| e.mem.u32(a[0] + 0x200).into_ret());
    e.register(PROCESS_ANIMATION_FN, |e, a| {
        e.mem.u32(a[0] + 0x10).into_ret()
    });
    e.register(FIXED_STRING_CONSTRUCT, |e, a| {
        let text = e.mem.cstr(a[1]).to_vec();
        let at = pooled(e, &text);
        e.mem.set_u32(a[0], at);
        a[0].into_ret()
    });
    e.register(FIXED_STRING_DESTRUCT, |e, a| {
        e.mem.set_u32(a[0], 0);
        Ret::default()
    });
    e.register(MANAGER_SEQUENCE_BY_NAME, |e, a| {
        let name = e.mem.u32(a[1]);
        HELD.with(|h| {
            h.borrow()
                .iter()
                .find(|&&(m, s)| m == a[0] && e.mem.u32(s + crate::seam::SEQUENCE_NAME) == name)
                .map_or(0, |&(_, s)| s)
        })
        .into_ret()
    });
    e
}

/// The player is [`ACTOR`], in first person when `first`, with [`FIRST`] as its first-person
/// animation.
fn make_player(e: &mut Engine, first: bool) {
    e.set_global(crate::seam::PLAYER_SINGLETON, ACTOR);
    e.mem.set_u32(ACTOR + PLAYER_FIRST_PERSON_ANIMATION, FIRST);
    e.mem.set_u8(ACTOR + PLAYER_THIRD_PERSON, u8::from(!first));
}

/// A sequence named `path` that `manager` holds, in `state`, of group `group` (none for 0).
fn sequence(e: &mut Engine, at: u32, manager: u32, path: &str, state: u32, group: u16) -> u32 {
    let seq = W + 0x3000 + 0x100 * at;
    let name = pooled(e, path.as_bytes());
    e.mem.set_u32(seq + crate::seam::SEQUENCE_NAME, name);
    e.mem.set_u32(seq + SEQUENCE_OWNER, manager);
    e.mem.set_u32(seq + SEQUENCE_STATE, state);
    if group != 0 {
        let object = W + 0x5000 + 0x20 * at;
        e.mem.set_u16(object + ANIM_GROUP_ID, group);
        e.mem.set_u32(seq + SEQUENCE_ANIM_GROUP, object);
    }
    HELD.with(|h| h.borrow_mut().push((manager, seq)));
    seq
}

fn f(v: f32) -> Vec<u8> {
    let mut b = vec![b'z'];
    b.extend_from_slice(&f64::from(v).to_le_bytes());
    b
}

fn texts(e: &mut Engine, array: f64) -> Vec<Vec<u8>> {
    let id = array as u32;
    assert_ne!(id, 0, "an array");
    (0..)
        .map_while(|i| {
            nvse::vars::get_element(e, id, &nvse::vars::Key::Number(f64::from(i))).map(
                |el| match el.data {
                    nvse::vars::Data::Str(t) => t,
                    other => panic!("{other:?}"),
                },
            )
        })
        .collect()
}

/// The records: each command at its opcode with its name and parameter count.
#[test]
fn the_commands_are_registered_at_the_builders_opcodes() {
    let e = engine();
    for c in commands() {
        let record = nvse::table::record_of(&e, c.opcode);
        assert_eq!(e.mem.cstr(e.mem.u32(record)), c.name.as_bytes());
        assert_eq!(
            e.mem.u16(record + 0x12),
            c.params.len() as u16,
            "{}",
            c.name
        );
        assert!(
            crate::commands::COMMAND_NAMES.contains(&c.name),
            "{}",
            c.name
        );
    }
}

/// The path of the sequence of each of the 8 types, empty where none plays; no array without an
/// actor.
#[test]
fn get_playing_anim_sequence_paths_lists_the_eight_types() {
    covers(&[ids::extenders::knvse::GETPLAYINGANIMSEQUENCEPATHS]);
    let mut e = world();
    let idle = sequence(&mut e, 0, THIRD_MANAGER, "a\\idle.kf", 1, 0);
    let weapon = sequence(&mut e, 1, THIRD_MANAGER, "a\\attack.kf", 1, 0);
    e.mem.set_u32(THIRD + ANIMATION_SEQUENCES, idle);
    e.mem.set_u32(THIRD + ANIMATION_SEQUENCES + 16, weapon);
    let (ok, id) = call(&mut e, GET_PLAYING_ANIM_SEQUENCE_PATHS, ACTOR, &[]);
    assert_eq!(ok, 1);
    let got = texts(&mut e, id);
    let want: Vec<&[u8]> = vec![b"a\\idle.kf", b"", b"", b"", b"a\\attack.kf", b"", b"", b""];
    assert_eq!(got, want);
    assert_eq!(call(&mut e, GET_PLAYING_ANIM_SEQUENCE_PATHS, 0, &[]).1, 0.0);
}

/// Playing while active and not easing out; the path is lower-cased; an unknown path is 0.
#[test]
fn is_anim_sequence_playing_reads_the_state() {
    covers(&[ids::extenders::knvse::ISANIMSEQUENCEPLAYING]);
    let mut e = world();
    let seq = sequence(&mut e, 0, THIRD_MANAGER, "a\\walk.kf", 1, 0);
    for (state, want) in [(1, 1.0), (2, 1.0), (3, 0.0), (0, 0.0)] {
        e.mem.set_u32(seq + SEQUENCE_STATE, state);
        let got = call(&mut e, IS_ANIM_SEQUENCE_PLAYING, ACTOR, &[s("A\\Walk.KF")]).1;
        assert_eq!(got, want, "state {state}");
    }
    e.mem.set_u32(seq + SEQUENCE_STATE, 1);
    assert_eq!(
        call(&mut e, IS_ANIM_SEQUENCE_PLAYING, ACTOR, &[s("a\\run.kf")]).1,
        0.0
    );
}

/// The player in first person: a path the first-person manager lacks is found in the
/// third-person one.
#[test]
fn the_player_falls_back_to_the_other_point_of_view() {
    covers(&[ids::extenders::knvse::GETANIMCURRENTTIME]);
    let mut e = world();
    make_player(&mut e, true);
    let third = sequence(&mut e, 0, THIRD_MANAGER, "a\\walk.kf", 1, 0);
    let first = sequence(&mut e, 1, FIRST_MANAGER, "a\\walk.kf", 1, 0);
    e.mem.set_f32(third + SEQUENCE_LAST_SCALED_TIME, 0.25);
    e.mem.set_f32(first + SEQUENCE_LAST_SCALED_TIME, 0.75);
    let only = sequence(&mut e, 2, THIRD_MANAGER, "a\\only3rd.kf", 1, 0);
    e.mem.set_f32(only + SEQUENCE_LAST_SCALED_TIME, 1.5);
    let time = |e: &mut Engine, path| call(e, GET_ANIM_CURRENT_TIME, ACTOR, &[s(path)]).1;
    assert_eq!(time(&mut e, "a\\walk.kf"), 0.75, "first person first");
    assert_eq!(time(&mut e, "a\\only3rd.kf"), 1.5);
    make_player(&mut e, false);
    assert_eq!(time(&mut e, "a\\walk.kf"), 0.25);
    assert_eq!(time(&mut e, "a\\none.kf"), 0.0);
}

/// The weight written and read back; no reference or no sequence writes nothing.
#[test]
fn set_and_get_anim_weight() {
    covers(&[
        ids::extenders::knvse::SETANIMWEIGHT,
        ids::extenders::knvse::GETANIMWEIGHT,
    ]);
    let mut e = world();
    let seq = sequence(&mut e, 0, THIRD_MANAGER, "a\\walk.kf", 1, 0);
    e.mem.set_f32(seq + SEQUENCE_WEIGHT, 1.0);
    let (_, done) = call(&mut e, SET_ANIM_WEIGHT, ACTOR, &[s("a\\walk.kf"), f(0.5)]);
    assert_eq!(done, 1.0);
    assert_eq!(e.mem.f32(seq + SEQUENCE_WEIGHT), 0.5);
    assert_eq!(
        call(&mut e, GET_ANIM_WEIGHT, ACTOR, &[s("a\\walk.kf")]).1,
        0.5
    );
    assert_eq!(
        call(&mut e, SET_ANIM_WEIGHT, 0, &[s("a\\walk.kf"), f(0.1)]).1,
        0.0
    );
    assert_eq!(
        call(&mut e, SET_ANIM_WEIGHT, ACTOR, &[s("a\\x.kf"), f(0.1)]).1,
        0.0
    );
    assert_eq!(e.mem.f32(seq + SEQUENCE_WEIGHT), 0.5);
}

/// The offset becomes the time asked minus the time passed of the animation whose manager holds
/// the sequence (the player's first-person one for its sequence).
#[test]
fn set_anim_current_time_sets_the_offset() {
    covers(&[ids::extenders::knvse::SETANIMCURRENTTIME]);
    let mut e = world();
    e.mem.set_f32(THIRD + ANIMATION_TIME_PASSED, 10.0);
    e.mem.set_f32(FIRST + ANIMATION_TIME_PASSED, 4.0);
    let third = sequence(&mut e, 0, THIRD_MANAGER, "a\\walk.kf", 1, 0);
    let (_, done) = call(
        &mut e,
        SET_ANIM_CURRENT_TIME,
        ACTOR,
        &[s("a\\walk.kf"), f(2.5)],
    );
    assert_eq!(done, 1.0);
    assert_eq!(e.mem.f32(third + SEQUENCE_OFFSET), -7.5);
    make_player(&mut e, true);
    let first = sequence(&mut e, 1, FIRST_MANAGER, "a\\aim.kf", 1, 0);
    call(
        &mut e,
        SET_ANIM_CURRENT_TIME,
        ACTOR,
        &[s("a\\aim.kf"), f(5.0)],
    );
    assert_eq!(e.mem.f32(first + SEQUENCE_OFFSET), 1.0);
}

/// The time passed of the animation the actor shows (-1: the player's point of view), written
/// and read.
#[test]
fn global_anim_time_is_the_animations_time_passed() {
    covers(&[
        ids::extenders::knvse::SETGLOBALANIMTIME,
        ids::extenders::knvse::GETGLOBALANIMTIME,
    ]);
    let mut e = world();
    let (_, done) = call(&mut e, SET_GLOBAL_ANIM_TIME, ACTOR, &[f(3.0)]);
    assert_eq!(done, 1.0);
    assert_eq!(e.mem.f32(THIRD + ANIMATION_TIME_PASSED), 3.0);
    assert_eq!(call(&mut e, GET_GLOBAL_ANIM_TIME, ACTOR, &[]).1, 3.0);
    make_player(&mut e, true);
    call(&mut e, SET_GLOBAL_ANIM_TIME, ACTOR, &[f(6.0)]);
    assert_eq!(e.mem.f32(FIRST + ANIMATION_TIME_PASSED), 6.0);
    assert_eq!(call(&mut e, GET_GLOBAL_ANIM_TIME, ACTOR, &[n(0)]).1, 3.0);
    assert_eq!(call(&mut e, GET_GLOBAL_ANIM_TIME, ACTOR, &[n(1)]).1, 6.0);
    assert_eq!(call(&mut e, GET_GLOBAL_ANIM_TIME, 0, &[]).1, 0.0);
}

/// The paths of the active set's sequences that are not inactive, in its order.
#[test]
fn get_active_anims_lists_the_active_set() {
    covers(&[ids::extenders::knvse::GETACTIVEANIMS]);
    let mut e = world();
    let a = sequence(&mut e, 0, THIRD_MANAGER, "a\\one.kf", 1, 0);
    let b = sequence(&mut e, 1, THIRD_MANAGER, "a\\two.kf", 0, 0);
    let c = sequence(&mut e, 2, THIRD_MANAGER, "a\\three.kf", 2, 0);
    for (i, s) in [a, 0, b, c].into_iter().enumerate() {
        e.mem.set_u32(ACTIVE_ITEMS + 4 * i as u32, s);
    }
    e.mem.set_u32(THIRD_MANAGER + 0x44, ACTIVE_ITEMS);
    e.mem.set_u32(THIRD_MANAGER + 0x48, 8);
    e.mem.set_u32(THIRD_MANAGER + 0x4c, 4);
    let (_, id) = call(&mut e, GET_ACTIVE_ANIMS, ACTOR, &[]);
    let want: Vec<&[u8]> = vec![b"a\\one.kf", b"a\\three.kf"];
    assert_eq!(texts(&mut e, id), want);
}

/// 1 when the sequence of the group's type is of that base group (any hand type) and active.
#[test]
fn is_anim_playing_alt_checks_the_types_sequence() {
    covers(&[ids::extenders::knvse::ISANIMPLAYINGALT]);
    let mut e = world();
    // `Forward` (3) is a movement group.
    e.mem.set_u32(0x0119_77d8 + 0x24 * 3 + 8, 1);
    let seq = sequence(&mut e, 0, THIRD_MANAGER, "a\\forward.kf", 1, 0x0203);
    e.mem.set_u32(THIRD + ANIMATION_SEQUENCES + 4, seq);
    let group = |v: u16| v.to_le_bytes().to_vec();
    assert_eq!(call(&mut e, IS_ANIM_PLAYING_ALT, ACTOR, &[group(3)]).1, 1.0);
    assert_eq!(call(&mut e, IS_ANIM_PLAYING_ALT, ACTOR, &[group(0)]).1, 0.0);
    e.mem.set_u32(seq + SEQUENCE_STATE, 0);
    assert_eq!(call(&mut e, IS_ANIM_PLAYING_ALT, ACTOR, &[group(3)]).1, 0.0);
}

/// The path of the sequence of a type, empty for none or a type past the 8.
#[test]
fn get_anim_path_by_sequence_type_names_the_sequence() {
    covers(&[ids::extenders::knvse::GETANIMPATHBYSEQUENCETYPE]);
    let mut e = world();
    let seq = sequence(&mut e, 0, THIRD_MANAGER, "a\\fire.kf", 1, 0);
    e.mem.set_u32(THIRD + ANIMATION_SEQUENCES + 16, seq);
    let text = |e: &mut Engine, kind| {
        let (_, id) = call(e, GET_ANIM_PATH_BY_SEQUENCE_TYPE, ACTOR, &[n(kind)]);
        nvse::vars::string(e, id as u32).expect("a string")
    };
    assert_eq!(text(&mut e, 4), b"a\\fire.kf");
    assert_eq!(text(&mut e, 0), b"");
    assert_eq!(text(&mut e, 8), b"");
}

/// Bits 8 to 11 of the sequence's group; -1 without a group.
#[test]
fn get_anim_hand_type_reads_the_group() {
    covers(&[ids::extenders::knvse::GETANIMHANDTYPE]);
    let mut e = world();
    sequence(&mut e, 0, THIRD_MANAGER, "a\\2hr.kf", 1, 0x0403);
    sequence(&mut e, 1, THIRD_MANAGER, "a\\plain.kf", 1, 0);
    assert_eq!(
        call(&mut e, GET_ANIM_HAND_TYPE, ACTOR, &[s("a\\2hr.kf")]).1,
        4.0
    );
    assert_eq!(
        call(&mut e, GET_ANIM_HAND_TYPE, ACTOR, &[s("a\\plain.kf")]).1,
        -1.0
    );
}

/// The time of the first key whose text is the text asked (as a pooled string), -1 for none.
#[test]
fn get_anim_text_key_time_finds_the_first_key() {
    covers(&[ids::extenders::knvse::GETANIMTEXTKEYTIME]);
    let mut e = world();
    let seq = sequence(&mut e, 0, THIRD_MANAGER, "a\\attack.kf", 1, 0x0003);
    let items = TEXT_KEYS + 0x40;
    for (i, (time, text)) in [(0.0, "start"), (0.5, "hit"), (0.9, "hit"), (1.25, "end")]
        .into_iter()
        .enumerate()
    {
        let at = items + 8 * i as u32;
        e.mem.set_f32(at, time);
        let name = pooled(&mut e, text.as_bytes());
        e.mem.set_u32(at + 4, name);
    }
    e.mem.set_u32(TEXT_KEYS + 0xc, 4);
    e.mem.set_u32(TEXT_KEYS + 0x10, items);
    e.mem.set_u32(seq + SEQUENCE_TEXT_KEYS, TEXT_KEYS);
    let key =
        |e: &mut Engine, k| call(e, GET_ANIM_TEXT_KEY_TIME, ACTOR, &[s("a\\attack.kf"), s(k)]).1;
    assert_eq!(key(&mut e, "hit"), 0.5);
    assert_eq!(key(&mut e, "end"), 1.25);
    assert_eq!(key(&mut e, "Hit"), -1.0);
    assert_eq!(key(&mut e, "none"), -1.0);
}

/// The process animation's movement speed multiplier; `CloneAnimation` does nothing.
#[test]
fn movement_speed_mult_and_clone_animation() {
    covers(&[
        ids::extenders::knvse::GETANIMMOVEMENTSPEEDMULT,
        ids::extenders::knvse::CLONEANIMATION,
    ]);
    let mut e = world();
    e.mem.set_f32(THIRD + 0x10c, 1.5);
    assert_eq!(
        call(&mut e, GET_ANIM_MOVEMENT_SPEED_MULT, ACTOR, &[]).1,
        1.5
    );
    assert_eq!(call(&mut e, GET_ANIM_MOVEMENT_SPEED_MULT, 0, &[]).1, 0.0);
    let before = e.mem.f32(THIRD + 0x10c);
    assert_eq!(call(&mut e, CLONE_ANIMATION, ACTOR, &[]), (1, 0.0));
    assert_eq!(e.mem.f32(THIRD + 0x10c), before);
}
