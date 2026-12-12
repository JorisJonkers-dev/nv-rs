// SPDX-License-Identifier: GPL-3.0-only
//! Tests of the script flow commands: `Label`, `Goto`, `ForEach`, `continue`, `break`, `Function`,
//! `SetFunctionValue`, `GetCallingScript`, `CallFunctionCond` and the `Call*` timers. Each runs
//! through its opcode's record, as `EvaluateLine` does, and checks the offset, loop or call it
//! moves, against xNVSE 6.4.9 at the pinned commit 3ff1e21d (`Commands_Scripting.cpp`,
//! `Loops.cpp`, `Commands_Script.cpp`, `Hooks_Gameplay.cpp`, `FunctionScripts.cpp`).

use crate::commands::test_support::*;
use crate::functions;
use crate::tick::TICK;
use crate::vars::{self, Key};
use crate::Nvse;
use engine_core::prelude::*;

/// Function scripts A, B and C, their data at `+0x100`, and the guest memory they keep.
const AREA: u32 = 0x0400_0000;
const FN_A: u32 = AREA;
const FN_B: u32 = AREA + 0x1000;
const FN_C: u32 = AREA + 0x2000;
const LOCALS: u32 = AREA + 0x6000;
/// Non-zero: the script that runs asks `GetCallingScript` first, into `CALLER_CELL`.
const PROBE: u32 = AREA + 0x7f00;
const CALLER_CELL: u32 = AREA + 0x7f08;
/// Runs of A, B and C, one word each (by the 0x1000 block the script is in).
const RUNS: u32 = AREA + 0x7f20;
/// The line runner and its length word, as `EvaluateLine` gets them.
const RUNNER: u32 = 0x0300_d000;
const LENGTH: u32 = 0x0300_d100;
/// The words `base_evaluate` reads for the line's command.
const LINE_WORDS: u32 = 0x0300_e000;

/// The game's time and menu globals `tick` reads (`tick.rs`).
const TIME_GLOBAL: u32 = 0x011f_6394;
const VATS_TIME_MULT: u32 = 0x009c_8cc0;
const MENU_MODE: u32 = 0x0070_2360;
const START_MENU: u32 = 0x011d_aac0;
const CONSOLE_INSTANCE: u32 = 0x0071_b160;
const LOOKUP_FORM: u32 = 0x0048_39c0;
const FIND_FIRST_FILE: u32 = 0x00fd_f070;

fn nothing(_: &mut Engine, _: &[u32]) -> Ret {
    Ret::default()
}

fn none_found(_: &mut Engine, _: &[u32]) -> Ret {
    Ret {
        eax: u32::MAX,
        ..Ret::default()
    }
}

fn one(_: &mut Engine, _: &[u32]) -> Ret {
    Ret {
        st0: 1.0,
        ..Ret::default()
    }
}

fn runs_of(script: u32) -> u32 {
    RUNS + 4 * ((script - AREA) >> 12)
}

/// The tokens of xNVSE's bytecode (`ExpressionEvaluator`), as the other test files write them.
fn num(v: f64) -> Vec<u8> {
    let mut b = vec![b'Z'];
    b.extend_from_slice(&v.to_le_bytes());
    b
}
fn script_ref(index: u16) -> Vec<u8> {
    let mut b = vec![b'R'];
    b.extend_from_slice(&index.to_le_bytes());
    b
}
fn expression(tokens: &[Vec<u8>]) -> Vec<u8> {
    let body = tokens.concat();
    let mut b = (body.len() as u16 + 2).to_le_bytes().to_vec();
    b.extend(body);
    b
}

