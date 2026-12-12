// SPDX-License-Identifier: GPL-3.0-only
//! Tests of the form setters and weapon commands that the crate's own tests do not run. Each
//! calls its command through the opcode's record, as `EvaluateLine` does, and checks the field
//! xNVSE writes (or the answer it gives), with the getter that reads it back where there is one.
//!
//! The forms lay their parts out as `TESObjectWEAP` does (xNVSE `GameForms.h`), so one weapon
//! form answers every cast the commands make on it: `DYNAMIC_CAST` answers the class bits of
//! [`cast`], each component at its offset in the weapon.

use crate::commands::rtti;
use crate::commands::test_support::*;
use crate::vars;
use engine_core::prelude::*;

/// `DYNAMIC_CAST` (`0x00EC43FB`, the same address `test_support` registers its fake cast at).
const DYNAMIC_CAST: u32 = 0x00ec_43fb;
/// `g_actorValues` (`GameRTTI`-independent exe data; `Commands_String.cpp` reads it the same way).
const ACTOR_VALUES: u32 = 0x011d_61c8;
/// `RTTI_TESIcon` (`GameRTTI_1_4_0_525.inc`, as `string.rs` names it).
const RTTI_TES_ICON: u32 = 0x0118_3200;
/// `FormHeapAlloc` and `FormHeapFree` (the exe's form heap, as the string commands call them).
const FORM_HEAP_ALLOCATE: u32 = 0x0040_1000;
const FORM_HEAP_FREE: u32 = 0x0040_1030;
/// A bump heap for the strings the commands allocate.
const HEAP: u32 = 0x0280_0000;
/// `eType_Ammo` (`TESAmmo`'s `typeID`).
const TYPE_AMMO: u8 = 0x29;
/// The form of each test's objects, all in the engine's mapped page at `0x0200_0000`.
const WEAPON: u32 = 0x0200_1000;
const REFERENCE: u32 = 0x0200_2000;
const AMMO: u32 = 0x0200_3000;
const OTHER_AMMO: u32 = 0x0200_4000;
const LIST_FORM: u32 = 0x0200_5000;
const PROJECTILE: u32 = 0x0200_6000;
const SPELL: u32 = 0x0200_7000;
const ENCHANTMENT: u32 = 0x0200_8000;
const MOD_1: u32 = 0x0200_9000;
const MOD_2: u32 = 0x0200_9800;
const MOD_3: u32 = 0x0200_a000;
const ICON: u32 = 0x0200_b000;
const BIPED: u32 = 0x0200_c000;
const ACTOR: u32 = 0x0200_d000;
const PROCESS: u32 = 0x0200_d800;
const INFO: u32 = 0x0200_dc00;
const VTABLE: u32 = 0x0200_e000;
const ACTOR_VALUE_INFO: u32 = 0x0200_f000;
/// The fake virtual function `GetWeaponInfo` answers with `INFO`.
const FN_INFO: u32 = 0x0060_0004;
/// `BaseProcess::GetWeaponInfo` (`+0x148`) and `Actor::baseProcess` (`+0x68`), as `inventory.rs`.
const GET_WEAPON_INFO: u32 = 0x148;
const BASE_PROCESS: u32 = 0x68;

/// The class bits of a weapon: `TESObjectWEAP` and the components `test_support` gives bits to
/// (weight, health, value, clip rounds, attack damage, enchantable, ammo, repair list).
const WEAPON_BITS: u64 = (1 << 8)
    | (1 << 1)
    | (1 << 2)
    | (1 << 3)
    | (1 << 6)
    | (1 << 7)
    | (1 << 11)
    | (1 << 12)
    | (1 << 13);

