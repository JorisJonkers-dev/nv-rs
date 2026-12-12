//! The differential tests of `NiPSysEmitterCtlrData` (`engine_typed::nipsys_objects::ctlr_data`)
//! against its translation in `engine-gamebryo`'s `units/niparticle/nipsysemitterctlrdata.rs`.
//!
//! The world: key data with the case's counts, key types and key sizes; the key function tables
//! mapped at their exe addresses, each entry a double of its own (the equality test comparing the
//! two keys' first words, the loads answering a new block, the others answering nothing); the key
//! size tables with a size per type; doubles for `NiObject`'s functions, the empty stream step
//! (`scene`, by address), the sized release (`crt`, by address), the viewer string formatters
//! (`nimain_data`, by address) and the string array's store (`process`, by address); a stream whose
//! read function hands out the case's words.

use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::nipsys_objects::{ctlr_data, NIPSYS_OBJECTS};

const FREE_SIZED: u32 = 0x00aa_1460;
const HEADING: u32 = 0x00a7_d330;
const OF_UNSIGNED: u32 = 0x00a7_d510;
const OF_TEXT: u32 = 0x00a7_d5e0;
const STRINGS_SET_SIZE: u32 = 0x0096_ad30;
const STRINGS_SET_AT: u32 = 0x0096_ae90;
const OBJECT_STEP: u32 = 0x00a8_9af0;
const OBJECT_IS_EQUAL: u32 = 0x00a5_d470;
const OBJECT_LOAD_BINARY: u32 = 0x00a5_d610;
const OBJECT_GET_VIEWER_STRINGS: u32 = 0x00a5_d6e0;
const OBJECT_DESTRUCT: u32 = 0x00a5_d3d0;

/// The key function tables (equality, birth and active deletes, loads, fills, saves).
const TABLES: [u32; 9] = [
    0x011f_3ae0,
    0x011f_38a0,
    0x011f_3918,
    0x011f_3db0,
    0x011f_3e28,
    0x011f_3780,
    0x011f_37f8,
    0x011f_3a50,
    0x011f_3ac8,
];
/// The key size byte tables.
const BIRTH_KEY_SIZES: u32 = 0x011f_3758;
const ACTIVE_KEY_SIZES: u32 = 0x011f_3776;

/// The stream's read function.
const READ: u32 = 0x7200_0008;

/// The callees in other families these functions reach with `typed_call!`.
const BY_ADDRESS: &[u32] = &[
    FREE_SIZED,
    HEADING,
    OF_UNSIGNED,
    OF_TEXT,
    STRINGS_SET_AT,
    OBJECT_STEP,
];

/// The double for entry `key_type` of table `table` (its index in [`TABLES`]).
fn key_double(table: u32, key_type: u32) -> u32 {
    0x7400_0000 + (table << 8) + 4 * key_type
}

/// The doubles every case has, the key function and size tables, and the class record.
fn world(e: &mut Engine) {
    for double in [
        OBJECT_STEP,
        OBJECT_LOAD_BINARY,
        OBJECT_GET_VIEWER_STRINGS,
        OBJECT_DESTRUCT,
        STRINGS_SET_SIZE,
        FREE_SIZED,
    ] {
        e.register(double, |_, _| Ret::default());
    }
    e.register(HEADING, |_, a| (a[0] ^ 0x5a00_0000).into_ret());
    e.register(OF_UNSIGNED, |_, a| (a[0] ^ a[1].rotate_left(9)).into_ret());
    e.register(OF_TEXT, |_, a| (a[0] ^ a[1].rotate_left(11)).into_ret());
    e.register(STRINGS_SET_AT, |e, a| {
        let base = e.mem.u32(a[0] + 4);
        let text = e.mem.u32(a[2]);
        e.mem.set_u32(base + 4 * a[1], text);
        e.mem.set_u16(a[0] + 0xa, a[1] as u16 + 1);
        Ret::default()
    });
    e.map(0x011f_3000, 0x1000);
    for (table, at) in (0u32..).zip(TABLES) {
        for key_type in 0..8u32 {
            let double = key_double(table, key_type);
            e.mem.set_u32(at + 4 * key_type, double);
            match table {
                0 => e.register_double(double, |e, a| {
                    u32::from(e.mem.u32(a[0]) == e.mem.u32(a[1])).into_ret()
                }),
                3 | 4 => e.register_double(double, move |e, a| {
                    let keys = e.mem.alloc(0x20);
                    e.mem.set_u32(keys, a[1] ^ double);
                    keys.into_ret()
                }),
                _ => e.register_double(double, |_, _| Ret::default()),
            }
        }
    }
    for key_type in 0..8u32 {
        e.mem
            .set_u8(BIRTH_KEY_SIZES + key_type, (8 + 4 * key_type) as u8);
        e.mem
            .set_u8(ACTIVE_KEY_SIZES + key_type, (0x10 + key_type) as u8);
    }
    e.map(0x0120_2000, 0x1000);
    e.mem.set_u32(0x0120_2760, 0x6100_0003);
}

