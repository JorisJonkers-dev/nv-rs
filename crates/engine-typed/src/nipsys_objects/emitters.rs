// SPDX-License-Identifier: GPL-3.0-only
//! `NiPSysEmitter`, `NiPSysVolumeEmitter` and `NiPSysCylinderEmitter` (Xbox PDB source units
//! `nipsysemitter`, `nipsysvolumeemitter` and `nipsyscylinderemitter`): the emitter's class
//! record, constructor with its settings, deleting destructor, binary load and save, comparison and
//! viewer strings; the volume emitter's emitter object setter; the cylinder emitter's class
//! record, deleting destructor, stream creator, clone, load and save, comparison and viewer
//! strings. The emission itself (`EmitParticles`, the volume placement) is upstream's `particles`
//! family.
//!
//! Each is typed from its translation in `engine-gamebryo`'s `units/niparticle`. A float the exe
//! moves through the x87 (`FLD`/`FSTP`) is quieted; the comparisons are the x87's (`FUCOMPP`: a NaN
//! equals nothing). The base classes' functions, the colour's and the fixed string's go by
//! address; the allocator and the sized release (`crt`), the viewer string formatters
//! (`nimain_data`) and the string array's store (`process`) through `typed_call!`.

use super::{add_class_name, add_text, psys_allocate, psys_free_sized, viewer_float};
use crate::nimain_data::{transfer_bytes, READ, WRITE};
use engine_core::ptr::Ptr;
use engine_core::x87::{x87_load32, x87_quiet_bits};
use engine_core::{args, Engine};

/// `NiPSysEmitter`'s `NiRTTI` record, the vtable its constructor stores and its size.
const EMITTER_RTTI: u32 = 0x0120_2540;
const EMITTER_VTABLE: u32 = 0x010b_de84;
const EMITTER_SIZE: u32 = 0x54;
/// `NiPSysEmitter`'s fields (Xbox PDB): `m_fSpeed` +0x18 to `m_fPlanarAngleVar` +0x2C (six
/// floats), `m_kInitialColor` +0x30 (an `NiColorA`), `m_fInitialRadius` +0x40, `m_fRadiusVar`
/// +0x44, `m_fLifeSpan` +0x48, `m_fLifeSpanVar` +0x4C, `m_fScale` +0x50.
const SPEED: u32 = 0x18;
const INITIAL_COLOR: u32 = 0x30;
const INITIAL_RADIUS: u32 = 0x40;
const RADIUS_VAR: u32 = 0x44;
const LIFE_SPAN: u32 = 0x48;
const LIFE_SPAN_VAR: u32 = 0x4c;
const SCALE: u32 = 0x50;
/// The six floats before the colour and the four after it, in the order the save, the
/// comparison and the viewer strings take them.
const BEFORE_COLOR: [u32; 6] = [SPEED, 0x1c, 0x20, 0x24, 0x28, 0x2c];
const AFTER_COLOR: [u32; 4] = [INITIAL_RADIUS, RADIUS_VAR, LIFE_SPAN, LIFE_SPAN_VAR];
/// Their labels: "Speed" to "Planar Angle Variation", then "Initial Radius" to "Life Span
/// Variation", and "Initial Color".
const LABELS_BEFORE_COLOR: [u32; 6] = [
    0x0104_4b18,
    0x010b_dfd0,
    0x010b_dfc4,
    0x010b_dfac,
    0x010b_df9c,
    0x010b_df84,
];
const LABELS_AFTER_COLOR: [u32; 4] = [0x010b_df64, 0x010b_df50, 0x010b_df44, 0x010b_df30];
const LABEL_INITIAL_COLOR: u32 = 0x010b_df74;
/// From file version 10.3.0.2 the radius variation is stored (`NiStream` +0xD8).
const VERSION_RADIUS_VAR: u32 = 0x0a03_0002;

