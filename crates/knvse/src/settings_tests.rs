// SPDX-License-Identifier: GPL-3.0-only
//! kNVSE's settings: the table, `Find`, clamping, `SetText`, the file's values, and the three
//! commands that read and change them.

use super::*;
use crate::test_support::{call, engine, s};
use fork_catalogue::{covers, ids};

fn index(name: &str) -> usize {
    find(name.as_bytes()).unwrap_or_else(|| panic!("{name}"))
}

/// The release table: 34 settings, each key once, no debug-only key, and none claims a built
/// feature.
#[test]
fn the_table_is_the_release_table_and_claims_no_feature() {
    assert_eq!(SETTINGS.len(), 34);
    for (i, s) in SETTINGS.iter().enumerate() {
        assert_eq!(find(s.key.as_bytes()), Some(i), "{}", s.key);
        assert!(!s.built, "{}", s.key);
        for r in s.requires {
            assert_eq!(SETTINGS[index(r)].kind, Kind::Bool, "{r}");
        }
    }
    assert_eq!(find(b"bWeaponHandBlendDebugLog"), None);
}

/// By key or by the key without its type letter and a leading "Fix", either case.
#[test]
fn find_takes_the_key_or_its_short_name() {
    let smoothing = index("bBlendSmoothing");
    assert_eq!(find(b"blendsmoothing"), Some(smoothing));
    assert_eq!(find(b"BBLENDSMOOTHING"), Some(smoothing));
    let overlapping = index("bFixOverlappingBlends");
    assert_eq!(find(b"overlappingBlends"), Some(overlapping));
    assert_eq!(find(b"FixOverlappingBlends"), None);
    assert_eq!(find(b"ConsoleLogLevel"), Some(index("iConsoleLogLevel")));
    assert_eq!(
        find(b"legacyAnimTimePaths"),
        Some(index("sLegacyAnimTimePaths"))
    );
    assert_eq!(find(b"nothing"), None);
}

/// The defaults; numbers held in their range, ints rounded half away, bools 0 or 1; `SetText`
/// trims and wants the whole text a number (no `+`).
#[test]
fn numbers_are_clamped_and_texts_parsed() {
    let mut v = Values::default();
    let log = index("iConsoleLogLevel");
    let smooth = index("fBlendSmoothness");
    let jam = index("bJamAfterShot");
    assert_eq!(v.number(log), 1.0);
    assert_eq!(v.number(jam), 0.0);
    assert_eq!(v.number(index("bFixGaitSwitch")), 1.0);
    v.set_number(log, 7.0);
    assert_eq!(v.number(log), 2.0);
    v.set_number(log, 0.5);
    assert_eq!(v.number(log), 1.0);
    v.set_number(smooth, -3.0);
    assert_eq!(v.number(smooth), 0.0);
    v.set_number(jam, 0.25);
    assert_eq!(v.value(jam), &Value::Bool(true));
    assert!(v.set_text(smooth, b"  0.25 "));
    assert_eq!(v.number(smooth), 0.25);
    assert!(!v.set_text(smooth, b"+0.5"));
    assert!(!v.set_text(smooth, b"0.5x"));
    assert!(!v.set_text(smooth, b""));
    assert_eq!(v.number(smooth), 0.25);
    assert!(v.set_text(jam, b"0"));
    assert_eq!(v.number(jam), 0.0);
}

/// A text setting takes any text, reads 0 as a number, and the legacy paths follow it.
#[test]
fn the_legacy_paths_follow_their_text() {
    let mut v = Values::default();
    let legacy = index("sLegacyAnimTimePaths");
    assert_eq!(
        v.legacy_anim_time_paths,
        vec![
            b"B42Inject".to_vec(),
            b"B42Interact".to_vec(),
            b"B42Loot".to_vec()
        ]
    );
    assert!(v.set_text(legacy, b"a,b"));
    assert_eq!(v.number(legacy), 0.0);
    assert_eq!(v.legacy_anim_time_paths, vec![b"a".to_vec(), b"b".to_vec()]);
    assert!(v.set_text(legacy, b""));
    assert!(v.legacy_anim_time_paths.is_empty());
    v.reset_to_default(legacy);
    assert_eq!(v.legacy_anim_time_paths.len(), 3);
}

