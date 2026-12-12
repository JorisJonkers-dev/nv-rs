//! The differential tests of `NiPSysEmitter`, `NiPSysVolumeEmitter::SetEmitterObj` and
//! `NiPSysCylinderEmitter` (`engine_typed::nipsys_objects::emitters`) against their translations
//! in `engine-gamebryo`'s `units/niparticle/nipsysemitter.rs` and `nipsyscylinderemitter.rs`.
//!
//! The world: an emitter whose words are float patterns from the case's rotation (a quiet and a
//! signalling NaN, -0.0, an infinity, a denormal and plain values); doubles for the base classes'
//! functions, the colour's, the fixed string's, the allocator and its sized release (`crt`, by
//! address), the viewer string formatters (`nimain_data`, by address, each answering a text made
//! from its arguments) and the string array's store (`process`, by address); a stream whose read
//! function hands out the case's words and whose write function takes anything. The float
//! functions run under both control words.

use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::nipsys_objects::{emitters, NIPSYS_OBJECTS};

const ALLOCATE: u32 = 0x00aa_13e0;
const FREE_SIZED: u32 = 0x00aa_1460;
const HEADING: u32 = 0x00a7_d330;
const OF_FLOAT: u32 = 0x00a7_d550;
const STRINGS_SET_SIZE: u32 = 0x0096_ad30;
const STRINGS_SET_AT: u32 = 0x0096_ae90;
const MODIFIER_CONSTRUCT: u32 = 0x00c3_16a0;
const MODIFIER_DESTRUCT: u32 = 0x00c3_1750;
const MODIFIER_LOAD_BINARY: u32 = 0x00c3_18b0;
const MODIFIER_SAVE_BINARY: u32 = 0x00c3_1950;
const MODIFIER_IS_EQUAL: u32 = 0x00c3_1830;
const MODIFIER_GET_VIEWER_STRINGS: u32 = 0x00c3_19e0;
const COLOR_LOAD_BINARY: u32 = 0x00a6_9800;
const COLOR_SAVE_BINARY: u32 = 0x00a6_98a0;
const COLOR_GET_VIEWER_STRING: u32 = 0x00a6_9720;
const COLOR_UNEQUAL: u32 = 0x004a_4c90;
const FIXED_STRING_FROM_TEXT: u32 = 0x00a5_b690;
const NULL_FIXED_STRING: u32 = 0x0109_b220;
const INTERLOCKED_DECREMENT: u32 = 0x00fd_f1c4;
const VOLUME_CONSTRUCT: u32 = 0x00c3_1af0;
const VOLUME_COPY_MEMBERS: u32 = 0x00c3_1b10;
const VOLUME_LOAD_BINARY: u32 = 0x00c3_1b20;
const VOLUME_SAVE_BINARY: u32 = 0x00c3_1b60;
const VOLUME_IS_EQUAL: u32 = 0x00c3_1b80;
const VOLUME_GET_VIEWER_STRINGS: u32 = 0x00c3_1db0;

/// The stream's read and write functions.
const READ: u32 = 0x7200_0008;
const WRITE: u32 = 0x7300_000c;

/// The callees in other families these functions reach with `typed_call!`.
const BY_ADDRESS: &[u32] = &[ALLOCATE, FREE_SIZED, HEADING, OF_FLOAT, STRINGS_SET_AT];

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

/// The rotations of [`FLOATS`] a case starts an object's words at.
const PATTERNS: &[u32] = &[0, 1, 2, 3, 4, 5, 6, 7];

