// SPDX-License-Identifier: GPL-3.0-only
//! The fork's tests of built JIP LN commands upstream's tests do not run: each is called through
//! its opcode's record ([`crate::test_support::call`]) and asserts its answer or its effect.

use crate::commands::jip_fn_minimap::state;
use crate::commands::jip_fn_minimap_seams::{PLAYER, PLAYER_CELL};
use crate::ln_events::{id, mask};
use crate::test_support::{call, engine, form_arg, int_arg, script_ref, SCRIPT};
use crate::Jip;
use engine_core::prelude::Engine;

const AREA: u32 = 0x0500_0000;
const SCRIPT_FORM: u32 = AREA;
const SET_ON_CONTROL_DOWN: u32 = 0x27d2;
const SET_ON_CONTROL_UP: u32 = 0x27d3;
const UPDATE_MINI_MAP: u32 = 0x2874;
/// The byte of a script that holds its mod index (`Script::modIndex`, JIP's `MOD_INDEX`).
const SCRIPT_MOD_INDEX: u32 = 0x0f;

/// JIP installed as answering "installed", with one script form loaded at index 1.
fn world() -> Engine {
    let mut e = engine();
    e.map(AREA, 0x1_0000);
    e.mem.set_u8(SCRIPT_FORM + 4, 0x11);
    e.mem.set_u32(SCRIPT_FORM + 0xc, 0x0100_0900);
    crate::install_as(&mut e, true);
    script_ref(&mut e, 1, SCRIPT_FORM);
    e
}

/// The control's handler sets (down, up) of `key`, as JIP's input table holds them.
fn control_sets(e: &mut Engine, key: u32) -> (bool, bool) {
    let handlers = &e.ext::<Jip>().ln_events.controls[&key];
    (
        handlers.on_down.contains(&SCRIPT_FORM),
        handlers.on_up.contains(&SCRIPT_FORM),
    )
}

/// `SetOnControlDownEventHandler script add key` (JIP LN NVSE `functions_jip/jip_fn_input.h`,
/// `SetOnKeyEventHandler_Execute` with `kLNEventMask_OnControlDown`, then `internal/lutana.h`,
/// `SetInputEventHandler`): a script added to one control's down handlers and only those, the
/// LN events' control flag set; removed again with `add` 0, the up handlers of the same control
/// left as they were.
#[test]
fn set_on_control_down_adds_and_removes_one_control_script() {
    let mut e = world();
    let (ok, _) = call(
        &mut e,
        SET_ON_CONTROL_UP,
        &[form_arg(1), int_arg(1), int_arg(5)],
    );
    assert_eq!(ok, 1);
    let (ok, _) = call(
        &mut e,
        SET_ON_CONTROL_DOWN,
        &[form_arg(1), int_arg(1), int_arg(5)],
    );
    assert_eq!(ok, 1);
    assert_eq!(control_sets(&mut e, 5), (true, true));
    assert_ne!(e.ext::<Jip>().ln_events.flags & mask(id::CONTROL_DOWN), 0);
    assert!(e.ext::<Jip>().ln_events.keys.is_empty());

    let (ok, _) = call(
        &mut e,
        SET_ON_CONTROL_DOWN,
        &[form_arg(1), int_arg(0), int_arg(5)],
    );
    assert_eq!(ok, 1);
    assert_eq!(
        control_sets(&mut e, 5),
        (false, true),
        "the up handler stays"
    );
}

/// `SetInputEventHandler`: a control below 28 only, so a control of 28 is refused and has no
/// entry (`keyID > 27` returns false before anything is inserted).
#[test]
fn set_on_control_down_refuses_a_control_of_28_or_more() {
    let mut e = world();
    let (ok, _) = call(
        &mut e,
        SET_ON_CONTROL_DOWN,
        &[form_arg(1), int_arg(1), int_arg(28)],
    );
    assert_eq!(ok, 1, "the command itself answers true");
    assert!(!e.ext::<Jip>().ln_events.controls.contains_key(&28));
    assert_eq!(e.ext::<Jip>().ln_events.flags & mask(id::CONTROL_DOWN), 0);
}

