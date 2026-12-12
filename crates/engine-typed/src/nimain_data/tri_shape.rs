// SPDX-License-Identifier: GPL-3.0-only
//! `NiTriShapeData` and `NiTriShapeDynamicData` (Xbox PDB source units `nitrishapedata`,
//! `nitrishapedata_xenon` and `nitrishapedynamicdata`): the triangle list geometry data (0x58
//! bytes, an `NiTriBasedGeomData`: the triangle count +0x40, the list length +0x44, the 16-bit
//! index list +0x48, the shared normals +0x4C with their count +0x50 and memory blocks +0x54) and
//! its dynamic form (0x5C bytes: the active vertex and triangle counts +0x58 and +0x5A). Their
//! constructors, destructors, triangle setters and getters, comparison, binary load and save,
//! viewer strings and the normals' calculation.
//!
//! Each is typed from its translation in `engine-gamebryo`'s `units/nimain`. The normals'
//! calculation does its x87 arithmetic in the exe's order and operand order, each partial result
//! stored as a float where the exe stores it. `NiTriBasedGeomData`'s functions, the Ni and memory
//! manager allocators and the stream's functions are untyped and go by address; the sized
//! release (`crt`), the array constructor (`dispatch`), the normals' creation (`geometry`), the
//! change mark (`particles`) and the members of this family go through `typed_call!`.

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
/// `NiTriBasedGeomData::m_usTriangles` (+0x40); `NiTriShapeData`'s `m_uiTriListLength` (+0x44),
/// `m_pusTriList` (+0x48), `m_pkSharedNormals` (+0x4C), `m_usSharedNormalsArraySize` (+0x50) and
/// `m_pkSNAMemoryBlocks` (+0x54).
const TRIANGLES: u32 = 0x40;
const TRI_LIST_LENGTH: u32 = 0x44;
const TRI_LIST: u32 = 0x48;
const SHARED_NORMALS: u32 = 0x4c;
const SHARED_NORMALS_SIZE: u32 = 0x50;
const MEMORY_BLOCKS: u32 = 0x54;
/// `NiTriShapeDynamicData`'s `m_usActiveVertices` (+0x58) and `m_usActiveTriangles` (+0x5A).
const ACTIVE_VERTICES: u32 = 0x58;
const ACTIVE_TRIANGLES: u32 = 0x5a;

/// The vtables, `NiRTTI` records and sizes of the two classes.
const SHAPE_VTABLE: u32 = 0x0109_dac4;
const SHAPE_RTTI: u32 = 0x011f_4a88;
const SHAPE_SIZE: u32 = 0x58;
const DYNAMIC_VTABLE: u32 = 0x0109_e32c;
const DYNAMIC_RTTI: u32 = 0x011f_5af4;
const DYNAMIC_SIZE: u32 = 0x5c;

/// `NiTriBasedGeomData` (unit `nitribasedgeomdata`, `thiscall`): the constructor (`00a8a970`), the
/// constructor with data (`00a8a920`, eight words), the destructor body (`00a8a990`), `IsEqual`
/// (`00a8a9c0`), `LoadBinary` (`00a8aa30`), `SaveBinary` (`00a8aa70`) and `GetViewerStrings`
/// (`00a8aab0`).
const BASE_NEW: u32 = 0x00a8_a970;
const BASE_NEW_WITH_DATA: u32 = 0x00a8_a920;
const BASE_DROP: u32 = 0x00a8_a990;
const BASE_IS_EQUAL: u32 = 0x00a8_a9c0;
const BASE_LOAD_BINARY: u32 = 0x00a8_aa30;
const BASE_SAVE_BINARY: u32 = 0x00a8_aa70;
const BASE_VIEWER_STRINGS: u32 = 0x00a8_aab0;
/// The Ni allocator's allocate and free (`00aa1070`, `00aa10f0`; `cdecl`, one word).
const NI_ALLOCATE: u32 = 0x00aa_1070;
const NI_FREE: u32 = 0x00aa_10f0;
/// The memory manager (`011f6238`) and its allocate and free (`00aa3e40`, `00aa4060`;
/// `thiscall`, one word).
const MEMORY_MANAGER: u32 = 0x011f_6238;
const MEMORY_ALLOCATE: u32 = 0x00aa_3e40;
const MEMORY_FREE: u32 = 0x00aa_4060;
/// `NiStream::m_uiNifFileVersion` (+0xD8) and the version from which the list's presence byte
/// is in the file (10.0.1.17).
const STREAM_VERSION: u32 = 0xd8;
const VERSION_LIST_PRESENCE: u32 = 0x0a00_0111;
/// `"m_uiTriListLength"`, `"m_pusTriList"`, `"m_usActiveVertices"` and `"m_usActiveTriangles"`.
const TEXT_TRI_LIST_LENGTH: u32 = 0x0109_db88;
const TEXT_TRI_LIST: u32 = 0x0109_db78;
const TEXT_ACTIVE_VERTICES: u32 = 0x0109_e3f4;
const TEXT_ACTIVE_TRIANGLES: u32 = 0x0109_e3e0;
/// The data's vtable slots for the triangle count to walk (+0xA8) and the vertex count to
/// unitize (+0x90): `GetActiveTriangleCount` and `GetActiveVertexCount` (`thiscall`, 16 bits).
const SLOT_ACTIVE_TRIANGLES: u32 = 0xa8;
const SLOT_ACTIVE_VERTICES: u32 = 0x90;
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

