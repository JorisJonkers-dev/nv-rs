// SPDX-License-Identifier: GPL-3.0-only
//! The AI task manager's tasklet data classes from the Xbox PDB source unit `aitaskmanager`: their
//! constructors and destructors, and the count, end and mob messages that bracket one pass of the
//! AI over the high actors. The PC tasklet base is 0x20 bytes smaller than the Xbox one, so the
//! fields sit 0x20 below the PDB's offsets.

use super::FAMILY;
use crate::{ai, draw_f, game_update, pathing, scripts};
use engine_core::ptr::Ptr;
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
