// SPDX-License-Identifier: GPL-3.0-only
//! `NiPSysColorModifier` (Xbox PDB source unit `nipsyscolormodifier`): the colour modifier's class
//! record, its update (the particles' colours from the colour keys at each particle's age), the
//! comparison, the colour data assignment, the stream factory, link, clone, deleting destructor
//! and viewer strings. The `NiPSysModifier` base's functions and the colour data's virtual slots
//! go by address; the allocator and the sized release (`crt`), the viewer string formatter
//! (`nimain_data`), the colour key interpolation (`animation`) and the viewer string heading
//! through `typed_call!`.
//!
//! Each is typed from its translation in `engine-gamebryo`'s `units/niparticle`. The update is x87
//! arithmetic: the age over the life span is divided as the exe divides it, the key times compared
//! as the x87 compares them, and the time handed on quieted.

use super::{add_class_name, psys_allocate, psys_free_sized};
use crate::animation;
use engine_core::ptr::Ptr;
use engine_core::sync_direct::{interlocked_decrement, interlocked_increment};
use engine_core::x87::{x87_div, x87_load32, x87_m32, x87_quiet_bits, x87_store32};
use engine_core::{args, typed_call, Engine};

/// The class's `NiRTTI` record (its name pointer is the first word), its vtable and its size.
const RTTI: u32 = 0x0120_2778;
const VTABLE: u32 = 0x010b_ffe4;
const SIZE: u32 = 0x24;
/// The fields (Xbox PDB): the colour data (+0x18, a reference-counted pointer), the low and high
/// key times (+0x1C and +0x20, floats).
const COLOR_DATA: u32 = 0x18;
const LO_KEY_TIME: u32 = 0x1c;
const HI_KEY_TIME: u32 = 0x20;
/// The colour data's keys (`NiColorData`): the count (+0x8), the keys (+0xC), the key type (+0x10)
/// and the key size (+0x14, a byte).
const DATA_COUNT: u32 = 0x8;
const DATA_KEYS: u32 = 0xc;
const DATA_TYPE: u32 = 0x10;
const DATA_SIZE: u32 = 0x14;
/// The particle data (`NiPSysData`) the update reads: the colours (+0x28, 16 bytes each), the
/// active count (+0x50) and the particle infos (+0x70, 0x1c bytes each: age at +0xC, life span at
/// +0x10).
const PARTICLE_COLORS: u32 = 0x28;
const PARTICLE_ACTIVE: u32 = 0x50;
const PARTICLE_INFOS: u32 = 0x70;
const INFO_SIZE: u32 = 0x1c;
const INFO_AGE: u32 = 0xc;
const INFO_LIFE_SPAN: u32 = 0x10;

/// `NiPSysModifier`'s constructor (`00c31720`), destructor body (`00c31750`), member copy
/// (`00c31780`: clone, process), `LinkObject` (`00c31650`, one word), `IsEqual` (`00c31830`) and
/// `GetViewerStrings` (`00c319e0`); all `thiscall`.
const MODIFIER_CONSTRUCTOR: u32 = 0x00c3_1720;
const MODIFIER_DESTRUCTOR: u32 = 0x00c3_1750;
const MODIFIER_COPY_MEMBERS: u32 = 0x00c3_1780;
const MODIFIER_LINK_OBJECT: u32 = 0x00c3_1650;
const MODIFIER_IS_EQUAL: u32 = 0x00c3_1830;
const MODIFIER_GET_VIEWER_STRINGS: u32 = 0x00c3_19e0;
/// `NiStream::GetObjectFromLinkID` (`00a63430`, `thiscall` on the stream).
const GET_OBJECT_FROM_LINK_ID: u32 = 0x00a6_3430;
/// The colour data's virtual slots: `IsEqual` (`+0x5C`), `GetViewerStrings` (`+0x60`) and the
/// `DeleteThis` of a reference-counted object (`+4`).
const IS_EQUAL_SLOT: u32 = 0x5c;
const GET_VIEWER_STRINGS_SLOT: u32 = 0x60;
const DELETE_THIS_SLOT: u32 = 0x4;

/// The reference count of a reference-counted object (its word at +4).
const REF_COUNT: u32 = 0x4;

/// The word at `offset` of `object`.
fn word(e: &Engine, object: Ptr, offset: u32) -> u32 {
    e.mem.u32(object.addr().wrapping_add(offset))
}

