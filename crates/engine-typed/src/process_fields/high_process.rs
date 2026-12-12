// SPDX-License-Identifier: GPL-3.0-only
//! The one-field accessors of the process classes from the Xbox PDB source unit `highprocess`.
//! The field names and offsets are the Xbox PDB's, which the translations checked against the PC
//! code; a function the engine map does not name is named for the field it writes.

use super::FAMILY;
use crate::{ai, dispatch};
use engine_core::ptr::Ptr;
use engine_core::typed::leaf;
use engine_core::x87::x87_quiet_bits;
use engine_core::{typed_call, Engine};

/// The word at `this + offset`.
#[inline]
fn word(e: &Engine, this: Ptr, offset: u32) -> u32 {
    e.mem.u32(this.addr().wrapping_add(offset))
}

/// `value` stored as the word at `this + offset`.
#[inline]
fn set_word(e: &mut Engine, this: Ptr, offset: u32, value: u32) {
    e.mem.set_u32(this.addr().wrapping_add(offset), value);
}

/// The float at `this + offset` as the x87 loads it: a signalling NaN comes out quiet.
#[inline]
fn float(e: &Engine, this: Ptr, offset: u32) -> f32 {
    f32::from_bits(x87_quiet_bits(word(e, this, offset)))
}

// Typed from 00407800
/// `MiddleHighProcess::SetSavedAcquireObject`: `pSavedAcquireObject` (+0x68).
pub fn set_saved_acquire_object(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x68, value.addr());
}

// Typed from 00502c90
/// `MiddleLowProcess::SetPackageEvaluateHour`: `iHourPackageEvaluated` (+0xb4).
pub fn set_package_evaluate_hour(e: &mut Engine, this: Ptr, value: i32) {
    set_word(e, this, 0xb4, value.cast_unsigned());
}

// Typed from 00505e50
/// `MiddleHighProcess::SetLastIdlePlayed`: `pLastIdlePlayed` (+0x10c).
pub fn set_last_idle_played(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x10c, value.addr());
}

// Typed from 005075f0
/// `LowProcess::SetDeathTime`: `fDeathTime` (+0xa8), through the x87's load and store.
pub fn set_death_time(e: &mut Engine, this: Ptr, value: f32) {
    set_word(e, this, 0xa8, x87_quiet_bits(value.to_bits()));
}

// Typed from 0051f510
/// `HighProcess::GetDialogTarget`: `pDialogTarget` (+0x370).
pub fn dialog_target(e: &mut Engine, this: Ptr) -> Ptr {
    Ptr::new(word(e, this, 0x370))
}

// Typed from 0051f530
/// The setter of `pDialogTarget` (+0x370); the engine map has no name for it.
pub fn set_dialog_target(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x370, value.addr());
}

// Typed from 0051f550
/// `MiddleHighProcess::GetHeadNode`: `pHeadNode` (+0x218).
pub fn head_node(e: &mut Engine, this: Ptr) -> Ptr {
    Ptr::new(word(e, this, 0x218))
}

// Typed from 00521630
/// `MiddleHighProcess::GetLastHitData`: `pLastHitData` (+0x240).
pub fn last_hit_data(e: &mut Engine, this: Ptr) -> Ptr {
    Ptr::new(word(e, this, 0x240))
}

// Typed from 00521650
/// The setter of `bIronSights` (+0x228; no engine-map name): the exe stores a whole word, so the
/// byte after it, `iAnimActionSuccess`'s first, is written too.
pub fn set_iron_sights_word(e: &mut Engine, this: Ptr, value: u32) {
    set_word(e, this, 0x228, value);
}

// Typed from 00521670
/// The setter of `iMovementAnimations` (+0x22c; no engine-map name).
pub fn set_movement_animations(e: &mut Engine, this: Ptr, value: u32) {
    set_word(e, this, 0x22c, value);
}

