// SPDX-License-Identifier: GPL-3.0-only
//! `NiPSysDragModifier` (Xbox PDB source unit `nipsysdragmodifier`): the drag modifier's
//! deleting destructor, class record, constructor and stream factory, binary load and save, clone,
//! comparison and viewer strings, and its update: the particles pulled along the drag object's
//! axis, the drag falling off with the distance beyond its range.
//!
//! Each is typed from its translation in `engine-gamebryo`'s `units/niparticle`. The update is x87
//! arithmetic, kept in the exe's order instruction by instruction: each float a particle or the
//! transforms hold is loaded (`FLD`) or memory-operand-read (`FMUL dword`) as the exe reads it, each
//! result stored back as a float. The modifier base's functions, the transforms, the point helpers,
//! the square root and the stream's link ids go by address; the allocator and the sized release
//! (`crt`), the viewer string formatters (`nimain_data`) and the string array's store (`process`)
//! through `typed_call!`.

use super::{add_class_name, add_text, psys_allocate, psys_free_sized, viewer_float, viewer_text};
use crate::nimain_data::{transfer_bytes, READ, WRITE};
use engine_core::ptr::Ptr;
use engine_core::x87::{
    x87_add, x87_div, x87_load32, x87_m32, x87_mul, x87_quiet_bits, x87_store32, x87_sub,
};
use engine_core::{args, Engine};

/// The class's `NiRTTI` record (its name pointer is the first word), its vtable and its size.
const RTTI: u32 = 0x0120_2768;
const VTABLE: u32 = 0x010b_fe44;
const SIZE: u32 = 0x34;
/// The fields (Xbox PDB): the drag object (+0x18), the axis (+0x1C, three floats), the percentage
/// (+0x28), the range (+0x2C) and the falloff (+0x30).
const DRAG_OBJECT: u32 = 0x18;
const AXIS: u32 = 0x1c;
const PERCENTAGE: u32 = 0x28;
const RANGE: u32 = 0x2c;
const FALLOFF: u32 = 0x30;
/// The constructor's defaults: the axis (three floats at `011a946c`), the percentage (the float at
/// `010181bc`, 0.05) and the range and falloff (the float at `010bfe38`, `FLT_MAX`).
const DEFAULT_AXIS: u32 = 0x011a_946c;
const DEFAULT_PERCENTAGE: u32 = 0x0101_81bc;
const DEFAULT_RANGE: u32 = 0x010b_fe38;

