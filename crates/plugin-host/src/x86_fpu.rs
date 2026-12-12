// SPDX-License-Identifier: GPL-3.0-only
//! The x87 instructions of the x86 core (`0xd8` to `0xdf`, and `fwait`), on engine-core's x87
//! model ([`engine_core::x87`]): its 80-bit registers ([`X87Ext`]) and the helpers that give
//! each instruction's result as the FPU does, under the running thread's control word (plugin
//! code runs on the game's thread and shares its FPU, so `fldcw` sets the game's word, as on the
//! machine). Written from the Intel manual's instruction semantics.
//!
//! Kept here: the eight registers, the top of the stack, which registers are empty, and the
//! condition codes C0 to C3. Stack faults are masked as the control word the game runs with
//! masks them: a load into a full register and a read of an empty one give the real indefinite.
//! `fxtract`, and the packed decimal load and store `fbld` and `fbstp`, are built here too.

use super::*;
use engine_core::units::crt::{set_x87_control_word, x87_control_word};
use engine_core::x87::{
    x87_fabs, x87_fadd, x87_fchs, x87_fcom, x87_fdiv, x87_fld_constant, x87_fmul, x87_fsqrt,
    x87_fsub, x87_fxam, X87Constant, X87_STATUS_C0, X87_STATUS_C3,
};

const C1: u16 = 0x0200;
const CC: u16 = X87_STATUS_C0 | C1 | X87_STATUS_C2 | X87_STATUS_C3;

/// The real indefinite: a negative quiet NaN with only the top fraction bit.
const INDEFINITE: X87Ext = X87Ext([0, 0, 0, 0, 0, 0, 0, 0xc0, 0xff, 0xff]);

/// The x87 state the core keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fpu {
    /// The registers by physical number; ST(i) is `regs[(top + i) & 7]`.
    pub regs: [X87Ext; 8],
    pub top: u8,
    /// A set bit: that physical register is empty.
    pub empty: u8,
    /// The status word's condition codes (C0, C1, C2, C3 at their bits).
    pub cc: u16,
}

impl Default for Fpu {
    fn default() -> Self {
        Fpu {
            regs: [X87Ext([0; 10]); 8],
            top: 0,
            empty: 0xff,
            cc: 0,
        }
    }
}

/// An exact 80-bit value of an integer (`fild`).
pub(crate) fn from_int(v: i64) -> X87Ext {
    if v == 0 {
        return X87Ext::from_parts(0, 0);
    }
    let sign = if v < 0 { 0x8000 } else { 0 };
    let mag = v.unsigned_abs();
    let lz = mag.leading_zeros();
    X87Ext::from_parts(sign | (16383 + 63 - lz) as u16, mag << lz)
}

impl Fpu {
    fn phys(&self, i: u32) -> usize {
        (u32::from(self.top) + i) as usize & 7
    }

    pub fn st(&self, i: u32) -> X87Ext {
        let p = self.phys(i);
        if self.empty & (1 << p) != 0 {
            INDEFINITE
        } else {
            self.regs[p]
        }
    }

    fn set_st(&mut self, i: u32, v: X87Ext) {
        let p = self.phys(i);
        self.regs[p] = v;
        self.empty &= !(1 << p);
    }

    pub fn push(&mut self, v: X87Ext) {
        self.top = self.top.wrapping_sub(1) & 7;
        let p = self.phys(0);
        // A full register: the masked stack overflow loads the indefinite.
        let v = if self.empty & (1 << p) == 0 {
            INDEFINITE
        } else {
            v
        };
        self.set_st(0, v);
    }

    pub fn pop(&mut self) {
        let p = self.phys(0);
        self.empty |= 1 << p;
        self.top = (self.top + 1) & 7;
    }

    /// The tag word as `fnstenv` stores it: two bits per physical register, 11 empty, 01 zero,
    /// 10 special (NaN, infinity, denormal), 00 valid.
    fn tag_word(&self) -> u16 {
        let mut t = 0u16;
        for p in 0..8 {
            let tag = if self.empty & (1 << p) != 0 {
                3
            } else {
                let r = self.regs[p];
                let exp = r.sign_exponent() & 0x7fff;
                match (exp, r.significand()) {
                    (0, 0) => 1,
                    (0, _) | (0x7fff, _) => 2,
                    (_, s) if s >> 63 == 0 => 2,
                    _ => 0,
                }
            };
            t |= tag << (2 * p);
        }
        t
    }

