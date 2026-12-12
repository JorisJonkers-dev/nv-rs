// SPDX-License-Identifier: GPL-3.0-only
//! AnhNVSE's commands on forms: the weapon setters and the armour rating in whole points
//! (`AnhNVSE/functions/fn_inventory.h`), the encounter zones and the camera's field of view
//! (`AnhNVSE/functions/fn_misc.h`).
//!
//! Layouts (AnhNVSE's `nvse/GameForms.h` and `GameObjects.h`, the same as xNVSE's): the weapon's
//! fields are the built-in xNVSE's ([`nvse::commands::weapons::field`]); `TESObjectARMO`'s armour
//! rating, a `UInt16` stored times 100, `+0x178`; `BGSEncounterZone` owner `+0x18`, minimum level
//! (`UInt8`) `+0x1D`, flags (`UInt8`, 2: strict minimum level) `+0x1E`, level (`UInt16`) `+0x2C`;
//! `PlayerCharacter` world field of view `+0x670` and first person field of view `+0x674`
//! (floats); a form's id `+0xC` and a reference's base form `+0x20`.

use engine_core::prelude::*;
use nvse::commands::weapons::field;
use nvse::commands::{dynamic_cast, extract_float_and_form, extract_int_and_form, rtti, Read};
use nvse::{handled, CommandArgs, EvalArgs};

/// `RTTI_BGSEncounterZone` (`GameRTTI_1_4_0_525.inc`; the exe's type descriptor at `011840DC`).
pub const RTTI_ENCOUNTER_ZONE: u32 = 0x0118_40dc;
pub const ARMOR_RATING: u32 = 0x178;
pub const ZONE_OWNER: u32 = 0x18;
pub const ZONE_MIN_LEVEL: u32 = 0x1d;
pub const ZONE_FLAGS: u32 = 0x1e;
pub const ZONE_LEVEL: u32 = 0x2c;
/// `kEncounterZone_StrictMinimumLevel`.
pub const STRICT_MINIMUM_LEVEL: u8 = 2;
pub const WORLD_FOV: u32 = 0x670;
pub const FIRST_PERSON_FOV: u32 = 0x674;
/// `PlayerCharacter::GetSingleton()`: the pointer at `011DEA3C`.
pub const PLAYER: u32 = 0x011d_ea3c;
const REF_ID: u32 = 0x0c;
const BASE_FORM: u32 = 0x20;
const PLAYER_REF_ID: u32 = 0x14;

/// A weapon setter: the float and the optional item (`Extract_FloatAndForm`: a reference's base
/// form, else the calling reference's), cast to a weapon, then the float into `offset`.
fn set_weapon_float(e: &mut Engine, w: &[u32], offset: u32) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let (value, form) = extract_float_and_form(&mut *e, &a);
    if let Some(form) = form {
        let weapon = dynamic_cast(e, form, rtti::TES_FORM, rtti::TES_OBJECT_WEAP);
        if weapon != 0 {
            e.mem.set_f32(weapon + offset, value);
        }
    }
    handled(true)
}

// Translated from AnhNVSE (anhatthezoo/AnhNVSE at b9d79b2), functions/fn_inventory.h: the nine
// Cmd_SetWeapon*_Execute.
pub fn cmd_set_weapon_anim_jam_time(e: &mut Engine, w: &[u32]) -> Ret {
    set_weapon_float(e, w, field::ANIM_JAM_TIME)
}
pub fn cmd_set_weapon_anim_reload_time(e: &mut Engine, w: &[u32]) -> Ret {
    set_weapon_float(e, w, field::ANIM_RELOAD_TIME)
}
pub fn cmd_set_weapon_anim_shots_per_sec(e: &mut Engine, w: &[u32]) -> Ret {
    set_weapon_float(e, w, field::ANIM_SHOTS_PER_SEC)
}
pub fn cmd_set_weapon_fire_delay_min(e: &mut Engine, w: &[u32]) -> Ret {
    set_weapon_float(e, w, field::FIRE_DELAY_MIN)
}
pub fn cmd_set_weapon_fire_delay_max(e: &mut Engine, w: &[u32]) -> Ret {
    set_weapon_float(e, w, field::FIRE_DELAY_MAX)
}
pub fn cmd_set_weapon_rumble_duration(e: &mut Engine, w: &[u32]) -> Ret {
    set_weapon_float(e, w, field::RUMBLE_DURATION)
}
pub fn cmd_set_weapon_rumble_right_motor(e: &mut Engine, w: &[u32]) -> Ret {
    set_weapon_float(e, w, field::RUMBLE_RIGHT)
}
pub fn cmd_set_weapon_rumble_left_motor(e: &mut Engine, w: &[u32]) -> Ret {
    set_weapon_float(e, w, field::RUMBLE_LEFT)
}
pub fn cmd_set_weapon_rumble_wavelength(e: &mut Engine, w: &[u32]) -> Ret {
    set_weapon_float(e, w, field::RUMBLE_WAVELENGTH)
}

/// The armour's rating in whole points: the stored `UInt16` divided by 100 as integers.
fn whole_rating(e: &mut Engine, form: u32) -> Option<f64> {
    let armor = dynamic_cast(e, form, rtti::TES_FORM, rtti::TES_OBJECT_ARMO);
    (armor != 0).then(|| f64::from(e.mem.u16(armor + ARMOR_RATING) / 100))
}

// Translated from AnhNVSE (b9d79b2), functions/fn_inventory.h: Cmd_GetArmorARAlt_Execute (xNVSE's
// GetArmorAR with the rating divided by 100, and no console line).
pub fn cmd_get_armor_ar_alt(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if read.ok {
        if let Some(form) = nvse::commands::form_or_caller(e, read.form(0), a.this_obj) {
            if let Some(v) = whole_rating(e, form) {
                a.set_result(e, v);
            }
        }
    }
    handled(true)
}

