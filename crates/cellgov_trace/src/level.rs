//! Categories that filter trace records.

/// Category of a structured trace record.
///
/// Each discriminant indexes a bit in the writer's eight-bit level filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum TraceLevel {
    /// Scheduler decisions: select, grant, block, wake, finish.
    #[default]
    Scheduling = 0,
    /// Effect emission and per-effect lifecycle.
    Effects = 1,
    /// Commit pipeline activity.
    Commits = 2,
    /// State-hash checkpoints used for replay comparison, and the
    /// per-step records a comparison locates against them.
    Hashes = 3,
}

#[cfg(test)]
#[path = "tests/level_tests.rs"]
mod tests;