    fn status_word(&self) -> u16 {
        (self.cc & CC) | (u16::from(self.top) << 11) | x87_status_word()
    }
}

/// The arithmetic of the `0xd8`/`0xdc` groups: `op` 0 add, 1 mul, 4 sub, 5 subr, 6 div, 7 divr;
/// `a` the destination, `b` the other operand.
fn arith(op: u32, a: X87Ext, b: X87Ext) -> X87Ext {
    match op {
        0 => x87_fadd(a, b),
        1 => x87_fmul(a, b),
        4 => x87_fsub(a, b),
        5 => x87_fsub(b, a),
        6 => x87_fdiv(a, b),
        _ => x87_fdiv(b, a),
    }
}

impl Cpu {
    /// `fcomi`'s flags from a comparison's condition codes: ZF from C3, PF from C2, CF from C0;
    /// OF, SF (and AF) cleared.
    fn flags_from_compare(&mut self, cc: u16) {
        self.zf = cc & X87_STATUS_C3 != 0;
        self.pf = cc & X87_STATUS_C2 != 0;
        self.cf = cc & X87_STATUS_C0 != 0;
        self.of = false;
        self.sf = false;
    }

    fn compare(&mut self, a: X87Ext, b: X87Ext) {
        self.fpu.cc = (self.fpu.cc & !CC) | x87_fcom(a, b);
    }

    fn mem_of(&self, e: &Engine, start: u32, loc: Loc) -> R<u32> {
        match loc {
            Loc::Mem(a) => Ok(a),
            Loc::Reg(_) => Err(self.bad(e, start)),
        }
    }

    fn rd64(&self, e: &Engine, a: u32) -> R<u64> {
        let lo = self.rd(e, a, 4)?;
        let hi = self.rd(e, a.wrapping_add(4), 4)?;
        Ok(u64::from(lo) | (u64::from(hi) << 32))
    }

    fn wr64(&self, e: &mut Engine, a: u32, v: u64) -> R<()> {
        self.wr(e, a, 4, v as u32)?;
        self.wr(e, a.wrapping_add(4), 4, (v >> 32) as u32)
    }

    fn rd80(&self, e: &Engine, a: u32) -> R<X87Ext> {
        let mut b = [0u8; 10];
        for (i, byte) in b.iter_mut().enumerate() {
            *byte = self.rd(e, a.wrapping_add(i as u32), 1)? as u8;
        }
        Ok(X87Ext(b))
    }

    fn wr80(&self, e: &mut Engine, a: u32, v: X87Ext) -> R<()> {
        for (i, byte) in v.0.iter().enumerate() {
            self.wr(e, a.wrapping_add(i as u32), 1, u32::from(*byte))?;
        }
        Ok(())
    }

    /// `fist`/`fistp`/`fisttp` of `bytes` (2, 4 or 8): rounded with the control word, or
    /// toward zero (`chop`); the integer indefinite (the lowest value) when out of range.
    fn store_int(&self, e: &mut Engine, a: u32, bytes: u32, chop: bool) -> R<()> {
        let x = self.fpu.st(0);
        let v = if chop {
            x87_fistp64_chop(x)
        } else {
            x87_fistp64(x)
        };
        match bytes {
            2 => {
                let v = i16::try_from(v).unwrap_or(i16::MIN);
                self.wr(e, a, 2, v as u16 as u32)
            }
            4 => {
                let v = i32::try_from(v).unwrap_or(i32::MIN);
                self.wr(e, a, 4, v as u32)
            }
            _ => self.wr64(e, a, v as u64),
        }
    }

    /// `fnstenv` (28 bytes, the 32-bit protected-mode layout): control, status and tag words,
    /// the instruction and operand pointers (0 here).
    fn store_env(&self, e: &mut Engine, a: u32) -> R<()> {
        let words = [
            u32::from(x87_control_word(e)) | 0xffff_0000,
            u32::from(self.fpu.status_word()) | 0xffff_0000,
            u32::from(self.fpu.tag_word()) | 0xffff_0000,
            0,
            0,
            0,
            0,
        ];
        for (i, w) in words.iter().enumerate() {
            self.wr(e, a + 4 * i as u32, 4, *w)?;
        }
        Ok(())
    }

