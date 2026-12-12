//! The differential tests of `NiVectorExtraData` and `NiVertWeightsExtraData`
//! (`engine_typed::nimain_data::extra_data`) against their translations in `engine-gamebryo`'s
//! `units/nimain/nivectorextradata.rs` and `nivertweightsextradata.rs`.
//!
//! The world: an extra data object with its vector from the case's float patterns (a quiet and a
//! signalling NaN, -0.0, an infinity, a denormal and plain values), doubles for `NiExtraData`'s
//! functions, the allocator and its sized release (`crt`, by address) and the string array's store
//! (`process`, by address); the class names mapped at their exe addresses; a stream whose read
//! function hands out the case's words and whose write function records nothing but its words. The
//! class heading runs as itself on every side.

use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::nimain_data::{extra_data, NIMAIN_DATA};

const ALLOCATE: u32 = 0x00aa_13e0;
const FREE_SIZED: u32 = 0x00aa_1460;
const EXTRA_DATA_IS_EQUAL: u32 = 0x00a7_b3d0;
const EXTRA_DATA_LOAD_BINARY: u32 = 0x00a7_b4a0;
const EXTRA_DATA_SAVE_BINARY: u32 = 0x00a7_b2c0;
const EXTRA_DATA_GET_VIEWER_STRINGS: u32 = 0x00a7_b580;
const EXTRA_DATA_CONSTRUCT: u32 = 0x00a7_b2e0;
const EXTRA_DATA_DESTRUCT: u32 = 0x00a7_b300;
const EXTRA_DATA_COPY_MEMBERS: u32 = 0x00a7_b330;
const THREE_FLOATS_LOAD: u32 = 0x00a5_9be0;
const ALLOCATE_TEXT: u32 = 0x00aa_1070;
const NI_SPRINTF: u32 = 0x00a3_05b0;
const STRINGS_SET_SIZE: u32 = 0x0096_ad30;
const STRINGS_SET_AT: u32 = 0x0096_ae90;

/// The stream's read and write functions.
const READ: u32 = 0x7200_0008;
const WRITE: u32 = 0x7300_000c;

/// The callees in other families these functions reach with `typed_call!`.
const BY_ADDRESS: &[u32] = &[ALLOCATE, FREE_SIZED, STRINGS_SET_AT];

/// Float patterns: 0, -0, 1, 1.5, a quiet NaN, a signalling NaN, an infinity, a denormal.
const FLOATS: &[u32] = &[
    0,
    0x8000_0000,
    0x3f80_0000,
    0x3fc0_0000,
    0x7fc0_0000,
    0x7f80_0001,
    0x7f80_0000,
    0x0000_0001,
];

/// The doubles every case has, and the class names' records.
fn world(e: &mut Engine) {
    for double in [
        EXTRA_DATA_CONSTRUCT,
        EXTRA_DATA_DESTRUCT,
        EXTRA_DATA_LOAD_BINARY,
        EXTRA_DATA_SAVE_BINARY,
        EXTRA_DATA_GET_VIEWER_STRINGS,
        STRINGS_SET_SIZE,
        FREE_SIZED,
    ] {
        e.register(double, |_, _| Ret::default());
    }
    e.register(EXTRA_DATA_COPY_MEMBERS, |e, a| {
        if a[1] != 0 {
            e.mem.set_u32(a[1] + 4, a[0] ^ a[2]);
        }
        Ret::default()
    });
    e.register(ALLOCATE, |e, a| {
        let block = e.mem.alloc(a[0]);
        for i in 0..a[0] / 4 {
            e.mem.set_u32(block + 4 * i, 0xeeee_0000 | i);
        }
        block.into_ret()
    });
    e.register(ALLOCATE_TEXT, |e, a| {
        let text = e.mem.alloc(a[0].max(4));
        e.mem.set_u32(text, 0xcdcd_cdcd);
        text.into_ret()
    });
    e.register(NI_SPRINTF, |e, a| {
        e.mem.set_u32(a[0], a[1] ^ a[2] ^ a[3]);
        Ret::default()
    });
    e.register(STRINGS_SET_AT, |e, a| {
        let base = e.mem.u32(a[0] + 4);
        let text = e.mem.u32(a[2]);
        e.mem.set_u32(base + 4 * a[1], text);
        e.mem.set_u16(a[0] + 0xa, a[1] as u16 + 1);
        Ret::default()
    });
    e.map(0x011f_5000, 0x1000);
    let class = e.mem.alloc(0x10);
    e.mem.set_cstr(class, b"NiExtra");
    e.mem.set_u32(0x011f_5e84, class);
    e.mem.set_u32(0x011f_5b78, class + 3);
}

