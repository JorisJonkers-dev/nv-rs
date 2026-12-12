// SPDX-License-Identifier: GPL-3.0-only
//! Tests of the inventory reference commands (I-12), through their records, against xNVSE 6.4.9
//! at the pinned commit 3ff1e21d (`Commands_InventoryRef.cpp`, `InventoryReference.cpp`,
//! `Commands_Script.cpp` for `GetSoldItemInvRef`). The game's functions they call are stood in by
//! small test functions, with the same container layout as the crate's own inventory reference
//! tests.

use crate::commands::test_support::*;
use crate::invref::{
    count, create_entry, get, get_ref, is_removed, set_sold, sold_item_ref, ENTRY_COUNT_DELTA,
    EXTRA_CONTAINER_CHANGES, EXTRA_COUNT, EXTRA_WORN, REFR_EXTRA,
};
use crate::vars::{self, Key};
use engine_core::prelude::*;

const AREA: u32 = 0x0200_0000;
const HEAP_TOP: u32 = AREA + 0xfffc;
const HEAP: u32 = AREA + 0x8000;
const REF_VTABLE: u32 = AREA + 0x100;
const CONTAINER_VTABLE: u32 = AREA + 0x600;
const ITEM_VTABLE: u32 = AREA + 0xb00;
/// A container reference (an actor) with its base form (an actor base, its container at `+0x64`),
/// two items, extra data lists and changes.
const CONTAINER: u32 = AREA + 0x1000;
const BASE: u32 = AREA + 0x1100;
const ITEM_A: u32 = AREA + 0x2000;
const ITEM_B: u32 = AREA + 0x3000;
const CHANGES: u32 = AREA + 0x4000;
const OBJECTS: u32 = AREA + 0x4100;
const ENTRY_A: u32 = AREA + 0x4200;
const ENTRY_B: u32 = AREA + 0x4300;
const LISTS_A: u32 = AREA + 0x4400;
const X_A: u32 = AREA + 0x4500;
const X_B: u32 = AREA + 0x4600;
const COUNT_A: u32 = AREA + 0x4700;
const WORN_B: u32 = AREA + 0x4800;
const FORM_COUNTS: u32 = AREA + 0x4900;
const NEXT_ID: u32 = AREA + 0xfff8;
/// A second container: a reference with container changes whose data has no entry list yet.
const DEST: u32 = AREA + 0x5000;
const DEST_CHANGES: u32 = AREA + 0x5100;
const DEST_DATA: u32 = AREA + 0x5200;
const DEST_BASE: u32 = AREA + 0x5300;
/// The form types a container reference argument checks (`args.rs`, `form_type`).
const TES_OBJECT_REFR: u8 = 0x3a;
const TES_OBJECT_CONT: u8 = 0x1b;

/// The game's functions the commands reach (`FormHeap`, `BaseExtraList`, `TESObjectREFR`).
const FORM_HEAP_ALLOCATE: u32 = 0x0040_1000;
const FORM_HEAP_FREE: u32 = 0x0040_1030;
const REFR_INIT: u32 = 0x0055_a2f0;
const EXTRA_GET_BY_TYPE: u32 = 0x0041_0220;
const EXTRA_REMOVE_ALL: u32 = 0x0040_fae0;
const EXTRA_ADD: u32 = 0x0040_ff60;
const EXTRA_COPY: u32 = 0x0041_1ec0;
const EXTRA_REMOVE_BY_TYPE: u32 = 0x0041_0140;
/// The vtable slots: `TESForm::Destroy`, `IsActor` (`0x100`), `TESObjectREFR::RemoveItem`.
const FORM_DESTROY: u32 = 0x10;
const IS_ACTOR: u32 = 0x100;
const REFR_REMOVE_ITEM: u32 = 0x17c;
/// Form fields and extra data words (`TESForm::refID`, `TESObjectREFR::baseForm`, `BSExtraData`).
const FORM_ID: u32 = 0xc;
const REFR_BASE_FORM: u32 = 0x20;
const ACTOR_BASE_CONTAINER: u32 = 0x64;
const CONTAINER_FORM_COUNTS: u32 = 4;
const EXTRA_DATA_TYPE: u32 = 4;
const EXTRA_NEXT: u32 = 8;

fn eax(v: u32) -> Ret {
    Ret {
        eax: v,
        ..Ret::default()
    }
}

fn alloc(e: &mut Engine, a: &[u32]) -> Ret {
    let at = e.mem.u32(HEAP_TOP).max(HEAP);
    e.mem.set_u32(HEAP_TOP, at + a[0].next_multiple_of(8));
    for i in 0..a[0] {
        e.mem.set_u8(at + i, 0);
    }
    eax(at)
}

