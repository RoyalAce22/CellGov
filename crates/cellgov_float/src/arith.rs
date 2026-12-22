//! Integer arithmetic on unrounded values for `round_pack`.

use crate::round::{shift_right_sticky, Exact, MAX_SIGNIFICAND_BITS};

const ALIGN_BITS: u32 = 126;

const OPERAND_BITS: u32 = MAX_SIGNIFICAND_BITS;

fn operand(x: Exact) -> bool {
    !x.sticky && significant_bits(x.significand) <= OPERAND_BITS
}

fn significant_bits(x: u128) -> u32 {
    u128::BITS - x.leading_zeros()
}

/// Multiplies two values without rounding.
///
/// Either condition gives `None`.
///
/// - An operand has its sticky bit set.
/// - The two significand widths total more than 125 bits.
pub fn mul(a: Exact, b: Exact) -> Option<Exact> {
    if !operand(a) || !operand(b) {
        return None;
    }
    if significant_bits(a.significand) + significant_bits(b.significand) > OPERAND_BITS {
        return None;
    }
    Exact::new(
        a.negative != b.negative,
        a.significand * b.significand,
        a.exponent + b.exponent,
    )
}

/// Multiplies operands from `unpack`, whose product has at most 106 significant bits.
pub(crate) fn product(a: Exact, b: Exact) -> Exact {
    debug_assert!(
        operand(a)
            && operand(b)
            && significant_bits(a.significand) + significant_bits(b.significand) <= OPERAND_BITS
    );
    Exact::from_parts(
        a.negative != b.negative,
        a.significand * b.significand,
        a.exponent + b.exponent,
        false,
    )
}

/// Divides two nonzero operands from `unpack` with at least 62 significant bits in the quotient.
///
/// A nonzero remainder sets the sticky bit.
pub(crate) fn quotient(a: Exact, b: Exact) -> Exact {
    debug_assert!(
        operand(a)
            && operand(b)
            && a.significand != 0
            && b.significand != 0
            && significant_bits(b.significand) <= 53
    );
    let shift_a = 115 - significant_bits(a.significand);
    let shift_b = 53 - significant_bits(b.significand);
    let (dividend, divisor) = (a.significand << shift_a, b.significand << shift_b);
    Exact::from_parts(
        a.negative != b.negative,
        dividend / divisor,
        (a.exponent - shift_a as i32) - (b.exponent - shift_b as i32),
        dividend % divisor != 0,
    )
}

/// Computes the square root of a positive operand from `unpack`.
///
/// The root has at least 60 significant bits. The operand is widened to
/// 120 or 121 bits so the exponent is even and can be halved exactly.
/// A nonzero remainder sets the sticky bit.
/// An exact root can still land on a rounding tie when the result has lower
/// precision than the operand. For example, `fsqrts` on `(2^24 + 1)^2` ties.
///
/// Facts: `hw.float.sqrt.same_width_tie`.
pub(crate) fn square_root(a: Exact) -> Exact {
    debug_assert!(operand(a) && a.significand != 0 && significant_bits(a.significand) <= 53);
    let mut shift = 120 - significant_bits(a.significand);
    if (a.exponent - shift as i32) % 2 != 0 {
        shift += 1;
    }
    let widened = a.significand << shift;
    let root = widened.isqrt();
    Exact::from_parts(
        false,
        root,
        (a.exponent - shift as i32) / 2,
        root * root != widened,
    )
}

/// Adds two values with enough precision for a later rounding step.
///
/// Either condition gives `None`.
///
/// - An operand has its sticky bit set.
/// - An operand has more than 125 significant bits.
///
/// An exact zero sum is +0 unless both operands have a negative sign.
/// The caller supplies -0 for `x - x` in round-toward-negative mode.
///
/// [SPU-ISA p:199 s:9.2.2] underflow is tininess together with an inexact result, so the bits below the kept precision must survive as a sticky bit.
pub fn add(a: Exact, b: Exact) -> Option<Exact> {
    if !operand(a) || !operand(b) {
        return None;
    }
    Some(sum(a, b))
}

/// Adds operands that satisfy the width and sticky-bit requirements of [`add`].
pub(crate) fn sum(a: Exact, b: Exact) -> Exact {
    if a.significand == 0 && b.significand == 0 {
        return Exact::from_parts(
            a.negative && b.negative,
            0,
            a.exponent.min(b.exponent),
            false,
        );
    }
    if b.significand == 0 {
        return a;
    }
    if a.significand == 0 {
        return b;
    }
    let binade = |x: Exact| i64::from(x.exponent) + i64::from(significant_bits(x.significand));
    let (big, small) = if binade(a) >= binade(b) {
        (a, b)
    } else {
        (b, a)
    };
    let shift = ALIGN_BITS.saturating_sub(significant_bits(big.significand));
    let big_sig = big.significand << shift;
    let big_exp = i64::from(big.exponent) - i64::from(shift);
    let gap = big_exp - i64::from(small.exponent);
    let (small_sig, sticky) = if gap <= 0 {
        (small.significand << (-gap) as u32, false)
    } else {
        shift_right_sticky(small.significand, gap as u64)
    };
    let exponent = big_exp as i32;
    if big.negative == small.negative {
        return Exact::from_parts(big.negative, big_sig + small_sig, exponent, sticky);
    }
    // If alignment loses a fraction `e`, subtract one from the integer
    // difference and retain `1 - e` as sticky. The right shift makes the
    // smaller significand too narrow to cancel the larger operand.
    match big_sig.cmp(&small_sig) {
        std::cmp::Ordering::Greater => Exact::from_parts(
            big.negative,
            big_sig - small_sig - u128::from(sticky),
            exponent,
            sticky,
        ),
        std::cmp::Ordering::Equal => Exact::from_parts(false, 0, exponent, false),
        std::cmp::Ordering::Less => {
            Exact::from_parts(small.negative, small_sig - big_sig, exponent, false)
        }
    }
}
