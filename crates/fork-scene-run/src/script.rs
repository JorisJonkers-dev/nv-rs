// SPDX-License-Identifier: GPL-3.0-only
//! The script lines a place runs once it is ready (`script` in the place file, docs/fork/SCENE.md "Script lines"):
//! each line run as the console runs a typed line (xNVSE's `Script::RunScriptLine`,
//! [`nvse::compile_script::run_script_line`]: a temporary script the game compiles and runs on the console's
//! compiler) with the place's reference or the player as the calling reference, and every console print made while
//! the lines run written to the run's log. Fork tooling for checks in the game (nv-rs#1329): nothing here runs in a
//! start without a place file that asks for it.
//!
//! Whether a line ran is not the answer of `Script::CompileAndRun` (`005ac400`): the game's function has none (it
//! returns with whatever its scope guard's close left in `eax`, the thread's previous scope word, nv-rs#1353), so
//! xNVSE's `bool` and [`nvse::compile_script::run_script_line`] say nothing about the line. The verdict is what
//! `005ac400` itself tests before it runs the script: the answer of `ScriptCompiler::CompilePartialScript`
//! (`005aedb0`) and the script's compiled `dataSize`, read by a tap on the compile while the lines run.

use engine_core::prelude::*;
use std::sync::Mutex;

/// `ConsoleManager::Print` (`0071d0a0`, `thiscall`: the console, a format, a `va_list`): every console print, from
/// `PrintC`, the compiler's messages and the game's own lines.
pub(crate) const CONSOLE_PRINT: u32 = 0x0071_d0a0;
/// The C runtime's `_vsnprintf` (`00ecddf1`, `cdecl`: buffer, count, format, `va_list`).
const VSNPRINTF: u32 = 0x00ec_ddf1;
/// The longest console line kept (the console's own lines are shorter).
const TEXT_MAX: u32 = 1024;
/// `ScriptCompiler::CompilePartialScript` (`005aedb0`, `thiscall`: the compiler, the script, the reference, the
/// mode, 0), the compile `Script::CompileAndRun` (`005ac400`) runs before it runs the script.
pub(crate) const COMPILE_PARTIAL_SCRIPT: u32 = 0x005a_edb0;
/// `Script::m_header.dataSize` (`Script` + 0x18 + 8): the compiled data's size, which `005ac400` tests (`[ecx+20h]`)
/// with the compile's answer before it runs the script.
const SCRIPT_DATA_SIZE: u32 = 0x20;
/// The verdicts of a line in the log.
const RAN: &str = "ran";
const NOT_COMPILED: &str = "did not run: it did not compile (the console lines below say why)";
/// [`NOT_COMPILED`] when the compiler printed nothing: no console line follows to say why (nv-rs#1365).
const NOT_COMPILED_SILENT: &str =
    "did not run: it did not compile (the compiler printed no reason)";
const NO_CONSOLE: &str = "did not run: there is no console yet";
const NOT_KNOWN: &str =
    "handed to the game (whether it compiled is not logged: the compile is wrapped here)";

/// What the taps pass the print and the compile on to, the lines printed while they are in, and per compile whether
/// it gave a script to run.
struct Tap {
    next: Option<AbiFn>,
    printed: Vec<String>,
    next_compile: Option<AbiFn>,
    compiled: Vec<bool>,
}

/// One for the process: the taps are registered for every thread's engine, and a print from any of them while the
/// lines run is kept.
static TAP: Mutex<Tap> = Mutex::new(Tap {
    next: None,
    printed: Vec::new(),
    next_compile: None,
    compiled: Vec::new(),
});

fn tap_state() -> std::sync::MutexGuard<'static, Tap> {
    TAP.lock().unwrap_or_else(|p| p.into_inner())
}

/// Held for the whole of one [`run_lines`]: the taps' state is one for the process, so two runs at once (two
/// engines, as the tests make) would take each other's verdicts and prints.
static RUNNING: Mutex<()> = Mutex::new(());

