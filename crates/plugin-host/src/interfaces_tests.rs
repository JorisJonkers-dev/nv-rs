// SPDX-License-Identifier: GPL-3.0-only
//! The interfaces `QueryInterface` hands out, against the made-up DLL (`testdll`) and through
//! their own function words, called as a plugin calls them (cdecl, through the interpreter).

use super::*;
use crate::testdll::{self as dll, build_ifaces};
use crate::{call_guest, load, plugins_loaded, reports, set_enabled};

const DATA: u32 = 0x0300_0000;
const OFFSET: u32 = 0x0300_0f00;
const SCRIPT: u32 = 0x0300_1000;
const LIST: u32 = 0x0300_2000;
/// Scratch memory the tests hand the interfaces as the plugin's buffers.
const BUF: u32 = 0x0300_4000;

fn engine() -> Engine {
    let mut e = Engine::new();
    e.map(0x0118_e000, 0x9000);
    e.map(DATA, 0x1_0000);
    nvse::table::install(&mut e);
    e
}

/// An engine with the made-up plugin loaded; its index.
fn loaded() -> (Engine, usize) {
    let mut e = engine();
    set_enabled(&mut e, true);
    let i = load(&mut e, "test.dll", &build_ifaces()).expect("loads");
    (e, i)
}

/// The function word at `slot` of interface `id` (after its version word when it has one).
fn word(e: &mut Engine, id: u32, slot: u32) -> u32 {
    let table = query(e, id);
    assert_ne!(table, 0, "interface {id}");
    let head = u32::from(!matches!(id, 5 | 6 | 8 | 9));
    e.mem.u32(table + 4 * (head + slot))
}

/// Calls slot `slot` of interface `id` as plugin `p` does.
fn call(e: &mut Engine, p: usize, id: u32, slot: u32, args: &[u32]) -> u32 {
    let f = word(e, id, slot);
    call_guest(e, p, f, args).expect("the call returns")
}

fn put_text(e: &mut Engine, at: u32, s: &[u8]) -> u32 {
    e.mem.write(at, s);
    e.mem.set_u8(at + s.len() as u32, 0);
    at
}

fn put_element(e: &mut Engine, at: u32, word: u64, kind: u8) -> u32 {
    e.mem.set_u64(at, word);
    e.mem.set_u8(at + 8, kind);
    at
}

/// The made-up plugin asks for every interface in its `Load`: each id but messaging's has its own
/// table now (none answers 0), and the command table finds the plugin's own command by name.
#[test]
fn a_plugin_gets_every_interface_and_finds_its_command_by_name() {
    let (mut e, i) = loaded();
    let base = plugins_loaded(&mut e)[i].base + 0x1000;
    let mut tables = Vec::new();
    for id in [0, 1, 3, 4, 5, 6, 7, 8, 9] {
        let got = e.mem.u32(base + dll::G_IFACE + 4 * id);
        assert_ne!(got, 0, "interface {id}");
        assert_eq!(got, query(&mut e, id));
        tables.push(got);
    }
    tables.sort_unstable();
    tables.dedup();
    assert_eq!(tables.len(), 9, "one table each");
    let record = nvse::table::record_of(&e, dll::OPCODE_BASE);
    assert_eq!(e.mem.u32(base + dll::G_FOUND), record);
    assert!(
        !reports(&mut e)
            .iter()
            .any(|l| l.contains("is not provided")),
        "{:?}",
        reports(&mut e)
    );
}

/// The versions xNVSE 6.4.9 writes first in the tables that have one.
#[test]
fn the_tables_carry_xnvses_versions() {
    let (mut e, _) = loaded();
    for (id, v) in [(0, 2), (1, 3), (3, 2), (4, 1), (7, 4)] {
        let t = query(&mut e, id);
        assert_eq!(e.mem.u32(t), v, "interface {id}");
    }
    // Messaging stays where it was, and an id past the last answers nothing.
    assert_eq!(query(&mut e, 2), 0);
    assert_eq!(query(&mut e, 10), 0);
    assert_eq!(query(&mut e, 99), 0);
}

/// Every slot of every table has its function: none stops the call and names itself.
#[test]
fn every_slot_has_its_function() {
    let (mut e, _) = loaded();
    let missing: Vec<String> = state(&mut e)
        .thunks
        .iter()
        .filter(|t| t.name.starts_with("NVSE") && t.f.is_none())
        .map(|t| t.name.clone())
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}

/// `GetRequiredNVSEVersion`: 0 for no command and the game's, the release a command of xNVSE
/// came with, -1 for a plugin's.
#[test]
fn the_required_version_is_the_release_of_xnvses_command() {
    let (mut e, i) = loaded();
    assert_eq!(call(&mut e, i, 3, 5, &[0]), 0);
    let record = BUF + 0x100;
    for (op, want) in [
        (0x1100, 0),
        (0x1400, 0),
        (0x14d7, 0),
        (0x14d8, 1),
        (0x14f7, 2),
        (0x1520, 2),
        (0x1521, 3),
        (0x1604, 4),
        (0x161f, 5),
        (0x1700, 5),
        (0x2000, u32::MAX),
        (dll::OPCODE_BASE, u32::MAX),
    ] {
        e.mem.set_u32(record + 8, op);
        assert_eq!(call(&mut e, i, 3, 5, &[record]), want, "{op:#x}");
    }
}

/// `GetSavePath`: empty before a save or load, then the co-save's path; the same text while it
/// does not change.
#[test]
fn the_save_path_is_the_last_co_save() {
    let (mut e, i) = loaded();
    let at = call(&mut e, i, 0, 10, &[]);
    assert_eq!(e.mem.cstr(at), b"");
    e.ext::<nvse::Nvse>().saveload.save_path = b"C:\\Saves\\Save 1.nvse".to_vec();
    let at = call(&mut e, i, 0, 10, &[]);
    assert_eq!(e.mem.cstr(at), b"C:\\Saves\\Save 1.nvse");
    assert_eq!(call(&mut e, i, 0, 10, &[]), at);
}

