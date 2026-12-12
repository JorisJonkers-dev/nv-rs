// SPDX-License-Identifier: GPL-3.0-only
//! The differential tests of the `io_pause` family against its translations (`engine-bs`'s
//! `iomanager.rs`): the I/O manager's pause `00c3e310` and resume `00c3e340`. The translations
//! call `00c3e750` and `00c3e7d0` with a plain Rust call and the typed versions by address, so those
//! are listed (`translation_calls_plainly`) and run for real on both sides: the manager object has
//! no task threads (`+0x4c` is zero) and no thread waiting (`+0x44` is zero), so they do the
//! count and answer (the kernel32 interlocked imports are stand-ins), and the callbacks are logging stand-ins. The cases vary the nesting count
//! (`+0x48`: none, one, more) and each callback (none, or a function).

use engine as _;
use engine_core::prelude::*;
use engine_core::typed::diff::{Case, Diff, Input};
use engine_typed::io_pause::{self, pause};

/// The task manager object and the callback's address, in a mapped page.
const OBJECT: u32 = 0x0300_0000;
const CALLBACK: u32 = 0x0300_2000;

/// The nesting count before the call: none, one, two and a large one.
const COUNTS: &[u32] = &[0, 1, 2, 0xffff_ffff];

/// The callback word: none or a function.
const CALLBACKS: &[u32] = &[0, CALLBACK];

fn world(e: &mut Engine, case: &Case, callback_at: u32) -> Vec<u32> {
    e.map(0x0120_2000, 0x1000);
    e.map(OBJECT, 0x4000);
    e.mem.set_u32(OBJECT + 0x48, case.word(0));
    e.mem.set_u32(callback_at, case.word(1));
    e.register(CALLBACK, |_, _| Ret::default());
    // `InterlockedIncrement` and `InterlockedDecrement` (kernel32 imports): the new value.
    e.register(0x00fd_f1c0, |e, a| {
        let value = e.mem.u32(a[0]).wrapping_add(1);
        e.mem.set_u32(a[0], value);
        Ret {
            eax: value,
            ..Ret::default()
        }
    });
    e.register(0x00fd_f1c4, |e, a| {
        let value = e.mem.u32(a[0]).wrapping_sub(1);
        e.mem.set_u32(a[0], value);
        Ret {
            eax: value,
            ..Ret::default()
        }
    });
    vec![OBJECT]
}

/// `00c3e310`: the callback fires only when the pause made the count one.
#[test]
fn pause_threads() {
    Diff::new(entry!(0x00c3_e310, pause::pause_threads(Ptr)))
        .family(&io_pause::IO_PAUSE)
        .translation_calls_plainly(&[0x00c3_e750])
        .inputs(&[Input::Of(COUNTS), Input::Of(CALLBACKS)])
        .setup(|e, case: &Case| world(e, case, OBJECT + 0x7c))
        .run()
        .assert_same();
}

/// `00c3e340`: the callback fires only when the resume made the count zero.
#[test]
fn resume_threads() {
    Diff::new(entry!(0x00c3_e340, pause::resume_threads(Ptr)))
        .family(&io_pause::IO_PAUSE)
        .translation_calls_plainly(&[0x00c3_e7d0])
        .inputs(&[Input::Of(COUNTS), Input::Of(CALLBACKS)])
        .setup(|e, case: &Case| world(e, case, OBJECT + 0x80))
        .run()
        .assert_same();
}
