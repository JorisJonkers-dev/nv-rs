// SPDX-License-Identifier: GPL-3.0-only
//! `NiPSysDragFieldModifier` (Xbox PDB source unit `nipsysdragfieldmodifier`): the drag field
//! modifier's deleting destructor, class record, clone, comparison, binary load and save and viewer
//! strings, and its updates: the particles' velocities scaled down by the drag of the field object,
//! with or without the distance limit, attenuation and direction.
//!
//! Each is typed from its translation in `engine-gamebryo`'s `units/niparticle`. The updates are x87
//! arithmetic in the exe's order: each float loaded (`FLD`) or read as a memory operand as the exe
//! reads it, each result stored back as a float; a NaN drag is not below 1.0, so it stops the
//! particle. The field modifier base's functions, the transforms, the point helpers, the square root
//! and the stream's link ids go by address; the allocator and the sized release (`crt`), the viewer
//! string formatters (`nimain_data`) and the string array's store (`process`) through `typed_call!`.

use super::{add_class_name, add_text, psys_allocate, psys_free_sized};
use crate::nimain_data::{self, transfer_bytes, READ, WRITE};
use engine_core::ptr::Ptr;
use engine_core::x87::{
    x87_add, x87_div, x87_load32, x87_m32, x87_mul, x87_quiet_bits, x87_store32, x87_sub,
};
use engine_core::{args, typed_call, Engine};

/// The class's `NiRTTI` record (its name pointer is the first word), its size and the vtable a clone
/// gets.
const RTTI: u32 = 0x0120_2770;
const SIZE: u32 = 0x40;
const CLONE_VTABLE: u32 = 0x010b_ff2c;
/// The fields (Xbox PDB): `m_bUseDirection` (+0x30, a byte) and `m_kDirection` (+0x34, a point).
const USE_DIRECTION: u32 = 0x30;
const DIRECTION: u32 = 0x34;
/// The `NiPSysFieldModifier` fields (Xbox PDB, PC offsets): the target (`m_pkTarget`, +0x10), the
/// field object (+0x18), the magnitude (+0x1C), the attenuation (+0x20), `m_bUseMaxDistance` (+0x24),
/// the maximum distance (+0x28) and its square (+0x2C).
const TARGET: u32 = 0x10;
const FIELD_OBJECT: u32 = 0x18;
const MAGNITUDE: u32 = 0x1c;
const ATTENUATION: u32 = 0x20;
const USE_MAX_DISTANCE: u32 = 0x24;
const MAX_DISTANCE: u32 = 0x28;
const MAX_DISTANCE_SQUARED: u32 = 0x2c;
/// `NiPoint3::ZERO`'s three words (`011f426c`).
const ZERO_POINT: u32 = 0x011f_426c;
/// The `double` 1.0 (`01012070`) the attenuation divisor adds.
const ONE: u32 = 0x0101_2070;
/// The particle data (`NiPSysData`) the updates read: the active count (+0x50), the positions (+0x20,
/// 12 bytes each) and the particle infos (+0x70, 0x1c bytes each: velocity at +0, last update at
/// +0x14).
const DATA_ACTIVE: u32 = 0x50;
const DATA_VERTICES: u32 = 0x20;
const DATA_INFOS: u32 = 0x70;
const INFO_SIZE: u32 = 0x1c;
const INFO_LAST_UPDATE: u32 = 0x14;
/// `NiAVObject`'s world transform (`m_kWorld`, +0x68, 0x34 bytes) and its translation (+0x24 of it).
const WORLD_TRANSFORM: u32 = 0x68;
const TRANSFORM_SIZE: u32 = 0x34;
const TRANSLATION: u32 = 0x24;

