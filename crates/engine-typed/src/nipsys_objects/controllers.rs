// SPDX-License-Identifier: GPL-3.0-only
//! The emitter float controllers (Xbox PDB source units `nipsysemitterdeclinationctlr`,
//! `nipsysemitterdeclinationvarctlr`, `nipsysemitterinitialradiusctlr`,
//! `nipsysemitterlifespanctlr`, `nipsysemitterplanaranglectlr` and
//! `nipsysemitterplanaranglevarctlr`): `NiPSysModifierFloatCtlr`s (0x40 bytes) whose target is one
//! float of the controlled `NiPSysEmitter` (the modifier, `m_pkModifier` +0x3C). Each class's
//! class record, target value getter and setter, clone and viewer strings.
//!
//! Each is typed from its translation in `engine-gamebryo`'s `units/niparticle`. The target value
//! moves through the x87 (`FLD`/`FSTP`), which quiets a signalling NaN. The float controller's
//! constructor, member copy and viewer strings are untyped and go by address; the allocator
//! (`crt`) and the viewer-string helpers ([`super::add_class_name`]) go through `typed_call!`.

use super::{add_class_name, psys_allocate};
use engine_core::ptr::Ptr;
use engine_core::x87::x87_quiet_bits;
use engine_core::{args, Engine};

/// The controller's modifier (`m_pkModifier`, +0x3C).
const MODIFIER: u32 = 0x3c;
/// The controller's size.
const SIZE: u32 = 0x40;
/// `NiPSysModifierFloatCtlr`'s constructor (`00c32d80`, `thiscall`), its member copy (`00c32de0`,
/// `thiscall`, the clone and the cloning process) and its `GetViewerStrings` (`00c32f60`).
const FLOAT_CTLR_CONSTRUCT: u32 = 0x00c3_2d80;
const FLOAT_CTLR_COPY_MEMBERS: u32 = 0x00c3_2de0;
const FLOAT_CTLR_GET_VIEWER_STRINGS: u32 = 0x00c3_2f60;

/// The float at `offset` in the controller's modifier, as the x87 moves it, into `value`.
fn get_value(e: &mut Engine, this: Ptr, offset: u32, value: Ptr) {
    let modifier = e.mem.u32(this.addr().wrapping_add(MODIFIER));
    let bits = e.mem.u32(modifier.wrapping_add(offset));
    e.mem.set_u32(value.addr(), x87_quiet_bits(bits));
}

/// `value`, as the x87 moves it, into the float at `offset` in the controller's modifier.
fn set_value(e: &mut Engine, this: Ptr, offset: u32, value: f32) {
    let modifier = e.mem.u32(this.addr().wrapping_add(MODIFIER));
    e.mem.set_u32(
        modifier.wrapping_add(offset),
        x87_quiet_bits(value.to_bits()),
    );
}

/// A 0x40-byte controller (the float controller's constructor, then `vtable`; null when the
/// allocation fails), then the member copy into it, run with a null clone too.
fn create_clone(e: &mut Engine, this: Ptr, process: Ptr, vtable: u32) -> Ptr {
    let block = psys_allocate(e, SIZE);
    if block != 0 {
        e.call(FLOAT_CTLR_CONSTRUCT, &args![block]);
        e.mem.set_u32(block, vtable);
    }
    e.call(FLOAT_CTLR_COPY_MEMBERS, &args![this, block, process]);
    Ptr::new(block)
}

/// The float controller's strings, then the class name of the record at `rtti`.
fn viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr, rtti: u32) {
    e.call(FLOAT_CTLR_GET_VIEWER_STRINGS, &args![this, strings]);
    add_class_name(e, strings.addr(), rtti);
}

/// `NiPSysEmitterDeclinationVarCtlr`'s `NiRTTI` record, vtable and target (`NiPSysEmitter::m_fDeclinationVar`, +0x24).
const DECLINATION_VAR_RTTI: u32 = 0x0120_2750;
const DECLINATION_VAR_VTABLE: u32 = 0x010b_fb54;
const DECLINATION_VAR_VALUE: u32 = 0x24;

