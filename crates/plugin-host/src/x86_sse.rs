// SPDX-License-Identifier: GPL-3.0-only
//! SSE and SSE2 in the x86 core (#802), written from the Intel manual's instruction semantics:
//! the eight `xmm` registers and `mxcsr`, the scalar and packed single and double arithmetic,
//! compares, conversions, moves, shuffles and logic, the 128-bit integer instructions of SSE2 (the
//! `0x66` forms), `ldmxcsr`/`stmxcsr`, the fences, `prefetch` and `movnti`.
//!
//! Exact as the processor gives them: the NaN rules (a NaN operand passes through quieted, the
//! first source before the second; an invalid operation gives the default NaN `0xffc00000` /
//! `0xfff8000000000000`; `min`/`max` answer the second operand for a NaN or two zeros), the
//! integer indefinite `0x80000000` of a conversion out of range, and `mxcsr`'s rounding control
//! for every conversion. The legacy encodings' rule that a 16-byte memory operand of anything
//! but the unaligned moves is 16-byte aligned is kept: a misaligned one stops the call
//! ([`Stop::Misaligned`]), as the processor's fault would end the plugin.
//!
//! Not modelled: arithmetic under a rounding mode other than to-nearest (it rounds to nearest),
//! the exception flags of `mxcsr` (never set; every exception is masked, as the default word
//! masks them), denormals-are-zero and flush-to-zero. Also built: `rcpps`/`rsqrtps` (the
//! correctly rounded value, inside the processor's error bound), `maskmovdqu`, `fxsave`/`fxrstor`
//! ([`Cpu::fxsave`]) and SSE3 (`haddps`/`haddpd`, `hsubps`/`hsubpd`, `addsubps`/`addsubpd`,
//! `movsldup`/`movshdup`/`movddup`, `lddqu`; `fisttp` is the x87's) and the MMX register forms
//! ([`mmx`]: no `0x66` prefix on an integer opcode). Not built (they stop the call): `clflush`,
//! `monitor`/`mwait` and SSSE3 and later.

use super::*;

/// `mxcsr` after start-up: every exception masked, round to nearest.
pub const MXCSR_DEFAULT: u32 = 0x1f80;

/// The SSE state of one thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sse {
    pub xmm: [u128; 8],
    pub mxcsr: u32,
}

impl Default for Sse {
    fn default() -> Self {
        Sse {
            xmm: [0; 8],
            mxcsr: MXCSR_DEFAULT,
        }
    }
}

/// The default NaNs an invalid operation answers (the "real indefinite").
pub const QNAN32: u32 = 0xffc0_0000;
pub const QNAN64: u64 = 0xfff8_0000_0000_0000;
const INT_INDEFINITE: u32 = 0x8000_0000;

fn nan32(v: u32) -> bool {
    v & 0x7f80_0000 == 0x7f80_0000 && v & 0x007f_ffff != 0
}

fn nan64(v: u64) -> bool {
    v & 0x7ff0_0000_0000_0000 == 0x7ff0_0000_0000_0000 && v & 0x000f_ffff_ffff_ffff != 0
}

fn lane(v: u128, bits: u32, i: u32) -> u64 {
    ((v >> (bits * i)) as u64) & (u64::MAX >> (64 - bits))
}

fn with_lane(v: u128, bits: u32, i: u32, x: u64) -> u128 {
    let m = u128::from(u64::MAX >> (64 - bits)) << (bits * i);
    (v & !m) | ((u128::from(x) << (bits * i)) & m)
}

/// Lane by lane over `n` lanes of `bits`; the lanes above `n` stay as `a` has them.
fn lanes(a: u128, b: u128, bits: u32, n: u32, f: impl Fn(u64, u64) -> u64) -> u128 {
    (0..n).fold(a, |r, i| {
        with_lane(r, bits, i, f(lane(a, bits, i), lane(b, bits, i)))
    })
}

/// The four arithmetic operations and `min`/`max` (`op` the opcode: `0x58` add, `0x59` mul,
/// `0x5c` sub, `0x5d` min, `0x5e` div, `0x5f` max) on two floats' bits.
fn arith32(op: u32, a: u32, b: u32) -> u32 {
    let (x, y) = (f32::from_bits(a), f32::from_bits(b));
    match op {
        0x5d => return if x < y { a } else { b },
        0x5f => return if x > y { a } else { b },
        _ => {}
    }
    if nan32(a) {
        return a | 0x0040_0000;
    }
    if nan32(b) {
        return b | 0x0040_0000;
    }
    let r = match op {
        0x58 => x + y,
        0x59 => x * y,
        0x5c => x - y,
        _ => x / y,
    };
    if r.is_nan() {
        QNAN32
    } else {
        r.to_bits()
    }
}

fn arith64(op: u32, a: u64, b: u64) -> u64 {
    let (x, y) = (f64::from_bits(a), f64::from_bits(b));
    match op {
        0x5d => return if x < y { a } else { b },
        0x5f => return if x > y { a } else { b },
        _ => {}
    }
    if nan64(a) {
        return a | 0x0008_0000_0000_0000;
    }
    if nan64(b) {
        return b | 0x0008_0000_0000_0000;
    }
    let r = match op {
        0x58 => x + y,
        0x59 => x * y,
        0x5c => x - y,
        _ => x / y,
    };
    if r.is_nan() {
        QNAN64
    } else {
        r.to_bits()
    }
}

