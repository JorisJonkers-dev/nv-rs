// SPDX-License-Identifier: GPL-3.0-only
//! AnhNVSE's string commands (`AnhNVSE/functions/fn_strings.h`, the key names of
//! `AnhNVSE/misc/scancodes.h`). Each answers a new string variable owned by the calling script's
//! mod, as `NVSEStringVarInterface::Assign` makes it.

use crate::arrays::elements;
use engine_core::prelude::*;
use nvse::commands::string::assign_to_string_var;
use nvse::commands::Read;
use nvse::vars::Data;
use nvse::{handled, CommandArgs};

/// `ScanCodes` (`misc/scancodes.h`): a key's name by its DirectInput scan code (and the mouse
/// buttons and wheel from 256), in the file's order.
pub const SCAN_CODES: &[(i32, &str)] = &[
    (1, "Escape"),
    (2, "1"),
    (3, "2"),
    (4, "3"),
    (5, "4"),
    (6, "5"),
    (7, "6"),
    (8, "7"),
    (9, "8"),
    (10, "9"),
    (11, "0"),
    (12, "-"),
    (13, "="),
    (14, "Backspace"),
    (15, "Tab"),
    (16, "Q"),
    (17, "W"),
    (18, "E"),
    (19, "R"),
    (20, "T"),
    (21, "Y"),
    (22, "U"),
    (23, "I"),
    (24, "O"),
    (25, "P"),
    (26, "Left Bracket"),
    (27, "Right Bracket"),
    (28, "Enter"),
    (29, "Left Control"),
    (30, "A"),
    (31, "S"),
    (32, "D"),
    (33, "F"),
    (34, "G"),
    (35, "H"),
    (36, "J"),
    (37, "K"),
    (38, "L"),
    (39, ";"),
    (40, "'"),
    (41, "~"),
    (42, "Left Shift"),
    (43, "Back Slash"),
    (44, "Z"),
    (45, "X"),
    (46, "C"),
    (47, "V"),
    (48, "B"),
    (49, "N"),
    (50, "M"),
    (51, "Comma"),
    (52, "Period"),
    (53, "Forward Slash"),
    (54, "Right Shift"),
    (55, "NUM *"),
    (56, "Left Alt"),
    (57, "Spacebar"),
    (58, "Caps Lock"),
    (59, "F1"),
    (60, "F2"),
    (61, "F3"),
    (62, "F4"),
    (63, "F5"),
    (64, "F6"),
    (65, "F7"),
    (66, "F8"),
    (67, "F9"),
    (68, "F10"),
    (69, "Num Lock"),
    (70, "Scroll Lock"),
    (71, "NUM7"),
    (72, "NUM8"),
    (73, "NUM9"),
    (74, "NUM Minus"),
    (75, "NUM4"),
    (76, "NUM5"),
    (77, "NUM6"),
    (78, "NUM Plus"),
    (79, "NUM1"),
    (80, "NUM2"),
    (81, "NUM3"),
    (82, "NUM0"),
    (83, "NUM Period"),
    (87, "F11"),
    (88, "F12"),
    (156, "NUM Enter"),
    (157, "Right Control"),
    (181, "NUM_Slash"),
    (184, "Right Alt"),
    (199, "Home"),
    (200, "Up Arrow"),
    (201, "PgUp"),
    (203, "Left Arrow"),
    (205, "Right Arrow"),
    (207, "End"),
    (208, "Down Arrow"),
    (209, "PgDown"),
    (210, "Insert"),
    (211, "Delete"),
    (256, "Left Mouse Button"),
    (257, "Right Mouse Button"),
    (258, "Middle Mouse Button"),
    (259, "Mouse Button 3"),
    (260, "Mouse Button 4"),
    (261, "Mouse Button 5"),
    (262, "Mouse Button 6"),
    (263, "Mouse Button 7"),
    (264, "Mouse Wheel Up"),
    (265, "Mouse Wheel Down"),
];

