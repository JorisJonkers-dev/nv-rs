// SPDX-License-Identifier: GPL-3.0-only
//! `ExpressionEvaluatorUtils`, entry by entry, over made-up compiled arguments; the table called
//! from made-up guest code (the conventions); and the compile-side marker.

use super::*;
use crate::{call_guest, state, Plugin};

const DATA: u32 = 0x0300_0000;
const OFFSET: u32 = 0x0300_0f00;
const RESULT: u32 = 0x0300_0f08;
const SCRIPT: u32 = 0x0300_1000;
const LIST: u32 = 0x0300_2000;
const SCRATCH: u32 = 0x0300_3000;
const CODE: u32 = 0x0300_4000;

fn engine() -> Engine {
    let mut e = Engine::new();
    e.map(0x0118_e000, 0x9000);
    e.map(DATA, 0x1_0000);
    nvse::table::install(&mut e);
    state(&mut e).plugins.push(Plugin {
        file: "exp.dll".into(),
        opcode_base: 0x3900,
        next_opcode: 0x3900,
        ..Plugin::default()
    });
    e
}

/// An expression of `tokens`, its length first (xNVSE's compiled form).
fn expression(tokens: &[u8]) -> Vec<u8> {
    let mut out = ((tokens.len() + 2) as u16).to_le_bytes().to_vec();
    out.extend_from_slice(tokens);
    out
}

fn number(v: f64) -> Vec<u8> {
    let mut t = vec![b'Z'];
    t.extend_from_slice(&v.to_le_bytes());
    expression(&t)
}

fn string(s: &str) -> Vec<u8> {
    let mut t = vec![b'S'];
    t.extend_from_slice(&(s.len() as u16).to_le_bytes());
    t.extend_from_slice(s.as_bytes());
    expression(&t)
}

/// Writes a command's compiled arguments (the count, then each expression) after its 4-byte
/// opcode and length: the eight words of `COMMAND_ARGS` for it.
fn command(e: &mut Engine, args: &[Vec<u8>]) -> [u32; 8] {
    let mut bytes = vec![args.len() as u8];
    bytes.extend(args.concat());
    e.mem.set_u32(OFFSET, 4);
    e.mem.write(DATA + 4, &bytes);
    e.mem.set_f64(RESULT, -1.0);
    [0, DATA, 0, 0, SCRIPT, LIST, RESULT, OFFSET]
}

/// Calls the entry `name` as a plugin does: `ecx`, `edx`, the stack words. `eax` and the
/// registers after it.
fn call(e: &mut Engine, name: &str, ecx: u32, edx: u32, stack: &[u32]) -> Result<(u32, Cpu), Stop> {
    let (_, f, words) = ENTRIES
        .iter()
        .find(|(n, _, _)| *n == name)
        .unwrap_or_else(|| panic!("no entry {name}"));
    assert_eq!(*words as usize, stack.len(), "{name}'s stack words");
    let mut cpu = Cpu::default();
    cpu.r[ECX] = ecx;
    cpu.r[EDX] = edx;
    cpu.r[EAX] = 0xeeee_eeee;
    let r = f(e, &mut cpu, stack)?;
    Ok((r.expect("answers"), cpu))
}

fn eax(e: &mut Engine, name: &str, ecx: u32, edx: u32) -> u32 {
    call(e, name, ecx, edx, &[]).expect(name).0
}

/// An evaluator over `args` with its arguments extracted, and the handles of the arguments.
fn extracted(e: &mut Engine, args: &[Vec<u8>]) -> (u32, Vec<u32>) {
    let words = command(e, args);
    let (ev, _) = call(e, "CreateExpressionEvaluator", 0, 0, &words).expect("creates");
    assert_ne!(ev, 0);
    assert_eq!(eax(e, "ExtractArgsEval", ev, 0) & 0xff, 1);
    let n = eax(e, "GetNumArgs", ev, 0) & 0xff;
    let toks = (0..n).map(|i| eax(e, "GetNthArg", ev, i)).collect();
    (ev, toks)
}

/// Puts `tok` in the evaluator as one more argument (the tokens no two-byte expression makes).
fn inject(e: &mut Engine, ev: u32, tok: Tok) -> u32 {
    let i = eval_index(ev).expect("a handle");
    let m = made(e, ev).expect("alive");
    m.toks.insert(m.args, tok);
    m.args += 1;
    token_handle(i, m.args - 1)
}

