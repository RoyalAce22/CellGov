//! Represents unrounded results and packs them into floating-point formats.

use crate::format::Format;

/// A finite unrounded value with magnitude `(significand + f) * 2^exponent`.
///
/// `negative` gives the sign. The sticky bit records whether `f` is strictly
/// between zero and one. Otherwise `f` is zero.
/// If the sticky bit is set, the significand must hold at least `FRAC_BITS + 3` significant bits.
/// This leaves room for the guard, round and sticky positions below the result precision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exact {
    /// The sign that IEEE rounding preserves even for zero.
    pub(crate) negative: bool,
    /// The integer significand.
    pub(crate) significand: u128,
    /// The exponent of the power of two that scales the significand.
    pub(crate) exponent: i32,
    /// Nonzero bits lie below the significand's lowest bit.
    pub(crate) sticky: bool,
}

/// The maximum width of an input significand, in bits.
///
/// The extra alignment bit limits cancellation in a sum with a sticky bit
/// to one leading bit. The sum retains at least 125 significant bits.
pub(crate) const MAX_SIGNIFICAND_BITS: u32 = 125;

impl Exact {
    /// Creates an exact value with the sticky bit clear.
    ///
    /// Returns `None` if the significand has more than 125 significant bits.
    pub fn new(negative: bool, significand: u128, exponent: i32) -> Option<Exact> {
        (u128::BITS - significand.leading_zeros() <= MAX_SIGNIFICAND_BITS)
            .then(|| Exact::from_parts(negative, significand, exponent, false))
    }

    /// Reverses the sign, including the sign of zero.
    pub fn negated(self) -> Exact {
        Exact {
            negative: !self.negative,
            ..self
        }
    }

    /// The value's sign.
    pub fn negative(&self) -> bool {
        self.negative
    }

    /// The integer significand.
    pub fn significand(&self) -> u128 {
        self.significand
    }

    /// The exponent of the power of two that scales the significand.
    pub fn exponent(&self) -> i32 {
        self.exponent
    }

    pub(crate) fn from_parts(
        negative: bool,
        significand: u128,
        exponent: i32,
        sticky: bool,
    ) -> Exact {
        Exact {
            negative,
            significand,
            exponent,
            sticky,
        }
    }

    /// Whether nonzero bits lie below the significand's lowest bit.
    pub fn sticky(&self) -> bool {
        self.sticky
    }
}

/// A rounding direction.
///
/// [SPU-ISA p:197 s:9.2] double precision offers round to nearest even, toward zero, toward +infinity and toward -infinity.
/// Facts: `hw.spu.fpscr.double_rounding`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rounding {
    /// Round to nearest, ties to even.
    NearestEven,
    /// Round toward zero.
    TowardZero,
    /// Round toward positive infinity.
    TowardPositive,
    /// Round toward negative infinity.
    TowardNegative,
}

/// The rules a format's results follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    /// SPU extended-range single precision: truncation whatever the
    /// requested mode, zero below Smin, saturation above Smax, exponent
    /// 255 an ordinary binade, and +0 for every zero result.
    ///
    /// [SPU-ISA p:195 s:9.1] the extended range to Smax and +0 for every zero result.
    /// [SPU-ISA p:196 s:9.1] truncation only, denormal results to +0, saturation to Smax, and the OVF, UNF and DIFF flags.
    SpuExtended,
    /// IEEE 754 with the CBE's deviations: rounding per the requested mode,
    /// denormal results, overflow per the mode, and UNF only for a tiny
    /// result that is also inexact.
    ///
    /// [SPU-ISA p:199 s:9.2.2] UNF requires tininess before rounding and an inexact result.
    /// Facts: `hw.spu.float.denormal_results`, `hw.spu.float.denormal_capture`.
    Ieee754Cbe,
    /// The PowerPC binary formats: rounding per the requested mode,
    /// denormal operands read at their value, denormal results with
    /// tininess detected before rounding, and overflow per the mode.
    ///
    /// [PPC-Book1 p:91 s:4.3.2] a denormalized number is (-1)^s x 2^Emin x (0.fraction).
    /// [AltiVec-PEM p:3-14 s:3.2.4.6] underflow is detected before rounding; the result is the intermediate value denormalized and rounded.
    PowerPc,
}

