// SPDX-License-Identifier: GPL-3.0-only
//! The script lines a place runs once it is ready (`script` in the place file, docs/fork/SCENE.md "Script lines"):
//! each line run as the console runs a typed line (xNVSE's `Script::RunScriptLine`,
//! [`nvse::compile_script::run_script_line`]: a temporary script the game compiles and runs on the console's
//! compiler) with the place's reference or the player as the calling reference, and every console print made while
//! the lines run written to the run's log. Fork tooling for checks in the game (nv-rs#1329): nothing here runs in a
//! start without a place file that asks for it.

use engine_core::prelude::*;
use std::sync::Mutex;

/// `ConsoleManager::Print` (`0071d0a0`, `thiscall`: the console, a format, a `va_list`): every console print, from
/// `PrintC`, the compiler's messages and the game's own lines.
pub(crate) const CONSOLE_PRINT: u32 = 0x0071_d0a0;
/// The C runtime's `_vsnprintf` (`00ecddf1`, `cdecl`: buffer, count, format, `va_list`).
const VSNPRINTF: u32 = 0x00ec_ddf1;
/// The longest console line kept (the console's own lines are shorter).
const TEXT_MAX: u32 = 1024;

/// What the tap passes the print on to, and the lines printed while it is in.
struct Tap {
    next: Option<AbiFn>,
    printed: Vec<String>,
}

/// One for the process: the tap is registered for every thread's engine, and a print from any of them while the
/// lines run is kept.
static TAP: Mutex<Tap> = Mutex::new(Tap {
    next: None,
    printed: Vec::new(),
});

fn tap_state() -> std::sync::MutexGuard<'static, Tap> {
    TAP.lock().unwrap_or_else(|p| p.into_inner())
}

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

/// Runs `lines` on `object` (0: the console's own, the player's selection), each line as the console runs it. The
/// log lines: per line whether it ran, then each console line it printed (`console: ...`). The console print is
/// tapped only while the lines run; what was registered there is put back after.
pub fn run_lines(e: &mut Engine, lines: &[String], object: u32) -> Vec<String> {
    let mut out = Vec::new();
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
        let ran = nvse::compile_script::run_script_line(e, line.as_bytes(), object);
        out.push(format!(
            "script `{line}`: {}",
            if ran {
                "ran"
            } else {
                "did not run (it did not compile, or there is no console yet)"
            }
        ));
        if tapped {
            let printed = std::mem::take(&mut tap_state().printed);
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
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// The addresses `Script::RunScriptLine` calls (`nvse::compile_script`): the console's singleton, the script's
    /// constructor, its temporary mark, its text, its run and its destructor.
    const CONSOLE_MANAGER: u32 = 0x0071_b160;
    const SCRIPT_CONSTRUCTOR: u32 = 0x005a_a0f0;
    const MARK_AS_TEMPORARY: u32 = 0x0048_4490;
    const SCRIPT_SET_TEXT: u32 = 0x005a_be50;
    const SCRIPT_RUN: u32 = 0x005a_c400;
    const SCRIPT_DESTRUCTOR: u32 = 0x005a_a1a0;
    const CONSOLE: u32 = 0x0300_0000;
    const PLAYER: u32 = 0x0300_0100;
    const FORMAT: u32 = 0x0300_0200;

    thread_local! {
        /// Each line run (its text, its calling reference) and each print that reached the console's own function.
        static RUNS: RefCell<Vec<(String, u32)>> = const { RefCell::new(Vec::new()) };
        static SHOWN: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    }

    fn nothing(_: &mut Engine, _: &[u32]) -> Ret {
        Ret::default()
    }

    /// The game's run of a line: the text kept by `SetText`, "printed" when it starts with `PrintC`, failed when it
    /// starts with `Bad`.
    fn set_text(e: &mut Engine, a: &[u32]) -> Ret {
        e.mem.set_u32(a[0], a[1]);
        Ret::default()
    }

    fn run(e: &mut Engine, a: &[u32]) -> Ret {
        let text = String::from_utf8_lossy(&e.mem.cstr(e.mem.u32(a[0]))).into_owned();
        RUNS.with(|r| r.borrow_mut().push((text.clone(), a[3])));
        if text.starts_with("PrintC") {
            e.mem.write(FORMAT, b"weight %d\0");
            e.with_stack(4, |e, list| {
                e.mem.set_u32(list.addr(), 7);
                e.call(CONSOLE_PRINT, &args![CONSOLE, FORMAT, list.addr()]);
            });
        }
        Ret {
            eax: u32::from(!text.starts_with("Bad")),
            ..Ret::default()
        }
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

    /// Each line runs on the reference given, as the console runs it; what it prints is logged and still reaches
    /// the console; a line that does not run says so; the console print is put back after.
    #[test]
    fn the_lines_run_on_the_reference_and_their_console_output_is_logged() {
        let mut e = Engine::new();
        e.map(0x0300_0000, 0x1000);
        e.register(CONSOLE_MANAGER, |_, _| Ret {
            eax: CONSOLE,
            ..Ret::default()
        });
        e.mem.set_u32(CONSOLE, 0x0300_0040);
        for at in [SCRIPT_CONSTRUCTOR, MARK_AS_TEMPORARY, SCRIPT_DESTRUCTOR] {
            e.register(at, nothing);
        }
        e.register(SCRIPT_SET_TEXT, set_text);
        e.register(SCRIPT_RUN, run);
        e.register(VSNPRINTF, vsnprintf);
        e.register(CONSOLE_PRINT, console_shown);
        let lines = [
            "kNVSEReset".to_string(),
            "PrintC \"weight %g\" 7".to_string(),
            "Bad line".to_string(),
        ];
        let log = run_lines(&mut e, &lines, PLAYER);
        assert_eq!(
            log,
            [
                "script `kNVSEReset`: ran",
                "script `PrintC \"weight %g\" 7`: ran",
                "console: weight 7",
                "script `Bad line`: did not run (it did not compile, or there is no console yet)",
            ]
        );
        assert_eq!(
            RUNS.with(|r| r.take()),
            [
                ("kNVSEReset".to_string(), PLAYER),
                ("PrintC \"weight %g\" 7".to_string(), PLAYER),
                ("Bad line".to_string(), PLAYER),
            ]
        );
        assert_eq!(SHOWN.with(|s| s.take()), [FORMAT]);
        // Put back: a print after the lines is not kept.
        e.call(CONSOLE_PRINT, &args![CONSOLE, FORMAT, 0u32]);
        assert_eq!(SHOWN.with(|s| s.take()), [FORMAT]);
        assert!(tap_state().printed.is_empty());
    }
}