/// `ExtractFormatStringArgs` with one parameter before the format string: that one into the
/// first pointer, the formatted text into the buffer.
#[test]
fn extract_format_string_args_formats_into_the_buffer() {
    let (mut e, i) = loaded();
    // Parameters: an integer, then the format string and its 20 (`kParams_FormatString`).
    let params = BUF + 0x800;
    e.mem.set_u32(params + 4, 1);
    for k in 1..22 {
        e.mem
            .set_u32(params + 12 * k + 4, if k == 1 { 0 } else { 2 });
        e.mem.set_u32(params + 12 * k + 8, u32::from(k > 1));
    }
    // The line: count 2, n 7, then the format string "hello".
    let mut line = vec![0u8, 0, 0, 0, 2, 0, b'n'];
    line.extend(7i32.to_le_bytes());
    line.extend(5u16.to_le_bytes());
    line.extend(b"hello");
    e.mem.write(DATA, &line);
    e.mem.set_u32(OFFSET, 4);
    let (buffer, n) = (BUF + 0x900, BUF + 0x980);
    let ok = call(
        &mut e,
        i,
        6,
        3,
        &[1, buffer, params, DATA, OFFSET, SCRIPT, LIST, 23, n],
    );
    assert_eq!(ok, 1);
    assert_eq!(e.mem.u32(n), 7);
    assert_eq!(e.mem.cstr(buffer), b"hello");
}

/// `DecompileToBuffer` of no script: 0 and an empty buffer; the call is `__stdcall`.
#[test]
fn decompile_to_buffer_of_no_script_is_empty() {
    let (mut e, i) = loaded();
    e.mem.write(BUF + 0x900, b"junk\0");
    assert_eq!(call(&mut e, i, 6, 7, &[0, 0, BUF + 0x900]), 0);
    assert_eq!(e.mem.cstr(BUF + 0x900), b"");
    assert!(state(&mut e)
        .thunks
        .iter()
        .any(|t| t.name == "NVSEScriptInterface.DecompileToBuffer" && t.stdcall));
}

/// The command table: by opcode, by name, the return type and the parent plugin (the game's
/// commands have none, xNVSE's own are "NVSE", a plugin's its `PluginInfo`), and plugins by name
/// and by DLL name without case.
#[test]
fn the_command_table_finds_commands_and_their_plugins() {
    let (mut e, i) = loaded();
    let record = nvse::table::record_of(&e, dll::OPCODE_BASE);
    assert_eq!(call(&mut e, i, 3, 2, &[dll::OPCODE_BASE]), record);
    let name = put_text(&mut e, BUF, b"TestPluginAnswer");
    assert_eq!(call(&mut e, i, 3, 3, &[name]), record);
    let none = put_text(&mut e, BUF, b"NoSuchCommandAnywhere");
    assert_eq!(call(&mut e, i, 3, 3, &[none]), 0);
    assert_eq!(call(&mut e, i, 3, 4, &[record]), 0, "a number");
    // Start and End bound the table, the plugin's record inside.
    let (start, end) = (call(&mut e, i, 3, 0, &[]), call(&mut e, i, 3, 1, &[]));
    assert!(
        start < record && record < end,
        "{start:#x} {record:#x} {end:#x}"
    );

    let info = call(&mut e, i, 3, 6, &[record]);
    assert_ne!(info, 0);
    assert_eq!(e.mem.u32(info), 1);
    assert_eq!(e.mem.cstr(e.mem.u32(info + 4)), b"TestPlugin");
    assert_eq!(e.mem.u32(info + 8), 7);
    // The same PluginInfo by its name and its DLL's, without case.
    let n = put_text(&mut e, BUF, b"testplugin");
    assert_eq!(call(&mut e, i, 3, 7, &[n]), info);
    let f = put_text(&mut e, BUF, b"TEST.DLL");
    assert_eq!(call(&mut e, i, 3, 8, &[f]), info);
    let missing = put_text(&mut e, BUF, b"NotLoaded");
    assert_eq!(call(&mut e, i, 3, 7, &[missing]), 0);

    // A command record of the game's own range and one of xNVSE's.
    e.mem.set_u32(BUF + 0x100 + 8, 0x1100);
    assert_eq!(call(&mut e, i, 3, 6, &[BUF + 0x100]), 0);
    e.mem.set_u32(BUF + 0x100 + 8, 0x1500);
    let nvse_info = call(&mut e, i, 3, 6, &[BUF + 0x100]);
    assert_eq!(e.mem.cstr(e.mem.u32(nvse_info + 4)), b"NVSE");
    assert_eq!(
        e.mem.u32(nvse_info + 8),
        nvse::VERSION.0,
        "NVSE_VERSION_INTEGER"
    );
}

/// String variables: made by a script's mod, read, set; with no owning script nothing is made.
#[test]
fn string_variables_are_made_read_and_set() {
    let (mut e, i) = loaded();
    e.mem.set_u32(SCRIPT + 0xc, 0x0500_0001);
    let hello = put_text(&mut e, BUF, b"hello");
    let id = call(&mut e, i, 4, 2, &[hello, SCRIPT]);
    assert_ne!(id, 0);
    assert_eq!(vars::string(&e, id).as_deref(), Some(&b"hello"[..]));
    let at = call(&mut e, i, 4, 0, &[id]);
    assert_eq!(e.mem.cstr(at), b"hello");
    // The same copy while the text is the same.
    assert_eq!(call(&mut e, i, 4, 0, &[id]), at);
    let world = put_text(&mut e, BUF + 0x40, b"world");
    call(&mut e, i, 4, 1, &[id, world]);
    let again = call(&mut e, i, 4, 0, &[id]);
    assert_eq!(e.mem.cstr(again), b"world");
    assert_eq!(call(&mut e, i, 4, 0, &[0x7fff_fff0]), 0, "no such string");
    assert_eq!(call(&mut e, i, 4, 2, &[hello, 0]), 0, "no owning script");
}

