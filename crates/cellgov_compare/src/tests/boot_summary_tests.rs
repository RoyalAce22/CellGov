//! BootSummary checkpoint/outcome pairing guards and structural JSON shape per checkpoint kind.

use super::*;

const PC_ADDR: u64 = 0x10381ce8;

fn pc_checkpoint() -> CheckpointKind {
    CheckpointKind::Pc {
        addr: GuestAddr::new(PC_ADDR),
    }
}

#[test]
fn every_summary_round_trips() {
    use BootOutcome as O;
    use CheckpointKind as K;
    #[rustfmt::skip]
    let cases: [(&str, CheckpointKind, BootOutcome, u64, Budget); 8] = [
        ("process exit", K::ProcessExit, O::ProcessExit, 195_312, Budget::new(256)),
        ("first rsx write", K::FirstRsxWrite, O::RsxWriteCheckpoint, 14_352_589, Budget::new(256)),
        ("pc payload", pc_checkpoint(), O::PcReached(PC_ADDR), 1, Budget::new(1)),
        ("fault", K::FirstRsxWrite, O::Fault, 100, Budget::new(256)),
        ("max steps", K::ProcessExit, O::MaxSteps, 500, Budget::new(256)),
        ("time overflow", K::FirstRsxWrite, O::TimeOverflow, 7, Budget::new(256)),
        ("zero steps", pc_checkpoint(), O::PcReached(PC_ADDR), 0, Budget::new(1)),
        ("zero budget", K::ProcessExit, O::ProcessExit, 10, Budget::ZERO),
    ];
    let total = cases.len();
    let mut failures = Vec::new();
    for (name, checkpoint, outcome, steps, budget) in cases {
        let inputs = format!("{checkpoint:?}, {outcome:?}, steps {steps}, budget {budget:?}");
        let summary = match BootSummary::new(checkpoint, outcome, steps, budget) {
            Ok(summary) => summary,
            Err(err) => {
                failures.push(format!("case {name} ({inputs}): new refused: {err:?}"));
                continue;
            }
        };
        let json = serde_json::to_string_pretty(&summary).unwrap();
        match serde_json::from_str::<BootSummary>(&json) {
            Ok(parsed) if parsed == summary => {}
            Ok(parsed) => failures.push(format!(
                "case {name} ({inputs}): parsed {parsed:?}, expected {summary:?}"
            )),
            Err(err) => failures.push(format!("case {name} ({inputs}): parse failed: {err}")),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {total} rows failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn pc_outcome_with_non_pc_checkpoint_rejected() {
    let err = BootSummary::new(
        CheckpointKind::ProcessExit,
        BootOutcome::PcReached(0x10381ce8),
        1,
        Budget::new(1),
    )
    .unwrap_err();
    assert!(
        matches!(err, BootSummaryError::PcReachedWithoutPcCheckpoint { .. }),
        "got {err:?}"
    );
}

#[test]
fn rsx_write_outcome_with_non_rsx_checkpoint_rejected() {
    let err = BootSummary::new(
        CheckpointKind::ProcessExit,
        BootOutcome::RsxWriteCheckpoint,
        1,
        Budget::new(1),
    )
    .unwrap_err();
    assert!(
        matches!(
            err,
            BootSummaryError::RsxWriteOutcomeWithoutRsxCheckpoint { .. }
        ),
        "got {err:?}"
    );
}

#[test]
fn pc_outcome_address_mismatch_rejected() {
    let err = BootSummary::new(
        CheckpointKind::Pc {
            addr: GuestAddr::new(0x10381ce8),
        },
        BootOutcome::PcReached(0xdeadbeef),
        1,
        Budget::new(1),
    )
    .unwrap_err();
    let BootSummaryError::PcAddressMismatch {
        checkpoint,
        outcome,
    } = err
    else {
        panic!("expected PcAddressMismatch, got {err:?}");
    };
    assert_eq!(checkpoint, GuestAddr::new(0x10381ce8));
    assert_eq!(outcome, GuestAddr::new(0xdeadbeef));
}

#[test]
fn deserialize_rejects_invalid_pair() {
    let json = r#"{
        "checkpoint": { "kind": "process_exit" },
        "outcome": "RsxWriteCheckpoint",
        "steps": 1,
        "budget": 1
    }"#;
    let res: Result<BootSummary, _> = serde_json::from_str(json);
    let err = res.expect_err("deserialize must reject mismatched checkpoint/outcome");
    assert!(err.is_data());
    let message = err.to_string();
    assert_eq!(
        message.split(" at line ").next().unwrap_or_default(),
        BootSummaryError::RsxWriteOutcomeWithoutRsxCheckpoint {
            checkpoint: CheckpointKind::ProcessExit,
        }
        .to_string()
    );
}

#[test]
fn insns_overflow_rejected() {
    let err = BootSummary::new(
        CheckpointKind::ProcessExit,
        BootOutcome::ProcessExit,
        u64::MAX,
        Budget::new(2),
    )
    .unwrap_err();
    assert!(matches!(err, BootSummaryError::InsnsOverflow { .. }));
}

#[test]
fn insns_method_matches_steps_times_budget() {
    let s = BootSummary::new(
        CheckpointKind::FirstRsxWrite,
        BootOutcome::RsxWriteCheckpoint,
        14_352_589,
        Budget::new(256),
    )
    .unwrap();
    assert_eq!(s.insns(), 14_352_589u64 * 256);
}

fn summary_json(s: &BootSummary) -> serde_json::Value {
    serde_json::from_str(&serde_json::to_string(s).unwrap()).unwrap()
}

#[test]
fn json_shape_is_structural_per_checkpoint() {
    use serde_json::json;
    use BootOutcome as O;
    use CheckpointKind as K;
    #[rustfmt::skip]
    let cases: [(&str, CheckpointKind, BootOutcome, u64, u64, &str, serde_json::Value); 3] = [
        ("process exit", K::ProcessExit, O::ProcessExit, 195_312, 256,
            "process_exit", json!("ProcessExit")),
        ("first rsx write", K::FirstRsxWrite, O::RsxWriteCheckpoint, 14_352_589, 256,
            "first_rsx_write", json!("RsxWriteCheckpoint")),
        ("pc payload", pc_checkpoint(), O::PcReached(PC_ADDR), 1, 1,
            "pc", json!({ "PcReached": PC_ADDR })),
    ];
    let total = cases.len();
    let mut failures = Vec::new();
    for (name, checkpoint, outcome, steps, budget, kind, outcome_json) in cases {
        let inputs = format!("{checkpoint:?}, {outcome:?}, steps {steps}, budget {budget}");
        let summary = BootSummary::new(checkpoint, outcome, steps, Budget::new(budget))
            .unwrap_or_else(|err| panic!("case {name} ({inputs}): new refused: {err:?}"));
        let v = summary_json(&summary);
        let expected = [
            ("/checkpoint/kind", json!(kind)),
            ("/outcome", outcome_json),
            ("/steps", json!(steps)),
            ("/budget", json!(budget)),
        ];
        for (key, want) in expected {
            let got = v.pointer(key).unwrap_or(&serde_json::Value::Null);
            if *got != want {
                failures.push(format!(
                    "case {name} ({summary:?}): {key} is {got}, expected {want}"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} mismatches over {total} rows:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn json_shape_pc_payload_carries_addr_and_omits_insns() {
    let s = BootSummary::new(
        pc_checkpoint(),
        BootOutcome::PcReached(PC_ADDR),
        1,
        Budget::new(1),
    )
    .unwrap();
    let v = summary_json(&s);
    assert_eq!(v["checkpoint"]["addr"], serde_json::json!(PC_ADDR));
    assert!(v.get("insns").is_none(), "insns is not a serialized field");
}

#[test]
fn checkpoint_kind_variant_json_keys_are_stable() {
    let pe = serde_json::to_value(CheckpointKind::ProcessExit).unwrap();
    let rsx = serde_json::to_value(CheckpointKind::FirstRsxWrite).unwrap();
    let pc = serde_json::to_value(CheckpointKind::Pc {
        addr: GuestAddr::new(0x1234),
    })
    .unwrap();
    assert_eq!(pe["kind"], "process_exit");
    assert_eq!(rsx["kind"], "first_rsx_write");
    assert_eq!(pc["kind"], "pc");
    assert_eq!(pc["addr"], serde_json::json!(0x1234u64));
}
