//! The differential tests of `NiPSysColorModifier` (`engine_typed::nipsys_objects::color_modifier`)
//! against its translation in `engine-gamebryo`'s `units/niparticle/nipsyscolormodifier.rs`.
//!
//! The world: a colour modifier of 0x24 bytes whose colour data (an `NiColorData` with the case's
//! keys, their times the float patterns) is reference-counted as the exe counts it; the colour
//! data's virtual slots (`DeleteThis`, `IsEqual`, `GetViewerStrings`) at doubles through a vtable
//! mapped at its address; the particle data's colours, active count and particle infos for the
//! update, with ages and life spans of quiet and signalling NaNs, infinities and denormals; the
//! `NiPSysModifier` base's functions, `GetObjectFromLinkID` and the colour key interpolation
//! (`animation`, by address) as doubles; the reference counting's interlocked functions, the
//! allocator and the sized release (`crt`, by address), the viewer string formatters
//! (`nimain_data`, by address) and the string array's store (`process`, by address).

use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::nipsys_objects::{color_modifier, NIPSYS_OBJECTS};

const ALLOCATE_CRT: u32 = 0x00aa_13e0;
const FREE_SIZED: u32 = 0x00aa_1460;
const HEADING: u32 = 0x00a7_d330;
const STRINGS_SET_SIZE: u32 = 0x0096_ad30;
const STRINGS_SET_AT: u32 = 0x0096_ae90;
const GEN_INTERP: u32 = 0x00a2_96c0;
const INTERLOCKED_INCREMENT: u32 = 0x00fd_f1c0;
const INTERLOCKED_DECREMENT: u32 = 0x00fd_f1c4;

const MODIFIER_CONSTRUCTOR: u32 = 0x00c3_1720;
const MODIFIER_DESTRUCTOR: u32 = 0x00c3_1750;
const MODIFIER_COPY_MEMBERS: u32 = 0x00c3_1780;
const MODIFIER_LINK_OBJECT: u32 = 0x00c3_1650;
const MODIFIER_IS_EQUAL: u32 = 0x00c3_1830;
const MODIFIER_GET_VIEWER_STRINGS: u32 = 0x00c3_19e0;
const GET_OBJECT_FROM_LINK_ID: u32 = 0x00a6_3430;

/// The colour data's vtable and its slots' doubles (`DeleteThis`, `IsEqual`, `GetViewerStrings`).
const VTABLE: u32 = 0x0121_0000;
const DELETE_THIS: u32 = 0x7600_0004;
const COLOR_IS_EQUAL: u32 = 0x7600_005c;
const COLOR_VIEWER_STRINGS: u32 = 0x7600_0060;

/// The callees in other families these functions reach with `typed_call!`.
const BY_ADDRESS: &[u32] = &[
    ALLOCATE_CRT,
    FREE_SIZED,
    HEADING,
    STRINGS_SET_AT,
    GEN_INTERP,
];

/// Float patterns: 0, -0, 1, 0.5, a quiet NaN, a signalling NaN, an infinity, a denormal.
const FLOATS: &[u32] = &[
    0,
    0x8000_0000,
    0x3f80_0000,
    0x3f00_0000,
    0x7fc0_0000,
    0x7f80_0001,
    0x7f80_0000,
    0x0000_0001,
];

/// The doubles every case has: the modifier's functions, the interlocked counts, the colour key
/// interpolation (which writes the result's four words from the time), the colour data's slots
/// `DeleteThis` and `GetViewerStrings`, the allocator (null when `fail`), the viewer string
/// heading and the string array's store.
fn world(e: &mut Engine, fail: bool) {
    e.map(0x0120_2000, 0x1000);
    e.mem.set_u32(0x0120_2778, 0x6100_0005);
    e.map(VTABLE, 0x1000);
    e.mem.set_u32(VTABLE + 4, DELETE_THIS);
    e.mem.set_u32(VTABLE + 0x60, COLOR_VIEWER_STRINGS);
    e.register(DELETE_THIS, |_, _| Ret::default());
    e.register(COLOR_VIEWER_STRINGS, |_, _| Ret::default());
    for double in [
        MODIFIER_CONSTRUCTOR,
        MODIFIER_DESTRUCTOR,
        MODIFIER_LINK_OBJECT,
        MODIFIER_GET_VIEWER_STRINGS,
        STRINGS_SET_SIZE,
        FREE_SIZED,
    ] {
        e.register(double, |_, _| Ret::default());
    }
    e.register(MODIFIER_COPY_MEMBERS, |e, a| {
        if a[1] != 0 {
            e.mem.set_u32(a[1] + 0x10, a[0] ^ a[2]);
        }
        Ret::default()
    });
    e.register(MODIFIER_IS_EQUAL, |e, a| {
        u32::from(e.mem.u32(a[0] + 0x10) == e.mem.u32(a[1] + 0x10)).into_ret()
    });
    e.register(INTERLOCKED_INCREMENT, |e, a| {
        let value = e.mem.u32(a[0]).wrapping_add(1);
        e.mem.set_u32(a[0], value);
        value.into_ret()
    });
    e.register(INTERLOCKED_DECREMENT, |e, a| {
        let value = e.mem.u32(a[0]).wrapping_sub(1);
        e.mem.set_u32(a[0], value);
        value.into_ret()
    });
    e.register_double(ALLOCATE_CRT, move |e, a| {
        if fail {
            return 0u32.into_ret();
        }
        e.mem.alloc(a[0]).into_ret()
    });
    e.register(GEN_INTERP, |e, a| {
        let time = a[1];
        for i in 0..4u32 {
            e.mem
                .set_u32(a[0] + 4 * i, time ^ (a[2].wrapping_add(i) << 8));
        }
        e.mem.set_u32(a[5], 0);
        a[0].into_ret()
    });
    e.register(HEADING, |_, a| (a[0] ^ 0x5a00_0000).into_ret());
    e.register(STRINGS_SET_AT, |e, a| {
        let base = e.mem.u32(a[0] + 4);
        let text = e.mem.u32(a[2]);
        e.mem.set_u32(base + 4 * a[1], text);
        e.mem.set_u16(a[0] + 0xa, a[1] as u16 + 1);
        Ret::default()
    });
}