// Typed from 00c2b8b0
/// `NiPSysEmitterDeclinationVarCtlr::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn declination_var_rtti(_e: &mut Engine) -> Ptr {
    Ptr::new(DECLINATION_VAR_RTTI)
}

// Typed from 00c2b8c0
/// `NiPSysEmitterDeclinationVarCtlr::GetTargetFloatValue` (Xbox PDB; `thiscall`, where to): the modifier's `m_fDeclinationVar`.
pub fn declination_var_get_value(e: &mut Engine, this: Ptr, value: Ptr) {
    get_value(e, this, DECLINATION_VAR_VALUE, value);
}

// Typed from 00c2a0b0
/// `NiPSysEmitterDeclinationVarCtlr::SetTargetFloatValue` (Xbox PDB; `thiscall`, the value): into the modifier's `m_fDeclinationVar`.
pub fn declination_var_set_value(e: &mut Engine, this: Ptr, value: f32) {
    set_value(e, this, DECLINATION_VAR_VALUE, value);
}

// Typed from 00c2b8d0
/// `NiPSysEmitterDeclinationVarCtlr::CreateClone` (Xbox PDB; `thiscall`, the cloning process): a new controller with this
/// class's vtable (null when the allocation fails) and the float controller's member copy into
/// it. Answers the clone.
pub fn declination_var_create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    create_clone(e, this, process, DECLINATION_VAR_VTABLE)
}

// Typed from 00c2b920
/// `NiPSysEmitterDeclinationVarCtlr::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array): the float controller's
/// strings, then the class name.
pub fn declination_var_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    viewer_strings(e, this, strings, DECLINATION_VAR_RTTI);
}

/// `NiPSysEmitterDeclinationCtlr`'s `NiRTTI` record, vtable and target (`NiPSysEmitter::m_fDeclination`, +0x20).
const DECLINATION_RTTI: u32 = 0x0120_2758;
const DECLINATION_VTABLE: u32 = 0x010b_fc54;
const DECLINATION_VALUE: u32 = 0x20;

// Typed from 00c2b9a0
/// `NiPSysEmitterDeclinationCtlr::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn declination_rtti(_e: &mut Engine) -> Ptr {
    Ptr::new(DECLINATION_RTTI)
}

// Typed from 00c2a1b0
/// `NiPSysEmitterDeclinationCtlr::GetTargetFloatValue` (Xbox PDB; `thiscall`, where to): the modifier's `m_fDeclination`.
pub fn declination_get_value(e: &mut Engine, this: Ptr, value: Ptr) {
    get_value(e, this, DECLINATION_VALUE, value);
}

// Typed from 00c2b9b0
/// `NiPSysEmitterDeclinationCtlr::SetTargetFloatValue` (Xbox PDB; `thiscall`, the value): into the modifier's `m_fDeclination`.
pub fn declination_set_value(e: &mut Engine, this: Ptr, value: f32) {
    set_value(e, this, DECLINATION_VALUE, value);
}

// Typed from 00c2b9c0
/// `NiPSysEmitterDeclinationCtlr::CreateClone` (Xbox PDB; `thiscall`, the cloning process): a new controller with this
/// class's vtable (null when the allocation fails) and the float controller's member copy into
/// it. Answers the clone.
pub fn declination_create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    create_clone(e, this, process, DECLINATION_VTABLE)
}

// Typed from 00c2ba10
/// `NiPSysEmitterDeclinationCtlr::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array): the float controller's
/// strings, then the class name.
pub fn declination_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    viewer_strings(e, this, strings, DECLINATION_RTTI);
}

/// `NiPSysEmitterInitialRadiusCtlr`'s `NiRTTI` record, vtable and target (`NiPSysEmitter::m_fRadius`, +0x40).
const INITIAL_RADIUS_RTTI: u32 = 0x0120_2748;
const INITIAL_RADIUS_VTABLE: u32 = 0x010b_fa54;
const INITIAL_RADIUS_VALUE: u32 = 0x40;