// Typed from 00521690
/// The setter of `pListItemstoEquipUnequip` (+0x230; no engine-map name).
pub fn set_items_to_equip_or_unequip(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x230, value.addr());
}

// Typed from 005216b0
/// The setter of `fRadiationDelta` (+0x234; no engine-map name), copied as a word.
pub fn set_radiation_delta(e: &mut Engine, this: Ptr, value: u32) {
    set_word(e, this, 0x234, value);
}

// Typed from 005216d0
/// The setter of `fRadiationMagicDelta` (+0x238; no engine-map name), copied as a word.
pub fn set_radiation_magic_delta(e: &mut Engine, this: Ptr, value: u32) {
    set_word(e, this, 0x238, value);
}

// Typed from 005216f0
/// The setter of `fRadiationWaterDelta` (+0x23c; no engine-map name), copied as a word.
pub fn set_radiation_water_delta(e: &mut Engine, this: Ptr, value: u32) {
    set_word(e, this, 0x23c, value);
}

// Typed from 00521710
/// `MiddleHighProcess::SetHeadAnims`: `pAnimFace` (+0x250).
pub fn set_head_anims(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x250, value.addr());
}

// Typed from 005224a0
/// `MiddleHighProcess::GetFaceNode`: `pFaceNode` (+0x248).
pub fn face_node(e: &mut Engine, this: Ptr) -> Ptr {
    Ptr::new(word(e, this, 0x248))
}

// Typed from 005a29b0
/// `MiddleHighProcess::GetLastIdlePlayed`: `pLastIdlePlayed` (+0x10c).
pub fn last_idle_played(e: &mut Engine, this: Ptr) -> Ptr {
    Ptr::new(word(e, this, 0x10c))
}

// Typed from 005a8060
/// `LowProcess::SetNumberOfItemsActivated`: `iNumberItemsActivate` (+0x58).
pub fn set_number_of_items_activated(e: &mut Engine, this: Ptr, value: i32) {
    set_word(e, this, 0x58, value.cast_unsigned());
}

// Typed from 005c8a30
/// `MiddleHighProcess::SetBSBound`: `pBSBound` (+0x224).
pub fn set_bs_bound(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x224, value.addr());
}

// Typed from 005f7590
/// `MiddleHighProcess::GetCurrentAmmo`: `pAmmo` (+0x118).
pub fn current_ammo(e: &mut Engine, this: Ptr) -> Ptr {
    Ptr::new(word(e, this, 0x118))
}

// Typed from 005f8bd0
/// `MiddleHighProcess::SetCommandingActor`: `pCommandingActor` (+0x158).
pub fn set_commanding_actor(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x158, value.addr());
}

// Typed from 005f9b50
/// `MiddleHighProcess::GetCommandingActor`: `pCommandingActor` (+0x158).
pub fn commanding_actor(e: &mut Engine, this: Ptr) -> Ptr {
    Ptr::new(word(e, this, 0x158))
}

// Typed from 006214b0
/// `HighProcess::GetCurrentProcessIdle`: `pIdleToPlay` (+0x350).
pub fn current_process_idle(e: &mut Engine, this: Ptr) -> Ptr {
    Ptr::new(word(e, this, 0x350))
}

// Typed from 006286d0
/// `LowProcess::GetNumberOfItemsActivated`: `iNumberItemsActivate` (+0x58).
pub fn number_of_items_activated(e: &mut Engine, this: Ptr) -> i32 {
    word(e, this, 0x58).cast_signed()
}

// Typed from 00645c40
/// `MiddleHighProcess::GetScriptRefractionPower`: `fScriptRefractPower` (+0x174), in ST0.
pub fn script_refraction_power(e: &mut Engine, this: Ptr) -> f32 {
    float(e, this, 0x174)
}

// Typed from 00649b80
/// `MiddleHighProcess::GetIsSummonedCreature`: `bSummonedCreature` (+0x18b).
pub fn is_summoned_creature(e: &mut Engine, this: Ptr) -> u8 {
    e.mem.u8(this.addr().wrapping_add(0x18b))
}

