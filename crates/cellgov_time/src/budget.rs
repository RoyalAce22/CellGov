//! Scheduler budgets and execution costs.

use crate::GuestTicks;
use core::fmt;

/// Cost of a unit of work in guest ticks.
///
/// The PPU charges core cycles from its issue model.
/// The SPU charges pipeline cycles at one tick per cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, derive_more::Display)]
#[display("{_0}")]
pub struct InstructionCost(u64);

impl InstructionCost {
    /// No cost.
    pub const ZERO: Self = Self(0);

    /// One tick.
    pub const ONE: Self = Self(1);

    /// Constructs a cost from a tick count.
    #[inline]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Underlying tick count.
    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

impl From<InstructionCost> for GuestTicks {
    #[inline]
    fn from(cost: InstructionCost) -> Self {
        GuestTicks::new(cost.raw())
    }
}

/// Remaining allowance for a step.
///
/// Serialized fixtures store the raw count as a number, as accepted by the CLI's `--budget` option.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(transparent)]
pub struct Budget(u64);

impl Budget {
    /// Budget with no remaining allowance.
    pub const ZERO: Self = Self(0);

    /// Default step allowance of 256 retired instructions.
    pub const DEFAULT_STEP: Self = Self(256);

    /// Constructs a budget from the raw allowance.
    #[inline]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Underlying allowance.
    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }

    /// Whether this budget is fully consumed.
    #[inline]
    pub const fn is_exhausted(self) -> bool {
        self.0 == 0
    }

    /// Attempt to charge `cost` against this budget.
    #[must_use = "try_consume returns the new remainder; assign or pattern-match it"]
    #[inline]
    pub const fn try_consume(self, cost: InstructionCost) -> Consume {
        match self.0.checked_sub(cost.0) {
            Some(v) => Consume::Ok(Self(v)),
            None => Consume::Yield {
                remaining: self,
                shortfall: cost.0 - self.0,
            },
        }
    }

    /// Subtracts the remainder from the initial grant, with a minimum result of zero.
    #[must_use = "consumed_since returns the consumed amount; assign it"]
    #[inline]
    pub const fn consumed_since(self, remaining: Budget) -> InstructionCost {
        InstructionCost(self.0.saturating_sub(remaining.0))
    }
}

impl fmt::Display for Budget {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// Outcome of [`Budget::try_consume`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Consume {
    /// The cost fit. Carries the new remainder.
    Ok(Budget),
    /// The cost did not fit.
    Yield {
        /// Remainder unchanged from before the attempted consume.
        remaining: Budget,
        /// How much the cost exceeded the remainder.
        shortfall: u64,
    },
}

#[cfg(test)]
#[path = "tests/budget_tests.rs"]
mod tests;
