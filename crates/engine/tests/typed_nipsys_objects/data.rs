//! The differential tests of `NiPSysData` (`engine_typed::nipsys_objects::data`) against its
//! translation in `engine-gamebryo`'s `units/niparticle/nipsysdata.rs`.
//!
//! The world: a particle system data object of 0x7c bytes whose optional arrays the case's mask
//! names (each a block of words with a float pattern or an index pattern, the floats including a
//! quiet and a signalling NaN, an infinity and a denormal); the memory manager's allocate and free,
//! the array allocate and free, `_memcpy` and `_memset` (copying and filling for real, so the
//! destination's contents compare), the vector constructor, the particle info's constructor, `IsEqual`
//! and `LoadBinary`, `ToAngleAxis`, the `NiParticlesData` base's functions, `NiObject`'s member
//! copy and the array setters, and the jumps of the streaming and linking as doubles; the geometry
//! data's replacement (`geometry`, by address), the allocator and the sized release (`crt`), the
//! viewer string formatters (`nimain_data`) and the string array's store (`process`) by address.

use engine_core::prelude::*;
use engine_core::typed::diff::{Diff, Input};
use engine_typed::nipsys_objects::{data, NIPSYS_OBJECTS};

const ALLOCATE_CRT: u32 = 0x00aa_13e0;
const FREE_SIZED: u32 = 0x00aa_1460;
const HEADING: u32 = 0x00a7_d330;
const OF_UNSIGNED_SHORT: u32 = 0x00a7_d490;
const OF_POINTER: u32 = 0x00a7_d5a0;
const STRINGS_SET_SIZE: u32 = 0x0096_ad30;
const STRINGS_SET_AT: u32 = 0x0096_ae90;
const GEOMETRY_REPLACE: u32 = 0x00a6_70c0;

const MM_ALLOCATE: u32 = 0x00aa_3e40;
const MM_DEALLOCATE: u32 = 0x00aa_4060;
const ARRAY_ALLOCATE: u32 = 0x00aa_1070;
const ARRAY_FREE: u32 = 0x00aa_10f0;
const MEMCPY: u32 = 0x00ec_44d0;
const MEMSET: u32 = 0x00ec_61c0;
const VECTOR_CONSTRUCTOR: u32 = 0x0040_1050;
const PARTICLE_INFO_CONSTRUCTOR: u32 = 0x00c3_1e50;
const PARTICLE_INFO_IS_EQUAL: u32 = 0x00c3_1e90;
const PARTICLE_INFO_LOAD_BINARY: u32 = 0x00c3_1f10;
const QUATERNION_TO_ANGLE_AXIS: u32 = 0x00a6_de50;
const PARTICLES_DATA_CONSTRUCTOR: u32 = 0x00a9_63f0;
const PARTICLES_DATA_DESTRUCTOR: u32 = 0x00a9_6800;
const PARTICLES_DATA_IS_EQUAL: u32 = 0x00a9_6a30;
const PARTICLES_DATA_SAVE_BINARY: u32 = 0x00a9_7290;
const PARTICLES_DATA_LOAD_BINARY: u32 = 0x00a9_6cf0;
const PARTICLES_DATA_GET_VIEWER_STRINGS: u32 = 0x00a9_7420;
const NI_OBJECT_COPY_MEMBERS: u32 = 0x00a5_d450;
const SET_SIZES: u32 = 0x00a9_6460;
const SET_RADII: u32 = 0x00a9_6440;
const SET_ROTATION_ANGLES: u32 = 0x00a9_6480;
const SET_TEXTURE_INDICES: u32 = 0x00a9_64a0;
const JUMP_REGISTER: u32 = 0x00a8_a9b0;
const JUMP_LINK: u32 = 0x00a8_a9a0;
const INTERLOCKED_INCREMENT: u32 = 0x00fd_f1c0;
const INTERLOCKED_DECREMENT: u32 = 0x00fd_f1c4;

/// The stream's read and write functions.
const READ: u32 = 0x7200_0008;
const WRITE: u32 = 0x7300_000c;

/// The callees in other families these functions reach with `typed_call!`.
const BY_ADDRESS: &[u32] = &[
    ALLOCATE_CRT,
    FREE_SIZED,
    HEADING,
    OF_UNSIGNED_SHORT,
    OF_POINTER,
    STRINGS_SET_AT,
    GEOMETRY_REPLACE,
];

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

