// SPDX-License-Identifier: GPL-3.0-only
//! The integer instructions of the x86 core beyond its first set, written from the Intel
//! manual's instruction semantics: `cmpxchg`, `cmpxchg8b` and `xadd` (with or without `lock`:
//! one instruction runs whole before any other guest or engine code, so a locked one is atomic),
//! the bit tests and scans (`bt`, `bts`, `btr`, `btc`, `bsf`, `bsr`), the double shifts (`shld`,
//! `shrd`), the rotates through carry (`rcl`, `rcr`), byte and word multiply and divide, the
//! flag-register moves (`pushfd`, `popfd`, `lahf`, `sahf`) and carry-flag instructions, `cpuid`
//! and `rdtsc`.

use super::*;

/// `cpuid` leaf 1's feature bits (`edx`): the FPU (0), `cmpxchg8b` (8), `cmov` with `fcmov`
/// (15), `fxsave`/`fxrstor` (24), SSE (25) and SSE2 (26) ([`super::sse`]). No MMX (23): its
/// register forms are not built, and a C runtime picks its SSE2 paths from bit 26 alone.
pub(crate) const CPUID_FEATURES: u32 = 1 | (1 << 8) | (1 << 15) | (1 << 24) | (1 << 25) | (1 << 26);
/// `cpuid` leaf 1's `ecx`: SSE3 (0). Nothing later (no SSSE3, no SSE4, no `monitor`).
pub(crate) const CPUID_FEATURES_ECX: u32 = 1;

/// The `eflags` bits the core keeps: CF 0, PF 2, ZF 6, SF 7, DF 10, OF 11, ID 21; bit 1 is
/// always set.
const ID: u32 = 1 << 21;

impl Cpu {
    pub(crate) fn eflags(&self) -> u32 {
        2 | u32::from(self.cf)
            | u32::from(self.pf) << 2
            | u32::from(self.zf) << 6
            | u32::from(self.sf) << 7
            | u32::from(self.df) << 10
            | u32::from(self.of) << 11
            | if self.id { ID } else { 0 }
    }

    pub(crate) fn set_eflags(&mut self, v: u32) {
        self.cf = v & 1 != 0;
        self.pf = v & (1 << 2) != 0;
        self.zf = v & (1 << 6) != 0;
        self.sf = v & (1 << 7) != 0;
        self.df = v & (1 << 10) != 0;
        self.of = v & (1 << 11) != 0;
        self.id = v & ID != 0;
    }

    /// `rcl` (`left`) and `rcr`: a rotate of `size * 8 + 1` bits, the carry flag the extra bit.
    /// The count is taken modulo 32 and then modulo that width; the sign, zero and parity flags
    /// do not change, the overflow flag only for a count of one.
    pub(super) fn rotate_carry(&mut self, left: bool, v: u32, count: u32, size: u32) -> u32 {
        let bits = size * 8;
        let n = (count & 31) % (bits + 1);
        if n == 0 {
            return v & mask(size);
        }
        let top = sign_bit(size);
        let mut r = v & mask(size);
        if !left && n == 1 {
            self.of = (r & top != 0) != self.cf;
        }
        for _ in 0..n {
            if left {
                let out = r & top != 0;
                r = ((r << 1) | u32::from(self.cf)) & mask(size);
                self.cf = out;
            } else {
                let out = r & 1 != 0;
                r = (r >> 1) | if self.cf { top } else { 0 };
                self.cf = out;
            }
        }
        if left && n == 1 {
            self.of = (r & top != 0) != self.cf;
        }
        r
    }

    /// The `0x0f` opcodes of this file; `None` for one it does not have.
    pub(super) fn step_0f_ext(
        &mut self,
        e: &mut Engine,
        op2: u32,
        size: u32,
        start: u32,
    ) -> Option<R<()>> {
        let r = match op2 {
            0x31 => {
                // rdtsc: the instructions run so far, a count that only grows.
                self.r[EAX] = self.steps as u32;
                self.r[EDX] = (self.steps >> 32) as u32;
                Ok(())
            }
            0xa2 => {
                self.cpuid();
                Ok(())
            }
            0xa3 | 0xab | 0xb3 | 0xbb => self.bit_test(e, (op2 >> 3) & 3, size, false),
            0xba => self.bit_test(e, 0, size, true),
            0xa4 | 0xa5 | 0xac | 0xad => self.double_shift(e, op2, size),
            0xb0 | 0xb1 => self.cmpxchg(e, if op2 == 0xb0 { 1 } else { size }),
            0xbc | 0xbd => self.bit_scan(e, op2 == 0xbc, size),
            0xc0 | 0xc1 => self.xadd(e, if op2 == 0xc0 { 1 } else { size }),
            0xc7 => self.cmpxchg8b(e, start),
            _ => return None,
        };
        Some(r)
    }

