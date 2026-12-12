//! Tests of the extra misc stats' rows in the fork's Stats menu (nv-rs's own natives).

use super::*;
use crate::systems::test_forms::*;
use engine_core::extend::{EXTRA_MISC_STAT_COUNT, EXTRA_MISC_STAT_NAME, EXTRA_MISC_STAT_VALUE};

/// The Stats menu's three natives: how many stats are made, and each one's name and value in name
/// order; past the end a name is 0 and a value 0; a name is guest text. A stat not made has no row.
#[test]
fn the_stats_menu_rows_are_the_stats_made() {
    let (mut e, _) = engine(true);
    assert_eq!(e.call(EXTRA_MISC_STAT_COUNT, &args![]).u32(), 0);
    init(&e, b"Captives Rescued");
    init(&e, b"Bobbleheads Found");
    modify(&e, b"Bobbleheads Found", 7);
    modify(&e, b"Captives Rescued", -2);
    modify(&e, b"Not Made", 5);
    assert_eq!(e.call(EXTRA_MISC_STAT_COUNT, &args![]).u32(), 2);
    let first = e.call(EXTRA_MISC_STAT_NAME, &args![0u32]).u32();
    let second = e.call(EXTRA_MISC_STAT_NAME, &args![1u32]).u32();
    assert_eq!(nvse::table::guest_text(&e, first), b"Bobbleheads Found");
    assert_eq!(nvse::table::guest_text(&e, second), b"Captives Rescued");
    assert_eq!(e.call(EXTRA_MISC_STAT_VALUE, &args![0u32]).u32(), 7);
    assert_eq!(e.call(EXTRA_MISC_STAT_VALUE, &args![1u32]).u32() as i32, -2);
    assert_eq!(e.call(EXTRA_MISC_STAT_NAME, &args![2u32]).u32(), 0);
    assert_eq!(e.call(EXTRA_MISC_STAT_VALUE, &args![2u32]).u32(), 0);
}
