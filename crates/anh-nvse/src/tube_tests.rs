// SPDX-License-Identifier: GPL-3.0-only
//! `UpdateTubeMesh` through its record, on a made-up model: a reference with a root node whose
//! children are the numbered blocks, one of them under a child node.

use crate::math_tests::op;
use crate::test_support::{call_from, engine, int, nums, s};
use crate::tube::LOCAL_TRANSLATE;
use engine_core::prelude::*;
use fork_catalogue::{covers, ids};

const REFERENCE: u32 = 0x0300_4000;
const LOADED: u32 = 0x0300_4800;
const ROOT: u32 = 0x0300_5000;
const SUB: u32 = 0x0300_5400;
const BONE1: u32 = 0x0300_5800;
const BONE2: u32 = 0x0300_5c00;
const NODE_VTBL: u32 = 0x0300_6000;
const BLOCK_VTBL: u32 = 0x0300_6400;
const NAMES: u32 = 0x0300_6800;
const CHILDREN: u32 = 0x0300_6c00;
/// Where the stand-in update functions count their calls.
const UPDATES: u32 = 0x0300_7000;
const PARENT_UPDATES: u32 = 0x0300_7004;
const UPDATE_FN: u32 = 0x7e80_1000;
const PARENT_UPDATE_FN: u32 = 0x7e80_1010;

fn named(e: &mut Engine, block: u32, name: &str, at: u32) {
    e.mem.write(at, name.as_bytes());
    e.mem.set_u8(at + name.len() as u32, 0);
    e.mem.set_u32(block + 8, at);
}

fn model() -> Engine {
    let mut e = engine();
    e.register(UPDATE_FN, |e, _| {
        let n = e.mem.u32(UPDATES);
        e.mem.set_u32(UPDATES, n + 1);
        Ret::default()
    });
    e.register(PARENT_UPDATE_FN, |e, _| {
        let n = e.mem.u32(PARENT_UPDATES);
        e.mem.set_u32(PARENT_UPDATES, n + 1);
        Ret::default()
    });
    for vtbl in [NODE_VTBL, BLOCK_VTBL] {
        e.mem.set_u32(vtbl + 0xa4, UPDATE_FN);
        e.mem.set_u32(vtbl + 0xfc, PARENT_UPDATE_FN);
    }
    e.mem.set_u32(NODE_VTBL + 0xc, 0x0068_15c0);
    e.mem.set_u32(REFERENCE + 0x64, LOADED);
    e.mem.set_u32(LOADED + 0x14, ROOT);
    for (node, list, kids) in [
        (ROOT, CHILDREN, &[0, SUB, BONE1][..]),
        (SUB, CHILDREN + 0x40, &[BONE2][..]),
    ] {
        e.mem.set_u32(node, NODE_VTBL);
        e.mem.set_u32(node + 0xa0, list);
        e.mem.set_u16(node + 0xa6, kids.len() as u16);
        for (i, k) in kids.iter().enumerate() {
            e.mem.set_u32(list + 4 * i as u32, *k);
        }
    }
    e.mem.set_u32(SUB + 0x18, ROOT);
    for (block, parent) in [(BONE1, ROOT), (BONE2, SUB)] {
        e.mem.set_u32(block, BLOCK_VTBL);
        e.mem.set_u32(block + 0x18, parent);
    }
    named(&mut e, ROOT, "Scene Root", NAMES);
    named(&mut e, SUB, "Tube", NAMES + 0x20);
    named(&mut e, BONE1, "Bone1", NAMES + 0x40);
    named(&mut e, BONE2, "Bone2", NAMES + 0x60);
    e
}

fn translation(e: &Engine, block: u32) -> [f32; 3] {
    let at = block + LOCAL_TRANSLATE;
    [e.mem.f32(at), e.mem.f32(at + 4), e.mem.f32(at + 8)]
}

/// Block `Bone<i>` moves to the Bézier point at `i / count` of the three control points and is
/// updated (its own pass and its parent's); a block that is not there is passed over, and a
/// reference without 3D changes nothing.
#[test]
fn update_tube_mesh_puts_the_numbered_blocks_on_the_curve() {
    covers(&[ids::extenders::anh_nvse::UPDATETUBEMESH]);
    let mut e = model();
    let a = nums(&mut e, &[0.0, 0.0, 0.0]);
    let b = nums(&mut e, &[10.0, 20.0, 0.0]);
    let c = nums(&mut e, &[20.0, 0.0, 0.0]);
    let args = [s("Bone"), int(3), a, b, c];
    let (ok, _) = call_from(&mut e, op("UpdateTubeMesh"), REFERENCE, 0.0, &args);
    assert_eq!(ok, 1);
    // t = 1/3: lerp((3.33, 6.67, 0), (13.33, 13.33, 0)) = (6.67, 8.89, 0); t = 2/3: (13.33, 8.89, 0).
    let close =
        |got: [f32; 3], want: [f32; 3]| got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-4);
    assert!(close(translation(&e, BONE1), [20.0 / 3.0, 80.0 / 9.0, 0.0]));
    assert!(close(translation(&e, BONE2), [40.0 / 3.0, 80.0 / 9.0, 0.0]));
    // Bone3 is not in the model.
    assert_eq!(e.mem.u32(0x0300_7000), 2);
    assert_eq!(e.mem.u32(0x0300_7004), 2);

    let mut e = model();
    e.mem.set_u32(REFERENCE + 0x64, 0);
    let a = nums(&mut e, &[1.0, 1.0, 1.0]);
    call_from(
        &mut e,
        op("UpdateTubeMesh"),
        REFERENCE,
        0.0,
        &[s("Bone"), int(2), a.clone(), a.clone(), a],
    );
    assert_eq!(translation(&e, BONE1), [0.0; 3]);
    assert_eq!(e.mem.u32(0x0300_7000), 0);
}

/// The points: `count` of them, named by their number, none for a count of 0 or less.
#[test]
fn tube_points_number_the_blocks_from_one() {
    covers(&[ids::extenders::anh_nvse::UPDATETUBEMESH]);
    use nvse::commands::algohol::Vector3;
    let z = Vector3::default();
    let one = Vector3 {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    };
    let p = crate::tube::tube_points(b"Seg", 2, z, one, one);
    assert_eq!(p[0].0, b"Seg1");
    assert_eq!(p[1].0, b"Seg2");
    assert_eq!(p[1].1, one);
    assert!(crate::tube::tube_points(b"Seg", 0, z, z, z).is_empty());
    assert!(crate::tube::tube_points(b"Seg", -3, z, z, z).is_empty());
}
