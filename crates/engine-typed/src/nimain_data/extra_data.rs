// SPDX-License-Identifier: GPL-3.0-only
//! `NiVectorExtraData` and `NiVertWeightsExtraData` (Xbox PDB source units `nivectorextradata`
//! and `nivertweightsextradata`): two `NiExtraData` objects, the first a vector of four floats at
//! +0xC (0x1C bytes), the second only the base (0xC bytes; its weights are read from old files and
//! dropped). Their comparison, class record, clone, creator, deleting destructor, binary load and
//! save and viewer strings.
//!
//! Each is typed from its translation in `engine-gamebryo`'s `units/nimain`. The floats move
//! through the x87 as the exe moves them: a copy (`FLD`/`FSTP`) quiets a signalling NaN, the
//! comparison is the x87's (a NaN equals nothing), and the viewer string hands them on as doubles.
//! `NiExtraData`'s functions are untyped and go by address; the allocator and its sized release
//! (`crt`) and the class heading (this family) go through `typed_call!`.

use super::{add_viewer_string, transfer, viewer_strings, FAMILY, READ, WRITE};
use crate::crt;
use engine_core::ptr::Ptr;
use engine_core::x87::{x87_load32, x87_quiet_bits};
use engine_core::{args, typed_call, Engine};

/// `NiVectorExtraData`'s `NiRTTI` record, vtable, size and the vector's offset.
const VECTOR_RTTI: u32 = 0x011f_5e84;
const VECTOR_VTABLE: u32 = 0x0109_fb94;
const VECTOR_SIZE: u32 = 0x1c;
const VECTOR: u32 = 0xc;
/// `NiVertWeightsExtraData`'s `NiRTTI` record, vtable and size.
const WEIGHTS_RTTI: u32 = 0x011f_5b78;
const WEIGHTS_VTABLE: u32 = 0x0109_ee9c;
const WEIGHTS_SIZE: u32 = 0xc;
/// `NiExtraData` (unit `niextradata`): `IsEqual` (`00a7b3d0`), `LoadBinary` (`00a7b4a0`),
/// `SaveBinary` (`00a7b2c0`) and `GetViewerStrings` (`00a7b580`), `thiscall` with one word; the
/// constructor (`00a7b2e0`), the destructor body (`00a7b300`) and the member copy (`00a7b330`,
/// clone and cloning process).
const EXTRA_DATA_IS_EQUAL: u32 = 0x00a7_b3d0;
const EXTRA_DATA_LOAD_BINARY: u32 = 0x00a7_b4a0;
const EXTRA_DATA_SAVE_BINARY: u32 = 0x00a7_b2c0;
const EXTRA_DATA_GET_VIEWER_STRINGS: u32 = 0x00a7_b580;
const EXTRA_DATA_CONSTRUCT: u32 = 0x00a7_b2e0;
const EXTRA_DATA_DESTRUCT: u32 = 0x00a7_b300;
const EXTRA_DATA_COPY_MEMBERS: u32 = 0x00a7_b330;
/// The three-float load (`00a59be0`, `thiscall` on the floats, the stream).
const THREE_FLOATS_LOAD: u32 = 0x00a5_9be0;
/// `00aa1070` (`cdecl`, the size): the viewer text's allocator; `NiSprintf` (`00a305b0`).
const ALLOCATE_TEXT: u32 = 0x00aa_1070;
const NI_SPRINTF: u32 = 0x00a3_05b0;
/// `"Vector = (%5.3f,%5.3f,%5.3f,%5.3f)"`.
const FORMAT_VECTOR: u32 = 0x0109_fc28;

/// `NiNew`'s allocator (`00aa13e0`, typed in `crt`).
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

/// The float `i` of the vector at `object`, as the x87 loads it.
fn component(e: &Engine, object: u32, i: u32) -> f64 {
    x87_load32(e.mem.u32(object.wrapping_add(VECTOR + 4 * i)))
}

// Typed from 00a92020
/// `NiVectorExtraData::IsEqual` (Xbox PDB; `thiscall`, the other object): false for no other
/// object, else the four floats equal one by one as the x87 compares them (a NaN equals nothing).
/// The base is not compared.
pub fn vector_is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    if other.is_null() {
        return false;
    }
    (0..4u32).all(|i| component(e, this.addr(), i) == component(e, other.addr(), i))
}

// Typed from 00a92070
/// `NiVectorExtraData::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn vector_rtti(_e: &mut Engine) -> Ptr {
    Ptr::new(VECTOR_RTTI)
}

