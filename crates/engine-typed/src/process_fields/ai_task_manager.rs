// SPDX-License-Identifier: GPL-3.0-only
//! The AI task manager's tasklet data classes from the Xbox PDB source unit `aitaskmanager`: their
//! constructors and destructors, and the count, end and mob messages that bracket one pass of the
//! AI over the high actors. The PC tasklet base is 0x20 bytes smaller than the Xbox one, so the
//! fields sit 0x20 below the PDB's offsets.

use super::FAMILY;
use crate::{
    ai, ai_queries, crt, dispatch, draw, draw_f, extra_data, game_update, native, pathing, scene,
    scripts,
};
use engine_core::ptr::Ptr;
use engine_core::typed::leaf;
use engine_core::x87::x87_quiet_bits;
use engine_core::{typed_call, Engine};

/// The player character's pointer (`011dea3c`).
const PLAYER_CHARACTER: u32 = 0x011d_ea3c;

/// The critical sections the task data hold across a pass: `011dfbe8`, `011dfc04` and
/// `011dfc38`.
const LOCK_FBE8: u32 = 0x011d_fbe8;
const LOCK_FC04: u32 = 0x011d_fc04;
const LOCK_FC38: u32 = 0x011d_fc38;

/// The vtables: `MobileObjectTaskletData` and the six task data classes.
const VTABLE_MOBILE_OBJECT_TASKLET_DATA: u32 = 0x0108_5748;
const VTABLE_DETECTION: u32 = 0x0108_5728;
const VTABLE_ANIMATION: u32 = 0x0108_5768;
const VTABLE_ACTOR_UPDATE: u32 = 0x0108_5788;
const VTABLE_PACKAGE_UPDATE: u32 = 0x0108_57a8;
const VTABLE_ACTORS_SCRIPT: u32 = 0x0108_57c8;
const VTABLE_MOVEMENT: u32 = 0x0108_57e8;

/// The message queue's constructor (`008ca440`: queue, shared object) and destructor
/// (`008ca480`), and the `BSXenonTaskletData` base's destructor (`00b00ec0`).
const MESSAGE_QUEUE_NEW: u32 = 0x008c_a440;
const MESSAGE_QUEUE_DROP: u32 = 0x008c_a480;
const TASKLET_BASE_DROP: u32 = 0x00b0_0ec0;

/// The message queue (+0x1c), the mob list (+0x18), the high actor count (+0x30) and the end
/// type (+0x34) of `MobileObjectTaskletData`.
const QUEUE: u32 = 0x1c;
const MOB_LIST: u32 = 0x18;
const HIGH_ACTOR_COUNT: u32 = 0x30;
const END_TYPE: u32 = 0x34;

/// `Actor::bProcessMe` (+0xbc) and the virtual `IsActor` (vtable +0x100).
const PROCESS_ME: u32 = 0xbc;
const SLOT_IS_ACTOR: u32 = 0x100;

/// `value` stored as the word at `this + offset`.
#[inline]
fn set_word(e: &mut Engine, this: Ptr, offset: u32, value: u32) {
    e.mem.set_u32(this.addr().wrapping_add(offset), value);
}

/// The word at `this + offset` plus one.
#[inline]
fn count_up(e: &mut Engine, this: Ptr, offset: u32) {
    let at = this.addr().wrapping_add(offset);
    let value = e.mem.u32(at).wrapping_add(1);
    e.mem.set_u32(at, value);
}

/// `EnterCriticalSection` on one of the task locks (`004538a0`, 0 for its second word).
pub(super) fn enter(e: &mut Engine, lock: u32) {
    typed_call!(
        game_update::FAMILY,
        0x0045_38a0,
        game_update::tes_helpers::enter_lock(e, Ptr::new(lock), 0)
    );
}

/// `LeaveCriticalSection` on one of the task locks (`004538c0`).
pub(super) fn leave(e: &mut Engine, lock: u32) {
    typed_call!(
        game_update::FAMILY,
        0x0045_38c0,
        game_update::tes_helpers::leave_lock(e, Ptr::new(lock))
    );
}

/// `operator delete` (`00401030`) when bit 0 of `flags` is set.
pub(super) fn delete_if(e: &mut Engine, this: Ptr, flags: u32) {
    if flags & 1 != 0 {
        typed_call!(
            draw_f::FAMILY,
            0x0040_1030,
            draw_f::memory::operator_delete(e, this)
        );
    }
}

/// Whether `mob` is non-null and an actor (its virtual `IsActor`).
fn is_actor(e: &mut Engine, mob: Ptr) -> bool {
    !mob.is_null() && e.vcall(mob.addr(), SLOT_IS_ACTOR, &[]).bool()
}

/// Whether the actor `mob` is flagged `bProcessMe`.
fn process_me(e: &Engine, mob: Ptr) -> bool {
    e.mem.u8(mob.addr().wrapping_add(PROCESS_ME)) != 0
}

// Typed from 008c8190
/// A `MobileObjectMessage` (unnamed in the engine map) set to an end message: type 2, count 0, no
/// mob. Returns `message`.
pub fn end_message(e: &mut Engine, message: Ptr) -> Ptr {
    set_word(e, message, 0x0, 2);
    set_word(e, message, 0x4, 0);
    set_word(e, message, 0x8, 0);
    message
}

