// SPDX-License-Identifier: GPL-3.0-only
//! A plugin's call into the game's own functions (#1352, ADR-0018 "The game's own addresses").
//!
//! Plugins call the executable's functions by address (`ThisStdCall`, `StdCall`, `CdeclCall` of
//! the NVSE headers): `mov reg, 0x0040c150; call reg`. The game's code is not run from its bytes;
//! each function is a translation registered at its address and called in the uniform form
//! ([`engine_core::abi`]: argument words in order, `this` first). What the uniform form leaves
//! out, and the guest needs, is the x86 convention: which registers carry arguments, how many
//! words lie on the stack and who removes them, and where the result goes. That comes from a
//! row per function: derived for every translated function whose registered signature and own
//! `ret N` give it (`data/game_calls_derived.tsv`, [`crate::derive`], #1398), written by hand in
//! `data/game_calls.tsv` for the few the derivation cannot give, each checked against the
//! function's own `ret N` ([`check`]).
//!
//! A call to an address in the table runs the registered function through [`Engine::call`] on
//! the calling thread (plugin code runs on the game's main thread; a call another game thread
//! makes into it is handed to main first, `engine_core::main_calls`), puts `eax`/`edx` or `ST(0)`
//! where the caller expects them and returns past the callee's words as its `ret N` would. An
//! address in the game's image that has no row (its convention is not known) or is not translated
//! is refused as before, with one report line naming it, so the next missing function is visible in the play log.

use crate::x86::{Cpu, Stop, EAX, ECX, EDX, ESP};
use engine_core::prelude::*;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The table as shipped.
const TABLE: &str = include_str!("../data/game_calls.tsv");

/// Words a `varargs` function may get past its fixed ones: read while they are mapped.
pub const VARARGS_EXTRA: u32 = 16;

/// How a function takes its arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conv {
    /// Stack words, removed by the caller.
    Cdecl,
    /// Stack words, removed by the callee.
    Stdcall,
    /// `ecx` (the object), then stack words removed by the callee.
    Thiscall,
    /// `ecx`, `edx`, then stack words removed by the callee.
    Fastcall,
    /// `cdecl` with a variable tail: the fixed words, then up to [`VARARGS_EXTRA`] more.
    Varargs,
}

impl Conv {
    fn parse(s: &str) -> Option<Conv> {
        Some(match s {
            "cdecl" => Conv::Cdecl,
            "stdcall" => Conv::Stdcall,
            "thiscall" => Conv::Thiscall,
            "fastcall" => Conv::Fastcall,
            "varargs" => Conv::Varargs,
            _ => return None,
        })
    }

    /// Whether the function removes its stack words itself (`ret 4*N`).
    pub fn callee_cleans(self) -> bool {
        matches!(self, Conv::Stdcall | Conv::Thiscall | Conv::Fastcall)
    }
}

/// Where the result goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Returns {
    /// `eax` and `edx` (a function with no result leaves them as the translation returns them).
    Int,
    /// `ST(0)`, pushed on the caller's x87 stack.
    Float,
}

/// One row of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameCall {
    pub addr: u32,
    pub conv: Conv,
    pub stack_words: u32,
    pub returns: Returns,
    /// The byte count of the function's own `ret N` in the executable.
    pub ret: u32,
    /// The plugin DLLs whose code calls it.
    pub plugins: String,
}

/// Parses the table's text: one row a line, `#` lines are comments.
pub fn parse(text: &str) -> Result<Vec<GameCall>, String> {
    let mut rows = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = |what: &str| format!("game_calls.tsv line {}: {what}", n + 1);
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 6 {
            return Err(at(&format!("{} columns, want 6", f.len())));
        }
        let addr = u32::from_str_radix(f[0], 16).map_err(|_| at("address"))?;
        let conv = Conv::parse(f[1]).ok_or_else(|| at("convention"))?;
        let stack_words = f[2].parse().map_err(|_| at("stack_words"))?;
        let returns = match f[3] {
            "int" => Returns::Int,
            "float" => Returns::Float,
            _ => return Err(at("returns")),
        };
        let ret = f[4].parse().map_err(|_| at("ret"))?;
        rows.push(GameCall {
            addr,
            conv,
            stack_words,
            returns,
            ret,
            plugins: f[5].to_string(),
        });
    }
    Ok(rows)
}

