// SPDX-License-Identifier: GPL-3.0-only
//! `NiPSysData` (Xbox PDB source unit `nipsysdata`): the particle system's data (0x7c bytes): the
//! jump targets of its streaming and linking, the active count, the array replacements, the
//! stream factory, the comparison, the member copy (`CreateClone`'s), the deleting destructor,
//! binary load and save and viewer strings. The `NiParticlesData` base's functions and the array
//! helpers go by address; the allocator and the sized release (`crt`), the viewer string
//! formatters (`nimain_data`), the geometry data's replacement (`geometry`), the string array's
//! store (`process`) and this family's own array setters through `typed_call!`.
//!
//! Each is typed from its translation in `engine-gamebryo`'s `units/niparticle`. The member copy's
//! radius goes through the x87 (`FLD`/`FSTP`), so it is quieted; the other floats move by `MOV`.

use super::{add_class_name, psys_allocate, psys_free_sized, viewer_pointer, viewer_u16, FAMILY};
use crate::geometry;
use crate::nimain_data::{transfer_bytes, READ, WRITE};
use engine_core::ptr::Ptr;
use engine_core::x87::x87_quiet_bits;
use engine_core::{args, typed_call, Engine};

/// The class's `NiRTTI` record (its name pointer is the first word), the vtable its constructors
/// store and its size.
const RTTI: u32 = 0x0120_2558;
const VTABLE: u32 = 0x010b_e254;
const SIZE: u32 = 0x7c;
/// The `NiGeometryData` fields (Xbox PDB): the capacity (`m_usVertices`, +0x8), the bound's centre
/// and radius (+0x10..+0x1c), the vertices (+0x20), normals (+0x24) and colours (+0x28).
const VERTICES: u32 = 0x8;
const BOUND: u32 = 0x10;
const BOUND_CENTER_Y: u32 = 0x14;
const BOUND_CENTER_Z: u32 = 0x18;
const BOUND_RADIUS: u32 = 0x1c;
const VERTEX: u32 = 0x20;
const NORMAL: u32 = 0x24;
const COLOR: u32 = 0x28;
/// The `NiParticlesData` fields (Xbox PDB): the active count (+0x50), the sizes (+0x54), the
/// rotations (+0x58), the rotation angles (+0x5C), the rotation axes (+0x60), the texture indices
/// (+0x64), the sub-texture offsets (+0x68) and their count (+0x6C, a byte).
const RADII: u32 = 0x4c;
const ACTIVE: u32 = 0x50;
const SIZES: u32 = 0x54;
const ROTATIONS: u32 = 0x58;
const ROTATION_ANGLES: u32 = 0x5c;
const ROTATION_AXES: u32 = 0x60;
const TEXTURE_INDICES: u32 = 0x64;
const SUB_TEXTURE_OFFSETS: u32 = 0x68;
const SUB_TEXTURE_COUNT: u32 = 0x6c;
/// The `NiPSysData` fields: the particle info (+0x70, 0x1c bytes each), the rotation speeds
/// (+0x74), the added particle count (+0x78) and its base (+0x7A).
const PARTICLE_INFO: u32 = 0x70;
const ROTATION_SPEEDS: u32 = 0x74;
const ADDED: u32 = 0x78;
const ADDED_BASE: u32 = 0x7a;
/// `NiPSysData`'s particle info element size.
const PARTICLE_INFO_SIZE: u32 = 0x1c;

