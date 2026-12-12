//! The differential tests of `NiTriShapeData` and `NiTriShapeDynamicData`
//! (`engine_typed::nimain_data::tri_shape`) against their translations in `engine-gamebryo`'s
//! `units/nimain/nitrishapedata.rs`, `nitrishapedata_xenon.rs` and `nitrishapedynamicdata.rs`.
//!
//! The world: a data object of 0x60 bytes drawn from the case's seed, with a triangle list, shared
//! normals and memory blocks where the case asks for them; doubles for `NiTriBasedGeomData`'s
//! functions, the Ni and memory manager allocators, the text formatter, the string array, the
//! array constructor, the normals' creation and change mark, the unit scaling and
//! `UnitizeVectors`; the class names and field names mapped at their exe addresses; a stream whose
//! read function hands out the case's words (and fills an array read with a pattern) and whose
//! write function only answers. This family's members run as themselves on every side.

use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::nimain_data::{tri_shape, NIMAIN_DATA};

const BASE_NEW: u32 = 0x00a8_a970;
const BASE_NEW_WITH_DATA: u32 = 0x00a8_a920;
const BASE_DROP: u32 = 0x00a8_a990;
const BASE_IS_EQUAL: u32 = 0x00a8_a9c0;
const BASE_LOAD_BINARY: u32 = 0x00a8_aa30;
const BASE_SAVE_BINARY: u32 = 0x00a8_aa70;
const BASE_VIEWER_STRINGS: u32 = 0x00a8_aab0;
const NI_ALLOCATE: u32 = 0x00aa_1070;
const NI_FREE: u32 = 0x00aa_10f0;
const MEMORY_ALLOCATE: u32 = 0x00aa_3e40;
const MEMORY_FREE: u32 = 0x00aa_4060;
const NI_SPRINTF: u32 = 0x00a3_05b0;
const STRINGS_SET_SIZE: u32 = 0x0096_ad30;
const STRINGS_SET_AT: u32 = 0x0096_ae90;
const FREE_SIZED: u32 = 0x00aa_1460;
const CONSTRUCT_ARRAY: u32 = 0x0040_1050;
const CREATE_NORMALS: u32 = 0x00a6_69f0;
const MARK_AS_CHANGED: u32 = 0x00a6_7090;
const UNITIZE_VECTORS: u32 = 0x00a7_e960;
const SCALE_TO_UNIT: u32 = 0x0052_5340;

/// The stream's read and write functions, and the stand-ins of the data's vtable slots +0xA8 and
/// +0x90.
const READ: u32 = 0x7200_0008;
const WRITE: u32 = 0x7300_000c;
const SLOT_TRIANGLES: u32 = 0x7100_00a8;
const SLOT_VERTICES: u32 = 0x7100_0090;

