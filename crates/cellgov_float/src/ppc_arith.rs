//! PowerPC scalar arithmetic with one rounding under the caller's FPSCR control.
//! Use [`PpcStatus::refusal`] before writing back the result.

use crate::arith::{product, quotient, square_root, sum};
use crate::format::Binary64;
use crate::operand::{unpack, Operand};
use crate::ppc::{
    ppc_invalid_product, ppc_invalid_quotient, ppc_invalid_sqrt, ppc_invalid_sum, ppc_is_nan,
    ppc_nan_result, ppc_round, signed_zero_sum, PpcControl, PpcInvalid, PpcPrecision, PpcResult,
    PpcStatus, PPC_GENERATED_NAN,
};
use crate::round::{Exact, Policy};

const SIGN: u64 = 1 << 63;
const INFINITY: u64 = 0x7FF0_0000_0000_0000;

/// The lowest and highest unbiased exponent of a single-precision
/// operand the PPE computes on: the smallest single denormal and the
/// largest single binade.
const SINGLE_OPERAND_EXPONENTS: std::ops::RangeInclusive<i32> = -149..=127;

/// The double-format `a + b`, rounded to `precision` under `control`.
///
/// [PPC-Book1 p:111 s:4.6.5.1] fadd and fadds: FRT <- FRA + FRB, rounded to the target precision by `FPSCR[RN]`.
pub fn ppc_add(
    precision: PpcPrecision,
    control: impl Into<PpcControl>,
    a: u64,
    b: u64,
) -> PpcResult {
    arith(precision, control.into(), Combine::Sum, (a, b), (a, b))
}

/// The double-format `a - b`, rounded to `precision` under `control`. A
/// NaN in `b` keeps its sign.
///
/// [PPC-Book1 p:111 s:4.6.5.1] fsub and fsubs: FRT <- FRA - FRB.
pub fn ppc_sub(
    precision: PpcPrecision,
    control: impl Into<PpcControl>,
    a: u64,
    b: u64,
) -> PpcResult {
    arith(
        precision,
        control.into(),
        Combine::Sum,
        (a, b),
        (a, b ^ SIGN),
    )
}

/// The double-format `a x c`, rounded to `precision` under `control`.
///
/// [PPC-Book1 p:112 s:4.6.5.1] fmul and fmuls: FRT <- FRA x FRC; FRB is not an operand.
pub fn ppc_mul(
    precision: PpcPrecision,
    control: impl Into<PpcControl>,
    a: u64,
    c: u64,
) -> PpcResult {
    arith(precision, control.into(), Combine::Product, (a, c), (a, c))
}

/// The double-format `a / b`, rounded to `precision` under `control`.
///
/// [PPC-Book1 p:112 s:4.6.5.1] fdiv and fdivs round to the target precision.
/// [PPC-Book1 p:98 s:4.4.2] A disabled zero divide gives a signed infinity and clears FR and FI.
/// [PPC-Book1 p:97 s:4.4.1] infinity over infinity and zero over zero are invalid.
pub fn ppc_div(
    precision: PpcPrecision,
    control: impl Into<PpcControl>,
    a: u64,
    b: u64,
) -> PpcResult {
    let invalid = PpcInvalid::signaling(&[a, b]).or(ppc_invalid_quotient(a, b));
    let status = PpcStatus {
        invalid,
        ..PpcStatus::default()
    };
    if let Some(nan) = ppc_nan_result(Some(a), Some(b), None) {
        return PpcResult { bits: nan, status };
    }
    if invalid.any() {
        return PpcResult {
            bits: PPC_GENERATED_NAN,
            status,
        };
    }
    let sign = (a ^ b) & SIGN;
    let (zero, infinite) = (|v: u64| v & !SIGN == 0, |v: u64| v & !SIGN == INFINITY);
    if zero(b) && !infinite(a) && !zero(a) {
        return PpcResult {
            bits: sign | INFINITY,
            status: PpcStatus { zx: true, ..status },
        };
    }
    if infinite(a) {
        return PpcResult {
            bits: sign | INFINITY,
            status,
        };
    }
    if infinite(b) || zero(a) {
        return PpcResult { bits: sign, status };
    }
    ppc_round(precision, control, quotient(finite(a), finite(b)))
}