/// `NiPSysModifier`'s destructor body (`00c31750`); the field modifier's constructor (`00c31ff0`),
/// member copy (`00c32020`, clone, process), `IsEqual` (`00c32060`), `LoadBinary` (`00c32120`),
/// `SaveBinary` (`00c321f0`) and `GetViewerStrings` (`00c322b0`); all `thiscall`.
const MODIFIER_DESTRUCTOR: u32 = 0x00c3_1750;
const FIELD_MODIFIER_CONSTRUCTOR: u32 = 0x00c3_1ff0;
const FIELD_MODIFIER_COPY_MEMBERS: u32 = 0x00c3_2020;
const FIELD_MODIFIER_IS_EQUAL: u32 = 0x00c3_2060;
const FIELD_MODIFIER_LOAD_BINARY: u32 = 0x00c3_2120;
const FIELD_MODIFIER_SAVE_BINARY: u32 = 0x00c3_21f0;
const FIELD_MODIFIER_GET_VIEWER_STRINGS: u32 = 0x00c3_22b0;
/// `NiColor::LoadBinary` (`00a59be0`) and `SaveBinary` (`00a69780`), `NiPoint3::GetViewerString`
/// (`00a59af0`, a label) and the point comparison (`00439090`, nonzero when the points differ).
const POINT_LOAD_BINARY: u32 = 0x00a5_9be0;
const POINT_SAVE_BINARY: u32 = 0x00a6_9780;
const POINT_GET_VIEWER_STRING: u32 = 0x00a5_9af0;
const POINT_UNEQUAL: u32 = 0x0043_9090;
/// `NiTransform::InvertNonUniform` (`004b4880`), the transform product (`0062c250`), the point turned
/// by a transform (`004b4500`, returns the result) and the point's normalization (`004a0c10`).
const TRANSFORM_INVERT: u32 = 0x004b_4880;
const TRANSFORM_MULTIPLY: u32 = 0x0062_c250;
const TRANSFORM_POINT: u32 = 0x004b_4500;
const POINT_UNITIZE: u32 = 0x004a_0c10;
/// The CRT square root (`00ec6040`: the `ST0` value as a leading `f64`, the root back in `ST0`).
const SQRT: u32 = 0x00ec_6040;
/// The label "Use Direction" (`010bffd0`) and "Direction" (`01044b44`).
const LABEL_USE_DIRECTION: u32 = 0x010b_ffd0;
const LABEL_DIRECTION: u32 = 0x0104_4b44;

/// The word at `offset` of `object`.
fn word(e: &Engine, object: u32, offset: u32) -> u32 {
    e.mem.u32(object.wrapping_add(offset))
}

/// The three words of the point at `addr`.
fn point(e: &Engine, addr: u32) -> [u32; 3] {
    [e.mem.u32(addr), e.mem.u32(addr + 4), e.mem.u32(addr + 8)]
}

/// The velocity at `velocity` set to `NiPoint3::ZERO` (three words).
fn stop(e: &mut Engine, velocity: u32) {
    for word in 0..3 {
        let value = e.global::<u32>(ZERO_POINT + 4 * word);
        e.mem.set_u32(velocity + 4 * word, value);
    }
}

/// The velocity at `velocity` times `scale` (a value on the x87 stack): `FLD x; FMUL ST1`,
/// `FLD y; FMUL ST1`, `FMUL z`, each stored.
fn scale_velocity(e: &mut Engine, velocity: u32, scale: f64) {
    let x = x87_mul(x87_load32(e.mem.u32(velocity)), scale);
    e.mem.set_u32(velocity, x87_store32(x));
    let y = x87_mul(x87_load32(e.mem.u32(velocity + 4)), scale);
    e.mem.set_u32(velocity + 4, x87_store32(y));
    let z = x87_mul(scale, x87_m32(e.mem.u32(velocity + 8)));
    e.mem.set_u32(velocity + 8, x87_store32(z));
}

/// The field object's position in the particle system's space: the system's world transform
/// inverted (`004b4880`) times the field object's (`0062c250`), written to `product` (0x34 bytes)
/// through the locals of `frame` (0x68 bytes).
fn field_transform(e: &mut Engine, this: u32, frame: u32, product: u32) {
    let field_world = frame;
    let inverse = frame + TRANSFORM_SIZE;
    let field_object = word(e, this, FIELD_OBJECT);
    let words = e.mem.bytes(field_object + WORLD_TRANSFORM, TRANSFORM_SIZE);
    e.mem.write(field_world, &words);
    let target = word(e, this, TARGET);
    let words = e.mem.bytes(target + WORLD_TRANSFORM, TRANSFORM_SIZE);
    e.mem.write(product, &words);
    e.call(TRANSFORM_INVERT, &args![product, inverse]);
    e.call(TRANSFORM_MULTIPLY, &args![inverse, product, field_world]);
}

