// SPDX-License-Identifier: GPL-3.0-only
//! `NiTriStrips`, `NiTriStripsData` and `NiTriStripsDynamicData` (Xbox PDB source units
//! `nitristrips`, `nitristripsdata`, `nitristripsdata_xenon` and `nitristripsdynamicdata`): the
//! triangle strip geometry (0xC4 bytes, an `NiTriBasedGeom` whose model data is at +0xB8), its data
//! (0x50 bytes, an `NiTriBasedGeomData`: the triangle count +0x40, the strip count +0x44, the 16-bit
//! strip lengths +0x48 and strip lists +0x4C) and the data's dynamic form (0x54 bytes: the active
//! vertex and triangle counts +0x50 and +0x52). Their constructors, destructors, strip setters and
//! getters, comparison, binary load and save, viewer strings and the normals' calculation.
//!
//! Each is typed from its translation in `engine-gamebryo`'s `units/nimain`. The normals'
//! calculation does its x87 arithmetic in the exe's order and operand order, each partial result
//! stored as a float where the exe stores it. `NiTriBasedGeom`'s and `NiTriBasedGeomData`'s
//! functions, the Ni allocator, the object group and the stream's functions are untyped and go by
//! address; the Ni allocation and sized release (`crt`), the geometry's immediate render
//! (`dispatch`), the normals' creation (`geometry`), the change mark (`particles`) and the members
//! of this family go through `typed_call!`.

use super::{
    add_viewer_string, low_u16, transfer, transfer_bytes, viewer_strings, FAMILY, READ, WRITE,
};
use crate::{crt, dispatch, geometry, particles};
use engine_core::ptr::Ptr;
use engine_core::x87::{x87_add, x87_load32, x87_m32, x87_mul, x87_store32, x87_sub};
use engine_core::{args, typed_call, Engine};

/// `NiGeometryData::m_usVertices` (+0x08), `m_pkVertex` (+0x20) and `m_pkNormal` (+0x24).
const VERTEX_COUNT: u32 = 0x08;
const VERTICES: u32 = 0x20;
const NORMALS: u32 = 0x24;
/// `NiTriBasedGeomData::m_usTriangles` (+0x40); `NiTriStripsData`'s `m_usStrips` (+0x44),
/// `m_pusStripLengths` (+0x48) and `m_pusStripLists` (+0x4C).
const TRIANGLES: u32 = 0x40;
const STRIPS: u32 = 0x44;
const STRIP_LENGTHS: u32 = 0x48;
const STRIP_LISTS: u32 = 0x4c;
/// `NiTriStripsDynamicData`'s `m_usActiveVertices` (+0x50) and `m_usActiveTriangles` (+0x52).
const ACTIVE_VERTICES: u32 = 0x50;
const ACTIVE_TRIANGLES: u32 = 0x52;
/// `NiGeometry::m_spModelData` (+0xB8).
const MODEL_DATA: u32 = 0xb8;

/// The vtables, `NiRTTI` records and sizes of the three classes.
const STRIPS_VTABLE: u32 = 0x0109_cd44;
const STRIPS_RTTI: u32 = 0x011f_4a20;
const STRIPS_SIZE: u32 = 0xc4;
const DATA_VTABLE: u32 = 0x0109_d8ac;
const DATA_RTTI: u32 = 0x011f_4a70;
const DATA_SIZE: u32 = 0x50;
const DYNAMIC_VTABLE: u32 = 0x0109_fc54;
const DYNAMIC_RTTI: u32 = 0x011f_5e8c;
const DYNAMIC_SIZE: u32 = 0x54;

