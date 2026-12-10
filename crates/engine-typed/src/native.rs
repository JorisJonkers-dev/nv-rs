//! Native float maths for typed code that runs on main and on the AI threads (ADR-0014's float rule):
//! the running thread's x87 precision decides what a step of the exe's code rounds to, so a function
//! is written once over [`Real`] and run as `f32` on main (24 bits: every operation rounds to a float)
//! or as `f64` on the AI threads (53 bits: every operation rounds to a double, and only the exe's float
//! stores round to a float). Each is the exe's arithmetic on its thread, without the x87 helpers.
//!
//! This is the one shared place for that rule: typed code of any family that needs the per-thread
//! precision choice uses these, so there is a single module for it. Keep it small.

use engine_core::x87::{x87_add, x87_div, x87_load32, x87_mul, x87_sqrt, x87_store32, x87_sub};
use std::ops::{Add, Div, Mul, Neg, Sub};

/// Whether the running game thread computes at a float's precision: its x87 control word's precision
/// bits are 00 (main, once Direct3D set them).
#[inline]
pub(crate) fn float_precision() -> bool {
    engine_core::x87::control_word() & 0x0300 == 0
}

/// A float store of a double (`FSTP dword`): rounded to the nearest float.
#[allow(clippy::cast_possible_truncation)]
#[inline]
pub(crate) fn to_float(value: f64) -> f32 {
    value as f32
}

/// One arithmetic step's result rounded to a float's 24 bits (to nearest, ties to even, the
/// exponent kept), as the exe's x87 arithmetic rounds on the main thread. Infinities, NaNs and
/// zeros as they are.
#[inline]
pub(crate) fn round_to_24_bits(value: f64) -> f64 {
    let bits = value.to_bits();
    let exponent = (bits >> 52) & 0x7ff;
    if exponent == 0 || exponent == 0x7ff {
        return value;
    }
    const DROPPED: u64 = (1 << 29) - 1;
    const HALF: u64 = 1 << 28;
    let rest = bits & DROPPED;
    let kept = bits >> 29;
    let up = rest > HALF || (rest == HALF && kept & 1 != 0);
    f64::from_bits((kept + u64::from(up)) << 29)
}

/// The type one function computes in on the running thread ([`float_precision`]): [`Single`] or
/// [`Double`].
///
/// An operation on a NaN gives the NaN of the x87 (`engine_core::x87`, Intel SDM vol. 1 table 4-7:
/// the one NaN, quieted; of two the quiet one, else the larger significand), not the one the host
/// instruction or the optimiser's operand order gives, so a payload is the exe's at every
/// optimisation level (nv-rs#1009). That is why the two precisions are types of their own and not
/// `f32` and `f64`, whose operators keep the first operand's NaN.
pub(crate) trait Real:
    Copy
    + PartialOrd
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
    + Neg<Output = Self>
{
    const ZERO: Self;
    const ONE: Self;
    /// `FLD dword` of a float's bits (or one as a memory operand).
    fn load(bits: u32) -> Self;
    /// `FSTP dword`: rounded to a float, as its bits.
    fn store(self) -> u32;
    /// `FSQRT` at this precision.
    fn sqrt(self) -> Self;
    /// The value as a double, for a callee that takes one.
    fn wide(self) -> f64;
    /// A callee's double result at this precision (rounded to a float on main).
    fn narrow(value: f64) -> Self;
}

/// The NaN an x87 operation on `a` and `b` gives, when either is a NaN.
#[inline]
fn x87_nan(a: f64, b: f64) -> Option<f64> {
    (a.is_nan() || b.is_nan()).then(|| engine_core::x87::x87_add(a, b))
}

