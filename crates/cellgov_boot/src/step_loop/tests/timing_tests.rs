//! Untracked-time computation from loop and per-bucket durations.

use super::*;
use std::time::Duration;

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// One `compute_untracked` case: name, loop, step, commit and coverage
/// durations, expected result.
type UntrackedCase = (&'static str, [Duration; 4], Result<Duration, Duration>);

const UNTRACKED_CASES: &[UntrackedCase] = &[
    (
        "untracked is the loop minus the tracked sum",
        [ms(100), ms(40), ms(20), ms(10)],
        Ok(ms(30)),
    ),
    (
        "untracked is zero when the buckets fill the loop",
        [ms(100), ms(60), ms(30), ms(10)],
        Ok(Duration::ZERO),
    ),
    (
        "tracked over the loop reports the excess",
        [ms(100), ms(60), ms(30), ms(25)],
        Err(ms(15)),
    ),
    (
        "a zero loop with zero buckets is zero",
        [Duration::ZERO; 4],
        Ok(Duration::ZERO),
    ),
    (
        "the tracked sum saturates at Duration::MAX and the excess is reported",
        [ms(100), Duration::MAX, ms(1), ms(1)],
        Err(Duration::MAX.saturating_sub(ms(100))),
    ),
];

#[test]
fn compute_untracked_matches_each_case() {
    assert_eq!(UNTRACKED_CASES.len(), 5);
    for &(name, [t_loop, step, commit, coverage], expected) in UNTRACKED_CASES {
        assert_eq!(
            compute_untracked(t_loop, step, commit, coverage),
            expected,
            "case `{name}`: loop {t_loop:?}, step {step:?}, commit {commit:?}, coverage {coverage:?}"
        );
    }
}
