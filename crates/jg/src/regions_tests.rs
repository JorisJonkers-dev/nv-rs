// SPDX-License-Identifier: GPL-3.0-only
//! The region commands through their records, on a region whose data list holds a weather data
//! (two weathers) and a map data, a second region with no data, and stand-ins for the game's
//! `Find`, `SetPriority`, `FlushList`, the map data's name slots and the region data manager.

use super::*;
use crate::test_support::{
    array_result, call, eax, engine_with_heap, form, form_result, n, node, r, s, set_script_ref,
    string_result,
};
use fork_catalogue::{covers, ids};
use nvse::vars::Data;

const GET_OVERRIDE: u32 = 0x3129;
const SET_OVERRIDE: u32 = 0x312a;
const GET_PRIORITY: u32 = 0x312b;
const SET_PRIORITY_OP: u32 = 0x312c;
const IS_IN: u32 = 0x312d;
const REMOVE: u32 = 0x312e;
const ADD: u32 = 0x312f;
const GET_ALL: u32 = 0x3130;
const CLEAR: u32 = 0x3131;
const GET_MAP_NAME: u32 = 0x31bc;
const SET_MAP_NAME: u32 = 0x31bd;
const NTH_TYPE: u32 = 0x31d1;
const NTH_CHANCE: u32 = 0x31d2;
const NTH_GLOBAL: u32 = 0x31d3;

const REGION: u32 = 0x0300_4000;
const BARE: u32 = 0x0300_4100;
const DATA_LIST: u32 = 0x0300_4200;
const DATA_NODE_2: u32 = 0x0300_4210;
const WEATHER_DATA: u32 = 0x0300_4300;
const MAP_DATA: u32 = 0x0300_4400;
const ENTRY_A: u32 = 0x0300_4500;
const ENTRY_B: u32 = 0x0300_4510;
const WEATHER_NODE_2: u32 = 0x0300_4520;
const W: [u32; 3] = [0x0300_4600, 0x0300_4640, 0x0300_4680];
const GLOBAL: u32 = 0x0300_4700;
const MAP_VTABLE: u32 = 0x0300_4800;
const MANAGER: u32 = 0x0300_4900;
const MANAGER_VTABLE: u32 = 0x0300_4a00;
const NEW_MAP: u32 = 0x0300_4b00;
const NAMES: u32 = 0x0300_4c00;
const BARE_LIST: u32 = 0x0300_4d00;

fn data_type(e: &Engine, data: u32) -> u32 {
    e.mem.u32(data + 0x20)
}

/// The map data's name: a C string the slot answers from `+8`.
fn setup() -> Engine {
    let mut e = engine_with_heap();
    form(&mut e, REGION, VTBL_REGION, 55, 0x0001_0001);
    form(&mut e, BARE, VTBL_REGION, 55, 0x0001_0002);
    for (i, w) in W.iter().enumerate() {
        form(&mut e, *w, VTBL_WEATHER, 53, 0x0002_0001 + i as u32);
    }
    form(&mut e, GLOBAL, 0x0103_6524, 6, 0x0003_0001);
    e.mem.set_u32(REGION + REGION_DATA_LIST, DATA_LIST);
    e.mem.set_u32(BARE + REGION_DATA_LIST, BARE_LIST);
    node(&mut e, DATA_LIST, WEATHER_DATA, DATA_NODE_2);
    node(&mut e, DATA_NODE_2, MAP_DATA, 0);
    // The stand-in data keep their type at +0x20 (the test's own place).
    e.mem.set_u32(WEATHER_DATA + 0x20, DATA_WEATHER);
    e.mem.set_u32(MAP_DATA + 0x20, DATA_MAP);
    e.mem.set_u8(WEATHER_DATA + DATA_OVERRIDE, 1);
    e.mem.set_u8(WEATHER_DATA + DATA_PRIORITY, 40);
    node(&mut e, WEATHER_DATA + WEATHER_LIST, ENTRY_A, WEATHER_NODE_2);
    node(&mut e, WEATHER_NODE_2, ENTRY_B, 0);
    e.mem.set_u32(ENTRY_A, W[0]);
    e.mem.set_u32(ENTRY_A + 4, 60);
    e.mem.set_u32(ENTRY_B, W[1]);
    e.mem.set_u32(ENTRY_B + 4, 25);
    e.mem.set_u32(ENTRY_B + 8, GLOBAL);
    e.register(DATA_LIST_FIND, |e, a| {
        let found = crate::support::list::items(e, a[0])
            .into_iter()
            .find(|&d| d != 0 && data_type(e, d) == a[1]);
        eax(found.unwrap_or(0))
    });
    e.register(SET_PRIORITY, |e, a| {
        e.mem.set_u8(a[0] + DATA_PRIORITY, a[1] as u8);
        eax(1)
    });
    e.register(FLUSH_LIST, |e, a| {
        node(e, a[0], 0, 0);
        eax(0)
    });
    // The map data's name slots: the C string at +8.
    e.mem.set_u32(MAP_DATA, MAP_VTABLE);
    e.mem.set_u32(MAP_VTABLE + GET_MAP_NAME_SLOT, 0x0300_4f00);
    e.mem.set_u32(MAP_VTABLE + SET_MAP_NAME_SLOT, 0x0300_4f04);
    e.register(0x0300_4f00, |e, a| eax(e.mem.u32(a[0] + 8)));
    e.register(0x0300_4f04, |e, a| {
        let text = nvse::table::guest_text(e, a[1]);
        let at = NAMES + (a[0] & 0xf00) / 0x10;
        e.mem.write(at, &text);
        e.mem.set_u8(at + text.len() as u32, 0);
        e.mem.set_u32(a[0] + 8, at);
        eax(1)
    });
    e.mem.write(NAMES + 0x40, b"Mojave\0");
    e.mem.set_u32(MAP_DATA + 8, NAMES + 0x40);
    // The data handler's region data manager makes `NEW_MAP`.
    e.mem.set_u32(DATA_HANDLER, 0x0300_4e00);
    e.mem.set_u32(0x0300_4e00 + REGION_DATA_MANAGER, MANAGER);
    e.mem.set_u32(MANAGER, MANAGER_VTABLE);
    e.mem
        .set_u32(MANAGER_VTABLE + CONSTRUCT_REGION_DATA_SLOT, 0x0300_4f08);
    e.register(0x0300_4f08, |e, a| {
        assert_eq!(a[1], DATA_MAP);
        e.mem.set_u32(NEW_MAP, MAP_VTABLE);
        e.mem.set_u32(NEW_MAP + 0x20, DATA_MAP);
        eax(NEW_MAP)
    });
    set_script_ref(&mut e, 1, REGION);
    set_script_ref(&mut e, 2, BARE);
    for (i, w) in W.iter().enumerate() {
        set_script_ref(&mut e, 3 + i as u16, *w);
    }
    set_script_ref(&mut e, 6, GLOBAL);
    e
}

