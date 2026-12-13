// SPDX-License-Identifier: GPL-3.0-only
//! The loader against a made-up plugin DLL (`testdll`): mapped, relocated, imports bound, queried,
//! loaded, its command run through the table's execute word, a message answered.

use super::*;
use crate::testdll::{self as dll, build};

const DATA: u32 = 0x0300_0000;
const OFFSET: u32 = 0x0300_0f00;
const RESULT: u32 = 0x0300_0f08;
const SCRIPT: u32 = 0x0300_1000;
const LIST: u32 = 0x0300_2000;

fn engine() -> Engine {
    let mut e = Engine::new();
    e.map(0x0118_e000, 0x9000);
    e.map(DATA, 0x1_0000);
    nvse::table::install(&mut e);
    e
}

/// Calls a command the way the script runner does: its record's execute word with the eight words
/// of `COMMAND_ARGS`.
fn run_command(e: &mut Engine, opcode: u32) -> (u32, f64) {
    e.mem.set_u16(DATA, opcode as u16);
    e.mem.set_u32(OFFSET, 4);
    e.mem.set_f64(RESULT, -1.0);
    let record = nvse::table::record_of(e, opcode);
    assert_ne!(record, 0, "{opcode:04x}");
    let params = e.mem.u32(record + 0x14);
    let execute = e.mem.u32(record + 0x18);
    assert_ne!(execute, 0, "{opcode:04x} has no execute word");
    let ok = e
        .call(execute, &[params, DATA, 0, 0, SCRIPT, LIST, RESULT, OFFSET])
        .eax
        & 0xff;
    (ok, e.mem.f64(RESULT))
}

#[test]
fn off_by_default_loads_nothing() {
    let mut e = engine();
    assert!(!enabled(&mut e));
    assert_eq!(
        load(&mut e, "test.dll", &build(None, false)),
        Err(LoadError::Off)
    );
    assert!(plugins_loaded(&mut e).is_empty());
    // No opcode of the plugin's block exists.
    assert_eq!(nvse::table::record_of(&e, dll::OPCODE_BASE), 0);
}

#[test]
fn the_setting_reads_the_variable() {
    assert!(!wanted(None));
    assert!(!wanted(Some("")));
    assert!(!wanted(Some("0")));
    assert!(wanted(Some("1")));
}

#[test]
fn a_plugin_is_mapped_queried_loaded_and_its_command_runs() {
    let mut e = engine();
    set_enabled(&mut e, true);
    let i = load(&mut e, "test.dll", &build(None, false)).expect("loads");
    let p = plugins_loaded(&mut e)[i].clone();
    // Query: the plugin's own name and version.
    assert_eq!((p.name.as_str(), p.version), ("TestPlugin", 7));
    // The image was relocated to where it was put (its file says 0x10000000).
    assert_ne!(p.base, dll::IMAGE_BASE);
    // Its import was bound: the plugin called GetCurrentProcessId and stored the answer.
    assert_eq!(e.mem.u32(p.base + 0x1000 + dll::G_PID), 1);
    // Load: SetOpcodeBase, RegisterCommand.
    assert_eq!(p.opcode_base, dll::OPCODE_BASE);
    assert_eq!(
        p.commands,
        vec![(dll::OPCODE_BASE, "TestPluginAnswer".to_string())]
    );
    let record = nvse::table::record_of(&e, dll::OPCODE_BASE);
    assert_ne!(record, 0);
    assert_eq!(
        nvse::table::guest_text(&e, e.mem.u32(record)),
        b"TestPluginAnswer"
    );
    // The command runs through the table's execute word.
    let (ok, result) = run_command(&mut e, dll::OPCODE_BASE);
    assert_eq!((ok, result), (1, 42.0));
    assert!(reports(&mut e).is_empty(), "{:?}", reports(&mut e));
}

#[test]
fn the_plugin_is_in_xnvses_list_and_answers_a_message() {
    let mut e = engine();
    set_enabled(&mut e, true);
    let i = load(&mut e, "test.dll", &build(None, false)).expect("loads");
    let base = plugins_loaded(&mut e)[i].base + 0x1000;
    assert_eq!(e.mem.u32(base + dll::G_COUNT), 0);
    // xNVSE's own dispatch reaches the plugin's listener.
    plugins::dispatch(&mut e, plugins::msg::POST_LOAD, 0, 0);
    plugins::dispatch(&mut e, plugins::msg::MAIN_GAME_LOOP, 0, 0);
    assert_eq!(e.mem.u32(base + dll::G_COUNT), 2);
    assert_eq!(e.mem.u32(base + dll::G_LAST), plugins::msg::MAIN_GAME_LOOP);
    // And xNVSE knows it by name and version.
    assert_eq!(plugins::listed(&e, b"TestPlugin"), Some(("TestPlugin", 7)));
}

/// A record in xNVSE's list as a built-in's install leaves it.
fn built_in(e: &mut Engine, file: &'static str, name: &'static str, base: u32) {
    plugins::register(
        e,
        BuiltIn {
            file,
            name,
            version: 130,
            opcode_base: base,
            listed: true,
            listener: None,
            save: None,
            load: None,
            pre_load: None,
            new_game: None,
        },
    );
}

/// nv-rs#1375: a DLL whose plugin the engine has built in (AnhNVSE.dll picked over the built-in,
/// or missing from the loader's table) is refused with a line; the start does not panic, the
/// built-in keeps its place and its `NVSEPlugin_Load` is never called.
#[test]
fn a_dll_under_a_registered_name_is_refused_with_a_line_before_its_load() {
    let mut e = engine();
    set_enabled(&mut e, true);
    built_in(&mut e, "built-in.dll", "testplugin", 0x3600);
    let r = load(&mut e, "test.dll", &build(None, false));
    let Err(LoadError::Refused(why)) = r else {
        panic!("{r:?}")
    };
    assert_eq!(
        why,
        "a plugin named \"testplugin\" is registered already (built-in.dll): NVSEPlugin_Load not called"
    );
    assert_eq!(
        reports(&mut e),
        vec![format!("test.dll: not loaded: {why}")]
    );
    // Load never ran: no opcode base taken, no command in the table.
    let p = plugins_loaded(&mut e)[0].clone();
    assert!(!p.loaded);
    assert_eq!((p.opcode_base, p.commands.len()), (0, 0));
    assert_eq!(nvse::table::record_of(&e, dll::OPCODE_BASE), 0);
    assert_eq!(
        plugins::listed(&e, b"TestPlugin"),
        Some(("testplugin", 130))
    );
    assert_eq!(plugins::built_ins(&e).len(), 1);
}

/// nv-rs#1375: a DLL of another name that asks for an opcode base a registered plugin holds
/// stops in its `NVSEPlugin_Load` at `SetOpcodeBase`, before it registers a command: a line, no
/// panic, the holder's record untouched.
#[test]
fn a_dll_that_asks_for_a_held_opcode_base_is_refused_with_a_line() {
    let mut e = engine();
    set_enabled(&mut e, true);
    built_in(&mut e, "holder.dll", "Holder", dll::OPCODE_BASE);
    let r = load(&mut e, "test.dll", &build(None, false));
    let Err(LoadError::Refused(why)) = r else {
        panic!("{r:?}")
    };
    assert!(
        why.contains("SetOpcodeBase(0x4100): the base is held by Holder (holder.dll)"),
        "{why}"
    );
    assert!(
        reports(&mut e)
            .iter()
            .any(|l| l.starts_with("test.dll: NVSEPlugin_Load: ")),
        "{:?}",
        reports(&mut e)
    );
    assert!(plugins_loaded(&mut e)[0].commands.is_empty());
    assert_eq!(nvse::table::record_of(&e, dll::OPCODE_BASE), 0);
    assert_eq!(
        plugins::by_opcode_base(&e, dll::OPCODE_BASE).unwrap().name,
        "Holder"
    );
    assert!(plugins::listed(&e, b"TestPlugin").is_none());
}

/// `kMessage_PostQueryPlugins` goes, between the query and the load passes, to the listeners
/// registered so far: none for a plugin that registers in its `Load` (loading one sends nothing);
/// a loaded plugin's listener gets it when plugins are queried again.
#[test]
fn post_query_plugins_reaches_the_listeners_set_before_the_load_pass() {
    let mut e = engine();
    set_enabled(&mut e, true);
    let i = load(&mut e, "test.dll", &build(None, false)).expect("loads");
    let base = plugins_loaded(&mut e)[i].base + 0x1000;
    assert_eq!(e.mem.u32(base + dll::G_COUNT), 0);
    crate::post_query_plugins(&mut e);
    assert_eq!(e.mem.u32(base + dll::G_COUNT), 1);
    assert_eq!(
        e.mem.u32(base + dll::G_LAST),
        plugins::msg::POST_QUERY_PLUGINS
    );
    // A plugin whose load failed hears nothing.
    state(&mut e).plugins[i].failed = Some("stopped".into());
    crate::post_query_plugins(&mut e);
    assert_eq!(e.mem.u32(base + dll::G_COUNT), 1);
}

#[test]
fn an_import_the_host_lacks_is_reported_and_stops_the_plugin_not_the_engine() {
    let mut e = engine();
    set_enabled(&mut e, true);
    let r = load(&mut e, "test.dll", &build(Some("NoSuchFunction"), false));
    let lines = reports(&mut e);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("kernel32.dll!NoSuchFunction")),
        "{lines:?}"
    );
    // The plugin's Load called it: the call stopped, the plugin is marked failed and the engine goes on.
    assert!(matches!(r, Err(LoadError::Refused(_))), "{r:?}");
    let p = plugins_loaded(&mut e)[0].clone();
    assert!(
        p.failed
            .as_deref()
            .is_some_and(|f| f.contains("NoSuchFunction")),
        "{:?}",
        p.failed
    );
    assert_eq!(
        p.unresolved,
        vec!["kernel32.dll!NoSuchFunction".to_string()]
    );
}

#[test]
fn a_command_that_never_ends_stops_after_its_budget_and_the_plugin_is_off() {
    let mut e = engine();
    set_enabled(&mut e, true);
    set_budget(&mut e, 100_000);
    load(&mut e, "test.dll", &build(None, true)).expect("loads");
    let (ok, _) = run_command(&mut e, dll::OPCODE_BASE);
    assert_eq!(ok, 0);
    let lines = reports(&mut e);
    assert!(lines.iter().any(|l| l.contains("budget")), "{lines:?}");
    // Its command is out of the table: a script that calls it fails at that line.
    let record = nvse::table::record_of(&e, dll::OPCODE_BASE);
    assert_eq!(e.mem.u32(record + 0x18), 0);
}

#[test]
fn a_supplied_runtime_dll_is_mapped_and_answers_the_plugins_import_of_it() {
    let mut e = engine();
    set_enabled(&mut e, true);
    // The made-up "msvcp140.dll": ?answer@@YAHXZ returns 42.
    let rt = dll::build_runtime(&[("?answer@@YAHXZ", &[0xb8, 42, 0, 0, 0, 0xc3])]);
    supply_runtime(&mut e, "MSVCP140.dll", &rt).expect("runtime maps");
    let rtbase = plugins_loaded(&mut e)[0].base;
    // Its entry point ran once (DLL_PROCESS_ATTACH).
    assert_eq!(e.mem.u32(rtbase + 0x1000 + 0x10), 1);
    let plugin = build_from_test(("MSVCP140.dll", "?answer@@YAHXZ"));
    let i = load(&mut e, "test.dll", &plugin).expect("loads");
    let p = plugins_loaded(&mut e)[i].clone();
    assert!(p.unresolved.is_empty(), "{:?}", p.unresolved);
    assert_eq!(e.mem.u32(p.base + 0x1000 + dll::G_EXTRA), 42);
    assert!(reports(&mut e).is_empty(), "{:?}", reports(&mut e));
}

/// A plugin's `DllMain` runs as the loader runs it, before its query, with
/// `DLL_PROCESS_ATTACH`; its start-up code may use SSE (#807).
#[test]
fn a_plugins_entry_point_runs_before_its_query() {
    let main = [
        0x8b, 0x44, 0x24, 0x04, // mov eax,[esp+4] (hinst: the image base)
        0x8b, 0x4c, 0x24, 0x08, // mov ecx,[esp+8] (reason)
        0x89, 0x88, 0x4c, 0x10, 0, 0, // mov [eax+0x1000+G_EXTRA],ecx
        0x8b, 0x4c, 0x24, 0x0c, // mov ecx,[esp+12] (reserved)
        0x89, 0x88, 0xe0, 0x17, 0, 0, // mov [eax+0x17e0],ecx
        0xb9, 3, 0, 0, 0, // mov ecx,3
        0xf3, 0x0f, 0x2a, 0xc1, // cvtsi2ss xmm0,ecx
        0xf3, 0x0f, 0x59, 0xc0, // mulss xmm0,xmm0
        0xf3, 0x0f, 0x11, 0x80, 0xe4, 0x17, 0, 0, // movss [eax+0x17e4],xmm0
        0xb8, 1, 0, 0, 0, 0xc2, 12, 0, // mov eax,1; ret 12
    ];
    let mut e = engine();
    set_enabled(&mut e, true);
    let f = dll::build_with_entry(&main);
    let i = load(&mut e, "test.dll", &f).expect("loads");
    let p = plugins_loaded(&mut e)[i].clone();
    assert!(p.queried && p.loaded);
    let sec = p.base + 0x1000;
    assert_eq!(e.mem.u32(sec + dll::G_EXTRA), 1, "DLL_PROCESS_ATTACH");
    assert_eq!(
        e.mem.u32(sec + 0x7e0),
        0,
        "loaded at run time: reserved is null"
    );
    assert_eq!(e.mem.u32(sec + 0x7e4), 9.0f32.to_bits());
    assert!(reports(&mut e).is_empty(), "{:?}", reports(&mut e));

    // Turned off, the entry point does not run.
    let mut e = engine();
    set_enabled(&mut e, true);
    set_entry_points(&mut e, false);
    let i = load(&mut e, "test.dll", &f).expect("loads");
    let base = plugins_loaded(&mut e)[i].base;
    assert_eq!(e.mem.u32(base + 0x1000 + dll::G_EXTRA), 0);
}

