// SPDX-License-Identifier: GPL-3.0-only
//! The plugin's command table (`AnhNVSE/main.cpp`, `NVSEPlugin_Load`: `SetOpcodeBase(0x3600)` and
//! 46 commands in opcode order), with each command's names, parameter list, return type and
//! condition function as its `DEFINE_*` line declares them; `GetQuestCompletedAlt` and
//! `Sv_PadStart` (`provenance/01-quest-completed-and-pad-start.md`). The other commands are in
//! [`crate::math`], [`crate::strings`], [`crate::arrays`], [`crate::forms`] and [`crate::tube`].

use engine_core::prelude::*;
use nvse::commands::string::assign_to_string_var;
use nvse::commands::Read;
use nvse::table::{self, Param, PluginRecord, Returns};
use nvse::{handled, CommandArgs, EvalArgs};

/// The opcodes.
pub const GET_QUEST_COMPLETED_ALT: u32 = 0x3604;
pub const SV_PAD_START: u32 = 0x361b;
/// The last opcode (`GetCameraFOV`).
pub const LAST: u32 = 0x362d;

/// `kParamType_String`, `_Integer`, `_Float`, `_ObjectID`, `_Quest`, `_Double`, `_AnyForm`.
const STRING: u32 = 0x00;
const INT: u32 = 0x01;
const FLOAT: u32 = 0x02;
const OBJECT_ID: u32 = 0x03;
const QUEST: u32 = 0x0e;
const DOUBLE: u32 = 0x2c;
const ANY_FORM: u32 = 0x3d;

const fn p(name: &'static str, kind: u32) -> Param {
    Param {
        name,
        kind,
        optional: false,
    }
}
const fn opt(name: &'static str, kind: u32) -> Param {
    Param {
        name,
        kind,
        optional: true,
    }
}

// The parameter lists (`nvse/nvse/ParamInfos.h` of AnhNVSE's tree; an array is passed as an
// integer, its id).
const ONE_QUEST: &[Param] = &[p("quest", QUEST)];
const PAD: &[Param] = &[
    p("string", STRING),
    p("max_length", INT),
    p("string", STRING),
];
const ONE_INT: &[Param] = &[p("int", INT)];
const ONE_FLOAT: &[Param] = &[p("float", FLOAT)];
const ONE_DOUBLE: &[Param] = &[p("Double", DOUBLE)];
const ONE_STRING: &[Param] = &[p("string", STRING)];
const ONE_FORM: &[Param] = &[p("form", ANY_FORM)];
const ONE_FORM_ONE_INT: &[Param] = &[p("form", ANY_FORM), p("int", INT)];
const ONE_FORM_ONE_OPTIONAL_FORM: &[Param] = &[p("form", ANY_FORM), opt("form", ANY_FORM)];
const ONE_FLOAT_ONE_OPTIONAL_OBJECT_ID: &[Param] = &[p("float", FLOAT), opt("item", OBJECT_ID)];
const ONE_INT_ONE_OPTIONAL_OBJECT_ID: &[Param] = &[p("path type", INT), opt("item", OBJECT_ID)];
const ONE_OPTIONAL_OBJECT_ID: &[Param] = &[opt("item", OBJECT_ID)];
const ONE_ARRAY: &[Param] = &[p("array", INT)];
const TWO_ARRAYS: &[Param] = &[p("array", INT), p("array", INT)];
const ONE_ARRAY_ONE_FLOAT: &[Param] = &[p("array", INT), p("float", FLOAT)];
const TWO_ARRAYS_ONE_FLOAT: &[Param] = &[p("array", INT), p("array", INT), p("float", FLOAT)];
const THREE_ARRAYS_ONE_FLOAT: &[Param] = &[
    p("array", INT),
    p("array", INT),
    p("array", INT),
    p("float", FLOAT),
];
/// `kParams_TwoArrays_OneFloat_OneInt[4]` with three entries written: the fourth is zeroed, a
/// string parameter with no name (here an empty one), and the command registers four
/// ([`crate::math::InterpolateBits`]).
const TWO_ARRAYS_ONE_FLOAT_ONE_INT: &[Param] = &[
    p("array", INT),
    p("float", FLOAT),
    p("int", INT),
    p("", STRING),
];
const ONE_STRING_ONE_INT_THREE_ARRAYS: &[Param] = &[
    p("String", STRING),
    p("int", INT),
    p("array", INT),
    p("array", INT),
    p("array", INT),
];

