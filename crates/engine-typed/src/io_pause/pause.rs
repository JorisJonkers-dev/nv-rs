// SPDX-License-Identifier: GPL-3.0-only
//! The I/O manager's pause and resume wrappers.

use engine_core::ptr::Ptr;
use engine_core::{args, Engine};

/// The task threads' pausing and resuming (thiscall, answering whether the nesting count crossed
/// its edge).
const PAUSE: u32 = 0x00c3_e750;
const RESUME: u32 = 0x00c3_e7d0;

// Typed from 00c3e310
/// Pauses the task threads and fires the callback at `+0x7c` only when the pause count became one.
pub fn pause_threads(e: &mut Engine, this: Ptr) {
    if e.call(PAUSE, &args![this]).bool() && e.mem.u32(this.addr().wrapping_add(0x7c)) != 0 {
        let target = e.mem.u32(this.addr().wrapping_add(0x7c));
        e.call(target, &[]);
    }
}

// Typed from 00c3e340
/// Resumes the task threads and fires the callback at `+0x80` only when the pause count became zero.
pub fn resume_threads(e: &mut Engine, this: Ptr) {
    if e.call(RESUME, &args![this]).bool() && e.mem.u32(this.addr().wrapping_add(0x80)) != 0 {
        let target = e.mem.u32(this.addr().wrapping_add(0x80));
        e.call(target, &[]);
    }
}
