// SPDX-License-Identifier: GPL-3.0-only
//! `UpdateTubeMesh` (`AnhNVSE/functions/fn_miscref.h`): the numbered blocks of the calling
//! reference's model moved onto a quadratic Bézier curve, and the scene-graph lookup it uses
//! (`AnhNVSE/internal/netimmerse.h`: `GetNifBlock`, `TESObjectREFR::GetNiNode`, `NiNode::GetBlock`
//! and `GetBlockByName`, `NiAVObject::Update`; written after JIP LN NVSE's).
//!
//! Layouts (as the asm reads them): `TESObjectREFR` loaded data `+0x64` with its root node
//! `+0x14`, `refID` `+0xC`, the player's third person flag (byte) `+0x64A` and first person node
//! `+0x694`; `NiAVObject` name (fixed string) `+0x8`, parent `+0x18`, local translation `+0x58`
//! (the local transform `+0x34`, its translation `+0x24`); `NiNode` children data `+0xA0` and
//! their count (`UInt16`) `+0xA6`; a node answers `this` (`006815C0`) at vtable `+0xC`.
//!
//! Where AnhNVSE reads through a null or past an end (a reference without 3D, a block that is
//! not there, an array that is not one, or one of more than three elements written into its
//! three-element buffer), the port does nothing there, or reads the first three elements: every
//! guest read is checked and every walk bounded, so a damaged model answers nothing.

use crate::arrays::numbers;
use crate::math::bezier;
use engine_core::prelude::*;
use nvse::commands::algohol::Vector3;
use nvse::commands::Read;
use nvse::{handled, CommandArgs};

const LOADED_DATA: u32 = 0x64;
const ROOT_NODE: u32 = 0x14;
const REF_ID: u32 = 0x0c;
const PLAYER_ID: u32 = 0x14;
const THIRD_PERSON: u32 = 0x64a;
const FIRST_PERSON_NODE: u32 = 0x694;
const NAME: u32 = 0x08;
const PARENT: u32 = 0x18;
pub const LOCAL_TRANSLATE: u32 = 0x58;
const CHILDREN: u32 = 0xa0;
const CHILD_COUNT: u32 = 0xa6;
/// `ADDR_ReturnThis`, a node's answer at its vtable `+0xC`.
const RETURN_THIS: u32 = 0x0068_15c0;
/// `UpdateDownwardPass` (vtable `+0xA4`) and the parent's `+0xFC`, as `NiAVObject::Update` calls
/// them.
const UPDATE_DOWNWARD_PASS: u32 = 0xa4;
const PARENT_UPDATE: u32 = 0xfc;
/// The bone name buffer (`char boneName[0x40]`).
pub const NAME_BUFFER: usize = 0x40;
/// The deepest a walk goes and the most child slots it reads.
const MAX_DEPTH: u32 = 512;
const MAX_VISITS: u32 = 1 << 16;
const MAX_NAME: usize = 0x1000;

fn rd32(e: &Engine, at: u32) -> Option<u32> {
    let mut b = [0u8; 4];
    e.mem
        .try_read(at, &mut b)
        .ok()
        .map(|()| u32::from_le_bytes(b))
}
fn rd16(e: &Engine, at: u32) -> Option<u16> {
    let mut b = [0u8; 2];
    e.mem
        .try_read(at, &mut b)
        .ok()
        .map(|()| u16::from_le_bytes(b))
}
fn ptr(e: &Engine, at: u32) -> Option<u32> {
    rd32(e, at).filter(|&p| p != 0)
}

/// The text at `at` up to its zero, `None` when unreadable or longer than [`MAX_NAME`].
fn c_text(e: &Engine, at: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for i in 0..MAX_NAME as u32 {
        let mut b = [0u8; 1];
        e.mem.try_read(at.wrapping_add(i), &mut b).ok()?;
        if b[0] == 0 {
            return Some(out);
        }
        out.push(b[0]);
    }
    None
}

/// Whether the block's name is `name`. AnhNVSE turns the name into the game's fixed string and
/// compares the pointers; fixed strings are unique per text, so comparing the texts finds the
/// same blocks (and, as there, a block with no name is never found).
fn name_is(e: &Engine, block: u32, name: &[u8]) -> bool {
    ptr(e, block.wrapping_add(NAME))
        .and_then(|p| c_text(e, p))
        .is_some_and(|t| t == name)
}

fn is_node(e: &Engine, object: u32) -> bool {
    ptr(e, object)
        .and_then(|vtbl| rd32(e, vtbl.wrapping_add(0xc)))
        .is_some_and(|f| f == RETURN_THIS)
}

// Translated from AnhNVSE (b9d79b2), internal/netimmerse.h: NiNode::GetBlockByName (asm): the
// children in order, the first whose name matches, else the first match below a child node.
fn block_by_name(e: &Engine, node: u32, name: &[u8], depth: u32, visits: &mut u32) -> u32 {
    if depth >= MAX_DEPTH {
        return 0;
    }
    let (Some(data), Some(count)) = (
        rd32(e, node.wrapping_add(CHILDREN)),
        rd16(e, node.wrapping_add(CHILD_COUNT)),
    ) else {
        return 0;
    };
    for i in 0..u32::from(count) {
        *visits += 1;
        if *visits > MAX_VISITS {
            return 0;
        }
        let Some(child) = rd32(e, data.wrapping_add(4 * i)) else {
            return 0;
        };
        if child == 0 {
            continue;
        }
        if name_is(e, child, name) {
            return child;
        }
        if is_node(e, child) {
            let found = block_by_name(e, child, name, depth + 1, visits);
            if found != 0 {
                return found;
            }
        }
    }
    0
}