/// Where a weapon lays out each component the casts answer (`TESObjectWEAP`, `GameForms.h`):
/// the class bit `test_support::component` gives and the component's offset in the weapon. The
/// icon has no place in `TESObjectWEAP`, so it has this file's own class bit (50) at `+0x200`.
fn real_component(to: u32) -> Option<(u64, u32)> {
    let at = match to {
        rtti::TES_ENCHANTABLE_FORM => 0x074,
        rtti::TES_VALUE_FORM => 0x084,
        rtti::TES_WEIGHT_FORM => 0x08c,
        rtti::TES_HEALTH_FORM => 0x094,
        rtti::TES_ATTACK_DAMAGE_FORM => 0x09c,
        rtti::BGS_AMMO_FORM => 0x0a4,
        rtti::BGS_CLIP_ROUNDS_FORM => 0x0ac,
        rtti::BGS_REPAIR_ITEM_LIST => 0x0bc,
        RTTI_TES_ICON => return Some((1 << 50, 0x200)),
        _ => return None,
    };
    Some((component(to).0, at))
}

/// `DYNAMIC_CAST(object, from, to)`: the object itself or its component at [`real_component`],
/// when its class bits answer `to`; 0 otherwise.
fn cast(e: &mut Engine, a: &[u32]) -> Ret {
    let (object, to) = (a[0], a[3]);
    let (bit, at) = real_component(to).unwrap_or_else(|| component(to));
    let is = object != 0 && classes(e, object) & bit != 0;
    Ret {
        eax: if is { object + at } else { 0 },
        ..Ret::default()
    }
}

/// An engine with the command table, the cast above, the form heap and the actor-value table.
fn engine_with_forms() -> Engine {
    let mut e = engine_with_table();
    e.register(DYNAMIC_CAST, cast);
    e.map(HEAP, 0x10000);
    e.mem.set_u32(HEAP, HEAP + 0x10);
    e.register(FORM_HEAP_ALLOCATE, |e, a| {
        let at = e.mem.u32(HEAP);
        e.mem.set_u32(HEAP, at + a[0].div_ceil(4) * 4);
        Ret {
            eax: at,
            ..Ret::default()
        }
    });
    e.register(FORM_HEAP_FREE, |_, _| Ret::default());
    e.map(ACTOR_VALUES & !0xfff, 0x1000);
    e
}

/// A form at `at` (its id its address) of the type byte `kind`, with the class bits `bits`.
fn form(e: &mut Engine, at: u32, kind: u8, bits: u64) -> u32 {
    e.mem.set_u8(at + 4, kind);
    e.mem.set_u32(at + 0xc, at);
    set_classes(e, at, bits);
    at
}

/// The forms of the tests, with the script's references 1 to 10 naming them in that order: the
/// weapon, a reference to it (its base at `+0x20`), ammo, other ammo, an ammo list holding the
/// ammo, a projectile, a spell, an enchantment, an icon and a biped model.
fn scene() -> Engine {
    let mut e = engine_with_forms();
    form(&mut e, WEAPON, 0x28, WEAPON_BITS);
    form(&mut e, REFERENCE, 0x3a, 1);
    e.mem.set_u32(REFERENCE + 0x20, WEAPON);
    form(&mut e, AMMO, TYPE_AMMO, 1 << 4);
    form(&mut e, OTHER_AMMO, TYPE_AMMO, 1 << 4);
    // `kFormType_BGSListForm` (`GameForms.h`), which the form-list parameters check.
    form(&mut e, LIST_FORM, 0x55, 1 << 14);
    // The list's first node is embedded at `+0x18` (`BGSListForm::list`), holding the ammo.
    e.mem.set_u32(LIST_FORM + 0x18, AMMO);
    e.mem.set_u32(LIST_FORM + 0x1c, 0);
    form(&mut e, PROJECTILE, 0x1f, 1 << 15);
    form(&mut e, SPELL, 0x2a, 1 << 16);
    // An enchantment: a magic item that is not a spell.
    form(&mut e, ENCHANTMENT, 0x2b, 1 << 17);
    form(&mut e, MOD_1, 0x2c, 0);
    form(&mut e, MOD_2, 0x2c, 0);
    form(&mut e, MOD_3, 0x2c, 0);
    form(&mut e, ICON, 0x1d, 1 << 50);
    form(&mut e, BIPED, 0x1c, 1 << 10);
    let forms = [
        WEAPON,
        REFERENCE,
        AMMO,
        OTHER_AMMO,
        LIST_FORM,
        PROJECTILE,
        SPELL,
        ENCHANTMENT,
        ICON,
        BIPED,
    ];
    for (i, f) in forms.iter().enumerate() {
        set_script_ref(&mut e, i as u16 + 1, *f);
    }
    e
}

