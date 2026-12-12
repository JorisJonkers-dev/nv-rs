// SPDX-License-Identifier: GPL-3.0-only
//! The MMX register forms of the x86 core, written from the Intel manual's instruction
//! semantics: the integer opcodes of SSE2 without a `0x66` prefix (on the 64-bit `mm` registers),
//! `movd`/`movq` to and from `mm`, `emms`, the SSE additions on `mm` (`pshufw`, `pinsrw`,
//! `pextrw`, `pmovmskb`, `pavgb`/`pavgw`, `pminub`/`pmaxub`, `pminsw`/`pmaxsw`, `pmulhuw`,
//! `psadbw`, `movntq`, `maskmovq`), SSE2's `paddq`/`psubq`/`pmuludq` on `mm`, `movq2dq`/`movdq2q`
//! and the conversions between `mm` and `xmm` (`cvtpi2ps`, `cvtps2pi`, `cvttps2pi`, `cvtpi2pd`,
//! `cvtpd2pi`, `cvttpd2pi`).
//!
//! The `mm` registers are the x87 registers' significands, by physical number, as on the
//! machine: an MMX instruction (all but `emms`) sets the top of the stack to 0 and marks every
//! register in use, a write puts the value in the significand and all ones in the sign and
//! exponent; `emms` marks every register empty. So x87 code after MMX code without `emms` sees a
//! full stack, as it would on the processor.

use super::*;

/// The 64-bit operand of an MMX instruction: a register or eight bytes of memory.
fn low64(v: u128) -> u64 {
    v as u64
}

impl Cpu {
    /// `mm(n)`: register `n`; any MMX instruction makes the x87 state the MMX one.
    pub(super) fn mm(&mut self, n: usize) -> u64 {
        self.fpu.top = 0;
        self.fpu.empty = 0;
        self.fpu.regs[n].significand()
    }

    pub(super) fn set_mm(&mut self, n: usize, v: u64) {
        self.fpu.top = 0;
        self.fpu.empty = 0;
        let mut b = [0xffu8; 10];
        b[..8].copy_from_slice(&v.to_le_bytes());
        self.fpu.regs[n] = X87Ext(b);
    }

    /// An `mm/m64` operand.
    fn msrc(&mut self, e: &Engine, loc: Loc) -> R<u64> {
        match loc {
            Loc::Reg(n) => Ok(self.mm(n)),
            Loc::Mem(a) => {
                let lo = self.rd(e, a, 4)?;
                let hi = self.rd(e, a.wrapping_add(4), 4)?;
                Ok(u64::from(lo) | u64::from(hi) << 32)
            }
        }
    }

    fn mstore(&self, e: &mut Engine, a: u32, v: u64) -> R<()> {
        self.wr(e, a, 4, v as u32)?;
        self.wr(e, a.wrapping_add(4), 4, (v >> 32) as u32)
    }

    /// The MMX opcodes after `0x0f` with prefix `p`; `None` for one this file does not run.
    pub(super) fn step_mmx(&mut self, e: &mut Engine, op2: u32, p: P, start: u32) -> Option<R<()>> {
        let ours = match op2 {
            0x77 => p == P::N,
            // cvtpi2ps / cvtps2pi / cvttps2pi (none), cvtpi2pd / cvtpd2pi / cvttpd2pi (`0x66`).
            0x2a | 0x2c | 0x2d => matches!(p, P::N | P::D),
            // movq2dq (`0xf3`), movdq2q (`0xf2`).
            0xd6 => matches!(p, P::S | P::SD),
            0x60..=0x6b | 0x6e | 0x6f | 0x70..=0x76 | 0x7e | 0x7f => p == P::N,
            0xc4 | 0xc5 | 0xd1..=0xd5 | 0xd7..=0xdf => p == P::N,
            0xe0..=0xe5 | 0xe7..=0xef | 0xf1..=0xf7 | 0xf8..=0xfe => p == P::N,
            _ => false,
        };
        if !ours {
            return None;
        }
        if op2 == 0x77 {
            // emms: every register empty.
            self.fpu.empty = 0xff;
            return Some(Ok(()));
        }
        Some(self.mmx(e, op2, p, start))
    }

