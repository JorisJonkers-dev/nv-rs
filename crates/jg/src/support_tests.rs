// SPDX-License-Identifier: GPL-3.0-only
//! The `BSSimpleList` operations as the plugin's headers implement them, on lists laid out in the
//! test's memory with the bump heap standing in for the game's.

use super::list;
use crate::test_support::{engine_with_heap, node, FREED};
use engine_core::prelude::*;

const HEAD: u32 = 0x0300_4000;
const SECOND: u32 = 0x0300_4010;
const THIRD: u32 = 0x0300_4020;

/// `HEAD` (1) -> `SECOND` (0, a node without an item) -> `THIRD` (3).
fn three() -> Engine {
    let mut e = engine_with_heap();
    node(&mut e, HEAD, 1, SECOND);
    node(&mut e, SECOND, 0, THIRD);
    node(&mut e, THIRD, 3, 0);
    e
}

#[test]
fn walks_count_items_and_find_nodes() {
    let e = three();
    assert_eq!(list::nodes(&e, HEAD), [HEAD, SECOND, THIRD]);
    assert_eq!(list::items(&e, HEAD), [1, 0, 3]);
    assert_eq!(
        list::count(&e, HEAD),
        2,
        "ItemsInList counts nodes holding an item"
    );
    assert_eq!(list::node_at(&e, HEAD, 2), THIRD);
    assert_eq!(list::node_at(&e, HEAD, 3), 0);
    let mut e = engine_with_heap();
    node(&mut e, HEAD, 0, 0);
    assert!(list::is_empty(&e, HEAD));
    assert!(list::items(&e, HEAD).is_empty());
}

#[test]
fn add_head_moves_the_first_item_into_a_new_node() {
    let mut e = engine_with_heap();
    node(&mut e, HEAD, 0, 0);
    list::add_head(&mut e, HEAD, 7);
    assert_eq!(list::items(&e, HEAD), [7], "an empty head takes the item");
    list::add_head(&mut e, HEAD, 8);
    assert_eq!(list::items(&e, HEAD), [8, 7]);
    list::add_head(&mut e, HEAD, 0);
    assert_eq!(list::items(&e, HEAD), [8, 7], "a null item adds nothing");
}

#[test]
fn add_tail_fills_an_empty_tail_or_appends() {
    let mut e = engine_with_heap();
    node(&mut e, HEAD, 0, 0);
    list::add_tail(&mut e, HEAD, 7);
    list::add_tail(&mut e, HEAD, 8);
    list::add_tail(&mut e, HEAD, 0);
    assert_eq!(list::items(&e, HEAD), [7, 8]);
}

#[test]
fn remove_unlinks_and_frees_or_pulls_the_next_node_into_the_head() {
    let mut e = three();
    list::remove(&mut e, HEAD, 3);
    assert_eq!(list::nodes(&e, HEAD), [HEAD, SECOND]);
    assert_eq!(e.mem.u32(FREED), THIRD);
    list::remove(&mut e, HEAD, 1);
    assert_eq!(
        list::nodes(&e, HEAD),
        [HEAD],
        "the second node moved into the head"
    );
    assert_eq!(e.mem.u32(HEAD), 0);
    assert_eq!(e.mem.u32(FREED), SECOND);
    list::remove(&mut e, HEAD, 9);
    assert_eq!(e.mem.u32(FREED + 4), 2, "a missing item frees nothing");
}

#[test]
fn remove_head_on_the_last_node_clears_its_item() {
    let mut e = three();
    list::remove_head(&mut e, THIRD);
    assert_eq!(
        list::items(&e, HEAD),
        [1, 0],
        "the emptied last node ends the walk"
    );
    list::remove_head(&mut e, HEAD);
    assert_eq!(list::nodes(&e, HEAD), [HEAD, THIRD]);
    assert_eq!(e.mem.u32(FREED), SECOND);
}