fn nothing(_: &mut Engine, _: &[u32]) -> Ret {
    Ret::default()
}

fn yes(_: &mut Engine, _: &[u32]) -> Ret {
    eax(1)
}

/// `TESObjectREFR`'s constructor: the vtable and a new id.
fn refr_init(e: &mut Engine, a: &[u32]) -> Ret {
    let id = e.mem.u32(NEXT_ID).max(0xff00_0800);
    e.mem.set_u32(NEXT_ID, id + 1);
    e.mem.set_u32(a[0], REF_VTABLE);
    e.mem.set_u32(a[0] + FORM_ID, id);
    eax(a[0])
}

/// `BaseExtraList::GetByType` over the list's chain.
fn get_by_type(e: &mut Engine, a: &[u32]) -> Ret {
    let mut x = e.mem.u32(a[0] + 4);
    while x != 0 {
        if u32::from(e.mem.u8(x + EXTRA_DATA_TYPE)) == a[1] {
            return eax(x);
        }
        x = e.mem.u32(x + EXTRA_NEXT);
    }
    eax(0)
}

/// A `BSExtraData` of `kind` at `at`, put at the head of `list` and marked present.
fn add_extra(e: &mut Engine, list: u32, at: u32, kind: u32) {
    e.mem.set_u8(at + EXTRA_DATA_TYPE, kind as u8);
    e.mem.set_u32(at + EXTRA_NEXT, e.mem.u32(list + 4));
    e.mem.set_u32(list + 4, at);
    let bits = e.mem.u8(list + 8 + (kind >> 3));
    e.mem
        .set_u8(list + 8 + (kind >> 3), bits | (1 << (kind & 7)));
}

/// `BaseExtraList::Add`: the extra data at the head of the list, marked present.
fn extra_add(e: &mut Engine, a: &[u32]) -> Ret {
    let kind = u32::from(e.mem.u8(a[1] + EXTRA_DATA_TYPE));
    add_extra(e, a[0], a[1], kind);
    eax(a[1])
}

/// `BaseExtraList::Copy`: the source's data words (the chain shared, enough here).
fn extra_copy(e: &mut Engine, a: &[u32]) -> Ret {
    let mut bytes = [0u8; 0x1c];
    e.mem.read(a[1] + 4, &mut bytes);
    e.mem.write(a[0] + 4, &bytes);
    Ret::default()
}

/// The container: a base count of 3 of item A; changes: item A with -1 and two lists (A with an
/// `ExtraCount` of 1, B without one, worn), item B (only in the changes) with 2.
fn engine() -> Engine {
    let mut e = Engine::new();
    e.map(AREA, 0x1_0000);
    e.map(0x0118_e000, 0x9000);
    e.map(0x0300_0000, 0x10000);
    crate::table::install(&mut e);
    e.register(FORM_HEAP_ALLOCATE, alloc);
    e.register(FORM_HEAP_FREE, nothing);
    e.register(REFR_INIT, refr_init);
    e.register(EXTRA_GET_BY_TYPE, get_by_type);
    e.register(EXTRA_REMOVE_ALL, nothing);
    e.register(AREA + 0xf00, nothing);
    e.register(AREA + 0xf10, yes);
    e.register(AREA + 0xf20, nothing);
    e.mem.set_u32(REF_VTABLE + FORM_DESTROY, AREA + 0xf00);
    e.mem.set_u32(CONTAINER_VTABLE + IS_ACTOR, AREA + 0xf10);
    e.mem
        .set_u32(CONTAINER_VTABLE + REFR_REMOVE_ITEM, AREA + 0xf20);
    for (item, id) in [(ITEM_A, 0x0001_0a00u32), (ITEM_B, 0x0001_0b00)] {
        e.mem.set_u32(item, ITEM_VTABLE);
        e.mem.set_u8(item + EXTRA_DATA_TYPE, 0x28);
        e.mem.set_u32(item + FORM_ID, id);
    }
    e.mem.set_u32(CONTAINER, CONTAINER_VTABLE);
    e.mem.set_u32(CONTAINER + REFR_BASE_FORM, BASE);
    // The base container's list: one entry, 3 of item A.
    e.mem.set_u32(FORM_COUNTS, 3);
    e.mem.set_u32(FORM_COUNTS + 4, ITEM_A);
    e.mem.set_u32(
        BASE + ACTOR_BASE_CONTAINER + CONTAINER_FORM_COUNTS,
        FORM_COUNTS,
    );
    // The changes.
    add_extra(
        &mut e,
        CONTAINER + REFR_EXTRA,
        CHANGES,
        EXTRA_CONTAINER_CHANGES,
    );
    e.mem.set_u32(CHANGES + 0xc, OBJECTS);
    let first = alloc(&mut e, &[8]).eax;
    let second = alloc(&mut e, &[8]).eax;
    e.mem.set_u32(OBJECTS, first);
    e.mem.set_u32(OBJECTS + 4, second);
    e.mem.set_u32(first, ENTRY_A);
    e.mem.set_u32(second, ENTRY_B);
    e.mem.set_u32(ENTRY_A, LISTS_A);
    e.mem.set_u32(ENTRY_A + 4, (-1i32) as u32);
    e.mem.set_u32(ENTRY_A + 8, ITEM_A);
    e.mem.set_u32(ENTRY_B + 4, 2);
    e.mem.set_u32(ENTRY_B + 8, ITEM_B);
    let node = alloc(&mut e, &[8]).eax;
    e.mem.set_u32(LISTS_A, X_A);
    e.mem.set_u32(LISTS_A + 4, node);
    e.mem.set_u32(node, X_B);
    add_extra(&mut e, X_A, COUNT_A, EXTRA_COUNT);
    e.mem.set_u16(COUNT_A + 0xc, 1);
    add_extra(&mut e, X_B, WORN_B, EXTRA_WORN);
    e
}

