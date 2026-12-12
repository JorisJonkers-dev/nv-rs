// SPDX-License-Identifier: GPL-3.0-only
//! `NiVertexColorProperty` and `NiZBufferProperty` (Xbox PDB source units
//! `nivertexcolorproperty` and `nizbufferproperty`): two 0x1c-byte `NiProperty` objects whose
//! state is the flag word at +0x18 (vertex colour: lighting mode bit 3, source mode bits 4-5;
//! z-buffer: z-test bit 0, z-write bit 1, test function bits 2-5). Their comparison, clone,
//! creator, binary load and viewer strings.
//!
//! Each is typed from its translation in `engine-gamebryo`'s `units/nimain`, which names every
//! field and constant. The property base's functions are untyped and go by address; the
//! allocator (`crt`), the base comparison (`animation`) and the family's own viewer strings go
//! through `typed_call!`.

use super::{add_viewer_string, low_u16, transfer, viewer_strings, FAMILY, READ};
use crate::{animation, crt};
use engine_core::ptr::Ptr;
use engine_core::{args, typed_call, Engine};

/// `NiVertexColorProperty`'s and `NiZBufferProperty`'s vtables.
const VERTEX_COLOR_VTABLE: u32 = 0x0109_b72c;
const Z_BUFFER_VTABLE: u32 = 0x0109_b7fc;
/// The flag word of both properties.
const FLAGS: u32 = 0x18;
/// The object base's constructor (`00a5c200`, `thiscall`).
const OBJECT_BASE_CONSTRUCT: u32 = 0x00a5_c200;
/// `00a5d450` (`thiscall`, clone and cloning process): records the clone; `00a5d7a0` (same
/// words): the property base's member copy.
const RECORD_CLONE: u32 = 0x00a5_d450;
const PROPERTY_COPY_MEMBERS: u32 = 0x00a5_d7a0;
/// `NiProperty::LoadBinary` (`00a5d7f0`) and `NiProperty::GetViewerStrings` (`00a5d850`),
/// `thiscall` with one word.
const PROPERTY_LOAD_BINARY: u32 = 0x00a5_d7f0;
const PROPERTY_GET_VIEWER_STRINGS: u32 = 0x00a5_d850;
/// `00aa1070` (`cdecl`, the size): the viewer text's allocator; `NiSprintf` (`00a305b0`).
const ALLOCATE_TEXT: u32 = 0x00aa_1070;
const NI_SPRINTF: u32 = 0x00a3_05b0;
/// The class names: the first words of the two classes' `NiRTTI` records.
const VERTEX_COLOR_RTTI: u32 = 0x011f_4430;
const Z_BUFFER_RTTI: u32 = 0x011f_443c;
/// `"%s = UNKNOWN!!!"`, `"%s = SOURCE_IGNORE"`, `"%s = SOURCE_EMISSIVE"`, `"%s =
/// SOURCE_AMB_DIFF"`, `"%s = LIGHTING_E"`, `"%s = LIGHTING_E_A_D"`.
const FORMAT_UNKNOWN: u32 = 0x0109_b2ec;
const FORMAT_SOURCE_IGNORE: u32 = 0x0109_b6c0;
const FORMAT_SOURCE_EMISSIVE: u32 = 0x0109_b6d4;
const FORMAT_SOURCE_AMB_DIFF: u32 = 0x0109_b6ec;
const FORMAT_LIGHTING_E: u32 = 0x0109_b704;
const FORMAT_LIGHTING_E_A_D: u32 = 0x0109_b714;
/// `"Source Mode"`, `"Lighting Mode"`, `"m_bZTest"`, `"m_bZWrite"`, `"Test Function"`.
const NAME_SOURCE_MODE: u32 = 0x0109_b7d0;
const NAME_LIGHTING_MODE: u32 = 0x0109_b7c0;
const NAME_Z_TEST: u32 = 0x0109_b920;
const NAME_Z_WRITE: u32 = 0x0109_b914;
const NAME_TEST_FUNCTION: u32 = 0x0109_b890;
/// The test function names the z-buffer's viewer strings put in their local table:
/// `TEST_ALWAYS`, `TEST_LESS`, `TEST_EQUAL`, `TEST_LESSEQUAL`, `TEST_GREATER`,
/// `TEST_NOTEQUAL`, `TEST_GREATEREQUAL`, `TEST_NEVER`.
const TEST_FUNCTION_NAMES: [u32; 8] = [
    0x0109_b908,
    0x0109_b8fc,
    0x0109_b8f0,
    0x0109_b8e0,
    0x0109_b8d0,
    0x0109_b8c0,
    0x0109_b8ac,
    0x0109_b8a0,
];

