//! The differential tests of `NiPSysDragModifier` (`engine_typed::nipsys_objects::drag_modifier`)
//! against its translation in `engine-gamebryo`'s `units/niparticle/nipsysdragmodifier.rs`.
//!
//! The world: a drag modifier of 0x34 bytes whose drag object and target are `NiAVObject`s with a
//! world transform (the translation at its +0x24) and a vtable whose `IsEqual` slot is a double; the
//! particle data (positions, velocities and last-update times from fixed float patterns, the
//! count and the rotation of the patterns from the case); the modifier base's functions, the
//! transforms and the point helpers as doubles (the transform product copies the drag object's
//! transform, so the origin is the drag object's translation); the stream whose reads hand out the
//! case's words and whose link id save is a double; the square root (a double); the allocator and
//! its sized release (`crt`), the viewer string formatters (`nimain_data`) and the string array's
//! store (`process`), by address as doubles. The float functions run under every control word.

use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::nipsys_objects::drag_modifier;

pub(super) const ALLOCATE: u32 = 0x00aa_13e0;
pub(super) const FREE_SIZED: u32 = 0x00aa_1460;
pub(super) const HEADING: u32 = 0x00a7_d330;
pub(super) const OF_BOOL: u32 = 0x00a7_d370;
pub(super) const OF_FLOAT: u32 = 0x00a7_d550;
pub(super) const OF_TEXT: u32 = 0x00a7_d5e0;
pub(super) const STRINGS_SET_SIZE: u32 = 0x0096_ad30;
pub(super) const STRINGS_SET_AT: u32 = 0x0096_ae90;
pub(super) const POINT_LOAD_BINARY: u32 = 0x00a5_9be0;
pub(super) const READ_LINK_ID: u32 = 0x00a6_45b0;
pub(super) const POINT_SAVE_BINARY: u32 = 0x00a6_9780;
pub(super) const POINT_GET_VIEWER_STRING: u32 = 0x00a5_9af0;
pub(super) const POINT_UNEQUAL: u32 = 0x0043_9090;
pub(super) const TRANSFORM_INVERT: u32 = 0x004b_4880;
pub(super) const TRANSFORM_MULTIPLY: u32 = 0x0062_c250;
pub(super) const TRANSFORM_POINT: u32 = 0x004b_4500;
pub(super) const POINT_UNITIZE: u32 = 0x004a_0c10;
pub(super) const SQRT: u32 = 0x00ec_6040;
pub(super) const MODIFIER_CONSTRUCTOR: u32 = 0x00c3_1720;
pub(super) const MODIFIER_DESTRUCTOR: u32 = 0x00c3_1750;
pub(super) const MODIFIER_COPY_MEMBERS: u32 = 0x00c3_1780;
pub(super) const MODIFIER_LOAD_BINARY: u32 = 0x00c3_18b0;
pub(super) const MODIFIER_SAVE_BINARY: u32 = 0x00c3_1950;
pub(super) const MODIFIER_IS_EQUAL: u32 = 0x00c3_1830;
pub(super) const MODIFIER_GET_VIEWER_STRINGS: u32 = 0x00c3_19e0;
pub(super) const FIELD_MODIFIER_CONSTRUCTOR: u32 = 0x00c3_1ff0;
pub(super) const FIELD_MODIFIER_COPY_MEMBERS: u32 = 0x00c3_2020;
pub(super) const FIELD_MODIFIER_IS_EQUAL: u32 = 0x00c3_2060;
pub(super) const FIELD_MODIFIER_LOAD_BINARY: u32 = 0x00c3_2120;
pub(super) const FIELD_MODIFIER_SAVE_BINARY: u32 = 0x00c3_21f0;
pub(super) const FIELD_MODIFIER_GET_VIEWER_STRINGS: u32 = 0x00c3_22b0;