/// Array variables: an array from elements, a string map and a number map, their elements read,
/// set and appended, the container types and keys, and a result assigned.
#[test]
fn array_variables_are_made_read_and_changed() {
    let (mut e, i) = loaded();
    // CreateArray([2.5, "x"]).
    put_element(&mut e, BUF, 2.5f64.to_bits(), 1);
    let x = put_text(&mut e, BUF + 0x200, b"x");
    put_element(&mut e, BUF + 16, u64::from(x), 3);
    let arr = call(&mut e, i, 5, 0, &[BUF, 2, SCRIPT]);
    assert!(vars::array_exists(&e, arr));
    assert_eq!(call(&mut e, i, 5, 6, &[arr]), 2, "size");
    assert_eq!(call(&mut e, i, 5, 10, &[arr]), 1, "packed");
    assert_eq!(call(&mut e, i, 5, 11, &[arr]), 0, "an array");
    assert_eq!(call(&mut e, i, 5, 7, &[arr]), arr, "looked up");
    // GetElement(arr, 1) -> "x".
    put_element(&mut e, BUF + 0x40, 1f64.to_bits(), 1);
    assert_eq!(call(&mut e, i, 5, 8, &[arr, BUF + 0x40, BUF + 0x60]), 1);
    assert_eq!(e.mem.u8(BUF + 0x68), 3);
    assert_eq!(e.mem.cstr(e.mem.u32(BUF + 0x60)), b"x");
    // AppendElement(arr, 9.0): a third element.
    put_element(&mut e, BUF + 0x80, 9f64.to_bits(), 1);
    call(&mut e, i, 5, 5, &[arr, BUF + 0x80]);
    assert_eq!(call(&mut e, i, 5, 6, &[arr]), 3);
    // GetElements: values and keys in order.
    assert_eq!(call(&mut e, i, 5, 9, &[arr, BUF + 0x400, BUF + 0x500]), 1);
    assert_eq!(e.mem.f64(BUF + 0x400), 2.5);
    assert_eq!(e.mem.f64(BUF + 0x420), 9.0);
    assert_eq!(e.mem.f64(BUF + 0x520), 2.0, "the third key");
    assert_eq!(call(&mut e, i, 5, 12, &[arr, BUF + 0x40]), 1, "has key 1");

    // CreateStringMap(["a"], [4.0]); SetElement(map, "b", 5.0).
    let a = put_text(&mut e, BUF + 0x210, b"a");
    e.mem.set_u32(BUF + 0x100, a);
    put_element(&mut e, BUF + 0x110, 4f64.to_bits(), 1);
    let map = call(&mut e, i, 5, 1, &[BUF + 0x100, BUF + 0x110, 1, SCRIPT]);
    assert_eq!(call(&mut e, i, 5, 11, &[map]), 2, "a string map");
    let b = put_text(&mut e, BUF + 0x220, b"b");
    put_element(&mut e, BUF + 0x140, u64::from(b), 3);
    put_element(&mut e, BUF + 0x150, 5f64.to_bits(), 1);
    call(&mut e, i, 5, 4, &[map, BUF + 0x140, BUF + 0x150]);
    assert_eq!(call(&mut e, i, 5, 6, &[map]), 2);
    assert_eq!(call(&mut e, i, 5, 8, &[map, BUF + 0x140, BUF + 0x160]), 1);
    assert_eq!(e.mem.f64(BUF + 0x160), 5.0);
    // A number key on a string map finds nothing.
    assert_eq!(call(&mut e, i, 5, 8, &[map, BUF + 0x40, BUF + 0x160]), 0);
    assert_eq!(call(&mut e, i, 5, 5, &[map, BUF + 0x80]), 0);
    assert_eq!(call(&mut e, i, 5, 6, &[map]), 2, "no append to a map");

    // CreateMap([10.0], [1.0]): a number map.
    e.mem.set_f64(BUF + 0x180, 10.0);
    put_element(&mut e, BUF + 0x190, 1f64.to_bits(), 1);
    let nmap = call(&mut e, i, 5, 2, &[BUF + 0x180, BUF + 0x190, 1, SCRIPT]);
    assert_eq!(call(&mut e, i, 5, 11, &[nmap]), 1, "a map");
    assert_eq!(call(&mut e, i, 5, 10, &[nmap]), 0);

    // AssignCommandResult: the id as the result double; an array that does not exist is refused.
    assert_eq!(call(&mut e, i, 5, 3, &[arr, BUF + 0x300]), 1);
    assert_eq!(e.mem.f64(BUF + 0x300), f64::from(arr));
    assert_eq!(call(&mut e, i, 5, 3, &[0x7fff_0000, BUF + 0x300]), 0);
    assert!(reports(&mut e)
        .iter()
        .any(|l| l.contains("returns array") && l.contains("does not exist")));
    assert_eq!(call(&mut e, i, 5, 11, &[0x7fff_0000]), u32::MAX);
    assert_eq!(call(&mut e, i, 5, 6, &[0x7fff_0000]), 0);
    assert_eq!(call(&mut e, i, 5, 7, &[0x7fff_0000]), 0);
}

/// `ExtractArgsEx` stores each argument through the next pointer: a string as its text, an
/// integer as four bytes.
#[test]
fn extract_args_stores_each_argument_through_its_pointer() {
    let (mut e, i) = loaded();
    // Parameters: a string, an integer (`ParamInfo`: type text, type id, optional).
    let params = BUF + 0x800;
    e.mem.set_u32(params + 4, 0);
    e.mem.set_u32(params + 12 + 4, 1);
    // The line: opcode, length, then the arguments at offset 4: count 2, "abc", n 42.
    let mut line = vec![0u8, 0, 0, 0, 2, 0, 3, 0];
    line.extend(b"abc");
    line.push(b'n');
    line.extend(42i32.to_le_bytes());
    e.mem.write(DATA, &line);
    e.mem.set_u32(OFFSET, 4);
    let (s, n) = (BUF + 0x900, BUF + 0x980);
    e.mem.set_u32(n, 0xdead_beef);
    let ok = call(&mut e, i, 6, 2, &[params, DATA, OFFSET, SCRIPT, LIST, s, n]);
    assert_eq!(ok, 1);
    assert_eq!(e.mem.cstr(s), b"abc");
    assert_eq!(e.mem.u32(n), 42);
    assert_eq!(e.mem.u32(OFFSET), 4, "the offset word does not move");
}