/// A new shared-normal memory block (`SNAMemBlock`, 0x14 bytes from the memory manager) of
/// `entries` 16-bit entries (`00aa1070`): its memory as start and cursor (+0, +4), the size and
/// free count (+8, +0xC), no next block (+0x10). Null when the memory manager has none.
fn new_memory_block(e: &mut Engine, entries: u32) -> u32 {
    let block = e
        .call(MEMORY_ALLOCATE, &args![MEMORY_MANAGER, 0x14u32])
        .u32();
    if block == 0 {
        return 0;
    }
    let memory = e.call(NI_ALLOCATE, &args![entries.wrapping_mul(2)]).u32();
    e.mem.set_u32(block, memory);
    e.mem.set_u32(block + 4, memory);
    e.mem.set_u32(block + 8, entries);
    e.mem.set_u32(block + 0xc, entries);
    e.mem.set_u32(block + 0x10, 0);
    block
}

// Typed from 00a7b630
/// `NiTriShapeData::NiTriShapeData` (Xbox PDB; `thiscall`, nine words): `NiTriBasedGeomData`'s
/// constructor with the first eight, then the index list (the ninth), no shared normals or memory
/// blocks, the vtable, three times the triangle count as the list length and no shared normals
/// count. Answers `this`.
#[allow(clippy::too_many_arguments)]
pub fn shape_data_new(
    e: &mut Engine,
    this: Ptr,
    vertex_count: u32,
    vertices: u32,
    normals: u32,
    colors: u32,
    textures: u32,
    texture_sets: u32,
    data_flags: u32,
    triangle_count: u32,
    triangles: u32,
) -> Ptr {
    e.call(
        BASE_NEW_WITH_DATA,
        &args![
            this,
            vertex_count,
            vertices,
            normals,
            colors,
            textures,
            texture_sets,
            data_flags,
            triangle_count
        ],
    );
    let length = u32::from(half(e, this, TRIANGLES)) * 3;
    set_word(e, this, TRI_LIST, triangles);
    set_word(e, this, SHARED_NORMALS, 0);
    set_word(e, this, MEMORY_BLOCKS, 0);
    set_word(e, this, 0, SHAPE_VTABLE);
    set_word(e, this, TRI_LIST_LENGTH, length);
    set_half(e, this, SHARED_NORMALS_SIZE, 0);
    this
}

// Typed from 00a7b690
/// `NiTriShapeData::NiTriShapeData` without data (Xbox PDB; `thiscall`): `NiTriBasedGeomData`'s
/// constructor, then no list length, list, shared normals or memory blocks, the vtable and no
/// shared normals count, in the exe's order. Answers `this`.
pub fn shape_data_new_empty(e: &mut Engine, this: Ptr) -> Ptr {
    e.call(BASE_NEW, &args![this]);
    set_word(e, this, TRI_LIST_LENGTH, 0);
    set_word(e, this, TRI_LIST, 0);
    set_word(e, this, SHARED_NORMALS, 0);
    set_word(e, this, MEMORY_BLOCKS, 0);
    set_word(e, this, 0, SHAPE_VTABLE);
    set_half(e, this, SHARED_NORMALS_SIZE, 0);
    this
}

// Typed from 00a7b6c0
/// Unnamed (`NiTriShapeData`'s triangle replacement; `thiscall`, the count and the list): the
/// old list freed (`00aa10f0`) when it is set and not the new one, then the 16-bit triangle
/// count, the list and three times the count as the list length.
pub fn replace_triangles(e: &mut Engine, this: Ptr, count: u32, list: u32) {
    let old = word(e, this, TRI_LIST);
    if list != old && old != 0 {
        e.call(NI_FREE, &args![old]);
    }
    let count = low_u16(count);
    set_half(e, this, TRIANGLES, count);
    set_word(e, this, TRI_LIST, list);
    set_word(e, this, TRI_LIST_LENGTH, u32::from(count) * 3);
}