/// The square root of the double-format `b`, rounded to `precision`
/// under `control`.
///
/// [PPC-Book1 p:125 s:5.2.1.1] fsqrt and fsqrts: FRT <- the square root of FRB, rounded to the target precision by `FPSCR[RN]`.
/// [PPC-Book1 p:92 s:4.3.3] the square root of -0 is -0.
/// [PPC-Book1 p:97 s:4.4.1] the square root of a negative nonzero number, -infinity included, is invalid.
pub fn ppc_sqrt(precision: PpcPrecision, control: impl Into<PpcControl>, b: u64) -> PpcResult {
    let invalid = PpcInvalid::signaling(&[b]).or(ppc_invalid_sqrt(b));
    let status = PpcStatus {
        invalid,
        ..PpcStatus::default()
    };
    if let Some(nan) = ppc_nan_result(None, Some(b), None) {
        return PpcResult { bits: nan, status };
    }
    if invalid.any() {
        return PpcResult {
            bits: PPC_GENERATED_NAN,
            status,
        };
    }
    if b & !SIGN == 0 || b == INFINITY {
        return PpcResult { bits: b, status };
    }
    ppc_round(precision, control, square_root(finite(b)))
}

/// The double-format `a x c + b`, rounded once to `precision` under
/// `control`.
///
/// [PPC-Book1 p:113 s:4.6.5.2] fmadd and fmadds: FRT <- (FRA x FRC) + FRB, with one rounding.
pub fn ppc_madd(
    precision: PpcPrecision,
    control: impl Into<PpcControl>,
    a: u64,
    b: u64,
    c: u64,
) -> PpcResult {
    multiply_add(precision, control.into(), (a, b, c), false)
}

/// The double-format `a x c - b`, rounded once to `precision` under
/// `control`. A NaN in `b` keeps its sign.
///
/// [PPC-Book1 p:113 s:4.6.5.2] fmsub and fmsubs: FRT <- (FRA x FRC) - FRB.
pub fn ppc_msub(
    precision: PpcPrecision,
    control: impl Into<PpcControl>,
    a: u64,
    b: u64,
    c: u64,
) -> PpcResult {
    multiply_add(precision, control.into(), (a, b, c), true)
}

/// [`ppc_madd`] with the rounded result negated. A NaN result keeps its
/// sign.
///
/// [PPC-Book1 p:114 s:4.6.5.2] fnmadd and fnmadds: FRT <- -((FRA x FRC) + FRB); QNaNs propagate with no effect on their sign bit.
/// [PPC-Book1 p:114 s:4.6.5.2] A generated QNaN has sign 0; an SNaN quieted in its place keeps the SNaN's sign.
pub fn ppc_nmadd(
    precision: PpcPrecision,
    control: impl Into<PpcControl>,
    a: u64,
    b: u64,
    c: u64,
) -> PpcResult {
    negate_unless_nan(ppc_madd(precision, control, a, b, c))
}

/// [`ppc_msub`] with the rounded result negated. A NaN result keeps its
/// sign.
///
/// [PPC-Book1 p:114 s:4.6.5.2] fnmsub and fnmsubs: FRT <- -((FRA x FRC) - FRB).
pub fn ppc_nmsub(
    precision: PpcPrecision,
    control: impl Into<PpcControl>,
    a: u64,
    b: u64,
    c: u64,
) -> PpcResult {
    negate_unless_nan(ppc_msub(precision, control, a, b, c))
}

/// Selects double precision for divide or square root on a finite operand outside the single exponent range.
///
/// Facts: `hw.ppu.fp_single_operand_undefined`, `hw.ppu.fp_divsqrt_double_fallback`.
pub fn ppc_div_sqrt_precision(precision: PpcPrecision, operands: &[u64]) -> PpcPrecision {
    if operands.iter().any(|&v| ppc_single_operand_out_of_range(v)) {
        PpcPrecision::Double
    } else {
        precision
    }
}

/// Tests whether a finite nonzero operand has an exponent below -149 or above 127.
/// Facts: `hw.ppu.fp_single_operand_exponent`, `hw.ppu.fp_single_operand_fraction`.
pub(crate) fn ppc_single_operand_out_of_range(bits: u64) -> bool {
    let biased = (bits >> 52 & 0x7FF) as i32;
    if bits & !SIGN == 0 || biased == 0x7FF {
        return false;
    }
    biased == 0 || !SINGLE_OPERAND_EXPONENTS.contains(&(biased - 1023))
}

#[derive(Clone, Copy)]
enum Combine {
    Sum,
    Product,
}