    fn load_env(&mut self, e: &mut Engine, a: u32) -> R<()> {
        let cw = self.rd(e, a, 2)? as u16;
        let sw = self.rd(e, a + 4, 2)? as u16;
        let tw = self.rd(e, a + 8, 2)? as u16;
        set_x87_control_word(e, cw);
        self.fpu.cc = sw & CC;
        self.fpu.top = ((sw >> 11) & 7) as u8;
        x87_set_precision_flag(sw & engine_core::x87::X87_STATUS_PE != 0);
        self.fpu.empty = (0..8).fold(0, |m, p| {
            if (tw >> (2 * p)) & 3 == 3 {
                m | (1 << p)
            } else {
                m
            }
        });
        Ok(())
    }

    /// `fxsave` (512 bytes, 16-byte aligned; the 32-bit layout): the control, status and
    /// abridged tag words (one bit a physical register, set when it holds a value), the
    /// instruction and operand pointers (0 here), `mxcsr` and its mask, ST(0) to ST(7) (16 bytes
    /// each, 10 used), then `xmm0` to `xmm7`. The reserved bytes past them are not written.
    pub(super) fn fxsave(&self, e: &mut Engine, a: u32, start: u32) -> R<()> {
        if a % 16 != 0 {
            return Err(Stop::Misaligned {
                addr: a,
                eip: start,
            });
        }
        let cw = u32::from(x87_control_word(e));
        let sw = u32::from(self.fpu.status_word());
        let ftw = u32::from(!self.fpu.empty);
        self.wr(e, a, 4, cw | sw << 16)?;
        self.wr(e, a + 4, 4, ftw)?;
        for off in [8, 12, 16, 20] {
            self.wr(e, a + off, 4, 0)?;
        }
        self.wr(e, a + 24, 4, self.sse.mxcsr)?;
        self.wr(e, a + 28, 4, 0xffff)?;
        for i in 0..8 {
            let at = a + 32 + 16 * i;
            let v = self.fpu.regs[((u32::from(self.fpu.top) + i) & 7) as usize];
            for (k, b) in v.0.iter().enumerate() {
                self.wr(e, at + k as u32, 1, u32::from(*b))?;
            }
            for k in 10..16 {
                self.wr(e, at + k, 1, 0)?;
            }
        }
        for (i, x) in self.sse.xmm.iter().enumerate() {
            let at = a + 160 + 16 * i as u32;
            for k in 0..4 {
                self.wr(e, at + 4 * k, 4, (x >> (32 * k)) as u32)?;
            }
        }
        Ok(())
    }

    /// `fxrstor`: the state [`Cpu::fxsave`] wrote, back.
    pub(super) fn fxrstor(&mut self, e: &mut Engine, a: u32, start: u32) -> R<()> {
        if a % 16 != 0 {
            return Err(Stop::Misaligned {
                addr: a,
                eip: start,
            });
        }
        let cw = self.rd(e, a, 2)? as u16;
        let sw = self.rd(e, a + 2, 2)? as u16;
        let ftw = self.rd(e, a + 4, 1)? as u8;
        let mxcsr = self.rd(e, a + 24, 4)? & 0xffff;
        let mut regs = self.fpu.regs;
        let top = ((sw >> 11) & 7) as u32;
        for i in 0..8 {
            let at = a + 32 + 16 * i;
            let mut v = [0u8; 10];
            for (k, b) in v.iter_mut().enumerate() {
                *b = self.rd(e, at + k as u32, 1)? as u8;
            }
            regs[((top + i) & 7) as usize] = X87Ext(v);
        }
        let mut xmm = [0u128; 8];
        for (i, x) in xmm.iter_mut().enumerate() {
            let at = a + 160 + 16 * i as u32;
            for k in 0..4 {
                *x |= u128::from(self.rd(e, at + 4 * k, 4)?) << (32 * k);
            }
        }
        set_x87_control_word(e, cw);
        x87_set_precision_flag(sw & engine_core::x87::X87_STATUS_PE != 0);
        self.fpu.cc = sw & CC;
        self.fpu.top = top as u8;
        self.fpu.empty = !ftw;
        self.fpu.regs = regs;
        self.sse.mxcsr = mxcsr;
        self.sse.xmm = xmm;
        Ok(())
    }