/// The stream's read and write functions (the stream's `+0x24c` and `+0x250` objects' slots at
/// `+8` and `+0xc`), and the stream's link id save (the stream object's vtable slot `+0x30`).
pub(super) const READ: u32 = 0x7200_0008;
pub(super) const WRITE: u32 = 0x7300_000c;
pub(super) const STREAM_SAVE_LINK_ID: u32 = 0x7400_0030;
/// The `IsEqual` slot (`+0x5c`) of the objects' vtables: the drag object's comparison.
pub(super) const OBJECT_IS_EQUAL: u32 = 0x7500_005c;

/// The callees in other families these functions reach with `typed_call!`: the allocator, the
/// sized release, the viewer string formatters and the string array's store.
const BY_ADDRESS: &[u32] = &[
    ALLOCATE,
    FREE_SIZED,
    HEADING,
    OF_TEXT,
    OF_FLOAT,
    STRINGS_SET_AT,
];

pub(super) const TARGET: u32 = 0x10;
pub(super) const DRAG: u32 = 0x18;
pub(super) const AXIS: u32 = 0x1c;
pub(super) const PERCENTAGE: u32 = 0x28;
pub(super) const RANGE: u32 = 0x2c;
pub(super) const FALLOFF: u32 = 0x30;
pub(super) const DATA_ACTIVE: u32 = 0x50;
pub(super) const DATA_VERTICES: u32 = 0x20;
pub(super) const DATA_INFOS: u32 = 0x70;
pub(super) const INFO_SIZE: u32 = 0x1c;
pub(super) const INFO_LAST_UPDATE: u32 = 0x14;

/// Positions of the particles (quiet and signalling NaNs, an infinity, a denormal, plain values),
/// their velocities and their last-update times.
const POSITIONS: [[u32; 3]; 8] = [
    [0, 0, 0],
    [0x3f80_0000, 0, 0],
    [0, 0x4000_0000, 0],
    [0x3f00_0000, 0x3f00_0000, 0x3f00_0000],
    [0x4040_0000, 0x4080_0000, 0],
    [0x7fc0_0000, 0, 0],
    [0x7f80_0000, 0, 0],
    [0x0000_0001, 0, 0],
];
const VELOCITIES: [[u32; 3]; 4] = [
    [0x3f80_0000, 0xbf80_0000, 0x3f00_0000],
    [0x7fc0_0000, 0, 0x3f80_0000],
    [0x7f80_0001, 0x0000_0001, 0x8000_0000],
    [0, 0, 0],
];
const LAST_UPDATES: [u32; 8] = [
    0x3f00_0000,
    0,
    0x3e80_0000,
    0x7fc0_0000,
    0x7f80_0001,
    0x0000_0001,
    0x3f80_0000,
    0x7f80_0000,
];

/// The drag object's and the target's names.
pub(super) const DRAG_NAME: u32 = 0x6200_0001;
pub(super) const TARGET_NAME: u32 = 0x6200_0002;
pub(super) const OBJECT_NAME: u32 = 0x8;

fn copy_words(e: &mut Engine, from: u32, to: u32, count: u32) {
    for i in 0..count {
        let word = e.mem.u32(from + 4 * i);
        e.mem.set_u32(to + 4 * i, word);
    }
}

fn point_differs(e: &Engine, a: u32, b: u32) -> bool {
    (0..3).any(|i| e.mem.u32(a + 4 * i) != e.mem.u32(b + 4 * i))
}