/// The memory manager (`011f6238`, `thiscall`): `Allocate` (`00aa3e40`) and `Deallocate`
/// (`00aa4060`), one word.
const MEMORY_MANAGER: u32 = 0x011f_6238;
const ALLOCATE: u32 = 0x00aa_3e40;
const DEALLOCATE: u32 = 0x00aa_4060;
/// `00aa1070` / `00aa10f0` (unnamed, `cdecl`, one word): the array allocation and free.
const ARRAY_ALLOCATE: u32 = 0x00aa_1070;
const ARRAY_FREE: u32 = 0x00aa_10f0;
/// `_memcpy` (`00ec44d0`) and `_memset` (`00ec61c0`), `cdecl`.
const MEMCPY: u32 = 0x00ec_44d0;
const MEMSET: u32 = 0x00ec_61c0;
/// `00401050` (`stdcall`): the vector constructor iterator `(array, element size, count,
/// constructor)`; `004a7800` the `NiColorA` element constructor it is handed.
const VECTOR_CONSTRUCTOR: u32 = 0x0040_1050;
const COLOR_CONSTRUCTOR: u32 = 0x004a_7800;
/// `NiParticleInfo`'s constructor (`00c31e50`), its `IsEqual` (`00c31e90`) and `LoadBinary`
/// (`00c31f10`), all `thiscall`.
const PARTICLE_INFO_CONSTRUCTOR: u32 = 0x00c3_1e50;
const PARTICLE_INFO_IS_EQUAL: u32 = 0x00c3_1e90;
const PARTICLE_INFO_LOAD_BINARY: u32 = 0x00c3_1f10;
/// `NiParticlesData`'s constructor (`00a963f0`), destructor body (`00a96800`), `IsEqual`
/// (`00a96a30`), `SaveBinary` (`00a97290`), `LoadBinary` (`00a96cf0`) and `GetViewerStrings`
/// (`00a97420`), all `thiscall`; the `RemoveParticle` of its own is not here.
const PARTICLES_DATA_CONSTRUCTOR: u32 = 0x00a9_63f0;
const PARTICLES_DATA_DESTRUCTOR: u32 = 0x00a9_6800;
const PARTICLES_DATA_IS_EQUAL: u32 = 0x00a9_6a30;
const PARTICLES_DATA_SAVE_BINARY: u32 = 0x00a9_7290;
const PARTICLES_DATA_LOAD_BINARY: u32 = 0x00a9_6cf0;
const PARTICLES_DATA_GET_VIEWER_STRINGS: u32 = 0x00a9_7420;
/// `NiObject::CopyMembers` (`00a5d450`, `(dest, process)`).
const NI_OBJECT_COPY_MEMBERS: u32 = 0x00a5_d450;
/// The `NiParticlesData` array setters (`thiscall`, one word; each frees the old array): sizes
/// (`00a96460`), radii (`00a96440`), rotation angles (`00a96480`), texture indices (`00a964a0`).
const SET_SIZES: u32 = 0x00a9_6460;
const SET_RADII: u32 = 0x00a9_6440;
const SET_ROTATION_ANGLES: u32 = 0x00a9_6480;
const SET_TEXTURE_INDICES: u32 = 0x00a9_64a0;
/// `NiQuaternion::ToAngleAxis` (`00a6de50`, `thiscall` on the quaternion).
const QUATERNION_TO_ANGLE_AXIS: u32 = 0x00a6_de50;
/// The jump targets of `RegisterStreamables` (`00a8a9b0`) and `LinkObject` (`00a8a9a0`).
const JUMP_TARGET_REGISTER: u32 = 0x00a8_a9b0;
const JUMP_TARGET_LINK: u32 = 0x00a8_a9a0;
/// The stream's `NiStream` version (+4) and the file version (+0xD8).
const STREAM_BS_VERSION: u32 = 0x4;
const STREAM_FILE_VERSION: u32 = 0xd8;
/// From Bethesda stream version 19 the particle info, rotation speeds and added counts are not
/// stored; file versions before 10.3.0.5 keep quaternion rotations; from 20.0.0.2 the rotation
/// speeds follow.
const BS_VERSION_NO_PARTICLE_INFO: u32 = 0x13;
const VERSION_ANGLE_AXIS: u32 = 0x0a03_0005;
const VERSION_ROTATION_SPEEDS: u32 = 0x1400_0002;
/// The labels "m_pkParticleInfo" (`010be340`), "m_pfRotationSpeeds" (`010be32c`),
/// "NumAddedParticles" (`010be318`) and "AddedParticlesBase" (`010be304`).
const LABEL_PARTICLE_INFO: u32 = 0x010b_e340;
const LABEL_ROTATION_SPEEDS: u32 = 0x010b_e32c;
const LABEL_NUM_ADDED: u32 = 0x010b_e318;
const LABEL_ADDED_BASE: u32 = 0x010b_e304;
/// The most sub-texture offsets a `NiPSysData` keeps.
const MAX_SUB_TEXTURE_OFFSETS: u8 = 0x10;