/// Runs `opcode` as one script line through `EvaluateLine`: its data `body` at `DATA + 4` and the
/// line's length word `body.len() + pad`, the runner and length of [`line_engine`].
fn evaluate(e: &mut Engine, opcode: u32, body: &[u8], pad: usize) {
    e.mem.set_u16(DATA, opcode as u16);
    e.mem.set_u16(DATA + 2, (body.len() + pad) as u16);
    e.mem.write(DATA + 4, body);
    e.mem.set_u32(OFFSET, 4);
    let record = crate::table::record_of(e, opcode);
    let words = [
        e.mem.u32(record + 0x14),
        DATA,
        0,
        0,
        SCRIPT,
        LIST,
        RESULT,
        OFFSET,
    ];
    for (i, w) in words.iter().enumerate() {
        e.mem.set_u32(LINE_WORDS + 4 * i as u32, *w);
    }
    e.mem.set_u32(LINE_WORDS + 0x20, e.mem.u32(record + 0x18));
    e.call(
        crate::context::EVALUATE_LINE.addr(),
        &[RUNNER, SCRIPT, opcode, 0, LENGTH, 4, 0, 1, 0, 0],
    );
}

/// `EvaluateLine`'s stand-in: calls the command whose words are at [`LINE_WORDS`].
fn base_evaluate(e: &mut Engine, _: &[u32]) -> Ret {
    let words: Vec<u32> = (0..8).map(|i| e.mem.u32(LINE_WORDS + 4 * i)).collect();
    let execute = e.mem.u32(LINE_WORDS + 0x20);
    e.call(execute, &words)
}

/// A script line's compiled arguments: the count word, then the arguments.
fn args(list: &[Vec<u8>]) -> Vec<u8> {
    let mut b = (list.len() as u16).to_le_bytes().to_vec();
    b.extend(list.concat());
    b
}

fn line_engine() -> Engine {
    let mut e = engine_with_table();
    e.mem.set_u32(SCRIPT + 0xc, 0x0500_0d00);
    for addr in [0x005e_0d20, 0x005e_1160, 0x005e_13a0] {
        e.register(addr, nothing);
    }
    e.register(crate::context::EVALUATE_LINE.addr(), base_evaluate);
    crate::context::install(&mut e);
    e.mem.set_u32(LENGTH, 100);
    e
}

/// A `Label`, then a `Goto` to it from a longer line: the runner moves back by the difference of
/// the two lines' ends, and the goto's offset word is past its own arguments. A goto to a label
/// that was never set changes nothing. (Commands_Scripting.cpp: Cmd_Label_Execute, Cmd_Goto_Execute).
#[test]
fn goto_moves_the_runner_to_the_label_the_line_set() {
    let mut e = line_engine();
    let label = args(&[n_arg(5)]);
    evaluate(&mut e, 0x149e, &label, 0);
    // `Label 5` ends its line at 4 + its length word (the label's offset): 4 + 7.
    let label_end = 4 + label.len() as u32;
    let goto = args(&[n_arg(5)]);
    evaluate(&mut e, 0x149f, &goto, 4);
    let goto_end = 4 + (goto.len() + 4) as u32;
    assert_eq!(e.mem.u32(OFFSET), goto_end, "past the goto's arguments");
    assert_eq!(
        e.mem.u32(LENGTH),
        (100 + label_end).wrapping_sub(goto_end),
        "the runner moved to the label"
    );
    e.mem.set_u32(LENGTH, 100);
    evaluate(&mut e, 0x149f, &args(&[n_arg(9)]), 0);
    assert_eq!(e.mem.u32(LENGTH), 100, "no label 9: no move");
}

fn n_arg(v: i32) -> Vec<u8> {
    let mut b = vec![b'n'];
    b.extend_from_slice(&v.to_le_bytes());
    b
}