// Typed from 00c2c810
/// `NiPSysDragFieldModifier`'s deleting destructor (Xbox PDB; `thiscall`, the flags): the destructor
/// body (`00c31750`), then the sized release of 0x40 bytes when bit 0 of `flags` is set. Answers
/// `this`.
pub fn scalar_deleting_destructor(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    e.call(MODIFIER_DESTRUCTOR, &args![this]);
    if flags & 1 != 0 {
        psys_free_sized(e, this.addr(), SIZE);
    }
    this
}

// Typed from 00c2c800
/// `NiPSysDragFieldModifier::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn rtti(_e: &mut Engine) -> u32 {
    RTTI
}

// Typed from 00c2c830
/// The drag field's update without direction, attenuation or distance limit (no PDB name;
/// `thiscall`, the time, the particle data). For each active particle the drag is `(time - last
/// update) * magnitude`; at 1.0 or more (or a NaN) the velocity becomes `NiPoint3::ZERO`, otherwise
/// it is scaled by `1 - drag`.
pub fn update_plain(e: &mut Engine, this: Ptr, time: f32, data: Ptr) {
    let data = data.addr();
    let time = x87_load32(time.to_bits());
    let mut index: u16 = 0;
    while index < e.mem.u16(data + DATA_ACTIVE) {
        let info = e
            .mem
            .u32(data + DATA_INFOS)
            .wrapping_add(u32::from(index) * INFO_SIZE);
        let elapsed = x87_sub(time, x87_m32(e.mem.u32(info + INFO_LAST_UPDATE)));
        let magnitude = x87_m32(word(e, this.addr(), MAGNITUDE));
        let drag = x87_load32(x87_store32(x87_mul(elapsed, magnitude)));
        if drag < 1.0 {
            let scale = x87_load32(x87_store32(x87_sub(1.0, drag)));
            scale_velocity(e, info, scale);
        } else {
            stop(e, info);
        }
        index = index.wrapping_add(1);
    }
}

// Typed from 00c2c8d0
/// `NiPSysDragFieldModifier::CreateClone` (Xbox PDB; `thiscall`, the process): a 0x40-byte object
/// from the allocator (null when the allocation fails) through the `NiPSysFieldModifier` constructor,
/// this class's vtable, no direction use and a direction of `NiPoint3::ZERO`; the field modifier's
/// member copy into it, then the direction flag and the direction (by `MOV`). Returns the clone.
pub fn create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    let block = psys_allocate(e, SIZE);
    let clone = Ptr::new(block);
    if block != 0 {
        e.call(FIELD_MODIFIER_CONSTRUCTOR, &args![block]);
        e.mem.set_u32(block, CLONE_VTABLE);
        e.mem.set_u8(block + USE_DIRECTION, 0);
        for i in 0..3u32 {
            let word = e.global::<u32>(ZERO_POINT + 4 * i);
            e.mem.set_u32(block + DIRECTION + 4 * i, word);
        }
    }
    e.call(FIELD_MODIFIER_COPY_MEMBERS, &args![this, clone, process]);
    let use_direction = e.mem.u8(this.addr() + USE_DIRECTION);
    e.mem.set_u8(clone.addr() + USE_DIRECTION, use_direction);
    let direction = point(e, this.addr() + DIRECTION);
    for (i, word) in (0u32..).zip(direction) {
        e.mem.set_u32(clone.addr() + DIRECTION + 4 * i, word);
    }
    clone
}