// Typed from 008c82e0
/// `MobileObjectTaskletData`'s constructor (unnamed in the engine map): the `BSXenonTaskletData`
/// base, this class's vtable, no mob list, the message queue (+0x1c) over `shared`, and the high
/// actor count and end type cleared. Returns `this`.
pub fn mobile_object_tasklet_data_new(e: &mut Engine, this: Ptr, shared: u32) -> Ptr {
    typed_call!(
        pathing::FAMILY,
        0x006c_7850,
        pathing::search::win32_tasklet_data_new(e, this)
    );
    set_word(e, this, 0, VTABLE_MOBILE_OBJECT_TASKLET_DATA);
    set_word(e, this, MOB_LIST, 0);
    e.call(
        MESSAGE_QUEUE_NEW,
        &[this.addr().wrapping_add(QUEUE), shared],
    );
    set_word(e, this, HIGH_ACTOR_COUNT, 0);
    set_word(e, this, END_TYPE, 0);
    this
}

// Typed from 008c8370
/// `MobileObjectTaskletData`'s scalar deleting destructor (vtable slot 0 of `01085748`):
/// [`drop_tasklet`], then `operator delete` for bit 0 of `flags`. Returns `this`.
pub fn mobile_object_tasklet_data_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x008c_83a0, drop_tasklet(e, this));
    delete_if(e, this, flags);
    this
}

// Typed from 008c83a0
/// The destructor body the tasklet classes share (unnamed in the engine map): the message queue
/// (+0x1c), then the `BSXenonTaskletData` base.
pub fn drop_tasklet(e: &mut Engine, this: Ptr) {
    e.call(MESSAGE_QUEUE_DROP, &[this.addr().wrapping_add(QUEUE)]);
    e.call(TASKLET_BASE_DROP, &[this.addr()]);
}

// Typed from 008c82a0
/// `DetectionTaskData`'s constructor (unnamed in the engine map): the tasklet base, the detection
/// vtable, `fNumber` (+0x38) and `iUpdated` (+0x3c) cleared. Returns `this`.
pub fn detection_task_data_new(e: &mut Engine, this: Ptr, shared: u32) -> Ptr {
    typed_call!(
        FAMILY,
        0x008c_82e0,
        mobile_object_tasklet_data_new(e, this, shared)
    );
    set_word(e, this, 0, VTABLE_DETECTION);
    set_word(e, this, 0x38, 0);
    set_word(e, this, 0x3c, 0);
    this
}

// Typed from 008c8400
/// `DetectionTaskData::_scalar_deleting_destructor_`: [`drop_detection_task_data`], then
/// `operator delete` for bit 0 of `flags`. Returns `this`.
pub fn detection_task_data_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x008c_8430, drop_detection_task_data(e, this));
    delete_if(e, this, flags);
    this
}

// Typed from 008c8430
/// `DetectionTaskData`'s destructor body (unnamed in the engine map): its vtable back, then
/// [`drop_tasklet`].
pub fn drop_detection_task_data(e: &mut Engine, this: Ptr) {
    set_word(e, this, 0, VTABLE_DETECTION);
    typed_call!(FAMILY, 0x008c_83a0, drop_tasklet(e, this));
}

// Typed from 008c8450
/// `DetectionTaskData::HandleCountMessage`: `fNumber` (+0x38) and `iUpdated` (+0x3c) cleared, then
/// the locks `011dfc04` and `011dfbe8` entered. The count isn't read.
pub fn detection_task_data_count(e: &mut Engine, this: Ptr, _count: u32) {
    set_word(e, this, 0x38, 0);
    set_word(e, this, 0x3c, 0);
    enter(e, LOCK_FC04);
    enter(e, LOCK_FBE8);
}

// Typed from 008c8490
/// `DetectionTaskData::HandleEndMessage`: the player's auto-aim actor updated
/// (`PlayerCharacter::UpdateAutoAimActor`), then the locks `011dfc04` and `011dfbe8` left. The
/// end type isn't read.
pub fn detection_task_data_end(e: &mut Engine, _this: Ptr, _end_type: u32) {
    let player = e.mem.u32(PLAYER_CHARACTER);
    typed_call!(
        game_update::FAMILY,
        0x0096_4260,
        game_update::aim::update_auto_aim_actor(e, player)
    );
    leave(e, LOCK_FC04);
    leave(e, LOCK_FBE8);
}

/// The detection step's data: the float cap of the random delay (`0101712c`), 0.0 as a double
/// (`01012060`), the object `0047c850` is asked about (`011de45c`), the fader manager's pointer
/// (`011d8804`), and the settings for "close to the player" (`011ccf94`) and the detection level
/// that tells the player (`011d13c8`).
const DELAY_CAP: u32 = 0x0101_712c;
const ZERO: u32 = 0x0101_2060;
const DETECTION_OBJECT: u32 = 0x011d_e45c;
const FADER_MANAGER: u32 = 0x011d_8804;
const SETTING_CLOSE: u32 = 0x011c_cf94;
const SETTING_DETECTED: u32 = 0x011d_13c8;

/// The untyped callees of the detection step: a random float in a range (`00476b70`), the distance
/// between two references (`005723b0`), the removal from the player's perceived actors
/// (`00967350`), the fader's alpha (`007014e0`), the detection level (`008a0d10`), the two attack
/// tests (`008b06d0`, `008bc700`), the extra data's check (`00705cf0`) and the player's report of
/// a detected actor (`00966f20`).
const RANDOM_RANGE: u32 = 0x0047_6b70;
const DISTANCE: u32 = 0x0057_23b0;
const FORGET_ACTOR: u32 = 0x0096_7350;
const FADER_ALPHA: u32 = 0x0070_14e0;
const DETECTION_LEVEL: u32 = 0x008a_0d10;
const SHOULD_ATTACK: u32 = 0x008b_06d0;
const IS_HOSTILE: u32 = 0x008b_c700;
const EXTRA_CHECK: u32 = 0x0070_5cf0;
const REPORT_DETECTED: u32 = 0x0096_6f20;