fn run(e: &mut Engine, opcode: u32, args: &[Vec<u8>]) -> f64 {
    let (ok, v) = call(e, opcode, 0, args);
    assert_eq!(ok, 1);
    v
}

fn weathers(e: &mut Engine, region: u16) -> Vec<Data> {
    let id = run(e, GET_ALL, &[r(region)]);
    array_result(e, id)
}

#[test]
fn records_sit_at_their_opcodes() {
    let opcodes: Vec<u32> = COMMANDS.iter().map(|c| c.opcode).collect();
    assert_eq!(
        opcodes,
        [
            GET_OVERRIDE,
            SET_OVERRIDE,
            GET_PRIORITY,
            SET_PRIORITY_OP,
            IS_IN,
            REMOVE,
            ADD,
            GET_ALL,
            CLEAR,
            GET_MAP_NAME,
            SET_MAP_NAME,
            NTH_TYPE,
            NTH_CHANCE,
            NTH_GLOBAL
        ]
    );
}

#[test]
fn override_and_priority_are_read_and_written() {
    covers(&[
        ids::extenders::johnnyguitar::GETREGIONWEATHEROVERRIDE,
        ids::extenders::johnnyguitar::SETREGIONWEATHEROVERRIDE,
        ids::extenders::johnnyguitar::GETREGIONWEATHERPRIORITY,
        ids::extenders::johnnyguitar::SETREGIONWEATHERPRIORITY,
    ]);
    let mut e = setup();
    assert_eq!(run(&mut e, GET_OVERRIDE, &[r(1)]), 1.0);
    assert_eq!(run(&mut e, SET_OVERRIDE, &[r(1), n(0)]), 1.0);
    assert_eq!(run(&mut e, GET_OVERRIDE, &[r(1)]), 0.0);
    assert_eq!(run(&mut e, SET_OVERRIDE, &[r(1), n(5)]), 1.0);
    assert_eq!(e.mem.u8(WEATHER_DATA + DATA_OVERRIDE), 1, "a bool");
    assert_eq!(run(&mut e, GET_PRIORITY, &[r(1)]), 40.0);
    assert_eq!(run(&mut e, SET_PRIORITY_OP, &[r(1), n(100)]), 1.0);
    assert_eq!(run(&mut e, GET_PRIORITY, &[r(1)]), 100.0);
    assert_eq!(run(&mut e, SET_PRIORITY_OP, &[r(1), n(101)]), 0.0);
    assert_eq!(run(&mut e, SET_PRIORITY_OP, &[r(1), n(-1)]), 0.0);
    assert_eq!(run(&mut e, GET_PRIORITY, &[r(1)]), 100.0);
    // No weather data, and a weather where a region belongs.
    assert_eq!(run(&mut e, SET_OVERRIDE, &[r(2), n(1)]), 0.0);
    assert_eq!(run(&mut e, SET_PRIORITY_OP, &[r(2), n(1)]), 0.0);
    assert_eq!(run(&mut e, GET_PRIORITY, &[r(3)]), 0.0);
}

