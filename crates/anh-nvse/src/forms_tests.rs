// SPDX-License-Identifier: GPL-3.0-only
//! The form commands through their records (`fn_inventory.h`, `fn_misc.h`).

use crate::forms::*;
use crate::math_tests::op;
use crate::test_support::{call, call_from, engine, eval, int, num, r, set_ref, RESULT};
use engine_core::prelude::*;
use fork_catalogue::{covers, ids};
use nvse::commands::weapons::field;

const WEAPON: u32 = 0x0300_3000;
const ARMOR: u32 = 0x0300_3800;
const REFERENCE: u32 = 0x0300_4000;
const ZONE: u32 = 0x0300_4800;
const FACTION: u32 = 0x0300_5000;
const PLAYER_REF: u32 = 0x0300_5800;
const PLAYER_BASE: u32 = 0x0300_6000;

fn setup() -> Engine {
    let mut e = engine();
    e.map(0x011d_e000, 0x1000);
    e.mem.set_u8(WEAPON + 4, 0x28);
    e.mem.set_u8(ARMOR + 4, 0x18);
    e.mem.set_u8(ZONE + 4, 0x61);
    e.mem.set_u8(FACTION + 4, 0x08);
    e.mem.set_u32(FACTION + 0xc, 0x0001_2345);
    e.mem.set_u8(REFERENCE + 4, 0x3a);
    e.mem.set_u32(REFERENCE + 0x20, WEAPON);
    e.mem.set_u32(PLAYER_REF + 0xc, 0x14);
    e.mem.set_u32(PLAYER_REF + 0x20, PLAYER_BASE);
    e.mem.set_u32(PLAYER_BASE + 0xc, 0x7);
    e.mem.set_u32(PLAYER, PLAYER_REF);
    e
}

/// Each setter writes its field of the weapon given or of the calling reference's base form; a form that is not a weapon is left alone.
#[test]
fn the_weapon_setters_write_their_fields() {
    covers(&[
        ids::extenders::anh_nvse::SETWEAPONANIMJAMTIME,
        ids::extenders::anh_nvse::SETWEAPONANIMRELOADTIME,
        ids::extenders::anh_nvse::SETWEAPONANIMSHOTSPERSEC,
        ids::extenders::anh_nvse::SETWEAPONFIREDELAYMIN,
        ids::extenders::anh_nvse::SETWEAPONFIREDELAYMAX,
        ids::extenders::anh_nvse::SETWEAPONRUMBLEDURATION,
        ids::extenders::anh_nvse::SETWEAPONRUMBLERIGHTMOTOR,
        ids::extenders::anh_nvse::SETWEAPONRUMBLELEFTMOTOR,
        ids::extenders::anh_nvse::SETWEAPONRUMBLEWAVELENGTH,
    ]);
    let mut e = setup();
    for (name, at) in [
        ("SetWeaponAnimJamTime", field::ANIM_JAM_TIME),
        ("SetWeaponAnimReloadTime", field::ANIM_RELOAD_TIME),
        ("SetWeaponAnimShotsPerSec", field::ANIM_SHOTS_PER_SEC),
        ("SetWeaponFireDelayMin", field::FIRE_DELAY_MIN),
        ("SetWeaponFireDelayMax", field::FIRE_DELAY_MAX),
        ("SetWeaponRumbleDuration", field::RUMBLE_DURATION),
        ("SetWeaponRumbleRightMotor", field::RUMBLE_RIGHT),
        ("SetWeaponRumbleLeftMotor", field::RUMBLE_LEFT),
        ("SetWeaponRumbleWavelength", field::RUMBLE_WAVELENGTH),
    ] {
        set_ref(&mut e, 1, WEAPON);
        assert_eq!(
            call(&mut e, op(name), &[num(1.5), r(1)]),
            (1, 0.0),
            "{name}"
        );
        assert_eq!(e.mem.f32(WEAPON + at), 1.5, "{name}");
        // A reference is no object ID: the read fails and nothing is written.
        set_ref(&mut e, 1, REFERENCE);
        call(&mut e, op(name), &[num(2.5), r(1)]);
        assert_eq!(e.mem.f32(WEAPON + at), 1.5, "{name} given a reference");
        call_from(&mut e, op(name), REFERENCE, 0.0, &[num(3.5)]);
        assert_eq!(
            e.mem.f32(WEAPON + at),
            3.5,
            "{name} on the calling reference"
        );
        set_ref(&mut e, 1, ARMOR);
        call(&mut e, op(name), &[num(9.0), r(1)]);
        assert_eq!(e.mem.f32(ARMOR + at), 0.0, "{name} on armour");
    }
}