fn cstr(e: &Engine, at: u32) -> String {
    String::from_utf8_lossy(&e.mem.cstr(at)).into_owned()
}

#[test]
fn init_fills_the_23_words_and_answers_the_same_table_again() {
    let mut e = engine();
    e.mem.write(SCRATCH, &[0xaa; 96]);
    assert_eq!(init(&mut e, &[SCRATCH]), Ok(0));
    let words: Vec<u32> = (0..WORDS).map(|i| e.mem.u32(SCRATCH + 4 * i)).collect();
    let mut distinct = words.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct.len(), 23, "{words:x?}");
    assert!(words.iter().all(|w| *w != 0 && *w != 0xaaaa_aaaa));
    assert_eq!(
        e.mem.u32(SCRATCH + 4 * WORDS),
        0xaaaa_aaaa,
        "no word past the table"
    );
    assert_eq!(init(&mut e, &[SCRATCH + 0x100]), Ok(0));
    assert_eq!(e.mem.u32(SCRATCH + 0x100), words[0]);
    // A null table (a plugin built against an older header passes none) is left alone.
    assert_eq!(crate::nvse_expr_utils(&mut e, &[0]), Ok(0));
    assert_eq!(crate::nvse_expr_utils(&mut e, &[]), Ok(0));
}

#[test]
fn create_extract_count_and_nth_arg() {
    let mut e = engine();
    let (ev, toks) = extracted(&mut e, &[number(2.5), string("abc")]);
    assert_eq!(toks.len(), 2);
    assert_ne!(toks[0], toks[1]);
    assert_eq!(eax(&mut e, "GetNthArg", ev, 2), 0, "null past the last");
    // A second evaluator has its own handle and its own arguments.
    let words = command(&mut e, &[]);
    let (other, _) = call(&mut e, "CreateExpressionEvaluator", 0, 0, &words).expect("creates");
    assert_ne!(other, ev);
    assert_eq!(eax(&mut e, "ExtractArgsEval", other, 0) & 0xff, 1);
    assert_eq!(eax(&mut e, "GetNumArgs", other, 0) & 0xff, 0);
    assert_eq!(eax(&mut e, "GetNumArgs", ev, 0) & 0xff, 2);
}

#[test]
fn extract_answers_false_for_arguments_that_do_not_evaluate() {
    let mut e = engine();
    // One argument announced, its expression an unknown token code.
    let words = command(&mut e, &[expression(&[0x01])]);
    let (ev, _) = call(&mut e, "CreateExpressionEvaluator", 0, 0, &words).expect("creates");
    assert_eq!(eax(&mut e, "ExtractArgsEval", ev, 0) & 0xff, 0);
    assert_eq!(eax(&mut e, "GetNumArgs", ev, 0) & 0xff, 0);
}

#[test]
fn a_tokens_type_number_bool_and_conversions() {
    let mut e = engine();
    let (ev, toks) = extracted(&mut e, &[number(2.5), string("abc"), number(0.0)]);
    assert_eq!(
        eax(&mut e, "ScriptTokenGetType", toks[0], 0) & 0xff,
        Ty::Number as u32
    );
    assert_eq!(
        eax(&mut e, "ScriptTokenGetType", toks[1], 0) & 0xff,
        Ty::String as u32
    );
    // The float comes back in ST(0); eax is not part of it.
    let (kept, cpu) = call(&mut e, "ScriptTokenGetFloat", toks[0], 0, &[]).expect("float");
    assert_eq!(kept, 0xeeee_eeee);
    assert_eq!(cpu.fpu.st(0).store64(), 2.5);
    assert_eq!(eax(&mut e, "ScriptTokenGetBool", toks[0], 0) & 0xff, 1);
    assert_eq!(eax(&mut e, "ScriptTokenGetBool", toks[2], 0) & 0xff, 0);
    let can =
        |e: &mut Engine, t: u32, to: Ty| eax(e, "ScriptTokenCanConvertTo", t, to as u32) & 0xff;
    assert_eq!(can(&mut e, toks[0], Ty::Number), 1);
    assert_eq!(can(&mut e, toks[0], Ty::String), 0);
    assert_eq!(can(&mut e, toks[1], Ty::String), 1);
    assert_eq!(can(&mut e, toks[1], Ty::Array), 0);
    assert_eq!(
        eax(&mut e, "ScriptTokenCanConvertTo", toks[1], 200) & 0xff,
        0,
        "no such type"
    );
    let _ = ev;
}

