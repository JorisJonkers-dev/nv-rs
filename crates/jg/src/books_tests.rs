// SPDX-License-Identifier: GPL-3.0-only
//! The book commands through their records: the flags and the taught skill read and written, an
//! actor value out of range refused, and a form that is not a book answering 0.

use super::*;
use crate::test_support::{call, eax, engine_with_heap, n, r, set_script_ref};
use fork_catalogue::{covers, ids};

const GET_FLAGS: u32 = 0x31c0;
const SET_FLAGS: u32 = 0x31c1;
const GET_SKILL: u32 = 0x31c2;
const SET_SKILL: u32 = 0x31c3;

const BOOK: u32 = 0x0300_4000;
const OTHER: u32 = 0x0300_4400;

/// A book (flags 1, scroll; teaching skill index 3) and a weapon; the game's `GetTeaches` answers
/// the index plus 32 (the first skill's actor value), -1 for none, and `ToArrayIndex` the value
/// minus 32.
fn setup() -> Engine {
    let mut e = engine_with_heap();
    e.mem.set_u8(BOOK + 4, TYPE_BOOK);
    e.mem.set_u8(BOOK + BOOK_FLAGS, 1);
    e.mem.set_u8(BOOK + BOOK_TEACHES, 3);
    e.mem.set_u8(OTHER + 4, 40);
    e.register(GET_TEACHES, |e, a| {
        let i = e.mem.i8(a[0] + BOOK_TEACHES);
        eax(if i == -1 { u32::MAX } else { i as u32 + 32 })
    });
    e.register(TO_ARRAY_INDEX, |_, a| {
        assert_eq!(a[0], 2, "the skill section");
        eax(a[1].wrapping_sub(32))
    });
    set_script_ref(&mut e, 1, BOOK);
    set_script_ref(&mut e, 2, OTHER);
    e
}

fn run(e: &mut Engine, opcode: u32, args: &[Vec<u8>]) -> f64 {
    let (ok, v) = call(e, opcode, 0, args);
    assert_eq!(ok, 1);
    v
}

#[test]
fn records_sit_at_their_opcodes() {
    let opcodes: Vec<u32> = COMMANDS.iter().map(|c| c.opcode).collect();
    assert_eq!(opcodes, [GET_FLAGS, SET_FLAGS, GET_SKILL, SET_SKILL]);
}

#[test]
fn the_flags_are_read_and_written() {
    covers(&[
        ids::extenders::johnnyguitar::GETBOOKFLAGS,
        ids::extenders::johnnyguitar::SETBOOKFLAGS,
    ]);
    let mut e = setup();
    assert_eq!(run(&mut e, GET_FLAGS, &[r(1)]), 1.0);
    assert_eq!(run(&mut e, SET_FLAGS, &[r(1), n(0x102)]), 1.0);
    assert_eq!(e.mem.u8(BOOK + BOOK_FLAGS), 2, "the low byte");
    assert_eq!(run(&mut e, GET_FLAGS, &[r(1)]), 2.0);
    assert_eq!(run(&mut e, GET_FLAGS, &[r(2)]), 0.0);
    assert_eq!(run(&mut e, SET_FLAGS, &[r(2), n(3)]), 0.0);
    assert_eq!(e.mem.u8(OTHER + BOOK_FLAGS), 0);
}

#[test]
fn the_skill_is_read_and_written_as_an_actor_value() {
    covers(&[
        ids::extenders::johnnyguitar::GETBOOKSKILL,
        ids::extenders::johnnyguitar::SETBOOKSKILL,
    ]);
    let mut e = setup();
    assert_eq!(run(&mut e, GET_SKILL, &[r(1)]), 35.0);
    assert_eq!(run(&mut e, SET_SKILL, &[r(1), n(45)]), 1.0);
    assert_eq!(e.mem.u8(BOOK + BOOK_TEACHES), 13);
    assert_eq!(run(&mut e, GET_SKILL, &[r(1)]), 45.0);
    e.mem.set_u8(BOOK + BOOK_TEACHES, 0xff);
    assert_eq!(run(&mut e, GET_SKILL, &[r(1)]), -1.0, "no skill");
    for out in [-1, 77, 200] {
        assert_eq!(run(&mut e, SET_SKILL, &[r(1), n(out)]), 0.0, "{out}");
    }
    assert_eq!(e.mem.u8(BOOK + BOOK_TEACHES), 0xff);
    assert_eq!(run(&mut e, GET_SKILL, &[r(2)]), 0.0);
    assert_eq!(run(&mut e, SET_SKILL, &[r(2), n(40)]), 0.0);
}