/// The doubles every case has.
fn world(e: &mut Engine) {
    for double in [
        MODIFIER_DESTRUCT,
        MODIFIER_LOAD_BINARY,
        MODIFIER_SAVE_BINARY,
        MODIFIER_GET_VIEWER_STRINGS,
        COLOR_LOAD_BINARY,
        COLOR_SAVE_BINARY,
        INTERLOCKED_DECREMENT,
        VOLUME_LOAD_BINARY,
        VOLUME_SAVE_BINARY,
        VOLUME_GET_VIEWER_STRINGS,
        STRINGS_SET_SIZE,
        FREE_SIZED,
    ] {
        e.register(double, |_, _| Ret::default());
    }
    e.register(MODIFIER_CONSTRUCT, |e, a| {
        let handle = e.mem.u32(a[1]);
        e.mem.set_u32(a[0] + 4, handle ^ a[2]);
        Ret::default()
    });
    e.register(VOLUME_CONSTRUCT, |e, a| {
        e.mem.set_u32(a[0] + 4, 0x0404_0404);
        e.mem.set_u32(a[0] + 0x54, 0x0505_0505);
        Ret::default()
    });
    e.register(VOLUME_COPY_MEMBERS, |e, a| {
        if a[1] != 0 {
            e.mem.set_u32(a[1] + 8, a[0] ^ a[2]);
        }
        Ret::default()
    });
    e.register(FIXED_STRING_FROM_TEXT, |_, a| {
        (a[0] ^ 0x0f00_0000).into_ret()
    });
    e.register(COLOR_GET_VIEWER_STRING, |e, a| {
        (e.mem.u32(a[0]) ^ a[1]).into_ret()
    });
    e.register(ALLOCATE, |e, a| {
        let block = e.mem.alloc(a[0]);
        for i in 0..a[0] / 4 {
            e.mem.set_u32(block + 4 * i, 0xeeee_0000 | i);
        }
        block.into_ret()
    });
    e.register(HEADING, |_, a| (a[0] ^ 0x5a00_0000).into_ret());
    e.register(OF_FLOAT, |_, a| (a[0] ^ a[1].rotate_left(7)).into_ret());
    e.register(STRINGS_SET_AT, |e, a| {
        let base = e.mem.u32(a[0] + 4);
        let text = e.mem.u32(a[2]);
        e.mem.set_u32(base + 4 * a[1], text);
        e.mem.set_u16(a[0] + 0xa, a[1] as u16 + 1);
        Ret::default()
    });
    e.map(0x0109_b000, 0x1000);
    e.mem.set_u32(NULL_FIXED_STRING, 0x0909_0000);
    e.map(0x0120_2000, 0x1000);
    e.mem.set_u32(0x0120_2540, 0x6100_0001);
    e.mem.set_u32(0x0120_2508, 0x6100_0002);
}

/// An emitter of 0x60 bytes whose words from +0x10 are the float patterns from `first` on.
fn emitter(e: &mut Engine, first: u32) -> u32 {
    let this = e.mem.alloc(0x60);
    e.mem.set_u32(this, 0x010b_0000);
    e.mem.set_u32(this + 4, 3);
    for i in 4..0x18u32 {
        let pattern = FLOATS[((first + i) as usize) % FLOATS.len()];
        e.mem.set_u32(this + 4 * i, pattern);
    }
    this
}