/// `NiPSysModifier`'s constructor (`00c31720`), destructor body (`00c31750`), `LoadBinary`
/// (`00c318b0`), member copy (`00c31780`: clone, process), `SaveBinary` (`00c31950`), `IsEqual`
/// (`00c31830`) and `GetViewerStrings` (`00c319e0`); all `thiscall`.
const MODIFIER_CONSTRUCTOR: u32 = 0x00c3_1720;
const MODIFIER_DESTRUCTOR: u32 = 0x00c3_1750;
const MODIFIER_LOAD_BINARY: u32 = 0x00c3_18b0;
const MODIFIER_COPY_MEMBERS: u32 = 0x00c3_1780;
const MODIFIER_SAVE_BINARY: u32 = 0x00c3_1950;
const MODIFIER_IS_EQUAL: u32 = 0x00c3_1830;
const MODIFIER_GET_VIEWER_STRINGS: u32 = 0x00c3_19e0;
/// `NiColor::LoadBinary` (`00a59be0`, the axis), `NiStream`'s link id read (`00a645b0`, one word),
/// `NiColor::SaveBinary` (`00a69780`), `NiPoint3::GetViewerString` (`00a59af0`, a label) and the
/// point comparison (`00439090`, a nonzero answer for unequal points).
const COLOR_LOAD_BINARY: u32 = 0x00a5_9be0;
const READ_LINK_ID: u32 = 0x00a6_45b0;
const POINT_SAVE_BINARY: u32 = 0x00a6_9780;
const POINT_GET_VIEWER_STRING: u32 = 0x00a5_9af0;
const POINT_UNEQUAL: u32 = 0x0043_9090;
/// `NiStream::SaveLinkID` (`+0x30`) and `NiObject::IsEqual` (`+0x5C`) slots.
const STREAM_SAVE_LINK_ID_SLOT: u32 = 0x30;
const IS_EQUAL_SLOT: u32 = 0x5c;
/// `NiTransform::InvertNonUniform` (`004b4880`), the transform product (`0062c250`), the point
/// turned by a transform (`004b4500`, returns the result) and the point's normalization
/// (`004a0c10`).
const TRANSFORM_INVERT: u32 = 0x004b_4880;
const TRANSFORM_MULTIPLY: u32 = 0x0062_c250;
const TRANSFORM_POINT: u32 = 0x004b_4500;
const POINT_UNITIZE: u32 = 0x004a_0c10;
/// The CRT square root (`00ec6040`: the `ST0` value as a leading `f64`, the root back in `ST0`).
const SQRT: u32 = 0x00ec_6040;
/// The `double`s the update divides the elapsed time by (`010bfee8`) and compares the scaled
/// strength with (`01012070`, 1.0).
const TIME_STEP: u32 = 0x010b_fee8;
const ONE: u32 = 0x0101_2070;
/// `NiAVObject`'s world transform (`m_kWorld`, +0x68, 0x34 bytes), its translation (+0x24 of it),
/// `NiObjectNET`'s name (+8), and the modifier's target (`m_pkTarget`, +0x10).
const WORLD_TRANSFORM: u32 = 0x68;
const TRANSFORM_SIZE: u32 = 0x34;
const TRANSLATION: u32 = 0x24;
const OBJECT_NAME: u32 = 0x8;
const MODIFIER_TARGET: u32 = 0x10;
/// The particle data (`NiPSysData`) the update reads: the active count (+0x50), the positions (+0x20,
/// 12 bytes each) and the particle infos (+0x70, 0x1c bytes each: velocity at +0, last update at
/// +0x14).
const DATA_ACTIVE: u32 = 0x50;
const DATA_VERTICES: u32 = 0x20;
const DATA_INFOS: u32 = 0x70;
const INFO_SIZE: u32 = 0x1c;
const INFO_LAST_UPDATE: u32 = 0x14;
/// The labels "Drag Object" (`010bff18`), "Drag Axis" (`010bff0c`), "Percentage" (`010bff00`),
/// "Range" (`01062600`) and "RangeFalloff" (`010bfef0`), and "None" (`0102909c`) for no drag object.
const LABEL_DRAG_OBJECT: u32 = 0x010b_ff18;
const LABEL_DRAG_AXIS: u32 = 0x010b_ff0c;
const LABEL_PERCENTAGE: u32 = 0x010b_ff00;
const LABEL_RANGE: u32 = 0x0106_2600;
const LABEL_FALLOFF: u32 = 0x010b_fef0;
const TEXT_NONE: u32 = 0x0102_909c;

/// The word at `offset` of `object`.
fn word(e: &Engine, object: Ptr, offset: u32) -> u32 {
    e.mem.u32(object.addr().wrapping_add(offset))
}

/// The three words of the point at `addr`.
fn point(e: &Engine, addr: u32) -> [u32; 3] {
    [e.mem.u32(addr), e.mem.u32(addr + 4), e.mem.u32(addr + 8)]
}

/// The constructor the stream factory and `CreateClone` run (no PDB name; `thiscall`): the
/// `NiPSysModifier` constructor, the vtable, no drag object, the axis from `011a946c`, the
/// percentage from `010181bc`, the range and the falloff from `010bfe38` (the two floats through the
/// x87 stack). Answers `this`.
pub fn construct(e: &mut Engine, this: Ptr) -> Ptr {
    e.call(MODIFIER_CONSTRUCTOR, &args![this]);
    let percentage = x87_quiet_bits(e.global::<u32>(DEFAULT_PERCENTAGE));
    e.mem.set_u32(this.addr(), VTABLE);
    e.mem.set_u32(this.addr().wrapping_add(DRAG_OBJECT), 0);
    for word in 0..3 {
        let value = e.global::<u32>(DEFAULT_AXIS + 4 * word);
        e.mem.set_u32(this.addr() + AXIS + 4 * word, value);
    }
    e.mem
        .set_u32(this.addr().wrapping_add(PERCENTAGE), percentage);
    let range = x87_quiet_bits(e.global::<u32>(DEFAULT_RANGE));
    e.mem.set_u32(this.addr().wrapping_add(RANGE), range);
    e.mem.set_u32(this.addr().wrapping_add(FALLOFF), range);
    this
}

// Typed from 00c23cf0
/// `NiPSysDragModifier`'s deleting destructor (Xbox PDB; `thiscall`, the flags): the destructor body
/// (`00c31750`), then the sized release of 0x34 bytes when bit 0 of `flags` is set. Answers `this`.
pub fn scalar_deleting_destructor(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    e.call(MODIFIER_DESTRUCTOR, &args![this]);
    if flags & 1 != 0 {
        psys_free_sized(e, this.addr(), SIZE);
    }
    this
}

