//! The PowerPC reference that the `ppc_*` tests share. It holds three
//! helpers: the definitional rounding with its status bits, the widening
//! of a binary32 pattern to double format, and the exact sum.

use super::oracle::{define, rounds_up};
use super::round_tests::sum;
use crate::format::{Binary32, Binary64, Format};
use crate::operand::{unpack, Operand};
use crate::ppc::{PpcPrecision, PpcResult, PpcStatus};
use crate::round::{round_pack, Exact, Policy, Rounding};

const INF: u64 = 0x7FF0_0000_0000_0000;

/// The binary32 pattern `bits` in double format.
pub(crate) fn widen(bits: u64) -> u64 {
    let sign = (bits >> 31 & 1) << 63;
    match unpack::<Binary32>(Policy::PowerPc, bits).0 {
        Operand::Finite(x) => {
            round_pack::<Binary64>(Policy::PowerPc, Rounding::NearestEven, x).bits
        }
        Operand::Infinity { .. } => sign | INF,
        _ => sign,
    }
}

/// The reference result for the exact value `x` in `precision`.
pub(crate) fn oracle(precision: PpcPrecision, rounding: Rounding, x: Exact) -> PpcResult {
    fn round<F: Format>(rounding: Rounding, x: Exact) -> (u64, PpcStatus) {
        let want = define::<F>(Policy::PowerPc, rounding, x);
        let status = PpcStatus {
            fr: want.flags.overflow || rounds_up::<F>(x, want.bits),
            fi: want.flags.inexact,
            ox: want.flags.overflow,
            ux: want.flags.underflow,
            ..PpcStatus::default()
        };
        (want.bits, status)
    }
    let (bits, status) = match precision {
        PpcPrecision::Double => round::<Binary64>(rounding, x),
        PpcPrecision::Single => {
            let (bits, status) = round::<Binary32>(rounding, x);
            (widen(bits), status)
        }
    };
    PpcResult { bits, status }
}

/// The exact `a + b`, with the sign an exact zero sum takes in `rounding`.
/// Returns `None` when both terms are nonzero and `fits` returns false.
pub(crate) fn exact_sum(
    rounding: Rounding,
    a: Exact,
    b: Exact,
    fits: impl Fn(Exact, Exact) -> bool,
) -> Option<Exact> {
    match (a.significand(), b.significand()) {
        (0, 0) => {}
        (0, _) => return Some(b),
        (_, 0) => return Some(a),
        _ if !fits(a, b) => return None,
        _ => {
            let s = sum(a, b);
            if s.significand() != 0 {
                return Some(s);
            }
        }
    }
    let negative = if a.negative() == b.negative() {
        a.negative()
    } else {
        rounding == Rounding::TowardNegative
    };
    Some(Exact::new(negative, 0, 0).unwrap())
}