/// The result of a call, as a number.
fn value(e: &mut Engine, opcode: u32, args: &[Vec<u8>]) -> f64 {
    call(e, opcode, 0, args).1
}

/// The result of a call that answers a form: its id, in the result's low word.
fn form_of(e: &mut Engine, opcode: u32, args: &[Vec<u8>]) -> u32 {
    value(e, opcode, args).to_bits() as u32
}

/// The text of a call that answers a string.
fn text(e: &mut Engine, opcode: u32, args: &[Vec<u8>]) -> String {
    let (_, id) = call(e, opcode, 0, args);
    String::from_utf8_lossy(&vars::string(e, id as u32).expect("a string")).into_owned()
}

/// `Cmd_SetWeight_Execute` (`Commands_Inventory.cpp:202`): the weight of a `TESWeightForm` (in the
/// weapon at `+0x8C`, its `weight` at `+4`) or, for ammo, `TESAmmo::weight` (`+0xB8`,
/// `GameForms.h`); the form is the given one or the caller's base. GetWeight (0x1404) reads it.
#[test]
fn set_weight_writes_the_weight_of_a_weapon_and_of_ammo() {
    let mut e = scene();
    call(&mut e, 0x1407, 0, &[z(7.5), r(1)]);
    assert_eq!(e.mem.f32(WEAPON + 0x08c + 4), 7.5);
    assert_eq!(value(&mut e, 0x1404, &[r(1)]), 7.5);
    call(&mut e, 0x1407, 0, &[z(0.25), r(3)]);
    assert_eq!(e.mem.f32(AMMO + 0xb8), 0.25);
    assert_eq!(value(&mut e, 0x1404, &[r(3)]), 0.25);
    call(&mut e, 0x1407, REFERENCE, &[z(1.5)]);
    assert_eq!(e.mem.f32(WEAPON + 0x08c + 4), 1.5, "the caller's base");
}

/// `Cmd_SetHealth_Execute` (`Commands_Inventory.cpp:238`): `health` (UInt32, `+4` of the
/// `TESHealthForm` at `+0x94`), on the given form or the caller's base. GetHealth (0x1405).
#[test]
fn set_health_writes_the_health_of_the_form_or_the_callers_base() {
    let mut e = scene();
    call(&mut e, 0x1408, 0, &[n(250), r(1)]);
    assert_eq!(e.mem.u32(WEAPON + 0x094 + 4), 250);
    assert_eq!(value(&mut e, 0x1405, &[r(1)]), 250.0);
    call(&mut e, 0x1408, REFERENCE, &[n(300)]);
    assert_eq!(e.mem.u32(WEAPON + 0x094 + 4), 300, "the caller's base");
}

/// `Cmd_SetBaseItemValue_Execute` (`Commands_Inventory.cpp:221`): `value` (UInt32, `+4` of the
/// `TESValueForm` at `+0x84`) on the form as given; a reference is not resolved to its base, so
/// it changes nothing. GetBaseItemValue (0x1406) reads it.
#[test]
fn set_base_item_value_writes_the_value_and_is_not_resolved_through_a_reference() {
    let mut e = scene();
    call(&mut e, 0x1409, 0, &[r(1), n(120)]);
    assert_eq!(e.mem.u32(WEAPON + 0x084 + 4), 120);
    assert_eq!(value(&mut e, 0x1406, &[r(1)]), 120.0);
    call(&mut e, 0x1409, 0, &[r(2), n(5)]);
    assert_eq!(
        e.mem.u32(WEAPON + 0x084 + 4),
        120,
        "a reference is not a value form"
    );
}