// Typed from 006546c0
/// `MiddleHighProcess::SetIdleDoneOnce`: `bDoneOnce` (+0xe0).
pub fn set_idle_done_once(e: &mut Engine, this: Ptr, value: u8) {
    e.mem.set_u8(this.addr().wrapping_add(0xe0), value);
}

// Typed from 00673400
/// `LowProcess::SetSecondGenericLocation`: `pGenericSecondLocation` (+0x48).
pub fn set_second_generic_location(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x48, value.addr());
}

// Typed from 007ac9d0
/// `MiddleHighProcess::SetWeaponEnchantmentVisuals`: `pCurrentWeaponEffect` (+0x16c).
pub fn set_weapon_enchantment_visuals(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x16c, value.addr());
}

// Typed from 00812870
/// `LowProcess::GetEssentialDownTimer`: `fEssentialDownTimer` (+0xa4), in ST0.
pub fn essential_down_timer(e: &mut Engine, this: Ptr) -> f32 {
    float(e, this, 0xa4)
}

// ---- `LowProcess`'s flag byte (`m_uFlags`, +0x30) ------------------------------------------

/// The flag bits (Xbox PDB names of their accessors).
const FLAG_TARGET_ACTIVATED: u8 = 0x01;
const FLAG_ACTION_COMPLETE: u8 = 0x02;
const FLAG_AGGRESSOR: u8 = 0x04;
const FLAG_ALERT: u8 = 0x08;
const FLAG_FOLLOWER: u8 = 0x10;
const FLAG_PACKAGE_DONE_ONCE: u8 = 0x20;
const FLAG_LOCKED_LOCATION: u8 = 0x80;

/// The flag setter `008d7e00` (the AI family's).
#[inline]
fn set_flag(e: &mut Engine, this: Ptr, on: u8, mask: u8) {
    typed_call!(
        ai::FAMILY,
        0x008d_7e00,
        ai::actor_update::set_low_process_flag(e, this, on, mask)
    );
}

/// The flag test `008d7e60` (this family's).
#[inline]
fn flag(e: &mut Engine, this: Ptr, mask: u8) -> bool {
    typed_call!(FAMILY, 0x008d_7e60, has_flag(e, this, mask))
}

// Typed from 008d7e60
/// Whether any bit of `mask` is set in `m_uFlags` (+0x30); the engine map has no name for it.
pub fn has_flag(e: &mut Engine, this: Ptr, mask: u8) -> bool {
    e.mem.u8(this.addr().wrapping_add(0x30)) & mask != 0
}

// Typed from 008d7de0
/// `LowProcess::SetCurrentActionComplete`: flag 0x02.
pub fn set_current_action_complete(e: &mut Engine, this: Ptr, on: u8) {
    set_flag(e, this, on, FLAG_ACTION_COMPLETE);
}

// Typed from 008d7e40
/// `LowProcess::GetCurrentActionComplete`: flag 0x02.
pub fn current_action_complete(e: &mut Engine, this: Ptr) -> bool {
    flag(e, this, FLAG_ACTION_COMPLETE)
}

// Typed from 008d7e80
/// `LowProcess::IsAFollower`: flag 0x10.
pub fn is_a_follower(e: &mut Engine, this: Ptr) -> bool {
    flag(e, this, FLAG_FOLLOWER)
}

// Typed from 008d7ea0
/// `LowProcess::SetFollower`: flag 0x10.
pub fn set_follower(e: &mut Engine, this: Ptr, on: u8) {
    set_flag(e, this, on, FLAG_FOLLOWER);
}

// Typed from 008d7ec0
/// `LowProcess::GetIsAggressor`: flag 0x04.
pub fn is_aggressor(e: &mut Engine, this: Ptr) -> bool {
    flag(e, this, FLAG_AGGRESSOR)
}