/// The extra data list of a reference (`004181e0`) plus `offset`.
fn extra_data_at(e: &mut Engine, reference: Ptr, offset: u32) -> u32 {
    let list = typed_call!(
        extra_data::FAMILY,
        0x0041_81e0,
        extra_data::access::save_form(e, reference.addr())
    );
    list.wrapping_add(offset)
}

// Typed from 008c84c0
/// `DetectionTaskData::HandleMobMessage`: first a random delay in `[0, d]`, with `d` the float at
/// +0xc of `011f6394` times the high actor count (+0x30) capped at `0101712c`. Then, for an actor
/// flagged `bProcessMe` that its extra data (+0x30, vtable +0x20) doesn't hide, that isn't the
/// player and that `0047c850` lets through: when its vtable +0x2b4 isn't below 0.0 (a NaN isn't),
/// or `00437bd0` or its vtable +0x22c (with 0) answers true, a negative +0x2b4 drops it from the
/// player's perceived actors and its vtable +0x2b8 runs; else, with the fader's alpha at most 0.0,
/// [`detect_against_player`]. `iUpdated` (+0x3c) counts every actor; a null mob or one that is no
/// actor counts nothing.
pub fn detection_task_data_mob(e: &mut Engine, this: Ptr, mob: Ptr) {
    let count = e.mem.u32(this.addr().wrapping_add(HIGH_ACTOR_COUNT));
    let scale = typed_call!(
        scripts::FAMILY,
        0x0084_d030,
        scripts::run::float_at_c(e, Ptr::new(TASK_SCALE))
    );
    let delay = native::to_float(native::mul64(scale, f64::from(count)));
    let cap = f32::from_bits(x87_quiet_bits(e.mem.u32(DELAY_CAP)));
    let delay = typed_call!(
        draw_f::FAMILY,
        0x0040_ebd0,
        draw_f::helpers::float_min(e, delay, cap)
    );
    let delay = e
        .call(RANDOM_RANGE, &[0.0f32.to_bits(), delay.to_bits()])
        .f32();
    if !is_actor(e, mob) {
        return;
    }
    if process_me(e, mob) {
        let hidden_by = extra_data_at(e, mob, 0x30);
        if !e.vcall(hidden_by, 0x20, &[]).bool() {
            let player = Ptr::new(e.mem.u32(PLAYER_CHARACTER));
            let distance = e.call(DISTANCE, &[mob.addr(), player.addr(), 0, 0]).f32();
            let object = e.mem.u32(DETECTION_OBJECT);
            if mob != player
                && !typed_call!(
                    draw::FAMILY,
                    0x0047_c850,
                    draw::shapes::answers_false(e, object)
                )
            {
                detect(e, mob, player, distance, delay);
            }
        }
    }
    count_up(e, this, 0x3c);
}

/// Whether `value` compares below the double at `01012060` (0.0): false for a NaN.
fn below_zero(e: &Engine, value: f64) -> bool {
    value < e.global::<f64>(ZERO)
}

/// The middle of [`detection_task_data_mob`] for an actor it goes on with.
fn detect(e: &mut Engine, actor: Ptr, player: Ptr, distance: f32, delay: f32) {
    let value = e.vcall(actor.addr(), 0x2b4, &[]).f64();
    let idle = !below_zero(e, value)
        || typed_call!(
            extra_data::FAMILY,
            0x0043_7bd0,
            extra_data::nodes::objects_p2::fn_00437bd0(e, actor)
        )
        || e.vcall(actor.addr(), 0x22c, &[0]).bool();
    if idle {
        let value = e.vcall(actor.addr(), 0x2b4, &[]).f64();
        if below_zero(e, value) {
            e.call(FORGET_ACTOR, &[player.addr(), actor.addr()]);
        }
        e.vcall(actor.addr(), 0x2b8, &[]);
        return;
    }
    let fader = e.mem.u32(FADER_MANAGER);
    let alpha = e.call(FADER_ALPHA, &[fader, 1]).f64();
    if alpha <= e.global::<f64>(ZERO) {
        detect_against_player(e, actor, player, distance, delay);
    }
}