/// `NiPSysModifier`'s constructor with a name and an order (`00c316a0`), destructor body
/// (`00c31750`), `LoadBinary` (`00c318b0`), `SaveBinary` (`00c31950`), `IsEqual` (`00c31830`) and
/// `GetViewerStrings` (`00c319e0`); all `thiscall`.
const MODIFIER_CONSTRUCT: u32 = 0x00c3_16a0;
const MODIFIER_DESTRUCT: u32 = 0x00c3_1750;
const MODIFIER_LOAD_BINARY: u32 = 0x00c3_18b0;
const MODIFIER_SAVE_BINARY: u32 = 0x00c3_1950;
const MODIFIER_IS_EQUAL: u32 = 0x00c3_1830;
const MODIFIER_GET_VIEWER_STRINGS: u32 = 0x00c3_19e0;
/// `NiColorA`'s `LoadBinary` (`00a69800`), `SaveBinary` (`00a698a0`) and `GetViewerString`
/// (`00a69720`), and its inequality (`004a4c90`); `thiscall` on the colour.
const COLOR_LOAD_BINARY: u32 = 0x00a6_9800;
const COLOR_SAVE_BINARY: u32 = 0x00a6_98a0;
const COLOR_GET_VIEWER_STRING: u32 = 0x00a6_9720;
const COLOR_UNEQUAL: u32 = 0x004a_4c90;
/// The `NiFixedString` handle of a C string (`00a5b690`, `cdecl`), the null handle's global
/// (`0109b220`) and `InterlockedDecrement` (the import at `00fdf1c4`).
const FIXED_STRING_FROM_TEXT: u32 = 0x00a5_b690;
const NULL_FIXED_STRING: u32 = 0x0109_b220;
const INTERLOCKED_DECREMENT: u32 = 0x00fd_f1c4;

/// `NiPSysVolumeEmitter::m_pkEmitterObj` (Xbox PDB, +0x54).
const EMITTER_OBJECT: u32 = 0x54;
/// `NiPSysVolumeEmitter`'s constructor (`00c31af0`), the jump to the emitter member copy
/// (`00c31b10`), `LoadBinary` (`00c31b20`), `SaveBinary` (`00c31b60`), `IsEqual` (`00c31b80`) and
/// `GetViewerStrings` (`00c31db0`); all `thiscall`.
const VOLUME_CONSTRUCT: u32 = 0x00c3_1af0;
const VOLUME_COPY_MEMBERS: u32 = 0x00c3_1b10;
const VOLUME_LOAD_BINARY: u32 = 0x00c3_1b20;
const VOLUME_SAVE_BINARY: u32 = 0x00c3_1b60;
const VOLUME_IS_EQUAL: u32 = 0x00c3_1b80;
const VOLUME_GET_VIEWER_STRINGS: u32 = 0x00c3_1db0;

/// `NiPSysCylinderEmitter`'s `NiRTTI` record, vtable and size; `m_fEmitterRadius` (+0x58) and
/// `m_fEmitterHeight` (+0x5C) (Xbox PDB); the labels "Radius" and "Height".
const CYLINDER_RTTI: u32 = 0x0120_2508;
const CYLINDER_VTABLE: u32 = 0x010b_d8b4;
const CYLINDER_SIZE: u32 = 0x60;
const RADIUS: u32 = 0x58;
const HEIGHT: u32 = 0x5c;
const LABEL_RADIUS: u32 = 0x0101_5a9c;
const LABEL_HEIGHT: u32 = 0x0109_dc84;

/// The float at `offset` of `object` as the x87 compares it.
fn float_at(e: &Engine, object: u32, offset: u32) -> f64 {
    x87_load32(e.mem.u32(object.wrapping_add(offset)))
}

/// The float at `offset` of `this` and of `other` equal as the x87 compares them.
fn same_float(e: &Engine, this: u32, other: u32, offset: u32) -> bool {
    float_at(e, other, offset) == float_at(e, this, offset)
}

// Typed from 00c21fd0
/// `NiPSysEmitter::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn emitter_rtti(_e: &mut Engine) -> Ptr {
    Ptr::new(EMITTER_RTTI)
}