/// `NiTriBasedGeom` (`thiscall`): its constructor with data (`00a89720`), the clone's
/// constructor (`00a89740`), `CopyMembers` (`00a9b140`, the clone and the cloning process) and
/// `GetViewerStrings` (`00a897c0`).
const GEOM_NEW_WITH_DATA: u32 = 0x00a8_9720;
const GEOM_NEW: u32 = 0x00a8_9740;
const GEOM_COPY_MEMBERS: u32 = 0x00a9_b140;
const GEOM_VIEWER_STRINGS: u32 = 0x00a8_97c0;
/// `NiTriStripsData`'s constructor from eleven words (`00a75dc0`, answers `this`) and its default
/// constructor body (`00a75e20`): `thiscall`, untyped.
const DATA_NEW_WITH_STRIPS: u32 = 0x00a7_5dc0;
const DATA_NEW: u32 = 0x00a7_5e20;
/// `NiTriBasedGeomData` (`thiscall`): the destructor body (`00a8a990`), `IsEqual` (`00a8a9c0`),
/// `LoadBinary` (`00a8aa30`), `SaveBinary` (`00a8aa70`) and `GetViewerStrings` (`00a8aab0`);
/// `NiGeometryData::GetGroup` (`00a669c0`) and `GetBlockAllocationSize` (`00a66f90`).
const BASE_DROP: u32 = 0x00a8_a990;
const BASE_IS_EQUAL: u32 = 0x00a8_a9c0;
const BASE_LOAD_BINARY: u32 = 0x00a8_aa30;
const BASE_SAVE_BINARY: u32 = 0x00a8_aa70;
const BASE_VIEWER_STRINGS: u32 = 0x00a8_aab0;
const GET_GROUP: u32 = 0x00a6_69c0;
const BASE_BLOCK_ALLOCATION_SIZE: u32 = 0x00a6_6f90;
/// The object group's destructor body (`00a8a670`, `thiscall`), its free pointer (+0x8) and its
/// reference count (+0xC); the object's `GetGroup` vtable slot (+0x80).
const GROUP_DROP: u32 = 0x00a8_a670;
const GROUP_FREE: u32 = 0x8;
const GROUP_REF_COUNT: u32 = 0xc;
const SLOT_GET_GROUP: u32 = 0x80;
/// The Ni allocator's allocate and free (`00aa1070`, `00aa10f0`; `cdecl`, one word).
const NI_ALLOCATE: u32 = 0x00aa_1070;
const NI_FREE: u32 = 0x00aa_10f0;
/// `NiStream::m_uiNifFileVersion` (+0xD8) and the version from which the lists' presence byte is
/// in the file (10.0.1.17).
const STREAM_VERSION: u32 = 0xd8;
const VERSION_LIST_PRESENCE: u32 = 0x0a00_0111;
/// The renderer's draw mode word (+0x200), its immediate flag (+0x208) and the vtable slot that
/// renders a tri-strips object (+0x1B0).
const RENDERER_MODE: u32 = 0x200;
const RENDERER_IMMEDIATE: u32 = 0x208;
const RENDERER_SLOT_RENDER_STRIPS: u32 = 0x1b0;
/// The data's vtable slot that gives a triangle's three indices (+0xAC).
const SLOT_TRIANGLE_INDICES: u32 = 0xac;
/// `"m_usStrips"`, `"m_pusStripLengths"`, `"m_pusStripLists"`, `"m_usActiveVertices"` and
/// `"m_usActiveTriangles"`.
const TEXT_STRIPS: u32 = 0x0109_d984;
const TEXT_STRIP_LENGTHS: u32 = 0x0109_d970;
const TEXT_STRIP_LISTS: u32 = 0x0109_d960;
const TEXT_ACTIVE_VERTICES: u32 = 0x0109_e3f4;
const TEXT_ACTIVE_TRIANGLES: u32 = 0x0109_e3e0;
/// `NiPoint3::UnitizeVectors` (`00a7e960`, `cdecl`: the array, the count, the stride) and the
/// unnamed `00525340` (`cdecl`, three floats: scaled to unit length by a table).
const UNITIZE_VECTORS: u32 = 0x00a7_e960;
const SCALE_TO_UNIT: u32 = 0x0052_5340;

/// The 16-bit field at `this + offset`.
fn half(e: &Engine, this: Ptr, offset: u32) -> u16 {
    e.mem.u16(this.addr().wrapping_add(offset))
}

/// The word at `this + offset`.
fn word(e: &Engine, this: Ptr, offset: u32) -> u32 {
    e.mem.u32(this.addr().wrapping_add(offset))
}

/// `value` stored as the word at `this + offset`.
fn set_word(e: &mut Engine, this: Ptr, offset: u32, value: u32) {
    e.mem.set_u32(this.addr().wrapping_add(offset), value);
}

/// `value` stored as the 16-bit field at `this + offset`.
fn set_half(e: &mut Engine, this: Ptr, offset: u32, value: u16) {
    e.mem.set_u16(this.addr().wrapping_add(offset), value);
}

/// A new block of `size` bytes from the Ni allocator (`00aa13e0`, typed in `crt`).
fn allocate(e: &mut Engine, size: u32) -> u32 {
    typed_call!(crt::FAMILY, 0x00aa_13e0, crt::ni_file::allocate(e, size))
}

/// The sized release (`00aa1460`, typed in `crt`).
fn free_sized(e: &mut Engine, block: u32, size: u32) {
    typed_call!(
        crt::FAMILY,
        0x00aa_1460,
        crt::ni_file::free_sized(e, block, size)
    );
}

/// The class heading (`NiGetViewerString` of the first word of the `NiRTTI` at `rtti`).
fn heading(e: &mut Engine, rtti: u32) -> u32 {
    let name = Ptr::new(e.mem.u32(rtti));
    typed_call!(FAMILY, 0x00a7_d330, viewer_strings::heading(e, name)).addr()
}

/// The 16-bit field `name = value` text (`NiGetViewerString_ov6`, this family).
fn of_unsigned_short(e: &mut Engine, name: u32, value: u16) -> u32 {
    let name = Ptr::new(name);
    typed_call!(
        FAMILY,
        0x00a7_d490,
        viewer_strings::of_unsigned_short(e, name, value)
    )
    .addr()
}

