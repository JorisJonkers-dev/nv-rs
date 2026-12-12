//! The differential tests of the emitter float controllers
//! (`engine_typed::nipsys_objects::controllers`) against their translations in `engine-gamebryo`'s
//! `units/niparticle/nipsysemitter*ctlr.rs`.
//!
//! The world: a controller whose modifier holds a different float pattern in every word (a quiet
//! and a signalling NaN, -0.0, an infinity, a denormal and plain values), so each target offset reads
//! its own; doubles for the float controller's constructor, member copy and viewer strings, the
//! allocator (`crt`, by address), the class heading (`nimain_data`, by address) and the string
//! array's store (`process`, by address); the class records mapped at their exe addresses. The
//! getters and setters run under both control words.

use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::nipsys_objects::{controllers, NIPSYS_OBJECTS};

const ALLOCATE: u32 = 0x00aa_13e0;
const FLOAT_CTLR_CONSTRUCT: u32 = 0x00c3_2d80;
const FLOAT_CTLR_COPY_MEMBERS: u32 = 0x00c3_2de0;
const FLOAT_CTLR_GET_VIEWER_STRINGS: u32 = 0x00c3_2f60;
const HEADING: u32 = 0x00a7_d330;
const STRINGS_SET_SIZE: u32 = 0x0096_ad30;
const STRINGS_SET_AT: u32 = 0x0096_ae90;

/// The callees in other families these functions reach with `typed_call!`.
const BY_ADDRESS: &[u32] = &[ALLOCATE, HEADING, STRINGS_SET_AT];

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

/// The rotations of [`FLOATS`] a case starts the modifier's words at.
const PATTERNS: &[u32] = &[0, 1, 2, 3, 4, 5, 6, 7];