// Typed from 00c2c950
/// `NiPSysDragFieldModifier::UpdateNoAttenuationNoDir` (engine map name; `thiscall`, the time, the
/// particle data): the update with a distance limit but no direction or attenuation. The field
/// object's position in the system's space; for each active particle the drag is `(time - last
/// update) * magnitude`; a drag of 0 leaves the particle alone, as does a squared distance from the
/// field object above `m_fMaxDistanceSqr` (or a NaN); otherwise, at 1.0 or more (or a NaN) the
/// velocity becomes `NiPoint3::ZERO`, else it is scaled by `1 - drag`.
#[allow(clippy::neg_cmp_op_on_partial_ord)] // A NaN takes the branch the exe's x87 compare takes.
pub fn update_no_attenuation_no_dir(e: &mut Engine, this: Ptr, time: f32, data: Ptr) {
    let data = data.addr();
    e.with_stack(0xa0, |e, frame| {
        let product = frame.addr() + 0x68;
        field_transform(e, this.addr(), frame.addr(), product);
        let origin = point(e, product + TRANSLATION).map(x87_load32);
        let mut index: u16 = 0;
        while index < e.mem.u16(data + DATA_ACTIVE) {
            let info = e
                .mem
                .u32(data + DATA_INFOS)
                .wrapping_add(u32::from(index) * INFO_SIZE);
            let elapsed = x87_sub(
                x87_load32(time.to_bits()),
                x87_m32(e.mem.u32(info + INFO_LAST_UPDATE)),
            );
            let magnitude = x87_m32(word(e, this.addr(), MAGNITUDE));
            let drag = x87_load32(x87_store32(x87_mul(elapsed, magnitude)));
            index = index.wrapping_add(1);
            if drag == 0.0 {
                continue;
            }
            let vertex = e
                .mem
                .u32(data + DATA_VERTICES)
                .wrapping_add(u32::from(index - 1) * 12);
            let position = point(e, vertex);
            let offset: [f64; 3] = std::array::from_fn(|i| {
                x87_load32(x87_store32(x87_sub(x87_load32(position[i]), origin[i])))
            });
            let yy = x87_mul(offset[1], offset[1]);
            let xx = x87_mul(offset[0], offset[0]);
            let zz = x87_mul(offset[2], offset[2]);
            let squared = x87_store32(x87_add(zz, x87_add(xx, yy)));
            let limit = x87_load32(word(e, this.addr(), MAX_DISTANCE_SQUARED));
            if !(limit >= x87_load32(squared)) {
                continue;
            }
            if 1.0 > drag {
                let scale = x87_load32(x87_store32(x87_sub(1.0, drag)));
                scale_velocity(e, info, scale);
            } else {
                stop(e, info);
            }
        }
    });
}

// Typed from 00c2cae0
/// `NiPSysDragFieldModifier::IsEqual` (Xbox PDB; `thiscall`, the other modifier): `NiPSysFieldModifier`'s,
/// the same direction flag, and equal directions (`00439090` on the other's answering 0).
pub fn is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    if !e.call(FIELD_MODIFIER_IS_EQUAL, &args![this, other]).bool() {
        return false;
    }
    if e.mem.u8(other.addr() + USE_DIRECTION) != e.mem.u8(this.addr() + USE_DIRECTION) {
        return false;
    }
    !e.call(
        POINT_UNEQUAL,
        &args![other.addr() + DIRECTION, this.addr() + DIRECTION],
    )
    .bool()
}

