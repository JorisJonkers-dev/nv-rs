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
use engine_typed::process_fields::{ai_task_manager, constructor, high_process, PROCESS_FIELDS};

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
            .goes_by_address(TASK_DOUBLES)
            .translation_calls_plainly(plain)
            .inputs(&[Input::Of(SEEDS), Input::Of(TASK_WORDS)])
            .setup(|e, case: &Case| {
                task_world(e, 0);
                vec![object(e, case.word(0)), case.word(1)]
            })
    }

    fn task_object(self, plain: &'static [u32]) -> Diff {
        self.family(&PROCESS_FIELDS)
            .goes_by_address(TASK_DOUBLES)
            .translation_calls_plainly(plain)
            .inputs(&[Input::Of(SEEDS)])
            .setup(|e, case: &Case| {
                task_world(e, 0);
                vec![object(e, case.word(0))]
            })
    }

    fn task_mob(self) -> Diff {
        self.family(&PROCESS_FIELDS)
            .goes_by_address(TASK_DOUBLES)
            .inputs(&[Input::Of(&[0, 1, 2, 3, 4]), Input::Of(&[0, 1])])
            .setup(|e, case: &Case| {
                task_world(e, case.word(1));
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
    for callee in TASK_DOUBLES
        .iter()
        .chain(&[0x008c_a440, 0x008c_a480, 0x00b0_0ec0, MOB_STEP])
    {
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
    let player = object(e, 2);
    e.mem.set_u32(0x011d_ea3c, player);
    e.mem.set_u32(SCRIPTS_ON, scripts_on);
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

#[test]
fn end_message() {
    Diff::new(entry!(
        0x008c_8190,
        ai_task_manager::end_message(Ptr<_>) -> Ptr<_>
    ))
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
    .task(&[0x008c_83a0])
    .run()
    .assert_same();
}

#[test]
fn drop_tasklet() {
    Diff::new(entry!(0x008c_83a0, ai_task_manager::drop_tasklet(Ptr<_>)))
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
