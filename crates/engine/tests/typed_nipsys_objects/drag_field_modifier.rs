//! The differential tests of `NiPSysDragFieldModifier` (`engine_typed::nipsys_objects::drag_field_modifier`)
//! against its translation in `engine-gamebryo`'s `units/niparticle/nipsysdragfieldmodifier.rs`.
//!
//! The world is the drag modifier's (`super::drag_modifier`): the particle data, the field and target
//! objects with their world transforms, the stream, the viewer strings, the transforms and the point
//! helpers as doubles, the field modifier's base functions as doubles. The flag byte of the direction
//! is a word the stream hands out whole: the byte the exe reads is its low byte, and the viewer string
//! formatter gets the flag word as the translation passes it (0, 1 and 2 among the cases).

use super::drag_modifier::{
    av_object, common_world, particle_data, stream, strings, ALLOCATE, DRAG_NAME,
    FIELD_MODIFIER_IS_EQUAL, FREE_SIZED, HEADING, OF_BOOL, POINT_UNEQUAL, STRINGS_SET_AT, TARGET,
    TARGET_NAME,
};
use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::nipsys_objects::drag_field_modifier;

const FIELD_OBJECT: u32 = 0x18;
const MAGNITUDE: u32 = 0x1c;
const ATTENUATION: u32 = 0x20;
const USE_MAX_DISTANCE: u32 = 0x24;
const MAX_DISTANCE: u32 = 0x28;
const USE_DIRECTION: u32 = 0x30;
const DIRECTION: u32 = 0x34;

/// The time's and the magnitude's patterns: quiet and signalling NaNs, zeros, an infinity, a
/// denormal and plain values.
const TIMES: &[u32] = &[
    0x3f80_0000,
    0x7fc0_0000,
    0x7f80_0001,
    0x0000_0001,
    0x7f80_0000,
    0,
];

#[test]
fn rtti() {
    Diff::new(entry!(0x00c2_c800, drag_field_modifier::rtti() -> u32))
        .run()
        .assert_same();
}

