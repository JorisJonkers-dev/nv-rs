// SPDX-License-Identifier: GPL-3.0-only
//! `__RTDynamicCast` on made-up run-time type records, the code page, and the `xmm` math helpers
//! called from made-up guest code.

use super::*;
use crate::{bind_import, call_guest, state, Plugin};

const DATA: u32 = 0x0300_0000;

/// Lays out records in guest memory, one after the other.
struct Records {
    e: Engine,
    next: u32,
}

/// (type descriptor, mdisp, pdisp, vdisp, attributes) of one base class descriptor.
type Base = (u32, u32, u32, u32, u32);

impl Records {
    fn new() -> Records {
        let mut e = Engine::new();
        e.map(DATA, 0x4000);
        Records { e, next: DATA }
    }

    fn words(&mut self, words: &[u32]) -> u32 {
        let at = self.next;
        for (i, w) in words.iter().enumerate() {
            self.e.mem.set_u32(at + 4 * i as u32, *w);
        }
        self.next += 4 * words.len() as u32;
        at
    }

    /// A type descriptor with the decorated name `name`.
    fn ty(&mut self, name: &str) -> u32 {
        let at = self.words(&[0, 0]);
        let mut bytes = name.as_bytes().to_vec();
        bytes.push(0);
        self.e.mem.write(at + 8, &bytes);
        self.next = (at + 8 + bytes.len() as u32 + 3) & !3;
        at
    }

    /// A class hierarchy descriptor over `bases` (the class itself first).
    fn hierarchy(&mut self, bases: &[Base]) -> u32 {
        let descriptors: Vec<u32> = bases
            .iter()
            .map(|&(ty, mdisp, pdisp, vdisp, attributes)| {
                self.words(&[ty, 0, mdisp, pdisp, vdisp, attributes])
            })
            .collect();
        let array = self.words(&descriptors);
        self.words(&[0, 0, bases.len() as u32, array])
    }

    /// A vtable for the subobject at `offset` of a class with `hierarchy`: the address of its
    /// first slot (the locator is the word before it).
    fn vtable(&mut self, ty: u32, hierarchy: u32, offset: u32) -> u32 {
        let locator = self.words(&[0, offset, 0, ty, hierarchy]);
        self.words(&[locator, 0x0040_1000]) + 4
    }
}

const NONE: u32 = u32::MAX;

#[test]
fn a_cast_within_single_inheritance_answers_the_same_address() {
    let mut r = Records::new();
    let (form, weapon, actor) = (
        r.ty(".?AVTESForm@@"),
        r.ty(".?AVTESObjectWEAP@@"),
        r.ty(".?AVActor@@"),
    );
    let h = r.hierarchy(&[(weapon, 0, NONE, 0, 0), (form, 0, NONE, 0, 0)]);
    let vt = r.vtable(weapon, h, 0);
    let object = r.words(&[vt, 0, 0]);
    // Down to the object's own class, up to its base, and not to a class it is not.
    assert_eq!(dynamic_cast(&r.e, object, weapon), Ok(object));
    assert_eq!(dynamic_cast(&r.e, object, form), Ok(object));
    assert_eq!(dynamic_cast(&r.e, object, actor), Ok(0));
    assert_eq!(dynamic_cast(&r.e, 0, form), Ok(0));
    // The import: (object, vf_delta, source type, target type, is_reference).
    assert_eq!(
        rt_dynamic_cast(&mut r.e, &[object, 0, form, weapon, 0]),
        Ok(object)
    );
    assert_eq!(
        rt_dynamic_cast(&mut r.e, &[object, 0, form, actor, 0]),
        Ok(0)
    );
    assert_eq!(rt_dynamic_cast(&mut r.e, &[0, 0, form, actor, 1]), Ok(0));
    let failed = rt_dynamic_cast(&mut r.e, &[object, 0, form, actor, 1]);
    assert!(
        matches!(&failed, Err(Stop::Runtime(m)) if m.contains("std::bad_cast") && m.contains(".?AVActor@@")),
        "{failed:?}"
    );
}