// Typed from 00c2b750
/// `NiPSysEmitterInitialRadiusCtlr::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn initial_radius_rtti(_e: &mut Engine) -> Ptr {
    Ptr::new(INITIAL_RADIUS_RTTI)
}

// Typed from 00c2b760
/// `NiPSysEmitterInitialRadiusCtlr::GetTargetFloatValue` (Xbox PDB; `thiscall`, where to): the modifier's `m_fRadius`.
pub fn initial_radius_get_value(e: &mut Engine, this: Ptr, value: Ptr) {
    get_value(e, this, INITIAL_RADIUS_VALUE, value);
}

// Typed from 00c2b770
/// `NiPSysEmitterInitialRadiusCtlr::SetTargetFloatValue` (Xbox PDB; `thiscall`, the value): into the modifier's `m_fRadius`.
pub fn initial_radius_set_value(e: &mut Engine, this: Ptr, value: f32) {
    set_value(e, this, INITIAL_RADIUS_VALUE, value);
}

// Typed from 00c2b780
/// `NiPSysEmitterInitialRadiusCtlr::CreateClone` (Xbox PDB; `thiscall`, the cloning process): a new controller with this
/// class's vtable (null when the allocation fails) and the float controller's member copy into
/// it. Answers the clone.
pub fn initial_radius_create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    create_clone(e, this, process, INITIAL_RADIUS_VTABLE)
}

// Typed from 00c2b820
/// `NiPSysEmitterInitialRadiusCtlr::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array): the float controller's
/// strings, then the class name.
pub fn initial_radius_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    viewer_strings(e, this, strings, INITIAL_RADIUS_RTTI);
}

/// `NiPSysEmitterLifeSpanCtlr`'s `NiRTTI` record, vtable and target (`NiPSysEmitter::m_fLifeSpan`, +0x48).
const LIFE_SPAN_RTTI: u32 = 0x0120_2740;
const LIFE_SPAN_VTABLE: u32 = 0x010b_f954;
const LIFE_SPAN_VALUE: u32 = 0x48;

// Typed from 00c2b650
/// `NiPSysEmitterLifeSpanCtlr::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn life_span_rtti(_e: &mut Engine) -> Ptr {
    Ptr::new(LIFE_SPAN_RTTI)
}

// Typed from 00c2b660
/// `NiPSysEmitterLifeSpanCtlr::GetTargetFloatValue` (Xbox PDB; `thiscall`, where to): the modifier's `m_fLifeSpan`.
pub fn life_span_get_value(e: &mut Engine, this: Ptr, value: Ptr) {
    get_value(e, this, LIFE_SPAN_VALUE, value);
}

// Typed from 00c2b670
/// `NiPSysEmitterLifeSpanCtlr::SetTargetFloatValue` (Xbox PDB; `thiscall`, the value): into the modifier's `m_fLifeSpan`.
pub fn life_span_set_value(e: &mut Engine, this: Ptr, value: f32) {
    set_value(e, this, LIFE_SPAN_VALUE, value);
}

// Typed from 00c2b680
/// `NiPSysEmitterLifeSpanCtlr::CreateClone` (Xbox PDB; `thiscall`, the cloning process): a new controller with this
/// class's vtable (null when the allocation fails) and the float controller's member copy into
/// it. Answers the clone.
pub fn life_span_create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    create_clone(e, this, process, LIFE_SPAN_VTABLE)
}

// Typed from 00c2b6d0
/// `NiPSysEmitterLifeSpanCtlr::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array): the float controller's
/// strings, then the class name.
pub fn life_span_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    viewer_strings(e, this, strings, LIFE_SPAN_RTTI);
}

/// `NiPSysEmitterPlanarAngleCtlr`'s `NiRTTI` record, vtable and target (`NiPSysEmitter::m_fPlanarAngle`, +0x28).
const PLANAR_ANGLE_RTTI: u32 = 0x0120_2738;
const PLANAR_ANGLE_VTABLE: u32 = 0x010b_f854;
const PLANAR_ANGLE_VALUE: u32 = 0x28;

// Typed from 00c2b550
/// `NiPSysEmitterPlanarAngleCtlr::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn planar_angle_rtti(_e: &mut Engine) -> Ptr {
    Ptr::new(PLANAR_ANGLE_RTTI)
}

