// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's script commands built so far.
//!
//! Translated from kNVSE (korri123/kNVSE at 0777ffb, `NOTICE`), `commands_animation.cpp`
//! (`Cmd_SetWeaponAnimationPath_Execute`, `Cmd_SetActorAnimationPath_Execute`,
//! `Cmd_kNVSEReset_Execute`, `OverrideAnimsFromScript`, `GetScriptOrigin`,
//! `GetDirectoryAnimPaths`) and `commands_animation.h` (the parameter lists). The opcodes are the
//! plugin's: base `0x3920`, in the order `NVSEPlugin_Load` registers them (`main.cpp`).
//!
//! - `SetWeaponAnimationPath weapon firstPerson enable path` (`0x3921`): registers the `.kf` file
//!   at `path` (or every `.kf` file of the folder, as one batch: those of one group become the
//!   variants of one set) for the weapon, or with `enable` 0 disables the sets holding them.
//!   Answers 1 when a file was applied.
//! - `SetActorAnimationPath firstPerson enable path [pollCondition] [condition]
//!   [matchBaseAnimGroupId]` (`0x3922`): the same for the calling actor; without one for every
//!   actor, or with `firstPerson` for the player. The condition script must be true for the
//!   actor when the group starts (and, polled, while it plays).
//! - `kNVSEReset` (`0x3925`): every set dropped and the override folders read again.

use crate::registry::{File, Ident, Origin, OriginKind, Source};
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{self, Param, PluginRecord, Returns};
use nvse::{handled, CommandArgs};

/// The command names the capabilities file lists, in opcode order.
pub const COMMAND_NAMES: [&str; 3] = [
    "SetWeaponAnimationPath",
    "SetActorAnimationPath",
    "kNVSEReset",
];

/// The opcodes (the plugin's base `0x3920` plus its registration's place).
pub const SET_WEAPON_ANIMATION_PATH: u32 = 0x3921;
pub const SET_ACTOR_ANIMATION_PATH: u32 = 0x3922;
pub const KNVSE_RESET: u32 = 0x3925;
/// The last opcode of the plugin's table at the pinned version (`kNVSEToggleSetting`).
pub const LAST_OPCODE: u32 = 0x395a;

/// `kParamType_String`, `kParamType_Integer`, `kParamType_AnyForm`.
const STRING: u32 = 0x00;
const INT: u32 = 0x01;
const ANY_FORM: u32 = 0x3d;

const fn p(name: &'static str, kind: u32, optional: bool) -> Param {
    Param {
        name,
        kind,
        optional,
    }
}

/// `kParams_SetWeaponAnimationPath`.
const WEAPON_PARAMS: &[Param] = &[
    p("weapon", ANY_FORM, false),
    p("first person", INT, false),
    p("enable", INT, false),
    p("animation path", STRING, false),
];

/// `kParams_SetActorAnimationPath`.
const ACTOR_PARAMS: &[Param] = &[
    p("first person", INT, false),
    p("enable", INT, false),
    p("animation path", STRING, false),
    p("poll condition", INT, true),
    p("condition", ANY_FORM, true),
    p("match base anim group id", INT, true),
];

/// `kFormType_TESObjectWEAP`, `kFormType_Script`; `Character`/`Creature`/`PlayerCharacter`.
const FORM_TYPE_WEAPON: u8 = 0x28;
const FORM_TYPE_SCRIPT: u8 = 0x11;
const ACTOR_TYPES: [u8; 2] = [0x3b, 0x3c];
use crate::seam::{FORM_ID, FORM_TYPE, PLAYER_SINGLETON};

/// The name of the last file in the form's list of files (`TESForm +0x10`; a file's name at
/// `+0x20`), empty for none (`GetModName`).
fn mod_name(e: &Engine, form: u32) -> Vec<u8> {
    if form == 0 {
        return Vec::new();
    }
    let mut node = form + 0x10;
    while e.mem.u32(node + 4) != 0 {
        node = e.mem.u32(node + 4);
    }
    let file = e.mem.u32(node);
    if file == 0 {
        Vec::new()
    } else {
        e.mem.cstr(file + 0x20).to_vec()
    }
}

/// `GetScriptOrigin`: `script: <the script's mod>`, or `script: console`.
fn script_origin(e: &Engine, script: u32) -> Origin {
    let name = mod_name(e, script);
    let mut text = b"script: ".to_vec();
    if name.is_empty() {
        text.extend_from_slice(b"console");
    } else {
        text.extend_from_slice(&name);
    }
    Origin::new(OriginKind::Script, &text)
}

/// `GetDirectoryAnimPaths`: the `.kf` files of a folder relative to `Data\Meshes` (loose and
/// archived), each named `<folder>\<file>`.
fn directory_files(e: &mut Engine, folder: &[u8]) -> Vec<Vec<u8>> {
    let mut f = folder.to_vec();
    if f.last() == Some(&b'\\') {
        f.pop();
    }
    let pattern = [&b"data\\meshes\\"[..], &f, b"\\*.kf"].concat();
    let names_from = [&f[..], b"\\*.kf"].concat();
    crate::files::file_finder(e, &pattern, &names_from)
}