/// A `DllMain` that answers false refuses the plugin (`LoadLibrary` fails); one that stops on an
/// instruction not built stops only that plugin, and the next one loads.
#[test]
fn a_failing_entry_point_stops_only_its_plugin() {
    let mut e = engine();
    set_enabled(&mut e, true);
    let no = dll::build_with_entry(&[0x31, 0xc0, 0xc2, 12, 0]); // xor eax,eax; ret 12
    let r = load(&mut e, "no.dll", &no);
    assert_eq!(r, Err(LoadError::Refused("DllMain answered no".into())));
    assert!(!plugins_loaded(&mut e)[0].queried);

    let mut e = engine();
    set_enabled(&mut e, true);
    let ud2 = dll::build_with_entry(&[0x0f, 0x0b]);
    let r = load_many(
        &mut e,
        &[
            ("bad.dll".to_string(), ud2),
            ("test.dll".to_string(), build(None, false)),
        ],
    );
    assert!(
        matches!(&r[0], Err(LoadError::Refused(why)) if why.contains("DllMain") && why.contains("not built")),
        "{r:?}"
    );
    let good = *r[1].as_ref().expect("the other plugin loads");
    assert!(plugins_loaded(&mut e)[good].loaded);
    let lines = reports(&mut e);
    assert!(
        lines.iter().any(|l| l.starts_with("bad.dll: DllMain")),
        "{lines:?}"
    );
    assert_eq!(run_command(&mut e, dll::OPCODE_BASE), (1, 42.0));
}

/// A plugin cannot end the process: one whose `NVSEPlugin_Load` calls `ExitProcess` (as Depth
/// Resolve, Vanilla Plus AO and Vanilla Plus Terrain do when they miss Fallout Shader Loader)
/// is a logged skip, and the plugins after it load.
#[test]
fn a_plugin_that_asks_the_process_to_end_in_its_load_is_a_logged_skip() {
    let mut e = engine();
    set_enabled(&mut e, true);
    let files = vec![
        ("ends.dll".to_string(), build(Some("ExitProcess"), false)),
        ("good.dll".to_string(), build(None, false)),
    ];
    let r = load_many(&mut e, &files);
    assert_eq!(
        r[0],
        Err(LoadError::Refused(
            "NVSEPlugin_Load: asked the process to end".into()
        ))
    );
    let good = *r[1].as_ref().expect("the next plugin loads");
    assert!(plugins_loaded(&mut e)[good].loaded);
    assert!(
        reports(&mut e)
            .iter()
            .any(|l| l == "ends.dll: NVSEPlugin_Load: asked the process to end"),
        "{:?}",
        reports(&mut e)
    );
    assert_eq!(run_command(&mut e, dll::OPCODE_BASE), (1, 42.0));
}

/// A plugin that asks for the module of a DLL the loader left out (Depth Resolve asks for
/// `Fallout Shader Loader.dll`, which the engine has the fix for) gets no module, as before, and
/// one line says which DLL it missed and why that one is not loaded.
#[test]
fn asking_for_the_module_of_a_dll_the_loader_left_out_says_why_it_is_not_there() {
    let mut e = engine();
    set_enabled(&mut e, true);
    set_left_out(
        &mut e,
        &[(
            "Fallout Shader Loader.dll".to_string(),
            "the engine already has the fix".to_string(),
        )],
    );
    let i = load(&mut e, "test.dll", &build(None, false)).expect("loads");
    let ask = |e: &mut Engine| {
        state(e).running.push(i);
        let r = winapi::module_by_name(e, b"fallout shader loader.DLL");
        state(e).running.pop();
        r
    };
    assert_eq!(ask(&mut e), 0);
    assert_eq!(ask(&mut e), 0);
    let line = "test.dll: asked for the module of Fallout Shader Loader.dll, which is not loaded (the engine already has the fix); the engine does not stand in for that module";
    assert_eq!(
        reports(&mut e).iter().filter(|l| *l == line).count(),
        1,
        "{:?}",
        reports(&mut e)
    );
    // A DLL nobody left out is only absent.
    let before = reports(&mut e).len();
    state(&mut e).running.push(i);
    assert_eq!(winapi::module_by_name(&mut e, b"other.dll"), 0);
    state(&mut e).running.pop();
    assert_eq!(reports(&mut e).len(), before);
}

fn build_from_test(extra: (&str, &str)) -> Vec<u8> {
    dll::build_from(Some(extra), false)
}

#[test]
fn without_the_runtime_dll_the_import_is_named_in_the_report() {
    let mut e = engine();
    set_enabled(&mut e, true);
    let r = load(
        &mut e,
        "test.dll",
        &build_from_test(("MSVCP140.dll", "?answer@@YAHXZ")),
    );
    assert!(matches!(r, Err(LoadError::Refused(_))), "{r:?}");
    let lines = reports(&mut e);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("msvcp140.dll!?answer@@YAHXZ")),
        "{lines:?}"
    );
}

#[test]
fn the_runtime_loader_is_off_by_default_and_refuses_a_file_that_is_not_a_dll() {
    let mut e = engine();
    assert_eq!(supply_runtime(&mut e, "a.dll", b"x"), Err(LoadError::Off));
    set_enabled(&mut e, true);
    assert!(matches!(
        supply_runtime(&mut e, "a.dll", b"x"),
        Err(LoadError::Pe(_))
    ));
}

mod runtime_functions {
    use super::*;
    use crate::{crt, winapi};
    use engine_core::prelude::Engine;

    /// Calls a shim as the interpreter does: the words are its arguments.
    fn call(e: &mut Engine, f: crate::HostFn, args: &[u32]) -> u32 {
        f(e, args).expect("answers")
    }

    fn crt_fn(name: &str, dll: &str) -> (crate::HostFn, u32) {
        crt::lookup(dll, name).unwrap_or_else(|| panic!("{name}"))
    }

    fn put(e: &mut Engine, s: &[u8]) -> u32 {
        let p = e.mem.alloc(s.len() as u32 + 16);
        e.mem.write(p, s);
        e.mem.set_u8(p + s.len() as u32, 0);
        p
    }

    fn eng() -> Engine {
        let mut e = Engine::new();
        let _ = &mut e;
        e
    }

    #[test]
    fn memory_and_string_functions() {
        let mut e = eng();
        let (cpy, _) = crt_fn("memcpy", "vcruntime140.dll");
        let (set, _) = crt_fn("memset", "vcruntime140.dll");
        let a = put(&mut e, b"hello world");
        let b = put(&mut e, b"..........");
        assert_eq!(call(&mut e, cpy, &[b, a, 5]), b);
        assert_eq!(e.mem.cstr(b), b"hello.....");
        call(&mut e, set, &[b, b'z' as u32, 3]);
        assert_eq!(e.mem.cstr(b), b"zzzlo.....");
        let (len, _) = crt_fn("strlen", "api-ms-win-crt-string-l1-1-0.dll");
        assert_eq!(call(&mut e, len, &[a]), 11);
        let (chr, _) = crt_fn("strchr", "vcruntime140.dll");
        assert_eq!(call(&mut e, chr, &[a, b'w' as u32]), a + 6);
        let (rchr, _) = crt_fn("strrchr", "vcruntime140.dll");
        assert_eq!(call(&mut e, rchr, &[a, b'o' as u32]), a + 7);
        let (str_, _) = crt_fn("strstr", "vcruntime140.dll");
        let needle = put(&mut e, b"wor");
        assert_eq!(call(&mut e, str_, &[a, needle]), a + 6);
        let (cmp, _) = crt_fn("_stricmp", "api-ms-win-crt-string-l1-1-0.dll");
        let up = put(&mut e, b"HELLO WORLD");
        assert_eq!(call(&mut e, cmp, &[a, up]), 0);
        let (ncmp, _) = crt_fn("_strnicmp", "api-ms-win-crt-string-l1-1-0.dll");
        assert_eq!(call(&mut e, ncmp, &[a, up, 5]), 0);
        let (mcmp, _) = crt_fn("memcmp", "vcruntime140.dll");
        assert_eq!(call(&mut e, mcmp, &[a, up, 3]), 1);
    }

    #[test]
    fn checked_copies_say_when_the_buffer_is_too_small() {
        let mut e = eng();
        let dst = e.mem.alloc(16);
        let src = put(&mut e, b"abcdef");
        let (cpy, _) = crt_fn("strcpy_s", "api-ms-win-crt-string-l1-1-0.dll");
        assert_eq!(call(&mut e, cpy, &[dst, 16, src]), 0);
        assert_eq!(e.mem.cstr(dst), b"abcdef");
        assert_eq!(call(&mut e, cpy, &[dst, 4, src]), 34);
        assert_eq!(e.mem.cstr(dst), b"");
        let (cat, _) = crt_fn("strcat_s", "api-ms-win-crt-string-l1-1-0.dll");
        call(&mut e, cpy, &[dst, 16, src]);
        assert_eq!(call(&mut e, cat, &[dst, 16, src]), 0);
        assert_eq!(e.mem.cstr(dst), b"abcdefabcdef");
        assert_eq!(call(&mut e, cat, &[dst, 16, src]), 34);
        let (ncpy, _) = crt_fn("strncpy_s", "api-ms-win-crt-string-l1-1-0.dll");
        assert_eq!(call(&mut e, ncpy, &[dst, 4, src, u32::MAX]), 0);
        assert_eq!(e.mem.cstr(dst), b"abc");
        let (ncat, _) = crt_fn("strncat_s", "api-ms-win-crt-string-l1-1-0.dll");
        call(&mut e, cpy, &[dst, 16, src]);
        assert_eq!(call(&mut e, ncat, &[dst, 16, src, 2]), 0);
        assert_eq!(e.mem.cstr(dst), b"abcdefab");
        let (dup, _) = crt_fn("_strdup", "api-ms-win-crt-string-l1-1-0.dll");
        let d = call(&mut e, dup, &[src]);
        assert_eq!(e.mem.cstr(d), b"abcdef");
    }

    #[test]
    fn the_heap_allocates_grows_and_frees() {
        let mut e = eng();
        let h = "api-ms-win-crt-heap-l1-1-0.dll";
        let (malloc, _) = crt_fn("malloc", h);
        let (calloc, _) = crt_fn("calloc", h);
        let (realloc, _) = crt_fn("realloc", h);
        let (free, _) = crt_fn("free", h);
        let p = call(&mut e, malloc, &[8]);
        e.mem.write(p, b"12345678");
        let q = call(&mut e, realloc, &[p, 64]);
        assert_eq!(e.mem.bytes(q, 8), b"12345678");
        let z = call(&mut e, calloc, &[4, 4]);
        assert_eq!(e.mem.bytes(z, 16), vec![0u8; 16]);
        call(&mut e, free, &[q]);
        call(&mut e, free, &[z]);
        call(&mut e, free, &[0]);
        let (am, _) = crt_fn("_aligned_malloc", h);
        let (af, _) = crt_fn("_aligned_free", h);
        let a = call(&mut e, am, &[100, 64]);
        assert_eq!(a % 64, 0);
        call(&mut e, af, &[a]);
        let r0 = call(&mut e, realloc, &[0, 8]);
        assert_ne!(r0, 0);
        assert_eq!(call(&mut e, realloc, &[r0, 0]), 0);
    }

    #[test]
    fn numbers_are_read_as_strtol_reads_them() {
        let mut e = eng();
        let c = "api-ms-win-crt-convert-l1-1-0.dll";
        let (strtol, _) = crt_fn("strtol", c);
        let (strtoul, _) = crt_fn("strtoul", c);
        let (strtoull, _) = crt_fn("strtoull", c);
        let s = put(&mut e, b"  -42xyz");
        let end = e.mem.alloc(4);
        assert_eq!(call(&mut e, strtol, &[s, end, 10]) as i32, -42);
        assert_eq!(e.mem.u32(end), s + 5);
        let h = put(&mut e, b"0xff");
        assert_eq!(call(&mut e, strtoul, &[h, 0, 0]), 255);
        assert_eq!(call(&mut e, strtoul, &[h, 0, 16]), 255);
        let o = put(&mut e, b"017");
        assert_eq!(call(&mut e, strtoul, &[o, 0, 0]), 15);
        let big = put(&mut e, b"5000000000");
        assert_eq!(
            call(&mut e, strtoull, &[big, 0, 10]),
            5_000_000_000u64 as u32
        );
        assert_eq!(crt::rt(&mut e).hi, Some(1));
        let none = put(&mut e, b"zz");
        assert_eq!(call(&mut e, strtol, &[none, end, 10]), 0);
        assert_eq!(e.mem.u32(end), none);
    }

