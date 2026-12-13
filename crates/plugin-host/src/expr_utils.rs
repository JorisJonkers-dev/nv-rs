// SPDX-License-Identifier: GPL-3.0-only
//! `ExpressionEvaluatorUtils` (xNVSE `PluginAPI.h`, filled in by
//! `NVSEInterface::InitExpressionEvaluatorUtils`): a plugin command defined with
//! `DEFINE_COMMAND_PLUGIN_EXP` extracts its arguments through this table of functions, on the
//! engine's own expression evaluator ([`nvse::expr`]). Before #1399 the table stayed empty: such
//! a command did not compile with arguments and called a null pointer without.
//!
//! The table, in order (23 words; the first is `__stdcall`, the others `__fastcall`: `ecx`,
//! `edx`, then the stack):
//!
//! | # | Entry | Here |
//! | --- | --- | --- |
//! | 0 | `CreateExpressionEvaluator(COMMAND_ARGS)` | an evaluator over the command's arguments |
//! | 1 | `DestroyExpressionEvaluator(eval)` | its errors are reported as xNVSE's destructor does |
//! | 2 | `ExtractArgsEval(eval)` | every argument evaluated; false unless all were |
//! | 3 | `GetNumArgs(eval)` | |
//! | 4 | `GetNthArg(eval, i)` | a token handle, null past the last |
//! | 5 | `ScriptTokenGetType(tok)` | `Token_Type` |
//! | 6 | `ScriptTokenGetFloat(tok)` | in `ST(0)` |
//! | 7 | `ScriptTokenGetBool(tok)` | |
//! | 8 | `ScriptTokenGetFormID(tok)` | |
//! | 9 | `ScriptTokenGetTESForm(tok)` | the form's address |
//! | 10 | `ScriptTokenGetString(tok)` | a guest copy the evaluator owns; `""` for a token without one |
//! | 11 | `ScriptTokenGetArrayID(tok)` | |
//! | 12 | `ScriptTokenGetActorValue(tok)` | a number in range; **a name is not built** (the call stops, named) |
//! | 13 | `ScriptTokenGetScriptVar(tok)` | the variable's `ScriptLocal`, null for any other token |
//! | 14 | `ScriptTokenGetPair(tok)` | two token handles in guest memory, null unless a pair |
//! | 15 | `ScriptTokenGetSlice(tok)` | **not built**: the answer holds two `std::string`s of xNVSE's own build |
//! | 16 | `ScriptTokenGetAnimationGroup(tok)` | a number; **a name is not built** |
//! | 17 | `SetExpectedReturnType(eval, type)` | the running evaluator's expected type |
//! | 18 | `AssignCommandResultFromElement(eval, element)` | the result by the element's type |
//! | 19 | `ScriptTokenGetElement(tok, out)` | string, array, form, number, in xNVSE's order |
//! | 20 | `ScriptTokenCanConvertTo(tok, type)` | |
//! | 21 | `ExtractArgsV(eval, va_list)` | numbers, strings and forms to their out pointers; **an array or slice argument is not built** (xNVSE hands out its internal `ArrayVar`/`Slice` objects) |
//! | 22 | `ReportError(eval, fmt, va_list)` | formatted with the host's `printf`, reported with the evaluator's errors |
//!
//! An evaluator and its tokens are handles, not memory: xNVSE declares both opaque
//! (`void *expEval`, `struct PluginScriptToken;`), and a plugin only hands them back. A handle
//! the host did not give is a fault of the plugin's call, as a wild pointer would be.
//!
//! The compile side is one word: a command whose `parse` is the marker
//! `Cmd_Expression_Plugin_Parse` (`0x08000000`) is recorded as an expression command, so the
//! engine's expression parser compiles its line with the plugin's parameter types
//! (`PluginManager::RegisterCommand` swaps the marker for `Cmd_Expression_Parse`).

use crate::x86::{Cpu, Stop, EAX, ECX, EDX};
use crate::{thunk_cpu, CpuFn};
use engine_core::prelude::*;
use nvse::expr::{Eval, Tok, Ty};
use nvse::vars::{Data, Value};

/// The words of the table.
pub const WORDS: u32 = 23;

const HANDLES: u32 = 0x7e00_0000;
const MAX_EVALS: usize = 0x1000;
const MAX_TOKENS: usize = 0xfff;

/// One evaluator a plugin made.
struct Made {
    ev: Eval,
    /// The arguments, then the halves of the pairs asked for.
    toks: Vec<Tok>,
    args: usize,
    /// Guest blocks handed out (strings, pairs): freed with the evaluator.
    owned: Vec<u32>,
}