/// `rcpps`'s and `rsqrtps`'s answers. The processor's are approximations within a relative
/// error of 1.5 * 2^-12, and differ between processors; the correctly rounded value is within
/// that bound, so it is what is given. As the processor does: a denormal operand counts as a
/// zero (an infinity of its sign), a denormal answer is a zero of its sign, a NaN passes through
/// quieted, `rsqrt` of a negative number is the default NaN.
fn recip32(a: u32) -> u32 {
    if nan32(a) {
        return a | 0x0040_0000;
    }
    let sign = a & 0x8000_0000;
    if a & 0x7f80_0000 == 0 {
        return sign | 0x7f80_0000;
    }
    let r = (1.0 / f64::from(f32::from_bits(a))) as f32;
    flush32(r.to_bits())
}

fn rsqrt32(a: u32) -> u32 {
    if nan32(a) {
        return a | 0x0040_0000;
    }
    let sign = a & 0x8000_0000;
    if a & 0x7f80_0000 == 0 {
        return sign | 0x7f80_0000;
    }
    if sign != 0 {
        return QNAN32;
    }
    let r = (1.0 / f64::from(f32::from_bits(a)).sqrt()) as f32;
    flush32(r.to_bits())
}

fn flush32(v: u32) -> u32 {
    if v & 0x7f80_0000 == 0 {
        v & 0x8000_0000
    } else {
        v
    }
}

fn sqrt32(a: u32) -> u32 {
    if nan32(a) {
        return a | 0x0040_0000;
    }
    let r = f32::from_bits(a).sqrt();
    if r.is_nan() {
        QNAN32
    } else {
        r.to_bits()
    }
}

fn sqrt64(a: u64) -> u64 {
    if nan64(a) {
        return a | 0x0008_0000_0000_0000;
    }
    let r = f64::from_bits(a).sqrt();
    if r.is_nan() {
        QNAN64
    } else {
        r.to_bits()
    }
}

/// A float widened exactly; a NaN keeps its sign and payload and is quieted.
pub fn f32_to_f64(a: u32) -> u64 {
    if nan32(a) {
        let sign = u64::from(a >> 31) << 63;
        return sign | 0x7ff8_0000_0000_0000 | (u64::from(a & 0x003f_ffff) << 29);
    }
    f64::from(f32::from_bits(a)).to_bits()
}

/// A double narrowed under the rounding control `rc` (0 nearest, 1 down, 2 up, 3 toward zero);
/// a NaN keeps its sign and the top of its payload and is quieted.
pub fn f64_to_f32(d: u64, rc: u32) -> u32 {
    if nan64(d) {
        let sign = ((d >> 63) as u32) << 31;
        return sign | 0x7fc0_0000 | ((d >> 29) as u32 & 0x003f_ffff);
    }
    let x = f64::from_bits(d);
    let mut f = x as f32;
    let back = f64::from(f);
    if back != x {
        match rc {
            1 if back > x => f = f.next_down(),
            2 if back < x => f = f.next_up(),
            3 if back.abs() > x.abs() => {
                f = if f > 0.0 { f.next_down() } else { f.next_up() };
            }
            _ => {}
        }
    }
    f.to_bits()
}

/// A double to a 32-bit integer, rounded under `rc` (or toward zero, `rc` 3); NaN and out of
/// range answer the integer indefinite.
pub fn f64_to_i32(x: f64, rc: u32) -> u32 {
    if x.is_nan() {
        return INT_INDEFINITE;
    }
    let r = match rc {
        0 => x.round_ties_even(),
        1 => x.floor(),
        2 => x.ceil(),
        _ => x.trunc(),
    };
    if !(-2_147_483_648.0..=2_147_483_647.0).contains(&r) {
        INT_INDEFINITE
    } else {
        r as i32 as u32
    }
}

/// `cmpps` and the rest: predicate 0 eq, 1 lt, 2 le, 3 unord, 4 neq, 5 nlt, 6 nle, 7 ord.
fn compare(pred: u32, x: f64, y: f64) -> bool {
    let un = x.is_nan() || y.is_nan();
    match pred & 7 {
        0 => !un && x == y,
        1 => x < y,
        2 => x <= y,
        3 => un,
        4 => un || x != y,
        5 => un || x >= y,
        6 => un || x > y,
        _ => !un,
    }
}

fn sat_i8(v: i32) -> u64 {
    v.clamp(-128, 127) as i8 as u8 as u64
}

fn sat_u8(v: i32) -> u64 {
    v.clamp(0, 255) as u64
}

fn sat_i16(v: i32) -> u64 {
    v.clamp(-32768, 32767) as i16 as u16 as u64
}

fn sat_u16(v: i32) -> u64 {
    v.clamp(0, 65535) as u64
}

/// The mandatory prefix of an SSE instruction: none, `0x66`, `0xf3`, `0xf2`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum P {
    N,
    D,
    S,
    SD,
}