/// `Cmd_SetRepairList_Execute` (`Commands_Inventory.cpp:1280`) stores the list at `+4` of the
/// `BGSRepairItemList` (`+0xBC` of a weapon, `GameForms.h`), on the target or the caller's base;
/// `Cmd_GetRepairList_Execute` (`Commands_Inventory.cpp:296`) answers its id, 0 for a form with
/// no repair list.
#[test]
fn repair_list_is_set_on_the_target_and_read_through_the_caller() {
    let mut e = scene();
    call(&mut e, 0x147b, 0, &[r(5), r(1)]);
    assert_eq!(e.mem.u32(WEAPON + 0x0bc + 4), LIST_FORM);
    assert_eq!(form_of(&mut e, 0x140b, &[r(1)]), LIST_FORM);
    assert_eq!(
        form_of(&mut e, 0x140b, &[r(3)]),
        0,
        "ammo has no repair list"
    );
    let (_, v) = call(&mut e, 0x140b, REFERENCE, &[]);
    assert_eq!(
        v.to_bits() as u32,
        LIST_FORM,
        "read through the caller's base"
    );
    call(&mut e, 0x147b, REFERENCE, &[r(5)]);
    assert_eq!(
        e.mem.u32(WEAPON + 0x0bc + 4),
        LIST_FORM,
        "set on the caller's base"
    );
}

/// `Cmd_GetObjectEffect_Execute` (`Commands_Inventory.cpp:2524`): the enchantment at `+4` of the
/// `TESEnchantableForm` (`+0x74` of a weapon), on the form as stored or the caller's base; a
/// reference given as the form is not resolved to its base, so it answers 0.
#[test]
fn object_effect_answers_the_enchantment_of_the_form_not_of_a_reference() {
    let mut e = scene();
    e.mem.set_u32(WEAPON + 0x074 + 4, ENCHANTMENT);
    assert_eq!(form_of(&mut e, 0x147e, &[r(1)]), ENCHANTMENT);
    assert_eq!(
        form_of(&mut e, 0x147e, &[r(2)]),
        0,
        "a reference is not enchantable"
    );
    assert_eq!(
        form_of(&mut e, 0x147e, &[r(3)]),
        0,
        "ammo has no enchantment"
    );
    let (_, v) = call(&mut e, 0x147e, REFERENCE, &[]);
    assert_eq!(v.to_bits() as u32, ENCHANTMENT, "the caller's base");
}

/// `Cmd_GetEquippedWeaponCanUseAmmo_Eval` (`Commands_Inventory.cpp:2770`, through
/// `Cmd_GetWeaponCanUseAmmo_Eval` and `Actor::GetEquippedWeapon`) for GetEquippedWeaponUsesAmmoList
/// (`Commands_Inventory.cpp:2788`): the list it is given (a form-list parameter) is what the
/// actor's equipped weapon uses when the weapon's `ammo.ammo` (`+0xA8`) is that list; ammo in its
/// place, or no equipped weapon, answer 0.
#[test]
fn equipped_weapon_uses_the_list_it_is_given() {
    let mut e = scene();
    // The actor's process answers the equipped weapon's info block, whose form is at `+8`.
    e.register(FN_INFO, |_, _| Ret {
        eax: INFO,
        ..Ret::default()
    });
    e.mem.set_u32(ACTOR + BASE_PROCESS, PROCESS);
    e.mem.set_u32(PROCESS, VTABLE);
    e.mem.set_u32(VTABLE + GET_WEAPON_INFO, FN_INFO);
    e.mem.set_u32(INFO + 8, WEAPON);
    assert_eq!(
        value(&mut e, 0x165a, &[r(5)]),
        0.0,
        "no calling actor, no answer"
    );
    e.mem.set_u32(WEAPON + 0xa4 + 4, LIST_FORM);
    assert_eq!(
        call(&mut e, 0x165a, ACTOR, &[r(5)]).1,
        1.0,
        "the weapon's list"
    );
    e.mem.set_u32(WEAPON + 0xa4 + 4, AMMO);
    assert_eq!(
        call(&mut e, 0x165a, ACTOR, &[r(5)]).1,
        0.0,
        "the weapon's ammo, not a list"
    );
    e.mem.set_u32(WEAPON + 0xa4 + 4, LIST_FORM);
    e.mem.set_u32(INFO + 8, 0);
    assert_eq!(
        call(&mut e, 0x165a, ACTOR, &[r(5)]).1,
        0.0,
        "no equipped weapon"
    );
}

