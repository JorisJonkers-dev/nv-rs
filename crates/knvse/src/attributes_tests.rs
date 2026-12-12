// SPDX-License-Identifier: GPL-3.0-only
//! The commands that answer an animation's attributes and the files of a group, through their
//! records: the map's keys and values, and which files or sequences they list.

use super::*;
use crate::registry::{File, Ident, Source};
use crate::test_support::{call, engine, n, s};
use fork_catalogue::{covers, ids};
use nvse::vars::{get_element, Data};

const W: u32 = 0x0303_0000;
const ACTOR: u32 = W;
const ACTOR_VTABLE: u32 = W + 0x800;
const PROCESS: u32 = W + 0x900;
const PROCESS_VTABLE: u32 = W + 0xa00;
const ANIMATION: u32 = W + 0x1000;
const MANAGER: u32 = W + 0x1400;
const SEQ: u32 = W + 0x2000;
const OTHER: u32 = W + 0x2100;
const GROUP_OBJECT: u32 = W + 0x2800;
const TEXT_KEY_DATA: u32 = W + 0x2900;
const KEYS: u32 = W + 0x2a00;
const STRINGS: u32 = W + 0x3000;
const MAP: u32 = W + 0x3800;
const BASE: u32 = W + 0x3900;
const BASE_VTABLE: u32 = W + 0x3a00;
const LIST: u32 = W + 0x3b00;
const NODES: u32 = W + 0x3c00;
const MOVER: u32 = W + 0x3d00;
const MOVER_VTABLE: u32 = W + 0x3e00;
/// Stand-ins: the reference's animation (the word at `+0x200`), the sequence base's
/// `IsSingle` (the word at `+0x10`) and `GetSequenceByIndex` (`SEQ`), the mover's flags (the
/// word at `+0x10`).
const GET_ANIMATION_FN: u32 = 0x0303_f800;
const IS_SINGLE_FN: u32 = 0x0303_f810;
const BY_INDEX_FN: u32 = 0x0303_f820;
const FLAGS_FN: u32 = 0x0303_f830;
const NO_WEAPON_FN: u32 = 0x0303_f840;

/// A C string at `STRINGS + at`.
fn text(e: &mut Engine, at: u32, t: &str) -> u32 {
    let p = STRINGS + at;
    e.mem.write(p, t.as_bytes());
    e.mem.set_u8(p + t.len() as u32, 0);
    p
}

/// An NPC whose reference answers [`ANIMATION`]; [`SEQ`] named `a\forward.kf`, of group
/// `0x0103` (Forward, one-handed), with two text keys.
fn world() -> Engine {
    let mut e = engine();
    e.mem.set_u8(ACTOR + crate::seam::FORM_TYPE, 0x3b);
    e.mem.set_u32(ACTOR, ACTOR_VTABLE);
    e.mem.set_u32(
        ACTOR_VTABLE + crate::playing::REFR_GET_ANIMATION,
        GET_ANIMATION_FN,
    );
    e.mem.set_u32(ACTOR + 0x200, ANIMATION);
    e.mem.set_u32(ACTOR + 0x68, PROCESS);
    e.mem.set_u32(PROCESS, PROCESS_VTABLE);
    e.mem.set_u32(
        PROCESS_VTABLE + crate::playing::PROCESS_GET_ANIM_DATA,
        GET_ANIMATION_FN,
    );
    e.mem.set_u32(PROCESS + 0x200, ANIMATION);
    e.mem
        .set_u32(ANIMATION + crate::seam::ANIMATION_ACTOR, ACTOR);
    e.mem.set_u32(ANIMATION + ANIMATION_MANAGER, MANAGER);
    e.register(GET_ANIMATION_FN, |e, a| e.mem.u32(a[0] + 0x200).into_ret());
    e.mem.set_u32(PROCESS_VTABLE + 0x148, NO_WEAPON_FN);
    e.register(NO_WEAPON_FN, |_, _| 0u32.into_ret());
    let name = text(&mut e, 0, "a\\forward.kf");
    e.mem.set_u32(SEQ + SEQUENCE_NAME, name);
    e.mem.set_f32(SEQ + SEQUENCE_WEIGHT, 0.5);
    e.mem.set_u32(SEQ + SEQUENCE_CYCLE_TYPE, 2);
    e.mem.set_f32(SEQ + SEQUENCE_FREQUENCY, 1.5);
    e.mem.set_f32(SEQ + SEQUENCE_END_KEY_TIME, 2.0);
    e.mem.set_f32(SEQ + SEQUENCE_LAST_TIME, 1.0);
    e.mem.set_f32(SEQ + SEQUENCE_LAST_SCALED_TIME, 0.75);
    e.mem.set_u32(SEQ + SEQUENCE_STATE, 1);
    e.mem.set_u32(SEQ + SEQUENCE_OWNER, MANAGER);
    let accum = text(&mut e, 0x40, "Bip01");
    e.mem.set_u32(SEQ + SEQUENCE_ACCUM_ROOT_NAME, accum);
    e.mem
        .set_u16(GROUP_OBJECT + crate::playing::ANIM_GROUP_ID, 0x0103);
    e.mem
        .set_u32(SEQ + crate::playing::SEQUENCE_ANIM_GROUP, GROUP_OBJECT);
    let info = GROUP_INFOS + GROUP_INFO_SIZE * 3;
    let group_name = text(&mut e, 0x80, "Forward");
    e.mem.set_u32(info, group_name);
    e.mem.set_u32(info + GROUP_INFO_SEQUENCE_TYPE, 1);
    e.mem.set_u32(info + GROUP_INFO_ACTION_TYPE, 4);
    e.mem.set_f32(ANIMATION + ANIMATION_MOVEMENT_SPEED, 1.25);
    let start = text(&mut e, 0xc0, "Start");
    let end = text(&mut e, 0x100, "End");
    e.mem.set_u32(SEQ + SEQUENCE_TEXT_KEYS, TEXT_KEY_DATA);
    e.mem.set_u32(TEXT_KEY_DATA + TEXT_KEY_COUNT, 2);
    e.mem.set_u32(TEXT_KEY_DATA + TEXT_KEYS, KEYS);
    e.mem.set_f32(KEYS, 0.0);
    e.mem.set_u32(KEYS + 4, start);
    e.mem.set_f32(KEYS + 8, 2.0);
    e.mem.set_u32(KEYS + 12, end);
    e
}