/// `result`, an operation's result on operands that were not NaNs, with the NaN of an invalid
/// operation (`inf - inf`, `0 * inf`, `0 / 0`, `inf / inf`, the root of a negative number) made the
/// x86's real indefinite: negative, quiet, no payload (`0xffc00000` as a float). An x86 processor
/// already gives it, so there this changes nothing; an ARM processor gives a positive NaN, whose
/// sign the exe's code would then store and compare differently (`engine_core::x87` does the same
/// for the x87 helpers). No `cfg` on the processor: typed code makes no x86 assumption.
#[inline(always)]
fn indefinite_f32(result: f32) -> f32 {
    if result.is_nan() {
        return f32::from_bits(0xffc0_0000);
    }
    result
}

/// [`indefinite_f32`] for a double: the indefinite is `0xfff8000000000000`.
#[inline(always)]
fn indefinite_f64(result: f64) -> f64 {
    if result.is_nan() {
        return f64::from_bits(engine_core::x87::X87_INDEFINITE64);
    }
    result
}

/// One plain `f32` or `f64` operation of typed code that keeps the host's NaN for a NaN operand, as
/// it did, with only an invalid operation's NaN made the x86's indefinite (see [`indefinite_f32`]).
/// For code written in plain floats (an operation on two floats is the exe's on either thread); code
/// over [`Real`] gets the same from [`Single`] and [`Double`].
macro_rules! plain_operation {
    ($name:ident, $ty:ty, $indefinite:ident, $op:tt, $what:literal) => {
        #[doc = concat!("`a ", $what, " b` with an invalid operation's NaN the x86's indefinite.")]
        #[inline(always)]
        pub(crate) fn $name(a: $ty, b: $ty) -> $ty {
            let result = a $op b;
            if a.is_nan() || b.is_nan() {
                result
            } else {
                $indefinite(result)
            }
        }
    };
}

plain_operation!(add32, f32, indefinite_f32, +, "+");
plain_operation!(sub32, f32, indefinite_f32, -, "-");
plain_operation!(mul32, f32, indefinite_f32, *, "*");
plain_operation!(div32, f32, indefinite_f32, /, "/");
plain_operation!(add64, f64, indefinite_f64, +, "+");
plain_operation!(sub64, f64, indefinite_f64, -, "-");
plain_operation!(mul64, f64, indefinite_f64, *, "*");
plain_operation!(div64, f64, indefinite_f64, /, "/");

/// Main's precision: every operation rounds to a float.
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub(crate) struct Single(pub(crate) f32);

/// The AI threads' precision: every operation rounds to a double.
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub(crate) struct Double(pub(crate) f64);

macro_rules! operator {
    ($ty:ident, $inner:ty, $trait:ident, $method:ident, $op:tt) => {
        impl $trait for $ty {
            type Output = $ty;
            #[inline]
            fn $method(self, other: $ty) -> $ty {
                $ty::with_x87_nan(self.0, other.0, |a, b| a $op b)
            }
        }
    };
}

macro_rules! precision {
    ($ty:ident, $inner:ty, $from_wide:expr, $indefinite:expr) => {
        impl $ty {
            /// `f(a, b)`, or the x87's NaN when an operand is one, or the indefinite when the
            /// operation is invalid.
            #[inline]
            fn with_x87_nan(a: $inner, b: $inner, f: impl FnOnce($inner, $inner) -> $inner) -> $ty {
                match x87_nan(f64::from(a), f64::from(b)) {
                    Some(nan) => $ty($from_wide(nan)),
                    None => $ty($indefinite(f(a, b))),
                }
            }
        }
        operator!($ty, $inner, Add, add, +);
        operator!($ty, $inner, Sub, sub, -);
        operator!($ty, $inner, Mul, mul, *);
        operator!($ty, $inner, Div, div, /);
        impl Neg for $ty {
            type Output = $ty;
            #[inline]
            fn neg(self) -> $ty {
                $ty(-self.0)
            }
        }
    };
}

precision!(
    Single,
    f32,
    |nan: f64| f32::from_bits(engine_core::x87::x87_store32(nan)),
    indefinite_f32
);
precision!(Double, f64, |nan: f64| nan, indefinite_f64);