/// An extra data object of 0x1C bytes, its vector the four floats.
fn object(e: &mut Engine, vector: [u32; 4]) -> u32 {
    let this = e.mem.alloc(0x1c);
    e.mem.set_u32(this, 0x0109_0000);
    e.mem.set_u32(this + 4, 3);
    e.mem.set_u32(this + 8, 0x4444_0000);
    for (i, value) in (0u32..).zip(vector) {
        e.mem.set_u32(this + 0xc + 4 * i, value);
    }
    this
}

/// A stream of file version `version` whose input hands out `words` (the last first) and whose
/// output takes anything; both answer `done` bytes moved.
fn stream(e: &mut Engine, version: u32, words: Vec<u32>, done: u32) -> u32 {
    let mut words = words;
    e.register_double(READ, move |e, a| {
        let value = words.pop().unwrap_or(0x5555_5555);
        e.mem.set_u32(a[1], value);
        done.into_ret()
    });
    e.register_double(WRITE, move |_, _| done.into_ret());
    let input = e.mem.alloc(0x10);
    e.mem.set_u32(input + 4, 0x100);
    e.mem.set_u32(input + 8, READ);
    let output = e.mem.alloc(0x10);
    e.mem.set_u32(output + 4, 0x200);
    e.mem.set_u32(output + 0xc, WRITE);
    let stream = e.mem.alloc(0x290);
    e.mem.set_u32(stream + 0xd8, version);
    e.mem.set_u32(stream + 0x24c, input);
    e.mem.set_u32(stream + 0x250, output);
    stream
}

/// A viewer-string array (`m_pBase` +4, capacity +8, size +0xA, grow-by +0xE).
fn strings(e: &mut Engine, capacity: u32, size: u32) -> u32 {
    let strings = e.mem.alloc(0x10);
    let base = e.mem.alloc(0x80);
    e.mem.set_u32(strings + 4, base);
    e.mem.set_u16(strings + 8, capacity as u16);
    e.mem.set_u16(strings + 0xa, size as u16);
    e.mem.set_u16(strings + 0xe, 2);
    strings
}

/// The four floats of a case: `case.word(first)` and the patterns after it.
fn vector(word: u32) -> [u32; 4] {
    let n = FLOATS.len();
    let i = word as usize;
    [
        FLOATS[i % n],
        FLOATS[(i + 1) % n],
        FLOATS[(i + 3) % n],
        FLOATS[(i + 5) % n],
    ]
}

/// The indices of [`vector`]'s patterns.
const PATTERNS: &[u32] = &[0, 1, 2, 3, 4, 5, 6, 7];

#[test]
fn vector_is_equal() {
    // This object's vector, the other's, and whether there is another; the other differs in
    // one float or none.
    Diff::new(entry!(
        0x00a9_2020,
        extra_data::vector_is_equal(Ptr<_>, Ptr<_>) -> bool
    ))
    .inputs(&[
        Input::Of(PATTERNS),
        Input::Of(&[0, 1, 2, 3, 4]),
        Input::Of(&[0, 1]),
    ])
    .setup(|e, case| {
        world(e);
        let mine = vector(case.word(0));
        let mut theirs = mine;
        if case.word(1) < 4 {
            theirs[case.word(1) as usize] ^= 0x0040_0000;
        }
        let this = object(e, mine);
        let other = if case.word(2) == 1 {
            object(e, theirs)
        } else {
            0
        };
        vec![this, other]
    })
    .run()
    .assert_same();
}

#[test]
fn vector_rtti() {
    Diff::new(entry!(0x00a9_2070, extra_data::vector_rtti() -> Ptr<_>))
        .run()
        .assert_same();
}