/// The object's group (its vtable slot +0x80).
fn group(e: &mut Engine, this: Ptr) -> u32 {
    e.vcall(this.addr(), SLOT_GET_GROUP, &args![]).u32()
}

/// One reference to the object's group dropped (the group asked for again), the group destroyed
/// (`00a8a670`, then the 0x10-byte sized release) when none is left.
fn release_group(e: &mut Engine, group: u32) {
    let count = e
        .mem
        .u32(group.wrapping_add(GROUP_REF_COUNT))
        .wrapping_sub(1);
    e.mem.set_u32(group.wrapping_add(GROUP_REF_COUNT), count);
    if count == 0 {
        e.call(GROUP_DROP, &args![group]);
        free_sized(e, group, 0x10);
    }
}

/// The number of strip-list entries: twice the strip count plus the triangle count, in 16 bits.
fn strip_list_length(e: &Engine, this: Ptr) -> u16 {
    let strips = half(e, this, STRIPS);
    strips
        .wrapping_add(strips)
        .wrapping_add(half(e, this, TRIANGLES))
}

// Typed from 00a71c40
/// `NiTriStrips::NiTriStrips` (Xbox PDB; `thiscall`, eleven words): a new 0x50-byte
/// `NiTriStripsData` built from the eleven words (`00a75dc0`, which answers the data; a null data,
/// not built, when the allocation fails) handed to `NiTriBasedGeom`'s constructor, then the
/// class's vtable. Answers `this`.
#[allow(clippy::too_many_arguments)]
pub fn strips_new(
    e: &mut Engine,
    this: Ptr,
    word_1: u32,
    word_2: u32,
    word_3: u32,
    word_4: u32,
    word_5: u32,
    word_6: u32,
    word_7: u32,
    word_8: u32,
    word_9: u32,
    word_10: u32,
    word_11: u32,
) -> Ptr {
    let block = allocate(e, DATA_SIZE);
    let data = if block == 0 {
        0
    } else {
        e.call(
            DATA_NEW_WITH_STRIPS,
            &args![
                block, word_1, word_2, word_3, word_4, word_5, word_6, word_7, word_8, word_9,
                word_10, word_11
            ],
        )
        .u32()
    };
    e.call(GEOM_NEW_WITH_DATA, &args![this, data]);
    set_word(e, this, 0, STRIPS_VTABLE);
    this
}

// Typed from 00a71cc0
/// `NiTriStrips::NiTriStrips` with its data (Xbox PDB; `thiscall`): `NiTriBasedGeom`'s
/// constructor with `data`, then the class's vtable. Answers `this`.
pub fn strips_new_with_data(e: &mut Engine, this: Ptr, data: Ptr) -> Ptr {
    e.call(GEOM_NEW_WITH_DATA, &args![this, data]);
    set_word(e, this, 0, STRIPS_VTABLE);
    this
}

// Typed from 00a71d20
/// `NiTriStrips::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn strips_rtti(_e: &mut Engine) -> Ptr {
    Ptr::new(STRIPS_RTTI)
}

// Typed from 00a71d30
/// `NiTriStrips::RenderImmediate` (Xbox PDB; `thiscall`, the renderer): `00a80610` (`dispatch`),
/// then, in draw mode 1 or 2 with the immediate flag 1, the renderer's slot +0x1B0 with `this`.
pub fn strips_render_immediate(e: &mut Engine, this: Ptr, renderer: Ptr) {
    typed_call!(
        dispatch::FAMILY,
        0x00a8_0610,
        dispatch::scene::geometry_render_immediate(e, this, renderer)
    );
    let mode = word(e, renderer, RENDERER_MODE);
    if (mode == 1 || mode == 2) && e.mem.u8(renderer.addr().wrapping_add(RENDERER_IMMEDIATE)) == 1 {
        e.vcall(renderer.addr(), RENDERER_SLOT_RENDER_STRIPS, &args![this]);
    }
}

// Typed from 00a71db0
/// `NiTriStrips::CreateClone` (Xbox PDB; `thiscall`, the cloning process): a new 0xC4-byte
/// object, built by `00a89740` and given the class's vtable when allocated; `CopyMembers` runs
/// either way (with a null clone when the allocation failed). Answers the clone.
pub fn strips_create_clone(e: &mut Engine, this: Ptr, cloning: Ptr) -> Ptr {
    let clone = allocate(e, STRIPS_SIZE);
    if clone != 0 {
        e.call(GEOM_NEW, &args![clone]);
        e.mem.set_u32(clone, STRIPS_VTABLE);
    }
    e.call(GEOM_COPY_MEMBERS, &args![this, clone, cloning]);
    Ptr::new(clone)
}