/// Upstream's own precisions, for the native code replayed from upstream that still computes in
/// `f32` and `f64`: its operators keep the first operand's NaN, not the x87's, so a NaN payload can
/// differ from the exe's at an optimisation level other than upstream's. Code the fork owns computes
/// in [`Single`] and [`Double`]; the replayed code moves to them in its own change.
impl Real for f32 {
    const ZERO: f32 = 0.0;
    const ONE: f32 = 1.0;
    #[inline]
    fn load(bits: u32) -> f32 {
        f32::from_bits(bits)
    }
    #[inline]
    fn store(self) -> u32 {
        self.to_bits()
    }
    #[inline]
    fn sqrt(self) -> f32 {
        f32::sqrt(self)
    }
    #[inline]
    fn wide(self) -> f64 {
        f64::from(self)
    }
    #[inline]
    fn narrow(value: f64) -> f32 {
        to_float(value)
    }
}

impl Real for f64 {
    const ZERO: f64 = 0.0;
    const ONE: f64 = 1.0;
    #[inline]
    fn load(bits: u32) -> f64 {
        f64::from(f32::from_bits(bits))
    }
    #[inline]
    fn store(self) -> u32 {
        to_float(self).to_bits()
    }
    #[inline]
    fn sqrt(self) -> f64 {
        f64::sqrt(self)
    }
    #[inline]
    fn wide(self) -> f64 {
        self
    }
    #[inline]
    fn narrow(value: f64) -> f64 {
        value
    }
}

impl Real for Single {
    const ZERO: Single = Single(0.0);
    const ONE: Single = Single(1.0);
    #[inline]
    fn load(bits: u32) -> Single {
        Single(f32::from_bits(bits))
    }
    #[inline]
    fn store(self) -> u32 {
        self.0.to_bits()
    }
    #[inline]
    fn sqrt(self) -> Single {
        if self.0.is_nan() {
            return Single(f32::from_bits(self.0.to_bits() | 0x0040_0000));
        }
        Single(indefinite_f32(f32::sqrt(self.0)))
    }
    #[inline]
    fn wide(self) -> f64 {
        f64::from(self.0)
    }
    #[inline]
    fn narrow(value: f64) -> Single {
        Single(to_float(value))
    }
}

impl Real for Double {
    const ZERO: Double = Double(0.0);
    const ONE: Double = Double(1.0);
    #[inline]
    fn load(bits: u32) -> Double {
        Double(f64::from(f32::from_bits(bits)))
    }
    #[inline]
    fn store(self) -> u32 {
        to_float(self.0).to_bits()
    }
    #[inline]
    fn sqrt(self) -> Double {
        if self.0.is_nan() {
            return Double(f64::from_bits(self.0.to_bits() | 0x0008_0000_0000_0000));
        }
        Double(indefinite_f64(f64::sqrt(self.0)))
    }
    #[inline]
    fn wide(self) -> f64 {
        self.0
    }
    #[inline]
    fn narrow(value: f64) -> Double {
        Double(value)
    }
}

/// A value on the main thread's x87 stack (an `f64` the x87 steps keep at 24 bits).
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub(crate) struct Main24(f64);

impl Add for Main24 {
    type Output = Main24;
    #[inline]
    fn add(self, other: Main24) -> Main24 {
        Main24(x87_add(self.0, other.0))
    }
}

impl Sub for Main24 {
    type Output = Main24;
    #[inline]
    fn sub(self, other: Main24) -> Main24 {
        Main24(x87_sub(self.0, other.0))
    }
}

impl Mul for Main24 {
    type Output = Main24;
    #[inline]
    fn mul(self, other: Main24) -> Main24 {
        Main24(x87_mul(self.0, other.0))
    }
}

impl Div for Main24 {
    type Output = Main24;
    #[inline]
    fn div(self, other: Main24) -> Main24 {
        Main24(x87_div(self.0, other.0))
    }
}