/// A colour data of `count` keys of `size` bytes and type `key_type`, the key times from `times`
/// (the first word of each key), the other words of a key its index.
fn colour_data(e: &mut Engine, count: u32, key_type: u32, size: u32, times: &[u32]) -> u32 {
    let data = e.mem.alloc(0x20);
    e.mem.set_u32(data, VTABLE);
    e.mem.set_u32(data + 4, 1);
    e.mem.set_u32(data + 8, count);
    let keys = e.mem.alloc((count * size).max(4) + 8);
    for i in 0..count {
        let time = times.get(i as usize).copied().unwrap_or(0);
        e.mem.set_u32(keys + i * size, time);
        for word in 1..size / 4 {
            e.mem
                .set_u32(keys + i * size + 4 * word, 0x7700_0000 | (i << 4) | word);
        }
    }
    e.mem.set_u32(data + 0xc, keys);
    e.mem.set_u32(data + 0x10, key_type);
    e.mem.set_u8(data + 0x14, size as u8);
    data
}

/// A colour modifier of 0x24 bytes with the colour data `data` (its count taken) and key times
/// `low` and `high`.
fn modifier(e: &mut Engine, data: u32, low: u32, high: u32) -> u32 {
    let this = e.mem.alloc(0x24);
    e.mem.set_u32(this, 0x010b_ffe4);
    e.mem.set_u32(this + 0x18, data);
    e.mem.set_u32(this + 0x1c, low);
    e.mem.set_u32(this + 0x20, high);
    this
}