#[test]
fn scalar_deleting_destructor() {
    Diff::new(entry!(
        0x00c2_c810,
        drag_field_modifier::scalar_deleting_destructor(Ptr<_>, u32) -> Ptr<_>
    ))
    .goes_by_address(&[FREE_SIZED])
    .inputs(&[Input::Of(&[1, 0, 2, 3])])
    .setup(|e, case| {
        common_world(e, false);
        let this = e.mem.alloc(0x40);
        vec![this, case.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn update_plain() {
    // The time, the magnitude, the particle count and the pattern the particles start at: with no
    // distance limit, no direction and no attenuation.
    Diff::new(entry!(
        0x00c2_c830,
        drag_field_modifier::update_plain(Ptr<_>, f32, Ptr<_>)
    ))
    .all_words()
    .inputs(&[
        Input::Of(TIMES),
        Input::Of(&[
            0x3f00_0000,
            0,
            0x7fc0_0000,
            0x7f80_0001,
            0x4000_0000,
            0x7f80_0000,
        ]),
        Input::Of(&[3, 0, 1, 6]),
        Input::Of(&[0, 3, 5]),
    ])
    .setup(|e, case| {
        common_world(e, false);
        let this = e.mem.alloc(0x40);
        e.mem.set_u32(this + MAGNITUDE, case.word(1));
        let data = particle_data(e, case.word(2), case.word(3));
        vec![this, case.word(0), data]
    })
    .run()
    .assert_same();
}

#[test]
fn create_clone() {
    // The allocation's answer (null is a null clone: the assignments into it stop both sides alike),
    // the use direction flag (0, 1 and 2) and the direction's x.
    Diff::new(entry!(
        0x00c2_c8d0,
        drag_field_modifier::create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .all_words()
    .goes_by_address(&[ALLOCATE])
    .expect_stops(|case| case.word(0) == 0)
    .inputs(&[
        Input::Of(&[1, 0]),
        Input::Of(&[0, 1, 2]),
        Input::Of(&[0x3f80_0000, 0, 0x7fc0_0000, 0x7f80_0001]),
    ])
    .setup(|e, case| {
        common_world(e, case.word(0) == 0);
        let this = e.mem.alloc(0x40);
        e.mem.set_u8(this + USE_DIRECTION, case.word(1) as u8);
        e.mem.set_u32(this + DIRECTION, case.word(2));
        e.mem.set_u32(this + DIRECTION + 4, 0x3f00_0000);
        e.mem.set_u32(this + DIRECTION + 8, 0x0000_0001);
        vec![this, 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn update_no_attenuation_no_dir() {
    // The time, the magnitude, the squared distance limit, the field object's origin, the particle
    // count and the pattern the particles start at.
    Diff::new(entry!(
        0x00c2_c950,
        drag_field_modifier::update_no_attenuation_no_dir(Ptr<_>, f32, Ptr<_>)
    ))
    .all_words()
    .inputs(&[
        Input::Of(TIMES),
        Input::Of(&[0x3f00_0000, 0, 0x7fc0_0000, 0x7f80_0001, 0x3f80_0000]),
        Input::Of(&[0x7f7f_ffff, 0x3f80_0000, 0, 0x7fc0_0000, 0x7f80_0001]),
        Input::Of(&[0, 0x3f80_0000, 0x7fc0_0000, 0x7f80_0000]),
        Input::Of(&[3, 0, 1, 6]),
        Input::Of(&[0, 3, 5]),
    ])
    .setup(|e, case| {
        common_world(e, false);
        let field = av_object(e, [case.word(3), 0, 0], DRAG_NAME);
        let target = av_object(e, [0, 0, 0], TARGET_NAME);
        let this = e.mem.alloc(0x40);
        e.mem.set_u32(this + FIELD_OBJECT, field);
        e.mem.set_u32(this + TARGET, target);
        e.mem.set_u32(this + MAGNITUDE, case.word(1));
        e.mem.set_u32(this + 0x2c, case.word(2));
        let data = particle_data(e, case.word(4), case.word(5));
        vec![this, case.word(0), data]
    })
    .run()
    .assert_same();
}

#[test]
fn is_equal() {
    // The base's answer, the two use direction flags, and the directions' comparison's answer.
    Diff::new(entry!(
        0x00c2_cae0,
        drag_field_modifier::is_equal(Ptr<_>, Ptr<_>) -> bool
    ))
    .all_words()
    .inputs(&[
        Input::Of(&[1, 0]),
        Input::Of(&[1, 0, 2]),
        Input::Of(&[1, 0, 2]),
        Input::Of(&[0, 1]),
    ])
    .setup(|e, case| {
        common_world(e, false);
        let base = case.word(0);
        e.register_double(FIELD_MODIFIER_IS_EQUAL, move |_, _| base.into_ret());
        let directions = case.word(3);
        e.register_double(POINT_UNEQUAL, move |_, _| directions.into_ret());
        let this = e.mem.alloc(0x40);
        let other = e.mem.alloc(0x40);
        e.mem.set_u8(this + USE_DIRECTION, case.word(1) as u8);
        e.mem.set_u8(other + USE_DIRECTION, case.word(2) as u8);
        e.mem.set_u32(this + DIRECTION, 0x3f80_0000);
        e.mem.set_u32(other + DIRECTION, 0x3f80_0000);
        vec![this, other]
    })
    .run()
    .assert_same();
}

#[test]
fn update() {
    // The time, the magnitude, the attenuation, the use direction flag (0, 1 and 2), the direction's
    // x (or the whole direction zero), the distance limit's flag and maximum, the particle count and
    // the pattern, and whether there is a field object and where it is. The plain case has a
    // direction, an attenuation, a distance limit and three particles.
    Diff::new(entry!(
        0x00c2_cb20,
        drag_field_modifier::update(Ptr<_>, f32, Ptr<_>)
    ))
    .all_words()
    .inputs(&[
        Input::Of(TIMES),
        Input::Of(&[
            0x3f00_0000,
            0,
            0x7fc0_0000,
            0x7f80_0001,
            0x3f80_0000,
            0x4000_0000,
        ]),
        Input::Of(&[0x3f80_0000, 0, 0x7fc0_0000, 0x7f80_0001, 0x3f00_0000]),
        Input::Of(&[1, 0, 2]),
        Input::Of(&[0x3f80_0000, 0, 0x7fc0_0000, 0x7f80_0001]),
        Input::Of(&[1, 0]),
        Input::Of(&[0x4080_0000, 0, 0x7fc0_0000, 0x7f80_0000]),
        Input::Of(&[3, 0, 1, 6]),
        Input::Of(&[1, 0]),
        Input::Of(&[0, 0x3f80_0000, 0x7fc0_0000, 0x7f80_0000]),
        Input::Of(&[0, 3, 5]),
        Input::Of(&[0, 1]),
    ])
    .setup(|e, case| {
        common_world(e, false);
        let field = if case.word(8) != 0 {
            av_object(e, [case.word(9), 0, 0], DRAG_NAME)
        } else {
            0
        };
        let target = av_object(e, [0, 0, 0], TARGET_NAME);
        let this = e.mem.alloc(0x40);
        e.mem.set_u32(this + FIELD_OBJECT, field);
        e.mem.set_u32(this + TARGET, target);
        e.mem.set_u32(this + MAGNITUDE, case.word(1));
        e.mem.set_u32(this + ATTENUATION, case.word(2));
        e.mem.set_u8(this + USE_MAX_DISTANCE, case.word(5) as u8);
        e.mem.set_u32(this + MAX_DISTANCE, case.word(6));
        e.mem.set_u8(this + USE_DIRECTION, case.word(3) as u8);
        if case.word(11) == 0 {
            e.mem.set_u32(this + DIRECTION, case.word(4));
            e.mem.set_u32(this + DIRECTION + 4, 0x3f00_0000);
            e.mem.set_u32(this + DIRECTION + 8, 0);
        }
        let data = particle_data(e, case.word(7), case.word(10));
        vec![this, case.word(0), data]
    })
    .run()
    .assert_same();
}

#[test]
fn load_binary() {
    // The flag word the stream hands out: its low byte is the flag (0, 1 and 2, and a word whose low
    // byte is 0).
    Diff::new(entry!(
        0x00c2_ce10,
        drag_field_modifier::load_binary(Ptr<_>, Ptr<_>)
    ))
    .all_words()
    .inputs(&[Input::Of(&[1, 0, 2, 0x0000_0100])])
    .setup(|e, case| {
        common_world(e, false);
        let this = e.mem.alloc(0x40);
        let stream = stream(e, vec![case.word(0)]);
        vec![this, stream]
    })
    .run()
    .assert_same();
}

#[test]
fn save_binary() {
    Diff::new(entry!(
        0x00c2_ce70,
        drag_field_modifier::save_binary(Ptr<_>, Ptr<_>)
    ))
    .all_words()
    .inputs(&[
        Input::Of(&[1, 0, 2]),
        Input::Of(&[0x3f80_0000, 0x7fc0_0000, 0]),
    ])
    .setup(|e, case| {
        common_world(e, false);
        let this = e.mem.alloc(0x40);
        e.mem.set_u8(this + USE_DIRECTION, case.word(0) as u8);
        e.mem.set_u32(this + DIRECTION, case.word(1));
        let stream = stream(e, Vec::new());
        vec![this, stream]
    })
    .run()
    .assert_same();
}

#[test]
fn get_viewer_strings() {
    // The use direction flag (0, 1 and 2: the formatter gets the flag word whole), and the array's
    // capacity and size (grown when full).
    Diff::new(entry!(
        0x00c2_cec0,
        drag_field_modifier::get_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .all_words()
    .goes_by_address(&[HEADING, OF_BOOL, STRINGS_SET_AT])
    .inputs(&[
        Input::Of(&[1, 0, 2]),
        Input::Of(&[4, 1]),
        Input::Of(&[1, 4]),
    ])
    .setup(|e, case| {
        common_world(e, false);
        let this = e.mem.alloc(0x40);
        e.mem.set_u8(this + USE_DIRECTION, case.word(0) as u8);
        let strings = strings(e, case.word(1), case.word(2));
        vec![this, strings]
    })
    .run()
    .assert_same();
}
