// SPDX-License-Identifier: GPL-3.0-only
//! The two commands through their records: their opcodes and parameters, each command's
//! answers, and the plugin left unlisted.

use super::*;
use crate::test_support::{call, engine, eval, int, r, s, set_ref, string_of};
use fork_catalogue::{covers, ids};

const QUEST_FORM: u32 = 0x0300_8000;

/// Every record sits at its opcode with its names, parameter kinds and return type, as
/// `main.cpp` and the `DEFINE_*` lines register them; the condition functions have an eval; the
/// plugin is listed as "AnhNVSE" 130.
#[test]
fn the_commands_are_registered_at_their_opcodes_and_the_plugin_is_listed() {
    let mut e = engine();
    assert_eq!(COMMANDS.len(), 46);
    for (i, c) in COMMANDS.iter().enumerate() {
        assert_eq!(c.opcode, crate::OPCODE_BASE + i as u32, "{}", c.name);
        assert_eq!(crate::COMMAND_NAMES[i], c.name);
        let record = nvse::table::record_of(&e, c.opcode);
        assert_ne!(record, 0, "{}", c.name);
        assert_eq!(e.mem.cstr(e.mem.u32(record)), c.name.as_bytes());
        assert_eq!(e.mem.cstr(e.mem.u32(record + 4)), c.short.as_bytes());
        let params = e.mem.u32(record + 0x14);
        let kinds: Vec<u32> = (0..c.params.len() as u32)
            .map(|i| e.mem.u32(params + 12 * i + 4))
            .collect();
        let want: Vec<u32> = c.params.iter().map(|p| p.kind).collect();
        assert_eq!(kinds, want, "{}", c.name);
    }
    let conditions: Vec<&str> = COMMANDS
        .iter()
        .filter(|c| e.mem.u32(nvse::table::record_of(&e, c.opcode) + 0x20) != 0)
        .map(|c| c.name)
        .collect();
    assert_eq!(
        conditions,
        ["GetQuestCompletedAlt", "GetArmorARAlt", "GetCameraFOV"]
    );
    let kinds = |name: &str| {
        let c = COMMANDS.iter().find(|c| c.name == name).unwrap();
        c.params.iter().map(|p| p.kind).collect::<Vec<_>>()
    };
    assert_eq!(kinds("Sv_PadStart"), [STRING, INT, STRING]);
    assert_eq!(kinds("Cosh"), [DOUBLE]);
    assert_eq!(kinds("QInterpolateAlt"), [INT, FLOAT, INT, STRING]);
    assert_eq!(kinds("SetZoneOwner"), [ANY_FORM, ANY_FORM]);
    assert_eq!(crate::KNOWN_SLOTS, 46);
    assert_eq!(crate::COMMAND_NAMES[45], "GetCameraFOV");
    assert_eq!(
        nvse::plugins::listed(&e, crate::NAME.as_bytes()).map(|p| p.1),
        Some(130)
    );
    crate::install(&mut e);
    assert_ne!(
        nvse::table::record_of(&e, LAST),
        0,
        "a second install changes nothing"
    );
}

/// Completed and not failed answers 1, as a command and as a condition; completed and failed,
/// not completed, other bits alone, or no quest answer 0.
#[test]
fn get_quest_completed_alt_wants_completed_and_not_failed() {
    covers(&[ids::extenders::anh_nvse::GETQUESTCOMPLETEDALT]);
    let mut e = engine();
    // Form type byte: a quest (`QUST`).
    e.mem.set_u8(QUEST_FORM + 4, 0x47);
    set_ref(&mut e, 1, QUEST_FORM);
    let arg = r(1);
    for (flags, want) in [
        (COMPLETED, 1.0),
        (COMPLETED | 0x01 | 0x08 | 0x10, 1.0),
        (COMPLETED | FAILED, 0.0),
        (FAILED, 0.0),
        (0x01 | 0x08 | 0x10 | 0x80, 0.0),
        (0, 0.0),
    ] {
        e.mem.set_u8(QUEST_FORM + QUEST_FLAGS, flags);
        assert_eq!(
            call(&mut e, GET_QUEST_COMPLETED_ALT, std::slice::from_ref(&arg)),
            (1, want),
            "{flags:#04x}"
        );
        assert_eq!(
            eval(&mut e, GET_QUEST_COMPLETED_ALT, 0, QUEST_FORM),
            want,
            "{flags:#04x} as a condition"
        );
    }
    assert_eq!(eval(&mut e, GET_QUEST_COMPLETED_ALT, 0, 0), 0.0);
}

/// The page's two examples, a source as long as the target or longer, a target of 0 or less and
/// an empty pad (the source unchanged), the mods' own use (two digits with a leading zero), and a
/// target past the longest string xNVSE keeps (cut to it).
#[test]
fn sv_pad_start_pads_from_the_start() {
    covers(&[ids::extenders::anh_nvse::SV_PADSTART]);
    let mut e = engine();
    let mut pad = |source: &str, length: i32, with: &str| {
        let (ok, id) = call(&mut e, SV_PAD_START, &[s(source), int(length), s(with)]);
        assert_eq!(ok, 1);
        string_of(&e, id)
    };
    assert_eq!(pad("Hello", 10, "*"), "*****Hello");
    assert_eq!(pad("Hello", 10, "foo"), "foofoHello");
    assert_eq!(pad("7", 2, "0"), "07");
    assert_eq!(pad("12", 2, "0"), "12");
    assert_eq!(pad("Hello", 3, "*"), "Hello");
    assert_eq!(pad("Hello", 0, "*"), "Hello");
    assert_eq!(pad("Hello", -4, "*"), "Hello");
    assert_eq!(pad("Hello", 10, ""), "Hello");
    assert_eq!(pad("", 3, "ab"), "aba");
    let long = pad("x", i32::MAX, "ab");
    assert_eq!(long.len(), 0x3fff);
    assert!(long.ends_with("bx") || long.ends_with("ax"));
}