/// The callees in other families these functions reach with `typed_call!`.
const BY_ADDRESS: &[u32] = &[
    FREE_SIZED,
    STRINGS_SET_AT,
    CONSTRUCT_ARRAY,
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

fn nothing(_: &mut Engine, _: &[u32]) -> Ret {
    Ret::default()
}

/// The doubles every case has, the class and field names, and the data's vtable.
fn world(e: &mut Engine) {
    for double in [
        BASE_NEW,
        BASE_DROP,
        BASE_LOAD_BINARY,
        BASE_SAVE_BINARY,
        BASE_VIEWER_STRINGS,
        NI_FREE,
        MEMORY_FREE,
        STRINGS_SET_SIZE,
        FREE_SIZED,
        CREATE_NORMALS,
        MARK_AS_CHANGED,
        UNITIZE_VECTORS,
    ] {
        e.register(double, nothing);
    }
    // The base constructor with data keeps its triangle count word (16 bits at +0x40).
    e.register(BASE_NEW_WITH_DATA, |e, a| {
        e.mem.set_u16(a[0] + 0x40, a[8] as u16);
        e.mem.set_u16(a[0] + 8, a[1] as u16);
        Ret::default()
    });
    e.register(BASE_IS_EQUAL, |e, a| e.mem.u32(a[0] + 0x10).into_ret());
    e.register(NI_ALLOCATE, |e, a| {
        let block = e.mem.alloc(a[0].clamp(4, 0x400));
        e.mem.set_u32(block, 0xcdcd_cdcd);
        block.into_ret()
    });
    e.register(MEMORY_ALLOCATE, |e, a| {
        let block = e.mem.alloc(a[1].clamp(4, 0x400));
        for i in 0..a[1].clamp(4, 0x400) / 4 {
            e.mem.set_u32(block + 4 * i, 0xeeee_0000 | i);
        }
        block.into_ret()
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
    e.register(CONSTRUCT_ARRAY, |e, a| {
        for i in 0..a[2] {
            e.call(a[3], &[a[0] + i * a[1]]);
        }
        Ret::default()
    });
    // The unit scaling swaps the halves of the first float's word, so what is added afterwards
    // depends on what was stored there.
    e.register(SCALE_TO_UNIT, |e, a| {
        let first = e.mem.u32(a[0]);
        e.mem.set_u32(a[0], first.rotate_left(16));
        Ret::default()
    });
    e.register(SLOT_TRIANGLES, |e, a| {
        u32::from(e.mem.u16(a[0] + 0x5a))
            .wrapping_add(0xabcd_0000)
            .into_ret()
    });
    e.register(SLOT_VERTICES, |e, a| {
        u32::from(e.mem.u16(a[0] + 0x58))
            .wrapping_add(0x1234_0000)
            .into_ret()
    });
    e.map(0x0109_d000, 0x2000);
    for (at, text) in [
        (0x0109_db88, &b"m_uiTriListLength"[..]),
        (0x0109_db78, b"m_pusTriList"),
        (0x0109_e3f4, b"m_usActiveVertices"),
        (0x0109_e3e0, b"m_usActiveTriangles"),
    ] {
        e.mem.set_cstr(at, text);
    }
    e.map(0x011f_4000, 0x2000);
    let class = e.mem.alloc(0x20);
    e.mem.set_cstr(class, b"NiTriShapeData");
    e.mem.set_u32(0x011f_4a88, class);
    e.mem.set_u32(0x011f_5af4, class + 4);
}

/// A data object of 0x60 bytes from `seed`, its vtable a table whose slots +0xA8 and +0x90 are the
/// count stand-ins.
fn object(e: &mut Engine, seed: u32) -> u32 {
    let this = e.mem.alloc(0x60);
    for i in 0..0x18u32 {
        e.mem
            .set_u32(this + 4 * i, i.wrapping_mul(0x9e37_79b9) ^ seed);
    }
    let vtable = e.mem.alloc(0x100);
    e.mem.set_u32(vtable + 0xa8, SLOT_TRIANGLES);
    e.mem.set_u32(vtable + 0x90, SLOT_VERTICES);
    e.mem.set_u32(this, vtable);
    this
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

/// A chain of `n` memory blocks (0x14 bytes: memory, cursor, size, free, next).
fn blocks(e: &mut Engine, n: u32) -> u32 {
    let mut next = 0;
    for i in 0..n {
        let block = e.mem.alloc(0x14);
        let memory = e.mem.alloc(0x10);
        e.mem.set_u32(block, memory);
        e.mem.set_u32(block + 4, memory + 2 * i);
        e.mem.set_u32(block + 8, 8);
        e.mem.set_u32(block + 0xc, 8 - i);
        e.mem.set_u32(block + 0x10, next);
        next = block;
    }
    next
}

/// Shared normals for `n` vertices: entry `i` lists `i % 3` vertices (a 16-bit count and a list).
fn shared_normals(e: &mut Engine, n: u32) -> u32 {
    let array = e.mem.alloc((8 * n).max(8));
    for i in 0..n {
        let count = i % 3;
        e.mem.set_u16(array + 8 * i, count as u16);
        let indices = if count == 0 {
            0
        } else {
            list(e, count, (i + 1) % n, 1, n)
        };
        e.mem.set_u32(array + 8 * i + 4, indices);
    }
    array
}

#[test]
fn shape_data_new() {
    // The triangle count (its low 16 bits kept); the seed.
    Diff::new(entry!(
        0x00a7_b630,
        tri_shape::shape_data_new(Ptr<_>, u32, u32, u32, u32, u32, u32, u32, u32, u32) -> Ptr<_>
    ))
    .inputs(&[Input::Of(&[0, 1, 7, 0x1_0003]), Input::Of(SEEDS)])
    .setup(|e, case| {
        world(e);
        let this = object(e, case.word(1));
        let mut words = vec![this];
        words.extend((1..8).map(|i| 0x1000 * i + case.word(1)));
        words.push(case.word(0));
        words.push(0x0060_0000);
        words
    })
    .run()
    .assert_same();
}

#[test]
fn shape_data_new_empty() {
    Diff::new(entry!(
        0x00a7_b690,
        tri_shape::shape_data_new_empty(Ptr<_>) -> Ptr<_>
    ))
    .inputs(&[Input::Of(SEEDS)])
    .setup(|e, case| {
        world(e);
        vec![object(e, case.word(0))]
    })
    .run()
    .assert_same();
}

#[test]
fn replace_triangles() {
    // The count; the old list: none, the new one, another.
    Diff::new(entry!(
        0x00a7_b6c0,
        tri_shape::replace_triangles(Ptr<_>, u32, u32)
    ))
    .inputs(&[Input::Of(&[0, 2, 0x2_0005]), Input::Of(&[0, 1, 2])])
    .setup(|e, case| {
        world(e);
        let this = object(e, 1);
        let new = list(e, 6, 0, 1, 9);
        let old = match case.word(1) {
            0 => 0,
            1 => new,
            _ => list(e, 3, 1, 1, 9),
        };
        e.mem.set_u32(this + 0x48, old);
        vec![this, case.word(0), new]
    })
    .run()
    .assert_same();
}

#[test]
fn set_triangles() {
    Diff::new(entry!(
        0x00a7_b700,
        tri_shape::set_triangles(Ptr<_>, u32, u32)
    ))
    .inputs(&[Input::Of(&[0, 2, 0x2_0005, 0xffff]), Input::Of(SEEDS)])
    .setup(|e, case| {
        world(e);
        let this = object(e, case.word(1));
        vec![this, case.word(0), 0x0070_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn triangle_indices() {
    // The triangle (its low 16 bits used).
    Diff::new(entry!(
        0x00a7_b720,
        tri_shape::triangle_indices(Ptr<_>, u32, Ptr<_>, Ptr<_>, Ptr<_>)
    ))
    .inputs(&[Input::Of(&[0, 1, 2, 0x1_0001])])
    .setup(|e, case| {
        world(e);
        let this = object(e, 0);
        let triangles = list(e, 9, 3, 5, 17);
        e.mem.set_u32(this + 0x48, triangles);
        let out = e.mem.alloc(0x10);
        for i in 0..4 {
            e.mem.set_u32(out + 4 * i, 0x7777_7777);
        }
        vec![this, case.word(0), out, out + 4, out + 8]
    })
    .run()
    .assert_same();
}

#[test]
fn shape_strip_data() {
    Diff::new(entry!(
        0x00a7_b760,
        tri_shape::shape_strip_data(Ptr<_>, u32, u32, u32, u32)
    ))
    .inputs(&[Input::Of(SEEDS)])
    .setup(|e, case| {
        world(e);
        let this = object(e, case.word(0));
        let out = e.mem.alloc(0x10);
        for i in 0..4 {
            e.mem.set_u32(out + 4 * i, 0x7777_7777);
        }
        vec![this, out, out + 4, out + 8, out + 0xc]
    })
    .run()
    .assert_same();
}

/// Two data objects for the comparisons: the base's answer (a word at +0x10 of this one); the
/// lengths (3 and 3, 3 and 4, 0 and 0, 2 and 2); a difference in the lists at byte `diff` (none
/// past the end).
fn pair(e: &mut Engine, answer: u32, lengths: u32, diff: u32) -> (u32, u32) {
    let (mine, theirs) = match lengths {
        0 => (3, 3),
        1 => (3, 4),
        2 => (0, 0),
        _ => (2, 2),
    };
    let this = object(e, 1);
    let other = object(e, 2);
    e.mem.set_u32(this + 0x10, answer);
    e.mem.set_u32(this + 0x44, mine);
    e.mem.set_u32(other + 0x44, theirs);
    let a = list(e, 4, 9, 3, 50);
    let b = list(e, 4, 9, 3, 50);
    if diff < 8 {
        let at = b + diff;
        e.mem.set_u8(at, e.mem.u8(at) ^ 0x10);
    }
    e.mem.set_u32(this + 0x48, a);
    e.mem.set_u32(other + 0x48, b);
    (this, other)
}

#[test]
fn shape_is_equal() {
    // The base's answer; the lengths; the byte that differs (8: none).
    Diff::new(entry!(
        0x00a7_b7e0,
        tri_shape::shape_is_equal(Ptr<_>, Ptr<_>) -> bool
    ))
    .inputs(&[
        Input::Of(&[0, 1, 0x100, 0x101]),
        Input::Of(&[0, 1, 2, 3]),
        Input::Of(&[0, 3, 4, 5, 8]),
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
fn shared_normals_entry_new() {
    Diff::new(entry!(
        0x00a7_b870,
        tri_shape::shared_normals_entry_new(Ptr<_>) -> Ptr<_>
    ))
    .inputs(&[Input::Of(SEEDS)])
    .setup(|e, case| {
        world(e);
        vec![object(e, case.word(0))]
    })
    .run()
    .assert_same();
}

#[test]
fn memory_block_delete() {
    // The chain's length; the flags.
    Diff::new(entry!(
        0x00a7_b880,
        tri_shape::memory_block_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .inputs(&[Input::Of(&[1, 2, 3]), Input::Of(&[0, 1, 2, 3])])
    .setup(|e, case| {
        world(e);
        vec![blocks(e, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}

/// A data object for the destructors: a list or none; a chain of 0 to 2 memory blocks; shared
/// normals or none.
fn owned(e: &mut Engine, case: &engine_core::typed::diff::Case) -> u32 {
    let this = object(e, 2);
    let triangles = if case.word(0) == 1 {
        list(e, 3, 0, 1, 3)
    } else {
        0
    };
    e.mem.set_u32(this + 0x48, triangles);
    let chain = blocks(e, case.word(1));
    e.mem.set_u32(this + 0x54, chain);
    let shared = if case.word(2) == 1 {
        shared_normals(e, 3)
    } else {
        0
    };
    e.mem.set_u32(this + 0x4c, shared);
    this
}

#[test]
fn shape_data_drop() {
    // A list; the memory blocks; shared normals.
    Diff::new(entry!(0x00a7_b8c0, tri_shape::shape_data_drop(Ptr<_>)))
        .family(&NIMAIN_DATA)
        .inputs(&[
            Input::Of(&[0, 1]),
            Input::Of(&[0, 1, 2, 3]),
            Input::Of(&[0, 1]),
        ])
        .setup(|e, case| {
            world(e);
            vec![owned(e, case)]
        })
        .run()
        .assert_same();
}

#[test]
fn shape_data_delete() {
    // A list; the memory blocks; shared normals; the flags.
    Diff::new(entry!(
        0x00a7_b920,
        tri_shape::shape_data_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .family(&NIMAIN_DATA)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[
        Input::Of(&[0, 1]),
        Input::Of(&[0, 2]),
        Input::Of(&[0, 1]),
        Input::Of(&[0, 1, 2, 3]),
    ])
    .setup(|e, case| {
        world(e);
        vec![owned(e, case), case.word(3)]
    })
    .run()
    .assert_same();
}

/// The reads of a load, in order: the list length, the presence byte (from 10.0.1.17), the list
/// when present and not empty, the shared normals count, then each entry's count and its indices
/// when it has any. Reversed, for [`stream`].
fn load_script(case: &engine_core::typed::diff::Case) -> (u32, Vec<Option<u32>>) {
    let version = [0x0a00_0110, 0x0a00_0111, 0x1400_0207][case.word(0) as usize];
    let length = case.word(2);
    let count = case.word(3);
    let entries: &[u32] = match case.word(4) {
        0 => &[2, 0, 3, 1],
        1 => &[1, 1, 1, 1],
        _ => &[0, 4, 0, 2],
    };
    let mut script = vec![Some(length)];
    let present = if version >= 0x0a00_0111 {
        script.push(Some(case.word(1)));
        case.word(1) != 0
    } else {
        true
    };
    if present && length != 0 {
        script.push(None);
    }
    script.push(Some(count));
    for &entry in entries.iter().take(count as usize) {
        script.push(Some(entry));
        if entry != 0 {
            script.push(None);
        }
    }
    script.reverse();
    (version, script)
}

#[test]
fn shape_load_binary() {
    // The version; the presence byte; the list length; the shared normals count; the entries'
    // counts; the bytes the stream answers beyond those asked.
    Diff::new(entry!(
        0x00a7_b940,
        tri_shape::shape_load_binary(Ptr<_>, Ptr<_>)
    ))
    .family(&NIMAIN_DATA)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[
        Input::Of(&[0, 1, 2]),
        Input::Of(&[0, 1]),
        Input::Of(&[0, 3]),
        Input::Of(&[0, 1, 3, 4]),
        Input::Of(&[0, 1, 2]),
        Input::Of(&[0, 1]),
    ])
    .setup(|e, case| {
        world(e);
        let (version, script) = load_script(case);
        let stream = stream(e, version, script, case.word(5));
        vec![object(e, 1), stream]
    })
    .run()
    .assert_same();
}

#[test]
fn shape_save_binary() {
    // A list; the shared normals count; the bytes the stream answers beyond those asked.
    Diff::new(entry!(
        0x00a7_bbe0,
        tri_shape::shape_save_binary(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[
        Input::Of(&[0, 1]),
        Input::Of(&[0, 1, 4]),
        Input::Of(&[0, 3]),
    ])
    .setup(|e, case| {
        world(e);
        let this = object(e, 1);
        e.mem.set_u32(this + 0x44, 3);
        let triangles = if case.word(0) == 1 {
            list(e, 3, 0, 1, 3)
        } else {
            0
        };
        e.mem.set_u32(this + 0x48, triangles);
        let n = case.word(1);
        e.mem.set_u16(this + 0x50, n as u16);
        let shared = shared_normals(e, n);
        e.mem.set_u32(this + 0x4c, shared);
        let stream = stream(e, 0x1400_0207, Vec::new(), case.word(2));
        vec![this, stream]
    })
    .run()
    .assert_same();
}

#[test]
fn shape_viewer_strings() {
    // The seed; the array's capacity and size.
    Diff::new(entry!(
        0x00a7_bd60,
        tri_shape::shape_viewer_strings(Ptr<_>, Ptr<_>)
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
    // The vertices' float patterns; the triangles walked; the shared normals (none, matching the
    // vertex count, or not matching it).
    Diff::new(entry!(0x00a8_ed40, tri_shape::calculate_normals(Ptr<_>)))
        .goes_by_address(BY_ADDRESS)
        .inputs(&[
            Input::Of(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
            Input::Of(&[0, 1, 3]),
            Input::Of(&[0, 1, 2]),
        ])
        .setup(|e, case| {
            world(e);
            let this = object(e, 0);
            let n = FLOATS.len() as u32;
            let vertices = e.mem.alloc(4 * 12);
            let normals = e.mem.alloc(4 * 12);
            for i in 0..12 {
                let pick = (case.word(0) + i * 3) % n;
                let value = if i % 4 == 0 { pick } else { (pick + i) % n };
                e.mem.set_u32(vertices + 4 * i, FLOATS[value as usize]);
                e.mem
                    .set_u32(normals + 4 * i, FLOATS[((value + 2) % n) as usize]);
            }
            e.mem.set_u32(this + 0x20, vertices);
            e.mem.set_u32(this + 0x24, normals);
            e.mem.set_u16(this + 8, 4);
            e.mem.set_u16(this + 0x5a, case.word(1) as u16);
            e.mem.set_u16(this + 0x58, 4);
            let triangles = list(e, 9, 0, 1, 4);
            e.mem.set_u32(this + 0x48, triangles);
            let (shared, size) = match case.word(2) {
                0 => (0, 4),
                1 => (shared_normals(e, 4), 4),
                _ => (shared_normals(e, 4), 3),
            };
            e.mem.set_u32(this + 0x4c, shared);
            e.mem.set_u16(this + 0x50, size);
            vec![this]
        })
        .run()
        .assert_same();
}

#[test]
fn dynamic_data_new() {
    // The vertex count, the triangle count and the active counts (low 16 bits each).
    Diff::new(entry!(
        0x00a8_16a0,
        tri_shape::dynamic_data_new(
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
    .family(&NIMAIN_DATA)
    .inputs(&[
        Input::Of(&[0, 5, 0x1_0005]),
        Input::Of(&[0, 3, 0x2_0003]),
        Input::Of(&[0, 4, 0x3_0002]),
        Input::Of(&[0, 1, 0x4_0001]),
    ])
    .setup(|e, case| {
        world(e);
        let this = object(e, 1);
        vec![
            this,
            case.word(0),
            0x0010_0000,
            0x0020_0000,
            0x0030_0000,
            0x0040_0000,
            2,
            1,
            case.word(1),
            0x0050_0000,
            case.word(2),
            case.word(3),
        ]
    })
    .run()
    .assert_same();
}

#[test]
fn active_vertex_count() {
    Diff::new(entry!(
        0x00a8_1710,
        tri_shape::active_vertex_count(Ptr<_>) -> u16
    ))
    .inputs(&[Input::Of(SEEDS)])
    .setup(|e, case| {
        world(e);
        vec![object(e, case.word(0))]
    })
    .run()
    .assert_same();
}

#[test]
fn active_triangle_count() {
    Diff::new(entry!(
        0x00a8_1720,
        tri_shape::active_triangle_count(Ptr<_>) -> u16
    ))
    .inputs(&[Input::Of(SEEDS)])
    .setup(|e, case| {
        world(e);
        vec![object(e, case.word(0))]
    })
    .run()
    .assert_same();
}

#[test]
fn dynamic_strip_data() {
    Diff::new(entry!(
        0x00a8_1730,
        tri_shape::dynamic_strip_data(Ptr<_>, u32, u32, u32, u32)
    ))
    .inputs(&[Input::Of(SEEDS)])
    .setup(|e, case| {
        world(e);
        let this = object(e, case.word(0));
        let out = e.mem.alloc(0x10);
        for i in 0..4 {
            e.mem.set_u32(out + 4 * i, 0x7777_7777);
        }
        vec![this, out, out + 4, out + 8, out + 0xc]
    })
    .run()
    .assert_same();
}

#[test]
fn dynamic_is_equal() {
    // The base's answer; the lengths; the byte that differs; the active counts (equal, the vertex
    // count differs, the triangle count differs).
    Diff::new(entry!(
        0x00a8_17c0,
        tri_shape::dynamic_is_equal(Ptr<_>, Ptr<_>) -> bool
    ))
    .family(&NIMAIN_DATA)
    .inputs(&[
        Input::Of(&[0, 1]),
        Input::Of(&[0, 1]),
        Input::Of(&[0, 8]),
        Input::Of(&[0, 1, 2]),
    ])
    .setup(|e, case| {
        world(e);
        let (this, other) = pair(e, case.word(0), case.word(1), case.word(2));
        e.mem.set_u32(this + 0x58, 0x0003_0005);
        let counts = match case.word(3) {
            0 => 0x0003_0005,
            1 => 0x0003_0105,
            _ => 0x0103_0005,
        };
        e.mem.set_u32(other + 0x58, counts);
        vec![this, other]
    })
    .run()
    .assert_same();
}

#[test]
fn dynamic_rtti() {
    Diff::new(entry!(0x00a8_1800, tri_shape::dynamic_rtti() -> Ptr<_>))
        .run()
        .assert_same();
}

#[test]
fn set_active_vertex_count() {
    Diff::new(entry!(
        0x00a8_1810,
        tri_shape::set_active_vertex_count(Ptr<_>, u32)
    ))
    .inputs(&[Input::Of(SEEDS), Input::Of(&[0, 7, 0xffff, 0x1_2345])])
    .setup(|e, case| {
        world(e);
        vec![object(e, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}

#[test]
fn set_active_triangle_count() {
    Diff::new(entry!(
        0x00a8_1820,
        tri_shape::set_active_triangle_count(Ptr<_>, u32)
    ))
    .inputs(&[Input::Of(SEEDS), Input::Of(&[0, 7, 0xffff, 0x1_2345])])
    .setup(|e, case| {
        world(e);
        vec![object(e, case.word(0)), case.word(1)]
    })
    .run()
    .assert_same();
}

#[test]
fn dynamic_data_delete() {
    // A list; the memory blocks; shared normals; the flags.
    Diff::new(entry!(
        0x00a8_1830,
        tri_shape::dynamic_data_delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .family(&NIMAIN_DATA)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[
        Input::Of(&[0, 1]),
        Input::Of(&[0, 2]),
        Input::Of(&[0, 1]),
        Input::Of(&[0, 1, 2, 3]),
    ])
    .setup(|e, case| {
        world(e);
        vec![owned(e, case), case.word(3)]
    })
    .run()
    .assert_same();
}

#[test]
fn dynamic_load_binary() {
    // The version; the list length; the shared normals count; the two active counts read.
    Diff::new(entry!(
        0x00a8_1850,
        tri_shape::dynamic_load_binary(Ptr<_>, Ptr<_>)
    ))
    .family(&NIMAIN_DATA)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[
        Input::Of(&[0, 1]),
        Input::Of(&[1]),
        Input::Of(&[0, 3]),
        Input::Of(&[0, 3]),
        Input::Of(&[0]),
        Input::Of(&[0, 2]),
    ])
    .setup(|e, case| {
        world(e);
        let (version, mut script) = load_script(case);
        // The active counts come after the base's reads: the last read first.
        script.insert(0, Some(0x0001_0007));
        script.insert(0, Some(0x0002_0009));
        let stream = stream(e, version, script, case.word(5));
        vec![object(e, 1), stream]
    })
    .run()
    .assert_same();
}

#[test]
fn dynamic_save_binary() {
    // A list; the shared normals count; the bytes the stream answers beyond those asked.
    Diff::new(entry!(
        0x00a8_18b0,
        tri_shape::dynamic_save_binary(Ptr<_>, Ptr<_>)
    ))
    .family(&NIMAIN_DATA)
    .inputs(&[Input::Of(&[0, 1]), Input::Of(&[0, 2]), Input::Of(&[0, 3])])
    .setup(|e, case| {
        world(e);
        let this = object(e, 1);
        e.mem.set_u32(this + 0x44, 3);
        let triangles = if case.word(0) == 1 {
            list(e, 3, 0, 1, 3)
        } else {
            0
        };
        e.mem.set_u32(this + 0x48, triangles);
        let n = case.word(1);
        e.mem.set_u16(this + 0x50, n as u16);
        let shared = shared_normals(e, n);
        e.mem.set_u32(this + 0x4c, shared);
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
        0x00a8_1910,
        tri_shape::dynamic_viewer_strings(Ptr<_>, Ptr<_>)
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