// Typed from 00c2cb20
/// `NiPSysDragFieldModifier::Update` (Xbox PDB; `thiscall`, the time, the particle data): nothing for
/// a magnitude of 0, no particles or no field object. Without direction and with an attenuation of 0
/// the simpler updates run (`update_no_attenuation_no_dir` with a distance limit, `update_plain`
/// without). Otherwise the field object's position (and, with a direction other than
/// `NiPoint3::ZERO`, the direction turned into the system's space and normalized) in the system's
/// space; for each active particle with an elapsed time other than 0 and, with a distance limit,
/// within `m_fMaxDistance`: the drag is `elapsed * magnitude * strength / (attenuation * distance +
/// 1.0)`, the strength 1.0 or, with a direction, the dot product of the direction and the normalized
/// velocity; at 1.0 or more (or a NaN) the velocity becomes `NiPoint3::ZERO`, otherwise it loses
/// `velocity * drag`. With a direction equal to `NiPoint3::ZERO` the exe reads a direction it never
/// wrote (an uninitialised local; here the frame's zeroed memory).
#[allow(clippy::neg_cmp_op_on_partial_ord)] // A NaN takes the branch the exe's x87 compare takes.
pub fn update(e: &mut Engine, this: Ptr, time: f32, data: Ptr) {
    let magnitude = x87_m32(word(e, this.addr(), MAGNITUDE));
    if 0.0 == magnitude {
        return;
    }
    if e.mem.u16(data.addr() + DATA_ACTIVE) == 0 || word(e, this.addr(), FIELD_OBJECT) == 0 {
        return;
    }
    if e.mem.u8(this.addr() + USE_DIRECTION) == 0
        && 0.0 == x87_m32(word(e, this.addr(), ATTENUATION))
    {
        let time = f32::from_bits(x87_quiet_bits(time.to_bits()));
        if e.mem.u8(this.addr() + USE_MAX_DISTANCE) != 0 {
            update_no_attenuation_no_dir(e, this, time, data);
        } else {
            update_plain(e, this, time, data);
        }
        return;
    }
    let data = data.addr();
    e.with_stack(0x100, |e, frame| {
        let product = frame.addr() + 0x68;
        let turned = frame.addr() + 0xa0;
        let direction = frame.addr() + 0xb0;
        let velocity = frame.addr() + 0xc0;
        field_transform(e, this.addr(), frame.addr(), product);
        if e.mem.u8(this.addr() + USE_DIRECTION) != 0 {
            let own = this.addr() + DIRECTION;
            if e.call(POINT_UNEQUAL, &args![own, ZERO_POINT]).bool() {
                let result = e.call(TRANSFORM_POINT, &args![product, turned, own]).u32();
                let words = e.mem.bytes(result, 12);
                e.mem.write(direction, &words);
                e.call(POINT_UNITIZE, &args![direction]);
            }
        }
        let origin = point(e, product + TRANSLATION);
        let mut index: u16 = 0;
        while index < e.mem.u16(data + DATA_ACTIVE) {
            let info = e
                .mem
                .u32(data + DATA_INFOS)
                .wrapping_add(u32::from(index) * INFO_SIZE);
            let current = index;
            index = index.wrapping_add(1);
            let elapsed = x87_store32(x87_sub(
                x87_load32(time.to_bits()),
                x87_m32(e.mem.u32(info + INFO_LAST_UPDATE)),
            ));
            if 0.0 == x87_m32(elapsed) {
                continue;
            }
            let vertex = e
                .mem
                .u32(data + DATA_VERTICES)
                .wrapping_add(u32::from(current) * 12);
            let position = point(e, vertex);
            let offset: [f64; 3] = std::array::from_fn(|i| {
                x87_load32(x87_store32(x87_sub(
                    x87_load32(position[i]),
                    x87_m32(origin[i]),
                )))
            });
            let xx = x87_mul(offset[0], offset[0]);
            let yy = x87_mul(offset[1], offset[1]);
            let zz = x87_mul(offset[2], offset[2]);
            let squared = x87_store32(x87_add(x87_add(yy, xx), zz));
            let root = e.call(SQRT, &args![x87_load32(squared)]).st0;
            let distance = x87_store32(x87_load32(x87_store32(root)));
            if e.mem.u8(this.addr() + USE_MAX_DISTANCE) != 0 {
                let limit = x87_load32(word(e, this.addr(), MAX_DISTANCE));
                if !(limit >= x87_load32(distance)) {
                    continue;
                }
            }
            let mut strength = 1.0f32.to_bits();
            if e.mem.u8(this.addr() + USE_DIRECTION) != 0 {
                let words = e.mem.bytes(info, 12);
                e.mem.write(velocity, &words);
                e.call(POINT_UNITIZE, &args![velocity]);
                let v = point(e, velocity);
                let d = point(e, direction);
                let yy = x87_mul(x87_load32(v[1]), x87_m32(d[1]));
                let xx = x87_mul(x87_load32(d[0]), x87_m32(v[0]));
                let zz = x87_mul(x87_load32(v[2]), x87_m32(d[2]));
                strength = x87_store32(x87_add(x87_add(yy, xx), zz));
            }
            let drag = x87_mul(
                x87_load32(elapsed),
                x87_m32(word(e, this.addr(), MAGNITUDE)),
            );
            let drag = x87_mul(drag, x87_m32(strength));
            let attenuation = x87_load32(word(e, this.addr(), ATTENUATION));
            let divisor = x87_mul(attenuation, x87_m32(distance));
            let divisor = x87_add(divisor, e.global::<f64>(ONE));
            let drag = x87_load32(x87_store32(x87_div(drag, divisor)));
            if drag < 1.0 {
                let change = [
                    x87_store32(x87_mul(x87_load32(e.mem.u32(info)), drag)),
                    x87_store32(x87_mul(x87_load32(e.mem.u32(info + 4)), drag)),
                    x87_store32(x87_mul(drag, x87_m32(e.mem.u32(info + 8)))),
                ];
                for (i, change) in (0u32..).zip(change) {
                    let slot = info + 4 * i;
                    let value = x87_sub(x87_load32(e.mem.u32(slot)), x87_m32(change));
                    e.mem.set_u32(slot, x87_store32(value));
                }
            } else {
                stop(e, info);
            }
        }
    });
}