/// The stored rating divided by 100 as integers, as a command and as a condition; the setter
/// stores times 100 in the 16-bit field.
#[test]
fn the_armour_rating_in_whole_points() {
    covers(&[
        ids::extenders::anh_nvse::GETARMORARALT,
        ids::extenders::anh_nvse::SETARMORARALT,
    ]);
    let mut e = setup();
    e.mem.set_u16(ARMOR + ARMOR_RATING, 1550);
    set_ref(&mut e, 1, ARMOR);
    assert_eq!(call(&mut e, op("GetArmorARAlt"), &[r(1)]), (1, 15.0));
    assert_eq!(eval(&mut e, op("GetArmorARAlt"), 0, ARMOR), 15.0);
    assert_eq!(eval(&mut e, op("GetArmorARAlt"), 0, WEAPON), 0.0);
    assert_eq!(eval(&mut e, op("GetArmorARAlt"), 0, 0), 0.0);
    set_ref(&mut e, 1, WEAPON);
    assert_eq!(call(&mut e, op("GetArmorARAlt"), &[r(1)]).1, 0.0);
    set_ref(&mut e, 1, ARMOR);
    call(&mut e, op("SetArmorARAlt"), &[int(42), r(1)]);
    assert_eq!(e.mem.u16(ARMOR + ARMOR_RATING), 4200);
    call(&mut e, op("SetArmorARAlt"), &[int(700), r(1)]);
    assert_eq!(e.mem.u16(ARMOR + ARMOR_RATING), (70_000u32 & 0xffff) as u16);
}

/// The zone's fields read and written; a form that is not a zone answers -1, -1, 0 and no owner.
#[test]
fn the_encounter_zone_commands() {
    covers(&[
        ids::extenders::anh_nvse::GETZONEMINLEVEL,
        ids::extenders::anh_nvse::GETZONEMATCHLEVEL,
        ids::extenders::anh_nvse::GETZONEOWNER,
        ids::extenders::anh_nvse::GETZONELEVEL,
        ids::extenders::anh_nvse::SETZONEMINLEVEL,
        ids::extenders::anh_nvse::SETZONEOWNER,
    ]);
    let mut e = setup();
    e.mem.set_u8(ZONE + ZONE_MIN_LEVEL, 12);
    e.mem.set_u8(ZONE + ZONE_FLAGS, STRICT_MINIMUM_LEVEL | 1);
    e.mem.set_u16(ZONE + ZONE_LEVEL, 30);
    e.mem.set_u32(ZONE + ZONE_OWNER, FACTION);
    set_ref(&mut e, 1, ZONE);
    assert_eq!(call(&mut e, op("GetZoneMinLevel"), &[r(1)]).1, 12.0);
    assert_eq!(call(&mut e, op("GetZoneMatchLevel"), &[r(1)]).1, 1.0);
    assert_eq!(call(&mut e, op("GetZoneLevel"), &[r(1)]).1, 30.0);
    call(&mut e, op("GetZoneOwner"), &[r(1)]);
    assert_eq!(e.mem.u32(RESULT), 0x0001_2345);
    call(&mut e, op("SetZoneMinLevel"), &[r(1), int(0x1_05)]);
    assert_eq!(e.mem.u8(ZONE + ZONE_MIN_LEVEL), 5);
    // No owner, or the player's reference: the player's base form.
    call(&mut e, op("SetZoneOwner"), &[r(1)]);
    assert_eq!(e.mem.u32(ZONE + ZONE_OWNER), PLAYER_BASE);
    set_ref(&mut e, 2, FACTION);
    call(&mut e, op("SetZoneOwner"), &[r(1), r(2)]);
    assert_eq!(e.mem.u32(ZONE + ZONE_OWNER), FACTION);
    set_ref(&mut e, 2, PLAYER_REF);
    call(&mut e, op("SetZoneOwner"), &[r(1), r(2)]);
    assert_eq!(e.mem.u32(ZONE + ZONE_OWNER), PLAYER_BASE);
    e.mem.set_u8(ZONE + ZONE_FLAGS, 1);
    assert_eq!(call(&mut e, op("GetZoneMatchLevel"), &[r(1)]).1, 0.0);

    set_ref(&mut e, 1, FACTION);
    assert_eq!(call(&mut e, op("GetZoneMinLevel"), &[r(1)]).1, -1.0);
    assert_eq!(call(&mut e, op("GetZoneMatchLevel"), &[r(1)]).1, -1.0);
    assert_eq!(call(&mut e, op("GetZoneLevel"), &[r(1)]).1, 0.0);
    call(&mut e, op("GetZoneOwner"), &[r(1)]);
    assert_eq!(e.mem.u32(RESULT), 0);
}

/// The player's world or first person field of view, as a command and a condition.
#[test]
fn get_camera_fov_reads_the_players_two_fields() {
    covers(&[ids::extenders::anh_nvse::GETCAMERAFOV]);
    let mut e = setup();
    e.mem.set_f32(PLAYER_REF + WORLD_FOV, 75.0);
    e.mem.set_f32(PLAYER_REF + FIRST_PERSON_FOV, 55.5);
    assert_eq!(call(&mut e, op("GetCameraFOV"), &[int(0)]), (1, 75.0));
    assert_eq!(call(&mut e, op("GetCameraFOV"), &[int(1)]).1, 55.5);
    assert_eq!(eval(&mut e, op("GetCameraFOV"), 0, 1), 55.5);
    assert_eq!(eval(&mut e, op("GetCameraFOV"), 0, 0), 75.0);
    e.mem.set_u32(PLAYER, 0);
    assert_eq!(call(&mut e, op("GetCameraFOV"), &[int(1)]).1, 0.0);
    assert_eq!(eval(&mut e, op("GetCameraFOV"), 0, 1), -1.0);
}
