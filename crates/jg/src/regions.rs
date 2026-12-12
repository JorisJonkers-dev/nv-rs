// SPDX-License-Identifier: GPL-3.0-only
//! JohnnyGuitar NVSE's region commands: the weathers of a region's weather data and the name of
//! its map data. Translated from JohnnyGuitar NVSE 5.28 (carxt/JohnnyGuitarNVSE at 6215c70,
//! LGPL-2.1; see `NOTICE`), `JG/functions/fn_region.cpp`,
//! `provenance/06-books-regions-terminals-notes.md`.
//!
//! A region is a form whose vtable is `TESRegion`'s (`IS_TYPE`). Its data list (`+0x18`, a
//! `TESRegionDataList`, the `BSSimpleList` at its start) is searched with the game's
//! `TESRegionDataList::Find` (`004f35b0`, `thiscall`: the data type, 3 weather, 4 map). A weather
//! data (`TESRegionDataWeather`) holds `bOverride` at +4, `ucPriority` at +6 and its weathers at
//! +8, a list of `WeatherEntry` (the weather, the chance, the chance global; 12 bytes). A map data
//! (`TESRegionDataMap`) answers its name through its virtual `GetMapName` (slot +0x2C) and takes
//! one through `SetMapName` (+0x30). A region without the data asked for answers 0 and changes
//! nothing, as in the plugin.
//!
//! What the plugin does that is kept as it is: `GetNth...` take an index above 0 and count it from
//! the head, so index 1 is the second weather and the first cannot be asked for;
//! `GetNthRegionWeatherType` writes the weather's id as a number although it is registered as
//! returning a form; `RemoveRegionWeather` removes the node's item by moving the next node's into
//! it (`RemoveHead` on the node found). Where the plugin would read through a missing pointer (a
//! region without a data list, a chance global not set while the chance is not 0) the port answers
//! 0 instead.

use crate::commands::Cmd;
use crate::identity::OPCODE_BASE;
use crate::support::{
    self, console_number, form_id, is_type, kind, list, p, set_form_array, set_string,
};
use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::table::{Param, Returns};
use nvse::{handled, CommandArgs};

const ONE_FORM: &[Param] = &[p("form", kind::ANY_FORM, false)];
const FORM_INT: &[Param] = &[p("form", kind::ANY_FORM, false), p("int", kind::INT, false)];
const TWO_FORMS: &[Param] = &[
    p("form", kind::ANY_FORM, false),
    p("form", kind::ANY_FORM, false),
];
const FORM_STRING: &[Param] = &[
    p("Form", kind::ANY_FORM, false),
    p("String", kind::STRING, false),
];
const ADD_WEATHER: &[Param] = &[
    p("Form", kind::ANY_FORM, false),
    p("Weather ID", kind::WEATHER_ID, false),
    p("Integer", kind::INT, false),
    p("Global", kind::GLOBAL, true),
];

const fn cmd(
    offset: u32,
    name: &'static str,
    params: &'static [Param],
    execute: AbiFn,
    returns: Returns,
) -> Cmd {
    Cmd {
        opcode: OPCODE_BASE + offset,
        name,
        short: "",
        params,
        execute,
        eval: None,
        needs_ref: false,
        returns,
    }
}

const NUM: Returns = Returns::Default;