    fn cpuid(&mut self) {
        match self.r[EAX] {
            0 => {
                self.r[EAX] = 1;
                // "GenuineIntel", as ebx, edx, ecx.
                self.r[EBX] = u32::from_le_bytes(*b"Genu");
                self.r[EDX] = u32::from_le_bytes(*b"ineI");
                self.r[ECX] = u32::from_le_bytes(*b"ntel");
            }
            1 => {
                // Family 6, model 15, stepping 0: a core of the game's years.
                self.r[EAX] = 0x0000_06f0;
                self.r[EBX] = 0;
                self.r[ECX] = CPUID_FEATURES_ECX;
                self.r[EDX] = CPUID_FEATURES;
            }
            _ => {
                self.r[EAX] = 0;
                self.r[EBX] = 0;
                self.r[ECX] = 0;
                self.r[EDX] = 0;
            }
        }
    }

    /// `bt` (0), `bts` (1), `btr` (2), `btc` (3); `imm`: the `0x0f 0xba` group, the operation in
    /// the reg field (4 to 7) and the bit an immediate. A register bit offset on a memory operand
    /// reaches past it: the word `offset >> 5` (signed) words on, as the manual says.
    fn bit_test(&mut self, e: &mut Engine, which: u32, size: u32, imm: bool) -> R<()> {
        let m = self.modrm(e)?;
        let bits = size * 8;
        let (which, offset, loc) = if imm {
            if m.reg < 4 {
                return Err(Stop::Missing("bit test with reg field below 4".into()));
            }
            let b = self.f8(e)?;
            (m.reg as u32 - 4, b % bits, m.loc)
        } else {
            let off = self.reg(m.reg, size);
            match m.loc {
                Loc::Reg(_) => (which, off % bits, m.loc),
                Loc::Mem(a) => {
                    let off = sext(off, size);
                    let word = off.div_euclid(bits as i32);
                    let at = a.wrapping_add((word * size as i32) as u32);
                    (which, off.rem_euclid(bits as i32) as u32, Loc::Mem(at))
                }
            }
        };
        let v = self.get(e, loc, size)?;
        let bit = 1u32 << offset;
        self.cf = v & bit != 0;
        let r = match which {
            1 => v | bit,
            2 => v & !bit,
            3 => v ^ bit,
            _ => return Ok(()),
        };
        self.put(e, loc, size, r)
    }

    /// `bsf` and `bsr`: a source of 0 sets the zero flag and leaves the destination as it was.
    fn bit_scan(&mut self, e: &mut Engine, forward: bool, size: u32) -> R<()> {
        let m = self.modrm(e)?;
        let v = self.get(e, m.loc, size)? & mask(size);
        self.zf = v == 0;
        if v != 0 {
            let at = if forward {
                v.trailing_zeros()
            } else {
                31 - v.leading_zeros()
            };
            self.set_reg(m.reg, size, at);
        }
        Ok(())
    }

    /// `shld` (`0xa4` immediate count, `0xa5` `cl`) and `shrd` (`0xac`, `0xad`): the destination
    /// shifted, the bits coming in from the source register.
    fn double_shift(&mut self, e: &mut Engine, op2: u32, size: u32) -> R<()> {
        let m = self.modrm(e)?;
        let count = if op2 & 1 == 0 {
            self.f8(e)?
        } else {
            self.r[ECX]
        } & 31;
        let bits = size * 8;
        if count == 0 {
            return Ok(());
        }
        if count > bits {
            // Undefined in the manual (a 16-bit operand only): left as it was.
            return Ok(());
        }
        let d = u64::from(self.get(e, m.loc, size)? & mask(size));
        let s = u64::from(self.reg(m.reg, size));
        let m64 = u64::from(mask(size));
        let left = op2 < 0xac;
        let (r, cf) = if left {
            let wide = (d << bits) | s;
            let r = (wide << count) >> bits;
            (r & m64, (d >> (bits - count)) & 1 != 0)
        } else {
            let wide = (s << bits) | d;
            let r = wide >> count;
            (r & m64, (d >> (count - 1)) & 1 != 0)
        };
        let r = r as u32;
        self.cf = cf;
        if count == 1 {
            self.of = (r ^ d as u32) & sign_bit(size) != 0;
        }
        self.set_szp(r, size);
        self.put(e, m.loc, size, r)
    }

