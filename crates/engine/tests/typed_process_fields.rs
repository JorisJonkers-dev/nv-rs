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
use engine_typed::process_fields::{high_process, PROCESS_FIELDS};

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

/// The two shapes of the accessors' cases.
trait Shapes {
    /// A getter of the field at `offset` (`bytes` wide): the object from the seed, the field from the
    /// value list.
    fn getter(self, offset: u32, bytes: u32) -> Diff;
    /// A setter: the object from the seed, then the value (a word, or a float for `Input::F32`).
    fn setter(self, value: Input) -> Diff;
}

impl Shapes for Diff {
    fn getter(self, offset: u32, bytes: u32) -> Diff {
        self.family(&PROCESS_FIELDS)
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

    fn setter(self, value: Input) -> Diff {
        self.family(&PROCESS_FIELDS)
            .inputs(&[Input::Of(SEEDS), value])
            .setup(|e, case: &Case| {
                let this = object(e, case.word(0));
                let mut words = vec![this];
                words.extend_from_slice(&case.words()[1..]);
                words
            })
    }
}

#[test]
fn set_saved_acquire_object() {
    Diff::new(entry!(
        0x0040_7800,
        high_process::set_saved_acquire_object(Ptr<_>, Ptr<_>)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_package_evaluate_hour() {
    Diff::new(entry!(
        0x0050_2c90,
        high_process::set_package_evaluate_hour(Ptr<_>, i32)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_last_idle_played() {
    Diff::new(entry!(
        0x0050_5e50,
        high_process::set_last_idle_played(Ptr<_>, Ptr<_>)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_death_time() {
    Diff::new(entry!(
        0x0050_75f0,
        high_process::set_death_time(Ptr<_>, f32)
    ))
    .setter(Input::F32)
    .float_sweep(64)
    .run()
    .assert_same();
}

#[test]
fn dialog_target() {
    Diff::new(entry!(
        0x0051_f510,
        high_process::dialog_target(Ptr<_>) -> Ptr<_>
    ))
    .getter(0x370, 4)
    .run()
    .assert_same();
}

#[test]
fn set_dialog_target() {
    Diff::new(entry!(
        0x0051_f530,
        high_process::set_dialog_target(Ptr<_>, Ptr<_>)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn head_node() {
    Diff::new(entry!(
        0x0051_f550,
        high_process::head_node(Ptr<_>) -> Ptr<_>
    ))
    .getter(0x218, 4)
    .run()
    .assert_same();
}

#[test]
fn last_hit_data() {
    Diff::new(entry!(
        0x0052_1630,
        high_process::last_hit_data(Ptr<_>) -> Ptr<_>
    ))
    .getter(0x240, 4)
    .run()
    .assert_same();
}

#[test]
fn set_iron_sights_word() {
    Diff::new(entry!(
        0x0052_1650,
        high_process::set_iron_sights_word(Ptr<_>, u32)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_movement_animations() {
    Diff::new(entry!(
        0x0052_1670,
        high_process::set_movement_animations(Ptr<_>, u32)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_items_to_equip_or_unequip() {
    Diff::new(entry!(
        0x0052_1690,
        high_process::set_items_to_equip_or_unequip(Ptr<_>, Ptr<_>)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_radiation_delta() {
    Diff::new(entry!(
        0x0052_16b0,
        high_process::set_radiation_delta(Ptr<_>, u32)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_radiation_magic_delta() {
    Diff::new(entry!(
        0x0052_16d0,
        high_process::set_radiation_magic_delta(Ptr<_>, u32)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_radiation_water_delta() {
    Diff::new(entry!(
        0x0052_16f0,
        high_process::set_radiation_water_delta(Ptr<_>, u32)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_head_anims() {
    Diff::new(entry!(
        0x0052_1710,
        high_process::set_head_anims(Ptr<_>, Ptr<_>)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn face_node() {
    Diff::new(entry!(
        0x0052_24a0,
        high_process::face_node(Ptr<_>) -> Ptr<_>
    ))
    .getter(0x248, 4)
    .run()
    .assert_same();
}

#[test]
fn last_idle_played() {
    Diff::new(entry!(
        0x005a_29b0,
        high_process::last_idle_played(Ptr<_>) -> Ptr<_>
    ))
    .getter(0x10c, 4)
    .run()
    .assert_same();
}

#[test]
fn set_number_of_items_activated() {
    Diff::new(entry!(
        0x005a_8060,
        high_process::set_number_of_items_activated(Ptr<_>, i32)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_bs_bound() {
    Diff::new(entry!(
        0x005c_8a30,
        high_process::set_bs_bound(Ptr<_>, Ptr<_>)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn current_ammo() {
    Diff::new(entry!(
        0x005f_7590,
        high_process::current_ammo(Ptr<_>) -> Ptr<_>
    ))
    .getter(0x118, 4)
    .run()
    .assert_same();
}

#[test]
fn set_commanding_actor() {
    Diff::new(entry!(
        0x005f_8bd0,
        high_process::set_commanding_actor(Ptr<_>, Ptr<_>)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn commanding_actor() {
    Diff::new(entry!(
        0x005f_9b50,
        high_process::commanding_actor(Ptr<_>) -> Ptr<_>
    ))
    .getter(0x158, 4)
    .run()
    .assert_same();
}

#[test]
fn current_process_idle() {
    Diff::new(entry!(
        0x0062_14b0,
        high_process::current_process_idle(Ptr<_>) -> Ptr<_>
    ))
    .getter(0x350, 4)
    .run()
    .assert_same();
}

#[test]
fn number_of_items_activated() {
    Diff::new(entry!(
        0x0062_86d0,
        high_process::number_of_items_activated(Ptr<_>) -> i32
    ))
    .getter(0x58, 4)
    .run()
    .assert_same();
}

#[test]
fn script_refraction_power() {
    Diff::new(entry!(
        0x0064_5c40,
        high_process::script_refraction_power(Ptr<_>) -> f32
    ))
    .getter(0x174, 4)
    .run()
    .assert_same();
}

#[test]
fn is_summoned_creature() {
    Diff::new(entry!(
        0x0064_9b80,
        high_process::is_summoned_creature(Ptr<_>) -> u8
    ))
    .getter(0x18b, 1)
    .run()
    .assert_same();
}

#[test]
fn set_idle_done_once() {
    Diff::new(entry!(
        0x0065_46c0,
        high_process::set_idle_done_once(Ptr<_>, u8)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_second_generic_location() {
    Diff::new(entry!(
        0x0067_3400,
        high_process::set_second_generic_location(Ptr<_>, Ptr<_>)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_weapon_enchantment_visuals() {
    Diff::new(entry!(
        0x007a_c9d0,
        high_process::set_weapon_enchantment_visuals(Ptr<_>, Ptr<_>)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn essential_down_timer() {
    Diff::new(entry!(
        0x0081_2870,
        high_process::essential_down_timer(Ptr<_>) -> f32
    ))
    .getter(0xa4, 4)
    .run()
    .assert_same();
}