/// The globals the functions read, the allocator, the viewer strings, the transforms and the
/// point helpers: the doubles every case has (`fail`: the allocator answers null).
pub(super) fn common_world(e: &mut Engine, fail: bool) {
    e.map(0x0120_2000, 0x1000);
    e.mem.set_u32(0x0120_2768, 0x6100_0005);
    e.mem.set_u32(0x0120_2770, 0x6100_0006);
    e.map(0x010b_f000, 0x1000);
    e.mem.set_u32(0x010b_fe38, 0x7f7f_ffff);
    e.mem.set_f64(0x010b_fee8, 1.0 / 30.0);
    e.map(0x0101_2000, 0x1000);
    e.mem.set_f64(0x0101_2070, 1.0);
    e.map(0x0101_8000, 0x1000);
    e.mem.set_u32(0x0101_81bc, 0x3d4c_cccd);
    e.map(0x011a_9000, 0x1000);
    e.mem.set_u32(0x011a_946c, 0);
    e.mem.set_u32(0x011a_9470, 0);
    e.mem.set_u32(0x011a_9474, 0x3f80_0000);
    e.map(0x011f_4000, 0x1000);
    e.mem.set_u32(0x011f_426c, 0);
    e.mem.set_u32(0x011f_4270, 0);
    e.mem.set_u32(0x011f_4274, 0);
    for double in [
        FREE_SIZED,
        STRINGS_SET_SIZE,
        POINT_LOAD_BINARY,
        READ_LINK_ID,
        POINT_SAVE_BINARY,
        POINT_UNITIZE,
        MODIFIER_CONSTRUCTOR,
        MODIFIER_DESTRUCTOR,
        MODIFIER_LOAD_BINARY,
        MODIFIER_SAVE_BINARY,
        MODIFIER_GET_VIEWER_STRINGS,
        FIELD_MODIFIER_CONSTRUCTOR,
        FIELD_MODIFIER_LOAD_BINARY,
        FIELD_MODIFIER_SAVE_BINARY,
        FIELD_MODIFIER_GET_VIEWER_STRINGS,
    ] {
        e.register(double, |_, _| Ret::default());
    }
    e.register(MODIFIER_IS_EQUAL, |_, _| 1u32.into_ret());
    e.register(FIELD_MODIFIER_IS_EQUAL, |_, _| 1u32.into_ret());
    e.register(MODIFIER_COPY_MEMBERS, |e, a| {
        if a[1] != 0 {
            e.mem.set_u32(a[1] + TARGET, a[0] ^ a[2]);
        }
        Ret::default()
    });
    e.register(FIELD_MODIFIER_COPY_MEMBERS, |e, a| {
        if a[1] != 0 {
            e.mem.set_u32(a[1] + 0x14, a[0] ^ a[2]);
        }
        Ret::default()
    });
    e.register_double(ALLOCATE, move |e, a| {
        if fail {
            return 0u32.into_ret();
        }
        e.mem.alloc(a[0]).into_ret()
    });
    e.register(HEADING, |_, a| (a[0] ^ 0x5a00_0000).into_ret());
    e.register(OF_BOOL, |_, a| (a[0] ^ a[1].rotate_left(3)).into_ret());
    e.register(OF_FLOAT, |_, a| (a[0] ^ a[1].rotate_left(7)).into_ret());
    e.register(OF_TEXT, |_, a| (a[0] ^ a[1].rotate_left(5)).into_ret());
    e.register(POINT_GET_VIEWER_STRING, |e, a| {
        (e.mem.u32(a[0]) ^ a[1]).into_ret()
    });
    e.register(POINT_UNEQUAL, |e, a| {
        u32::from(point_differs(e, a[0], a[1])).into_ret()
    });
    e.register(TRANSFORM_INVERT, |e, a| {
        copy_words(e, a[0], a[1], 13);
        Ret::default()
    });
    e.register(TRANSFORM_MULTIPLY, |e, a| {
        copy_words(e, a[2], a[1], 13);
        Ret::default()
    });
    e.register(TRANSFORM_POINT, |e, a| {
        copy_words(e, a[2], a[1], 3);
        a[1].into_ret()
    });
    e.register(SQRT, |_, a| {
        let x = f64::from_bits(u64::from(a[0]) | u64::from(a[1]) << 32);
        Ret {
            st0: x.sqrt(),
            ..Ret::default()
        }
    });
    e.register(STRINGS_SET_AT, |e, a| {
        let base = e.mem.u32(a[0] + 4);
        let text = e.mem.u32(a[2]);
        e.mem.set_u32(base + 4 * a[1], text);
        e.mem.set_u16(a[0] + 0xa, a[1] as u16 + 1);
        Ret::default()
    });
}