// Typed from 00a71e00
/// `NiTriStrips::GetModelTriangle` (Xbox PDB; `thiscall`: the triangle and three out pointers):
/// the model data's vertex array read first, then the data's slot +0xAC gives the triangle's three
/// indices (the first into the triangle argument's own stack word, the other two into locals), and
/// each out pointer gets the address of its vertex (twelve bytes a vertex).
pub fn model_triangle(
    e: &mut Engine,
    this: Ptr,
    triangle: u32,
    first: u32,
    second: u32,
    third: u32,
) {
    let data = word(e, this, MODEL_DATA);
    let vertices = e.mem.u32(data.wrapping_add(VERTICES));
    e.with_stack(12, |e, frame| {
        let slot = frame.addr();
        e.mem.set_u32(slot, triangle);
        e.vcall(
            data,
            SLOT_TRIANGLE_INDICES,
            &args![triangle, slot, slot + 4, slot + 8],
        );
        for (index_at, out) in [(slot, first), (slot + 4, second), (slot + 8, third)] {
            let index = u32::from(e.mem.u16(index_at));
            e.mem.set_u32(out, vertices.wrapping_add(index * 12));
        }
    });
}

// Typed from 00a71e70
/// `NiTriStrips::GetViewerStrings` (Xbox PDB; `thiscall`, the viewer-string array):
/// `NiTriBasedGeom::GetViewerStrings` (`00a897c0`), then the class heading.
pub fn strips_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    e.call(GEOM_VIEWER_STRINGS, &args![this, strings]);
    let text = heading(e, STRIPS_RTTI);
    e.with_stack(4, |e, slot| {
        add_viewer_string(e, strings.addr(), slot.addr(), text);
    });
}

// Typed from 00a75f40
/// `NiTriStripsData::GetStripData` (Xbox PDB; `thiscall`, four out pointers): the strip count (16
/// bits), the strip lengths, the strip lists and the list length (twice the strips plus the
/// triangles, in 16 bits).
pub fn strip_data(
    e: &mut Engine,
    this: Ptr,
    strips: u32,
    strip_lengths: u32,
    strip_lists: u32,
    list_length: u32,
) {
    let count = half(e, this, STRIPS);
    e.mem.set_u16(strips, count);
    let lengths = word(e, this, STRIP_LENGTHS);
    e.mem.set_u32(strip_lengths, lengths);
    let lists = word(e, this, STRIP_LISTS);
    e.mem.set_u32(strip_lists, lists);
    let length = strip_list_length(e, this);
    e.mem.set_u32(list_length, u32::from(length));
}

/// Whether the `count` 16-bit entries at `a` and `b` are the same.
fn same_halves(e: &Engine, a: u32, b: u32, count: u32) -> bool {
    (0..count).all(|i| e.mem.u16(a.wrapping_add(i * 2)) == e.mem.u16(b.wrapping_add(i * 2)))
}

// Typed from 00a75f80
/// `NiTriStripsData::IsEqual` (Xbox PDB; `thiscall`, the other data): `NiTriBasedGeomData::IsEqual`
/// (its low byte), the same strip count, every strip length the same, and every strip-list entry
/// (twice the strips plus this object's triangles, 16 bits) the same.
pub fn data_is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    if e.call(BASE_IS_EQUAL, &args![this, other]).u32() & 0xff == 0 {
        return false;
    }
    let strips = half(e, this, STRIPS);
    if strips != half(e, other, STRIPS) {
        return false;
    }
    let lengths = (word(e, this, STRIP_LENGTHS), word(e, other, STRIP_LENGTHS));
    if !same_halves(e, lengths.0, lengths.1, u32::from(strips)) {
        return false;
    }
    let count = u32::from(strip_list_length(e, this));
    let lists = (word(e, this, STRIP_LISTS), word(e, other, STRIP_LISTS));
    same_halves(e, lists.0, lists.1, count)
}

// Typed from 00a76020
/// `NiTriStripsData::GetBlockAllocationSize` (Xbox PDB; `thiscall`):
/// `NiGeometryData::GetBlockAllocationSize` plus two bytes for each strip length and each
/// strip-list entry.
pub fn block_allocation_size(e: &mut Engine, this: Ptr) -> u32 {
    let strips = u32::from(half(e, this, STRIPS));
    let length = u32::from(strip_list_length(e, this));
    let own = (length + strips) * 2;
    e.call(BASE_BLOCK_ALLOCATION_SIZE, &args![this])
        .u32()
        .wrapping_add(own)
}

// Typed from 00a76040
/// `NiTriStripsData::~NiTriStripsData` (Xbox PDB; `thiscall`): the class's vtable back; without a
/// geometry-data group (`00a669c0`) both strip arrays freed (`00aa10f0`), with one the group
/// released once for each array (asked for again each time, even after the first release
/// destroyed it); then `NiTriBasedGeomData`'s destructor body.
pub fn data_drop(e: &mut Engine, this: Ptr) {
    set_word(e, this, 0, DATA_VTABLE);
    if e.call(GET_GROUP, &args![this]).u32() == 0 {
        let lengths = word(e, this, STRIP_LENGTHS);
        e.call(NI_FREE, &args![lengths]);
        let lists = word(e, this, STRIP_LISTS);
        e.call(NI_FREE, &args![lists]);
    } else {
        for _ in 0..2 {
            let group = e.call(GET_GROUP, &args![this]).u32();
            release_group(e, group);
        }
    }
    e.call(BASE_DROP, &args![this]);
}

