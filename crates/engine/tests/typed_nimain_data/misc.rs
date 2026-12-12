//! The differential tests of the unnamed `NiMain` helpers (`engine_typed::nimain_data::misc`)
//! against their translations in `engine-gamebryo`'s `units/nimain/run_*.rs`.
//!
//! The world: the exe pages these functions read or write (the renderer global and the shutdown
//! step's two pointers, at `011f4xxx`) mapped, and doubles for every callee outside the family:
//! the allocators, the base constructors and copies, the critical section import, and the virtual
//! slots and stream functions, which log their words as calls. The CRT's `ci_sqrt` and the scene
//! family's `NiAVObject` constructor are typed elsewhere: the square roots go by address to a stand-in
//! (`f64::sqrt`) on every run, the constructor is a double.

use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::nimain_data::misc;

const ALLOCATE_BLOCK: u32 = 0x00aa_1070;
const SQUARE_ROOT: u32 = 0x00ec_6040;
const OPERATOR_NEW: u32 = 0x00aa_13e0;
const AV_OBJECT_CONSTRUCT: u32 = 0x00a5_aa20;
const OBJECT_CONSTRUCT: u32 = 0x00a5_d3a0;
const INITIALIZE_CRITICAL_SECTION: u32 = 0x00fd_f054;
const GEOMETRY_COPY_MEMBERS: u32 = 0x00a5_ac90;
const RENDERER_INSTANCE: u32 = 0x011f_4748;
const SHUTDOWN_OBJECTS: [u32; 2] = [0x011f_4784, 0x011f_4788];

/// Stand-ins: a vtable's slots (from here, one word apart), the stream's read and write functions.
const SLOT_FUNCTION: u32 = 0x7100_0000;
const READ: u32 = 0x7200_0008;
const WRITE: u32 = 0x7300_0004;

fn ret(eax: u32) -> Ret {
    Ret {
        eax,
        ..Ret::default()
    }
}

/// A vtable of 0x100 slots, each its own stand-in (so a call through the wrong slot shows).
fn vtable(e: &mut Engine) -> u32 {
    let table = e.mem.alloc(0x400);
    for slot in 0..0x100 {
        e.register(SLOT_FUNCTION + 4 * slot, |_, _| Ret::default());
        e.mem.set_u32(table + 4 * slot, SLOT_FUNCTION + 4 * slot);
    }
    table
}

/// An object of 0x100 bytes with `table` as its vtable, the other words from `seed`.
fn object(e: &mut Engine, table: u32, seed: u32) -> u32 {
    let object = e.mem.alloc(0x100);
    for i in 1..0x40 {
        e.mem
            .set_u32(object + 4 * i, i.wrapping_mul(0x9e37_79b9) ^ seed);
    }
    e.mem.set_u32(object, table);
    object
}

#[test]
fn square_root_tables() {
    Diff::new(entry!(0x00a5_9b50, misc::square_root_tables() -> Ptr<_>))
        .goes_by_address(&[SQUARE_ROOT])
        .inputs(&[Input::Of(&[0])])
        .setup(|e, _| {
            e.register(ALLOCATE_BLOCK, |e, a| ret(e.mem.alloc(a[0])));
            e.register(SQUARE_ROOT, |_, a| Ret {
                st0: f64::from_bits(u64::from(a[0]) | u64::from(a[1]) << 32).sqrt(),
                ..Ret::default()
            });
            vec![]
        })
        .run()
        .assert_same();
}

#[test]
fn pass_to_child() {
    // The argument; whether the child at +0x18 is there.
    Diff::new(entry!(0x00a5_9c90, misc::pass_to_child(Ptr<_>, u32)))
        .inputs(&[Input::Of(&[0, 7, 0xffff_ffff]), Input::Of(&[0, 1])])
        .setup(|e, case| {
            let table = vtable(e);
            let this = object(e, table, 1);
            let child = if case.word(1) == 1 {
                object(e, table, 2)
            } else {
                0
            };
            e.mem.set_u32(this + 0x18, child);
            vec![this, case.word(0)]
        })
        .run()
        .assert_same();
}