/// `NiProperty`'s comparison (`00a62140`, typed in `animation`).
fn property_is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    typed_call!(
        animation::FAMILY,
        0x00a6_2140,
        animation::forwarding::ni_sequence_stream_helper_is_equal(e, this, other)
    )
}

/// A new 0x1c-byte property: `operator new` (`00aa13e0`), null when it fails; otherwise the
/// object base's constructor, `vtable` and the default `flags`.
fn new_property(e: &mut Engine, vtable: u32, flags: u16) -> u32 {
    let block = typed_call!(crt::FAMILY, 0x00aa_13e0, crt::ni_file::allocate(e, 0x1cu32));
    if block == 0 {
        return 0;
    }
    e.call(OBJECT_BASE_CONSTRUCT, &args![block]);
    e.mem.set_u32(block, vtable);
    e.mem.set_u16(block.wrapping_add(FLAGS), flags);
    block
}

/// A property's clone: one without controllers (`NiObjectNET` +0xC null) is its own clone,
/// recorded by `00a5d450`; otherwise a new property (`vtable`, `flags`; null when the allocation
/// fails) given the base's members (`00a5d7a0`) and this one's flag word.
fn clone_property(e: &mut Engine, this: Ptr, process: Ptr, vtable: u32, flags: u16) -> Ptr {
    if e.mem.u32(this.addr().wrapping_add(0xc)) == 0 {
        e.call(RECORD_CLONE, &args![this, this, process]);
        return this;
    }
    let clone = new_property(e, vtable, flags);
    e.call(PROPERTY_COPY_MEMBERS, &args![this, clone, process]);
    let flags = e.mem.u16(this.addr().wrapping_add(FLAGS));
    e.mem.set_u16(clone.wrapping_add(FLAGS), flags);
    Ptr::new(clone)
}

/// The text of an enum's viewer string: `strlen(name) + 0x1a` bytes from `00aa1070`, written by
/// `NiSprintf` with `format` and the name.
fn enum_string(e: &mut Engine, name: Ptr, format: u32) -> Ptr {
    let mut end = name.addr();
    while e.mem.u8(end) != 0 {
        end = end.wrapping_add(1);
    }
    let size = end.wrapping_sub(name.addr()).wrapping_add(0x1a);
    let text = e.call(ALLOCATE_TEXT, &args![size]).u32();
    e.call(NI_SPRINTF, &args![text, size, format, name]);
    Ptr::new(text)
}

/// The class heading (`NiGetViewerString` of the first word of the `NiRTTI` at `rtti`).
fn heading(e: &mut Engine, rtti: u32) -> u32 {
    let name = Ptr::new(e.mem.u32(rtti));
    typed_call!(FAMILY, 0x00a7_d330, viewer_strings::heading(e, name)).addr()
}

// Typed from 00a5f090
/// `NiVertexColorProperty::IsEqual` (Xbox PDB; `thiscall`, the other property): the property
/// base's comparison, then the low bytes of the two flag words: source mode (bits 4-5) and
/// lighting mode (bit 3) equal.
pub fn vertex_color_is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    if !property_is_equal(e, this, other) {
        return false;
    }
    let differ =
        e.mem.u8(other.addr().wrapping_add(FLAGS)) ^ e.mem.u8(this.addr().wrapping_add(FLAGS));
    differ & 0x30 == 0 && differ & 8 == 0
}

// Typed from 00a5f0d0
/// `NiVertexColorProperty::GetViewerString` (Xbox PDB; `cdecl`, name and source mode):
/// `SOURCE_IGNORE`, `SOURCE_EMISSIVE` or `SOURCE_AMB_DIFF` for 0 to 2, `UNKNOWN!!!` otherwise.
pub fn vertex_color_source_string(e: &mut Engine, name: Ptr, mode: u32) -> Ptr {
    let format = match mode {
        0 => FORMAT_SOURCE_IGNORE,
        1 => FORMAT_SOURCE_EMISSIVE,
        2 => FORMAT_SOURCE_AMB_DIFF,
        _ => FORMAT_UNKNOWN,
    };
    enum_string(e, name, format)
}

