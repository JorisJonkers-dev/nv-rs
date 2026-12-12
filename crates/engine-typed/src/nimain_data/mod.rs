// SPDX-License-Identifier: GPL-3.0-only
//! The `nimain_data` family (`NV_TYPED=nimain_data`): the Gamebryo `NiMain` classes of the native
//! batch `gamebryo-038`, translated in `engine-gamebryo`'s `units/nimain`: the triangle shape and
//! strip geometry data (`NiTriShapeData`, `NiTriStripsData` and their dynamic forms, `NiTriStrips`),
//! the vertex colour and z-buffer properties, the vector and vertex weight extra data, the viewer
//! string formatters (`NiGetViewerString` and its overloads), and a few unnamed `NiMain` helpers
//! (the renderer's constructor, the square root tables, the `NiNode` creator).
//!
//! - [`misc`]: the unnamed helpers.
//! - [`viewer_strings`]: `NiGetViewerString` and its overloads.
//! - [`properties`]: `NiVertexColorProperty` and `NiZBufferProperty`.
//! - [`extra_data`]: `NiVectorExtraData` and `NiVertWeightsExtraData`.
//! - [`tri_shape`]: `NiTriShapeData` and `NiTriShapeDynamicData`.
//! - [`tri_strips`]: `NiTriStrips`, `NiTriStripsData` and `NiTriStripsDynamicData`.
//!
//! **Native.** The exe's order of work: each field read, stored and handed on as the exe does it,
//! the binary stream's read and write functions called through the stream's own pointers, a float
//! moved through the x87 as the exe moves it. Calls to typed functions go through `typed_call!`;
//! the other callees (the allocator, the stream, the string array, the base classes outside this
//! family) stay `e.call` by address.
//!
//! **Extenders.** No extender hooks or patches these addresses (`engine-core/data/overridable.tsv`).
//!
//! **Which thread.** The main thread and the loader threads build, load and save these objects:
//! [`Threads::Both`].
//!
//! The family is off by default: the fork types these functions ahead of upstream (no upstream
//! issue or open pull request claimed `gamebryo-038` on 2026-12-12), and a fork family stays off
//! until its gate, so `NV_TYPED=nimain_data` turns it on.

use crate::process;
use engine_core::ptr::Ptr;
use engine_core::typed::{Family, FamilyId, Threads};
use engine_core::{args, entry, typed_call, AbiFn, Engine};

pub mod extra_data;
pub mod misc;
pub mod properties;
pub mod tri_shape;
pub mod tri_strips;
pub mod viewer_strings;

/// This family's bit: what each `typed_call!` of it names. Id 207, a fork number
/// (`engine_core::typed::FORK_FAMILIES_FROM` and up), which upstream's families never take.
pub const FAMILY: FamilyId = FamilyId::new(207);

/// `NV_TYPED=nimain_data`.
pub static NIMAIN_DATA: Family = Family {
    name: "nimain_data",
    id: FAMILY,
    past_gate: false,
    threads: Threads::Both,
    stage2: false,
    funcs,
};

/// The viewer-string array's `SetSize` (`0096ad30`, `thiscall`, the new size; untyped). Its
/// `SetAt` (`0096ae90`, the index and the address of the string word) is typed in `process`.
const STRINGS_SET_SIZE: u32 = 0x0096_ad30;

/// The inlined `Add` of the viewer-string array (`NiTPrimitiveArray<char*>`: capacity +0x8,
/// size +0xA, grow-by +0xE): `text` into the stack word at `slot`; a full array grown to size +
/// step first; then `SetAt` at the old size with the word's address.
pub(crate) fn add_viewer_string(e: &mut Engine, strings: u32, slot: u32, text: u32) {
    let size = u32::from(e.mem.u16(strings.wrapping_add(0xa)));
    e.mem.set_u32(slot, text);
    if size >= u32::from(e.mem.u16(strings.wrapping_add(8))) {
        let step = u32::from(e.mem.u16(strings.wrapping_add(0xe)));
        e.call(STRINGS_SET_SIZE, &args![strings, step + size]);
    }
    typed_call!(
        process::FAMILY,
        0x0096_ae90,
        process::array::set_element(e, Ptr::new(strings), size, Ptr::new(slot))
    );
}