    fn mmx(&mut self, e: &mut Engine, op2: u32, p: P, start: u32) -> R<()> {
        let m = self.modrm(e)?;
        let r = m.reg;
        match (op2, p) {
            // cvtpi2ps: two doublewords to the low two floats; cvtpi2pd: to two doubles.
            (0x2a, _) => {
                let s = self.msrc(e, m.loc)?;
                let (a, b) = (s as u32 as i32, (s >> 32) as u32 as i32);
                let d = self.sse.xmm[r];
                self.sse.xmm[r] = if p == P::D {
                    u128::from(f64::from(a).to_bits()) | u128::from(f64::from(b).to_bits()) << 64
                } else {
                    let rc = self.rc();
                    let f = |v: i32| u64::from(f64_to_f32(f64::from(v).to_bits(), rc));
                    with_lane(with_lane(d, 32, 0, f(a)), 32, 1, f(b))
                };
            }
            // cvt(t)ps2pi: the low two floats; cvt(t)pd2pi: two doubles (aligned in memory).
            (0x2c | 0x2d, _) => {
                let rc = if op2 == 0x2c { 3 } else { self.rc() };
                let v = if p == P::D {
                    let s = self.xsrc(e, m.loc, 16, true, start)?;
                    let a = f64_to_i32(f64::from_bits(lane(s, 64, 0)), rc);
                    let b = f64_to_i32(f64::from_bits(lane(s, 64, 1)), rc);
                    u64::from(a) | u64::from(b) << 32
                } else {
                    let s = self.xsrc(e, m.loc, 8, false, start)?;
                    let f = |k| f64_to_i32(f64::from(f32::from_bits(lane(s, 32, k) as u32)), rc);
                    u64::from(f(0)) | u64::from(f(1)) << 32
                };
                self.set_mm(r, v);
            }
            // movq2dq xmm, mm: the high half zero.
            (0xd6, P::S) => {
                let n = self.reg_only(e, m.loc, start)?;
                let v = self.mm(n);
                self.sse.xmm[r] = u128::from(v);
            }
            // movdq2q mm, xmm.
            (0xd6, _) => {
                let n = self.reg_only(e, m.loc, start)?;
                let v = low64(self.sse.xmm[n]);
                self.set_mm(r, v);
            }
            // movd mm, r/m32: the high half zero.
            (0x6e, _) => {
                let v = self.get(e, m.loc, 4)?;
                self.set_mm(r, u64::from(v));
            }
            // movd r/m32, mm.
            (0x7e, _) => {
                let v = self.mm(r) as u32;
                self.put(e, m.loc, 4, v)?;
            }
            (0x6f, _) => {
                let v = self.msrc(e, m.loc)?;
                self.set_mm(r, v);
            }
            // movq mm/m64, mm; movntq m64, mm (memory only).
            (0x7f | 0xe7, _) => {
                let v = self.mm(r);
                match m.loc {
                    Loc::Mem(a) => self.mstore(e, a, v)?,
                    Loc::Reg(n) if op2 == 0x7f => self.set_mm(n, v),
                    Loc::Reg(_) => return Err(self.bad(e, start)),
                }
            }
            // pshufw: the four words of the source by the immediate's pairs.
            (0x70, _) => {
                let s = self.msrc(e, m.loc)?;
                let i = self.f8(e)?;
                let v = (0..4).fold(0u64, |v, k| {
                    v | ((s >> (16 * ((i >> (2 * k)) & 3))) & 0xffff) << (16 * k)
                });
                self.set_mm(r, v);
            }
            // The shifts by an immediate: words, doublewords, quadword (no byte shifts on `mm`).
            (0x71..=0x73, _) => {
                let n = self.reg_only(e, m.loc, start)?;
                let count = u64::from(self.f8(e)?);
                let bits = match op2 {
                    0x71 => 16,
                    0x72 => 32,
                    _ => 64,
                };
                let ok = matches!(m.reg, 2 | 6) || (m.reg == 4 && op2 != 0x73);
                if !ok {
                    return Err(self.bad(e, start));
                }
                let v = u128::from(self.mm(n));
                self.set_mm(n, low64(shift_lanes(v, bits, m.reg, count)));
            }
            // The shifts by the source's quadword.
            (0xd1..=0xd3 | 0xe1 | 0xe2 | 0xf1..=0xf3, _) => {
                let count = self.msrc(e, m.loc)?;
                let bits = match op2 & 3 {
                    1 => 16,
                    2 => 32,
                    _ => 64,
                };
                let kind = match op2 >> 4 {
                    0xd => 2,
                    0xe => 4,
                    _ => 6,
                };
                let v = u128::from(self.mm(r));
                self.set_mm(r, low64(shift_lanes(v, bits, kind, count)));
            }
            // pinsrw mm, r32/m16, imm: word `imm & 3`.
            (0xc4, _) => {
                let v = u64::from(self.get(e, m.loc, 2)? & 0xffff);
                let k = self.f8(e)? & 3;
                let d = self.mm(r);
                self.set_mm(r, (d & !(0xffff << (16 * k))) | v << (16 * k));
            }
            // pextrw r32, mm, imm.
            (0xc5, _) => {
                let n = self.reg_only(e, m.loc, start)?;
                let k = self.f8(e)? & 3;
                self.r[r] = ((self.mm(n) >> (16 * k)) & 0xffff) as u32;
            }
            // pmovmskb r32, mm: the top bit of each byte.
            (0xd7, _) => {
                let n = self.reg_only(e, m.loc, start)?;
                let s = self.mm(n);
                self.r[r] = (0..8).fold(0, |a, i| a | (((s >> (8 * i + 7)) & 1) as u32) << i);
            }
            // maskmovq mm, mm: the bytes whose mask byte has its top bit, to `[edi]`.
            (0xf7, _) => {
                let n = self.reg_only(e, m.loc, start)?;
                let (d, mask) = (self.mm(r), self.mm(n));
                for k in 0..8 {
                    if (mask >> (8 * k + 7)) & 1 != 0 {
                        let a = self.r[EDI].wrapping_add(k);
                        self.wr(e, a, 1, ((d >> (8 * k)) & 0xff) as u32)?;
                    }
                }
            }
            _ => {
                let s = u128::from(self.msrc(e, m.loc)?);
                let d = u128::from(self.mm(r));
                let v = match op2 {
                    // The high-half unpacks: the high doublewords, then as the low-half ones.
                    0x68..=0x6a => int_op(op2 - 8, d >> 32, s >> 32),
                    // The packs: both operands' lanes in one 128-bit source, so the low eight
                    // bytes hold the destination's lanes and then the source's, as on `mm`.
                    0x63 | 0x67 | 0x6b => int_op(op2, d | s << 64, 0),
                    _ => int_op(op2, d, s),
                }
                .ok_or_else(|| self.bad(e, start))?;
                self.set_mm(r, low64(v));
            }
        }
        Ok(())
    }
}
