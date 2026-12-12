// SPDX-License-Identifier: GPL-3.0-only
//! `NiGetViewerString` and its ten overloads (Xbox PDB source unit `niviewerstrings`): each makes
//! one line of an object's viewer strings, `"<name> = <value>"` or the class heading.
//!
//! Every one is `cdecl`: it measures the name (the exe's inline `strlen`), allocates the text with
//! `00aa1070` (the name's length plus room for the format's own characters and the value), writes
//! it with `NiSprintf` (`00a305b0`: buffer, size, format, the name, then the value as the format
//! takes it) and answers the text. Neither callee is typed, so both go by address.

use engine_core::ptr::Ptr;
use engine_core::x87::x87_load32;
use engine_core::{args, Engine};

/// `00aa1070` (`cdecl`, the size): allocates the text.
const ALLOCATE_TEXT: u32 = 0x00aa_1070;
/// `NiSprintf` (`00a305b0`, `cdecl`: buffer, size, format, then the format's arguments).
const NI_SPRINTF: u32 = 0x00a3_05b0;
/// The formats: `"--- %s ---"`, `"%s = true"`, `"%s = false"`, `"%s = %c"`, `"%s = %u"`,
/// `"%s = %hd"`, `"%s = %hu"`, `"%s = %d"`, `"%s = %g"`, `"%s = %p"`, `"%s = %s"`,
/// `"%s = NULL"`.
const FORMAT_HEADING: u32 = 0x0109_dca0;
const FORMAT_TRUE: u32 = 0x0109_dcb8;
const FORMAT_FALSE: u32 = 0x0109_dcac;
const FORMAT_CHAR: u32 = 0x0109_dcc4;
const FORMAT_UNSIGNED: u32 = 0x0109_dccc;
const FORMAT_SHORT: u32 = 0x0109_dcd4;
const FORMAT_UNSIGNED_SHORT: u32 = 0x0109_dce0;
const FORMAT_INT: u32 = 0x0103_ab04;
const FORMAT_FLOAT: u32 = 0x0109_dcec;
const FORMAT_POINTER: u32 = 0x0109_dcf4;
const FORMAT_TEXT: u32 = 0x0109_655c;
const FORMAT_NULL: u32 = 0x0109_dcfc;

/// The length of the C string at `text`: the bytes before its first zero.
fn length(e: &Engine, text: Ptr) -> u32 {
    let mut at = text.addr();
    while e.mem.u8(at) != 0 {
        at = at.wrapping_add(1);
    }
    at.wrapping_sub(text.addr())
}

/// `size` bytes for the text, written by `NiSprintf` with `format` and the words after it.
fn print(e: &mut Engine, size: u32, format: u32, values: &[u32]) -> Ptr {
    let text = e.call(ALLOCATE_TEXT, &args![size]).u32();
    let mut words = vec![text, size, format];
    words.extend_from_slice(values);
    e.call(NI_SPRINTF, &words);
    Ptr::new(text)
}

// Typed from 00a7d330
/// `NiGetViewerString` (Xbox PDB): the heading `"--- <name> ---"` (`strlen(name) + 9` bytes).
pub fn heading(e: &mut Engine, name: Ptr) -> Ptr {
    let size = length(e, name).wrapping_add(9);
    print(e, size, FORMAT_HEADING, &args![name])
}

// Typed from 00a7d370
/// `NiGetViewerString` of a `bool` (the low byte of its word): `"<name> = true"` or
/// `"<name> = false"` (`strlen(name) + 9` bytes).
pub fn of_bool(e: &mut Engine, name: Ptr, value: bool) -> Ptr {
    let size = length(e, name).wrapping_add(9);
    let format = if value { FORMAT_TRUE } else { FORMAT_FALSE };
    print(e, size, format, &args![name])
}