/// An `NiAVObject` of 0xa0 bytes: its vtable (the `IsEqual` slot a double), its name, and its
/// world transform (0x34 bytes at +0x68) with the translation at +0x24 of it.
pub(super) fn av_object(e: &mut Engine, translation: [u32; 3], name: u32) -> u32 {
    let vtable = e.mem.alloc(0x80);
    e.mem.set_u32(vtable + 0x5c, OBJECT_IS_EQUAL);
    let object = e.mem.alloc(0xa0);
    e.mem.set_u32(object, vtable);
    e.mem.set_u32(object + OBJECT_NAME, name);
    for i in 0..13u32 {
        e.mem.set_u32(object + 0x68 + 4 * i, 0x7100_0000 | i);
    }
    for (i, word) in translation.into_iter().enumerate() {
        e.mem.set_u32(object + 0x68 + 0x24 + 4 * i as u32, word);
    }
    object
}

/// The particle data of `count` particles: positions, velocities and last-update times from the
/// patterns, from the pattern `shift` on.
pub(super) fn particle_data(e: &mut Engine, count: u32, shift: u32) -> u32 {
    let data = e.mem.alloc(0x80);
    e.mem.set_u16(data + DATA_ACTIVE, count as u16);
    let vertices = e.mem.alloc(count.max(1) * 12);
    let infos = e.mem.alloc(count.max(1) * INFO_SIZE);
    for i in 0..count {
        let k = (i + shift) as usize;
        let position = POSITIONS[k % POSITIONS.len()];
        let velocity = VELOCITIES[k % VELOCITIES.len()];
        let vertex = vertices + i * 12;
        let info = infos + i * INFO_SIZE;
        for c in 0..3usize {
            e.mem.set_u32(vertex + 4 * c as u32, position[c]);
            e.mem.set_u32(info + 4 * c as u32, velocity[c]);
        }
        e.mem.set_u32(
            info + INFO_LAST_UPDATE,
            LAST_UPDATES[k % LAST_UPDATES.len()],
        );
    }
    e.mem.set_u32(data + DATA_VERTICES, vertices);
    e.mem.set_u32(data + DATA_INFOS, infos);
    data
}

/// A stream whose reads hand out `words` (the last first) and whose link id save is a double; both
/// answer 4 bytes moved.
pub(super) fn stream(e: &mut Engine, words: Vec<u32>) -> u32 {
    let mut words = words;
    e.register_double(READ, move |e, a| {
        let value = words.pop().unwrap_or(0x5555_5555);
        e.mem.set_u32(a[1], value);
        4u32.into_ret()
    });
    e.register_double(WRITE, |_, _| 4u32.into_ret());
    e.register(STREAM_SAVE_LINK_ID, |_, _| Ret::default());
    let vtable = e.mem.alloc(0x40);
    e.mem.set_u32(vtable + 0x30, STREAM_SAVE_LINK_ID);
    let input = e.mem.alloc(0x10);
    e.mem.set_u32(input + 4, 0x100);
    e.mem.set_u32(input + 8, READ);
    let output = e.mem.alloc(0x10);
    e.mem.set_u32(output + 4, 0x200);
    e.mem.set_u32(output + 0xc, WRITE);
    let stream = e.mem.alloc(0x290);
    e.mem.set_u32(stream, vtable);
    e.mem.set_u32(stream + 0x24c, input);
    e.mem.set_u32(stream + 0x250, output);
    stream
}