/// The word at `offset` of `object`.
fn word(e: &Engine, object: Ptr, offset: u32) -> u32 {
    e.mem.u32(object.addr().wrapping_add(offset))
}

/// `MemoryManager::Allocate` of `count * size` bytes (all ones when the product overflows).
fn memory_allocate(e: &mut Engine, count: u32, size: u32) -> u32 {
    let bytes = count.saturating_mul(size);
    e.call(ALLOCATE, &args![MEMORY_MANAGER, bytes]).u32()
}

/// `MemoryManager::Deallocate` of the block `block`.
fn memory_free(e: &mut Engine, block: u32) {
    e.call(DEALLOCATE, &args![MEMORY_MANAGER, block]);
}

/// `_memcpy` of `size` bytes from `source` to `dest`.
fn memcpy(e: &mut Engine, dest: u32, source: u32, size: u32) {
    e.call(MEMCPY, &args![dest, source, size]);
}

// Typed from 00a75f00
/// `NiPSysData::RegisterStreamables` (Xbox PDB; `thiscall`, the stream): a jump to `00a8a9b0` with
/// the same arguments; answers its result.
pub fn register_streamables(e: &mut Engine, this: Ptr, stream: Ptr) -> bool {
    e.call(JUMP_TARGET_REGISTER, &args![this, stream]).bool()
}

// Typed from 00a7b7d0
/// `NiPSysData::LinkObject` (Xbox PDB; `thiscall`, the stream): a jump to `00a8a9a0` with the same
/// arguments.
pub fn link_object(e: &mut Engine, this: Ptr, stream: Ptr) {
    e.call(JUMP_TARGET_LINK, &args![this, stream]);
}

// Typed from 00a967e0
/// `NiParticlesData::SetActiveVertexCount` (Xbox PDB; `thiscall`, the count): the active count
/// becomes `count` when it is at most the capacity, else the capacity.
pub fn set_active_vertex_count(e: &mut Engine, this: Ptr, count: u16) {
    let vertices = e.mem.u16(this.addr().wrapping_add(VERTICES));
    if count <= vertices {
        e.mem.set_u16(this.addr().wrapping_add(ACTIVE), count);
        return;
    }
    e.mem.set_u16(this.addr().wrapping_add(ACTIVE), vertices);
}

// Typed from 00a968a0
/// Unnamed in the engine map (`thiscall`, the rotations): the old rotation quaternions given back
/// to the memory manager, then the new array stored.
pub fn replace_rotations(e: &mut Engine, this: Ptr, rotations: u32) {
    let old = word(e, this, ROTATIONS);
    memory_free(e, old);
    e.mem
        .set_u32(this.addr().wrapping_add(ROTATIONS), rotations);
}

// Typed from 00a968c0
/// Unnamed in the engine map (`thiscall`, the axes): the old rotation axes given back to the
/// memory manager, then the new array stored. `NiParticlesData`'s rotation axes setter.
pub fn replace_rotation_axes(e: &mut Engine, this: Ptr, axes: u32) {
    let old = word(e, this, ROTATION_AXES);
    memory_free(e, old);
    e.mem.set_u32(this.addr().wrapping_add(ROTATION_AXES), axes);
}

// Typed from 00a968e0
/// Unnamed in the engine map (`thiscall`, the offsets and their count): the count at most 16 (a
/// larger one cut to 16), the old offsets freed (`00aa10f0`), then the count and the new offsets
/// stored.
pub fn replace_sub_texture_offsets(e: &mut Engine, this: Ptr, offsets: u32, count: u8) {
    let count = if count < MAX_SUB_TEXTURE_OFFSETS {
        count
    } else {
        MAX_SUB_TEXTURE_OFFSETS
    };
    let old = word(e, this, SUB_TEXTURE_OFFSETS);
    e.call(ARRAY_FREE, &args![old]);
    e.mem
        .set_u8(this.addr().wrapping_add(SUB_TEXTURE_COUNT), count);
    e.mem
        .set_u32(this.addr().wrapping_add(SUB_TEXTURE_OFFSETS), offsets);
}