/// The file's values by section and key (either case), comments skipped; a value that is not a
/// whole number keeps the default; hex for ints; a key the file lacks keeps its default.
#[test]
fn the_file_gives_the_values_it_has() {
    let mut v = Values::default();
    v.load_ini(
        b"\xef\xbb\xbf; kNVSE\r\n[general]\r\niconsoleloglevel = 0x2\r\niErrorLogLevel=abc\r\n\
          [Blend Fixes]\r\n# off\r\nbBlendSmoothing = 0\r\nfBlendSmoothness = 0.5\r\n\
          bFixGaitSwitch = 1.0\r\n[Anim Fixes]\r\nsLegacyAnimTimePaths = X,Y\r\n\
          [Engine Fixes]\r\nbJamAfterShot = -4\r\n",
    );
    assert_eq!(v.number(index("iConsoleLogLevel")), 2.0);
    assert_eq!(v.number(index("iErrorLogLevel")), 1.0);
    assert_eq!(v.number(index("bBlendSmoothing")), 0.0);
    assert_eq!(v.number(index("fBlendSmoothness")), 0.5);
    // `GetLongValue` does not read "1.0": the default (1).
    assert_eq!(v.number(index("bFixGaitSwitch")), 1.0);
    assert_eq!(v.legacy_anim_time_paths, vec![b"X".to_vec(), b"Y".to_vec()]);
    assert_eq!(v.number(index("bJamAfterShot")), 1.0);
    assert_eq!(v.number(index("bFixIdleStrafing")), 1.0);
}

/// `RestartToEnable` needs a restart only when switched on after loading off; `Restart` on any
/// change; requirements are the required bools.
#[test]
fn restarts_and_requirements() {
    let mut v = Values::default();
    v.load_ini(b"[Blend Fixes]\nbBlendSmoothing=0\n");
    let smoothing = index("bBlendSmoothing");
    let gait = index("bFixGaitSwitch");
    assert!(!v.needs_restart(smoothing));
    assert!(!v.requirement_met(gait));
    v.set_number(smoothing, 1.0);
    assert!(v.needs_restart(smoothing));
    assert!(v.requirement_met(gait));
    let idle = index("bFixIdleStrafing");
    assert!(!v.needs_restart(idle));
    v.set_number(idle, 0.0);
    assert!(v.needs_restart(idle));
    assert!(!v.needs_restart(gait));
}

/// `GetkNVSESetting`: the value by key or short name, 0 for a text setting or an unknown name.
#[test]
fn get_knvse_setting_reads_the_value() {
    covers(&[ids::extenders::knvse::GETKNVSESETTING]);
    let mut e = engine();
    assert_eq!(
        call(&mut e, GET_KNVSE_SETTING, 0, &[s("bBlendSmoothing")]),
        (1, 1.0)
    );
    assert_eq!(
        call(&mut e, GET_KNVSE_SETTING, 0, &[s("jamaftershot")]).1,
        0.0
    );
    assert_eq!(
        call(&mut e, GET_KNVSE_SETTING, 0, &[s("iConsoleLogLevel")]).1,
        1.0
    );
    assert_eq!(
        call(&mut e, GET_KNVSE_SETTING, 0, &[s("sLegacyAnimTimePaths")]).1,
        0.0
    );
    assert_eq!(call(&mut e, GET_KNVSE_SETTING, 0, &[s("unknown")]).1, 0.0);
}

/// `SetkNVSESetting`: 1 when the text was taken (clamped), 0 for a bad number or an unknown name.
#[test]
fn set_knvse_setting_parses_the_text() {
    covers(&[ids::extenders::knvse::SETKNVSESETTING]);
    let mut e = engine();
    let set = |e: &mut Engine, name: &str, value: &str| {
        call(e, SET_KNVSE_SETTING, 0, &[s(name), s(value)]).1
    };
    assert_eq!(set(&mut e, "blendSmoothness", "4"), 1.0);
    assert_eq!(
        call(&mut e, GET_KNVSE_SETTING, 0, &[s("fBlendSmoothness")]).1,
        1.0
    );
    assert_eq!(set(&mut e, "blendSmoothness", "soft"), 0.0);
    assert_eq!(set(&mut e, "nothing", "1"), 0.0);
    assert_eq!(set(&mut e, "legacyAnimTimePaths", "Mine"), 1.0);
    assert_eq!(
        e.ext::<crate::State>().settings.legacy_anim_time_paths,
        vec![b"Mine".to_vec()]
    );
}

/// `kNVSEToggleSetting`: a bool switched and its new value; any other type or name untouched, 0.
#[test]
fn knvse_toggle_setting_switches_a_bool() {
    covers(&[ids::extenders::knvse::KNVSETOGGLESETTING]);
    let mut e = engine();
    assert_eq!(
        call(&mut e, KNVSE_TOGGLE_SETTING, 0, &[s("gaitSwitch")]).1,
        0.0
    );
    assert_eq!(
        call(&mut e, GET_KNVSE_SETTING, 0, &[s("bFixGaitSwitch")]).1,
        0.0
    );
    assert_eq!(
        call(&mut e, KNVSE_TOGGLE_SETTING, 0, &[s("gaitSwitch")]).1,
        1.0
    );
    assert_eq!(
        call(&mut e, KNVSE_TOGGLE_SETTING, 0, &[s("iConsoleLogLevel")]).1,
        0.0
    );
    assert_eq!(
        call(&mut e, GET_KNVSE_SETTING, 0, &[s("iConsoleLogLevel")]).1,
        1.0
    );
    assert_eq!(
        call(&mut e, KNVSE_TOGGLE_SETTING, 0, &[s("nothing")]).1,
        0.0
    );
}