fn get(e: &mut Engine, map: f64, key: &str) -> Option<Data> {
    assert_ne!(map, 0.0, "a map");
    get_element(e, map as u32, &Key::Str(key.as_bytes().to_vec())).map(|el| el.data)
}

fn num(e: &mut Engine, map: f64, key: &str) -> f64 {
    match get(e, map, key) {
        Some(Data::Number(v)) => v,
        other => panic!("{key}: {other:?}"),
    }
}

fn txt(e: &mut Engine, map: f64, key: &str) -> Vec<u8> {
    match get(e, map, key) {
        Some(Data::Str(t)) => t,
        other => panic!("{key}: {other:?}"),
    }
}

fn items(e: &mut Engine, array: u32) -> Vec<Data> {
    (0..)
        .map_while(|i| get_element(e, array, &Key::Number(f64::from(i))).map(|el| el.data))
        .collect()
}

fn texts(e: &mut Engine, array: f64) -> Vec<Vec<u8>> {
    assert_ne!(array, 0.0, "an array");
    items(e, array as u32)
        .into_iter()
        .map(|d| match d {
            Data::Str(t) => t,
            other => panic!("{other:?}"),
        })
        .collect()
}

/// The playing sequence of a type as a map: its own fields, the animation's times and
/// multiplier, its group and the group's table entry, its text keys; 0 for a type past the 8 or
/// an empty slot.
#[test]
fn get_playing_anim_by_sequence_type_maps_the_sequence() {
    covers(&[ids::extenders::knvse::GETPLAYINGANIMBYSEQUENCETYPE]);
    let mut e = world();
    e.mem.set_u32(ANIMATION + ANIMATION_SEQUENCES + 4, SEQ);
    let (_, map) = call(&mut e, GET_PLAYING_ANIM_BY_SEQUENCE_TYPE, ACTOR, &[n(1)]);
    assert_eq!(txt(&mut e, map, "sequenceName"), b"a\\forward.kf");
    assert_eq!(num(&mut e, map, "seqWeight"), 0.5);
    assert_eq!(num(&mut e, map, "cycleType"), 2.0);
    assert_eq!(num(&mut e, map, "frequency"), 1.5);
    assert_eq!(num(&mut e, map, "endKeyTime"), 2.0);
    assert_eq!(num(&mut e, map, "lastScaledTime"), 0.75);
    assert_eq!(num(&mut e, map, "state"), 1.0);
    assert_eq!(num(&mut e, map, "calculatedTime"), 0.75);
    assert_eq!(num(&mut e, map, "multiplier"), 1.25);
    assert_eq!(txt(&mut e, map, "accumRootName"), b"Bip01");
    assert_eq!(num(&mut e, map, "animGroupId"), f64::from(0x0103u16));
    assert_eq!(num(&mut e, map, "sequenceType"), 1.0);
    assert_eq!(num(&mut e, map, "keyType"), 4.0);
    assert_eq!(txt(&mut e, map, "animGroupName"), b"Forward");
    let Some(Data::Array(times)) = get(&mut e, map, "textKeyTimes") else {
        panic!("times")
    };
    assert_eq!(
        items(&mut e, times),
        vec![Data::Number(0.0), Data::Number(2.0)]
    );
    let Some(Data::Array(values)) = get(&mut e, map, "textKeyValues") else {
        panic!("values")
    };
    assert_eq!(
        items(&mut e, values),
        vec![Data::Str(b"Start".to_vec()), Data::Str(b"End".to_vec())]
    );
    assert_eq!(
        call(&mut e, GET_PLAYING_ANIM_BY_SEQUENCE_TYPE, ACTOR, &[n(2)]).1,
        0.0
    );
    assert_eq!(
        call(&mut e, GET_PLAYING_ANIM_BY_SEQUENCE_TYPE, ACTOR, &[n(8)]).1,
        0.0
    );
}