// Typed from 008d7f00
/// `LowProcess::SetEssentialDownTimer`: `fEssentialDownTimer` (+0xa4), through the x87's load and
/// store.
pub fn set_essential_down_timer(e: &mut Engine, this: Ptr, value: f32) {
    set_word(e, this, 0xa4, x87_quiet_bits(value.to_bits()));
}

// Typed from 008d7fc0
/// `LowProcess::IsTargetActivated`: flag 0x01.
pub fn is_target_activated(e: &mut Engine, this: Ptr) -> bool {
    flag(e, this, FLAG_TARGET_ACTIVATED)
}

// Typed from 008d7fe0
/// `LowProcess::SetTargetActivated`: flag 0x01.
pub fn set_target_activated(e: &mut Engine, this: Ptr, on: u8) {
    set_flag(e, this, on, FLAG_TARGET_ACTIVATED);
}

// Typed from 008d8000
/// `LowProcess::IsPackageDoneOnce`: flag 0x20.
pub fn is_package_done_once(e: &mut Engine, this: Ptr) -> bool {
    flag(e, this, FLAG_PACKAGE_DONE_ONCE)
}

// Typed from 008d8020
/// `LowProcess::SetPackageDoneOnce`: flag 0x20.
pub fn set_package_done_once(e: &mut Engine, this: Ptr, on: u8) {
    set_flag(e, this, on, FLAG_PACKAGE_DONE_ONCE);
}

// Typed from 008d8040
/// `LowProcess::SetGenericLocation`: `pGenericLocation` (+0x44).
pub fn set_generic_location(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x44, value.addr());
}

// Typed from 008d8060
/// `LowProcess::GetLockedLocation`: flag 0x80.
pub fn locked_location(e: &mut Engine, this: Ptr) -> bool {
    flag(e, this, FLAG_LOCKED_LOCATION)
}

// Typed from 008d8080
/// `LowProcess::SetLockedLocation`: flag 0x80.
pub fn set_locked_location(e: &mut Engine, this: Ptr, on: u8) {
    set_flag(e, this, on, FLAG_LOCKED_LOCATION);
}

// Typed from 008d80a0
/// `LowProcess::GetAlert`: flag 0x08.
pub fn alert(e: &mut Engine, this: Ptr) -> bool {
    flag(e, this, FLAG_ALERT)
}

// Typed from 008d80c0
/// `LowProcess::SetAlert`: flag 0x08.
pub fn set_alert(e: &mut Engine, this: Ptr, on: u8) {
    set_flag(e, this, on, FLAG_ALERT);
}

// ---- `MiddleHighProcess`'s magic, weapon and package fields ------------------------------------

// Typed from 008d8100
/// `MiddleHighProcess::GetActiveEffectList`: `pActiveEffectList` (+0x1b8).
pub fn active_effect_list(e: &mut Engine, this: Ptr) -> Ptr {
    Ptr::new(word(e, this, 0x1b8))
}

// Typed from 008d8120
/// `MiddleHighProcess::GetCurrentSpell`: `pCurrentSpell` (+0x160).
pub fn current_spell(e: &mut Engine, this: Ptr) -> Ptr {
    Ptr::new(word(e, this, 0x160))
}

// Typed from 008d8140
/// `MiddleHighProcess::SetCurrentSpell`: `pCurrentSpell` (+0x160).
pub fn set_current_spell(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x160, value.addr());
}

// Typed from 008d8160
/// `MiddleHighProcess::GetDesiredTarget`: `pDesiredTarget` (+0x1bc).
pub fn desired_target(e: &mut Engine, this: Ptr) -> Ptr {
    Ptr::new(word(e, this, 0x1bc))
}

// Typed from 008d8180
/// `MiddleHighProcess::SetDesiredTarget`: `pDesiredTarget` (+0x1bc).
pub fn set_desired_target(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x1bc, value.addr());
}