/// The co-save: a save callback's records go into its section; a load callback reads them back
/// record by record, by peek, by size and skipped; with no callback running nothing is written.
#[test]
fn co_save_records_are_written_and_read_back() {
    let (mut e, i) = loaded();
    // Outside a callback a write answers no.
    let bytes = put_text(&mut e, BUF, b"abcd");
    assert_eq!(call(&mut e, i, 0, 3, &[0x5445_5354, 1, bytes, 4]), 0);
    // While a save callback writes: two records, the second opened and filled.
    ifaces(&mut e).writing = Some(Records::default());
    assert_eq!(call(&mut e, i, 0, 3, &[0x5445_5354, 1, bytes, 4]), 1);
    assert_eq!(call(&mut e, i, 0, 4, &[0x4e55_4d53, 2]), 1);
    call(&mut e, i, 0, 12, &[0x11]);
    call(&mut e, i, 0, 13, &[0x2233]);
    call(&mut e, i, 0, 14, &[0x4455_6677]);
    e.mem.set_u64(BUF + 0x10, 0x0102_0304_0506_0708);
    call(&mut e, i, 0, 15, &[BUF + 0x10]);
    let written = ifaces(&mut e).writing.take().unwrap();
    assert_eq!(written.chunks.len(), 2);
    assert_eq!(written.chunks[0].data, b"abcd");
    assert_eq!(written.chunks[1].kind, 0x4e55_4d53);
    assert_eq!(written.chunks[1].data.len(), 1 + 2 + 4 + 8);

    // Read back.
    ifaces(&mut e).reading = Some(Reading {
        chunks: written.chunks,
        ..Reading::default()
    });
    let (t, v, l) = (BUF + 0x40, BUF + 0x44, BUF + 0x48);
    assert_eq!(call(&mut e, i, 0, 6, &[t, v, l]), 1);
    assert_eq!(
        (e.mem.u32(t), e.mem.u32(v), e.mem.u32(l)),
        (0x5445_5354, 1, 4)
    );
    assert_eq!(call(&mut e, i, 0, 11, &[BUF + 0x60, 2]), 2, "peek");
    assert_eq!(
        call(&mut e, i, 0, 7, &[BUF + 0x70, 8]),
        4,
        "the rest of the record"
    );
    assert_eq!(e.mem.cstr(BUF + 0x70), b"abcd");
    assert_eq!(call(&mut e, i, 0, 6, &[t, v, l]), 1);
    assert_eq!(call(&mut e, i, 0, 16, &[]), 0x11);
    assert_eq!(call(&mut e, i, 0, 17, &[]), 0x2233);
    assert_eq!(call(&mut e, i, 0, 18, &[]), 0x4455_6677);
    call(&mut e, i, 0, 19, &[BUF + 0x80]);
    assert_eq!(e.mem.u64(BUF + 0x80), 0x0102_0304_0506_0708);
    assert_eq!(call(&mut e, i, 0, 6, &[t, v, l]), 0, "no third record");
    ifaces(&mut e).reading = None;
    assert_eq!(call(&mut e, i, 0, 6, &[t, v, l]), 0, "no section open");
}

/// A callback the plugin set during its `Load` is called by xNVSE's save, through the plugin's
/// entry in the list; one set later is reported, not called.
#[test]
fn a_save_callback_set_in_load_is_called_by_the_save() {
    let mut e = engine();
    set_enabled(&mut e, true);
    let i = crate::map_one(&mut e, "test.dll", &build_ifaces()).unwrap();
    crate::query_one(&mut e, i).unwrap();
    // The callback: WriteRecord('TEST', 3, "xy", 2); ret. Assembled in scratch memory.
    let write = word(&mut e, 0, 3);
    let data = put_text(&mut e, BUF + 0x10, b"xy");
    let mut code = vec![0x6a, 2, 0x68];
    code.extend(data.to_le_bytes());
    code.extend([0x6a, 3, 0x68]);
    code.extend(0x5445_5354u32.to_le_bytes());
    code.push(0xb8);
    code.extend(write.to_le_bytes());
    code.extend([0xff, 0xd0, 0x83, 0xc4, 0x10, 0xc3]); // call eax; add esp,16; ret
    e.mem.write(BUF + 0x100, &code);
    // SetSaveCallback(handle, cb) as the plugin's Load would.
    call(&mut e, i, 0, 0, &[i as u32, BUF + 0x100]);
    crate::load_one(&mut e, i).unwrap();
    let entry = nvse::plugins::built_ins(&e)
        .into_iter()
        .find(|p| p.file == "test.dll")
        .unwrap();
    let mut out = Records::default();
    (entry.save.expect("a save hook"))(&mut e, &mut out);
    assert_eq!(out.chunks.len(), 1);
    assert_eq!(
        (out.chunks[0].kind, out.chunks[0].version),
        (0x5445_5354, 3)
    );
    assert_eq!(out.chunks[0].data, b"xy");
    assert!(entry.load.is_none() && entry.new_game.is_none());
    // Set again now that it is loaded: kept, and the report says it is not called.
    call(&mut e, i, 0, 1, &[i as u32, BUF + 0x100]);
    assert!(reports(&mut e)
        .iter()
        .any(|l| l.contains("set after NVSEPlugin_Load is not called")));
    // A handle that is no plugin sets nothing.
    call(&mut e, i, 0, 2, &[99, BUF + 0x100]);
    assert_eq!(state(&mut e).plugins[i].callbacks.new_game, 0);
}