/// The optional arrays of a data object: the normals, the colours, the rotations, the rotation
/// angles, the rotation axes, the texture indices, the sub-texture offsets, the particle info and
/// the rotation speeds.
const NORMALS: u32 = 1 << 0;
const COLORS: u32 = 1 << 1;
const ROTATIONS: u32 = 1 << 2;
const ANGLES: u32 = 1 << 3;
const AXES: u32 = 1 << 4;
const TEXTURE: u32 = 1 << 5;
const SUB_TEXTURE: u32 = 1 << 6;
const INFO: u32 = 1 << 7;
const SPEEDS: u32 = 1 << 8;

/// The doubles every case has: the allocations, the arrays, the copies, the `NiParticlesData`
/// base's functions, the streaming and linking jumps; `ALLOCATE_CRT`'s answer is 0 when `fail`.
fn world(e: &mut Engine, fail: bool) {
    e.map(0x0120_2000, 0x1000);
    e.mem.set_u32(0x0120_2558, 0x6100_0003);
    e.map(0x0109_b000, 0x1000);
    e.register(MM_ALLOCATE, |e, a| {
        let block = e.mem.alloc(a[1].max(4));
        block.into_ret()
    });
    e.register(ARRAY_ALLOCATE, |e, a| {
        let block = e.mem.alloc(a[0].max(4));
        block.into_ret()
    });
    for double in [
        MM_DEALLOCATE,
        ARRAY_FREE,
        SET_SIZES,
        SET_RADII,
        SET_ROTATION_ANGLES,
        SET_TEXTURE_INDICES,
        PARTICLES_DATA_CONSTRUCTOR,
        PARTICLES_DATA_DESTRUCTOR,
        PARTICLES_DATA_SAVE_BINARY,
        PARTICLES_DATA_LOAD_BINARY,
        PARTICLES_DATA_GET_VIEWER_STRINGS,
        NI_OBJECT_COPY_MEMBERS,
        PARTICLE_INFO_LOAD_BINARY,
        STRINGS_SET_SIZE,
        FREE_SIZED,
        INTERLOCKED_INCREMENT,
    ] {
        e.register(double, |_, _| Ret::default());
    }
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
    e.register(MEMCPY, |e, a| {
        let bytes = e.mem.bytes(a[1], a[2]);
        e.mem.write(a[0], &bytes);
        a[0].into_ret()
    });
    e.register(MEMSET, |e, a| {
        let bytes = vec![a[1] as u8; a[2] as usize];
        e.mem.write(a[0], &bytes);
        a[0].into_ret()
    });
    e.register(VECTOR_CONSTRUCTOR, |e, a| {
        for i in 0..a[2] {
            e.mem.set_u32(a[0] + i * a[1], 0xdead_0000 | i);
        }
        Ret::default()
    });
    e.register(PARTICLE_INFO_CONSTRUCTOR, |e, a| {
        e.mem.set_u32(a[0], 0xc0de_0000 ^ a[0]);
        Ret::default()
    });
    e.register(PARTICLE_INFO_IS_EQUAL, |e, a| {
        u32::from(e.mem.u32(a[0]) == e.mem.u32(a[1])).into_ret()
    });
    e.register(QUATERNION_TO_ANGLE_AXIS, |e, a| {
        let quaternion = e.mem.u32(a[0]);
        e.mem.set_u32(a[1], quaternion ^ 0x1111_0000);
        e.mem.set_u32(a[2], quaternion.rotate_left(5));
        e.mem.set_u32(a[2] + 4, quaternion.rotate_left(9));
        Ret::default()
    });
    e.register(JUMP_REGISTER, |_, a| (a[0] ^ a[1]).into_ret());
    e.register(JUMP_LINK, |_, _| Ret::default());
    e.register(HEADING, |_, a| (a[0] ^ 0x5a00_0000).into_ret());
    e.register(OF_UNSIGNED_SHORT, |_, a| {
        (a[0] ^ a[1].rotate_left(9)).into_ret()
    });
    e.register(OF_POINTER, |_, a| (a[0] ^ a[1].rotate_left(11)).into_ret());
    e.register(GEOMETRY_REPLACE, |e, a| {
        e.mem.set_u32(a[0] + 0x20, a[2]);
        e.mem.set_u32(a[0] + 0x24, a[3]);
        e.mem.set_u32(a[0] + 0x28, a[4]);
        Ret::default()
    });
    e.register(STRINGS_SET_AT, |e, a| {
        let base = e.mem.u32(a[0] + 4);
        let text = e.mem.u32(a[2]);
        e.mem.set_u32(base + 4 * a[1], text);
        e.mem.set_u16(a[0] + 0xa, a[1] as u16 + 1);
        Ret::default()
    });
}