/// A `ForEach` over an array's elements: the loop's variable holds the iterator, whose `value`
/// takes each element in turn as `continue` moves on; past the last element the loop ends and
/// the runner goes to its end. (Commands_Scripting.cpp: ForEach, Cmd_Continue_Execute; Loops.cpp: ArrayIterLoop::UpdateIterator, LoopManager::Continue).
#[test]
fn foreach_steps_the_iterator_through_the_elements_and_continue_moves_on() {
    let mut e = line_engine();
    let iter_local = add_local(&mut e, 1, "fIter", 0.0);
    let arr_local = add_local(&mut e, 2, "aArr", 0.0);
    let arr = vars::create_array(&mut e, vars::KEY_NUMBER, true, 5);
    for (i, v) in [5.0, 6.0, 7.0].into_iter().enumerate() {
        vars::set_element(&mut e, arr, &Key::Number(i as f64), vars::Value::Number(v));
    }
    e.mem.set_f64(arr_local + 8, f64::from(arr));
    // The end offset 0x40, the count, then `fIter <- aArr` (`<-` is operator 26).
    let mut body = 0x40u32.to_le_bytes().to_vec();
    body.push(1);
    body.extend(expression(&[var(3, 1), var(3, 2), vec![26]]));
    evaluate(&mut e, 0x153d, &body, 0);
    let iter = e.mem.f64(iter_local + 8) as u32;
    assert_ne!(iter, 0, "the loop variable holds the iterator");
    assert_eq!(iterator_value(&mut e, iter), 5.0);
    assert_eq!(e.mem.u32(LENGTH), 100, "not empty: no jump");
    let mut seen = vec![iterator_value(&mut e, iter)];
    for _ in 0..2 {
        evaluate(&mut e, 0x153e, &[], 0);
        seen.push(iterator_value(&mut e, iter));
    }
    assert_eq!(seen, [5.0, 6.0, 7.0]);
    // Past the last element `continue` breaks: the loop is gone and the runner is at its end. The
    // two `continue`s to an element each moved the runner back to the loop's start, past the
    // header (4 + 5 + the 15-byte expression): 100 + 2 * (24 - 4) + (0x40 - 4).
    evaluate(&mut e, 0x153e, &[], 0);
    assert_eq!(e.mem.u32(LENGTH), 100 + 2 * (24 - 4) + (0x40 - 4));
    assert_eq!(call(&mut e, 0x153c, 0, &[]).0, 0, "no loop left for `loop`");
}

fn var(var_type: u8, idx: u16) -> Vec<u8> {
    let mut b = vec![b'V', var_type, 0, 0];
    b.extend_from_slice(&idx.to_le_bytes());
    b
}

/// The `value` element of an iterator array (`ArrayIterLoop::UpdateIterator`).
fn iterator_value(e: &mut Engine, iter: u32) -> f64 {
    match vars::get_element(e, iter, &Key::Str(b"value".to_vec())).map(|x| x.data) {
        Some(vars::Data::Number(n)) => n,
        _ => f64::NAN,
    }
}

/// `break` inside a `ForEach` takes the loop away at once: the runner goes to the loop's end and
/// a later `loop` finds no loop. (Loops.cpp: LoopManager::Break).
#[test]
fn break_leaves_the_loop_at_its_end() {
    let mut e = line_engine();
    let arr_local = add_local(&mut e, 2, "aArr", 0.0);
    add_local(&mut e, 1, "fIter", 0.0);
    let arr = vars::create_array(&mut e, vars::KEY_NUMBER, true, 5);
    vars::set_element(&mut e, arr, &Key::Number(0.0), vars::Value::Number(5.0));
    vars::set_element(&mut e, arr, &Key::Number(1.0), vars::Value::Number(6.0));
    e.mem.set_f64(arr_local + 8, f64::from(arr));
    let mut body = 0x40u32.to_le_bytes().to_vec();
    body.push(1);
    body.extend(expression(&[var(3, 1), var(3, 2), vec![26]]));
    evaluate(&mut e, 0x153d, &body, 0);
    assert_eq!(e.mem.u32(LENGTH), 100, "not empty: no jump");
    evaluate(&mut e, 0x153f, &[], 0);
    assert_eq!(e.mem.u32(LENGTH), 100 + 0x40 - 4, "to the loop's end");
    assert_eq!(call(&mut e, 0x153c, 0, &[]).0, 0, "the loop is gone");
}

/// A function script of no parameters: its `Begin Function` header, then (at its data `+0x40`)
/// the body `SetFunctionValue` runs.
fn define(e: &mut Engine, script: u32, id: u32, body: &[u8]) {
    let data = script + 0x100;
    let mut d = vec![0x1d, 0, 0, 0, 0x10, 0, 8, 0, 0x0d, 0, 0, 0, 0, 0, 1, 0];
    d.resize(0x40, 0);
    d.extend_from_slice(body);
    e.mem.write(data, &d);
    e.mem.set_u32(script + 0xc, id);
    e.mem.set_u8(script + 4, 0x11);
    e.mem.set_u32(script + 0x30, data);
    e.mem.set_u32(script + 0x20, d.len() as u32);
}

