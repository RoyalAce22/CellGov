use super::*;

#[test]
fn poll_budget_rounds_the_timeout_up_to_whole_polls() {
    assert_eq!(poll_budget(1000, 300).ok(), Some(4));
    assert_eq!(poll_budget(900, 300).ok(), Some(3));
}

#[test]
fn poll_budget_makes_at_least_one_poll() {
    assert_eq!(poll_budget(0, 300).ok(), Some(1));
}

#[test]
fn poll_budget_rounds_up_without_overflow_at_the_largest_timeout() {
    assert_eq!(poll_budget(u64::MAX, 2).ok(), Some(u64::MAX / 2 + 1));
    assert_eq!(poll_budget(u64::MAX, 1).ok(), Some(u64::MAX));
    assert_eq!(poll_budget(1, u64::MAX).ok(), Some(1));
}

#[test]
fn poll_budget_refuses_a_zero_interval_as_usage() {
    match poll_budget(1000, 0) {
        Err(RunnerPs3Error::Usage(message)) => {
            assert_eq!(message, "--poll-ms must be greater than zero");
        }
        other => panic!("expected a usage refusal, got {other:?}"),
    }
}