#[test]
fn vector_delete() {
    Diff::new(entry!(
        0x00a9_2080,
        extra_data::vector_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 2, 3, 0xffff_ffff])])
    .setup(|e, case| {
        world(e);
        vec![object(e, vector(1)), case.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn vector_create_clone() {
    // The vector; the allocation failing or not.
    Diff::new(entry!(
        0x00a9_20b0,
        extra_data::vector_create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(PATTERNS), Input::Of(&[0, 1])])
    .expect_stops(|case| case.word(1) == 1)
    .setup(|e, case| {
        world(e);
        if case.word(1) == 1 {
            e.register(ALLOCATE, |_, _| Ret::default());
        }
        vec![object(e, vector(case.word(0))), 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn vector_load_binary() {
    // The file version; the floats the old load or the stream hands out; the read's byte count.
    Diff::new(entry!(
        0x00a9_2110,
        extra_data::vector_load_binary(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[
        Input::Of(&[0, 0x0500_000d, 0x0500_000e, 0x1400_0000]),
        Input::Of(PATTERNS),
        Input::Of(&[4, 0]),
    ])
    .setup(|e, case| {
        world(e);
        let floats = vector(case.word(1));
        e.register_double(THREE_FLOATS_LOAD, move |e, a| {
            for (i, value) in (0u32..).zip(floats) {
                if i < 3 {
                    e.mem.set_u32(a[0] + 4 * i, value);
                }
            }
            Ret::default()
        });
        let words = floats.iter().rev().copied().collect();
        let stream = stream(e, case.word(0), words, case.word(2));
        vec![object(e, [0x1111_1111; 4]), stream]
    })
    .run()
    .assert_same();
}

#[test]
fn vector_save_binary() {
    Diff::new(entry!(
        0x00a9_21f0,
        extra_data::vector_save_binary(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[Input::Of(PATTERNS), Input::Of(&[4, 1])])
    .setup(|e, case| {
        world(e);
        let stream = stream(e, 0x1400_0000, vec![], case.word(1));
        vec![object(e, vector(case.word(0))), stream]
    })
    .run()
    .assert_same();
}

#[test]
fn vector_viewer_strings() {
    // The vector; the array's capacity and size.
    Diff::new(entry!(
        0x00a9_2290,
        extra_data::vector_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIMAIN_DATA)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[
        Input::Of(PATTERNS),
        Input::Of(&[0, 1, 8]),
        Input::Of(&[0, 1]),
    ])
    .setup(|e, case| {
        world(e);
        let strings = strings(e, case.word(1), case.word(2));
        vec![object(e, vector(case.word(0))), strings]
    })
    .run()
    .assert_same();
}

#[test]
fn weights_is_equal() {
    Diff::new(entry!(
        0x00a8_9b00,
        extra_data::weights_is_equal(Ptr<_>, Ptr<_>) -> u32
    ))
    .inputs(&[Input::Of(&[0, 1, 0x100, 0x1234_5600, 0xffff_ff01])])
    .setup(|e, case| {
        world(e);
        let answer = case.word(0);
        e.register_double(EXTRA_DATA_IS_EQUAL, move |_, _| answer.into_ret());
        vec![object(e, vector(0)), object(e, vector(1))]
    })
    .run()
    .assert_same();
}

#[test]
fn weights_rtti() {
    Diff::new(entry!(0x00a8_9b20, extra_data::weights_rtti() -> Ptr<_>))
        .run()
        .assert_same();
}

#[test]
fn weights_create_clone() {
    Diff::new(entry!(
        0x00a8_9b30,
        extra_data::weights_create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        if case.word(0) == 1 {
            e.register(ALLOCATE, |_, _| Ret::default());
        }
        vec![object(e, vector(2)), 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn weights_create() {
    Diff::new(entry!(0x00a8_9b80, extra_data::weights_create() -> Ptr<_>))
        .goes_by_address(BY_ADDRESS)
        .inputs(&[Input::Of(&[0, 1])])
        .setup(|e, case| {
            world(e);
            if case.word(0) == 1 {
                e.register(ALLOCATE, |_, _| Ret::default());
            }
            vec![]
        })
        .run()
        .assert_same();
}

#[test]
fn weights_delete() {
    Diff::new(entry!(
        0x00a8_9bb0,
        extra_data::weights_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 2, 3, 0xffff_ffff])])
    .setup(|e, case| {
        world(e);
        vec![object(e, vector(1)), case.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn weights_load_binary() {
    // The file version; the weight count read; the read's byte count.
    Diff::new(entry!(
        0x00a8_9be0,
        extra_data::weights_load_binary(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[
        Input::Of(&[0, 0x0500_000f, 0x0500_0010, 0x1400_0000]),
        Input::Of(&[0, 1, 3]),
        Input::Of(&[4, 0]),
    ])
    .setup(|e, case| {
        world(e);
        let count = case.word(1);
        let mut words: Vec<u32> = (0..count).map(|i| 0x4000_0000 | i).collect();
        words.push(count);
        let stream = stream(e, case.word(0), words, case.word(2));
        vec![object(e, vector(0)), stream]
    })
    .run()
    .assert_same();
}

#[test]
fn weights_viewer_strings() {
    Diff::new(entry!(
        0x00a8_9c70,
        extra_data::weights_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIMAIN_DATA)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 8]), Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        let strings = strings(e, case.word(0), case.word(1));
        vec![object(e, vector(0)), strings]
    })
    .run()
    .assert_same();
}