// Typed from 00a5f160
/// `NiVertexColorProperty::GetViewerString` of the lighting mode (Xbox PDB; `cdecl`, name and
/// mode): `LIGHTING_E` for 0, `LIGHTING_E_A_D` for 1, `UNKNOWN!!!` otherwise.
pub fn vertex_color_lighting_string(e: &mut Engine, name: Ptr, mode: u32) -> Ptr {
    let format = match mode {
        0 => FORMAT_LIGHTING_E,
        1 => FORMAT_LIGHTING_E_A_D,
        _ => FORMAT_UNKNOWN,
    };
    enum_string(e, name, format)
}

// Typed from 00a5f210
/// `NiVertexColorProperty::CreateClone` (Xbox PDB; `thiscall`, the cloning process): itself
/// without controllers, else a new vertex colour property (flags 8) with this one's members.
pub fn vertex_color_create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    clone_property(e, this, process, VERTEX_COLOR_VTABLE, 8)
}

// Typed from 00a5f280
/// `NiVertexColorProperty`'s creator (no words): a new vertex colour property (flags 8), or
/// null.
pub fn vertex_color_create(e: &mut Engine) -> Ptr {
    Ptr::new(new_property(e, VERTEX_COLOR_VTABLE, 8))
}

// Typed from 00a5f2b0
/// `NiVertexColorProperty::LoadBinary` (Xbox PDB; `thiscall`, the stream): the base's load;
/// before file version `0x0a000102` (`NiStream` +0xD8) the flags are the stream's word at +0x288
/// cut to 3 bits, after it they are read (2 bytes). Before `0x14010002` two words follow into
/// the local (which starts as `this`): the source mode shifted into bits 4-5 and the lighting
/// mode into bit 3, each over the 16-bit flags.
pub fn vertex_color_load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    e.call(PROPERTY_LOAD_BINARY, &args![this, stream]);
    let flags = this.addr().wrapping_add(FLAGS);
    let stream = stream.addr();
    e.with_stack(8, |e, frame| {
        let word = frame.addr();
        let size_word = word + 4;
        e.mem.set_u32(word, this.addr());
        if e.mem.u32(stream.wrapping_add(0xd8)) < 0x0a00_0102 {
            let value = e.mem.u16(stream.wrapping_add(0x288)) & 7;
            e.mem.set_u16(flags, value);
        } else {
            transfer(e, READ, stream, flags, (2, 1), size_word);
        }
        if e.mem.u32(stream.wrapping_add(0xd8)) < 0x1401_0002 {
            transfer(e, READ, stream, word, (4, 1), size_word);
            let source = low_u16(e.mem.u32(word) << 4);
            e.mem.set_u16(flags, (e.mem.u16(flags) & 0xffcf) | source);
            transfer(e, READ, stream, word, (4, 1), size_word);
            let lighting = low_u16(e.mem.u32(word).wrapping_mul(8));
            e.mem.set_u16(flags, (e.mem.u16(flags) & 0xfff7) | lighting);
        }
    });
}

// Typed from 00a5f3a0
/// `NiVertexColorProperty::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array): the
/// base's strings, then the class heading, `"Source Mode"` (bits 4-5) and `"Lighting Mode"`
/// (bit 3), each kept in the argument's stack word and added at the array's end.
pub fn vertex_color_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    e.call(PROPERTY_GET_VIEWER_STRINGS, &args![this, strings]);
    let strings = strings.addr();
    e.with_stack(4, |e, slot| {
        let slot = slot.addr();
        let text = heading(e, VERTEX_COLOR_RTTI);
        add_viewer_string(e, strings, slot, text);
        let mode = (u32::from(e.mem.u16(this.addr().wrapping_add(FLAGS))) >> 4) & 3;
        let name = Ptr::new(NAME_SOURCE_MODE);
        let text = typed_call!(
            FAMILY,
            0x00a5_f0d0,
            vertex_color_source_string(e, name, mode)
        );
        add_viewer_string(e, strings, slot, text.addr());
        let mode = (u32::from(e.mem.u16(this.addr().wrapping_add(FLAGS))) >> 3) & 1;
        let name = Ptr::new(NAME_LIGHTING_MODE);
        let text = typed_call!(
            FAMILY,
            0x00a5_f160,
            vertex_color_lighting_string(e, name, mode)
        );
        add_viewer_string(e, strings, slot, text.addr());
    });
}

// Typed from 00a5f480
/// `NiZBufferProperty::IsEqual` (Xbox PDB; `thiscall`, the other property): the property
/// base's comparison, then the low bytes of the flag words: z-test (bit 0), z-write (bit 1) and
/// the test function (bits 2-5) equal.
pub fn z_buffer_is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    if !property_is_equal(e, this, other) {
        return false;
    }
    let theirs = e.mem.u8(other.addr().wrapping_add(FLAGS));
    let mine = e.mem.u8(this.addr().wrapping_add(FLAGS));
    (theirs ^ mine) & 1 == 0
        && ((theirs >> 1) ^ (mine >> 1)) & 1 == 0
        && (theirs ^ mine) & 0x3c == 0
}