// Typed from 00a7b700
/// Unnamed (`NiTriShapeData`'s triangle setter; `thiscall`, the count and the list): the 16-bit
/// triangle count, three times it as the list length, and the list, the old one kept.
pub fn set_triangles(e: &mut Engine, this: Ptr, count: u32, list: u32) {
    let count = low_u16(count);
    set_half(e, this, TRIANGLES, count);
    set_word(e, this, TRI_LIST_LENGTH, u32::from(count) * 3);
    set_word(e, this, TRI_LIST, list);
}

// Typed from 00a7b720
/// `NiTriShapeData::GetTriangleIndices` (Xbox PDB; `thiscall`, the triangle and three out
/// pointers): the three 16-bit indices of the triangle (its low 16 bits) into the three.
pub fn triangle_indices(
    e: &mut Engine,
    this: Ptr,
    triangle: u32,
    first: Ptr,
    second: Ptr,
    third: Ptr,
) {
    let index = u32::from(low_u16(triangle)) * 3;
    for (offset, out) in [(0u32, first), (1, second), (2, third)] {
        let list = word(e, this, TRI_LIST);
        let value = e.mem.u16(list.wrapping_add((index + offset) * 2));
        e.mem.set_u16(out.addr(), value);
    }
}

// Typed from 00a7b760
/// `NiTriShapeData::GetStripData` (Xbox PDB; `thiscall`, four out pointers): the triangle count
/// as the strip count (16 bits), no strip lengths, the list and three times the triangle count
/// as its length.
pub fn shape_strip_data(
    e: &mut Engine,
    this: Ptr,
    strips: u32,
    strip_lengths: u32,
    list: u32,
    length: u32,
) {
    let triangles = half(e, this, TRIANGLES);
    e.mem.set_u16(strips, triangles);
    e.mem.set_u32(strip_lengths, 0);
    let triangle_list = word(e, this, TRI_LIST);
    e.mem.set_u32(list, triangle_list);
    let triangles = u32::from(half(e, this, TRIANGLES));
    e.mem.set_u32(length, triangles * 3);
}

// Typed from 00a7b7e0
/// `NiTriShapeData::IsEqual` (Xbox PDB; `thiscall`, the other data): `NiTriBasedGeomData::IsEqual`
/// (its low byte), the same list length, and the two lists equal over twice the length in bytes
/// (the exe's inline `memcmp`: four bytes at a time, then single bytes).
pub fn shape_is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    if e.call(BASE_IS_EQUAL, &args![this, other]).u32() & 0xff == 0 {
        return false;
    }
    let length = word(e, this, TRI_LIST_LENGTH);
    if length != word(e, other, TRI_LIST_LENGTH) {
        return false;
    }
    let mut theirs = word(e, other, TRI_LIST);
    let mut mine = word(e, this, TRI_LIST);
    let mut bytes = length.wrapping_add(length);
    while bytes >= 4 {
        if e.mem.u32(mine) != e.mem.u32(theirs) {
            return false;
        }
        bytes -= 4;
        theirs = theirs.wrapping_add(4);
        mine = mine.wrapping_add(4);
    }
    (0..bytes).all(|i| e.mem.u8(theirs.wrapping_add(i)) == e.mem.u8(mine.wrapping_add(i)))
}

// Typed from 00a7b870
/// Unnamed (the element constructor of the shared normals' array, which `LoadBinary` hands to the
/// array constructor; `thiscall`): an 8-byte entry with no count (+0, 16 bits) and no list (+4).
/// Answers `this`.
pub fn shared_normals_entry_new(e: &mut Engine, this: Ptr) -> Ptr {
    set_half(e, this, 0, 0);
    set_word(e, this, 4, 0);
    this
}

// Typed from 00a7b880
/// Unnamed (the deleting destructor of a shared-normal memory block, `SNAMemBlock`; `thiscall`,
/// the flags): its memory freed (`00aa10f0`), the next block deleted the same way (flags 1), and
/// for bit 0 the block given back to the memory manager. Answers `this`.
pub fn memory_block_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    let memory = word(e, this, 0);
    e.call(NI_FREE, &args![memory]);
    let next = word(e, this, 0x10);
    if next != 0 {
        // The exe's call of itself: a plain call, as the whole family is on or off together.
        memory_block_delete(e, Ptr::new(next), 1);
    }
    if flags & 1 != 0 {
        e.call(MEMORY_FREE, &args![MEMORY_MANAGER, this]);
    }
    this
}

