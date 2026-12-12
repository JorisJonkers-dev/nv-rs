// SPDX-License-Identifier: GPL-3.0-only
//! The console's constructor, `Init` and `Instance`.

use super::FAMILY;
use crate::crt;
use engine_core::ptr::Ptr;
use engine_core::{args, typed_call, Engine};

/// The allocator (`operator new`, cdecl with the size).
const ALLOCATE: u32 = 0x0040_1000;
/// The string list's constructor (thiscall), at `+4` (the lines) and `+0x10` (the commands typed).
const LIST_CONSTRUCT: u32 = 0x0048_f200;
const STRINGS_LIST: u32 = 0x04;
const INPUTS_LIST: u32 = 0x10;
/// `memset` (cdecl: the block, the byte, the size).
const MEMSET: u32 = 0x0040_3d30;
/// A setting's value pointer (`0043d4d0`, cdecl with the setting).
const SETTING_INT_POINTER: u32 = 0x0043_d4d0;
/// The font array getter, its element (array, index) and a font's height (a float).
const FONT_ARRAY_GETTER: u32 = 0x005b_d5b0;
const FONT_ARRAY_ELEMENT: u32 = 0x005b_d5c0;
const FONT_HEIGHT: u32 = 0x005b_d580;
/// The `ScriptCompiler`'s constructor (thiscall).
const COMPILER_CONSTRUCT: u32 = 0x005a_ea50;

/// The console settings: the font, the text's position.
const CONSOLE_FONT: u32 = 0x011d_8d38;
const CONSOLE_TEXT_X: u32 = 0x011d_8d44;
const CONSOLE_TEXT_Y: u32 = 0x011d_8d08;
/// The singleton.
const CONSOLE_INSTANCE: u32 = 0x011d_8ce8;
/// The console's size.
const SIZE: u32 = 0x914;

/// A console setting's integer value.
fn setting_int(e: &mut Engine, setting: u32) -> i32 {
    let value = e.call(SETTING_INT_POINTER, &args![setting]).u32();
    e.mem.i32(value)
}

// Typed from 0071af10
/// `MenuConsole::MenuConsole` (thiscall): constructs the two string lists, clears the state and reads
/// the position and font metrics from the settings (the line spacing is the console font's
/// height, truncated, plus 3). Returns `this`.
pub fn construct(e: &mut Engine, this: Ptr) -> Ptr {
    let base = this.addr();
    e.call(LIST_CONSTRUCT, &args![base.wrapping_add(STRINGS_LIST)]);
    e.call(LIST_CONSTRUCT, &args![base.wrapping_add(INPUTS_LIST)]);
    e.mem.set_u8(base.wrapping_add(0x39), 0);
    e.mem.set_u32(base, 0);
    e.mem.set_u32(base.wrapping_add(0x24), 0);
    e.mem.set_u8(base.wrapping_add(0x38), 0);
    e.mem.set_u32(base.wrapping_add(0x1c), 0);
    let font = setting_int(e, CONSOLE_FONT);
    let fonts = e.call(FONT_ARRAY_GETTER, &args![]).u32();
    let font_object = e
        .call(FONT_ARRAY_ELEMENT, &args![fonts, font.wrapping_sub(1)])
        .u32();
    let height = e.call(FONT_HEIGHT, &args![font_object]).f32();
    let whole = typed_call!(
        crt::FAMILY,
        0x00ec_62c0,
        crt::math::ftol2_sse(e, f64::from(height))
    );
    let height = crt::low_word(whole).cast_signed();
    e.mem.set_u32(
        base.wrapping_add(0x2c),
        height.wrapping_add(3).cast_unsigned(),
    );
    let x = setting_int(e, CONSOLE_TEXT_X);
    e.mem.set_u32(base.wrapping_add(0x30), x.cast_unsigned());
    let y = setting_int(e, CONSOLE_TEXT_Y);
    e.mem.set_u32(base.wrapping_add(0x34), y.cast_unsigned());
    e.mem.set_u8(base.wrapping_add(0x3a), 0);
    e.mem.set_u32(base.wrapping_add(0x3c), 0);
    // The output file name (+0x810, 260 bytes) is cleared.
    e.call(MEMSET, &args![base.wrapping_add(0x810), 0u32, 0x104u32]);
    this
}

// Typed from 0071b0e0
/// `MenuConsole::Init` (thiscall): creates the console's `ScriptCompiler` (none when the allocation
/// fails).
pub fn init(e: &mut Engine, this: Ptr) {
    let memory = e.call(ALLOCATE, &args![1u32]).u32();
    let compiler = if memory != 0 {
        e.call(COMPILER_CONSTRUCT, &args![memory]).u32()
    } else {
        0
    };
    e.mem.set_u32(this.addr(), compiler);
}

// Typed from 0071b160
/// `MenuConsole::Instance` (cdecl, a flag byte): the console singleton. With the flag set and no
/// console yet, builds one and initialises it.
pub fn instance(e: &mut Engine, create: u8) -> Ptr {
    let existing = e.mem.u32(CONSOLE_INSTANCE);
    if existing != 0 || create == 0 {
        return Ptr::new(existing);
    }
    let memory = e.call(ALLOCATE, &args![SIZE]).u32();
    let console = if memory != 0 {
        typed_call!(FAMILY, 0x0071_af10, construct(e, Ptr::new(memory))).addr()
    } else {
        0
    };
    e.mem.set_u32(CONSOLE_INSTANCE, console);
    typed_call!(FAMILY, 0x0071_b0e0, init(e, Ptr::new(console)));
    Ptr::new(e.mem.u32(CONSOLE_INSTANCE))
}
