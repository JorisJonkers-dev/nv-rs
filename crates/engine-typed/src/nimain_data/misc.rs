// SPDX-License-Identifier: GPL-3.0-only
//! Unnamed `NiMain` helpers of batch `gamebryo-038` (the engine map names none of them): the square
//! root mantissa tables, a geometry's virtual pass through its child, the `NiNode` creator, the
//! renderer global's clear and the `NiRenderer` constructor, a shutdown step that deletes two
//! objects, a two-word point's load and save, a geometry's member copy, and the clamp of a colour
//! to 1.0.
//!
//! Each is typed from its translation in `engine-gamebryo`'s `units/nimain/run_*.rs`, which names
//! the source of every field. The square roots go through the CRT's `ci_sqrt` and the x87's
//! float store, as the exe does; the clamp compares as the x87 does (a NaN stays).

use crate::{crt, scene};
use engine_core::extend::jip_patches;
use engine_core::ptr::Ptr;
use engine_core::x87::{x87_load32, x87_quiet_bits, x87_store32};
use engine_core::{args, typed_call, Engine};

/// `00aa1070` (`cdecl`, the size): allocates a block.
const ALLOCATE_BLOCK: u32 = 0x00aa_1070;
/// The `NiNode` vtable, and the vtable of its child array (`NiTObjectArray<NiPointer<NiAVObject>>`,
/// at +0x9C).
const NODE_VTABLE: u32 = 0x0109_b5ac;
const CHILD_ARRAY_VTABLE: u32 = 0x0101_fbd4;
/// `NiRenderer::ms_pkRenderer` (`011f4748`) and `NiRenderer`'s vtable.
const RENDERER_INSTANCE: u32 = 0x011f_4748;
const RENDERER_VTABLE: u32 = 0x0109_bb94;
/// The `NiObject` constructor body (`00a5d3a0`, `thiscall`).
const OBJECT_CONSTRUCT: u32 = 0x00a5_d3a0;
/// The `InitializeCriticalSection` import slot (`stdcall`, the section).
const INITIALIZE_CRITICAL_SECTION: u32 = 0x00fd_f054;
/// The two objects the shutdown step `00a632b0` deletes, in its order.
const SHUTDOWN_OBJECTS: [u32; 2] = [0x011f_4784, 0x011f_4788];
/// `NiGeometry::CopyMembers` (`00a5ac90`, `thiscall`, clone and cloning process).
const GEOMETRY_COPY_MEMBERS: u32 = 0x00a5_ac90;
/// JIP's seam in the member copy (`MOV EAX,[ESI+0x9C]; MOV [EDI+0x9C],EAX` at `00a68d6b`).
const JIP_CLONE_WORD: u32 = 0x00a6_8d6b;

/// The mantissa bits of the square root of the float with bits `bits`: `FLD`, the CRT's
/// `ci_sqrt`, `FSTP` as a float (a NaN quieted), the low 23 bits.
fn root_mantissa(e: &mut Engine, bits: u32) -> u32 {
    let root = typed_call!(
        crt::FAMILY,
        0x00ec_6040,
        crt::math::ci_sqrt(e, x87_load32(bits))
    );
    x87_quiet_bits(x87_store32(root)) & 0x007f_ffff
}

// Typed from 00a59b50
/// The square root tables (`cdecl`, no words): 0x400 bytes from `00aa1070`, entry `i` of the
/// first 0x80 words the mantissa of the root of the float with bits `(0x3f80 | i) << 16` (1.0 to
/// just under 2.0), entry `i` of the second (+0x200) of `(0x4000 | i) << 16` (2.0 to just under
/// 4.0), the two filled in turn. Answers the block.
pub fn square_root_tables(e: &mut Engine) -> Ptr {
    let table = e.call(ALLOCATE_BLOCK, &args![0x400u32]).u32();
    for index in 0..0x80u32 {
        let low = root_mantissa(e, (index | 0x3f80) << 16);
        e.mem.set_u32(table.wrapping_add(index * 4), low);
        let high = root_mantissa(e, (index | 0x4000) << 16);
        e.mem.set_u32(table.wrapping_add(0x200 + index * 4), high);
    }
    Ptr::new(table)
}

// Typed from 00a59c90
/// A geometry's virtual pass (`thiscall`, one word): vtable slot +0xA8 of `this` with
/// (`argument`, 0), then, when the object at +0x18 is there, its slot +0xFC.
pub fn pass_to_child(e: &mut Engine, this: Ptr, argument: u32) {
    e.vcall(this.addr(), 0xa8, &args![argument, 0u32]);
    let child = e.mem.u32(this.addr().wrapping_add(0x18));
    if child != 0 {
        e.vcall(child, 0xfc, &args![]);
    }
}

// Typed from 00a5f030
/// The `NiNode` creator (no words): 0xAC bytes from `operator new`, null when it fails;
/// otherwise `NiAVObject`'s constructor, the `NiNode` vtable, and at +0x9C an empty child
/// array (capacity, element count, base and size 0, grow-by 1, its vtable). Answers the block.
pub fn node_create(e: &mut Engine) -> u32 {
    let block = typed_call!(crt::FAMILY, 0x00aa_13e0, crt::ni_file::allocate(e, 0xacu32));
    if block == 0 {
        return 0;
    }
    typed_call!(
        scene::FAMILY,
        0x00a5_aa20,
        scene::node::object_new(e, Ptr::new(block))
    );
    e.mem.set_u32(block, NODE_VTABLE);
    let children = block.wrapping_add(0x9c);
    e.mem.set_u16(children.wrapping_add(8), 0);
    e.mem.set_u16(children.wrapping_add(0xc), 0);
    e.mem.set_u32(children.wrapping_add(4), 0);
    e.mem.set_u16(children.wrapping_add(0xe), 1);
    e.mem.set_u16(children.wrapping_add(0xa), 0);
    e.mem.set_u32(children, CHILD_ARRAY_VTABLE);
    block
}