// Typed from 00a7b8c0
/// `NiTriShapeData::~NiTriShapeData` (Xbox PDB; `thiscall`): the vtable, the list freed when set;
/// with memory blocks the first block's memory freed, the chain after it deleted and the block
/// given back; the shared normals given back (null included), then `NiTriBasedGeomData`'s
/// destructor body.
pub fn shape_data_drop(e: &mut Engine, this: Ptr) {
    let list = word(e, this, TRI_LIST);
    set_word(e, this, 0, SHAPE_VTABLE);
    if list != 0 {
        e.call(NI_FREE, &args![list]);
    }
    let blocks = word(e, this, MEMORY_BLOCKS);
    if blocks != 0 {
        let memory = e.mem.u32(blocks);
        e.call(NI_FREE, &args![memory]);
        let next = e.mem.u32(blocks + 0x10);
        if next != 0 {
            typed_call!(
                FAMILY,
                0x00a7_b880,
                memory_block_delete(e, Ptr::new(next), 1)
            );
        }
        e.call(MEMORY_FREE, &args![MEMORY_MANAGER, blocks]);
    }
    let shared = word(e, this, SHARED_NORMALS);
    e.call(MEMORY_FREE, &args![MEMORY_MANAGER, shared]);
    e.call(BASE_DROP, &args![this]);
}

// Typed from 00a7b920
/// `NiTriShapeData`'s deleting destructor (Xbox PDB; `thiscall`, the flags): the destructor, and
/// for bit 0 the 0x58-byte block released. Answers `this`.
pub fn shape_data_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x00a7_b8c0, shape_data_drop(e, this));
    if flags & 1 != 0 {
        free_sized(e, this.addr(), SHAPE_SIZE);
    }
    this
}

// Typed from 00a7b940
/// `NiTriShapeData::LoadBinary` (Xbox PDB; `thiscall`, the stream). After
/// `NiTriBasedGeomData::LoadBinary`: the list length; from 10.0.1.17 a presence byte (into the
/// stream argument's own slot; present always before); a present, non-empty list allocated (two
/// bytes an index) and read. Then the shared normals count; when not zero their array (8 bytes an
/// entry, built by the array constructor with `00a7b870`) and a first memory block of that many
/// entries, then per entry a 16-bit count and, when not zero, that many indices read into the
/// first block with room (a new block of twice the head block's size goes in front when none
/// has); the entry keeps the count and list (both 0 for an empty one).
pub fn shape_load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let stream = stream.addr();
    e.call(BASE_LOAD_BINARY, &args![this, stream]);
    // Locals: +0 the stream argument's own slot, +4 the entry count read, +8 the component size of
    // the first reads, +0xC the loop index, +0x10 the component size in the loop.
    e.with_stack(0x14, |e, locals| {
        let l = locals.addr();
        let argument = l;
        e.mem.set_u32(argument, stream);
        let length_field = this.addr().wrapping_add(TRI_LIST_LENGTH);
        transfer(e, READ, stream, length_field, (4, 1), l + 8);
        if e.mem.u32(stream.wrapping_add(STREAM_VERSION)) >= VERSION_LIST_PRESENCE {
            transfer(e, READ, stream, argument, (1, 1), l + 8);
        } else {
            e.mem.set_u8(argument, 1);
        }
        if e.mem.u8(argument) != 0 {
            let length = word(e, this, TRI_LIST_LENGTH);
            if length != 0 {
                let list = e.call(NI_ALLOCATE, &args![length.wrapping_mul(2)]).u32();
                let bytes = word(e, this, TRI_LIST_LENGTH).wrapping_mul(2);
                set_word(e, this, TRI_LIST, list);
                transfer_bytes(e, READ, stream, list, (bytes, 2), l + 8);
            }
        }
        let size_field = this.addr().wrapping_add(SHARED_NORMALS_SIZE);
        transfer(e, READ, stream, size_field, (2, 1), l + 8);
        let count = u32::from(half(e, this, SHARED_NORMALS_SIZE));
        if count == 0 {
            return;
        }
        // `operator new[]`'s size: an overflowing count asks for everything.
        let bytes = count.saturating_mul(8);
        let array = e.call(MEMORY_ALLOCATE, &args![MEMORY_MANAGER, bytes]).u32();
        if array != 0 {
            typed_call!(
                dispatch::FAMILY,
                0x0040_1050,
                dispatch::math::construct_array(e, array, 8, count.cast_signed(), 0x00a7_b870)
            );
        }
        set_word(e, this, SHARED_NORMALS, array);
        let entries = u32::from(half(e, this, SHARED_NORMALS_SIZE));
        let first = new_memory_block(e, entries);
        set_word(e, this, MEMORY_BLOCKS, first);
        let mut index = 0u16;
        while index < half(e, this, SHARED_NORMALS_SIZE) {
            transfer(e, READ, stream, l + 4, (2, 1), l + 0x10);
            let mut entry_count = e.mem.u16(l + 4);
            let mut cursor = 0u32;
            if entry_count != 0 {
                let mut block = word(e, this, MEMORY_BLOCKS);
                while block != 0 && u32::from(entry_count) > e.mem.u32(block + 0xc) {
                    block = e.mem.u32(block + 0x10);
                }
                if block == 0 {
                    let head = word(e, this, MEMORY_BLOCKS);
                    let size = e.mem.u32(head + 8).wrapping_mul(2);
                    block = new_memory_block(e, size);
                    let head = word(e, this, MEMORY_BLOCKS);
                    e.mem.set_u32(block + 0x10, head);
                    entry_count = e.mem.u16(l + 4);
                    set_word(e, this, MEMORY_BLOCKS, block);
                }
                cursor = e.mem.u32(block + 4);
                let free = e.mem.u32(block + 0xc).wrapping_sub(u32::from(entry_count));
                e.mem.set_u32(block + 0xc, free);
                let taken = u32::from(e.mem.u16(l + 4));
                e.mem.set_u32(block + 4, cursor.wrapping_add(taken * 2));
                let bytes = u32::from(e.mem.u16(l + 4)) * 2;
                transfer_bytes(e, READ, stream, cursor, (bytes, 2), l + 0x10);
                entry_count = e.mem.u16(l + 4);
            }
            let shared = word(e, this, SHARED_NORMALS);
            let slot = shared.wrapping_add(u32::from(index) * 8);
            let (count, list) = if entry_count != 0 && cursor != 0 {
                (entry_count, cursor)
            } else {
                (0, 0)
            };
            e.mem.set_u32(slot + 4, list);
            index = index.wrapping_add(1);
            e.mem.set_u16(slot, count);
        }
    });
}