/// `Data\NVSE\Plugins\kNVSE.ini` is read once, at the first use of a setting.
#[test]
fn the_file_is_read_at_the_first_use() {
    covers(&[ids::extenders::knvse::GETKNVSESETTING]);
    let mut e = engine();
    e.register(0x00fd_f088, |e, a| {
        assert_eq!(e.mem.cstr(a[0]), INI_PATH);
        7u32.into_ret()
    });
    e.register(0x00fd_f080, |e, a| {
        let text: &[u8] = b"[Engine Fixes]\nbJamAfterShot=1\n";
        let first = e.mem.u8(a[1] + 0x0f00) == 0;
        if first {
            e.mem.write(a[1], text);
            e.mem.set_u32(a[3], text.len() as u32);
            e.mem.set_u8(a[1] + 0x0f00, 1);
        }
        1u32.into_ret()
    });
    e.register(0x00fd_f07c, |_, _| 1u32.into_ret());
    assert_eq!(
        call(&mut e, GET_KNVSE_SETTING, 0, &[s("bJamAfterShot")]).1,
        1.0
    );
    e.register(0x00fd_f088, |_, _| panic!("read twice"));
    assert_eq!(
        call(&mut e, KNVSE_TOGGLE_SETTING, 0, &[s("bJamAfterShot")]).1,
        0.0
    );
}

/// The plugin INI table (#508) has a row for each setting, ignored while its feature is not
/// built; a synthetic `kNVSE.ini` with a known key and an unknown one names both in the log
/// once, and the known key's value is read.
#[test]
fn the_plugin_ini_table_holds_every_setting() {
    for s in SETTINGS {
        let row = nvse::plugin_ini::find("kNVSE.ini", s.section, s.key)
            .unwrap_or_else(|| panic!("{} {}", s.section, s.key));
        let want = if s.built {
            nvse::plugin_ini::Treatment::Honoured
        } else {
            nvse::plugin_ini::Treatment::Ignored
        };
        assert_eq!(row.treatment, want, "{}", s.key);
    }
    let rows = nvse::plugin_ini::rows();
    assert_eq!(
        rows.iter().filter(|r| r.file == "kNVSE.ini").count(),
        SETTINGS.len()
    );
    let text = b"[General]\r\niConsoleLogLevel=2\r\nbNotAKey=1\r\n";
    let lines = nvse::plugin_ini::audit("kNVSE.ini", text);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("kNVSE.ini: [General] iConsoleLogLevel is ignored"));
    assert!(lines[1].contains("bNotAKey is not a key the engine knows"));
    let mut v = Values::default();
    v.load_ini(text);
    assert_eq!(v.number(index("iConsoleLogLevel")), 2.0);
}

/// With the game's file calls there, `kNVSE.ini` is read at the built-in's install, as kNVSE reads
/// it at its load: its keys the engine does not honour are in the log before any setting is used,
/// once, and a later use does not read the file again.
#[test]
fn the_file_is_read_at_the_install_when_the_file_calls_are_there() {
    covers(&[ids::extenders::knvse::GETKNVSESETTING]);
    let mut e = crate::test_support::engine_bare();
    e.register(0x00fd_f088, |e, a| {
        assert_eq!(e.mem.cstr(a[0]), INI_PATH);
        7u32.into_ret()
    });
    e.register(0x00fd_f080, |e, a| {
        let text: &[u8] = b"[Engine Fixes]\nbJamAfterShot=1\n[General]\nbNotAKey=1\n";
        let first = e.mem.u8(a[1] + 0x0f00) == 0;
        if first {
            e.mem.write(a[1], text);
            e.mem.set_u32(a[3], text.len() as u32);
            e.mem.set_u8(a[1] + 0x0f00, 1);
        }
        1u32.into_ret()
    });
    e.register(0x00fd_f07c, |_, _| 1u32.into_ret());
    crate::install_as(&mut e, true);
    let lines = e.ext::<nvse::plugin_ini::State>().lines.clone();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("kNVSE.ini: [Engine Fixes] bJamAfterShot is ignored"));
    assert_eq!(
        lines[1],
        "kNVSE.ini: [General] bNotAKey is not a key the engine knows: ignored"
    );
    e.register(0x00fd_f088, |_, _| panic!("read twice"));
    assert_eq!(
        call(&mut e, GET_KNVSE_SETTING, 0, &[s("bJamAfterShot")]).1,
        1.0
    );
}

/// Not answering "installed", the built-in reads no file.
#[test]
fn the_file_is_not_read_when_knvse_is_not_installed() {
    let mut e = crate::test_support::engine_bare();
    e.register(0x00fd_f088, |_, _| panic!("read while not installed"));
    e.register(0x00fd_f080, |_, _| panic!("read while not installed"));
    crate::install_as(&mut e, false);
    assert!(e.ext::<nvse::plugin_ini::State>().lines.is_empty());
}