/// `OverrideAnimsFromScript`: a file (a path with an extension) or the files of a folder, as one
/// batch; whether any was applied.
fn from_script(
    e: &mut Engine,
    path: &[u8],
    source: &Source,
    first_person: bool,
    enable: bool,
) -> bool {
    let paths = if !crate::names::extension(path).is_empty() {
        vec![path.to_vec()]
    } else {
        directory_files(e, path)
    };
    let files: Vec<File> = paths
        .into_iter()
        .map(|path| File { path, first_person })
        .collect();
    crate::register(e, source, &files, enable) != 0
}

/// `SetWeaponAnimationPath`.
fn set_weapon_animation_path(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok {
        return handled(true);
    }
    let weapon = read.form(0);
    if weapon == 0 || e.mem.u8(weapon + FORM_TYPE) != FORM_TYPE_WEAPON {
        return handled(true);
    }
    let first_person = read.int(1, 0) != 0;
    let enable = read.int(2, 0) != 0;
    let path = read.text(3);
    let source = Source {
        ident: Some(Ident::form(e.mem.u32(weapon + FORM_ID))),
        origin: Some(script_origin(e, a.script)),
        ..Source::default()
    };
    let done = from_script(e, &path, &source, first_person, enable);
    a.set_result(e, f64::from(u8::from(done)));
    handled(true)
}

/// `SetActorAnimationPath`.
fn set_actor_animation_path(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if !read.ok {
        return handled(true);
    }
    let first_person = read.int(0, 0) != 0;
    let enable = read.int(1, 0) != 0;
    let path = read.text(2);
    let poll = read.int(3, 0) != 0;
    let mut condition = read.form(4);
    let match_base = read.int(5, 0) != 0;
    let actor = if a.this_obj != 0 {
        if !ACTOR_TYPES.contains(&e.mem.u8(a.this_obj + FORM_TYPE)) {
            return handled(true);
        }
        a.this_obj
    } else if first_person {
        // First person can only be the player.
        e.global::<u32>(PLAYER_SINGLETON)
    } else {
        0
    };
    if condition != 0 && e.mem.u8(condition + FORM_TYPE) != FORM_TYPE_SCRIPT {
        condition = 0;
    }
    let source = Source {
        ident: Some(if actor != 0 {
            Ident::form(e.mem.u32(actor + FORM_ID))
        } else {
            Ident::EVERYONE
        }),
        condition,
        poll,
        match_base,
        origin: Some(script_origin(e, a.script)),
        ..Source::default()
    };
    let done = from_script(e, &path, &source, first_person, enable);
    a.set_result(e, f64::from(u8::from(done)));
    handled(true)
}

/// `kNVSEReset`.
fn knvse_reset(e: &mut Engine, _: &[u32]) -> Ret {
    crate::reset(e);
    handled(true)
}

/// A parameter list in the built-ins' data (12 bytes a parameter: name, type, optional).
fn guest_params(e: &mut Engine, params: &[Param]) -> u32 {
    if params.is_empty() {
        return 0;
    }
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

/// One command of the table.
struct Command {
    opcode: u32,
    name: &'static str,
    params: &'static [Param],
    execute: AbiFn,
    returns: Returns,
}

fn commands() -> Vec<Command> {
    vec![
        Command {
            opcode: SET_WEAPON_ANIMATION_PATH,
            name: "SetWeaponAnimationPath",
            params: WEAPON_PARAMS,
            execute: set_weapon_animation_path,
            returns: Returns::Default,
        },
        Command {
            opcode: SET_ACTOR_ANIMATION_PATH,
            name: "SetActorAnimationPath",
            params: ACTOR_PARAMS,
            execute: set_actor_animation_path,
            returns: Returns::Default,
        },
        Command {
            opcode: KNVSE_RESET,
            name: "kNVSEReset",
            params: &[],
            execute: knvse_reset,
            returns: Returns::Default,
        },
    ]
}

/// Registers the built commands at their opcodes: the table grown to the plugin's block, each
/// record with its name, parameters and execute.
pub fn install(e: &mut Engine) {
    table::grow_to(e, LAST_OPCODE + 1);
    for c in commands() {
        let execute = table::execute_address(c.opcode);
        e.register(execute, c.execute);
        let params = guest_params(e, c.params);
        table::add_plugin_record(
            e,
            c.opcode,
            &PluginRecord {
                name: c.name,
                short: "",
                needs_ref: false,
                param_count: c.params.len() as u16,
                params,
                execute,
                eval: 0,
                flags: 0,
                expression: false,
                returns: c.returns,
            },
        );
    }
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