/// A block of `bytes` bytes of words: a float pattern from `FLOATS` (`floats`) or an index
/// pattern, from `salt`.
fn block(e: &mut Engine, bytes: u32, salt: u32, floats: bool) -> u32 {
    let at = e.mem.alloc(bytes.max(4) + 8);
    for i in 0..bytes / 4 {
        let value = if floats {
            FLOATS[((i + salt) as usize) % FLOATS.len()]
        } else {
            0x1000_0000 + 0x100 * salt + i
        };
        e.mem.set_u32(at + 4 * i, value);
    }
    at
}

/// A particle data object of 0x7c bytes: `vertices` particles of capacity, `active` of them
/// active, and the arrays the mask `mask` names (the vertices, the radii and the sizes always).
fn object(e: &mut Engine, mask: u32, vertices: u32, active: u32) -> u32 {
    let this = e.mem.alloc(0x7c);
    e.mem.set_u32(this, 0x010b_e254);
    e.mem.set_u16(this + 8, vertices as u16);
    e.mem.set_u32(this + 0x10, 0x3f00_0000);
    e.mem.set_u32(this + 0x14, 0x4000_0000);
    e.mem.set_u32(this + 0x18, 0x7fc0_0000);
    e.mem.set_u32(this + 0x1c, 0x7f80_0001);
    let vertex = block(e, vertices * 0xc, 1, false);
    e.mem.set_u32(this + 0x20, vertex);
    if mask & NORMALS != 0 {
        let normals = block(e, vertices * 0xc, 2, false);
        e.mem.set_u32(this + 0x24, normals);
    }
    if mask & COLORS != 0 {
        let colors = block(e, vertices * 0x10, 3, true);
        e.mem.set_u32(this + 0x28, colors);
    }
    let radii = block(e, vertices * 4, 4, true);
    e.mem.set_u32(this + 0x4c, radii);
    e.mem.set_u16(this + 0x50, active as u16);
    let sizes = block(e, vertices * 4, 5, true);
    e.mem.set_u32(this + 0x54, sizes);
    if mask & ROTATIONS != 0 {
        let rotations = block(e, vertices * 0x10, 6, true);
        e.mem.set_u32(this + 0x58, rotations);
    }
    if mask & ANGLES != 0 {
        let angles = block(e, vertices * 4, 7, true);
        e.mem.set_u32(this + 0x5c, angles);
    }
    if mask & AXES != 0 {
        let axes = block(e, vertices * 0xc, 8, false);
        e.mem.set_u32(this + 0x60, axes);
    }
    if mask & TEXTURE != 0 {
        let indices = block(e, vertices, 9, false);
        e.mem.set_u32(this + 0x64, indices);
    }
    if mask & SUB_TEXTURE != 0 {
        let offsets = block(e, 3 * 0x10, 10, true);
        e.mem.set_u32(this + 0x68, offsets);
    }
    e.mem.set_u8(this + 0x6c, 3);
    if mask & INFO != 0 {
        let info = block(e, vertices * 0x1c, 11, false);
        e.mem.set_u32(this + 0x70, info);
    }
    if mask & SPEEDS != 0 {
        let speeds = block(e, vertices * 4, 12, true);
        e.mem.set_u32(this + 0x74, speeds);
    }
    e.mem.set_u16(this + 0x78, 2);
    e.mem.set_u16(this + 0x7a, 1);
    this
}