/// Whether `op2` with prefix `p` is an instruction this file runs.
fn has(op2: u32, p: P) -> bool {
    use P::*;
    match op2 {
        0x10 | 0x11 | 0x51 | 0x58 | 0x59 | 0x5a | 0x5c..=0x5f | 0xc2 => true,
        0x13 | 0x17 | 0x14 | 0x15 | 0x28 | 0x29 | 0x2b | 0x2e | 0x2f | 0x50 => matches!(p, N | D),
        // SSE3's movsldup and movshdup (`0xf3`), movddup (`0xf2`, `0x12`).
        0x12 => true,
        0x16 => p != SD,
        0x52 | 0x53 => matches!(p, N | S),
        // SSE3: haddps/haddpd, hsubps/hsubpd, addsubps/addsubpd, lddqu.
        0x7c | 0x7d | 0xd0 => matches!(p, D | SD),
        0xf0 => p == SD,
        0xf7 => p == D,
        0x54..=0x57 | 0xc6 => matches!(p, N | D),
        0x18 | 0xae | 0xc3 => p == N,
        0x2a | 0x2c | 0x2d => matches!(p, S | SD),
        0x5b => matches!(p, N | D | S),
        0x60..=0x6e | 0x71..=0x76 | 0xc4 | 0xc5 | 0xd1..=0xd5 | 0xd7..=0xe5 | 0xe7..=0xef => p == D,
        0xf1..=0xf6 | 0xf8..=0xfe => p == D,
        0x6f | 0x7f => matches!(p, D | S),
        0x70 => p != N,
        0x7e => matches!(p, D | S),
        0xd6 => p == D,
        0xe6 => p != N,
        _ => false,
    }
}

impl Cpu {
    /// The SSE opcodes after `0x0f`; `None` for one this file does not run. `size` 2 says a
    /// `0x66` prefix came, `rep` an `0xf3` or `0xf2` one.
    pub(super) fn step_sse(
        &mut self,
        e: &mut Engine,
        op2: u32,
        size: u32,
        rep: u8,
        start: u32,
    ) -> Option<R<()>> {
        let p = match rep {
            0xf3 => P::S,
            0xf2 => P::SD,
            _ if size == 2 => P::D,
            _ => P::N,
        };
        if !has(op2, p) {
            return self.step_mmx(e, op2, p, start);
        }
        Some(self.sse(e, op2, p, start))
    }

    fn rc(&self) -> u32 {
        (self.sse.mxcsr >> 13) & 3
    }

    /// An `xmm` operand of `bytes` (4, 8 or 16; a register gives all of it), a 16-byte memory
    /// one checked for alignment when `aligned`.
    fn xsrc(&self, e: &Engine, loc: Loc, bytes: u32, aligned: bool, start: u32) -> R<u128> {
        match loc {
            Loc::Reg(n) => Ok(self.sse.xmm[n]),
            Loc::Mem(a) => {
                if aligned && bytes == 16 && a % 16 != 0 {
                    return Err(Stop::Misaligned {
                        addr: a,
                        eip: start,
                    });
                }
                let mut v = 0u128;
                for i in 0..bytes / 4 {
                    v |= u128::from(self.rd(e, a.wrapping_add(4 * i), 4)?) << (32 * i);
                }
                Ok(v)
            }
        }
    }

    fn xstore(&self, e: &mut Engine, a: u32, bytes: u32, v: u128) -> R<()> {
        for i in 0..bytes / 4 {
            self.wr(e, a.wrapping_add(4 * i), 4, (v >> (32 * i)) as u32)?;
        }
        Ok(())
    }

    fn mem_only(&self, e: &Engine, loc: Loc, start: u32) -> R<u32> {
        match loc {
            Loc::Mem(a) => Ok(a),
            Loc::Reg(_) => Err(self.bad(e, start)),
        }
    }

    fn reg_only(&self, e: &Engine, loc: Loc, start: u32) -> R<usize> {
        match loc {
            Loc::Reg(n) => Ok(n),
            Loc::Mem(_) => Err(self.bad(e, start)),
        }
    }