    #[test]
    fn printf_formats_what_plugins_log() {
        let mut e = eng();
        let args = e.mem.alloc(64);
        e.mem.set_u32(args, 42);
        let s = put(&mut e, b"abc");
        e.mem.set_u32(args + 4, s);
        e.mem.set_f64(args + 8, 3.14159);
        e.mem.set_u32(args + 16, 255);
        e.mem.set_u32(args + 20, (-7i32) as u32);
        let fmt = put(&mut e, b"%d|%s|%.2f|%04X|%5d|%-4d|%%|%c");
        e.mem.set_u32(args + 24, 5);
        e.mem.set_u32(args + 28, 9);
        e.mem.set_u32(args + 32, b'q' as u32);
        // %d %s %.2f %04X %5d(-7)... the %5d reads args+20, %-4d args+24
        let out = crate::printf::format(&e, &e.mem.cstr(fmt), args).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "42|abc|3.14|00FF|   -7|5   |%|\t"
        );
    }

    #[test]
    fn sprintf_writes_the_buffer_and_says_how_long() {
        let mut e = eng();
        let (vs, _) = crt_fn("__stdio_common_vsprintf", "api-ms-win-crt-stdio-l1-1-0.dll");
        let buf = e.mem.alloc(32);
        let args = e.mem.alloc(16);
        e.mem.set_u32(args, 1234);
        let fmt = put(&mut e, b"n=%u");
        assert_eq!(call(&mut e, vs, &[0, 0, buf, 32, fmt, 0, args]), 6);
        assert_eq!(e.mem.cstr(buf), b"n=1234");
        // too small: the _s form wants to say so
        assert_eq!(call(&mut e, vs, &[0, 0, buf, 4, fmt, 0, args]), u32::MAX);
        assert_eq!(e.mem.cstr(buf), b"n=1");
    }

    #[test]
    fn files_are_read_and_written_in_memory() {
        let mut e = eng();
        let io = "api-ms-win-crt-stdio-l1-1-0.dll";
        let (fopen, _) = crt_fn("fopen", io);
        let (fclose, _) = crt_fn("fclose", io);
        let (fwrite, _) = crt_fn("fwrite", io);
        let (fputs, _) = crt_fn("fputs", io);
        let (fputc, _) = crt_fn("fputc", io);
        let (fread, _) = crt_fn("fread", io);
        let (fgetc, _) = crt_fn("fgetc", io);
        let (fseek, _) = crt_fn("fseek", io);
        let (ftell, _) = crt_fn("ftell", io);
        let (ungetc, _) = crt_fn("ungetc", io);
        let (fgetpos, _) = crt_fn("fgetpos", io);
        let (fsetpos, _) = crt_fn("fsetpos", io);
        let (fflush, _) = crt_fn("fflush", io);
        let name = put(&mut e, b"Data\\log.txt");
        let w = put(&mut e, b"w");
        let r = put(&mut e, b"r");
        // a file that is not there is not opened for reading
        assert_eq!(call(&mut e, fopen, &[name, r]), 0);
        let f = call(&mut e, fopen, &[name, w]);
        assert_ne!(f, 0);
        let text = put(&mut e, b"hello");
        assert_eq!(call(&mut e, fwrite, &[text, 1, 5, f]), 5);
        assert_eq!(call(&mut e, fputs, &[text, f]), 0);
        assert_eq!(call(&mut e, fputc, &[b'!' as u32, f]), b'!' as u32);
        assert_eq!(call(&mut e, ftell, &[f]), 11);
        // reading a write-only buffer position: seek back and read
        assert_eq!(call(&mut e, fseek, &[f, 0, 0]), 0);
        let buf = e.mem.alloc(32);
        assert_eq!(call(&mut e, fread, &[buf, 1, 32, f]), 11);
        assert_eq!(e.mem.bytes(buf, 11), b"hellohello!");
        assert_eq!(call(&mut e, fgetc, &[f]), u32::MAX);
        assert_eq!(call(&mut e, fseek, &[f, 2, 0]), 0);
        assert_eq!(call(&mut e, fgetc, &[f]), b'l' as u32);
        assert_eq!(call(&mut e, ungetc, &[b'l' as u32, f]), b'l' as u32);
        let pos = e.mem.alloc(8);
        assert_eq!(call(&mut e, fgetpos, &[f, pos]), 0);
        assert_eq!(call(&mut e, fseek, &[f, 0, 2]), 0);
        assert_eq!(call(&mut e, fsetpos, &[f, pos]), 0);
        assert_eq!(call(&mut e, ftell, &[f]), 2);
        assert_eq!(call(&mut e, fflush, &[f]), 0);
        assert_eq!(call(&mut e, fclose, &[f]), 0);
        assert_eq!(call(&mut e, fclose, &[f]), u32::MAX);
        // the three standard streams swallow writes
        let (iob, _) = crt_fn("__acrt_iob_func", io);
        let out = call(&mut e, iob, &[1]);
        assert_eq!(call(&mut e, fwrite, &[text, 1, 5, out]), 5);
    }

    #[test]
    fn start_up_tables_run_the_constructors() {
        let mut e = Engine::new();
        let rt = dll::build_runtime(&[("a", &[0xb8, 1, 0, 0, 0, 0xc3])]);
        set_enabled(&mut e, true);
        supply_runtime(&mut e, "msvcp140.dll", &rt).unwrap();
        // The table has one entry: the runtime's own function "a"; a zero entry is skipped.
        let a = state(&mut e).runtime_exports[&("msvcp140.dll".to_string(), "a".to_string())];
        let table = e.mem.alloc(16);
        e.mem.set_u32(table, a);
        e.mem.set_u32(table + 4, 0);
        let (it, _) = crt_fn("_initterm", "api-ms-win-crt-runtime-l1-1-0.dll");
        let (ite, _) = crt_fn("_initterm_e", "api-ms-win-crt-runtime-l1-1-0.dll");
        // Called outside a plugin: stopped, named.
        assert!(it(&mut e, &[table, table + 8]).is_err());
        state(&mut e).running.push(0);
        assert_eq!(it(&mut e, &[table, table + 8]), Ok(0));
        // `a` answers 1: the checked form stops with it.
        assert_eq!(ite(&mut e, &[table, table + 8]), Ok(1));
        state(&mut e).running.pop();
        let (init, _) = crt_fn(
            "_initialize_onexit_table",
            "api-ms-win-crt-runtime-l1-1-0.dll",
        );
        let (reg, _) = crt_fn(
            "_register_onexit_function",
            "api-ms-win-crt-runtime-l1-1-0.dll",
        );
        let t = e.mem.alloc(16);
        assert_eq!(call(&mut e, init, &[t]), 0);
        assert_eq!(call(&mut e, reg, &[t, a]), 0);
        assert_eq!(state(&mut e).rt.onexit, vec![a]);
        let (errno, _) = crt_fn("_errno", "api-ms-win-crt-runtime-l1-1-0.dll");
        let p = call(&mut e, errno, &[]);
        assert_eq!(p, call(&mut e, errno, &[]));
        let (cur, _) = crt_fn("__current_exception", "vcruntime140.dll");
        let (ctx, _) = crt_fn("__current_exception_context", "vcruntime140.dll");
        assert_eq!(call(&mut e, ctx, &[]), call(&mut e, cur, &[]) + 8);
        let (term, _) = crt_fn("terminate", "api-ms-win-crt-runtime-l1-1-0.dll");
        assert_eq!(term(&mut e, &[]), Err(Stop::Exit));
    }

    #[test]
    fn environment_and_exception_helpers() {
        let mut e = eng();
        let env = "api-ms-win-crt-environment-l1-1-0.dll";
        let (put_env, _) = crt_fn("_putenv_s", env);
        let (get_env, _) = crt_fn("getenv_s", env);
        let (n, v) = (put(&mut e, b"NV"), put(&mut e, b"1"));
        assert_eq!(call(&mut e, put_env, &[n, v]), 0);
        let (len, buf) = (e.mem.alloc(4), e.mem.alloc(16));
        assert_eq!(call(&mut e, get_env, &[len, buf, 16, n]), 0);
        assert_eq!((e.mem.u32(len), e.mem.cstr(buf)), (2, b"1".to_vec()));
        assert_eq!(call(&mut e, get_env, &[len, buf, 1, n]), 34);
        let missing = put(&mut e, b"NOPE");
        assert_eq!(call(&mut e, get_env, &[len, buf, 16, missing]), 0);
        assert_eq!(e.mem.u32(len), 0);
        let (copy, _) = crt_fn("__std_exception_copy", "vcruntime140.dll");
        let (src, dst) = (e.mem.alloc(8), e.mem.alloc(8));
        e.mem.set_u32(src, 0x1234);
        e.mem.set_u32(src + 4, 1);
        call(&mut e, copy, &[src, dst]);
        assert_eq!((e.mem.u32(dst), e.mem.u32(dst + 4)), (0x1234, 0));
    }

    /// A plugin's own path is a full path in the game's folder, so its folder is the text before
    /// the last backslash (HighResBloom, BetterCaravan and lStewieAl's Tweaks cut it there to
    /// find their INI; with no backslash they wrote through address 1); the executable's and
    /// the current directory follow the same folder, and a short buffer gets what Windows gives.
    #[test]
    fn module_paths_are_full_paths_in_the_games_folder() {
        let mut e = eng();
        let k = |n: &str| {
            winapi::lookup("KERNEL32.dll", n)
                .unwrap_or_else(|| panic!("{n}"))
                .0
        };
        e.kernel.current_directory = b"C:\\Games\\FNV\\".to_vec();
        crate::state(&mut e).plugins.push(crate::Plugin {
            file: "Bloom.dll".into(),
            base: 0x2000_0000,
            ..crate::Plugin::default()
        });
        let buf = e.mem.alloc(128);
        let n = call(&mut e, k("GetModuleFileNameA"), &[0x2000_0000, buf, 128]);
        let path = e.mem.cstr(buf);
        assert_eq!(path, b"C:\\Games\\FNV\\Data\\NVSE\\Plugins\\Bloom.dll");
        assert_eq!(n as usize, path.len());
        let cut = path.iter().rposition(|&c| c == b'\\').unwrap();
        assert_eq!(&path[..cut], b"C:\\Games\\FNV\\Data\\NVSE\\Plugins");
        call(&mut e, k("GetModuleFileNameA"), &[0, buf, 128]);
        assert_eq!(e.mem.cstr(buf), b"C:\\Games\\FNV\\FalloutNV.exe");
        assert_eq!(call(&mut e, k("GetCurrentDirectoryA"), &[128, buf]), 12);
        assert_eq!(e.mem.cstr(buf), b"C:\\Games\\FNV");
        assert_eq!(
            call(&mut e, k("GetCurrentDirectoryA"), &[12, buf]),
            13,
            "too small"
        );
        assert_eq!(
            call(&mut e, k("GetModuleFileNameA"), &[0, buf, 4]),
            4,
            "truncated"
        );
        assert_eq!(e.mem.cstr(buf), b"C:\\");
        e.mem.set_u8(buf, b'x');
        assert_eq!(call(&mut e, k("GetModuleFileNameA"), &[0, buf, 0]), 0);
        assert_eq!(e.mem.u8(buf), b'x', "size 0 writes nothing");
    }

    /// What the C runtime's start-up asks of kernel32 before a plugin's `DllMain` returns:
    /// `LoadLibraryExW` of an optional set answers none (`ERROR_MOD_NOT_FOUND`) and of a loaded
    /// plugin its base, a heap is made, a block is resized keeping its bytes and measured, and
    /// the time is given as a calendar date.
    #[test]
    fn the_runtime_start_up_calls_answer() {
        let mut e = eng();
        let k = |n: &str| {
            winapi::lookup("KERNEL32.dll", n)
                .unwrap_or_else(|| panic!("{n}"))
                .0
        };
        let wide = |e: &mut Engine, s: &str| {
            let p = e.mem.alloc(2 * s.len() as u32 + 2);
            for (i, c) in s.encode_utf16().chain([0]).enumerate() {
                e.mem.set_u16(p + 2 * i as u32, c);
            }
            p
        };
        let set = wide(&mut e, "api-ms-win-core-synch-l1-2-0");
        assert_eq!(call(&mut e, k("LoadLibraryExW"), &[set, 0, 0x800]), 0);
        assert_eq!(call(&mut e, k("GetLastError"), &[]), 126);
        crate::state(&mut e).plugins.push(crate::Plugin {
            file: "Mine.dll".into(),
            base: 0x2000_0000,
            ..crate::Plugin::default()
        });
        let mine = wide(&mut e, "mine.dll");
        assert_eq!(
            call(&mut e, k("LoadLibraryExW"), &[mine, 0, 0]),
            0x2000_0000
        );
        let mine_a = put(&mut e, b"MINE.DLL");
        assert_eq!(
            call(&mut e, k("LoadLibraryExA"), &[mine_a, 0, 0]),
            0x2000_0000
        );
        assert_eq!(call(&mut e, k("FreeLibrary"), &[0x2000_0000]), 1);

        let h = call(&mut e, k("HeapCreate"), &[0, 0x1000, 0]);
        assert_ne!(h, 0);
        let p = call(&mut e, k("HeapAlloc"), &[h, 0, 4]);
        e.mem.write(p, b"abcd");
        assert_eq!(call(&mut e, k("HeapSize"), &[h, 0, p]), 4);
        let q = call(&mut e, k("HeapReAlloc"), &[h, 8, p, 8]);
        assert_eq!(e.mem.bytes(q, 8), b"abcd\0\0\0\0".to_vec());
        assert_eq!(call(&mut e, k("HeapSize"), &[h, 0, q]), 8);
        let small = call(&mut e, k("HeapReAlloc"), &[h, 0, q, 2]);
        assert_eq!(e.mem.bytes(small, 2), b"ab".to_vec());
        assert_eq!(
            call(&mut e, k("HeapReAlloc"), &[h, 0, 0x1234, 8]),
            0,
            "not the heap's"
        );
        assert_eq!(call(&mut e, k("HeapSize"), &[h, 0, 0x1234]), u32::MAX);

        let st = e.mem.alloc(16);
        call(&mut e, k("GetLocalTime"), &[st]);
        let year = e.mem.u16(st);
        assert!((2026..2200).contains(&year), "{year}");
        assert!((1..=12).contains(&e.mem.u16(st + 2)));
        assert!((1..=31).contains(&e.mem.u16(st + 6)));
    }

    /// The calendar fields of a `SYSTEMTIME`: the epoch (a Thursday) and a leap day.
    #[test]
    fn system_time_fields_are_the_civil_date() {
        let words = |b: [u8; 16]| -> Vec<u16> {
            b.chunks(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect()
        };
        assert_eq!(
            words(winapi::system_time_fields(0)),
            [1970, 1, 4, 1, 0, 0, 0, 0]
        );
        assert_eq!(
            words(winapi::system_time_fields(951_827_696_789)),
            [2000, 2, 2, 29, 12, 34, 56, 789]
        );
    }

    #[test]
    fn kernel32_last_error_time_conversion_and_locals() {
        let mut e = eng();
        let k = |n: &str| {
            winapi::lookup("KERNEL32.dll", n)
                .unwrap_or_else(|| panic!("{n}"))
                .0
        };
        call(&mut e, k("SetLastError"), &[5]);
        assert_eq!(call(&mut e, k("GetLastError"), &[]), 5);
        let slot = call(&mut e, k("TlsAlloc"), &[]);
        assert_eq!(call(&mut e, k("TlsGetValue"), &[slot]), 0);
        assert_eq!(call(&mut e, k("TlsSetValue"), &[slot, 77]), 1);
        assert_eq!(call(&mut e, k("TlsGetValue"), &[slot]), 77);
        assert_eq!(call(&mut e, k("TlsSetValue"), &[99, 1]), 0);
        // 64-bit answers set edx
        call(&mut e, k("GetTickCount64"), &[]);
        assert_eq!(crt::rt(&mut e).hi.take(), Some(0));
        let ft = e.mem.alloc(8);
        call(&mut e, k("GetSystemTimeAsFileTime"), &[ft]);
        assert!(e.mem.u64(ft) > 132_000_000_000_000_000);
        // MultiByteToWideChar then back
        let s = put(&mut e, b"abc");
        assert_eq!(
            call(&mut e, k("MultiByteToWideChar"), &[0, 0, s, u32::MAX, 0, 0]),
            4
        );
        let w = e.mem.alloc(32);
        assert_eq!(
            call(
                &mut e,
                k("MultiByteToWideChar"),
                &[0, 0, s, u32::MAX, w, 16]
            ),
            4
        );
        assert_eq!(e.mem.u16(w + 2), b'b' as u16);
        assert_eq!(
            call(&mut e, k("MultiByteToWideChar"), &[0, 0, s, u32::MAX, w, 2]),
            0
        );
        let back = e.mem.alloc(16);
        assert_eq!(
            call(
                &mut e,
                k("WideCharToMultiByte"),
                &[0, 0, w, u32::MAX, back, 16, 0, 0]
            ),
            4
        );
        assert_eq!(e.mem.cstr(back), b"abc");
        assert_eq!(
            call(
                &mut e,
                k("WideCharToMultiByte"),
                &[0, 0, w, u32::MAX, 0, 0, 0, 0]
            ),
            4
        );
        // heap
        let h = call(&mut e, k("GetProcessHeap"), &[]);
        let p = call(&mut e, k("HeapAlloc"), &[h, 8, 16]);
        assert_eq!(e.mem.bytes(p, 4), vec![0; 4]);
        assert_eq!(call(&mut e, k("HeapFree"), &[h, 0, p]), 1);
        let q = call(&mut e, k("HeapAlloc"), &[h, 0, 16]);
        assert_eq!(call(&mut e, k("LocalFree"), &[q]), 0);
        // the directory and the module name
        let buf = e.mem.alloc(64);
        assert_eq!(call(&mut e, k("GetCurrentDirectoryA"), &[64, buf]), 1);
        assert_eq!(call(&mut e, k("GetModuleFileNameA"), &[0, buf, 64]), 15);
        assert_eq!(e.mem.cstr(buf), b".\\FalloutNV.exe");
        assert_eq!(call(&mut e, k("GetPrivateProfileIntA"), &[0, 0, 7, 0]), 7);
        // the list head is cleared; locks and sleeps do nothing
        let l = e.mem.alloc(8);
        e.mem.set_u32(l, 5);
        call(&mut e, k("InitializeSListHead"), &[l]);
        assert_eq!(e.mem.u32(l), 0);
        assert_eq!(call(&mut e, k("EnterCriticalSection"), &[l]), 0);
        assert_eq!(call(&mut e, k("TryEnterCriticalSection"), &[l]), 1);
    }

    #[test]
    fn exit_pointers_console_writes_and_module_lookup() {
        let mut e = eng();
        let k = |n: &str| {
            winapi::lookup("kernel32.dll", n)
                .unwrap_or_else(|| panic!("{n}"))
                .0
        };
        assert_eq!(k("ExitProcess")(&mut e, &[0]), Err(Stop::Exit));
        assert_eq!(call(&mut e, k("DecodePointer"), &[0x1234]), 0x1234);
        assert_eq!(call(&mut e, k("EncodePointer"), &[0x1234]), 0x1234);
        let (buf, wrote) = (put(&mut e, b"abc"), e.mem.alloc(4));
        // a console handle swallows the write; an unknown handle fails
        assert_eq!(call(&mut e, k("WriteFile"), &[7, buf, 3, wrote, 0]), 1);
        assert_eq!(e.mem.u32(wrote), 3);
        assert_eq!(
            call(&mut e, k("WriteFile"), &[0x5000_0000, buf, 3, wrote, 0]),
            0
        );
        // a file opened for writing keeps it
        let name = put(&mut e, b"Data\\w.log");
        let h = call(
            &mut e,
            k("CreateFileA"),
            &[name, 0x4000_0000, 1, 0, 2, 0, 0],
        );
        assert_eq!(call(&mut e, k("WriteFile"), &[h, buf, 3, wrote, 0]), 1);
        assert_eq!(crt::rt(&mut e).files[&h].data, b"abc");
        let m = e.mem.alloc(4);
        assert_eq!(
            call(&mut e, k("GetModuleHandleExA"), &[4, 0x2000_0000, m]),
            1
        );
        assert_eq!(e.mem.u32(m), 0x0040_0000);
    }

    #[test]
    fn file_handles_read_and_write_through_the_same_files() {
        let mut e = eng();
        let k = |n: &str| {
            winapi::lookup("kernel32.dll", n)
                .unwrap_or_else(|| panic!("{n}"))
                .0
        };
        let name = put(&mut e, b"Data\\x.ini");
        // missing: INVALID_HANDLE_VALUE and the error
        assert_eq!(
            call(
                &mut e,
                k("CreateFileA"),
                &[name, 0x8000_0000, 1, 0, 3, 0, 0]
            ),
            u32::MAX
        );
        assert_eq!(call(&mut e, k("GetLastError"), &[]), 2);
        let h = call(
            &mut e,
            k("CreateFileA"),
            &[name, 0x4000_0000, 1, 0, 2, 0, 0],
        );
        assert_ne!(h, u32::MAX);
        let f = crt::rt(&mut e).files.get_mut(&h).unwrap();
        f.data = b"0123456789".to_vec();
        f.pos = 0;
        assert_eq!(call(&mut e, k("GetFileSize"), &[h, 0]), 10);
        let sz = e.mem.alloc(8);
        assert_eq!(call(&mut e, k("GetFileSizeEx"), &[h, sz]), 1);
        assert_eq!(e.mem.u64(sz), 10);
        assert_eq!(call(&mut e, k("SetFilePointer"), &[h, 4, 0, 0]), 4);
        let (buf, got) = (e.mem.alloc(16), e.mem.alloc(4));
        assert_eq!(call(&mut e, k("ReadFile"), &[h, buf, 100, got, 0]), 1);
        assert_eq!(
            (e.mem.u32(got), e.mem.bytes(buf, 6)),
            (6, b"456789".to_vec())
        );
        // SetFilePointerEx: from the start, the position and the end, the new position written;
        // before the start refused; SetEndOfFile cuts or grows the file at the position
        let at = e.mem.alloc(8);
        assert_eq!(call(&mut e, k("SetFilePointerEx"), &[h, 2, 0, at, 0]), 1);
        assert_eq!(e.mem.u64(at), 2);
        assert_eq!(call(&mut e, k("SetFilePointerEx"), &[h, 3, 0, at, 1]), 1);
        assert_eq!(e.mem.u64(at), 5);
        assert_eq!(
            call(
                &mut e,
                k("SetFilePointerEx"),
                &[h, u32::MAX, u32::MAX, 0, 2]
            ),
            1
        );
        assert_eq!(crt::rt(&mut e).files[&h].pos, 9);
        assert_eq!(
            call(
                &mut e,
                k("SetFilePointerEx"),
                &[h, 20u32.wrapping_neg(), u32::MAX, at, 1]
            ),
            0
        );
        assert_eq!(call(&mut e, k("GetLastError"), &[]), 131);
        assert_eq!(call(&mut e, k("SetFilePointerEx"), &[h, 6, 0, 0, 0]), 1);
        assert_eq!(call(&mut e, k("SetEndOfFile"), &[h]), 1);
        assert_eq!(crt::rt(&mut e).files[&h].data, b"012345");
        assert_eq!(call(&mut e, k("SetFilePointerEx"), &[h, 8, 0, 0, 0]), 1);
        assert_eq!(call(&mut e, k("SetEndOfFile"), &[h]), 1);
        assert_eq!(crt::rt(&mut e).files[&h].data, b"012345\0\0");
        assert_eq!(call(&mut e, k("CloseHandle"), &[h]), 1);
        assert_eq!(call(&mut e, k("SetFilePointerEx"), &[h, 0, 0, at, 0]), 0);
        assert_eq!(call(&mut e, k("GetLastError"), &[]), 6);
        assert_eq!(call(&mut e, k("SetEndOfFile"), &[h]), 0);
        assert_eq!(call(&mut e, k("GetLastError"), &[]), 5);
        assert_eq!(call(&mut e, k("GetFileSize"), &[h, 0]), u32::MAX);
        assert_eq!(call(&mut e, k("ReadFile"), &[h, buf, 1, got, 0]), 0);
        let m = call(&mut e, k("GetModuleFileNameA"), &[0x1234, buf, 64]);
        assert_eq!(m, 15);
    }
}

