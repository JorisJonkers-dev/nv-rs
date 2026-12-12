// SPDX-License-Identifier: GPL-3.0-only
//! Tests of xNVSE's console re-exports (`con_*`, `ImportConsoleCommand`, CommandTable.cpp:1375)
//! and of the commands the crate's own tests do not run through their records: `GetNthModName`,
//! `GetModLocalData`, `CompileScript`, `ar_Dump`, `ar_DumpID`, `ar_Null` and
//! `GetCurrentEventName`. Each calls its opcode's record as `EvaluateLine` does, and checks what
//! xNVSE's source makes of the call.

use crate::commands::test_support::*;
use crate::table::{guest_text, install, record_of, Record, RECORD};
use crate::vars::{self, Key, Value, KEY_NUMBER};
use crate::Nvse;
use engine_core::prelude::*;
use std::cell::RefCell;

/// The console's instance and its `Print` (the game's `ConsoleManager`, `Console_Print`'s target).
const CONSOLE: u32 = 0x0200_f000;
const CONSOLE_INSTANCE: u32 = 0x0071_b160;
const CONSOLE_PRINT: u32 = 0x0071_d0a0;
/// KERNEL32's `CreateFileA` import slot (the game's file layer) and `INVALID_HANDLE_VALUE`.
const CREATE_FILE_A: u32 = 0x00fd_f088;
const INVALID_HANDLE_VALUE: u32 = 0xffff_ffff;
/// The game's `toupper` (the key comparison of mod-local data).
const GAME_TOUPPER: u32 = 0x00ec_a7f4;
/// The data handler (`DataHandler::Get`'s global) and its loaded-file list (errors.rs).
const DATA_HANDLER: u32 = 0x011c_3f2c;
const MOD_LIST: u32 = 0x210;
const LOADED_COUNT: u32 = 0x218;
const MOD_NAME: u32 = 0x20;
/// Where the test's own copies of the mod list and the console records' names live.
const MOD_HANDLER: u32 = 0x0420_0000;
const NAMES_AT: u32 = 0x0410_0000;
/// The console handlers' stand-ins (one address each) and the parameter lists of their records.
const CONSOLE_HANDLER: u32 = 0x0060_0000;
const PARAMS_AT: u32 = 0x0410_1000;
/// The exe's console table (table.rs `CONSOLE_TABLE`): the records `ImportConsoleCommand` copies.
const CONSOLE_TABLE: u32 = 0x0118_e8e0;
/// `this` of the calls made here.
const THIS: u32 = 0x0200_1000;

thread_local! {
    static LINES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static CALLS: RefCell<Vec<ConsoleCall>> = const { RefCell::new(Vec::new()) };
    static OPENED: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
}

/// One call of a console handler stand-in: its index among the re-exports, the eight words it got,
/// and the first eight bytes of the data block they point at.
struct ConsoleCall {
    index: usize,
    words: Vec<u32>,
    block: Vec<u8>,
}

fn ret(v: u32) -> Ret {
    Ret {
        eax: v,
        ..Ret::default()
    }
}

/// The console answers its instance and prints each line as the game formats it; a dump's and a
/// message's lines are the console's, from the first frame on.
fn printing(e: &mut Engine) {
    e.register(CONSOLE_INSTANCE, |_, _| ret(CONSOLE));
    e.register(CONSOLE_PRINT, |e, a| {
        let format = guest_text(e, a[1]);
        let list = e.mem.bytes(a[2], 16);
        let line = crate::commands::printf::ucrt_format(e, &format, &list);
        LINES.with(|l| l.borrow_mut().push(String::from_utf8(line).unwrap()));
        ret(0)
    });
    e.ext::<Nvse>().main_thread_recorded = true;
}