/// The data interface: its functions as words a plugin calls, the preload count's word, the
/// variable maps as handles, the input hook object; the inventory reference map 0 as xNVSE
/// answers, and an id xNVSE does not know reported, not a stop.
#[test]
fn the_data_interface_gives_what_it_has_and_reports_the_rest() {
    let (mut e, i) = loaded();
    let is_lambda = call(&mut e, i, 7, 1, &[10]);
    assert_ne!(is_lambda, 0);
    assert_eq!(call_guest(&mut e, i, is_lambda, &[SCRIPT]).unwrap(), 0);
    for id in 1..=22 {
        assert_ne!(call(&mut e, i, 7, 1, &[id]), 0, "GetFunc({id})");
    }
    for id in [0, 23] {
        assert_eq!(call(&mut e, i, 7, 1, &[id]), 0, "GetFunc({id}): not given");
    }
    let w = call(&mut e, i, 7, 2, &[1]);
    assert_eq!(e.mem.u32(w), 0);
    assert_eq!(call(&mut e, i, 7, 2, &[2]), 0);
    assert_ne!(call(&mut e, i, 7, 0, &[1]), 0, "the input hook object");
    assert_eq!(call(&mut e, i, 7, 0, &[4]), 0);
    assert_eq!(call(&mut e, i, 7, 0, &[5]), 0);
    let lines = reports(&mut e);
    for want in [
        "GetSingleton(5) is not provided",
        "GetFunc(0) is not provided",
        "GetFunc(23) is not provided",
    ] {
        assert!(lines.iter().any(|l| l.contains(want)), "{lines:?}");
    }
    assert!(
        !lines.iter().any(|l| l.contains("GetSingleton(4)")),
        "xNVSE's own answer: {lines:?}"
    );
}

/// x86 code a plugin would have: `mov ecx, a; mov edx, b; mov eax, f; call eax; ret` (a
/// `__fastcall` of `f(a, b)`), written at `at`.
fn fastcall_stub(e: &mut Engine, at: u32, f: u32, a: u32, b: u32) -> u32 {
    let mut code = vec![0xb9];
    code.extend_from_slice(&a.to_le_bytes());
    code.push(0xba);
    code.extend_from_slice(&b.to_le_bytes());
    code.push(0xb8);
    code.extend_from_slice(&f.to_le_bytes());
    code.extend_from_slice(&[0xff, 0xd0, 0xc3]);
    e.mem.write(at, &code);
    at
}

/// A plugin's `FormExtraData` through `GetFunc` 18 to 22 (fastcall): added, found by name, listed,
/// removed by name; the store calls the plugin's own virtual functions (its x86 code: `GetName`,
/// `GetVersion`, `OnRemoval`, `DeleteThis`).
#[test]
fn a_plugins_form_extra_data_is_kept_and_told_of_its_removal() {
    let (mut e, i) = loaded();
    let code = BUF + 0x800;
    // GetName: lea eax, [ecx+0x10]; ret.
    e.mem.write(code, &[0x8d, 0x41, 0x10, 0xc3]);
    // GetVersion: mov eax, 1; ret.
    e.mem.write(code + 0x10, &[0xb8, 1, 0, 0, 0, 0xc3]);
    // OnRemoval(form, reason): mov eax, [esp+8]; mov [ecx+0x18], eax; mov al, 1; ret 8.
    e.mem.write(
        code + 0x20,
        &[
            0x8b, 0x44, 0x24, 0x08, 0x89, 0x41, 0x18, 0xb0, 0x01, 0xc2, 0x08, 0x00,
        ],
    );
    // DeleteThis: mov dword [ecx+0x1c], 1; ret.
    e.mem
        .write(code + 0x30, &[0xc7, 0x41, 0x1c, 1, 0, 0, 0, 0xc3]);
    let vtable = BUF + 0x900;
    for (slot, f) in [(1, 0x30), (2, 0), (3, 0x10), (5, 0x20)] {
        e.mem.set_u32(vtable + 4 * slot, code + f);
    }
    let data = BUF + 0xa00;
    e.mem.set_u32(data, vtable);
    let name = put_text(&mut e, BUF + 0xb00, b"Glow");
    e.mem.set_u32(data + 0x10, name);
    e.mem.set_u32(data + 0x18, 0xffff_ffff);
    let form = BUF + 0xc00;
    let stub = BUF + 0xd00;
    let add = call(&mut e, i, 7, 1, &[20]);
    let get = call(&mut e, i, 7, 1, &[18]);
    let get_all = call(&mut e, i, 7, 1, &[19]);
    let remove = call(&mut e, i, 7, 1, &[21]);
    let run = |e: &mut Engine, f: u32, a: u32, b: u32| {
        fastcall_stub(e, stub, f, a, b);
        call_guest(e, i, stub, &[]).expect("runs") & 0xff
    };
    assert_eq!(run(&mut e, add, form, data), 1);
    assert_eq!(run(&mut e, add, form, data), 0, "the name is there");
    assert_eq!(e.mem.u32(data + 8), 1, "held once");
    let other = put_text(&mut e, BUF + 0xb40, b"Glow");
    fastcall_stub(&mut e, stub, get, form, other);
    assert_eq!(call_guest(&mut e, i, stub, &[]).unwrap(), data);
    fastcall_stub(&mut e, stub, get_all, form, 0);
    assert_eq!(call_guest(&mut e, i, stub, &[]).unwrap(), 1);
    assert_eq!(run(&mut e, remove, form, other), 1);
    assert_eq!(e.mem.u32(data + 0x18), 0, "told: kManualRequest");
    assert_eq!(e.mem.u32(data + 0x1c), 1, "deleted: nothing holds it");
    assert!(state(&mut e).plugins[i].failed.is_none());
}