/// Keys: `count` keys of `size` bytes, each key's first word its index plus `salt`.
fn keys(e: &mut Engine, count: u32, size: u32, salt: u32) -> u32 {
    let keys = e.mem.alloc((count * size).max(4) + 8);
    for i in 0..count {
        e.mem.set_u32(keys + i * size, i + salt);
    }
    keys
}

/// Key data with `birth` and `active` keys of these types (no keys for a count of 0).
fn data(e: &mut Engine, birth: (u32, u32), active: (u32, u32)) -> u32 {
    let this = e.mem.alloc(0x28);
    e.mem.set_u32(this, 0x010b_0000);
    e.mem.set_u32(this + 4, 2);
    let (count, key_type) = birth;
    let size = 8 + 4 * key_type;
    e.mem.set_u32(this + 8, count);
    let block = if count == 0 {
        0
    } else {
        keys(e, count, size, 0)
    };
    e.mem.set_u32(this + 0xc, block);
    e.mem.set_u32(this + 0x10, key_type);
    e.mem.set_u8(this + 0x14, size as u8);
    let (count, key_type) = active;
    let size = 0x10 + key_type;
    e.mem.set_u32(this + 0x18, count);
    let block = if count == 0 {
        0
    } else {
        keys(e, count, size, 0x100)
    };
    e.mem.set_u32(this + 0x1c, block);
    e.mem.set_u32(this + 0x20, key_type);
    e.mem.set_u8(this + 0x24, size as u8);
    this
}