// Typed from 00a760c0
/// Unnamed (the strips' replacement; `thiscall`: the strip count, the lengths, the lists): an
/// array that changes is let go (with a group, vtable +0x80, one group reference dropped for it;
/// else `00aa10f0`), then the strip count (16 bits), both arrays and a triangle count of each
/// strip's length less 2, summed in 16 bits.
pub fn replace_strips(e: &mut Engine, this: Ptr, strips: u32, lengths: u32, lists: u32) {
    if group(e, this) == 0 {
        let old = word(e, this, STRIP_LENGTHS);
        if lengths != old {
            e.call(NI_FREE, &args![old]);
        }
        let old = word(e, this, STRIP_LISTS);
        if lists != old {
            e.call(NI_FREE, &args![old]);
        }
    } else {
        if lengths != word(e, this, STRIP_LENGTHS) {
            let group = group(e, this);
            release_group(e, group);
        }
        if lists != word(e, this, STRIP_LISTS) {
            let group = group(e, this);
            release_group(e, group);
        }
    }
    let strips = low_u16(strips);
    set_half(e, this, STRIPS, strips);
    set_word(e, this, STRIP_LENGTHS, lengths);
    set_word(e, this, STRIP_LISTS, lists);
    set_half(e, this, TRIANGLES, 0);
    for i in 0..u32::from(strips) {
        let length = e.mem.u16(lengths.wrapping_add(i * 2)).wrapping_sub(2);
        let triangles = half(e, this, TRIANGLES).wrapping_add(length);
        set_half(e, this, TRIANGLES, triangles);
    }
}

// Typed from 00a761a0
/// `NiTriStripsData`'s deleting destructor (Xbox PDB; `thiscall`, the flags): the destructor, and
/// for bit 0 the 0x50-byte block released. Answers `this`.
pub fn data_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x00a7_6040, data_drop(e, this));
    if flags & 1 != 0 {
        free_sized(e, this.addr(), DATA_SIZE);
    }
    this
}

/// The block of `size` bytes `LoadBinary` takes for an array: from the object's group (vtable
/// +0x80, asked for twice) when it has one, its free pointer moved on by `size` and its count
/// raised; else from the Ni allocator (`00aa1070`).
fn allocate_array(e: &mut Engine, this: Ptr, size: u32) -> u32 {
    if group(e, this) == 0 {
        return e.call(NI_ALLOCATE, &args![size]).u32();
    }
    let group = group(e, this);
    let block = e.mem.u32(group.wrapping_add(GROUP_FREE));
    let count = e.mem.u32(group.wrapping_add(GROUP_REF_COUNT));
    e.mem
        .set_u32(group.wrapping_add(GROUP_REF_COUNT), count.wrapping_add(1));
    e.mem
        .set_u32(group.wrapping_add(GROUP_FREE), block.wrapping_add(size));
    block
}

// Typed from 00a761c0
/// `NiTriStripsData::LoadBinary` (Xbox PDB; `thiscall`, the stream): `NiTriBasedGeomData::LoadBinary`,
/// the strip count (2 bytes); with strips, the lengths (`2 * strips` bytes of 2-byte components)
/// into a new array; from 10.0.1.17 a presence byte for the lists (always present before); with
/// lists the `(2 * strips + triangles) & 0xFFFF` indices (2 bytes each) into a new array. The
/// presence byte and the first component size are the stream argument's own stack word, the other
/// component sizes a local.
pub fn data_load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let stream = stream.addr();
    e.call(BASE_LOAD_BINARY, &args![this, stream]);
    // +0: the stream argument's own stack word; +4: the local.
    e.with_stack(8, |e, frame| {
        let argument = frame.addr();
        let local = argument + 4;
        e.mem.set_u32(argument, stream);
        e.mem.set_u32(local, this.addr());
        let strips_at = this.addr().wrapping_add(STRIPS);
        transfer(e, READ, stream, strips_at, (2, 1), argument);
        if half(e, this, STRIPS) == 0 {
            return;
        }
        let size = u32::from(half(e, this, STRIPS)) * 2;
        let lengths = allocate_array(e, this, size);
        set_word(e, this, STRIP_LENGTHS, lengths);
        let size = u32::from(half(e, this, STRIPS)) * 2;
        let lengths = word(e, this, STRIP_LENGTHS);
        transfer_bytes(e, READ, stream, lengths, (size, 2), local);
        if e.mem.u32(stream.wrapping_add(STREAM_VERSION)) < VERSION_LIST_PRESENCE {
            e.mem.set_u8(argument, 1);
        } else {
            transfer(e, READ, stream, argument, (1, 1), local);
            if e.mem.u8(argument) == 0 {
                return;
            }
        }
        let size = u32::from(strip_list_length(e, this)) * 2;
        let lists = allocate_array(e, this, size);
        set_word(e, this, STRIP_LISTS, lists);
        let lists = word(e, this, STRIP_LISTS);
        transfer_bytes(e, READ, stream, lists, (size, 2), local);
    });
}

