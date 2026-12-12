// SPDX-License-Identifier: GPL-3.0-only
//! The one-field accessors of the process classes from the Xbox PDB source unit `highprocess`.
//! The field names and offsets are the Xbox PDB's, which the translations checked against the PC
//! code; a function the engine map does not name is named for the field it writes.

use super::FAMILY;
use crate::ai;
use engine_core::ptr::Ptr;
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