/// The commands, in the order of their opcodes.
pub static COMMANDS: [Cmd; 14] = [
    cmd(
        0x29,
        "GetRegionWeatherOverride",
        ONE_FORM,
        get_override,
        NUM,
    ),
    cmd(
        0x2a,
        "SetRegionWeatherOverride",
        FORM_INT,
        set_override,
        NUM,
    ),
    cmd(
        0x2b,
        "GetRegionWeatherPriority",
        ONE_FORM,
        get_priority,
        NUM,
    ),
    cmd(
        0x2c,
        "SetRegionWeatherPriority",
        FORM_INT,
        set_priority,
        NUM,
    ),
    cmd(
        0x2d,
        "IsWeatherInRegion",
        TWO_FORMS,
        is_weather_in_region,
        NUM,
    ),
    cmd(0x2e, "RemoveRegionWeather", TWO_FORMS, remove_weather, NUM),
    cmd(0x2f, "AddRegionWeather", ADD_WEATHER, add_weather, NUM),
    cmd(
        0x30,
        "GetRegionWeathers",
        ONE_FORM,
        get_weathers,
        Returns::Array,
    ),
    cmd(0x31, "ClearRegionWeathers", ONE_FORM, clear_weathers, NUM),
    cmd(
        0xbc,
        "GetRegionMapName",
        ONE_FORM,
        get_map_name,
        Returns::String,
    ),
    cmd(0xbd, "SetRegionMapName", FORM_STRING, set_map_name, NUM),
    cmd(
        0xd1,
        "GetNthRegionWeatherType",
        FORM_INT,
        nth_type,
        Returns::Form,
    ),
    cmd(0xd2, "GetNthRegionWeatherChance", FORM_INT, nth_chance, NUM),
    cmd(
        0xd3,
        "GetNthRegionWeatherGlobal",
        FORM_INT,
        nth_global,
        Returns::Form,
    ),
];

/// `kVtbl_TESRegion` and `kVtbl_TESWeather`.
pub(crate) const VTBL_REGION: u32 = 0x0102_397c;
pub(crate) const VTBL_WEATHER: u32 = 0x0103_168c;
/// `TESRegion::pRegionDataList`.
pub(crate) const REGION_DATA_LIST: u32 = 0x18;
/// `TESRegionDataList::Find` and the data types `REGION_DATA_ID::WEATHER`, `MAP`.
pub(crate) const DATA_LIST_FIND: u32 = 0x004f_35b0;
pub(crate) const DATA_WEATHER: u32 = 3;
pub(crate) const DATA_MAP: u32 = 4;
/// `TESRegionData::bOverride`, `ucPriority`; `TESRegionDataWeather::kWeatherList`.
pub(crate) const DATA_OVERRIDE: u32 = 4;
pub(crate) const DATA_PRIORITY: u32 = 6;
pub(crate) const WEATHER_LIST: u32 = 8;
/// `TESRegionData::SetPriority` (`thiscall`, a byte).
pub(crate) const SET_PRIORITY: u32 = 0x004f_15c0;
/// `TESWeatherList::FlushList` (`thiscall`).
pub(crate) const FLUSH_LIST: u32 = 0x0058_2780;
/// `WeatherEntry`: `pWeather`, `uiChance`, `pChanceVar`.
pub(crate) const ENTRY_SIZE: u32 = 12;
const ENTRY_CHANCE: u32 = 4;
const ENTRY_GLOBAL: u32 = 8;
/// `TESRegionDataMap::GetMapName` and `SetMapName` (virtual slots).
pub(crate) const GET_MAP_NAME_SLOT: u32 = 0x2c;
pub(crate) const SET_MAP_NAME_SLOT: u32 = 0x30;
/// `TESDataHandler` (`011c3f2c`), its `pRegionDataManager` (+0x624), and the manager's virtual
/// `ConstructRegionData` (slot +4).
pub(crate) const DATA_HANDLER: u32 = 0x011c_3f2c;
pub(crate) const REGION_DATA_MANAGER: u32 = 0x624;
pub(crate) const CONSTRUCT_REGION_DATA_SLOT: u32 = 4;

/// The region's data of type `id`, 0 for none (or no data list).
fn region_data(e: &mut Engine, region: u32, id: u32) -> u32 {
    let data_list = e.mem.u32(region + REGION_DATA_LIST);
    if data_list == 0 {
        return 0;
    }
    e.call(DATA_LIST_FIND, &args![data_list, id]).u32()
}

/// The first argument when it is a region, else 0; the result starts at 0.
fn region_arg(e: &mut Engine, a: &CommandArgs) -> (u32, Read) {
    let read = Read::of(e, a);
    let region = if read.ok && is_type(e, read.form(0), VTBL_REGION) {
        read.form(0)
    } else {
        0
    };
    (region, read)
}

/// The weather data of the region argument, 0 for none.
fn weather_data_arg(e: &mut Engine, a: &CommandArgs) -> (u32, Read) {
    let (region, read) = region_arg(e, a);
    let data = if region == 0 {
        0
    } else {
        region_data(e, region, DATA_WEATHER)
    };
    (data, read)
}