/// Particle data of `active` particles (the colours from the particles' own words, the infos'
/// age and life span from `age` and `life`), the particles' capacity `active`.
fn particle_data(e: &mut Engine, active: u32, age: u32, life: u32, colors: bool) -> u32 {
    let data = e.mem.alloc(0x80);
    e.mem.set_u32(data, 0x010b_e254);
    e.mem.set_u16(data + 8, active as u16);
    e.mem.set_u16(data + 0x50, active as u16);
    if colors {
        let block = e.mem.alloc(active.max(1) * 0x10 + 8);
        for i in 0..active * 4 {
            e.mem.set_u32(block + 4 * i, 0x6600_0000 | i);
        }
        e.mem.set_u32(data + 0x28, block);
    }
    let infos = e.mem.alloc(active.max(1) * 0x1c + 8);
    for i in 0..active {
        let info = infos + i * 0x1c;
        e.mem
            .set_u32(info + 0xc, FLOATS[((age + i) as usize) % FLOATS.len()]);
        e.mem
            .set_u32(info + 0x10, FLOATS[((life + i) as usize) % FLOATS.len()]);
    }
    e.mem.set_u32(data + 0x70, infos);
    data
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
fn rtti() {
    Diff::new(entry!(0x00c2_d170, color_modifier::rtti() -> Ptr<_>))
        .run()
        .assert_same();
}

#[test]
fn update() {
    // The age, the life span, the low and high key times, the active count: each a float pattern
    // (quiet and signalling NaNs, infinities, zeros, a denormal, plain values) or a count.
    Diff::new(entry!(
        0x00c2_cfb0,
        color_modifier::update(Ptr<_>, f32, Ptr<_>)
    ))
    .all_words()
    .goes_by_address(BY_ADDRESS)
    .inputs(&[
        Input::Of(&[
            0x3f80_0000,
            0x7fc0_0000,
            0x7f80_0001,
            0x0000_0001,
            0x7f80_0000,
        ]),
        Input::Of(&[0x3f00_0000, 0x0000_0001, 0x7f80_0000, 0x7fc0_0000, 0]),
        Input::Of(&[0, 0x7f80_0001, 0x3f00_0000]),
        Input::Of(&[0x3f80_0000, 0x7fc0_0000, 0x7f80_0000]),
        Input::Of(&[0, 1, 3]),
    ])
    .setup(|e, case| {
        world(e, false);
        let times = [0x3f00_0000, 0x7fc0_0000, 0x3f80_0000];
        let data = colour_data(e, 3, 3, 0x10, &times);
        let this = modifier(e, data, case.word(2), case.word(3));
        let particles = particle_data(e, case.word(4), case.word(0), case.word(1), true);
        vec![this, 0x3f80_0000, particles]
    })
    .run()
    .assert_same();
}

#[test]
fn is_equal() {
    // The base's answer; the colour data's comparison's answer (its slot's double).
    Diff::new(entry!(
        0x00c2_d0d0,
        color_modifier::is_equal(Ptr<_>, Ptr<_>) -> bool
    ))
    .inputs(&[Input::Of(&[0, 1]), Input::Of(&[0, 1]), Input::Of(&[0, 2])])
    .setup(|e, case| {
        world(e, false);
        let answer = case.word(1);
        e.register_double(COLOR_IS_EQUAL, move |_, _| answer.into_ret());
        e.mem.set_u32(VTABLE + 0x5c, COLOR_IS_EQUAL);
        let base = case.word(0);
        e.register_double(MODIFIER_IS_EQUAL, move |_, _| base.into_ret());
        let ours = colour_data(e, case.word(2), 3, 0x10, &[]);
        let theirs = colour_data(e, 2, 3, 0x10, &[]);
        vec![modifier(e, ours, 0, 0), modifier(e, theirs, 0, 0)]
    })
    .run()
    .assert_same();
}

#[test]
fn set_color_data() {
    // The old colour data (its count) or none; the new one: none, keys, no keys, the old one again.
    Diff::new(entry!(
        0x00c2_d100,
        color_modifier::set_color_data(Ptr<_>, u32)
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 2]), Input::Of(&[0, 1, 2, 3])])
    .setup(|e, case| {
        world(e, false);
        let old = if case.word(0) == 0 {
            0
        } else {
            colour_data(e, case.word(0) + 1, 3, 0x10, &[0x3f00_0000, 0x3f80_0000])
        };
        let new = match case.word(1) {
            0 => 0,
            1 => colour_data(e, 2, 2, 0x10, &[0x7fc0_0000, 0x7f80_0001]),
            2 => colour_data(e, 0, 1, 0x10, &[]),
            _ => old,
        };
        let this = modifier(e, old, 0, 0);
        vec![this, new]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_creator() {
    Diff::new(entry!(0x00c2_d180, color_modifier::stream_creator() -> Ptr<_>))
        .goes_by_address(BY_ADDRESS)
        .inputs(&[Input::Of(&[0, 1])])
        .setup(|e, case| {
            world(e, case.word(0) == 0);
            Vec::new()
        })
        .run()
        .assert_same();
}

#[test]
fn link_object() {
    // The colour data the link gives: none, or one of 2 keys.
    Diff::new(entry!(
        0x00c2_d1c0,
        color_modifier::link_object(Ptr<_>, Ptr<_>)
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e, false);
        let data = if case.word(0) == 0 {
            0
        } else {
            colour_data(e, 2, 3, 0x10, &[0x3f00_0000, 0x3f80_0000])
        };
        e.register_double(GET_OBJECT_FROM_LINK_ID, move |_, _| data.into_ret());
        vec![modifier(e, 0, 0, 0), 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn scalar_deleting_destructor() {
    // The flags; the colour data's count (1 frees it, 2 keeps it, none has none).
    Diff::new(entry!(
        0x00c2_d1f0,
        color_modifier::scalar_deleting_destructor(Ptr<_>, u32) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 2]), Input::Of(&[0, 1, 2])])
    .setup(|e, case| {
        world(e, false);
        let data = if case.word(1) == 0 {
            0
        } else {
            colour_data(e, 2, 3, 0x10, &[0x3f00_0000])
        };
        if data != 0 {
            e.mem.set_u32(data + 4, case.word(1));
        }
        let this = modifier(e, data, 0, 0);
        vec![this, case.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn create_clone() {
    // The allocation's answer (null is a null clone: the colour data's assignment writes into it
    // and stops); the colour data's keys.
    Diff::new(entry!(
        0x00c2_d240,
        color_modifier::create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1]), Input::Of(&[0, 1, 2])])
    .expect_stops(|case| case.word(0) == 0)
    .setup(|e, case| {
        world(e, case.word(0) == 0);
        let data = if case.word(1) == 0 {
            0
        } else {
            colour_data(
                e,
                case.word(1) + 1,
                3,
                0x10,
                &[0x3f00_0000, 0x3f80_0000, 0x7f80_0001],
            )
        };
        let this = modifier(e, data, 0, 0);
        vec![this, 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn get_viewer_strings() {
    // The array's capacity and size (grown when full).
    Diff::new(entry!(
        0x00c2_d2a0,
        color_modifier::get_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIPSYS_OBJECTS)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[4, 1]), Input::Of(&[1, 4])])
    .setup(|e, case| {
        world(e, false);
        let data = colour_data(e, 2, 3, 0x10, &[0x3f00_0000]);
        let this = modifier(e, data, 0, 0);
        let strings = strings(e, case.word(0), case.word(1));
        vec![this, strings]
    })
    .run()
    .assert_same();
}