// Cmd_GetArmorARAlt_Eval: the condition's form as given (no reference's base form), else the
// calling reference's base form.
pub fn cmd_get_armor_ar_alt_eval(e: &mut Engine, w: &[u32]) -> Ret {
    let a = EvalArgs::new(w);
    e.mem.set_f64(a.result, 0.0);
    let form = if a.arg1 != 0 {
        a.arg1
    } else if a.this_obj != 0 {
        e.mem.u32(a.this_obj + BASE_FORM)
    } else {
        return handled(true);
    };
    if let Some(v) = whole_rating(e, form) {
        e.mem.set_f64(a.result, v);
    }
    handled(true)
}

// Cmd_SetArmorARAlt_Execute: the rating stored times 100, in the `UInt16`.
pub fn cmd_set_armor_ar_alt(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let (value, form) = extract_int_and_form(&mut *e, &a);
    if let Some(form) = form {
        let armor = dynamic_cast(e, form, rtti::TES_FORM, rtti::TES_OBJECT_ARMO);
        if armor != 0 {
            e.mem
                .set_u16(armor + ARMOR_RATING, value.wrapping_mul(100) as u16);
        }
    }
    handled(true)
}

/// The encounter zone argument 0 is, cast (`DYNAMIC_CAST(form, TESForm, BGSEncounterZone)`);
/// `None` when the read fails or the form is not a zone.
fn zone_of(e: &mut Engine, a: &CommandArgs) -> (Read, Option<u32>) {
    let read = Read::of(e, a);
    let zone = if read.ok {
        let z = dynamic_cast(e, read.form(0), rtti::TES_FORM, RTTI_ENCOUNTER_ZONE);
        (z != 0).then_some(z)
    } else {
        None
    };
    (read, zone)
}

// Translated from AnhNVSE (b9d79b2), functions/fn_misc.h: Cmd_GetZoneMinLevel_Execute (-1 for no
// zone), Cmd_GetZoneMatchLevel_Execute (the strict flag; -1 for no zone),
// Cmd_GetZoneLevel_Execute (0 for no zone), Cmd_GetZoneOwner_Execute.
pub fn cmd_get_zone_min_level(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, -1.0);
    if let (_, Some(z)) = zone_of(e, &a) {
        let v = e.mem.u8(z + ZONE_MIN_LEVEL);
        a.set_result(e, f64::from(v));
    }
    handled(true)
}
pub fn cmd_get_zone_match_level(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, -1.0);
    if let (_, Some(z)) = zone_of(e, &a) {
        let strict = e.mem.u8(z + ZONE_FLAGS) & STRICT_MINIMUM_LEVEL != 0;
        a.set_result(e, f64::from(u8::from(strict)));
    }
    handled(true)
}
pub fn cmd_get_zone_level(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    if let (_, Some(z)) = zone_of(e, &a) {
        let v = e.mem.u16(z + ZONE_LEVEL);
        a.set_result(e, f64::from(v));
    }
    handled(true)
}
/// A form result: the owner's id in the result's low word (`*(UInt32*)result`), 0 for none.
pub fn cmd_get_zone_owner(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    e.mem.set_u32(a.result, 0);
    if let (_, Some(z)) = zone_of(e, &a) {
        let owner = e.mem.u32(z + ZONE_OWNER);
        if owner != 0 {
            let id = e.mem.u32(owner + REF_ID);
            e.mem.set_u32(a.result, id);
        }
    }
    handled(true)
}

// Cmd_SetZoneMinLevel_Execute: the integer read into a `UInt8` (its low byte).
pub fn cmd_set_zone_min_level(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    if let (read, Some(z)) = zone_of(e, &a) {
        e.mem.set_u8(z + ZONE_MIN_LEVEL, read.int(1, 0) as u8);
    }
    handled(true)
}

// Cmd_SetZoneOwner_Execute: no owner, or the player's reference (id 0x14), makes the player's
// base form the owner; any other form is the owner as given.
pub fn cmd_set_zone_owner(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    if let (read, Some(z)) = zone_of(e, &a) {
        let owner = read.form(1);
        let owner = if owner == 0 || e.mem.u32(owner + REF_ID) == PLAYER_REF_ID {
            let player = e.mem.u32(PLAYER);
            e.mem.u32(player + BASE_FORM)
        } else {
            owner
        };
        e.mem.set_u32(z + ZONE_OWNER, owner);
    }
    handled(true)
}

/// The player's field of view: first person for a non-zero argument, else the world's.
fn camera_fov(e: &Engine, first_person: u32) -> Option<f64> {
    let player = e.mem.u32(PLAYER);
    (player != 0).then(|| {
        let at = if first_person != 0 {
            FIRST_PERSON_FOV
        } else {
            WORLD_FOV
        };
        f64::from(e.mem.f32(player + at))
    })
}

// Translated from AnhNVSE (b9d79b2), functions/fn_misc.h: Cmd_GetCameraFOV_Execute (0 when the
// read fails or there is no player).
pub fn cmd_get_camera_fov(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if read.ok {
        if let Some(v) = camera_fov(e, read.int(0, 0)) {
            a.set_result(e, v);
        }
    }
    handled(true)
}
// Cmd_GetCameraFOV_Eval: with no player AnhNVSE sets -1 and then reads through the null player;
// here the -1 stays.
pub fn cmd_get_camera_fov_eval(e: &mut Engine, w: &[u32]) -> Ret {
    let a = EvalArgs::new(w);
    let v = camera_fov(e, a.arg1).unwrap_or(-1.0);
    e.mem.set_f64(a.result, v);
    handled(true)
}