#[test]
fn a_tokens_string_is_a_guest_copy_and_empty_for_a_token_without_one() {
    let mut e = engine();
    let (ev, toks) = extracted(&mut e, &[string("Sec:Key"), number(1.0)]);
    let at = eax(&mut e, "ScriptTokenGetString", toks[0], 0);
    assert_eq!(cstr(&e, at), "Sec:Key");
    let none = eax(&mut e, "ScriptTokenGetString", toks[1], 0);
    assert_ne!(none, 0, "never null");
    assert_eq!(cstr(&e, none), "");
    let _ = ev;
}

#[test]
fn form_array_variable_and_pair_tokens() {
    let mut e = engine();
    e.register_double(crate::interfaces::LOOKUP_FORM, |_, a| Ret {
        eax: 0x0310_0000 + a[0],
        ..Ret::default()
    });
    let (ev, _) = extracted(&mut e, &[]);
    let form = inject(&mut e, ev, Tok::Form(0x14));
    assert_eq!(
        eax(&mut e, "ScriptTokenGetType", form, 0) & 0xff,
        Ty::Form as u32
    );
    assert_eq!(eax(&mut e, "ScriptTokenGetFormID", form, 0), 0x14);
    assert_eq!(eax(&mut e, "ScriptTokenGetTESForm", form, 0), 0x0310_0014);
    let array = inject(&mut e, ev, Tok::Array(7));
    assert_eq!(eax(&mut e, "ScriptTokenGetArrayID", array, 0), 7);
    assert_eq!(eax(&mut e, "ScriptTokenGetArrayID", form, 0), 0);
    let var = inject(
        &mut e,
        ev,
        Tok::Var {
            ty: Ty::NumericVar,
            local: 0x0300_5000,
            var_type: 0,
            ref_idx: 0,
            var_idx: 1,
            string: 0,
        },
    );
    assert_eq!(eax(&mut e, "ScriptTokenGetScriptVar", var, 0), 0x0300_5000);
    assert_eq!(eax(&mut e, "ScriptTokenGetScriptVar", form, 0), 0);
    // A pair: two token handles in guest memory, each a token of its own.
    let pair = inject(
        &mut e,
        ev,
        Tok::Pair(
            Box::new(Tok::Str(b"key".to_vec())),
            Box::new(Tok::number(9.0)),
        ),
    );
    assert_eq!(
        eax(&mut e, "ScriptTokenGetType", pair, 0) & 0xff,
        Ty::Pair as u32
    );
    let at = eax(&mut e, "ScriptTokenGetPair", pair, 0);
    let (left, right) = (e.mem.u32(at), e.mem.u32(at + 4));
    let s = eax(&mut e, "ScriptTokenGetString", left, 0);
    assert_eq!(cstr(&e, s), "key");
    let (_, cpu) = call(&mut e, "ScriptTokenGetFloat", right, 0, &[]).expect("float");
    assert_eq!(cpu.fpu.st(0).store64(), 9.0);
    assert_eq!(
        eax(&mut e, "ScriptTokenGetPair", form, 0),
        0,
        "null unless a pair"
    );
    // The halves are not arguments.
    assert_eq!(eax(&mut e, "GetNumArgs", ev, 0) & 0xff, 4);
}

#[test]
fn actor_value_and_animation_group_take_a_number_and_say_so_for_a_name() {
    let mut e = engine();
    let (_, toks) = extracted(&mut e, &[number(5.0), number(300.0), string("Strength")]);
    assert_eq!(eax(&mut e, "ScriptTokenGetActorValue", toks[0], 0), 5);
    assert_eq!(
        eax(&mut e, "ScriptTokenGetActorValue", toks[1], 0),
        256,
        "no actor value"
    );
    assert_eq!(eax(&mut e, "ScriptTokenGetAnimationGroup", toks[0], 0), 5);
    for name in ["ScriptTokenGetActorValue", "ScriptTokenGetAnimationGroup"] {
        let r = call(&mut e, name, toks[2], 0, &[]).map(|r| r.0);
        assert!(
            matches!(&r, Err(Stop::Missing(m)) if m.contains(name) && m.contains("name")),
            "{r:?}"
        );
    }
    let r = call(&mut e, "ScriptTokenGetSlice", toks[0], 0, &[]).map(|r| r.0);
    assert_eq!(
        r,
        Err(Stop::Missing(
            "ExpressionEvaluatorUtils.ScriptTokenGetSlice".into()
        ))
    );
}

