//! Byte-parity verdicts that `summarize` never writes, refused on load.

use super::*;

/// A verdict, its `per_class_bytes` entries, and the expected refusal.
type Case = (
    ByteParity,
    &'static [(DivergenceClass, u64)],
    CrossRunnerSummaryError,
);

#[test]
fn validate_and_load_refuse_a_byte_parity_verdict_summarize_never_writes() {
    let cases: [Case; 3] = [
        (
            ByteParity::NonSemantic { bytes: 0 },
            &[],
            CrossRunnerSummaryError::ByteParityNonSemanticButZero,
        ),
        (
            ByteParity::Pending {
                non_semantic_bytes: 0,
                identity_bytes: 0,
                unclassified_bytes: 0,
            },
            &[],
            CrossRunnerSummaryError::ByteParityPendingButNothingPending,
        ),
        (
            ByteParity::Pending {
                non_semantic_bytes: 5,
                identity_bytes: 0,
                unclassified_bytes: 0,
            },
            &[(DivergenceClass::ElfHeader, 5)],
            CrossRunnerSummaryError::ByteParityPendingButNothingPending,
        ),
    ];
    for (byte_parity, per_class, expected) in cases {
        let bad = CrossRunnerSummary {
            convergence: Convergence::Yes,
            byte_parity: byte_parity.clone(),
            per_class_bytes: per_class.iter().copied().collect(),
            unclassified_bytes: 0,
            unclassified_runs: Vec::new(),
            lowest_offset_class: None,
            identity: RunIdentity::default(),
            rpcs3_firmware: None,
        };
        assert_eq!(bad.validate(), Err(expected.clone()), "{byte_parity:?}");
        let value = serde_json::to_value(&bad).unwrap();
        let refused = serde_json::from_value::<CrossRunnerSummary>(value).unwrap_err();
        assert_eq!(
            refused.classify(),
            serde_json::error::Category::Data,
            "{byte_parity:?}"
        );
        assert_eq!(refused.to_string(), expected.to_string(), "{byte_parity:?}");
    }
}