/// The detection proper: the delay handed to the actor (vtable +0x2b0), then, when the actor's
/// process (vtable +0x70) takes it, the detection level against the player (`008a0d10`, with two
/// flag bytes it sets and the actor's sneaking byte), whether the actor is hostile (`008b06d0`,
/// `008bc700`, else for an attack state of 0 or 1 the extra data's check and its frame word), the
/// insertion close to the player when nearer than `011ccf94`, and the report to the player: a
/// level of at least `011d13c8` reports it (0), a set flag byte reports it (1), else the player
/// forgets it.
fn detect_against_player(e: &mut Engine, actor: Ptr, player: Ptr, distance: f32, delay: f32) {
    let delay = x87_quiet_bits(delay.to_bits());
    e.vcall(actor.addr(), 0x2b0, &[delay]);
    let process = typed_call!(leaf::FAMILY, 0x008d_8520, leaf::word_at_68(e, actor));
    if !e.vcall(process, 0x70, &[actor.addr()]).bool() {
        return;
    }
    // The exe's locals: two flag bytes the level sets, and the attack state word.
    e.with_stack(8, |e, locals| {
        let flag_a = locals.addr();
        let flag_b = locals.addr().wrapping_add(1);
        let attack_state = locals.addr().wrapping_add(4);
        e.mem.set_u8(flag_a, 0);
        let sneaking = typed_call!(
            ai_queries::FAMILY,
            0x0049_3bb0,
            ai_queries::queries::byte_at_104(e, actor.addr())
        );
        e.mem.set_u8(flag_b, 0);
        let level = e
            .call(
                DETECTION_LEVEL,
                &[
                    player.addr(),
                    1,
                    actor.addr(),
                    flag_a,
                    u32::from(sneaking),
                    0,
                    0,
                    flag_b,
                ],
            )
            .i32();
        e.mem.set_u32(attack_state, 0);
        let hostile = e
            .call(
                SHOULD_ATTACK,
                &[actor.addr(), player.addr(), 0, attack_state, 0],
            )
            .bool()
            || e.call(IS_HOSTILE, &[actor.addr(), player.addr()]).bool()
            || (e.mem.u32(attack_state) <= 1 && extra_says_hostile(e, actor));
        let close = typed_call!(
            game_update::FAMILY,
            0x0040_3e20,
            game_update::readers::setting_float(e, SETTING_CLOSE)
        );
        if e.mem.f32(close) > distance {
            typed_call!(
                ai::FAMILY,
                0x0096_e3c0,
                ai::process_lists::insert_close_to_player(e, Ptr::new(PROCESS_LISTS), actor.addr())
            );
        }
        let detected = typed_call!(
            game_update::FAMILY,
            0x0040_3e20,
            game_update::readers::setting_float(e, SETTING_DETECTED)
        );
        let hostile = u32::from(hostile);
        if f64::from(e.mem.f32(detected)) <= f64::from(level) {
            e.call(REPORT_DETECTED, &[player.addr(), actor.addr(), hostile, 0]);
        } else if e.mem.u8(flag_b) != 0 || e.mem.u8(flag_a) != 0 {
            e.call(REPORT_DETECTED, &[player.addr(), actor.addr(), hostile, 1]);
        } else {
            e.call(FORGET_ACTOR, &[player.addr(), actor.addr()]);
        }
    });
}

/// The extra data's say on hostility (+0x90): its check (`00705cf0`), then its frame word
/// (`00825c00`) not 0.
fn extra_says_hostile(e: &mut Engine, actor: Ptr) -> bool {
    let extra = extra_data_at(e, actor, 0x90);
    if !e.call(EXTRA_CHECK, &[extra]).bool() {
        return false;
    }
    let extra = extra_data_at(e, actor, 0x90);
    typed_call!(
        scene::FAMILY,
        0x0082_5c00,
        scene::frame::word_at_14(e, Ptr::new(extra))
    ) != 0
}

// Typed from 008c8830
/// `AnimationTaskData`'s constructor (unnamed in the engine map): the tasklet base and the
/// animation vtable. Returns `this`.
pub fn animation_task_data_new(e: &mut Engine, this: Ptr, shared: u32) -> Ptr {
    typed_call!(
        FAMILY,
        0x008c_82e0,
        mobile_object_tasklet_data_new(e, this, shared)
    );
    set_word(e, this, 0, VTABLE_ANIMATION);
    this
}

// Typed from 008c8860
/// `AnimationTaskData::_scalar_deleting_destructor_`: [`drop_animation_task_data`], then
/// `operator delete` for bit 0 of `flags`. Returns `this`.
pub fn animation_task_data_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x008c_8890, drop_animation_task_data(e, this));
    delete_if(e, this, flags);
    this
}

// Typed from 008c8890
/// `AnimationTaskData`'s destructor body (unnamed in the engine map): its vtable back, then
/// [`drop_tasklet`].
pub fn drop_animation_task_data(e: &mut Engine, this: Ptr) {
    set_word(e, this, 0, VTABLE_ANIMATION);
    typed_call!(FAMILY, 0x008c_83a0, drop_tasklet(e, this));
}

// Typed from 008c88b0
/// `AnimationTaskData::HandleCountMessage`: the locks `011dfc38` and `011dfc04` entered. The count
/// isn't read.
pub fn animation_task_data_count(e: &mut Engine, _this: Ptr, _count: u32) {
    enter(e, LOCK_FC38);
    enter(e, LOCK_FC04);
}

// Typed from 008c88e0
/// `AnimationTaskData::HandleEndMessage`: the locks `011dfc04` and `011dfc38` left. The end type
/// isn't read.
pub fn animation_task_data_end(e: &mut Engine, _this: Ptr, _end_type: u32) {
    leave(e, LOCK_FC04);
    leave(e, LOCK_FC38);
}

/// Whether a mob that is no actor takes the animation step (`00574900`).
const MOB_ANIMATES: u32 = 0x0057_4900;

// Typed from 008c8910
/// `AnimationTaskData::HandleMobMessage`: the animation step (vtable +0x268, with 0.0) for an
/// actor flagged `bProcessMe`, or for a mob that is no actor and that `00574900` passes. A null
/// mob does nothing.
pub fn animation_task_data_mob(e: &mut Engine, _this: Ptr, mob: Ptr) {
    let step = if is_actor(e, mob) {
        process_me(e, mob)
    } else {
        !mob.is_null() && e.call(MOB_ANIMATES, &[mob.addr()]).bool()
    };
    if step {
        e.vcall(mob.addr(), 0x268, &[0.0f32.to_bits()]);
    }
}

