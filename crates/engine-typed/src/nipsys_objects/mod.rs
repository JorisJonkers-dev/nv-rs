// SPDX-License-Identifier: GPL-3.0-only
//! The `nipsys_objects` family (`NV_TYPED=nipsys_objects`): the Gamebryo `NiParticle` object
//! functions of the native batch `gamebryo-044`, translated in `engine-gamebryo`'s
//! `units/niparticle`: the particle system classes' class records, clones, comparisons, binary
//! load and save and viewer strings, and the drag, drag field and colour modifiers' updates.
//!
//! - [`controllers`]: the six emitter float controllers (declination and its variance, initial
//!   radius, life span, planar angle and its variance).
//! - [`emitters`]: `NiPSysEmitter`, the volume emitter's object setter and `NiPSysCylinderEmitter`.
//! - [`ctlr_data`]: `NiPSysEmitterCtlrData`, the emitter controller's old key data.
//! - [`data`]: `NiPSysData`, the particle system's data (and `NiParticlesData`'s active count).
//! - [`color_modifier`]: the colour modifier, `NiPSysColorModifier`.
//! - [`drag_modifier`]: `NiPSysDragModifier`, the drag modifier's update and its class functions.
//! - [`drag_field_modifier`]: `NiPSysDragFieldModifier`, the drag field modifier's four updates and
//!   its class functions.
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
use engine_core::x87::x87_quiet_bits;
use engine_core::{args, entry, typed_call, AbiFn, Engine};

pub mod color_modifier;
pub mod controllers;
pub mod ctlr_data;
pub mod data;
pub mod drag_field_modifier;
pub mod drag_modifier;
pub mod emitters;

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
pub(crate) fn psys_allocate(e: &mut Engine, size: u32) -> u32 {
    typed_call!(crt::FAMILY, 0x00aa_13e0, crt::ni_file::allocate(e, size))
}

/// The sized release (`00aa1460`, typed in `crt`).
pub(crate) fn psys_free_sized(e: &mut Engine, block: u32, size: u32) {
    typed_call!(
        crt::FAMILY,
        0x00aa_1460,
        crt::ni_file::free_sized(e, block, size)
    );
}

/// `NiGetViewerString` of `label` and the float at `at` (`00a7d550`, typed in `nimain_data`;
/// the float pushed as the x87 moves it), added at the array's end.
pub(crate) fn viewer_float(e: &mut Engine, strings: u32, label: u32, at: u32) {
    let value = f32::from_bits(x87_quiet_bits(e.mem.u32(at)));
    let text = typed_call!(
        nimain_data::FAMILY,
        0x00a7_d550,
        nimain_data::viewer_strings::of_float(e, Ptr::new(label), value)
    )
    .addr();
    add_text(e, strings, text);
}

/// `NiGetViewerString` of `label` and the word `value` (`00a7d510`, typed in `nimain_data`),
/// added at the array's end.
pub(crate) fn viewer_word(e: &mut Engine, strings: u32, label: u32, value: u32) {
    let text = typed_call!(
        nimain_data::FAMILY,
        0x00a7_d510,
        nimain_data::viewer_strings::of_unsigned(e, Ptr::new(label), value)
    )
    .addr();
    add_text(e, strings, text);
}

/// `NiGetViewerString` of `label` and the 16-bit `value` (`00a7d490`, typed in `nimain_data`),
/// added at the array's end.
pub(crate) fn viewer_u16(e: &mut Engine, strings: u32, label: u32, value: u16) {
    let text = typed_call!(
        nimain_data::FAMILY,
        0x00a7_d490,
        nimain_data::viewer_strings::of_unsigned_short(e, Ptr::new(label), value)
    )
    .addr();
    add_text(e, strings, text);
}

/// `NiGetViewerString` of `label` and the pointer `value` (`00a7d5a0`, typed in `nimain_data`),
/// added at the array's end.
pub(crate) fn viewer_pointer(e: &mut Engine, strings: u32, label: u32, value: u32) {
    let text = typed_call!(
        nimain_data::FAMILY,
        0x00a7_d5a0,
        nimain_data::viewer_strings::of_pointer(e, Ptr::new(label), value)
    )
    .addr();
    add_text(e, strings, text);
}