// Typed from 00a92080
/// `NiVectorExtraData`'s deleting destructor (Xbox PDB; `thiscall`, the flags): the vtable,
/// `NiExtraData`'s destructor body, and for bit 0 the 0x1C-byte block released. Answers `this`.
pub fn vector_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    e.mem.set_u32(this.addr(), VECTOR_VTABLE);
    e.call(EXTRA_DATA_DESTRUCT, &args![this]);
    if flags & 1 != 0 {
        free_sized(e, this.addr(), VECTOR_SIZE);
    }
    this
}

// Typed from 00a920b0
/// `NiVectorExtraData::CreateClone` (Xbox PDB; `thiscall`, the cloning process): a new object
/// (`NiExtraData`'s constructor, the vector zeroed from +0x18 down, the vtable; null when the
/// allocation fails), the base's member copy (run with a null clone too), then the four floats
/// copied through the x87. Answers the clone.
pub fn vector_create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    let block = allocate(e, VECTOR_SIZE);
    if block != 0 {
        e.call(EXTRA_DATA_CONSTRUCT, &args![block]);
        e.mem.set_u32(block + 0x18, 0);
        e.mem.set_u32(block, VECTOR_VTABLE);
        for offset in [0x14u32, 0x10, 0xc] {
            e.mem.set_u32(block + offset, 0);
        }
    }
    e.call(EXTRA_DATA_COPY_MEMBERS, &args![this, block, process]);
    for i in 0..4u32 {
        let value = x87_quiet_bits(e.mem.u32(this.addr().wrapping_add(VECTOR + 4 * i)));
        e.mem.set_u32(block.wrapping_add(VECTOR + 4 * i), value);
    }
    Ptr::new(block)
}

// Typed from 00a92110
/// `NiVectorExtraData::LoadBinary` (Xbox PDB; `thiscall`, the stream): `NiExtraData`'s load;
/// before file version `0x0500000e` (`NiStream` +0xD8) three floats loaded into locals by
/// `00a59be0` and copied in through the x87, the fourth set to 0; newer files read the four
/// floats (4 bytes each, the size word in the stream argument's own stack word).
pub fn vector_load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let base = this.addr();
    e.call(EXTRA_DATA_LOAD_BINARY, &args![this, stream]);
    if e.mem.u32(stream.addr().wrapping_add(0xd8)) < 0x0500_000e {
        e.with_stack(0xc, |e, point| {
            let point = point.addr();
            e.call(THREE_FLOATS_LOAD, &args![point, stream]);
            for i in 0..3u32 {
                let value = x87_quiet_bits(e.mem.u32(point + 4 * i));
                e.mem.set_u32(base.wrapping_add(VECTOR + 4 * i), value);
            }
        });
        e.mem.set_u32(base.wrapping_add(0x18), 0);
        return;
    }
    e.with_stack(4, |e, size_word| {
        let size_word = size_word.addr();
        e.mem.set_u32(size_word, stream.addr());
        for i in 0..4u32 {
            let at = base.wrapping_add(VECTOR + 4 * i);
            transfer(e, READ, stream.addr(), at, (4, 1), size_word);
        }
    });
}

// Typed from 00a921f0
/// `NiVectorExtraData::SaveBinary` (Xbox PDB; `thiscall`, the stream): `NiExtraData`'s save,
/// then the four floats (4 bytes each, the size word in the stream argument's own stack word).
pub fn vector_save_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let base = this.addr();
    e.call(EXTRA_DATA_SAVE_BINARY, &args![this, stream]);
    e.with_stack(4, |e, size_word| {
        let size_word = size_word.addr();
        e.mem.set_u32(size_word, stream.addr());
        for i in 0..4u32 {
            let at = base.wrapping_add(VECTOR + 4 * i);
            transfer(e, WRITE, stream.addr(), at, (4, 1), size_word);
        }
    });
}

// Typed from 00a92290
/// `NiVectorExtraData::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array):
/// `NiExtraData`'s strings, then the class heading and `"Vector = (x,y,z,w)"`: a 0x37-byte
/// text written by `NiSprintf` with the four floats as doubles (`FLD`, `FSTP double`). Each text
/// is kept in the argument's stack word and added at the array's end.
pub fn vector_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    let base = this.addr();
    e.call(EXTRA_DATA_GET_VIEWER_STRINGS, &args![this, strings]);
    let strings = strings.addr();
    e.with_stack(4, |e, slot| {
        let slot = slot.addr();
        let text = heading(e, VECTOR_RTTI);
        add_viewer_string(e, strings, slot, text);
        let text = e.call(ALLOCATE_TEXT, &args![0x37u32]).u32();
        let (x, y, z, w) = (
            component(e, base, 0),
            component(e, base, 1),
            component(e, base, 2),
            component(e, base, 3),
        );
        e.mem.set_u32(slot, text);
        e.call(NI_SPRINTF, &args![text, 0x37u32, FORMAT_VECTOR, x, y, z, w]);
        add_viewer_string(e, strings, slot, text);
    });
}