/// Exception conditions an operation raises.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Flags {
    /// The result overflowed.
    pub overflow: bool,
    /// The result underflowed.
    pub underflow: bool,
    /// The result is inexact (IEEE policy).
    pub inexact: bool,
    /// The operation is invalid (IEEE policy).
    pub invalid: bool,
    /// An operand was a NaN (IEEE policy).
    pub nan: bool,
    /// A denormal operand was read as zero (IEEE policy).
    pub denormal: bool,
    /// An operand or the result left the IEEE single-precision range
    /// (SPU extended policy).
    pub diff: bool,
}

impl Flags {
    /// The union of two flag sets.
    pub fn or(self, other: Flags) -> Flags {
        Flags {
            overflow: self.overflow || other.overflow,
            underflow: self.underflow || other.underflow,
            inexact: self.inexact || other.inexact,
            invalid: self.invalid || other.invalid,
            nan: self.nan || other.nan,
            denormal: self.denormal || other.denormal,
            diff: self.diff || other.diff,
        }
    }
}

/// A packed result and the flags its rounding raised.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Packed {
    /// The encoded result, in the low bits.
    pub bits: u64,
    /// The flags raised.
    pub flags: Flags,
}

/// Rounds and encodes `exact`, with the resulting exception flags.
///
/// [`Policy::SpuExtended`] always truncates, regardless of `rounding`.
pub fn round_pack<F: Format>(policy: Policy, rounding: Rounding, exact: Exact) -> Packed {
    debug_assert!(
        !exact.sticky || significant_bits(exact.significand) >= F::FRAC_BITS + 3,
        "a sticky exact value carries too few significand bits"
    );
    match policy {
        Policy::SpuExtended => round_spu_extended::<F>(exact),
        Policy::Ieee754Cbe | Policy::PowerPc => round_ieee::<F>(rounding, exact),
    }
}

fn significant_bits(x: u128) -> u32 {
    u128::BITS - x.leading_zeros()
}

/// The unbiased exponent `e` with `2^e <= |value| < 2^(e+1)`, for a nonzero
/// significand.
pub(crate) fn binade(exact: Exact) -> i32 {
    exact.exponent + significant_bits(exact.significand) as i32 - 1
}

/// Shifts right and reports whether it lost any set bits.
///
/// A shift at least as wide as the input returns zero and records whether the input was nonzero.
#[inline]
pub(crate) fn shift_right_sticky(x: u128, k: u64) -> (u128, bool) {
    if k == 0 {
        (x, false)
    } else if k >= u64::from(u128::BITS) {
        (0, x != 0)
    } else {
        (x >> k, x & ((1u128 << k) - 1) != 0)
    }
}

fn sign_bit<F: Format>(negative: bool) -> u64 {
    u64::from(negative) << F::SIGN_SHIFT
}

/// Sets OVF only when the result exponent exceeds the extended range.
/// Facts: `hw.spu.float.overflow_isa`, `hw.spu.float.overflow_exponent`, `hw.spu.float.overflow_capture`.
fn round_spu_extended<F: Format>(exact: Exact) -> Packed {
    if exact.significand == 0 {
        return Packed {
            bits: 0,
            flags: Flags::default(),
        };
    }
    let biased = binade(exact) + F::BIAS;
    let sign = sign_bit::<F>(exact.negative);
    let all_ones = sign | ((1u64 << F::SIGN_SHIFT) - 1);
    if biased > F::EXP_MAX as i32 {
        return Packed {
            bits: all_ones,
            flags: Flags {
                overflow: true,
                diff: true,
                ..Flags::default()
            },
        };
    }
    if biased < 1 {
        return Packed {
            bits: 0,
            flags: Flags {
                underflow: true,
                diff: true,
                ..Flags::default()
            },
        };
    }
    let drop = significant_bits(exact.significand) as i32 - (F::FRAC_BITS as i32 + 1);
    let kept = if drop >= 0 {
        shift_right_sticky(exact.significand, u64::from(drop as u32)).0
    } else {
        exact.significand << (-drop) as u32
    };
    let bits = sign | (biased as u64) << F::FRAC_BITS | (kept as u64 & F::FRAC_MASK);
    Packed {
        bits,
        flags: Flags {
            diff: biased == F::EXP_MAX as i32,
            ..Flags::default()
        },
    }
}