/// A stream of file version `version` whose input hands out `words` (the first first), 4 bytes
/// each.
fn stream(e: &mut Engine, version: u32, words: Vec<u32>) -> u32 {
    let mut words = words;
    words.reverse();
    e.register_double(READ, move |e, a| {
        let value = words.pop().unwrap_or(0x5555_5555);
        e.mem.set_u32(a[1], value);
        4u32.into_ret()
    });
    let input = e.mem.alloc(0x10);
    e.mem.set_u32(input + 4, 0x100);
    e.mem.set_u32(input + 8, READ);
    let output = e.mem.alloc(0x10);
    e.mem.set_u32(output + 4, 0x200);
    e.mem.set_u32(output + 0xc, 0x7300_000c);
    e.register_double(0x7300_000c, |_, _| 4u32.into_ret());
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

#[test]
fn link_object() {
    Diff::new(entry!(0x00a7_24d0, ctlr_data::link_object(Ptr<_>, Ptr<_>)))
        .goes_by_address(BY_ADDRESS)
        .setup(|e, _| {
            world(e);
            vec![data(e, (0, 0), (0, 0)), 0x6600_0000]
        })
        .run()
        .assert_same();
}

#[test]
fn rtti() {
    Diff::new(entry!(0x00c2_baa0, ctlr_data::rtti() -> Ptr<_>))
        .run()
        .assert_same();
}

#[test]
fn is_equal() {
    // The base's answer; the birth keys' count and type; the active count; what the other
    // changes: nothing, its birth count, type, key size, active count, a birth key or an active key.
    Diff::new(entry!(
        0x00c2_bab0,
        ctlr_data::is_equal(Ptr<_>, Ptr<_>) -> bool
    ))
    .inputs(&[
        Input::Of(&[0, 1]),
        Input::Of(&[0, 1, 3]),
        Input::Of(&[1, 2]),
        Input::Of(&[0, 2]),
        Input::Of(&[0, 1, 2, 3, 4, 5, 6]),
    ])
    .setup(|e, case| {
        world(e);
        if case.word(0) == 1 {
            e.register(OBJECT_IS_EQUAL, |_, _| 1u32.into_ret());
        } else {
            e.register(OBJECT_IS_EQUAL, |_, _| 0u32.into_ret());
        }
        let birth = (case.word(1), case.word(2));
        let active = (case.word(3), 3);
        let this = data(e, birth, active);
        let other = data(e, birth, active);
        match case.word(4) {
            1 => e.mem.set_u32(other + 8, birth.0 + 1),
            2 => e.mem.set_u32(other + 0x10, birth.1 + 1),
            3 => e.mem.set_u8(other + 0x14, 3),
            4 => e.mem.set_u32(other + 0x18, active.0 + 1),
            5 if birth.0 > 0 => {
                let keys = e.mem.u32(other + 0xc);
                let size = e.mem.u8(other + 0x14) as u32;
                e.mem.set_u32(keys + size * (birth.0 - 1), 0x77);
            }
            6 if active.0 > 0 => {
                let keys = e.mem.u32(other + 0x1c);
                let size = e.mem.u8(other + 0x24) as u32;
                e.mem.set_u32(keys + size * (active.0 - 1), 0x77);
            }
            _ => {}
        }
        vec![this, other]
    })
    .run()
    .assert_same();
}

#[test]
fn replace_birth_keys() {
    // Old keys or none; new keys or none; the count; the new type.
    Diff::new(entry!(
        0x00c2_bb70,
        ctlr_data::replace_birth_keys(Ptr<_>, u32, u32, u32)
    ))
    .inputs(&[
        Input::Of(&[0, 2]),
        Input::Of(&[0, 1]),
        Input::Of(&[0, 1, 5]),
        Input::Of(&[1, 2, 3]),
    ])
    .setup(|e, case| {
        world(e);
        let this = data(e, (case.word(0), 2), (1, 4));
        let new = if case.word(1) == 1 {
            keys(e, 4, 8, 0x40)
        } else {
            0
        };
        vec![this, new, case.word(2), case.word(3)]
    })
    .run()
    .assert_same();
}

#[test]
fn replace_active_keys() {
    // Old keys or none; new keys or none; the count; the new type.
    Diff::new(entry!(
        0x00c2_bbd0,
        ctlr_data::replace_active_keys(Ptr<_>, u32, u32, u32)
    ))
    .inputs(&[
        Input::Of(&[0, 2]),
        Input::Of(&[0, 1]),
        Input::Of(&[0, 1, 5]),
        Input::Of(&[1, 2, 5]),
    ])
    .setup(|e, case| {
        world(e);
        let this = data(e, (1, 2), (case.word(0), 4));
        let new = if case.word(1) == 1 {
            keys(e, 4, 8, 0x40)
        } else {
            0
        };
        vec![this, new, case.word(2), case.word(3)]
    })
    .run()
    .assert_same();
}

#[test]
fn delete() {
    // The birth keys' count; the active keys' count; the flags.
    Diff::new(entry!(
        0x00c2_bc30,
        ctlr_data::delete(Ptr<_>, u32) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[
        Input::Of(&[0, 2]),
        Input::Of(&[0, 3]),
        Input::Of(&[0, 1, 2]),
    ])
    .setup(|e, case| {
        world(e);
        vec![data(e, (case.word(0), 1), (case.word(1), 2)), case.word(2)]
    })
    .run()
    .assert_same();
}

#[test]
fn load_binary() {
    // The file version; the birth count read; the active count read; the types read.
    Diff::new(entry!(0x00c2_bc90, ctlr_data::load_binary(Ptr<_>, Ptr<_>)))
        .family(&NIPSYS_OBJECTS)
        .inputs(&[
            Input::Of(&[0x0a01_0067, 0x0a01_0068]),
            Input::Of(&[0, 3]),
            Input::Of(&[0, 2]),
            Input::Of(&[1, 2, 6]),
        ])
        .setup(|e, case| {
            world(e);
            let key_type = case.word(3);
            let mut words = vec![case.word(1)];
            if case.word(1) != 0 {
                words.push(key_type);
            }
            words.push(case.word(2));
            words.push(key_type + 1);
            let stream = stream(e, case.word(0), words);
            vec![data(e, (1, 2), (1, 4)), stream]
        })
        .run()
        .assert_same();
}

#[test]
fn save_binary() {
    // The birth keys' count; the active keys' count.
    Diff::new(entry!(0x00c2_bdf0, ctlr_data::save_binary(Ptr<_>, Ptr<_>)))
        .goes_by_address(BY_ADDRESS)
        .inputs(&[Input::Of(&[0, 2]), Input::Of(&[0, 1, 3])])
        .setup(|e, case| {
            world(e);
            let stream = stream(e, 0x1400_0005, Vec::new());
            vec![data(e, (case.word(0), 1), (case.word(1), 2)), stream]
        })
        .run()
        .assert_same();
}

#[test]
fn viewer_strings() {
    // The birth key type; the array's capacity and size.
    Diff::new(entry!(
        0x00c2_bf00,
        ctlr_data::viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIPSYS_OBJECTS)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[
        Input::Of(&[0, 1, 2, 3, 4]),
        Input::Of(&[0, 4]),
        Input::Of(&[0, 1]),
    ])
    .setup(|e, case| {
        world(e);
        let strings = strings(e, case.word(1), case.word(2));
        vec![data(e, (2, case.word(0)), (3, 1)), strings]
    })
    .run()
    .assert_same();
}
