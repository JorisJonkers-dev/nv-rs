// SPDX-License-Identifier: GPL-3.0-only
//! The `menu_console` family: the debug console's singleton and its construction
//! (the menu console unit of `fallout/interface`, the translations in `engine-fallout-interface`): the
//! constructor `0071af10` (two string lists, the cleared state, the position and the line spacing
//! from the console's settings), `Init` `0071b0e0` (the script compiler) and `Instance` `0071b160`
//! (the singleton, made when asked and missing).
//!
//! Each function does the exe's work in the exe's order: the calls to functions no family types
//! stay calls by address (the allocator, the string lists, the settings, the fonts), the
//! family's own functions and the CRT family's float-to-integer conversion are called through
//! `typed_call!`, and the reads and stores of the console's fields are done in place.
//!
//! The family is off by default: it is a research family of a few look-alike functions, not a
//! subsystem, so the switch only turns it on when named.

use engine_core::ptr::Ptr;
use engine_core::typed::{Family, FamilyId, Threads};
use engine_core::{entry, AbiFn};

pub mod console;

/// This family's bit: what each `typed_call!` of it names.
pub const FAMILY: FamilyId = FamilyId::new(51);

/// `NV_TYPED=menu_console`.
pub static MENU_CONSOLE: Family = Family {
    name: "menu_console",
    id: FAMILY,
    past_gate: false,
    threads: Threads::Main,
    stage2: false,
    funcs,
};

/// The family's functions, by exe address.
#[rustfmt::skip]
fn funcs() -> Vec<(u32, AbiFn)> {
    vec![
        entry!(0x0071_af10, console::construct(Ptr) -> Ptr),
        entry!(0x0071_b0e0, console::init(Ptr)),
        entry!(0x0071_b160, console::instance(u8) -> Ptr),
    ]
}