/// The compiler's smart-pointer assignment of a reference-counted object (count at `+4`, virtual
/// slot `+4` frees it) to the pointer at `slot`: nothing when `new` is already there; otherwise
/// the old object is released (freed through its vtable slot `+4` when its count reaches 0), `new`
/// is stored and `new` is counted.
fn assign_ref_counted(e: &mut Engine, slot: u32, new: u32) {
    let old = e.mem.u32(slot);
    if old == new {
        return;
    }
    if old != 0 && interlocked_decrement(e, old.wrapping_add(REF_COUNT)) == 0 {
        e.vcall(old, DELETE_THIS_SLOT, &args![]);
    }
    e.mem.set_u32(slot, new);
    if new != 0 {
        interlocked_increment(e, new.wrapping_add(REF_COUNT));
    }
}

/// The constructor the stream factory and `CreateClone` inline: `NiPSysModifier`'s constructor,
/// the vtable, no colour data and key times of 0.0.
fn construct(e: &mut Engine, block: u32) -> Ptr {
    let this = Ptr::new(block);
    e.call(MODIFIER_CONSTRUCTOR, &args![block]);
    e.mem.set_u32(block, VTABLE);
    e.mem.set_u32(block.wrapping_add(COLOR_DATA), 0);
    e.mem
        .set_u32(block.wrapping_add(LO_KEY_TIME), 0.0f32.to_bits());
    e.mem
        .set_u32(block.wrapping_add(HI_KEY_TIME), 0.0f32.to_bits());
    this
}

// Typed from 00c2d170
/// `NiPSysColorModifier::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn rtti(_e: &mut Engine) -> Ptr {
    Ptr::new(RTTI)
}

// Typed from 00c2cfb0
/// `NiPSysColorModifier::Update` (Xbox PDB; `thiscall`, the time, the particle data): with a colour
/// array in the particle data, each active particle's colour becomes the colour keys' value
/// (`NiColorKey::GenInterp`, last index 0) at its age over its life span, raised to the low key
/// time when not above it and lowered to the high key time when not below it (a NaN takes the key
/// time).
#[allow(clippy::neg_cmp_op_on_partial_ord)] // A NaN takes the branch the exe's x87 compare takes.
pub fn update(e: &mut Engine, this: Ptr, _time: f32, data: Ptr) {
    let data = data.addr();
    let mut color = e.mem.u32(data.wrapping_add(PARTICLE_COLORS));
    let mut info = e.mem.u32(data.wrapping_add(PARTICLE_INFOS));
    if color == 0 {
        return;
    }
    let active = e.mem.u16(data.wrapping_add(PARTICLE_ACTIVE));
    let color_data = word(e, this, COLOR_DATA);
    let key_type = e.mem.u32(color_data.wrapping_add(DATA_TYPE));
    let count = e.mem.u32(color_data.wrapping_add(DATA_COUNT));
    let size = e.mem.u8(color_data.wrapping_add(DATA_SIZE));
    let keys = e.mem.u32(color_data.wrapping_add(DATA_KEYS));
    if active == 0 {
        return;
    }
    e.with_stack(0x18, |e, locals| {
        let last_index = locals.addr();
        let result = locals.addr() + 4;
        for _ in 0..active {
            let age = x87_load32(e.mem.u32(info.wrapping_add(INFO_AGE)));
            let life_span = x87_m32(e.mem.u32(info.wrapping_add(INFO_LIFE_SPAN)));
            let mut t = x87_store32(x87_div(age, life_span));
            let low = x87_quiet_bits(word(e, this, LO_KEY_TIME));
            if !(x87_load32(low) < x87_load32(t)) {
                t = low;
            }
            let high = x87_quiet_bits(word(e, this, HI_KEY_TIME));
            if !(x87_load32(high) > x87_load32(t)) {
                t = high;
            }
            e.mem.set_u32(last_index, 0);
            typed_call!(
                animation::FAMILY,
                0x00a2_96c0,
                animation::color_key::gen_interp(
                    e,
                    Ptr::new(result),
                    f32::from_bits(x87_quiet_bits(t)),
                    Ptr::new(keys),
                    key_type,
                    count,
                    Ptr::new(last_index),
                    size
                )
            );
            let words = e.mem.bytes(result, 16);
            e.mem.write(color, &words);
            color = color.wrapping_add(16);
            info = info.wrapping_add(INFO_SIZE);
        }
    });
}

// Typed from 00c2d0d0
/// `NiPSysColorModifier::IsEqual` (Xbox PDB; `thiscall`, the other modifier): `NiPSysModifier`'s,
/// then this one's colour data's `IsEqual` (slot `+0x5C`) given the other's.
pub fn is_equal(e: &mut Engine, this: Ptr, other: Ptr) -> bool {
    if !e.call(MODIFIER_IS_EQUAL, &args![this, other]).bool() {
        return false;
    }
    let ours = word(e, this, COLOR_DATA);
    let theirs = word(e, other, COLOR_DATA);
    e.vcall(ours, IS_EQUAL_SLOT, &args![theirs]).bool()
}