// Typed from 008d81a0
/// `MiddleHighProcess::GetShouldCheckMagicNode`: `bCheckMagicNode` (+0x168).
pub fn should_check_magic_node(e: &mut Engine, this: Ptr) -> u8 {
    e.mem.u8(this.addr().wrapping_add(0x168))
}

// Typed from 008d81c0
/// `MiddleHighProcess::SetShouldCheckMagicNode`: `bCheckMagicNode` (+0x168), the argument's low
/// byte.
pub fn set_should_check_magic_node(e: &mut Engine, this: Ptr, value: u8) {
    e.mem.set_u8(this.addr().wrapping_add(0x168), value);
}

// Typed from 008d8200
/// `MiddleHighProcess::IsCurrentWeaponThrown`: `bWeaponThrown` (+0x126).
pub fn is_current_weapon_thrown(e: &mut Engine, this: Ptr) -> u8 {
    e.mem.u8(this.addr().wrapping_add(0x126))
}

// Typed from 008d8220
/// `MiddleHighProcess::IsCurrentWeaponGrenade`: `bWeaponGrenade` (+0x124).
pub fn is_current_weapon_grenade(e: &mut Engine, this: Ptr) -> u8 {
    e.mem.u8(this.addr().wrapping_add(0x124))
}

// Typed from 008d8270
/// `MiddleHighProcess::IsHeavyBodyArmorWorn`: `bHeavyArmorWorn` (+0x127).
pub fn is_heavy_body_armor_worn(e: &mut Engine, this: Ptr) -> u8 {
    e.mem.u8(this.addr().wrapping_add(0x127))
}

// Typed from 008d82b0
/// `MiddleHighProcess::IsPowerArmorHelmetWorn`: `bPowerArmorHelmet` (+0x129).
pub fn is_power_armor_helmet_worn(e: &mut Engine, this: Ptr) -> u8 {
    e.mem.u8(this.addr().wrapping_add(0x129))
}

// Typed from 008d8330
/// `MiddleHighProcess::GetAimLooking`: `fAimLooking` (+0x1d0), in ST0.
pub fn aim_looking(e: &mut Engine, this: Ptr) -> f32 {
    float(e, this, 0x1d0)
}

// Typed from 008d8380
/// `MiddleHighProcess::SetShotsToFire`: `cShotsToFire` (+0x1d8), the argument's low byte.
pub fn set_shots_to_fire(e: &mut Engine, this: Ptr, value: u8) {
    e.mem.set_u8(this.addr().wrapping_add(0x1d8), value);
}

// Typed from 008d83a0
/// `MiddleHighProcess::GetShotsToFire`: `cShotsToFire` (+0x1d8).
pub fn shots_to_fire(e: &mut Engine, this: Ptr) -> u8 {
    e.mem.u8(this.addr().wrapping_add(0x1d8))
}

// Typed from 008d7dc0
/// `LowProcess::SetItemBeingUsed`: `pItemBeingUsed` (+0x34).
pub fn set_item_being_used(e: &mut Engine, this: Ptr, item: Ptr) {
    set_word(e, this, 0x34, item.addr());
}

/// The game clock (`00435dd0`): the game time in seconds, in ST0.
const CLOCK: u32 = 0x0043_5dd0;

/// A `CombatTimer`'s start time (+0x0) and delay (+0x4).
const TIMER_START: u32 = 0x0;
const TIMER_DELAY: u32 = 0x4;

/// `LowProcess`'s `CombatTimer` (+0x38).
const COMBAT_DELAY_TIMER: u32 = 0x38;

// Typed from 008d7f20
/// `LowProcess::SetCombatDelayTimer`: starts the `CombatTimer` (+0x38) with the delay.
pub fn set_combat_delay_timer(e: &mut Engine, this: Ptr, delay: f32) {
    let timer = Ptr::new(this.addr().wrapping_add(COMBAT_DELAY_TIMER));
    typed_call!(FAMILY, 0x008d_7f40, start_combat_timer(e, timer, delay));
}

