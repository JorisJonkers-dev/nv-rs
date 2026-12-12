// SPDX-License-Identifier: GPL-3.0-only
//! The switches on the rig: numbered per node while the Animation's time stands still, members
//! only while easing, and the ease-outs that make way stretched to the last ease-in.

use super::*;
use crate::test_support::rig::{self, sequence, ANIMATION, MANAGER, NODE};

/// One number while the time stands still, the next once it moved; none without a manager.
#[test]
fn a_switch_lasts_while_the_animations_time_stands_still() {
    let mut e = rig::engine();
    let a = current(&mut e, ANIMATION);
    assert_eq!((a.manager, a.id, a.time), (MANAGER, 1, 10.0));
    assert_eq!(current(&mut e, ANIMATION).id, 1);
    e.mem.set_f32(ANIMATION + 0xd0, 10.5);
    assert_eq!(current(&mut e, ANIMATION).id, 2);
    assert_eq!(e.ext::<State>().switches[&NODE].id, 2);
    e.mem.set_u32(MANAGER + CONTROLLER_TARGET, 0);
    assert_eq!(current(&mut e, ANIMATION).id, 0);
}

/// Only an easing sequence of the switch's manager joins; its ease record names the switch.
#[test]
fn only_an_easing_sequence_of_the_manager_joins() {
    let mut e = rig::engine();
    let seq = sequence(&mut e, 0, "a\\a.kf", None);
    let sw = current(&mut e, ANIMATION);
    sw.add(&mut e, seq);
    assert_eq!(of(&mut e, seq), 0, "inactive");
    e.mem.set_u32(seq + SEQUENCE_STATE, EASE_IN);
    sw.add(&mut e, seq);
    assert_eq!(of(&mut e, seq), 1);
    // Another state: the record is of the old ease and no longer answers.
    e.mem.set_u32(seq + SEQUENCE_STATE, EASE_OUT);
    assert_eq!(of(&mut e, seq), 0);
    e.mem.set_u32(seq + SEQUENCE_OWNER, 0x1234);
    sw.add(&mut e, seq);
    assert!(e.ext::<State>().sequences.len() == 1);
}

/// The spinner: its start value before the first update, then the share of the window passed,
/// falling for an ease-out.
#[test]
fn the_spinner_follows_the_window() {
    let mut e = rig::engine();
    let seq = sequence(&mut e, 0, "a\\a.kf", None);
    e.mem.set_u32(seq + SEQUENCE_STATE, EASE_IN);
    assert_eq!(spinner(&e, seq, 3.0), 0.0);
    e.mem.set_f32(seq + SEQUENCE_START_TIME, 2.0);
    e.mem.set_f32(seq + SEQUENCE_END_TIME, 4.0);
    assert_eq!(spinner(&e, seq, 3.0), 0.5);
    e.mem.set_u32(seq + SEQUENCE_STATE, EASE_OUT);
    assert_eq!(spinner(&e, seq, 3.5), 0.25);
    assert_eq!(spinner(&e, seq, 9.0), 0.0);
}

/// An ease-out that makes way for the switch's ease-in is stretched to end with it, the spinner
/// kept where it is; one not yet updated gets the window's length.
#[test]
fn an_ease_out_making_way_ends_with_the_last_ease_in() {
    let mut e = rig::engine();
    let out = sequence(&mut e, 0, "a\\out.kf", None);
    let out2 = sequence(&mut e, 1, "a\\out2.kf", None);
    let into = sequence(&mut e, 2, "a\\in.kf", None);
    for (s, state) in [(out, EASE_OUT), (out2, EASE_OUT), (into, EASE_IN)] {
        e.mem.set_u32(s + SEQUENCE_STATE, state);
        let n = e.mem.u32(MANAGER + MANAGER_ACTIVE + 8);
        let items = e.mem.u32(MANAGER + MANAGER_ACTIVE);
        e.mem.set_u32(items + 4 * n, s);
        e.mem.set_u32(MANAGER + MANAGER_ACTIVE + 8, n + 1);
    }
    // `out` updated: its window 9.5 to 10.5 (spinner 0.5 at 10); `out2` not yet, 0.2 long.
    e.mem.set_f32(out + SEQUENCE_START_TIME, 9.5);
    e.mem.set_f32(out + SEQUENCE_END_TIME, 10.5);
    e.mem.set_f32(out2 + SEQUENCE_END_TIME, 0.2);
    // The ease-in lasts 1 s from now (not updated yet).
    e.mem.set_f32(into + SEQUENCE_END_TIME, 1.0);
    let sw = current(&mut e, ANIMATION);
    sw.add(&mut e, out);
    sw.add(&mut e, out2);
    for s in [out, out2] {
        with_data(&mut e, s, |d| d.ease.makes_way = true);
    }
    sw.add(&mut e, into);
    assert_eq!(e.mem.f32(out + SEQUENCE_END_TIME), 11.0);
    assert_eq!(e.mem.f32(out + SEQUENCE_START_TIME), 9.0);
    assert_eq!(spinner(&e, out, 10.0), 0.5, "the spinner kept");
    assert_eq!(e.mem.f32(out2 + SEQUENCE_END_TIME), 1.0);
}

/// The data of a torn-down Animation's sequences goes with it.
#[test]
fn the_data_goes_with_the_animation() {
    let mut e = rig::engine();
    let seq = sequence(&mut e, 0, "a\\a.kf", None);
    e.mem.set_u32(seq + SEQUENCE_STATE, EASE_IN);
    current(&mut e, ANIMATION).add(&mut e, seq);
    assert_eq!(e.ext::<State>().sequences.len(), 1);
    e.site(0x0048_fb50, &[ANIMATION]);
    assert!(e.ext::<State>().sequences.is_empty());
    assert!(e.ext::<State>().switches.is_empty());
}