/// `Cmd_GetWeaponAmmo_Execute` (`Commands_Inventory.cpp:362`) and `Cmd_SetWeaponAmmo_Execute`
/// (`Commands_Inventory.cpp:1227`): the weapon's `ammo.ammo` (`+0xA8`) takes ammo or an ammo list,
/// and anything else changes nothing; the target is the given weapon or the caller's base.
#[test]
fn weapon_ammo_takes_ammo_or_a_list_and_refuses_other_forms() {
    let mut e = scene();
    assert_eq!(form_of(&mut e, 0x140d, &[r(1)]), 0, "no ammo yet");
    call(&mut e, 0x147f, 0, &[r(3), r(1)]);
    assert_eq!(e.mem.u32(WEAPON + 0xa8), AMMO);
    assert_eq!(form_of(&mut e, 0x140d, &[r(1)]), AMMO);
    call(&mut e, 0x147f, 0, &[r(5), r(1)]);
    assert_eq!(form_of(&mut e, 0x140d, &[r(1)]), LIST_FORM, "an ammo list");
    call(&mut e, 0x147f, 0, &[r(6), r(1)]);
    assert_eq!(
        form_of(&mut e, 0x140d, &[r(1)]),
        LIST_FORM,
        "a projectile is refused"
    );
    call(&mut e, 0x147f, REFERENCE, &[r(4)]);
    assert_eq!(
        form_of(&mut e, 0x140d, &[r(1)]),
        OTHER_AMMO,
        "the caller's base"
    );
}

/// `Cmd_SetWeaponProjectile_Execute` (`Commands_Inventory.cpp:1257`): a `BGSProjectile` is stored
/// at `+0x118` of the weapon; other forms are refused. GetWeaponProjectile (0x1413) answers it.
#[test]
fn weapon_projectile_takes_a_projectile_and_refuses_ammo() {
    let mut e = scene();
    call(&mut e, 0x1485, 0, &[r(3), r(1)]);
    assert_eq!(e.mem.u32(WEAPON + 0x118), 0, "ammo is not a projectile");
    call(&mut e, 0x1485, 0, &[r(6), r(1)]);
    assert_eq!(e.mem.u32(WEAPON + 0x118), PROJECTILE);
    assert_eq!(form_of(&mut e, 0x1413, &[r(1)]), PROJECTILE);
}

/// `Cmd_SetWeaponCritEffect_Execute` (`Commands_Inventory.cpp:1180`): the magic item must be a
/// spell (`DYNAMIC_CAST` to `SpellItem`) and then becomes `criticalEffect` (`+0x1CC`); an
/// enchantment is refused. `Cmd_GetWeaponCritEffect` (0x141B) answers the spell's id.
#[test]
fn critical_effect_takes_a_spell_and_refuses_an_enchantment() {
    let mut e = scene();
    call(&mut e, 0x148d, 0, &[r(8), r(1)]);
    assert_eq!(e.mem.u32(WEAPON + 0x1cc), 0, "an enchantment is refused");
    call(&mut e, 0x148d, 0, &[r(7), r(1)]);
    assert_eq!(e.mem.u32(WEAPON + 0x1cc), SPELL);
    assert_eq!(form_of(&mut e, 0x141b, &[r(1)]), SPELL);
}

/// `Cmd_SetWeaponClipRounds_Execute` (`Commands_Inventory.cpp:1043`) stores `clipRounds` (UInt8,
/// `+4` of the `BGSClipRoundsForm` at `+0xAC`) and `Cmd_SetAttackDamage_Execute`
/// (`Commands_Inventory.cpp:1213`) stores `damage` (UInt16, `+4` of the `TESAttackDamageForm` at
/// `+0x9C`); GetWeaponClipRounds (0x140E) and GetAttackDamage (0x140F) read them back.
#[test]
fn clip_rounds_and_attack_damage_write_their_components() {
    let mut e = scene();
    call(&mut e, 0x1480, 0, &[n(30), r(1)]);
    assert_eq!(e.mem.u8(WEAPON + 0x0ac + 4), 30);
    assert_eq!(value(&mut e, 0x140e, &[r(1)]), 30.0);
    call(&mut e, 0x1481, 0, &[n(42), r(1)]);
    assert_eq!(e.mem.u16(WEAPON + 0x09c + 4), 42);
    assert_eq!(value(&mut e, 0x140f, &[r(1)]), 42.0);
}