// Typed from 008c89a0
/// `ActorUpdateTaskData`'s constructor (unnamed in the engine map): the tasklet base, the actor
/// update vtable and `iUpdated` (+0x38) cleared. Returns `this`.
pub fn actor_update_task_data_new(e: &mut Engine, this: Ptr, shared: u32) -> Ptr {
    typed_call!(
        FAMILY,
        0x008c_82e0,
        mobile_object_tasklet_data_new(e, this, shared)
    );
    set_word(e, this, 0, VTABLE_ACTOR_UPDATE);
    set_word(e, this, 0x38, 0);
    this
}

// Typed from 008c89d0
/// `ActorUpdateTaskData::_scalar_deleting_destructor_`: [`drop_actor_update_task_data`], then
/// `operator delete` for bit 0 of `flags`. Returns `this`.
pub fn actor_update_task_data_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x008c_8a00, drop_actor_update_task_data(e, this));
    delete_if(e, this, flags);
    this
}

// Typed from 008c8a00
/// `ActorUpdateTaskData`'s destructor body (unnamed in the engine map): its vtable back, then
/// [`drop_tasklet`].
pub fn drop_actor_update_task_data(e: &mut Engine, this: Ptr) {
    set_word(e, this, 0, VTABLE_ACTOR_UPDATE);
    typed_call!(FAMILY, 0x008c_83a0, drop_tasklet(e, this));
}

// Typed from 008c8a20
/// `ActorUpdateTaskData::HandleCountMessage`: `iUpdated` (+0x38) cleared and the lock `011dfc38`
/// entered. The count isn't read.
pub fn actor_update_task_data_count(e: &mut Engine, this: Ptr, _count: u32) {
    set_word(e, this, 0x38, 0);
    enter(e, LOCK_FC38);
}

// Typed from 008c8a50
/// `ActorUpdateTaskData::HandleEndMessage`: the lock `011dfc38` left. The end type isn't read.
pub fn actor_update_task_data_end(e: &mut Engine, _this: Ptr, _end_type: u32) {
    leave(e, LOCK_FC38);
}

// Typed from 008c8a70
/// `ActorUpdateTaskData::HandleMobMessage`: for an actor, its update (vtable +0x2f8, with 0.0)
/// when it is flagged `bProcessMe`, and `iUpdated` (+0x38) counted either way. A null mob or one
/// that is no actor does nothing.
pub fn actor_update_task_data_mob(e: &mut Engine, this: Ptr, mob: Ptr) {
    if !is_actor(e, mob) {
        return;
    }
    if process_me(e, mob) {
        e.vcall(mob.addr(), 0x2f8, &[0.0f32.to_bits()]);
    }
    count_up(e, this, 0x38);
}

// Typed from 008c8ae0
/// `PackageUpdateTaskData`'s constructor (unnamed in the engine map): the tasklet base, the package
/// update vtable and its counters `iPackageUpdated` (+0x3c) and `iActorsProcessed` (+0x40)
/// cleared. Returns `this`.
pub fn package_update_task_data_new(e: &mut Engine, this: Ptr, shared: u32) -> Ptr {
    typed_call!(
        FAMILY,
        0x008c_82e0,
        mobile_object_tasklet_data_new(e, this, shared)
    );
    set_word(e, this, 0, VTABLE_PACKAGE_UPDATE);
    set_word(e, this, 0x3c, 0);
    set_word(e, this, 0x40, 0);
    this
}

// Typed from 008c8b20
/// `PackageUpdateTaskData::_scalar_deleting_destructor_`: [`drop_package_update_task_data`], then
/// `operator delete` for bit 0 of `flags`. Returns `this`.
pub fn package_update_task_data_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x008c_8b50, drop_package_update_task_data(e, this));
    delete_if(e, this, flags);
    this
}

// Typed from 008c8b50
/// `PackageUpdateTaskData`'s destructor body (unnamed in the engine map): its vtable back, then
/// [`drop_tasklet`].
pub fn drop_package_update_task_data(e: &mut Engine, this: Ptr) {
    set_word(e, this, 0, VTABLE_PACKAGE_UPDATE);
    typed_call!(FAMILY, 0x008c_83a0, drop_tasklet(e, this));
}

// Typed from 008c8b70
/// `PackageUpdateTaskData::HandleCountMessage`: its two counters (+0x3c, +0x40) cleared, the reset
/// flag `011e01dd` cleared, the player's byte at +0x5f8 cleared, and the lock `011dfbe8` entered.
/// The count isn't read.
pub fn package_update_task_data_count(e: &mut Engine, this: Ptr, _count: u32) {
    set_word(e, this, 0x3c, 0);
    set_word(e, this, 0x40, 0);
    typed_call!(
        ai::FAMILY,
        0x008c_8bd0,
        ai::process_lists::clear_level_0_byte(e)
    );
    let player = Ptr::new(e.mem.u32(PLAYER_CHARACTER));
    typed_call!(FAMILY, 0x008c_8bb0, set_byte_5f8(e, player, 0));
    enter(e, LOCK_FBE8);
}