#[test]
fn node_create() {
    // Whether `operator new` gives a block.
    Diff::new(entry!(0x00a5_f030, misc::node_create() -> u32))
        .goes_by_address(&[OPERATOR_NEW, AV_OBJECT_CONSTRUCT])
        .inputs(&[Input::Of(&[0, 1])])
        .setup(|e, case| {
            if case.word(0) == 1 {
                e.register(OPERATOR_NEW, |e, a| {
                    let block = e.mem.alloc(a[0]);
                    for i in 0..a[0] / 4 {
                        e.mem.set_u32(block + 4 * i, 0x5a5a_5a5a ^ i);
                    }
                    ret(block)
                });
            } else {
                e.register(OPERATOR_NEW, |_, _| ret(0));
            }
            e.register(AV_OBJECT_CONSTRUCT, |e, a| {
                e.mem.set_u32(a[0] + 4, 0x1234);
                ret(a[0])
            });
            vec![]
        })
        .run()
        .assert_same();
}

#[test]
fn clear_renderer() {
    Diff::new(entry!(0x00a6_2ae0, misc::clear_renderer()))
        .inputs(&[Input::Of(&[0, 0x0400_1000])])
        .setup(|e, case| {
            e.map(0x011f_4000, 0x1000);
            e.mem.set_u32(RENDERER_INSTANCE, case.word(0));
            e.mem.set_u32(RENDERER_INSTANCE + 4, 0x7777_7777);
            vec![]
        })
        .run()
        .assert_same();
}

#[test]
fn renderer_new() {
    Diff::new(entry!(0x00a6_2af0, misc::renderer_new(Ptr<_>) -> Ptr<_>))
        .inputs(&[Input::Of(&[0, 0x5a5a_5a5a])])
        .setup(|e, case| {
            e.map(0x011f_4000, 0x1000);
            e.register(OBJECT_CONSTRUCT, |e, a| {
                e.mem.set_u32(a[0] + 4, 1);
                Ret::default()
            });
            e.register(INITIALIZE_CRITICAL_SECTION, |e, a| {
                e.mem.set_u32(a[0], 0xc5c5_c5c5);
                Ret::default()
            });
            let this = e.mem.alloc(0x220);
            for i in 0..0x220 / 4 {
                e.mem
                    .set_u32(this + 4 * i, i.wrapping_mul(0x0101_0101) ^ case.word(0));
            }
            vec![this]
        })
        .run()
        .assert_same();
}

#[test]
fn delete_shutdown_objects() {
    // Whether each of the two objects is there.
    Diff::new(entry!(0x00a6_32b0, misc::delete_shutdown_objects()))
        .inputs(&[Input::Of(&[0, 1]), Input::Of(&[0, 1])])
        .setup(|e, case| {
            e.map(0x011f_4000, 0x1000);
            let table = vtable(e);
            for (i, slot) in SHUTDOWN_OBJECTS.into_iter().enumerate() {
                let present = case.word(i) == 1;
                let value = if present {
                    object(e, table, i as u32)
                } else {
                    0
                };
                e.mem.set_u32(slot, value);
            }
            vec![]
        })
        .run()
        .assert_same();
}

/// A stream whose input (+0x24C) reads `fill` into each component and answers `done`, and whose
/// output (+0x250) answers `done`; both check the component size word.
fn stream(e: &mut Engine, done: u32) -> u32 {
    e.register_double(READ, move |e, a| {
        assert_eq!(e.mem.u32(a[3]), 4);
        e.mem.set_u32(a[1], 0x0bad_0000 | a[2]);
        ret(done)
    });
    e.register_double(WRITE, move |e, a| {
        assert_eq!(e.mem.u32(a[3]), 4);
        ret(done)
    });
    let input = e.mem.alloc(0x10);
    e.mem.set_u32(input + 4, 0x100);
    e.mem.set_u32(input + 8, READ);
    let output = e.mem.alloc(0x10);
    e.mem.set_u32(output + 4, 0x200);
    e.mem.set_u32(output + 0xc, WRITE);
    let stream = e.mem.alloc(0x260);
    e.mem.set_u32(stream + 0x24c, input);
    e.mem.set_u32(stream + 0x250, output);
    stream
}