/// The console print with the line kept: formatted as the console formats it, then handed to what was registered
/// before.
fn tap(e: &mut Engine, a: &[u32]) -> Ret {
    let (format, list) = (
        a.get(1).copied().unwrap_or(0),
        a.get(2).copied().unwrap_or(0),
    );
    if format != 0 {
        let text = e.with_stack(TEXT_MAX, |e, buf| {
            e.mem.set_u8(buf.addr(), 0);
            e.call(VSNPRINTF, &args![buf.addr(), TEXT_MAX - 1, format, list]);
            e.mem.set_u8(buf.addr() + TEXT_MAX - 1, 0);
            String::from_utf8_lossy(&e.mem.cstr(buf.addr())).into_owned()
        });
        tap_state().printed.push(text);
    }
    let next = tap_state().next;
    match next {
        Some(f) => f(e, a),
        None => Ret::default(),
    }
}

/// The compile with its verdict kept: handed to what was registered before, then "gave a script to run" as
/// `005ac400` decides it (the answer, and compiled data in the script).
fn compile_tap(e: &mut Engine, a: &[u32]) -> Ret {
    let next = tap_state().next_compile;
    let Some(f) = next else {
        return Ret::default();
    };
    let answer = f(e, a);
    let script = a.get(1).copied().unwrap_or(0);
    let runs = answer.bool() && script != 0 && e.mem.u32(script + SCRIPT_DATA_SIZE) != 0;
    tap_state().compiled.push(runs);
    answer
}