// Typed from 00c2b560
/// `NiPSysEmitterPlanarAngleCtlr::GetTargetFloatValue` (Xbox PDB; `thiscall`, where to): the modifier's `m_fPlanarAngle`.
pub fn planar_angle_get_value(e: &mut Engine, this: Ptr, value: Ptr) {
    get_value(e, this, PLANAR_ANGLE_VALUE, value);
}

// Typed from 00c2b570
/// `NiPSysEmitterPlanarAngleCtlr::SetTargetFloatValue` (Xbox PDB; `thiscall`, the value): into the modifier's `m_fPlanarAngle`.
pub fn planar_angle_set_value(e: &mut Engine, this: Ptr, value: f32) {
    set_value(e, this, PLANAR_ANGLE_VALUE, value);
}

// Typed from 00c2b580
/// `NiPSysEmitterPlanarAngleCtlr::CreateClone` (Xbox PDB; `thiscall`, the cloning process): a new controller with this
/// class's vtable (null when the allocation fails) and the float controller's member copy into
/// it. Answers the clone.
pub fn planar_angle_create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    create_clone(e, this, process, PLANAR_ANGLE_VTABLE)
}

// Typed from 00c2b5d0
/// `NiPSysEmitterPlanarAngleCtlr::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array): the float controller's
/// strings, then the class name.
pub fn planar_angle_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    viewer_strings(e, this, strings, PLANAR_ANGLE_RTTI);
}

/// `NiPSysEmitterPlanarAngleVarCtlr`'s `NiRTTI` record, vtable and target (`NiPSysEmitter::m_fPlanarAngleVar`, +0x2C).
const PLANAR_ANGLE_VAR_RTTI: u32 = 0x0120_2730;
const PLANAR_ANGLE_VAR_VTABLE: u32 = 0x010b_f754;
const PLANAR_ANGLE_VAR_VALUE: u32 = 0x2c;

// Typed from 00c2b460
/// `NiPSysEmitterPlanarAngleVarCtlr::GetRTTI` (Xbox PDB): the class's `NiRTTI` record.
pub fn planar_angle_var_rtti(_e: &mut Engine) -> Ptr {
    Ptr::new(PLANAR_ANGLE_VAR_RTTI)
}

// Typed from 00c2a8b0
/// `NiPSysEmitterPlanarAngleVarCtlr::GetTargetFloatValue` (Xbox PDB; `thiscall`, where to): the modifier's `m_fPlanarAngleVar`.
pub fn planar_angle_var_get_value(e: &mut Engine, this: Ptr, value: Ptr) {
    get_value(e, this, PLANAR_ANGLE_VAR_VALUE, value);
}

// Typed from 00c2b470
/// `NiPSysEmitterPlanarAngleVarCtlr::SetTargetFloatValue` (Xbox PDB; `thiscall`, the value): into the modifier's `m_fPlanarAngleVar`.
pub fn planar_angle_var_set_value(e: &mut Engine, this: Ptr, value: f32) {
    set_value(e, this, PLANAR_ANGLE_VAR_VALUE, value);
}

// Typed from 00c2b480
/// `NiPSysEmitterPlanarAngleVarCtlr::CreateClone` (Xbox PDB; `thiscall`, the cloning process): a new controller with this
/// class's vtable (null when the allocation fails) and the float controller's member copy into
/// it. Answers the clone.
pub fn planar_angle_var_create_clone(e: &mut Engine, this: Ptr, process: Ptr) -> Ptr {
    create_clone(e, this, process, PLANAR_ANGLE_VAR_VTABLE)
}

// Typed from 00c2b4d0
/// `NiPSysEmitterPlanarAngleVarCtlr::GetViewerStrings` (Xbox PDB; `thiscall`, the strings array): the float controller's
/// strings, then the class name.
pub fn planar_angle_var_viewer_strings(e: &mut Engine, this: Ptr, strings: Ptr) {
    viewer_strings(e, this, strings, PLANAR_ANGLE_VAR_RTTI);
}