#[test]
fn load_point() {
    // The read's byte count.
    Diff::new(entry!(0x00a6_8c80, misc::load_point(Ptr<_>, u32)))
        .inputs(&[Input::Of(&[0, 4, 3])])
        .setup(|e, case| {
            let stream = stream(e, case.word(0));
            let this = e.mem.alloc(0x10);
            e.mem.set_u32(this, 0x1111_1111);
            e.mem.set_u32(this + 4, 0x2222_2222);
            e.mem.set_u32(this + 8, 0x3333_3333);
            vec![this, stream]
        })
        .run()
        .assert_same();
}

#[test]
fn save_point() {
    // The write's byte count.
    Diff::new(entry!(0x00a6_8ce0, misc::save_point(Ptr<_>, u32)))
        .inputs(&[Input::Of(&[0, 4, 3])])
        .setup(|e, case| {
            let stream = stream(e, case.word(0));
            let this = e.mem.alloc(0x10);
            e.mem.set_u32(this, 0x1111_1111);
            e.mem.set_u32(this + 4, 0x2222_2222);
            vec![this, stream]
        })
        .run()
        .assert_same();
}

#[test]
fn copy_members() {
    // JIP: not installed; installed and its seam answers; installed and it does not. The source
    // object's seed.
    Diff::new(entry!(0x00a6_8d40, misc::copy_members(Ptr<_>, u32, u32)))
        .inputs(&[Input::Of(&[0, 1, 2]), Input::Of(&[1, 0x5a5a_5a5a])])
        .setup(|e, case| {
            e.register(GEOMETRY_COPY_MEMBERS, |e, a| {
                e.mem.set_u32(a[1] + 0x10, a[2]);
                Ret::default()
            });
            match case.word(0) {
                1 => {
                    e.set_jip_patches(engine_core::extend::jip_patches::INSTALLED);
                    e.on_site_for_test(0x00a6_8d6b, |_, _| Some(0));
                }
                2 => {
                    e.set_jip_patches(engine_core::extend::jip_patches::INSTALLED);
                    e.on_site_for_test(0x00a6_8d6b, |_, _| None);
                }
                _ => {}
            }
            let this = object(e, 0x0101_0101, case.word(1));
            let clone = object(e, 0x0202_0202, !case.word(1));
            vec![this, clone, 0x0600_0000]
        })
        .run()
        .assert_same();
}

/// Floats around the clamp: 1.0 and its neighbours, 2.0, 0.5, -2.0, both infinities, a quiet
/// and a signalling NaN, -0.0.
const FLOATS: &[u32] = &[
    0x3f80_0000,
    0x3f80_0001,
    0x3f7f_ffff,
    0x4000_0000,
    0x3f00_0000,
    0xc000_0000,
    0x7f80_0000,
    0xff80_0000,
    0x7fc0_0000,
    0x7f80_0001,
    0x8000_0000,
];

#[test]
fn clamp_to_one() {
    Diff::new(entry!(0x00a6_9690, misc::clamp_to_one(Ptr<_>)))
        .inputs(&[Input::Of(FLOATS), Input::Of(FLOATS), Input::Of(FLOATS)])
        .setup(|e, case| {
            let this = e.mem.alloc(0x10);
            for i in 0..3 {
                e.mem.set_u32(this + 4 * i as u32, case.word(i));
            }
            e.mem.set_u32(this + 0xc, 0x3f80_0001);
            vec![this]
        })
        .run()
        .assert_same();
}
