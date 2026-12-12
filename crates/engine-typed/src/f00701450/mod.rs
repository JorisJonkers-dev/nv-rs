// SPDX-License-Identifier: GPL-3.0-only
//! The `00701450` family: `FaderManager`'s test that a fader is fully faded in, one `thiscall`
//! method with the fader index as its stack argument. It reads three fields of one entry of the
//! fader table and compares the float alpha, widened to a double, with the double constant 1.0
//! (a NaN alpha compares false). It writes and calls nothing, so the family is a stage-1 family
//! with no objects of its own.
//!
//! The family is off by default: it is a research family of one look-alike predicate, not a
//! subsystem, so the switch only turns it on when named.

use engine_core::ptr::Ptr;
use engine_core::typed::{Family, FamilyId, Threads};
use engine_core::{entry, AbiFn};

pub mod fader;

/// This family's bit: what each `typed_call!` of it would name (its function calls nothing).
pub const FAMILY: FamilyId = FamilyId::new(50);

/// `NV_TYPED=f00701450`.
pub static F00701450: Family = Family {
    name: "f00701450",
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
        entry!(0x0070_1450, fader::is_fully_faded_in(Ptr, i32) -> bool),
    ]
}