// Typed from 00c2c0a0
/// `NiPSysDragModifier::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn rtti(_e: &mut Engine) -> u32 {
    RTTI
}

// Typed from 00c2c030
/// The `NiPSysDragModifier` constructor (no PDB name; `thiscall`): see [`construct`]. Answers
/// `this`.
pub fn fn_00c2c030(e: &mut Engine, this: Ptr) -> Ptr {
    construct(e, this)
}

// Typed from 00c2c080
/// The `NiPSysDragModifier` stream factory (no PDB name; `cdecl`, no arguments): a 0x34-byte object
/// from the allocator given to the constructor; null when the allocation fails.
pub fn stream_creator(e: &mut Engine) -> Ptr {
    let object = Ptr::new(psys_allocate(e, SIZE));
    if object.is_null() {
        return Ptr::NULL;
    }
    construct(e, object)
}

// Typed from 00c2c450
/// `NiPSysDragModifier::LoadBinary` (Xbox PDB; `thiscall`, the stream): `NiPSysModifier`'s, a link
/// id (`00a645b0`, the drag object), the axis (`NiColor::LoadBinary`), then the percentage, range
/// and falloff (4 bytes each; the component-size word is the stream argument's stack word).
pub fn load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let s = stream.addr();
    e.call(MODIFIER_LOAD_BINARY, &args![this, s]);
    e.call(READ_LINK_ID, &args![s]);
    e.call(COLOR_LOAD_BINARY, &args![this.addr() + AXIS, s]);
    e.with_stack(4, |e, slot| {
        for field in [PERCENTAGE, RANGE, FALLOFF] {
            transfer_bytes(e, READ, s, this.addr() + field, (4, 4), slot.addr());
        }
    });
}

// Typed from 00c2c0b0
/// `NiPSysDragModifier::CreateClone` (Xbox PDB; `thiscall`, the process): a 0x34-byte object from
/// the allocator through the constructor (null when the allocation fails), `NiPSysModifier`'s member
/// copy into it, then the axis (by `MOV`) and the percentage, range and falloff (through the x87
/// stack). The drag object is not copied here. Returns the clone.
pub fn create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    let block = psys_allocate(e, SIZE);
    let clone = if block == 0 {
        Ptr::NULL
    } else {
        construct(e, Ptr::new(block))
    };
    e.call(MODIFIER_COPY_MEMBERS, &args![this, clone, process]);
    for word in 0..3 {
        let value = e.mem.u32(this.addr() + AXIS + 4 * word);
        e.mem.set_u32(clone.addr() + AXIS + 4 * word, value);
    }
    for field in [PERCENTAGE, RANGE, FALLOFF] {
        let value = x87_quiet_bits(word(e, this, field));
        e.mem.set_u32(clone.addr().wrapping_add(field), value);
    }
    clone
}

/// `(y * y + x * x) + z * z` as the update computes squared lengths (`FMULP`, `FADDP`, `FMUL ST0`;
/// one call per instruction).
fn squared_length(v: [f64; 3]) -> f64 {
    let xx = x87_mul(v[0], v[0]);
    let yy = x87_mul(v[1], v[1]);
    let zz = x87_mul(v[2], v[2]);
    x87_add(x87_add(yy, xx), zz)
}

