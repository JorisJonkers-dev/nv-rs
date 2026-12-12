//! The differential tests of `NiTriStrips`, `NiTriStripsData` and `NiTriStripsDynamicData`
//! (`engine_typed::nimain_data::tri_strips`) against their translations in `engine-gamebryo`'s
//! `units/nimain/nitristrips.rs`, `nitristripsdata.rs`, `nitristripsdata_xenon.rs` and
//! `nitristripsdynamicdata.rs`.
//!
//! The world: a data or geometry object of 0xD0 bytes drawn from the case's seed, its vtable a
//! table whose `GetGroup` slot (+0x80) answers the word at +0x30 and whose triangle-indices slot
//! (+0xAC) writes three indices from the triangle; strips, lists and an object group where the case
//! asks for them; doubles for `NiTriBasedGeom`'s and `NiTriBasedGeomData`'s functions, the
//! allocators, the group's destructor, the text formatter, the string array, the immediate render,
//! the normals' creation and change mark, the unit scaling and `UnitizeVectors`; the class names and
//! field names mapped at their exe addresses; a stream whose read function hands out the case's
//! words (and fills an array read with a pattern) and whose write function only answers. This
//! family's members run as themselves on every side.

use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::nimain_data::{tri_strips, NIMAIN_DATA};

const GEOM_NEW_WITH_DATA: u32 = 0x00a8_9720;
const GEOM_NEW: u32 = 0x00a8_9740;
const GEOM_COPY_MEMBERS: u32 = 0x00a9_b140;
const GEOM_VIEWER_STRINGS: u32 = 0x00a8_97c0;
const DATA_NEW_WITH_STRIPS: u32 = 0x00a7_5dc0;
const DATA_NEW: u32 = 0x00a7_5e20;
const BASE_DROP: u32 = 0x00a8_a990;
const BASE_IS_EQUAL: u32 = 0x00a8_a9c0;
const BASE_LOAD_BINARY: u32 = 0x00a8_aa30;
const BASE_SAVE_BINARY: u32 = 0x00a8_aa70;
const BASE_VIEWER_STRINGS: u32 = 0x00a8_aab0;
const GET_GROUP: u32 = 0x00a6_69c0;
const BASE_BLOCK_ALLOCATION_SIZE: u32 = 0x00a6_6f90;
const GROUP_DROP: u32 = 0x00a8_a670;
const NI_ALLOCATE: u32 = 0x00aa_1070;
const NI_FREE: u32 = 0x00aa_10f0;
const NI_SPRINTF: u32 = 0x00a3_05b0;
const STRINGS_SET_SIZE: u32 = 0x0096_ad30;
const STRINGS_SET_AT: u32 = 0x0096_ae90;
const ALLOCATE: u32 = 0x00aa_13e0;
const FREE_SIZED: u32 = 0x00aa_1460;
const RENDER_IMMEDIATE: u32 = 0x00a8_0610;
const CREATE_NORMALS: u32 = 0x00a6_69f0;
const MARK_AS_CHANGED: u32 = 0x00a6_7090;
const UNITIZE_VECTORS: u32 = 0x00a7_e960;
const SCALE_TO_UNIT: u32 = 0x0052_5340;

/// The stream's read and write functions, the stand-ins of the object's vtable slots +0x80 and
/// +0xAC, and of the renderer's slot +0x1B0.
const READ: u32 = 0x7200_0008;
const WRITE: u32 = 0x7300_000c;
const SLOT_GROUP: u32 = 0x7100_0080;
const SLOT_INDICES: u32 = 0x7100_00ac;
const SLOT_RENDER: u32 = 0x7100_01b0;

/// The callees in other families these functions reach with `typed_call!`.
const BY_ADDRESS: &[u32] = &[
    ALLOCATE,
    FREE_SIZED,
    STRINGS_SET_AT,
    RENDER_IMMEDIATE,
    CREATE_NORMALS,
    MARK_AS_CHANGED,
];