// Typed from 008c8bb0
/// The byte at +0x5f8 (unnamed in the engine map; the player character's, at its callers).
pub fn set_byte_5f8(e: &mut Engine, this: Ptr, value: u8) {
    e.mem.set_u8(this.addr().wrapping_add(0x5f8), value);
}

/// The amount a resting player's actors get back (`010162c0`), and the untyped callees of the
/// package update: a reference's extra data list (`005d43c0`), a list's append (`00905820`), the
/// follow test (`008bc860`), the list push of a local (`005ae3d0`) and the 8-byte list's
/// constructor (`0096a2d0`).
const RESTORE_AMOUNT: u32 = 0x0101_62c0;
const EXTRA_LIST: u32 = 0x005d_43c0;
const LIST_APPEND: u32 = 0x0090_5820;
const MAY_FOLLOW: u32 = 0x008b_c860;
const LIST_PUSH: u32 = 0x005a_e3d0;
const LIST_NEW: u32 = 0x0096_a2d0;

/// The current process type of `mob` (`00931850`).
fn process_type(e: &mut Engine, mob: Ptr) -> i32 {
    typed_call!(
        ai::FAMILY,
        0x0093_1850,
        ai::mobile_object::current_process_type(e, mob)
    )
}

/// The process of `mob` (`008d8520`: its word at +0x68).
fn process_of(e: &mut Engine, mob: Ptr) -> u32 {
    typed_call!(leaf::FAMILY, 0x008d_8520, leaf::word_at_68(e, mob))
}

// Typed from 008c8be0
/// `PackageUpdateTaskData::HandleMobMessage`: nothing for a null mob, one with the form flags
/// 0x200000, 0x20 or 0x800, one without a process or one whose process type isn't 0, or an actor
/// not flagged `bProcessMe`. An actor `008b0520` finds due is handed to its process (vtable +0x24)
/// and counted in `iActorsProcessed` (+0x40), its process's package step set to 1; anything else
/// gets its package update (vtable +0x25c, with 0.0), counted in `iPackageUpdated` (+0x3c). With
/// the player sleeping or resting, the actor gets health and fatigue back by `010162c0`. A process
/// type other than 0 afterwards clears the mob list (+0x18). Then, unless the actor went to its
/// process, [`drop_strays`].
pub fn package_update_task_data_mob(e: &mut Engine, this: Ptr, mob: Ptr) {
    if mob.is_null()
        || typed_call!(leaf::FAMILY, 0x0057_6d30, leaf::form_flag_200000(e, mob))
        || typed_call!(leaf::FAMILY, 0x0044_0d80, leaf::form_flag_20(e, mob))
        || typed_call!(leaf::FAMILY, 0x0044_0da0, leaf::form_flag_800(e, mob))
        || process_of(e, mob) == 0
        || process_type(e, mob) != 0
    {
        return;
    }
    let actor = if is_actor(e, mob) { mob } else { Ptr::NULL };
    if !actor.is_null() && !process_me(e, actor) {
        return;
    }
    let handed_over = !actor.is_null()
        && typed_call!(
            ai::FAMILY,
            0x008b_0520,
            ai::process_lists::package_check_due(e, actor)
        );
    if handed_over {
        let process = process_of(e, actor);
        e.vcall(process, 0x24, &[actor.addr(), 0]);
        count_up(e, this, 0x40);
        let process = Ptr::new(process_of(e, actor));
        typed_call!(
            ai::FAMILY,
            0x008c_8fd0,
            ai::process_lists::set_package_step(e, process, 1)
        );
    } else {
        e.vcall(mob.addr(), 0x25c, &[0.0f32.to_bits()]);
        count_up(e, this, 0x3c);
    }
    if !actor.is_null() {
        let player = Ptr::new(e.mem.u32(PLAYER_CHARACTER));
        if typed_call!(
            ai::FAMILY,
            0x0094_df60,
            ai::movement::is_sleeping_or_resting(e, player)
        ) {
            let amount = f32::from_bits(x87_quiet_bits(e.mem.u32(RESTORE_AMOUNT)));
            typed_call!(
                ai::FAMILY,
                0x0088_b510,
                ai::actor_update::restore_health(e, actor, amount)
            );
            let amount = f32::from_bits(x87_quiet_bits(e.mem.u32(RESTORE_AMOUNT)));
            typed_call!(
                ai::FAMILY,
                0x0088_b5a0,
                ai::actor_update::restore_fatigue(e, actor, amount)
            );
        }
    }
    if process_type(e, mob) != 0 {
        set_word(e, this, MOB_LIST, 0);
    }
    if !handed_over {
        drop_strays(e, mob, actor);
    }
}