#[test]
fn a_cast_from_a_second_base_finds_the_complete_object_and_the_other_base() {
    let mut r = Records::new();
    let (a, b, c) = (r.ty(".?AVA@@"), r.ty(".?AVB@@"), r.ty(".?AVC@@"));
    // class C : A, B: A at 0, B at 8.
    let h = r.hierarchy(&[(c, 0, NONE, 0, 0), (a, 0, NONE, 0, 0), (b, 8, NONE, 0, 0)]);
    let vt_a = r.vtable(c, h, 0);
    let vt_b = r.vtable(c, h, 8);
    let object = r.words(&[vt_a, 0, vt_b, 0]);
    let as_b = object + 8;
    assert_eq!(
        dynamic_cast(&r.e, as_b, c),
        Ok(object),
        "down from the second base"
    );
    assert_eq!(
        dynamic_cast(&r.e, as_b, a),
        Ok(object),
        "across to the first"
    );
    assert_eq!(
        dynamic_cast(&r.e, object, b),
        Ok(as_b),
        "and from the first to the second"
    );
}

#[test]
fn a_virtual_base_is_found_through_the_objects_base_table() {
    let mut r = Records::new();
    let (v, d) = (r.ty(".?AVV@@"), r.ty(".?AVD@@"));
    // class D : virtual V. The object: vtable at 0, the base table pointer at 4, V at 12.
    // The base table's word at 4 is V's offset from the table pointer's place: 12 - 4.
    let h = r.hierarchy(&[(d, 0, NONE, 0, 0), (v, 0, 4, 4, 0)]);
    let vt_d = r.vtable(d, h, 0);
    let vt_v = r.vtable(d, h, 12);
    let base_table = r.words(&[0xffff_fffc, 8]);
    let object = r.words(&[vt_d, base_table, 0, vt_v]);
    assert_eq!(dynamic_cast(&r.e, object, v), Ok(object + 12));
    assert_eq!(dynamic_cast(&r.e, object + 12, d), Ok(object));
}

#[test]
fn a_hidden_or_ambiguous_base_is_not_a_target_and_a_copy_of_the_descriptor_matches_by_name() {
    let mut r = Records::new();
    let (a, b, c) = (r.ty(".?AVA@@"), r.ty(".?AVB@@"), r.ty(".?AVC@@"));
    // A is a private base (1), B appears twice and is ambiguous (2).
    let h = r.hierarchy(&[
        (c, 0, NONE, 0, 0),
        (a, 0, NONE, 0, 1),
        (b, 4, NONE, 0, 2),
        (b, 8, NONE, 0, 2),
    ]);
    let vt = r.vtable(c, h, 0);
    let object = r.words(&[vt, 0, 0, 0]);
    assert_eq!(dynamic_cast(&r.e, object, a), Ok(0));
    assert_eq!(dynamic_cast(&r.e, object, b), Ok(0));
    // The plugin's own descriptor of the game's class: another address, the same name.
    let c_copy = r.ty(".?AVC@@");
    assert_ne!(c_copy, c);
    assert_eq!(dynamic_cast(&r.e, object, c_copy), Ok(object));
}

#[test]
fn an_object_without_records_is_a_fault_of_the_call_not_of_the_host() {
    let mut r = Records::new();
    let ty = r.ty(".?AVA@@");
    // The vtable pointer leads nowhere.
    let object = r.words(&[0x0000_0010]);
    assert_eq!(
        rt_dynamic_cast(&mut r.e, &[object, 0, ty, ty, 0]),
        Err(Stop::Fault {
            addr: 0x0000_000c,
            write: false
        })
    );
}

#[test]
fn the_code_page_is_the_hosts() {
    let mut e = Engine::new();
    assert_eq!(lc_codepage(&mut e, &[]), Ok(1252));
    assert!(
        crate::crt::lookup("api-ms-win-crt-locale-l1-1-0.dll", "___lc_codepage_func").is_some()
    );
    assert!(crate::crt::lookup("VCRUNTIME140.dll", "__RTDynamicCast").is_some());
}

