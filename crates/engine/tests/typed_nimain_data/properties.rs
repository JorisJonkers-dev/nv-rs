//! The differential tests of `NiVertexColorProperty` and `NiZBufferProperty`
//! (`engine_typed::nimain_data::properties`) against their translations in `engine-gamebryo`'s
//! `units/nimain/nivertexcolorproperty.rs` and `nizbufferproperty.rs`.
//!
//! The world: a 0x1c-byte property with its flag word from the case (and a controller word for the
//! clones), doubles for the property base's functions, the allocator (`crt`, by address), the base
//! comparison (`animation`, by address) and the string array's store (`process`, by address); the
//! class names and the field names mapped at their exe addresses; a stream whose read function
//! hands out the case's words. The family's own viewer strings run as themselves on every side.

use super::Then;
use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::nimain_data::{properties, NIMAIN_DATA};

const PROPERTY_IS_EQUAL: u32 = 0x00a6_2140;
const ALLOCATE: u32 = 0x00aa_13e0;
const OBJECT_BASE_CONSTRUCT: u32 = 0x00a5_c200;
const RECORD_CLONE: u32 = 0x00a5_d450;
const PROPERTY_COPY_MEMBERS: u32 = 0x00a5_d7a0;
const PROPERTY_LOAD_BINARY: u32 = 0x00a5_d7f0;
const PROPERTY_GET_VIEWER_STRINGS: u32 = 0x00a5_d850;
const ALLOCATE_TEXT: u32 = 0x00aa_1070;
const NI_SPRINTF: u32 = 0x00a3_05b0;
const STRINGS_SET_SIZE: u32 = 0x0096_ad30;
const STRINGS_SET_AT: u32 = 0x0096_ae90;
const SOURCE_STRING: u32 = 0x00a5_f0d0;
const LIGHTING_STRING: u32 = 0x00a5_f160;

/// The stream's read function.
const READ: u32 = 0x7200_0008;

/// The callees in other families these functions reach with `typed_call!`.
const BY_ADDRESS: &[u32] = &[PROPERTY_IS_EQUAL, ALLOCATE, STRINGS_SET_AT];

/// Flag words: none, each field alone, all, and words with high bits.
const FLAGS: &[u32] = &[
    0, 1, 2, 4, 8, 0x10, 0x20, 0x24, 0x30, 0x3c, 0x38, 0xff, 0xffc7, 0xffff,
];

/// The doubles every case has: the base's functions, the allocators, `NiSprintf`, the string
/// array, and the exe's names (the class names' records and the field names' page).
fn world(e: &mut Engine) {
    for double in [
        OBJECT_BASE_CONSTRUCT,
        RECORD_CLONE,
        PROPERTY_LOAD_BINARY,
        PROPERTY_GET_VIEWER_STRINGS,
        STRINGS_SET_SIZE,
    ] {
        e.register(double, |_, _| Ret::default());
    }
    e.register(PROPERTY_COPY_MEMBERS, |e, a| {
        if a[1] != 0 {
            e.mem.set_u32(a[1] + 4, a[0] ^ a[2]);
        }
        Ret::default()
    });
    e.register(ALLOCATE, |e, a| e.mem.alloc(a[0]).into_ret());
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
    e.map(0x011f_4000, 0x1000);
    let class = e.mem.alloc(0x10);
    e.mem.set_cstr(class, b"NiProp");
    e.mem.set_u32(0x011f_4430, class);
    e.mem.set_u32(0x011f_443c, class + 2);
    // The field and test function names' page: each name a short text at its address.
    e.map(0x0109_b000, 0x1000);
    for (i, at) in [
        0x0109_b7d0u32,
        0x0109_b7c0,
        0x0109_b920,
        0x0109_b914,
        0x0109_b890,
        0x0109_b908,
        0x0109_b8fc,
        0x0109_b8f0,
        0x0109_b8e0,
        0x0109_b8d0,
        0x0109_b8c0,
        0x0109_b8ac,
        0x0109_b8a0,
    ]
    .into_iter()
    .enumerate()
    {
        e.mem.set_cstr(at, &b"abcdefghijkl"[..=i % 12]);
    }
}