// Typed from 00a7bbe0
/// `NiTriShapeData::SaveBinary` (Xbox PDB; `thiscall`, the stream). After
/// `NiTriBasedGeomData::SaveBinary`: the list length, a presence byte for the list (in the stream
/// argument's own slot) and the list when present, the shared normals count, then per entry its
/// 16-bit count (from a local word) and that many indices.
pub fn shape_save_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let stream = stream.addr();
    e.call(BASE_SAVE_BINARY, &args![this, stream]);
    // Locals: +0 the stream argument's own slot, +4 the entry count written, +8 the component
    // size, +0xC the component size in the loop.
    e.with_stack(0x10, |e, locals| {
        let l = locals.addr();
        let argument = l;
        e.mem.set_u32(argument, stream);
        let length_field = this.addr().wrapping_add(TRI_LIST_LENGTH);
        transfer(e, WRITE, stream, length_field, (4, 1), l + 8);
        let present = word(e, this, TRI_LIST) != 0;
        e.mem.set_u8(argument, u8::from(present));
        transfer(e, WRITE, stream, argument, (1, 1), l + 8);
        if e.mem.u8(argument) != 0 {
            let bytes = word(e, this, TRI_LIST_LENGTH).wrapping_mul(2);
            let list = word(e, this, TRI_LIST);
            transfer_bytes(e, WRITE, stream, list, (bytes, 2), l + 8);
        }
        let size_field = this.addr().wrapping_add(SHARED_NORMALS_SIZE);
        transfer(e, WRITE, stream, size_field, (2, 1), l + 8);
        let mut index = 0u16;
        while index < half(e, this, SHARED_NORMALS_SIZE) {
            let offset = u32::from(index) * 8;
            let shared = word(e, this, SHARED_NORMALS);
            let count = u32::from(e.mem.u16(shared.wrapping_add(offset)));
            e.mem.set_u32(l + 4, count);
            transfer(e, WRITE, stream, l + 4, (2, 1), l + 0xc);
            let count = e.mem.u16(l + 4);
            if count != 0 {
                let shared = word(e, this, SHARED_NORMALS);
                let indices = e.mem.u32(shared.wrapping_add(offset) + 4);
                let bytes = u32::from(count) * 2;
                transfer_bytes(e, WRITE, stream, indices, (bytes, 2), l + 0xc);
            }
            index = index.wrapping_add(1);
        }
    });
}