// Typed from 00a89b00
/// `NiVertWeightsExtraData::IsEqual` (Xbox PDB; `thiscall`, the other object): `NiExtraData`'s
/// comparison; its low byte made 1 when not 0 (`SETNZ AL`), the upper bytes kept.
pub fn weights_is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> u32 {
    let answer = e.call(EXTRA_DATA_IS_EQUAL, &args![this, other]).u32();
    (answer & 0xffff_ff00) | u32::from(answer & 0xff != 0)
}

// Typed from 00a89b20
/// `NiVertWeightsExtraData::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn weights_rtti(_e: &mut Engine) -> Ptr {
    Ptr::new(WEIGHTS_RTTI)
}

/// A new 0xC-byte `NiVertWeightsExtraData`: `NiExtraData`'s constructor and the vtable; null
/// when the allocation fails.
fn new_weights(e: &mut Engine) -> u32 {
    let block = allocate(e, WEIGHTS_SIZE);
    if block != 0 {
        e.call(EXTRA_DATA_CONSTRUCT, &args![block]);
        e.mem.set_u32(block, WEIGHTS_VTABLE);
    }
    block
}

// Typed from 00a89b30
/// `NiVertWeightsExtraData::CreateClone` (Xbox PDB; `thiscall`, the cloning process): a new
/// object, then the base's member copy into it (run with a null clone too). Answers the clone.
pub fn weights_create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    let block = new_weights(e);
    e.call(EXTRA_DATA_COPY_MEMBERS, &args![this, block, process]);
    Ptr::new(block)
}

// Typed from 00a89b80
/// `NiVertWeightsExtraData`'s creator (no words): a new object, or null.
pub fn weights_create(e: &mut Engine) -> Ptr {
    Ptr::new(new_weights(e))
}

// Typed from 00a89bb0
/// `NiVertWeightsExtraData`'s deleting destructor (Xbox PDB; `thiscall`, the flags): the
/// vtable, `NiExtraData`'s destructor body, and for bit 0 the 0xC-byte block released. Answers
/// `this`.
pub fn weights_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    e.mem.set_u32(this.addr(), WEIGHTS_VTABLE);
    e.call(EXTRA_DATA_DESTRUCT, &args![this]);
    if flags & 1 != 0 {
        free_sized(e, this.addr(), WEIGHTS_SIZE);
    }
    this
}

// Typed from 00a89be0
/// `NiVertWeightsExtraData::LoadBinary` (Xbox PDB; `thiscall`, the stream): only before file
/// version `0x05000010` (`NiStream` +0xD8): `NiExtraData`'s load, a 4-byte count into the stream
/// argument's own stack word, then that many 4-byte weights read into one local and dropped.
pub fn weights_load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    if e.mem.u32(stream.addr().wrapping_add(0xd8)) >= 0x0500_0010 {
        return;
    }
    e.call(EXTRA_DATA_LOAD_BINARY, &args![this, stream]);
    // The size word, the weight, the return address word, the argument.
    e.with_stack(0x10, |e, frame| {
        let size_word = frame.addr();
        let weight = size_word + 4;
        let count = size_word + 0xc;
        e.mem.set_u32(count, stream.addr());
        transfer(e, READ, stream.addr(), count, (4, 1), size_word);
        let mut read = 0u32;
        while read < e.mem.u32(count) {
            transfer(e, READ, stream.addr(), weight, (4, 1), size_word);
            read += 1;
        }
    });
}

// Typed from 00a89c70
/// `NiVertWeightsExtraData::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array):
/// `NiExtraData`'s strings, then the class heading added at the array's end.
pub fn weights_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    e.call(EXTRA_DATA_GET_VIEWER_STRINGS, &args![this, strings]);
    let text = heading(e, WEIGHTS_RTTI);
    e.with_stack(4, |e, slot| {
        add_viewer_string(e, strings.addr(), slot.addr(), text);
    });
}
