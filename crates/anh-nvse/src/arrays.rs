// SPDX-License-Identifier: GPL-3.0-only
//! xNVSE's arrays as AnhNVSE reads and makes them through the array interface
//! (`NVSEArrayVarInterface`: `LookupArrayByID`, `GetArraySize`, `GetElements`, `CreateArray`,
//! `AssignCommandResult`), and its three array commands (`AnhNVSE/functions/fn_arrays.h`).

use engine_core::prelude::*;
use nvse::commands::Read;
use nvse::vars::{self, Data, Key, Value};
use nvse::{handled, CommandArgs};

/// Every element of array `id` in the order `GetElements` gives them (the keys' order); none for
/// an id that names no array (`GetArraySize` answers 0 for it).
pub fn elements(e: &mut Engine, id: u32) -> Vec<Data> {
    let Some(keys) = vars::array(e, id).map(|a| a.keys()) else {
        return Vec::new();
    };
    keys.iter()
        .map(|k| {
            vars::get_element(e, id, k)
                .map(|el| el.data)
                .unwrap_or_default()
        })
        .collect()
}

/// `NVSEArrayElement::Number()` of each element: its number, 0 for any other type.
pub fn numbers(e: &mut Engine, id: u32) -> Vec<f64> {
    elements(e, id)
        .iter()
        .map(|d| match d {
            Data::Number(n) => *n,
            _ => 0.0,
        })
        .collect()
}

/// The numeric elements only, each stored into a `float` (`std::vector<float>` in
/// `Cmd_Ar_Min_Execute` and its two siblings).
pub fn numeric_floats(e: &mut Engine, id: u32) -> Vec<f32> {
    elements(e, id)
        .iter()
        .filter_map(|d| match d {
            Data::Number(n) => Some(*n as f32),
            _ => None,
        })
        .collect()
}

/// `CreateArray(elements, n, scriptObj)` of numbers, then `AssignCommandResult`: a packed array
/// owned by the calling script's mod, its id the command's result.
pub fn array_result(e: &mut Engine, a: &CommandArgs, values: &[f64]) {
    let owner = vars::script_mod_index(e, a.script);
    let id = vars::create_array(e, vars::KEY_NUMBER, true, owner);
    for (i, v) in values.iter().enumerate() {
        vars::set_element(e, id, &Key::Number(i as f64), Value::Number(*v));
    }
    a.set_result(e, f64::from(id));
}

/// The first smallest (`std::min_element`, which keeps the first of equals and moves on only
/// when `*it < *best`) or the first largest (`std::max_element`: only when `*best < *it`).
pub fn min_element(v: &[f32]) -> Option<f32> {
    v.iter()
        .copied()
        .reduce(|best, x| if x < best { x } else { best })
}
pub fn max_element(v: &[f32]) -> Option<f32> {
    v.iter()
        .copied()
        .reduce(|best, x| if best < x { x } else { best })
}

/// One of the three commands: `f` over the array's numeric elements. An array with no numeric
/// element (or no array) has no element to answer: AnhNVSE then indexes an empty vector, which
/// reads through a null pointer; here the result stays 0.
fn over_numbers(e: &mut Engine, w: &[u32], f: fn(&[f32]) -> Option<f32>) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if read.ok {
        let v = numeric_floats(e, read.int(0, 0));
        if let Some(x) = f(&v) {
            a.set_result(e, f64::from(x));
        }
    }
    handled(true)
}

// Translated from AnhNVSE (anhatthezoo/AnhNVSE at b9d79b2), functions/fn_arrays.h:
// Cmd_Ar_Min_Execute, Cmd_Ar_Max_Execute, Cmd_Ar_RangeMath_Execute.
pub fn cmd_ar_min(e: &mut Engine, w: &[u32]) -> Ret {
    over_numbers(e, w, min_element)
}
pub fn cmd_ar_max(e: &mut Engine, w: &[u32]) -> Ret {
    over_numbers(e, w, max_element)
}
/// The largest less the smallest, in floats.
pub fn cmd_ar_range_math(e: &mut Engine, w: &[u32]) -> Ret {
    over_numbers(e, w, |v| Some(max_element(v)? - min_element(v)?))
}