/// Runs `lines` on `object` (0: the console's own, the player's selection), each line as the console runs it. The
/// log lines: per line whether it ran (its compile gave a script, which `005ac400` then runs), did not compile, or
/// was not handed to the compiler (no console yet), then each console line it printed (`console: ...`). The console
/// print and the compile are tapped only while the lines run; what was registered there is put back after.
pub fn run_lines(e: &mut Engine, lines: &[String], object: u32) -> Vec<String> {
    let _turn = RUNNING.lock().unwrap_or_else(|p| p.into_inner());
    let mut out = Vec::new();
    let next_compile = engine_core::real_threads::registered_behind_lock(e, COMPILE_PARTIAL_SCRIPT);
    let compile_tapped = next_compile.is_some() && e.wraps_at(COMPILE_PARTIAL_SCRIPT).is_empty();
    if compile_tapped {
        let mut t = tap_state();
        t.next_compile = next_compile;
        t.compiled.clear();
        drop(t);
        e.register(COMPILE_PARTIAL_SCRIPT, compile_tap);
    }
    let next = engine_core::real_threads::registered_behind_lock(e, CONSOLE_PRINT);
    let tapped = next.is_some() && e.wraps_at(CONSOLE_PRINT).is_empty();
    if tapped {
        let mut t = tap_state();
        t.next = next;
        t.printed.clear();
        drop(t);
        e.register(CONSOLE_PRINT, tap);
    } else {
        out.push(
            "console output not logged: the console print has nothing plain registered to pass it on to".to_string(),
        );
    }
    for line in lines {
        // Its answer is not the verdict (the module's head); the compile tap is.
        let _ = nvse::compile_script::run_script_line(e, line.as_bytes(), object);
        let verdict = if compile_tapped {
            match std::mem::take(&mut tap_state().compiled).first() {
                Some(true) => RAN,
                Some(false) => NOT_COMPILED,
                None => NO_CONSOLE,
            }
        } else {
            NOT_KNOWN
        };
        let printed = if tapped {
            std::mem::take(&mut tap_state().printed)
        } else {
            Vec::new()
        };
        // Only a verdict that console lines follow says that they do.
        let verdict = if verdict == NOT_COMPILED && printed.is_empty() {
            NOT_COMPILED_SILENT
        } else {
            verdict
        };
        out.push(format!("script `{line}`: {verdict}"));
        if tapped {
            out.extend(
                printed
                    .into_iter()
                    .map(|p| format!("console: {}", p.trim_end())),
            );
        }
    }
    if let (true, Some(f)) = (tapped, next) {
        e.register(CONSOLE_PRINT, f);
        tap_state().next = None;
    }
    if let (true, Some(f)) = (compile_tapped, next_compile) {
        e.register(COMPILE_PARTIAL_SCRIPT, f);
        tap_state().next_compile = None;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// The addresses `Script::RunScriptLine` calls (`nvse::compile_script`): the console's singleton, the script's
    /// constructor, its temporary mark, its text, its run (the translated `005ac400`, not replaced here) and its
    /// destructor; and what `005ac400` calls: the reference's script variables and `Script::Execute` (`005ac1e0`).
    const CONSOLE_MANAGER: u32 = 0x0071_b160;
    const SCRIPT_CONSTRUCTOR: u32 = 0x005a_a0f0;
    const MARK_AS_TEMPORARY: u32 = 0x0048_4490;
    const SCRIPT_SET_TEXT: u32 = 0x005a_be50;
    const SCRIPT_RUN: u32 = 0x005a_c400;
    const SCRIPT_DESTRUCTOR: u32 = 0x005a_a1a0;
    const REFERENCE_SCRIPT_VARIABLES: u32 = 0x0056_73e0;
    const SCRIPT_EXECUTE: u32 = 0x005a_c1e0;
    const CONSOLE: u32 = 0x0300_0000;
    const COMPILER: u32 = 0x0300_0040;
    const PLAYER: u32 = 0x0300_0100;
    const FORMAT: u32 = 0x0300_0200;
    /// Where the test keeps a script's text pointer (the game's `Script::text`; the doubles only need one place).
    const TEXT_AT: u32 = 0;

    thread_local! {
        /// Each line compiled (its text, its reference), each line executed, and each print that reached the
        /// console's own function.
        static COMPILES: RefCell<Vec<(String, u32)>> = const { RefCell::new(Vec::new()) };
        static EXECUTED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static SHOWN: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    }

    fn nothing(_: &mut Engine, _: &[u32]) -> Ret {
        Ret::default()
    }

    fn text_of(e: &Engine, script: u32) -> String {
        String::from_utf8_lossy(&e.mem.cstr(e.mem.u32(script + TEXT_AT))).into_owned()
    }

    /// A fresh script: no text, nothing compiled.
    fn construct(e: &mut Engine, a: &[u32]) -> Ret {
        e.mem.set_u32(a[0] + TEXT_AT, 0);
        e.mem.set_u32(a[0] + SCRIPT_DATA_SIZE, 0);
        Ret::default()
    }

    fn set_text(e: &mut Engine, a: &[u32]) -> Ret {
        e.mem.set_u32(a[0] + TEXT_AT, a[1]);
        Ret::default()
    }

    /// The compiler: a line starting with `Bad` does not compile; `Empty` compiles to no data; any other line
    /// compiles to 8 bytes.
    fn compile(e: &mut Engine, a: &[u32]) -> Ret {
        let text = text_of(e, a[1]);
        COMPILES.with(|c| c.borrow_mut().push((text.clone(), a[2])));
        let ok = !text.starts_with("Bad");
        if ok && !text.starts_with("Empty") {
            e.mem.set_u32(a[1] + SCRIPT_DATA_SIZE, 8);
        }
        Ret {
            eax: u32::from(ok),
            ..Ret::default()
        }
    }

    /// The run of a compiled line: "prints" when it starts with `PrintC`.
    fn execute(e: &mut Engine, a: &[u32]) -> Ret {
        let text = text_of(e, a[0]);
        EXECUTED.with(|r| r.borrow_mut().push(text.clone()));
        if text.starts_with("PrintC") {
            e.mem.write(FORMAT, b"weight %d\0");
            e.with_stack(4, |e, list| {
                e.mem.set_u32(list.addr(), 7);
                e.call(CONSOLE_PRINT, &args![CONSOLE, FORMAT, list.addr()]);
            });
        }
        Ret::default()
    }

    /// `_vsnprintf` for the one `%d` the test prints.
    fn vsnprintf(e: &mut Engine, a: &[u32]) -> Ret {
        let format = String::from_utf8_lossy(&e.mem.cstr(a[2])).into_owned();
        let text = format.replace("%d", &e.mem.u32(a[3]).to_string());
        e.mem.write(a[0], text.as_bytes());
        e.mem.set_u8(a[0] + text.len() as u32, 0);
        Ret::default()
    }

    fn console_shown(_: &mut Engine, a: &[u32]) -> Ret {
        SHOWN.with(|s| s.borrow_mut().push(a[1]));
        Ret::default()
    }

    fn engine() -> Engine {
        let mut e = Engine::new();
        assert!(
            e.is_registered(SCRIPT_RUN),
            "the translated Script::CompileAndRun runs the lines"
        );
        e.map(0x0300_0000, 0x1000);
        e.register(CONSOLE_MANAGER, |_, _| Ret {
            eax: CONSOLE,
            ..Ret::default()
        });
        e.mem.set_u32(CONSOLE, COMPILER);
        for at in [
            MARK_AS_TEMPORARY,
            SCRIPT_DESTRUCTOR,
            REFERENCE_SCRIPT_VARIABLES,
        ] {
            e.register(at, nothing);
        }
        e.register(SCRIPT_CONSTRUCTOR, construct);
        e.register(SCRIPT_SET_TEXT, set_text);
        e.register(COMPILE_PARTIAL_SCRIPT, compile);
        e.register(SCRIPT_EXECUTE, execute);
        e.register(VSNPRINTF, vsnprintf);
        e.register(CONSOLE_PRINT, console_shown);
        e
    }

    /// Each line runs on the reference given through the game's own `005ac400`, which answers nothing: a line that
    /// compiles is logged as run, one that does not (or compiles to nothing) as not compiled, whatever `005ac400`
    /// leaves in `eax` (nv-rs#1353); what a line prints is logged and still reaches the console; the console print and
    /// the compile are put back after.
    #[test]
    fn a_line_that_compiles_is_logged_as_run_and_one_that_does_not_is_not() {
        let mut e = engine();
        let lines = [
            "kNVSEReset".to_string(),
            "PrintC \"weight %g\" 7".to_string(),
            "Bad line".to_string(),
            "Empty line".to_string(),
        ];
        let log = run_lines(&mut e, &lines, PLAYER);
        assert_eq!(
            log,
            [
                "script `kNVSEReset`: ran",
                "script `PrintC \"weight %g\" 7`: ran",
                "console: weight 7",
                &format!("script `Bad line`: {NOT_COMPILED_SILENT}"),
                &format!("script `Empty line`: {NOT_COMPILED_SILENT}"),
            ]
        );
        assert_eq!(
            COMPILES.with(|c| c.take()),
            lines
                .iter()
                .map(|l| (l.clone(), PLAYER))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            EXECUTED.with(|r| r.take()),
            ["kNVSEReset", "PrintC \"weight %g\" 7"]
        );
        assert_eq!(SHOWN.with(|s| s.take()), [FORMAT]);
        // Put back: a print after the lines is not kept, the compile is the one registered before.
        e.call(CONSOLE_PRINT, &args![CONSOLE, FORMAT, 0u32]);
        assert_eq!(SHOWN.with(|s| s.take()), [FORMAT]);
        assert!(tap_state().printed.is_empty());
        assert!(engine_core::abi::same_fn(
            engine_core::real_threads::registered_behind_lock(&e, COMPILE_PARTIAL_SCRIPT).unwrap(),
            compile
        ));
    }

    /// With no console the line is not handed to the compiler, and the log says so.
    #[test]
    fn with_no_console_a_line_is_not_handed_to_the_compiler() {
        let mut e = engine();
        e.register(CONSOLE_MANAGER, |_, _| Ret::default());
        let log = run_lines(&mut e, &["kNVSEReset".to_string()], PLAYER);
        assert_eq!(log, [format!("script `kNVSEReset`: {NO_CONSOLE}")]);
        assert!(COMPILES.with(|c| c.take()).is_empty());
    }
}