// Typed from 00a7bd60
/// `NiTriShapeData::GetViewerStrings` (Xbox PDB; `thiscall`, the viewer-string array):
/// `NiTriBasedGeomData::GetViewerStrings`, then the class heading, `"m_uiTriListLength"` with the
/// list length and `"m_pusTriList"` with the list's address.
pub fn shape_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    e.call(BASE_VIEWER_STRINGS, &args![this, strings]);
    let strings = strings.addr();
    e.with_stack(4, |e, slot| {
        let slot = slot.addr();
        let text = heading(e, SHAPE_RTTI);
        add_viewer_string(e, strings, slot, text);
        let length = word(e, this, TRI_LIST_LENGTH);
        let name = Ptr::new(TEXT_TRI_LIST_LENGTH);
        let text = typed_call!(
            FAMILY,
            0x00a7_d510,
            viewer_strings::of_unsigned(e, name, length)
        );
        add_viewer_string(e, strings, slot, text.addr());
        let list = word(e, this, TRI_LIST);
        let name = Ptr::new(TEXT_TRI_LIST);
        let text = typed_call!(
            FAMILY,
            0x00a7_d5a0,
            viewer_strings::of_pointer(e, name, list)
        );
        add_viewer_string(e, strings, slot, text.addr());
    });
}

/// The bits of `minuend - subtrahend` of two floats as `FLD`, `FSUB dword`, `FSTP dword` make
/// them.
fn float_difference(minuend: u32, subtrahend: u32) -> u32 {
    x87_store32(x87_sub(x87_load32(minuend), x87_m32(subtrahend)))
}

/// The form of one x87 addition of a normal's component to a stored float: the stored float
/// loaded first (`FLD`, then `FADD ST0,STi` or `FADDP`), or the component first with the stored
/// float as the memory operand (`FLD STi`, `FADD dword`).
#[derive(Clone, Copy)]
enum Add {
    StoredFirst,
    ComponentFirst,
}

/// The normal added to the float triple at `at`, each component in its form.
fn add_normal(e: &mut Engine, at: u32, normal: [f64; 3], forms: [Add; 3]) {
    for ((offset, value), form) in [0u32, 4, 8].into_iter().zip(normal).zip(forms) {
        let at = at.wrapping_add(offset);
        let sum = match form {
            Add::StoredFirst => x87_add(x87_load32(e.mem.u32(at)), value),
            Add::ComponentFirst => x87_add(value, x87_m32(e.mem.u32(at))),
        };
        e.mem.set_u32(at, x87_store32(sum));
    }
}

/// The normal added to every vertex the shared-normal entry of `vertex` lists, from the list's
/// last index to its first.
fn add_to_shared(e: &mut Engine, this: Ptr, vertex: u16, normal: [f64; 3], forms: [Add; 3]) {
    let entry = word(e, this, SHARED_NORMALS).wrapping_add(u32::from(vertex) * 8);
    let mut count = e.mem.u16(entry);
    if count == 0 {
        return;
    }
    let mut at = e.mem.u32(entry + 4).wrapping_add(u32::from(count) * 2);
    while count != 0 {
        let index = u32::from(e.mem.u16(at.wrapping_sub(2)));
        let normals = word(e, this, NORMALS);
        at = at.wrapping_sub(2);
        count -= 1;
        add_normal(e, normals.wrapping_add(index * 12), normal, forms);
    }
}