/// The list at +0xc of the mob's followers object (`00422700` on its extra data list): the entries
/// that are neither null, the player nor ones `008bc860` lets follow `actor` are removed from the
/// mob's followers (`00422690`), over two temporary lists (a copy, then the strays); when the list
/// is empty afterwards (`008256d0`), the followers extra goes too (`00422720`).
fn drop_strays(e: &mut Engine, mob: Ptr, actor: Ptr) {
    let owner = if e.call(EXTRA_LIST, &[mob.addr()]).u32() != 0 {
        let extra = e.call(EXTRA_LIST, &[mob.addr()]).u32();
        typed_call!(
            dispatch::FAMILY,
            0x0042_2700,
            dispatch::extra::followers(e, Ptr::new(extra))
        )
        .addr()
    } else {
        0
    };
    if owner == 0 {
        return;
    }
    let strays = new_list(e);
    let copy = new_list(e);
    let mut node = e.mem.u32(owner.wrapping_add(0xc));
    while let Some(slot) = item_slot(e, node) {
        e.call(LIST_APPEND, &[copy, slot]);
        node = typed_call!(leaf::FAMILY, 0x0072_6070, leaf::word_at_4(e, node));
    }
    let mut node = copy;
    while let Some(slot) = item_slot(e, node) {
        let item = e.mem.u32(slot);
        let player = e.mem.u32(PLAYER_CHARACTER);
        if item != 0 && item != player && !e.call(MAY_FOLLOW, &[item, actor.addr()]).bool() {
            e.with_stack(4, |e, local| {
                e.mem.set_u32(local.addr(), item);
                e.call(LIST_PUSH, &[strays, local.addr()]);
            });
        }
        node = typed_call!(leaf::FAMILY, 0x0072_6070, leaf::word_at_4(e, node));
    }
    let mut node = strays;
    while let Some(slot) = item_slot(e, node) {
        let item = e.mem.u32(slot);
        let extra = e.call(EXTRA_LIST, &[mob.addr()]).u32();
        typed_call!(
            extra_data::FAMILY,
            0x0042_2690,
            extra_data::followers::remove_follower(e, extra, item)
        );
        node = typed_call!(leaf::FAMILY, 0x0072_6070, leaf::word_at_4(e, node));
    }
    for list in [strays, copy] {
        let list = Ptr::new(list);
        typed_call!(
            scene::FAMILY,
            0x0047_0470,
            scene::containers::list_clear(e, list)
        );
        if !list.is_null() {
            typed_call!(
                scene::FAMILY,
                0x0047_02f0,
                scene::containers::list_delete(e, list, 1)
            );
        }
    }
    let list = e.mem.u32(owner.wrapping_add(0xc));
    if typed_call!(leaf::FAMILY, 0x0082_56d0, leaf::both_words_zero(e, list)) {
        let extra = e.call(EXTRA_LIST, &[mob.addr()]).u32();
        typed_call!(
            extra_data::FAMILY,
            0x0042_2720,
            extra_data::followers::remove_follower_extra(e, extra)
        );
    }
}

/// A list node's item slot (`006815c0`, asked twice as the exe does), or `None` at a null node or
/// an empty item.
fn item_slot(e: &mut Engine, node: u32) -> Option<u32> {
    if node == 0 {
        return None;
    }
    let slot = typed_call!(leaf::FAMILY, 0x0068_15c0, leaf::same_word(e, node));
    if e.mem.u32(slot) == 0 {
        return None;
    }
    Some(typed_call!(
        leaf::FAMILY,
        0x0068_15c0,
        leaf::same_word(e, node)
    ))
}

/// `new` of an 8-byte list (`operator new`, then `0096a2d0`), 0 when `new` fails.
fn new_list(e: &mut Engine) -> u32 {
    let list = typed_call!(crt::FAMILY, 0x0040_1000, crt::crt_a::operator_new(e, 8));
    if list.is_null() {
        0
    } else {
        e.call(LIST_NEW, &[list.addr()]).u32()
    }
}

/// The object (`011f6394`) whose float at +0xc times the package update's end.
const TASK_SCALE: u32 = 0x011f_6394;
/// The process lists (`011e0e80`).
const PROCESS_LISTS: u32 = 0x011e_0e80;

// Typed from 008c8ff0
/// `PackageUpdateTaskData::HandleEndMessage`: the float at +0xc of `011f6394` handed to the process
/// lists' removal of excess dead (`00977130`), then the lock `011dfbe8` left. The end type isn't
/// read.
pub fn package_update_task_data_end(e: &mut Engine, _this: Ptr, _end_type: u32) {
    let scale = typed_call!(
        scripts::FAMILY,
        0x0084_d030,
        scripts::run::float_at_c(e, Ptr::new(TASK_SCALE))
    );
    let scale = crate::native::to_float(scale);
    typed_call!(
        ai::FAMILY,
        0x0097_7130,
        ai::process_lists::remove_excess_dead(e, Ptr::new(PROCESS_LISTS), scale)
    );
    leave(e, LOCK_FBE8);
}

// Typed from 008c9020
/// `ActorsScriptTaskData`'s constructor (unnamed in the engine map): the tasklet base, the actors
/// script vtable and `iScriptsRun` (+0x3c) cleared. Returns `this`.
pub fn actors_script_task_data_new(e: &mut Engine, this: Ptr, shared: u32) -> Ptr {
    typed_call!(
        FAMILY,
        0x008c_82e0,
        mobile_object_tasklet_data_new(e, this, shared)
    );
    set_word(e, this, 0, VTABLE_ACTORS_SCRIPT);
    set_word(e, this, 0x3c, 0);
    this
}

// Typed from 008c9050
/// `ActorsScriptTaskData::_scalar_deleting_destructor_`: [`drop_actors_script_task_data`], then
/// `operator delete` for bit 0 of `flags`. Returns `this`.
pub fn actors_script_task_data_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x008c_9080, drop_actors_script_task_data(e, this));
    delete_if(e, this, flags);
    this
}

// Typed from 008c9080
/// `ActorsScriptTaskData`'s destructor body (unnamed in the engine map): its vtable back, then
/// [`drop_tasklet`].
pub fn drop_actors_script_task_data(e: &mut Engine, this: Ptr) {
    set_word(e, this, 0, VTABLE_ACTORS_SCRIPT);
    typed_call!(FAMILY, 0x008c_83a0, drop_tasklet(e, this));
}

