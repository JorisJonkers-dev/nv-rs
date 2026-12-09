// SPDX-License-Identifier: GPL-3.0-only
//! Fork: the Havok family's precisions with plain host float arithmetic, as upstream's `f32` and
//! `f64` were before the fork made [`Real`] the x87's types ([`crate::native::Single`] and
//! [`crate::native::Double`], nv-rs#1009).
//!
//! The Havok translations this family is tested against (engine-havok) compute on these paths with
//! plain floats, so a NaN takes the host's operand rule on both sides. The x87's NaN rule on the
//! typed side alone sends a NaN case down another branch than the translation's (a sign or a word
//! of the NaN tested), and five of `typed_havok`'s Diffs differed. Until the translations take
//! the x87's NaN too, the family keeps the plain rule; drop this module with that change.
//!
//! The host's rule holds only at one optimisation level on both sides: `typed_havok` runs at
//! opt-level 0 throughout, as upstream runs it (`.fork/components.toml`, the "typed Havok" job). At
//! opt-level 1 for the typed side alone the optimiser's operand order picks another NaN, and the
//! same five Diffs differ with these types too.

use crate::native::{to_float, Real};
use std::ops::{Add, Div, Mul, Neg, Sub};

/// Main's precision with the host's float arithmetic: every operation rounds to a float.
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub(crate) struct Plain32(pub(crate) f32);

/// The Havok threads' precision with the host's float arithmetic: every operation rounds to a
/// double.
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub(crate) struct Plain64(pub(crate) f64);

macro_rules! plain_operators {
    ($ty:ident) => {
        impl Add for $ty {
            type Output = $ty;
            #[inline]
            fn add(self, other: $ty) -> $ty {
                $ty(self.0 + other.0)
            }
        }
        impl Sub for $ty {
            type Output = $ty;
            #[inline]
            fn sub(self, other: $ty) -> $ty {
                $ty(self.0 - other.0)
            }
        }
        impl Mul for $ty {
            type Output = $ty;
            #[inline]
            fn mul(self, other: $ty) -> $ty {
                $ty(self.0 * other.0)
            }
        }
        impl Div for $ty {
            type Output = $ty;
            #[inline]
            fn div(self, other: $ty) -> $ty {
                $ty(self.0 / other.0)
            }
        }
        impl Neg for $ty {
            type Output = $ty;
            #[inline]
            fn neg(self) -> $ty {
                $ty(-self.0)
            }
        }
    };
}

plain_operators!(Plain32);
plain_operators!(Plain64);

impl Real for Plain32 {
    const ZERO: Plain32 = Plain32(0.0);
    const ONE: Plain32 = Plain32(1.0);
    #[inline]
    fn load(bits: u32) -> Plain32 {
        Plain32(f32::from_bits(bits))
    }
    #[inline]
    fn store(self) -> u32 {
        self.0.to_bits()
    }
    #[inline]
    fn sqrt(self) -> Plain32 {
        Plain32(f32::sqrt(self.0))
    }
    #[inline]
    fn wide(self) -> f64 {
        f64::from(self.0)
    }
    #[inline]
    fn narrow(value: f64) -> Plain32 {
        Plain32(to_float(value))
    }
}

impl Real for Plain64 {
    const ZERO: Plain64 = Plain64(0.0);
    const ONE: Plain64 = Plain64(1.0);
    #[inline]
    fn load(bits: u32) -> Plain64 {
        Plain64(f64::from(f32::from_bits(bits)))
    }
    #[inline]
    fn store(self) -> u32 {
        to_float(self.0).to_bits()
    }
    #[inline]
    fn sqrt(self) -> Plain64 {
        Plain64(f64::sqrt(self.0))
    }
    #[inline]
    fn wide(self) -> f64 {
        self.0
    }
    #[inline]
    fn narrow(value: f64) -> Plain64 {
        Plain64(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The upstream rule these types keep: of two NaNs the host gives the first operand's, which
    /// the x87's types do not (they give the larger significand).
    #[test]
    fn a_nan_pair_keeps_the_first_operand_as_upstream_f64_did() {
        let first = f64::from_bits(0x7ff8_0000_0000_0001);
        let second = f64::from_bits(0x7ff8_0000_0000_0002);
        let plain = (Plain64(first) + Plain64(second)).0.to_bits();
        let host = (std::hint::black_box(first) + std::hint::black_box(second)).to_bits();
        assert_eq!(plain, host);
    }

    #[test]
    fn values_round_as_the_plain_types() {
        let (a, b) = (Plain32::load(0x3f80_0001), Plain32::load(0x3400_0000));
        assert_eq!(
            (a + b).store(),
            (f32::from_bits(0x3f80_0001) + f32::from_bits(0x3400_0000)).to_bits()
        );
        assert_eq!(Plain64::load(0x4049_0fdb).store(), 0x4049_0fdb);
        assert_eq!(Plain64::narrow(2.5).wide(), 2.5);
        assert_eq!(Plain32::narrow(2.5).wide(), 2.5);
        assert_eq!((-Plain32::ONE).0, -1.0);
        assert_eq!((Plain64::ONE / Plain64::ONE - Plain64::ZERO).0, 1.0);
        assert_eq!(Plain64(4.0).sqrt().0, 2.0);
        assert_eq!(Plain32(4.0).sqrt().0, 2.0);
        assert_eq!((Plain64(3.0) * Plain64(2.0)).0, 6.0);
        assert_eq!(
            (Plain32(3.0) * Plain32(2.0) - Plain32(1.0) / Plain32(1.0)).0,
            5.0
        );
    }
}
