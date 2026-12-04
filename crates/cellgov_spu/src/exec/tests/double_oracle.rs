//! The integer IEEE 754 double oracle with the CBE's deviations, shared
//! by the double-precision tests. Each test file keeps the oracle of its
//! own operations.

use cellgov_ps3_abi::hw::spu_fpscr::{fpscr_field, FPSCR_DOUBLE_FIRST, FPSCR_RN_FIRST};

pub(super) const DEFAULT_NAN: u64 = 0x7FF8_0000_0000_0000;

/// A rounding mode by its FPSCR code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Nearest = 0,
    Zero = 1,
    Up = 2,
    Down = 3,
}
pub(super) const MODES: [Mode; 4] = [Mode::Nearest, Mode::Zero, Mode::Up, Mode::Down];

/// The oracle's six flags for one slice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct DFlags {
    pub(super) overflow: bool,
    pub(super) underflow: bool,
    pub(super) inexact: bool,
    pub(super) invalid: bool,
    pub(super) nan: bool,
    pub(super) denormal: bool,
}

/// A 256-bit magnitude, `hi` the upper half.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct U256 {
    hi: u128,
    lo: u128,
}

impl U256 {
    pub(super) fn from(x: u128) -> Self {
        U256 { hi: 0, lo: x }
    }
    pub(super) fn shl(self, n: u32) -> Self {
        match n {
            0 => self,
            1..=127 => U256 {
                hi: self.hi << n | self.lo >> (128 - n),
                lo: self.lo << n,
            },
            _ => U256 {
                hi: self.lo << (n - 128),
                lo: 0,
            },
        }
    }
    pub(super) fn add(self, o: Self) -> Self {
        let (lo, carry) = self.lo.overflowing_add(o.lo);
        U256 {
            hi: self.hi + o.hi + u128::from(carry),
            lo,
        }
    }
    pub(super) fn sub(self, o: Self) -> Self {
        let (lo, borrow) = self.lo.overflowing_sub(o.lo);
        U256 {
            hi: self.hi - o.hi - u128::from(borrow),
            lo,
        }
    }
    pub(super) fn is_zero(self) -> bool {
        self.hi == 0 && self.lo == 0
    }
    /// The index of the top set bit.
    fn top(self) -> i32 {
        if self.hi != 0 {
            255 - self.hi.leading_zeros() as i32
        } else {
            127 - self.lo.leading_zeros() as i32
        }
    }
    fn bit(self, i: u32) -> bool {
        if i >= 128 {
            self.hi >> (i - 128) & 1 == 1
        } else {
            self.lo >> i & 1 == 1
        }
    }
    /// Any bit below `n` set.
    fn any_below(self, n: u32) -> bool {
        match n {
            0 => false,
            1..=127 => self.lo & ((1 << n) - 1) != 0,
            128 => self.lo != 0,
            _ => self.lo != 0 || self.hi & ((1u128 << (n - 128)) - 1) != 0,
        }
    }
    /// `self >> n`, which the caller knows fits in 128 bits.
    fn shr_small(self, n: u32) -> u128 {
        match n {
            0 => self.lo,
            1..=127 => self.lo >> n | self.hi << (128 - n),
            128..=255 => self.hi >> (n - 128),
            _ => 0,
        }
    }
}

/// A decoded double, a denormal already read as a zero of its sign.
#[derive(Debug, Clone, Copy)]
pub(super) enum Val {
    Zero(bool),
    Fin { neg: bool, mag: u128, exp: i32 },
    Inf(bool),
    NaN { quiet: bool },
}

impl Val {
    pub(super) fn neg(self) -> bool {
        match self {
            Val::Zero(n) | Val::Inf(n) => n,
            Val::Fin { neg, .. } => neg,
            Val::NaN { .. } => false,
        }
    }
    pub(super) fn negated(self) -> Val {
        match self {
            Val::Zero(n) => Val::Zero(!n),
            Val::Inf(n) => Val::Inf(!n),
            Val::Fin { neg, mag, exp } => Val::Fin {
                neg: !neg,
                mag,
                exp,
            },
            nan => nan,
        }
    }
}