/// The `NiPSysData` part of its constructor the code inlines after `NiParticlesData`'s: the
/// vtable, no particle info, no rotation speeds, no added particles.
fn construct_fields(e: &mut Engine, data: Ptr) {
    let base = data.addr();
    e.mem.set_u16(base.wrapping_add(ADDED_BASE), 0);
    e.mem.set_u32(base, VTABLE);
    e.mem.set_u32(base.wrapping_add(PARTICLE_INFO), 0);
    e.mem.set_u32(base.wrapping_add(ROTATION_SPEEDS), 0);
    e.mem.set_u16(base.wrapping_add(ADDED), 0);
}

// Typed from 00c24da0
/// The `NiPSysData` stream factory (no PDB name; `cdecl`, no arguments; registered through
/// `push 00c1aae9`): a 0x7c-byte object from the allocator, constructed (`NiParticlesData`'s
/// constructor, then the vtable and cleared particle info, rotation speeds and added particles);
/// null when the allocation fails.
pub fn stream_creator(e: &mut Engine) -> Ptr {
    let data = Ptr::new(psys_allocate(e, SIZE));
    if data.is_null() {
        return Ptr::NULL;
    }
    e.call(PARTICLES_DATA_CONSTRUCTOR, &args![data]);
    let base = data.addr();
    e.mem.set_u16(base.wrapping_add(ADDED), 0);
    e.mem.set_u32(base, VTABLE);
    e.mem.set_u32(base.wrapping_add(PARTICLE_INFO), 0);
    e.mem.set_u32(base.wrapping_add(ROTATION_SPEEDS), 0);
    e.mem.set_u16(base.wrapping_add(ADDED_BASE), 0);
    data
}

// Typed from 00c24de0
/// `NiPSysData::IsEqual` (Xbox PDB; `thiscall`, the other data): `NiParticlesData::IsEqual` first;
/// then both or neither have rotation speeds; for each active particle the particle infos are
/// equal and, when this one has rotation speeds, the speeds equal (`FUCOMPP`: a NaN is unequal);
/// finally the added count and base match.
pub fn is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    if !e.call(PARTICLES_DATA_IS_EQUAL, &args![this, other]).bool() {
        return false;
    }
    let speeds = word(e, this, ROTATION_SPEEDS);
    let other_speeds = word(e, other, ROTATION_SPEEDS);
    if (speeds != 0 && other_speeds == 0) || (speeds == 0 && other_speeds != 0) {
        return false;
    }
    let mut index: u16 = 0;
    while index < e.mem.u16(this.addr().wrapping_add(ACTIVE)) {
        let offset = u32::from(index) * PARTICLE_INFO_SIZE;
        let theirs = word(e, other, PARTICLE_INFO).wrapping_add(offset);
        let ours = word(e, this, PARTICLE_INFO).wrapping_add(offset);
        if !e.call(PARTICLE_INFO_IS_EQUAL, &args![ours, theirs]).bool() {
            return false;
        }
        let speeds = word(e, this, ROTATION_SPEEDS);
        if speeds != 0 {
            let ours = e.mem.f32(speeds.wrapping_add(u32::from(index) * 4));
            let other_speeds = word(e, other, ROTATION_SPEEDS);
            let theirs = e.mem.f32(other_speeds.wrapping_add(u32::from(index) * 4));
            if theirs != ours {
                return false;
            }
        }
        index = index.wrapping_add(1);
    }
    e.mem.u16(this.addr().wrapping_add(ADDED)) == e.mem.u16(other.addr().wrapping_add(ADDED))
        && e.mem.u16(this.addr().wrapping_add(ADDED_BASE))
            == e.mem.u16(other.addr().wrapping_add(ADDED_BASE))
}

// Typed from 00c24ef0
/// The `NiPSysData` destructor body (no PDB name; `thiscall`): the vtable back to `NiPSysData`'s,
/// the particle info given back to the memory manager, the rotation speeds freed (`00aa10f0`),
/// then `NiParticlesData`'s destructor body.
pub fn destruct(e: &mut Engine, this: Ptr) {
    let info = word(e, this, PARTICLE_INFO);
    e.mem.set_u32(this.addr(), VTABLE);
    memory_free(e, info);
    let speeds = word(e, this, ROTATION_SPEEDS);
    e.call(ARRAY_FREE, &args![speeds]);
    e.call(PARTICLES_DATA_DESTRUCTOR, &args![this]);
}