    /// One instruction of `0xd8` to `0xdf` (`op`), its ModRM still to read.
    pub(super) fn step_fpu(&mut self, e: &mut Engine, op: u32, start: u32) -> R<()> {
        let m = self.modrm(e)?;
        let reg = m.reg as u32;
        if let Loc::Reg(rm) = m.loc {
            return self.fpu_register_form(e, op, reg, rm as u32, start);
        }
        let a = self.mem_of(e, start, m.loc)?;
        match (op, reg) {
            // Arithmetic and compares with a memory operand: float, int32, double, int16.
            (0xd8 | 0xda | 0xdc | 0xde, _) => {
                let src = match op {
                    0xd8 => X87Ext::load32(self.rd(e, a, 4)?),
                    0xdc => X87Ext::load64(f64::from_bits(self.rd64(e, a)?)),
                    0xda => from_int(i64::from(self.rd(e, a, 4)? as i32)),
                    _ => from_int(i64::from(self.rd(e, a, 2)? as u16 as i16)),
                };
                let st0 = self.fpu.st(0);
                match reg {
                    2 | 3 => {
                        self.compare(st0, src);
                        if reg == 3 {
                            self.fpu.pop();
                        }
                    }
                    _ => self.fpu.set_st(0, arith(reg, st0, src)),
                }
            }
            (0xd9, 0) => {
                let v = X87Ext::load32(self.rd(e, a, 4)?);
                self.fpu.push(v);
            }
            (0xd9, 2 | 3) => {
                let v = self.fpu.st(0).store32();
                self.wr(e, a, 4, v)?;
                if reg == 3 {
                    self.fpu.pop();
                }
            }
            (0xd9, 4) => self.load_env(e, a)?,
            (0xd9, 5) => {
                let w = self.rd(e, a, 2)? as u16;
                set_x87_control_word(e, w);
            }
            (0xd9, 6) => self.store_env(e, a)?,
            (0xd9, 7) => {
                let w = x87_control_word(e);
                self.wr(e, a, 2, u32::from(w))?;
            }
            (0xdb, 0) => {
                let v = from_int(i64::from(self.rd(e, a, 4)? as i32));
                self.fpu.push(v);
            }
            (0xdb, 1..=3) => {
                self.store_int(e, a, 4, reg == 1)?;
                if reg != 2 {
                    self.fpu.pop();
                }
            }
            (0xdb, 5) => {
                let v = self.rd80(e, a)?;
                self.fpu.push(v);
            }
            (0xdb, 7) => {
                self.wr80(e, a, self.fpu.st(0))?;
                self.fpu.pop();
            }
            (0xdd, 0) => {
                let v = X87Ext::load64(f64::from_bits(self.rd64(e, a)?));
                self.fpu.push(v);
            }
            (0xdd, 1) => {
                self.store_int(e, a, 8, true)?;
                self.fpu.pop();
            }
            (0xdd, 2 | 3) => {
                let v = self.fpu.st(0).store64().to_bits();
                self.wr64(e, a, v)?;
                if reg == 3 {
                    self.fpu.pop();
                }
            }
            (0xdd, 4) => {
                // frstor: the environment, then ST(0) to ST(7).
                self.load_env(e, a)?;
                for i in 0..8 {
                    let v = self.rd80(e, a + 28 + 10 * i)?;
                    let p = self.fpu.phys(i);
                    self.fpu.regs[p] = v;
                }
            }
            (0xdd, 6) => {
                // fnsave: the environment and the registers, then as `fninit`.
                self.store_env(e, a)?;
                for i in 0..8 {
                    let p = self.fpu.phys(i);
                    self.wr80(e, a + 28 + 10 * i, self.fpu.regs[p])?;
                }
                self.fninit(e);
            }
            (0xdd, 7) => {
                let w = self.fpu.status_word();
                self.wr(e, a, 2, u32::from(w))?;
            }
            (0xdf, 0) => {
                let v = from_int(i64::from(self.rd(e, a, 2)? as u16 as i16));
                self.fpu.push(v);
            }
            (0xdf, 1..=3) => {
                self.store_int(e, a, 2, reg == 1)?;
                if reg != 2 {
                    self.fpu.pop();
                }
            }
            (0xdf, 4) => {
                let mut b = [0u8; 10];
                for (i, byte) in b.iter_mut().enumerate() {
                    *byte = self.rd(e, a.wrapping_add(i as u32), 1)? as u8;
                }
                self.fpu.push(from_bcd(&b));
            }
            (0xdf, 5) => {
                let v = from_int(self.rd64(e, a)? as i64);
                self.fpu.push(v);
            }
            (0xdf, 6) => {
                let b = to_bcd(self.fpu.st(0));
                for (i, byte) in b.iter().enumerate() {
                    self.wr(e, a.wrapping_add(i as u32), 1, u32::from(*byte))?;
                }
                self.fpu.pop();
            }
            (0xdf, 7) => {
                self.store_int(e, a, 8, false)?;
                self.fpu.pop();
            }
            _ => return Err(self.bad(e, start)),
        }
        Ok(())
    }