// Typed from 008d7f40
/// A `CombatTimer`'s start (unnamed in the engine map): the start time is the game clock now,
/// the delay the argument.
pub fn start_combat_timer(e: &mut Engine, timer: Ptr, delay: f32) {
    let now = e.call(CLOCK, &[]).f32();
    set_word(e, timer, TIMER_START, x87_quiet_bits(now.to_bits()));
    set_word(e, timer, TIMER_DELAY, x87_quiet_bits(delay.to_bits()));
}

// Typed from 008d7f60
/// `LowProcess::CheckCombatDelayTimer`: whether the `CombatTimer` (+0x38) has run out.
pub fn check_combat_delay_timer(e: &mut Engine, this: Ptr) -> bool {
    let timer = Ptr::new(this.addr().wrapping_add(COMBAT_DELAY_TIMER));
    typed_call!(FAMILY, 0x008d_7f80, combat_timer_ran_out(e, timer))
}

// Typed from 008d7f80
/// Whether a `CombatTimer` has run out (unnamed in the engine map): the time since its start is
/// more than its delay, false for a NaN. The x87 subtracts at extended precision, so the
/// difference is taken in `f64`.
pub fn combat_timer_ran_out(e: &mut Engine, timer: Ptr) -> bool {
    let now = e.call(CLOCK, &[]).f64();
    let elapsed = now - f64::from(float(e, timer, TIMER_START));
    f64::from(float(e, timer, TIMER_DELAY)) < elapsed
}

// Typed from 008d8240
/// `MiddleHighProcess::IsCurrentWeaponGrenadeOrMine`: whether any of `bWeaponGrenade` (+0x124),
/// `bWeaponMine` (+0x125) and `bWeaponThrown` (+0x126) is set, as their bitwise or.
pub fn is_current_weapon_grenade_or_mine(e: &mut Engine, this: Ptr) -> u8 {
    let at = this.addr();
    e.mem.u8(at.wrapping_add(0x124))
        | e.mem.u8(at.wrapping_add(0x125))
        | e.mem.u8(at.wrapping_add(0x126))
}

/// The double `pi / 180` (`01023128`).
const DEGREES_TO_RADIANS: u32 = 0x0102_3128;

// Typed from 008d8350
/// `MiddleHighProcess::AddGunDrift`: takes `amount` degrees, as radians, off `fAimLooking`
/// (+0x1d0). The x87 works in double and rounds to float at the store.
pub fn add_gun_drift(e: &mut Engine, this: Ptr, amount: f32) {
    let factor = e.global::<f64>(DEGREES_TO_RADIANS);
    let current = f64::from(e.mem.f32(this.addr().wrapping_add(0x1d0)));
    let drifted = current - f64::from(amount) * factor;
    e.mem.set_f32(
        this.addr().wrapping_add(0x1d0),
        crate::native::to_float(drifted),
    );
}

/// `MiddleHighProcess`'s `RunOncePackage` (+0xe4).
const RUN_ONCE_PACKAGE: u32 = 0xe4;
/// The run-once package's procedure index store (`0041fd00`): the word at +0xc.
const SET_PROCEDURE_INDEX: u32 = 0x0041_fd00;
/// The run-once package's procedure index add (`0049bb50`): to the word at +0xc.
const ADD_TO_PROCEDURE_INDEX: u32 = 0x0049_bb50;

// Typed from 008d8400
/// `MiddleHighProcess::SetRunOnceProcedureIndex`: sets the `RunOncePackage`'s (+0xe4) index.
pub fn set_run_once_procedure_index(e: &mut Engine, this: Ptr, value: u32) {
    let package = this.addr().wrapping_add(RUN_ONCE_PACKAGE);
    e.call(SET_PROCEDURE_INDEX, &[package, value]);
}