// Typed from 00a7d3d0
/// `NiGetViewerString` of a `char`: `"<name> = %c"` (`strlen(name) + 5` bytes), the character
/// sign-extended.
pub fn of_char(e: &mut Engine, name: Ptr, value: i8) -> Ptr {
    let size = length(e, name).wrapping_add(5);
    print(e, size, FORMAT_CHAR, &args![name, i32::from(value)])
}

// Typed from 00a7d410
/// `NiGetViewerString` of an `unsigned char`: `"<name> = %u"` (`strlen(name) + 7` bytes), the
/// byte zero-extended.
pub fn of_byte(e: &mut Engine, name: Ptr, value: u8) -> Ptr {
    let size = length(e, name).wrapping_add(7);
    print(e, size, FORMAT_UNSIGNED, &args![name, u32::from(value)])
}

// Typed from 00a7d450
/// `NiGetViewerString` of a `short`: `"<name> = %hd"` (`strlen(name) + 10` bytes), the value
/// sign-extended.
pub fn of_short(e: &mut Engine, name: Ptr, value: i16) -> Ptr {
    let size = length(e, name).wrapping_add(10);
    print(e, size, FORMAT_SHORT, &args![name, i32::from(value)])
}

// Typed from 00a7d490
/// `NiGetViewerString` of an `unsigned short`: `"<name> = %hu"` (`strlen(name) + 9` bytes),
/// the value zero-extended.
pub fn of_unsigned_short(e: &mut Engine, name: Ptr, value: u16) -> Ptr {
    let size = length(e, name).wrapping_add(9);
    print(
        e,
        size,
        FORMAT_UNSIGNED_SHORT,
        &args![name, u32::from(value)],
    )
}

// Typed from 00a7d4d0
/// `NiGetViewerString` of an `int`: `"<name> = %d"` (`strlen(name) + 15` bytes).
pub fn of_int(e: &mut Engine, name: Ptr, value: i32) -> Ptr {
    let size = length(e, name).wrapping_add(15);
    print(e, size, FORMAT_INT, &args![name, value])
}

// Typed from 00a7d510
/// `NiGetViewerString` of an `unsigned int`: `"<name> = %u"` (`strlen(name) + 14` bytes).
pub fn of_unsigned(e: &mut Engine, name: Ptr, value: u32) -> Ptr {
    let size = length(e, name).wrapping_add(14);
    print(e, size, FORMAT_UNSIGNED, &args![name, value])
}

// Typed from 00a7d550
/// `NiGetViewerString` of a `float`: `"<name> = %g"` (`strlen(name) + 20` bytes), the value
/// handed on as a `double` (`FLD` of the float, `FSTP` of the double: a signalling NaN comes
/// out quiet; two words, low first).
pub fn of_float(e: &mut Engine, name: Ptr, value: f32) -> Ptr {
    let size = length(e, name).wrapping_add(20);
    let value = x87_load32(value.to_bits());
    print(e, size, FORMAT_FLOAT, &args![name, value])
}

// Typed from 00a7d5a0
/// `NiGetViewerString` of a pointer: `"<name> = %p"` (`strlen(name) + 16` bytes).
pub fn of_pointer(e: &mut Engine, name: Ptr, value: u32) -> Ptr {
    let size = length(e, name).wrapping_add(16);
    print(e, size, FORMAT_POINTER, &args![name, value])
}

// Typed from 00a7d5e0
/// `NiGetViewerString` of a C string: `"<name> = <value>"` (`strlen(value) + strlen(name) +
/// 4` bytes), or `"<name> = NULL"` (`strlen(name) + 8` bytes) for a null string.
pub fn of_text(e: &mut Engine, name: Ptr, value: Ptr) -> Ptr {
    if value.is_null() {
        let size = length(e, name).wrapping_add(8);
        return print(e, size, FORMAT_NULL, &args![name]);
    }
    let value_length = length(e, value);
    let size = length(e, name).wrapping_add(value_length).wrapping_add(4);
    print(e, size, FORMAT_TEXT, &args![name, value])
}