// Typed from 00a76340
/// `NiTriStripsData::SaveBinary` (Xbox PDB; `thiscall`, the stream): `NiTriBasedGeomData::SaveBinary`,
/// the strip count (2 bytes); with strips, the lengths, a presence byte for the lists and, when
/// present, the `(2 * strips + triangles) & 0xFFFF` indices. The presence byte and the first
/// component size are the stream argument's own stack word, the other component sizes a local.
pub fn data_save_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let stream = stream.addr();
    e.call(BASE_SAVE_BINARY, &args![this, stream]);
    e.with_stack(8, |e, frame| {
        let argument = frame.addr();
        let local = argument + 4;
        e.mem.set_u32(argument, stream);
        e.mem.set_u32(local, this.addr());
        let strips_at = this.addr().wrapping_add(STRIPS);
        transfer(e, WRITE, stream, strips_at, (2, 1), argument);
        let strips = half(e, this, STRIPS);
        if strips == 0 {
            return;
        }
        let lengths = word(e, this, STRIP_LENGTHS);
        transfer_bytes(e, WRITE, stream, lengths, (u32::from(strips) * 2, 2), local);
        let present = word(e, this, STRIP_LISTS) != 0;
        e.mem.set_u8(argument, u8::from(present));
        transfer(e, WRITE, stream, argument, (1, 1), local);
        if e.mem.u8(argument) == 0 {
            return;
        }
        let size = u32::from(strip_list_length(e, this)) * 2;
        let lists = word(e, this, STRIP_LISTS);
        transfer_bytes(e, WRITE, stream, lists, (size, 2), local);
    });
}

// Typed from 00a76430
/// `NiTriStripsData::GetViewerStrings` (Xbox PDB; `thiscall`, the viewer-string array):
/// `NiTriBasedGeomData::GetViewerStrings`, then the class heading, `"m_usStrips"` with the strip
/// count, and `"m_pusStripLengths"` and `"m_pusStripLists"` with the arrays' addresses.
pub fn data_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    e.call(BASE_VIEWER_STRINGS, &args![this, strings]);
    let strings = strings.addr();
    e.with_stack(4, |e, slot| {
        let slot = slot.addr();
        let text = heading(e, DATA_RTTI);
        add_viewer_string(e, strings, slot, text);
        let count = half(e, this, STRIPS);
        let text = of_unsigned_short(e, TEXT_STRIPS, count);
        add_viewer_string(e, strings, slot, text);
        for (name, field) in [
            (TEXT_STRIP_LENGTHS, STRIP_LENGTHS),
            (TEXT_STRIP_LISTS, STRIP_LISTS),
        ] {
            let pointer = word(e, this, field);
            let name = Ptr::new(name);
            let text = typed_call!(
                FAMILY,
                0x00a7_d5a0,
                viewer_strings::of_pointer(e, name, pointer)
            );
            add_viewer_string(e, strings, slot, text.addr());
        }
    });
}

// Typed from 00a923c0
/// `NiTriStripsDynamicData::GetStripData` (Xbox PDB; `thiscall`, four out pointers): one strip (16
/// bits), the strip lengths, the strip lists and the active triangle count plus 2 as the list
/// length.
pub fn dynamic_strip_data(
    e: &mut Engine,
    this: Ptr,
    strips: u32,
    strip_lengths: u32,
    strip_lists: u32,
    list_length: u32,
) {
    e.mem.set_u16(strips, 1);
    let lengths = word(e, this, STRIP_LENGTHS);
    e.mem.set_u32(strip_lengths, lengths);
    let lists = word(e, this, STRIP_LISTS);
    e.mem.set_u32(strip_lists, lists);
    let active = u32::from(half(e, this, ACTIVE_TRIANGLES));
    e.mem.set_u32(list_length, active + 2);
}

// Typed from 00a923f0
/// `NiTriStripsDynamicData`'s stream loader (Gamebryo's `CreateObject`, registered under
/// `"NiTriStripsDynamicData"`): a new 0x54-byte object built by `NiTriStripsData`'s default
/// constructor body (`00a75e20`), both active counts cleared and the class's vtable; null when the
/// allocation fails.
pub fn dynamic_create_object(e: &mut Engine) -> Ptr {
    let object = allocate(e, DYNAMIC_SIZE);
    if object == 0 {
        return Ptr::new(0);
    }
    e.call(DATA_NEW, &args![object]);
    let object = Ptr::new(object);
    set_half(e, object, ACTIVE_VERTICES, 0);
    set_word(e, object, 0, DYNAMIC_VTABLE);
    set_half(e, object, ACTIVE_TRIANGLES, 0);
    object
}