    fn sse(&mut self, e: &mut Engine, op2: u32, p: P, start: u32) -> R<()> {
        use P::*;
        let m = self.modrm(e)?;
        let r = m.reg;
        let d = self.sse.xmm[r];
        // The source width of the scalar forms and whether a packed one is aligned.
        let scalar = match p {
            S => 4,
            SD => 8,
            _ => 16,
        };
        let double = matches!(p, D | SD);
        match op2 {
            0x10 => {
                let s = self.xsrc(e, m.loc, scalar, false, start)?;
                self.sse.xmm[r] = match (p, m.loc) {
                    (S, Loc::Reg(_)) => with_lane(d, 32, 0, lane(s, 32, 0)),
                    (SD, Loc::Reg(_)) => with_lane(d, 64, 0, lane(s, 64, 0)),
                    _ => s,
                };
            }
            0x11 => match m.loc {
                Loc::Mem(a) => self.xstore(e, a, scalar, d)?,
                Loc::Reg(n) => {
                    let t = self.sse.xmm[n];
                    self.sse.xmm[n] = match p {
                        S => with_lane(t, 32, 0, lane(d, 32, 0)),
                        SD => with_lane(t, 64, 0, lane(d, 64, 0)),
                        _ => d,
                    };
                }
            },
            // movsldup, movshdup: the even or odd floats, each twice.
            0x12 | 0x16 if p == S => {
                let s = self.xsrc(e, m.loc, 16, true, start)?;
                let odd = u32::from(op2 == 0x16);
                self.sse.xmm[r] =
                    (0..4).fold(0, |v, k| with_lane(v, 32, k, lane(s, 32, (k & !1) + odd)));
            }
            // movddup: the low double twice (a memory operand of 8 bytes).
            0x12 if p == SD => {
                let low = lane(self.xsrc(e, m.loc, 8, false, start)?, 64, 0);
                self.sse.xmm[r] = u128::from(low) | (u128::from(low) << 64);
            }
            // lddqu: an unaligned 16-byte load.
            0xf0 => {
                let a = self.mem_only(e, m.loc, start)?;
                self.sse.xmm[r] = self.xsrc(e, Loc::Mem(a), 16, false, start)?;
            }
            // haddps/haddpd (`0x7c`), hsubps/hsubpd (`0x7d`): the pairs of each operand.
            0x7c | 0x7d => {
                let s = self.xsrc(e, m.loc, 16, true, start)?;
                let op = if op2 == 0x7c { 0x58 } else { 0x5c };
                // `0x66`: the doubles; `0xf2`: the floats.
                self.sse.xmm[r] = if p == D {
                    u128::from(arith64(op, lane(d, 64, 0), lane(d, 64, 1)))
                        | u128::from(arith64(op, lane(s, 64, 0), lane(s, 64, 1))) << 64
                } else {
                    let pair = |v: u128, k: u32| {
                        u64::from(arith32(
                            op,
                            lane(v, 32, 2 * k) as u32,
                            lane(v, 32, 2 * k + 1) as u32,
                        ))
                    };
                    (0..4).fold(0, |v, k| {
                        with_lane(v, 32, k, pair(if k < 2 { d } else { s }, k & 1))
                    })
                };
            }
            // addsubps/addsubpd: the even lanes subtract, the odd ones add.
            0xd0 => {
                let s = self.xsrc(e, m.loc, 16, true, start)?;
                let double = p == D;
                let (bits, n) = if double { (64, 2) } else { (32, 4) };
                self.sse.xmm[r] = (0..n).fold(d, |v, k| {
                    let op = if k % 2 == 0 { 0x5c } else { 0x58 };
                    let (a, b) = (lane(d, bits, k), lane(s, bits, k));
                    let x = if double {
                        arith64(op, a, b)
                    } else {
                        u64::from(arith32(op, a as u32, b as u32))
                    };
                    with_lane(v, bits, k, x)
                });
            }
            // rsqrtps/rsqrtss (`0x52`), rcpps/rcpss (`0x53`).
            0x52 | 0x53 => {
                let s = self.xsrc(e, m.loc, scalar, true, start)?;
                let n = if p == S { 1 } else { 4 };
                let f = if op2 == 0x53 { recip32 } else { rsqrt32 };
                self.sse.xmm[r] = lanes(d, s, 32, n, |_, b| u64::from(f(b as u32)));
            }
            // maskmovdqu: the bytes of `xmm` whose mask byte has its top bit, to `[edi]`.
            0xf7 => {
                let n = self.reg_only(e, m.loc, start)?;
                let mask = self.sse.xmm[n];
                for k in 0..16 {
                    if (mask >> (8 * k + 7)) & 1 != 0 {
                        let a = self.r[EDI].wrapping_add(k);
                        self.wr(e, a, 1, ((d >> (8 * k)) & 0xff) as u32)?;
                    }
                }
            }
            // movlps/movlpd load, movhlps; movhps/movhpd load, movlhps.
            0x12 | 0x16 => {
                let hi = op2 == 0x16;
                let v = match m.loc {
                    Loc::Reg(n) if p == N => lane(self.sse.xmm[n], 64, u32::from(!hi)),
                    Loc::Reg(_) => return Err(self.bad(e, start)),
                    Loc::Mem(_) => lane(self.xsrc(e, m.loc, 8, false, start)?, 64, 0),
                };
                self.sse.xmm[r] = with_lane(d, 64, u32::from(hi), v);
            }
            0x13 | 0x17 => {
                let a = self.mem_only(e, m.loc, start)?;
                let v = lane(d, 64, u32::from(op2 == 0x17));
                self.xstore(e, a, 8, u128::from(v))?;
            }
            0x14 | 0x15 => {
                let s = self.xsrc(e, m.loc, 16, true, start)?;
                let h = u32::from(op2 == 0x15);
                self.sse.xmm[r] = if double {
                    u128::from(lane(d, 64, h)) | (u128::from(lane(s, 64, h)) << 64)
                } else {
                    let (a0, a1) = (lane(d, 32, 2 * h), lane(d, 32, 2 * h + 1));
                    let (b0, b1) = (lane(s, 32, 2 * h), lane(s, 32, 2 * h + 1));
                    u128::from(a0)
                        | u128::from(b0) << 32
                        | u128::from(a1) << 64
                        | u128::from(b1) << 96
                };
            }
            // prefetch: a hint; the operand is not read.
            0x18 => {
                self.mem_only(e, m.loc, start)?;
            }
            0x28 => self.sse.xmm[r] = self.xsrc(e, m.loc, 16, true, start)?,
            0x29 | 0x2b => match m.loc {
                Loc::Mem(a) => {
                    if a % 16 != 0 {
                        return Err(Stop::Misaligned {
                            addr: a,
                            eip: start,
                        });
                    }
                    self.xstore(e, a, 16, d)?;
                }
                Loc::Reg(n) if op2 == 0x29 => self.sse.xmm[n] = d,
                Loc::Reg(_) => return Err(self.bad(e, start)),
            },
            // cvtsi2ss, cvtsi2sd: a general register or a doubleword.
            0x2a => {
                let v = self.get(e, m.loc, 4)? as i32;
                let x = f64::from(v);
                self.sse.xmm[r] = if double {
                    with_lane(d, 64, 0, x.to_bits())
                } else {
                    with_lane(d, 32, 0, u64::from(f64_to_f32(x.to_bits(), self.rc())))
                };
            }
            // cvttss2si, cvtss2si, cvttsd2si, cvtsd2si: into a general register.
            0x2c | 0x2d => {
                let s = self.xsrc(e, m.loc, scalar, false, start)?;
                let x = if double {
                    f64::from_bits(lane(s, 64, 0))
                } else {
                    f64::from(f32::from_bits(lane(s, 32, 0) as u32))
                };
                let rc = if op2 == 0x2c { 3 } else { self.rc() };
                self.r[r] = f64_to_i32(x, rc);
            }
            // ucomiss, comiss, ucomisd, comisd: ZF, PF, CF as the comparison; OF, SF cleared.
            0x2e | 0x2f => {
                let s = self.xsrc(e, m.loc, if double { 8 } else { 4 }, false, start)?;
                let (x, y) = if double {
                    (
                        f64::from_bits(lane(d, 64, 0)),
                        f64::from_bits(lane(s, 64, 0)),
                    )
                } else {
                    (
                        f64::from(f32::from_bits(lane(d, 32, 0) as u32)),
                        f64::from(f32::from_bits(lane(s, 32, 0) as u32)),
                    )
                };
                let un = x.is_nan() || y.is_nan();
                self.zf = un || x == y;
                self.pf = un;
                self.cf = un || x < y;
                self.of = false;
                self.sf = false;
            }
            0x50 => {
                let n = self.reg_only(e, m.loc, start)?;
                let s = self.sse.xmm[n];
                self.r[r] = if double {
                    ((s >> 63) & 1) as u32 | (((s >> 127) & 1) as u32) << 1
                } else {
                    (0..4).fold(0, |a, i| a | (((s >> (32 * i + 31)) & 1) as u32) << i)
                };
            }
            0x51 => {
                let s = self.xsrc(e, m.loc, scalar, p == N || p == D, start)?;
                let n = if matches!(p, S | SD) {
                    1
                } else {
                    4 >> u32::from(double)
                };
                self.sse.xmm[r] = if double {
                    lanes(d, s, 64, n, |_, b| sqrt64(b))
                } else {
                    lanes(d, s, 32, n, |_, b| u64::from(sqrt32(b as u32)))
                };
            }
            0x54..=0x57 => {
                let s = self.xsrc(e, m.loc, 16, true, start)?;
                self.sse.xmm[r] = match op2 {
                    0x54 => d & s,
                    0x55 => !d & s,
                    0x56 => d | s,
                    _ => d ^ s,
                };
            }
            0x58 | 0x59 | 0x5c..=0x5f => {
                let s = self.xsrc(e, m.loc, scalar, true, start)?;
                let n = if matches!(p, S | SD) {
                    1
                } else {
                    4 >> u32::from(double)
                };
                self.sse.xmm[r] = if double {
                    lanes(d, s, 64, n, |a, b| arith64(op2, a, b))
                } else {
                    lanes(d, s, 32, n, |a, b| {
                        u64::from(arith32(op2, a as u32, b as u32))
                    })
                };
            }
            0x5a => {
                let rc = self.rc();
                self.sse.xmm[r] = match p {
                    // cvtps2pd: two floats (a quadword) widened.
                    N => {
                        let s = self.xsrc(e, m.loc, 8, false, start)?;
                        u128::from(f32_to_f64(lane(s, 32, 0) as u32))
                            | u128::from(f32_to_f64(lane(s, 32, 1) as u32)) << 64
                    }
                    // cvtpd2ps: two doubles narrowed into the low half, the high half zero.
                    D => {
                        let s = self.xsrc(e, m.loc, 16, true, start)?;
                        u128::from(f64_to_f32(lane(s, 64, 0), rc))
                            | u128::from(f64_to_f32(lane(s, 64, 1), rc)) << 32
                    }
                    S => {
                        let s = self.xsrc(e, m.loc, 4, false, start)?;
                        with_lane(d, 64, 0, f32_to_f64(lane(s, 32, 0) as u32))
                    }
                    SD => {
                        let s = self.xsrc(e, m.loc, 8, false, start)?;
                        with_lane(d, 32, 0, u64::from(f64_to_f32(lane(s, 64, 0), rc)))
                    }
                };
            }
            // cvtdq2ps; cvtps2dq; cvttps2dq.
            0x5b => {
                let s = self.xsrc(e, m.loc, 16, true, start)?;
                let rc = if p == S { 3 } else { self.rc() };
                self.sse.xmm[r] = lanes(s, s, 32, 4, |a, _| {
                    if p == N {
                        u64::from(f64_to_f32(f64::from(a as u32 as i32).to_bits(), rc))
                    } else {
                        u64::from(f64_to_i32(f64::from(f32::from_bits(a as u32)), rc))
                    }
                });
            }
            0xc2 => {
                let s = self.xsrc(e, m.loc, scalar, true, start)?;
                let pred = self.f8(e)?;
                let n = if matches!(p, S | SD) {
                    1
                } else {
                    4 >> u32::from(double)
                };
                self.sse.xmm[r] = if double {
                    lanes(d, s, 64, n, |a, b| {
                        let t = compare(pred, f64::from_bits(a), f64::from_bits(b));
                        if t {
                            u64::MAX
                        } else {
                            0
                        }
                    })
                } else {
                    lanes(d, s, 32, n, |a, b| {
                        let x = f64::from(f32::from_bits(a as u32));
                        let y = f64::from(f32::from_bits(b as u32));
                        if compare(pred, x, y) {
                            0xffff_ffff
                        } else {
                            0
                        }
                    })
                };
            }
            0xc6 => {
                let s = self.xsrc(e, m.loc, 16, true, start)?;
                let i = self.f8(e)?;
                self.sse.xmm[r] = if double {
                    u128::from(lane(d, 64, i & 1)) | u128::from(lane(s, 64, (i >> 1) & 1)) << 64
                } else {
                    u128::from(lane(d, 32, i & 3))
                        | u128::from(lane(d, 32, (i >> 2) & 3)) << 32
                        | u128::from(lane(s, 32, (i >> 4) & 3)) << 64
                        | u128::from(lane(s, 32, (i >> 6) & 3)) << 96
                };
            }
            0xae => match (m.loc, m.reg) {
                (Loc::Mem(a), 0) => self.fxsave(e, a, start)?,
                (Loc::Mem(a), 1) => self.fxrstor(e, a, start)?,
                (Loc::Mem(a), 2) => self.sse.mxcsr = self.rd(e, a, 4)? & 0xffff,
                (Loc::Mem(a), 3) => self.wr(e, a, 4, self.sse.mxcsr)?,
                // lfence, mfence, sfence: one instruction runs whole before any other code.
                (Loc::Reg(_), 5..=7) => {}
                _ => return Err(self.bad(e, start)),
            },
            0xc3 => {
                let a = self.mem_only(e, m.loc, start)?;
                self.wr(e, a, 4, self.r[r])?;
            }
            0xe6 => {
                let rc = self.rc();
                self.sse.xmm[r] = if p == S {
                    // cvtdq2pd: two doublewords (a quadword) exactly.
                    let s = self.xsrc(e, m.loc, 8, false, start)?;
                    u128::from(f64::from(lane(s, 32, 0) as u32 as i32).to_bits())
                        | u128::from(f64::from(lane(s, 32, 1) as u32 as i32).to_bits()) << 64
                } else {
                    // cvttpd2dq (`0x66`), cvtpd2dq (`0xf2`): the high half zero.
                    let s = self.xsrc(e, m.loc, 16, true, start)?;
                    let rc = if p == D { 3 } else { rc };
                    u128::from(f64_to_i32(f64::from_bits(lane(s, 64, 0)), rc))
                        | u128::from(f64_to_i32(f64::from_bits(lane(s, 64, 1)), rc)) << 32
                };
            }
            _ => return self.sse_int(e, op2, p, m, start),
        }
        Ok(())
    }