/// [`engine`] with the stand-ins a copy needs, and a second container (`DEST`, a reference to a
/// container base at `DEST_BASE`, as a container reference argument must be) whose changes have no
/// entry list yet.
fn copy_engine() -> Engine {
    let mut e = engine();
    e.register(EXTRA_ADD, extra_add);
    e.register(EXTRA_COPY, extra_copy);
    e.register(EXTRA_REMOVE_BY_TYPE, nothing);
    e.mem.set_u32(DEST, CONTAINER_VTABLE);
    e.mem.set_u8(DEST + 4, TES_OBJECT_REFR);
    e.mem.set_u32(DEST + REFR_BASE_FORM, DEST_BASE);
    e.mem.set_u8(DEST_BASE + 4, TES_OBJECT_CONT);
    add_extra(
        &mut e,
        DEST + REFR_EXTRA,
        DEST_CHANGES,
        EXTRA_CONTAINER_CHANGES,
    );
    e.mem.set_u32(DEST_CHANGES + 0xc, DEST_DATA);
    e
}

/// A script's reference argument (`r`, the script's reference list from 1).
fn r_arg(index: u16) -> Vec<u8> {
    let mut b = vec![b'r'];
    b.extend_from_slice(&index.to_le_bytes());
    b
}

/// A form result as the command writes it (`set_form_result`): the id's word, in the low bytes.
fn form_of(v: f64) -> u32 {
    v.to_bits() as u32
}

/// The item, extra data and count of an inventory reference.
fn stack_of(e: &mut Engine, id: u32) -> (u32, u32, i32) {
    let data = get(e, id).expect("an inventory reference").data;
    (data.item, data.xdata, count(e, id))
}

/// The form an array holds at `index`.
fn element_form(e: &mut Engine, array: u32, index: f64) -> u32 {
    match vars::get_element(e, array, &Key::Number(index)).map(|x| x.data) {
        Some(vars::Data::Form(id)) => id,
        _ => 0,
    }
}

/// `GetInvRefsForItem`: an array of the item's stacks, the lists with their counts first (A's
/// list with 1, B's with 1), the same as `stacks_for_item` gives. (Commands_InventoryRef.cpp: Cmd_GetInvRefsForItem_Execute).
#[test]
fn get_inv_refs_for_item_gives_the_items_stacks_as_an_array() {
    let mut e = engine();
    set_script_ref(&mut e, 1, ITEM_A);
    let (ok, result) = call(&mut e, 0x15ba, CONTAINER, &[r_arg(1)]);
    assert_eq!(ok, 1);
    let array = result as u32;
    assert_eq!(vars::array(&e, array).map(|a| a.keys().len()), Some(2));
    let first = element_form(&mut e, array, 0.0);
    let second = element_form(&mut e, array, 1.0);
    assert_eq!(stack_of(&mut e, first), (ITEM_A, X_A, 1));
    assert_eq!(stack_of(&mut e, second), (ITEM_A, X_B, 1));
}