/// A viewer-string array (`m_pBase` +4, capacity +8, size +0xA, grow-by +0xE).
pub(super) fn strings(e: &mut Engine, capacity: u32, size: u32) -> u32 {
    let strings = e.mem.alloc(0x10);
    let base = e.mem.alloc(0x80);
    e.mem.set_u32(strings + 4, base);
    e.mem.set_u16(strings + 8, capacity as u16);
    e.mem.set_u16(strings + 0xa, size as u16);
    e.mem.set_u16(strings + 0xe, 2);
    strings
}

#[test]
fn scalar_deleting_destructor() {
    Diff::new(entry!(
        0x00c2_3cf0,
        drag_modifier::scalar_deleting_destructor(Ptr<_>, u32) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[1, 0, 2, 3])])
    .setup(|e, case| {
        common_world(e, false);
        let this = e.mem.alloc(0x34);
        vec![this, case.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn rtti() {
    Diff::new(entry!(0x00c2_c0a0, drag_modifier::rtti() -> u32))
        .run()
        .assert_same();
}

#[test]
fn constructor() {
    // The defaults the constructor copies: the range and falloff (the float at `010bfe38`) and the
    // percentage (at `010181bc`), as the exe has them and as the case gives them.
    Diff::new(entry!(
        0x00c2_c030,
        drag_modifier::fn_00c2c030(Ptr<_>) -> Ptr<_>
    ))
    .all_words()
    .inputs(&[
        Input::Of(&[0x7f7f_ffff, 0x7fc0_0000, 0x7f80_0001, 0x0000_0001]),
        Input::Of(&[0x3d4c_cccd, 0x7f80_0001, 0x8000_0000]),
    ])
    .setup(|e, case| {
        common_world(e, false);
        e.mem.set_u32(0x010b_fe38, case.word(0));
        e.mem.set_u32(0x0101_81bc, case.word(1));
        let this = e.mem.alloc(0x34);
        e.mem.set_u32(this + DRAG, 0x5555_0000);
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_creator() {
    Diff::new(entry!(0x00c2_c080, drag_modifier::stream_creator() -> Ptr<_>))
        .all_words()
        .goes_by_address(BY_ADDRESS)
        .inputs(&[Input::Of(&[1, 0])])
        .setup(|e, case| {
            common_world(e, case.word(0) == 0);
            Vec::new()
        })
        .run()
        .assert_same();
}

#[test]
fn create_clone() {
    // The allocation's answer (null is a null clone: the assignments into it stop both sides alike),
    // and the modifier's percentage, range and falloff (quiet and signalling NaNs, zeros, plain).
    Diff::new(entry!(
        0x00c2_c0b0,
        drag_modifier::create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .all_words()
    .goes_by_address(BY_ADDRESS)
    .expect_stops(|case| case.word(0) == 0)
    .inputs(&[
        Input::Of(&[1, 0]),
        Input::Of(&[0x3f00_0000, 0x7fc0_0000, 0x7f80_0001, 0, 0x0000_0001]),
        Input::Of(&[0x7f7f_ffff, 0, 0x7f80_0000]),
        Input::Of(&[0x4080_0000, 0x7f80_0001, 0x7fc0_0000]),
    ])
    .setup(|e, case| {
        common_world(e, case.word(0) == 0);
        let this = e.mem.alloc(0x34);
        for i in 0..3u32 {
            e.mem.set_u32(this + AXIS + 4 * i, 0x3f00_0000 | i);
        }
        e.mem.set_u32(this + PERCENTAGE, case.word(1));
        e.mem.set_u32(this + RANGE, case.word(2));
        e.mem.set_u32(this + FALLOFF, case.word(3));
        vec![this, 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn update() {
    // The time, the percentage, the range, the falloff, the drag object's origin, the axis, the
    // particle count, whether there is a drag object, the pattern the particles start at. Each
    // case's plain values are the first of each input: a percentage of 0.5, a range of 0 and a
    // falloff of 4 (so particles at 0 keep their strength, those between 0 and 4 lose some and
    // those at 5 stop), three particles.
    Diff::new(entry!(
        0x00c2_c170,
        drag_modifier::update(Ptr<_>, f32, Ptr<_>)
    ))
    .all_words()
    .inputs(&[
        Input::Of(&[
            0x3f80_0000,
            0x7fc0_0000,
            0x7f80_0001,
            0x0000_0001,
            0x7f80_0000,
            0,
        ]),
        Input::Of(&[
            0x3f00_0000,
            0,
            0x7fc0_0000,
            0x3f80_0000,
            0x4080_0000,
            0x7f80_0001,
        ]),
        Input::Of(&[0, 0x3f80_0000, 0x4000_0000, 0x7f80_0000]),
        Input::Of(&[0x4080_0000, 0x3f80_0000, 0x7f80_0000, 0]),
        Input::Of(&[0, 0x3f80_0000, 0x7fc0_0000, 0x7f80_0000]),
        Input::Of(&[0x3f80_0000, 0, 0x7fc0_0000, 0x7f80_0001]),
        Input::Of(&[3, 0, 1, 6]),
        Input::Of(&[1, 0]),
        Input::Of(&[0, 3, 5]),
    ])
    .setup(|e, case| {
        common_world(e, false);
        let target = av_object(e, [0, 0, 0], TARGET_NAME);
        let drag = if case.word(7) != 0 {
            av_object(e, [case.word(4), 0, 0], DRAG_NAME)
        } else {
            0
        };
        let this = e.mem.alloc(0x34);
        e.mem.set_u32(this + TARGET, target);
        e.mem.set_u32(this + DRAG, drag);
        e.mem.set_u32(this + AXIS, case.word(5));
        e.mem.set_u32(this + AXIS + 4, 0x3f00_0000);
        e.mem.set_u32(this + AXIS + 8, 0x3f80_0000);
        e.mem.set_u32(this + PERCENTAGE, case.word(1));
        e.mem.set_u32(this + RANGE, case.word(2));
        e.mem.set_u32(this + FALLOFF, case.word(3));
        let data = particle_data(e, case.word(6), case.word(8));
        vec![this, case.word(0), data]
    })
    .run()
    .assert_same();
}

#[test]
fn load_binary() {
    Diff::new(entry!(
        0x00c2_c450,
        drag_modifier::load_binary(Ptr<_>, Ptr<_>)
    ))
    .all_words()
    .inputs(&[
        Input::Of(&[
            0x3f00_0000,
            0x7fc0_0000,
            0x7f80_0001,
            0x0000_0001,
            0x8000_0000,
        ]),
        Input::Of(&[0x7f7f_ffff, 0, 0x7f80_0000]),
        Input::Of(&[0x4080_0000, 0x3f80_0000, 0x7f80_0001]),
    ])
    .setup(|e, case| {
        common_world(e, false);
        let this = e.mem.alloc(0x34);
        // The reads come in the order percentage, range, falloff: the last word first.
        let stream = stream(e, vec![case.word(2), case.word(1), case.word(0)]);
        vec![this, stream]
    })
    .run()
    .assert_same();
}

#[test]
fn save_binary() {
    Diff::new(entry!(
        0x00c2_c4f0,
        drag_modifier::save_binary(Ptr<_>, Ptr<_>)
    ))
    .all_words()
    .inputs(&[
        Input::Of(&[1, 0]),
        Input::Of(&[0x3f00_0000, 0x7fc0_0000, 0x7f80_0001]),
        Input::Of(&[0x7f7f_ffff, 0x0, 0x7f80_0000]),
        Input::Of(&[0x4080_0000, 0x0000_0001, 0x7fc0_0000]),
    ])
    .setup(|e, case| {
        common_world(e, false);
        let this = e.mem.alloc(0x34);
        if case.word(0) != 0 {
            let drag = av_object(e, [0, 0, 0], DRAG_NAME);
            e.mem.set_u32(this + DRAG, drag);
        }
        e.mem.set_u32(this + PERCENTAGE, case.word(1));
        e.mem.set_u32(this + RANGE, case.word(2));
        e.mem.set_u32(this + FALLOFF, case.word(3));
        let stream = stream(e, Vec::new());
        vec![this, stream]
    })
    .run()
    .assert_same();
}

#[test]
fn is_equal() {
    // The base's answer, the two drag objects (present or not), the drag object's own comparison,
    // the axes' comparison, and the other modifier's percentage, range and falloff.
    Diff::new(entry!(
        0x00c2_c590,
        drag_modifier::is_equal(Ptr<_>, Ptr<_>) -> bool
    ))
    .all_words()
    .inputs(&[
        Input::Of(&[1, 0]),
        Input::Of(&[1, 0]),
        Input::Of(&[1, 0]),
        Input::Of(&[1, 0]),
        Input::Of(&[0, 1]),
        Input::Of(&[0x3f00_0000, 0x7fc0_0000, 0x3f80_0000, 0x0000_0001]),
        Input::Of(&[0x7f7f_ffff, 0x7fc0_0000, 0]),
        Input::Of(&[0x4080_0000, 0x7f80_0000, 0]),
    ])
    .setup(|e, case| {
        common_world(e, false);
        let base = case.word(0);
        e.register_double(MODIFIER_IS_EQUAL, move |_, _| base.into_ret());
        let object = case.word(3);
        e.register_double(OBJECT_IS_EQUAL, move |_, _| object.into_ret());
        let axes = case.word(4);
        e.register_double(POINT_UNEQUAL, move |_, _| axes.into_ret());
        let this = e.mem.alloc(0x34);
        let other = e.mem.alloc(0x34);
        if case.word(1) != 0 {
            let drag = av_object(e, [0, 0, 0], DRAG_NAME);
            e.mem.set_u32(this + DRAG, drag);
        }
        if case.word(2) != 0 {
            let drag = av_object(e, [0, 0, 0], DRAG_NAME);
            e.mem.set_u32(other + DRAG, drag);
        }
        e.mem.set_u32(this + PERCENTAGE, 0x3f00_0000);
        e.mem.set_u32(this + RANGE, 0x7f7f_ffff);
        e.mem.set_u32(this + FALLOFF, 0x4080_0000);
        e.mem.set_u32(other + PERCENTAGE, case.word(5));
        e.mem.set_u32(other + RANGE, case.word(6));
        e.mem.set_u32(other + FALLOFF, case.word(7));
        vec![this, other]
    })
    .run()
    .assert_same();
}

#[test]
fn get_viewer_strings() {
    // Whether there is a drag object, the array's capacity and size (grown when full), and the
    // percentage, range and falloff.
    Diff::new(entry!(
        0x00c2_c620,
        drag_modifier::get_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .all_words()
    .goes_by_address(BY_ADDRESS)
    .inputs(&[
        Input::Of(&[1, 0]),
        Input::Of(&[4, 1]),
        Input::Of(&[1, 4]),
        Input::Of(&[0x3f00_0000, 0x7f80_0001, 0x7fc0_0000, 0x0000_0001]),
        Input::Of(&[0x7f7f_ffff, 0, 0x7f80_0000]),
        Input::Of(&[0x4080_0000, 0x7fc0_0000, 0]),
    ])
    .setup(|e, case| {
        common_world(e, false);
        let this = e.mem.alloc(0x34);
        if case.word(0) != 0 {
            let drag = av_object(e, [0, 0, 0], DRAG_NAME);
            e.mem.set_u32(this + DRAG, drag);
        }
        e.mem.set_u32(this + PERCENTAGE, case.word(3));
        e.mem.set_u32(this + RANGE, case.word(4));
        e.mem.set_u32(this + FALLOFF, case.word(5));
        let strings = strings(e, case.word(1), case.word(2));
        vec![this, strings]
    })
    .run()
    .assert_same();
}
