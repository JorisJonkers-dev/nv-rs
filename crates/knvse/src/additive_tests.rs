// SPDX-License-Identifier: GPL-3.0-only
//! The additive commands on the rig: a sequence marked additive relative to a reference pose,
//! asked for, and its interpolators of a bone (and the bone's children) weighed.

use super::*;
use crate::test_support::rig::{self, fa, run, sequence, ANIMATION, MANAGER};
use crate::test_support::{n, s};
use fork_catalogue::{covers, ids};

/// The sequence is marked with its reference, time, priorities flag and manager; IsAnimAdditive
/// then answers 1, and 0 for another sequence or a path the actor does not have.
#[test]
fn set_anim_additive_marks_the_sequence() {
    covers(&[
        ids::extenders::knvse::SETANIMADDITIVE,
        ids::extenders::knvse::ISANIMADDITIVE,
    ]);
    let mut e = rig::engine();
    let add = sequence(&mut e, 0, "a\\nod.kf", None);
    let pose = sequence(&mut e, 1, "a\\pose.kf", None);
    assert_eq!(run(&mut e, IS_ANIM_ADDITIVE, &[s("a\\nod.kf")]), 0.0);
    let args = [s("A\\Nod.kf"), n(0), s("a\\pose.kf"), fa(0.5), n(1)];
    assert_eq!(run(&mut e, SET_ANIM_ADDITIVE, &args), 1.0);
    let meta = crate::switch::data(&mut e, add).unwrap().additive.unwrap();
    assert_eq!(
        meta,
        Metadata {
            reference: pose,
            time: 0.5,
            ignore_priorities: true,
            manager: MANAGER,
            first_person: false,
        }
    );
    assert_eq!(run(&mut e, IS_ANIM_ADDITIVE, &[s("a\\nod.kf")]), 1.0);
    assert_eq!(run(&mut e, IS_ANIM_ADDITIVE, &[s("a\\pose.kf")]), 0.0);
    assert_eq!(run(&mut e, IS_ANIM_ADDITIVE, &[s("a\\none.kf")]), 0.0);
    // A reference that does not load: nothing marked.
    let args = [s("a\\pose.kf"), n(0), s("a\\none.kf")];
    assert_eq!(run(&mut e, SET_ANIM_ADDITIVE, &args), 0.0);
    assert_eq!(run(&mut e, IS_ANIM_ADDITIVE, &[s("a\\pose.kf")]), 0.0);
}

const BIP01: u32 = rig::R + 0x9000;
const BONE: u32 = rig::R + 0x9100;
const CHILD: u32 = rig::R + 0x9200;
const BIP_VTABLE: u32 = rig::R + 0x9400;
const NODE_VTABLE: u32 = rig::R + 0x9600;
const LEAF_VTABLE: u32 = rig::R + 0x9800;
const CHILDREN: u32 = rig::R + 0x9a00;
const TAGS: u32 = rig::R + 0x9b00;
const BLOCKS: u32 = rig::R + 0x9c00;
const I_BONE: u32 = rig::R + 0x9d00;
const I_CHILD: u32 = rig::R + 0x9d40;

/// The skeleton: `Bip01` finds `Spine` by name; `Spine` is a node with the child `Arm`, a leaf.
/// The additive sequence has blocks for both; both interpolators are additive on their nodes (as
/// the attach of an additive sequence makes them).
fn skeleton(e: &mut Engine, add: u32) {
    e.mem.set_u32(ANIMATION + 0xc, BIP01);
    e.mem.set_u32(BIP01, BIP_VTABLE);
    e.mem.set_u32(BONE, NODE_VTABLE);
    e.mem.set_u32(CHILD, LEAF_VTABLE);
    let spine = rig::pooled(e, b"Spine");
    let arm = rig::pooled(e, b"Arm");
    e.mem.set_u32(BONE + 8, spine);
    e.mem.set_u32(CHILD + 8, arm);
    e.register(BIP_VTABLE + 0x200, |e, a| {
        let name = e.mem.cstr(e.mem.u32(a[1])).to_vec();
        (if name == b"Spine" { BONE } else { 0 }).into_ret()
    });
    e.mem.set_u32(BIP_VTABLE + 0x9c, BIP_VTABLE + 0x200);
    e.register(NODE_VTABLE + 0x100, |_, a| a[0].into_ret());
    e.mem.set_u32(NODE_VTABLE + 0xc, NODE_VTABLE + 0x100);
    e.register(LEAF_VTABLE + 0x100, |_, _| 0u32.into_ret());
    e.mem.set_u32(LEAF_VTABLE + 0xc, LEAF_VTABLE + 0x100);
    e.mem.set_u32(BONE + 0x9c + 4, CHILDREN);
    e.mem.set_u16(BONE + 0x9c + 0xa, 1);
    e.mem.set_u32(CHILDREN, CHILD);
    e.mem.set_u32(add + 0xc, 2);
    e.mem.set_u32(add + 0x14, BLOCKS);
    e.mem.set_u32(add + 0x18, TAGS);
    e.mem.set_u32(TAGS, spine);
    e.mem.set_u32(TAGS + 0x14, arm);
    e.mem.set_u32(BLOCKS, I_BONE);
    e.mem.set_u32(BLOCKS + 0x10, I_CHILD);
    let interps = &mut e.ext::<State>().interps;
    interps.insert((BONE, I_BONE), Interp::default());
    interps.insert((CHILD, I_CHILD), Interp::default());
}

fn mult(e: &mut Engine, node: u32, interp: u32) -> f32 {
    e.ext::<State>().interps[&(node, interp)].weight_mult
}

/// The bone's additive interpolator gets the weight; with `recursive` its children's too; a
/// sequence that is not additive or a bone that is not there answers 0.
#[test]
fn the_bones_additive_interpolators_are_weighed() {
    covers(&[ids::extenders::knvse::SETANIMADDITIVEINTERPSWEIGHTMULT]);
    let mut e = rig::engine();
    let add = sequence(&mut e, 0, "a\\nod.kf", None);
    skeleton(&mut e, add);
    let op = SET_ANIM_ADDITIVE_INTERPS_WEIGHT_MULT;
    let args = |w: f64, rec: i32| vec![s("a\\nod.kf"), s("Spine"), fa(w), n(rec), n(0)];
    assert_eq!(run(&mut e, op, &args(0.5, 0)), 0.0, "not additive yet");
    init(&mut e, ANIMATION, add, add, 0.0, false);
    assert_eq!(run(&mut e, op, &args(0.5, 0)), 1.0);
    assert_eq!(
        (mult(&mut e, BONE, I_BONE), mult(&mut e, CHILD, I_CHILD)),
        (0.5, 1.0)
    );
    assert_eq!(run(&mut e, op, &args(0.25, 1)), 1.0);
    assert_eq!(
        (mult(&mut e, BONE, I_BONE), mult(&mut e, CHILD, I_CHILD)),
        (0.25, 0.25)
    );
    let other = [s("a\\nod.kf"), s("Leg"), fa(0.1), n(1), n(0)];
    assert_eq!(run(&mut e, op, &other), 0.0);
}
