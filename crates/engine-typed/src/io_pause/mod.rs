// SPDX-License-Identifier: GPL-3.0-only
//! The `io_pause` family: the I/O manager's two pause calls (`BSMain/iomanager`, the translations
//! in `engine-bs`): `00c3e310` pauses the task threads and fires the pause callback (the word at
//! `+0x7c`) when the nested pause count became one, and `00c3e340` resumes them and fires the
//! resume callback (`+0x80`) when it became zero. The work that walks and waits for the threads
//! stays in the functions they call, `00c3e750` and `00c3e7d0`, by address (they sleep and
//! interlock, so a fix may need to see them); the callbacks are calls by address as well.
//!
//! The family is off by default: it is a research family of two look-alike wrappers, not a
//! subsystem, so the switch only turns it on when named.

use engine_core::ptr::Ptr;
use engine_core::typed::{Family, FamilyId, Threads};
use engine_core::{entry, AbiFn};

pub mod pause;

/// This family's bit: what each `typed_call!` of it would name (its functions call nothing typed).
pub const FAMILY: FamilyId = FamilyId::new(52);

/// `NV_TYPED=io_pause`.
pub static IO_PAUSE: Family = Family {
    name: "io_pause",
    id: FAMILY,
    past_gate: false,
    threads: Threads::Both,
    stage2: false,
    funcs,
};

/// The family's functions, by exe address.
#[rustfmt::skip]
fn funcs() -> Vec<(u32, AbiFn)> {
    vec![
        entry!(0x00c3_e310, pause::pause_threads(Ptr)),
        entry!(0x00c3_e340, pause::resume_threads(Ptr)),
    ]
}