// Typed from 00c2ce10
/// `NiPSysDragFieldModifier::LoadBinary` (Xbox PDB; `thiscall`, the stream): `NiPSysFieldModifier`'s,
/// then one byte (the direction flag, stored as 1 or 0) and the direction (`NiColor::LoadBinary`).
/// The byte is read into the stream argument's own stack word, so a short read tests that word's low
/// byte.
pub fn load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let stream = stream.addr();
    e.call(FIELD_MODIFIER_LOAD_BINARY, &args![this, stream]);
    e.with_stack(8, |e, locals| {
        let flag = locals.addr();
        e.mem.set_u32(flag, stream);
        transfer_bytes(e, READ, stream, flag, (1, 1), flag + 4);
        let use_direction = u8::from(e.mem.u8(flag) != 0);
        e.mem.set_u8(this.addr() + USE_DIRECTION, use_direction);
    });
    e.call(POINT_LOAD_BINARY, &args![this.addr() + DIRECTION, stream]);
}

// Typed from 00c2ce70
/// `NiPSysDragFieldModifier::SaveBinary` (Xbox PDB; `thiscall`, the stream): `NiPSysFieldModifier`'s,
/// then the direction flag (one byte) and the direction (`NiColor::SaveBinary`).
pub fn save_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let stream = stream.addr();
    e.call(FIELD_MODIFIER_SAVE_BINARY, &args![this, stream]);
    let use_direction = e.mem.u8(this.addr() + USE_DIRECTION);
    e.with_stack(8, |e, locals| {
        let flag = locals.addr();
        e.mem.set_u8(flag, use_direction);
        transfer_bytes(e, WRITE, stream, flag, (1, 1), flag + 4);
    });
    e.call(POINT_SAVE_BINARY, &args![this.addr() + DIRECTION, stream]);
}

// Typed from 00c2cec0
/// `NiPSysDragFieldModifier::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array):
/// `NiPSysFieldModifier`'s strings, the class name, the direction flag and the direction
/// (`NiPoint3::GetViewerString`).
pub fn get_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    let strings = strings.addr();
    e.call(FIELD_MODIFIER_GET_VIEWER_STRINGS, &args![this, strings]);
    add_class_name(e, strings, RTTI);
    // The exe's `_ov2` gets the flag byte as a word (the translation passes it whole); the typed
    // `of_bool` takes a `bool`, so the raw word goes with the call for the by-address runs.
    let use_direction = u32::from(e.mem.u8(this.addr() + USE_DIRECTION));
    let text = typed_call!(
        nimain_data::FAMILY,
        0x00a7_d370,
        nimain_data::viewer_strings::of_bool(
            e,
            Ptr::new(LABEL_USE_DIRECTION),
            use_direction != 0
        ) ; words LABEL_USE_DIRECTION, use_direction
    )
    .addr();
    add_text(e, strings, text);
    let string = e
        .call(
            POINT_GET_VIEWER_STRING,
            &args![this.addr() + DIRECTION, LABEL_DIRECTION],
        )
        .u32();
    add_text(e, strings, string);
}