// Typed from 008c90a0
/// `ActorsScriptTaskData::HandleCountMessage`: `iScriptsRun` (+0x3c) cleared, then the locks
/// `011dfc38`, `011dfc04` and `011dfbe8` entered. The count isn't read.
pub fn actors_script_task_data_count(e: &mut Engine, this: Ptr, _count: u32) {
    set_word(e, this, 0x3c, 0);
    enter(e, LOCK_FC38);
    enter(e, LOCK_FC04);
    enter(e, LOCK_FBE8);
}

// Typed from 008c90e0
/// `ActorsScriptTaskData::HandleEndMessage`: the locks `011dfbe8`, `011dfc04` and `011dfc38` left.
/// The end type isn't read.
pub fn actors_script_task_data_end(e: &mut Engine, _this: Ptr, _end_type: u32) {
    leave(e, LOCK_FBE8);
    leave(e, LOCK_FC04);
    leave(e, LOCK_FC38);
}

/// `Script::GetProcessScripts` (`005ac740`): whether scripts run.
const PROCESS_SCRIPTS: u32 = 0x005a_c740;

// Typed from 008c9110
/// `ActorsScriptTaskData::HandleMobMessage`: for an actor, while scripts run, the reference's
/// script (`TESObjectREFR::RunScript`), counted in `iScriptsRun` (+0x3c).
pub fn actors_script_task_data_mob(e: &mut Engine, this: Ptr, mob: Ptr) {
    if !is_actor(e, mob) {
        return;
    }
    if e.call(PROCESS_SCRIPTS, &[]).bool() {
        typed_call!(
            game_update::FAMILY,
            0x0056_5870,
            game_update::scripts::reference_run_script(e, mob.addr())
        );
        count_up(e, this, 0x3c);
    }
}

// Typed from 008c9170
/// `MovementTaskData`'s constructor: the tasklet base, the movement vtable and `iUpdated` (+0x38)
/// cleared. Returns `this`.
pub fn movement_task_data_new(e: &mut Engine, this: Ptr, shared: u32) -> Ptr {
    typed_call!(
        FAMILY,
        0x008c_82e0,
        mobile_object_tasklet_data_new(e, this, shared)
    );
    set_word(e, this, 0, VTABLE_MOVEMENT);
    set_word(e, this, 0x38, 0);
    this
}

// Typed from 008c91a0
/// `MovementTaskData`'s scalar deleting destructor: [`drop_movement_task_data`], then
/// `operator delete` for bit 0 of `flags`. Returns `this`.
pub fn movement_task_data_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x008c_91d0, drop_movement_task_data(e, this));
    delete_if(e, this, flags);
    this
}

// Typed from 008c91d0
/// `MovementTaskData`'s destructor: its vtable back, then [`drop_tasklet`].
pub fn drop_movement_task_data(e: &mut Engine, this: Ptr) {
    set_word(e, this, 0, VTABLE_MOVEMENT);
    typed_call!(FAMILY, 0x008c_83a0, drop_tasklet(e, this));
}

// Typed from 008c91f0
/// `MovementTaskData::HandleCountMessage`: `iUpdated` (+0x38) cleared, then the locks `011dfc04`
/// and `011dfbe8` entered. The count isn't read.
pub fn movement_task_data_count(e: &mut Engine, this: Ptr, _count: u32) {
    set_word(e, this, 0x38, 0);
    enter(e, LOCK_FC04);
    enter(e, LOCK_FBE8);
}

// Typed from 008c9300
/// `MovementTaskData::HandleEndMessage`: the locks `011dfbe8` and `011dfc04` left. The end type
/// isn't read.
pub fn movement_task_data_end(e: &mut Engine, _this: Ptr, _end_type: u32) {
    leave(e, LOCK_FBE8);
    leave(e, LOCK_FC04);
}

/// The player's sleeping or resting test (`0094df60`), the movement updates of a mob that is no
/// actor: the one for vtable +0x224 (`009bec10`) and for +0x220 (`009ae580`).
const MOB_MOVE_A: u32 = 0x009b_ec10;
const MOB_MOVE_B: u32 = 0x009a_e580;

// Typed from 008c9220
/// `MovementTaskData::HandleMobMessage`: for an actor flagged `bProcessMe`, its movement update
/// (vtable +0x348, with 0.0 and whether the player sleeps or rests); for a mob that is no actor,
/// the update its vtable +0x224 or else +0x220 asks for (with 0.0). `iUpdated` (+0x38) counted
/// either way; a null mob is no actor and its virtual call stops.
pub fn movement_task_data_mob(e: &mut Engine, this: Ptr, mob: Ptr) {
    if !is_actor(e, mob) {
        if e.vcall(mob.addr(), 0x224, &[]).bool() {
            e.call(MOB_MOVE_A, &[mob.addr(), 0]);
        } else if e.vcall(mob.addr(), 0x220, &[]).bool() {
            e.call(MOB_MOVE_B, &[mob.addr(), 0]);
        }
    } else if process_me(e, mob) {
        let player = Ptr::new(e.mem.u32(PLAYER_CHARACTER));
        let sleeping = typed_call!(
            ai::FAMILY,
            0x0094_df60,
            ai::movement::is_sleeping_or_resting(e, player)
        );
        e.vcall(mob.addr(), 0x348, &[0, u32::from(sleeping)]);
    }
    count_up(e, this, 0x38);
}