#[test]
fn a_write_into_the_games_code_is_kept_as_a_site_and_a_read_gives_zero() {
    let mut e = engine();
    set_enabled(&mut e, true);
    let i = load(&mut e, "patcher.dll", &dll::build_patching()).expect("loads");
    let p = plugins_loaded(&mut e)[i].clone();
    // The read of the game's code (not supplied) answered zero.
    assert_eq!(e.mem.u32(p.base + 0x1000 + dll::G_EXTRA), 0);
    let sites = patch_sites(&mut e);
    assert_eq!(sites.len(), 1, "{sites:?}");
    assert_eq!(
        (
            sites[0].plugin.as_str(),
            sites[0].addr,
            sites[0].bytes.clone()
        ),
        (
            "patcher.dll",
            0x0050_0123,
            0xCAFE_BABEu32.to_le_bytes().to_vec()
        )
    );
    // No function is translated at that address: the inside of one.
    assert!(!sites[0].function_entry);
    assert!(sites[0].describe().contains("inside a function"));
    assert_eq!(code_reads(&mut e), vec![("patcher.dll".to_string(), 4)]);
    let lines = reports(&mut e);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("patches the game's code: 1 write(s), 4 byte(s), dropped")),
        "{lines:?}"
    );
}

#[test]
fn a_supplied_code_image_is_what_a_plugin_reads_and_a_packed_one_is_refused() {
    let mut e = engine();
    set_enabled(&mut e, true);
    let mut text = vec![0u8; 0x400];
    text[0x1ff] = 0xE8; // the game's byte at 0x4011ff... and the plugin reads 0x500200 below
    assert_eq!(
        supply_code_from_exe(&mut e, &dll::build_exe(&text, false)),
        Ok(0x400)
    );
    assert!(supply_code_from_exe(&mut e, &dll::build_exe(&text, true)).is_err());
    assert!(supply_code_from_exe(&mut e, b"MZ").is_err());
    let mut other = dll::build_exe(&text, false);
    other[0x58 + 28..0x58 + 32].copy_from_slice(&0x1000_0000u32.to_le_bytes());
    assert!(supply_code_from_exe(&mut e, &other)
        .unwrap_err()
        .contains("image base"));
    // Reads inside the image come back as the game has them; a plugin's own write wins.
    let sh = state(&mut e).shadow.clone();
    let mut b = [0u8; 2];
    sh.borrow_mut().read(0x0040_11ff, &mut b);
    assert_eq!(b, [0xE8, 0]);
    sh.borrow_mut().write(0x0040_11ff, &[0x90]);
    sh.borrow_mut().read(0x0040_11ff, &mut b);
    assert_eq!(b, [0x90, 0]);
    assert!(sh.borrow().reads.is_empty());
    sh.borrow_mut().read(0x0050_0000, &mut b);
    assert_eq!(sh.borrow().reads.len(), 2);
}