/// `GetAnimTime` and `GetAnimMult`: the destination frame less a thousandth while blending in as
/// the destination, 0 before the first play; each group kind's speed.
#[test]
fn anim_time_and_mult_follow_the_state_and_group() {
    let e = world();
    e.mem.set_u32(SEQ + SEQUENCE_STATE, STATE_TRANS_DEST);
    e.mem.set_f32(SEQ + SEQUENCE_DEST_FRAME, 1.0);
    assert_eq!(anim_time(&e, SEQ), 1.0 - 0.001);
    e.mem.set_f32(SEQ + SEQUENCE_DEST_FRAME, -f32::MAX);
    assert_eq!(anim_time(&e, SEQ), 0.0);
    e.mem.set_u32(SEQ + SEQUENCE_STATE, 1);
    e.mem.set_f32(SEQ + SEQUENCE_LAST_TIME, -f32::MAX);
    assert_eq!(anim_time(&e, SEQ), 0.0);
    e.mem.set_f32(ANIMATION + ANIMATION_EQUIP_SPEED, 2.0);
    e.mem.set_f32(ANIMATION + ANIMATION_RATE_OF_FIRE, 3.0);
    e.mem.set_f32(ANIMATION + ANIMATION_RELOAD_SPEED, 4.0);
    let mults: Vec<f32> = [0x03, 0x10, 0x19, 0x1a, 0xa8, 0xb1, 0xc7, 0x00, 0xa9]
        .into_iter()
        .map(|g| anim_mult(&e, ANIMATION, g))
        .collect();
    assert_eq!(mults, vec![1.25, 1.25, 2.0, 3.0, 3.0, 4.0, 4.0, 1.0, 1.0]);
}

/// The sequence of a path the actor's animation holds, with the animation's fields; nothing
/// for a path it does not hold.
#[test]
fn get_animation_attributes_maps_the_actors_sequence() {
    covers(&[ids::extenders::knvse::GETANIMATIONATTRIBUTES]);
    let mut e = world();
    e.register(crate::playing::FIXED_STRING_CONSTRUCT, |e, a| {
        e.mem.set_u32(a[0], a[1]);
        a[0].into_ret()
    });
    e.register(crate::playing::FIXED_STRING_DESTRUCT, |_, _| Ret::default());
    e.register(crate::playing::MANAGER_SEQUENCE_BY_NAME, |e, a| {
        let name = e.mem.cstr(e.mem.u32(a[1])).to_vec();
        if a[0] == MANAGER && name == b"a\\forward.kf" {
            SEQ
        } else {
            0
        }
        .into_ret()
    });
    let (_, map) = call(
        &mut e,
        GET_ANIMATION_ATTRIBUTES,
        ACTOR,
        &[s("A\\Forward.kf")],
    );
    assert_eq!(txt(&mut e, map, "sequenceName"), b"a\\forward.kf");
    assert_eq!(num(&mut e, map, "multiplier"), 1.25);
    assert_eq!(
        call(&mut e, GET_ANIMATION_ATTRIBUTES, ACTOR, &[s("a\\other.kf")]).1,
        0.0
    );
}