fn get_override(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (data, _) = weather_data_arg(e, &a);
    if data != 0 {
        let v = f64::from(e.mem.u8(data + DATA_OVERRIDE));
        a.set_result(e, v);
        console_number(e, "GetRegionWeatherOverride >> %.f", v);
    }
    handled(true)
}

/// `bOverride` takes the integer's low byte (the plugin assigns the `int` to the `bool`).
fn set_override(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let (data, read) = weather_data_arg(e, &a);
    if data != 0 {
        let on = read.int(1, u32::MAX) != 0;
        e.mem.set_u8(data + DATA_OVERRIDE, u8::from(on));
        a.set_result(e, 1.0);
    }
    handled(true)
}

fn get_priority(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (data, _) = weather_data_arg(e, &a);
    if data != 0 {
        let v = f64::from(e.mem.u8(data + DATA_PRIORITY));
        a.set_result(e, v);
        console_number(e, "GetRegionWeatherPriority >> %.f", v);
    }
    handled(true)
}

/// A priority from 0 to 100, through the game's `SetPriority`; any other answers 0.
fn set_priority(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    let priority = read.int(1, u32::MAX) as i32;
    if !read.ok || !is_type(e, read.form(0), VTBL_REGION) || !(0..=100).contains(&priority) {
        return handled(true);
    }
    let data = region_data(e, read.form(0), DATA_WEATHER);
    if data != 0 {
        e.call(SET_PRIORITY, &args![data, priority as u32]);
        a.set_result(e, 1.0);
    }
    handled(true)
}

/// The region's weather data and the weather argument, both checked; `None` otherwise.
fn region_and_weather(e: &mut Engine, a: &CommandArgs) -> Option<(u32, u32, Read)> {
    let (region, read) = region_arg(e, a);
    if region == 0 || !is_type(e, read.form(1), VTBL_WEATHER) {
        return None;
    }
    let weather = read.form(1);
    let data = region_data(e, region, DATA_WEATHER);
    (data != 0).then_some((data, weather, read))
}

/// The node of the weather list holding an entry for `weather`, 0 for none.
fn entry_node(e: &Engine, data: u32, weather: u32) -> u32 {
    for node in list::nodes(e, data + WEATHER_LIST) {
        if list::is_empty(e, node) {
            break;
        }
        let entry = e.mem.u32(node);
        if entry != 0 && e.mem.u32(entry) == weather {
            return node;
        }
    }
    0
}

fn print(e: &mut Engine, text: &str) {
    if nvse::commands::is_console_mode(e) {
        nvse::commands::console_print(e, text, &[]);
    }
}

fn is_weather_in_region(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    if let Some((data, weather, _)) = region_and_weather(e, &a) {
        if entry_node(e, data, weather) != 0 {
            print(e, "The weather is found in Region Data");
            a.set_result(e, 1.0);
        } else {
            print(e, "The weather is NOT found in Region Data");
        }
    }
    handled(true)
}

/// The entry's node emptied by moving the next node into it; the entry itself is not freed (the
/// plugin leaves it).
fn remove_weather(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    if let Some((data, weather, _)) = region_and_weather(e, &a) {
        let node = entry_node(e, data, weather);
        if node != 0 {
            list::remove_head(e, node);
            print(e, "The weather is removed from Region Data");
            a.set_result(e, 1.0);
        } else {
            print(e, "The pWeather is NOT found in Region Data");
        }
    }
    handled(true)
}

/// A new entry (the game's heap) at the head of the list; a weather already listed answers 0 and
/// adds nothing.
fn add_weather(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    if let Some((data, weather, read)) = region_and_weather(e, &a) {
        if entry_node(e, data, weather) == 0 {
            let entry = support::allocate(e, ENTRY_SIZE);
            e.mem.set_u32(entry, weather);
            e.mem.set_u32(entry + ENTRY_CHANCE, read.int(2, 0));
            e.mem.set_u32(entry + ENTRY_GLOBAL, read.form(3));
            list::add_head(e, data + WEATHER_LIST, entry);
            a.set_result(e, 1.0);
        }
    }
    handled(true)
}

