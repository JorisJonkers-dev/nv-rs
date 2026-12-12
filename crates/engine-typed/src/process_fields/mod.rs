// SPDX-License-Identifier: GPL-3.0-only
//! The `process_fields` family (`NV_TYPED=process_fields`): the one-field accessors of the actor
//! process classes (`BaseProcess` > `LowProcess` > `MiddleLowProcess` > `MiddleHighProcess` >
//! `HighProcess`, Xbox PDB) that the exe compiled into `highprocess.cpp`, translated in
//! `engine-fallout-ai`'s `highprocess.rs`. Each one reads or writes one field of `this` and calls
//! nothing, so the family is a stage-1 family with no objects of its own.
//!
//! **Native.** The exe's order of work, which is one load or one store. A float field goes through
//! the x87 as the exe moves it (`fld`, then `fstp` or the return in ST0), so a signalling NaN comes out
//! quiet; a field the exe copies as a whole word (the radiation deltas, the iron sights byte with the
//! byte after it) is copied as a word.
//!
//! **Extenders.** No extender hooks or patches these addresses (`engine-core/data/overridable.tsv`),
//! and no caller in this crate reaches them but by address.
//!
//! **Which thread.** Main and the AI threads read and write process fields: [`Threads::Both`].
//!
//! The family is off by default: the fork types these accessors ahead of upstream (the native batch
//! `ai-036`), and a fork family stays off until its gate, so `NV_TYPED=process_fields` turns it on.

use engine_core::ptr::Ptr;
use engine_core::typed::{Family, FamilyId, Threads};
use engine_core::{entry, AbiFn};

pub mod high_process;

/// This family's bit: what each `typed_call!` of it would name (its functions call nothing). Id 42:
/// one no family of the fork or of upstream's open work uses.
pub const FAMILY: FamilyId = FamilyId::new(42);

/// `NV_TYPED=process_fields`.
pub static PROCESS_FIELDS: Family = Family {
    name: "process_fields",
    id: FAMILY,
    past_gate: false,
    threads: Threads::Both,
    stage2: false,
    funcs,
};

/// The family's functions, by exe address.
#[rustfmt::skip]
fn funcs() -> Vec<(u32, AbiFn)> {
    use high_process as h;
    vec![
        entry!(0x0040_7800, h::set_saved_acquire_object(Ptr, Ptr)),
        entry!(0x0050_2c90, h::set_package_evaluate_hour(Ptr, i32)),
        entry!(0x0050_5e50, h::set_last_idle_played(Ptr, Ptr)),
        entry!(0x0050_75f0, h::set_death_time(Ptr, f32)),
        entry!(0x0051_f510, h::dialog_target(Ptr) -> Ptr),
        entry!(0x0051_f530, h::set_dialog_target(Ptr, Ptr)),
        entry!(0x0051_f550, h::head_node(Ptr) -> Ptr),
        entry!(0x0052_1630, h::last_hit_data(Ptr) -> Ptr),
        entry!(0x0052_1650, h::set_iron_sights_word(Ptr, u32)),
        entry!(0x0052_1670, h::set_movement_animations(Ptr, u32)),
        entry!(0x0052_1690, h::set_items_to_equip_or_unequip(Ptr, Ptr)),
        entry!(0x0052_16b0, h::set_radiation_delta(Ptr, u32)),
        entry!(0x0052_16d0, h::set_radiation_magic_delta(Ptr, u32)),
        entry!(0x0052_16f0, h::set_radiation_water_delta(Ptr, u32)),
        entry!(0x0052_1710, h::set_head_anims(Ptr, Ptr)),
        entry!(0x0052_24a0, h::face_node(Ptr) -> Ptr),
        entry!(0x005a_29b0, h::last_idle_played(Ptr) -> Ptr),
        entry!(0x005a_8060, h::set_number_of_items_activated(Ptr, i32)),
        entry!(0x005c_8a30, h::set_bs_bound(Ptr, Ptr)),
        entry!(0x005f_7590, h::current_ammo(Ptr) -> Ptr),
        entry!(0x005f_8bd0, h::set_commanding_actor(Ptr, Ptr)),
        entry!(0x005f_9b50, h::commanding_actor(Ptr) -> Ptr),
        entry!(0x0062_14b0, h::current_process_idle(Ptr) -> Ptr),
        entry!(0x0062_86d0, h::number_of_items_activated(Ptr) -> i32),
        entry!(0x0064_5c40, h::script_refraction_power(Ptr) -> f32),
        entry!(0x0064_9b80, h::is_summoned_creature(Ptr) -> u8),
        entry!(0x0065_46c0, h::set_idle_done_once(Ptr, u8)),
        entry!(0x0067_3400, h::set_second_generic_location(Ptr, Ptr)),
        entry!(0x007a_c9d0, h::set_weapon_enchantment_visuals(Ptr, Ptr)),
        entry!(0x0081_2870, h::essential_down_timer(Ptr) -> f32),
    ]
}
