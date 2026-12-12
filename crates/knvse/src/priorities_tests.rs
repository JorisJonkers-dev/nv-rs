// SPDX-License-Identifier: GPL-3.0-only
//! The controlled-block priority commands: which sequence they find (a reference's scene root
//! manager, or the KF's own sequence without a reference) and the priorities they read and write.

use super::*;
use crate::playing::{FIXED_STRING_CONSTRUCT, FIXED_STRING_DESTRUCT};
use crate::test_support::{call, engine, kf_file, n, s};
use fork_catalogue::{covers, ids};

const W: u32 = 0x0303_0000;
const REFERENCE: u32 = W;
const REFERENCE_VTABLE: u32 = W + 0x100;
const ROOT: u32 = W + 0x800;
const MANAGER: u32 = W + 0x900;
const MANAGER_VTABLE: u32 = W + 0x940;
const WALK: u32 = W + 0xa00;
const RUN: u32 = W + 0xb00;
const TEXTS: u32 = W + 0x2000;
const BLOCKS: u32 = W + 0x3000;
const TAGS: u32 = W + 0x4000;
const GET_3D_FN: u32 = 0x0303_f000;
const TYPE_FN: u32 = 0x0303_f010;

/// A pooled text: one address per text.
fn text(e: &mut Engine, t: &[u8]) -> u32 {
    let mut at = TEXTS;
    while e.mem.u8(at) != 0 {
        if e.mem.cstr(at) == t {
            return at;
        }
        at += 0x40;
    }
    e.mem.write(at, t);
    e.mem.set_u8(at + t.len() as u32, 0);
    at
}

/// The sequence at `seq` controlling `blocks` (object name, priority), its arrays at slot `n`.
fn controls(e: &mut Engine, seq: u32, n: u32, blocks: &[(&str, u8)]) {
    let items = BLOCKS + 0x200 * n;
    let tags = TAGS + 0x200 * n;
    e.mem
        .set_u32(seq + SEQUENCE_ARRAY_SIZE, blocks.len() as u32);
    e.mem.set_u32(seq + SEQUENCE_INTERP_ARRAY, items);
    e.mem.set_u32(seq + SEQUENCE_ID_TAGS, tags);
    for (i, &(name, priority)) in blocks.iter().enumerate() {
        let name = text(e, name.as_bytes());
        e.mem.set_u32(tags + ID_TAG_SIZE * i as u32, name);
        e.mem.set_u8(
            items + INTERP_ITEM_SIZE * i as u32 + INTERP_PRIORITY,
            priority,
        );
    }
}

fn priority(e: &Engine, seq: u32, i: u32) -> u8 {
    let items = e.mem.u32(seq + SEQUENCE_INTERP_ARRAY);
    e.mem.u8(items + INTERP_ITEM_SIZE * i + INTERP_PRIORITY)
}

/// A reference (not an actor) whose scene root's first controller is a manager holding "walk"
/// and "run".
fn world() -> Engine {
    let mut e = engine();
    e.mem.set_u32(REFERENCE, REFERENCE_VTABLE);
    e.mem.set_u32(REFERENCE_VTABLE + REFR_GET_3D, GET_3D_FN);
    e.register(GET_3D_FN, |_, _| ROOT.into_ret());
    e.mem.set_u32(ROOT + OBJECT_CONTROLLER, MANAGER);
    e.mem.set_u32(MANAGER, MANAGER_VTABLE);
    e.mem.set_u32(MANAGER_VTABLE + OBJECT_GET_TYPE, TYPE_FN);
    e.register(TYPE_FN, |e, _| e.mem.u32(MANAGER + 0x80).into_ret());
    e.mem.set_u32(MANAGER + 0x80, CONTROLLER_MANAGER_RTTI);
    e.register(FIXED_STRING_CONSTRUCT, |e, a| {
        let t = e.mem.cstr(a[1]).to_vec();
        let at = text(e, &t);
        e.mem.set_u32(a[0], at);
        a[0].into_ret()
    });
    e.register(FIXED_STRING_DESTRUCT, |_, _| Ret::default());
    e.register(MANAGER_SEQUENCE_BY_NAME, |e, a| {
        let name = e.mem.cstr(e.mem.u32(a[1])).to_vec();
        let seq = match (a[0], name.as_slice()) {
            (MANAGER, b"walk") => WALK,
            (MANAGER, b"run") => RUN,
            _ => 0,
        };
        seq.into_ret()
    });
    controls(
        &mut e,
        WALK,
        0,
        &[("Bip01", 10), ("Bip01 Spine", 200), ("Weapon", 30)],
    );
    controls(
        &mut e,
        RUN,
        1,
        &[("Weapon", 1), ("Bip01", 2), ("Bip01 Head", 3)],
    );
    e
}