/// The float setters (`Commands_Inventory.cpp:1060` to `1499`): each stores its value as a
/// `float` in the `TESObjectWEAP` field xNVSE writes, and its getter reads it back.
#[test]
fn float_setters_store_their_weapon_fields_and_the_getters_read_them() {
    // (setter, getter, field offset in the weapon (GameForms.h), value)
    const ROWS: [(u32, u32, u32, f32); 10] = [
        (0x1484, 0x1412, 0x108, 1.5),   // spread
        (0x1486, 0x1414, 0x110, 65.0),  // sightFOV
        (0x1487, 0x1415, 0x120, 256.0), // minRange
        (0x1488, 0x1416, 0x124, 768.0), // maxRange
        (0x148a, 0x1418, 0x138, 17.0),  // AP
        (0x148c, 0x141a, 0x1c4, 2.5),   // criticalPercent
        (0x148e, 0x141d, 0x130, 1.25),  // animAttackMult
        (0x148f, 0x1429, 0x0f8, 0.75),  // animMult
        (0x1490, 0x142a, 0x0fc, 3.0),   // reach
        (0x1497, 0x1431, 0x158, 0.5),   // aimArc
    ];
    let mut e = scene();
    for (setter, getter, at, v) in ROWS {
        call(&mut e, setter, 0, &[z(f64::from(v)), r(1)]);
        assert_eq!(e.mem.f32(WEAPON + at), v, "{setter:04x}");
        assert_eq!(value(&mut e, getter, &[r(1)]), f64::from(v), "{getter:04x}");
    }
}

/// The rest of the float setters: limb damage multiplier (`+0x168`), sight usage (`+0x170`) and
/// fire rate (`+0x134`), with their getters.
#[test]
fn more_float_setters_store_their_weapon_fields_and_the_getters_read_them() {
    const ROWS: [(u32, u32, u32, f32); 3] = [
        (0x1498, 0x1432, 0x168, 1.75),  // limbDamageMult
        (0x1499, 0x1433, 0x170, 0.5),   // sightUsage
        (0x14e5, 0x141c, 0x134, 0.125), // fireRate
    ];
    let mut e = scene();
    for (setter, getter, at, v) in ROWS {
        call(&mut e, setter, 0, &[z(f64::from(v)), r(1)]);
        assert_eq!(e.mem.f32(WEAPON + at), v, "{setter:04x}");
        assert_eq!(value(&mut e, getter, &[r(1)]), f64::from(v), "{getter:04x}");
    }
}

/// `Cmd_SetWeaponRegenRate_Execute` (`Commands_Inventory.cpp:1539`): stores `regenRate` (`+0x1A4`)
/// and answers 1; with no weapon it answers 0. GetWeaponRegenRate (0x1633) reads it back.
#[test]
fn regen_rate_setter_answers_one_for_a_weapon_and_zero_otherwise() {
    let mut e = scene();
    let (ok, answer) = call(&mut e, 0x1634, 0, &[z(0.5), r(1)]);
    assert_eq!((ok, answer), (1, 1.0));
    assert_eq!(e.mem.f32(WEAPON + 0x1a4), 0.5);
    assert_eq!(value(&mut e, 0x1633, &[r(1)]), 0.5);
    let (_, answer) = call(&mut e, 0x1634, 0, &[z(2.0), r(3)]);
    assert_eq!(answer, 0.0, "ammo is not a weapon");
}

