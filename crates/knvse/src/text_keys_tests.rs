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

mod set_anim_text_keys {
    use super::super::*;
    use crate::test_support::rig::{self, calls, calls_of, sequence, ACTOR};
    use crate::test_support::{add_local, array_expr, call_expr, string_expr};
    use fork_catalogue::{covers, ids};
    use nvse::vars::{self, Key, Value};
    use std::cell::RefCell;

    const NEW_GROUP: u32 = rig::R + 0xa000;

    /// What `TESAnimGroup::Init` saw: the sequence's name and its keys' texts.
    type Seen = (Vec<u8>, Vec<Vec<u8>>);

    thread_local! {
        static SEEN: RefCell<Vec<Seen>> = const { RefCell::new(Vec::new()) };
        static REFUSE: RefCell<bool> = const { RefCell::new(false) };
    }

    fn texts(e: &Engine, data: u32) -> Vec<(f32, Vec<u8>)> {
        let items = e.mem.u32(data + KEY_ITEMS);
        (0..e.mem.u32(data + KEY_COUNT))
            .map(|i| {
                let k = items + KEY_SIZE * i;
                (e.mem.f32(k), e.mem.cstr(e.mem.u32(k + 4)).to_vec())
            })
            .collect()
    }

    /// The rig with a sequence of group 3 (named "Forward" in the stand-in's table) holding one
    /// key, and two arrays in locals 1 and 2.
    fn world(times: &[f64], values: &[&str]) -> (Engine, u32) {
        SEEN.with(|s| s.borrow_mut().clear());
        REFUSE.with(|r| *r.borrow_mut() = false);
        let mut e = rig::engine();
        e.mem
            .set_u32(crate::test_support::SCRIPT + 0xc, 0x0500_0d00);
        let seq = sequence(&mut e, 0, "a\\walk.kf", Some((3, [0, 0, 0])));
        add_key(&mut e, seq + 0x100, b"old", 0.5);
        e.register(ANIM_GROUP_INIT, |e, a| {
            let seq = a[0];
            let name = e.mem.cstr(e.mem.u32(seq + 8)).to_vec();
            let keys = texts(e, e.mem.u32(seq + 0x20))
                .into_iter()
                .map(|(_, t)| t)
                .collect();
            SEEN.with(|s| s.borrow_mut().push((name, keys)));
            assert_eq!(e.mem.u32(seq + 0x74), 0, "no group while parsing");
            (if REFUSE.with(|r| *r.borrow()) {
                0
            } else {
                NEW_GROUP
            })
            .into_ret()
        });
        for (local, items) in [
            (
                1u16,
                times.iter().map(|&t| Value::Number(t)).collect::<Vec<_>>(),
            ),
            (
                2u16,
                values
                    .iter()
                    .map(|v| Value::Str(v.as_bytes().to_vec()))
                    .collect(),
            ),
        ] {
            let id = vars::create_array(&mut e, vars::KEY_NUMBER, true, 5);
            for (i, v) in items.into_iter().enumerate() {
                vars::set_element(&mut e, id, &Key::Number(i as f64), v);
            }
            add_local(&mut e, local, &format!("a{local}"), f64::from(id));
        }
        (e, seq)
    }

    fn set(e: &mut Engine) -> f64 {
        let args = [string_expr("A\\Walk.kf"), array_expr(1), array_expr(2)];
        let (ok, r) = call_expr(e, SET_ANIM_TEXT_KEYS, ACTOR, &args);
        assert_eq!(ok, 1);
        r
    }

    /// The keys replaced, the game asked to parse them with the sequence named after its group,
    /// the new group taken and the name given back; the old keys' block freed.
    #[test]
    fn the_keys_are_replaced_and_parsed_into_a_new_group() {
        covers(&[ids::extenders::knvse::SETANIMTEXTKEYS]);
        let (mut e, seq) = world(&[0.0, 1.5], &["start", "hit"]);
        let old_items = e.mem.u32(seq + 0x100 + KEY_ITEMS);
        assert_eq!(set(&mut e), 1.0);
        assert_eq!(
            texts(&e, seq + 0x100),
            vec![(0.0, b"start".to_vec()), (1.5, b"hit".to_vec())]
        );
        let seen = SEEN.with(|s| s.borrow().clone());
        assert_eq!(
            seen,
            vec![(
                b"Forward".to_vec(),
                vec![b"start".to_vec(), b"hit".to_vec()]
            )]
        );
        assert_eq!(e.mem.u32(seq + 0x74), NEW_GROUP);
        assert_eq!(e.mem.u32(NEW_GROUP + 4), 1, "the sequence's reference");
        assert_eq!(e.mem.cstr(e.mem.u32(seq + 8)), b"a\\walk.kf");
        let all = calls();
        let freed = calls_of(&all, HEAP_FREE);
        assert!(freed.iter().any(|f| f[1] == old_items - 4));
        // The old group lost the sequence's reference, its last.
        assert_eq!(
            calls_of(&all, rig::GROUP_DELETED),
            vec![vec![seq + 0x140, 1]]
        );
    }

    /// The game refuses the keys: the old keys and group stay, the answer is 0. Arrays of
    /// different sizes or a playing sequence change nothing.
    #[test]
    fn refused_or_mismatched_keys_change_nothing() {
        covers(&[ids::extenders::knvse::SETANIMTEXTKEYS]);
        let (mut e, seq) = world(&[0.0, 1.5], &["start", "hit"]);
        let group = e.mem.u32(seq + 0x74);
        REFUSE.with(|r| *r.borrow_mut() = true);
        assert_eq!(set(&mut e), 0.0);
        assert_eq!(texts(&e, seq + 0x100), vec![(0.5, b"old".to_vec())]);
        assert_eq!(e.mem.u32(seq + 0x74), group);
        let (mut e, seq) = world(&[0.0], &["start", "hit"]);
        assert_eq!(set(&mut e), 0.0);
        assert!(SEEN.with(|s| s.borrow().is_empty()));
        let (mut e, seq2) = world(&[0.0], &["start"]);
        e.mem.set_u32(seq2 + 0x44, 1);
        assert_eq!(set(&mut e), 0.0);
        assert_eq!(texts(&e, seq + 0x100), vec![(0.5, b"old".to_vec())]);
    }

    /// A sequence without a group just takes the keys.
    #[test]
    fn a_sequence_without_a_group_takes_the_keys() {
        covers(&[ids::extenders::knvse::SETANIMTEXTKEYS]);
        let (mut e, seq) = world(&[2.0], &["x"]);
        e.mem.set_u32(seq + 0x74, 0);
        assert_eq!(set(&mut e), 1.0);
        assert_eq!(texts(&e, seq + 0x100), vec![(2.0, b"x".to_vec())]);
        assert!(SEEN.with(|s| s.borrow().is_empty()));
    }
}