    /// `cmpxchg`: the accumulator compared with the destination (flags as `cmp`); equal, the
    /// source goes to the destination, else the destination to the accumulator (and the
    /// destination is written back unchanged, as the processor does).
    fn cmpxchg(&mut self, e: &mut Engine, size: u32) -> R<()> {
        let m = self.modrm(e)?;
        let d = self.get(e, m.loc, size)?;
        let acc = self.reg(EAX, size);
        self.alu(7, acc, d, size);
        if self.zf {
            let s = self.reg(m.reg, size);
            self.put(e, m.loc, size, s)
        } else {
            self.put(e, m.loc, size, d)?;
            self.set_reg(EAX, size, d);
            Ok(())
        }
    }

    /// `cmpxchg8b m64` (`0x0f 0xc7 /1`): `edx:eax` compared with the quadword; equal, `ecx:ebx`
    /// stored and the zero flag set, else the quadword loaded into `edx:eax`.
    fn cmpxchg8b(&mut self, e: &mut Engine, start: u32) -> R<()> {
        let m = self.modrm(e)?;
        let (Loc::Mem(a), 1) = (m.loc, m.reg) else {
            return Err(self.bad(e, start));
        };
        let lo = self.rd(e, a, 4)?;
        let hi = self.rd(e, a.wrapping_add(4), 4)?;
        if lo == self.r[EAX] && hi == self.r[EDX] {
            self.zf = true;
            self.wr(e, a, 4, self.r[EBX])?;
            self.wr(e, a.wrapping_add(4), 4, self.r[ECX])
        } else {
            self.zf = false;
            self.wr(e, a, 4, lo)?;
            self.wr(e, a.wrapping_add(4), 4, hi)?;
            self.r[EAX] = lo;
            self.r[EDX] = hi;
            Ok(())
        }
    }

    /// `xadd`: the sum to the destination, the destination's old value to the source register.
    fn xadd(&mut self, e: &mut Engine, size: u32) -> R<()> {
        let m = self.modrm(e)?;
        let d = self.get(e, m.loc, size)?;
        let s = self.reg(m.reg, size);
        let r = self.alu(0, d, s, size);
        self.set_reg(m.reg, size, d);
        self.put(e, m.loc, size, r)
    }

    /// `mul`, `imul`, `div` and `idiv` (`0xf6`/`0xf7` reg 4 to 7) on a byte (`ax`) or a word
    /// (`dx:ax`).
    pub(super) fn muldiv_small(&mut self, which: usize, src: u32, size: u32, start: u32) -> R<()> {
        let bits = size * 8;
        let m = mask(size);
        let a = self.reg(EAX, size);
        // The upper half: `ah` for a byte, `dx` for a word.
        let hi = if size == 1 {
            self.reg(EAX, 2) >> 8
        } else {
            self.reg(EDX, 2)
        };
        let set = |cpu: &mut Cpu, lo: u32, high: u32| {
            if size == 1 {
                cpu.set_reg(EAX, 2, (lo & 0xff) | ((high & 0xff) << 8));
            } else {
                cpu.set_reg(EAX, 2, lo);
                cpu.set_reg(EDX, 2, high);
            }
        };
        match which {
            4 => {
                let p = (a & m) * (src & m);
                set(self, p & m, p >> bits);
                self.cf = p >> bits != 0;
                self.of = self.cf;
            }
            5 => {
                let p = sext(a, size) * sext(src, size);
                set(self, p as u32 & m, (p >> bits) as u32 & m);
                self.cf = sext(p as u32, size) != p;
                self.of = self.cf;
            }
            6 => {
                let d = src & m;
                if d == 0 {
                    return Err(Stop::Divide { eip: start });
                }
                let n = (hi << bits) | (a & m);
                let q = n / d;
                if q > m {
                    return Err(Stop::Divide { eip: start });
                }
                set(self, q, n % d);
            }
            _ => {
                let d = sext(src, size);
                if d == 0 {
                    return Err(Stop::Divide { eip: start });
                }
                let n = sext((hi << bits) | (a & m), size * 2);
                let q = n / d;
                if sext(q as u32, size) != q {
                    return Err(Stop::Divide { eip: start });
                }
                set(self, q as u32 & m, (n % d) as u32 & m);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "x86_ext_tests.rs"]
mod tests;