#[test]
fn plugins_are_found_by_file_name_once_all_are_mapped() {
    let mut e = engine();
    set_enabled(&mut e, true);
    let rt = dll::build_runtime(&[("f", &[0xc3])]);
    supply_runtime(&mut e, "b.dll", &rt).unwrap();
    let files = vec![("a.dll".to_string(), build(None, false))];
    let r = load_many(&mut e, &files);
    assert!(r.iter().all(Result::is_ok), "{r:?}");
    let bases: Vec<u32> = plugins_loaded(&mut e).iter().map(|p| p.base).collect();
    let bases = [bases[0], bases[1]];
    let k = |e: &mut Engine, name: &[u8]| {
        let s = e.mem.alloc(32);
        e.mem.set_cstr(s, name);
        winapi_call(e, "GetModuleHandleA", &[s])
    };
    assert_eq!(k(&mut e, b"A.DLL"), bases[1]);
    assert_eq!(k(&mut e, b"Data\\NVSE\\Plugins\\b.dll"), bases[0]);
    assert_eq!(k(&mut e, b"FalloutNV.exe"), 0x0040_0000);
    assert_eq!(k(&mut e, b"nothing.dll"), 0);
    assert_eq!(winapi_call(&mut e, "GetModuleHandleA", &[0]), 0x0040_0000);
    // the wide form
    let w = e.mem.alloc(32);
    for (i, c) in "a.dll".encode_utf16().chain([0]).enumerate() {
        e.mem.set_u16(w + 2 * i as u32, c);
    }
    assert_eq!(winapi_call(&mut e, "GetModuleHandleW", &[w]), bases[1]);
    assert_eq!(winapi_call(&mut e, "GetModuleHandleW", &[0]), 0x0040_0000);
    // GetModuleHandleExW: by name, by address (flag 4), and a module not loaded
    let out = e.mem.alloc(4);
    assert_eq!(winapi_call(&mut e, "GetModuleHandleExW", &[0, w, out]), 1);
    assert_eq!(e.mem.u32(out), bases[1]);
    assert_eq!(
        winapi_call(&mut e, "GetModuleHandleExW", &[4, bases[0] + 0x10, out]),
        1
    );
    assert_eq!(e.mem.u32(out), bases[0]);
    let none = e.mem.alloc(32);
    for (i, c) in "x.dll".encode_utf16().chain([0]).enumerate() {
        e.mem.set_u16(none + 2 * i as u32, c);
    }
    assert_eq!(
        winapi_call(&mut e, "GetModuleHandleExW", &[0, none, out]),
        0
    );
    assert_eq!(e.mem.u32(out), 0);
    assert_eq!(winapi_call(&mut e, "GetLastError", &[]), 126);
    // GetProcAddress is reported and answers null; DebugBreak stops
    assert_eq!(
        winapi_call(&mut e, "GetProcAddress", &[bases[0], 0x1234]),
        0
    );
    assert!(reports(&mut e)
        .iter()
        .any(|l| l.contains("GetProcAddress(#4660)")));
    let name = e.mem.alloc(16);
    e.mem.set_cstr(name, b"Func");
    assert_eq!(winapi_call(&mut e, "GetProcAddress", &[bases[0], name]), 0);
    assert!(winapi::lookup("kernel32.dll", "DebugBreak").unwrap().0(&mut e, &[]).is_err());
}

fn winapi_call(e: &mut Engine, name: &str, args: &[u32]) -> u32 {
    winapi::lookup("kernel32.dll", name).unwrap().0(e, args).unwrap()
}

/// The statically linked C runtime's set-up of thread-safe statics (#1362) asks
/// `GetModuleHandleW(L"kernel32.dll")` and gives up when it is 0: the system modules answer a
/// stable handle of the host's own, and `GetProcAddress` on it resolves through the same import
/// binding (the same thunk), null for a function the host does not answer.
#[test]
fn system_modules_have_a_handle_and_their_functions_resolve_as_imports() {
    let mut e = engine();
    let wide = |e: &mut Engine, s: &str| {
        let w = e.mem.alloc(64);
        for (i, c) in s.encode_utf16().chain([0]).enumerate() {
            e.mem.set_u16(w + 2 * i as u32, c);
        }
        w
    };
    let w = wide(&mut e, "KERNEL32.DLL");
    let k32 = winapi_call(&mut e, "GetModuleHandleW", &[w]);
    assert_ne!(k32, 0);
    let a = e.mem.alloc(32);
    e.mem.set_cstr(a, b"kernel32");
    assert_eq!(winapi_call(&mut e, "GetModuleHandleA", &[a]), k32);
    for (name, other) in [
        ("ntdll.dll", true),
        ("kernelbase.dll", true),
        ("ucrtbase.dll", true),
    ] {
        let w = wide(&mut e, name);
        let h = winapi_call(&mut e, "GetModuleHandleW", &[w]);
        assert_eq!(h != 0 && h != k32, other, "{name}");
    }
    // An `api-ms-win-core-*` set stays not loaded: the runtime then asks for kernel32.
    let set = wide(&mut e, "api-ms-win-core-synch-l1-2-0.dll");
    assert_eq!(winapi_call(&mut e, "GetModuleHandleW", &[set]), 0);

    let name = e.mem.alloc(64);
    e.mem.set_cstr(name, b"WakeAllConditionVariable");
    let got = winapi_call(&mut e, "GetProcAddress", &[k32, name]);
    assert_ne!(got, 0);
    assert_eq!(
        got,
        bind_import(&mut e, "kernel32.dll", "WakeAllConditionVariable").0
    );
    e.mem.set_cstr(name, b"SleepConditionVariableCS");
    assert_eq!(winapi_call(&mut e, "GetProcAddress", &[k32, name]), 0);
    // ucrtbase answers from the api-ms-win-crt sets.
    let w = wide(&mut e, "ucrtbase.dll");
    let ucrt = winapi_call(&mut e, "GetModuleHandleW", &[w]);
    e.mem.set_cstr(name, b"malloc");
    let malloc = winapi_call(&mut e, "GetProcAddress", &[ucrt, name]);
    assert_eq!(
        malloc,
        bind_import(&mut e, "api-ms-win-crt-heap-l1-1-0.dll", "malloc").0
    );
}

/// A runtime that gives up is reported as that, with its fast-fail code, not as an instruction
/// not built: `int 0x29`, and the `int3` after a no-return `__scrt_fastfail(7)` that came back.
#[test]
fn a_runtime_that_gives_up_is_reported_as_a_fast_fail() {
    // push 7; call +1 (a `ret`); int3; ret
    let after_call = dll::build_with_entry(&[0x6a, 7, 0xe8, 1, 0, 0, 0, 0xcc, 0xc3]);
    // mov ecx, 7; int 0x29
    let int29 = dll::build_with_entry(&[0xb9, 7, 0, 0, 0, 0xcd, 0x29]);
    for (file, f) in [("anh.dll", after_call), ("cloud.dll", int29)] {
        let mut e = engine();
        set_enabled(&mut e, true);
        let r = load(&mut e, file, &f);
        assert!(
            matches!(&r, Err(LoadError::Refused(why)) if why.contains("DllMain") && why.contains("gave up") && why.contains("fast fail code 7")),
            "{r:?}"
        );
        assert!(
            reports(&mut e)
                .iter()
                .any(|l| l.starts_with(&format!("{file}: DllMain")) && l.contains("gave up")),
            "{:?}",
            reports(&mut e)
        );
    }
    // An `int3` that follows no call stays an instruction not built.
    let mut e = engine();
    set_enabled(&mut e, true);
    let r = load(&mut e, "x.dll", &dll::build_with_entry(&[0x90, 0xcc]));
    assert!(
        matches!(&r, Err(LoadError::Refused(why)) if why.contains("not built")),
        "{r:?}"
    );
}

mod verdict_tests {
    use super::*;
    use crate::verdicts::{self, Class, Observed};

    #[test]
    fn every_curated_file_is_named_once_in_lower_case() {
        let mut names: Vec<&str> = verdicts::CURATED.iter().map(|c| c.0).collect();
        assert!(names.iter().all(|n| *n == n.to_ascii_lowercase()));
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), verdicts::CURATED.len());
        // The engine's own built-ins are all "built in" here, kNVSE and the two Stewie plugins
        // whose rows are native among them.
        for f in [
            "knvse.dll",
            "engineoptimizations.dll",
            "nvtf.dll",
            "jip_nvse.dll",
            "johnnyguitar.dll",
            "johnnyguitarnvse.dll",
            "showoffnvse.dll",
            "nvse_stewie_tweaks.dll",
            "ttw_nvse.dll",
            "mcm.dll",
            "ui_organizer.dll",
        ] {
            let v = verdicts::verdict_for(f, None);
            assert_eq!(v.class, Some(Class::BuiltIn), "{f}");
            assert_eq!(v.verdict, "built into the engine");
        }
    }

    #[test]
    fn a_plugin_the_host_must_run_is_judged_by_what_the_host_saw() {
        let loaded = |commands| Observed {
            mapped: true,
            queried: true,
            loaded: true,
            commands,
            ..Observed::default()
        };
        let serves = verdicts::verdict_for("SUPNVSE.dll", Some(loaded(3)));
        assert_eq!(serves.verdict, "serves commands");
        assert_eq!(serves.ticket, 543);
        assert_eq!(
            verdicts::verdict_for("supNVSE.dll", Some(loaded(0))).verdict,
            "loads"
        );
        let stopped = Observed {
            mapped: true,
            stopped: Some("instruction not built".into()),
            ..Observed::default()
        };
        let v = verdicts::verdict_for("supNVSE.dll", Some(stopped));
        assert_eq!(v.verdict, "not working");
        assert!(v.reason.contains("instruction not built"), "{}", v.reason);
        assert_eq!(
            verdicts::verdict_for("supNVSE.dll", None).verdict,
            "not working"
        );
        // a patch-only plugin is "feature missing" whatever the host saw, and says what it saw
        let fm = verdicts::verdict_for("HighResBloom.dll", Some(loaded(0)));
        assert_eq!((fm.verdict, fm.ticket), ("feature missing", 528));
        assert!(fm.reason.contains("dropped"), "{}", fm.reason);
        // a file nobody has heard of is judged by the run alone
        let unknown = verdicts::verdict_for("mystery.dll", Some(loaded(1)));
        assert_eq!((unknown.verdict, unknown.class), ("serves commands", None));
        assert_eq!(
            verdicts::verdict_for("mystery.dll", None).verdict,
            "not working"
        );
    }

    #[test]
    fn the_loader_loads_only_what_the_engine_does_not_carry() {
        use verdicts::{decide, Choice, Decision};
        let none = Choice::default();
        assert_eq!(
            decide("JIP_NVSE.dll", &none),
            Decision::Carried(Class::BuiltIn)
        );
        assert_eq!(
            decide("kNVSE.dll", &none),
            Decision::Carried(Class::BuiltIn)
        );
        assert_eq!(
            decide("mlf.dll", &none),
            Decision::Carried(Class::EngineHasFix)
        );
        assert_eq!(
            decide("zlibUpdate.dll", &none),
            Decision::Carried(Class::NotNeeded)
        );
        // not carried: the host must run it, a patch the engine lacks, a file nobody knows
        assert_eq!(decide("yUI.dll", &none), Decision::Load);
        assert_eq!(decide("HighResBloom.dll", &none), Decision::Load);
        assert_eq!(decide("mystery.dll", &none), Decision::Load);
        // spaces around a file name do not hide a carried plugin
        assert_eq!(
            decide(" JIP_NVSE.dll ", &none),
            Decision::Carried(Class::BuiltIn)
        );
        let choice = Choice::parse(
            Some("JohnnyGuitar.dll, mlf.dll,,"),
            Some("yui.dll, MLF.DLL"),
        );
        assert_eq!(choice.pick, vec!["johnnyguitar.dll", "mlf.dll"]);
        assert_eq!(
            decide("johnnyguitar.dll", &choice),
            Decision::Picked(Class::BuiltIn)
        );
        assert_eq!(decide("YUI.dll", &choice), Decision::Skipped);
        // turned off wins over picked
        assert_eq!(decide("mlf.dll", &choice), Decision::Skipped);
        assert_eq!(Choice::parse(None, Some("")), Choice::default());
    }

    /// A built-in that is off in this run carries nothing: its DLL is decided and judged as a
    /// plugin with no built-in counterpart, and the player's skip still wins (nv-rs#1336).
    #[test]
    fn a_dll_whose_built_in_is_off_is_loaded_as_any_plugin() {
        use verdicts::{decide, verdict_with, Choice, Decision};
        let off = Choice::default().with_built_in_off("kNVSE.dll");
        assert_eq!(decide("KNVSE.DLL", &off), Decision::Load);
        assert_eq!(
            decide("JIP_NVSE.dll", &off),
            Decision::Carried(Class::BuiltIn)
        );
        let v = verdict_with("kNVSE.dll", None, &off);
        assert_eq!(v.verdict, "not working");
        assert!(
            v.reason
                .starts_with("the engine's built-in is off in this run"),
            "{}",
            v.reason
        );
        assert_ne!(
            verdict_with("kNVSE.dll", None, &Choice::default()).verdict,
            v.verdict
        );
        let skipped = Choice::parse(None, Some("knvse.dll")).with_built_in_off("kNVSE.dll");
        assert_eq!(decide("kNVSE.dll", &skipped), Decision::Skipped);
    }

    #[test]
    fn a_picked_or_skipped_dll_says_so_in_its_verdict() {
        use verdicts::{verdict_with, Choice};
        let choice = Choice::parse(Some("johnnyguitar.dll"), Some("yui.dll,mystery.dll"));
        let ran = Observed {
            mapped: true,
            queried: true,
            loaded: true,
            commands: 2,
            ..Observed::default()
        };
        let picked = verdict_with("johnnyguitar.dll", Some(ran), &choice);
        assert_eq!(picked.verdict, "serves commands");
        assert!(
            picked.reason.starts_with(
                "picked by the player over the engine's own answer (built into the engine)"
            ),
            "{}",
            picked.reason
        );
        let stopped = Observed {
            mapped: true,
            stopped: Some("read of unmapped address".into()),
            ..Observed::default()
        };
        assert_eq!(
            verdict_with("johnnyguitar.dll", Some(stopped), &choice).verdict,
            "not working"
        );
        let off = verdict_with("yUI.dll", None, &choice);
        assert_eq!((off.verdict, off.ticket), ("turned off by the player", 551));
        assert!(
            off.reason
                .starts_with("not loaded: NV_PLUGIN_SKIP names it; "),
            "{}",
            off.reason
        );
        assert_eq!(
            verdict_with("mystery.dll", None, &choice).reason,
            "not loaded: NV_PLUGIN_SKIP names it"
        );
        // picked but not run (the loader is off): the engine's own answer stands
        let not_run = verdict_with("johnnyguitar.dll", None, &choice);
        assert_eq!(not_run.verdict, "built into the engine");
        assert!(
            not_run
                .reason
                .starts_with("picked by the player (NV_PLUGIN_PICK), not run: "),
            "{}",
            not_run.reason
        );
        // without a choice the carried verdict stays
        assert_eq!(
            verdict_with("johnnyguitar.dll", None, &Choice::default()).verdict,
            "built into the engine"
        );
    }

    #[test]
    fn the_verdicts_of_a_run_are_written_as_json() {
        let mut e = engine();
        set_enabled(&mut e, true);
        load_many(&mut e, &[("test.dll".to_string(), dll::build_patching())]);
        let names = vec![
            "test.dll".to_string(),
            "mlf.dll".to_string(),
            "we\"ird.dll".to_string(),
        ];
        let v = verdicts::verdicts(&mut e, &names);
        assert_eq!(v[0].verdict, "serves commands");
        assert_eq!(v[0].observed.patch_writes, 1);
        assert_eq!(v[1].verdict, "engine already has the fix");
        let json = verdicts::to_json(&v);
        assert!(json.contains("\"file\": \"mlf.dll\""), "{json}");
        assert!(json.contains("we\\\"ird.dll"), "{json}");
        assert!(json.contains("\"commands\": 1"), "{json}");
        assert!(json.trim_end().ends_with('}'));
        assert_eq!(verdicts::esc_for_test("a\nb\u{1}"), "a\\nb\\u0001");
    }
}