#[test]
fn an_element_of_a_token_and_a_result_from_an_element() {
    let mut e = engine();
    let (ev, toks) = extracted(&mut e, &[number(2.5), string("abc")]);
    // ScriptTokenGetElement: 16 bytes, the value then the type (1 number, 3 string).
    eax(&mut e, "ScriptTokenGetElement", toks[0], SCRATCH);
    assert_eq!((e.mem.f64(SCRATCH), e.mem.u8(SCRATCH + 8)), (2.5, 1));
    eax(&mut e, "ScriptTokenGetElement", toks[1], SCRATCH + 16);
    assert_eq!(e.mem.u8(SCRATCH + 24), 3);
    assert_eq!(cstr(&e, e.mem.u32(SCRATCH + 16)), "abc");
    // AssignCommandResultFromElement with the number element: the command's result.
    eax(&mut e, "AssignCommandResultFromElement", ev, SCRATCH);
    assert_eq!(e.mem.f64(RESULT), 2.5);
    // An element of no type assigns nothing.
    e.mem.write(SCRATCH + 32, &[0; 16]);
    eax(&mut e, "AssignCommandResultFromElement", ev, SCRATCH + 32);
    assert_eq!(e.mem.f64(RESULT), 2.5);
    // SetExpectedReturnType takes an evaluator and a type; with no evaluator running above
    // the command there is nothing to set, and a wild handle is the plugin's fault.
    eax(&mut e, "SetExpectedReturnType", ev, 2);
    assert!(call(&mut e, "SetExpectedReturnType", 0x1234, 2, &[]).is_err());
}

#[test]
fn extract_args_v_writes_each_argument_to_its_pointer() {
    let mut e = engine();
    let words = command(&mut e, &[number(2.5), string("abc")]);
    let (ev, _) = call(&mut e, "CreateExpressionEvaluator", 0, 0, &words).expect("creates");
    // The list: a `double *`, then a `const char **`.
    let (list, d, s) = (SCRATCH, SCRATCH + 0x40, SCRATCH + 0x48);
    e.mem.set_u32(list, d);
    e.mem.set_u32(list + 4, s);
    assert_eq!(eax(&mut e, "ExtractArgsV", ev, list) & 0xff, 1);
    assert_eq!(e.mem.f64(d), 2.5);
    assert_eq!(cstr(&e, e.mem.u32(s)), "abc");
    // An array argument: xNVSE hands out its own object, the host has none; the call says so.
    let (ev, _) = extracted(&mut e, &[]);
    inject(&mut e, ev, Tok::Array(3));
    assert_eq!(
        write_args(&mut e, ev, list),
        Err(Stop::Missing(
            "ExpressionEvaluatorUtils.ExtractArgsV for an array or slice argument".into()
        ))
    );
}

#[test]
fn report_error_formats_into_the_evaluators_errors_and_destroy_ends_the_handles() {
    let mut e = engine();
    let (ev, toks) = extracted(&mut e, &[number(1.0)]);
    let fmt = SCRATCH + 0x100;
    e.mem.write(fmt, b"bad value %d in %s\0");
    e.mem.write(SCRATCH + 0x140, b"so7.ini\0");
    e.mem.set_u32(SCRATCH + 0x180, 42);
    e.mem.set_u32(SCRATCH + 0x184, SCRATCH + 0x140);
    call(&mut e, "ReportError", ev, fmt, &[SCRATCH + 0x180]).expect("reports");
    assert_eq!(
        made(&mut e, ev).expect("alive").ev.errors,
        ["bad value 42 in so7.ini"]
    );
    let string = eax(&mut e, "ScriptTokenGetString", toks[0], 0);
    assert_ne!(string, 0);
    eax(&mut e, "DestroyExpressionEvaluator", ev, 0);
    // The evaluator and its tokens are gone: a use after that is the plugin's fault, as a
    // freed pointer would be.
    for (name, handle) in [
        ("GetNumArgs", ev),
        ("ScriptTokenGetType", toks[0]),
        ("DestroyExpressionEvaluator", ev),
        ("ScriptTokenGetType", 0),
        ("ExtractArgsEval", 0x0300_0000),
    ] {
        let r = call(&mut e, name, handle, 0, &[]).map(|r| r.0);
        assert_eq!(
            r,
            Err(Stop::Fault {
                addr: handle,
                write: false
            }),
            "{name}"
        );
    }
    // Its slot is free for the next one.
    let words = command(&mut e, &[]);
    let (again, _) = call(&mut e, "CreateExpressionEvaluator", 0, 0, &words).expect("creates");
    assert_eq!(again, ev);
}