/// `TESQuest +0x3C`: the quest's flag byte. Completed `0x02` (the bit the game's own
/// `GetQuestCompleted` reads, `0059e400`), failed `0x40` (the bit `SetFailed` sets).
pub const QUEST_FLAGS: u32 = 0x3c;
pub const COMPLETED: u8 = 0x02;
pub const FAILED: u8 = 0x40;

/// The longest string xNVSE keeps in a string variable (a longer one is stored empty).
pub(crate) const LONGEST: usize = 0x3fff;

/// 1 when the quest is completed and not failed; 0 for no quest.
fn completed_not_failed(e: &Engine, quest: u32) -> f64 {
    if quest == 0 {
        return 0.0;
    }
    let flags = e.mem.u8(quest + QUEST_FLAGS);
    f64::from(u8::from(flags & COMPLETED != 0 && flags & FAILED == 0))
}

/// `GetQuestCompletedAlt quest` as a script line.
fn get_quest_completed_alt(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if read.ok {
        let done = completed_not_failed(e, read.form(0));
        a.set_result(e, done);
    }
    handled(true)
}

/// `GetQuestCompletedAlt quest` as a condition.
fn get_quest_completed_alt_eval(e: &mut Engine, w: &[u32]) -> Ret {
    let a = EvalArgs::new(w);
    let done = completed_not_failed(e, a.arg1);
    e.mem.set_f64(a.result, done);
    handled(true)
}

/// `source` padded from its start with `pad`, repeated and cut, to `length` bytes; `source`
/// itself when it is that long already, the length is 0 or less, or the pad is empty. The length
/// is at most [`LONGEST`].
pub fn pad_start(source: &[u8], length: i32, pad: &[u8]) -> Vec<u8> {
    let length = usize::try_from(length).unwrap_or(0).min(LONGEST);
    if pad.is_empty() || source.len() >= length {
        return source.to_vec();
    }
    let mut out: Vec<u8> = pad
        .iter()
        .copied()
        .cycle()
        .take(length - source.len())
        .collect();
    out.extend_from_slice(source);
    out
}

/// `Sv_PadStart source length pad`: a new string variable with the padded text.
fn sv_pad_start(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if read.ok {
        // The integer as the script stores it (a negative length is a large unsigned one).
        let length = read.int(1, 0) as i32;
        let text = pad_start(&read.text(0), length, &read.text(2));
        assign_to_string_var(e, &a, &text);
    }
    handled(true)
}

/// A parameter list in the built-ins' data (12 bytes a parameter: name, type, optional).
fn guest_params(e: &mut Engine, params: &[Param]) -> u32 {
    let at = table::alloc(e, 12 * params.len() as u32);
    for (i, param) in params.iter().enumerate() {
        let name = table::guest_str(e, param.name.as_bytes());
        let slot = at + 12 * i as u32;
        e.mem.set_u32(slot, name);
        e.mem.set_u32(slot + 4, param.kind);
        e.mem.set_u32(slot + 8, u32::from(param.optional));
    }
    at
}

/// One command as the plugin registers it.
pub struct Cmd {
    pub opcode: u32,
    pub name: &'static str,
    /// The alternative name (`DEFINE_*_ALT_*`), empty for none.
    pub short: &'static str,
    pub needs_ref: bool,
    pub params: &'static [Param],
    execute: AbiFn,
    /// The condition eval, for a command that is also a condition function.
    eval: Option<AbiFn>,
    pub returns: Returns,
}

const fn c(
    opcode: u32,
    name: &'static str,
    short: &'static str,
    params: &'static [Param],
    execute: AbiFn,
    returns: Returns,
) -> Cmd {
    Cmd {
        opcode,
        name,
        short,
        needs_ref: false,
        params,
        execute,
        eval: None,
        returns,
    }
}
const fn cond(
    opcode: u32,
    name: &'static str,
    short: &'static str,
    params: &'static [Param],
    execute: AbiFn,
    eval: AbiFn,
) -> Cmd {
    Cmd {
        opcode,
        name,
        short,
        needs_ref: false,
        params,
        execute,
        eval: Some(eval),
        returns: Returns::Default,
    }
}