/// The block's priority as a signed byte (200 reads -56); -1 for no block or no sequence; the
/// path is lower-cased.
#[test]
fn get_anim_interp_priority_reads_the_block() {
    covers(&[ids::extenders::knvse::GETANIMINTERPPRIORITY]);
    let mut e = world();
    let get = |e: &mut Engine, path: &str, interp: &str| {
        call(
            e,
            GET_ANIM_INTERP_PRIORITY,
            REFERENCE,
            &[s(path), s(interp)],
        )
        .1
    };
    assert_eq!(get(&mut e, "WALK", "Bip01"), 10.0);
    assert_eq!(get(&mut e, "walk", "Bip01 Spine"), -56.0);
    assert_eq!(get(&mut e, "walk", "bip01"), -1.0);
    assert_eq!(get(&mut e, "sprint", "Bip01"), -1.0);
    // The scene root's first controller is of another type: no sequence.
    e.mem.set_u32(MANAGER + 0x80, 0x011f_0000);
    assert_eq!(get(&mut e, "walk", "Bip01"), -1.0);
}

/// The block's priority written (0 to 255), 1; above 255 or no block, 0 and nothing written.
#[test]
fn set_anim_interp_priority_writes_the_block() {
    covers(&[ids::extenders::knvse::SETANIMINTERPPRIORITY]);
    let mut e = world();
    let set = |e: &mut Engine, interp: &str, value: i32| {
        call(
            e,
            SET_ANIM_INTERP_PRIORITY,
            REFERENCE,
            &[s("walk"), s(interp), n(value)],
        )
        .1
    };
    assert_eq!(set(&mut e, "Weapon", 255), 1.0);
    assert_eq!(priority(&e, WALK, 2), 255);
    assert_eq!(set(&mut e, "Weapon", 256), 0.0);
    assert_eq!(priority(&e, WALK, 2), 255);
    assert_eq!(set(&mut e, "Nothing", 5), 0.0);
}

/// Without a reference, the KF's own sequence: loaded once and kept.
#[test]
fn no_reference_reads_the_kfs_own_sequence() {
    covers(&[
        ids::extenders::knvse::GETANIMINTERPPRIORITY,
        ids::extenders::knvse::SETANIMINTERPPRIORITY,
    ]);
    let mut e = world();
    let kf = kf_file(&mut e, 0, "a\\idle.kf", 0);
    let seq = e.mem.u32(kf + 4);
    controls(&mut e, seq, 2, &[("Bip01", 7)]);
    let args = &[s("A\\Idle.kf"), s("Bip01"), n(9)];
    assert_eq!(call(&mut e, SET_ANIM_INTERP_PRIORITY, 0, args).1, 1.0);
    let args = &[s("a\\idle.kf"), s("Bip01")];
    assert_eq!(call(&mut e, GET_ANIM_INTERP_PRIORITY, 0, args).1, 9.0);
    assert_eq!(crate::test_support::refs(&e, kf), 1);
}

/// Each source block whose object the destination controls gives its priority; the count.
#[test]
fn copy_anim_priorities_copies_by_object_name() {
    covers(&[ids::extenders::knvse::COPYANIMPRIORITIES]);
    let mut e = world();
    let got = call(
        &mut e,
        COPY_ANIM_PRIORITIES,
        REFERENCE,
        &[s("Walk"), s("run")],
    )
    .1;
    assert_eq!(got, 2.0);
    assert_eq!(
        [
            priority(&e, RUN, 0),
            priority(&e, RUN, 1),
            priority(&e, RUN, 2)
        ],
        [30, 10, 3]
    );
    let none = &[s("walk"), s("sprint")];
    assert_eq!(call(&mut e, COPY_ANIM_PRIORITIES, REFERENCE, none).1, 0.0);
    assert_eq!(
        call(&mut e, COPY_ANIM_PRIORITIES, 0, &[s("walk"), s("run")]).1,
        0.0
    );
}