/// A stream of file version `version` whose input hands out `words` (the last first) and whose
/// output takes anything; both answer 4 bytes moved.
fn stream(e: &mut Engine, version: u32, words: Vec<u32>) -> u32 {
    let mut words = words;
    e.register_double(READ, move |e, a| {
        let value = words.pop().unwrap_or(0x5555_5555);
        e.mem.set_u32(a[1], value);
        4u32.into_ret()
    });
    e.register_double(WRITE, |_, _| 4u32.into_ret());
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

/// The other object of a comparison: a copy of `this` (0x60 bytes) with the word at `changed`
/// (an offset, or past the end for none) flipped in its quiet bit.
fn changed_copy(e: &mut Engine, this: u32, changed: u32) -> u32 {
    let other = e.mem.alloc(0x60);
    for i in 0..0x18u32 {
        let word = e.mem.u32(this + 4 * i);
        e.mem.set_u32(other + 4 * i, word);
    }
    if changed < 0x60 {
        let word = e.mem.u32(other + changed);
        e.mem.set_u32(other + changed, word ^ 0x0040_0000);
    }
    other
}

/// The words the stream's reads hand out: the case's floats.
fn read_words(first: u32) -> Vec<u32> {
    (0..12u32)
        .map(|i| FLOATS[((first + i) as usize) % FLOATS.len()] ^ i)
        .collect()
}

#[test]
fn emitter_rtti() {
    Diff::new(entry!(0x00c2_1fd0, emitters::emitter_rtti() -> Ptr<_>))
        .run()
        .assert_same();
}

#[test]
fn emitter_new() {
    // The floats' rotation; a name or none.
    Diff::new(entry!(
        0x00c2_1fe0,
        emitters::emitter_new(
            Ptr<_>,
            u32,
            u32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            u32,
            u32,
            u32,
            u32,
            f32,
            f32,
            f32,
            f32,
        ) -> Ptr<_>
    ))
    .inputs(&[Input::Of(PATTERNS), Input::Of(&[0, 1])])
    .all_words()
    .setup(|e, case| {
        world(e);
        let this = e.mem.alloc(0x60);
        let name = if case.word(1) == 1 {
            let text = e.mem.alloc(8);
            e.mem.set_cstr(text, b"Emit");
            text
        } else {
            0
        };
        let first = case.word(0) as usize;
        let float = |i: usize| FLOATS[(first + i) % FLOATS.len()];
        let mut args = vec![this, name, 0x3e8];
        args.extend((0..6).map(float));
        args.extend([0x1111_0001, 0x2222_0002, 0x3333_0003, 0x4444_0004]);
        args.extend((6..10).map(float));
        args
    })
    .run()
    .assert_same();
}

#[test]
fn emitter_delete() {
    // The flags.
    Diff::new(entry!(
        0x00c2_20a0,
        emitters::emitter_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 2, 3])])
    .setup(|e, case| {
        world(e);
        vec![emitter(e, 0), case.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn emitter_load_binary() {
    // The file version; the words read.
    Diff::new(entry!(
        0x00c2_23b0,
        emitters::emitter_load_binary(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[
        Input::Of(&[0x0a03_0001, 0x0a03_0002, 0x1400_0005]),
        Input::Of(PATTERNS),
    ])
    .setup(|e, case| {
        world(e);
        let stream = stream(e, case.word(0), read_words(case.word(1)));
        vec![emitter(e, 3), stream]
    })
    .run()
    .assert_same();
}

#[test]
fn emitter_save_binary() {
    Diff::new(entry!(
        0x00c2_2530,
        emitters::emitter_save_binary(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        let stream = stream(e, 0x1400_0005, Vec::new());
        vec![emitter(e, case.word(0)), stream]
    })
    .run()
    .assert_same();
}

#[test]
fn emitter_is_equal() {
    // The floats' rotation; the base's answer; the word the other changes (none past the end).
    Diff::new(entry!(
        0x00c2_26a0,
        emitters::emitter_is_equal(Ptr<_>, Ptr<_>) -> bool
    ))
    .inputs(&[
        Input::Of(PATTERNS),
        Input::Of(&[0, 1]),
        Input::Of(&[
            0x18, 0x1c, 0x20, 0x24, 0x28, 0x2c, 0x30, 0x3c, 0x40, 0x44, 0x48, 0x4c, 0x50, 0x100,
        ]),
    ])
    .all_words()
    .setup(|e, case| {
        world(e);
        if case.word(1) == 1 {
            e.register(MODIFIER_IS_EQUAL, |_, _| 1u32.into_ret());
        } else {
            e.register(MODIFIER_IS_EQUAL, |_, _| 0u32.into_ret());
        }
        e.register(COLOR_UNEQUAL, |e, a| {
            let unequal = (0..4).any(|i| e.mem.u32(a[0] + 4 * i) != e.mem.u32(a[1] + 4 * i));
            u32::from(unequal).into_ret()
        });
        let this = emitter(e, case.word(0));
        let other = changed_copy(e, this, case.word(2));
        vec![this, other]
    })
    .run()
    .assert_same();
}

#[test]
fn emitter_viewer_strings() {
    // The floats' rotation; the array's capacity and size.
    Diff::new(entry!(
        0x00c2_2780,
        emitters::emitter_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIPSYS_OBJECTS)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(PATTERNS), Input::Of(&[0, 12]), Input::Of(&[0, 1])])
    .all_words()
    .setup(|e, case| {
        world(e);
        let strings = strings(e, case.word(1), case.word(2));
        vec![emitter(e, case.word(0)), strings]
    })
    .run()
    .assert_same();
}

#[test]
fn volume_set_emitter_object() {
    Diff::new(entry!(
        0x00c1_fa30,
        emitters::volume_set_emitter_object(Ptr<_>, u32)
    ))
    .inputs(&[Input::Word])
    .setup(|e, case| {
        world(e);
        vec![emitter(e, 0), case.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn cylinder_rtti() {
    Diff::new(entry!(0x00c1_fa40, emitters::cylinder_rtti() -> Ptr<_>))
        .run()
        .assert_same();
}

#[test]
fn cylinder_create_clone() {
    // The floats' rotation; the allocation failing or not.
    Diff::new(entry!(
        0x00c1_fba0,
        emitters::cylinder_create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(PATTERNS), Input::Of(&[0, 1])])
    .expect_stops(|case| case.word(1) == 1)
    .setup(|e, case| {
        world(e);
        if case.word(1) == 1 {
            e.register(ALLOCATE, |_, _| Ret::default());
        }
        vec![emitter(e, case.word(0)), 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn cylinder_create() {
    // The allocation failing or not.
    Diff::new(entry!(0x00c1_fbf0, emitters::cylinder_create() -> Ptr<_>))
        .goes_by_address(BY_ADDRESS)
        .inputs(&[Input::Of(&[0, 1])])
        .setup(|e, case| {
            world(e);
            if case.word(0) == 1 {
                e.register(ALLOCATE, |_, _| Ret::default());
            }
            Vec::new()
        })
        .run()
        .assert_same();
}

#[test]
fn cylinder_delete() {
    // The flags.
    Diff::new(entry!(
        0x00c1_fc20,
        emitters::cylinder_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 2, 3])])
    .setup(|e, case| {
        world(e);
        vec![emitter(e, 0), case.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn cylinder_load_binary() {
    // The words read.
    Diff::new(entry!(
        0x00c1_fc40,
        emitters::cylinder_load_binary(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[Input::Of(PATTERNS)])
    .setup(|e, case| {
        world(e);
        let stream = stream(e, 0x1400_0005, read_words(case.word(0)));
        vec![emitter(e, 1), stream]
    })
    .run()
    .assert_same();
}

#[test]
fn cylinder_is_equal() {
    // The floats' rotation; the base's answer; the word the other changes (none past the end).
    Diff::new(entry!(
        0x00c1_f9e0,
        emitters::cylinder_is_equal(Ptr<_>, Ptr<_>) -> bool
    ))
    .inputs(&[
        Input::Of(PATTERNS),
        Input::Of(&[0, 1]),
        Input::Of(&[0x54, 0x58, 0x5c, 0x100]),
    ])
    .all_words()
    .setup(|e, case| {
        world(e);
        if case.word(1) == 1 {
            e.register(VOLUME_IS_EQUAL, |_, _| 1u32.into_ret());
        } else {
            e.register(VOLUME_IS_EQUAL, |_, _| 0u32.into_ret());
        }
        let this = emitter(e, case.word(0));
        let other = changed_copy(e, this, case.word(2));
        vec![this, other]
    })
    .run()
    .assert_same();
}

#[test]
fn cylinder_save_binary() {
    Diff::new(entry!(
        0x00c1_fca0,
        emitters::cylinder_save_binary(Ptr<_>, Ptr<_>)
    ))
    .setup(|e, _| {
        world(e);
        let stream = stream(e, 0x1400_0005, Vec::new());
        vec![emitter(e, 2), stream]
    })
    .run()
    .assert_same();
}

#[test]
fn cylinder_viewer_strings() {
    // The floats' rotation; the array's capacity and size.
    Diff::new(entry!(
        0x00c1_fd00,
        emitters::cylinder_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIPSYS_OBJECTS)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(PATTERNS), Input::Of(&[0, 3]), Input::Of(&[0, 1])])
    .all_words()
    .setup(|e, case| {
        world(e);
        let strings = strings(e, case.word(1), case.word(2));
        vec![emitter(e, case.word(0)), strings]
    })
    .run()
    .assert_same();
}