fn printed() -> Vec<String> {
    LINES.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

fn text_token(t: &str) -> Vec<u8> {
    let mut b = vec![b'S'];
    b.extend_from_slice(&(t.len() as u16).to_le_bytes());
    b.extend_from_slice(t.as_bytes());
    b
}

fn num_token(v: f64) -> Vec<u8> {
    let mut b = vec![b'Z'];
    b.extend_from_slice(&v.to_le_bytes());
    b
}

/// A local variable's token, as `var_type` (3 for an array) and its index.
fn var_token(var_type: u8, idx: u16) -> Vec<u8> {
    let mut b = vec![b'V', var_type, 0, 0];
    b.extend_from_slice(&idx.to_le_bytes());
    b
}

/// A command's call with one-token expressions as its arguments, the result starting at `start`;
/// answers the handler's `al` and the result double.
fn run(e: &mut Engine, opcode: u32, tokens: &[Vec<u8>], start: f64) -> (u32, f64) {
    let mut bytes = vec![tokens.len() as u8];
    for t in tokens {
        bytes.extend_from_slice(&(t.len() as u16 + 2).to_le_bytes());
        bytes.extend_from_slice(t);
    }
    e.mem.set_u16(DATA, opcode as u16);
    e.mem.set_u16(DATA + 2, bytes.len() as u16);
    e.mem.write(DATA + 4, &bytes);
    e.mem.set_u32(OFFSET, 4);
    e.mem.set_f64(RESULT, start);
    let record = record_of(e, opcode);
    assert_ne!(record, 0, "{opcode:04x}");
    let (params, execute) = (e.mem.u32(record + 0x14), e.mem.u32(record + 0x18));
    let ok = e
        .call(execute, &[params, DATA, 0, 0, SCRIPT, LIST, RESULT, OFFSET])
        .eax;
    (ok & 0xff, e.mem.f64(RESULT))
}

/// An array of `items` in local `idx` (owned by mod 5), packed when `packed`.
fn local_array(e: &mut Engine, idx: u16, packed: bool, items: &[(Key, Value)]) -> u32 {
    let id = vars::create_array(e, KEY_NUMBER, packed, 5);
    for (k, v) in items {
        vars::set_element(e, id, k, v.clone());
    }
    add_local(e, idx, &format!("a{idx}"), f64::from(id));
    id
}

// ---- the console re-exports ----

/// The 20 console commands xNVSE re-exports, each with its opcode, in xNVSE's order.
const RE_EXPORTS: [(u32, &str); 20] = [
    (0x1435, "SetGameSetting"),
    (0x1436, "SetINISetting"),
    (0x1437, "GetINISetting"),
    (0x1438, "RefreshINI"),
    (0x1439, "Save"),
    (0x143a, "SaveINI"),
    (0x143b, "QuitGame"),
    (0x143c, "LoadGame"),
    (0x143d, "CloseAllMenus"),
    (0x143e, "SetVel"),
    (0x14a9, "ToggleMenus"),
    (0x14aa, "TFC"),
    (0x14ab, "TCL"),
    (0x14e3, "SetUFOCamSpeedMult"),
    (0x14e4, "TDT"),
    (0x159e, "SCOF"),
    (0x15b0, "SQV"),
    (0x15c0, "ShowVars"),
    (0x15e2, "INV"),
    (0x15f8, "TFIK"),
];

/// A console handler's stand-in: it records its call and answers `index + 1` as its result, which
/// it writes where the call's result double is.
fn console_handler<const K: usize>(e: &mut Engine, a: &[u32]) -> Ret {
    let block = e.mem.bytes(a[1], 8);
    CALLS.with(|c| {
        c.borrow_mut().push(ConsoleCall {
            index: K,
            words: a.to_vec(),
            block,
        })
    });
    e.mem.set_f64(a[6], K as f64 + 1.0);
    ret(1)
}

const HANDLERS: [AbiFn; 20] = [
    console_handler::<0>,
    console_handler::<1>,
    console_handler::<2>,
    console_handler::<3>,
    console_handler::<4>,
    console_handler::<5>,
    console_handler::<6>,
    console_handler::<7>,
    console_handler::<8>,
    console_handler::<9>,
    console_handler::<10>,
    console_handler::<11>,
    console_handler::<12>,
    console_handler::<13>,
    console_handler::<14>,
    console_handler::<15>,
    console_handler::<16>,
    console_handler::<17>,
    console_handler::<18>,
    console_handler::<19>,
];

/// Each of the 20 re-exports (`con_*`, xNVSE's `ImportConsoleCommand`) runs the console command's
/// own handler with the script call's eight words: the console record's parameter list, the
/// compiled arguments, `this`, the script and the result; the handler's result is the call's.
/// The console records are written before the table is built, as the exe's are.
#[test]
fn console_re_exports_hand_their_arguments_to_the_console_handler() {
    let mut e = engine();
    e.map(0x0118_e000, 0x9000);
    e.map(0x0300_0000, 0x10000);
    e.map(NAMES_AT, 0x1000);
    for (k, (_, name)) in RE_EXPORTS.iter().enumerate() {
        let k32 = k as u32;
        let name_at = NAMES_AT + 0x20 * k32;
        e.mem.write(name_at, name.as_bytes());
        e.mem.set_u8(name_at + name.len() as u32, 0);
        let execute = CONSOLE_HANDLER + 0x10 * k32;
        Record {
            long_name: name_at,
            short_name: 0,
            opcode: 0x100 + k32,
            help: 0,
            needs_ref: 0,
            param_count: 1,
            params: PARAMS_AT + 0x10 * k32,
            execute,
            parse: 0,
            eval: 0,
            flags: 0,
        }
        .write(&mut e, CONSOLE_TABLE + k32 * RECORD);
        e.register(execute, HANDLERS[k]);
    }
    install(&mut e);
    for (k, (opcode, name)) in RE_EXPORTS.iter().enumerate() {
        CALLS.with(|c| c.borrow_mut().clear());
        let (ok, result) = call(&mut e, *opcode, THIS, &[n(k as i32)]);
        let calls = CALLS.with(|c| std::mem::take(&mut *c.borrow_mut()));
        assert_eq!(calls.len(), 1, "con_{name} runs its handler once");
        let c = &calls[0];
        assert_eq!(c.index, k, "con_{name} runs its own console handler");
        let k32 = k as u32;
        assert_eq!(
            c.words,
            [
                PARAMS_AT + 0x10 * k32,
                DATA,
                THIS,
                0,
                SCRIPT,
                LIST,
                RESULT,
                OFFSET
            ],
            "con_{name}'s words"
        );
        // The block the data word points at: the opcode, one argument, an integer.
        assert_eq!(c.block[..2], (*opcode as u16).to_le_bytes(), "con_{name}");
        assert_eq!(c.block[4..7], [1, 0, b'n'], "con_{name}'s argument block");
        assert_eq!(
            (ok, result),
            (1, k as f64 + 1.0),
            "con_{name} answers its handler's result"
        );
    }
}

// ---- the mod list and mod-local data ----

/// Writes the game's list of loaded files (`names`) as errors.rs reads it.
fn set_mod_list(e: &mut Engine, names: &[&str]) {
    e.map(0x011c_3000, 0x1000);
    e.map(MOD_HANDLER, 0x4000);
    e.mem.set_u32(DATA_HANDLER, MOD_HANDLER);
    e.mem.set_u8(MOD_HANDLER + LOADED_COUNT, names.len() as u8);
    for (i, name) in names.iter().enumerate() {
        let i = i as u32;
        let info = MOD_HANDLER + 0x2000 + i * 0x200;
        e.mem.write(info + MOD_NAME, name.as_bytes());
        e.mem.set_u8(info + MOD_NAME + name.len() as u32, 0);
        // The first node is the handler's own; the others follow it.
        let node = if i == 0 {
            MOD_HANDLER + MOD_LIST
        } else {
            MOD_HANDLER + 0x1000 + i * 8
        };
        e.mem.set_u32(node, info);
        let next = if (i as usize) + 1 < names.len() {
            MOD_HANDLER + 0x1000 + (i + 1) * 8
        } else {
            0
        };
        e.mem.set_u32(node + 4, next);
    }
}

/// `GetNthModName index` (xNVSE Commands_String.cpp:394): the name of the index-th loaded file;
/// past the loaded files, the empty name.
#[test]
fn get_nth_mod_name_answers_the_loaded_files_name() {
    let mut e = engine_with_table();
    set_mod_list(&mut e, &["FalloutNV.esm", "Beta.esp"]);
    let name = |e: &mut Engine, index: i32| {
        let (ok, id) = call(e, 0x1586, 0, &[n(index)]);
        assert_eq!(ok, 1);
        vars::string(e, id as u32).expect("a string")
    };
    assert_eq!(name(&mut e, 0), b"FalloutNV.esm");
    assert_eq!(name(&mut e, 1), b"Beta.esp");
    assert_eq!(name(&mut e, 2), b"", "past the loaded files");
}

/// `SetModLocalData` then `GetModLocalData` (xNVSE Commands_Scripting.cpp:711): the key is found
/// without case, in the calling script's mod only; another mod's key answers 0 and does not change
/// the first mod's value.
#[test]
fn mod_local_data_answers_the_calling_mods_value() {
    let mut e = engine_with_table();
    e.register(GAME_TOUPPER, |_, a| {
        ret(u32::from((a[0] as u8).to_ascii_uppercase()))
    });
    e.ext::<Nvse>().main_thread_recorded = true;
    const SET: u32 = 0x1549;
    const GET: u32 = 0x1548;
    // The calling script is mod 5's.
    e.mem.set_u32(SCRIPT + 0xc, 0x0500_0d00);
    assert_eq!(
        run(&mut e, SET, &[text_token("Count"), num_token(5.0)], 0.0).1,
        1.0
    );
    assert_eq!(run(&mut e, GET, &[text_token("count")], 0.0).1, 5.0);
    // Mod 6's calls: nothing of mod 5's is seen, and its own value is kept apart.
    e.mem.set_u32(SCRIPT + 0xc, 0x0600_0d00);
    assert_eq!(run(&mut e, GET, &[text_token("Count")], 7.0).1, 0.0);
    assert_eq!(
        run(&mut e, SET, &[text_token("Count"), num_token(9.0)], 0.0).1,
        1.0
    );
    assert_eq!(run(&mut e, GET, &[text_token("COUNT")], 0.0).1, 9.0);
    e.mem.set_u32(SCRIPT + 0xc, 0x0500_0d00);
    assert_eq!(run(&mut e, GET, &[text_token("Count")], 0.0).1, 5.0);
}

// ---- CompileScript ----

/// `CompileScript path` (xNVSE Commands_Script.cpp:1790): an empty path answers 0 and opens no
/// file; a path not found answers 0 after the game's `CreateFileA` is asked for it under
/// `ScriptFilesPath` (CachedScripts.h:11), with `/` read as `\`.
#[test]
fn compile_script_answers_zero_for_an_empty_or_missing_path() {
    let mut e = engine_with_table();
    e.register(CREATE_FILE_A, |e, a| {
        let path = guest_text(e, a[0]);
        OPENED.with(|o| o.borrow_mut().push(path));
        ret(INVALID_HANDLE_VALUE)
    });
    assert_eq!(run(&mut e, 0x1668, &[text_token("")], 1.5), (1, 0.0));
    assert!(
        OPENED.with(|o| o.borrow().is_empty()),
        "no file for an empty path"
    );
    assert_eq!(
        run(&mut e, 0x1668, &[text_token("sub/Missing.txt")], 1.5),
        (1, 0.0)
    );
    let opened = OPENED.with(|o| std::mem::take(&mut *o.borrow_mut()));
    assert_eq!(
        opened,
        [b"data/nvse/user_defined_functions/sub\\Missing.txt".to_vec()]
    );
}

// ---- arrays ----

/// `ar_Dump array` (xNVSE Commands_Array.cpp:212): the array's dump to the console, a line each:
/// the header with its references and owner, then each element.
#[test]
fn ar_dump_prints_the_array_to_the_console() {
    let mut e = arrays();
    printing(&mut e);
    let id = local_array(
        &mut e,
        1,
        true,
        &[
            (Key::Number(0.0), Value::Number(1.5)),
            (Key::Number(1.0), Value::Str(b"s".to_vec())),
        ],
    );
    run(&mut e, 0x1551, &[var_token(3, 1)], 0.0);
    assert_eq!(
        printed(),
        [
            format!("** Dumping Array #{id} **\nRefs: 0 Owner 05: "),
            "[ 0.000000 ] : 1.500000".to_string(),
            "[ 1.000000 ] : s".to_string(),
        ]
    );
}

/// `ar_DumpID id` (xNVSE Commands_Array.cpp:241): "Array does not exist." for no array, "Array is
/// empty." for an empty one, else the array's dump.
#[test]
fn ar_dump_id_says_what_is_missing_or_dumps_the_array() {
    let mut e = arrays();
    printing(&mut e);
    call(&mut e, 0x1552, 0, &[n(999)]);
    assert_eq!(printed(), ["Array does not exist."]);
    let empty = vars::create_array(&mut e, KEY_NUMBER, true, 5);
    call(&mut e, 0x1552, 0, &[n(empty as i32)]);
    assert_eq!(printed(), ["Array is empty."]);
    let full = vars::create_array(&mut e, KEY_NUMBER, true, 5);
    vars::set_element(&mut e, full, &Key::Number(0.0), Value::Number(2.0));
    call(&mut e, 0x1552, 0, &[n(full as i32)]);
    assert_eq!(
        printed(),
        [
            format!("** Dumping Array #{full} **\nRefs: 0 Owner 05: "),
            "[ 0.000000 ] : 2.000000".to_string(),
        ]
    );
}

/// The table and the data handler's page (the arrays' owner names read it).
fn arrays() -> Engine {
    let mut e = engine_with_table();
    e.map(0x011c_3000, 0x1000);
    e.ext::<Nvse>().main_thread_recorded = true;
    e
}

/// `ar_Null` (xNVSE Commands_Array.cpp:635): answers 0, whatever the result held before.
#[test]
fn ar_null_answers_zero() {
    let mut e = engine_with_table();
    assert_eq!(run(&mut e, 0x1562, &[], 7.0), (1, 0.0));
}

// ---- events ----

/// `GetCurrentEventName` (xNVSE Commands_Script.cpp:848): outside an event handler, the empty
/// name.
#[test]
fn get_current_event_name_is_empty_outside_a_handler() {
    let mut e = engine_with_table();
    let (ok, id) = call(&mut e, 0x15eb, 0, &[]);
    assert_eq!(ok, 1);
    assert_eq!(vars::string(&e, id as u32), Some(Vec::new()));
}