/// The integer setters (`Commands_Inventory.cpp`: ammo use at `1115`, critical damage at `1140`,
/// projectiles at `1406`, required strength at `1453`, required skill at `1464`, resist type at
/// `1486`): each stores its field and keeps the reference's range check. Ammo use (`+0x102`,
/// UInt8), critical damage (`+0x1C0`, UInt16), projectiles (`+0x11E`, UInt8 up to 255), required
/// strength (`+0x19C`), required skill (`+0x1BC`) and resist type (`+0x16C`), UInt32 each.
#[test]
fn integer_setters_store_their_fields_and_keep_their_range_checks() {
    let mut e = scene();
    call(&mut e, 0x1489, 0, &[n(3), r(1)]);
    assert_eq!(e.mem.u8(WEAPON + 0x102), 3);
    assert_eq!(value(&mut e, 0x1417, &[r(1)]), 3.0);
    call(&mut e, 0x148b, 0, &[n(25), r(1)]);
    assert_eq!(e.mem.u16(WEAPON + 0x1c0), 25);
    assert_eq!(value(&mut e, 0x1419, &[r(1)]), 25.0);
    call(&mut e, 0x1496, 0, &[n(5), r(1)]);
    assert_eq!(e.mem.u8(WEAPON + 0x11e), 5);
    call(&mut e, 0x1496, 0, &[n(256), r(1)]);
    assert_eq!(e.mem.u8(WEAPON + 0x11e), 5, "256 is refused");
    assert_eq!(value(&mut e, 0x1430, &[r(1)]), 5.0);
    call(&mut e, 0x14be, 0, &[n(6), r(1)]);
    assert_eq!(e.mem.u32(WEAPON + 0x19c), 6);
    assert_eq!(value(&mut e, 0x14bc, &[r(1)]), 6.0);
    call(&mut e, 0x14bf, 0, &[n(40), r(1)]);
    assert_eq!(e.mem.u32(WEAPON + 0x1bc), 40);
    assert_eq!(value(&mut e, 0x14bd, &[r(1)]), 40.0);
    call(&mut e, 0x14c0, 0, &[n(7), r(1)]);
    assert_eq!(e.mem.u32(WEAPON + 0x16c), 7);
    assert_eq!(value(&mut e, 0x1426, &[r(1)]), 7.0);
}

/// `Cmd_SetWeaponFlags1_Execute` and `Cmd_SetWeaponFlags2_Execute` (`Commands_Inventory.cpp:1508`
/// and `1519`): the raw flags, `weaponFlags1` (a byte at `+0x100`) and `weaponFlags2` (a word at
/// `+0x12C`), with GetWeaponFlags1 (0x14E8) and GetWeaponFlags2 (0x14E9) reading them back.
#[test]
fn flags_setters_store_the_raw_flag_fields() {
    let mut e = scene();
    call(&mut e, 0x14ea, 0, &[n(6), r(1)]);
    assert_eq!(e.mem.u8(WEAPON + 0x100), 6);
    assert_eq!(value(&mut e, 0x14e8, &[r(1)]), 6.0);
    call(&mut e, 0x14eb, 0, &[n(0x805), r(1)]);
    assert_eq!(e.mem.u32(WEAPON + 0x12c), 0x805);
    assert_eq!(value(&mut e, 0x14e9, &[r(1)]), 2053.0);
}

/// `Cmd_GetWeaponItemMod_Execute` (`Commands_Inventory.cpp:1029`) answers `itemMod1..3` (`+0x350`
/// to `+0x358`), and `Cmd_GetWeaponItemModEffect_Execute`, `...ModValue1_Execute` and
/// `...ModValue2_Execute` (`Commands_Inventory.cpp:2970` to `3006`) answer `effectMods` (`+0x180`),
/// `value1Mod` (`+0x18C`) and `value2Mod` (`+0x1AC`) for mod 1 to 3; other numbers answer 0.
#[test]
fn item_mod_getters_answer_their_slot_and_refuse_the_rest() {
    let mut e = scene();
    let mods = [MOD_1, MOD_2, MOD_3];
    let effects = [0x10u32, 0x11, 0x12];
    let value1 = [1.5f32, 2.25, 3.0];
    let value2 = [0.5f32, 0.75, 1.25];
    for (i, slot) in [0u32, 4, 8].into_iter().enumerate() {
        e.mem.set_u32(WEAPON + 0x350 + slot, mods[i]);
        e.mem.set_u32(WEAPON + 0x180 + slot, effects[i]);
        e.mem.set_f32(WEAPON + 0x18c + slot, value1[i]);
        e.mem.set_f32(WEAPON + 0x1ac + slot, value2[i]);
    }
    for (i, which) in [1, 2, 3].into_iter().enumerate() {
        assert_eq!(form_of(&mut e, 0x14ad, &[n(which), r(1)]), mods[i]);
        assert_eq!(
            value(&mut e, 0x14f4, &[n(which), r(1)]),
            f64::from(effects[i])
        );
        assert_eq!(
            value(&mut e, 0x14f5, &[n(which), r(1)]),
            f64::from(value1[i])
        );
        assert_eq!(
            value(&mut e, 0x14f6, &[n(which), r(1)]),
            f64::from(value2[i])
        );
    }
    for which in [0, 4] {
        assert_eq!(form_of(&mut e, 0x14ad, &[n(which), r(1)]), 0);
        assert_eq!(value(&mut e, 0x14f4, &[n(which), r(1)]), 0.0);
        assert_eq!(value(&mut e, 0x14f5, &[n(which), r(1)]), 0.0);
        assert_eq!(value(&mut e, 0x14f6, &[n(which), r(1)]), 0.0);
    }
}

