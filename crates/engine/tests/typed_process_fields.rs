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
use engine_core::abi::Ret;
use engine_core::prelude::*;
use engine_core::typed::diff::{Case, Diff, Input};
use engine_core::typed::leaf::LEAVES;
use engine_typed::ai::AI;
use engine_typed::dispatch::DISPATCH;
use engine_typed::process_fields::{
    ai_task_manager, constructor, high_process, task_queue, PROCESS_FIELDS,
};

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

/// The flag byte's values (`LowProcess`'s +0x30): none, each bit alone, each bit cleared, all.
const FLAGS: &[u32] = &[
    0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0xfe, 0xfd, 0xfb, 0xf7, 0xef, 0xdf, 0xbf, 0x7f, 0xff,
];

/// Where the message queue cases put their virtual call's double.
const QUEUE_CALL: u32 = 0x00ff_0010;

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
    /// A test of `LowProcess`'s flag byte: the byte from [`FLAGS`].
    fn flag_getter(self) -> Diff;
    /// A message queue's try-lock call through vtable `slot`: the lock word from 0, 1 and 2, the
    /// virtual call's answer from 0, 1 and 0x100.
    fn queue(self, slot: u32) -> Diff;
    /// A task data function of the object and a word, in [`task_world`]; `plain` are the callees
    /// the translation reaches with a plain call.
    fn task(self, plain: &'static [u32]) -> Diff;
    /// A task data function of the object alone, in [`task_world`].
    fn task_object(self, plain: &'static [u32]) -> Diff;
    /// A mob message of each [`mob`] kind, with scripts off and on.
    fn task_mob(self) -> Diff;
    /// A flag setter or test with an argument: the byte from [`FLAGS`], then the argument.
    fn flag_setter(self, value: &'static [u32]) -> Diff;
}

impl Shapes for Diff {
    fn task(self, plain: &'static [u32]) -> Diff {
        self.family(&PROCESS_FIELDS)
            .family(&LEAVES)
            .goes_by_address(QUEUE_DOUBLES)
            .translation_calls_plainly(plain)
            .inputs(&[Input::Of(SEEDS), Input::Of(TASK_WORDS)])
            .setup(|e, case: &Case| {
                queue_world(e, 0);
                vec![task_object(e, case.word(0)), case.word(1)]
            })
    }

    fn task_object(self, plain: &'static [u32]) -> Diff {
        self.family(&PROCESS_FIELDS)
            .family(&LEAVES)
            .goes_by_address(QUEUE_DOUBLES)
            .translation_calls_plainly(plain)
            .inputs(&[Input::Of(SEEDS)])
            .setup(|e, case: &Case| {
                queue_world(e, 0);
                vec![task_object(e, case.word(0))]
            })
    }

    fn task_mob(self) -> Diff {
        self.family(&PROCESS_FIELDS)
            .family(&LEAVES)
            .goes_by_address(QUEUE_DOUBLES)
            .inputs(&[Input::Of(&[0, 1, 2, 3, 4]), Input::Of(&[0, 1])])
            .setup(|e, case: &Case| {
                queue_world(e, case.word(1));
                vec![object(e, 1), mob(e, case.word(0))]
            })
    }

    fn queue(self, slot: u32) -> Diff {
        self.family(&PROCESS_FIELDS)
            .family(&DISPATCH)
            .family(&LEAVES)
            .inputs(&[Input::Of(&[0, 1, 2]), Input::Of(&[0, 1, 0x100])])
            .setup(move |e, case: &Case| {
                interlocked(e);
                // The queue's virtual call answers with the word its message holds.
                e.register(QUEUE_CALL, |e, words| Ret {
                    eax: e.mem.u32(words[words.len() - 1]),
                    ..Ret::default()
                });
                let vtable = e.mem.alloc(0x20);
                e.mem.set_u32(vtable + slot, QUEUE_CALL);
                let queue = e.mem.alloc(0x10);
                e.mem.set_u32(queue, vtable);
                e.mem.set_u32(queue + 4, case.word(0));
                let message = e.mem.alloc(4);
                e.mem.set_u32(message, case.word(1));
                vec![queue, message]
            })
    }

    fn flag_getter(self) -> Diff {
        self.family(&PROCESS_FIELDS)
            .family(&AI)
            .translation_calls_plainly(&[0x008d_7e60])
            .inputs(&[Input::Of(SEEDS), Input::Of(FLAGS)])
            .setup(|e, case: &Case| {
                let this = object(e, case.word(0));
                e.mem.set_u8(this + 0x30, case.word(1) as u8);
                vec![this]
            })
    }

    fn flag_setter(self, value: &'static [u32]) -> Diff {
        self.family(&PROCESS_FIELDS)
            .family(&AI)
            .inputs(&[Input::Of(FLAGS), Input::Of(value)])
            .setup(|e, case: &Case| {
                let this = object(e, 1);
                e.mem.set_u8(this + 0x30, case.word(0) as u8);
                vec![this, case.word(1)]
            })
    }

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

#[test]
fn has_flag() {
    Diff::new(entry!(
        0x008d_7e60,
        high_process::has_flag(Ptr<_>, u8) -> bool
    ))
    .flag_setter(FLAGS)
    .run()
    .assert_same();
}

#[test]
fn set_current_action_complete() {
    Diff::new(entry!(
        0x008d_7de0,
        high_process::set_current_action_complete(Ptr<_>, u8)
    ))
    .flag_setter(&[0, 1, 2, 0x100])
    .run()
    .assert_same();
}

#[test]
fn current_action_complete() {
    Diff::new(entry!(
        0x008d_7e40,
        high_process::current_action_complete(Ptr<_>) -> bool
    ))
    .flag_getter()
    .run()
    .assert_same();
}

#[test]
fn is_a_follower() {
    Diff::new(entry!(
        0x008d_7e80,
        high_process::is_a_follower(Ptr<_>) -> bool
    ))
    .flag_getter()
    .run()
    .assert_same();
}

#[test]
fn set_follower() {
    Diff::new(entry!(0x008d_7ea0, high_process::set_follower(Ptr<_>, u8)))
        .flag_setter(&[0, 1, 2, 0x100])
        .run()
        .assert_same();
}

#[test]
fn is_aggressor() {
    Diff::new(entry!(
        0x008d_7ec0,
        high_process::is_aggressor(Ptr<_>) -> bool
    ))
    .flag_getter()
    .run()
    .assert_same();
}

#[test]
fn set_essential_down_timer() {
    Diff::new(entry!(
        0x008d_7f00,
        high_process::set_essential_down_timer(Ptr<_>, f32)
    ))
    .setter(Input::F32)
    .float_sweep(64)
    .run()
    .assert_same();
}

#[test]
fn is_target_activated() {
    Diff::new(entry!(
        0x008d_7fc0,
        high_process::is_target_activated(Ptr<_>) -> bool
    ))
    .flag_getter()
    .run()
    .assert_same();
}

#[test]
fn set_target_activated() {
    Diff::new(entry!(
        0x008d_7fe0,
        high_process::set_target_activated(Ptr<_>, u8)
    ))
    .flag_setter(&[0, 1, 2, 0x100])
    .run()
    .assert_same();
}

#[test]
fn is_package_done_once() {
    Diff::new(entry!(
        0x008d_8000,
        high_process::is_package_done_once(Ptr<_>) -> bool
    ))
    .flag_getter()
    .run()
    .assert_same();
}

#[test]
fn set_package_done_once() {
    Diff::new(entry!(
        0x008d_8020,
        high_process::set_package_done_once(Ptr<_>, u8)
    ))
    .flag_setter(&[0, 1, 2, 0x100])
    .run()
    .assert_same();
}

#[test]
fn set_generic_location() {
    Diff::new(entry!(
        0x008d_8040,
        high_process::set_generic_location(Ptr<_>, Ptr<_>)
    ))
    .flag_setter(&[0, 1, 2, 0x100])
    .run()
    .assert_same();
}

#[test]
fn locked_location() {
    Diff::new(entry!(
        0x008d_8060,
        high_process::locked_location(Ptr<_>) -> bool
    ))
    .flag_getter()
    .run()
    .assert_same();
}

#[test]
fn set_locked_location() {
    Diff::new(entry!(
        0x008d_8080,
        high_process::set_locked_location(Ptr<_>, u8)
    ))
    .flag_setter(&[0, 1, 2, 0x100])
    .run()
    .assert_same();
}

#[test]
fn alert() {
    Diff::new(entry!(0x008d_80a0, high_process::alert(Ptr<_>) -> bool))
        .flag_getter()
        .run()
        .assert_same();
}

#[test]
fn set_alert() {
    Diff::new(entry!(0x008d_80c0, high_process::set_alert(Ptr<_>, u8)))
        .flag_setter(&[0, 1, 2, 0x100])
        .run()
        .assert_same();
}

#[test]
fn active_effect_list() {
    Diff::new(entry!(
        0x008d_8100,
        high_process::active_effect_list(Ptr<_>) -> Ptr<_>
    ))
    .getter(0x1b8, 4)
    .run()
    .assert_same();
}

#[test]
fn current_spell() {
    Diff::new(entry!(
        0x008d_8120,
        high_process::current_spell(Ptr<_>) -> Ptr<_>
    ))
    .getter(0x160, 4)
    .run()
    .assert_same();
}

#[test]
fn set_current_spell() {
    Diff::new(entry!(
        0x008d_8140,
        high_process::set_current_spell(Ptr<_>, Ptr<_>)
    ))
    .flag_setter(&[0, 1, 2, 0x100])
    .run()
    .assert_same();
}

#[test]
fn desired_target() {
    Diff::new(entry!(
        0x008d_8160,
        high_process::desired_target(Ptr<_>) -> Ptr<_>
    ))
    .getter(0x1bc, 4)
    .run()
    .assert_same();
}

#[test]
fn set_desired_target() {
    Diff::new(entry!(
        0x008d_8180,
        high_process::set_desired_target(Ptr<_>, Ptr<_>)
    ))
    .flag_setter(&[0, 1, 2, 0x100])
    .run()
    .assert_same();
}

#[test]
fn should_check_magic_node() {
    Diff::new(entry!(
        0x008d_81a0,
        high_process::should_check_magic_node(Ptr<_>) -> u8
    ))
    .getter(0x168, 1)
    .run()
    .assert_same();
}

#[test]
fn set_should_check_magic_node() {
    Diff::new(entry!(
        0x008d_81c0,
        high_process::set_should_check_magic_node(Ptr<_>, u8)
    ))
    .flag_setter(&[0, 1, 2, 0x100])
    .run()
    .assert_same();
}

#[test]
fn is_current_weapon_thrown() {
    Diff::new(entry!(
        0x008d_8200,
        high_process::is_current_weapon_thrown(Ptr<_>) -> u8
    ))
    .getter(0x126, 1)
    .run()
    .assert_same();
}

#[test]
fn is_current_weapon_grenade() {
    Diff::new(entry!(
        0x008d_8220,
        high_process::is_current_weapon_grenade(Ptr<_>) -> u8
    ))
    .getter(0x124, 1)
    .run()
    .assert_same();
}

#[test]
fn is_heavy_body_armor_worn() {
    Diff::new(entry!(
        0x008d_8270,
        high_process::is_heavy_body_armor_worn(Ptr<_>) -> u8
    ))
    .getter(0x127, 1)
    .run()
    .assert_same();
}

#[test]
fn is_power_armor_helmet_worn() {
    Diff::new(entry!(
        0x008d_82b0,
        high_process::is_power_armor_helmet_worn(Ptr<_>) -> u8
    ))
    .getter(0x129, 1)
    .run()
    .assert_same();
}

#[test]
fn aim_looking() {
    Diff::new(entry!(
        0x008d_8330,
        high_process::aim_looking(Ptr<_>) -> f32
    ))
    .getter(0x1d0, 4)
    .run()
    .assert_same();
}

#[test]
fn set_shots_to_fire() {
    Diff::new(entry!(
        0x008d_8380,
        high_process::set_shots_to_fire(Ptr<_>, u8)
    ))
    .flag_setter(&[0, 1, 2, 0x100])
    .run()
    .assert_same();
}

#[test]
fn shots_to_fire() {
    Diff::new(entry!(
        0x008d_83a0,
        high_process::shots_to_fire(Ptr<_>) -> u8
    ))
    .getter(0x1d8, 1)
    .run()
    .assert_same();
}

/// The game clock's float (`011f1bf0`), which `00435dd0` returns.
const CLOCK: u32 = 0x011f_1bf0;

/// The clock's page mapped, and the clock set to `bits`.
fn set_clock(e: &mut Engine, bits: u32) {
    e.mem.map(CLOCK & !0xfff, 0x1000);
    e.mem.set_u32(CLOCK, bits);
}

/// Doubles of the kernel's interlocked imports: `InterlockedCompareExchange` (`00fdf1bc`),
/// `InterlockedIncrement` (`00fdf1c0`) and `InterlockedDecrement` (`00fdf1c4`), one thread.
fn interlocked(e: &mut Engine) {
    e.register(0x00fd_f1bc, |e, words| {
        let old = e.mem.u32(words[0]);
        if old == words[2] {
            e.mem.set_u32(words[0], words[1]);
        }
        Ret {
            eax: old,
            ..Ret::default()
        }
    });
    e.register(0x00fd_f1c0, |e, words| {
        let new = e.mem.u32(words[0]).wrapping_add(1);
        e.mem.set_u32(words[0], new);
        Ret {
            eax: new,
            ..Ret::default()
        }
    });
    e.register(0x00fd_f1c4, |e, words| {
        let new = e.mem.u32(words[0]).wrapping_sub(1);
        e.mem.set_u32(words[0], new);
        Ret {
            eax: new,
            ..Ret::default()
        }
    });
}

/// The clock and timer floats the combat timer tests draw: zero, small and large times, a
/// negative, infinity and the NaNs.
const TIMES: &[u32] = &[
    0,
    0x3f80_0000,
    0x4120_0000,
    0x4479_8000,
    0xc120_0000,
    0x7f80_0000,
    0x7fc0_0000,
    0x7fa0_0000,
];

#[test]
fn set_item_being_used() {
    Diff::new(entry!(
        0x008d_7dc0,
        high_process::set_item_being_used(Ptr<_>, Ptr<_>)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_combat_delay_timer() {
    Diff::new(entry!(
        0x008d_7f20,
        high_process::set_combat_delay_timer(Ptr<_>, f32)
    ))
    .family(&PROCESS_FIELDS)
    .translation_calls_plainly(&[0x008d_7f40])
    .inputs(&[Input::Of(TIMES), Input::F32])
    .setup(|e, case: &Case| {
        set_clock(e, case.word(0));
        vec![object(e, 1), case.f32(1).to_bits()]
    })
    .float_sweep(64)
    .run()
    .assert_same();
}

#[test]
fn start_combat_timer() {
    Diff::new(entry!(
        0x008d_7f40,
        high_process::start_combat_timer(Ptr<_>, f32)
    ))
    .inputs(&[Input::Of(TIMES), Input::F32])
    .setup(|e, case: &Case| {
        set_clock(e, case.word(0));
        vec![object(e, 1), case.f32(1).to_bits()]
    })
    .float_sweep(64)
    .run()
    .assert_same();
}

#[test]
fn check_combat_delay_timer() {
    Diff::new(entry!(
        0x008d_7f60,
        high_process::check_combat_delay_timer(Ptr<_>) -> bool
    ))
    .family(&PROCESS_FIELDS)
    .translation_calls_plainly(&[0x008d_7f80])
    .inputs(&[Input::Of(TIMES), Input::Of(TIMES), Input::Of(TIMES)])
    .setup(|e, case: &Case| {
        set_clock(e, case.word(0));
        let this = object(e, 1);
        e.mem.set_u32(this + 0x38, case.word(1));
        e.mem.set_u32(this + 0x3c, case.word(2));
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn combat_timer_ran_out() {
    Diff::new(entry!(
        0x008d_7f80,
        high_process::combat_timer_ran_out(Ptr<_>) -> bool
    ))
    .inputs(&[Input::Of(TIMES), Input::Of(TIMES), Input::Of(TIMES)])
    .setup(|e, case: &Case| {
        set_clock(e, case.word(0));
        let timer = object(e, 1);
        e.mem.set_u32(timer, case.word(1));
        e.mem.set_u32(timer + 4, case.word(2));
        vec![timer]
    })
    .run()
    .assert_same();
}

#[test]
fn is_current_weapon_grenade_or_mine() {
    Diff::new(entry!(
        0x008d_8240,
        high_process::is_current_weapon_grenade_or_mine(Ptr<_>) -> u8
    ))
    .inputs(&[Input::Of(FLAGS), Input::Of(FLAGS), Input::Of(FLAGS)])
    .setup(|e, case: &Case| {
        let this = object(e, 1);
        for (field, word) in (0x124..0x127).zip(case.words()) {
            e.mem.set_u8(this + field, word as u8);
        }
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn add_gun_drift() {
    Diff::new(entry!(
        0x008d_8350,
        high_process::add_gun_drift(Ptr<_>, f32)
    ))
    .inputs(&[Input::Of(TIMES), Input::F32])
    .setup(|e, case: &Case| {
        // The double pi / 180 (`01023128`) the image holds.
        e.mem.map(0x0102_3000, 0x1000);
        e.mem.set_u32(0x0102_3128, 0xa252_9d39);
        e.mem.set_u32(0x0102_312c, 0x3f91_df46);
        let this = object(e, 1);
        e.mem.set_u32(this + 0x1d0, case.word(0));
        vec![this, case.f32(1).to_bits()]
    })
    .float_sweep(64)
    .run()
    .assert_same();
}

#[test]
fn set_run_once_procedure_index() {
    Diff::new(entry!(
        0x008d_8400,
        high_process::set_run_once_procedure_index(Ptr<_>, u32)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn add_to_run_once_procedure_index() {
    Diff::new(entry!(
        0x008d_8440,
        high_process::add_to_run_once_procedure_index(Ptr<_>, u32)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn run_once_package_instance_data() {
    Diff::new(entry!(
        0x008d_8460,
        high_process::run_once_package_instance_data(Ptr<_>) -> Ptr<_>
    ))
    .family(&LEAVES)
    .getter(0xe8, 4)
    .run()
    .assert_same();
}

#[test]
fn set_char_controller() {
    Diff::new(entry!(
        0x008d_84a0,
        high_process::set_char_controller(Ptr<_>, Ptr<_>)
    ))
    .family(&PROCESS_FIELDS)
    .family(&AI)
    .family(&DISPATCH)
    .inputs(&[
        Input::Of(&[0, 1, 2]),
        Input::Of(&[0, 1, 2]),
        Input::Of(&[2, 7]),
    ])
    .setup(|e, case: &Case| {
        interlocked(e);
        // Two referenced objects with a count that no release takes to zero; 0 is null.
        let objects = [0, e.mem.alloc(8), e.mem.alloc(8)];
        for &object in &objects[1..] {
            e.mem.set_u32(object + 4, case.word(2));
        }
        let this = object(e, 1);
        e.mem.set_u32(this + 0x138, objects[case.word(0) as usize]);
        vec![this, objects[case.word(1) as usize]]
    })
    .run()
    .assert_same();
}

#[test]
fn set_acquire_object() {
    Diff::new(entry!(
        0x008d_8500,
        high_process::set_acquire_object(Ptr<_>, Ptr<_>)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_knock_state() {
    Diff::new(entry!(
        0x008d_8560,
        high_process::set_knock_state(Ptr<_>, u8)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn current_package_spell() {
    Diff::new(entry!(
        0x008d_8580,
        high_process::current_package_spell(Ptr<_>) -> Ptr<_>
    ))
    .getter(0x164, 4)
    .run()
    .assert_same();
}

#[test]
fn set_current_package_spell() {
    Diff::new(entry!(
        0x008d_85a0,
        high_process::set_current_package_spell(Ptr<_>, Ptr<_>)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_last_bound_weapon() {
    Diff::new(entry!(
        0x008d_85c0,
        high_process::set_last_bound_weapon(Ptr<_>, Ptr<_>)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn should_refresh_magic_shader_effects() {
    Diff::new(entry!(
        0x008d_8600,
        high_process::should_refresh_magic_shader_effects(Ptr<_>) -> u8
    ))
    .getter(0x17c, 1)
    .run()
    .assert_same();
}

#[test]
fn set_alpha_mult() {
    Diff::new(entry!(
        0x008d_8620,
        high_process::set_alpha_mult(Ptr<_>, f32)
    ))
    .setter(Input::F32)
    .float_sweep(64)
    .run()
    .assert_same();
}

#[test]
fn set_script_refraction_power() {
    Diff::new(entry!(
        0x008d_8640,
        high_process::set_script_refraction_power(Ptr<_>, f32)
    ))
    .setter(Input::F32)
    .float_sweep(64)
    .run()
    .assert_same();
}

#[test]
fn idle_done_once() {
    Diff::new(entry!(
        0x008d_8660,
        high_process::idle_done_once(Ptr<_>) -> u8
    ))
    .getter(0xe0, 1)
    .run()
    .assert_same();
}

#[test]
fn clear_face_animation_data() {
    Diff::new(entry!(
        0x008d_8680,
        high_process::clear_face_animation_data(Ptr<_>)
    ))
    .getter(0x178, 4)
    .run()
    .assert_same();
}

#[test]
fn set_refresh_flare_flags() {
    Diff::new(entry!(
        0x008d_86a0,
        high_process::set_refresh_flare_flags(Ptr<_>)
    ))
    .getter(0x180, 1)
    .run()
    .assert_same();
}

#[test]
fn pickpocketed() {
    Diff::new(entry!(
        0x008d_86c0,
        high_process::pickpocketed(Ptr<_>) -> u8
    ))
    .getter(0x188, 1)
    .run()
    .assert_same();
}

#[test]
fn set_pickpocketed() {
    Diff::new(entry!(
        0x008d_86e0,
        high_process::set_pickpocketed(Ptr<_>, u8)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn set_force_next_update() {
    Diff::new(entry!(
        0x008d_8700,
        high_process::set_force_next_update(Ptr<_>, u8)
    ))
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn actor_pathing_queue_try_push() {
    Diff::new(entry!(
        0x006e_c0d0,
        high_process::actor_pathing_queue_try_push(Ptr<_>, Ptr<_>) -> bool
    ))
    .queue(0x14)
    .run()
    .assert_same();
}

#[test]
fn actor_pathing_queue_try_pop() {
    Diff::new(entry!(
        0x006e_c390,
        high_process::actor_pathing_queue_try_pop(Ptr<_>, Ptr<_>) -> bool
    ))
    .queue(0x18)
    .run()
    .assert_same();
}

/// Doubles of the save and load buffers' calls and of the form lookups the detection functions
/// make, so their cases need no save file and no form map:
/// - the byte writer, the time stamp's save and load, the base parts' save and load and
///   `save_form_id` only return;
/// - the byte reader fills its destination with `0xa5` bytes, the form ID readers give
///   `0x0001_2340`;
/// - `form_by_id` answers a form ID with `0x1000_0000 + id`, and the cast keeps an even form and
///   answers null for an odd one;
/// - `first_float` reads the float at its argument, `set_targeted` only returns;
/// - the buffer's virtual slot 0 (the save version) answers the word at the buffer's +4.
fn save_doubles(e: &mut Engine) {
    fn nothing(_: &mut Engine, _: &[u32]) -> Ret {
        Ret::default()
    }
    for callee in [
        0x0086_5e50,
        0x009a_5f90,
        0x009a_5ff0,
        0x006d_c890,
        0x006d_c910,
        0x0086_5df0,
        0x0056_4db0,
    ] {
        e.register(callee, nothing);
    }
    e.register(0x0086_4980, |e, words| {
        for i in 0..words[2] {
            e.mem.set_u8(words[1] + i, 0xa5);
        }
        Ret::default()
    });
    e.register(0x0086_48e0, |e, words| {
        e.mem.set_u32(words[1], 0x0001_2340);
        Ret::default()
    });
    e.register(0x0086_48a0, |_, _| Ret {
        eax: 0x0001_2340,
        ..Ret::default()
    });
    e.register(0x0048_39c0, |_, words| Ret {
        eax: 0x1000_0000 + words[0],
        ..Ret::default()
    });
    e.register(0x00ec_43fb, |_, words| Ret {
        eax: if words[0] & 1 == 0 { words[0] } else { 0 },
        ..Ret::default()
    });
    e.register(0x006a_7f50, |e, words| Ret {
        st0: f64::from(e.mem.f32(words[0])),
        ..Ret::default()
    });
    e.register(SAVE_VERSION, |e, words| Ret {
        eax: e.mem.u32(words[0] + 4),
        ..Ret::default()
    });
}

/// Where the cases put the save buffer's version double.
const SAVE_VERSION: u32 = 0x00ff_0020;

/// The functions the detection cases reach through `typed_call!` that run as doubles.
const DETECTION_DOUBLES: &[u32] = &[
    0x0086_5df0,
    0x0048_39c0,
    0x00ec_43fb,
    0x0056_4db0,
    0x006a_7f50,
];

/// A save buffer whose version (its virtual slot 0) is `version`.
fn buffer(e: &mut Engine, version: u32) -> u32 {
    let vtable = e.mem.alloc(4);
    e.mem.set_u32(vtable, SAVE_VERSION);
    let buffer = e.mem.alloc(8);
    e.mem.set_u32(buffer, vtable);
    e.mem.set_u32(buffer + 4, version);
    buffer
}

#[test]
fn assign_detection_state() {
    Diff::new(entry!(
        0x008d_6fc0,
        high_process::assign_detection_state(Ptr<_>, Ptr<_>)
    ))
    .goes_by_address(DETECTION_DOUBLES)
    .inputs(&[Input::Of(SEEDS), Input::Of(TIMES)])
    .setup(|e, case: &Case| {
        save_doubles(e);
        // `FLT_MAX`, the float at `01087820`.
        e.mem.map(0x0108_7000, 0x1000);
        e.mem.set_u32(0x0108_7820, 0x7f7f_ffff);
        let source = object(e, case.word(0));
        e.mem.set_u32(source + 0x18, case.word(1));
        vec![object(e, 1), source]
    })
    .run()
    .assert_same();
}

#[test]
fn save_detection_state() {
    Diff::new(entry!(
        0x008d_7070,
        high_process::save_detection_state(Ptr<_>, Ptr<_>)
    ))
    .goes_by_address(DETECTION_DOUBLES)
    .inputs(&[Input::Of(SEEDS)])
    .setup(|e, case: &Case| {
        save_doubles(e);
        vec![object(e, case.word(0)), buffer(e, 8)]
    })
    .run()
    .assert_same();
}

#[test]
fn load_detection_state() {
    Diff::new(entry!(
        0x008d_7140,
        high_process::load_detection_state(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[Input::Of(SEEDS), Input::Of(&[0, 7, 8, 9, 0x108])])
    .setup(|e, case: &Case| {
        save_doubles(e);
        vec![object(e, case.word(0)), buffer(e, case.word(1))]
    })
    .run()
    .assert_same();
}

#[test]
fn resolve_detection_actor() {
    Diff::new(entry!(
        0x008d_7220,
        high_process::resolve_detection_actor(Ptr<_>)
    ))
    .goes_by_address(DETECTION_DOUBLES)
    .inputs(&[Input::Of(&[0, 1, 2, 0x0001_2340])])
    .setup(|e, case: &Case| {
        save_doubles(e);
        let this = object(e, 1);
        e.mem.set_u32(this, case.word(0));
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn save_detection_event() {
    Diff::new(entry!(
        0x008d_7270,
        high_process::save_detection_event(Ptr<_>, Ptr<_>)
    ))
    .goes_by_address(DETECTION_DOUBLES)
    .inputs(&[Input::Of(SEEDS)])
    .setup(|e, case: &Case| {
        save_doubles(e);
        vec![object(e, case.word(0)), buffer(e, 8)]
    })
    .run()
    .assert_same();
}

#[test]
fn load_detection_event() {
    Diff::new(entry!(
        0x008d_72e0,
        high_process::load_detection_event(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[Input::Of(SEEDS)])
    .setup(|e, case: &Case| {
        save_doubles(e);
        vec![object(e, case.word(0)), buffer(e, 8)]
    })
    .run()
    .assert_same();
}

#[test]
fn resolve_detection_event_reference() {
    Diff::new(entry!(
        0x008d_7340,
        high_process::resolve_detection_event_reference(Ptr<_>)
    ))
    .goes_by_address(DETECTION_DOUBLES)
    .inputs(&[Input::Of(&[0, 1, 2, 0x0001_2340])])
    .setup(|e, case: &Case| {
        save_doubles(e);
        let this = object(e, 1);
        e.mem.set_u32(this + 0x18, case.word(0));
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn save_detection_object() {
    Diff::new(entry!(
        0x008d_73b0,
        high_process::save_detection_object(Ptr<_>, Ptr<_>)
    ))
    .goes_by_address(DETECTION_DOUBLES)
    .inputs(&[Input::Of(SEEDS)])
    .setup(|e, case: &Case| {
        save_doubles(e);
        vec![object(e, case.word(0)), buffer(e, 8)]
    })
    .run()
    .assert_same();
}

#[test]
fn load_detection_object() {
    Diff::new(entry!(
        0x008d_7420,
        high_process::load_detection_object(Ptr<_>, Ptr<_>)
    ))
    .goes_by_address(DETECTION_DOUBLES)
    .inputs(&[Input::Of(SEEDS)])
    .setup(|e, case: &Case| {
        save_doubles(e);
        vec![object(e, case.word(0)), buffer(e, 8)]
    })
    .run()
    .assert_same();
}

#[test]
fn resolve_detection_object_reference() {
    Diff::new(entry!(
        0x008d_74a0,
        high_process::resolve_detection_object_reference(Ptr<_>)
    ))
    .goes_by_address(DETECTION_DOUBLES)
    .inputs(&[Input::Of(&[0, 1, 2, 0x0001_2340])])
    .setup(|e, case: &Case| {
        save_doubles(e);
        let this = object(e, 1);
        e.mem.set_u32(this + 0x30, case.word(0));
        vec![this]
    })
    .run()
    .assert_same();
}

/// The typed functions outside this family that the task data cases reach, which run as doubles
/// here: the locks' enter and leave, `operator delete`, the tasklet base's constructor, the
/// player's auto-aim update, the float at +0xc, the removal of excess dead, a reference's script
/// and the clear of the byte `011e01dd`.
const TASK_DOUBLES: &[u32] = &[
    0x008c_8bd0,
    0x0045_38a0,
    0x0045_38c0,
    0x0040_1030,
    0x006c_7850,
    0x0096_4260,
    0x0084_d030,
    0x0097_7130,
    0x0056_5870,
];

/// The word the double of `Script::GetProcessScripts` answers.
const SCRIPTS_ON: u32 = 0x011e_0ff0;
/// The doubles of a mob's virtual `IsActor` (it answers the mob's byte at +4) and of its update
/// steps.
const MOB_IS_ACTOR: u32 = 0x00ff_0100;
const MOB_STEP: u32 = 0x00ff_0104;

/// The task data cases' world: doubles of every callee (the typed ones in [`TASK_DOUBLES`], the
/// message queue, the tasklet base's destructor, `GetProcessScripts` and the mob check
/// `00574900`, which answers bit 0 of the mob's byte at +8), the player character and the pages
/// of the globals they write.
fn task_world(e: &mut Engine, scripts_on: u32) {
    fn nothing(_: &mut Engine, _: &[u32]) -> Ret {
        Ret::default()
    }
    for callee in TASK_DOUBLES.iter().chain(&[0x00b0_0ec0, MOB_STEP]) {
        e.register(*callee, nothing);
    }
    e.register(0x006c_7850, |_, words| Ret {
        eax: words[0],
        ..Ret::default()
    });
    e.register(0x0084_d030, |_, _| Ret {
        st0: 2.5,
        ..Ret::default()
    });
    e.register(0x0056_5870, |_, _| Ret {
        eax: 1,
        ..Ret::default()
    });
    e.register(0x005a_c740, |e, _| Ret {
        eax: e.mem.u32(SCRIPTS_ON),
        ..Ret::default()
    });
    e.register(0x0057_4900, |e, words| Ret {
        eax: u32::from(e.mem.u8(words[0] + 8) & 1),
        ..Ret::default()
    });
    e.register(MOB_IS_ACTOR, |e, words| Ret {
        eax: u32::from(e.mem.u8(words[0] + 4)),
        ..Ret::default()
    });
    e.mem.map(0x011d_e000, 0x1000);
    e.mem.map(0x011e_0000, 0x1000);
    // The common message queue's vtable slot `TryPop` (+0x18 of `01085844`): this family's
    // `008ca620`, which the queue's destructor reaches through the try-lock.
    e.mem.map(0x0108_5000, 0x1000);
    e.mem.set_u32(0x0108_5844 + 0x18, 0x008c_a620);
    let player = object(e, 2);
    e.mem.set_u32(0x011d_ea3c, player);
    e.mem.set_u32(SCRIPTS_ON, scripts_on);
}

/// A task data object from `seed` whose message queue (+0x1c) is unlocked (+0x20) and empty
/// (+0x28), so its destructor's pops end at once.
fn task_object(e: &mut Engine, seed: u32) -> u32 {
    let this = object(e, seed);
    e.mem.set_u32(this + 0x20, 0);
    e.mem.set_u32(this + 0x28, 0);
    this
}

/// A mob of one `kind`: 0 null, 1 an actor flagged `bProcessMe`, 2 an actor that isn't, 3 a mob
/// that is no actor and animates, 4 one that doesn't.
fn mob(e: &mut Engine, kind: u32) -> u32 {
    if kind == 0 {
        return 0;
    }
    let vtable = e.mem.alloc(0x400);
    e.mem.set_u32(vtable + 0x100, MOB_IS_ACTOR);
    e.mem.set_u32(vtable + 0x268, MOB_STEP);
    e.mem.set_u32(vtable + 0x2f8, MOB_STEP);
    let mob = object(e, kind);
    e.mem.set_u32(mob, vtable);
    e.mem.set_u8(mob + 4, u8::from(kind <= 2));
    e.mem.set_u8(mob + 8, u8::from(kind == 3));
    e.mem.set_u8(mob + 0xbc, u8::from(kind == 1));
    mob
}

/// The tasklet's word cases: a word argument (a shared object, flags, a count or an end type).
const TASK_WORDS: &[u32] = &[0, 1, 2, 3, 0x1234];

/// A Diff of a task data, queue or thread function: every function of this family a translation
/// reaches with a plain call ([`QUEUE_PLAIN`]) listed, but for the function under test.
trait QueuePlain {
    /// The family's plainly called functions ([`QUEUE_PLAIN`]) but `addr`, the function under test.
    fn queue_plain(self, addr: u32) -> Diff;
}

impl QueuePlain for Diff {
    fn queue_plain(self, addr: u32) -> Diff {
        let plain: Vec<u32> = QUEUE_PLAIN
            .iter()
            .copied()
            .filter(|callee| *callee != addr)
            .collect();
        self.translation_calls_plainly(&plain)
    }
}

#[test]
fn end_message() {
    Diff::new(entry!(
        0x008c_8190,
        ai_task_manager::end_message(Ptr<_>) -> Ptr<_>
    ))
    .queue_plain(0x008c_8190)
    .task_object(&[])
    .run()
    .assert_same();
}

#[test]
fn mobile_object_tasklet_data_new() {
    Diff::new(entry!(
        0x008c_82e0,
        ai_task_manager::mobile_object_tasklet_data_new(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_82e0)
    .task(&[])
    .run()
    .assert_same();
}

#[test]
fn mobile_object_tasklet_data_delete() {
    Diff::new(entry!(
        0x008c_8370,
        ai_task_manager::mobile_object_tasklet_data_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_8370)
    .task(&[0x008c_83a0])
    .run()
    .assert_same();
}

#[test]
fn drop_tasklet() {
    Diff::new(entry!(0x008c_83a0, ai_task_manager::drop_tasklet(Ptr<_>)))
        .queue_plain(0x008c_83a0)
        .task_object(&[])
        .run()
        .assert_same();
}

#[test]
fn detection_task_data_new() {
    Diff::new(entry!(
        0x008c_82a0,
        ai_task_manager::detection_task_data_new(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_82a0)
    .task(&[0x008c_82e0])
    .run()
    .assert_same();
}

#[test]
fn detection_task_data_delete() {
    Diff::new(entry!(
        0x008c_8400,
        ai_task_manager::detection_task_data_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_8400)
    .task(&[0x008c_8430, 0x008c_83a0])
    .run()
    .assert_same();
}

#[test]
fn drop_detection_task_data() {
    Diff::new(entry!(
        0x008c_8430,
        ai_task_manager::drop_detection_task_data(Ptr<_>)
    ))
    .queue_plain(0x008c_8430)
    .task_object(&[0x008c_83a0])
    .run()
    .assert_same();
}

#[test]
fn detection_task_data_count() {
    Diff::new(entry!(
        0x008c_8450,
        ai_task_manager::detection_task_data_count(Ptr<_>, u32)
    ))
    .queue_plain(0x008c_8450)
    .task(&[])
    .run()
    .assert_same();
}

#[test]
fn detection_task_data_end() {
    Diff::new(entry!(
        0x008c_8490,
        ai_task_manager::detection_task_data_end(Ptr<_>, u32)
    ))
    .queue_plain(0x008c_8490)
    .task(&[])
    .run()
    .assert_same();
}

#[test]
fn animation_task_data_new() {
    Diff::new(entry!(
        0x008c_8830,
        ai_task_manager::animation_task_data_new(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_8830)
    .task(&[0x008c_82e0])
    .run()
    .assert_same();
}

#[test]
fn animation_task_data_delete() {
    Diff::new(entry!(
        0x008c_8860,
        ai_task_manager::animation_task_data_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_8860)
    .task(&[0x008c_8890, 0x008c_83a0])
    .run()
    .assert_same();
}

#[test]
fn drop_animation_task_data() {
    Diff::new(entry!(
        0x008c_8890,
        ai_task_manager::drop_animation_task_data(Ptr<_>)
    ))
    .queue_plain(0x008c_8890)
    .task_object(&[0x008c_83a0])
    .run()
    .assert_same();
}

#[test]
fn animation_task_data_count() {
    Diff::new(entry!(
        0x008c_88b0,
        ai_task_manager::animation_task_data_count(Ptr<_>, u32)
    ))
    .queue_plain(0x008c_88b0)
    .task(&[])
    .run()
    .assert_same();
}

#[test]
fn animation_task_data_end() {
    Diff::new(entry!(
        0x008c_88e0,
        ai_task_manager::animation_task_data_end(Ptr<_>, u32)
    ))
    .queue_plain(0x008c_88e0)
    .task(&[])
    .run()
    .assert_same();
}

#[test]
fn animation_task_data_mob() {
    Diff::new(entry!(
        0x008c_8910,
        ai_task_manager::animation_task_data_mob(Ptr<_>, Ptr<_>)
    ))
    .queue_plain(0x008c_8910)
    .task_mob()
    .run()
    .assert_same();
}

#[test]
fn actor_update_task_data_new() {
    Diff::new(entry!(
        0x008c_89a0,
        ai_task_manager::actor_update_task_data_new(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_89a0)
    .task(&[0x008c_82e0])
    .run()
    .assert_same();
}

#[test]
fn actor_update_task_data_delete() {
    Diff::new(entry!(
        0x008c_89d0,
        ai_task_manager::actor_update_task_data_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_89d0)
    .task(&[0x008c_8a00, 0x008c_83a0])
    .run()
    .assert_same();
}

#[test]
fn drop_actor_update_task_data() {
    Diff::new(entry!(
        0x008c_8a00,
        ai_task_manager::drop_actor_update_task_data(Ptr<_>)
    ))
    .queue_plain(0x008c_8a00)
    .task_object(&[0x008c_83a0])
    .run()
    .assert_same();
}

#[test]
fn actor_update_task_data_count() {
    Diff::new(entry!(
        0x008c_8a20,
        ai_task_manager::actor_update_task_data_count(Ptr<_>, u32)
    ))
    .queue_plain(0x008c_8a20)
    .task(&[])
    .run()
    .assert_same();
}

#[test]
fn actor_update_task_data_end() {
    Diff::new(entry!(
        0x008c_8a50,
        ai_task_manager::actor_update_task_data_end(Ptr<_>, u32)
    ))
    .queue_plain(0x008c_8a50)
    .task(&[])
    .run()
    .assert_same();
}

#[test]
fn actor_update_task_data_mob() {
    Diff::new(entry!(
        0x008c_8a70,
        ai_task_manager::actor_update_task_data_mob(Ptr<_>, Ptr<_>)
    ))
    .queue_plain(0x008c_8a70)
    .task_mob()
    .run()
    .assert_same();
}

#[test]
fn package_update_task_data_new() {
    Diff::new(entry!(
        0x008c_8ae0,
        ai_task_manager::package_update_task_data_new(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_8ae0)
    .task(&[0x008c_82e0])
    .run()
    .assert_same();
}

#[test]
fn package_update_task_data_delete() {
    Diff::new(entry!(
        0x008c_8b20,
        ai_task_manager::package_update_task_data_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_8b20)
    .task(&[0x008c_8b50, 0x008c_83a0])
    .run()
    .assert_same();
}

#[test]
fn drop_package_update_task_data() {
    Diff::new(entry!(
        0x008c_8b50,
        ai_task_manager::drop_package_update_task_data(Ptr<_>)
    ))
    .queue_plain(0x008c_8b50)
    .task_object(&[0x008c_83a0])
    .run()
    .assert_same();
}

#[test]
fn package_update_task_data_count() {
    Diff::new(entry!(
        0x008c_8b70,
        ai_task_manager::package_update_task_data_count(Ptr<_>, u32)
    ))
    .queue_plain(0x008c_8b70)
    .task(&[0x008c_8bb0])
    .run()
    .assert_same();
}

#[test]
fn set_byte_5f8() {
    Diff::new(entry!(
        0x008c_8bb0,
        ai_task_manager::set_byte_5f8(Ptr<_>, u8)
    ))
    .queue_plain(0x008c_8bb0)
    .setter(Input::Of(VALUES))
    .run()
    .assert_same();
}

#[test]
fn package_update_task_data_end() {
    Diff::new(entry!(
        0x008c_8ff0,
        ai_task_manager::package_update_task_data_end(Ptr<_>, u32)
    ))
    .queue_plain(0x008c_8ff0)
    .task(&[])
    .run()
    .assert_same();
}

#[test]
fn actors_script_task_data_new() {
    Diff::new(entry!(
        0x008c_9020,
        ai_task_manager::actors_script_task_data_new(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_9020)
    .task(&[0x008c_82e0])
    .run()
    .assert_same();
}

#[test]
fn actors_script_task_data_delete() {
    Diff::new(entry!(
        0x008c_9050,
        ai_task_manager::actors_script_task_data_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_9050)
    .task(&[0x008c_9080, 0x008c_83a0])
    .run()
    .assert_same();
}

#[test]
fn drop_actors_script_task_data() {
    Diff::new(entry!(
        0x008c_9080,
        ai_task_manager::drop_actors_script_task_data(Ptr<_>)
    ))
    .queue_plain(0x008c_9080)
    .task_object(&[0x008c_83a0])
    .run()
    .assert_same();
}

#[test]
fn actors_script_task_data_count() {
    Diff::new(entry!(
        0x008c_90a0,
        ai_task_manager::actors_script_task_data_count(Ptr<_>, u32)
    ))
    .queue_plain(0x008c_90a0)
    .task(&[])
    .run()
    .assert_same();
}

#[test]
fn actors_script_task_data_end() {
    Diff::new(entry!(
        0x008c_90e0,
        ai_task_manager::actors_script_task_data_end(Ptr<_>, u32)
    ))
    .queue_plain(0x008c_90e0)
    .task(&[])
    .run()
    .assert_same();
}

#[test]
fn actors_script_task_data_mob() {
    Diff::new(entry!(
        0x008c_9110,
        ai_task_manager::actors_script_task_data_mob(Ptr<_>, Ptr<_>)
    ))
    .queue_plain(0x008c_9110)
    .task_mob()
    .run()
    .assert_same();
}

#[test]
fn movement_task_data_new() {
    Diff::new(entry!(
        0x008c_9170,
        ai_task_manager::movement_task_data_new(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_9170)
    .task(&[0x008c_82e0])
    .run()
    .assert_same();
}

#[test]
fn movement_task_data_delete() {
    Diff::new(entry!(
        0x008c_91a0,
        ai_task_manager::movement_task_data_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_91a0)
    .task(&[0x008c_91d0, 0x008c_83a0])
    .run()
    .assert_same();
}

#[test]
fn drop_movement_task_data() {
    Diff::new(entry!(
        0x008c_91d0,
        ai_task_manager::drop_movement_task_data(Ptr<_>)
    ))
    .queue_plain(0x008c_91d0)
    .task_object(&[0x008c_83a0])
    .run()
    .assert_same();
}

#[test]
fn movement_task_data_count() {
    Diff::new(entry!(
        0x008c_91f0,
        ai_task_manager::movement_task_data_count(Ptr<_>, u32)
    ))
    .queue_plain(0x008c_91f0)
    .task(&[])
    .run()
    .assert_same();
}

#[test]
fn movement_task_data_end() {
    Diff::new(entry!(
        0x008c_9300,
        ai_task_manager::movement_task_data_end(Ptr<_>, u32)
    ))
    .queue_plain(0x008c_9300)
    .task(&[])
    .run()
    .assert_same();
}

/// The typed functions outside this family `HighProcess`'s constructor reaches, which run as
/// doubles here: `NiPointer`'s constructor and assignment, the path holder's constructor,
/// `operator new` and the float setting's reader.
const CONSTRUCTOR_DOUBLES: &[u32] = &[
    0x0063_3c90,
    0x0066_b0d0,
    0x006e_bf60,
    0x0040_1000,
    0x0040_3e20,
];

/// The word that makes the double of `operator new` fail (nonzero) or allocate.
const NEW_FAILS: u32 = 0x011e_0ff4;

/// The constructor's world: the doubles (each callee that takes an object marks it, so a call
/// on the wrong field or in the wrong order shows in memory), the game settings and globals it
/// reads, the detection counter at `counter` and `operator new` failing for `fails`.
fn constructor_world(e: &mut Engine, counter: u32, fails: u32) {
    fn nothing(_: &mut Engine, _: &[u32]) -> Ret {
        Ret::default()
    }
    /// Marks the object (its first word plus 0x100) and returns it.
    fn mark(e: &mut Engine, words: &[u32]) -> Ret {
        let value = e.mem.u32(words[0]).wrapping_add(0x100);
        e.mem.set_u32(words[0], value);
        Ret {
            eax: words[0],
            ..Ret::default()
        }
    }
    for callee in [0x0091_3fe0, 0x00ec_782f] {
        e.register(callee, nothing);
    }
    for callee in [
        0x0096_a2d0,
        0x0063_3c90,
        0x0066_b0d0,
        0x006e_bf60,
        0x0044_b070,
    ] {
        e.register(callee, mark);
    }
    // The setter of the word at +0x28 stores its argument plus 7.
    e.register(0x0061_cc40, |e, words| {
        e.mem.set_u32(words[0] + 0x28, words[1].wrapping_add(7));
        Ret::default()
    });
    e.register(0x0040_1000, |e, words| Ret {
        eax: if e.mem.u32(NEW_FAILS) != 0 {
            0
        } else {
            e.mem.alloc(words[0])
        },
        ..Ret::default()
    });
    e.register(0x0040_3e20, |_, words| Ret {
        eax: words[0] + 4,
        ..Ret::default()
    });
    // GetRandomBetween: the low bound plus twice the high one, so swapped bounds show.
    e.register(0x0064_65f0, |_, words| Ret {
        st0: f64::from(f32::from_bits(words[0])) + 2.0 * f64::from(f32::from_bits(words[1])),
        ..Ret::default()
    });
    for page in [
        0x0101_2000,
        0x0101_7000,
        0x011c_d000,
        0x011e_0000,
        0x011f_4000,
    ] {
        e.mem.map(page, 0x1000);
    }
    for (setting, value) in [
        (0x011c_d008u32, 1.5f32),
        (0x011c_d18c, 4.0),
        (0x011c_d328, 0.25),
        (0x011c_d038, 8.0),
        (0x011c_dcd8, 3.0),
    ] {
        e.mem.set_f32(setting + 4, value);
    }
    e.mem.set_f32(0x0101_7868, 6.5);
    e.mem.set_f32(0x0101_2054, 0.75);
    for (i, word) in [0x1111_1111u32, 0x2222_2222, 0x3333_3333]
        .iter()
        .enumerate()
    {
        e.mem.set_u32(0x011f_426c + 4 * i as u32, *word);
    }
    e.mem.set_u32(0x011e_01e0, counter);
    e.mem.set_u32(NEW_FAILS, fails);
}

#[test]
fn high_process_new() {
    Diff::new(entry!(
        0x008d_7510,
        constructor::high_process_new(Ptr<_>) -> Ptr<_>
    ))
    .queue_plain(0x008d_7510)
    .family(&PROCESS_FIELDS)
    .family(&LEAVES)
    .goes_by_address(CONSTRUCTOR_DOUBLES)
    .inputs(&[
        Input::Of(SEEDS),
        Input::Of(&[0, 11, 12, 0xffff_ffff]),
        Input::Of(&[0, 1]),
    ])
    .setup(|e, case: &Case| {
        constructor_world(e, case.word(1), case.word(2));
        let this = e.mem.alloc(0x480);
        let filler = object(e, case.word(0));
        for i in 0..0x480 / 4 {
            let value = e.mem.u32(filler + 4 * (i % (OBJECT / 4)));
            e.mem.set_u32(this + 4 * i, value);
        }
        vec![this]
    })
    .run()
    .assert_same();
}

/// The typed functions outside this family the queue and thread cases reach, which run as
/// doubles here: those of [`TASK_DOUBLES`], the yield byte's setter, the compare-exchange,
/// placement `operator new`, the empty destructor, the router's word and `operator new`.
const QUEUE_DOUBLES: &[u32] = &[
    0x008c_8bd0,
    0x0045_38a0,
    0x0045_38c0,
    0x0040_1030,
    0x006c_7850,
    0x0096_4260,
    0x0084_d030,
    0x0097_7130,
    0x0056_5870,
    0x006e_a330,
    0x0043_b460,
    0x006e_6da0,
    0x0048_3710,
    0x0044_edb0,
    0x0040_1000,
    0x0094_df60,
    0x0040_8d60,
    0x0043_d4d0,
    0x005b_e5c0,
    0x0096_8670,
    0x0070_34c0,
    0x0070_3490,
];

/// The word holding the next entry of the queue double's script (four words each: whether there
/// is a message, its type, count and mob).
const SCRIPT: u32 = 0x011e_0ff8;
/// The doubles of a queue's pop (it plays the script), of a tasklet's three handlers (each adds
/// its argument and a mark of its own to the tasklet's word at +0x38), of a queue's push (it
/// adds the message's three words to the queue's +0x20) and of the memory system and allocator.
const QUEUE_POP: u32 = 0x00ff_0200;
const HANDLE_COUNT: u32 = 0x00ff_0204;
const HANDLE_MOB: u32 = 0x00ff_0208;
const HANDLE_END: u32 = 0x00ff_020c;
const QUEUE_PUSH: u32 = 0x00ff_0210;
const MEMORY_CALL: u32 = 0x00ff_0214;
const ALLOCATE: u32 = 0x00ff_0218;
/// The actor list the double of `00717e50` answers (its first word the count).
const ACTORS: u32 = 0x011e_0f40;
/// The memory system object the double of `hkMemorySystem::getInstance` answers.
const MEMORY_SYSTEM: u32 = 0x011e_0f00;

/// The queue and thread cases' world: [`task_world`], then doubles of every callee these
/// functions add.
fn queue_world(e: &mut Engine, scripts_on: u32) {
    fn nothing(_: &mut Engine, _: &[u32]) -> Ret {
        Ret::default()
    }
    /// Adds 0x100 to the object's first word.
    fn mark(e: &mut Engine, words: &[u32]) -> Ret {
        let value = e.mem.u32(words[0]).wrapping_add(0x100);
        e.mem.set_u32(words[0], value);
        Ret::default()
    }
    fn handler(e: &mut Engine, words: &[u32], tag: u32) -> Ret {
        let at = words[0] + 0x38;
        let value = e
            .mem
            .u32(at)
            .wrapping_mul(3)
            .wrapping_add(words[1])
            .wrapping_add(tag);
        e.mem.set_u32(at, value);
        Ret::default()
    }
    task_world(e, scripts_on);
    for callee in [
        0x006e_a330,
        0x0048_3710,
        0x00aa_6430,
        0x00aa_6550,
        0x00aa_6540,
        0x00cb_b930,
        0x00cb_b990,
        0x0041_fd00,
        0x0098_4f60,
        0x008c_70c0,
        0x0046_2ee0,
        0x00ec_5fce,
        0x00ec_782f,
        0x008c_7490,
        MEMORY_CALL,
        0x009b_ec10,
        0x009a_e580,
        0x0070_34c0,
        0x0070_3490,
    ] {
        e.register(callee, nothing);
    }
    // The player sleeps or rests by bit 0 of its byte at +0x10.
    e.register(0x0094_df60, |e, words| Ret {
        eax: u32::from(e.mem.u8(words[0] + 0x10) & 1),
        ..Ret::default()
    });
    // A setting's reader answers the setting's own address; the actor list is `ACTORS`, its
    // count the list's first word and its entries made-up mob addresses.
    for reader in [0x0040_8d60, 0x0043_d4d0] {
        e.register(reader, |_, words| Ret {
            eax: words[0],
            ..Ret::default()
        });
    }
    e.register(0x0071_7e50, |_, _| Ret {
        eax: ACTORS,
        ..Ret::default()
    });
    e.register(0x005b_e5c0, |e, words| Ret {
        eax: e.mem.u32(words[0]),
        ..Ret::default()
    });
    e.register(0x0096_8670, |_, words| Ret {
        eax: 0x0050_0000 + 0x10 * words[1],
        ..Ret::default()
    });
    for page in [0x011a_3000, 0x011f_1000, 0x011d_1000] {
        e.mem.map(page, 0x1000);
    }
    for callee in [
        0x00aa_6360,
        0x00aa_63c0,
        0x0086_c6a0,
        0x0055_a2d0,
        0x00c8_5770,
        0x0052_d240,
        0x0044_2550,
    ] {
        e.register(callee, mark);
    }
    e.register(0x0043_b460, |e, words| {
        let old = e.mem.u32(words[0]);
        if old == words[1] {
            e.mem.set_u32(words[0], words[2]);
        }
        Ret {
            eax: old,
            ..Ret::default()
        }
    });
    e.register(0x006e_6da0, |_, words| Ret {
        eax: words[1],
        ..Ret::default()
    });
    e.register(0x008c_aa70, |e, words| {
        for i in 0..3 {
            let value = e.mem.u32(words[1] + 4 * i);
            e.mem.set_u32(words[0] + 4 * i, value);
        }
        Ret {
            eax: words[0],
            ..Ret::default()
        }
    });
    e.register(0x0044_edb0, |e, words| Ret {
        eax: e.mem.u32(words[0] + 0x10),
        ..Ret::default()
    });
    e.register(0x0040_1000, |e, words| Ret {
        eax: if e.mem.u32(NEW_FAILS) != 0 {
            0
        } else {
            e.mem.alloc(words[0])
        },
        ..Ret::default()
    });
    e.register(QUEUE_POP, |e, words| {
        let entry = e.mem.u32(SCRIPT);
        if e.mem.u32(entry) == 0 {
            return Ret::default();
        }
        for i in 0..3 {
            let value = e.mem.u32(entry + 4 + 4 * i);
            e.mem.set_u32(words[1] + 4 * i, value);
        }
        e.mem.set_u32(SCRIPT, entry + 16);
        Ret {
            eax: 1,
            ..Ret::default()
        }
    });
    e.register(HANDLE_COUNT, |e, words| handler(e, words, 0x10));
    e.register(HANDLE_MOB, |e, words| handler(e, words, 0x200));
    e.register(HANDLE_END, |e, words| handler(e, words, 0x3000));
    e.register(QUEUE_PUSH, |e, words| {
        for i in 0..3 {
            let at = words[0] + 0x20 + 4 * i;
            let value = e.mem.u32(at).wrapping_add(e.mem.u32(words[1] + 4 * i));
            e.mem.set_u32(at, value);
        }
        Ret::default()
    });
    e.register(ALLOCATE, |_, _| Ret {
        eax: 0x1234_5000,
        ..Ret::default()
    });
    let vtable = e.mem.alloc(0x20);
    e.mem.set_u32(vtable + 0xc, MEMORY_CALL);
    e.mem.set_u32(vtable + 0x10, MEMORY_CALL);
    e.mem.set_u32(MEMORY_SYSTEM, vtable);
    e.register(0x00cb_bfc0, |_, _| Ret {
        eax: MEMORY_SYSTEM,
        ..Ret::default()
    });
    e.mem.map(0x011d_f000, 0x1000);
    e.mem.map(0x011c_3000, 0x1000);
    e.mem.set_u32(0x011c_3f2c, 0x0bad_f00d);
}

/// The script the queue double plays: `kind` 0 empty, 1 count, mob and end, 2 count, an unknown
/// type, mob (then dry), 3 end at once.
fn script(e: &mut Engine, kind: u32) {
    let messages: &[[u32; 3]] = match kind {
        0 => &[],
        1 => &[[0, 5, 0], [1, 0, 0x0040_1000], [2, 0, 0], [1, 0, 0x99]],
        2 => &[[0, 7, 0], [9, 1, 2], [1, 3, 0x77]],
        _ => &[[2, 0, 0], [0, 1, 0]],
    };
    let at = e.mem.alloc(16 * (messages.len() as u32 + 1));
    for (i, message) in messages.iter().enumerate() {
        let entry = at + 16 * i as u32;
        e.mem.set_u32(entry, 1);
        for (j, word) in message.iter().enumerate() {
            e.mem.set_u32(entry + 4 + 4 * j as u32, *word);
        }
    }
    e.mem.set_u32(SCRIPT, at);
}

/// A tasklet: the handlers' vtable and a queue at +0x1c whose vtable pops (+0xc and +0x10) from
/// the script and pushes (+4).
fn tasklet(e: &mut Engine, seed: u32) -> u32 {
    let this = object(e, seed);
    let vtable = e.mem.alloc(0x20);
    e.mem.set_u32(vtable + 0x10, HANDLE_COUNT);
    e.mem.set_u32(vtable + 0x14, HANDLE_MOB);
    e.mem.set_u32(vtable + 0x18, HANDLE_END);
    e.mem.set_u32(this, vtable);
    let queue_vtable = e.mem.alloc(0x20);
    e.mem.set_u32(queue_vtable + 4, QUEUE_PUSH);
    e.mem.set_u32(queue_vtable + 0xc, QUEUE_POP);
    e.mem.set_u32(queue_vtable + 0x10, QUEUE_POP);
    e.mem.set_u32(this + 0x1c, queue_vtable);
    this
}

/// A thread manager: `count` (+0xc) and three slots of threads (objects with a router whose word
/// +0x10 is an allocator).
fn manager(e: &mut Engine, count: u32) -> u32 {
    let this = e.mem.alloc(0x20);
    for i in 0..3 {
        let thread = thread(e, i);
        e.mem.set_u32(this + 4 * i, thread);
    }
    e.mem.set_u32(this + 0xc, count);
    this
}

/// A worker thread from `seed`, its router's allocator answering [`ALLOCATE`].
fn thread(e: &mut Engine, seed: u32) -> u32 {
    let this = object(e, seed);
    let vtable = e.mem.alloc(0x20);
    e.mem.set_u32(vtable + 4, ALLOCATE);
    e.mem.set_u32(vtable + 8, MEMORY_CALL);
    let allocator = e.mem.alloc(8);
    e.mem.set_u32(allocator, vtable);
    e.mem.set_u32(this + 0x50 + 0x10, allocator);
    e.mem.set_u8(this + 0x48, 0);
    this
}

/// A message pool with `free` nodes on its free list, its lock word clear.
fn pool(e: &mut Engine, free: u32) -> u32 {
    let this = e.mem.alloc(0x10);
    e.mem.set_u32(this, 0x0108_5834);
    let mut head = 0;
    for i in 0..free {
        let node = e.mem.alloc(0x10);
        e.mem.set_u32(node, 0x100 + i);
        e.mem.set_u32(node + 0xc, head);
        head = node;
    }
    e.mem.set_u32(this + 8, head);
    this
}

/// A message queue over a pool with `free` free nodes holding `queued` messages (the tail link at
/// the last node's next word, or at the head for none), its vtable popping (+0x18) nothing.
fn queue(e: &mut Engine, free: u32, queued: u32) -> u32 {
    let this = e.mem.alloc(0x20);
    let vtable = e.mem.alloc(0x20);
    e.mem.set_u32(vtable + 0x18, QUEUE_CALL);
    e.register(QUEUE_CALL, |_, _| Ret::default());
    e.mem.set_u32(this, vtable);
    let pool = pool(e, free);
    e.mem.set_u32(this + 4, 0);
    e.mem.set_u32(this + 8, pool);
    let mut tail = this + 0xc;
    e.mem.set_u32(tail, 0);
    for i in 0..queued {
        let node = e.mem.alloc(0x10);
        e.mem.set_u32(node, i);
        e.mem.set_u32(node + 4, 0x40 + i);
        e.mem.set_u32(node + 8, 0x0040_1000);
        e.mem.set_u32(node + 0xc, 0);
        e.mem.set_u32(tail, node);
        tail = node + 0xc;
    }
    e.mem.set_u32(this + 0x10, tail);
    this
}

/// The queue cases' shapes.
trait QueueShapes {
    /// The queue world, then `args` builds the words from the case.
    fn queue_case(
        self,
        inputs: &'static [Input],
        plain: &'static [u32],
        args: fn(&mut Engine, &Case) -> Vec<u32>,
    ) -> Diff;
}

impl QueueShapes for Diff {
    fn queue_case(
        self,
        inputs: &'static [Input],
        plain: &'static [u32],
        args: fn(&mut Engine, &Case) -> Vec<u32>,
    ) -> Diff {
        self.translation_calls_plainly(plain)
            .family(&PROCESS_FIELDS)
            .family(&LEAVES)
            .goes_by_address(QUEUE_DOUBLES)
            .inputs(inputs)
            .setup(move |e, case: &Case| {
                queue_world(e, 0);
                interlocked(e);
                args(e, case)
            })
    }
}

/// The functions of this family the translations reach with a plain call wherever they call them:
/// the message loop's helpers, the queue's and pool's constructors and destructors and the pool's
/// list operations. (`008ca480` is plain only from `008ca710`, so that case lists it.)
const QUEUE_PLAIN: &[u32] = &[
    0x008c_8190,
    0x008c_81c0,
    0x008c_8240,
    0x008c_9bd0,
    0x008c_9cf0,
    0x008c_9d70,
    0x008c_9e40,
    0x008c_9ef0,
    0x008c_9fb0,
    0x008c_a330,
    0x008c_a350,
    0x008c_a3c0,
    0x008c_a500,
    0x008c_a520,
    0x008c_a770,
    0x008c_a7a0,
    0x008c_a800,
    0x008c_a830,
    0x008c_a8d0,
    0x008c_a940,
    0x008c_a9e0,
];

/// The seeds, then a word argument.
const SEED_WORD: &[Input] = &[Input::Of(SEEDS), Input::Of(TASK_WORDS)];
/// The seeds alone.
const SEED: &[Input] = &[Input::Of(SEEDS)];
/// The script kinds, then an end type.
const SCRIPTED: &[Input] = &[Input::Of(&[0, 1, 2, 3]), Input::Of(&[0, 2, 0x1234])];

/// A message of each type (0 count, 1 mob, 2 end, 3 none of them) with a count and a mob.
fn message(e: &mut Engine, kind: u32) -> u32 {
    let at = e.mem.alloc(12);
    e.mem.set_u32(at, kind);
    e.mem.set_u32(at + 4, 0x21 + kind);
    e.mem.set_u32(at + 8, 0x0040_1000 + kind);
    at
}

#[test]
fn dispatch_message() {
    Diff::new(entry!(
        0x008c_81c0,
        task_queue::dispatch_message(Ptr<_>, Ptr<_>, u32) -> bool
    ))
    .queue_plain(0x008c_81c0)
    .queue_case(
        &[Input::Of(&[0, 1, 2, 3]), Input::Of(&[0, 2, 0x1234])],
        &[],
        |e, case| vec![tasklet(e, 1), message(e, case.word(0)), case.word(1)],
    )
    .run()
    .assert_same();
}
#[test]
fn process() {
    Diff::new(entry!(0x008c_8130, task_queue::process(Ptr<_>)))
        .queue_plain(0x008c_8130)
        .queue_case(SCRIPTED, &[0x008c_8190, 0x008c_81c0], |e, case| {
            script(e, case.word(0));
            let this = tasklet(e, 1);
            e.mem.set_u32(this + 0x34, case.word(1));
            vec![this]
        })
        .run()
        .assert_same();
}
#[test]
fn run_to_completion() {
    Diff::new(entry!(
        0x008c_8240,
        task_queue::run_to_completion(Ptr<_>, u32)
    ))
    .queue_plain(0x008c_8240)
    .queue_case(SCRIPTED, &[0x008c_8190, 0x008c_81c0], |e, case| {
        script(e, case.word(0));
        vec![tasklet(e, 1), case.word(1)]
    })
    .run()
    .assert_same();
}
#[test]
fn count_message() {
    Diff::new(entry!(
        0x008c_9a20,
        task_queue::count_message(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_9a20)
    .queue_case(SEED_WORD, &[], |e, case| {
        vec![object(e, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}
#[test]
fn mob_message() {
    Diff::new(entry!(
        0x008c_9a50,
        task_queue::mob_message(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_9a50)
    .queue_case(SEED_WORD, &[], |e, case| {
        vec![object(e, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}
#[test]
fn enqueue() {
    Diff::new(entry!(0x008c_9a80, task_queue::enqueue(Ptr<_>, u32)))
        .queue_plain(0x008c_9a80)
        .queue_case(
            &[Input::Of(&[0, 1, 5, 7, 9, 10, 11]), Input::Of(&[0, 3, 9])],
            &[],
            |e, case| {
                let this = object(e, 1);
                e.mem.set_u32(this + 0x40, case.word(0));
                e.mem.set_u32(this + 0x44, case.word(1));
                vec![this, 0x0abc_0000]
            },
        )
        .run()
        .assert_same();
}
#[test]
fn dequeue() {
    Diff::new(entry!(0x008c_9cf0, task_queue::dequeue(Ptr<_>) -> u32))
        .queue_plain(0x008c_9cf0)
        .queue_case(
            &[Input::Of(&[0xffff_ffff, 0, 1, 10]), Input::Of(&[0, 3, 9])],
            &[],
            |e, case| {
                let this = object(e, 1);
                e.mem.set_u32(this + 0x40, case.word(0));
                e.mem.set_u32(this + 0x44, case.word(1));
                vec![this]
            },
        )
        .run()
        .assert_same();
}
#[test]
fn thread_new() {
    Diff::new(entry!(
        0x008c_9bd0,
        task_queue::thread_new(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_9bd0)
    .queue_case(SEED_WORD, &[], |e, case| {
        vec![object(e, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}
#[test]
fn add_thread() {
    Diff::new(entry!(0x008c_9ae0, task_queue::add_thread(Ptr<_>, u32)))
        .queue_plain(0x008c_9ae0)
        .queue_case(
            &[Input::Of(&[0, 2, 3]), Input::Of(&[0, 1])],
            &[0x008c_9bd0],
            |e, case| {
                e.mem.set_u32(NEW_FAILS, case.word(1));
                let this = manager(e, case.word(0));
                vec![this, 5]
            },
        )
        .run()
        .assert_same();
}
#[test]
fn thread_proc() {
    Diff::new(entry!(0x008c_9c70, task_queue::thread_proc(Ptr<_>) -> u32))
        .queue_plain(0x008c_9c70)
        .queue_case(
            &[Input::Of(&[0, 1, 2]), Input::Of(&[0, 1, 2])],
            &[
                0x008c_9d70,
                0x008c_9cf0,
                0x008c_8240,
                0x008c_9e40,
                0x008c_8190,
                0x008c_81c0,
            ],
            |e, case| {
                // The wait double sets the kill byte at its `rounds`-th call; the ring holds `queued`
                // tasklets, each with the script of kind 1.
                e.register(0x0044_24e0, |e, words| {
                    let left = e.mem.u32(SCRIPT + 4 - 0x10);
                    if left == 0 {
                        e.mem.set_u8(words[0] - 0x30 + 0x48, 1);
                    } else {
                        e.mem.set_u32(SCRIPT + 4 - 0x10, left - 1);
                    }
                    Ret::default()
                });
                e.mem.set_u32(SCRIPT + 4 - 0x10, case.word(0));
                script(e, 1);
                let ring = 0x011d_fb98;
                for i in 0..0x48 {
                    e.mem.set_u8(ring + i, 0);
                }
                for i in 0..case.word(1) {
                    let tasklet = tasklet(e, i);
                    e.mem.set_u32(ring + 0x18 + 4 * i, tasklet);
                }
                e.mem.set_u32(ring + 0x40, case.word(1));
                vec![thread(e, 1)]
            },
        )
        .run()
        .assert_same();
}
#[test]
fn on_startup() {
    Diff::new(entry!(0x008c_9d70, task_queue::on_startup(Ptr<_>)))
        .queue_plain(0x008c_9d70)
        .queue_case(SEED, &[], |e, case| vec![thread(e, case.word(0))])
        .run()
        .assert_same();
}
#[test]
fn on_shutdown() {
    Diff::new(entry!(0x008c_9e40, task_queue::on_shutdown(Ptr<_>)))
        .queue_plain(0x008c_9e40)
        .queue_case(SEED, &[], |e, case| vec![thread(e, case.word(0))])
        .run()
        .assert_same();
}
#[test]
fn thread_delete() {
    Diff::new(entry!(
        0x008c_9ec0,
        task_queue::thread_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_9ec0)
    .queue_case(SEED_WORD, &[0x008c_9ef0], |e, case| {
        vec![object(e, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}
#[test]
fn thread_drop() {
    Diff::new(entry!(0x008c_9ef0, task_queue::thread_drop(Ptr<_>)))
        .queue_plain(0x008c_9ef0)
        .queue_case(SEED, &[], |e, case| vec![object(e, case.word(0))])
        .run()
        .assert_same();
}
#[test]
fn release_all() {
    Diff::new(entry!(0x008c_9f70, task_queue::release_all(Ptr<_>)))
        .queue_plain(0x008c_9f70)
        .queue_case(
            &[Input::Of(&[0, 1, 3, 0xffff_ffff])],
            &[0x008c_9fb0],
            |e, case| vec![manager(e, case.word(0))],
        )
        .run()
        .assert_same();
}
#[test]
fn release_start() {
    Diff::new(entry!(0x008c_9fb0, task_queue::release_start(Ptr<_>)))
        .queue_plain(0x008c_9fb0)
        .queue_case(SEED, &[], |e, case| vec![object(e, case.word(0))])
        .run()
        .assert_same();
}
#[test]
fn signal_all() {
    Diff::new(entry!(0x008c_9fd0, task_queue::signal_all(Ptr<_>)))
        .queue_plain(0x008c_9fd0)
        .queue_case(&[Input::Of(&[0, 1, 3, 0xffff_ffff])], &[], |e, case| {
            vec![manager(e, case.word(0))]
        })
        .run()
        .assert_same();
}
#[test]
fn push_message() {
    Diff::new(entry!(
        0x008c_a010,
        task_queue::push_message(Ptr<_>, Ptr<_>)
    ))
    .queue_plain(0x008c_a010)
    .queue_case(&[Input::Of(&[0, 1, 2])], &[], |e, case| {
        vec![tasklet(e, 1), message(e, case.word(0))]
    })
    .run()
    .assert_same();
}
#[test]
fn push_end_message() {
    Diff::new(entry!(0x008c_a040, task_queue::push_end_message(Ptr<_>)))
        .queue_plain(0x008c_a040)
        .queue_case(SEED, &[0x008c_8190], |e, case| {
            vec![tasklet(e, case.word(0))]
        })
        .run()
        .assert_same();
}
#[test]
fn release_thread() {
    Diff::new(entry!(0x008c_a2e0, task_queue::release_thread(Ptr<_>, u32)))
        .queue_plain(0x008c_a2e0)
        .queue_case(&[Input::Of(&[0, 1, 2])], &[0x008c_9fb0], |e, case| {
            vec![manager(e, 3), case.word(0)]
        })
        .run()
        .assert_same();
}
#[test]
fn finish_parallel() {
    Diff::new(entry!(0x008c_a300, task_queue::finish_parallel(Ptr<_>)))
        .queue_plain(0x008c_a300)
        .queue_case(&[Input::Of(&[0, 1, 0x80])], &[0x008c_a330], |e, case| {
            let threads = manager(e, 3);
            for i in 0..4 {
                let value = e.mem.u32(threads + 4 * i);
                e.mem.set_u32(0x011d_fc24 + 4 * i, value);
            }
            let this = e.mem.alloc(0x1_0200);
            e.mem.set_u8(this + 0x1_0180, case.word(0) as u8);
            e.mem.set_u8(this + 0x1_0181, 0x5a);
            vec![this]
        })
        .run()
        .assert_same();
}
#[test]
fn signal_thread() {
    Diff::new(entry!(0x008c_a330, task_queue::signal_thread(Ptr<_>, u32)))
        .queue_plain(0x008c_a330)
        .queue_case(&[Input::Of(&[0, 1, 2])], &[], |e, case| {
            vec![manager(e, 3), case.word(0)]
        })
        .run()
        .assert_same();
}
#[test]
fn pool_drop() {
    Diff::new(entry!(0x008c_a350, task_queue::pool_drop(Ptr<_>)))
        .queue_plain(0x008c_a350)
        .queue_case(SEED, &[0x008c_a3c0], |e, case| {
            vec![object(e, case.word(0))]
        })
        .run()
        .assert_same();
}
#[test]
fn pool_base_drop() {
    Diff::new(entry!(0x008c_a3c0, task_queue::pool_base_drop(Ptr<_>)))
        .queue_plain(0x008c_a3c0)
        .queue_case(SEED, &[], |e, case| vec![object(e, case.word(0))])
        .run()
        .assert_same();
}
#[test]
fn pool_base_delete() {
    Diff::new(entry!(
        0x008c_a3e0,
        task_queue::pool_base_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_a3e0)
    .queue_case(SEED_WORD, &[0x008c_a3c0], |e, case| {
        vec![object(e, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}
#[test]
fn pool_delete() {
    Diff::new(entry!(
        0x008c_a410,
        task_queue::pool_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_a410)
    .queue_case(SEED_WORD, &[0x008c_a350, 0x008c_a3c0], |e, case| {
        vec![object(e, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}
#[test]
fn common_queue_new() {
    Diff::new(entry!(
        0x008c_a440,
        task_queue::common_queue_new(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .queue_plain(0x008c_a440)
    .queue_case(SEED_WORD, &[], |e, case| {
        vec![object(e, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}
#[test]
fn common_queue_drop() {
    Diff::new(entry!(0x008c_a480, task_queue::common_queue_drop(Ptr<_>)))
        .queue_plain(0x008c_a480)
        .queue_case(
            &[Input::Of(&[0, 1, 2])],
            &[0x008c_8190, 0x008c_a500, 0x008c_a520],
            |e, case| vec![queue(e, 1, case.word(0))],
        )
        .run()
        .assert_same();
}
#[test]
fn queue_drop() {
    Diff::new(entry!(0x008c_a500, task_queue::queue_drop(Ptr<_>)))
        .queue_plain(0x008c_a500)
        .queue_case(SEED, &[0x008c_a520], |e, case| {
            vec![object(e, case.word(0))]
        })
        .run()
        .assert_same();
}
#[test]
fn queue_base_drop() {
    Diff::new(entry!(0x008c_a520, task_queue::queue_base_drop(Ptr<_>)))
        .queue_plain(0x008c_a520)
        .queue_case(SEED, &[], |e, case| vec![object(e, case.word(0))])
        .run()
        .assert_same();
}
#[test]
fn queue_delete() {
    Diff::new(entry!(
        0x008c_a540,
        task_queue::queue_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_a540)
    .queue_case(SEED_WORD, &[0x008c_a500, 0x008c_a520], |e, case| {
        vec![object(e, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}
#[test]
fn queue_base_delete() {
    Diff::new(entry!(
        0x008c_a570,
        task_queue::queue_base_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_a570)
    .queue_case(SEED_WORD, &[0x008c_a520], |e, case| {
        vec![object(e, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}
#[test]
fn try_push() {
    Diff::new(entry!(
        0x008c_a5a0,
        task_queue::try_push(Ptr<_>, Ptr<_>) -> bool
    ))
    .queue_plain(0x008c_a5a0)
    .queue_case(
        &[
            Input::Of(&[0, 1, 2]),
            Input::Of(&[0, 1, 2]),
            Input::Of(&[0, 1]),
        ],
        &[],
        |e, case| {
            let this = queue(e, case.word(0), case.word(1));
            if case.word(2) != 0 {
                e.mem.set_u32(this + 8, 0);
            }
            vec![this, message(e, 1)]
        },
    )
    .run()
    .assert_same();
}
#[test]
fn try_pop() {
    Diff::new(entry!(
        0x008c_a620,
        task_queue::try_pop(Ptr<_>, Ptr<_>) -> bool
    ))
    .queue_plain(0x008c_a620)
    .queue_case(
        &[Input::Of(&[0, 1, 2]), Input::Of(&[0, 1, 2])],
        &[0x008c_a770, 0x008c_a8d0],
        |e, case| vec![queue(e, case.word(0), case.word(1)), message(e, 3)],
    )
    .run()
    .assert_same();
}
#[test]
fn pool_new() {
    Diff::new(entry!(0x008c_a680, task_queue::pool_new(Ptr<_>) -> Ptr<_>))
        .queue_plain(0x008c_a680)
        .queue_case(&[Input::Of(&[0])], &[0x008c_a800, 0x008c_a830], |e, _| {
            vec![e.mem.alloc(0x1_0010)]
        })
        .run()
        .assert_same();
}
#[test]
fn common_queue_delete() {
    Diff::new(entry!(
        0x008c_a710,
        task_queue::common_queue_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .queue_plain(0x008c_a710)
    .queue_case(
        &[Input::Of(&[0, 1, 2]), Input::Of(&[0, 1, 3])],
        &[0x008c_a480, 0x008c_8190, 0x008c_a500, 0x008c_a520],
        |e, case| vec![queue(e, 1, case.word(0)), case.word(1)],
    )
    .run()
    .assert_same();
}
#[test]
fn queue_new() {
    Diff::new(entry!(0x008c_a740, task_queue::queue_new(Ptr<_>) -> Ptr<_>))
        .queue_plain(0x008c_a740)
        .queue_case(SEED, &[0x008c_a7a0], |e, case| {
            vec![object(e, case.word(0))]
        })
        .run()
        .assert_same();
}
#[test]
fn pool_release() {
    Diff::new(entry!(
        0x008c_a770,
        task_queue::pool_release(Ptr<_>, Ptr<_>)
    ))
    .queue_plain(0x008c_a770)
    .queue_case(&[Input::Of(&[0, 1, 2])], &[0x008c_a8d0], |e, case| {
        let pool = pool(e, case.word(0));
        let node = e.mem.alloc(0x10);
        let slot = e.mem.alloc(4);
        e.mem.set_u32(slot, node);
        vec![pool, slot]
    })
    .run()
    .assert_same();
}
#[test]
fn queue_base_new() {
    Diff::new(entry!(
        0x008c_a7a0,
        task_queue::queue_base_new(Ptr<_>) -> Ptr<_>
    ))
    .queue_plain(0x008c_a7a0)
    .queue_case(SEED, &[], |e, case| vec![object(e, case.word(0))])
    .run()
    .assert_same();
}
#[test]
fn pool_allocate() {
    Diff::new(entry!(
        0x008c_a7c0,
        task_queue::pool_allocate(Ptr<_>, Ptr<_>, Ptr<_>) -> bool
    ))
    .queue_plain(0x008c_a7c0)
    .queue_case(
        &[Input::Of(&[0, 1, 2])],
        &[0x008c_a940, 0x008c_a9e0],
        |e, case| {
            let pool = pool(e, case.word(0));
            let out = e.mem.alloc(4);
            e.mem.set_u32(out, 0x5555_5555);
            vec![pool, out, message(e, 1)]
        },
    )
    .run()
    .assert_same();
}
#[test]
fn pool_base_new() {
    Diff::new(entry!(
        0x008c_a800,
        task_queue::pool_base_new(Ptr<_>) -> Ptr<_>
    ))
    .queue_plain(0x008c_a800)
    .queue_case(SEED, &[], |e, case| vec![object(e, case.word(0))])
    .run()
    .assert_same();
}
#[test]
fn pool_link() {
    Diff::new(entry!(
        0x008c_a830,
        task_queue::pool_link(Ptr<_>, u32, Ptr<_>)
    ))
    .queue_plain(0x008c_a830)
    .queue_case(&[Input::Of(&[1, 2, 7])], &[], |e, case| {
        let pool = pool(e, 0);
        let count = case.word(0);
        let array = e.mem.alloc(0x10 * count.max(1));
        vec![pool, count, array]
    })
    .run()
    .assert_same();
}
#[test]
fn pool_push() {
    Diff::new(entry!(0x008c_a8d0, task_queue::pool_push(Ptr<_>, Ptr<_>)))
        .queue_plain(0x008c_a8d0)
        .queue_case(&[Input::Of(&[0, 1, 2])], &[], |e, case| {
            let pool = pool(e, case.word(0));
            let node = e.mem.alloc(0x10);
            let slot = e.mem.alloc(4);
            e.mem.set_u32(slot, node);
            vec![pool, slot]
        })
        .run()
        .assert_same();
}
#[test]
fn pool_pop() {
    Diff::new(entry!(
        0x008c_a940,
        task_queue::pool_pop(Ptr<_>, Ptr<_>) -> bool
    ))
    .queue_plain(0x008c_a940)
    .queue_case(&[Input::Of(&[0, 1, 2])], &[], |e, case| {
        let pool = pool(e, case.word(0));
        let out = e.mem.alloc(4);
        e.mem.set_u32(out, 0x5555_5555);
        vec![pool, out]
    })
    .run()
    .assert_same();
}
#[test]
fn construct_copy() {
    Diff::new(entry!(
        0x008c_a9e0,
        task_queue::construct_copy(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .queue_plain(0x008c_a9e0)
    .queue_case(&[Input::Of(&[0, 1, 2])], &[], |e, case| {
        vec![e.mem.alloc(0x10), message(e, case.word(0))]
    })
    .run()
    .assert_same();
}

#[test]
fn movement_task_data_mob() {
    Diff::new(entry!(
        0x008c_9220,
        ai_task_manager::movement_task_data_mob(Ptr<_>, Ptr<_>)
    ))
    .queue_plain(0x008c_9220)
    .queue_case(
        &[Input::Of(&[1, 2, 3, 4, 5]), Input::Of(&[0, 1])],
        &[],
        |e, case| {
            // Kinds 1 and 2 are actors; 3, 4 and 5 are not, and ask for the update of +0x224, of
            // +0x220 and of neither.
            let mob = mob(e, case.word(0).min(4));
            let vtable = e.mem.u32(mob);
            e.mem.set_u32(vtable + 0x224, MOB_IS_ACTOR + 0x10);
            e.mem.set_u32(vtable + 0x220, MOB_IS_ACTOR + 0x14);
            e.mem.set_u32(vtable + 0x348, MOB_STEP);
            e.register(MOB_IS_ACTOR + 0x10, |e, words| Ret {
                eax: u32::from(e.mem.u8(words[0] + 0xc) == 3),
                ..Ret::default()
            });
            e.register(MOB_IS_ACTOR + 0x14, |e, words| Ret {
                eax: u32::from(e.mem.u8(words[0] + 0xc) == 4),
                ..Ret::default()
            });
            e.mem.set_u8(mob + 0xc, case.word(0) as u8);
            let player = e.mem.u32(0x011d_ea3c);
            e.mem.set_u8(player + 0x10, case.word(1) as u8);
            vec![object(e, 1), mob]
        },
    )
    .run()
    .assert_same();
}

/// The offsets of the six tasklets in `AITaskManager`.
const TASKLETS: [u32; 6] = [0, 0x40, 0x78, 0xbc, 0xf8, 0x138];

/// An `AITaskManager` of zeros (0x10200 bytes) with its six tasklets set up as [`tasklet`] sets
/// one up, their queues unlocked and empty.
fn task_manager(e: &mut Engine) -> u32 {
    let this = e.mem.alloc(0x1_0200);
    for i in 0..0x1_0200 / 4 {
        e.mem.set_u32(this + 4 * i, 0);
    }
    let model = tasklet(e, 1);
    for offset in TASKLETS {
        e.mem.set_u32(this + offset, e.mem.u32(model));
        e.mem.set_u32(this + offset + 0x1c, e.mem.u32(model + 0x1c));
    }
    this
}

/// The scheduling world: the settings from the case's words (threads on, detection off, movement
/// off, split update, threads still to make), the actor count, the global thread manager holding
/// three threads (or none to make) and an empty ring.
fn scheduling(e: &mut Engine, case: &Case) -> Vec<u32> {
    e.mem.set_u8(0x011d_fb68, case.word(0) as u8);
    e.mem.set_u8(0x011d_fc70, case.word(1) as u8);
    e.mem.set_u8(0x011d_fb88, case.word(2) as u8);
    e.mem.set_u32(0x011c_3ea4, case.word(3));
    e.mem.set_u8(0x011a_34e7, case.word(4) as u8);
    e.mem.set_u32(0x011d_10d4, 0x77);
    e.mem.set_u8(0x011f_1220, 1);
    e.mem.set_u32(ACTORS, case.word(5));
    script(e, 1);
    let threads = manager(e, 3);
    for i in 0..4 {
        let value = if case.word(4) != 0 && i == 3 {
            0
        } else {
            e.mem.u32(threads + 4 * i)
        };
        e.mem.set_u32(0x011d_fc24 + 4 * i, value);
    }
    for i in 0..0x48 {
        e.mem.set_u8(0x011d_fb98 + i, 0);
    }
    vec![task_manager(e)]
}

/// The scheduling's plain calls: making a thread, the messages built and pushed, the ring, the
/// threads' release and signal and a run here.
const SCHEDULING_PLAIN: &[u32] = &[
    0x008c_9ae0,
    0x008c_9a20,
    0x008c_9a50,
    0x008c_a010,
    0x008c_a040,
    0x008c_9a80,
    0x008c_9f70,
    0x008c_9fd0,
    0x008c_8240,
    0x008c_a2e0,
];

#[test]
fn manager_process() {
    Diff::new(entry!(0x008c_94e0, task_queue::manager_process(Ptr<_>)))
        .queue_plain(0x008c_94e0)
        .queue_case(
            &[
                Input::Of(&[0, 1]),
                Input::Of(&[0, 1]),
                Input::Of(&[0, 1]),
                Input::Of(&[0, 1]),
                Input::Of(&[0, 1]),
                Input::Of(&[0, 2]),
            ],
            SCHEDULING_PLAIN,
            scheduling,
        )
        .run()
        .assert_same();
}
#[test]
fn manager_process_parallel() {
    Diff::new(entry!(
        0x008c_a070,
        task_queue::manager_process_parallel(Ptr<_>)
    ))
    .queue_plain(0x008c_a070)
    .queue_case(
        &[
            Input::Of(&[0, 1]),
            Input::Of(&[0, 1]),
            Input::Of(&[0, 1]),
            Input::Of(&[0, 1, 2]),
            Input::Of(&[0]),
            Input::Of(&[0, 2]),
        ],
        SCHEDULING_PLAIN,
        scheduling,
    )
    .run()
    .assert_same();
}
#[test]
fn manager_new() {
    Diff::new(entry!(
        0x008c_9330,
        task_queue::manager_new(Ptr<_>) -> Ptr<_>
    ))
    .queue_plain(0x008c_9330)
    .queue_case(
        &[Input::Of(&[0])],
        &[
            0x008c_82a0,
            0x008c_82e0,
            0x008c_8830,
            0x008c_8ae0,
            0x008c_89a0,
            0x008c_9020,
            0x008c_9170,
        ],
        |e, _| vec![e.mem.alloc(0x1_0200)],
    )
    .run()
    .assert_same();
}
#[test]
fn manager_drop() {
    Diff::new(entry!(0x008c_9430, task_queue::manager_drop(Ptr<_>)))
        .queue_plain(0x008c_9430)
        .queue_case(
            &[Input::Of(&[0])],
            &[
                0x008c_91d0,
                0x008c_9080,
                0x008c_8a00,
                0x008c_8b50,
                0x008c_8890,
                0x008c_8430,
                0x008c_83a0,
            ],
            |e, _| vec![task_manager(e)],
        )
        .run()
        .assert_same();
}

/// The words the detection and package update doubles answer from, one per callee (see
/// [`detection_world`] and [`package_world`]).
const ANSWERS: u32 = 0x011e_0c00;

/// The answer word `i`.
fn answer(e: &Engine, i: u32) -> u32 {
    e.mem.u32(ANSWERS + 4 * i)
}

/// A double answering the word `ANSWERS + 4 * i` in `eax`.
macro_rules! answers {
    ($e:expr, $addr:expr, $i:expr) => {
        $e.register($addr, |e, _| Ret {
            eax: answer(e, $i),
            ..Ret::default()
        })
    };
}

/// The detection step's typed callees outside this family: the float minimum, the extra data
/// list, the `0047c850` test, `00437bd0`, the sneaking byte, the frame word, the setting reader
/// and the insertion close to the player.
const DETECTION_BY_ADDRESS: &[u32] = &[
    0x0040_ebd0,
    0x0041_81e0,
    0x0047_c850,
    0x0043_7bd0,
    0x0049_3bb0,
    0x0082_5c00,
    0x0040_3e20,
    0x0096_e3c0,
];

/// The detection doubles: a mob's vtable slots and process here are fixed addresses.
const DETECT_VALUE: u32 = 0x00ff_0300;
const DETECT_SLOT_22C: u32 = 0x00ff_0304;
const DETECT_HIDDEN: u32 = 0x00ff_0308;
const DETECT_ACCEPTS: u32 = 0x00ff_030c;

/// The detection world: [`queue_world`], the globals the step reads (the delay cap 10.0, 0.0, the
/// fader manager, the close setting 100.0 and the detected setting 50.0), and doubles of every
/// callee, which answer from the case's words in [`ANSWERS`]: 0 hidden, 1 `0047c850`, 2 the value
/// of vtable +0x2b4 (0 is 1.0, 1 is -1.0, 2 a NaN, 3 is 0.0), 3 `00437bd0`, 4 vtable +0x22c, 5 the fader's
/// alpha (0 is 0.0, 1 is 0.5, 2 is -0.5, 3 a NaN), 6 the process's acceptance, 7 the level, 8 the flag
/// bytes the level sets, 9 `008b06d0`, 10 the attack state it sets, 11 `008bc700`, 12 `00705cf0`,
/// 13 the frame word, 14 the distance, 15 the extra data list.
fn detection_world(e: &mut Engine, case: &Case) -> Vec<u32> {
    fn nothing(_: &mut Engine, _: &[u32]) -> Ret {
        Ret::default()
    }
    fn st0(value: f64) -> Ret {
        Ret {
            st0: value,
            ..Ret::default()
        }
    }
    fn pick(kind: u32, values: &[f64]) -> f64 {
        values[(kind as usize).min(values.len() - 1)]
    }
    queue_world(e, 0);
    interlocked(e);
    for page in [0x0101_2000, 0x0101_7000, 0x011d_8000, 0x011c_c000] {
        e.mem.map(page, 0x1000);
    }
    e.mem.set_u32(0x0101_2060, 0);
    e.mem.set_u32(0x0101_2064, 0);
    e.mem.set_u32(0x0101_712c, 10.0f32.to_bits());
    e.mem.set_u32(0x011d_8804, 0x0bad_fade);
    e.mem.set_u32(0x011c_cf94, 100.0f32.to_bits());
    e.mem.set_u32(0x011d_13c8, 50.0f32.to_bits());
    e.mem.set_u32(0x011d_e45c, 0x0bad_0b1e);
    for callee in [0x0096_e3c0, 0x0096_6f20, 0x0096_7350, 0x0040_3e20] {
        e.register(callee, nothing);
    }
    e.register(0x0040_3e20, |_, words| Ret {
        eax: words[0],
        ..Ret::default()
    });
    e.register(0x0040_ebd0, |_, words| {
        st0(f64::from(
            f32::from_bits(words[0]).min(f32::from_bits(words[1])),
        ))
    });
    e.register(0x0047_6b70, |_, words| {
        st0(f64::from(f32::from_bits(words[1])) * 0.5)
    });
    e.register(0x0057_23b0, |e, _| {
        st0(f64::from(f32::from_bits(answer(e, 14))))
    });
    e.register(DETECT_VALUE, |e, _| {
        st0(pick(answer(e, 2), &[1.0, -1.0, f64::NAN, 0.0]))
    });
    e.register(0x0070_14e0, |e, _| {
        st0(pick(answer(e, 5), &[0.0, 0.5, -0.5, f64::NAN]))
    });
    answers!(e, DETECT_HIDDEN, 0);
    answers!(e, 0x0047_c850, 1);
    answers!(e, 0x0043_7bd0, 3);
    answers!(e, DETECT_SLOT_22C, 4);
    answers!(e, DETECT_ACCEPTS, 6);
    answers!(e, 0x008b_c700, 11);
    answers!(e, 0x0070_5cf0, 12);
    answers!(e, 0x0082_5c00, 13);
    e.register(0x0049_3bb0, |_, _| Ret {
        eax: 1,
        ..Ret::default()
    });
    e.register(0x008a_0d10, |e, words| {
        let flags = answer(e, 8);
        e.mem.set_u8(words[3], (flags & 1) as u8);
        e.mem.set_u8(words[7], (flags >> 1 & 1) as u8);
        Ret {
            eax: answer(e, 7),
            ..Ret::default()
        }
    });
    e.register(0x008b_06d0, |e, words| {
        e.mem.set_u32(words[3], answer(e, 10));
        Ret {
            eax: answer(e, 9),
            ..Ret::default()
        }
    });
    // The extra data list: an object whose embedded object at +0x30 answers hidden (+0x20).
    let extra = e.mem.alloc(0x100);
    let vtable = e.mem.alloc(0x40);
    e.mem.set_u32(vtable + 0x20, DETECT_HIDDEN);
    e.mem.set_u32(extra + 0x30, vtable);
    e.mem.set_u32(ANSWERS + 4 * 15, extra);
    answers!(e, 0x0041_81e0, 15);

    // The case: the mob's kind (5 the player itself), the gate (1 hidden, 2 `0047c850`), the
    // value, the idle answers (1 `00437bd0`, 2 +0x22c), the alpha, the acceptance, the level
    // shape, the hostility shape and the distance.
    let kind = case.word(0);
    let mob = mob(e, kind.min(4));
    if mob != 0 {
        let vtable = e.mem.u32(mob);
        e.mem.set_u32(vtable + 0x2b4, DETECT_VALUE);
        e.mem.set_u32(vtable + 0x22c, DETECT_SLOT_22C);
        e.mem.set_u32(vtable + 0x2b8, MOB_STEP);
        e.mem.set_u32(vtable + 0x2b0, MOB_STEP);
        let process = e.mem.alloc(0x10);
        let process_vtable = e.mem.alloc(0x80);
        e.mem.set_u32(process_vtable + 0x70, DETECT_ACCEPTS);
        e.mem.set_u32(process, process_vtable);
        e.mem.set_u32(mob + 0x68, process);
        if kind == 5 {
            e.mem.set_u8(mob + 4, 1);
            e.mem.set_u8(mob + 0xbc, 1);
            e.mem.set_u32(0x011d_ea3c, mob);
        }
    }
    let words = [
        u32::from(case.word(1) == 1),
        u32::from(case.word(1) == 2),
        case.word(2),
        u32::from(case.word(3) == 1),
        u32::from(case.word(3) == 2),
        case.word(4),
        case.word(5),
    ];
    for (i, word) in words.iter().enumerate() {
        e.mem.set_u32(ANSWERS + 4 * i as u32, *word);
    }
    // Level, flags: 0 reports (60), 1 forgets (10), 2 and 3 a flag byte, 4 the level at the setting.
    let (level, flags) = match case.word(6) {
        0 => (60, 0),
        1 => (10, 0),
        2 => (10, 1),
        3 => (10, 2),
        _ => (50, 0),
    };
    // Hostility: 0 none (state 2), 1 `008b06d0`, 2 `008bc700`, 3 state 0 with the extra data's
    // check and frame word, 4 state 1 with a zero frame word, 5 state 0 failing the check.
    let (attack, state, hostile, check, frame) = match case.word(7) {
        0 => (0, 2, 0, 1, 1),
        1 => (1, 0, 0, 0, 0),
        2 => (0, 2, 1, 0, 0),
        3 => (0, 0, 0, 1, 7),
        4 => (0, 1, 0, 1, 0),
        _ => (0, 0, 0, 0, 7),
    };
    let distance = if case.word(8) == 0 { 50.0f32 } else { 150.0 };
    let more = [
        level,
        flags,
        attack,
        state,
        hostile,
        check,
        frame,
        distance.to_bits(),
    ];
    for (i, word) in more.iter().enumerate() {
        e.mem.set_u32(ANSWERS + 4 * (7 + i as u32), *word);
    }
    let this = object(e, 1);
    e.mem.set_u32(this + 0x30, 3);
    vec![this, mob]
}

#[test]
fn detection_task_data_mob() {
    Diff::new(entry!(
        0x008c_84c0,
        ai_task_manager::detection_task_data_mob(Ptr<_>, Ptr<_>)
    ))
    .queue_plain(0x008c_84c0)
    .family(&PROCESS_FIELDS)
    .family(&LEAVES)
    .goes_by_address(QUEUE_DOUBLES)
    .goes_by_address(DETECTION_BY_ADDRESS)
    .inputs(&[
        Input::Of(&[1, 0, 2, 3, 5]),
        Input::Of(&[0, 1, 2]),
        Input::Of(&[1, 0, 2, 3]),
        Input::Of(&[0, 1, 2]),
        Input::Of(&[0, 1, 2, 3]),
        Input::Of(&[1, 0]),
        Input::Of(&[0, 1, 2, 3, 4]),
        Input::Of(&[0, 1, 2, 3, 4, 5]),
        Input::Of(&[0, 1]),
    ])
    .setup(detection_world)
    .run()
    .assert_same();
}

/// The package update's typed callees outside this family: the process type, the due test, the
/// package step, the two restores, the followers object, a follower's removal, the list clear and
/// delete, and the followers extra's removal.
const PACKAGE_BY_ADDRESS: &[u32] = &[
    0x0093_1850,
    0x008b_0520,
    0x008c_8fd0,
    0x0088_b510,
    0x0088_b5a0,
    0x0042_2700,
    0x0042_2690,
    0x0047_0470,
    0x0047_02f0,
    0x0042_2720,
];

/// Adds `item` to the 8-byte list at `list` (an item word, then the next node): into the head
/// when it is empty, else into a new node at the end.
fn list_add(e: &mut Engine, list: u32, item: u32) {
    if e.mem.u32(list) == 0 && e.mem.u32(list + 4) == 0 {
        e.mem.set_u32(list, item);
        return;
    }
    let mut node = list;
    while e.mem.u32(node + 4) != 0 {
        node = e.mem.u32(node + 4);
    }
    let new = e.mem.alloc(8);
    e.mem.set_u32(new, item);
    e.mem.set_u32(new + 4, 0);
    e.mem.set_u32(node + 4, new);
}

/// The package update world: [`queue_world`], the restore amount 3.0, and doubles answering from
/// [`ANSWERS`]: 0 the process type now, 1 the one after the first ask, 2 the due test, 3 the extra
/// data list, 4 the followers object. The lists are 8-byte item-and-next nodes; removing a follower
/// empties the followers' first node, so the list reads as empty afterwards.
fn package_world(e: &mut Engine, case: &Case) -> Vec<u32> {
    fn nothing(_: &mut Engine, _: &[u32]) -> Ret {
        Ret::default()
    }
    queue_world(e, 0);
    interlocked(e);
    e.mem.map(0x0101_6000, 0x1000);
    e.mem.set_u32(0x0101_62c0, 3.0f32.to_bits());
    for callee in [
        0x008c_8fd0,
        0x0088_b510,
        0x0088_b5a0,
        0x0047_0470,
        0x0042_2720,
    ] {
        e.register(callee, nothing);
    }
    e.register(0x0093_1850, |e, _| {
        let now = answer(e, 0);
        e.mem.set_u32(ANSWERS, answer(e, 1));
        Ret {
            eax: now,
            ..Ret::default()
        }
    });
    answers!(e, 0x008b_0520, 2);
    answers!(e, 0x005d_43c0, 3);
    answers!(e, 0x0042_2700, 4);
    // A mob may follow when its byte at +4 is set.
    e.register(0x008b_c860, |e, words| Ret {
        eax: u32::from(e.mem.u8(words[0] + 4)),
        ..Ret::default()
    });
    e.register(0x0096_a2d0, |e, words| {
        e.mem.set_u32(words[0], 0);
        e.mem.set_u32(words[0] + 4, 0);
        Ret {
            eax: words[0],
            ..Ret::default()
        }
    });
    for append in [0x0090_5820, 0x005a_e3d0] {
        e.register(append, |e, words| {
            let item = e.mem.u32(words[1]);
            list_add(e, words[0], item);
            Ret::default()
        });
    }
    e.register(0x0042_2690, |e, _| {
        let owner = answer(e, 4);
        let first = e.mem.u32(owner + 0xc);
        e.mem.set_u32(first, 0);
        e.mem.set_u32(first + 4, 0);
        Ret::default()
    });
    e.register(0x0047_02f0, |_, words| Ret {
        eax: words[0],
        ..Ret::default()
    });

    // The case: the mob's kind, its form flags (0x200000, 0x20, 0x800), whether it has a process,
    // the process types (0 both 0, 1 not 0 at once, 2 not 0 afterwards), the due test, the player
    // resting, and the followers (0 no extra data list, 1 no followers object, 2 a stray, the
    // player and one that follows, 3 only one that follows).
    let mob = mob(e, case.word(0));
    if mob != 0 {
        let vtable = e.mem.u32(mob);
        e.mem.set_u32(vtable + 0x25c, MOB_STEP);
        let flags = [0, 0x0020_0000, 0x20, 0x800][case.word(1) as usize];
        e.mem.set_u32(mob + 8, flags);
        let process = if case.word(2) != 0 {
            let process = e.mem.alloc(0x10);
            let vtable = e.mem.alloc(0x40);
            e.mem.set_u32(vtable + 0x24, MOB_STEP);
            e.mem.set_u32(process, vtable);
            process
        } else {
            0
        };
        e.mem.set_u32(mob + 0x68, process);
    }
    let (now, after) = match case.word(3) {
        0 => (0, 0),
        1 => (1, 1),
        _ => (0, 1),
    };
    let player = e.mem.u32(0x011d_ea3c);
    e.mem.set_u8(player + 0x10, case.word(5) as u8);
    let (extra, owner) = match case.word(6) {
        0 => (0, 0),
        1 => (0x0bad_e000, 0),
        kind => {
            let owner = e.mem.alloc(0x10);
            let follows = e.mem.alloc(8);
            e.mem.set_u8(follows + 4, 1);
            let stray = e.mem.alloc(8);
            e.mem.set_u8(stray + 4, 0);
            let head = e.mem.alloc(8);
            e.mem.set_u32(head, 0);
            e.mem.set_u32(head + 4, 0);
            let items: &[u32] = if kind == 2 {
                &[stray, player, follows]
            } else {
                &[follows]
            };
            for item in items {
                list_add(e, head, *item);
            }
            e.mem.set_u32(owner + 0xc, head);
            (0x0bad_e000, owner)
        }
    };
    for (i, word) in [now, after, case.word(4), extra, owner].iter().enumerate() {
        e.mem.set_u32(ANSWERS + 4 * i as u32, *word);
    }
    let this = object(e, 1);
    vec![this, mob]
}

#[test]
fn package_update_task_data_mob() {
    Diff::new(entry!(
        0x008c_8be0,
        ai_task_manager::package_update_task_data_mob(Ptr<_>, Ptr<_>)
    ))
    .queue_plain(0x008c_8be0)
    .family(&PROCESS_FIELDS)
    .family(&LEAVES)
    .goes_by_address(QUEUE_DOUBLES)
    .goes_by_address(PACKAGE_BY_ADDRESS)
    .inputs(&[
        Input::Of(&[1, 2, 3, 0]),
        Input::Of(&[0, 1, 2, 3]),
        Input::Of(&[1, 0]),
        Input::Of(&[0, 1, 2]),
        Input::Of(&[0, 1]),
        Input::Of(&[0, 1]),
        Input::Of(&[2, 0, 1, 3]),
    ])
    .setup(package_world)
    .run()
    .assert_same();
}