/// The evaluators alive, by handle index.
#[derive(Default)]
pub(crate) struct Evals {
    made: Vec<Option<Made>>,
    table: Vec<u32>,
}

fn evals(e: &mut Engine) -> &mut Evals {
    e.ext::<Evals>()
}

fn wild(handle: u32) -> Stop {
    Stop::Fault {
        addr: handle,
        write: false,
    }
}

/// The evaluator of a handle (an evaluator's or one of its tokens').
fn eval_index(handle: u32) -> Result<usize, Stop> {
    if handle & 0xff00_0000 != HANDLES {
        return Err(wild(handle));
    }
    Ok(((handle >> 12) & 0xfff) as usize)
}

fn made(e: &mut Engine, handle: u32) -> Result<&mut Made, Stop> {
    let i = eval_index(handle)?;
    evals(e)
        .made
        .get_mut(i)
        .and_then(Option::as_mut)
        .ok_or_else(|| wild(handle))
}

fn token_handle(eval: usize, tok: usize) -> u32 {
    HANDLES | ((eval as u32) << 12) | (tok as u32 + 1)
}

/// The token of a handle, and its evaluator's index.
fn token(e: &mut Engine, handle: u32) -> Result<(usize, Tok), Stop> {
    let i = eval_index(handle)?;
    let n = (handle & 0xfff) as usize;
    let m = made(e, handle)?;
    let tok = n
        .checked_sub(1)
        .and_then(|n| m.toks.get(n))
        .ok_or_else(|| wild(handle))?;
    Ok((i, tok.clone()))
}

/// Runs `f` with the evaluator of token `handle` and the token.
fn with_token<R>(
    e: &mut Engine,
    handle: u32,
    f: impl FnOnce(&mut Engine, &Eval, &Tok) -> R,
) -> Result<R, Stop> {
    let (i, tok) = token(e, handle)?;
    // Taken out while it runs: the getters take the engine too.
    let m = evals(e).made[i].take().ok_or_else(|| wild(handle))?;
    let r = f(e, &m.ev, &tok);
    evals(e).made[i] = Some(m);
    Ok(r)
}

fn ty_of(code: u32) -> Option<Ty> {
    const ALL: [Ty; 28] = [
        Ty::Number,
        Ty::Boolean,
        Ty::String,
        Ty::Form,
        Ty::Ref,
        Ty::Global,
        Ty::Array,
        Ty::ArrayElement,
        Ty::Slice,
        Ty::Command,
        Ty::Variable,
        Ty::NumericVar,
        Ty::RefVar,
        Ty::StringVar,
        Ty::ArrayVar,
        Ty::Ambiguous,
        Ty::Operator,
        Ty::ForEachContext,
        Ty::Byte,
        Ty::Short,
        Ty::Int,
        Ty::Pair,
        Ty::AssignableString,
        Ty::Lambda,
        Ty::LambdaScriptData,
        Ty::LeftToken,
        Ty::RightToken,
        Ty::OptionalEmpty,
    ];
    ALL.get((code & 0xff) as usize).copied()
}

type Out = Result<Option<u32>, Stop>;

/// The stack words of a call (above the return address) come as `a`; `ecx` and `edx` are the
/// first two arguments of a `__fastcall`.
fn create(e: &mut Engine, _: &mut Cpu, a: &[u32]) -> Out {
    let ev = Eval::new(e, &nvse::CommandArgs::new(&a[..8]));
    let all = evals(e);
    let i = match all.made.iter().position(Option::is_none) {
        Some(i) => i,
        None if all.made.len() < MAX_EVALS => {
            all.made.push(None);
            all.made.len() - 1
        }
        // xNVSE's allocator answers null when it has no room; the plugin's wrapper checks.
        None => return Ok(Some(0)),
    };
    all.made[i] = Some(Made {
        ev,
        toks: Vec::new(),
        args: 0,
        owned: Vec::new(),
    });
    Ok(Some(HANDLES | ((i as u32) << 12)))
}

fn destroy(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    let handle = cpu.r[ECX];
    let i = eval_index(handle)?;
    let m = evals(e)
        .made
        .get_mut(i)
        .and_then(Option::take)
        .ok_or_else(|| wild(handle))?;
    nvse::expr::report(e, &m.ev);
    for block in m.owned {
        e.mem.free(block);
    }
    Ok(Some(cpu.r[EAX]))
}