/// `Cmd_ActorValueToString_Execute` (`Commands_String.cpp:873`): the actor value's `infoName`
/// (`+0x38` of its `ActorValueInfo`, `GameForms.h`) for a code below `eActorVal_FalloutMax` (76);
/// "Unknown" for a code with no info or past the maximum.
#[test]
fn actor_value_to_string_names_a_known_value_and_answers_unknown_otherwise() {
    let mut e = scene();
    e.mem.set_u32(ACTOR_VALUES + 4 * 5, ACTOR_VALUE_INFO);
    e.mem
        .set_u32(ACTOR_VALUE_INFO + 0x38, ACTOR_VALUE_INFO + 0x100);
    e.mem.write(ACTOR_VALUE_INFO + 0x100, b"Agility\0");
    assert_eq!(text(&mut e, 0x158c, &[actor_value(5)]), "Agility");
    assert_eq!(
        text(&mut e, 0x158c, &[actor_value(6)]),
        "Unknown",
        "no info"
    );
    assert_eq!(
        text(&mut e, 0x158c, &[actor_value(76)]),
        "Unknown",
        "past eActorVal_FalloutMax"
    );
}

/// A compiled actor-value argument: its 16-bit code, with no type tag (`ExtractArgs` reads a
/// `kParamType_ActorValue` as a short).
fn actor_value(code: u16) -> Vec<u8> {
    code.to_le_bytes().to_vec()
}

/// `Cmd_SetIconPathEX_Execute` (`Commands_String.cpp:683`): the format string's text becomes the
/// icon's `ddsPath` (`TESIcon::ddsPath`, at `+4` of the icon component); GetIconPath (0x158F)
/// reads it back.
#[test]
fn set_icon_path_ex_writes_the_icon_path_from_the_format() {
    let mut e = scene();
    call(&mut e, 0x1594, 0, &[s("icon%g.dds"), z(2.0), r(9)]);
    assert_eq!(text(&mut e, 0x158f, &[r(9)]), "icon2.dds");
}

/// `Cmd_SetBipedIconPathEX_Execute` (`Commands_String.cpp:792`, `BipedPathFunc_Execute`): the
/// icon of the male (even index) or female (odd) variant, `icon[2]` of the `TESBipedModelForm`
/// (`+0x8C`, 0xC apart, `ddsPath` at `+4`); GetBipedIconPath (0x1591) reads it back.
#[test]
fn set_biped_icon_path_ex_writes_the_icon_of_the_sex_given() {
    let mut e = scene();
    call(&mut e, 0x1595, 0, &[s("armor_f.dds"), n(1), r(10)]);
    assert_eq!(text(&mut e, 0x1591, &[n(1), r(10)]), "armor_f.dds");
    assert_eq!(
        text(&mut e, 0x1591, &[n(0), r(10)]),
        "",
        "the male icon is not set"
    );
    call(&mut e, 0x1595, 0, &[s("armor_m.dds"), n(0), r(10)]);
    assert_eq!(text(&mut e, 0x1591, &[n(0), r(10)]), "armor_m.dds");
    assert_eq!(
        text(&mut e, 0x1591, &[n(1), r(10)]),
        "armor_f.dds",
        "the female icon kept"
    );
}