// Typed from 00c2c170
/// `NiPSysDragModifier::Update` (Xbox PDB; `thiscall`, the time, the particle data): with a positive
/// percentage, active particles and a drag object: the drag axis in the particle system's space (the
/// inverse of the system's world transform times the drag object's, applied to the axis, normalized;
/// its squared length kept), then for each active particle: its distance from the drag object's
/// position in that space; the strength is the percentage, scaled by `1 - (distance - range) /
/// (falloff - range)` beyond the range, and the particle is skipped at or beyond the falloff; the
/// elapsed time is `(time - last update) / 0.0333..` (the `double` at `010bfee8`). The velocity loses
/// `strength * elapsed` of its part along the axis (all of it when that product is above 1.0).
/// The x87 arithmetic is done instruction by instruction in the exe's order.
#[allow(clippy::neg_cmp_op_on_partial_ord)] // A NaN takes the branch the exe's x87 compare takes.
pub fn update(e: &mut Engine, this: Ptr, time: f32, data: Ptr) {
    if !(0.0 < x87_m32(word(e, this, PERCENTAGE))) {
        return;
    }
    let data = data.addr();
    if e.mem.u16(data + DATA_ACTIVE) == 0 {
        return;
    }
    let drag_object = word(e, this, DRAG_OBJECT);
    if drag_object == 0 {
        return;
    }
    e.with_stack(0x100, |e, locals| {
        // The exe's frame: the drag object's world transform, the system's (later the product), the
        // inverse, and the turned axis.
        let drag_world = locals.addr();
        let system_world = locals.addr() + 0x40;
        let inverse = locals.addr() + 0x80;
        let turned = locals.addr() + 0xc0;
        let axis_slot = locals.addr() + 0xd0;
        let words = e.mem.bytes(drag_object + WORLD_TRANSFORM, TRANSFORM_SIZE);
        e.mem.write(drag_world, &words);
        let target = e.mem.u32(this.addr() + MODIFIER_TARGET);
        let words = e.mem.bytes(target + WORLD_TRANSFORM, TRANSFORM_SIZE);
        e.mem.write(system_world, &words);
        e.call(TRANSFORM_INVERT, &args![system_world, inverse]);
        e.call(
            TRANSFORM_MULTIPLY,
            &args![inverse, system_world, drag_world],
        );
        let axis = this.addr() + AXIS;
        let result = e
            .call(TRANSFORM_POINT, &args![system_world, turned, axis])
            .u32();
        let words = e.mem.bytes(result, 12);
        e.mem.write(axis_slot, &words);
        e.call(POINT_UNITIZE, &args![axis_slot]);
        let axis_bits = [
            e.mem.u32(axis_slot),
            e.mem.u32(axis_slot + 4),
            e.mem.u32(axis_slot + 8),
        ];
        let axis = axis_bits.map(x87_load32);
        let length_squared = x87_store32(squared_length(axis));
        let falloff = word(e, this, FALLOFF);
        let range = word(e, this, RANGE);
        let span = x87_store32(x87_sub(x87_load32(falloff), x87_m32(range)));
        // The system's translation in the product.
        let origin = [
            e.mem.u32(system_world + TRANSLATION),
            e.mem.u32(system_world + TRANSLATION + 4),
            e.mem.u32(system_world + TRANSLATION + 8),
        ];
        let mut index: u16 = 0;
        while index < e.mem.u16(data + DATA_ACTIVE) {
            let vertex = e
                .mem
                .u32(data + DATA_VERTICES)
                .wrapping_add(u32::from(index) * 12);
            let position = point(e, vertex);
            let info = e
                .mem
                .u32(data + DATA_INFOS)
                .wrapping_add(u32::from(index) * INFO_SIZE);
            let offset: [u32; 3] = std::array::from_fn(|i| {
                x87_store32(x87_sub(x87_load32(position[i]), x87_m32(origin[i])))
            });
            let offset = offset.map(x87_load32);
            let squared = x87_store32(squared_length(offset));
            let root = e.call(SQRT, &args![x87_load32(squared)]).st0;
            let mut distance = x87_store32(x87_load32(x87_store32(root)));
            let mut strength = x87_quiet_bits(word(e, this, PERCENTAGE));
            let elapsed = x87_sub(
                x87_load32(time.to_bits()),
                x87_m32(e.mem.u32(info + INFO_LAST_UPDATE)),
            );
            let elapsed = x87_store32(x87_div(elapsed, e.global::<f64>(TIME_STEP)));
            let range = word(e, this, RANGE);
            let loaded = x87_load32(distance);
            if x87_load32(range) < loaded {
                let falloff = word(e, this, FALLOFF);
                let falloff = x87_load32(falloff);
                if falloff <= loaded {
                    index = index.wrapping_add(1);
                    continue;
                }
                distance = x87_store32(x87_sub(loaded, x87_m32(range)));
                let ratio = x87_div(x87_load32(distance), x87_m32(span));
                let scale = x87_sub(1.0, ratio);
                strength = x87_store32(x87_mul(scale, x87_m32(strength)));
            }
            // The dot product: `vz * Dz + (vy * Dy + vx * Dx)`.
            let velocity =
                [e.mem.u32(info), e.mem.u32(info + 4), e.mem.u32(info + 8)].map(x87_load32);
            let xy = x87_add(x87_mul(velocity[1], axis[1]), x87_mul(velocity[0], axis[0]));
            let dot = x87_store32(x87_add(x87_mul(velocity[2], axis[2]), xy));
            let elapsed = x87_load32(elapsed);
            let strength = x87_load32(strength);
            let scaled = x87_mul(elapsed, strength);
            let factor = if scaled > e.global::<f64>(ONE) {
                let ratio = x87_div(-x87_load32(dot), x87_m32(length_squared));
                x87_load32(x87_store32(ratio))
            } else {
                let negated = x87_mul(elapsed, -strength);
                let ratio = x87_div(x87_load32(dot), x87_m32(length_squared));
                x87_load32(x87_store32(x87_mul(negated, ratio)))
            };
            let change = [
                x87_store32(x87_mul(axis[0], factor)),
                x87_store32(x87_mul(axis[1], factor)),
                x87_store32(x87_mul(axis[2], factor)),
            ];
            let x = x87_add(x87_load32(change[0]), x87_m32(e.mem.u32(info)));
            e.mem.set_u32(info, x87_store32(x));
            let y = x87_add(x87_load32(e.mem.u32(info + 4)), x87_m32(change[1]));
            e.mem.set_u32(info + 4, x87_store32(y));
            let z = x87_add(x87_load32(e.mem.u32(info + 8)), x87_m32(change[2]));
            e.mem.set_u32(info + 8, x87_store32(z));
            index = index.wrapping_add(1);
        }
    });
}