/// A body that sets the function's value to `v`: a count of one and that expression.
fn returns(v: f64) -> Vec<u8> {
    [vec![1u8], expression(&[num(v)])].concat()
}

/// Changes what a function script returns from its next run on.
fn set_return(e: &mut Engine, script: u32, v: f64) {
    let data = functions::script_data(e, script);
    e.mem.write(data + 0x40, &returns(v));
}

/// `Script::Execute` for the function scripts: counts the run; with [`PROBE`] set, the script asks
/// `GetCallingScript` first (into [`CALLER_CELL`]); then its `SetFunctionValue` runs.
fn execute(e: &mut Engine, a: &[u32]) -> Ret {
    let (script, this_obj, list, containing) = (a[0], a[1], a[2], a[3]);
    let runs = runs_of(script);
    e.mem.set_u32(runs, e.mem.u32(runs) + 1);
    let data = functions::script_data(e, script);
    if e.mem.u32(PROBE) != 0 {
        let record = crate::table::record_of(e, 0x1538);
        let (params, handler) = (e.mem.u32(record + 0x14), e.mem.u32(record + 0x18));
        e.call(
            handler,
            &[
                params,
                data,
                this_obj,
                containing,
                script,
                list,
                CALLER_CELL,
                CALLER_CELL + 4,
            ],
        );
    }
    let record = crate::table::record_of(e, functions::OP_SET_FUNCTION_VALUE);
    let (params, handler) = (e.mem.u32(record + 0x14), e.mem.u32(record + 0x18));
    e.with_stack(12, |e, f| {
        e.mem.set_u32(f.addr() + 8, 0x40);
        e.call(
            handler,
            &[
                params,
                data,
                this_obj,
                containing,
                script,
                list,
                f.addr(),
                f.addr() + 8,
            ],
        );
    });
    Ret::default()
}

/// A kept event list for each call (the locals `1` and `2` are not used by these bodies).
fn create_event_list(e: &mut Engine, a: &[u32]) -> Ret {
    let list = LOCALS;
    e.mem.set_u32(list, a[0]);
    e.mem.set_u32(list + 0xc, LOCALS + 0x20);
    e.mem.set_u32(LOCALS + 0x20, LOCALS + 0x40);
    e.mem.set_u32(LOCALS + 0x24, 0);
    e.mem.set_u32(LOCALS + 0x40, 1);
    Ret {
        eax: list,
        ..Ret::default()
    }
}

/// `LookupFormByID` over the function scripts (their id at `+0xC`).
fn lookup(e: &mut Engine, a: &[u32]) -> Ret {
    let found = [FN_A, FN_B, FN_C]
        .into_iter()
        .find(|f| a[0] != 0 && a[0] == e.mem.u32(f + 0xc))
        .unwrap_or(0);
    Ret {
        eax: found,
        ..Ret::default()
    }
}

/// The engine the function scripts run in: the user functions' commands and their game stand-ins.
fn function_engine() -> Engine {
    let mut e = engine_with_table();
    e.map(AREA, 0x1_0000);
    e.mem.set_u32(SCRIPT + 0xc, 0x0500_0d00);
    e.register(LOOKUP_FORM, lookup);
    e.register(functions::SCRIPT_EXECUTE, execute);
    e.register(functions::CREATE_EVENT_LIST, create_event_list);
    e.register(functions::EVENT_LIST_DESTROY, nothing);
    e.mem.set_u32(functions::FUNCTION_BLOCK_RECORD + 8, 0x0d);
    functions::install(&mut e);
    e
}