// Typed from 00c21fe0
/// The `NiPSysEmitter` constructor with its settings (no PDB name; `thiscall`, `RET 0x40`):
/// `NiPSysModifier`'s constructor with the name's `NiFixedString` (the null handle for a null name,
/// else `00a5b690`'s, in a local released after) and the order; then the speed, declination and
/// planar angle with their variations (through the x87), the initial colour (four words), the
/// vtable, the initial radius, radius variation, life span and its variation, and a scale of 1.0.
/// Answers `this`.
#[allow(clippy::too_many_arguments)]
pub fn emitter_new(
    e: &mut Engine,
    this: Ptr,
    name: u32,
    order: u32,
    speed: f32,
    speed_var: f32,
    declination: f32,
    declination_var: f32,
    planar_angle: f32,
    planar_angle_var: f32,
    color_r: u32,
    color_g: u32,
    color_b: u32,
    color_a: u32,
    initial_radius: f32,
    life_span: f32,
    life_span_var: f32,
    radius_var: f32,
) -> Ptr {
    let base = this.addr();
    let handle = if name == 0 {
        e.mem.u32(NULL_FIXED_STRING)
    } else {
        e.call(FIXED_STRING_FROM_TEXT, &args![name]).u32()
    };
    e.with_stack(4, |e, local| {
        e.mem.set_u32(local.addr(), handle);
        e.call(MODIFIER_CONSTRUCT, &args![this, local, order]);
        let handle = e.mem.u32(local.addr());
        if handle != e.mem.u32(NULL_FIXED_STRING) {
            e.call(INTERLOCKED_DECREMENT, &args![handle.wrapping_sub(8)]);
        }
    });
    let floats = [
        speed,
        speed_var,
        declination,
        declination_var,
        planar_angle,
        planar_angle_var,
    ];
    for (offset, value) in BEFORE_COLOR.into_iter().zip(floats) {
        e.mem
            .set_u32(base.wrapping_add(offset), x87_quiet_bits(value.to_bits()));
    }
    for (i, word) in (0u32..).zip([color_r, color_g, color_b, color_a]) {
        e.mem
            .set_u32(base.wrapping_add(INITIAL_COLOR + 4 * i), word);
    }
    e.mem.set_u32(base, EMITTER_VTABLE);
    for (offset, value) in [
        (INITIAL_RADIUS, initial_radius),
        (RADIUS_VAR, radius_var),
        (LIFE_SPAN, life_span),
        (LIFE_SPAN_VAR, life_span_var),
    ] {
        e.mem
            .set_u32(base.wrapping_add(offset), x87_quiet_bits(value.to_bits()));
    }
    e.mem.set_u32(base.wrapping_add(SCALE), 1.0f32.to_bits());
    this
}

// Typed from 00c220a0
/// `NiPSysEmitter`'s deleting destructor (Xbox PDB; `thiscall`, the flags): `NiPSysModifier`'s
/// destructor body, and for bit 0 the 0x54-byte block released. Answers `this`.
pub fn emitter_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    e.call(MODIFIER_DESTRUCT, &args![this]);
    if flags & 1 != 0 {
        psys_free_sized(e, this.addr(), EMITTER_SIZE);
    }
    this
}

// Typed from 00c223b0
/// `NiPSysEmitter::LoadBinary` (Xbox PDB; `thiscall`, the stream): `NiPSysModifier`'s load, then
/// 4 bytes each of the six floats before the colour, the colour (`NiColorA::LoadBinary`), the
/// initial radius, the radius variation (from file version 10.3.0.2), the life span and its
/// variation. The scale is not read; the component size word is the stream argument's stack word.
pub fn emitter_load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let base = this.addr();
    e.call(MODIFIER_LOAD_BINARY, &args![this, stream]);
    let stream = stream.addr();
    e.with_stack(4, |e, slot| {
        let slot = slot.addr();
        for offset in BEFORE_COLOR {
            transfer_bytes(e, READ, stream, base.wrapping_add(offset), (4, 4), slot);
        }
        let color = base.wrapping_add(INITIAL_COLOR);
        e.call(COLOR_LOAD_BINARY, &args![color, stream]);
        transfer_bytes(
            e,
            READ,
            stream,
            base.wrapping_add(INITIAL_RADIUS),
            (4, 4),
            slot,
        );
        if e.mem.u32(stream.wrapping_add(0xd8)) >= VERSION_RADIUS_VAR {
            transfer_bytes(e, READ, stream, base.wrapping_add(RADIUS_VAR), (4, 4), slot);
        }
        for offset in [LIFE_SPAN, LIFE_SPAN_VAR] {
            transfer_bytes(e, READ, stream, base.wrapping_add(offset), (4, 4), slot);
        }
    });
}

