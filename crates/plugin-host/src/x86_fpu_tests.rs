// SPDX-License-Identifier: GPL-3.0-only
//! The x87 instructions on synthetic code, against engine-core's x87 helpers and the values the
//! Intel manual defines.

use super::*;

struct NoHost;
impl Bridge for NoHost {
    fn at(&mut self, _: &mut Engine, _: &mut Cpu, _: u32) -> Option<R<()>> {
        None
    }
}

/// Runs `code` with `data` at `d` (`esi` points there); returns the engine, the CPU, the outcome
/// and `d`.
fn run(code: &[u8], data: &[u8]) -> (Engine, Cpu, R<()>, u32) {
    let mut e = Engine::new();
    let at = e.mem.alloc(0x3000);
    e.mem.write(at, code);
    e.mem.write(at + 0x1000, data);
    let mut cpu = Cpu::default();
    cpu.r[ESP] = at + 0x2ff0;
    cpu.r[ESI] = at + 0x1000;
    cpu.eip = at;
    let end = at + code.len() as u32;
    let r = cpu.run(&mut e, &mut NoHost, end, 1000);
    (e, cpu, r, at + 0x1000)
}

fn bytes(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

fn f64_at(e: &Engine, a: u32) -> f64 {
    f64::from_bits(u64::from(e.mem.u32(a)) | (u64::from(e.mem.u32(a + 4)) << 32))
}

/// `fld dword [esi]; fadd dword [esi+4]; fstp dword [esi+8]`, and the double forms.
#[test]
fn loads_adds_and_stores_floats_and_doubles() {
    let code = [0xd9, 0x06, 0xd8, 0x46, 0x04, 0xd9, 0x5e, 0x08];
    let data = bytes(&[&1.5f32.to_le_bytes(), &2.25f32.to_le_bytes(), &[0; 4]]);
    let (e, c, r, d) = run(&code, &data);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(f32::from_bits(e.mem.u32(d + 8)), 3.75);
    assert_eq!(c.fpu.empty, 0xff, "the stack is empty again");

    // fld qword [esi]; fmul qword [esi+8]; fdiv qword [esi+16]; fstp qword [esi+24]
    let code = [
        0xdd, 0x06, 0xdc, 0x4e, 0x08, 0xdc, 0x76, 0x10, 0xdd, 0x5e, 0x18,
    ];
    let data = bytes(&[
        &3.0f64.to_le_bytes(),
        &7.0f64.to_le_bytes(),
        &2.0f64.to_le_bytes(),
        &[0; 8],
    ]);
    let (e, _, r, d) = run(&code, &data);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(f64_at(&e, d + 24), 10.5);
}

/// `fild`, `fistp` (round to nearest even under the default word), the integer indefinite for a
/// value out of range, and the truncating `fnstcw`/`or`/`fldcw` sequence `_ftol` uses.
#[test]
fn integer_loads_and_stores() {
    // fild dword [esi]; fistp word [esi+4]
    let (e, _, r, d) = run(&[0xdb, 0x06, 0xdf, 0x5e, 0x04], &(-7i32).to_le_bytes());
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(e.mem.u32(d + 4) & 0xffff, (-7i16) as u16 as u32);

    // fld dword 2.5; fistp dword [esi+4]: 2 (to even). fld dword 1e10; fistp word: 0x8000.
    let code = [
        0xd9, 0x06, 0xdb, 0x5e, 0x04, 0xd9, 0x46, 0x08, 0xdf, 0x5e, 0x0c,
    ];
    let data = bytes(&[
        &2.5f32.to_le_bytes(),
        &[0; 4],
        &1e10f32.to_le_bytes(),
        &[0; 4],
    ]);
    let (e, _, r, d) = run(&code, &data);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(e.mem.u32(d + 4), 2);
    assert_eq!(e.mem.u32(d + 12) & 0xffff, 0x8000);

    // fild qword; fistp qword: a 64-bit value round trip.
    let v = -0x0123_4567_89ab_cdefi64;
    let (e, _, r, d) = run(
        &[0xdf, 0x2e, 0xdf, 0x7e, 0x08],
        &bytes(&[&v.to_le_bytes(), &[0; 8]]),
    );
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(f64_at(&e, d + 8).to_bits() as i64, v);

    // fnstcw [esi+4]; mov ax,[esi+4]; or ah, 0x0c; mov [esi+8], ax; fldcw [esi+8];
    // fld dword [esi]; fistp dword [esi+12]; fldcw [esi+4]; fnstcw [esi+16]
    let code = [
        0xd9, 0x7e, 0x04, 0x66, 0x8b, 0x46, 0x04, 0x80, 0xcc, 0x0c, 0x66, 0x89, 0x46, 0x08, 0xd9,
        0x6e, 0x08, 0xd9, 0x06, 0xdb, 0x5e, 0x0c, 0xd9, 0x6e, 0x04, 0xd9, 0x7e, 0x10,
    ];
    let data = bytes(&[&(-2.75f32).to_le_bytes(), &[0; 16]]);
    let (e, _, r, d) = run(&code, &data);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(e.mem.u32(d + 12) as i32, -2, "toward zero");
    assert_eq!(
        e.mem.u32(d + 16) & 0xffff,
        e.mem.u32(d + 4) & 0xffff,
        "word restored"
    );
    assert_eq!(e.mem.u32(d + 8) & 0x0c00, 0x0c00);
}

/// `fcomp` then `fnstsw ax; sahf` and `fcomip`, the two ways compiled code compares.
#[test]
fn compares_set_the_condition_codes_and_flags() {
    // fld dword [esi]; fcomp dword [esi+4]; fnstsw ax; sahf
    let code = [0xd9, 0x06, 0xd8, 0x5e, 0x04, 0xdf, 0xe0, 0x9e];
    let lt = bytes(&[&1.0f32.to_le_bytes(), &2.0f32.to_le_bytes()]);
    let (_, c, r, _) = run(&code, &lt);
    assert!(r.is_ok(), "{r:?}");
    assert!(c.cf && !c.zf, "1 < 2: C0");
    let eq = bytes(&[&2.0f32.to_le_bytes(), &2.0f32.to_le_bytes()]);
    let (_, c, _, _) = run(&code, &eq);
    assert!(!c.cf && c.zf);
    let nan = bytes(&[&f32::NAN.to_le_bytes(), &2.0f32.to_le_bytes()]);
    let (_, c, _, _) = run(&code, &nan);
    assert!(c.cf && c.zf && c.pf, "unordered: all three");

    // fld dword [esi+4]; fld dword [esi]; fcomip st, st1; fstp st0
    let code = [0xd9, 0x46, 0x04, 0xd9, 0x06, 0xdf, 0xf1, 0xdd, 0xd8];
    let gt = bytes(&[&3.0f32.to_le_bytes(), &2.0f32.to_le_bytes()]);
    let (_, c, r, _) = run(&code, &gt);
    assert!(r.is_ok(), "{r:?}");
    assert!(!c.cf && !c.zf, "3 > 2");
    assert_eq!(c.fpu.empty, 0xff);
}

/// The register forms: `fxch`, `fsubp`/`fsubrp`/`fdivrp` (Intel's operand order), `fld st(i)`,
/// the constants and `fsqrt`.
#[test]
fn register_forms_and_constants() {
    // fld [esi] (10); fld [esi+4] (4); fsubp st1, st0 -> 6; fstp [esi+8]
    let code = [0xd9, 0x06, 0xd9, 0x46, 0x04, 0xde, 0xe9, 0xd9, 0x5e, 0x08];
    let data = bytes(&[&10.0f32.to_le_bytes(), &4.0f32.to_le_bytes(), &[0; 4]]);
    let (e, _, r, d) = run(&code, &data);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(f32::from_bits(e.mem.u32(d + 8)), 6.0);
    // The same with fsubrp st1, st0 (de e1): st0 - st1 = -6; fdivrp (de f1): 4 / 10.
    let mut code2 = code;
    code2[6] = 0xe1;
    let (e, _, _, d) = run(&code2, &data);
    assert_eq!(f32::from_bits(e.mem.u32(d + 8)), -6.0);
    code2[6] = 0xf1;
    let (e, _, _, d) = run(&code2, &data);
    assert_eq!(f32::from_bits(e.mem.u32(d + 8)), 0.4);

    // fld1; fldz; fxch st1; fstp qword [esi]; fldpi; fstp qword [esi+8]; fld1; fadd st0, st0;
    // fsqrt; fstp qword [esi+16]; fstp qword [esi+24]
    let code = [
        0xd9, 0xe8, 0xd9, 0xee, 0xd9, 0xc9, 0xdd, 0x1e, 0xd9, 0xeb, 0xdd, 0x5e, 0x08, 0xd9, 0xe8,
        0xd8, 0xc0, 0xd9, 0xfa, 0xdd, 0x5e, 0x10, 0xdd, 0x5e, 0x18,
    ];
    let (e, c, r, d) = run(&code, &[0; 32]);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(f64_at(&e, d), 1.0, "fxch put 1 on top");
    assert_eq!(f64_at(&e, d + 8), std::f64::consts::PI);
    assert_eq!(f64_at(&e, d + 16), std::f64::consts::SQRT_2);
    assert_eq!(f64_at(&e, d + 24), 0.0);
    assert_eq!(c.fpu.empty, 0xff);
}

/// `fcmov`, `fchs`, `fabs`, `ftst` and `fxam` of an empty register after `fninit`.
#[test]
fn conditional_moves_signs_and_examine() {
    // stc; fld [esi] (5); fld [esi+4] (-3); fcmovb st0, st1 -> 5; fchs -> -5; fabs -> 5;
    // ftst; fstp [esi+8]; fstp st0; fninit; fxam; fnstsw ax
    let code = [
        0xf9, 0xd9, 0x06, 0xd9, 0x46, 0x04, 0xda, 0xc1, 0xd9, 0xe0, 0xd9, 0xe1, 0xd9, 0xe4, 0xd9,
        0x5e, 0x08, 0xdd, 0xd8, 0xdb, 0xe3, 0xd9, 0xe5, 0xdf, 0xe0,
    ];
    let data = bytes(&[&5.0f32.to_le_bytes(), &(-3.0f32).to_le_bytes(), &[0; 4]]);
    let (e, c, r, d) = run(&code, &data);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(f32::from_bits(e.mem.u32(d + 8)), 5.0);
    let sw = c.r[EAX] as u16;
    assert_eq!(sw & 0x4500, 0x4100, "empty: C3 and C0");
    assert_eq!((sw >> 11) & 7, 0, "top 0 after fninit");
}

/// The trigonometric and logarithmic instructions give engine-core's results; `fptan` pushes 1.
#[test]
fn transcendentals_match_the_model() {
    // fld qword [esi]; fsincos; fstp qword [esi+8] (cos); fstp qword [esi+16] (sin)
    let x = 0.5f64;
    let code = [0xdd, 0x06, 0xd9, 0xfb, 0xdd, 0x5e, 0x08, 0xdd, 0x5e, 0x10];
    let (e, c, r, d) = run(&code, &bytes(&[&x.to_le_bytes(), &[0; 16]]));
    assert!(r.is_ok(), "{r:?}");
    let (sin, cos) = x87_fsincos(X87Ext::load64(x));
    assert_eq!(f64_at(&e, d + 8), cos.store64());
    assert_eq!(f64_at(&e, d + 16), sin.store64());
    assert_eq!(c.fpu.empty, 0xff);

    // fld qword [esi]; fptan; fstp qword [esi+8] (the 1.0); fstp qword [esi+16]
    let code = [0xdd, 0x06, 0xd9, 0xf2, 0xdd, 0x5e, 0x08, 0xdd, 0x5e, 0x10];
    let (e, _, r, d) = run(&code, &bytes(&[&x.to_le_bytes(), &[0; 16]]));
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(f64_at(&e, d + 8), 1.0);
    assert_eq!(f64_at(&e, d + 16), x87_fptan(X87Ext::load64(x)).store64());

    // fld1; fld qword [esi] (8); fyl2x -> 3; fstp qword [esi+8]
    let code = [0xd9, 0xe8, 0xdd, 0x06, 0xd9, 0xf1, 0xdd, 0x5e, 0x08];
    let (e, _, r, d) = run(&code, &bytes(&[&8.0f64.to_le_bytes(), &[0; 8]]));
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(f64_at(&e, d + 8), 3.0);
}

/// `fnsave` empties the FPU and `frstor` brings the registers back; `fnstenv` stores the tags.
#[test]
fn save_and_restore() {
    // fld1; fldpi; fnsave [esi]; fldz; frstor [esi]; fstp qword [esi+120]; fstp qword [esi+128]
    let code = [
        0xd9, 0xe8, 0xd9, 0xeb, 0xdd, 0x36, 0xd9, 0xee, 0xdd, 0x26, 0xdd, 0x5e, 0x78, 0xdd, 0x9e,
        0x80, 0x00, 0x00, 0x00,
    ];
    let (e, c, r, d) = run(&code, &[0; 160]);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(f64_at(&e, d + 120), std::f64::consts::PI);
    assert_eq!(f64_at(&e, d + 128), 1.0);
    assert_eq!(c.fpu.empty, 0xff);
    // The saved tag word: two valid registers (6 and 7), the rest empty.
    assert_eq!(e.mem.u32(d + 8) & 0xffff, 0x0fff);
    assert_eq!((e.mem.u32(d + 4) >> 11) & 7, 6, "the saved top");
}

/// `fwait` runs as nothing; `ffreep` is not built and stops the call.
#[test]
fn fwait_and_an_instruction_not_built() {
    let (_, _, r, _) = run(&[0x9b, 0x9b], &[]);
    assert!(r.is_ok(), "{r:?}");
    let (_, _, r, _) = run(&[0xdf, 0xc1], &[]);
    assert!(matches!(r, Err(Stop::BadOpcode { .. })), "{r:?}");
}

/// `fxtract` splits a value into its exponent (ST(1)) and its significand (ST(0)); zero gives
/// minus infinity, a denormal is normalized.
#[test]
fn fxtract_splits_exponent_and_significand() {
    // fld qword [esi]; fxtract; fstp qword [esi+8]; fstp qword [esi+16]
    let code = [0xdd, 0x06, 0xd9, 0xf4, 0xdd, 0x5e, 0x08, 0xdd, 0x5e, 0x10];
    for (x, sig, exp) in [
        (12.0, 1.5, 3.0),
        (-0.375, -1.5, -2.0),
        (0.0, 0.0, f64::NEG_INFINITY),
        (f64::INFINITY, f64::INFINITY, f64::INFINITY),
        (f64::from_bits(1), 1.0, -1074.0),
    ] {
        let (e, c, r, d) = run(&code, &f64::to_le_bytes(x));
        assert!(r.is_ok(), "{r:?}");
        assert_eq!((f64_at(&e, d + 8), f64_at(&e, d + 16)), (sig, exp), "{x}");
        assert_eq!(c.fpu.empty, 0xff);
    }
}

/// `fbld` reads eighteen packed decimal digits and the sign; `fbstp` rounds with the control
/// word, writes them and pops; too large a value stores the packed decimal indefinite.
#[test]
fn packed_decimal_load_and_store() {
    // fbld [esi]; fstp qword [esi+16]
    let mut bcd = [0x34u8, 0x12, 0, 0, 0, 0, 0, 0, 0, 0x80];
    let (e, _, r, d) = run(&[0xdf, 0x26, 0xdd, 0x5e, 0x10], &bcd);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(f64_at(&e, d + 16), -1234.0);
    bcd = [0x99; 10];
    bcd[9] = 0;
    let (e, _, _, d) = run(&[0xdf, 0x26, 0xdd, 0x5e, 0x10], &bcd);
    assert_eq!(f64_at(&e, d + 16), 999_999_999_999_999_999.0);

    // fld qword [esi]; fbstp [esi+16]
    let code = [0xdd, 0x06, 0xdf, 0x76, 0x10];
    for (x, want) in [
        (98765.4, [0x65, 0x87, 0x09, 0, 0, 0, 0, 0, 0, 0]),
        (-2.5, [0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0x80]),
        (1e19, [0, 0, 0, 0, 0, 0, 0, 0xc0, 0xff, 0xff]),
        (f64::NAN, [0, 0, 0, 0, 0, 0, 0, 0xc0, 0xff, 0xff]),
    ] {
        let (e, c, r, d) = run(&code, &f64::to_le_bytes(x));
        assert!(r.is_ok(), "{r:?}");
        let mut got = [0u8; 10];
        e.mem.read(d + 16, &mut got);
        assert_eq!(got, want, "{x}");
        assert_eq!(c.fpu.empty, 0xff, "popped");
    }
}