/// The low 16 bits of `value`, as a 16-bit store of a word keeps them.
pub(crate) fn low_u16(value: u32) -> u16 {
    let [low, high, _, _] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// `NiStream`'s input (`m_pkIstr` +0x24C) and its `m_pfnRead` (+0x8), and its output
/// (`m_pkOstr` +0x250) and its `m_pfnWrite` (+0xC).
pub(crate) const READ: (u32, u32) = (0x24c, 8);
pub(crate) const WRITE: (u32, u32) = (0x250, 0xc);

/// One transfer of `count` components of `size` bytes at `buffer` through the stream's input or
/// output (`which`, [`READ`] or [`WRITE`]), as [`transfer_bytes`] makes it (the exe's component
/// count word is always 1). Answers the bytes moved.
pub(crate) fn transfer(
    e: &mut Engine,
    which: (u32, u32),
    stream: u32,
    buffer: u32,
    (size, count): (u32, u32),
    size_word: u32,
) -> u32 {
    transfer_bytes(e, which, stream, buffer, (size * count, size), size_word)
}

/// One transfer of an array of `bytes` bytes of `size`-byte components at `buffer` through the
/// stream's input or output (`which`): the exe passes the whole byte count and a component count
/// of 1, with `size` in the component size word at `size_word`; the bytes moved are added to the
/// binary stream's position (+0x4). Answers the bytes moved.
pub(crate) fn transfer_bytes(
    e: &mut Engine,
    which: (u32, u32),
    stream: u32,
    buffer: u32,
    (bytes, size): (u32, u32),
    size_word: u32,
) -> u32 {
    let file = e.mem.u32(stream.wrapping_add(which.0));
    let function = e.mem.u32(file.wrapping_add(which.1));
    e.mem.set_u32(size_word, size);
    let done = e
        .call(function, &args![file, buffer, bytes, size_word, 1u32])
        .u32();
    let position = e.mem.u32(file.wrapping_add(4));
    e.mem
        .set_u32(file.wrapping_add(4), position.wrapping_add(done));
    done
}

/// The family's functions, by exe address.
#[rustfmt::skip]
fn funcs() -> Vec<(u32, AbiFn)> {
    vec![
        entry!(0x00a5_9b50, misc::square_root_tables() -> Ptr),
        entry!(0x00a5_9c90, misc::pass_to_child(Ptr, u32)),
        entry!(0x00a5_f030, misc::node_create() -> u32),
        entry!(0x00a6_2ae0, misc::clear_renderer()),
        entry!(0x00a6_2af0, misc::renderer_new(Ptr) -> Ptr),
        entry!(0x00a6_32b0, misc::delete_shutdown_objects()),
        entry!(0x00a6_8c80, misc::load_point(Ptr, u32)),
        entry!(0x00a6_8ce0, misc::save_point(Ptr, u32)),
        entry!(0x00a6_8d40, misc::copy_members(Ptr, u32, u32)),
        entry!(0x00a6_9690, misc::clamp_to_one(Ptr)),
        entry!(0x00a7_d330, viewer_strings::heading(Ptr) -> Ptr),
        entry!(0x00a7_d370, viewer_strings::of_bool(Ptr, bool) -> Ptr),
        entry!(0x00a7_d3d0, viewer_strings::of_char(Ptr, i8) -> Ptr),
        entry!(0x00a7_d410, viewer_strings::of_byte(Ptr, u8) -> Ptr),
        entry!(0x00a7_d450, viewer_strings::of_short(Ptr, i16) -> Ptr),
        entry!(0x00a7_d490, viewer_strings::of_unsigned_short(Ptr, u16) -> Ptr),
        entry!(0x00a7_d4d0, viewer_strings::of_int(Ptr, i32) -> Ptr),
        entry!(0x00a7_d510, viewer_strings::of_unsigned(Ptr, u32) -> Ptr),
        entry!(0x00a7_d550, viewer_strings::of_float(Ptr, f32) -> Ptr),
        entry!(0x00a7_d5a0, viewer_strings::of_pointer(Ptr, u32) -> Ptr),
        entry!(0x00a7_d5e0, viewer_strings::of_text(Ptr, Ptr) -> Ptr),
        entry!(0x00a5_f090, properties::vertex_color_is_equal(Ptr, Ptr) -> bool),
        entry!(0x00a5_f0d0, properties::vertex_color_source_string(Ptr, u32) -> Ptr),
        entry!(0x00a5_f160, properties::vertex_color_lighting_string(Ptr, u32) -> Ptr),
        entry!(0x00a5_f210, properties::vertex_color_create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00a5_f280, properties::vertex_color_create() -> Ptr),
        entry!(0x00a5_f2b0, properties::vertex_color_load_binary(Ptr, Ptr)),
        entry!(0x00a5_f3a0, properties::vertex_color_viewer_strings(Ptr, Ptr)),
        entry!(0x00a5_f480, properties::z_buffer_is_equal(Ptr, Ptr) -> bool),
        entry!(0x00a5_f510, properties::z_buffer_create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00a5_f580, properties::z_buffer_load_binary(Ptr, Ptr)),
        entry!(0x00a5_f640, properties::z_buffer_viewer_strings(Ptr, Ptr)),
        entry!(0x00a9_2020, extra_data::vector_is_equal(Ptr, Ptr) -> bool),
        entry!(0x00a9_2070, extra_data::vector_rtti() -> Ptr),
        entry!(0x00a9_2080, extra_data::vector_delete(Ptr, u32) -> Ptr),
        entry!(0x00a9_20b0, extra_data::vector_create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00a9_2110, extra_data::vector_load_binary(Ptr, Ptr)),
        entry!(0x00a9_21f0, extra_data::vector_save_binary(Ptr, Ptr)),
        entry!(0x00a9_2290, extra_data::vector_viewer_strings(Ptr, Ptr)),
        entry!(0x00a8_9b00, extra_data::weights_is_equal(Ptr, Ptr) -> u32),
        entry!(0x00a8_9b20, extra_data::weights_rtti() -> Ptr),
        entry!(0x00a8_9b30, extra_data::weights_create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00a8_9b80, extra_data::weights_create() -> Ptr),
        entry!(0x00a8_9bb0, extra_data::weights_delete(Ptr, u32) -> Ptr),
        entry!(0x00a8_9be0, extra_data::weights_load_binary(Ptr, Ptr)),
        entry!(0x00a8_9c70, extra_data::weights_viewer_strings(Ptr, Ptr)),
        entry!(0x00a7_b630, tri_shape::shape_data_new(Ptr, u32, u32, u32, u32, u32, u32, u32, u32, u32) -> Ptr),
        entry!(0x00a7_b690, tri_shape::shape_data_new_empty(Ptr) -> Ptr),
        entry!(0x00a7_b6c0, tri_shape::replace_triangles(Ptr, u32, u32)),
        entry!(0x00a7_b700, tri_shape::set_triangles(Ptr, u32, u32)),
        entry!(0x00a7_b720, tri_shape::triangle_indices(Ptr, u32, Ptr, Ptr, Ptr)),
        entry!(0x00a7_b760, tri_shape::shape_strip_data(Ptr, u32, u32, u32, u32)),
        entry!(0x00a7_b7e0, tri_shape::shape_is_equal(Ptr, Ptr) -> bool),
        entry!(0x00a7_b870, tri_shape::shared_normals_entry_new(Ptr) -> Ptr),
        entry!(0x00a7_b880, tri_shape::memory_block_delete(Ptr, u32) -> Ptr),
        entry!(0x00a7_b8c0, tri_shape::shape_data_drop(Ptr)),
        entry!(0x00a7_b920, tri_shape::shape_data_delete(Ptr, u32) -> Ptr),
        entry!(0x00a7_b940, tri_shape::shape_load_binary(Ptr, Ptr)),
        entry!(0x00a7_bbe0, tri_shape::shape_save_binary(Ptr, Ptr)),
        entry!(0x00a7_bd60, tri_shape::shape_viewer_strings(Ptr, Ptr)),
        entry!(0x00a8_ed40, tri_shape::calculate_normals(Ptr)),
        entry!(0x00a8_16a0, tri_shape::dynamic_data_new(Ptr, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) -> Ptr),
        entry!(0x00a8_1710, tri_shape::active_vertex_count(Ptr) -> u16),
        entry!(0x00a8_1720, tri_shape::active_triangle_count(Ptr) -> u16),
        entry!(0x00a8_1730, tri_shape::dynamic_strip_data(Ptr, u32, u32, u32, u32)),
        entry!(0x00a8_17c0, tri_shape::dynamic_is_equal(Ptr, Ptr) -> bool),
        entry!(0x00a8_1800, tri_shape::dynamic_rtti() -> Ptr),
        entry!(0x00a8_1810, tri_shape::set_active_vertex_count(Ptr, u32)),
        entry!(0x00a8_1820, tri_shape::set_active_triangle_count(Ptr, u32)),
        entry!(0x00a8_1830, tri_shape::dynamic_data_delete(Ptr, u32) -> Ptr),
        entry!(0x00a8_1850, tri_shape::dynamic_load_binary(Ptr, Ptr)),
        entry!(0x00a8_18b0, tri_shape::dynamic_save_binary(Ptr, Ptr)),
        entry!(0x00a8_1910, tri_shape::dynamic_viewer_strings(Ptr, Ptr)),
        entry!(0x00a7_1c40, tri_strips::strips_new(Ptr, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32) -> Ptr),
        entry!(0x00a7_1cc0, tri_strips::strips_new_with_data(Ptr, Ptr) -> Ptr),
        entry!(0x00a7_1d20, tri_strips::strips_rtti() -> Ptr),
        entry!(0x00a7_1d30, tri_strips::strips_render_immediate(Ptr, Ptr)),
        entry!(0x00a7_1db0, tri_strips::strips_create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00a7_1e00, tri_strips::model_triangle(Ptr, u32, u32, u32, u32)),
        entry!(0x00a7_1e70, tri_strips::strips_viewer_strings(Ptr, Ptr)),
        entry!(0x00a7_5f40, tri_strips::strip_data(Ptr, u32, u32, u32, u32)),
        entry!(0x00a7_5f80, tri_strips::data_is_equal(Ptr, Ptr) -> bool),
        entry!(0x00a7_6020, tri_strips::block_allocation_size(Ptr) -> u32),
        entry!(0x00a7_6040, tri_strips::data_drop(Ptr)),
        entry!(0x00a7_60c0, tri_strips::replace_strips(Ptr, u32, u32, u32)),
        entry!(0x00a7_61a0, tri_strips::data_delete(Ptr, u32) -> Ptr),
        entry!(0x00a7_61c0, tri_strips::data_load_binary(Ptr, Ptr)),
        entry!(0x00a7_6340, tri_strips::data_save_binary(Ptr, Ptr)),
        entry!(0x00a7_6430, tri_strips::data_viewer_strings(Ptr, Ptr)),
        entry!(0x00a8_ab40, tri_strips::calculate_normals(Ptr)),
        entry!(0x00a9_23c0, tri_strips::dynamic_strip_data(Ptr, u32, u32, u32, u32)),
        entry!(0x00a9_23f0, tri_strips::dynamic_create_object() -> Ptr),
        entry!(0x00a9_2430, tri_strips::dynamic_is_equal(Ptr, Ptr) -> bool),
        entry!(0x00a9_2480, tri_strips::set_active_vertex_count(Ptr, u32)),
        entry!(0x00a9_2490, tri_strips::set_active_triangle_count(Ptr, u16)),
        entry!(0x00a9_24b0, tri_strips::dynamic_data_delete(Ptr, u32) -> Ptr),
        entry!(0x00a9_24d0, tri_strips::dynamic_load_binary(Ptr, Ptr)),
        entry!(0x00a9_2530, tri_strips::dynamic_save_binary(Ptr, Ptr)),
        entry!(0x00a9_2590, tri_strips::dynamic_viewer_strings(Ptr, Ptr)),
    ]
}