/// `GetSingleton(kNVSEData_DIHookControl)`: a guest copy of xNVSE's `DIHookControl` that a
/// plugin's code reads and writes; a key it disables and a key it queues reach xNVSE's input
/// hook after the call, and the hook's state is in the copy before the next one.
#[test]
fn the_input_hook_object_is_xnvses_keys() {
    let (mut e, i) = loaded();
    e.ext::<nvse::Nvse>().input.keys[0x1c].hold = true;
    let di = call(&mut e, i, 7, 0, &[1]);
    // xNVSE's layout: the singleton base's vtable, the keys at +4, the queue at +0x74C.
    assert_ne!(e.mem.u32(di), 0, "a vtable");
    assert_eq!(super::DI_QUEUE, 0x74c);
    let keys = di + 4;
    assert_eq!(e.mem.u8(keys + 0x1c * 7 + 3), 1, "Enter held");
    // The plugin's `SetKeyDisableState(0x39, true, kDisable_User)` and a `BufferedKeyPress` of
    // 0x10: a one-element queue (map of one block, offset 0, size 1).
    let code = BUF + 0x800;
    let block = BUF + 0x900;
    let map = BUF + 0x980;
    for (k, w) in [0x10u32, 0x80, 7, 0, u32::MAX].iter().enumerate() {
        e.mem.set_u32(block + 4 * k as u32, *w);
    }
    e.mem.set_u32(map, block);
    let queue = di + super::DI_QUEUE;
    let mut c = vec![0xc6, 0x05];
    c.extend_from_slice(&(keys + 0x39 * 7 + 5).to_le_bytes());
    c.push(1);
    for (off, v) in [(0u32, map), (4, 1), (8, 0), (12, 1)] {
        c.extend_from_slice(&[0xc7, 0x05]);
        c.extend_from_slice(&(queue + off).to_le_bytes());
        c.extend_from_slice(&v.to_le_bytes());
    }
    c.push(0xc3);
    e.mem.write(code, &c);
    call_guest(&mut e, i, code, &[]).unwrap();
    let input = &e.ext::<nvse::Nvse>().input;
    assert!(input.keys[0x39].user_disable);
    assert!(input.keys[0x1c].hold, "unchanged");
    assert_eq!(input.buffered.back(), Some(&[0x10, 0x80, 7, 0, u32::MAX]));
    assert_eq!(e.mem.u32(queue + 12), 0, "the guest queue emptied");
    e.ext::<nvse::Nvse>().input.keys[0x39].user_disable = false;
    // Any call into plugin code brings the copy up to date first.
    e.mem.set_u8(BUF + 0xff0, 0xc3);
    call_guest(&mut e, i, BUF + 0xff0, &[]).unwrap();
    assert_eq!(e.mem.u8(keys + 0x39 * 7 + 5), 0);
}

/// The array map's handle and `ArrayVarMap::DeleteBySelf` delete an array (with no handle,
/// nothing); an inventory reference that does not exist answers 0 by id and by itself; the
/// decompiler answers false for no script.
#[test]
fn the_data_interface_functions_work_on_the_built_in_state() {
    let (mut e, i) = loaded();
    let map = call(&mut e, i, 7, 0, &[2]);
    assert_ne!(map, 0);
    assert_eq!(
        call(&mut e, i, 7, 0, &[2]),
        map,
        "the same handle each time"
    );
    assert_ne!(call(&mut e, i, 7, 0, &[3]), map, "the string map's own");
    let delete = call(&mut e, i, 7, 1, &[4]);
    let a = nvse::vars::create_array(&mut e, 1, true, 0);
    assert!(nvse::vars::array_exists(&e, a));
    call_guest(&mut e, i, delete, &[0, a]).unwrap();
    assert!(nvse::vars::array_exists(&e, a), "no handle: nothing");
    call_guest(&mut e, i, delete, &[map, a]).unwrap();
    assert!(!nvse::vars::array_exists(&e, a));
    let strings = call(&mut e, i, 7, 0, &[3]);
    let delete = call(&mut e, i, 7, 1, &[5]);
    let s = nvse::vars::add_string(&mut e, 0, b"text", false);
    call_guest(&mut e, i, delete, &[strings, s]).unwrap();
    assert_eq!(nvse::vars::string(&e, s), None);

    let for_id = call(&mut e, i, 7, 1, &[2]);
    assert_eq!(call_guest(&mut e, i, for_id, &[0xff00_0001]).unwrap(), 0);
    let by_self = call(&mut e, i, 7, 1, &[3]);
    assert_eq!(call_guest(&mut e, i, by_self, &[BUF]).unwrap(), 0);

    let decompile = call(&mut e, i, 7, 1, &[12]);
    e.mem.set_u32(BUF, 0x5a5a_5a5a);
    assert_eq!(
        call_guest(&mut e, i, decompile, &[0, u32::MAX, BUF, 64]).unwrap(),
        0
    );
    assert_eq!(e.mem.u32(BUF), 0x5a5a_5a5a, "the buffer untouched");
}

/// The log path is the game folder (empty), and `DispatchEvent` of an unknown event answers no:
/// its variadic words are read past the fixed two without a fault at the stack's end.
#[test]
fn the_log_path_is_the_game_folder_and_an_unknown_event_is_not_dispatched() {
    let (mut e, i) = loaded();
    let path = call(&mut e, i, 9, 0, &[]);
    assert_eq!(e.mem.cstr(path), b"");
    let name = put_text(&mut e, BUF, b"NoSuchEvent");
    assert_eq!(call(&mut e, i, 8, 1, &[name, 0]), 0);
}

/// What a broken or hostile plugin hands the interfaces stops that call and never the engine: a
/// text that runs into unmapped memory, a record length or element count past the limits, an
/// element list that wraps the address space; and a plugin cannot set another plugin's
/// co-save callback.
#[test]
fn bad_arguments_stop_the_call_and_another_plugins_handle_sets_nothing() {
    let (mut e, i) = loaded();
    let end = DATA + 0x1_0000;
    assert!(
        e.mem.try_read(end, &mut [0u8; 1]).is_err(),
        "unmapped after DATA"
    );
    // A text with no NUL before the unmapped page: GetByName stops, no host panic.
    e.mem.write(end - 0x20, &[b'a'; 0x20]);
    let by_name = word(&mut e, 3, 3);
    assert!(call_guest(&mut e, i, by_name, &[end - 0x20]).is_err());
    // WriteRecord with a length past the limit stops before reading it.
    ifaces(&mut e).writing = Some(Records::default());
    let write = word(&mut e, 0, 3);
    assert!(call_guest(&mut e, i, write, &[0x5445_5354, 1, BUF, u32::MAX]).is_err());
    ifaces(&mut e).writing = None;
    // CreateArray with a count past the limit, and a list that wraps past 4 GB.
    let create = word(&mut e, 5, 0);
    assert!(call_guest(&mut e, i, create, &[BUF, u32::MAX, SCRIPT]).is_err());
    let map = word(&mut e, 5, 2);
    assert!(call_guest(&mut e, i, map, &[0xffff_fff8, BUF, 4, SCRIPT]).is_err());
    // A second plugin's handle: nothing set, and the report says why.
    let j = crate::map_one(&mut e, "other.dll", &build_ifaces()).expect("a second plugin maps");
    assert_ne!(i, j);
    call(&mut e, i, 0, 0, &[j as u32, BUF + 0x100]);
    assert_eq!(state(&mut e).plugins[j].callbacks.save, 0);
    assert!(reports(&mut e)
        .iter()
        .any(|l| l.contains("another plugin's handle is not set")));
    // Its own handle still sets it.
    call(&mut e, j, 0, 0, &[j as u32, BUF + 0x100]);
    assert_eq!(state(&mut e).plugins[j].callbacks.save, BUF + 0x100);
}