/// Combines `(x, y)` with one rounding, and uses `raw` to select a NaN.
///
/// NaN, invalid and infinity cases take precedence over the single exponent check.
///
/// [PPC-Book1 p:91 s:4.3.2] a NaN operand is the result; a disabled invalid operation gives the generated QNaN.
/// [PPC-Book1 p:97 s:4.4.1] an SNaN operand, infinity minus infinity and infinity times zero are invalid.
fn arith(
    precision: PpcPrecision,
    control: PpcControl,
    combine: Combine,
    raw: (u64, u64),
    (x, y): (u64, u64),
) -> PpcResult {
    let cause = match combine {
        Combine::Sum => ppc_invalid_sum(x, y),
        Combine::Product => ppc_invalid_product(x, y),
    };
    let invalid = PpcInvalid::signaling(&[raw.0, raw.1]).or(cause);
    let status = PpcStatus {
        invalid,
        ..PpcStatus::default()
    };
    if let Some(nan) = ppc_nan_result(Some(raw.0), Some(raw.1), None) {
        return PpcResult { bits: nan, status };
    }
    if invalid.any() {
        return PpcResult {
            bits: PPC_GENERATED_NAN,
            status,
        };
    }
    if let Some(bits) = infinite_result(combine, x, y) {
        return PpcResult { bits, status };
    }
    if precision == PpcPrecision::Single
        && (ppc_single_operand_out_of_range(x) || ppc_single_operand_out_of_range(y))
    {
        return PpcResult {
            bits: PPC_GENERATED_NAN,
            status,
        };
    }
    let (ex, ey) = (finite(x), finite(y));
    let value = match combine {
        Combine::Sum => signed_zero_sum(control.rounding, ex, ey, sum(ex, ey)),
        Combine::Product => product(ex, ey),
    };
    ppc_round(precision, control, value)
}

/// The infinity `combine` gives when an operand is an infinity, or `None`.
/// [`arith`] rejects an invalid operation first, so an infinite sum has
/// one sign and an infinite product has a nonzero factor.
fn infinite_result(combine: Combine, x: u64, y: u64) -> Option<u64> {
    let infinite = |v: u64| v & !SIGN == INFINITY;
    match combine {
        Combine::Sum if infinite(x) => Some(x),
        Combine::Sum if infinite(y) => Some(y),
        Combine::Product if infinite(x) || infinite(y) => Some(INFINITY | ((x ^ y) & SIGN)),
        _ => None,
    }
}

/// `a x c + b`, or `a x c - b` when `subtract`, rounded once.
///
/// The single exponent check covers all three operands after NaN and infinity handling.
///
/// [PPC-Book1 p:92 s:4.3.3] a multiply-add applies the sign rules to the product first, then to the sum.
/// [PPC-Book1 p:113 s:4.6.5.2] the invalid-operation bits are set as if the multiply and the add ran as two instructions.
/// [PPC-Book1 p:97 s:4.4.1] the invalid operations: an SNaN operand, infinity minus infinity, infinity times zero; a disabled invalid operation sets FR and FI to zero.
/// Facts: `hw.ppu.fp_fma_operand_exponent`.
fn multiply_add(
    precision: PpcPrecision,
    control: PpcControl,
    (a, b, c): (u64, u64, u64),
    subtract: bool,
) -> PpcResult {
    let addend = if subtract { b ^ SIGN } else { b };
    let infinite = infinite_product(a, c);
    let invalid = PpcInvalid::signaling(&[a, b, c])
        .or(ppc_invalid_product(a, c))
        .or(ppc_invalid_sum(infinite.unwrap_or(0), addend));
    let status = PpcStatus {
        invalid,
        ..PpcStatus::default()
    };
    if let Some(nan) = ppc_nan_result(Some(a), Some(b), Some(c)) {
        return PpcResult { bits: nan, status };
    }
    if invalid.any() {
        return PpcResult {
            bits: PPC_GENERATED_NAN,
            status,
        };
    }
    if let Some(bits) = infinite.or((addend & !SIGN == INFINITY).then_some(addend)) {
        return PpcResult { bits, status };
    }
    if precision == PpcPrecision::Single
        && [a, b, c].into_iter().any(ppc_single_operand_out_of_range)
    {
        return PpcResult {
            bits: PPC_GENERATED_NAN,
            status,
        };
    }
    let (p, e) = (product(finite(a), finite(c)), finite(addend));
    ppc_round(
        precision,
        control,
        signed_zero_sum(control.rounding, p, e, sum(p, e)),
    )
}

/// The signed infinity `a x c` gives, or `None` when the product is not
/// an infinity.
fn infinite_product(a: u64, c: u64) -> Option<u64> {
    let infinite = |v: u64| v & !SIGN == INFINITY;
    let zero_or_nan = |v: u64| v & !SIGN == 0 || ppc_is_nan(v);
    let product = (infinite(a) && !zero_or_nan(c)) || (infinite(c) && !zero_or_nan(a));
    product.then_some(INFINITY | ((a ^ c) & SIGN))
}

fn negate_unless_nan(result: PpcResult) -> PpcResult {
    if ppc_is_nan(result.bits) {
        return result;
    }
    PpcResult {
        bits: result.bits ^ SIGN,
        ..result
    }
}

/// The exact value of a finite double-format operand.
fn finite(bits: u64) -> Exact {
    match unpack::<Binary64>(Policy::PowerPc, bits).0 {
        Operand::Finite(x) => x,
        _ => Exact::from_parts(bits & SIGN != 0, 0, 0, false),
    }
}