/// A stream of file version `file_version` and Bethesda stream version `bs_version` whose input
/// hands out `words` (the first first), 4 bytes each.
fn stream(e: &mut Engine, file_version: u32, bs_version: u32, words: Vec<u32>) -> u32 {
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
    e.mem.set_u32(output + 0xc, WRITE);
    e.register_double(WRITE, |_, _| 4u32.into_ret());
    let stream = e.mem.alloc(0x290);
    e.mem.set_u32(stream + 4, bs_version);
    e.mem.set_u32(stream + 0xd8, file_version);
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
fn register_streamables() {
    Diff::new(entry!(
        0x00a7_5f00,
        data::register_streamables(Ptr<_>, Ptr<_>) -> bool
    ))
    .inputs(&[Input::Of(&[0, 1]), Input::Of(&[0x0000_0003, 0x7000_0000])])
    .setup(|e, case| {
        world(e, false);
        let this = object(e, 0, 4, 3);
        vec![this, case.word(1)]
    })
    .run()
    .assert_same();
}

#[test]
fn link_object() {
    Diff::new(entry!(0x00a7_b7d0, data::link_object(Ptr<_>, Ptr<_>)))
        .setup(|e, _| {
            world(e, false);
            let this = object(e, 0, 4, 3);
            vec![this, 0x6600_0000]
        })
        .run()
        .assert_same();
}

#[test]
fn set_active_vertex_count() {
    // The count, at, below, above the capacity of 4.
    Diff::new(entry!(
        0x00a9_67e0,
        data::set_active_vertex_count(Ptr<_>, u16)
    ))
    .inputs(&[Input::Of(&[0, 3, 4, 5, 0xffff])])
    .setup(|e, case| {
        world(e, false);
        let this = object(e, 0, 4, 3);
        vec![this, case.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn replace_rotations() {
    // The old rotations present or not; the new rotations.
    Diff::new(entry!(0x00a9_68a0, data::replace_rotations(Ptr<_>, u32)))
        .inputs(&[Input::Of(&[0, 1]), Input::Of(&[0, 0x6400_0000])])
        .setup(|e, case| {
            world(e, false);
            let mask = if case.word(0) == 1 { ROTATIONS } else { 0 };
            let this = object(e, mask, 4, 3);
            vec![this, case.word(1)]
        })
        .run()
        .assert_same();
}

#[test]
fn replace_rotation_axes() {
    // The old axes present or not; the new axes.
    Diff::new(entry!(
        0x00a9_68c0,
        data::replace_rotation_axes(Ptr<_>, u32)
    ))
    .family(&NIPSYS_OBJECTS)
    .inputs(&[Input::Of(&[0, 1]), Input::Of(&[0, 0x6400_0000])])
    .setup(|e, case| {
        world(e, false);
        let mask = if case.word(0) == 1 { AXES } else { 0 };
        let this = object(e, mask, 4, 3);
        vec![this, case.word(1)]
    })
    .run()
    .assert_same();
}

#[test]
fn replace_sub_texture_offsets() {
    // The offsets' count (cut to 16 above it); the new offsets or none.
    Diff::new(entry!(
        0x00a9_68e0,
        data::replace_sub_texture_offsets(Ptr<_>, u32, u8)
    ))
    .inputs(&[
        Input::Of(&[0, 5, 0x10, 0x11, 0xff]),
        Input::Of(&[0, 0x6400_0000]),
    ])
    .setup(|e, case| {
        world(e, false);
        let this = object(e, SUB_TEXTURE, 4, 3);
        vec![this, case.word(1), case.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn stream_creator() {
    Diff::new(entry!(0x00c2_4da0, data::stream_creator() -> Ptr<_>))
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
fn is_equal() {
    // The base's answer; this one's rotation speeds, the other's; the other's variation: nothing,
    // its added count, base, a particle info, a speed (a number, a NaN, a signalling NaN).
    Diff::new(entry!(0x00c2_4de0, data::is_equal(Ptr<_>, Ptr<_>) -> bool))
        .inputs(&[
            Input::Of(&[0, 1]),
            Input::Of(&[0, SPEEDS]),
            Input::Of(&[0, SPEEDS]),
            Input::Of(&[0, 1, 2, 3, 4, 5, 6, 7]),
        ])
        .setup(|e, case| {
            world(e, false);
            let base = case.word(0);
            e.register_double(PARTICLES_DATA_IS_EQUAL, move |_, _| base.into_ret());
            let this = object(e, case.word(1) | INFO, 4, 3);
            let other = object(e, case.word(2) | INFO, 4, 3);
            match case.word(3) {
                1 => e.mem.set_u16(other + 0x78, 5),
                2 => e.mem.set_u16(other + 0x7a, 5),
                3 => {
                    let info = e.mem.u32(other + 0x70);
                    e.mem.set_u32(info + 0x1c, 0x77);
                }
                4 => {
                    let speeds = e.mem.u32(other + 0x74);
                    if speeds != 0 {
                        e.mem.set_u32(speeds + 4, 0x7fc0_0000);
                    }
                }
                5 => {
                    let speeds = e.mem.u32(other + 0x74);
                    if speeds != 0 {
                        e.mem.set_u32(speeds + 4, 0x7f80_0001);
                    }
                }
                6 => {
                    let speeds = e.mem.u32(other + 0x74);
                    if speeds != 0 {
                        e.mem.set_u32(speeds, 0x3fc0_0000);
                    }
                }
                7 => {
                    let info = e.mem.u32(other + 0x70);
                    e.mem.set_u32(info, 0x5555);
                }
                _ => {}
            }
            vec![this, other]
        })
        .run()
        .assert_same();
}

#[test]
fn destruct() {
    // The particle info and the rotation speeds present or not.
    Diff::new(entry!(0x00c2_4ef0, data::destruct(Ptr<_>)))
        .inputs(&[Input::Of(&[0, INFO]), Input::Of(&[0, SPEEDS])])
        .setup(|e, case| {
            world(e, false);
            let this = object(e, case.word(0) | case.word(1), 4, 3);
            vec![this]
        })
        .run()
        .assert_same();
}

#[test]
fn copy_members() {
    // This one's arrays, a mask of each; the destination's old particle info and speeds.
    Diff::new(entry!(
        0x00c2_4f20,
        data::copy_members(Ptr<_>, Ptr<_>, Ptr<_>)
    ))
    .family(&NIPSYS_OBJECTS)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 0x1ff, 0x0aa, 0x155]), Input::Of(&[0, 0x1ff])])
    .setup(|e, case| {
        world(e, false);
        let this = object(e, case.word(0), 4, 3);
        let dest = object(e, case.word(1), 2, 1);
        vec![this, dest, 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn scalar_deleting_destructor() {
    // The flags: none, the sized release, and a bit above it.
    Diff::new(entry!(
        0x00c2_5280,
        data::scalar_deleting_destructor(Ptr<_>, u32) -> Ptr<_>
    ))
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1, 2]), Input::Of(&[0, INFO | SPEEDS])])
    .setup(|e, case| {
        world(e, false);
        let this = object(e, case.word(1), 4, 3);
        vec![this, case.word(0)]
    })
    .run()
    .assert_same();
}

#[test]
fn create_clone() {
    // The allocation's answer (null is a null clone: the member copy runs into it and stops);
    // this one's arrays.
    Diff::new(entry!(
        0x00c2_52d0,
        data::create_clone(Ptr<_>, Ptr<_>) -> Ptr<_>
    ))
    .family(&NIPSYS_OBJECTS)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[0, 1]), Input::Of(&[0, 0x1ff, 0x155])])
    .expect_stops(|case| case.word(0) == 0)
    .setup(|e, case| {
        world(e, case.word(0) == 0);
        let this = object(e, case.word(1), 4, 3);
        vec![this, 0x6600_0000]
    })
    .run()
    .assert_same();
}

#[test]
fn load_binary() {
    // The file version (before 10.3.0.5 the quaternions; from 20.0.0.2 the speeds' byte); the
    // Bethesda stream version (below 19 the particle info and the added counts); the speeds' byte;
    // this one's arrays.
    Diff::new(entry!(0x00c2_5340, data::load_binary(Ptr<_>, Ptr<_>)))
        .family(&NIPSYS_OBJECTS)
        .goes_by_address(BY_ADDRESS)
        .inputs(&[
            Input::Of(&[0x0a03_0004, 0x0a03_0005, 0x1400_0002, 0x1400_0001]),
            Input::Of(&[0x4, 0x13]),
            Input::Of(&[0, 1]),
            Input::Of(&[0, ROTATIONS, ROTATIONS | ANGLES]),
        ])
        .setup(|e, case| {
            world(e, false);
            let this = object(e, case.word(3) | INFO, 3, 2);
            let stream = stream(
                e,
                case.word(0),
                case.word(1),
                vec![case.word(2), 7, 9, 11, 13, 15],
            );
            vec![this, stream]
        })
        .run()
        .assert_same();
}

#[test]
fn save_binary() {
    // The speeds present or not; the stream's file version.
    Diff::new(entry!(0x00c2_5560, data::save_binary(Ptr<_>, Ptr<_>)))
        .goes_by_address(BY_ADDRESS)
        .inputs(&[
            Input::Of(&[0, SPEEDS]),
            Input::Of(&[0x1400_0002, 0x0a01_0068]),
        ])
        .setup(|e, case| {
            world(e, false);
            let this = object(e, case.word(0) | INFO, 4, 3);
            let stream = stream(e, case.word(1), 0x13, Vec::new());
            vec![this, stream]
        })
        .run()
        .assert_same();
}

#[test]
fn get_viewer_strings() {
    // The array's capacity and size (grown when full).
    Diff::new(entry!(
        0x00c2_55b0,
        data::get_viewer_strings(Ptr<_>, Ptr<_>)
    ))
    .family(&NIPSYS_OBJECTS)
    .goes_by_address(BY_ADDRESS)
    .inputs(&[Input::Of(&[4, 1]), Input::Of(&[1, 1, 8])])
    .setup(|e, case| {
        world(e, false);
        let this = object(e, INFO | SPEEDS, 4, 3);
        let strings = strings(e, case.word(0), case.word(1));
        vec![this, strings]
    })
    .run()
    .assert_same();
}