// Typed from 00a8ed40
/// `NiTriShapeData::CalculateNormals` (Xbox PDB; `thiscall`): the normals made sure of
/// (`CreateNormals(1)`, `geometry`); for each triangle its slot +0xA8 counts, the cross product of
/// the edges `v1 - v0` and `v2 - v1` (each difference and product term stored as a float, the
/// product in a local), scaled by `00525340` and added to the three corners' normals; with shared
/// normals whose count is the vertex count, also to every vertex in each corner's shared list.
/// Then `NiPoint3::UnitizeVectors` on the normals (the count from slot +0x90) and
/// `MarkAsChanged(2)` (`particles`).
pub fn calculate_normals(e: &mut Engine, this: Ptr) {
    use Add::{ComponentFirst, StoredFirst};
    typed_call!(
        geometry::FAMILY,
        0x00a6_69f0,
        geometry::lifecycle::create_normals(e, this, 1)
    );
    let triangles = low_u16(e.vcall(this.addr(), SLOT_ACTIVE_TRIANGLES, &args![]).u32());
    let mut cursor = word(e, this, TRI_LIST);
    for _ in 0..triangles {
        let corners = [0u32, 2, 4].map(|offset| e.mem.u16(cursor.wrapping_add(offset)));
        cursor = cursor.wrapping_add(6);
        let vertices = word(e, this, VERTICES);
        let at = |e: &Engine, index: u16, axis: u32| {
            e.mem
                .u32(vertices.wrapping_add(u32::from(index) * 12 + axis * 4))
        };
        let [first, second, third] = corners;
        let a = [0u32, 1, 2].map(|axis| float_difference(at(e, second, axis), at(e, first, axis)));
        let b = [0u32, 1, 2].map(|axis| float_difference(at(e, third, axis), at(e, second, axis)));
        let [ax, ay, az] = a.map(x87_load32);
        let [bx, by, bz] = b.map(x87_load32);
        let normal = e.with_stack(12, |e, local| {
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
            [0u32, 4, 8].map(|offset| x87_load32(e.mem.u32(n + offset)))
        });
        let normals =
            |e: &Engine, index: u16| word(e, this, NORMALS).wrapping_add(u32::from(index) * 12);
        let at = normals(e, first);
        add_normal(e, at, normal, [StoredFirst, ComponentFirst, StoredFirst]);
        let at = normals(e, second);
        add_normal(e, at, normal, [StoredFirst, ComponentFirst, StoredFirst]);
        let at = normals(e, third);
        add_normal(e, at, normal, [StoredFirst, StoredFirst, ComponentFirst]);
        if word(e, this, SHARED_NORMALS) != 0
            && half(e, this, SHARED_NORMALS_SIZE) == half(e, this, VERTEX_COUNT)
        {
            let forms = [StoredFirst, StoredFirst, StoredFirst];
            add_to_shared(e, this, first, normal, forms);
            let forms = [ComponentFirst, StoredFirst, ComponentFirst];
            add_to_shared(e, this, second, normal, forms);
            let forms = [StoredFirst, ComponentFirst, StoredFirst];
            add_to_shared(e, this, third, normal, forms);
        }
    }
    let count = u32::from(low_u16(
        e.vcall(this.addr(), SLOT_ACTIVE_VERTICES, &args![]).u32(),
    ));
    let normals = word(e, this, NORMALS);
    e.call(UNITIZE_VECTORS, &args![normals, count, 0xcu32]);
    typed_call!(
        particles::FAMILY,
        0x00a6_7090,
        particles::data::mark_as_changed(e, this, 2)
    );
}

// Typed from 00a816a0
/// `NiTriShapeDynamicData::NiTriShapeDynamicData` (Xbox PDB; `thiscall`, eleven words: the vertex
/// count, the vertex, normal, colour and texture arrays, the texture-set count, the normals'
/// method, the triangle count, the list, the active vertex and active triangle counts):
/// `NiTriShapeData`'s constructor with the active vertex count, the four arrays, the texture-set
/// count, the method, the active triangle count and the list; then the triangle count, the active
/// triangle and vertex counts (16 bits each), the vtable, the vertex count (16 bits) and three
/// times the triangle count as the list length. Answers `this`.
#[allow(clippy::too_many_arguments)]
pub fn dynamic_data_new(
    e: &mut Engine,
    this: Ptr,
    vertices: u32,
    vertex: u32,
    normal: u32,
    colour: u32,
    texture: u32,
    texture_sets: u32,
    method: u32,
    triangles: u32,
    list: u32,
    active_vertices: u32,
    active_triangles: u32,
) -> Ptr {
    typed_call!(
        FAMILY,
        0x00a7_b630,
        shape_data_new(
            e,
            this,
            active_vertices,
            vertex,
            normal,
            colour,
            texture,
            texture_sets,
            method,
            active_triangles,
            list
        )
    );
    let triangles = low_u16(triangles);
    set_half(e, this, TRIANGLES, triangles);
    set_half(e, this, ACTIVE_TRIANGLES, low_u16(active_triangles));
    set_half(e, this, ACTIVE_VERTICES, low_u16(active_vertices));
    set_word(e, this, 0, DYNAMIC_VTABLE);
    set_half(e, this, VERTEX_COUNT, low_u16(vertices));
    set_word(e, this, TRI_LIST_LENGTH, u32::from(triangles) * 3);
    this
}

// Typed from 00a81710
/// `NiTriShapeDynamicData::GetActiveVertexCount` (Xbox PDB): the 16-bit count at +0x58.
pub fn active_vertex_count(e: &mut Engine, this: Ptr) -> u16 {
    half(e, this, ACTIVE_VERTICES)
}

// Typed from 00a81720
/// `NiTriShapeDynamicData::GetActiveTriangleCount` (Xbox PDB): the 16-bit count at +0x5A.
pub fn active_triangle_count(e: &mut Engine, this: Ptr) -> u16 {
    half(e, this, ACTIVE_TRIANGLES)
}

