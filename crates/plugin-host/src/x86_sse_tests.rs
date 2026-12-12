// SPDX-License-Identifier: GPL-3.0-only
//! The instructions of `x86_sse` on synthetic code, the expected values from the Intel manual's
//! definitions.

use super::*;

struct NoHost;
impl Bridge for NoHost {
    fn at(&mut self, _: &mut Engine, _: &mut Cpu, _: u32) -> Option<R<()>> {
        None
    }
}

/// Runs `code` with `data` at the returned address (in `esi` too); `setup` gets the CPU.
fn run(code: &[u8], data: &[u8], setup: impl FnOnce(&mut Cpu)) -> (Engine, Cpu, R<()>, u32) {
    let mut e = Engine::new();
    let at = e.mem.alloc(0x3000);
    assert_eq!(at % 16, 0);
    e.mem.write(at, code);
    e.mem.write(at + 0x1000, data);
    let mut cpu = Cpu::default();
    cpu.r[ESP] = at + 0x2ff0;
    cpu.r[ESI] = at + 0x1000;
    cpu.eip = at;
    setup(&mut cpu);
    let end = at + code.len() as u32;
    let r = cpu.run(&mut e, &mut NoHost, end, 1000);
    (e, cpu, r, at + 0x1000)
}

fn ps(v: [f32; 4]) -> u128 {
    (0..4).fold(0, |a, i| a | u128::from(v[i].to_bits()) << (32 * i))
}

fn pd(v: [f64; 2]) -> u128 {
    u128::from(v[0].to_bits()) | u128::from(v[1].to_bits()) << 64
}

fn dw(v: [u32; 4]) -> u128 {
    (0..4).fold(0, |a, i| a | u128::from(v[i]) << (32 * i))
}

fn f32s(data: &[f32]) -> Vec<u8> {
    data.iter().flat_map(|f| f.to_le_bytes()).collect()
}

/// `movss` from memory clears the rest, between registers keeps it; `movups` loads and stores
/// any address; `movaps` from a misaligned one stops the call.
#[test]
fn moves_scalar_and_packed() {
    let code = [
        0xf3, 0x0f, 0x10, 0x06, // movss xmm0, [esi]
        0x0f, 0x10, 0x4e, 0x10, // movups xmm1, [esi+16]
        0xf3, 0x0f, 0x10, 0xd1, // movss xmm2, xmm1
        0x0f, 0x11, 0x5e, 0x24, // movups [esi+36], xmm3
        0xf2, 0x0f, 0x11, 0x66, 0x40, // movsd [esi+64], xmm4
    ];
    let data = f32s(&[1.5, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0]);
    let (e, c, r, d) = run(&code, &data, |c| {
        c.sse.xmm[0] = u128::MAX;
        c.sse.xmm[2] = u128::MAX;
        c.sse.xmm[3] = 0x0f0e_0d0c_0b0a_0908_0706_0504_0302_0100;
        c.sse.xmm[4] = pd([2.5, 9.0]);
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.sse.xmm[0], u128::from(1.5f32.to_bits()));
    assert_eq!(c.sse.xmm[1], ps([1.0, 2.0, 3.0, 4.0]));
    assert_eq!(
        c.sse.xmm[2],
        (u128::MAX << 32) | u128::from(1.0f32.to_bits())
    );
    let mut out = [0u8; 16];
    e.mem.read(d + 36, &mut out);
    assert_eq!(u128::from_le_bytes(out), c.sse.xmm[3]);
    assert_eq!(
        (e.mem.u32(d + 64), e.mem.u32(d + 68)),
        (2.5f64.to_bits() as u32, (2.5f64.to_bits() >> 32) as u32)
    );
    assert_eq!(e.mem.u32(d + 72), 0, "movsd stores eight bytes only");

    let (_, _, r, d) = run(&[0x0f, 0x28, 0x46, 0x04], &data, |_| {}); // movaps xmm0, [esi+4]
    assert!(
        matches!(r, Err(Stop::Misaligned { addr, .. }) if addr == d + 4),
        "{r:?}"
    );
    let (_, c, r, _) = run(&[0x0f, 0x28, 0x46, 0x10], &data, |_| {}); // movaps xmm0, [esi+16]
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.sse.xmm[0], ps([1.0, 2.0, 3.0, 4.0]));
}