    fn fninit(&mut self, e: &mut Engine) {
        set_x87_control_word(e, 0x037f);
        x87_set_precision_flag(false);
        self.fpu = Fpu::default();
    }

    fn fpu_register_form(
        &mut self,
        e: &mut Engine,
        op: u32,
        reg: u32,
        i: u32,
        start: u32,
    ) -> R<()> {
        let st0 = self.fpu.st(0);
        let sti = self.fpu.st(i);
        match (op, reg) {
            (0xd8, 2 | 3) | (0xdc, 2 | 3) => {
                self.compare(st0, sti);
                if reg == 3 {
                    self.fpu.pop();
                }
            }
            (0xd8, _) => self.fpu.set_st(0, arith(reg, st0, sti)),
            // `0xdc` and `0xde`: ST(i) the destination; in this group the reg field's sub and
            // div forms are the other way round (`0xe0+i` is `fsubr st(i), st0`).
            (0xdc | 0xde, 0 | 1 | 4..=7) => {
                let r = match reg {
                    0 | 1 => arith(reg, sti, st0),
                    4 => x87_fsub(st0, sti),
                    5 => x87_fsub(sti, st0),
                    6 => x87_fdiv(st0, sti),
                    _ => x87_fdiv(sti, st0),
                };
                self.fpu.set_st(i, r);
                if op == 0xde {
                    self.fpu.pop();
                }
            }
            (0xde, 3) if i == 1 => {
                // fcompp
                self.compare(st0, sti);
                self.fpu.pop();
                self.fpu.pop();
            }
            (0xd9, 0) => self.fpu.push(sti),
            (0xd9, 1) => {
                self.fpu.set_st(0, sti);
                self.fpu.set_st(i, st0);
            }
            (0xd9, 2) if i == 0 => {}
            (0xd9, 4) => self.fpu_d9_e0(i, st0, start, e)?,
            (0xd9, 5) => {
                let c = match i {
                    0 => X87Ext::load64(1.0),
                    1 => x87_fld_constant(X87Constant::Log2Ten),
                    2 => x87_fld_constant(X87Constant::Log2E),
                    3 => x87_fld_constant(X87Constant::Pi),
                    4 => x87_fld_constant(X87Constant::Log10Two),
                    5 => x87_fld_constant(X87Constant::LnTwo),
                    6 => X87Ext::load64(0.0),
                    _ => return Err(self.bad(e, start)),
                };
                self.fpu.push(c);
            }
            (0xd9, 6) => self.fpu_d9_f0(i, st0, start, e)?,
            (0xd9, 7) => self.fpu_d9_f8(i, st0, start, e)?,
            (0xda | 0xdb, 0..=3) => {
                let c = match reg {
                    0 => self.cf,
                    1 => self.zf,
                    2 => self.cf || self.zf,
                    _ => self.pf,
                };
                if c == (op == 0xda) {
                    self.fpu.set_st(0, sti);
                }
            }
            (0xda, 5) if i == 1 => {
                // fucompp
                self.compare(st0, sti);
                self.fpu.pop();
                self.fpu.pop();
            }
            (0xdb, 4) if i == 2 => {
                // fnclex
                x87_set_precision_flag(false);
            }
            (0xdb, 4) if i == 3 => self.fninit(e),
            (0xdb, 5 | 6) | (0xdf, 5 | 6) => {
                // fucomi, fcomi, fucomip, fcomip
                let cc = x87_fcom(st0, sti);
                self.flags_from_compare(cc);
                if op == 0xdf {
                    self.fpu.pop();
                }
            }
            (0xdd, 0) => {
                // ffree
                let p = self.fpu.phys(i);
                self.fpu.empty |= 1 << p;
            }
            (0xdd, 2 | 3) => {
                self.fpu.set_st(i, st0);
                if reg == 3 {
                    self.fpu.pop();
                }
            }
            (0xdd, 4 | 5) => {
                // fucom, fucomp
                self.compare(st0, sti);
                if reg == 5 {
                    self.fpu.pop();
                }
            }
            (0xdf, 4) if i == 0 => {
                // fnstsw ax
                let w = self.fpu.status_word();
                self.set_reg(EAX, 2, u32::from(w));
            }
            _ => return Err(self.bad(e, start)),
        }
        Ok(())
    }