/// `GetFirstRefForItem` and `GetNextRefForItem` walk the same stacks in order, then answer 0. (Commands_InventoryRef.cpp: Cmd_GetFirstRefForItem_Execute, Cmd_GetNextRefForItem_Execute).
#[test]
fn get_first_and_next_ref_for_item_walk_the_stacks() {
    let mut e = engine();
    set_script_ref(&mut e, 1, ITEM_A);
    let (_, result) = call(&mut e, 0x1502, CONTAINER, &[r_arg(1)]);
    let first = form_of(result);
    assert_eq!(stack_of(&mut e, first), (ITEM_A, X_A, 1));
    let (_, result) = call(&mut e, 0x1503, CONTAINER, &[r_arg(1)]);
    let second = form_of(result);
    assert_eq!(stack_of(&mut e, second), (ITEM_A, X_B, 1));
    let (_, result) = call(&mut e, 0x1503, CONTAINER, &[r_arg(1)]);
    assert_eq!(result, 0.0, "no more stacks");
}

/// `CreateTempRef` makes a temporary reference to the form: its base is the form, and it is an
/// inventory reference (`IsInventoryRef` answers 1 for it and 0 for a container). (Commands_InventoryRef.cpp: Cmd_CreateTempRef_Execute, Cmd_IsInventoryRef_Execute).
#[test]
fn create_temp_ref_makes_an_inventory_reference_to_the_form() {
    let mut e = engine();
    set_script_ref(&mut e, 1, ITEM_B);
    let (_, result) = call(&mut e, 0x1501, 0, &[r_arg(1)]);
    let refr = get_ref(&mut e, form_of(result));
    assert_ne!(refr, 0);
    assert_eq!(e.mem.u32(refr + REFR_BASE_FORM), ITEM_B);
    assert_eq!(call(&mut e, 0x165b, refr, &[]), (1, 1.0));
    assert_eq!(call(&mut e, 0x165b, CONTAINER, &[]), (1, 0.0));
}

/// `GetSoldItemInvRef` answers the sold item's first stack while the sale is kept (`OnSell`). (Commands_Script.cpp: Cmd_GetSoldItemInvRef_Execute).
#[test]
fn get_sold_item_inv_ref_is_the_first_stack_of_the_sold_entry() {
    let mut e = engine();
    assert_eq!(sold_item_ref(&mut e), 0);
    set_sold(&mut e, ENTRY_A, CONTAINER);
    let (ok, result) = call(&mut e, 0x164f, 0, &[]);
    assert_eq!(ok, 1);
    assert_eq!(stack_of(&mut e, form_of(result)), (ITEM_A, X_A, 1));
}

/// `CopyIRAlt` copies the reference's stack into the container and answers the copy's reference;
/// `CopyIR` adds another copy to the same entry (its count 2). (Commands_InventoryRef.cpp: Cmd_CopyIR_Execute, Cmd_CopyIRAlt_Execute; InventoryReference.cpp: CopyToContainer).
#[test]
fn copy_ir_alt_and_copy_ir_put_copies_of_the_stack_in_the_destination() {
    let mut e = copy_engine();
    let refr = create_entry(&mut e, CONTAINER, ITEM_A, 1, X_B);
    set_script_ref(&mut e, 1, DEST);
    let (ok, result) = call(&mut e, 0x1667, refr, &[r_arg(1)]);
    assert_eq!(ok, 1);
    let copy = form_of(result);
    let (container, item, entry) = {
        let r = get(&mut e, copy).expect("the copy's reference");
        (r.container, r.data.item, r.data.entry)
    };
    assert_eq!((container, item), (DEST, ITEM_A));
    assert_eq!(count(&mut e, copy), 1);
    assert_eq!(call(&mut e, 0x1500, refr, &[r_arg(1)]), (1, 1.0));
    assert_eq!(e.mem.u32(entry + ENTRY_COUNT_DELTA), 2);
}

/// `RemoveMeIR` with no destination takes the unworn stack out of its container: the reference is
/// removed and the command answers 1. (Commands_InventoryRef.cpp: Cmd_RemoveMeIR_Execute; InventoryReference.cpp: RemoveFromContainer).
#[test]
fn remove_me_ir_takes_the_stack_out_of_its_container() {
    let mut e = engine();
    let refr = create_entry(&mut e, CONTAINER, ITEM_A, 1, X_A);
    let id = e.mem.u32(refr + FORM_ID);
    assert_eq!(call(&mut e, 0x14ff, refr, &[]), (1, 1.0));
    assert!(is_removed(&mut e, id));
}
