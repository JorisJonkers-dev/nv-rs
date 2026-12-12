// SPDX-License-Identifier: GPL-3.0-only
//! The MMX register forms of `x86_mmx` on synthetic code, the expected values from the Intel
//! manual's definitions.

use super::*;

struct NoHost;
impl Bridge for NoHost {
    fn at(&mut self, _: &mut Engine, _: &mut Cpu, _: u32) -> Option<R<()>> {
        None
    }
}

/// Runs `code` with `data` at the returned address (in `esi` and `edi` too); `setup` gets the
/// CPU.
fn run(code: &[u8], data: &[u8], setup: impl FnOnce(&mut Cpu)) -> (Engine, Cpu, R<()>, u32) {
    let mut e = Engine::new();
    let at = e.mem.alloc(0x3000);
    e.mem.write(at, code);
    e.mem.write(at + 0x1000, data);
    let mut cpu = Cpu::default();
    cpu.r[ESP] = at + 0x2ff0;
    cpu.r[ESI] = at + 0x1000;
    cpu.r[EDI] = at + 0x1000;
    cpu.eip = at;
    setup(&mut cpu);
    let end = at + code.len() as u32;
    let r = cpu.run(&mut e, &mut NoHost, end, 1000);
    (e, cpu, r, at + 0x1000)
}

fn u64_at(e: &Engine, a: u32) -> u64 {
    u64::from(e.mem.u32(a)) | u64::from(e.mem.u32(a + 4)) << 32
}

/// The moves, a byte add, a high unpack and `pmovmskb`; the registers are the x87 registers'
/// significands, the top of the stack 0 and every register in use after them, until `emms`.
#[test]
fn moves_arithmetic_and_the_x87_alias() {
    let code = [
        0x0f, 0x6f, 0x06, // movq mm0, [esi]
        0x0f, 0x6f, 0x4e, 0x08, // movq mm1, [esi+8]
        0x0f, 0x6f, 0xd0, // movq mm2, mm0
        0x0f, 0xfc, 0xd1, // paddb mm2, mm1
        0x0f, 0x68, 0xc1, // punpckhbw mm0, mm1
        0x0f, 0x7f, 0x56, 0x10, // movq [esi+16], mm2
        0x0f, 0xd7, 0xc2, // pmovmskb eax, mm2
        0x0f, 0x6e, 0xd9, // movd mm3, ecx
        0x0f, 0x7e, 0xc2, // movd edx, mm0
    ];
    let data = [
        1, 2, 3, 4, 5, 6, 7, 8, 0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80, 0, 0, 0, 0, 0, 0,
        0, 0,
    ];
    let (e, mut c, r, d) = run(&code, &data, |c| {
        c.r[ECX] = 0xcafe_f00d;
        c.fpu.top = 5;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(u64_at(&e, d + 16), 0x8877_6655_4433_2211);
    assert_eq!(c.r[EAX], 0x80, "only the top byte is negative");
    assert_eq!(c.r[EDX], 0x6006_5005);
    assert_eq!(c.fpu.top, 0);
    assert_eq!(c.fpu.empty, 0, "every register in use");
    assert_eq!(
        c.fpu.regs[2].sign_exponent(),
        0xffff,
        "a written register's exponent"
    );
    assert_eq!(c.mm(0), 0x8008_7007_6006_5005);
    assert_eq!(c.mm(3), 0xcafe_f00d, "movd clears the high half");

    // emms empties them; without it, an x87 load finds a full stack.
    let (_, c, r, _) = run(&[0x0f, 0x6e, 0xc1, 0x0f, 0x77], &[], |_| {});
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.fpu.empty, 0xff);
    let (_, c, r, _) = run(&[0x0f, 0x6e, 0xc1, 0xd9, 0xe8], &[], |_| {});
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.fpu.top, 7);
    assert_eq!(
        c.fpu.st(0).significand(),
        0xc000_0000_0000_0000,
        "the indefinite"
    );
}