#[test]
fn a_file_that_is_not_a_32_bit_dll_is_refused() {
    let mut e = engine();
    set_enabled(&mut e, true);
    assert!(matches!(
        load(&mut e, "a.dll", b"not a dll"),
        Err(LoadError::Pe(_))
    ));
    let mut b = build(None, false);
    b[0x44] = 0x64; // machine 0x8664
    b[0x45] = 0x86;
    assert!(matches!(load(&mut e, "a.dll", &b), Err(LoadError::Pe(_))));
}

/// The three hex numbers the refusal prints: mapped base, signed delta, declared base.
fn no_reloc_numbers(msg: &str) -> (&str, &str, &str) {
    let after = |needle: &str| {
        msg.split_once(needle)
            .unwrap_or_else(|| panic!("missing {needle:?} in {msg}"))
            .1
            .split_whitespace()
            .next()
            .expect("a hex number")
            .trim_end_matches(|c: char| !c.is_ascii_hexdigit())
    };
    (
        after("mapped at "),
        after("a delta of "),
        after("declared base "),
    )
}

#[test]
fn a_no_relocation_image_names_the_load_delta_not_a_busy_base() {
    let bytes = dll::build_no_relocs();
    let image = crate::pe::Pe::parse(&bytes).expect("parses");
    assert!(image.relocs.is_empty(), "the image declares no relocations");
    let declared_hex = format!("{:#x}", dll::IMAGE_BASE);

    let mut e = engine();
    // Take the first heap block so the load delta is not the declared base again.
    let _ = e.mem.alloc(0x100);
    let err = image
        .map(&mut e, &bytes, |_| 0)
        .expect_err("a nonzero load delta with no relocations is refused");
    let crate::pe::PeError::NoRelocations {
        wanted_base,
        allocated_base,
    } = &err
    else {
        panic!("expected NoRelocations, got {err:?}");
    };
    assert_eq!(*wanted_base, dll::IMAGE_BASE);
    assert_ne!(allocated_base, wanted_base, "the load delta is nonzero");
    let msg = err.to_string();
    assert!(msg.contains("no relocations"), "{msg}");
    assert!(!msg.contains("not free"), "{msg}");
    assert!(msg.contains(&format!("{wanted_base:#x}")), "{msg}");
    assert!(msg.contains(&format!("{allocated_base:#x}")), "{msg}");

    let (mapped_hex, delta_word, msg_declared) = no_reloc_numbers(&msg);
    let (sign, delta_hex) = delta_word.split_at(1);
    let allocated_hex = format!("{allocated_base:#x}");
    assert!(matches!(sign, "+" | "-"), "{msg}");
    assert!(delta_hex.starts_with("0x"), "{msg}");
    assert_eq!(mapped_hex, allocated_hex.as_str(), "{msg}");
    assert_eq!(msg_declared, declared_hex.as_str(), "{msg}");
    assert_ne!(delta_hex, "0x0", "{msg}");
    assert_ne!(delta_hex, declared_hex.as_str(), "{msg}");
    assert_ne!(delta_hex, mapped_hex, "{msg}");
    let magnitude = u32::from_str_radix(&delta_hex[2..], 16).expect("hex delta");
    if *allocated_base >= *wanted_base {
        assert_eq!(sign, "+", "{msg}");
        assert_eq!(magnitude, *allocated_base - *wanted_base, "{msg}");
    } else {
        assert_eq!(sign, "-", "{msg}");
        assert_eq!(magnitude, *wanted_base - *allocated_base, "{msg}");
    }

    // The same wording (with that mapping's own base) reaches the caller of `load`.
    let mut e = engine();
    set_enabled(&mut e, true);
    let _ = e.mem.alloc(0x100);
    let m = match load(&mut e, "noreloc.dll", &bytes) {
        Err(LoadError::Pe(m)) => m,
        other => panic!("expected a Pe error, got {other:?}"),
    };
    assert!(m.contains("no relocations"), "{m}");
    assert!(!m.contains("not free"), "{m}");
    assert!(m.contains(&declared_hex), "{m}");
    let (mapped_hex, delta_word, msg_declared) = no_reloc_numbers(&m);
    let (sign, delta_hex) = delta_word.split_at(1);
    assert!(matches!(sign, "+" | "-"), "{m}");
    assert!(delta_hex.starts_with("0x"), "{m}");
    assert_eq!(msg_declared, declared_hex.as_str(), "{m}");
    assert_ne!(delta_hex, "0x0", "{m}");
    assert_ne!(delta_hex, declared_hex.as_str(), "{m}");
    assert_ne!(delta_hex, mapped_hex, "{m}");
}

mod interpreter {
    use super::*;
    use crate::x86::{Cpu, Stop, EAX, ECX, ESP};

    struct NoHost;
    impl Bridge for NoHost {
        fn at(&mut self, _: &mut Engine, _: &mut Cpu, _: u32) -> Option<Result<(), Stop>> {
            None
        }
    }

    fn run(code: &[u8], setup: impl FnOnce(&mut Cpu)) -> (Cpu, Result<(), Stop>) {
        let mut e = Engine::new();
        let at = e.mem.alloc(0x2000);
        e.mem.write(at, code);
        let mut cpu = Cpu::default();
        cpu.r[ESP] = at + 0x1ff0;
        cpu.eip = at;
        setup(&mut cpu);
        let end = at + code.len() as u32;
        let r = cpu.run(&mut e, &mut NoHost, end, 1000);
        (cpu, r)
    }

    #[test]
    fn arithmetic_sets_the_flags_the_branches_read() {
        // mov eax,5; sub eax,7; jb +3 (taken: borrow); mov ecx,1; (skipped) ; mov ecx,2
        let code = [
            0xb8, 5, 0, 0, 0, 0x83, 0xe8, 7, 0x72, 5, 0xb9, 1, 0, 0, 0, 0xb9, 2, 0, 0, 0,
        ];
        let (c, r) = run(&code, |_| {});
        assert!(r.is_ok());
        assert_eq!(c.r[EAX], 0xffff_fffe);
        assert_eq!(c.r[ECX], 2);
    }

    #[test]
    fn a_loop_counts_down_and_leaves_the_stack_as_it_found_it() {
        // mov ecx,10; xor eax,eax; L: add eax,ecx; dec ecx; jnz L ; push eax; pop edx
        let code = [
            0xb9, 10, 0, 0, 0, 0x31, 0xc0, 0x01, 0xc8, 0x49, 0x75, 0xfb, 0x50, 0x5a,
        ];
        let (c, r) = run(&code, |_| {});
        assert!(r.is_ok());
        assert_eq!(c.r[EAX], 55);
        assert_eq!(c.r[2], 55);
    }

    #[test]
    fn multiply_and_divide() {
        // mov eax,100000; mov ecx,100000; mul ecx; mov ecx,7; div ecx   (edx:eax = 1e10)
        let code = [
            0xb8, 0xa0, 0x86, 1, 0, 0xb9, 0xa0, 0x86, 1, 0, 0xf7, 0xe1, 0xb9, 7, 0, 0, 0, 0xf7,
            0xf1,
        ];
        let (c, r) = run(&code, |_| {});
        assert!(r.is_ok());
        let n: u64 = 10_000_000_000;
        assert_eq!(c.r[EAX], (n / 7) as u32);
        assert_eq!(c.r[2], (n % 7) as u32);
    }

    #[test]
    fn an_instruction_not_built_names_its_address_and_bytes() {
        // pshufb mm0, mm0: SSSE3 is not built.
        let (_, r) = run(&[0x0f, 0x38, 0x00, 0xc0], |_| {});
        assert!(
            matches!(
                r,
                Err(Stop::BadOpcode {
                    bytes: [0x0f, 0x38, 0x00, 0xc0],
                    ..
                })
            ),
            "{r:?}"
        );
    }

    #[test]
    fn an_unmapped_read_is_a_fault_not_a_panic() {
        // mov eax,[0x00000010]
        let (_, r) = run(&[0xa1, 0x10, 0, 0, 0], |_| {});
        assert!(
            matches!(
                r,
                Err(Stop::FaultAt {
                    addr: 0x10,
                    write: false,
                    ..
                })
            ),
            "{r:?}"
        );
    }

    use crate::x86::{EBX, EDI, EDX, ESI};

    #[test]
    fn shifts_and_rotates() {
        // mov eax,0x80000001; shl eax,1 | shr eax,1 | (mov ebx,0x80000000) sar ebx,4 | rol/ror ecx
        let code = [
            0xb8, 1, 0, 0, 0x80, 0xd1, 0xe0, 0xc1, 0xe8, 1, 0xbb, 0, 0, 0, 0x80, 0xc1, 0xfb, 4,
            0xb9, 1, 0, 0, 0x80, 0xd1, 0xc1, 0x89, 0xca, 0xd1, 0xca,
        ];
        let (c, r) = run(&code, |_| {});
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(c.r[EAX], 1);
        assert_eq!(c.r[EBX], 0xf800_0000);
        assert_eq!(c.r[ECX], 3);
        assert_eq!(c.r[EDX], 0x8000_0001);
    }