/// `Call B` from the calling script, where B asks `GetCallingScript` and then sets its value to 7:
/// the call's answer is 7, and B named the calling script (the script `Call` ran in). (Commands_Script.cpp: Cmd_GetCallingScript_Execute; Commands_Scripting.cpp: Cmd_SetFunctionValue_Execute).
#[test]
fn a_called_function_names_its_caller_and_returns_its_value() {
    let mut e = function_engine();
    define(&mut e, FN_B, 0x0500_0e01, &returns(7.0));
    set_script_ref(&mut e, 1, FN_B);
    e.mem.set_u32(PROBE, 1);
    let call_args = [vec![1u8], expression(&[script_ref(1)]), vec![0u8]].concat();
    e.mem.set_u16(DATA, functions::OP_CALL as u16);
    e.mem.set_u16(DATA + 2, call_args.len() as u16);
    e.mem.write(DATA + 4, &call_args);
    e.mem.set_u32(OFFSET, 4);
    e.mem.set_f64(RESULT, 0.0);
    let record = crate::table::record_of(&e, functions::OP_CALL);
    let (params, execute) = (e.mem.u32(record + 0x14), e.mem.u32(record + 0x18));
    e.call(execute, &[params, DATA, 0, 0, SCRIPT, LIST, RESULT, OFFSET]);
    assert_eq!(e.mem.f64(RESULT), 7.0, "SetFunctionValue's value");
    assert_eq!(
        e.mem.u32(CALLER_CELL),
        0x0500_0d00,
        "the calling script's id"
    );
    assert_eq!(e.mem.u32(runs_of(FN_B)), 1);
}

/// The `Begin Function` block's record (`Function`) answers 1 for a function script: the value
/// `UserFunctionManager::Enter` gives (`FunctionInfo::IsGood`, `FunctionScripts.cpp`).
#[test]
fn function_answers_one_for_a_function_script() {
    let mut e = function_engine();
    define(&mut e, FN_A, 0x0500_0e00, &returns(1.0));
    let record = crate::table::record_of(&e, functions::OP_FUNCTION);
    let handler = e.mem.u32(record + 0x18);
    e.mem.set_f64(RESULT, 9.0);
    e.call(handler, &[0, FN_A + 0x100, 0, 0, FN_A, 0, RESULT, OFFSET]);
    assert_eq!(e.mem.f64(RESULT), 1.0);
}

/// `CallFunctionCond` on a form list of scripts A (answers 0) and B (answers 7): without the
/// break flag both run and the last answer, 7, is the result; with it, A's false answer stops the
/// list at 0 and B does not run. The command form answers 0. (Commands_Scripting.cpp: Cmd_CallFunctionCond_Eval, Cmd_CallFunctionCond_Execute).
#[test]
fn call_function_cond_answers_the_last_script_of_its_list() {
    let mut e = function_engine();
    define(&mut e, FN_A, 0x0500_0e00, &returns(0.0));
    define(&mut e, FN_B, 0x0500_0e01, &returns(7.0));
    // A list form: its `tList` at `+0x18` has its head node inline (the first form, then the
    // next node's address at `+0x1c`); the next node is (form, next).
    let list_form = AREA + 0x9000;
    let node_b = AREA + 0x9100;
    e.mem.set_u32(list_form + 0x18, FN_A);
    e.mem.set_u32(list_form + 0x1c, node_b);
    e.mem.set_u32(node_b, FN_B);
    e.mem.set_u32(node_b + 4, 0);
    assert_eq!(call(&mut e, 0x1636, 0, &[]), (1, 0.0), "the command form");
    assert_eq!(condition_value(&mut e, 0x1636, 0, list_form, 0), 7.0);
    assert_eq!(e.mem.u32(runs_of(FN_A)), 1);
    assert_eq!(e.mem.u32(runs_of(FN_B)), 1);
    assert_eq!(condition_value(&mut e, 0x1636, 0, list_form, 1), 0.0);
    assert_eq!(e.mem.u32(runs_of(FN_A)), 2, "A ran again");
    assert_eq!(e.mem.u32(runs_of(FN_B)), 1, "B did not run after A's false");
}

// ---- the delayed calls (tick.rs) ----