/// `ExtractArgs`: false unless every argument evaluated.
fn extract_into(e: &mut Engine, handle: u32) -> Result<bool, Stop> {
    let i = eval_index(handle)?;
    let mut m = evals(e)
        .made
        .get_mut(i)
        .and_then(Option::take)
        .ok_or_else(|| wild(handle))?;
    let toks = nvse::expr::with_evaluator(e, |e| m.ev.extract_args(e));
    let ok = toks.is_some();
    m.toks = toks.unwrap_or_default();
    m.toks.truncate(MAX_TOKENS);
    m.args = m.toks.len();
    evals(e).made[i] = Some(m);
    Ok(ok)
}

fn extract(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    Ok(Some(u32::from(extract_into(e, cpu.r[ECX])?)))
}

fn num_args(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    Ok(Some(made(e, cpu.r[ECX])?.args as u32))
}

fn nth_arg(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    let (handle, n) = (cpu.r[ECX], cpu.r[EDX] as usize);
    let i = eval_index(handle)?;
    let args = made(e, handle)?.args;
    Ok(Some(if n < args { token_handle(i, n) } else { 0 }))
}

fn tok_type(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    let (_, tok) = token(e, cpu.r[ECX])?;
    Ok(Some(tok.ty() as u32))
}

fn tok_float(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    let v = with_token(e, cpu.r[ECX], |e, ev, t| ev.get_number(e, t))?;
    cpu.fpu.push(X87Ext::load64(v));
    Ok(Some(cpu.r[EAX]))
}

fn tok_bool(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    let v = with_token(e, cpu.r[ECX], |e, ev, t| ev.get_bool(e, t))?;
    Ok(Some(u32::from(v)))
}

fn tok_form_id(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    Ok(Some(with_token(e, cpu.r[ECX], |e, ev, t| {
        ev.get_form_id(e, t)
    })?))
}

fn tok_form(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    Ok(Some(with_token(e, cpu.r[ECX], |e, ev, t| {
        ev.get_form(e, t)
    })?))
}

/// A guest block the evaluator of `handle` owns.
fn own(e: &mut Engine, handle: u32, bytes: &[u8]) -> Result<u32, Stop> {
    let at = e.mem.alloc(bytes.len().max(1) as u32);
    e.mem.write(at, bytes);
    made(e, handle)?.owned.push(at);
    Ok(at)
}

fn string_of(e: &mut Engine, handle: u32) -> Result<u32, Stop> {
    let mut s = with_token(e, handle, |e, ev, t| ev.get_string(e, t))?;
    s.push(0);
    own(e, handle, &s)
}

fn tok_string(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    Ok(Some(string_of(e, cpu.r[ECX])?))
}

fn tok_array_id(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    Ok(Some(with_token(e, cpu.r[ECX], |e, ev, t| {
        ev.get_array_id(e, t)
    })?))
}

/// `eActorVal_FalloutMax` and `eActorVal_NoActorValue` (xNVSE `GameForms.h`).
const ACTOR_VALUE_MAX: i32 = 76;
const NO_ACTOR_VALUE: u32 = 256;

fn tok_actor_value(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    let n = with_token(e, cpu.r[ECX], |e, ev, t| {
        ev.can_convert(e, t, Ty::Number)
            .then(|| ev.get_number(e, t))
    })?;
    match n {
        Some(n) => {
            let n = n as i32;
            Ok(Some(if (0..=ACTOR_VALUE_MAX).contains(&n) {
                n as u32
            } else {
                NO_ACTOR_VALUE
            }))
        }
        None => Err(Stop::Missing(
            "ExpressionEvaluatorUtils.ScriptTokenGetActorValue for an actor value's name".into(),
        )),
    }
}

fn tok_script_var(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    let (_, tok) = token(e, cpu.r[ECX])?;
    Ok(Some(match tok {
        Tok::Var { local, .. } => local,
        _ => 0,
    }))
}

fn tok_pair(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    let handle = cpu.r[ECX];
    let (i, tok) = token(e, handle)?;
    let Tok::Pair(left, right) = tok else {
        return Ok(Some(0));
    };
    let m = made(e, handle)?;
    if m.toks.len() + 2 > MAX_TOKENS {
        return Ok(Some(0));
    }
    let at = m.toks.len();
    m.toks.push(*left);
    m.toks.push(*right);
    let mut words = [0u8; 8];
    words[..4].copy_from_slice(&token_handle(i, at).to_le_bytes());
    words[4..].copy_from_slice(&token_handle(i, at + 1).to_le_bytes());
    Ok(Some(own(e, handle, &words)?))
}

