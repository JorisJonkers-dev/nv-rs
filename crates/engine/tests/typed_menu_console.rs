// SPDX-License-Identifier: GPL-3.0-only
//! The differential tests of the `menu_console` family against its translations
//! (`engine-fallout-interface`'s `menuconsole.rs`): the console's constructor `0071af10`, `Init`
//! `0071b0e0` and `Instance` `0071b160`.
//!
//! The callees no family types (the allocator, the string lists, the font table, the memset, the
//! script compiler's constructor) are stand-ins that answer from their words, the same on both
//! sides; the settings getter is the translation's, over the exe's data globals each case sets.
//! The float-to-integer conversion is a stand-in on the translation's side and goes by address on
//! the typed side's too (`goes_by_address`), its CRT family's own suite covering the direct branch.

use engine as _;
use engine_core::prelude::*;
use engine_core::typed::diff::{Case, Diff, Input};
use engine_typed::menu_console::{self, console};

const FTOL: u32 = 0x00ec_62c0;
const CONSOLE_FONT: u32 = 0x011d_8d38;
const CONSOLE_TEXT_X: u32 = 0x011d_8d44;
const CONSOLE_TEXT_Y: u32 = 0x011d_8d08;
const CONSOLE_INSTANCE: u32 = 0x011d_8ce8;
const OBJECT: u32 = 0x0300_0000;
/// Where the font height stand-in reads its answer.
const HEIGHT_AT: u32 = 0x0300_3000;

fn ret(value: u32) -> Ret {
    Ret {
        eax: value,
        ..Ret::default()
    }
}

/// The exe's data page and the callees' stand-ins, the same on both sides.
fn world(e: &mut Engine, height: f32) {
    e.map(0x011d_8000, 0x1000);
    e.map(OBJECT, 0x4000);
    e.register(0x0048_f200, |_, a| ret(a[0]));
    e.register(0x005b_d5b0, |_, _| ret(0x0400_0000));
    e.register(0x005b_d5c0, |_, a| {
        ret(a[0].wrapping_add(a[1].wrapping_mul(4)))
    });
    e.mem.set_f32(HEIGHT_AT, height);
    e.register(0x005b_d580, |e, _| e.mem.f32(HEIGHT_AT).into_ret());
    e.register(FTOL, |_, a| ret(f64::take(a, &mut 0) as i32 as u32));
    e.register(0x0040_3d30, |_, _| Ret::default());
    e.register(0x0040_1000, |e, a| ret(e.mem.alloc(a[0])));
    e.register(0x005a_ea50, |_, a| ret(a[0].wrapping_add(0x1000)));
}

/// Heights of the console font: whole, fractional, negative, large.
const HEIGHTS: &[u32] = &[0, 12, 13, 0xffff_fff4, 0x7fff_fff0];

/// Settings words: small, zero, negative.
const SETTINGS: &[u32] = &[0, 1, 2, 30, 100, 0xffff_ffff, 0x8000_0000];

/// The words the console's fields hold before: zero and non-zero everywhere they are cleared.
const DIRTY: &[u32] = &[0, 0x0101_0101];

/// `0071af10`: the constructor.
#[test]
fn construct() {
    Diff::new(entry!(0x0071_af10, console::construct(Ptr) -> Ptr))
        .family(&menu_console::MENU_CONSOLE)
        .goes_by_address(&[FTOL])
        .inputs(&[
            Input::Of(HEIGHTS),
            Input::Of(SETTINGS),
            Input::Of(SETTINGS),
            Input::Of(DIRTY),
        ])
        .max_cases(300)
        .setup(|e, case: &Case| {
            world(e, f32::from_bits(case.word(0)));
            e.set_global(CONSOLE_FONT, case.word(1) as i32);
            e.set_global(CONSOLE_TEXT_X, case.word(2) as i32);
            e.set_global(CONSOLE_TEXT_Y, case.word(1) as i32);
            for offset in (0..0x914).step_by(4) {
                e.mem.set_u32(OBJECT + offset, case.word(3));
            }
            vec![OBJECT]
        })
        .run()
        .assert_same();
}

/// `0071b0e0`: `Init` makes the compiler, or none when the allocation fails.
#[test]
fn init() {
    Diff::new(entry!(0x0071_b0e0, console::init(Ptr)))
        .family(&menu_console::MENU_CONSOLE)
        .inputs(&[Input::Of(DIRTY), Input::Of(&[0, 1])])
        .setup(|e, case: &Case| {
            world(e, 8.0);
            if case.word(1) == 1 {
                e.register(0x0040_1000, |_, _| Ret::default());
            }
            e.mem.set_u32(OBJECT, case.word(0));
            vec![OBJECT]
        })
        .run()
        .assert_same();
}

/// `0071b160`: `Instance`, with the flag clear and set and the singleton missing and present. (A
/// failing allocation makes both sides store through a null `this`, which stops the run on both.)
#[test]
fn instance() {
    Diff::new(entry!(0x0071_b160, console::instance(u8) -> Ptr))
        .family(&menu_console::MENU_CONSOLE)
        .goes_by_address(&[FTOL])
        .translation_calls_plainly(&[0x0071_af10, 0x0071_b0e0])
        .inputs(&[Input::Of(&[0, 1, 2, 0x100, 0xff]), Input::Of(&[0, OBJECT])])
        .setup(|e, case: &Case| {
            world(e, 9.0);
            e.set_global(CONSOLE_FONT, 2i32);
            e.set_global(CONSOLE_TEXT_X, 30i32);
            e.set_global(CONSOLE_TEXT_Y, 100i32);
            e.set_global(CONSOLE_INSTANCE, case.word(1));
            vec![case.word(0)]
        })
        .run()
        .assert_same();
}