/// The capacity (`m_usVertices`), read from `this` each time it is needed as the exe reads it.
fn capacity(e: &Engine, this: Ptr) -> u32 {
    u32::from(e.mem.u16(this.addr().wrapping_add(VERTICES)))
}

// Typed from 00c24f20
/// The `NiPSysData` member copy (no PDB name; `thiscall`, `RET 8`: `dest`, cloning process).
/// `NiObject::CopyMembers`, then copies of every particle array sized by `this`'s capacity: the
/// vertices, normals (when present) and colours (when present; their array constructed element by
/// element first) go to `dest` through the geometry data's replacement (`00a670c0`, typed in
/// `geometry`); the rotations (when present, else none) through `replace_rotations`; sizes and
/// radii (always copied, from arrays made by `00aa1070`) through the array setters; the active
/// count; the rotation angles, axes, texture indices and sub-texture offsets when present; the
/// particle info (constructed element by element) and rotation speeds replace `dest`'s (the old
/// ones given back); the added counts and the bound (the radius quieted through the x87).
pub fn copy_members(e: &mut Engine, this: Ptr, dest: Ptr, process: Ptr) {
    e.call(NI_OBJECT_COPY_MEMBERS, &args![this, dest, process]);
    let base = this.addr();
    let dest_base = dest.addr();

    let n = capacity(e, this);
    let vertices = memory_allocate(e, n, 0xc);
    let point_bytes = capacity(e, this) * 0xc;
    let source = word(e, this, VERTEX);
    memcpy(e, vertices, source, point_bytes);

    let mut normals = 0;
    if word(e, this, NORMAL) != 0 {
        let n = capacity(e, this);
        normals = memory_allocate(e, n, 0xc);
        let source = word(e, this, NORMAL);
        memcpy(e, normals, source, point_bytes);
    }

    let mut colors = 0;
    if word(e, this, COLOR) != 0 {
        let n = capacity(e, this);
        colors = memory_allocate(e, n, 0x10);
        if colors != 0 {
            e.call(
                VECTOR_CONSTRUCTOR,
                &args![colors, 0x10u32, n, COLOR_CONSTRUCTOR],
            );
        }
        let bytes = capacity(e, this) << 4;
        let source = word(e, this, COLOR);
        memcpy(e, colors, source, bytes);
    }

    let n = capacity(e, this);
    typed_call!(
        geometry::FAMILY,
        0x00a6_70c0,
        geometry::data::replace(
            e,
            Ptr::new(dest_base),
            n,
            vertices,
            normals,
            colors,
            0,
            0,
            0
        )
    );

    let mut rotations = 0;
    if word(e, this, ROTATIONS) != 0 {
        let n = capacity(e, this);
        rotations = memory_allocate(e, n, 0x10);
        let source = word(e, this, ROTATIONS);
        let bytes = capacity(e, this) << 4;
        memcpy(e, rotations, source, bytes);
    }
    replace_rotations(e, dest, rotations);

    let bytes = capacity(e, this) * 4;
    let sizes = e.call(ARRAY_ALLOCATE, &args![bytes]).u32();
    let float_bytes = capacity(e, this) * 4;
    let source = word(e, this, SIZES);
    memcpy(e, sizes, source, float_bytes);
    e.call(SET_SIZES, &args![dest, sizes]);

    let bytes = capacity(e, this) * 4;
    let radii = e.call(ARRAY_ALLOCATE, &args![bytes]).u32();
    let source = word(e, this, RADII);
    memcpy(e, radii, source, float_bytes);
    e.call(SET_RADII, &args![dest, radii]);

    let active = e.mem.u16(base.wrapping_add(ACTIVE));
    e.mem.set_u16(dest_base.wrapping_add(ACTIVE), active);

    if word(e, this, ROTATION_ANGLES) != 0 {
        let bytes = capacity(e, this) * 4;
        let angles = e.call(ARRAY_ALLOCATE, &args![bytes]).u32();
        let source = word(e, this, ROTATION_ANGLES);
        memcpy(e, angles, source, float_bytes);
        e.call(SET_ROTATION_ANGLES, &args![dest, angles]);
    }

    if word(e, this, ROTATION_AXES) != 0 {
        let n = capacity(e, this);
        let axes = memory_allocate(e, n, 0xc);
        let source = word(e, this, ROTATION_AXES);
        let bytes = capacity(e, this) * 0xc;
        memcpy(e, axes, source, bytes);
        typed_call!(FAMILY, 0x00a9_68c0, replace_rotation_axes(e, dest, axes));
    }

    if word(e, this, TEXTURE_INDICES) != 0 {
        let n = capacity(e, this);
        let indices = e.call(ARRAY_ALLOCATE, &args![n]).u32();
        let source = word(e, this, TEXTURE_INDICES);
        let bytes = capacity(e, this);
        memcpy(e, indices, source, bytes);
        e.call(SET_TEXTURE_INDICES, &args![dest, indices]);
    }

    if word(e, this, SUB_TEXTURE_OFFSETS) != 0 {
        let count = u32::from(e.mem.u8(base.wrapping_add(SUB_TEXTURE_COUNT)));
        let bytes = count << 4;
        let offsets = e.call(ARRAY_ALLOCATE, &args![bytes]).u32();
        let source = word(e, this, SUB_TEXTURE_OFFSETS);
        let count = u32::from(e.mem.u8(base.wrapping_add(SUB_TEXTURE_COUNT)));
        let bytes = count << 4;
        memcpy(e, offsets, source, bytes);
        let count = e.mem.u8(base.wrapping_add(SUB_TEXTURE_COUNT));
        replace_sub_texture_offsets(e, dest, offsets, count);
    }

    let mut info = 0;
    if word(e, this, PARTICLE_INFO) != 0 {
        let n = capacity(e, this);
        info = memory_allocate(e, n, PARTICLE_INFO_SIZE);
        if info != 0 {
            e.call(
                VECTOR_CONSTRUCTOR,
                &args![info, PARTICLE_INFO_SIZE, n, PARTICLE_INFO_CONSTRUCTOR],
            );
        }
        let bytes = capacity(e, this) * PARTICLE_INFO_SIZE;
        let source = word(e, this, PARTICLE_INFO);
        memcpy(e, info, source, bytes);
    }
    let old = word(e, dest, PARTICLE_INFO);
    memory_free(e, old);
    e.mem.set_u32(dest_base.wrapping_add(PARTICLE_INFO), info);

    let mut speeds = 0;
    if word(e, this, ROTATION_SPEEDS) != 0 {
        let bytes = capacity(e, this) * 4;
        speeds = e.call(ARRAY_ALLOCATE, &args![bytes]).u32();
        let bytes = capacity(e, this) * 4;
        let source = word(e, this, ROTATION_SPEEDS);
        memcpy(e, speeds, source, bytes);
    }
    let old = word(e, dest, ROTATION_SPEEDS);
    e.call(ARRAY_FREE, &args![old]);
    e.mem
        .set_u32(dest_base.wrapping_add(ROTATION_SPEEDS), speeds);

    let added = e.mem.u16(base.wrapping_add(ADDED));
    e.mem.set_u16(dest_base.wrapping_add(ADDED), added);
    let added_base = e.mem.u16(base.wrapping_add(ADDED_BASE));
    e.mem
        .set_u16(dest_base.wrapping_add(ADDED_BASE), added_base);
    // The radius goes through the x87 stack (`FLD`/`FSTP` to a stack word and back); the centre
    // is copied by `MOV`.
    let radius = x87_quiet_bits(word(e, this, BOUND_RADIUS));
    for field in [BOUND, BOUND_CENTER_Y, BOUND_CENTER_Z] {
        let value = word(e, this, field);
        e.mem.set_u32(dest_base.wrapping_add(field), value);
    }
    e.mem.set_u32(dest_base.wrapping_add(BOUND_RADIUS), radius);
}