/// Runs `opcode` with expression arguments (`tick_tests`' layout), the result it leaves.
fn run_expr(e: &mut Engine, opcode: u32, exprs: &[Vec<u8>]) -> f64 {
    let mut bytes = vec![exprs.len() as u8];
    for x in exprs {
        bytes.extend(expression(std::slice::from_ref(x)));
    }
    e.mem.set_u16(DATA, opcode as u16);
    e.mem.set_u16(DATA + 2, bytes.len() as u16);
    e.mem.write(DATA + 4, &bytes);
    e.mem.set_u32(OFFSET, 4);
    e.mem.set_f64(RESULT, 0.0);
    let record = crate::table::record_of(e, opcode);
    let (params, execute) = (e.mem.u32(record + 0x14), e.mem.u32(record + 0x18));
    e.call(execute, &[params, DATA, 0, 0, SCRIPT, LIST, RESULT, OFFSET]);
    e.mem.f64(RESULT)
}

/// One game frame of `seconds` real seconds.
fn frame(e: &mut Engine, seconds: f32) {
    e.mem.set_f32(TIME_GLOBAL + 0xc, seconds);
    e.site(TICK.addr(), &[]);
}

fn timer_engine() -> Engine {
    let mut e = function_engine();
    for page in [TIME_GLOBAL, START_MENU, 0x011c_3f2c] {
        e.map(page & !0xfff, 0x1000);
    }
    e.register(0x00ec_a7f4, nothing);
    e.register(VATS_TIME_MULT, one);
    e.register(MENU_MODE, nothing);
    e.register(CONSOLE_INSTANCE, nothing);
    e.register(FIND_FIRST_FILE, none_found);
    crate::tick::install(&mut e);
    e
}

/// The condition of the `CallWhile`/`CallWhen` tests: C answers 1 or 0 by its body.
fn timers_with_a_condition() -> Engine {
    let mut e = timer_engine();
    define(&mut e, FN_A, 0x0500_0e00, &returns(1.0));
    define(&mut e, FN_C, 0x0500_0e02, &returns(1.0));
    set_script_ref(&mut e, 1, FN_A);
    set_script_ref(&mut e, 3, FN_C);
    e
}

/// `CallAfterSeconds_OLD 2 A` runs A once at game second 2; `CallForSeconds_OLD 1 A` registered
/// at 2 runs A in each frame before its second (3) is over and is then dropped with no run. (Hooks_Gameplay.cpp: HandleDelayedCall, HandleCallForScripts).
#[test]
fn call_after_seconds_old_and_call_for_seconds_old_run_when_due() {
    let mut e = timers_with_a_condition();
    assert_eq!(
        call(&mut e, 0x1622, 0, &[z_arg(2.0), r_arg(1), n_arg(0)]),
        (1, 1.0)
    );
    frame(&mut e, 0.5);
    frame(&mut e, 1.0);
    assert_eq!(e.mem.u32(runs_of(FN_A)), 0, "not due at 1.5");
    frame(&mut e, 0.5);
    assert_eq!(e.mem.u32(runs_of(FN_A)), 1, "due at 2.0: once");
    frame(&mut e, 5.0);
    assert_eq!(e.mem.u32(runs_of(FN_A)), 1);
    assert!(e.ext::<Nvse>().tick.after.is_empty());
    assert_eq!(
        call(&mut e, 0x1624, 0, &[z_arg(1.0), r_arg(1), n_arg(0)]),
        (1, 1.0)
    );
    for _ in 0..4 {
        frame(&mut e, 0.3);
    }
    // Registered at 2.0 for 3.0: frames at 2.3, 2.6 and 2.9 run it; 3.2 drops it.
    assert_eq!(e.mem.u32(runs_of(FN_A)), 4);
    assert!(e.ext::<Nvse>().tick.for_seconds.is_empty());
}

fn z_arg(v: f64) -> Vec<u8> {
    let mut b = vec![b'z'];
    b.extend_from_slice(&v.to_le_bytes());
    b
}

fn r_arg(index: u16) -> Vec<u8> {
    let mut b = vec![b'r'];
    b.extend_from_slice(&index.to_le_bytes());
    b
}