// ---- the event manager -----------------------------------------------------------------------

/// Where the stand-in plugin functions below record their calls.
const LOG: u32 = BUF + 0x2000;

/// Records one call: the count at `LOG`, then (this_obj, first parameter) per call.
fn record_call(e: &mut Engine, this_obj: u32, params: u32) {
    let n = e.mem.u32(LOG);
    e.mem.set_u32(LOG + 4 + 8 * n, this_obj);
    e.mem.set_u32(LOG + 8 + 8 * n, e.mem.u32(params));
    e.mem.set_u32(LOG, n + 1);
}
/// A handler that records its call and gives the element at `BUF + 0x1800` as its result.
fn handler_with_result(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    record_call(e, a[0], a[1]);
    let set = word(e, 8, 8);
    let p = owner_of(e, set);
    call_guest(e, p, set, &[BUF + 0x1800])?;
    Ok(0)
}
/// A handler that records its call and gives no result.
fn handler_quiet(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    record_call(e, a[0], a[1]);
    Ok(0)
}
/// A result callback: records the element's number, answers the word at `BUF + 0x1900`.
fn on_result(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    let n = e.mem.u32(BUF + 0x1a00);
    e.mem.set_f64(BUF + 0x1a08 + 8 * n, e.mem.f64(a[0]));
    e.mem.set_u32(BUF + 0x1a00, n + 1);
    assert_eq!(a[1], 0x1234, "anyData passed through");
    Ok(e.mem.u32(BUF + 0x1900))
}
/// A post-dispatch callback: records (anyData, retn).
fn on_post(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    e.mem.set_u32(BUF + 0x1b00, a[0]);
    e.mem.set_u32(BUF + 0x1b04, a[1]);
    e.mem.set_u32(BUF + 0x1b08, 1);
    Ok(0)
}

fn host_fn(e: &mut Engine, name: &str, f: HostFn, argc: u32) -> u32 {
    thunk(e, &format!("test.{name}"), Some(f), argc, false)
}

/// A plugin event with one integer parameter, registered through `RegisterEvent`.
fn plugin_event(e: &mut Engine, i: usize, name: &[u8]) -> u32 {
    let n = put_text(e, BUF + 0x1000, name);
    e.mem.set_u8(BUF + 0x1100, 1);
    assert_eq!(call(e, i, 8, 0, &[n, 1, BUF + 0x1100, 0]), 1);
    n
}

/// `RegisterEvent` and `RegisterEventWithAlias`: a name once, at most 15 parameters; the alias
/// finds the event too.
#[test]
fn plugins_register_events_by_name_and_alias() {
    let (mut e, i) = loaded();
    let n = plugin_event(&mut e, i, b"TestEvent");
    assert_eq!(call(&mut e, i, 8, 0, &[n, 1, BUF + 0x1100, 0]), 0, "taken");
    let many = put_text(&mut e, BUF + 0x1200, b"TooMany");
    assert_eq!(call(&mut e, i, 8, 0, &[many, 16, BUF + 0x1100, 0]), 0);
    let (name, alias) = (
        put_text(&mut e, BUF + 0x1200, b"Aliased"),
        put_text(&mut e, BUF + 0x1240, b"AliasOf"),
    );
    assert_eq!(call(&mut e, i, 8, 5, &[name, alias, 1, BUF + 0x1100, 0]), 1);
    assert_eq!(
        nvse::events::find(&mut e, b"AliasOf"),
        nvse::events::find(&mut e, b"Aliased")
    );
    assert!(nvse::events::find(&mut e, b"TestEvent").is_some());
}