// Typed from 00c25280
/// `NiPSysData`'s deleting destructor (Xbox PDB; `thiscall`, the flags): the vtable back to this
/// class's, the particle info given back to the memory manager, the rotation speeds freed
/// (`00aa10f0`), `NiParticlesData`'s destructor body, then the sized release of 0x7c bytes when
/// bit 0 of `flags` is set. Answers `this`.
pub fn scalar_deleting_destructor(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    let info = word(e, this, PARTICLE_INFO);
    e.mem.set_u32(this.addr(), VTABLE);
    memory_free(e, info);
    let speeds = word(e, this, ROTATION_SPEEDS);
    e.call(ARRAY_FREE, &args![speeds]);
    e.call(PARTICLES_DATA_DESTRUCTOR, &args![this]);
    if flags & 1 != 0 {
        psys_free_sized(e, this.addr(), SIZE);
    }
    this
}

// Typed from 00c252d0
/// `NiPSysData::CreateClone` (Xbox PDB; `thiscall`, the process): a 0x7c-byte object from the
/// allocator, constructed (`NiParticlesData`'s constructor and the `NiPSysData` fields), then the
/// member copy into it; when the allocation fails the member copy still runs, into a null `dest`,
/// and null comes back.
pub fn create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    let clone = Ptr::new(psys_allocate(e, SIZE));
    if clone.is_null() {
        copy_members(e, this, Ptr::NULL, process);
        return Ptr::NULL;
    }
    e.call(PARTICLES_DATA_CONSTRUCTOR, &args![clone]);
    construct_fields(e, clone);
    copy_members(e, this, clone, process);
    clone
}