// Typed from 00a92430
/// `NiTriStripsDynamicData::IsEqual` (Xbox PDB; `thiscall`, the other data):
/// `NiTriStripsData::IsEqual` and both active counts equal.
pub fn dynamic_is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    if !typed_call!(FAMILY, 0x00a7_5f80, data_is_equal(e, this, other)) {
        return false;
    }
    half(e, this, ACTIVE_VERTICES) == half(e, other, ACTIVE_VERTICES)
        && half(e, this, ACTIVE_TRIANGLES) == half(e, other, ACTIVE_TRIANGLES)
}

// Typed from 00a92480
/// `NiTriStripsDynamicData::SetActiveVertexCount` (Xbox PDB; `thiscall`): the low 16 bits of the
/// word as the active vertex count.
pub fn set_active_vertex_count(e: &mut Engine, this: Ptr, count: u32) {
    set_half(e, this, ACTIVE_VERTICES, low_u16(count));
}

// Typed from 00a92490
/// `NiTriStripsDynamicData::SetActiveTriangleCount` (Xbox PDB; `thiscall`, 16 bits): the active
/// triangle count, and with strips (the count read first) the first strip's length too.
pub fn set_active_triangle_count(e: &mut Engine, this: Ptr, count: u16) {
    let strips = half(e, this, STRIPS);
    set_half(e, this, ACTIVE_TRIANGLES, count);
    if strips != 0 {
        let lengths = word(e, this, STRIP_LENGTHS);
        e.mem.set_u16(lengths, count);
    }
}

// Typed from 00a924b0
/// `NiTriStripsDynamicData`'s deleting destructor (Xbox PDB; `thiscall`, the flags):
/// `NiTriStripsData`'s destructor, and for bit 0 the 0x54-byte block released. Answers `this`.
pub fn dynamic_data_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x00a7_6040, data_drop(e, this));
    if flags & 1 != 0 {
        free_sized(e, this.addr(), DYNAMIC_SIZE);
    }
    this
}

/// The two active counts (+0x50, +0x52) moved through the stream's input or output (`which`), two
/// bytes each, the stream's field read again for each; the component size word is the stream
/// argument's own stack slot.
fn transfer_active_counts(e: &mut Engine, which: (u32, u32), this: Ptr, stream: u32) {
    e.with_stack(4, |e, size_word| {
        let size_word = size_word.addr();
        for field in [ACTIVE_VERTICES, ACTIVE_TRIANGLES] {
            let at = this.addr().wrapping_add(field);
            transfer(e, which, stream, at, (2, 1), size_word);
        }
    });
}

// Typed from 00a924d0
/// `NiTriStripsDynamicData::LoadBinary` (Xbox PDB; `thiscall`, the stream):
/// `NiTriStripsData::LoadBinary`, then the active vertex and triangle counts, two bytes each.
pub fn dynamic_load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    typed_call!(FAMILY, 0x00a7_61c0, data_load_binary(e, this, stream));
    transfer_active_counts(e, READ, this, stream.addr());
}

// Typed from 00a92530
/// `NiTriStripsDynamicData::SaveBinary` (Xbox PDB; `thiscall`, the stream):
/// `NiTriStripsData::SaveBinary`, then the active vertex and triangle counts, two bytes each.
pub fn dynamic_save_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    typed_call!(FAMILY, 0x00a7_6340, data_save_binary(e, this, stream));
    transfer_active_counts(e, WRITE, this, stream.addr());
}

// Typed from 00a92590
/// `NiTriStripsDynamicData::GetViewerStrings` (Xbox PDB; `thiscall`, the viewer-string array):
/// `NiTriStripsData::GetViewerStrings`, then the class heading, `"m_usActiveVertices"` and
/// `"m_usActiveTriangles"` with their counts.
pub fn dynamic_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    typed_call!(FAMILY, 0x00a7_6430, data_viewer_strings(e, this, strings));
    let strings = strings.addr();
    e.with_stack(4, |e, slot| {
        let slot = slot.addr();
        let text = heading(e, DYNAMIC_RTTI);
        add_viewer_string(e, strings, slot, text);
        for (name, field) in [
            (TEXT_ACTIVE_VERTICES, ACTIVE_VERTICES),
            (TEXT_ACTIVE_TRIANGLES, ACTIVE_TRIANGLES),
        ] {
            let count = half(e, this, field);
            let text = of_unsigned_short(e, name, count);
            add_viewer_string(e, strings, slot, text);
        }
    });
}

/// The bits of `minuend - subtrahend` of two floats as `FLD`, `FSUB dword`, `FSTP dword` make
/// them.
fn float_difference(minuend: u32, subtrahend: u32) -> u32 {
    x87_store32(x87_sub(x87_load32(minuend), x87_m32(subtrahend)))
}

