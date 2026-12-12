// SPDX-License-Identifier: GPL-3.0-only
//! The commands that load a KF into an actor's animation and change the loaded sequence: what
//! they load and add to the manager, and what they write.

use super::*;
use crate::playing::{
    FIXED_STRING_CONSTRUCT, FIXED_STRING_DESTRUCT, MANAGER_SEQUENCE_BY_NAME, PROCESS_GET_ANIM_DATA,
};
use crate::test_support::{call, engine, kf_file, n, s, WORLD};
use crate::text_keys::{GAME_HEAP, HEAP_ALLOCATE, HEAP_FREE};
use fork_catalogue::{covers, ids};
use std::cell::RefCell;

const W: u32 = 0x0303_8000;
const ACTOR: u32 = W;
const PROCESS: u32 = W + 0x200;
const PROCESS_VTABLE: u32 = W + 0x300;
const ANIMATION: u32 = W + 0x800;
const MANAGER: u32 = W + 0xc00;
const DATA: u32 = W + 0xd00;
const POOL: u32 = W + 0x1000;
const HEAP: u32 = W + 0x2000;
const GET_ANIM_DATA_FN: u32 = 0x0303_f900;

thread_local! {
    static POOLED: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
    static NEXT: RefCell<u32> = const { RefCell::new(HEAP) };
}

/// An NPC whose process answers [`ANIMATION`] (with [`MANAGER`], which holds no sequence by
/// name); pooled strings (one handle per text), the game's heap.
fn world() -> Engine {
    POOLED.with(|p| p.borrow_mut().clear());
    NEXT.with(|n| *n.borrow_mut() = HEAP);
    let mut e = engine();
    e.mem.set_u8(ACTOR + crate::seam::FORM_TYPE, 0x3b);
    e.mem.set_u32(ACTOR + ACTOR_PROCESS, PROCESS);
    e.mem.set_u32(PROCESS, PROCESS_VTABLE);
    e.mem
        .set_u32(PROCESS_VTABLE + PROCESS_GET_ANIM_DATA, GET_ANIM_DATA_FN);
    e.register(GET_ANIM_DATA_FN, |_, _| ANIMATION.into_ret());
    e.mem.set_u32(ANIMATION + ANIMATION_MANAGER, MANAGER);
    e.register(FIXED_STRING_CONSTRUCT, |e, a| {
        let text = e.mem.cstr(a[1]).to_vec();
        let at = POOLED.with(|p| {
            let mut p = p.borrow_mut();
            let i = p.iter().position(|t| *t == text).unwrap_or_else(|| {
                p.push(text.clone());
                p.len() - 1
            });
            POOL + 0x40 * i as u32
        });
        e.mem.write(at, &text);
        e.mem.set_u8(at + text.len() as u32, 0);
        e.mem.set_u32(a[0], at);
        a[0].into_ret()
    });
    e.register(FIXED_STRING_DESTRUCT, |_, _| Ret::default());
    e.register(MANAGER_SEQUENCE_BY_NAME, |_, _| 0u32.into_ret());
    e.register(HEAP_ALLOCATE, |_, a| {
        assert_eq!(a[0], GAME_HEAP);
        NEXT.with(|n| {
            let block = *n.borrow();
            *n.borrow_mut() += (a[1] + 15) & !15;
            block
        })
        .into_ret()
    });
    e.register(HEAP_FREE, |_, _| Ret::default());
    e
}

fn added() -> usize {
    WORLD.with(|w| w.borrow().added.len())
}

/// The sequence made for the KF (the block the constructor stand-in got).
fn made() -> u32 {
    WORLD.with(|w| w.borrow().built[0][0])
}

/// The KF loads once into the actor's process animation and is added to its manager; again it is
/// found; a file that does not load answers 0; a sequence the manager let go is added back.
#[test]
fn load_animation_loads_once_and_adds_back() {
    covers(&[ids::extenders::knvse::LOADANIMATION]);
    let mut e = world();
    kf_file(&mut e, 0, "a\\walk.kf", 0x03);
    let load = |e: &mut Engine, path: &str| call(e, LOAD_ANIMATION, ACTOR, &[s(path), n(1)]).1;
    assert_eq!(load(&mut e, "A\\Walk.kf"), 1.0);
    assert_eq!(added(), 1);
    assert_eq!(e.mem.u32(made() + 0x40), MANAGER);
    assert_eq!(load(&mut e, "a\\walk.kf"), 1.0);
    assert_eq!(added(), 1, "kept, not made again");
    assert_eq!(load(&mut e, "a\\missing.kf"), 0.0);
    e.mem.set_u32(made() + 0x40, 0);
    assert_eq!(load(&mut e, "a\\walk.kf"), 1.0);
    assert_eq!(added(), 2, "added back");
    let back = WORLD.with(|w| w.borrow().added[1]);
    assert_eq!((back[0], back[1], back[3]), (MANAGER, made(), 1));
    assert_eq!(e.mem.u32(back[2]), 0, "with no name");
    assert_eq!(
        call(&mut e, LOAD_ANIMATION, 0, &[s("a\\walk.kf"), n(0)]).1,
        0.0
    );
}

/// The loaded sequence's cycle type is set; a type past `MAX_CYCLE_TYPES` is refused.
#[test]
fn set_anim_cycle_type_sets_the_loaded_sequences_type() {
    covers(&[ids::extenders::knvse::SETANIMCYCLETYPE]);
    let mut e = world();
    kf_file(&mut e, 0, "a\\walk.kf", 0x03);
    let (_, r) = call(&mut e, SET_ANIM_CYCLE_TYPE, ACTOR, &[s("a\\walk.kf"), n(2)]);
    assert_eq!(r, 1.0);
    assert_eq!(e.mem.u32(made() + SEQUENCE_CYCLE_TYPE), 2);
    let (_, r) = call(&mut e, SET_ANIM_CYCLE_TYPE, ACTOR, &[s("a\\walk.kf"), n(4)]);
    assert_eq!(r, 0.0);
    assert_eq!(e.mem.u32(made() + SEQUENCE_CYCLE_TYPE), 2);
}

/// The `fDestFrame` key is added once and then set again.
#[test]
fn set_anim_dest_frame_sets_or_adds_the_key() {
    covers(&[ids::extenders::knvse::SETANIMDESTFRAME]);
    let mut e = world();
    kf_file(&mut e, 0, "a\\walk.kf", 0x03);
    let frame = |v: f64| {
        let mut b = vec![b'z'];
        b.extend_from_slice(&v.to_le_bytes());
        b
    };
    // Load it, then give the sequence an empty key list.
    call(&mut e, LOAD_ANIMATION, ACTOR, &[s("a\\walk.kf"), n(0)]);
    e.mem.set_u32(made() + SEQUENCE_TEXT_KEYS, DATA);
    for (v, count) in [(0.25, 1), (0.5, 1)] {
        let (_, r) = call(
            &mut e,
            SET_ANIM_DEST_FRAME,
            ACTOR,
            &[s("a\\walk.kf"), frame(v)],
        );
        assert_eq!(r, 1.0);
        assert_eq!(e.mem.u32(DATA + KEY_COUNT), count);
        let key = e.mem.u32(DATA + KEY_ITEMS);
        assert_eq!(e.mem.f32(key), v as f32);
        assert_eq!(e.mem.cstr(e.mem.u32(key + 4)), b"fDestFrame");
    }
}