// Typed from 008d8440
/// `MiddleHighProcess::AddToRunOnceProcedureIndex`: adds to the `RunOncePackage`'s (+0xe4)
/// index.
pub fn add_to_run_once_procedure_index(e: &mut Engine, this: Ptr, value: u32) {
    let package = this.addr().wrapping_add(RUN_ONCE_PACKAGE);
    e.call(ADD_TO_PROCEDURE_INDEX, &[package, value]);
}

// Typed from 008d8460
/// `MiddleHighProcess::GetRunOncePackageInstanceData`: the `RunOncePackage`'s (+0xe4) instance
/// data, its word at +4.
pub fn run_once_package_instance_data(e: &mut Engine, this: Ptr) -> Ptr {
    let package = this.addr().wrapping_add(RUN_ONCE_PACKAGE);
    Ptr::new(typed_call!(
        leaf::FAMILY,
        0x0072_6070,
        leaf::word_at_4(e, package)
    ))
}

// Typed from 008d84a0
/// `MiddleHighProcess::SetCharController`: assigns the `NiPointer` `spCharController` (+0x138)
/// from a temporary `NiPointer` that holds `value`, then releases the temporary.
pub fn set_char_controller(e: &mut Engine, this: Ptr, value: Ptr) {
    let field = Ptr::new(this.addr().wrapping_add(0x138));
    e.with_stack(4, |e, temporary| {
        e.mem.set_u32(temporary.addr(), value.addr());
        typed_call!(
            ai::FAMILY,
            0x006e_5cc0,
            ai::movement::ni_pointer_assign(e, field, temporary)
        );
        typed_call!(
            dispatch::FAMILY,
            0x0045_cec0,
            dispatch::refs::release_held(e, temporary)
        );
    });
}

// Typed from 008d8500
/// `MiddleHighProcess::SetAcquireObject`: `pAcquireObject` (+0x64).
pub fn set_acquire_object(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x64, value.addr());
}

// Typed from 008d8560
/// `MiddleHighProcess::SetKnockState`: `cKnockState` (+0x13c), the argument's low byte.
pub fn set_knock_state(e: &mut Engine, this: Ptr, value: u8) {
    e.mem.set_u8(this.addr().wrapping_add(0x13c), value);
}

// Typed from 008d8580
/// `MiddleHighProcess::GetCurrentPackageSpell`: `pCurrentPackageSpell` (+0x164).
pub fn current_package_spell(e: &mut Engine, this: Ptr) -> Ptr {
    Ptr::new(word(e, this, 0x164))
}

// Typed from 008d85a0
/// `MiddleHighProcess::SetCurrentPackageSpell`: `pCurrentPackageSpell` (+0x164).
pub fn set_current_package_spell(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x164, value.addr());
}

// Typed from 008d85c0
/// `MiddleHighProcess::SetLastBoundWeapon`: `pLastBoundWeapon` (+0x15c).
pub fn set_last_bound_weapon(e: &mut Engine, this: Ptr, value: Ptr) {
    set_word(e, this, 0x15c, value.addr());
}

// Typed from 008d8600
/// `MiddleHighProcess::GetShouldRefreshMagicShadersEffects`: `bRefreshMagicShaderEffects`
/// (+0x17c).
pub fn should_refresh_magic_shader_effects(e: &mut Engine, this: Ptr) -> u8 {
    e.mem.u8(this.addr().wrapping_add(0x17c))
}

// Typed from 008d8620
/// `MiddleHighProcess::SetAlphaMult`: `fAlphaMult` (+0x170), stored through the x87.
pub fn set_alpha_mult(e: &mut Engine, this: Ptr, value: f32) {
    set_word(e, this, 0x170, x87_quiet_bits(value.to_bits()));
}

// Typed from 008d8640
/// `MiddleHighProcess::SetScriptRefractionPower`: `fScriptRefractPower` (+0x174), stored through
/// the x87.
pub fn set_script_refraction_power(e: &mut Engine, this: Ptr, value: f32) {
    set_word(e, this, 0x174, x87_quiet_bits(value.to_bits()));
}