    /// `0xd9 0xe0` to `0xe7`: fchs, fabs, ftst, fxam.
    fn fpu_d9_e0(&mut self, i: u32, st0: X87Ext, start: u32, e: &Engine) -> R<()> {
        match i {
            0 => self.fpu.set_st(0, x87_fchs(st0)),
            1 => self.fpu.set_st(0, x87_fabs(st0)),
            4 => self.compare(st0, X87Ext::load64(0.0)),
            5 => {
                let p = self.fpu.phys(0);
                self.fpu.cc = if self.fpu.empty & (1 << p) != 0 {
                    // Empty: C3 and C0, C1 the sign of what the register holds.
                    let sign = if self.fpu.regs[p].sign_exponent() & 0x8000 != 0 {
                        C1
                    } else {
                        0
                    };
                    X87_STATUS_C3 | X87_STATUS_C0 | sign
                } else {
                    x87_fxam(st0)
                };
            }
            _ => return Err(self.bad(e, start)),
        }
        Ok(())
    }

    /// `0xd9 0xf0` to `0xf7`: f2xm1, fyl2x, fptan, fpatan, fxtract, fprem1, fdecstp, fincstp.
    fn fpu_d9_f0(&mut self, i: u32, st0: X87Ext, start: u32, e: &Engine) -> R<()> {
        let st1 = self.fpu.st(1);
        match i {
            0 => self.fpu.set_st(0, x87_f2xm1(st0)),
            1 => {
                self.fpu.set_st(1, x87_fyl2x(st1, st0));
                self.fpu.pop();
            }
            2 => {
                if is_out_of_trig_range(st0) {
                    self.fpu.cc |= X87_STATUS_C2;
                } else {
                    self.fpu.cc &= !X87_STATUS_C2;
                    self.fpu.set_st(0, x87_fptan(st0));
                    self.fpu.push(X87Ext::load64(1.0));
                }
            }
            3 => {
                self.fpu.set_st(1, x87_fpatan(st1, st0));
                self.fpu.pop();
            }
            4 => {
                let (exponent, significand) = fxtract(st0);
                self.fpu.set_st(0, exponent);
                self.fpu.push(significand);
            }
            5 => {
                let (r, sw) = x87_fprem1(st0, st1);
                self.fpu.set_st(0, r);
                self.fpu.cc = (self.fpu.cc & !CC) | (sw & CC);
            }
            6 => self.fpu.top = self.fpu.top.wrapping_sub(1) & 7,
            7 => self.fpu.top = (self.fpu.top + 1) & 7,
            _ => return Err(self.bad(e, start)),
        }
        Ok(())
    }