// Typed from 00a81730
/// `NiTriShapeDynamicData::GetStripData` (Xbox PDB; `thiscall`, four out pointers): the active
/// triangle count as the strip count (16 bits), no strip lengths, the list and three times the
/// active triangle count as its length.
pub fn dynamic_strip_data(
    e: &mut Engine,
    this: Ptr,
    strips: u32,
    strip_lengths: u32,
    list: u32,
    length: u32,
) {
    let active = half(e, this, ACTIVE_TRIANGLES);
    e.mem.set_u16(strips, active);
    e.mem.set_u32(strip_lengths, 0);
    let triangle_list = word(e, this, TRI_LIST);
    e.mem.set_u32(list, triangle_list);
    let active = u32::from(half(e, this, ACTIVE_TRIANGLES));
    e.mem.set_u32(length, active * 3);
}

// Typed from 00a817c0
/// `NiTriShapeDynamicData::IsEqual` (Xbox PDB; `thiscall`, the other data):
/// `NiTriShapeData::IsEqual` and both active counts equal.
pub fn dynamic_is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    if !typed_call!(FAMILY, 0x00a7_b7e0, shape_is_equal(e, this, other)) {
        return false;
    }
    half(e, this, ACTIVE_VERTICES) == half(e, other, ACTIVE_VERTICES)
        && half(e, this, ACTIVE_TRIANGLES) == half(e, other, ACTIVE_TRIANGLES)
}

// Typed from 00a81800
/// `NiTriShapeDynamicData::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn dynamic_rtti(_e: &mut Engine) -> Ptr {
    Ptr::new(DYNAMIC_RTTI)
}

// Typed from 00a81810
/// `NiTriShapeDynamicData::SetActiveVertexCount` (Xbox PDB; `thiscall`, the count): its low 16
/// bits at +0x58.
pub fn set_active_vertex_count(e: &mut Engine, this: Ptr, count: u32) {
    set_half(e, this, ACTIVE_VERTICES, low_u16(count));
}

// Typed from 00a81820
/// `NiTriShapeDynamicData::SetActiveTriangleCount` (Xbox PDB; `thiscall`, the count): its low 16
/// bits at +0x5A.
pub fn set_active_triangle_count(e: &mut Engine, this: Ptr, count: u32) {
    set_half(e, this, ACTIVE_TRIANGLES, low_u16(count));
}

// Typed from 00a81830
/// `NiTriShapeDynamicData`'s deleting destructor (Xbox PDB; `thiscall`, the flags):
/// `NiTriShapeData`'s destructor, and for bit 0 the 0x5C-byte block released. Answers `this`.
pub fn dynamic_data_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    typed_call!(FAMILY, 0x00a7_b8c0, shape_data_drop(e, this));
    if flags & 1 != 0 {
        free_sized(e, this.addr(), DYNAMIC_SIZE);
    }
    this
}

/// The two active counts (+0x58, +0x5A) moved through the stream's input or output (`which`),
/// two bytes each, the stream's field read again for each; the component size word is the
/// stream argument's own stack slot.
fn transfer_active_counts(e: &mut Engine, which: (u32, u32), this: Ptr, stream: u32) {
    e.with_stack(4, |e, size_word| {
        let size_word = size_word.addr();
        for field in [ACTIVE_VERTICES, ACTIVE_TRIANGLES] {
            let at = this.addr().wrapping_add(field);
            transfer(e, which, stream, at, (2, 1), size_word);
        }
    });
}

// Typed from 00a81850
/// `NiTriShapeDynamicData::LoadBinary` (Xbox PDB; `thiscall`, the stream):
/// `NiTriShapeData::LoadBinary`, then the active vertex and triangle counts, two bytes each.
pub fn dynamic_load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    typed_call!(FAMILY, 0x00a7_b940, shape_load_binary(e, this, stream));
    transfer_active_counts(e, READ, this, stream.addr());
}

// Typed from 00a818b0
/// `NiTriShapeDynamicData::SaveBinary` (Xbox PDB; `thiscall`, the stream):
/// `NiTriShapeData::SaveBinary`, then the active vertex and triangle counts, two bytes each.
pub fn dynamic_save_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    typed_call!(FAMILY, 0x00a7_bbe0, shape_save_binary(e, this, stream));
    transfer_active_counts(e, WRITE, this, stream.addr());
}

// Typed from 00a81910
/// `NiTriShapeDynamicData::GetViewerStrings` (Xbox PDB; `thiscall`, the viewer-string array):
/// `NiTriShapeData::GetViewerStrings`, then the class heading, `"m_usActiveVertices"` and
/// `"m_usActiveTriangles"` with their counts.
pub fn dynamic_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    typed_call!(FAMILY, 0x00a7_bd60, shape_viewer_strings(e, this, strings));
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
            let name = Ptr::new(name);
            let text = typed_call!(
                FAMILY,
                0x00a7_d490,
                viewer_strings::of_unsigned_short(e, name, count)
            );
            add_viewer_string(e, strings, slot, text.addr());
        }
    });
}