/// What is wrong with the rows: an address outside the game's code or listed twice, or a word
/// count that disagrees with the function's own `ret N` (a callee-cleans convention removes
/// exactly its stack words; a `cdecl` function returns with a plain `ret`).
pub fn check(rows: &[GameCall]) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for r in rows {
        if !crate::patches::GAME_IMAGE.contains(&r.addr) {
            wrong.push(format!("{:08x}: not in the game's image", r.addr));
        }
        if !seen.insert(r.addr) {
            wrong.push(format!("{:08x}: listed twice", r.addr));
        }
        let want = if r.conv.callee_cleans() {
            4 * r.stack_words
        } else {
            0
        };
        if r.ret != want {
            wrong.push(format!(
                "{:08x}: {:?} with {} stack words returns with ret {}, the function's own is ret {}",
                r.addr, r.conv, r.stack_words, want, r.ret
            ));
        }
    }
    wrong
}

/// The derived rows as shipped ([`crate::derive`]).
pub(crate) const DERIVED: &str = include_str!("../data/game_calls_derived.tsv");

/// The shipped table by address: the derived rows, and over them the rows written by hand
/// (`data/game_calls.tsv`: the functions the derivation cannot give, and its overrides).
pub fn table() -> &'static HashMap<u32, GameCall> {
    static T: OnceLock<HashMap<u32, GameCall>> = OnceLock::new();
    T.get_or_init(|| {
        let derived = crate::derive::parse_derived(DERIVED)
            .expect("data/game_calls_derived.tsv parses (its test says where not)");
        let mut table: HashMap<u32, GameCall> = derived
            .into_iter()
            .map(|(addr, (conv, stack_words, returns))| {
                let ret = if conv.callee_cleans() {
                    4 * stack_words
                } else {
                    0
                };
                let row = GameCall {
                    addr,
                    conv,
                    stack_words,
                    returns,
                    ret,
                    plugins: String::new(),
                };
                (addr, row)
            })
            .collect();
        table.extend(
            parse(TABLE)
                .expect("data/game_calls.tsv parses (its test says where not)")
                .into_iter()
                .map(|r| (r.addr, r)),
        );
        table
    })
}

/// Reads the word at `at` from the guest stack.
fn word(e: &mut Engine, at: u32) -> Result<u32, Stop> {
    match e.mem.try_read(at, &mut [0u8; 4]) {
        Ok(()) => Ok(e.mem.u32(at)),
        Err(_) => Err(Stop::Fault {
            addr: at,
            write: false,
        }),
    }
}

/// The argument words of a call of `row` as the guest made it: the register words, then the
/// stack words above the return address.
fn arguments(e: &mut Engine, cpu: &Cpu, row: &GameCall) -> Result<Vec<u32>, Stop> {
    let sp = cpu.r[ESP];
    let mut args = Vec::with_capacity(row.stack_words as usize + 2);
    match row.conv {
        Conv::Thiscall => args.push(cpu.r[ECX]),
        Conv::Fastcall => args.extend([cpu.r[ECX], cpu.r[EDX]]),
        _ => {}
    }
    for i in 0..row.stack_words {
        args.push(word(e, sp.wrapping_add(4 + 4 * i))?);
    }
    if row.conv == Conv::Varargs {
        // What the caller did not push may lie past the stack's end.
        for i in row.stack_words..row.stack_words + VARARGS_EXTRA {
            args.push(word(e, sp.wrapping_add(4 + 4 * i)).unwrap_or(0));
        }
    }
    Ok(args)
}