/// The pack with signed saturation, the immediate shifts, `pshufw`, `pextrw`, `pinsrw`, `psadbw`.
#[test]
fn packs_shifts_shuffles_and_words() {
    let code = [
        0x0f, 0x63, 0xc1, // packsswb mm0, mm1
        0x0f, 0x71, 0xd2, 0x04, // psrlw mm2, 4
        0x0f, 0x72, 0xe3, 0x01, // psrad mm3, 1
        0x0f, 0x73, 0xf4, 0x08, // psllq mm4, 8
        0x0f, 0x70, 0xed, 0x1b, // pshufw mm5, mm5, 0x1b
        0x0f, 0xc5, 0xc6, 0x02, // pextrw eax, mm6, 2
        0x0f, 0xc4, 0xf9, 0x01, // pinsrw mm7, ecx, 1
        0x0f, 0xf6, 0xce, // psadbw mm1, mm6
    ];
    let (_, mut c, r, _) = run(&code, &[], |c| {
        c.set_mm(0, 0x8000_7fff_ff38_0064);
        c.set_mm(1, 0x0004_0003_0002_0001);
        c.set_mm(2, 0xffff_1230_0040_0001);
        c.set_mm(3, 0x8000_0000_0000_0004);
        c.set_mm(4, 0x0011_2233_4455_6677);
        c.set_mm(5, 0x0004_0003_0002_0001);
        c.set_mm(6, 0x0102_0304_0506_0708);
        c.set_mm(7, 0);
        c.r[ECX] = 0x1234_abcd;
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(
        c.mm(0),
        0x0403_0201_807f_8064,
        "saturated, then the source's words"
    );
    assert_eq!(c.mm(2), 0x0fff_0123_0004_0000);
    assert_eq!(c.mm(3), 0xc000_0000_0000_0002);
    assert_eq!(c.mm(4), 0x1122_3344_5566_7700);
    assert_eq!(c.mm(5), 0x0001_0002_0003_0004);
    assert_eq!(c.r[EAX], 0x0304);
    assert_eq!(c.mm(7), 0xabcd_0000);
    assert_eq!(c.mm(1), 7 + 7 + 4 + 5 + 1 + 3 + 2 + 1);
}

/// `movq2dq`, `movdq2q` and the conversions between `mm` and `xmm`, truncating and rounding
/// to nearest even.
#[test]
fn moves_and_conversions_with_xmm() {
    let code = [
        0xf3, 0x0f, 0xd6, 0xc1, // movq2dq xmm0, mm1
        0xf2, 0x0f, 0xd6, 0xd1, // movdq2q mm2, xmm1
        0x0f, 0x2a, 0xda, // cvtpi2ps xmm3, mm2
        0x0f, 0x2c, 0xe3, // cvttps2pi mm4, xmm3
        0x66, 0x0f, 0x2a, 0xea, // cvtpi2pd xmm5, mm2
        0x66, 0x0f, 0x2d, 0xf5, // cvtpd2pi mm6, xmm5
        0x0f, 0x2c, 0xc7, // cvttps2pi mm0, xmm7
        0x0f, 0x2d, 0xcf, // cvtps2pi mm1, xmm7
    ];
    let ps = |v: [f32; 4]| (0..4).fold(0u128, |a, i| a | u128::from(v[i].to_bits()) << (32 * i));
    let (_, mut c, r, _) = run(&code, &[], |c| {
        c.set_mm(1, 0xdead_beef_0000_0001);
        c.sse.xmm[0] = u128::MAX;
        c.sse.xmm[1] = 0x55 << 64 | 0xffff_fffd_0000_0007;
        c.sse.xmm[3] = ps([9.0; 4]);
        c.sse.xmm[7] = ps([2.7, -2.5, 0.0, 0.0]);
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(c.sse.xmm[0], 0xdead_beef_0000_0001, "the high half zero");
    assert_eq!(c.mm(2), 0xffff_fffd_0000_0007);
    assert_eq!(
        c.sse.xmm[3],
        ps([7.0, -3.0, 9.0, 9.0]),
        "the upper floats kept"
    );
    assert_eq!(c.mm(4), 0xffff_fffd_0000_0007);
    assert_eq!(
        c.sse.xmm[5],
        u128::from(7.0f64.to_bits()) | u128::from((-3.0f64).to_bits()) << 64
    );
    assert_eq!(c.mm(6), 0xffff_fffd_0000_0007);
    assert_eq!(c.mm(0), u64::from(-2i32 as u32) << 32 | 2, "truncated");
    assert_eq!(
        c.mm(1),
        u64::from(-2i32 as u32) << 32 | 3,
        "nearest, ties to even"
    );
}

/// `maskmovq` writes the bytes its mask picks to `[edi]`; `movntq` stores, but only to memory.
#[test]
fn masked_and_non_temporal_stores() {
    let code = [
        0x0f, 0xf7, 0xc1, // maskmovq mm0, mm1
        0x0f, 0xe7, 0x56, 0x08, // movntq [esi+8], mm2
    ];
    let (e, _, r, d) = run(&code, &[0; 16], |c| {
        c.set_mm(0, 0x8877_6655_4433_2211);
        c.set_mm(1, 0x8000_8000_0000_0080);
        c.set_mm(2, 0x0102_0304_0506_0708);
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(u64_at(&e, d), 0x8800_6600_0000_0011);
    assert_eq!(u64_at(&e, d + 8), 0x0102_0304_0506_0708);

    let (_, _, r, _) = run(&[0x0f, 0xe7, 0xc0], &[], |_| {});
    assert!(matches!(r, Err(Stop::BadOpcode { .. })), "{r:?}");
}