fn tok_slice(_: &mut Engine, _: &mut Cpu, _: &[u32]) -> Out {
    Err(Stop::Missing(
        "ExpressionEvaluatorUtils.ScriptTokenGetSlice".into(),
    ))
}

/// `TESAnimGroup::kAnimGroup_Max` (xNVSE `GameForms.h`).
const ANIM_GROUP_MAX: u32 = 245;

fn tok_anim_group(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    let n = with_token(e, cpu.r[ECX], |e, ev, t| {
        if ev.can_convert(e, t, Ty::Number) {
            Some(Some(ev.get_number(e, t)))
        } else if ev.can_convert(e, t, Ty::String) {
            None
        } else {
            Some(None)
        }
    })?;
    match n {
        Some(Some(n)) => Ok(Some(n as u32)),
        Some(None) => Ok(Some(ANIM_GROUP_MAX)),
        None => Err(Stop::Missing(
            "ExpressionEvaluatorUtils.ScriptTokenGetAnimationGroup for a group's name".into(),
        )),
    }
}

fn expect_type(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    use nvse::table::Returns;
    made(e, cpu.r[ECX])?;
    let ty = match cpu.r[EDX] & 0xff {
        1 => Returns::Form,
        2 => Returns::String,
        3 => Returns::Array,
        4 => Returns::ArrayIndex,
        5 => Returns::Ambiguous,
        _ => Returns::Default,
    };
    nvse::expr::expect_return_type(e, ty);
    Ok(Some(cpu.r[EAX]))
}

fn assign_from_element(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    let (handle, at) = (cpu.r[ECX], cpu.r[EDX]);
    let tok = match crate::interfaces::read_element(e, at)? {
        Some(Value::Number(n)) => Tok::number(n),
        Some(Value::Form(id)) => Tok::Form(id),
        Some(Value::Str(s)) => Tok::Str(s),
        Some(Value::Array(id)) => Tok::Array(id),
        None => return Ok(Some(cpu.r[EAX])),
    };
    let i = eval_index(handle)?;
    let mut m = evals(e)
        .made
        .get_mut(i)
        .and_then(Option::take)
        .ok_or_else(|| wild(handle))?;
    m.ev.assign_result(e, &tok);
    evals(e).made[i] = Some(m);
    Ok(Some(cpu.r[EAX]))
}

fn tok_element(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    let (handle, out) = (cpu.r[ECX], cpu.r[EDX]);
    let data = with_token(e, handle, |e, ev, t| {
        if ev.can_convert(e, t, Ty::String) {
            Data::Str(ev.get_string(e, t))
        } else if ev.can_convert(e, t, Ty::Array) {
            Data::Array(ev.get_array_id(e, t))
        } else if ev.can_convert(e, t, Ty::Form) {
            Data::Form(ev.get_form_id(e, t))
        } else if ev.can_convert(e, t, Ty::Number) {
            Data::Number(ev.get_number(e, t))
        } else {
            Data::Invalid
        }
    })?;
    crate::interfaces::write_element(e, out, &data)?;
    Ok(Some(cpu.r[EAX]))
}

fn tok_can_convert(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    let Some(to) = ty_of(cpu.r[EDX]) else {
        token(e, cpu.r[ECX])?;
        return Ok(Some(0));
    };
    let v = with_token(e, cpu.r[ECX], |e, ev, t| ev.can_convert(e, t, to))?;
    Ok(Some(u32::from(v)))
}

fn put(e: &mut Engine, at: u32, bytes: &[u8]) -> Result<(), Stop> {
    crate::crt::wr(e, at, bytes)
}

/// `ExtractArgsV`: each argument to the next pointer of the list, by its type.
fn extract_v(e: &mut Engine, cpu: &mut Cpu, _: &[u32]) -> Out {
    let (handle, list) = (cpu.r[ECX], cpu.r[EDX]);
    if !extract_into(e, handle)? {
        return Ok(Some(0));
    }
    write_args(e, handle, list)
}