/// A property: the vtable word, the controller word (+0xC), the flag word (+0x18).
fn property(e: &mut Engine, controllers: u32, flags: u32) -> u32 {
    let this = e.mem.alloc(0x1c);
    e.mem.set_u32(this, 0x0109_0000);
    e.mem.set_u32(this + 0xc, controllers);
    e.mem.set_u32(this + 0x14, 0x5a5a_5a5a);
    e.mem.set_u16(this + 0x18, flags as u16);
    e.mem.set_u16(this + 0x1a, 0x7777);
    this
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

/// A stream of file version `version`, its word at +0x288 `legacy`, its input handing out
/// `words` (the last first) and answering `done` bytes moved.
fn stream(e: &mut Engine, version: u32, legacy: u32, words: Vec<u32>, done: u32) -> u32 {
    let mut words = words;
    e.register_double(READ, move |e, a| {
        let value = words.pop().unwrap_or(0x5555_5555);
        match a[2] {
            2 => e.mem.set_u16(a[1], value as u16),
            _ => e.mem.set_u32(a[1], value),
        }
        done.into_ret()
    });
    let input = e.mem.alloc(0x10);
    e.mem.set_u32(input + 4, 0x100);
    e.mem.set_u32(input + 8, READ);
    let stream = e.mem.alloc(0x290);
    e.mem.set_u32(stream + 0xd8, version);
    e.mem.set_u32(stream + 0x288, legacy);
    e.mem.set_u32(stream + 0x24c, input);
    stream
}

/// The comparison's cases: the base's answer, then the two flag words.
fn is_equal(diff: Diff) -> Diff {
    diff.goes_by_address(BY_ADDRESS)
        .inputs(&[
            Input::Of(&[0, 1, 0x100]),
            Input::Of(FLAGS),
            Input::Of(FLAGS),
        ])
        .setup(|e, case| {
            world(e);
            let base = case.word(0);
            e.register_double(PROPERTY_IS_EQUAL, move |_, _| base.into_ret());
            vec![property(e, 0, case.word(1)), property(e, 0, case.word(2))]
        })
}

/// An enum string's cases: the name's length, then the mode.
fn mode_string(diff: Diff) -> Diff {
    diff.inputs(&[Input::Of(&[0, 1, 7]), Input::Of(&[0, 1, 2, 3, 0xffff_ffff])])
        .setup(|e, case| {
            world(e);
            let name = e.mem.alloc(8);
            e.mem.set_cstr(name, &b"Mode..."[..case.word(0) as usize]);
            vec![name, case.word(1)]
        })
}

/// A clone's cases: controllers or none, the allocation failing or not, the flag word.
fn create_clone(diff: Diff) -> Diff {
    diff.goes_by_address(BY_ADDRESS)
        .inputs(&[Input::Of(&[0, 1]), Input::Of(&[0, 1]), Input::Of(FLAGS)])
        .expect_stops(|case| case.word(0) == 1 && case.word(1) == 1)
        .setup(|e, case| {
            world(e);
            if case.word(1) == 1 {
                e.register(ALLOCATE, |_, _| Ret::default());
            }
            vec![property(e, case.word(0), case.word(2)), 0x6600_0000]
        })
}

/// A load's cases: the file version, the legacy word, then the two words read after the flags.
fn load_binary(diff: Diff) -> Diff {
    diff.goes_by_address(BY_ADDRESS)
        .inputs(&[
            Input::Of(&[
                0,
                0x0401_0004,
                0x0401_0005,
                0x0a00_0101,
                0x0a00_0102,
                0x1401_0001,
                0x1401_0002,
            ]),
            Input::Of(&[0, 0x3f, 0xffff_ffff]),
            Input::Of(&[0, 1, 3, 0xf, 0x1_0007]),
            Input::Of(&[0, 1, 0xffff]),
        ])
        .setup(|e, case| {
            world(e);
            let words = vec![case.word(3), case.word(2), 0xa5c3];
            let stream = stream(e, case.word(0), case.word(1), words, 4);
            vec![property(e, 0, 0x1234), stream]
        })
}

/// The viewer strings' cases: the flag word, the array's capacity and size.
fn viewer_strings(diff: Diff) -> Diff {
    diff.family(&NIMAIN_DATA)
        .goes_by_address(BY_ADDRESS)
        .inputs(&[Input::Of(FLAGS), Input::Of(&[0, 2, 8]), Input::Of(&[0, 2])])
        .setup(|e, case| {
            world(e);
            let strings = strings(e, case.word(1), case.word(2));
            vec![property(e, 0, case.word(0)), strings]
        })
}

#[test]
fn vertex_color_is_equal() {
    Diff::new(entry!(
        0x00a5_f090,
        properties::vertex_color_is_equal(Ptr<_>, Ptr<_>) -> bool
    ))
    .then(is_equal)
    .run()
    .assert_same();
}

#[test]
fn vertex_color_source_string() {
    Diff::new(entry!(
        0x00a5_f0d0,
        properties::vertex_color_source_string(Ptr<_>, u32) -> Ptr<_>
    ))
    .then(mode_string)
    .run()
    .assert_same();
}

#[test]
fn vertex_color_lighting_string() {
    Diff::new(entry!(
        0x00a5_f160,
        properties::vertex_color_lighting_string(Ptr<_>, u32) -> Ptr<_>
    ))
    .then(mode_string)
    .run()
    .assert_same();
}

#[test]
fn vertex_color_create_clone() {
    Diff::new(entry!(
        0x00a5_f210,
        properties::vertex_color_create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .then(create_clone)
    .run()
    .assert_same();
}

#[test]
fn vertex_color_create() {
    Diff::new(entry!(
        0x00a5_f280,
        properties::vertex_color_create() -> Ptr<_>
    ))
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
fn vertex_color_load_binary() {
    Diff::new(entry!(
        0x00a5_f2b0,
        properties::vertex_color_load_binary(Ptr<_>, Ptr<_>)
    ))
    .then(load_binary)
    .run()
    .assert_same();
}

#[test]
fn vertex_color_viewer_strings() {
    Diff::new(entry!(
        0x00a5_f3a0,
        properties::vertex_color_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .then(viewer_strings)
    .translation_calls_plainly(&[SOURCE_STRING, LIGHTING_STRING])
    .run()
    .assert_same();
}

#[test]
fn z_buffer_is_equal() {
    Diff::new(entry!(
        0x00a5_f480,
        properties::z_buffer_is_equal(Ptr<_>, Ptr<_>) -> bool
    ))
    .then(is_equal)
    .run()
    .assert_same();
}

#[test]
fn z_buffer_create_clone() {
    Diff::new(entry!(
        0x00a5_f510,
        properties::z_buffer_create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .then(create_clone)
    .run()
    .assert_same();
}

#[test]
fn z_buffer_load_binary() {
    Diff::new(entry!(
        0x00a5_f580,
        properties::z_buffer_load_binary(Ptr<_>, Ptr<_>)
    ))
    .then(load_binary)
    .run()
    .assert_same();
}

#[test]
fn z_buffer_viewer_strings() {
    Diff::new(entry!(
        0x00a5_f640,
        properties::z_buffer_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .then(viewer_strings)
    .run()
    .assert_same();
}
