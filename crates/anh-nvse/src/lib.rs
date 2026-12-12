// SPDX-License-Identifier: GPL-3.0-only
//! AnhNVSE (`AnhNVSE.dll`, version 1.3.0, `PluginInfo::version` 130) built in: its 46 script
//! commands at their opcodes (`0x3600` to `0x362D`), translated from its source
//! (`anhatthezoo/AnhNVSE` at b9d79b2, GPL-3.0; `NOTICE`), and its place in xNVSE's plugin list,
//! so `IsPluginInstalled "AnhNVSE"` answers 1 and `GetPluginVersion "AnhNVSE"` 130.
//!
//! - [`commands`]: the command table as `NVSEPlugin_Load` registers it, `GetQuestCompletedAlt`
//!   and `Sv_PadStart`;
//! - [`math`]: angles, hyperbolic functions, the vector and quaternion commands on arrays;
//! - [`strings`]: key names, padding, capitals, an array as text;
//! - [`arrays`]: the smallest, largest and range of an array's numbers;
//! - [`forms`]: weapon setters, armour rating in whole points, encounter zones, the camera's
//!   field of view;
//! - [`tube`]: `UpdateTubeMesh`, numbered blocks of a model put on a curve.
//!
//! The plugin has no listener, no co-save and no game patch. [`install`] registers the commands
//! and lists the plugin; a second call does nothing.

pub mod arrays;
pub mod commands;
pub mod forms;
pub mod math;
pub mod strings;
pub mod tube;

use engine_core::prelude::*;

/// `PluginInfo::name`: what `IsPluginInstalled` is asked for (the mods ask for "AnhNVSE").
pub const NAME: &str = "AnhNVSE";
/// `PluginInfo::version` (`NVSEPlugin_Query`: 130).
pub const VERSION: u32 = 130;
/// The DLL's file name, as the plugin ships it.
pub const FILE: &str = "AnhNVSE.dll";
/// `SetOpcodeBase(0x3600)`.
pub const OPCODE_BASE: u32 = 0x3600;
/// The commands, in the order of their opcodes: all the plugin registers.
pub const COMMAND_NAMES: [&str; 46] = [
    "DegToRad",
    "RadToDeg",
    "ScancodeToChar",
    "GetAngleQuadrant",
    "GetQuestCompletedAlt",
    "Sinh",
    "Cosh",
    "Tanh",
    "SetWeaponAnimJamTime",
    "SetWeaponAnimReloadTime",
    "SetWeaponAnimShotsPerSec",
    "SetWeaponFireDelayMin",
    "SetWeaponFireDelayMax",
    "SetWeaponRumbleDuration",
    "SetWeaponRumbleRightMotor",
    "SetWeaponRumbleLeftMotor",
    "SetWeaponRumbleWavelength",
    "V3NormalizeAlt",
    "V3CrossproductAlt",
    "QMultQuatQuatAlt",
    "QMultQuatVector3Alt",
    "QNormalizeAlt",
    "QFromAxisAngleAlt",
    "QInterpolateAlt",
    "V3Dotproduct",
    "GetArmorARAlt",
    "SetArmorARAlt",
    "Sv_PadStart",
    "Sv_PadEnd",
    "V3Lerp",
    "GenerateBezierPoint",
    "UpdateTubeMesh",
    "V3Mult",
    "V3MultByScalar",
    "Sv_Capitalize",
    "Ar_Min",
    "Ar_Max",
    "Ar_RangeMath",
    "GetZoneMinLevel",
    "GetZoneMatchLevel",
    "GetZoneOwner",
    "GetZoneLevel",
    "SetZoneMinLevel",
    "SetZoneOwner",
    "ArrayToString",
    "GetCameraFOV",
];
/// The block's slots: as many as the commands.
pub const KNOWN_SLOTS: usize = COMMAND_NAMES.len();

/// The plugin on this engine.
#[derive(Default)]
pub struct State {
    /// [`install`] ran.
    pub installed: bool,
}

/// Registers the commands at their opcodes, after xNVSE. Once per engine.
pub fn install(e: &mut Engine) {
    if e.ext::<State>().installed {
        return;
    }
    e.ext::<State>().installed = true;
    commands::install(e);
    nvse::plugins::register(e, plugin());
}

/// xNVSE's record of the plugin (`NVSEPlugin_Query`): no listener, no co-save.
fn plugin() -> nvse::plugins::BuiltIn {
    nvse::plugins::BuiltIn {
        file: FILE,
        name: NAME,
        version: VERSION,
        opcode_base: OPCODE_BASE,
        listed: true,
        listener: None,
        save: None,
        load: None,
        pre_load: None,
        new_game: None,
    }
}

// The unit tests' own program: no other crate's functions are linked in.
#[cfg(test)]
engine_core::assemble!();

#[cfg(test)]
#[path = "arrays_tests.rs"]
mod arrays_tests;
#[cfg(test)]
#[path = "forms_tests.rs"]
mod forms_tests;
#[cfg(test)]
#[path = "math_tests.rs"]
mod math_tests;
#[cfg(test)]
#[path = "strings_tests.rs"]
mod strings_tests;
#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
#[path = "tube_tests.rs"]
mod tube_tests;