/// The extracted arguments of `handle`, each to the next pointer of `list`.
fn write_args(e: &mut Engine, handle: u32, mut list: u32) -> Out {
    let i = eval_index(handle)?;
    for n in 0..made(e, handle)?.args {
        let th = token_handle(i, n);
        let out = crate::seh::rd(e, list)?;
        list = list.wrapping_add(4);
        let (_, tok) = token(e, th)?;
        let (number, form, string) = with_token(e, th, |e, ev, t| {
            (
                ev.can_convert(e, t, Ty::Number),
                ev.can_convert(e, t, Ty::Form),
                ev.can_convert(e, t, Ty::String),
            )
        })?;
        match tok.ty() {
            Ty::Array | Ty::ArrayVar | Ty::Slice => {
                return Err(Stop::Missing(
                    "ExpressionEvaluatorUtils.ExtractArgsV for an array or slice argument".into(),
                ))
            }
            Ty::String | Ty::StringVar => {
                let s = string_of(e, th)?;
                put(e, out, &s.to_le_bytes())?;
            }
            Ty::Form | Ty::Ref | Ty::Lambda | Ty::RefVar => {
                let f = with_token(e, th, |e, ev, t| ev.get_form(e, t))?;
                put(e, out, &f.to_le_bytes())?;
            }
            Ty::Number | Ty::Boolean | Ty::NumericVar | Ty::Global => {
                let v = with_token(e, th, |e, ev, t| ev.get_number(e, t))?;
                put(e, out, &v.to_le_bytes())?;
            }
            _ if number => {
                let v = with_token(e, th, |e, ev, t| ev.get_number(e, t))?;
                put(e, out, &v.to_le_bytes())?;
            }
            _ if form => {
                let f = with_token(e, th, |e, ev, t| ev.get_form(e, t))?;
                put(e, out, &f.to_le_bytes())?;
            }
            _ if string => {
                let s = string_of(e, th)?;
                put(e, out, &s.to_le_bytes())?;
            }
            _ => put(e, out, &0u32.to_le_bytes())?,
        }
    }
    Ok(Some(1))
}

/// `ReportError(eval, fmt, va_list)`: the one stack word is the list.
fn report_error(e: &mut Engine, cpu: &mut Cpu, a: &[u32]) -> Out {
    let (handle, fmt) = (cpu.r[ECX], cpu.r[EDX]);
    made(e, handle)?;
    let fmt = crate::interfaces::text(e, fmt)?;
    let text = crate::printf::format(e, &fmt, a[0])?;
    made(e, handle)?
        .ev
        .error_text(String::from_utf8_lossy(&text).into_owned());
    Ok(Some(cpu.r[EAX]))
}

/// (name, function, stack words): every one removes its own stack words.
const ENTRIES: [(&str, CpuFn, u32); WORDS as usize] = [
    ("CreateExpressionEvaluator", create, 8),
    ("DestroyExpressionEvaluator", destroy, 0),
    ("ExtractArgsEval", extract, 0),
    ("GetNumArgs", num_args, 0),
    ("GetNthArg", nth_arg, 0),
    ("ScriptTokenGetType", tok_type, 0),
    ("ScriptTokenGetFloat", tok_float, 0),
    ("ScriptTokenGetBool", tok_bool, 0),
    ("ScriptTokenGetFormID", tok_form_id, 0),
    ("ScriptTokenGetTESForm", tok_form, 0),
    ("ScriptTokenGetString", tok_string, 0),
    ("ScriptTokenGetArrayID", tok_array_id, 0),
    ("ScriptTokenGetActorValue", tok_actor_value, 0),
    ("ScriptTokenGetScriptVar", tok_script_var, 0),
    ("ScriptTokenGetPair", tok_pair, 0),
    ("ScriptTokenGetSlice", tok_slice, 0),
    ("ScriptTokenGetAnimationGroup", tok_anim_group, 0),
    ("SetExpectedReturnType", expect_type, 0),
    ("AssignCommandResultFromElement", assign_from_element, 0),
    ("ScriptTokenGetElement", tok_element, 0),
    ("ScriptTokenCanConvertTo", tok_can_convert, 0),
    ("ExtractArgsV", extract_v, 0),
    ("ReportError", report_error, 1),
];

/// `NVSEInterface::InitExpressionEvaluatorUtils(utils)`: fills the plugin's table.
pub(crate) fn init(e: &mut Engine, a: &[u32]) -> Result<u32, Stop> {
    if evals(e).table.is_empty() {
        let table: Vec<u32> = ENTRIES
            .iter()
            .map(|(name, f, words)| {
                let key = format!("ExpressionEvaluatorUtils.{name}");
                thunk_cpu(e, &key, *f, *words, true)
            })
            .collect();
        evals(e).table = table;
    }
    let table = evals(e).table.clone();
    for (i, word) in table.iter().enumerate() {
        put(e, a[0].wrapping_add(4 * i as u32), &word.to_le_bytes())?;
    }
    Ok(0)
}

#[cfg(test)]
#[path = "expr_utils_tests.rs"]
mod tests;
