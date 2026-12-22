//! Scheduler for per-step choices with a lowest-clock fallback.

use cellgov_core::{LowestClockScheduler, Scheduler, UnitRegistry};
use cellgov_event::UnitId;
use cellgov_exec::UnitStatus;

/// Scheduler that honors each prescribed unit when it can run.
pub struct PrescribedScheduler {
    overrides: Vec<Option<UnitId>>,
    step: usize,
    fallback: LowestClockScheduler,
}

impl PrescribedScheduler {
    /// Create a scheduler with per-step overrides; `None` at index `i`
    /// defers step `i` to the lowest-clock fallback.
    pub fn new(overrides: Vec<Option<UnitId>>) -> Self {
        Self {
            overrides,
            step: 0,
            fallback: LowestClockScheduler::new(),
        }
    }

    /// Force `choice` on the first scheduling decision, then fall
    /// back to the lowest-clock rule.
    pub fn single_choice(choice: UnitId) -> Self {
        Self::new(vec![Some(choice)])
    }
}

impl Scheduler for PrescribedScheduler {
    fn select_next(&mut self, registry: &UnitRegistry) -> Option<UnitId> {
        let override_for_step = self.overrides.get(self.step).copied().flatten();
        if let Some(uid) = override_for_step {
            if registry.effective_status(uid) == Some(UnitStatus::Runnable) {
                self.step += 1;
                return Some(uid);
            }
        }
        let picked = self.fallback.select_next(registry);
        // If no unit is runnable, `Runtime::step` can warp and ask again at the same
        // cursor.
        if picked.is_some() {
            self.step += 1;
        }
        picked
    }
}

#[cfg(test)]
#[path = "tests/prescribed_tests.rs"]
mod tests;