/// The conventions, from guest code as a plugin's `PluginExpressionEvaluator` makes the calls:
/// `CreateExpressionEvaluator` is `__stdcall` with eight words, the others `__fastcall`.
#[test]
fn the_table_is_called_from_plugin_code_with_its_conventions() {
    let mut e = engine();
    let words = command(&mut e, &[number(6.5)]);
    let table = SCRATCH + 0x200;
    init(&mut e, &[table]).expect("fills");
    let out = SCRATCH + 0x300;
    let entry = |i: u32| e.mem.u32(table + 4 * i);
    let (create, extract, nth, float, destroy) = (entry(0), entry(2), entry(4), entry(6), entry(1));
    // mov esi, esp
    let mut code = vec![0x89, 0xe6];
    // push the eight words, last first; mov eax, create; call eax  (the callee pops them)
    for w in words.iter().rev() {
        code.push(0x68);
        code.extend_from_slice(&w.to_le_bytes());
    }
    let call_abs = |code: &mut Vec<u8>, at: u32| {
        code.push(0xb8);
        code.extend_from_slice(&at.to_le_bytes());
        code.extend_from_slice(&[0xff, 0xd0]);
    };
    call_abs(&mut code, create);
    // mov edi, eax (the evaluator); mov ecx, edi; call extract
    code.extend_from_slice(&[0x89, 0xc7, 0x89, 0xf9]);
    call_abs(&mut code, extract);
    // mov ecx, edi; xor edx, edx; call nth  -> eax the token
    code.extend_from_slice(&[0x89, 0xf9, 0x31, 0xd2]);
    call_abs(&mut code, nth);
    // mov ecx, eax; call float; fstp qword [out]
    code.extend_from_slice(&[0x89, 0xc1]);
    call_abs(&mut code, float);
    code.extend_from_slice(&[0xdd, 0x1d]);
    code.extend_from_slice(&out.to_le_bytes());
    // mov ecx, edi; call destroy
    code.extend_from_slice(&[0x89, 0xf9]);
    call_abs(&mut code, destroy);
    // mov eax, esi; sub eax, esp; ret   (0 when every call left the stack as it found it)
    code.extend_from_slice(&[0x89, 0xf0, 0x29, 0xe0, 0xc3]);
    e.mem.write(CODE, &code);
    assert_eq!(call_guest(&mut e, 0, CODE, &[]), Ok(0));
    assert_eq!(e.mem.f64(out), 6.5);
    assert!(evals(&mut e).made.iter().all(Option::is_none));
}

/// The compile side: a command registered with the marker `Cmd_Expression_Plugin_Parse` gets the
/// engine's expression parser, as xNVSE's `RegisterCommand` gives it `Cmd_Expression_Parse`; a
/// command with a parser of its own, or none, does not.
#[test]
fn a_command_with_the_expression_marker_is_parsed_by_the_expression_parser() {
    let mut e = engine();
    state(&mut e).running.push(0);
    let info = |e: &mut Engine, at: u32, name: &[u8], parse: u32| {
        e.mem.write(at + 0x40, name);
        e.mem.write(at + 0x60, b"\0");
        for (off, word) in [
            (0u32, at + 0x40),
            (4, at + 0x60),
            (0xc, at + 0x60),
            (0x1c, parse),
        ] {
            e.mem.set_u32(at + off, word);
        }
        crate::register(e, at, nvse::table::Returns::Default).expect("registers")
    };
    assert_eq!(
        info(&mut e, SCRATCH, b"HasINISetting_Cached\0", 0x0800_0000),
        1
    );
    assert_eq!(info(&mut e, SCRATCH + 0x100, b"PlainCommand\0", 0), 1);
    let parse = |e: &Engine, opcode: u32| e.mem.u32(nvse::table::record_of(e, opcode) + 0x1c);
    assert_eq!(parse(&e, 0x3900), nvse::table::EXPRESSION_PARSE);
    assert_ne!(parse(&e, 0x3901), nvse::table::EXPRESSION_PARSE);
}