/// A plugin's handler runs on a plugin's dispatch with the calling reference and the
/// arguments; `DispatchEventAlt` hands each result to the result callback, and a false answer
/// stops the dispatch (`kRetn_EarlyBreak`); an unknown event answers `kRetn_UnknownEvent`.
#[test]
fn native_handlers_run_and_give_results_to_the_dispatcher() {
    let (mut e, i) = loaded();
    let n = plugin_event(&mut e, i, b"TestEvent");
    let (h1, h2) = (
        host_fn(&mut e, "h1", handler_with_result, 2),
        host_fn(&mut e, "h2", handler_quiet, 2),
    );
    let label = put_text(&mut e, BUF + 0x1300, b"First");
    assert_eq!(call(&mut e, i, 8, 9, &[n, h1, i as u32, label, 5]), 1);
    assert_eq!(call(&mut e, i, 8, 3, &[n, h2]), 1);
    assert_eq!(call(&mut e, i, 8, 3, &[n, h2]), 0, "the same handler twice");
    put_element(&mut e, BUF + 0x1800, 7.5f64.to_bits(), T_NUMBER);
    let (result, post) = (
        host_fn(&mut e, "result", on_result, 2),
        host_fn(&mut e, "post", on_post, 2),
    );

    // Both run, highest priority first; the quiet one's result is an invalid element.
    e.mem.set_u32(BUF + 0x1900, 1);
    let r = call(&mut e, i, 8, 2, &[n, result, 0x1234, 0x0300_9000, 42]);
    assert_eq!(r as i8, 0, "kRetn_Normal");
    assert_eq!(e.mem.u32(LOG), 2);
    assert_eq!((e.mem.u32(LOG + 4), e.mem.u32(LOG + 8)), (0x0300_9000, 42));
    assert_eq!(e.mem.u32(BUF + 0x1a00), 2);
    assert_eq!(e.mem.f64(BUF + 0x1a08), 7.5);

    // A false answer stops after the first handler.
    e.mem.set_u32(BUF + 0x1900, 0);
    e.mem.set_u32(LOG, 0);
    let r = call(&mut e, i, 8, 2, &[n, result, 0x1234, 0, 1]);
    assert_eq!(r as i8, 1, "kRetn_EarlyBreak");
    assert_eq!(e.mem.u32(LOG), 1);

    // The thread-safe form off the game's main thread (as the test runs): kept for the tick,
    // which runs it and then the post callback with the outcome.
    e.mem.set_u32(BUF + 0x1900, 1);
    e.mem.set_u32(LOG, 0);
    let r = call(&mut e, i, 8, 7, &[n, result, 0x1234, post, 0, 3]);
    assert_eq!(r as i8, 2, "kRetn_Deferred");
    assert_eq!((e.mem.u32(LOG), e.mem.u32(BUF + 0x1b08)), (0, 0));
    nvse::events::tick(&mut e);
    assert_eq!(e.mem.u32(LOG), 2);
    assert_eq!(e.mem.u32(BUF + 0x1b08), 1);
    assert_eq!(
        (e.mem.u32(BUF + 0x1b00), e.mem.u32(BUF + 0x1b04)),
        (0x1234, 0)
    );

    let none = put_text(&mut e, BUF + 0x1400, b"NoSuchEvent");
    assert_eq!(call(&mut e, i, 8, 2, &[none, result, 0, 0]) as i8, -2);
    assert_eq!(call(&mut e, i, 8, 6, &[none, 0, 0]), 0);

    // Removed (at any priority), the handler no longer runs.
    assert_eq!(call(&mut e, i, 8, 4, &[n, h2]), 1);
    assert_eq!(call(&mut e, i, 8, 10, &[n, h1, 5]), 1);
    e.mem.set_u32(LOG, 0);
    call(&mut e, i, 8, 1, &[n, 0, 1]);
    assert_eq!(e.mem.u32(LOG), 0);
}

/// Handlers only for events already defined; a priority handler needs a plugin's handle.
#[test]
fn native_handlers_need_a_defined_event_and_a_plugin() {
    let (mut e, i) = loaded();
    let h = host_fn(&mut e, "h", handler_quiet, 2);
    let none = put_text(&mut e, BUF + 0x1400, b"NotDefinedYet");
    assert_eq!(call(&mut e, i, 8, 3, &[none, h]), 0);
    let n = plugin_event(&mut e, i, b"TestEvent");
    assert_eq!(
        call(&mut e, i, 8, 9, &[n, h, 99, 0, 5]),
        0,
        "no such handle"
    );
    assert_eq!(
        call(&mut e, i, 8, 9, &[n, 0, i as u32, 0, 5]),
        0,
        "no function"
    );
    assert_eq!(
        call(&mut e, i, 8, 9, &[n, h, i as u32, 0, 0]),
        0,
        "priority 0"
    );
}

/// The priority queries: first and last from a start priority, the ignore lists by plugin and
/// handler name, and the other handlers by priority as arrays (`Plugin`, `Handler`).
#[test]
fn the_priority_queries_see_plugin_handlers() {
    let (mut e, i) = loaded();
    let n = plugin_event(&mut e, i, b"TestEvent");
    let (a, b) = (
        host_fn(&mut e, "a", handler_quiet, 2),
        host_fn(&mut e, "b", handler_quiet, 2),
    );
    let (la, lb) = (
        put_text(&mut e, BUF + 0x1300, b"HandlerA"),
        put_text(&mut e, BUF + 0x1340, b"HandlerB"),
    );
    assert_eq!(call(&mut e, i, 8, 9, &[n, a, i as u32, la, 5]), 1);
    assert_eq!(call(&mut e, i, 8, 9, &[n, b, i as u32, lb, 1]), 1);
    let q = |e: &mut Engine, slot: u32, f: u32, p: u32, plugins: &[u32]| {
        e.mem.write(
            BUF + 0x1500,
            &plugins
                .iter()
                .flat_map(|x| x.to_le_bytes())
                .collect::<Vec<_>>(),
        );
        call(
            e,
            i,
            8,
            slot,
            &[n, f, p, 0, 0, BUF + 0x1500, plugins.len() as u32, 0, 0],
        )
    };
    assert_eq!(q(&mut e, 11, a, 5, &[]), 1, "a is first");
    assert_eq!(q(&mut e, 11, b, 1, &[]), 0, "b is not");
    assert_eq!(q(&mut e, 12, b, 1, &[]), 1, "b is last");
    assert_eq!(q(&mut e, 11, b, 2, &[]), 0, "b is not at 2");
    let plugin = put_text(&mut e, BUF + 0x1600, b"testplugin");
    // Every handler of the plugin ignored, b too: it is not found, so not first.
    assert_eq!(q(&mut e, 11, b, 1, &[plugin]), 0);
    // By handler name.
    e.mem.set_u32(BUF + 0x1540, la);
    let r = call(&mut e, i, 8, 11, &[n, b, 1, 0, 0, 0, 0, BUF + 0x1540, 1]);
    assert_eq!(r, 1);

    let arr = q(&mut e, 13, b, 1, &[]);
    assert_ne!(arr, 0);
    let one = match vars::get_element(&mut e, arr, &Key::Number(5.0)).map(|x| x.data) {
        Some(Data::Array(id)) => id,
        other => panic!("{other:?}"),
    };
    let info = match vars::get_element(&mut e, one, &Key::Number(0.0)).map(|x| x.data) {
        Some(Data::Array(id)) => id,
        other => panic!("{other:?}"),
    };
    let get = |e: &mut Engine, k: &[u8]| {
        vars::get_element(e, info, &Key::Str(k.to_vec())).map(|x| x.data)
    };
    assert_eq!(
        get(&mut e, b"Plugin"),
        Some(Data::Str(b"TestPlugin".to_vec()))
    );
    assert_eq!(
        get(&mut e, b"Handler"),
        Some(Data::Str(b"HandlerA".to_vec()))
    );
    assert_eq!(q(&mut e, 14, a, 1, &[]), 0, "a is not at 1");
}
