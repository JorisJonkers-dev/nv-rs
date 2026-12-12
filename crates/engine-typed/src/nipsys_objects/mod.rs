// SPDX-License-Identifier: GPL-3.0-only
//! The `nipsys_objects` family (`NV_TYPED=nipsys_objects`): the Gamebryo `NiParticle` object
//! functions of the native batch `gamebryo-044`, translated in `engine-gamebryo`'s
//! `units/niparticle`: the particle system classes' class records, clones, comparisons, binary
//! load and save and viewer strings, and the drag, drag field and colour modifiers' updates.
//!
//! - [`controllers`]: the six emitter float controllers (declination and its variance, initial
//!   radius, life span, planar angle and its variance).
//!
//! **Why a family of its own.** These are `NiParticle` classes, not the `NiMain` classes of
//! [`crate::nimain_data`], and the update half of the particle systems is upstream's `particles`
//! family, which the fork does not edit; so a fork family of their own (id 208), which shares
//! `nimain_data`'s viewer-string heading and stream transfer.
//!
//! **Native.** The exe's order of work: each field read, stored and handed on as the exe does it,
//! a float moved through the x87 as the exe moves it. Calls to typed functions go through
//! `typed_call!` (the allocator in `crt`, the string array's `SetAt` in `process`, the class
//! heading in `nimain_data`); the other callees (the base classes outside this batch, the stream)
//! stay `e.call` by address.
//!
//! **Extenders.** No extender hooks or patches these addresses (`engine-core/data/overridable.tsv`).
//!
//! **Which thread.** The main thread and the loader threads build, load, save and update these
//! objects: [`Threads::Both`].
//!
//! The family is off by default: the fork types these functions ahead of upstream (no upstream
//! issue or open pull request claimed `gamebryo-044` on 2026-12-12), and a fork family stays off
//! until its gate, so `NV_TYPED=nipsys_objects` turns it on.

use crate::{crt, nimain_data, process};
use engine_core::ptr::Ptr;
use engine_core::typed::{Family, FamilyId, Threads};
use engine_core::{args, entry, typed_call, AbiFn, Engine};

pub mod controllers;

/// This family's bit: what each `typed_call!` of it names. Id 208, a fork number
/// (`engine_core::typed::FORK_FAMILIES_FROM` and up), which upstream's families never take.
pub const FAMILY: FamilyId = FamilyId::new(208);

/// `NV_TYPED=nipsys_objects`.
pub static NIPSYS_OBJECTS: Family = Family {
    name: "nipsys_objects",
    id: FAMILY,
    past_gate: false,
    threads: Threads::Both,
    stage2: false,
    funcs,
};

/// The viewer-string array's `SetSize` (`0096ad30`, `thiscall`, the new size; untyped).
const STRINGS_SET_SIZE: u32 = 0x0096_ad30;

/// `NiNew`'s allocator (`00aa13e0`, typed in `crt`).
pub(crate) fn allocate(e: &mut Engine, size: u32) -> u32 {
    typed_call!(crt::FAMILY, 0x00aa_13e0, crt::ni_file::allocate(e, size))
}

/// The class name of the `NiRTTI` record at `rtti` (its first word) added to the viewer-string
/// array, as the classes' `GetViewerStrings` inline it: `NiGetViewerString` of the name first,
/// then the 16-bit size (+0xA) read; a full array (size at the capacity, +0x8) grown to size +
/// step (+0xE); the text into the argument's stack word and `SetAt` at the old size with its
/// address.
pub(crate) fn add_class_name(e: &mut Engine, strings: u32, rtti: u32) {
    let name = Ptr::new(e.mem.u32(rtti));
    let text = typed_call!(
        nimain_data::FAMILY,
        0x00a7_d330,
        nimain_data::viewer_strings::heading(e, name)
    )
    .addr();
    add_text(e, strings, text);
}

/// `text` added at the end of the viewer-string array, as the classes inline the array's `Add`
/// after the text is made: the size read, a full array grown, the text into the argument's stack
/// word, `SetAt` at the old size with its address.
pub(crate) fn add_text(e: &mut Engine, strings: u32, text: u32) {
    let size = u32::from(e.mem.u16(strings.wrapping_add(0xa)));
    if size >= u32::from(e.mem.u16(strings.wrapping_add(8))) {
        let step = u32::from(e.mem.u16(strings.wrapping_add(0xe)));
        e.call(STRINGS_SET_SIZE, &args![strings, step + size]);
    }
    e.with_stack(4, |e, slot| {
        e.mem.set_u32(slot.addr(), text);
        typed_call!(
            process::FAMILY,
            0x0096_ae90,
            process::array::set_element(e, Ptr::new(strings), size, slot)
        );
    });
}

/// The family's functions, by exe address.
#[rustfmt::skip]
fn funcs() -> Vec<(u32, AbiFn)> {
    vec![
        entry!(0x00c2_b8b0, controllers::declination_var_rtti() -> Ptr),
        entry!(0x00c2_b8c0, controllers::declination_var_get_value(Ptr, Ptr)),
        entry!(0x00c2_a0b0, controllers::declination_var_set_value(Ptr, f32)),
        entry!(0x00c2_b8d0, controllers::declination_var_create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00c2_b920, controllers::declination_var_viewer_strings(Ptr, Ptr)),
        entry!(0x00c2_b9a0, controllers::declination_rtti() -> Ptr),
        entry!(0x00c2_a1b0, controllers::declination_get_value(Ptr, Ptr)),
        entry!(0x00c2_b9b0, controllers::declination_set_value(Ptr, f32)),
        entry!(0x00c2_b9c0, controllers::declination_create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00c2_ba10, controllers::declination_viewer_strings(Ptr, Ptr)),
        entry!(0x00c2_b750, controllers::initial_radius_rtti() -> Ptr),
        entry!(0x00c2_b760, controllers::initial_radius_get_value(Ptr, Ptr)),
        entry!(0x00c2_b770, controllers::initial_radius_set_value(Ptr, f32)),
        entry!(0x00c2_b780, controllers::initial_radius_create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00c2_b820, controllers::initial_radius_viewer_strings(Ptr, Ptr)),
        entry!(0x00c2_b650, controllers::life_span_rtti() -> Ptr),
        entry!(0x00c2_b660, controllers::life_span_get_value(Ptr, Ptr)),
        entry!(0x00c2_b670, controllers::life_span_set_value(Ptr, f32)),
        entry!(0x00c2_b680, controllers::life_span_create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00c2_b6d0, controllers::life_span_viewer_strings(Ptr, Ptr)),
        entry!(0x00c2_b550, controllers::planar_angle_rtti() -> Ptr),
        entry!(0x00c2_b560, controllers::planar_angle_get_value(Ptr, Ptr)),
        entry!(0x00c2_b570, controllers::planar_angle_set_value(Ptr, f32)),
        entry!(0x00c2_b580, controllers::planar_angle_create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00c2_b5d0, controllers::planar_angle_viewer_strings(Ptr, Ptr)),
        entry!(0x00c2_b460, controllers::planar_angle_var_rtti() -> Ptr),
        entry!(0x00c2_a8b0, controllers::planar_angle_var_get_value(Ptr, Ptr)),
        entry!(0x00c2_b470, controllers::planar_angle_var_set_value(Ptr, f32)),
        entry!(0x00c2_b480, controllers::planar_angle_var_create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00c2_b4d0, controllers::planar_angle_var_viewer_strings(Ptr, Ptr)),
    ]
}