    /// The 128-bit integer instructions of SSE2 (`0x66` forms) and the integer moves.
    fn sse_int(&mut self, e: &mut Engine, op2: u32, p: P, m: Modrm, start: u32) -> R<()> {
        let r = m.reg;
        let d = self.sse.xmm[r];
        match op2 {
            0x6e => {
                let v = self.get(e, m.loc, 4)?;
                self.sse.xmm[r] = u128::from(v);
            }
            0x7e if p == P::D => {
                let v = d as u32;
                self.put(e, m.loc, 4, v)?;
            }
            // movq xmm, xmm/m64: the high half zero.
            0x7e => {
                let s = self.xsrc(e, m.loc, 8, false, start)?;
                self.sse.xmm[r] = u128::from(lane(s, 64, 0));
            }
            0xd6 => match m.loc {
                Loc::Mem(a) => self.xstore(e, a, 8, d)?,
                Loc::Reg(n) => self.sse.xmm[n] = u128::from(lane(d, 64, 0)),
            },
            0x6f => {
                self.sse.xmm[r] = self.xsrc(e, m.loc, 16, p == P::D, start)?;
            }
            0x7f | 0xe7 => match m.loc {
                Loc::Mem(a) => {
                    if p == P::D && a % 16 != 0 {
                        return Err(Stop::Misaligned {
                            addr: a,
                            eip: start,
                        });
                    }
                    self.xstore(e, a, 16, d)?;
                }
                Loc::Reg(n) if op2 == 0x7f => self.sse.xmm[n] = d,
                Loc::Reg(_) => return Err(self.bad(e, start)),
            },
            0x70 => {
                let s = self.xsrc(e, m.loc, 16, true, start)?;
                let i = self.f8(e)?;
                self.sse.xmm[r] = match p {
                    P::D => (0..4).fold(0, |v, k| {
                        with_lane(v, 32, k, lane(s, 32, (i >> (2 * k)) & 3))
                    }),
                    // pshuflw: the low four words; pshufhw: the high four.
                    _ => {
                        let base = if p == P::SD { 0 } else { 4 };
                        (0..4).fold(s, |v, k| {
                            with_lane(v, 16, base + k, lane(s, 16, base + ((i >> (2 * k)) & 3)))
                        })
                    }
                };
            }
            0x71..=0x73 => {
                let n = self.reg_only(e, m.loc, start)?;
                let count = u64::from(self.f8(e)?);
                let v = self.sse.xmm[n];
                let bits = match op2 {
                    0x71 => 16,
                    0x72 => 32,
                    _ => 64,
                };
                self.sse.xmm[n] = match (op2, m.reg) {
                    (0x73, 3) => {
                        if count > 15 {
                            0
                        } else {
                            v >> (8 * count)
                        }
                    }
                    (0x73, 7) => {
                        if count > 15 {
                            0
                        } else {
                            v << (8 * count)
                        }
                    }
                    (_, 2 | 4 | 6) if !(op2 == 0x73 && m.reg == 4) => {
                        shift_lanes(v, bits, m.reg, count)
                    }
                    _ => return Err(self.bad(e, start)),
                };
            }
            // Shifts by the low quadword of an operand.
            0xd1..=0xd3 | 0xe1 | 0xe2 | 0xf1..=0xf3 => {
                let s = self.xsrc(e, m.loc, 16, true, start)?;
                let count = lane(s, 64, 0);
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
                self.sse.xmm[r] = shift_lanes(d, bits, kind, count);
            }
            0xc4 => {
                let v = self.get(e, m.loc, 2)?;
                let i = self.f8(e)?;
                self.sse.xmm[r] = with_lane(d, 16, i & 7, u64::from(v & 0xffff));
            }
            0xc5 => {
                let n = self.reg_only(e, m.loc, start)?;
                let i = self.f8(e)?;
                self.r[r] = lane(self.sse.xmm[n], 16, i & 7) as u32;
            }
            0xd7 => {
                let n = self.reg_only(e, m.loc, start)?;
                let s = self.sse.xmm[n];
                self.r[r] = (0..16).fold(0, |a, i| a | (((s >> (8 * i + 7)) & 1) as u32) << i);
            }
            _ => {
                let s = self.xsrc(e, m.loc, 16, true, start)?;
                self.sse.xmm[r] = int_op(op2, d, s).ok_or_else(|| self.bad(e, start))?;
            }
        }
        Ok(())
    }
}

