// SPDX-License-Identifier: GPL-3.0-only
//! The differential test of the `process_fields` family's one-field accessors
//! (`engine_typed::process_fields`) against their translations in `engine-fallout-ai`'s
//! `highprocess.rs`.
//!
//! The world: one process object of 0x400 bytes (every field these accessors touch lies below
//! 0x380), each word a small integer, a float bit pattern or an address drawn from the case's seed,
//! with the field under test set from the case's value list (for a getter) and the word around a
//! byte field kept, so a store too wide or at the wrong offset changes the memory both sides
//! compare. The accessors call nothing, so nothing stands in and only this family is named.

use engine as _;
use engine_core::prelude::*;
use engine_core::typed::diff::{Case, Diff, Input};
use engine_typed::process_fields::{high_process as h, PROCESS_FIELDS};

/// The seeds the object's bytes are drawn from.
const SEEDS: &[u32] = &[0, 1, 0x5a5a_5a5a];

/// A field's values: zero, small and signed words, an address, and the float patterns the x87
/// treats differently (a quiet and a signalling NaN, an infinity, a denormal, -0.0, 1.5).
const VALUES: &[u32] = &[
    0,
    1,
    0xff,
    0x100,
    0x7fff_ffff,
    0x8000_0000,
    0xffff_ffff,
    0x0040_1000,
    0x7fc0_0000,
    0x7f80_0001,
    0xffa0_0000,
    0x7f80_0000,
    0x0000_0001,
    0x3fc0_0000,
];

/// The process object's size.
const OBJECT: u32 = 0x400;

/// A process object filled from `seed`: each word a small integer, a float pattern or an address,
/// by its index.
fn object(e: &mut Engine, seed: u32) -> u32 {
    let this = e.mem.alloc(OBJECT);
    for i in 0..OBJECT / 4 {
        let mix = i.wrapping_mul(0x9e37_79b9) ^ seed;
        let value = match (i + seed) % 4 {
            0 => mix & 0xff,
            1 => VALUES[(mix % VALUES.len() as u32) as usize],
            2 => this.wrapping_add((mix % (OBJECT / 4)) * 4),
            _ => mix,
        };
        e.mem.set_u32(this + 4 * i, value);
    }
    this
}

/// A getter of the field at `offset` (`bytes` wide): the object from the seed, the field from the
/// value list.
fn getter(diff: Diff, offset: u32, bytes: u32) -> Diff {
    diff.family(&PROCESS_FIELDS)
        .inputs(&[Input::Of(SEEDS), Input::Of(VALUES)])
        .setup(move |e, case: &Case| {
            let this = object(e, case.word(0));
            match bytes {
                1 => e.mem.set_u8(this + offset, case.word(1) as u8),
                _ => e.mem.set_u32(this + offset, case.word(1)),
            }
            vec![this]
        })
}

/// A setter: the object from the seed, then the value (a word, or a float for `Input::F32`).
fn setter(diff: Diff, value: Input) -> Diff {
    diff.family(&PROCESS_FIELDS)
        .inputs(&[Input::Of(SEEDS), value])
        .setup(|e, case: &Case| {
            let this = object(e, case.word(0));
            let mut words = vec![this];
            words.extend_from_slice(&case.words()[1..]);
            words
        })
}