// Typed from 00c22530
/// `NiPSysEmitter::SaveBinary` (Xbox PDB; `thiscall`, the stream): `NiPSysModifier`'s save, the
/// six floats before the colour (4 bytes each), the colour (`NiColorA::SaveBinary`), then the four
/// after it.
pub fn emitter_save_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    let base = this.addr();
    e.call(MODIFIER_SAVE_BINARY, &args![this, stream]);
    let stream = stream.addr();
    e.with_stack(4, |e, slot| {
        let slot = slot.addr();
        for offset in BEFORE_COLOR {
            transfer_bytes(e, WRITE, stream, base.wrapping_add(offset), (4, 4), slot);
        }
        let color = base.wrapping_add(INITIAL_COLOR);
        e.call(COLOR_SAVE_BINARY, &args![color, stream]);
        for offset in AFTER_COLOR {
            transfer_bytes(e, WRITE, stream, base.wrapping_add(offset), (4, 4), slot);
        }
    });
}

// Typed from 00c226a0
/// `NiPSysEmitter::IsEqual` (Xbox PDB; `thiscall`, the other emitter): `NiPSysModifier`'s, then
/// the six floats before the colour equal, the colours equal (`004a4c90` on the other's colour
/// with this one's answering 0) and the four floats after it equal.
pub fn emitter_is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    if !e.call(MODIFIER_IS_EQUAL, &args![this, other]).bool() {
        return false;
    }
    let (mine, theirs) = (this.addr(), other.addr());
    if !BEFORE_COLOR
        .into_iter()
        .all(|offset| same_float(e, mine, theirs, offset))
    {
        return false;
    }
    let ours = mine.wrapping_add(INITIAL_COLOR);
    let their_color = theirs.wrapping_add(INITIAL_COLOR);
    if e.call(COLOR_UNEQUAL, &args![their_color, ours]).bool() {
        return false;
    }
    AFTER_COLOR
        .into_iter()
        .all(|offset| same_float(e, mine, theirs, offset))
}

// Typed from 00c22780
/// `NiPSysEmitter::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array):
/// `NiPSysModifier`'s strings, the class name, the six floats before the colour with their labels,
/// the colour (`NiColorA::GetViewerString`), then the four after it.
pub fn emitter_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    let base = this.addr();
    e.call(MODIFIER_GET_VIEWER_STRINGS, &args![this, strings]);
    let strings = strings.addr();
    add_class_name(e, strings, EMITTER_RTTI);
    for (label, offset) in LABELS_BEFORE_COLOR.into_iter().zip(BEFORE_COLOR) {
        viewer_float(e, strings, label, base.wrapping_add(offset));
    }
    let color = base.wrapping_add(INITIAL_COLOR);
    let text = e
        .call(COLOR_GET_VIEWER_STRING, &args![color, LABEL_INITIAL_COLOR])
        .u32();
    add_text(e, strings, text);
    for (label, offset) in LABELS_AFTER_COLOR.into_iter().zip(AFTER_COLOR) {
        viewer_float(e, strings, label, base.wrapping_add(offset));
    }
}

// Typed from 00c1fa30
/// `NiPSysVolumeEmitter::SetEmitterObj` (Xbox PDB; `thiscall`, the object): stored as it is (no
/// reference count).
pub fn volume_set_emitter_object(e: &mut Engine, this: Ptr, object: u32) {
    e.mem
        .set_u32(this.addr().wrapping_add(EMITTER_OBJECT), object);
}

// Typed from 00c1fa40
/// `NiPSysCylinderEmitter::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn cylinder_rtti(_e: &mut Engine) -> Ptr {
    Ptr::new(CYLINDER_RTTI)
}

/// A new cylinder emitter: 0x60 bytes, the volume emitter's constructor, the radius 0.0, the
/// vtable, the height 0.0; null when the allocation fails.
fn cylinder_construct(e: &mut Engine) -> u32 {
    let block = psys_allocate(e, CYLINDER_SIZE);
    if block == 0 {
        return 0;
    }
    e.call(VOLUME_CONSTRUCT, &args![block]);
    e.mem.set_u32(block.wrapping_add(RADIUS), 0);
    e.mem.set_u32(block, CYLINDER_VTABLE);
    e.mem.set_u32(block.wrapping_add(HEIGHT), 0);
    block
}