/// The doubles every case has, and the class records (each names its own text).
fn world(e: &mut Engine) {
    for double in [FLOAT_CTLR_GET_VIEWER_STRINGS, STRINGS_SET_SIZE] {
        e.register(double, |_, _| Ret::default());
    }
    e.register(FLOAT_CTLR_CONSTRUCT, |e, a| {
        e.mem.set_u32(a[0], 0x0101_0101);
        e.mem.set_u32(a[0] + 0x3c, 0x0303_0303);
        Ret::default()
    });
    e.register(FLOAT_CTLR_COPY_MEMBERS, |e, a| {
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
    e.register(HEADING, |_, a| (a[0] ^ 0x5a00_0000).into_ret());
    e.register(STRINGS_SET_AT, |e, a| {
        let base = e.mem.u32(a[0] + 4);
        let text = e.mem.u32(a[2]);
        e.mem.set_u32(base + 4 * a[1], text);
        e.mem.set_u16(a[0] + 0xa, a[1] as u16 + 1);
        Ret::default()
    });
    e.map(0x0120_2000, 0x1000);
    for (i, rtti) in (0u32..).zip([
        0x0120_2730u32,
        0x0120_2738,
        0x0120_2740,
        0x0120_2748,
        0x0120_2750,
        0x0120_2758,
    ]) {
        e.mem.set_u32(rtti, 0x6100_0000 + i);
    }
}

/// A controller whose modifier's words are the float patterns from `first` on, one per word.
fn controller(e: &mut Engine, first: u32) -> u32 {
    let modifier = e.mem.alloc(0x60);
    for i in 0..0x18u32 {
        let pattern = FLOATS[((first + i) as usize) % FLOATS.len()];
        e.mem.set_u32(modifier + 4 * i, pattern);
    }
    let this = e.mem.alloc(0x40);
    e.mem.set_u32(this, 0x010b_0000);
    e.mem.set_u32(this + 4, 2);
    e.mem.set_u32(this + 0x3c, modifier);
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

#[test]
fn declination_var_rtti() {
    Diff::new(entry!(0x00c2_b8b0, controllers::declination_var_rtti() -> Ptr<_>))
        .run()
        .assert_same();
}

#[test]
fn declination_var_get_value() {
    // The modifier's patterns.
    Diff::new(entry!(
        0x00c2_b8c0,
        controllers::declination_var_get_value(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[Input::Of(PATTERNS)])
    .all_words()
    .setup(|e, case| {
        world(e);
        let value = e.mem.alloc(4);
        e.mem.set_u32(value, 0xdddd_dddd);
        vec![controller(e, case.word(0)), value]
    })
    .run()
    .assert_same();
}

#[test]
fn declination_var_set_value() {
    // The value (NaNs, infinities, denormals among them).
    Diff::new(entry!(
        0x00c2_a0b0,
        controllers::declination_var_set_value(Ptr<_>, f32)
    ))
    .inputs(&[Input::F32])
    .all_words()
    .setup(|e, case| {
        world(e);
        vec![controller(e, 0), case.f32(0).to_bits()]
    })
    .run()
    .assert_same();
}

#[test]
fn declination_var_create_clone() {
    // The allocation failing or not.
    Diff::new(entry!(
        0x00c2_b8d0,
        controllers::declination_var_create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        if case.word(0) == 1 {
            e.register(ALLOCATE, |_, _| Ret::default());
        }
        vec![controller(e, 3), 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn declination_var_viewer_strings() {
    // The array's capacity and size.
    Diff::new(entry!(
        0x00c2_b920,
        controllers::declination_var_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIPSYS_OBJECTS)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 8]), Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        let strings = strings(e, case.word(0), case.word(1));
        vec![controller(e, 0), strings]
    })
    .run()
    .assert_same();
}

#[test]
fn declination_rtti() {
    Diff::new(entry!(0x00c2_b9a0, controllers::declination_rtti() -> Ptr<_>))
        .run()
        .assert_same();
}

#[test]
fn declination_get_value() {
    // The modifier's patterns.
    Diff::new(entry!(
        0x00c2_a1b0,
        controllers::declination_get_value(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[Input::Of(PATTERNS)])
    .all_words()
    .setup(|e, case| {
        world(e);
        let value = e.mem.alloc(4);
        e.mem.set_u32(value, 0xdddd_dddd);
        vec![controller(e, case.word(0)), value]
    })
    .run()
    .assert_same();
}

#[test]
fn declination_set_value() {
    // The value (NaNs, infinities, denormals among them).
    Diff::new(entry!(
        0x00c2_b9b0,
        controllers::declination_set_value(Ptr<_>, f32)
    ))
    .inputs(&[Input::F32])
    .all_words()
    .setup(|e, case| {
        world(e);
        vec![controller(e, 0), case.f32(0).to_bits()]
    })
    .run()
    .assert_same();
}

#[test]
fn declination_create_clone() {
    // The allocation failing or not.
    Diff::new(entry!(
        0x00c2_b9c0,
        controllers::declination_create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        if case.word(0) == 1 {
            e.register(ALLOCATE, |_, _| Ret::default());
        }
        vec![controller(e, 3), 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn declination_viewer_strings() {
    // The array's capacity and size.
    Diff::new(entry!(
        0x00c2_ba10,
        controllers::declination_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIPSYS_OBJECTS)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 8]), Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        let strings = strings(e, case.word(0), case.word(1));
        vec![controller(e, 0), strings]
    })
    .run()
    .assert_same();
}

#[test]
fn initial_radius_rtti() {
    Diff::new(entry!(0x00c2_b750, controllers::initial_radius_rtti() -> Ptr<_>))
        .run()
        .assert_same();
}

#[test]
fn initial_radius_get_value() {
    // The modifier's patterns.
    Diff::new(entry!(
        0x00c2_b760,
        controllers::initial_radius_get_value(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[Input::Of(PATTERNS)])
    .all_words()
    .setup(|e, case| {
        world(e);
        let value = e.mem.alloc(4);
        e.mem.set_u32(value, 0xdddd_dddd);
        vec![controller(e, case.word(0)), value]
    })
    .run()
    .assert_same();
}

#[test]
fn initial_radius_set_value() {
    // The value (NaNs, infinities, denormals among them).
    Diff::new(entry!(
        0x00c2_b770,
        controllers::initial_radius_set_value(Ptr<_>, f32)
    ))
    .inputs(&[Input::F32])
    .all_words()
    .setup(|e, case| {
        world(e);
        vec![controller(e, 0), case.f32(0).to_bits()]
    })
    .run()
    .assert_same();
}

#[test]
fn initial_radius_create_clone() {
    // The allocation failing or not.
    Diff::new(entry!(
        0x00c2_b780,
        controllers::initial_radius_create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        if case.word(0) == 1 {
            e.register(ALLOCATE, |_, _| Ret::default());
        }
        vec![controller(e, 3), 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn initial_radius_viewer_strings() {
    // The array's capacity and size.
    Diff::new(entry!(
        0x00c2_b820,
        controllers::initial_radius_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIPSYS_OBJECTS)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 8]), Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        let strings = strings(e, case.word(0), case.word(1));
        vec![controller(e, 0), strings]
    })
    .run()
    .assert_same();
}

#[test]
fn life_span_rtti() {
    Diff::new(entry!(0x00c2_b650, controllers::life_span_rtti() -> Ptr<_>))
        .run()
        .assert_same();
}

#[test]
fn life_span_get_value() {
    // The modifier's patterns.
    Diff::new(entry!(
        0x00c2_b660,
        controllers::life_span_get_value(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[Input::Of(PATTERNS)])
    .all_words()
    .setup(|e, case| {
        world(e);
        let value = e.mem.alloc(4);
        e.mem.set_u32(value, 0xdddd_dddd);
        vec![controller(e, case.word(0)), value]
    })
    .run()
    .assert_same();
}

#[test]
fn life_span_set_value() {
    // The value (NaNs, infinities, denormals among them).
    Diff::new(entry!(
        0x00c2_b670,
        controllers::life_span_set_value(Ptr<_>, f32)
    ))
    .inputs(&[Input::F32])
    .all_words()
    .setup(|e, case| {
        world(e);
        vec![controller(e, 0), case.f32(0).to_bits()]
    })
    .run()
    .assert_same();
}

#[test]
fn life_span_create_clone() {
    // The allocation failing or not.
    Diff::new(entry!(
        0x00c2_b680,
        controllers::life_span_create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        if case.word(0) == 1 {
            e.register(ALLOCATE, |_, _| Ret::default());
        }
        vec![controller(e, 3), 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn life_span_viewer_strings() {
    // The array's capacity and size.
    Diff::new(entry!(
        0x00c2_b6d0,
        controllers::life_span_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIPSYS_OBJECTS)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 8]), Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        let strings = strings(e, case.word(0), case.word(1));
        vec![controller(e, 0), strings]
    })
    .run()
    .assert_same();
}

#[test]
fn planar_angle_rtti() {
    Diff::new(entry!(0x00c2_b550, controllers::planar_angle_rtti() -> Ptr<_>))
        .run()
        .assert_same();
}

#[test]
fn planar_angle_get_value() {
    // The modifier's patterns.
    Diff::new(entry!(
        0x00c2_b560,
        controllers::planar_angle_get_value(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[Input::Of(PATTERNS)])
    .all_words()
    .setup(|e, case| {
        world(e);
        let value = e.mem.alloc(4);
        e.mem.set_u32(value, 0xdddd_dddd);
        vec![controller(e, case.word(0)), value]
    })
    .run()
    .assert_same();
}

#[test]
fn planar_angle_set_value() {
    // The value (NaNs, infinities, denormals among them).
    Diff::new(entry!(
        0x00c2_b570,
        controllers::planar_angle_set_value(Ptr<_>, f32)
    ))
    .inputs(&[Input::F32])
    .all_words()
    .setup(|e, case| {
        world(e);
        vec![controller(e, 0), case.f32(0).to_bits()]
    })
    .run()
    .assert_same();
}

#[test]
fn planar_angle_create_clone() {
    // The allocation failing or not.
    Diff::new(entry!(
        0x00c2_b580,
        controllers::planar_angle_create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        if case.word(0) == 1 {
            e.register(ALLOCATE, |_, _| Ret::default());
        }
        vec![controller(e, 3), 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn planar_angle_viewer_strings() {
    // The array's capacity and size.
    Diff::new(entry!(
        0x00c2_b5d0,
        controllers::planar_angle_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIPSYS_OBJECTS)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 8]), Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        let strings = strings(e, case.word(0), case.word(1));
        vec![controller(e, 0), strings]
    })
    .run()
    .assert_same();
}

#[test]
fn planar_angle_var_rtti() {
    Diff::new(entry!(0x00c2_b460, controllers::planar_angle_var_rtti() -> Ptr<_>))
        .run()
        .assert_same();
}

#[test]
fn planar_angle_var_get_value() {
    // The modifier's patterns.
    Diff::new(entry!(
        0x00c2_a8b0,
        controllers::planar_angle_var_get_value(Ptr<_>, Ptr<_>)
    ))
    .inputs(&[Input::Of(PATTERNS)])
    .all_words()
    .setup(|e, case| {
        world(e);
        let value = e.mem.alloc(4);
        e.mem.set_u32(value, 0xdddd_dddd);
        vec![controller(e, case.word(0)), value]
    })
    .run()
    .assert_same();
}

#[test]
fn planar_angle_var_set_value() {
    // The value (NaNs, infinities, denormals among them).
    Diff::new(entry!(
        0x00c2_b470,
        controllers::planar_angle_var_set_value(Ptr<_>, f32)
    ))
    .inputs(&[Input::F32])
    .all_words()
    .setup(|e, case| {
        world(e);
        vec![controller(e, 0), case.f32(0).to_bits()]
    })
    .run()
    .assert_same();
}

#[test]
fn planar_angle_var_create_clone() {
    // The allocation failing or not.
    Diff::new(entry!(
        0x00c2_b480,
        controllers::planar_angle_var_create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        if case.word(0) == 1 {
            e.register(ALLOCATE, |_, _| Ret::default());
        }
        vec![controller(e, 3), 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn planar_angle_var_viewer_strings() {
    // The array's capacity and size.
    Diff::new(entry!(
        0x00c2_b4d0,
        controllers::planar_angle_var_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIPSYS_OBJECTS)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 8]), Input::Of(&[0, 1])])
    .setup(|e, case| {
        world(e);
        let strings = strings(e, case.word(0), case.word(1));
        vec![controller(e, 0), strings]
    })
    .run()
    .assert_same();
}