#[test]
fn set_saved_acquire_object() {
    let d = Diff::new(entry!(0x0040_7800, h::set_saved_acquire_object(Ptr<_>, Ptr<_>)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn set_package_evaluate_hour() {
    let d = Diff::new(entry!(0x0050_2c90, h::set_package_evaluate_hour(Ptr<_>, i32)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn set_last_idle_played() {
    let d = Diff::new(entry!(0x0050_5e50, h::set_last_idle_played(Ptr<_>, Ptr<_>)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn set_death_time() {
    let d = Diff::new(entry!(0x0050_75f0, h::set_death_time(Ptr<_>, f32)));
    setter(d, Input::F32).float_sweep(64).run().assert_same();
}

#[test]
fn dialog_target() {
    let d = Diff::new(entry!(0x0051_f510, h::dialog_target(Ptr<_>) -> Ptr<_>));
    getter(d, 0x370, 4).run().assert_same();
}

#[test]
fn set_dialog_target() {
    let d = Diff::new(entry!(0x0051_f530, h::set_dialog_target(Ptr<_>, Ptr<_>)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn head_node() {
    let d = Diff::new(entry!(0x0051_f550, h::head_node(Ptr<_>) -> Ptr<_>));
    getter(d, 0x218, 4).run().assert_same();
}

#[test]
fn last_hit_data() {
    let d = Diff::new(entry!(0x0052_1630, h::last_hit_data(Ptr<_>) -> Ptr<_>));
    getter(d, 0x240, 4).run().assert_same();
}

#[test]
fn set_iron_sights_word() {
    let d = Diff::new(entry!(0x0052_1650, h::set_iron_sights_word(Ptr<_>, u32)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn set_movement_animations() {
    let d = Diff::new(entry!(0x0052_1670, h::set_movement_animations(Ptr<_>, u32)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn set_items_to_equip_or_unequip() {
    let d = Diff::new(entry!(0x0052_1690, h::set_items_to_equip_or_unequip(Ptr<_>, Ptr<_>)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn set_radiation_delta() {
    let d = Diff::new(entry!(0x0052_16b0, h::set_radiation_delta(Ptr<_>, u32)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn set_radiation_magic_delta() {
    let d = Diff::new(entry!(0x0052_16d0, h::set_radiation_magic_delta(Ptr<_>, u32)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn set_radiation_water_delta() {
    let d = Diff::new(entry!(0x0052_16f0, h::set_radiation_water_delta(Ptr<_>, u32)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn set_head_anims() {
    let d = Diff::new(entry!(0x0052_1710, h::set_head_anims(Ptr<_>, Ptr<_>)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn face_node() {
    let d = Diff::new(entry!(0x0052_24a0, h::face_node(Ptr<_>) -> Ptr<_>));
    getter(d, 0x248, 4).run().assert_same();
}

#[test]
fn last_idle_played() {
    let d = Diff::new(entry!(0x005a_29b0, h::last_idle_played(Ptr<_>) -> Ptr<_>));
    getter(d, 0x10c, 4).run().assert_same();
}

#[test]
fn set_number_of_items_activated() {
    let d = Diff::new(entry!(0x005a_8060, h::set_number_of_items_activated(Ptr<_>, i32)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn set_bs_bound() {
    let d = Diff::new(entry!(0x005c_8a30, h::set_bs_bound(Ptr<_>, Ptr<_>)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn current_ammo() {
    let d = Diff::new(entry!(0x005f_7590, h::current_ammo(Ptr<_>) -> Ptr<_>));
    getter(d, 0x118, 4).run().assert_same();
}

#[test]
fn set_commanding_actor() {
    let d = Diff::new(entry!(0x005f_8bd0, h::set_commanding_actor(Ptr<_>, Ptr<_>)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn commanding_actor() {
    let d = Diff::new(entry!(0x005f_9b50, h::commanding_actor(Ptr<_>) -> Ptr<_>));
    getter(d, 0x158, 4).run().assert_same();
}

#[test]
fn current_process_idle() {
    let d = Diff::new(entry!(0x0062_14b0, h::current_process_idle(Ptr<_>) -> Ptr<_>));
    getter(d, 0x350, 4).run().assert_same();
}

#[test]
fn number_of_items_activated() {
    let d = Diff::new(entry!(0x0062_86d0, h::number_of_items_activated(Ptr<_>) -> i32));
    getter(d, 0x58, 4).run().assert_same();
}

#[test]
fn script_refraction_power() {
    let d = Diff::new(entry!(0x0064_5c40, h::script_refraction_power(Ptr<_>) -> f32));
    getter(d, 0x174, 4).run().assert_same();
}

#[test]
fn is_summoned_creature() {
    let d = Diff::new(entry!(0x0064_9b80, h::is_summoned_creature(Ptr<_>) -> u8));
    getter(d, 0x18b, 1).run().assert_same();
}

#[test]
fn set_idle_done_once() {
    let d = Diff::new(entry!(0x0065_46c0, h::set_idle_done_once(Ptr<_>, u8)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn set_second_generic_location() {
    let d = Diff::new(entry!(0x0067_3400, h::set_second_generic_location(Ptr<_>, Ptr<_>)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn set_weapon_enchantment_visuals() {
    let d = Diff::new(entry!(0x007a_c9d0, h::set_weapon_enchantment_visuals(Ptr<_>, Ptr<_>)));
    setter(d, Input::Of(VALUES)).run().assert_same();
}

#[test]
fn essential_down_timer() {
    let d = Diff::new(entry!(0x0081_2870, h::essential_down_timer(Ptr<_>) -> f32));
    getter(d, 0xa4, 4).run().assert_same();
}