    /// `0xd9 0xf8` to `0xff`: fprem, fyl2xp1, fsqrt, fsincos, frndint, fscale, fsin, fcos.
    fn fpu_d9_f8(&mut self, i: u32, st0: X87Ext, _start: u32, _e: &Engine) -> R<()> {
        let st1 = self.fpu.st(1);
        match i {
            0 => {
                let (r, sw) = x87_fprem(st0, st1);
                self.fpu.set_st(0, r);
                self.fpu.cc = (self.fpu.cc & !CC) | (sw & CC);
            }
            1 => {
                self.fpu.set_st(1, x87_fyl2xp1(st1, st0));
                self.fpu.pop();
            }
            2 => self.fpu.set_st(0, x87_fsqrt(st0)),
            3 => {
                if is_out_of_trig_range(st0) {
                    self.fpu.cc |= X87_STATUS_C2;
                } else {
                    self.fpu.cc &= !X87_STATUS_C2;
                    let (sin, cos) = x87_fsincos(st0);
                    self.fpu.set_st(0, sin);
                    self.fpu.push(cos);
                }
            }
            4 => self.fpu.set_st(0, x87_frndint(st0)),
            5 => self.fpu.set_st(0, x87_fscale(st0, st1)),
            6 | 7 => {
                if is_out_of_trig_range(st0) {
                    self.fpu.cc |= X87_STATUS_C2;
                } else {
                    self.fpu.cc &= !X87_STATUS_C2;
                    let r = if i == 6 { x87_fsin(st0) } else { x87_fcos(st0) };
                    self.fpu.set_st(0, r);
                }
            }
            _ => unreachable!("eight forms"),
        }
        Ok(())
    }
}

/// `fxtract`: (the unbiased exponent as a value, the significand with the exponent of 1.0 and
/// the operand's sign). Zero gives an exponent of minus infinity (the masked divide-by-zero),
/// infinity plus infinity and itself, a NaN itself quieted twice; a denormal is normalized
/// first; an unnormal is an invalid operand (the indefinite twice).
fn fxtract(x: X87Ext) -> (X87Ext, X87Ext) {
    let sign = x.sign_exponent() & 0x8000;
    let exp = x.sign_exponent() & 0x7fff;
    let m = x.significand();
    let inf = |s: u16| X87Ext::from_parts(s | 0x7fff, 1 << 63);
    match exp {
        0x7fff if m << 1 != 0 => {
            let q = X87Ext::from_parts(x.sign_exponent(), m | (1 << 62));
            (q, q)
        }
        0x7fff => (inf(0), x),
        0 if m == 0 => (inf(0x8000), x),
        0 => {
            let lz = m.leading_zeros();
            (
                from_int(1 - 16383 - i64::from(lz)),
                X87Ext::from_parts(sign | 16383, m << lz),
            )
        }
        _ if m >> 63 == 0 => (INDEFINITE, INDEFINITE),
        _ => (
            from_int(i64::from(exp) - 16383),
            X87Ext::from_parts(sign | 16383, m),
        ),
    }
}

/// `fbld`: eighteen packed decimal digits (two a byte, the lowest first) and the sign in the
/// tenth byte's top bit; exact, as every such value fits the significand. A digit above 9 is
/// undefined in the manual: it is read as its value.
fn from_bcd(b: &[u8; 10]) -> X87Ext {
    let v = b[..9].iter().rev().fold(0i64, |v, &byte| {
        v * 100 + i64::from(byte >> 4) * 10 + i64::from(byte & 15)
    });
    let neg = b[9] & 0x80 != 0;
    if v == 0 {
        return X87Ext::from_parts(if neg { 0x8000 } else { 0 }, 0);
    }
    from_int(if neg { -v } else { v })
}

/// `fbstp`: ST(0) rounded with the control word into eighteen packed decimal digits and the
/// sign; a NaN, infinity or a value of more than eighteen digits stores the packed decimal
/// indefinite (`0xFFFF C000 0000 0000 0000`, high to low).
fn to_bcd(x: X87Ext) -> [u8; 10] {
    let v = x87_fistp64(x);
    if v == i64::MIN || v.unsigned_abs() > 999_999_999_999_999_999 {
        let mut b = [0u8; 10];
        b[7] = 0xc0;
        b[8] = 0xff;
        b[9] = 0xff;
        return b;
    }
    let mut b = [0u8; 10];
    let mut m = v.unsigned_abs();
    for byte in b.iter_mut().take(9) {
        let lo = (m % 10) as u8;
        m /= 10;
        let hi = (m % 10) as u8;
        m /= 10;
        *byte = lo | (hi << 4);
    }
    if x.sign_exponent() & 0x8000 != 0 {
        b[9] = 0x80;
    }
    b
}

/// The trigonometric instructions leave a finite operand of 2^63 or more as it is (C2 set).
fn is_out_of_trig_range(x: X87Ext) -> bool {
    let exp = x.sign_exponent() & 0x7fff;
    exp != 0x7fff && exp >= 16383 + 63
}

#[cfg(test)]
#[path = "x86_fpu_tests.rs"]
mod tests;