// Typed from 00c1fba0
/// `NiPSysCylinderEmitter::CreateClone` (Xbox PDB; `thiscall`, the cloning process): a new
/// cylinder emitter (null when the allocation fails), the emitter member copy into it (run with a
/// null clone too), then the radius and the height copied through the x87. Answers the clone.
pub fn cylinder_create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    let clone = cylinder_construct(e);
    e.call(VOLUME_COPY_MEMBERS, &args![this, clone, process]);
    for offset in [RADIUS, HEIGHT] {
        let value = x87_quiet_bits(e.mem.u32(this.addr().wrapping_add(offset)));
        e.mem.set_u32(clone.wrapping_add(offset), value);
    }
    Ptr::new(clone)
}

// Typed from 00c1fbf0
/// The `NiPSysCylinderEmitter` stream creator (`cdecl`, no arguments; registered by address, no
/// PDB name): a new cylinder emitter, null when the allocation fails.
pub fn cylinder_create(e: &mut Engine) -> Ptr {
    Ptr::new(cylinder_construct(e))
}

// Typed from 00c1fc20
/// `NiPSysCylinderEmitter`'s deleting destructor (Xbox PDB; `thiscall`, the flags):
/// `NiPSysModifier`'s destructor body, and for bit 0 the 0x60-byte block released. Answers `this`.
pub fn cylinder_delete(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    e.call(MODIFIER_DESTRUCT, &args![this]);
    if flags & 1 != 0 {
        psys_free_sized(e, this.addr(), CYLINDER_SIZE);
    }
    this
}

// Typed from 00c1fc40
/// `NiPSysCylinderEmitter::LoadBinary` (Xbox PDB; `thiscall`, the stream): the volume emitter's
/// load, then the radius and the height (4 bytes each, the component size word in the stream
/// argument's stack word).
pub fn cylinder_load_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    e.call(VOLUME_LOAD_BINARY, &args![this, stream]);
    e.with_stack(4, |e, slot| {
        for offset in [RADIUS, HEIGHT] {
            let at = this.addr().wrapping_add(offset);
            transfer_bytes(e, READ, stream.addr(), at, (4, 4), slot.addr());
        }
    });
}

// Typed from 00c1f9e0
/// `NiPSysCylinderEmitter::IsEqual` (Xbox PDB; `thiscall`, the other emitter): the volume
/// emitter's, then equal radii and heights as the x87 compares them.
pub fn cylinder_is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    if !e.call(VOLUME_IS_EQUAL, &args![this, other]).bool() {
        return false;
    }
    same_float(e, this.addr(), other.addr(), RADIUS)
        && same_float(e, this.addr(), other.addr(), HEIGHT)
}

// Typed from 00c1fca0
/// `NiPSysCylinderEmitter::SaveBinary` (Xbox PDB; `thiscall`, the stream): the volume emitter's
/// save, then the radius and the height (4 bytes each).
pub fn cylinder_save_binary(e: &mut Engine, this: Ptr, stream: Ptr) {
    e.call(VOLUME_SAVE_BINARY, &args![this, stream]);
    e.with_stack(4, |e, slot| {
        for offset in [RADIUS, HEIGHT] {
            let at = this.addr().wrapping_add(offset);
            transfer_bytes(e, WRITE, stream.addr(), at, (4, 4), slot.addr());
        }
    });
}

// Typed from 00c1fd00
/// `NiPSysCylinderEmitter::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array): the
/// volume emitter's strings, the class name, the radius and the height.
pub fn cylinder_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    let base = this.addr();
    e.call(VOLUME_GET_VIEWER_STRINGS, &args![this, strings]);
    let strings = strings.addr();
    add_class_name(e, strings, CYLINDER_RTTI);
    viewer_float(e, strings, LABEL_RADIUS, base.wrapping_add(RADIUS));
    viewer_float(e, strings, LABEL_HEIGHT, base.wrapping_add(HEIGHT));
}