/// `CallWhile_OLD A C` runs A in each frame while C answers true and is dropped at the first
/// false; `CallWhen_OLD A C` waits for C to answer true, runs A once and is dropped. (Hooks_Gameplay.cpp: HandleCallWhileScripts, HandleCallWhenScripts).
#[test]
fn call_while_old_and_call_when_old_follow_their_condition() {
    let mut e = timers_with_a_condition();
    assert_eq!(call(&mut e, 0x1623, 0, &[r_arg(1), r_arg(3)]), (1, 1.0));
    frame(&mut e, 0.1);
    frame(&mut e, 0.1);
    assert_eq!(e.mem.u32(runs_of(FN_A)), 2);
    set_return(&mut e, FN_C, 0.0);
    frame(&mut e, 0.1);
    assert_eq!(e.mem.u32(runs_of(FN_A)), 2, "C false: no run");
    assert!(
        e.ext::<Nvse>().tick.while_.is_empty(),
        "dropped at the first false"
    );
    set_return(&mut e, FN_C, 0.0);
    assert_eq!(call(&mut e, 0x1637, 0, &[r_arg(1), r_arg(3)]), (1, 1.0));
    frame(&mut e, 0.1);
    assert_eq!(e.mem.u32(runs_of(FN_A)), 2, "waits for C");
    assert_eq!(e.ext::<Nvse>().tick.when.len(), 1);
    set_return(&mut e, FN_C, 1.0);
    frame(&mut e, 0.1);
    assert_eq!(e.mem.u32(runs_of(FN_A)), 3, "ran once");
    assert!(e.ext::<Nvse>().tick.when.is_empty());
    frame(&mut e, 0.1);
    assert_eq!(e.mem.u32(runs_of(FN_A)), 3);
}

/// `CallWhen A C` (the expression form) runs A once, in the first frame C answers true. (Hooks_Gameplay.cpp: HandleCallWhenScripts).
#[test]
fn call_when_runs_the_function_once_when_the_condition_holds() {
    let mut e = timers_with_a_condition();
    set_return(&mut e, FN_C, 0.0);
    let ok = run_expr(&mut e, 0x1644, &[script_ref(1), script_ref(3)]);
    assert_eq!(ok, 1.0);
    frame(&mut e, 0.1);
    assert_eq!(e.mem.u32(runs_of(FN_A)), 0, "C false");
    set_return(&mut e, FN_C, 1.0);
    frame(&mut e, 0.1);
    assert_eq!(e.mem.u32(runs_of(FN_A)), 1);
    frame(&mut e, 0.1);
    assert_eq!(e.mem.u32(runs_of(FN_A)), 1, "not again");
    assert!(e.ext::<Nvse>().tick.when.is_empty());
}

/// `CallWhilePerSeconds 1 A C` with C true: A runs each time a whole second has passed since its
/// last run (game seconds 1.0 and 2.0 in four frames of 0.5). (Hooks_Gameplay.cpp: HandleCallWhilePerSecondsScripts).
#[test]
fn call_while_per_seconds_runs_once_per_interval() {
    let mut e = timers_with_a_condition();
    let ok = run_expr(&mut e, 0x164d, &[num(1.0), script_ref(1), script_ref(3)]);
    assert_eq!(ok, 1.0);
    for _ in 0..4 {
        frame(&mut e, 0.5);
    }
    assert_eq!(e.mem.u32(runs_of(FN_A)), 2);
    assert_eq!(
        e.ext::<Nvse>().tick.while_per_seconds.len(),
        1,
        "still listed"
    );
}

/// The value of a condition-capable command's eval (its record's eval word, `EvalArgs`).
fn condition_value(e: &mut Engine, opcode: u32, this_obj: u32, arg1: u32, arg2: u32) -> f64 {
    let record = crate::table::record_of(e, opcode);
    let eval = e.mem.u32(record + 0x20);
    e.mem.set_f64(RESULT, 99.0);
    e.call(eval, &[this_obj, arg1, arg2, RESULT]);
    e.mem.f64(RESULT)
}