/// A string command: the read arguments to the new string, the result 0 first.
fn string_command(e: &mut Engine, w: &[u32], f: impl FnOnce(&mut Engine, &Read) -> Vec<u8>) -> Ret {
    let a = CommandArgs::new(w);
    a.set_result(e, 0.0);
    let read = Read::of(e, &a);
    if read.ok {
        let text = f(e, &read);
        assign_to_string_var(e, &a, &text);
    }
    handled(true)
}

// Translated from AnhNVSE (anhatthezoo/AnhNVSE at b9d79b2), functions/fn_strings.h:
// Cmd_ScancodeToChar_Execute. The table is compared by the code's decimal text, which is a
// comparison of the numbers. A code not in the table leaves AnhNVSE's `tempChar` pointer
// uninitialised and assigns whatever it points at; here it assigns the empty string.
pub fn scancode_name(code: i32) -> &'static str {
    SCAN_CODES
        .iter()
        .rev()
        .find(|(c, _)| *c == code)
        .map_or("", |(_, n)| n)
}
pub fn cmd_scancode_to_char(e: &mut Engine, w: &[u32]) -> Ret {
    string_command(e, w, |_, r| {
        scancode_name(r.int(0, 0) as i32).as_bytes().to_vec()
    })
}

/// `source` padded at its end with `pad`, repeated and cut, to `length` bytes, by the rules of
/// [`crate::commands::pad_start`] (its mirror: Cmd_Sv_PadEnd_Execute appends where
/// Cmd_Sv_PadStart_Execute inserts).
pub fn pad_end(source: &[u8], length: i32, pad: &[u8]) -> Vec<u8> {
    let length = usize::try_from(length)
        .unwrap_or(0)
        .min(crate::commands::LONGEST);
    if pad.is_empty() || source.len() >= length {
        return source.to_vec();
    }
    let mut out = source.to_vec();
    out.extend(pad.iter().copied().cycle().take(length - source.len()));
    out
}
pub fn cmd_sv_pad_end(e: &mut Engine, w: &[u32]) -> Ret {
    string_command(e, w, |_, r| {
        pad_end(&r.text(0), r.int(1, 0) as i32, &r.text(2))
    })
}

// Translated from AnhNVSE (b9d79b2), functions/fn_strings.h: Cmd_Sv_Capitalize_Execute: the
// first character through `toupper` in the C locale (only `a` to `z` change).
pub fn capitalize(text: &[u8]) -> Vec<u8> {
    let mut out = text.to_vec();
    if let Some(first) = out.first_mut() {
        *first = first.to_ascii_uppercase();
    }
    out
}
pub fn cmd_sv_capitalize(e: &mut Engine, w: &[u32]) -> Ret {
    string_command(e, w, |_, r| capitalize(&r.text(0)))
}

/// `std::to_string(double)` as MSVC's runtime writes it (`%f`): six decimals, `inf` and `-inf`,
/// `nan` for a NaN with the sign bit clear and `-nan(ind)` for one with it set.
pub fn to_string_f(v: f64) -> String {
    if v.is_nan() {
        return if v.is_sign_negative() {
            "-nan(ind)".into()
        } else {
            "nan".into()
        };
    }
    if v.is_infinite() {
        return if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    format!("{v:.6}")
}

// Translated from AnhNVSE (b9d79b2), functions/fn_strings.h: Cmd_ArrayToString_Execute. Each
// number in `%f` form, and of each string only its first character (`str.push_back(*el.str)`);
// forms and arrays add nothing. An empty string adds its terminating zero, so the text the
// variable receives (`str.c_str()`) ends there.
pub fn array_to_string(items: &[Data]) -> Vec<u8> {
    let mut out = Vec::new();
    for d in items {
        match d {
            Data::Number(n) => out.extend_from_slice(to_string_f(*n).as_bytes()),
            Data::Str(s) => out.push(s.first().copied().unwrap_or(0)),
            _ => {}
        }
    }
    if let Some(end) = out.iter().position(|&b| b == 0) {
        out.truncate(end);
    }
    out
}
pub fn cmd_array_to_string(e: &mut Engine, w: &[u32]) -> Ret {
    string_command(e, w, |e, r| {
        let items = elements(e, r.int(0, 0));
        array_to_string(&items)
    })
}