fn round_ieee<F: Format>(rounding: Rounding, exact: Exact) -> Packed {
    round_ieee_traced::<F>(rounding, exact).packed
}

/// An IEEE rounding result with the details that set the PowerPC status bits.
pub(crate) struct Traced {
    /// The packed result and its flags.
    pub(crate) packed: Packed,
    /// Rounding incremented the kept fraction.
    pub(crate) incremented: bool,
    /// The value lies below the smallest normal magnitude, before rounding.
    pub(crate) tiny: bool,
}

/// Rounds under IEEE rules and records the details in [`Traced`].
pub(crate) fn round_ieee_traced<F: Format>(rounding: Rounding, exact: Exact) -> Traced {
    let sign = sign_bit::<F>(exact.negative);
    if exact.significand == 0 {
        return Traced {
            packed: Packed {
                bits: sign,
                flags: Flags::default(),
            },
            incremented: false,
            tiny: false,
        };
    }
    let emin = 1 - F::BIAS;
    let binade = binade(exact);
    let tiny = binade < emin;
    // Below the normal range, the denormal step fixes the weight of the lowest bit.
    let lsb = binade.max(emin) - F::FRAC_BITS as i32;
    let (mut kept, remainder_half, remainder_above_half, inexact) = if exact.exponent >= lsb {
        (
            exact.significand << (exact.exponent - lsb) as u32,
            false,
            false,
            false,
        )
    } else {
        let drop = (lsb - exact.exponent) as u32;
        let (kept, below_guard) = shift_right_sticky(exact.significand, u64::from(drop));
        let guard = drop <= u128::BITS && (exact.significand >> (drop - 1)) & 1 == 1;
        let lower = shift_right_sticky(exact.significand, u64::from(drop - 1)).1 || exact.sticky;
        let inexact = below_guard || exact.sticky;
        (kept, guard && !lower, guard && lower, inexact)
    };
    let odd = kept & 1 == 1;
    let increment = match rounding {
        Rounding::NearestEven => remainder_above_half || (remainder_half && odd),
        Rounding::TowardZero => false,
        Rounding::TowardPositive => inexact && !exact.negative,
        Rounding::TowardNegative => inexact && exact.negative,
    };
    kept += u128::from(increment);
    // A carry from the denormal fraction into the exponent field directly
    // encodes the smallest normal value.
    let mut biased = if tiny { 0 } else { binade + F::BIAS };
    if !tiny && kept >> (F::FRAC_BITS + 1) != 0 {
        kept >>= 1;
        biased += 1;
    }
    let flags = Flags {
        inexact,
        underflow: tiny && inexact,
        ..Flags::default()
    };
    if biased >= F::EXP_MAX as i32 {
        let toward_zero = match rounding {
            Rounding::NearestEven => false,
            Rounding::TowardZero => true,
            Rounding::TowardPositive => exact.negative,
            Rounding::TowardNegative => !exact.negative,
        };
        let magnitude = if toward_zero {
            ((F::EXP_MAX as u64 - 1) << F::FRAC_BITS) | F::FRAC_MASK
        } else {
            (F::EXP_MAX as u64) << F::FRAC_BITS
        };
        return Traced {
            packed: Packed {
                bits: sign | magnitude,
                flags: Flags {
                    overflow: true,
                    inexact: true,
                    ..flags
                },
            },
            incremented: increment,
            tiny,
        };
    }
    let field = if tiny {
        kept as u64
    } else {
        (biased as u64) << F::FRAC_BITS | (kept as u64 & F::FRAC_MASK)
    };
    Traced {
        packed: Packed {
            bits: sign | field,
            flags,
        },
        incremented: increment,
        tiny,
    }
}