/// The seeds the object's words are drawn from.
const SEEDS: &[u32] = &[0, 1, 0x5a5a_5a5a];

/// Float patterns: 0, -0, 1, 1.5, -2.25, a quiet NaN, a signalling NaN, an infinity, a denormal,
/// 3e5.
const FLOATS: &[u32] = &[
    0,
    0x8000_0000,
    0x3f80_0000,
    0x3fc0_0000,
    0xc010_0000,
    0x7fc0_0000,
    0x7f80_0001,
    0x7f80_0000,
    0x0000_0001,
    0x4892_7c00,
];

/// The file versions a load is tried with: before, at and after 10.0.1.17.
const VERSIONS: [u32; 3] = [0x0a00_0110, 0x0a00_0111, 0x1400_0207];

fn nothing(_: &mut Engine, _: &[u32]) -> Ret {
    Ret::default()
}

/// The doubles every case has, the class and field names, and the vtable stand-ins.
fn world(e: &mut Engine) {
    for double in [
        GEOM_NEW,
        GEOM_COPY_MEMBERS,
        GEOM_VIEWER_STRINGS,
        DATA_NEW,
        BASE_DROP,
        BASE_LOAD_BINARY,
        BASE_SAVE_BINARY,
        BASE_VIEWER_STRINGS,
        GROUP_DROP,
        NI_FREE,
        STRINGS_SET_SIZE,
        FREE_SIZED,
        RENDER_IMMEDIATE,
        CREATE_NORMALS,
        MARK_AS_CHANGED,
        UNITIZE_VECTORS,
        SLOT_RENDER,
    ] {
        e.register(double, nothing);
    }
    // The base constructor with data keeps the data at +0xB8.
    e.register(GEOM_NEW_WITH_DATA, |e, a| {
        e.mem.set_u32(a[0] + 0xb8, a[1]);
        Ret::default()
    });
    // The data constructor marks its block with its last word and answers the block plus 4.
    e.register(DATA_NEW_WITH_STRIPS, |e, a| {
        e.mem.set_u32(a[0], a[11] ^ a[1]);
        (a[0] + 4).into_ret()
    });
    e.register(BASE_IS_EQUAL, |e, a| e.mem.u32(a[0] + 0x10).into_ret());
    e.register(BASE_BLOCK_ALLOCATION_SIZE, |e, a| {
        e.mem.u32(a[0] + 0x14).into_ret()
    });
    e.register(GET_GROUP, |e, a| e.mem.u32(a[0] + 0x30).into_ret());
    e.register(SLOT_GROUP, |e, a| e.mem.u32(a[0] + 0x30).into_ret());
    // The triangle's indices: the triangle, twice it and three times it, in 16 bits each.
    e.register(SLOT_INDICES, |e, a| {
        for (i, out) in [a[2], a[3], a[4]].into_iter().enumerate() {
            e.mem
                .set_u16(out, (a[1].wrapping_mul(i as u32 + 1) % 5) as u16);
        }
        Ret::default()
    });
    for allocator in [ALLOCATE, NI_ALLOCATE] {
        e.register(allocator, |e, a| {
            let size = a[0].clamp(4, 0x400);
            let block = e.mem.alloc(size);
            for i in 0..size / 4 {
                e.mem.set_u32(block + 4 * i, 0xcdcd_0000 | i);
            }
            block.into_ret()
        });
    }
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
    // The unit scaling swaps the halves of the first float's word, so what is added afterwards
    // depends on what was stored there.
    e.register(SCALE_TO_UNIT, |e, a| {
        let first = e.mem.u32(a[0]);
        e.mem.set_u32(a[0], first.rotate_left(16));
        Ret::default()
    });
    e.map(0x0109_d000, 0x2000);
    for (at, text) in [
        (0x0109_d984, &b"m_usStrips"[..]),
        (0x0109_d970, b"m_pusStripLengths"),
        (0x0109_d960, b"m_pusStripLists"),
        (0x0109_e3f4, b"m_usActiveVertices"),
        (0x0109_e3e0, b"m_usActiveTriangles"),
    ] {
        e.mem.set_cstr(at, text);
    }
    e.map(0x011f_4000, 0x2000);
    let class = e.mem.alloc(0x20);
    e.mem.set_cstr(class, b"NiTriStripsData");
    e.mem.set_u32(0x011f_4a20, class + 2);
    e.mem.set_u32(0x011f_4a70, class);
    e.mem.set_u32(0x011f_5e8c, class + 4);
}