// Typed from 00a62ae0
/// Clears the renderer global (`NiRenderer::ms_pkRenderer`, no words).
pub fn clear_renderer(e: &mut Engine) {
    e.mem.set_u32(RENDERER_INSTANCE, 0);
}

// Typed from 00a62af0
/// `NiRenderer`'s constructor (`thiscall`): the `NiObject` constructor, the vtable, no
/// accumulator (+0x08) or error shader (+0x14), the three critical sections (+0x80, +0x100,
/// +0x180) initialised, the frame state (+0x200), frame id (+0x204) and the two flag bytes
/// (+0x208, +0x209) cleared, and the renderer global set to `this`. Answers `this`.
pub fn renderer_new(e: &mut Engine, this: Ptr) -> Ptr {
    let base = this.addr();
    e.call(OBJECT_CONSTRUCT, &args![this]);
    e.mem.set_u32(base, RENDERER_VTABLE);
    e.mem.set_u32(base.wrapping_add(0x08), 0);
    e.mem.set_u32(base.wrapping_add(0x14), 0);
    for offset in [0x80u32, 0x100, 0x180] {
        e.call(
            INITIALIZE_CRITICAL_SECTION,
            &args![base.wrapping_add(offset)],
        );
    }
    e.mem.set_u32(base.wrapping_add(0x200), 0);
    e.mem.set_u32(base.wrapping_add(0x204), 0);
    e.mem.set_u8(base.wrapping_add(0x208), 0);
    e.mem.set_u8(base.wrapping_add(0x209), 0);
    e.mem.set_u32(RENDERER_INSTANCE, base);
    this
}

// Typed from 00a632b0
/// A `NiMain` shutdown step (no words): the objects at `011f4784` and then `011f4788`, when
/// there, deleted through their vtable slot 0 with 1. The pointers stay.
pub fn delete_shutdown_objects(e: &mut Engine) {
    for slot in SHUTDOWN_OBJECTS {
        let object = e.mem.u32(slot);
        if object != 0 {
            e.vcall(object, 0, &args![1u32]);
        }
    }
}

/// The two-word point load and save: the size word is the stream argument's own stack slot,
/// which holds the stream until the first transfer sets it.
fn transfer_point(e: &mut Engine, which: (u32, u32), this: Ptr, stream: u32) {
    e.with_stack(4, |e, size_word| {
        let size_word = size_word.addr();
        e.mem.set_u32(size_word, stream);
        for offset in [0u32, 4] {
            super::transfer(
                e,
                which,
                stream,
                this.addr().wrapping_add(offset),
                (4, 1),
                size_word,
            );
        }
    });
}

// Typed from 00a68c80
/// The inlined two-word point load (`thiscall`, the stream): the words at `this` and `this +
/// 4`, 4 bytes each, through the stream's input.
pub fn load_point(e: &mut Engine, this: Ptr, stream: u32) {
    transfer_point(e, super::READ, this, stream);
}

// Typed from 00a68ce0
/// The inlined two-word point save (`thiscall`, the stream): the words at `this` and `this +
/// 4`, 4 bytes each, through the stream's output.
pub fn save_point(e: &mut Engine, this: Ptr, stream: u32) {
    transfer_point(e, super::WRITE, this, stream);
}

// Typed from 00a68d40
/// A geometry class's member copy (`thiscall`, clone and cloning process):
/// `NiGeometry::CopyMembers` on `this`, then the words at +0xA4 and +0xA8 and the byte at
/// +0x9C copied into the clone. JIP's seam at `00a68d6b` (when JIP is installed and a handler
/// answers) copies the whole word at +0x9C instead.
pub fn copy_members(e: &mut Engine, this: Ptr, clone: u32, cloning: u32) {
    let this = this.addr();
    e.call(GEOMETRY_COPY_MEMBERS, &args![this, clone, cloning]);
    for offset in [0xa4u32, 0xa8] {
        let value = e.mem.u32(this.wrapping_add(offset));
        e.mem.set_u32(clone.wrapping_add(offset), value);
    }
    let whole_word =
        e.jip_patches() & jip_patches::INSTALLED != 0 && e.site(JIP_CLONE_WORD, &[]).is_some();
    if whole_word {
        let value = e.mem.u32(this.wrapping_add(0x9c));
        e.mem.set_u32(clone.wrapping_add(0x9c), value);
    } else {
        let flag = e.mem.u8(this.wrapping_add(0x9c));
        e.mem.set_u8(clone.wrapping_add(0x9c), flag);
    }
}

// Typed from 00a69690
/// Clamps the three floats at `this` to at most 1.0 (`thiscall`): each greater than 1.0
/// becomes 1.0; a NaN stays (the x87's compare is unordered).
pub fn clamp_to_one(e: &mut Engine, this: Ptr) {
    for i in 0..3u32 {
        let address = this.addr().wrapping_add(4 * i);
        if f32::from_bits(e.mem.u32(address)) > 1.0 {
            e.mem.set_u32(address, 1.0f32.to_bits());
        }
    }
}