/// Scalar arithmetic changes the low lane only; a NaN passes through quieted, an invalid
/// operation gives the default NaN; `min`/`max` answer the second operand for a NaN or two zeros.
#[test]
fn scalar_arithmetic_and_the_nan_rules() {
    let code = [
        0xf3, 0x0f, 0x58, 0xc1, // addss xmm0, xmm1
        0xf2, 0x0f, 0x59, 0xd3, // mulsd xmm2, xmm3
        0xf3, 0x0f, 0x5e, 0xe5, // divss xmm4, xmm5 (0 / 0)
        0xf3, 0x0f, 0x58, 0xf7, // addss xmm6, xmm7 (1 + sNaN)
    ];
    let (_, c, r, _) = run(&code, &[], |c| {
        c.sse.xmm[0] = ps([1.5, 9.0, 9.0, 9.0]);
        c.sse.xmm[1] = ps([2.25, 1.0, 1.0, 1.0]);
        c.sse.xmm[2] = pd([1.5, 7.0]);
        c.sse.xmm[3] = pd([4.0, 8.0]);
        c.sse.xmm[6] = ps([1.0, 0.0, 0.0, 0.0]);
        c.sse.xmm[7] = 0x7f80_0001;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.sse.xmm[0], ps([3.75, 9.0, 9.0, 9.0]));
    assert_eq!(c.sse.xmm[2], pd([6.0, 7.0]));
    assert_eq!(c.sse.xmm[4] as u32, QNAN32);
    assert_eq!(c.sse.xmm[6] as u32, 0x7fc0_0001);

    let code = [
        0xf3, 0x0f, 0x5d, 0xc1, // minss xmm0, xmm1 (NaN, 2)
        0xf3, 0x0f, 0x5f, 0xd3, // maxss xmm2, xmm3 (-0, +0)
        0xf2, 0x0f, 0x51, 0xe5, // sqrtsd xmm4, xmm5 (-1)
        0xf3, 0x0f, 0x51, 0xf7, // sqrtss xmm6, xmm7 (2)
        0xf3, 0x0f, 0x58, 0xc9, // addss xmm1, xmm1 ... (2 + 2)
    ];
    let (_, c, r, _) = run(&code, &[], |c| {
        c.sse.xmm[0] = u128::from(0x7fc0_0000u32);
        c.sse.xmm[1] = ps([2.0, 0.0, 0.0, 0.0]);
        c.sse.xmm[2] = ps([-0.0, 0.0, 0.0, 0.0]);
        c.sse.xmm[5] = pd([-1.0, 0.0]);
        c.sse.xmm[7] = ps([2.0, 0.0, 0.0, 0.0]);
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.sse.xmm[0] as u32, 2.0f32.to_bits());
    assert_eq!(c.sse.xmm[2] as u32, 0, "+0, the second operand");
    assert_eq!(c.sse.xmm[4] as u64, QNAN64);
    assert_eq!(c.sse.xmm[6] as u32, 2.0f32.sqrt().to_bits());
    assert_eq!(c.sse.xmm[1] as u32, 4.0f32.to_bits());
}

/// Packed arithmetic on every lane; the logic operations on the bits.
#[test]
fn packed_arithmetic_and_logic() {
    let code = [
        0x0f, 0x58, 0xc1, // addps xmm0, xmm1
        0x66, 0x0f, 0x5c, 0xd3, // subpd xmm2, xmm3
        0x0f, 0x57, 0xe5, // xorps xmm4, xmm5
        0x66, 0x0f, 0x55, 0xf7, // andnpd xmm6, xmm7
    ];
    let (_, c, r, _) = run(&code, &[], |c| {
        c.sse.xmm[0] = ps([1.0, 2.0, 3.0, 4.0]);
        c.sse.xmm[1] = ps([0.5, 0.25, -3.0, 1e30]);
        c.sse.xmm[2] = pd([10.0, -1.0]);
        c.sse.xmm[3] = pd([0.5, 1.0]);
        c.sse.xmm[4] = 0xff00;
        c.sse.xmm[5] = 0x0ff0;
        c.sse.xmm[6] = 0x00ff;
        c.sse.xmm[7] = 0x0f0f;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.sse.xmm[0], ps([1.5, 2.25, 0.0, 4.0 + 1e30]));
    assert_eq!(c.sse.xmm[2], pd([9.5, -2.0]));
    assert_eq!(c.sse.xmm[4], 0xf0f0);
    assert_eq!(c.sse.xmm[6], 0x0f00);
}

/// `comiss`/`ucomisd` set ZF, PF and CF; `cmpps` gives a mask per lane.
#[test]
fn compares_set_flags_and_masks() {
    let code = [0x0f, 0x2f, 0xc1]; // comiss xmm0, xmm1
    let (_, c, r, _) = run(&code, &[], |c| {
        c.sse.xmm[0] = ps([1.0, 0.0, 0.0, 0.0]);
        c.sse.xmm[1] = ps([2.0, 0.0, 0.0, 0.0]);
        c.of = true;
        c.sf = true;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(
        (c.zf, c.pf, c.cf, c.of, c.sf),
        (false, false, true, false, false)
    );

    let code = [0x66, 0x0f, 0x2e, 0xc1]; // ucomisd xmm0, xmm1
    let (_, c, _, _) = run(&code, &[], |c| c.sse.xmm[0] = pd([f64::NAN, 0.0]));
    assert_eq!((c.zf, c.pf, c.cf), (true, true, true), "unordered");
    let (_, c, _, _) = run(&code, &[], |c| {
        c.sse.xmm[0] = pd([3.0, 0.0]);
        c.sse.xmm[1] = pd([3.0, 1.0]);
    });
    assert_eq!((c.zf, c.pf, c.cf), (true, false, false), "equal");

    let code = [
        0x0f, 0xc2, 0xc1, 0x01, // cmpltps xmm0, xmm1
        0x0f, 0xc2, 0xd1, 0x04, // cmpneqps xmm2, xmm1
    ];
    let a = ps([1.0, 5.0, f32::NAN, 3.0]);
    let (_, c, r, _) = run(&code, &[], |c| {
        c.sse.xmm[0] = a;
        c.sse.xmm[2] = a;
        c.sse.xmm[1] = ps([2.0, 4.0, 1.0, 3.0]);
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.sse.xmm[0], dw([u32::MAX, 0, 0, 0]));
    assert_eq!(c.sse.xmm[2], dw([u32::MAX, u32::MAX, u32::MAX, 0]));
}

/// Conversions round with `mxcsr`'s control (or truncate), answer the integer indefinite out of
/// range, and keep a NaN's payload; `ldmxcsr`/`stmxcsr` move the word.
#[test]
fn conversions_and_the_rounding_control() {
    let code = [
        0xf3, 0x0f, 0x2a, 0xc0, // cvtsi2ss xmm0, eax
        0xf2, 0x0f, 0x2a, 0xc9, // cvtsi2sd xmm1, ecx
        0xf3, 0x0f, 0x2c, 0xd2, // cvttss2si edx, xmm2
        0xf3, 0x0f, 0x2d, 0xdb, // cvtss2si ebx, xmm3
        0xf2, 0x0f, 0x2c, 0xee, // cvttsd2si ebp, xmm6
        0xf2, 0x0f, 0x5a, 0xe4, // cvtsd2ss xmm4, xmm4 (a NaN)
        0x0f, 0x5a, 0xef, // cvtps2pd xmm5, xmm7
    ];
    let (_, c, r, _) = run(&code, &[], |c| {
        c.r[EAX] = (-7i32) as u32;
        c.r[ECX] = 16_777_217;
        c.sse.xmm[2] = ps([-2.7, 0.0, 0.0, 0.0]);
        c.sse.xmm[3] = ps([2.5, 0.0, 0.0, 0.0]);
        c.sse.xmm[6] = pd([3e10, 0.0]);
        c.sse.xmm[4] = u128::from(0x7ff4_0000_0000_0001u64);
        c.sse.xmm[7] = ps([1.5, -2.0, 0.0, 0.0]);
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.sse.xmm[0] as u32, (-7.0f32).to_bits());
    assert_eq!(c.sse.xmm[1] as u64, 16_777_217.0f64.to_bits());
    assert_eq!(c.r[EDX] as i32, -2, "truncated");
    assert_eq!(c.r[EBX], 2, "to nearest, ties to even");
    assert_eq!(c.r[EBP], 0x8000_0000, "out of range");
    assert_eq!(c.sse.xmm[4] as u32, 0x7fe0_0000, "quieted, payload kept");
    assert_eq!(c.sse.xmm[5], pd([1.5, -2.0]));

    // Round down, then up.
    let code = [
        0x0f, 0xae, 0x16, // ldmxcsr [esi]
        0xf3, 0x0f, 0x2a, 0xc1, // cvtsi2ss xmm0, ecx
        0xf3, 0x0f, 0x2d, 0xc2, // cvtss2si eax, xmm2
        0x0f, 0xae, 0x5e, 0x08, // stmxcsr [esi+8]
        0x0f, 0xae, 0x56, 0x04, // ldmxcsr [esi+4]
        0xf3, 0x0f, 0x2a, 0xd9, // cvtsi2ss xmm3, ecx
    ];
    let mut data = 0x3f80u32.to_le_bytes().to_vec();
    data.extend_from_slice(&0x5f80u32.to_le_bytes());
    data.extend_from_slice(&[0; 4]);
    let (e, c, r, d) = run(&code, &data, |c| {
        c.r[ECX] = 16_777_217;
        c.sse.xmm[2] = ps([-2.5, 0.0, 0.0, 0.0]);
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.sse.xmm[0] as u32, 16_777_216.0f32.to_bits());
    assert_eq!(c.r[EAX] as i32, -3);
    assert_eq!(e.mem.u32(d + 8), 0x3f80);
    assert_eq!(c.sse.xmm[3] as u32, 16_777_218.0f32.to_bits());
    assert_eq!(c.sse.mxcsr, 0x5f80);

    let code = [
        0xf3, 0x0f, 0xe6, 0xc1, // cvtdq2pd xmm0, xmm1
        0x66, 0x0f, 0xe6, 0xd3, // cvttpd2dq xmm2, xmm3
        0x0f, 0x5b, 0xe5, // cvtdq2ps xmm4, xmm5
        0xf3, 0x0f, 0x5b, 0xf7, // cvttps2dq xmm6, xmm7
    ];
    let (_, c, r, _) = run(&code, &[], |c| {
        c.sse.xmm[1] = dw([(-3i32) as u32, 7, 99, 99]);
        c.sse.xmm[2] = u128::MAX;
        c.sse.xmm[3] = pd([-1.9, 1e10]);
        c.sse.xmm[5] = dw([1, (-2i32) as u32, 0, 16_777_217]);
        c.sse.xmm[7] = ps([1.9, -1.9, f32::NAN, 0.5]);
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.sse.xmm[0], pd([-3.0, 7.0]));
    assert_eq!(c.sse.xmm[2], dw([u32::MAX, 0x8000_0000, 0, 0]));
    assert_eq!(c.sse.xmm[4], ps([1.0, -2.0, 0.0, 16_777_216.0]));
    assert_eq!(c.sse.xmm[6], dw([1, u32::MAX, 0x8000_0000, 0]));
}

/// `shufps`, `unpcklps`, `pshufd`, `movhlps`, `movlhps` and `movmskps` move lanes as the manual
/// gives them.
#[test]
fn shuffles_and_masks() {
    let code = [
        0x0f, 0xc6, 0xc1, 0x1b, // shufps xmm0, xmm1, 0x1b
        0x0f, 0x14, 0xd3, // unpcklps xmm2, xmm3
        0x66, 0x0f, 0x70, 0xe5, 0x1b, // pshufd xmm4, xmm5, 0x1b
        0x0f, 0x12, 0xf7, // movhlps xmm6, xmm7
        0x0f, 0x16, 0xff, // movlhps xmm7, xmm7
        0x0f, 0x50, 0xc1, // movmskps eax, xmm1
    ];
    let (_, c, r, _) = run(&code, &[], |c| {
        c.sse.xmm[0] = dw([0, 1, 2, 3]);
        c.sse.xmm[1] = dw([10, 0x8000_0000, 12, 0x8000_0001]);
        c.sse.xmm[2] = dw([20, 21, 22, 23]);
        c.sse.xmm[3] = dw([30, 31, 32, 33]);
        c.sse.xmm[5] = dw([50, 51, 52, 53]);
        c.sse.xmm[6] = dw([60, 61, 62, 63]);
        c.sse.xmm[7] = dw([70, 71, 72, 73]);
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.sse.xmm[0], dw([3, 2, 0x8000_0000, 10]));
    assert_eq!(c.sse.xmm[2], dw([20, 30, 21, 31]));
    assert_eq!(c.sse.xmm[4], dw([53, 52, 51, 50]));
    assert_eq!(c.sse.xmm[6], dw([72, 73, 62, 63]));
    assert_eq!(c.sse.xmm[7], dw([70, 71, 70, 71]));
    assert_eq!(c.r[EAX], 0b1010);
}

/// The 128-bit integer instructions: wrapping and saturating lanes, packing, compares, shifts,
/// the moves between general and `xmm` registers, word inserts and extracts.
#[test]
fn integer_lanes() {
    let code = [
        0x66, 0x0f, 0xfe, 0xc1, // paddd xmm0, xmm1
        0x66, 0x0f, 0xd8, 0xd3, // psubusb xmm2, xmm3
        0x66, 0x0f, 0x63, 0xe5, // packsswb xmm4, xmm5
        0x66, 0x0f, 0x74, 0xf7, // pcmpeqb xmm6, xmm7
    ];
    let (_, c, r, _) = run(&code, &[], |c| {
        c.sse.xmm[0] = dw([u32::MAX, 1, 2, 3]);
        c.sse.xmm[1] = dw([1, 1, 1, 1]);
        c.sse.xmm[2] = 0x0510;
        c.sse.xmm[3] = 0x0a01;
        // Words 300, -300, 5, -5, then zeros; xmm5 words 127, -128, 0x7fff, then zeros.
        c.sse.xmm[4] = 300 | (0xfed4 << 16) | (5 << 32) | (0xfffb << 48);
        c.sse.xmm[5] = 127 | (0xff80 << 16) | (0x7fff << 32);
        c.sse.xmm[6] = 0x0102_0304;
        c.sse.xmm[7] = 0x0102_0004;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.sse.xmm[0], dw([0, 2, 3, 4]));
    assert_eq!(c.sse.xmm[2], 0x000f, "5 - 10 saturates at 0");
    assert_eq!(c.sse.xmm[4], 0x7f_80_7f_00_00_00_00_fb_05_80_7f);
    let low32 = (c.sse.xmm[6] & 0xffff_ffff) as u32;
    assert_eq!(low32, 0xffff_00ff);
    assert_eq!(
        c.sse.xmm[6] >> 32,
        (1u128 << 96) - 1,
        "the zero bytes match too"
    );

    let code = [
        0x66, 0x0f, 0x73, 0xd0, 0x08, // psrlq xmm0, 8
        0x66, 0x0f, 0x73, 0xf9, 0x04, // pslldq xmm1, 4
        0x66, 0x0f, 0xd7, 0xc2, // pmovmskb eax, xmm2
        0x66, 0x0f, 0x6e, 0xdb, // movd xmm3, ebx
        0x66, 0x0f, 0x7e, 0xe1, // movd ecx, xmm4
        0xf3, 0x0f, 0x7e, 0xee, // movq xmm5, xmm6
        0x66, 0x0f, 0xc5, 0xd7, 0x03, // pextrw edx, xmm7, 3
        0x66, 0x0f, 0xc4, 0xfd, 0x05, // pinsrw xmm7, ebp, 5
        0x66, 0x0f, 0x72, 0xe0, 0x1f, // psrad xmm0, 31
    ];
    let (_, c, r, _) = run(&code, &[], |c| {
        c.sse.xmm[0] = dw([0x1234_5678, 0x8000_0000, 0, u32::MAX]);
        c.sse.xmm[1] = dw([1, 2, 3, 4]);
        c.sse.xmm[2] = 0x80 | (0x80 << 120);
        c.sse.xmm[3] = u128::MAX;
        c.r[EBX] = 0xdead_beef;
        c.sse.xmm[4] = 0x1111_2222;
        c.sse.xmm[6] = u128::MAX;
        c.sse.xmm[7] = 0xaaaa_0000_0000_0000;
        c.r[EBP] = 0x1_7777;
    });
    assert!(r.is_ok(), "{r:?}");
    // psrlq by 8 of each quadword, then psrad by 31 of each doubleword (the sign).
    assert_eq!(c.sse.xmm[0], dw([0, 0, u32::MAX, 0]));
    assert_eq!(c.sse.xmm[1], dw([0, 1, 2, 3]));
    assert_eq!(c.r[EAX], 0x8001);
    assert_eq!(c.sse.xmm[3], 0xdead_beef);
    assert_eq!(c.r[ECX], 0x1111_2222);
    assert_eq!(c.sse.xmm[5], u128::from(u64::MAX));
    assert_eq!(c.r[EDX], 0xaaaa);
    assert_eq!(c.sse.xmm[7], 0xaaaa_0000_0000_0000 | (0x7777u128 << 80));

    let code = [
        0x66, 0x0f, 0xf5, 0xc1, // pmaddwd xmm0, xmm1
        0x66, 0x0f, 0xf6, 0xd3, // psadbw xmm2, xmm3
    ];
    let (_, c, r, _) = run(&code, &[], |c| {
        c.sse.xmm[0] = 2 | (3 << 16) | (0x8000 << 32) | (0x8000 << 48);
        c.sse.xmm[1] = 10 | (0xffff << 16) | (0x8000 << 32) | (0x8000 << 48);
        c.sse.xmm[2] = 0x0a00_0005;
        c.sse.xmm[3] = 0x0001_0007;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.sse.xmm[0], dw([17, 0x8000_0000, 0, 0]));
    assert_eq!(c.sse.xmm[2], 2 + 1 + 10);
}

/// `mxcsr` starts at its default; the fences and `prefetch` do nothing; a byte shift on `mm`
/// (which has none) and SSSE3 stop the call.
#[test]
fn control_fences_and_what_is_not_built() {
    let code = [
        0x0f, 0xae, 0x1e, // stmxcsr [esi]
        0x0f, 0xae, 0xf0, // mfence
        0x0f, 0xae, 0xe8, // lfence
        0x0f, 0x18, 0x0e, // prefetcht0 [esi]
        0x0f, 0xc3, 0x46, 0x04, // movnti [esi+4], eax
    ];
    let (e, _, r, d) = run(&code, &[0; 8], |c| c.r[EAX] = 77);
    assert!(r.is_ok(), "{r:?}");
    assert_eq!((e.mem.u32(d), e.mem.u32(d + 4)), (MXCSR_DEFAULT, 77));

    for code in [
        &[0x0f, 0x73, 0xd8, 0x01][..],
        &[0x66, 0x0f, 0x38, 0x00, 0xc1],
    ] {
        let (_, _, r, _) = run(code, &[], |_| {});
        assert!(matches!(r, Err(Stop::BadOpcode { .. })), "{r:?}");
    }
}

/// SSE3's horizontal and alternating arithmetic and its duplicating moves, `lddqu` at any
/// address.
#[test]
fn sse3_instructions() {
    let code = [
        0xf2, 0x0f, 0x7c, 0xc1, // haddps xmm0, xmm1
        0x66, 0x0f, 0x7d, 0xd3, // hsubpd xmm2, xmm3
        0xf2, 0x0f, 0xd0, 0xe5, // addsubps xmm4, xmm5
        0xf3, 0x0f, 0x12, 0xf1, // movsldup xmm6, xmm1
        0xf3, 0x0f, 0x16, 0xf9, // movshdup xmm7, xmm1
        0xf2, 0x0f, 0x12, 0x2e, // movddup xmm5, [esi]
        0xf2, 0x0f, 0xf0, 0x5e, 0x01, // lddqu xmm3, [esi+1]
    ];
    let data: Vec<u8> = (0u8..32).collect();
    let (_, c, r, _) = run(&code, &data, |c| {
        c.sse.xmm[0] = ps([1.0, 2.0, 3.0, 4.0]);
        c.sse.xmm[1] = ps([10.0, 20.0, 30.0, 40.0]);
        c.sse.xmm[2] = pd([5.0, 1.5]);
        c.sse.xmm[3] = pd([2.0, 8.0]);
        c.sse.xmm[4] = ps([1.0, 1.0, 1.0, 1.0]);
        c.sse.xmm[5] = ps([0.5, 0.5, 0.5, 0.5]);
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.sse.xmm[0], ps([3.0, 7.0, 30.0, 70.0]));
    assert_eq!(c.sse.xmm[2], pd([3.5, -6.0]));
    assert_eq!(c.sse.xmm[4], ps([0.5, 1.5, 0.5, 1.5]));
    assert_eq!(c.sse.xmm[6], ps([10.0, 10.0, 30.0, 30.0]));
    assert_eq!(c.sse.xmm[7], ps([20.0, 20.0, 40.0, 40.0]));
    let low = u128::from(u64::from_le_bytes([0, 1, 2, 3, 4, 5, 6, 7]));
    assert_eq!(c.sse.xmm[5], low | low << 64);
    let unaligned = (1u8..17).fold(0u128, |v, b| v | u128::from(b) << (8 * (b - 1)));
    assert_eq!(c.sse.xmm[3], unaligned);
}

/// `rcpps`/`rcpss` and `rsqrtps`/`rsqrtss` within the processor's error bound, with its special
/// cases (a zero or denormal gives an infinity, a negative square root the default NaN).
#[test]
fn reciprocal_approximations() {
    let code = [
        0x0f, 0x53, 0xc1, // rcpps xmm0, xmm1
        0x0f, 0x52, 0xd1, // rsqrtps xmm2, xmm1
        0xf3, 0x0f, 0x53, 0xdc, // rcpss xmm3, xmm4
    ];
    let (_, c, r, _) = run(&code, &[], |c| {
        c.sse.xmm[1] = dw([
            4.0f32.to_bits(),
            0x8000_0001,
            (-16.0f32).to_bits(),
            0x3e80_0000,
        ]);
        c.sse.xmm[3] = ps([9.0, 9.0, 9.0, 9.0]);
        c.sse.xmm[4] = ps([3.0, 0.0, 0.0, 0.0]);
    });
    assert!(r.is_ok(), "{r:?}");
    let lane = |v: u128, i: u32| f32::from_bits((v >> (32 * i)) as u32);
    let near = |a: f32, b: f32| ((a - b) / b).abs() <= 1.5 / 4096.0;
    assert!(near(lane(c.sse.xmm[0], 0), 0.25));
    assert_eq!((c.sse.xmm[0] >> 32) as u32, 0xff80_0000, "a denormal: -inf");
    assert!(near(lane(c.sse.xmm[0], 2), -0.0625));
    assert!(near(lane(c.sse.xmm[2], 0), 0.5));
    assert_eq!((c.sse.xmm[2] >> 64) as u32, QNAN32, "rsqrt of -16");
    assert!(near(lane(c.sse.xmm[2], 3), 2.0));
    assert!(near(lane(c.sse.xmm[3], 0), 1.0 / 3.0));
    assert_eq!(
        c.sse.xmm[3] >> 32,
        ps([9.0, 9.0, 9.0, 9.0]) >> 32,
        "the rest kept"
    );
}

/// `maskmovdqu` writes the bytes whose mask byte has its top bit set, to `[edi]`.
#[test]
fn maskmovdqu_writes_the_masked_bytes() {
    let code = [0x66, 0x0f, 0xf7, 0xc1]; // maskmovdqu xmm0, xmm1
    let (e, _, r, d) = run(&code, &[0xaa; 16], |c| {
        c.r[EDI] = c.r[ESI];
        c.sse.xmm[0] = (0u8..16).fold(0u128, |v, b| v | u128::from(b + 1) << (8 * b));
        c.sse.xmm[1] = 0x80u128 | 0xffu128 << 8 | 0x7fu128 << 16 | 0x80u128 << 120;
    });
    assert!(r.is_ok(), "{r:?}");
    let mut got = [0u8; 16];
    e.mem.read(d, &mut got);
    let mut want = [0xaa; 16];
    want[0] = 1;
    want[1] = 2;
    want[15] = 16;
    assert_eq!(got, want);
}

/// `fxsave` writes the x87, `mxcsr` and `xmm` state in the 512-byte layout and `fxrstor` reads it
/// back; a misaligned area stops the call. `cpuid` says `fxsave`, MMX and SSE3 are there.
#[test]
fn fxsave_and_fxrstor_round_trip() {
    let code = [
        0xd9, 0xe8, // fld1
        0x0f, 0xae, 0x06, // fxsave [esi]
        0xdd, 0xd8, // fstp st(0)
        0x0f, 0x57, 0xc0, // xorps xmm0, xmm0
        0x0f, 0xae, 0x0e, // fxrstor [esi]
        0x31, 0xc0, 0x40, // xor eax, eax; inc eax
        0x0f, 0xa2, // cpuid
    ];
    let (e, c, r, d) = run(&code, &[0; 512], |c| {
        c.sse.xmm[0] = 0x1234_5678;
        c.sse.mxcsr = 0x1f80 | (1 << 13);
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(e.mem.u32(d + 24), 0x1f80 | (1 << 13), "mxcsr");
    assert_eq!(e.mem.u8(d + 4), 0x80, "one register in use: physical 7");
    assert_eq!(e.mem.u16(d + 32 + 8), 0x3fff, "ST(0) = 1.0's exponent");
    assert_eq!(e.mem.u32(d + 160), 0x1234_5678);
    assert_eq!(c.sse.xmm[0], 0x1234_5678, "restored");
    assert_eq!(c.fpu.top, 7);
    assert_eq!(c.fpu.empty, 0x7f);
    assert_eq!(c.r[ECX] & 1, 1, "SSE3");
    assert_eq!((c.r[EDX] >> 23) & 3, 0b11, "MMX and fxsave");

    let (_, _, r, _) = run(&[0x0f, 0xae, 0x46, 0x08], &[0; 600], |_| {});
    assert!(matches!(r, Err(Stop::Misaligned { .. })), "{r:?}");
}