/// An object of 0xD0 bytes from `seed` with no group (+0x30), its vtable a table whose slots +0x80
/// and +0xAC are the stand-ins.
fn object(e: &mut Engine, seed: u32) -> u32 {
    let this = e.mem.alloc(0xd0);
    for i in 0..0x34u32 {
        e.mem
            .set_u32(this + 4 * i, i.wrapping_mul(0x9e37_79b9) ^ seed);
    }
    let vtable = e.mem.alloc(0x100);
    e.mem.set_u32(vtable + 0x80, SLOT_GROUP);
    e.mem.set_u32(vtable + 0xac, SLOT_INDICES);
    e.mem.set_u32(this, vtable);
    e.mem.set_u32(this + 0x30, 0);
    this
}

/// An object group (free pointer +8, reference count +0xC) with `count` references.
fn group(e: &mut Engine, count: u32) -> u32 {
    let group = e.mem.alloc(0x10);
    let free = e.mem.alloc(0x100);
    e.mem.set_u32(group + 8, free);
    e.mem.set_u32(group + 0xc, count);
    group
}

/// A list of `n` 16-bit words from `first` on, each the one before plus `step`, modulo `modulo`.
fn list(e: &mut Engine, n: u32, first: u32, step: u32, modulo: u32) -> u32 {
    let at = e.mem.alloc((2 * n).max(4));
    for i in 0..n {
        e.mem
            .set_u16(at + 2 * i, ((first + i * step) % modulo) as u16);
    }
    at
}

/// Out words for the getters, each a pattern.
fn outs(e: &mut Engine, n: u32) -> Vec<u32> {
    (0..n)
        .map(|i| {
            let at = e.mem.alloc(4);
            e.mem.set_u32(at, 0xa5a5_0000 | i);
            at
        })
        .collect()
}

/// A stream of file version `version` whose input follows `script` (the last read first): a word
/// for a read of one value (written at the read's width), `None` for an array read (filled with a
/// pattern); its output takes anything. Both answer the bytes asked for plus `extra`.
fn stream(e: &mut Engine, version: u32, script: Vec<Option<u32>>, extra: u32) -> u32 {
    let mut script = script;
    e.register_double(READ, move |e, a| {
        let bytes = a[2];
        match script.pop().unwrap_or(Some(0x5555_5555)) {
            Some(value) => match bytes {
                1 => e.mem.set_u8(a[1], value as u8),
                2 => e.mem.set_u16(a[1], value as u16),
                _ => e.mem.set_u32(a[1], value),
            },
            None => {
                for i in 0..bytes.min(0x100) {
                    e.mem.set_u8(a[1] + i, (i * 7 + bytes) as u8);
                }
            }
        }
        bytes.wrapping_add(extra).into_ret()
    });
    e.register_double(WRITE, move |_, a| a[2].wrapping_add(extra).into_ret());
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

/// A data object with `strips` strips of lengths 3, 4, 5, ... (+0x44, +0x48), their lists
/// (+0x4C) and 7 triangles (+0x40).
fn stripped(e: &mut Engine, seed: u32, strips: u32) -> u32 {
    let this = object(e, seed);
    e.mem.set_u16(this + 0x44, strips as u16);
    e.mem.set_u16(this + 0x40, 7);
    let lengths = list(e, strips, 3, 1, 100);
    e.mem.set_u32(this + 0x48, lengths);
    let lists = list(e, 2 * strips + 7, 1, 3, 11);
    e.mem.set_u32(this + 0x4c, lists);
    this
}

#[test]
fn strips_new() {
    // Whether the allocation succeeds; the seed of the eleven words.
    Diff::new(entry!(
        0x00a7_1c40,
        tri_strips::strips_new(
            Ptr<_>,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
            u32,
        ) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1]), Input::Of(SEEDS)])
    .setup(|e, case| {
        world(e);
        if case.word(0) == 0 {
            e.register(ALLOCATE, |_, _| Ret::default());
        }
        let this = object(e, case.word(1));
        let mut words = vec![this];
        words.extend((1..12u32).map(|i| i.wrapping_mul(0x0101_0101) ^ case.word(1)));
        words
    })
    .run()
    .assert_same();
}