#[test]
fn weathers_are_listed_found_added_and_removed() {
    covers(&[
        ids::extenders::johnnyguitar::GETREGIONWEATHERS,
        ids::extenders::johnnyguitar::ISWEATHERINREGION,
        ids::extenders::johnnyguitar::ADDREGIONWEATHER,
        ids::extenders::johnnyguitar::REMOVEREGIONWEATHER,
    ]);
    let mut e = setup();
    let ids = |v: &[u32]| v.iter().map(|&i| Data::Form(i)).collect::<Vec<_>>();
    assert_eq!(weathers(&mut e, 1), ids(&[0x20001, 0x20002]));
    assert_eq!(weathers(&mut e, 2), [], "an empty array for no data");
    assert_eq!(run(&mut e, IS_IN, &[r(1), r(4)]), 1.0);
    assert_eq!(run(&mut e, IS_IN, &[r(1), r(5)]), 0.0);
    assert_eq!(run(&mut e, IS_IN, &[r(1), r(6)]), 0.0, "not a weather");
    assert_eq!(run(&mut e, ADD, &[r(1), r(5), n(10), r(6)]), 1.0);
    assert_eq!(weathers(&mut e, 1), ids(&[0x20003, 0x20001, 0x20002]));
    let head = e.mem.u32(WEATHER_DATA + WEATHER_LIST);
    assert_eq!(e.mem.u32(head + 4), 10);
    assert_eq!(e.mem.u32(head + 8), GLOBAL);
    assert_eq!(
        run(&mut e, ADD, &[r(1), r(4), n(10)]),
        0.0,
        "already listed"
    );
    assert_eq!(run(&mut e, REMOVE, &[r(1), r(4)]), 1.0);
    assert_eq!(weathers(&mut e, 1), ids(&[0x20003, 0x20001]));
    assert_eq!(run(&mut e, REMOVE, &[r(1), r(4)]), 0.0);
    assert_eq!(
        run(&mut e, ADD, &[r(2), r(4), n(10)]),
        0.0,
        "no weather data"
    );
}

#[test]
fn clear_empties_the_list() {
    covers(&[ids::extenders::johnnyguitar::CLEARREGIONWEATHERS]);
    let mut e = setup();
    assert_eq!(run(&mut e, CLEAR, &[r(1)]), 1.0);
    assert_eq!(weathers(&mut e, 1), []);
    assert_eq!(run(&mut e, CLEAR, &[r(2)]), 0.0);
}

#[test]
fn nth_entries_count_from_the_head_and_start_at_one() {
    covers(&[
        ids::extenders::johnnyguitar::GETNTHREGIONWEATHERTYPE,
        ids::extenders::johnnyguitar::GETNTHREGIONWEATHERCHANCE,
        ids::extenders::johnnyguitar::GETNTHREGIONWEATHERGLOBAL,
    ]);
    let mut e = setup();
    assert_eq!(
        run(&mut e, NTH_TYPE, &[r(1), n(1)]),
        f64::from(0x20002),
        "a number"
    );
    assert_eq!(run(&mut e, NTH_CHANCE, &[r(1), n(1)]), 25.0);
    assert_eq!(form_result(run(&mut e, NTH_GLOBAL, &[r(1), n(1)])), 0x30001);
    assert_eq!(
        run(&mut e, NTH_TYPE, &[r(1), n(0)]),
        0.0,
        "index 0 is refused"
    );
    assert_eq!(run(&mut e, NTH_CHANCE, &[r(1), n(2)]), 0.0, "past the end");
    e.mem.set_u32(ENTRY_B + 4, 0);
    assert_eq!(run(&mut e, NTH_GLOBAL, &[r(1), n(1)]), 0.0, "chance 0");
}

#[test]
fn the_map_name_is_read_set_and_made() {
    covers(&[
        ids::extenders::johnnyguitar::GETREGIONMAPNAME,
        ids::extenders::johnnyguitar::SETREGIONMAPNAME,
    ]);
    let mut e = setup();
    let id = run(&mut e, GET_MAP_NAME, &[r(1)]);
    assert_eq!(string_result(&e, id), "Mojave");
    assert_eq!(run(&mut e, SET_MAP_NAME, &[r(1), s("Divide")]), 1.0);
    let id = run(&mut e, GET_MAP_NAME, &[r(1)]);
    assert_eq!(string_result(&e, id), "Divide");
    assert_eq!(run(&mut e, GET_MAP_NAME, &[r(2)]), 0.0, "no map data");
    assert_eq!(run(&mut e, SET_MAP_NAME, &[r(2), s("Zion")]), 1.0);
    assert_eq!(e.mem.u32(BARE_LIST), NEW_MAP, "the new data at the head");
    let id = run(&mut e, GET_MAP_NAME, &[r(2)]);
    assert_eq!(string_result(&e, id), "Zion");
    assert_eq!(run(&mut e, SET_MAP_NAME, &[r(3), s("x")]), 0.0);
}