// Typed from 00a5f510
/// `NiZBufferProperty::CreateClone` (Xbox PDB; `thiscall`, the cloning process): itself
/// without controllers, else a new z-buffer property (flags 0xF) with this one's members.
pub fn z_buffer_create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    clone_property(e, this, process, Z_BUFFER_VTABLE, 0xf)
}

// Typed from 00a5f580
/// `NiZBufferProperty::LoadBinary` (Xbox PDB; `thiscall`, the stream): the base's load; before
/// file version `0x0a000102` the flags are the stream's word at +0x288 cut to 2 bits, after it
/// they are read (2 bytes). From `0x04010005` up to (not including) `0x14010002` a test function
/// word follows into the local (which starts as `this`), shifted into bits 2-5 over the flags.
pub fn z_buffer_load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    e.call(PROPERTY_LOAD_BINARY, &args![this, stream]);
    let flags = this.addr().wrapping_add(FLAGS);
    let stream = stream.addr();
    e.with_stack(8, |e, frame| {
        let word = frame.addr();
        let size_word = word + 4;
        e.mem.set_u32(word, this.addr());
        if e.mem.u32(stream.wrapping_add(0xd8)) < 0x0a00_0102 {
            let value = e.mem.u16(stream.wrapping_add(0x288)) & 3;
            e.mem.set_u16(flags, value);
        } else {
            transfer(e, READ, stream, flags, (2, 1), size_word);
        }
        let version = e.mem.u32(stream.wrapping_add(0xd8));
        if (0x0401_0005..0x1401_0002).contains(&version) {
            transfer(e, READ, stream, word, (4, 1), size_word);
            let function = low_u16(e.mem.u32(word).wrapping_mul(4));
            e.mem.set_u16(flags, (e.mem.u16(flags) & 0xffc3) | function);
        }
    });
}

/// The word the exe pushes for a byte it writes into the low byte of the stack word at `slot`:
/// that byte over the three upper bytes the word holds.
fn byte_in_slot(e: &mut Engine, slot: u32, value: u8) -> u32 {
    e.mem.set_u8(slot, value);
    e.mem.u32(slot)
}

// Typed from 00a5f640
/// `NiZBufferProperty::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array): the base's
/// strings, then the class heading, `m_bZTest` (bit 0), `m_bZWrite` (bit 1) and `"Test
/// Function"` with the function's name from a local table of eight names. The bools are passed
/// as the argument's stack word with their byte written into it. The function is 4 bits wide:
/// values 8 to 15 read the stack words above the table, as the exe does (the return address
/// word, the argument word holding the `m_bZWrite` text, then the caller's words).
pub fn z_buffer_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    e.call(PROPERTY_GET_VIEWER_STRINGS, &args![this, strings]);
    let strings = strings.addr();
    // The table (8 words), the return address word, the argument word, the caller's words.
    e.with_stack(0x40, |e, frame| {
        let table = frame.addr();
        let slot = table + 0x24;
        e.mem.set_u32(slot, strings);
        let text = heading(e, Z_BUFFER_RTTI);
        add_viewer_string(e, strings, slot, text);
        for (bit, name) in [(0u8, NAME_Z_TEST), (1, NAME_Z_WRITE)] {
            let flags = e.mem.u8(this.addr().wrapping_add(FLAGS));
            let value = byte_in_slot(e, slot, (flags >> bit) & 1);
            let text = typed_call!(
                FAMILY,
                0x00a7_d370,
                viewer_strings::of_bool(e, Ptr::new(name), value & 0xff != 0);
                words name, value
            );
            add_viewer_string(e, strings, slot, text.addr());
        }
        let index = (u32::from(e.mem.u16(this.addr().wrapping_add(FLAGS))) >> 2) & 0xf;
        for (i, name) in (0u32..).zip(TEST_FUNCTION_NAMES) {
            e.mem.set_u32(table + 4 * i, name);
        }
        let function = Ptr::new(e.mem.u32(table + 4 * index));
        let text = typed_call!(
            FAMILY,
            0x00a7_d5e0,
            viewer_strings::of_text(e, Ptr::new(NAME_TEST_FUNCTION), function)
        );
        add_viewer_string(e, strings, slot, text.addr());
    });
}