// Translated from AnhNVSE (b9d79b2), internal/netimmerse.h: NiNode::GetBlock (asm): none for an
// empty name, the node itself when it has the name, else [`block_by_name`].
pub fn get_block(e: &Engine, node: u32, name: &[u8]) -> u32 {
    if name.is_empty() {
        return 0;
    }
    if name_is(e, node, name) {
        return node;
    }
    block_by_name(e, node, name, 1, &mut 0)
}

// Translated from AnhNVSE (b9d79b2), internal/netimmerse.h: TESObjectREFR::GetNiNode (asm): the
// loaded data's root; for the player in first person (flag byte clear) the first person node.
pub fn ni_node(e: &Engine, refr: u32) -> u32 {
    let Some(loaded) = ptr(e, refr.wrapping_add(LOADED_DATA)) else {
        return 0;
    };
    let root = rd32(e, loaded.wrapping_add(ROOT_NODE)).unwrap_or(0);
    let player = rd32(e, refr.wrapping_add(REF_ID)) == Some(PLAYER_ID);
    let third = {
        let mut b = [0u8; 1];
        e.mem
            .try_read(refr.wrapping_add(THIRD_PERSON), &mut b)
            .is_ok()
            && b[0] != 0
    };
    if player && !third {
        rd32(e, refr.wrapping_add(FIRST_PERSON_NODE)).unwrap_or(0)
    } else {
        root
    }
}

// Translated from AnhNVSE (b9d79b2), internal/netimmerse.h: GetNifBlock (asm) with `pcNode` 0, as
// UpdateTubeMesh calls it: [`get_block`] under [`ni_node`].
pub fn nif_block(e: &Engine, refr: u32, name: &[u8]) -> u32 {
    if refr == 0 {
        return 0;
    }
    let root = ni_node(e, refr);
    if root == 0 {
        return 0;
    }
    get_block(e, root, name)
}

/// The virtual function at `slot` of `object`, when its vtable and the slot can be read.
fn vcall(e: &mut Engine, object: u32, slot: u32, args: &[u32]) {
    let Some(vtbl) = ptr(e, object) else { return };
    if ptr(e, vtbl.wrapping_add(slot)).is_some() {
        e.vcall(object, slot, args);
    }
}

// Translated from AnhNVSE (b9d79b2), internal/netimmerse.h: NiAVObject::Update (asm):
// `UpdateDownwardPass` with a zeroed 12-byte update data and 0, then the parent's `+0xFC`.
pub fn update(e: &mut Engine, block: u32) {
    e.with_stack(0xc, |e, data| {
        let data = data.addr();
        for i in 0..3 {
            e.mem.set_u32(data + 4 * i, 0);
        }
        vcall(e, block, UPDATE_DOWNWARD_PASS, &[data, 0]);
    });
    if let Some(parent) = ptr(e, block.wrapping_add(PARENT)) {
        vcall(e, parent, PARENT_UPDATE, &[]);
    }
}

/// The three control points as UpdateTubeMesh reads them: each array's first three elements'
/// numbers (`GetElements` into a three-element buffer), 0 for a missing element or array.
fn control_point(e: &mut Engine, id: u32) -> Vector3 {
    let n = numbers(e, id);
    let at = |i: usize| n.get(i).copied().unwrap_or(0.0) as f32;
    Vector3 {
        x: at(0),
        y: at(1),
        z: at(2),
    }
}

/// The points UpdateTubeMesh places: for `i` from 1 to `count`, the Bézier point at
/// `i / count` (in floats) for the block named `name` followed by `i` in decimal.
pub fn tube_points(
    name: &[u8],
    count: i32,
    v1: Vector3,
    v2: Vector3,
    v3: Vector3,
) -> Vec<(Vec<u8>, Vector3)> {
    (1..=count.max(0))
        .map(|i| {
            let t = i as f32 / count as f32;
            let mut block = name.to_vec();
            block.extend_from_slice(i.to_string().as_bytes());
            (block, bezier(v1, v2, v3, t))
        })
        .collect()
}

// Translated from AnhNVSE (b9d79b2), functions/fn_miscref.h: Cmd_UpdateTubeMesh_Execute.
pub fn cmd_update_tube_mesh(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok {
        return handled(true);
    }
    let name = nvse::commands::arg_in_buffer(e, &read, 0, NAME_BUFFER, "UpdateTubeMesh");
    let count = read.int(1, 0) as i32;
    let v1 = control_point(e, read.int(2, 0));
    let v2 = control_point(e, read.int(3, 0));
    let v3 = control_point(e, read.int(4, 0));
    for (block_name, p) in tube_points(&name, count, v1, v2, v3) {
        let block = nif_block(e, a.this_obj, &block_name);
        if block == 0 {
            continue;
        }
        let at = block + LOCAL_TRANSLATE;
        if e.mem.try_read(at, &mut [0u8; 12]).is_err() {
            continue;
        }
        e.mem.set_f32(at, p.x);
        e.mem.set_f32(at + 4, p.y);
        e.mem.set_f32(at + 8, p.z);
        update(e, block);
    }
    handled(true)
}
