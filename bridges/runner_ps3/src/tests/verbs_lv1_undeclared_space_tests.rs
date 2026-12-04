use super::*;
use crate::ledger::LedgerError;

#[test]
fn an_lv1_peek_is_refused_as_usage_before_it_waits_or_sends_while_a_capture_file_has_no_space() {
    let mut bench = Bench::new();
    let dir = bench
        .scratch
        .join("tests/micro/peeks/lv1_walk/peek/profile");
    std::fs::create_dir_all(&dir).expect("capture dir");
    std::fs::write(
        dir.join("walk.tsv"),
        "address\treads\tagree\tdoubleword\n0x0000000000689d40\t2\tyes\t0x0000000000000000\n",
    )
    .expect("capture");
    let words = [
        "peek",
        "--space",
        "lv1",
        "--width",
        "8",
        "--address",
        "0x689D78",
    ];
    let failure = bench.execute(&words).expect_err("refused");
    assert!(
        matches!(
            &failure.error,
            RunnerPs3Error::Ledger(LedgerError::UndeclaredSpace { file })
                if file == "lv1_walk/peek/profile/walk.tsv"
        ),
        "{}",
        failure.error
    );
    assert_eq!(failure.error.exit_code(), ExitCode::Usage);
    assert_eq!(bench.console.calls, Vec::<String>::new());
    assert!(
        !bench.context.queue.dir().exists(),
        "the peek joined the queue"
    );
}