/// Guest code: `movsd xmm0, [IN]`; `movsd xmm1, [IN + 8]`; `mov eax, thunk`; `call eax`;
/// `movsd [OUT], xmm0`; `ret`. The helper's result as the plugin stores it.
fn through_guest(name: &str, x: f64, y: f64) -> f64 {
    const CODE: u32 = DATA + 0x1000;
    const IN: u32 = DATA + 0x2000;
    const OUT: u32 = DATA + 0x2100;
    let mut e = Engine::new();
    e.map(DATA, 0x4000);
    state(&mut e).plugins.push(Plugin {
        file: "math.dll".into(),
        ..Plugin::default()
    });
    let (thunk, known) = bind_import(&mut e, "api-ms-win-crt-math-l1-1-0.dll", name);
    assert!(known, "{name} is not answered");
    e.mem.write(IN, &x.to_bits().to_le_bytes());
    e.mem.write(IN + 8, &y.to_bits().to_le_bytes());
    let mut code = vec![0xf2, 0x0f, 0x10, 0x05];
    code.extend_from_slice(&IN.to_le_bytes());
    code.extend_from_slice(&[0xf2, 0x0f, 0x10, 0x0d]);
    code.extend_from_slice(&(IN + 8).to_le_bytes());
    code.push(0xb8);
    code.extend_from_slice(&thunk.to_le_bytes());
    code.extend_from_slice(&[0xff, 0xd0, 0xf2, 0x0f, 0x11, 0x05]);
    code.extend_from_slice(&OUT.to_le_bytes());
    code.push(0xc3);
    e.mem.write(CODE, &code);
    call_guest(&mut e, 0, CODE, &[]).expect("runs");
    f64::from_bits(e.mem.u64(OUT))
}

#[test]
fn the_xmm_math_helpers_take_xmm0_and_answer_in_xmm0() {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    assert_eq!(through_guest("_libm_sse2_cos_precise", 0.0, 9.0), 1.0);
    assert_eq!(through_guest("_libm_sse2_cos_precise", PI, 9.0), -1.0);
    assert_eq!(through_guest("_libm_sse2_sin_precise", FRAC_PI_2, 9.0), 1.0);
    assert_eq!(through_guest("_libm_sse2_tan_precise", 0.0, 9.0), 0.0);
    assert_eq!(
        through_guest("_libm_sse2_asin_precise", 1.0, 9.0),
        FRAC_PI_2
    );
    assert_eq!(through_guest("_libm_sse2_acos_precise", 1.0, 9.0), 0.0);
    assert_eq!(
        through_guest("_libm_sse2_atan_precise", 1.0, 9.0),
        FRAC_PI_4
    );
    assert_eq!(through_guest("_libm_sse2_log_precise", 1.0, 9.0), 0.0);
    assert_eq!(through_guest("_libm_sse2_sqrt_precise", 9.0, 2.0), 3.0);
    // Two arguments: xmm0 to the power of xmm1.
    assert_eq!(through_guest("_libm_sse2_pow_precise", 2.0, 10.0), 1024.0);
    // Outside the domain: the indefinite NaN, as the stack forms give it.
    let nan = through_guest("_libm_sse2_sqrt_precise", -1.0, 0.0);
    assert_eq!(nan.to_bits(), crate::crt_math::INDEFINITE.to_bits());
}

#[test]
fn only_the_helpers_the_plugins_import_are_answered() {
    for name in ["_libm_sse2_exp_precise", "_libm_sse2_log10_precise"] {
        assert!(
            lookup_cpu("api-ms-win-crt-math-l1-1-0.dll", name).is_none(),
            "{name}"
        );
    }
    assert!(lookup_cpu("kernel32.dll", "_libm_sse2_cos_precise").is_none());
}