/// The stored float at `at` plus `value` (`FLD` it, then `FADD ST0,STi` or `FADDP`), stored.
fn add_stored_first(e: &mut Engine, at: u32, value: f64) {
    let sum = x87_add(x87_load32(e.mem.u32(at)), value);
    e.mem.set_u32(at, x87_store32(sum));
}

/// One triangle of distinct indices: the cross product of the edges `v1 - v0` and `v2 - v1` (each
/// difference and product term stored as a float, the product in a local), scaled by `00525340`
/// and added to the three corners' normals in the exe's operand forms.
fn add_triangle_normal(e: &mut Engine, this: Ptr, first: u16, second: u16, third: u16) {
    let vertices = word(e, this, VERTICES);
    let at = |e: &Engine, index: u16, axis: u32| {
        e.mem
            .u32(vertices.wrapping_add(u32::from(index) * 12 + axis * 4))
    };
    let a = [0u32, 1, 2].map(|axis| float_difference(at(e, second, axis), at(e, first, axis)));
    let b = [0u32, 1, 2].map(|axis| float_difference(at(e, third, axis), at(e, second, axis)));
    let [ax, ay, az] = a.map(x87_load32);
    let [bx, by, bz] = b.map(x87_load32);
    e.with_stack(12, |e, local| {
        let n = local.addr();
        let terms = [
            x87_sub(x87_mul(bz, ay), x87_mul(by, az)),
            x87_sub(x87_mul(az, bx), x87_mul(bz, ax)),
            x87_sub(x87_mul(ax, by), x87_mul(bx, ay)),
        ];
        for (offset, term) in [0u32, 4, 8].into_iter().zip(terms) {
            e.mem.set_u32(n + offset, x87_store32(term));
        }
        e.call(SCALE_TO_UNIT, &args![n]);
        let normals = word(e, this, NORMALS);
        let entry = |index: u16| normals.wrapping_add(u32::from(index) * 12);
        let [nx, ny, nz] = [0u32, 4, 8].map(|offset| x87_load32(e.mem.u32(n + offset)));
        // The first and second corners: each component loaded, the local's added.
        for corner in [first, second] {
            let at = entry(corner);
            for (offset, value) in [(0u32, nx), (4, ny), (8, nz)] {
                add_stored_first(e, at + offset, value);
            }
        }
        // The third: `FADDP ST3,ST0` for x (the local's value first), `FADD dword` for y and z.
        let at = entry(third);
        let sum = x87_add(nx, x87_load32(e.mem.u32(at)));
        e.mem.set_u32(at, x87_store32(sum));
        for (offset, value) in [(4u32, ny), (8, nz)] {
            let sum = x87_add(value, x87_m32(e.mem.u32(at + offset)));
            e.mem.set_u32(at + offset, x87_store32(sum));
        }
    });
}

// Typed from 00a8ab40
/// `NiTriStripsData::CalculateNormals` (Xbox PDB; `thiscall`): the normals made sure of
/// (`CreateNormals(1)`, `geometry`); for each triangle of each strip (entries `j - 2`, `j - 1`,
/// `j`, the last two swapped on odd `j`) whose three indices differ, the cross product of its
/// edges, scaled and added to the three normals; then `NiPoint3::UnitizeVectors` on all the
/// normals and `MarkAsChanged(2)` (`particles`). The counts are read again on every pass, as the
/// exe does.
pub fn calculate_normals(e: &mut Engine, this: Ptr) {
    typed_call!(
        geometry::FAMILY,
        0x00a6_69f0,
        geometry::lifecycle::create_normals(e, this, 1)
    );
    let mut cursor = word(e, this, STRIP_LISTS);
    let mut strip = 0u16;
    while strip < half(e, this, STRIPS) {
        let length_at = u32::from(strip) * 2;
        let length = |e: &Engine| {
            e.mem
                .u16(word(e, this, STRIP_LENGTHS).wrapping_add(length_at))
        };
        let mut j = 2u16;
        while j < length(e) {
            let index = |e: &Engine, back: u32| {
                let at = cursor.wrapping_add(u32::from(j) * 2).wrapping_sub(back * 2);
                e.mem.u16(at)
            };
            let first = index(e, 2);
            let (second, third) = if j & 1 == 0 {
                (index(e, 1), index(e, 0))
            } else {
                (index(e, 0), index(e, 1))
            };
            if first != second && second != third && third != first {
                add_triangle_normal(e, this, first, second, third);
            }
            j = j.wrapping_add(1);
        }
        let length = u32::from(length(e));
        strip = strip.wrapping_add(1);
        cursor = cursor.wrapping_add(length * 2);
    }
    let normals = word(e, this, NORMALS);
    let count = u32::from(half(e, this, VERTEX_COUNT));
    e.call(UNITIZE_VECTORS, &args![normals, count, 0xcu32]);
    typed_call!(
        particles::FAMILY,
        0x00a6_7090,
        particles::data::mark_as_changed(e, this, 2)
    );
}
