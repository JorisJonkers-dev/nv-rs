//! The differential tests of `NiGetViewerString` and its overloads
//! (`engine_typed::nimain_data::viewer_strings`) against their translations in
//! `engine-gamebryo`'s `units/nimain/niviewerstrings.rs`.
//!
//! The world: a name of 0, 1, 5 or 31 characters, a value from the case, and doubles for the text
//! allocator (a fresh block of the size asked, its bytes marked) and `NiSprintf` (it writes its
//! size and format into the text). The calls' words are compared on every run, so a wrong size,
//! format or value word shows.

use crate::Then;
use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::nimain_data::viewer_strings;

const ALLOCATE_TEXT: u32 = 0x00aa_1070;
const NI_SPRINTF: u32 = 0x00a3_05b0;

/// The names' lengths.
const LENGTHS: &[u32] = &[0, 1, 5, 31];

/// Words of each width's interesting values.
const WORDS: &[u32] = &[
    0,
    1,
    0x41,
    0x7f,
    0x80,
    0xff,
    0x100,
    0x7fff,
    0x8000,
    0xffff,
    0x7fff_ffff,
    0x8000_0000,
    0xffff_ffff,
];

/// The doubles, and a name of `length` characters (`'a'` and on).
fn world(e: &mut Engine, length: u32) -> u32 {
    e.register(ALLOCATE_TEXT, |e, a| {
        let text = e.mem.alloc(a[0].max(4));
        e.mem.set_u32(text, 0xcdcd_cdcd);
        Ret {
            eax: text,
            ..Ret::default()
        }
    });
    e.register(NI_SPRINTF, |e, a| {
        e.mem.set_u32(a[0], a[1] ^ a[2]);
        Ret::default()
    });
    text(e, length, b'a')
}

/// A C string of `length` characters from `first` on.
fn text(e: &mut Engine, length: u32, first: u8) -> u32 {
    let at = e.mem.alloc(length + 1);
    for i in 0..length {
        e.mem.set_u8(at + i, first + (i % 26) as u8);
    }
    e.mem.set_u8(at + length, 0);
    at
}

/// The case shape of an overload of one value word: the name's length, then the value.
fn of_word(diff: Diff) -> Diff {
    diff.inputs(&[Input::Of(LENGTHS), Input::Of(WORDS)])
        .setup(|e, case| {
            let name = world(e, case.word(0));
            vec![name, case.word(1)]
        })
}

#[test]
fn heading() {
    Diff::new(entry!(
        0x00a7_d330,
        viewer_strings::heading(Ptr<_>) -> Ptr<_>
    ))
    .inputs(&[Input::Of(LENGTHS)])
    .setup(|e, case| vec![world(e, case.word(0))])
    .run()
    .assert_same();
}

#[test]
fn of_bool() {
    Diff::new(entry!(
        0x00a7_d370,
        viewer_strings::of_bool(Ptr<_>, bool) -> Ptr<_>
    ))
    .then(of_word)
    .run()
    .assert_same();
}

#[test]
fn of_char() {
    Diff::new(entry!(
        0x00a7_d3d0,
        viewer_strings::of_char(Ptr<_>, i8) -> Ptr<_>
    ))
    .then(of_word)
    .run()
    .assert_same();
}

#[test]
fn of_byte() {
    Diff::new(entry!(
        0x00a7_d410,
        viewer_strings::of_byte(Ptr<_>, u8) -> Ptr<_>
    ))
    .then(of_word)
    .run()
    .assert_same();
}

#[test]
fn of_short() {
    Diff::new(entry!(
        0x00a7_d450,
        viewer_strings::of_short(Ptr<_>, i16) -> Ptr<_>
    ))
    .then(of_word)
    .run()
    .assert_same();
}

#[test]
fn of_unsigned_short() {
    Diff::new(entry!(
        0x00a7_d490,
        viewer_strings::of_unsigned_short(Ptr<_>, u16) -> Ptr<_>
    ))
    .then(of_word)
    .run()
    .assert_same();
}

#[test]
fn of_int() {
    Diff::new(entry!(
        0x00a7_d4d0,
        viewer_strings::of_int(Ptr<_>, i32) -> Ptr<_>
    ))
    .then(of_word)
    .run()
    .assert_same();
}

#[test]
fn of_unsigned() {
    Diff::new(entry!(
        0x00a7_d510,
        viewer_strings::of_unsigned(Ptr<_>, u32) -> Ptr<_>
    ))
    .then(of_word)
    .run()
    .assert_same();
}

#[test]
fn of_float() {
    Diff::new(entry!(
        0x00a7_d550,
        viewer_strings::of_float(Ptr<_>, f32) -> Ptr<_>
    ))
    .inputs(&[Input::Of(LENGTHS), Input::F32])
    .float_sweep(64)
    .setup(|e, case| {
        let name = world(e, case.word(0));
        vec![name, case.f32(1).to_bits()]
    })
    .run()
    .assert_same();
}

#[test]
fn of_pointer() {
    Diff::new(entry!(
        0x00a7_d5a0,
        viewer_strings::of_pointer(Ptr<_>, u32) -> Ptr<_>
    ))
    .then(of_word)
    .run()
    .assert_same();
}

#[test]
fn of_text() {
    // The name's length; the value: none, or a string of 0, 3 or 17 characters.
    Diff::new(entry!(
        0x00a7_d5e0,
        viewer_strings::of_text(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .inputs(&[Input::Of(LENGTHS), Input::Of(&[0, 1, 4, 18])])
    .setup(|e, case| {
        let name = world(e, case.word(0));
        let value = match case.word(1) {
            0 => 0,
            n => text(e, n - 1, b'A'),
        };
        vec![name, value]
    })
    .run()
    .assert_same();
}
