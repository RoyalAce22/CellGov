//! Console-identity bytes in byte parity: their own counter, never
//! non-semantic.

use super::*;
use crate::observation::{NamedMemoryRegion, Observation, ObservationMetadata};
use crate::observation_compare::compare_observations;

fn obs(runner: &str, data: Vec<u8>) -> Observation {
    Observation {
        outcome: ObservedOutcome::Completed,
        memory_regions: vec![NamedMemoryRegion {
            name: "data".to_string(),
            addr: 0x80000,
            data,
        }],
        events: Vec::new(),
        state_hashes: None,
        metadata: ObservationMetadata {
            runner: runner.to_string(),
            steps: Some(1),
        },
        tty_log: Vec::new(),
        identity: RunIdentity::default(),
        runner_firmware: None,
    }
}

/// Two divergent runs in one region: 1 byte at offset 0 and 6 bytes at
/// offset 4.
fn summarize_two_runs(first: DivergenceClass, second: DivergenceClass) -> CrossRunnerSummary {
    let a = obs("cellgov", vec![0u8; 16]);
    let mut b_data = vec![0u8; 16];
    b_data[0] = 1;
    b_data[4..10].fill(0xAA);
    let b = obs("rpcs3", b_data);
    summarize(&compare_observations(&a, &b), &[first, second])
}

fn converged(byte_parity: ByteParity, per_class: &[(DivergenceClass, u64)]) -> CrossRunnerSummary {
    CrossRunnerSummary {
        convergence: Convergence::Yes,
        byte_parity,
        per_class_bytes: per_class.iter().copied().collect(),
        unclassified_bytes: 0,
        unclassified_runs: Vec::new(),
        lowest_offset_class: None,
        identity: RunIdentity::default(),
        rpcs3_firmware: None,
    }
}

#[test]
fn identity_bytes_with_no_unclassified_bytes_yield_pending_with_their_own_count() {
    let s = summarize_two_runs(DivergenceClass::ElfHeader, DivergenceClass::Identity);
    assert_eq!(
        s.byte_parity,
        ByteParity::Pending {
            non_semantic_bytes: 1,
            identity_bytes: 6,
            unclassified_bytes: 0,
        }
    );
    assert_eq!(
        s.display_matrix_columns().1,
        "1 non-semantic + 6 identity + 0 pending"
    );
    assert_eq!(s.validate(), Ok(()));
}

#[test]
fn pending_display_omits_a_zero_identity_count() {
    let parity = ByteParity::Pending {
        non_semantic_bytes: 953,
        identity_bytes: 0,
        unclassified_bytes: 7,
    };
    assert_eq!(parity.to_string(), "953 non-semantic + 7 pending");
}

#[test]
fn validate_rejects_non_semantic_with_identity_present() {
    let bad = converged(
        ByteParity::NonSemantic { bytes: 1 },
        &[
            (DivergenceClass::ElfHeader, 1),
            (DivergenceClass::Identity, 6),
        ],
    );
    assert_eq!(
        bad.validate(),
        Err(CrossRunnerSummaryError::ByteParityNonSemanticButIdentityNonZero)
    );
}

#[test]
fn validate_rejects_equivalent_with_identity_present() {
    let bad = converged(ByteParity::Equivalent, &[(DivergenceClass::Identity, 6)]);
    assert_eq!(
        bad.validate(),
        Err(CrossRunnerSummaryError::ByteParityEquivalentButTotalsNonZero)
    );
}

#[test]
fn a_non_semantic_total_past_u64_max_is_refused_on_load() {
    let bad = converged(
        ByteParity::NonSemantic { bytes: 0 },
        &[
            (DivergenceClass::ElfHeader, u64::MAX),
            (DivergenceClass::HleOpdSlot, 1),
        ],
    );
    assert_eq!(
        bad.validate(),
        Err(CrossRunnerSummaryError::ByteParityTotalOverflow)
    );
    let value = serde_json::to_value(&bad).unwrap();
    let refused = serde_json::from_value::<CrossRunnerSummary>(value).unwrap_err();
    assert!(
        refused.to_string().starts_with("per_class_bytes entries"),
        "{refused}"
    );
}

#[test]
fn validate_rejects_pending_identity_disagreement() {
    let bad = converged(
        ByteParity::Pending {
            non_semantic_bytes: 1,
            identity_bytes: 2,
            unclassified_bytes: 0,
        },
        &[
            (DivergenceClass::ElfHeader, 1),
            (DivergenceClass::Identity, 6),
        ],
    );
    assert_eq!(
        bad.validate(),
        Err(CrossRunnerSummaryError::ByteParityPendingIdentityMismatch {
            variant: 2,
            computed: 6,
        })
    );
}

#[test]
fn a_pending_byte_parity_without_an_identity_count_is_refused() {
    let s = summarize_two_runs(DivergenceClass::ElfHeader, DivergenceClass::Identity);
    let mut value = serde_json::to_value(&s).unwrap();
    assert_eq!(value["byte_parity"]["identity_bytes"], serde_json::json!(6));
    value["byte_parity"]
        .as_object_mut()
        .unwrap()
        .remove("identity_bytes");
    let refused = serde_json::from_value::<CrossRunnerSummary>(value).unwrap_err();
    assert!(
        refused
            .to_string()
            .starts_with("missing field `identity_bytes`"),
        "{refused}"
    );
}
