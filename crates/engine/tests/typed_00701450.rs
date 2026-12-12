// SPDX-License-Identifier: GPL-3.0-only
//! The differential test of the `00701450` family's one predicate against its translation: fader
//! `index` has a node, is fading in and its alpha is exactly 1.0. The cases cross every fader of
//! the table (and the entries before it, the code takes any signed index) with the alpha floats
//! that matter (1.0, the floats next to it, zero, a NaN, a signaling NaN, infinity), a node or none
//! and the fading byte clear, one and another non-zero value, so a typed version that compared as
//! a float, or tested the byte for one, or skipped the node test, would differ.

use engine as _;
use engine_core::prelude::*;
use engine_core::typed::diff::{Case, Diff, Input};
use engine_core::typed::leaf;
use engine_typed::f00701450::{self, fader};

/// The fader table and the double 1.0 the alpha is compared with (the exe's data pages).
const TABLE: u32 = 0x011d_8828;
const ONE: u32 = 0x0101_2070;

/// The fader indices: the three entries, the ones just before and after them, and a far one.
const INDICES: &[u32] = &[0, 1, 2, 3, 0xffff_ffff, 0xffff_fffe];

/// The alpha's bits: 1.0, the float below and above it, zero, negative one, a quiet NaN, a
/// signaling NaN and infinity.
const ALPHAS: &[u32] = &[
    0x3f80_0000,
    0x3f7f_ffff,
    0x3f80_0001,
    0,
    0xbf80_0000,
    0x7fc0_0000,
    0x7f80_0001,
    0x7f80_0000,
];

/// Bit 0: the node is set. Bits 8 and up: the fading-in byte (clear, 1, 2, 0xff).
const STATES: &[u32] = &[0x000, 0x001, 0x100, 0x101, 0x201, 0xff01];

/// `00701450`: the fader has a node, is fading in and is fully opaque.
#[test]
fn is_fully_faded_in() {
    Diff::new(entry!(0x0070_1450, fader::is_fully_faded_in(Ptr, i32) -> bool))
        .family(&f00701450::F00701450)
        .family(&leaf::LEAVES)
        .inputs(&[Input::Of(INDICES), Input::Of(ALPHAS), Input::Of(STATES)])
        .setup(|e, case: &Case| {
            e.map(0x011d_8000, 0x2000);
            e.map(0x0101_2000, 0x1000);
            e.mem.set_f64(ONE, 1.0);
            let slot = TABLE.wrapping_add(case.word(0).wrapping_mul(0x1c));
            e.mem
                .set_u32(slot + 0x10, u32::from(case.word(2) & 1 != 0) * 0x0300_0000);
            e.mem.set_u8(slot + 0x08, (case.word(2) >> 8) as u8);
            e.mem.set_u32(slot + 0x14, case.word(1));
            vec![0x0300_0000, case.word(0)]
        })
        .run()
        .assert_same();
}