/// An array of the region's weathers, empty for anything else.
fn get_weathers(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (data, _) = weather_data_arg(e, &a);
    let mut weathers = Vec::new();
    if data != 0 {
        for entry in list::items(e, data + WEATHER_LIST) {
            if entry != 0 {
                weathers.push(e.mem.u32(entry));
            }
        }
    }
    set_form_array(e, &a, &weathers);
    handled(true)
}

fn clear_weathers(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let (data, _) = weather_data_arg(e, &a);
    if data != 0 {
        e.call(FLUSH_LIST, &args![data + WEATHER_LIST]);
        a.set_result(e, 1.0);
    }
    handled(true)
}

/// The map name, assigned only when the region has map data.
fn get_map_name(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let (region, _) = region_arg(e, &a);
    if region != 0 {
        let data = region_data(e, region, DATA_MAP);
        if data != 0 {
            let at = e.vcall(data, GET_MAP_NAME_SLOT, &args![]).u32();
            let name = support::c_text(e, at);
            set_string(e, &a, &name);
        }
    }
    handled(true)
}

/// Sets the map data's name; a region without map data gets a new one from the game's region
/// data manager (`ConstructRegionData(MAP)`), added at the head of its data list.
fn set_map_name(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let (region, read) = region_arg(e, &a);
    if region == 0 {
        return handled(true);
    }
    let data_list = e.mem.u32(region + REGION_DATA_LIST);
    if data_list == 0 {
        return handled(true);
    }
    let name = nvse::commands::arg_in_buffer(e, &read, 1, 260, "SetRegionMapName");
    let mut data = region_data(e, region, DATA_MAP);
    if data == 0 {
        let handler = e.mem.u32(DATA_HANDLER);
        let manager = e.mem.u32(handler + REGION_DATA_MANAGER);
        data = e
            .vcall(manager, CONSTRUCT_REGION_DATA_SLOT, &args![DATA_MAP])
            .u32();
        if data == 0 {
            return handled(true);
        }
        set_name(e, data, &name);
        list::add_head(e, data_list, data);
    } else {
        set_name(e, data, &name);
    }
    a.set_result(e, 1.0);
    handled(true)
}

fn set_name(e: &mut Engine, data: u32, name: &[u8]) {
    let size = (name.len() as u32 + 1).next_multiple_of(4);
    e.with_stack(size, |e, buffer| {
        e.mem.write(buffer.addr(), name);
        e.mem.set_u8(buffer.addr() + name.len() as u32, 0);
        e.vcall(data, SET_MAP_NAME_SLOT, &args![buffer.addr()]);
    });
}

/// The entry at `index` (above 0, from the head), 0 for none.
fn nth_entry(e: &mut Engine, a: &CommandArgs) -> u32 {
    let (data, read) = weather_data_arg(e, a);
    let index = read.int(1, u32::MAX) as i32;
    if data == 0 || index <= 0 || list::is_empty(e, data + WEATHER_LIST) {
        return 0;
    }
    let node = list::node_at(e, data + WEATHER_LIST, index as u32);
    if node == 0 {
        0
    } else {
        e.mem.u32(node)
    }
}

fn nth_type(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let entry = nth_entry(e, &a);
    if entry != 0 {
        let weather = e.mem.u32(entry);
        if weather != 0 {
            let id = form_id(e, weather);
            a.set_result(e, f64::from(id));
        }
    }
    handled(true)
}

fn nth_chance(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let entry = nth_entry(e, &a);
    if entry != 0 {
        let chance = f64::from(e.mem.u32(entry + ENTRY_CHANCE));
        a.set_result(e, chance);
    }
    handled(true)
}

/// The chance global's id, asked only of an entry whose chance is not 0.
fn nth_global(e: &mut Engine, w: &[u32]) -> Ret {
    let a = CommandArgs::new(w);
    let entry = nth_entry(e, &a);
    if entry != 0 && e.mem.u32(entry + ENTRY_CHANCE) != 0 {
        let global = e.mem.u32(entry + ENTRY_GLOBAL);
        if global != 0 {
            let id = form_id(e, global);
            a.set_form_result(e, id);
        }
    }
    handled(true)
}

#[cfg(test)]
#[path = "regions_tests.rs"]
mod tests;