impl Neg for Main24 {
    type Output = Main24;
    /// `FCHS`: the sign flipped, NaNs too.
    #[inline]
    fn neg(self) -> Main24 {
        Main24(-self.0)
    }
}

impl Real for Main24 {
    const ZERO: Main24 = Main24(0.0);
    const ONE: Main24 = Main24(1.0);
    /// `FLD dword`: exact, a signalling NaN quieted.
    #[inline]
    fn load(bits: u32) -> Main24 {
        Main24(x87_load32(bits))
    }
    #[inline]
    fn store(self) -> u32 {
        x87_store32(self.0)
    }
    #[inline]
    fn sqrt(self) -> Main24 {
        Main24(x87_sqrt(self.0))
    }
    #[inline]
    fn wide(self) -> f64 {
        self.0
    }
    /// A double as the x87 holds it after `FLD qword` or as a memory operand: exact (each one the
    /// emission loads is a constant or an integer).
    #[inline]
    fn narrow(value: f64) -> Main24 {
        Main24(value)
    }
}

#[cfg(test)]
mod tests {
    use super::{add32, add64, div32, div64, mul32, mul64, sub32, sub64, Double, Real, Single};

    /// An invalid operation gives the x86's real indefinite on every processor (an ARM processor's
    /// own answer is `0x7fc00000`), as the exe's x87 and SSE code and `engine_core::x87` give it.
    #[test]
    fn an_invalid_operation_gives_the_indefinite() {
        let (inf, zero) = (f32::INFINITY, 0.0f32);
        for value in [
            Single(inf) - Single(inf),
            Single(zero) * Single(inf),
            Single(zero) / Single(zero),
            Single(inf) / Single(-inf),
            Single(-1.0).sqrt(),
        ] {
            assert_eq!(value.store(), 0xffc0_0000);
        }
        let (inf, zero) = (f64::INFINITY, 0.0f64);
        for value in [
            Double(inf) + Double(-inf),
            Double(inf) * Double(zero),
            Double(zero) / Double(zero),
            Double(-1.0).sqrt(),
        ] {
            assert_eq!(value.0.to_bits(), 0xfff8_0000_0000_0000);
        }
    }

    /// A NaN operand keeps its own NaN, quieted, and a number its result.
    #[test]
    fn a_nan_operand_and_a_number_keep_their_results() {
        let payload = f32::from_bits(0x7f81_2345);
        assert_eq!((Single(payload) + Single(1.0)).store(), 0x7fc1_2345);
        assert_eq!(Single(payload).sqrt().store(), 0x7fc1_2345);
        assert_eq!(Double(f64::from(payload)).sqrt().store(), 0x7fc1_2345);
        assert_eq!((Single(3.0) - Single(1.0)).store(), 2.0f32.to_bits());
        assert_eq!(Double(4.0).sqrt().0, 2.0);
    }

    /// The plain operations give the indefinite for an invalid operation on every processor, and
    /// otherwise the host's result.
    #[test]
    fn a_plain_invalid_operation_gives_the_indefinite() {
        let (inf, zero) = (f32::INFINITY, 0.0f32);
        for value in [
            add32(inf, -inf),
            sub32(inf, inf),
            mul32(zero, inf),
            div32(zero, zero),
        ] {
            assert_eq!(value.to_bits(), 0xffc0_0000);
        }
        let (inf, zero) = (f64::INFINITY, 0.0f64);
        for value in [
            add64(inf, -inf),
            sub64(inf, inf),
            mul64(inf, zero),
            div64(inf, inf),
        ] {
            assert_eq!(value.to_bits(), 0xfff8_0000_0000_0000);
        }
        assert_eq!(div32(1.0, 4.0), 0.25);
        assert_eq!(mul64(3.0, 2.0), 6.0);
        let payload = f32::from_bits(0x7fc1_2345);
        assert_eq!(add32(payload, 1.0).to_bits(), 0x7fc1_2345);
    }
}