// Typed from 008d8660
/// `MiddleHighProcess::GetIdleDoneOnce`: `bDoneOnce` (+0xe0).
pub fn idle_done_once(e: &mut Engine, this: Ptr) -> u8 {
    e.mem.u8(this.addr().wrapping_add(0xe0))
}

// Typed from 008d8680
/// `MiddleHighProcess::ClearFaceAnimationData`: `m_pFaceAnimationData` (+0x178) to null.
pub fn clear_face_animation_data(e: &mut Engine, this: Ptr) {
    set_word(e, this, 0x178, 0);
}

// Typed from 008d86a0
/// `MiddleHighProcess::SetRefreshFlareFlags`: `bRefreshFlareFlags` (+0x180) to 1.
pub fn set_refresh_flare_flags(e: &mut Engine, this: Ptr) {
    e.mem.set_u8(this.addr().wrapping_add(0x180), 1);
}

// Typed from 008d86c0
/// `MiddleHighProcess::GetPickpocketed`: `bPickPocketed` (+0x188).
pub fn pickpocketed(e: &mut Engine, this: Ptr) -> u8 {
    e.mem.u8(this.addr().wrapping_add(0x188))
}

// Typed from 008d86e0
/// `MiddleHighProcess::SetPickpocketed`: `bPickPocketed` (+0x188), the argument's low byte.
pub fn set_pickpocketed(e: &mut Engine, this: Ptr, value: u8) {
    e.mem.set_u8(this.addr().wrapping_add(0x188), value);
}

// Typed from 008d8700
/// `MiddleHighProcess::SetForceNextUpdate`: `bForceNextUpdate` (+0x18d), the argument's low byte.
pub fn set_force_next_update(e: &mut Engine, this: Ptr, value: u8) {
    e.mem.set_u8(this.addr().wrapping_add(0x18d), value);
}

/// The message queue's lock word (+4): 0 free, 1 taken.
const QUEUE_LOCK: u32 = 4;

/// The try-lock around one virtual call of a `BSTCommonMessageQueue`: takes the lock (0 to 1),
/// makes the call with `message` and gives the lock back (1 to 0); false when the lock was
/// taken.
fn try_locked_vcall(e: &mut Engine, this: Ptr, slot: u32, message: Ptr) -> bool {
    let lock = Ptr::new(this.addr().wrapping_add(QUEUE_LOCK));
    let previous = typed_call!(
        dispatch::FAMILY,
        0x0043_b460,
        dispatch::refs::compare_exchange(e, lock, 0, 1)
    );
    if previous != 0 {
        return false;
    }
    typed_call!(leaf::FAMILY, 0x0040_fbe0, leaf::nothing(e));
    let result = e.vcall(this.addr(), slot, &[message.addr()]).bool();
    typed_call!(leaf::FAMILY, 0x0040_fbe0, leaf::nothing(e));
    typed_call!(
        dispatch::FAMILY,
        0x0043_b460,
        dispatch::refs::compare_exchange(e, lock, 1, 0)
    );
    result
}

// Typed from 006ec0d0
/// `BSTCommonMessageQueue<ActorPathingMessage>::TryPush`: the virtual `Push` (vtable +0x14) under
/// the queue's try-lock.
pub fn actor_pathing_queue_try_push(e: &mut Engine, this: Ptr, message: Ptr) -> bool {
    try_locked_vcall(e, this, 0x14, message)
}

// Typed from 006ec390
/// `BSTCommonMessageQueue<ActorPathingMessage>::TryPop`: the virtual `Pop` (vtable +0x18) under
/// the queue's try-lock.
pub fn actor_pathing_queue_try_pop(e: &mut Engine, this: Ptr, message: Ptr) -> bool {
    try_locked_vcall(e, this, 0x18, message)
}
