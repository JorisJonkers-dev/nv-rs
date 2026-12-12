// SPDX-License-Identifier: GPL-3.0-only
//! The text-key commands on a KF's own sequence (no reference): the keys they leave, the blocks
//! they take and free, the strings they make and let go.

use super::*;
use crate::test_support::{call, engine, kf_file, s};
use fork_catalogue::{covers, ids};
use std::cell::RefCell;

const DATA: u32 = 0x0303_8000;
const HEAP: u32 = 0x0303_9000;
const OLD_BLOCK: u32 = 0x0303_a000;
const STRINGS: u32 = 0x0303_b000;

thread_local! {
    /// The next heap block, the blocks freed, the strings let go.
    static NEXT: RefCell<u32> = const { RefCell::new(HEAP) };
    static FREED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    static RELEASED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

/// A text at `STRINGS + at`, its address the string's handle.
fn text(e: &mut Engine, at: u32, t: &str) -> u32 {
    let p = STRINGS + at;
    e.mem.write(p, t.as_bytes());
    e.mem.set_u8(p + t.len() as u32, 0);
    p
}

/// The KF `a\walk.kf`'s sequence with keys `start` at 0 and `hit` at 0.5 and `end` at 1 in a heap
/// block; the heap and the string functions as stand-ins.
fn world() -> Engine {
    NEXT.with(|n| *n.borrow_mut() = HEAP);
    FREED.with(|f| f.borrow_mut().clear());
    RELEASED.with(|r| r.borrow_mut().clear());
    let mut e = engine();
    let kf = kf_file(&mut e, 0, "a\\walk.kf", 0);
    let sequence = e.mem.u32(kf + 4);
    e.mem.set_u32(sequence + SEQUENCE_TEXT_KEYS, DATA);
    e.mem.set_u32(OLD_BLOCK, 3);
    let items = OLD_BLOCK + 4;
    for (i, (t, time)) in [("start", 0.0), ("hit", 0.5), ("end", 1.0)]
        .into_iter()
        .enumerate()
    {
        let handle = text(&mut e, 0x40 * i as u32, t);
        e.mem.set_f32(items + KEY_SIZE * i as u32, time);
        e.mem.set_u32(items + KEY_SIZE * i as u32 + 4, handle);
    }
    e.mem.set_u32(DATA + KEY_COUNT, 3);
    e.mem.set_u32(DATA + KEY_ITEMS, items);
    e.register(HEAP_ALLOCATE, |_, a| {
        assert_eq!(a[0], GAME_HEAP);
        NEXT.with(|n| {
            let block = *n.borrow();
            *n.borrow_mut() += (a[1] + 15) & !15;
            block
        })
        .into_ret()
    });
    e.register(HEAP_FREE, |_, a| {
        assert_eq!(a[0], GAME_HEAP);
        FREED.with(|f| f.borrow_mut().push(a[1]));
        Ret::default()
    });
    e.register(FIXED_STRING_CONSTRUCT, |e, a| {
        let t = e.mem.cstr(a[1]).to_vec();
        let at = STRINGS + 0x400;
        e.mem.write(at, &t);
        e.mem.set_u8(at + t.len() as u32, 0);
        e.mem.set_u32(a[0], at);
        a[0].into_ret()
    });
    e.register(FIXED_STRING_DESTRUCT, |e, a| {
        RELEASED.with(|r| r.borrow_mut().push(e.mem.u32(a[0])));
        Ret::default()
    });
    e
}

/// A compiled float argument.
fn fl(v: f64) -> Vec<u8> {
    let mut b = vec![b'z'];
    b.extend_from_slice(&v.to_le_bytes());
    b
}

/// The keys as (time, text).
fn keys(e: &Engine) -> Vec<(f32, String)> {
    let items = e.mem.u32(DATA + KEY_ITEMS);
    (0..e.mem.u32(DATA + KEY_COUNT))
        .map(|i| {
            let key = items + KEY_SIZE * i;
            let t = e.mem.cstr(e.mem.u32(key + 4)).to_vec();
            (e.mem.f32(key), String::from_utf8(t).unwrap())
        })
        .collect()
}

fn released(e: &Engine) -> Vec<String> {
    RELEASED.with(|r| {
        r.borrow()
            .iter()
            .map(|&h| String::from_utf8(e.mem.cstr(h).to_vec()).unwrap())
            .collect()
    })
}

/// The new key goes after the others in a new heap block (its count word before the items);
/// the old block is freed; 1. Nothing without a sequence.
#[test]
fn add_anim_text_key_appends_a_key() {
    covers(&[ids::extenders::knvse::ADDANIMTEXTKEY]);
    let mut e = world();
    let (_, r) = call(
        &mut e,
        ADD_ANIM_TEXT_KEY,
        0,
        &[s("A\\Walk.kf"), fl(0.75), s("sound: x")],
    );
    assert_eq!(r, 1.0);
    let want = [
        (0.0, "start"),
        (0.5, "hit"),
        (1.0, "end"),
        (0.75, "sound: x"),
    ];
    assert_eq!(keys(&e), want.map(|(t, s)| (t, s.to_string())).to_vec());
    assert_eq!(e.mem.u32(DATA + KEY_ITEMS), HEAP + 4);
    assert_eq!(e.mem.u32(HEAP), 4);
    assert_eq!(FREED.with(|f| f.borrow().clone()), vec![OLD_BLOCK]);
    assert!(released(&e).is_empty());
    let (_, r) = call(
        &mut e,
        ADD_ANIM_TEXT_KEY,
        0,
        &[s("a\\run.kf"), fl(0.0), s("x")],
    );
    assert_eq!(r, 0.0);
}

/// Index 1 keeps the keys from the second on (kNVSE drops the first `index` keys) and lets the
/// dropped strings go; an index past the last answers 0 and changes nothing.
#[test]
fn remove_anim_text_key_keeps_the_keys_from_the_index() {
    covers(&[ids::extenders::knvse::REMOVEANIMTEXTKEY]);
    let mut e = world();
    let (_, r) = call(
        &mut e,
        REMOVE_ANIM_TEXT_KEY,
        0,
        &[s("a\\walk.kf"), crate::test_support::n(1)],
    );
    assert_eq!(r, 1.0);
    assert_eq!(
        keys(&e),
        vec![(0.5, "hit".to_string()), (1.0, "end".to_string())]
    );
    assert_eq!(released(&e), vec!["start"]);
    assert_eq!(FREED.with(|f| f.borrow().clone()), vec![OLD_BLOCK]);
    let (_, r) = call(
        &mut e,
        REMOVE_ANIM_TEXT_KEY,
        0,
        &[s("a\\walk.kf"), crate::test_support::n(2)],
    );
    assert_eq!(r, 0.0);
    assert_eq!(keys(&e).len(), 2);
}