/// The nearest group (`PickBestAnimation` of the actor's full group: weapon hand, move type,
/// power armour) lists the files of the set the actor plays for it, else the sequences its
/// animation's map holds; nothing when the nearest is the idle for another group.
#[test]
fn get_animations_by_anim_group_lists_the_set_or_the_maps_sequences() {
    covers(&[ids::extenders::knvse::GETANIMATIONSBYANIMGROUP]);
    let mut e = world();
    e.mem.set_u32(ACTOR + ACTOR_MOVER, MOVER);
    e.mem.set_u32(MOVER, MOVER_VTABLE);
    e.mem
        .set_u32(MOVER_VTABLE + MOVER_GET_MOVEMENT_FLAGS, FLAGS_FN);
    e.mem.set_u32(MOVER + 0x10, 0x400);
    e.register(FLAGS_FN, |e, a| e.mem.u32(a[0] + 0x10).into_ret());
    e.register(IS_POWER_ARMOR_A, |_, _| 0u32.into_ret());
    e.register(IS_POWER_ARMOR_B, |_, _| 1u32.into_ret());
    e.register(PICK_BEST_ANIMATION, |_, a| {
        assert_eq!(a[0], ANIMATION);
        // Sneaking (1 << 12), power armour (1 << 15), no weapon out.
        assert_eq!(a[1] & 0xff00, 0x9000);
        assert_eq!(a[2], 0);
        if a[1] & 0xff == 9 { 0 } else { a[1] & 0xff }.into_ret()
    });
    e.mem.set_u32(ANIMATION + ANIMATION_MAP, MAP);
    e.register(MAP_LOOKUP, |e, a| {
        if a[0] == MAP && a[1] == 3 {
            e.mem.set_u32(a[2], BASE);
        }
        Ret::default()
    });
    e.mem.set_u32(BASE, BASE_VTABLE);
    e.mem
        .set_u32(BASE_VTABLE + SEQUENCE_BASE_IS_SINGLE, IS_SINGLE_FN);
    e.mem
        .set_u32(BASE_VTABLE + GET_SEQUENCE_BY_INDEX, BY_INDEX_FN);
    e.register(IS_SINGLE_FN, |e, a| e.mem.u32(a[0] + 0x10).into_ret());
    e.register(BY_INDEX_FN, |_, a| {
        assert_eq!(a[1], 0);
        SEQ.into_ret()
    });
    let group = |v: u16| v.to_le_bytes().to_vec();
    e.mem.set_u32(BASE + 0x10, 1);
    let (_, list) = call(&mut e, GET_ANIMATIONS_BY_ANIM_GROUP, ACTOR, &[group(3)]);
    assert_eq!(texts(&mut e, list), vec![b"a\\forward.kf".to_vec()]);
    // A multiple: its list's sequences in order.
    let other = text(&mut e, 0x140, "a\\forward2.kf");
    e.mem.set_u32(OTHER + SEQUENCE_NAME, other);
    e.mem.set_u32(BASE + 0x10, 0);
    e.mem.set_u32(BASE + MULTIPLE_LIST, LIST);
    e.mem.set_u32(LIST, NODES);
    e.mem.set_u32(NODES, NODES + 0x10);
    e.mem.set_u32(NODES + NODE_DATA, SEQ);
    e.mem.set_u32(NODES + 0x10, 0);
    e.mem.set_u32(NODES + 0x10 + NODE_DATA, OTHER);
    let (_, list) = call(&mut e, GET_ANIMATIONS_BY_ANIM_GROUP, ACTOR, &[group(3)]);
    assert_eq!(
        texts(&mut e, list),
        vec![b"a\\forward.kf".to_vec(), b"a\\forward2.kf".to_vec()]
    );
    // No group the animation can play: nothing.
    assert_eq!(
        call(&mut e, GET_ANIMATIONS_BY_ANIM_GROUP, ACTOR, &[group(9)]).1,
        0.0
    );
    // A set everyone plays for Forward: its files instead.
    let source = Source {
        ident: Some(Ident::EVERYONE),
        ..Source::default()
    };
    let files = ["x\\_male\\forward.kf", "x\\_male\\forward_2.kf"].map(|p| File {
        path: p.as_bytes().to_vec(),
        first_person: false,
    });
    crate::register(&mut e, &source, &files, true);
    let (_, list) = call(&mut e, GET_ANIMATIONS_BY_ANIM_GROUP, ACTOR, &[group(3)]);
    assert_eq!(
        texts(&mut e, list),
        vec![
            b"x\\_male\\forward.kf".to_vec(),
            b"x\\_male\\forward_2.kf".to_vec()
        ]
    );
}