#[test]
fn strips_new_with_data() {
    Diff::new(entry!(
        0x00a7_1cc0,
        tri_strips::strips_new_with_data(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .inputs(&[Input::Of(SEEDS), Input::Of(&[0, 0x0040_1000])])
    .setup(|e, case| {
        world(e);
        vec![object(e, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}

#[test]
fn strips_rtti() {
    Diff::new(entry!(0x00a7_1d20, tri_strips::strips_rtti() -> Ptr<_>))
        .run()
        .assert_same();
}

#[test]
fn strips_render_immediate() {
    // The renderer's draw mode; its immediate flag.
    Diff::new(entry!(
        0x00a7_1d30,
        tri_strips::strips_render_immediate(Ptr<_>, Ptr<_>)
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 2, 3]), Input::Of(&[0, 1, 2, 0x101])])
    .setup(|e, case| {
        world(e);
        let renderer = e.mem.alloc(0x210);
        let vtable = e.mem.alloc(0x200);
        e.mem.set_u32(vtable + 0x1b0, SLOT_RENDER);
        e.mem.set_u32(renderer, vtable);
        e.mem.set_u32(renderer + 0x200, case.word(0));
        e.mem.set_u32(renderer + 0x208, case.word(1));
        vec![object(e, 1), renderer]
    })
    .run()
    .assert_same();
}

#[test]
fn strips_create_clone() {
    // Whether the allocation succeeds; the cloning process.
    Diff::new(entry!(
        0x00a7_1db0,
        tri_strips::strips_create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1]), Input::Of(&[0, 0x0040_1000])])
    .setup(|e, case| {
        world(e);
        if case.word(0) == 0 {
            e.register(ALLOCATE, |_, _| Ret::default());
        }
        vec![object(e, 2), case.word(1)]
    })
    .run()
    .assert_same();
}

#[test]
fn model_triangle() {
    // The triangle.
    Diff::new(entry!(
        0x00a7_1e00,
        tri_strips::model_triangle(Ptr<_>, u32, u32, u32, u32)
    ))
    .inputs(&[Input::Of(&[0, 1, 2, 3, 7, 0x1_0003])])
    .setup(|e, case| {
        world(e);
        let this = object(e, 0);
        let data = object(e, 1);
        let vertices = e.mem.alloc(0x40);
        e.mem.set_u32(data + 0x20, vertices);
        e.mem.set_u32(this + 0xb8, data);
        let mut words = vec![this, case.word(0)];
        words.extend(outs(e, 3));
        words
    })
    .run()
    .assert_same();
}

#[test]
fn strips_viewer_strings() {
    // The seed; the array's capacity and size.
    Diff::new(entry!(
        0x00a7_1e70,
        tri_strips::strips_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIMAIN_DATA)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(SEEDS), Input::Of(&[0, 1, 8]), Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        let strings = strings(e, case.word(1), case.word(2));
        vec![object(e, case.word(0)), strings]
    })
    .run()
    .assert_same();
}

#[test]
fn strip_data() {
    // The seed; the strip count.
    Diff::new(entry!(
        0x00a7_5f40,
        tri_strips::strip_data(Ptr<_>, u32, u32, u32, u32)
    ))
    .inputs(&[Input::Of(SEEDS), Input::Of(&[0, 1, 0x7fff, 0xffff])])
    .setup(|e, case| {
        world(e);
        let this = object(e, case.word(0));
        e.mem.set_u16(this + 0x44, case.word(1) as u16);
        let mut words = vec![this];
        words.extend(outs(e, 4));
        words
    })
    .run()
    .assert_same();
}

/// Two data objects for the comparisons: the base's answer (a word at +0x10 of this one); the strip
/// counts (2 and 2, 2 and 3, 0 and 0); a difference in the lengths or lists at entry `diff` (none
/// past the end: 0 to 1 the lengths, 2 to 12 the lists).
fn pair(e: &mut Engine, answer: u32, strips: u32, diff: u32) -> (u32, u32) {
    let (mine, theirs) = match strips {
        0 => (2, 2),
        1 => (2, 3),
        _ => (0, 0),
    };
    let this = stripped(e, 1, mine);
    let other = stripped(e, 2, theirs);
    e.mem.set_u32(this + 0x10, answer);
    // The same arrays' contents on both sides first.
    for (field, n) in [(0x48, 3), (0x4c, 2 * 3 + 7)] {
        let a = e.mem.u32(this + field);
        let b = e.mem.u32(other + field);
        for i in 0..n.min(if field == 0x48 { mine } else { 2 * mine + 7 }) {
            e.mem.set_u16(b + 2 * i, e.mem.u16(a + 2 * i));
        }
    }
    if diff < 2 {
        let at = e.mem.u32(other + 0x48) + 2 * diff;
        e.mem.set_u16(at, e.mem.u16(at) ^ 0x10);
    } else if diff < 13 {
        let at = e.mem.u32(other + 0x4c) + 2 * (diff - 2);
        e.mem.set_u16(at, e.mem.u16(at) ^ 0x10);
    }
    (this, other)
}

#[test]
fn data_is_equal() {
    // The base's answer; the strip counts; the entry that differs (20: none).
    Diff::new(entry!(
        0x00a7_5f80,
        tri_strips::data_is_equal(Ptr<_>, Ptr<_>) -> bool
    ))
    .inputs(&[
        Input::Of(&[0, 1, 0x100, 0x101]),
        Input::Of(&[0, 1, 2]),
        Input::Of(&[0, 1, 2, 7, 12, 20]),
    ])
    .setup(|e, case| {
        world(e);
        let (this, other) = pair(e, case.word(0), case.word(1), case.word(2));
        vec![this, other]
    })
    .run()
    .assert_same();
}

#[test]
fn block_allocation_size() {
    // The seed; the strip count.
    Diff::new(entry!(
        0x00a7_6020,
        tri_strips::block_allocation_size(Ptr<_>) -> u32
    ))
    .inputs(&[Input::Of(SEEDS), Input::Of(&[0, 1, 3, 0xffff])])
    .setup(|e, case| {
        world(e);
        let this = object(e, case.word(0));
        e.mem.set_u16(this + 0x44, case.word(1) as u16);
        vec![this]
    })
    .run()
    .assert_same();
}

#[test]
fn data_drop() {
    // The group's references (0: no group).
    Diff::new(entry!(0x00a7_6040, tri_strips::data_drop(Ptr<_>)))
        .goes_by_address(BY_ADDRESS)
        .inputs(&[Input::Of(&[0, 1, 2, 3])])
        .setup(|e, case| {
            world(e);
            let this = stripped(e, 1, 2);
            if case.word(0) != 0 {
                let group = group(e, case.word(0));
                e.mem.set_u32(this + 0x30, group);
            }
            vec![this]
        })
        .run()
        .assert_same();
}

#[test]
fn replace_strips() {
    // The group's references (0: no group); whether the lengths and the lists are the old ones;
    // the new strip count.
    Diff::new(entry!(
        0x00a7_60c0,
        tri_strips::replace_strips(Ptr<_>, u32, u32, u32)
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[
        Input::Of(&[0, 1, 3]),
        Input::Of(&[0, 1]),
        Input::Of(&[0, 1]),
        Input::Of(&[0, 1, 3, 0x1_0002]),
    ])
    .setup(|e, case| {
        world(e);
        let this = stripped(e, 1, 2);
        if case.word(0) != 0 {
            let group = group(e, case.word(0));
            e.mem.set_u32(this + 0x30, group);
        }
        let lengths = if case.word(1) == 1 {
            e.mem.u32(this + 0x48)
        } else {
            list(e, 4, 2, 3, 9)
        };
        let lists = if case.word(2) == 1 {
            e.mem.u32(this + 0x4c)
        } else {
            list(e, 8, 0, 1, 8)
        };
        vec![this, case.word(3), lengths, lists]
    })
    .run()
    .assert_same();
}

#[test]
fn data_delete() {
    // The group's references (0: no group); the flags.
    Diff::new(entry!(
        0x00a7_61a0,
        tri_strips::data_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .family(&NIMAIN_DATA)
    .goes_by_address(BY_ADDRESS)
    .translation_calls_plainly(&[0x00a7_6040])
    .inputs(&[Input::Of(&[0, 1, 2]), Input::Of(&[0, 1, 2, 3])])
    .setup(|e, case| {
        world(e);
        let this = stripped(e, 1, 2);
        if case.word(0) != 0 {
            let group = group(e, case.word(0));
            e.mem.set_u32(this + 0x30, group);
        }
        vec![this, case.word(1)]
    })
    .run()
    .assert_same();
}

/// The reads of a load, in order: the strip count; with strips the lengths, the presence byte
/// (from 10.0.1.17) and the lists when present. Reversed, for [`stream`].
fn load_script(case: &engine_core::typed::diff::Case) -> (u32, Vec<Option<u32>>) {
    let version = VERSIONS[case.word(0) as usize];
    let strips = case.word(1);
    let mut script = vec![Some(strips)];
    if strips != 0 {
        script.push(None);
        let present = if version >= 0x0a00_0111 {
            script.push(Some(case.word(2)));
            case.word(2) != 0
        } else {
            true
        };
        if present {
            script.push(None);
        }
    }
    script.reverse();
    (version, script)
}

/// A data object for a load: the group's references (0: no group).
fn loaded(e: &mut Engine, references: u32) -> u32 {
    let this = object(e, 1);
    e.mem.set_u16(this + 0x40, 5);
    if references != 0 {
        let group = group(e, references);
        e.mem.set_u32(this + 0x30, group);
    }
    this
}

#[test]
fn data_load_binary() {
    // The version; the strip count; the presence byte; a group; the bytes the stream answers
    // beyond those asked.
    Diff::new(entry!(
        0x00a7_61c0,
        tri_strips::data_load_binary(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[
        Input::Of(&[0, 1, 2]),
        Input::Of(&[0, 1, 3]),
        Input::Of(&[0, 1, 0x100]),
        Input::Of(&[0, 2]),
        Input::Of(&[0, 1]),
    ])
    .setup(|e, case| {
        world(e);
        let (version, script) = load_script(case);
        let stream = stream(e, version, script, case.word(4));
        vec![loaded(e, case.word(3)), stream]
    })
    .run()
    .assert_same();
}

#[test]
fn data_save_binary() {
    // The strip count; whether there are lists; the bytes the stream answers beyond those asked.
    Diff::new(entry!(
        0x00a7_6340,
        tri_strips::data_save_binary(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[
        Input::Of(&[0, 1, 3]),
        Input::Of(&[0, 1]),
        Input::Of(&[0, 3]),
    ])
    .setup(|e, case| {
        world(e);
        let this = stripped(e, 1, case.word(0));
        if case.word(1) == 0 {
            e.mem.set_u32(this + 0x4c, 0);
        }
        let stream = stream(e, 0x1400_0207, Vec::new(), case.word(2));
        vec![this, stream]
    })
    .run()
    .assert_same();
}

#[test]
fn data_viewer_strings() {
    // The seed; the array's capacity and size.
    Diff::new(entry!(
        0x00a7_6430,
        tri_strips::data_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIMAIN_DATA)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(SEEDS), Input::Of(&[0, 1, 8]), Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        let strings = strings(e, case.word(1), case.word(2));
        vec![object(e, case.word(0)), strings]
    })
    .run()
    .assert_same();
}

#[test]
fn calculate_normals() {
    // The vertices' float patterns; the strips walked; the strips' shape (lengths 3 and 4, 5 and
    // 2, 4 and 0).
    Diff::new(entry!(0x00a8_ab40, tri_strips::calculate_normals(Ptr<_>)))
        .goes_by_address(BY_ADDRESS)
        .inputs(&[
            Input::Of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
            Input::Of(&[0, 1, 2]),
            Input::Of(&[0, 1, 2]),
        ])
        .setup(|e, case| {
            world(e);
            let this = object(e, 0);
            let n = FLOATS.len() as u32;
            let vertices = e.mem.alloc(5 * 12);
            let normals = e.mem.alloc(5 * 12);
            for i in 0..15 {
                let pick = (case.word(0) + i * 3) % n;
                let value = if i % 4 == 0 { pick } else { (pick + i) % n };
                e.mem.set_u32(vertices + 4 * i, FLOATS[value as usize]);
                e.mem
                    .set_u32(normals + 4 * i, FLOATS[((value + 2) % n) as usize]);
            }
            e.mem.set_u32(this + 0x20, vertices);
            e.mem.set_u32(this + 0x24, normals);
            e.mem.set_u16(this + 8, 5);
            e.mem.set_u16(this + 0x44, case.word(1) as u16);
            let lengths = match case.word(2) {
                0 => list(e, 2, 3, 1, 9),
                1 => list(e, 2, 5, 7, 10),
                _ => list(e, 2, 4, 6, 10),
            };
            e.mem.set_u32(this + 0x48, lengths);
            // Indices with repeats, so some triangles are skipped.
            let lists = list(e, 12, 0, 2, 5);
            e.mem.set_u16(lists + 6, 3);
            e.mem.set_u32(this + 0x4c, lists);
            vec![this]
        })
        .run()
        .assert_same();
}

#[test]
fn dynamic_strip_data() {
    // The seed; the active triangle count.
    Diff::new(entry!(
        0x00a9_23c0,
        tri_strips::dynamic_strip_data(Ptr<_>, u32, u32, u32, u32)
    ))
    .inputs(&[Input::Of(SEEDS), Input::Of(&[0, 1, 0xffff])])
    .setup(|e, case| {
        world(e);
        let this = object(e, case.word(0));
        e.mem.set_u16(this + 0x52, case.word(1) as u16);
        let mut words = vec![this];
        words.extend(outs(e, 4));
        words
    })
    .run()
    .assert_same();
}

#[test]
fn dynamic_create_object() {
    // Whether the allocation succeeds.
    Diff::new(entry!(
        0x00a9_23f0,
        tri_strips::dynamic_create_object() -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        if case.word(0) == 0 {
            e.register(ALLOCATE, |_, _| Ret::default());
        }
        Vec::new()
    })
    .run()
    .assert_same();
}

#[test]
fn dynamic_is_equal() {
    // The base's answer; the strip counts; the entry that differs (20: none); the active counts
    // (the same, the vertices different, the triangles different).
    Diff::new(entry!(
        0x00a9_2430,
        tri_strips::dynamic_is_equal(Ptr<_>, Ptr<_>) -> bool
    ))
    .family(&NIMAIN_DATA)
    .inputs(&[
        Input::Of(&[0, 1]),
        Input::Of(&[0, 1]),
        Input::Of(&[0, 20]),
        Input::Of(&[0, 1, 2]),
    ])
    .setup(|e, case| {
        world(e);
        let (this, other) = pair(e, case.word(0), case.word(1), case.word(2));
        for at in [this, other] {
            e.mem.set_u32(at + 0x50, 0x0006_0004);
        }
        match case.word(3) {
            1 => e.mem.set_u16(other + 0x50, 5),
            2 => e.mem.set_u16(other + 0x52, 7),
            _ => {}
        }
        vec![this, other]
    })
    .run()
    .assert_same();
}

#[test]
fn set_active_vertex_count() {
    Diff::new(entry!(
        0x00a9_2480,
        tri_strips::set_active_vertex_count(Ptr<_>, u32)
    ))
    .inputs(&[Input::Of(SEEDS), Input::Of(&[0, 1, 0xffff, 0x1_2345])])
    .setup(|e, case| {
        world(e);
        vec![object(e, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}

#[test]
fn set_active_triangle_count() {
    // The strip count; the count.
    Diff::new(entry!(
        0x00a9_2490,
        tri_strips::set_active_triangle_count(Ptr<_>, u16)
    ))
    .inputs(&[Input::Of(&[0, 1, 2]), Input::Of(&[0, 1, 0xffff, 0x1_2345])])
    .setup(|e, case| {
        world(e);
        vec![stripped(e, 1, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}

#[test]
fn dynamic_data_delete() {
    // The group's references (0: no group); the flags.
    Diff::new(entry!(
        0x00a9_24b0,
        tri_strips::dynamic_data_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .family(&NIMAIN_DATA)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 2]), Input::Of(&[0, 1, 2, 3])])
    .setup(|e, case| {
        world(e);
        let this = stripped(e, 1, 2);
        if case.word(0) != 0 {
            let group = group(e, case.word(0));
            e.mem.set_u32(this + 0x30, group);
        }
        vec![this, case.word(1)]
    })
    .run()
    .assert_same();
}

#[test]
fn dynamic_load_binary() {
    // The version; the strip count; the presence byte; a group; the bytes the stream answers
    // beyond those asked.
    Diff::new(entry!(
        0x00a9_24d0,
        tri_strips::dynamic_load_binary(Ptr<_>, Ptr<_>)
    ))
    .family(&NIMAIN_DATA)
    .inputs(&[
        Input::Of(&[0, 2]),
        Input::Of(&[0, 3]),
        Input::Of(&[0, 1]),
        Input::Of(&[0, 2]),
        Input::Of(&[0, 1]),
    ])
    .setup(|e, case| {
        world(e);
        let (version, mut script) = load_script(case);
        // The active counts come after the base's reads: the last read first.
        script.insert(0, Some(0x0001_0007));
        script.insert(0, Some(0x0002_0009));
        let stream = stream(e, version, script, case.word(4));
        vec![loaded(e, case.word(3)), stream]
    })
    .run()
    .assert_same();
}

#[test]
fn dynamic_save_binary() {
    // The strip count; whether there are lists; the bytes the stream answers beyond those asked.
    Diff::new(entry!(
        0x00a9_2530,
        tri_strips::dynamic_save_binary(Ptr<_>, Ptr<_>)
    ))
    .family(&NIMAIN_DATA)
    .inputs(&[Input::Of(&[0, 3]), Input::Of(&[0, 1]), Input::Of(&[0, 3])])
    .setup(|e, case| {
        world(e);
        let this = stripped(e, 1, case.word(0));
        e.mem.set_u32(this + 0x50, 0x0009_0004);
        if case.word(1) == 0 {
            e.mem.set_u32(this + 0x4c, 0);
        }
        let stream = stream(e, 0x1400_0207, Vec::new(), case.word(2));
        vec![this, stream]
    })
    .run()
    .assert_same();
}

#[test]
fn dynamic_viewer_strings() {
    // The seed; the array's capacity and size.
    Diff::new(entry!(
        0x00a9_2590,
        tri_strips::dynamic_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIMAIN_DATA)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(SEEDS), Input::Of(&[0, 1, 8]), Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        let strings = strings(e, case.word(1), case.word(2));
        vec![object(e, case.word(0)), strings]
    })
    .run()
    .assert_same();
}