    #[test]
    fn zero_and_sign_extension_and_conditional_moves() {
        // mov eax,0xff80; movzx ecx,al; movsx edx,al; movzx ebx,ax; movsx esi,ax
        let code = [
            0xb8, 0x80, 0xff, 0, 0, 0x0f, 0xb6, 0xc8, 0x0f, 0xbe, 0xd0, 0x0f, 0xb7, 0xd8, 0x0f,
            0xbf, 0xf0,
        ];
        let (c, r) = run(&code, |_| {});
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(
            (c.r[ECX], c.r[EDX], c.r[EBX], c.r[ESI]),
            (0x80, 0xffff_ff80, 0xff80, 0xffff_ff80)
        );
        // xor eax,eax; xor ecx,ecx; test eax,eax; sete cl; mov edx,7; cmovne edx,ecx; cmove edx,ecx
        let code = [
            0x31, 0xc0, 0x31, 0xc9, 0x85, 0xc0, 0x0f, 0x94, 0xc1, 0xba, 7, 0, 0, 0, 0x0f, 0x45,
            0xd1, 0x89, 0xd3, 0x0f, 0x44, 0xd1,
        ];
        let (c, r) = run(&code, |_| {});
        assert!(r.is_ok(), "{r:?}");
        assert_eq!((c.r[ECX], c.r[EBX], c.r[EDX]), (1, 7, 1));
    }

    #[test]
    fn byte_swap_negate_not_and_address_arithmetic() {
        // mov eax,0x12345678; bswap eax; mov ebx,eax
        let (c, r) = run(&[0xb8, 0x78, 0x56, 0x34, 0x12, 0x0f, 0xc8], |_| {});
        assert!(r.is_ok());
        assert_eq!(c.r[EAX], 0x7856_3412);
        // mov eax,5; neg eax; not eax; cdq; inc eax; dec eax; lea eax,[eax+eax*2]; xchg eax,ecx
        let code = [
            0xb8, 5, 0, 0, 0, 0xf7, 0xd8, 0xf7, 0xd0, 0x99, 0x40, 0x48, 0x8d, 0x04, 0x40, 0x91,
        ];
        let (c, r) = run(&code, |_| {});
        assert!(r.is_ok(), "{r:?}");
        assert_eq!((c.r[ECX], c.r[EDX]), (12, 0));
    }

    #[test]
    fn signed_multiply_and_divide() {
        // mov eax,-1; mov ecx,2; imul eax,ecx; imul eax,eax,3
        let code = [
            0xb8, 0xff, 0xff, 0xff, 0xff, 0xb9, 2, 0, 0, 0, 0x0f, 0xaf, 0xc1, 0x6b, 0xc0, 3,
        ];
        let (c, r) = run(&code, |_| {});
        assert!(r.is_ok());
        assert_eq!(c.r[EAX], 0xffff_fffa);
        // mov eax,-12; cdq; mov ecx,5; idiv ecx
        let code = [
            0xb8, 0xf4, 0xff, 0xff, 0xff, 0x99, 0xb9, 5, 0, 0, 0, 0xf7, 0xf9,
        ];
        let (c, r) = run(&code, |_| {});
        assert!(r.is_ok());
        assert_eq!((c.r[EAX], c.r[EDX]), (0xffff_fffe, 0xffff_fffe));
        // div by zero: xor ecx,ecx; div ecx
        let (_, r) = run(&[0x31, 0xc9, 0xf7, 0xf1], |_| {});
        assert!(matches!(r, Err(Stop::Divide { .. })), "{r:?}");
    }

    #[test]
    fn string_moves_and_fills_with_a_repeat_prefix() {
        // mov esi,edi; mov ecx,4; mov eax,0xaa; rep stosd; lea edi,[esp-0x300]; mov ecx,4; rep movsd;
        // mov eax,[edi-4]
        let code = [
            0x89, 0xfe, 0xb9, 4, 0, 0, 0, 0xb8, 0xaa, 0, 0, 0, 0xf3, 0xab, 0x8d, 0xbc, 0x24, 0,
            0xfd, 0xff, 0xff, 0xb9, 4, 0, 0, 0, 0xf3, 0xa5, 0x8b, 0x47, 0xfc,
        ];
        let (c, r) = run(&code, |c| c.r[EDI] = c.r[ESP] - 0x400);
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(c.r[EAX], 0xaa);
        assert_eq!(c.r[ECX], 0);
        assert_eq!(c.r[ESI], c.r[ESP] - 0x400 + 16);
        assert_eq!(c.r[EDI], c.r[ESP] - 0x300 + 16);
    }

    #[test]
    fn a_call_returns_and_an_indirect_call_goes_through_a_register() {
        // call L; jmp end; L: mov eax,42; ret
        let code = [0xe8, 2, 0, 0, 0, 0xeb, 6, 0xb8, 42, 0, 0, 0, 0xc3];
        let (c, r) = run(&code, |_| {});
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(c.r[EAX], 42);
        assert_eq!(c.r[ESP] & 0xf, 0);
    }

    #[test]
    fn a_loop_that_never_ends_stops_on_the_budget() {
        let (_, r) = run(&[0xeb, 0xfe, 0x90], |_| {});
        assert_eq!(r, Err(Stop::Budget));
    }

    #[test]
    fn every_stop_says_what_it_wanted() {
        for (stop, word) in [
            (
                Stop::Fault {
                    addr: 1,
                    write: true,
                },
                "write",
            ),
            (
                Stop::FaultAt {
                    addr: 1,
                    write: false,
                    eip: 2,
                },
                "at 0x00000002",
            ),
            (
                Stop::BadOpcode {
                    eip: 1,
                    bytes: [1, 2, 3, 4],
                },
                "not built",
            ),
            (Stop::Budget, "budget"),
            (Stop::Missing("x".into()), "wanted x"),
            (Stop::Exit, "end"),
            (Stop::Divide { eip: 9 }, "divide"),
            (Stop::Misaligned { addr: 8, eip: 9 }, "not aligned"),
            (
                Stop::HostFault {
                    func: "memcpy".into(),
                    addr: 3,
                    write: true,
                },
                "memcpy was given",
            ),
        ] {
            assert!(stop.to_string().contains(word), "{stop}");
        }
    }
}

/// `IsProcessorFeaturePresent` answers as `cpuid` does: MMX, SSE, SSE2 and SSE3 there, 3DNow not.
#[test]
fn processor_features_follow_cpuid() {
    let mut e = engine();
    for (feature, there) in [(2, 1), (3, 1), (6, 1), (8, 1), (10, 1), (13, 1), (23, 0)] {
        assert_eq!(
            k32_feature(&mut e, &[feature]),
            Ok(there),
            "feature {feature}"
        );
    }
}

/// What the static C runtime's start-up calls first (#1335): `GetStartupInfoW` fills a
/// `STARTUPINFOW` with its size and no handles, `InitializeCriticalSectionEx` succeeds,
/// `GetModuleFileNameW` gives the A form's path in UTF-16 with the same short-buffer rule,
/// `InterlockedFlushSList` empties the list and answers its first entry.
#[test]
fn the_c_runtimes_start_up_calls() {
    let mut e = Engine::new();
    let info = e.mem.alloc(0x44);
    e.mem.write(info, &[0xaa; 0x44]);
    assert_eq!(winapi_call(&mut e, "GetStartupInfoW", &[info]), 0);
    assert_eq!(e.mem.u32(info), 0x44);
    assert!(e.mem.bytes(info + 4, 0x40).iter().all(|&b| b == 0));
    assert_eq!(
        winapi_call(&mut e, "InitializeCriticalSectionEx", &[info, 4000, 0]),
        1
    );
    // GetModuleHandleExW with no name: the game's module
    let m = e.mem.alloc(4);
    assert_eq!(winapi_call(&mut e, "GetModuleHandleExW", &[0, 0, m]), 1);
    assert_eq!(e.mem.u32(m), 0x0040_0000);
    assert_eq!(winapi_call(&mut e, "GetModuleHandleExW", &[0, 0, 0]), 1);
    let a = e.mem.alloc(128);
    let w = e.mem.alloc(256);
    let n = winapi_call(&mut e, "GetModuleFileNameA", &[0, a, 128]);
    assert_eq!(winapi_call(&mut e, "GetModuleFileNameW", &[0, w, 128]), n);
    let wide: Vec<u8> = (0..n).map(|i| e.mem.u16(w + 2 * i) as u8).collect();
    assert_eq!(wide, e.mem.cstr(a));
    assert_eq!(e.mem.u16(w + 2 * n), 0);
    assert_eq!(winapi_call(&mut e, "GetModuleFileNameW", &[0, w, 4]), 4);
    assert_eq!(e.mem.u16(w + 6), 0);
    assert_eq!(winapi_call(&mut e, "GetModuleFileNameW", &[0, w, 0]), 0);
    let head = e.mem.alloc(8);
    e.mem.set_u32(head, 0x1234_5670);
    e.mem.set_u32(head + 4, 3);
    assert_eq!(
        winapi_call(&mut e, "InterlockedFlushSList", &[head]),
        0x1234_5670
    );
    assert_eq!((e.mem.u32(head), e.mem.u32(head + 4)), (0, 0));
}

/// The C runtime's next imports (#1335): an event set, waited on and reset; the code page as a
/// single-byte one; the C1 classes of a few characters; lower and upper case mapping, the
/// length asked for and a buffer too short.
#[test]
fn events_code_pages_and_character_maps() {
    let mut e = Engine::new();
    let ev = winapi_call(&mut e, "CreateEventW", &[0, 0, 0, 0]);
    assert_ne!(ev, 0);
    assert_eq!(winapi_call(&mut e, "WaitForSingleObject", &[ev, 0]), 0x102);
    assert!(winapi::lookup("kernel32.dll", "WaitForSingleObject")
        .unwrap()
        .0(&mut e, &[ev, u32::MAX])
    .is_err());
    assert_eq!(winapi_call(&mut e, "SetEvent", &[ev]), 1);
    assert_eq!(
        winapi_call(&mut e, "WaitForSingleObject", &[ev, u32::MAX]),
        0
    );
    // auto-reset: the wait took the signal
    assert_eq!(winapi_call(&mut e, "WaitForSingleObject", &[ev, 0]), 0x102);
    let manual = winapi_call(&mut e, "CreateEventW", &[0, 1, 1, 0]);
    assert_eq!(winapi_call(&mut e, "WaitForSingleObject", &[manual, 0]), 0);
    assert_eq!(winapi_call(&mut e, "WaitForSingleObject", &[manual, 0]), 0);
    assert_eq!(winapi_call(&mut e, "ResetEvent", &[manual]), 1);
    assert_eq!(
        winapi_call(&mut e, "WaitForSingleObject", &[manual, 0]),
        0x102
    );
    assert_eq!(winapi_call(&mut e, "CloseHandle", &[manual]), 1);
    assert_eq!(winapi_call(&mut e, "SetEvent", &[manual]), 0);

    let info = e.mem.alloc(18);
    assert_eq!(winapi_call(&mut e, "GetCPInfo", &[1252, info]), 1);
    assert_eq!(e.mem.u32(info), 1);
    assert_eq!(e.mem.u8(info + 4), b'?');
    assert!(e.mem.bytes(info + 6, 12).iter().all(|&b| b == 0));

    let text = e.mem.alloc(32);
    for (i, c) in "aZ5 \t!\u{e9}".encode_utf16().chain([0]).enumerate() {
        e.mem.set_u16(text + 2 * i as u32, c);
    }
    let types = e.mem.alloc(32);
    assert_eq!(
        winapi_call(&mut e, "GetStringTypeW", &[1, text, u32::MAX, types]),
        1
    );
    let t: Vec<u16> = (0..8).map(|i| e.mem.u16(types + 2 * i)).collect();
    assert_eq!(t, [0x382, 0x301, 0x284, 0x248, 0x268, 0x210, 0x302, 0x220]);

    let out = e.mem.alloc(32);
    assert_eq!(
        winapi_call(&mut e, "LCMapStringEx", &[0, 0x200, text, 3, 0, 0, 0, 0, 0]),
        3
    );
    assert_eq!(
        winapi_call(
            &mut e,
            "LCMapStringEx",
            &[0, 0x200, text, 3, out, 16, 0, 0, 0]
        ),
        3
    );
    let up: Vec<u16> = (0..3).map(|i| e.mem.u16(out + 2 * i)).collect();
    assert_eq!(up, "AZ5".encode_utf16().collect::<Vec<_>>());
    assert_eq!(
        winapi_call(
            &mut e,
            "LCMapStringEx",
            &[0, 0x100, text, u32::MAX, out, 16, 0, 0, 0]
        ),
        8
    );
    let low: Vec<u16> = (0..8).map(|i| e.mem.u16(out + 2 * i)).collect();
    assert_eq!(low, "az5 \t!\u{e9}\0".encode_utf16().collect::<Vec<_>>());
    assert_eq!(
        winapi_call(
            &mut e,
            "LCMapStringEx",
            &[0, 0x100, text, 3, out, 2, 0, 0, 0]
        ),
        0
    );
    assert_eq!(winapi_call(&mut e, "GetLastError", &[]), 122);
}