// Typed from 00c25340
/// `NiPSysData::LoadBinary` (Xbox PDB; `thiscall`, the stream): `NiParticlesData::LoadBinary`; for
/// files before 10.3.0.5 with rotations, the quaternions become angles (`00aa1070`) and axes
/// (memory manager) through `ToAngleAxis` and the rotations are dropped. The particle info array
/// is made (element by element; null when the allocation fails) and, for Bethesda stream versions
/// below 19, each particle's info is read. From file version 20.0.0.2 a byte says whether rotation
/// speeds follow (allocated, and read below stream version 19; at 19 and above the function ends
/// there); older files get zeroed rotation speeds when there are rotation angles. Below stream
/// version 19 the added count and base follow (2 bytes each). The byte and the sizes use the stack
/// word of the stream argument's frame.
pub fn load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let stream = stream.addr();
    e.call(PARTICLES_DATA_LOAD_BINARY, &args![this, stream]);
    let version = e.mem.u32(stream.wrapping_add(STREAM_FILE_VERSION));
    if version < VERSION_ANGLE_AXIS && word(e, this, ROTATIONS) != 0 {
        let bytes = capacity(e, this) * 4;
        let angles = e.call(ARRAY_ALLOCATE, &args![bytes]).u32();
        e.mem
            .set_u32(this.addr().wrapping_add(ROTATION_ANGLES), angles);
        let n = capacity(e, this);
        let axes = memory_allocate(e, n, 0xc);
        e.mem.set_u32(this.addr().wrapping_add(ROTATION_AXES), axes);
        let mut i: u16 = 0;
        while i < e.mem.u16(this.addr().wrapping_add(VERTICES)) {
            let k = u32::from(i);
            let axis = word(e, this, ROTATION_AXES) + k * 0xc;
            let angle = word(e, this, ROTATION_ANGLES) + k * 4;
            let quaternion = word(e, this, ROTATIONS) + (k << 4);
            e.call(QUATERNION_TO_ANGLE_AXIS, &args![quaternion, angle, axis]);
            i = i.wrapping_add(1);
        }
        replace_rotations(e, this, 0);
    }

    let n = capacity(e, this);
    let block = memory_allocate(e, n, PARTICLE_INFO_SIZE);
    e.with_stack(8, |e, frame| {
        let size_slot = frame.addr();
        let argument_slot = frame.addr() + 4;
        e.mem.set_u32(argument_slot, block);
        let info = if block == 0 {
            0
        } else {
            let mut left = n as i32 - 1;
            let mut element = block;
            while left >= 0 {
                e.call(PARTICLE_INFO_CONSTRUCTOR, &args![element]);
                element = element.wrapping_add(PARTICLE_INFO_SIZE);
                left -= 1;
            }
            e.mem.u32(argument_slot)
        };
        e.mem.set_u32(this.addr().wrapping_add(PARTICLE_INFO), info);

        if e.mem.u32(stream.wrapping_add(STREAM_BS_VERSION)) < BS_VERSION_NO_PARTICLE_INFO {
            let mut i: u16 = 0;
            while i < e.mem.u16(this.addr().wrapping_add(VERTICES)) {
                let element =
                    word(e, this, PARTICLE_INFO).wrapping_add(u32::from(i) * PARTICLE_INFO_SIZE);
                e.call(PARTICLE_INFO_LOAD_BINARY, &args![element, stream]);
                i = i.wrapping_add(1);
            }
        }

        if e.mem.u32(stream.wrapping_add(STREAM_FILE_VERSION)) >= VERSION_ROTATION_SPEEDS {
            transfer_bytes(e, READ, stream, argument_slot, (1, 1), size_slot);
            if e.mem.u8(argument_slot) != 0 {
                let bytes = capacity(e, this) * 4;
                let speeds = e.call(ARRAY_ALLOCATE, &args![bytes]).u32();
                e.mem
                    .set_u32(this.addr().wrapping_add(ROTATION_SPEEDS), speeds);
                if e.mem.u32(stream.wrapping_add(STREAM_BS_VERSION)) >= BS_VERSION_NO_PARTICLE_INFO
                {
                    return;
                }
                let bytes = capacity(e, this) * 4;
                transfer_bytes(e, READ, stream, speeds, (bytes, 4), size_slot);
            }
        } else if word(e, this, ROTATION_ANGLES) != 0 {
            let bytes = capacity(e, this) * 4;
            let speeds = e.call(ARRAY_ALLOCATE, &args![bytes]).u32();
            let bytes = capacity(e, this) * 4;
            e.mem
                .set_u32(this.addr().wrapping_add(ROTATION_SPEEDS), speeds);
            e.call(MEMSET, &args![speeds, 0u32, bytes]);
        }

        if e.mem.u32(stream.wrapping_add(STREAM_BS_VERSION)) < BS_VERSION_NO_PARTICLE_INFO {
            let added = this.addr().wrapping_add(ADDED);
            transfer_bytes(e, READ, stream, added, (2, 2), argument_slot);
            let base = this.addr().wrapping_add(ADDED_BASE);
            transfer_bytes(e, READ, stream, base, (2, 2), argument_slot);
        }
    });
}