/// `SetInputEventHandler` with a negative key (the command's default when the key is left out,
/// `-1`) and no add: the script goes out of every control's down handlers at once, and the up
/// handlers stay.
#[test]
fn set_on_control_down_without_a_key_removes_the_script_everywhere() {
    let mut e = world();
    for key in [2, 7] {
        call(
            &mut e,
            SET_ON_CONTROL_DOWN,
            &[form_arg(1), int_arg(1), int_arg(key)],
        );
    }
    call(
        &mut e,
        SET_ON_CONTROL_UP,
        &[form_arg(1), int_arg(1), int_arg(7)],
    );
    assert_eq!(control_sets(&mut e, 2), (true, false));
    assert_eq!(control_sets(&mut e, 7), (true, true));

    let (ok, _) = call(&mut e, SET_ON_CONTROL_DOWN, &[form_arg(1), int_arg(0)]);
    assert_eq!(ok, 1);
    assert_eq!(control_sets(&mut e, 2), (false, false));
    assert_eq!(
        control_sets(&mut e, 7),
        (false, true),
        "the up handler stays"
    );
}

/// `UpdateMiniMap` (JIP LN NVSE `functions_jip/jip_fn_minimap.h`, `Cmd_UpdateMiniMap_Execute`)
/// does nothing while the minimap is not started (`s_miniMapMode` 0): the state it would change
/// (the show flags and the map mode) stays as it was, whatever the type asked.
#[test]
fn update_mini_map_does_nothing_before_the_minimap_is_started() {
    let mut e = world();
    set_script_mod(&mut e, 7);
    {
        let mut s = state(&mut e);
        s.index = 7;
        s.mode = 0;
        s.show_flags = 0x5;
        s.current_map_mode = 0;
    }
    let (ok, _) = call(&mut e, UPDATE_MINI_MAP, &[int_arg(1), int_arg(0x10)]);
    assert_eq!(ok, 1);
    let s = state(&mut e);
    assert_eq!((s.show_flags, s.current_map_mode), (0x5, 0));
}

/// `UpdateMiniMap` from a script of another mod than the one the minimap was started for
/// (`scriptObj->modIndex != s_miniMapIndex`) returns before it reads anything: the map mode
/// stays where it was.
#[test]
fn update_mini_map_skips_a_script_of_another_mod() {
    let mut e = world();
    set_script_mod(&mut e, 3);
    {
        let mut s = state(&mut e);
        s.index = 7;
        s.mode = 1;
        s.show_flags = 0x5;
        s.current_map_mode = 0;
    }
    let (ok, _) = call(&mut e, UPDATE_MINI_MAP, &[int_arg(1), int_arg(0x10)]);
    assert_eq!(ok, 1);
    let s = state(&mut e);
    assert_eq!((s.show_flags, s.current_map_mode), (0x5, 0));
}

/// `UpdateMiniMap` from the minimap's own script with the player in no cell (`parentCell` 0):
/// the command returns after its zoom step, before any show flag or map mode is set.
#[test]
fn update_mini_map_with_no_player_cell_sets_nothing() {
    let mut e = world();
    set_script_mod(&mut e, 7);
    if !e.mem.is_mapped(PLAYER) {
        e.map(PLAYER & !0xfff, 0x1000);
    }
    e.mem.set_u32(PLAYER, AREA + 0x200);
    e.mem.set_u32(AREA + 0x200 + PLAYER_CELL, 0);
    {
        let mut s = state(&mut e);
        s.index = 7;
        s.mode = 1;
        s.show_flags = 0x5;
        s.current_map_mode = 0;
    }
    let (ok, _) = call(&mut e, UPDATE_MINI_MAP, &[int_arg(1), int_arg(0x10)]);
    assert_eq!(ok, 1);
    let s = state(&mut e);
    assert_eq!((s.show_flags, s.current_map_mode), (0x5, 0));
}

/// The running script's mod index (its byte at `+0xF`) set to `index`.
fn set_script_mod(e: &mut Engine, index: u8) {
    e.mem.set_u8(SCRIPT + SCRIPT_MOD_INDEX, index);
}
