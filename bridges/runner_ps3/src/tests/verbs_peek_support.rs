//! The two outcomes a peek test asserts: the peek reaches the console, or
//! the ledger refuses it before it waits in the queue or sends a request.

use super::*;
use crate::ledger::LedgerError;

/// `peek --space lv1 --width 8 --address <address>`.
pub(super) fn lv1_peek(address: &str) -> [&str; 7] {
    [
        "peek",
        "--space",
        "lv1",
        "--width",
        "8",
        "--address",
        address,
    ]
}

/// Run `words` and assert that no ledger refusal stopped them and that
/// they sent at least one request to the console.
pub(super) fn assert_reaches_console(bench: &mut Bench, words: &[&str]) {
    if let Err(failure) = &bench.execute(words) {
        assert!(
            !matches!(failure.error, RunnerPs3Error::Ledger(_)),
            "{words:?}: {}",
            failure.error
        );
    }
    assert!(
        !bench.console.calls.is_empty(),
        "{words:?}: the peek never reached the console"
    );
}

/// Run `words` and assert that the ledger refused them with an error
/// `refusal` accepts, before they joined the queue or sent a request.
/// Returns the failure for any further check.
pub(super) fn assert_refused_before_console(
    bench: &mut Bench,
    words: &[&str],
    refusal: impl Fn(&LedgerError) -> bool,
) -> Box<Failure> {
    let failure = bench
        .execute(words)
        .expect_err(&format!("{words:?}: refused"));
    assert!(
        matches!(&failure.error, RunnerPs3Error::Ledger(error) if refusal(error)),
        "{words:?}: {}",
        failure.error
    );
    assert_eq!(
        bench.console.calls,
        Vec::<String>::new(),
        "{words:?}: the peek sent a request"
    );
    assert!(
        !bench.context.queue.dir().exists(),
        "{words:?}: the peek joined the queue"
    );
    failure
}