// Typed from 00c25560
/// `NiPSysData::SaveBinary` (Xbox PDB; `thiscall`, the stream): `NiParticlesData::SaveBinary`,
/// then one byte, whether there are rotation speeds (1 or 0).
pub fn save_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let stream = stream.addr();
    e.call(PARTICLES_DATA_SAVE_BINARY, &args![this, stream]);
    let has_speeds = u8::from(word(e, this, ROTATION_SPEEDS) != 0);
    e.with_stack(8, |e, locals| {
        let flag = locals.addr();
        let size_slot = flag + 4;
        e.mem.set_u8(flag, has_speeds);
        transfer_bytes(e, WRITE, stream, flag, (1, 1), size_slot);
    });
}

// Typed from 00c255b0
/// `NiPSysData::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array): `NiParticlesData`'s
/// strings, then the class name, the particle-info and rotation-speed pointers and the added count
/// and base.
pub fn get_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    let strings = strings.addr();
    e.call(PARTICLES_DATA_GET_VIEWER_STRINGS, &args![this, strings]);
    add_class_name(e, strings, RTTI);
    let info = word(e, this, PARTICLE_INFO);
    viewer_pointer(e, strings, LABEL_PARTICLE_INFO, info);
    let speeds = word(e, this, ROTATION_SPEEDS);
    viewer_pointer(e, strings, LABEL_ROTATION_SPEEDS, speeds);
    let added = e.mem.u16(this.addr().wrapping_add(ADDED));
    viewer_u16(e, strings, LABEL_NUM_ADDED, added);
    let base = e.mem.u16(this.addr().wrapping_add(ADDED_BASE));
    viewer_u16(e, strings, LABEL_ADDED_BASE, base);
}