/// `NiGetViewerString` of `label` and the text at `text` (`00a7d5e0`, typed in `nimain_data`),
/// added at the array's end.
pub(crate) fn viewer_text(e: &mut Engine, strings: u32, label: u32, text: u32) {
    let text = typed_call!(
        nimain_data::FAMILY,
        0x00a7_d5e0,
        nimain_data::viewer_strings::of_text(e, Ptr::new(label), Ptr::new(text))
    )
    .addr();
    add_text(e, strings, text);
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
        entry!(0x00c2_1fd0, emitters::emitter_rtti() -> Ptr),
        entry!(0x00c2_1fe0, emitters::emitter_new(Ptr, u32, u32, f32, f32, f32, f32, f32, f32, u32, u32, u32, u32, f32, f32, f32, f32) -> Ptr),
        entry!(0x00c2_20a0, emitters::emitter_delete(Ptr, u32) -> Ptr),
        entry!(0x00c2_23b0, emitters::emitter_load_binary(Ptr, Ptr)),
        entry!(0x00c2_2530, emitters::emitter_save_binary(Ptr, Ptr)),
        entry!(0x00c2_26a0, emitters::emitter_is_equal(Ptr, Ptr) -> bool),
        entry!(0x00c2_2780, emitters::emitter_viewer_strings(Ptr, Ptr)),
        entry!(0x00c1_fa30, emitters::volume_set_emitter_object(Ptr, u32)),
        entry!(0x00c1_fa40, emitters::cylinder_rtti() -> Ptr),
        entry!(0x00c1_fba0, emitters::cylinder_create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00c1_fbf0, emitters::cylinder_create() -> Ptr),
        entry!(0x00c1_fc20, emitters::cylinder_delete(Ptr, u32) -> Ptr),
        entry!(0x00c1_fc40, emitters::cylinder_load_binary(Ptr, Ptr)),
        entry!(0x00c1_f9e0, emitters::cylinder_is_equal(Ptr, Ptr) -> bool),
        entry!(0x00c1_fca0, emitters::cylinder_save_binary(Ptr, Ptr)),
        entry!(0x00c1_fd00, emitters::cylinder_viewer_strings(Ptr, Ptr)),
        entry!(0x00a7_24d0, ctlr_data::link_object(Ptr, Ptr)),
        entry!(0x00c2_baa0, ctlr_data::rtti() -> Ptr),
        entry!(0x00c2_bab0, ctlr_data::is_equal(Ptr, Ptr) -> bool),
        entry!(0x00c2_bb70, ctlr_data::replace_birth_keys(Ptr, u32, u32, u32)),
        entry!(0x00c2_bbd0, ctlr_data::replace_active_keys(Ptr, u32, u32, u32)),
        entry!(0x00c2_bc30, ctlr_data::delete(Ptr, u32) -> Ptr),
        entry!(0x00c2_bc90, ctlr_data::load_binary(Ptr, Ptr)),
        entry!(0x00c2_bdf0, ctlr_data::save_binary(Ptr, Ptr)),
        entry!(0x00c2_bf00, ctlr_data::viewer_strings(Ptr, Ptr)),
        entry!(0x00a7_5f00, data::register_streamables(Ptr, Ptr) -> bool),
        entry!(0x00a7_b7d0, data::link_object(Ptr, Ptr)),
        entry!(0x00a9_67e0, data::set_active_vertex_count(Ptr, u16)),
        entry!(0x00a9_68a0, data::replace_rotations(Ptr, u32)),
        entry!(0x00a9_68c0, data::replace_rotation_axes(Ptr, u32)),
        entry!(0x00a9_68e0, data::replace_sub_texture_offsets(Ptr, u32, u8)),
        entry!(0x00c2_4da0, data::stream_creator() -> Ptr),
        entry!(0x00c2_4de0, data::is_equal(Ptr, Ptr) -> bool),
        entry!(0x00c2_4ef0, data::destruct(Ptr)),
        entry!(0x00c2_4f20, data::copy_members(Ptr, Ptr, Ptr)),
        entry!(0x00c2_5280, data::scalar_deleting_destructor(Ptr, u32) -> Ptr),
        entry!(0x00c2_52d0, data::create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00c2_5340, data::load_binary(Ptr, Ptr)),
        entry!(0x00c2_5560, data::save_binary(Ptr, Ptr)),
        entry!(0x00c2_55b0, data::get_viewer_strings(Ptr, Ptr)),
        entry!(0x00c2_cfb0, color_modifier::update(Ptr, f32, Ptr)),
        entry!(0x00c2_d0d0, color_modifier::is_equal(Ptr, Ptr) -> bool),
        entry!(0x00c2_d100, color_modifier::set_color_data(Ptr, u32)),
        entry!(0x00c2_d170, color_modifier::rtti() -> Ptr),
        entry!(0x00c2_d180, color_modifier::stream_creator() -> Ptr),
        entry!(0x00c2_d1c0, color_modifier::link_object(Ptr, Ptr)),
        entry!(0x00c2_d1f0, color_modifier::scalar_deleting_destructor(Ptr, u32) -> Ptr),
        entry!(0x00c2_d240, color_modifier::create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00c2_d2a0, color_modifier::get_viewer_strings(Ptr, Ptr)),
        entry!(0x00c2_3cf0, drag_modifier::scalar_deleting_destructor(Ptr, u32) -> Ptr),
        entry!(0x00c2_c030, drag_modifier::fn_00c2c030(Ptr) -> Ptr),
        entry!(0x00c2_c080, drag_modifier::stream_creator() -> Ptr),
        entry!(0x00c2_c0a0, drag_modifier::rtti() -> u32),
        entry!(0x00c2_c0b0, drag_modifier::create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00c2_c170, drag_modifier::update(Ptr, f32, Ptr)),
        entry!(0x00c2_c450, drag_modifier::load_binary(Ptr, Ptr)),
        entry!(0x00c2_c4f0, drag_modifier::save_binary(Ptr, Ptr)),
        entry!(0x00c2_c590, drag_modifier::is_equal(Ptr, Ptr) -> bool),
        entry!(0x00c2_c620, drag_modifier::get_viewer_strings(Ptr, Ptr)),
        entry!(0x00c2_c800, drag_field_modifier::rtti() -> u32),
        entry!(0x00c2_c810, drag_field_modifier::scalar_deleting_destructor(Ptr, u32) -> Ptr),
        entry!(0x00c2_c830, drag_field_modifier::update_plain(Ptr, f32, Ptr)),
        entry!(0x00c2_c8d0, drag_field_modifier::create_clone(Ptr, Ptr) -> Ptr),
        entry!(0x00c2_c950, drag_field_modifier::update_no_attenuation_no_dir(Ptr, f32, Ptr)),
        entry!(0x00c2_cae0, drag_field_modifier::is_equal(Ptr, Ptr) -> bool),
        entry!(0x00c2_cb20, drag_field_modifier::update(Ptr, f32, Ptr)),
        entry!(0x00c2_ce10, drag_field_modifier::load_binary(Ptr, Ptr)),
        entry!(0x00c2_ce70, drag_field_modifier::save_binary(Ptr, Ptr)),
        entry!(0x00c2_cec0, drag_field_modifier::get_viewer_strings(Ptr, Ptr)),
    ]
}