/// The rest of the static C runtime's start-up imports (#1335): the console handles and their
/// type, fibre slots as thread slots, the code pages, the command line and an empty environment
/// kept once, the timer's frequency, and a wide file name opened as the narrow one.
#[test]
fn the_c_runtimes_console_fibre_and_locale_imports() {
    let mut e = Engine::new();
    let out = winapi_call(&mut e, "GetStdHandle", &[(-11i32) as u32]);
    assert_eq!(out, 7);
    assert_eq!(winapi_call(&mut e, "GetStdHandle", &[(-10i32) as u32]), 3);
    assert_eq!(winapi_call(&mut e, "GetStdHandle", &[(-12i32) as u32]), 11);
    assert_eq!(winapi_call(&mut e, "GetStdHandle", &[5]), u32::MAX);
    assert_eq!(winapi_call(&mut e, "GetFileType", &[out]), 2);
    assert_eq!(winapi_call(&mut e, "GetFileType", &[0x5000_0000]), 0);
    let mode = e.mem.alloc(4);
    assert_eq!(winapi_call(&mut e, "GetConsoleMode", &[out, mode]), 0);
    let n = e.mem.alloc(4);
    assert_eq!(
        winapi_call(&mut e, "WriteConsoleW", &[out, mode, 3, n, 0]),
        1
    );
    assert_eq!(e.mem.u32(n), 3);
    let slot = winapi_call(&mut e, "FlsAlloc", &[0]);
    assert_eq!(winapi_call(&mut e, "FlsSetValue", &[slot, 0x1234]), 1);
    assert_eq!(winapi_call(&mut e, "FlsGetValue", &[slot]), 0x1234);
    assert_eq!(winapi_call(&mut e, "FlsFree", &[slot]), 1);
    assert_eq!(winapi_call(&mut e, "GetACP", &[]), 1252);
    assert_eq!(winapi_call(&mut e, "GetConsoleOutputCP", &[]), 1252);
    assert_eq!(winapi_call(&mut e, "GetOEMCP", &[]), 437);
    assert_eq!(winapi_call(&mut e, "GetUserDefaultLCID", &[]), 0x409);
    let a = winapi_call(&mut e, "GetCommandLineA", &[]);
    assert_eq!(e.mem.cstr(a), b"\"FalloutNV.exe\"");
    assert_eq!(winapi_call(&mut e, "GetCommandLineA", &[]), a);
    let w = winapi_call(&mut e, "GetCommandLineW", &[]);
    assert_eq!(
        (e.mem.u16(w), e.mem.u16(w + 2)),
        (u16::from(b'"'), u16::from(b'F'))
    );
    let env = winapi_call(&mut e, "GetEnvironmentStringsW", &[]);
    assert_eq!(e.mem.u32(env), 0);
    let f = e.mem.alloc(8);
    assert_eq!(winapi_call(&mut e, "QueryPerformanceFrequency", &[f]), 1);
    assert_eq!(e.mem.u64(f), 1_000_000_000);
    let tz = e.mem.alloc(172);
    e.mem.write(tz, &[0xaa; 172]);
    assert_eq!(winapi_call(&mut e, "GetTimeZoneInformation", &[tz]), 0);
    assert!(e.mem.bytes(tz, 172).iter().all(|&b| b == 0));
    let text = e.mem.alloc(8);
    for (i, c) in "aB".encode_utf16().enumerate() {
        e.mem.set_u16(text + 2 * i as u32, c);
    }
    let low = e.mem.alloc(8);
    assert_eq!(
        winapi_call(&mut e, "LCMapStringW", &[0x409, 0x100, text, 2, low, 4]),
        2
    );
    assert_eq!(e.mem.u16(low + 2), u16::from(b'b'));
    let ev = winapi_call(&mut e, "CreateEventW", &[0, 1, 1, 0]);
    assert_eq!(winapi_call(&mut e, "WaitForSingleObjectEx", &[ev, 0, 0]), 0);
    // a wide name opened for writing, then found by the narrow name's handle table
    let name = e.mem.alloc(32);
    for (i, c) in "Data\\w.log".encode_utf16().chain([0]).enumerate() {
        e.mem.set_u16(name + 2 * i as u32, c);
    }
    let h = winapi_call(&mut e, "CreateFileW", &[name, 0x4000_0000, 1, 0, 2, 0, 0]);
    assert_ne!(h, u32::MAX);
    assert_eq!(winapi_call(&mut e, "GetFileType", &[h]), 1);
}

/// A game virtual call whose slot a plugin filled with its own function (#1361) runs that
/// function in the interpreter as a `thiscall` (`this` in `ecx`, the rest on the stack), instead
/// of stopping as an untranslated game function; a plugin that fails there is reported and the
/// call answers 0; an address in no plugin image still stops as before. (A call from another game
/// thread: `off_main_tests`.)
#[test]
fn a_game_virtual_call_into_a_plugin_function_runs_it() {
    let mut e = engine();
    set_enabled(&mut e, true);
    let code = [
        0xb8, 1, 0, 0, 0, 0xc2, 12, 0, // DllMain: mov eax,1; ret 12
        0x89, 0xc8, 0x03, 0x44, 0x24, 0x04, 0xc2, 4,
        0, // +8: mov eax,ecx; add eax,[esp+4]; ret 4
        0x0f, 0x0b, // +17: ud2
    ];
    let i = load(&mut e, "knvse.dll", &dll::build_with_entry(&code)).expect("loads");
    let base = plugins_loaded(&mut e)[i].base;
    let func = base + 0x1000 + dll::ENTRY + 8;
    let broken = base + 0x1000 + dll::ENTRY + 17;
    // A game object whose vtable (in the game's data) has the plugin's function in slot 0xa4.
    let vtable = e.mem.alloc(0x100);
    e.mem.set_u32(vtable + 0xa4, func);
    e.mem.set_u32(vtable + 0xa8, broken);
    let object = e.mem.alloc(0x20);
    e.mem.set_u32(object, vtable);
    assert_eq!(e.vcall(object, 0xa4, &[5]).eax, object + 5);
    assert_eq!(e.vcall(object, 0xa8, &[5]).eax, 0);
    assert!(plugins_loaded(&mut e)[i].failed.is_some());
    assert!(
        reports(&mut e)
            .iter()
            .any(|l| l.starts_with("knvse.dll: the game's call into") && l.contains("not built")),
        "{:?}",
        reports(&mut e)
    );
    let stop = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        e.call(0x0012_3450, &[]);
    }));
    let why = stop.expect_err("stops");
    let text = why.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(text.contains("not translated yet"), "{text}");
}

/// A plugin that fails gives the game's tables back (#1385). kNVSE.dll writes its own functions
/// into game vtables; when it then fails (a game function its hook wants has no row), every call
/// into it answers 0, also the slot the loading screen's thread calls to stop its model's
/// sequence, which so never stops and the thread never pauses for main. So the words a plugin
/// pointed at its own code are remembered with what they held, and when the plugin is marked
/// failed they hold the game's function again: the game goes on as without the DLL there.
#[test]
fn a_failed_plugin_gives_the_games_table_words_back() {
    /// A vtable slot in the game's data, and the game's function it holds.
    const SLOT: u32 = 0x0118_f0a4;
    const GAME_F: u32 = 0x0050_1230;
    let mut e = engine();
    set_enabled(&mut e, true);
    e.register_double(GAME_F, |_, a| Ret {
        eax: 70 + a[1],
        ..Ret::default()
    });
    e.mem.set_u32(SLOT, GAME_F);
    let mut code = vec![
        0xb8, 1, 0, 0, 0, 0xc2, 12, 0, // DllMain: mov eax,1; ret 12
        0x0f, 0x0b, // +8, the hook: ud2 (it fails when the game calls it)
        // +10, the install: call next; pop eax; sub eax, 7 (the hook); mov [SLOT], eax; ret
        0xe8, 0, 0, 0, 0, 0x58, 0x83, 0xe8, 7, 0x89, 0x05,
    ];
    code.extend_from_slice(&SLOT.to_le_bytes());
    code.push(0xc3);
    // +26, a quiet method: mov eax, 9; ret
    code.extend_from_slice(&[0xb8, 9, 0, 0, 0, 0xc3]);
    let i = load(&mut e, "knvse.dll", &dll::build_with_entry(&code)).expect("loads");
    let entry = plugins_loaded(&mut e)[i].base + 0x1000 + dll::ENTRY;
    let (hook, install, quiet) = (entry + 8, entry + 10, entry + 26);
    // The plugin's own table (not the game's): the test calls its functions through it.
    let own = e.mem.alloc(0x10);
    e.mem.set_u32(own, install);
    e.mem.set_u32(own + 4, quiet);
    let helper = e.mem.alloc(0x10);
    e.mem.set_u32(helper, own);
    e.vcall(helper, 0, &[]);
    assert_eq!(e.mem.u32(SLOT), hook, "the plugin hooked the slot");
    let vtable = SLOT - 0xa4;
    let object = e.mem.alloc(0x20);
    e.mem.set_u32(object, vtable);
    // The game's call reaches the hook, which fails: this call answers 0, the plugin is failed.
    assert_eq!(e.vcall(object, 0xa4, &[5]).eax, 0);
    assert!(plugins_loaded(&mut e)[i].failed.is_some());
    assert_eq!(
        e.mem.u32(SLOT),
        GAME_F,
        "the slot holds the game's function again"
    );
    assert_eq!(
        e.vcall(object, 0xa4, &[5]).eax,
        75,
        "and the game's function runs"
    );
    let lines = reports(&mut e);
    assert!(
        lines.iter().any(|l| l
            == "knvse.dll: 1 word(s) of the game's tables it had pointed at its own code hold \
                the game's again (the game goes on there as without the DLL)"),
        "{lines:?}"
    );
    // A word outside the game's image is not the host's to put back, and a failed plugin's
    // other functions still answer 0.
    assert_eq!(e.mem.u32(own + 4), quiet);
    assert_eq!(e.vcall(helper, 4, &[]).eax, 0);
}

/// A slot the plugin (or another) changed again after its hook is left as it is, and a plugin
/// that does not fail keeps its hooks.
#[test]
fn only_a_failed_plugins_own_live_hooks_are_put_back() {
    let mut shadow = crate::patches::Shadow::default();
    shadow.mapped.push((0x2000_0000, 0x1_0000));
    shadow.who = 3;
    // A write of a plugin address into the game's image is a hook; the first old value is kept.
    shadow.note_word(0x0101_0000, 0x0050_0000, 0x2000_1000);
    shadow.note_word(0x0101_0000, 0x2000_1000, 0x2000_2000);
    // Not hooks: a plain value, and a word outside the game's image.
    shadow.note_word(0x0101_0004, 0x0050_0000, 7);
    shadow.note_word(0x0300_0000, 0x0050_0000, 0x2000_1000);
    shadow.who = 4;
    shadow.note_word(0x0101_0008, 0x0050_0010, 0x2000_3000);
    assert_eq!(
        shadow.take_hooks(3),
        vec![(0x0101_0000, 0x0050_0000, 0x2000_2000)],
        "(slot, the game's word, the plugin's last word)"
    );
    assert!(shadow.take_hooks(3).is_empty(), "taken once");
    assert_eq!(shadow.take_hooks(4).len(), 1, "the other plugin's stay");
}

thread_local! {
    static FAILED: std::cell::RefCell<Vec<(String, String)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn note_failed(_: &mut Engine, file: &str, why: &str) {
    FAILED.with(|f| f.borrow_mut().push((file.to_string(), why.to_string())));
}

/// nv-rs#1393: a plugin that loads and stops later (in a frame, a message, a command) was still
/// `loaded: true` with the verdict `loads` or `serves commands`, and only the error stream said
/// it had failed. The embedder is told once, and the record says "failed after load" and where.
#[test]
fn a_plugin_that_fails_after_its_load_is_told_and_its_verdict_says_so() {
    FAILED.with(|f| f.borrow_mut().clear());
    let mut e = engine();
    set_enabled(&mut e, true);
    set_failed_hook(&mut e, Some(note_failed));
    set_budget(&mut e, 100_000);
    load(&mut e, "test.dll", &build(None, true)).expect("loads");
    let files = ["test.dll".to_string()];
    let before = verdicts::verdicts(&mut e, &files);
    assert_eq!(before[0].verdict, "serves commands");
    assert!(!before[0].observed.failed_after_load);
    assert!(verdicts::to_json(&before).contains("\"failed_after_load\": false"));
    assert!(FAILED.with(|f| f.borrow().is_empty()));

    let (ok, _) = run_command(&mut e, dll::OPCODE_BASE);
    assert_eq!(ok, 0);
    let told = FAILED.with(|f| f.borrow().clone());
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].0, "test.dll");
    assert!(told[0].1.contains("budget"), "{told:?}");

    let after = verdicts::verdicts(&mut e, &files);
    let v = &after[0];
    assert!(v.observed.loaded && v.observed.failed_after_load);
    assert_eq!(v.verdict, "not working");
    assert!(
        v.reason.contains("failed after load") && v.reason.contains("budget"),
        "{}",
        v.reason
    );
    let json = verdicts::to_json(&after);
    assert!(json.contains("\"failed_after_load\": true"), "{json}");
}

/// A plugin that stops in its load is "not loaded" as before: no "failed after load".
#[test]
fn a_plugin_that_fails_in_its_load_is_not_a_failure_after_load() {
    FAILED.with(|f| f.borrow_mut().clear());
    let mut e = engine();
    set_enabled(&mut e, true);
    set_failed_hook(&mut e, Some(note_failed));
    let r = load(
        &mut e,
        "test.dll",
        &build_from_test(("MSVCP140.dll", "?answer@@YAHXZ")),
    );
    assert!(r.is_err(), "{r:?}");
    assert!(FAILED.with(|f| f.borrow().is_empty()));
    let v = verdicts::verdicts(&mut e, &["test.dll".to_string()]);
    assert!(!v[0].observed.failed_after_load);
    assert!(
        !v[0].reason.contains("failed after load"),
        "{}",
        v[0].reason
    );
}