// Typed from 00c2c4f0
/// `NiPSysDragModifier::SaveBinary` (Xbox PDB; `thiscall`, the stream): `NiPSysModifier`'s, the drag
/// object's link id (`NiStream::SaveLinkID`, slot `+0x30`), the axis (`NiColor::SaveBinary`), then
/// the percentage, range and falloff (4 bytes each).
pub fn save_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let stream = stream.addr();
    e.call(MODIFIER_SAVE_BINARY, &args![this, stream]);
    let drag_object = word(e, this, DRAG_OBJECT);
    e.vcall(stream, STREAM_SAVE_LINK_ID_SLOT, &args![drag_object]);
    e.call(POINT_SAVE_BINARY, &args![this.addr() + AXIS, stream]);
    e.with_stack(4, |e, slot| {
        for field in [PERCENTAGE, RANGE, FALLOFF] {
            let value = this.addr() + field;
            transfer_bytes(e, WRITE, stream, value, (4, 4), slot.addr());
        }
    });
}

// Typed from 00c2c590
/// `NiPSysDragModifier::IsEqual` (Xbox PDB; `thiscall`, the other modifier): `NiPSysModifier`'s;
/// both or neither must have a drag object, and two must be equal (this one's `IsEqual`, slot
/// `+0x5C`, given the other's); the axes must be equal (`00439090` on the other's answering 0); then
/// equal percentage, range and falloff (`FUCOMPP`: a NaN is unequal).
pub fn is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    if !e.call(MODIFIER_IS_EQUAL, &args![this, other]).bool() {
        return false;
    }
    let ours = word(e, this, DRAG_OBJECT);
    let theirs = word(e, other, DRAG_OBJECT);
    if ours != 0 {
        if theirs == 0 {
            return false;
        }
        if !e.vcall(ours, IS_EQUAL_SLOT, &args![theirs]).bool() {
            return false;
        }
    } else if theirs != 0 {
        return false;
    }
    if e.call(
        POINT_UNEQUAL,
        &args![other.addr() + AXIS, this.addr() + AXIS],
    )
    .bool()
    {
        return false;
    }
    for field in [PERCENTAGE, RANGE, FALLOFF] {
        if x87_m32(word(e, this, field)) != x87_m32(word(e, other, field)) {
            return false;
        }
    }
    true
}

// Typed from 00c2c620
/// `NiPSysDragModifier::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array):
/// `NiPSysModifier`'s strings, the class name, the drag object's name (its `NiObjectNET` name, or
/// "None"), the axis (`NiPoint3::GetViewerString`), the percentage, the range and the falloff.
pub fn get_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    let strings = strings.addr();
    e.call(MODIFIER_GET_VIEWER_STRINGS, &args![this, strings]);
    add_class_name(e, strings, RTTI);
    let drag_object = word(e, this, DRAG_OBJECT);
    let text = if drag_object != 0 {
        e.mem.u32(drag_object + OBJECT_NAME)
    } else {
        TEXT_NONE
    };
    viewer_text(e, strings, LABEL_DRAG_OBJECT, text);
    let string = e
        .call(
            POINT_GET_VIEWER_STRING,
            &args![this.addr() + AXIS, LABEL_DRAG_AXIS],
        )
        .u32();
    add_text(e, strings, string);
    viewer_float(e, strings, LABEL_PERCENTAGE, this.addr() + PERCENTAGE);
    viewer_float(e, strings, LABEL_RANGE, this.addr() + RANGE);
    viewer_float(e, strings, LABEL_FALLOFF, this.addr() + FALLOFF);
}