/// [SPU-ISA p:199 s:9.2.2] a denormal operand reads as zero and sets DENORM; a NaN operand sets NaN.
pub(super) fn decode(bits: u64, flags: &mut DFlags) -> Val {
    let neg = bits >> 63 == 1;
    let e = (bits >> 52 & 0x7FF) as i32;
    let f = bits & ((1 << 52) - 1);
    match e {
        0 => {
            flags.denormal |= f != 0;
            Val::Zero(neg)
        }
        0x7FF if f == 0 => Val::Inf(neg),
        0x7FF => {
            flags.nan = true;
            Val::NaN {
                quiet: f >> 51 == 1,
            }
        }
        _ => Val::Fin {
            neg,
            mag: u128::from(f | 1 << 52),
            exp: e - 1075,
        },
    }
}

/// Rounds `(-1)^neg * (mag + s) * 2^exp`, where `s` is in (0, 1) when
/// `sticky`, to a double in `mode`.
///
/// [SPU-ISA p:199 s:9.2.2] UNF is a tiny result before rounding that is also inexact.
pub(super) fn round(neg: bool, mag: U256, exp: i32, sticky: bool, mode: Mode) -> (u64, DFlags) {
    let sign = u64::from(neg) << 63;
    let binade = exp + mag.top();
    let tiny = binade < -1022;
    let lsb = binade.max(-1022) - 52;
    let (mut kept, guard, lower) = if exp >= lsb {
        (mag.shl((exp - lsb) as u32).lo, false, false)
    } else {
        let d = (lsb - exp) as u32;
        if d > 256 {
            (0, false, !mag.is_zero())
        } else {
            (mag.shr_small(d), mag.bit(d - 1), mag.any_below(d - 1))
        }
    };
    let lower = lower || sticky;
    let inexact = guard || lower;
    let up = match mode {
        Mode::Nearest => guard && (lower || kept & 1 == 1),
        Mode::Zero => false,
        Mode::Up => inexact && !neg,
        Mode::Down => inexact && neg,
    };
    kept += u128::from(up);
    let mut biased = binade + 1023;
    if !tiny && kept >> 53 != 0 {
        kept >>= 1;
        biased += 1;
    }
    let flags = DFlags {
        inexact,
        underflow: tiny && inexact,
        ..DFlags::default()
    };
    if !tiny && biased >= 0x7FF {
        let to_max = match mode {
            Mode::Nearest => false,
            Mode::Zero => true,
            Mode::Up => neg,
            Mode::Down => !neg,
        };
        let bits = if to_max {
            0x7FEF_FFFF_FFFF_FFFF
        } else {
            0x7FF0_0000_0000_0000
        };
        return (
            sign | bits,
            DFlags {
                overflow: true,
                inexact: true,
                ..flags
            },
        );
    }
    let field = if tiny {
        // A carry into bit 52 is the smallest normal, which this encodes.
        kept as u64
    } else {
        (biased as u64) << 52 | (kept as u64 & ((1 << 52) - 1))
    };
    (sign | field, flags)
}

/// The FPSCR bits two slices of oracle flags set.
pub(super) fn fpscr_of(flags: [DFlags; 2]) -> u128 {
    FPSCR_DOUBLE_FIRST
        .into_iter()
        .zip(flags)
        .fold(0, |fpscr, (first, f)| {
            [
                f.overflow,
                f.underflow,
                f.inexact,
                f.invalid,
                f.nan,
                f.denormal,
            ]
            .into_iter()
            .enumerate()
            .filter(|(_, set)| *set)
            .fold(fpscr, |fpscr, (offset, _)| {
                fpscr | fpscr_field(first + offset as u32, 1)
            })
        })
}

/// The FPSCR holding `modes` in RN0 and RN1.
pub(super) fn rounding_fields(modes: [Mode; 2]) -> u128 {
    FPSCR_RN_FIRST
        .into_iter()
        .zip(modes)
        .fold(0, |fpscr, (first, mode)| {
            fpscr | (mode as u128) << (128 - first - 2)
        })
}