/// `kind` 2 logical right, 4 arithmetic right, 6 left; a count past the lane's width empties
/// it (or fills it with the sign).
fn shift_lanes(v: u128, bits: u32, kind: usize, count: u64) -> u128 {
    let n = 128 / bits;
    lanes(v, v, bits, n, |a, _| {
        let w = u64::from(bits);
        match kind {
            2 => {
                if count >= w {
                    0
                } else {
                    a >> count
                }
            }
            6 => {
                if count >= w {
                    0
                } else {
                    (a << count) & (u64::MAX >> (64 - bits))
                }
            }
            _ => {
                let s = ((a << (64 - bits)) as i64) >> (64 - bits);
                let r = s >> count.min(w - 1);
                (r as u64) & (u64::MAX >> (64 - bits))
            }
        }
    })
}

/// The lane-wise integer instructions of SSE2.
fn int_op(op2: u32, d: u128, s: u128) -> Option<u128> {
    let i8_ = |v: u64| v as u8 as i8 as i32;
    let i16_ = |v: u64| v as u16 as i16 as i32;
    let r = match op2 {
        // punpckl/h: bytes, words, doublewords, quadwords interleaved.
        0x60..=0x62 | 0x68..=0x6a | 0x6c | 0x6d => {
            let bits = match op2 {
                0x60 | 0x68 => 8,
                0x61 | 0x69 => 16,
                0x62 | 0x6a => 32,
                _ => 64,
            };
            let half = 64 / bits;
            let base = if matches!(op2, 0x68..=0x6a | 0x6d) {
                half
            } else {
                0
            };
            (0..half).fold(0u128, |v, k| {
                let v = with_lane(v, bits, 2 * k, lane(d, bits, base + k));
                with_lane(v, bits, 2 * k + 1, lane(s, bits, base + k))
            })
        }
        0x63 | 0x67 | 0x6b => {
            // packsswb, packuswb (words to bytes), packssdw (doublewords to words).
            let (from, to) = if op2 == 0x6b { (32, 16) } else { (16, 8) };
            let n = 128 / from;
            let mut v = 0u128;
            for (k, src) in [d, s].iter().enumerate() {
                for j in 0..n {
                    let x = lane(*src, from, j);
                    let out = match op2 {
                        0x63 => sat_i8(i16_(x)),
                        0x67 => sat_u8(i16_(x)),
                        _ => sat_i16(x as u32 as i32),
                    };
                    v = with_lane(v, to, k as u32 * n + j, out);
                }
            }
            v
        }
        0x64..=0x66 | 0x74..=0x76 => {
            let bits = 8 << (op2 & 3);
            let n = 128 / bits;
            let sh = 64 - bits;
            lanes(d, s, bits, n, |a, b| {
                let t = if op2 >= 0x74 {
                    a == b
                } else {
                    ((a << sh) as i64 >> sh) > ((b << sh) as i64 >> sh)
                };
                if t {
                    u64::MAX >> sh
                } else {
                    0
                }
            })
        }
        0xd4 => lanes(d, s, 64, 2, |a, b| a.wrapping_add(b)),
        0xfb => lanes(d, s, 64, 2, |a, b| a.wrapping_sub(b)),
        0xfc => lanes(d, s, 8, 16, |a, b| a.wrapping_add(b) & 0xff),
        0xfd => lanes(d, s, 16, 8, |a, b| a.wrapping_add(b) & 0xffff),
        0xfe => lanes(d, s, 32, 4, |a, b| a.wrapping_add(b) & 0xffff_ffff),
        0xf8 => lanes(d, s, 8, 16, |a, b| a.wrapping_sub(b) & 0xff),
        0xf9 => lanes(d, s, 16, 8, |a, b| a.wrapping_sub(b) & 0xffff),
        0xfa => lanes(d, s, 32, 4, |a, b| a.wrapping_sub(b) & 0xffff_ffff),
        0xec => lanes(d, s, 8, 16, |a, b| sat_i8(i8_(a) + i8_(b))),
        0xed => lanes(d, s, 16, 8, |a, b| sat_i16(i16_(a) + i16_(b))),
        0xe8 => lanes(d, s, 8, 16, |a, b| sat_i8(i8_(a) - i8_(b))),
        0xe9 => lanes(d, s, 16, 8, |a, b| sat_i16(i16_(a) - i16_(b))),
        0xdc => lanes(d, s, 8, 16, |a, b| sat_u8(a as i32 + b as i32)),
        0xdd => lanes(d, s, 16, 8, |a, b| sat_u16(a as i32 + b as i32)),
        0xd8 => lanes(d, s, 8, 16, |a, b| sat_u8(a as i32 - b as i32)),
        0xd9 => lanes(d, s, 16, 8, |a, b| sat_u16(a as i32 - b as i32)),
        0xda => lanes(d, s, 8, 16, |a, b| a.min(b)),
        0xde => lanes(d, s, 8, 16, |a, b| a.max(b)),
        0xea => lanes(d, s, 16, 8, |a, b| i16_(a).min(i16_(b)) as u16 as u64),
        0xee => lanes(d, s, 16, 8, |a, b| i16_(a).max(i16_(b)) as u16 as u64),
        0xe0 => lanes(d, s, 8, 16, |a, b| (a + b + 1) >> 1),
        0xe3 => lanes(d, s, 16, 8, |a, b| (a + b + 1) >> 1),
        0xd5 => lanes(d, s, 16, 8, |a, b| (a * b) & 0xffff),
        0xe5 => lanes(d, s, 16, 8, |a, b| {
            ((i16_(a) * i16_(b)) >> 16) as u16 as u64
        }),
        0xe4 => lanes(d, s, 16, 8, |a, b| (a * b) >> 16),
        0xf4 => lanes(d, s, 64, 2, |a, b| (a & 0xffff_ffff) * (b & 0xffff_ffff)),
        0xf5 => lanes(d, s, 32, 4, |a, b| {
            let lo = i16_(a & 0xffff) * i16_(b & 0xffff);
            let hi = i16_(a >> 16) * i16_(b >> 16);
            u64::from(lo.wrapping_add(hi) as u32)
        }),
        0xf6 => lanes(d, s, 64, 2, |a, b| {
            (0..8)
                .map(|k| ((a >> (8 * k)) & 0xff).abs_diff((b >> (8 * k)) & 0xff))
                .sum()
        }),
        0xdb => d & s,
        0xdf => !d & s,
        0xeb => d | s,
        0xef => d ^ s,
        _ => return None,
    };
    Some(r)
}

#[path = "x86_mmx.rs"]
mod mmx;

#[cfg(test)]
#[path = "x86_mmx_tests.rs"]
mod mmx_tests;

#[cfg(test)]
#[path = "x86_sse_tests.rs"]
mod tests;