thread_local! {
    /// How many game calls made for a plugin are running on this thread ([`guarded_call`]).
    static IN_PLUGIN_CALL: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// The panic hook stays silent for a stop [`guarded_call`] takes: the hooks under it write the
/// run's final record and count an error, and this stop ends a plugin, not the run.
fn quiet_hook() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if IN_PLUGIN_CALL.with(std::cell::Cell::get) == 0 {
                before(info);
            }
        }));
    });
}

/// Runs the game's function at `addr` for a plugin. A stop inside it (the engine's stops are
/// panics with a text: a read of an unmapped address, a function that is not translated) ends
/// the plugin's call with [`Stop::Game`], so that the plugin is marked failed and the game goes
/// on, as for every other failure in plugin code (#1400: a plugin must not be able to stop the
/// game through a function the host provides). The engine's own stacks go back to where they
/// were at the call. A guest C++ exception or a thread's end is not a stop and passes through.
fn guarded_call(e: &mut Engine, addr: u32, args: &[u32]) -> Result<Ret, Stop> {
    quiet_hook();
    let locals = e.guest_stack_mark();
    let (calls, frames) = (e.call_stack.len(), e.stack_frames.len());
    IN_PLUGIN_CALL.with(|n| n.set(n.get() + 1));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| e.call(addr, args)));
    IN_PLUGIN_CALL.with(|n| n.set(n.get() - 1));
    let payload = match r {
        Ok(r) => return Ok(r),
        Err(payload) => payload,
    };
    let text = match payload.downcast_ref::<String>() {
        Some(s) => s.clone(),
        None => match payload.downcast_ref::<&str>() {
            Some(s) => (*s).to_string(),
            None => std::panic::resume_unwind(payload),
        },
    };
    // The game functions it was in, innermost first, as the engine's own stop line names them.
    let path: Vec<String> = e
        .call_stack
        .get(calls..)
        .unwrap_or_default()
        .iter()
        .rev()
        .take(8)
        .map(|a| format!("{a:08x}"))
        .collect();
    e.call_stack.truncate(calls);
    e.stack_frames.truncate(frames);
    e.guest_stack_restore(locals);
    let why = if path.is_empty() {
        text
    } else {
        format!("{text} (in {})", path.join(" < "))
    };
    Err(Stop::Game { addr, why })
}

/// The guest's `call` landed at `eip` in the game's image: runs the function if the table has it
/// and something is registered there, and returns to the caller as the function's `ret` would.
pub(crate) fn run(e: &mut Engine, cpu: &mut Cpu, eip: u32) -> Result<(), Stop> {
    let Some(row) = table().get(&eip) else {
        return Err(Stop::Missing(format!("the game's function {eip:#010x}")));
    };
    if !e.is_translated(eip) {
        return Err(Stop::Missing(format!(
            "the game's function {eip:#010x} (in the game-call table, nothing registered there)"
        )));
    }
    if !engine_core::thread_host::on_main(e) {
        return Err(Stop::Missing(format!(
            "the game's function {eip:#010x} off the main thread"
        )));
    }
    let sp = cpu.r[ESP];
    let ret = word(e, sp)?;
    let args = arguments(e, cpu, row)?;
    // A plugin function the game's function calls back goes on the stack below the caller's live
    // frames.
    let outer_sp = crate::state(e).sp;
    crate::state(e).sp = sp.wrapping_sub(256);
    let r = guarded_call(e, eip, &args);
    crate::state(e).sp = outer_sp;
    let r = r?;
    match row.returns {
        Returns::Int => {
            cpu.r[EAX] = r.eax;
            cpu.r[EDX] = r.edx;
        }
        Returns::Float => cpu.fpu.push(X87Ext::load64(r.st0)),
    }
    cpu.eip = ret;
    cpu.r[ESP] = sp
        .wrapping_add(4)
        .wrapping_add(if row.conv.callee_cleans() {
            4 * row.stack_words
        } else {
            0
        });
    Ok(())
}

#[cfg(test)]
#[path = "game_calls_tests.rs"]
mod tests;