use crate::{arrays as ar, forms as f, math as m, strings as st, tube};
use Returns::{Array as ARR, Default as NUM, Form as FORM, String as STR};

/// The commands, in the order of their opcodes (`main.cpp`). The weapon setters' second macro
/// argument is their description, not an alternative name (`DEFINE_COMMAND_PLUGIN`).
#[rustfmt::skip]
pub static COMMANDS: [Cmd; 46] = [
    c(0x3600, "DegToRad", "", ONE_FLOAT, m::cmd_deg_to_rad, NUM),
    c(0x3601, "RadToDeg", "", ONE_FLOAT, m::cmd_rad_to_deg, NUM),
    c(0x3602, "ScancodeToChar", "", ONE_INT, st::cmd_scancode_to_char, STR),
    c(0x3603, "GetAngleQuadrant", "", ONE_FLOAT, m::cmd_get_angle_quadrant, NUM),
    cond(0x3604, "GetQuestCompletedAlt", "GetQuestSucceeded", ONE_QUEST, get_quest_completed_alt, get_quest_completed_alt_eval),
    c(0x3605, "Sinh", "", ONE_FLOAT, m::cmd_sinh, NUM),
    c(0x3606, "Cosh", "", ONE_DOUBLE, m::cmd_cosh, NUM),
    c(0x3607, "Tanh", "", ONE_DOUBLE, m::cmd_tanh, NUM),
    c(0x3608, "SetWeaponAnimJamTime", "", ONE_FLOAT_ONE_OPTIONAL_OBJECT_ID, f::cmd_set_weapon_anim_jam_time, NUM),
    c(0x3609, "SetWeaponAnimReloadTime", "", ONE_FLOAT_ONE_OPTIONAL_OBJECT_ID, f::cmd_set_weapon_anim_reload_time, NUM),
    c(0x360a, "SetWeaponAnimShotsPerSec", "", ONE_FLOAT_ONE_OPTIONAL_OBJECT_ID, f::cmd_set_weapon_anim_shots_per_sec, NUM),
    c(0x360b, "SetWeaponFireDelayMin", "", ONE_FLOAT_ONE_OPTIONAL_OBJECT_ID, f::cmd_set_weapon_fire_delay_min, NUM),
    c(0x360c, "SetWeaponFireDelayMax", "", ONE_FLOAT_ONE_OPTIONAL_OBJECT_ID, f::cmd_set_weapon_fire_delay_max, NUM),
    c(0x360d, "SetWeaponRumbleDuration", "", ONE_FLOAT_ONE_OPTIONAL_OBJECT_ID, f::cmd_set_weapon_rumble_duration, NUM),
    c(0x360e, "SetWeaponRumbleRightMotor", "", ONE_FLOAT_ONE_OPTIONAL_OBJECT_ID, f::cmd_set_weapon_rumble_right_motor, NUM),
    c(0x360f, "SetWeaponRumbleLeftMotor", "", ONE_FLOAT_ONE_OPTIONAL_OBJECT_ID, f::cmd_set_weapon_rumble_left_motor, NUM),
    c(0x3610, "SetWeaponRumbleWavelength", "", ONE_FLOAT_ONE_OPTIONAL_OBJECT_ID, f::cmd_set_weapon_rumble_wavelength, NUM),
    c(0x3611, "V3NormalizeAlt", "", ONE_ARRAY, m::cmd_v3_normalize_alt, ARR),
    c(0x3612, "V3CrossproductAlt", "", TWO_ARRAYS, m::cmd_v3_crossproduct_alt, ARR),
    c(0x3613, "QMultQuatQuatAlt", "", TWO_ARRAYS, m::cmd_q_mult_quat_quat_alt, ARR),
    c(0x3614, "QMultQuatVector3Alt", "", TWO_ARRAYS, m::cmd_q_mult_quat_vector3_alt, ARR),
    c(0x3615, "QNormalizeAlt", "", ONE_ARRAY, m::cmd_q_normalize_alt, ARR),
    c(0x3616, "QFromAxisAngleAlt", "", ONE_ARRAY_ONE_FLOAT, m::cmd_q_from_axis_angle_alt, ARR),
    c(0x3617, "QInterpolateAlt", "", TWO_ARRAYS_ONE_FLOAT_ONE_INT, m::cmd_q_interpolate_alt, ARR),
    c(0x3618, "V3Dotproduct", "", TWO_ARRAYS, m::cmd_v3_dotproduct, NUM),
    cond(0x3619, "GetArmorARAlt", "GetArmorArmorRatingAlt", ONE_OPTIONAL_OBJECT_ID, f::cmd_get_armor_ar_alt, f::cmd_get_armor_ar_alt_eval),
    c(0x361a, "SetArmorARAlt", "SetArmorArmorRatingAlt", ONE_INT_ONE_OPTIONAL_OBJECT_ID, f::cmd_set_armor_ar_alt, NUM),
    c(0x361b, "Sv_PadStart", "", PAD, sv_pad_start, STR),
    c(0x361c, "Sv_PadEnd", "", PAD, st::cmd_sv_pad_end, STR),
    c(0x361d, "V3Lerp", "", TWO_ARRAYS_ONE_FLOAT, m::cmd_v3_lerp, ARR),
    c(0x361e, "GenerateBezierPoint", "", THREE_ARRAYS_ONE_FLOAT, m::cmd_generate_bezier_point, ARR),
    Cmd { needs_ref: true, ..c(0x361f, "UpdateTubeMesh", "QuitMeshinWithMeAndUpdateAlready", ONE_STRING_ONE_INT_THREE_ARRAYS, tube::cmd_update_tube_mesh, NUM) },
    c(0x3620, "V3Mult", "", TWO_ARRAYS, m::cmd_v3_mult, ARR),
    c(0x3621, "V3MultByScalar", "", ONE_ARRAY_ONE_FLOAT, m::cmd_v3_mult_by_scalar, ARR),
    c(0x3622, "Sv_Capitalize", "", ONE_STRING, st::cmd_sv_capitalize, STR),
    c(0x3623, "Ar_Min", "", ONE_ARRAY, ar::cmd_ar_min, NUM),
    c(0x3624, "Ar_Max", "", ONE_ARRAY, ar::cmd_ar_max, NUM),
    c(0x3625, "Ar_RangeMath", "", ONE_ARRAY, ar::cmd_ar_range_math, NUM),
    c(0x3626, "GetZoneMinLevel", "WhatsTheMinimumRequiredLevelToBeInTheZone", ONE_FORM, f::cmd_get_zone_min_level, NUM),
    c(0x3627, "GetZoneMatchLevel", "AreWeAMatchInTheZoneOrWillIBeFriendZoned", ONE_FORM, f::cmd_get_zone_match_level, NUM),
    c(0x3628, "GetZoneOwner", "WhosTheZoner", ONE_FORM, f::cmd_get_zone_owner, FORM),
    c(0x3629, "GetZoneLevel", "ImInTheZoneButIWantToKnowMyLevel", ONE_FORM, f::cmd_get_zone_level, NUM),
    c(0x362a, "SetZoneMinLevel", "IfYouWannaBeInTheZoneYouGottaBeThisLevelMinimum", ONE_FORM_ONE_INT, f::cmd_set_zone_min_level, NUM),
    c(0x362b, "SetZoneOwner", "ImTheZoner", ONE_FORM_ONE_OPTIONAL_FORM, f::cmd_set_zone_owner, NUM),
    c(0x362c, "ArrayToString", "", ONE_ARRAY, st::cmd_array_to_string, STR),
    cond(0x362d, "GetCameraFOV", "", ONE_INT, f::cmd_get_camera_fov, f::cmd_get_camera_fov_eval),
];

/// Registers the commands: the table grown to reach them, each record with its names,
/// parameters and execute, and the condition functions' evals.
pub fn install(e: &mut Engine) {
    table::grow_to(e, LAST + 1);
    for c in &COMMANDS {
        let execute = table::execute_address(c.opcode);
        e.register(execute, c.execute);
        let eval = c.eval.map_or(0, |f| {
            e.register(table::eval_address(c.opcode), f);
            table::eval_address(c.opcode)
        });
        let record = PluginRecord {
            name: c.name,
            short: c.short,
            needs_ref: c.needs_ref,
            param_count: c.params.len() as u16,
            params: guest_params(e, c.params),
            execute,
            eval,
            // A condition-capable command is marked with 1.
            flags: u32::from(c.eval.is_some()),
            expression: false,
            returns: c.returns,
        };
        table::add_plugin_record(e, c.opcode, &record);
    }
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
