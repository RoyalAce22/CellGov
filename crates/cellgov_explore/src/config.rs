//! Exploration bounds.

/// [`ExplorationConfig::max_schedules`] where the caller names none.
pub const DEFAULT_MAX_SCHEDULES: usize = 256;

/// [`ExplorationConfig::max_steps_per_run`] where the caller names none.
pub const DEFAULT_MAX_STEPS_PER_RUN: usize = 10_000;

/// Upper bounds on an exploration run.
///
/// A run past either bound reports `OutcomeClass::Inconclusive` unless
/// it observed a divergence.
#[derive(Debug, Clone)]
pub struct ExplorationConfig {
    /// Maximum number of alternates beyond the baseline.
    ///
    /// For optimal exploration, the baseline and alternates cover at most
    /// `max_schedules + 1` classes.
    pub max_schedules: usize,
    /// Maximum runtime steps per individual replay.
    pub max_steps_per_run: usize,
}

impl Default for ExplorationConfig {
    fn default() -> Self {
        Self {
            max_schedules: DEFAULT_MAX_SCHEDULES,
            max_steps_per_run: DEFAULT_MAX_STEPS_PER_RUN,
        }
    }
}

#[cfg(test)]
#[path = "tests/config_tests.rs"]
mod tests;