// Typed from 00c2d100
/// The colour data assigned (no PDB name; `thiscall`, the colour data): the reference-counted
/// assignment, then the key times: 0.0, or the first and the last key's times when the data has
/// keys.
pub fn set_color_data(e: &mut Engine, this: Ptr, color_data: u32) {
    let base = this.addr();
    assign_ref_counted(e, base.wrapping_add(COLOR_DATA), color_data);
    e.mem
        .set_u32(base.wrapping_add(LO_KEY_TIME), 0.0f32.to_bits());
    e.mem
        .set_u32(base.wrapping_add(HI_KEY_TIME), 0.0f32.to_bits());
    let data = word(e, this, COLOR_DATA);
    if data == 0 {
        return;
    }
    let count = e.mem.u32(data.wrapping_add(DATA_COUNT));
    let size = u32::from(e.mem.u8(data.wrapping_add(DATA_SIZE)));
    let keys = e.mem.u32(data.wrapping_add(DATA_KEYS));
    if count == 0 {
        return;
    }
    let low = x87_quiet_bits(e.mem.u32(keys));
    e.mem.set_u32(base.wrapping_add(LO_KEY_TIME), low);
    let last = count.wrapping_sub(1).wrapping_mul(size).wrapping_add(keys);
    let high = x87_quiet_bits(e.mem.u32(last));
    e.mem.set_u32(base.wrapping_add(HI_KEY_TIME), high);
}

// Typed from 00c2d180
/// The `NiPSysColorModifier` stream factory (no PDB name; `cdecl`, no arguments; registered under
/// its class name): a 0x24-byte object from the allocator, constructed as [`construct`] does; null
/// when the allocation fails.
pub fn stream_creator(e: &mut Engine) -> Ptr {
    let block = psys_allocate(e, SIZE);
    if block == 0 {
        return Ptr::NULL;
    }
    construct(e, block)
}

// Typed from 00c2d1c0
/// `NiPSysColorModifier::LinkObject` (Xbox PDB; `thiscall`, the stream): `NiPSysModifier`'s, then
/// the colour data from the stream's next link (`GetObjectFromLinkID`) through [`set_color_data`].
pub fn link_object(e: &mut Engine, this: Ptr, stream: Ptr) {
    e.call(MODIFIER_LINK_OBJECT, &args![this, stream]);
    let color_data = e.call(GET_OBJECT_FROM_LINK_ID, &args![stream]).u32();
    set_color_data(e, this, color_data);
}

// Typed from 00c2d1f0
/// `NiPSysColorModifier`'s deleting destructor (Xbox PDB; `thiscall`, the flags): the colour data
/// released (`DeleteThis`, slot `+4`, when its count reaches 0), `NiPSysModifier`'s destructor
/// body, then the sized release of 0x24 bytes when bit 0 of `flags` is set. Answers `this`.
pub fn scalar_deleting_destructor(e: &mut Engine, this: Ptr, flags: u32) -> Ptr {
    let color_data = word(e, this, COLOR_DATA);
    if color_data != 0 && interlocked_decrement(e, color_data.wrapping_add(REF_COUNT)) == 0 {
        e.vcall(color_data, DELETE_THIS_SLOT, &args![]);
    }
    e.call(MODIFIER_DESTRUCTOR, &args![this]);
    if flags & 1 != 0 {
        psys_free_sized(e, this.addr(), SIZE);
    }
    this
}

// Typed from 00c2d240
/// `NiPSysColorModifier::CreateClone` (Xbox PDB; `thiscall`, the process): a 0x24-byte object from
/// the allocator constructed as the stream factory does (null when the allocation fails),
/// `NiPSysModifier`'s member copy into it, then this one's colour data through
/// [`set_color_data`]. Returns the clone.
pub fn create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    let block = psys_allocate(e, SIZE);
    let clone = if block == 0 {
        Ptr::NULL
    } else {
        construct(e, block)
    };
    e.call(MODIFIER_COPY_MEMBERS, &args![this, clone, process]);
    let color_data = word(e, this, COLOR_DATA);
    set_color_data(e, clone, color_data);
    clone
}

// Typed from 00c2d2a0
/// `NiPSysColorModifier::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array):
/// `NiPSysModifier`'s strings, the class name, then the colour data's strings (slot `+0x60`).
pub fn get_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    e.call(MODIFIER_GET_VIEWER_STRINGS, &args![this, strings]);
    let strings = strings.addr();
    add_class_name(e, strings, RTTI);
    let color_data = word(e, this, COLOR_DATA);
    e.vcall(color_data, GET_VIEWER_STRINGS_SLOT, &args![strings]);
}
