use super::*;

fn report() -> FuzzReport {
    FuzzReport::new(
        FuzzTarget::PpuInstruction,
        7,
        GenerationStrategy::Structured,
        RetentionConfig::default(),
        1,
        1,
    )
}

#[test]
fn panic_presentation_does_not_change_semantic_identity() {
    let mut left = report();
    let mut right = report();

    left.record_target_panic(
        CheckIdentity::PpuDecoder,
        None,
        vec![0],
        3,
        TargetPanicPayload::StaticStr("first wording".to_owned()),
    )
    .unwrap();
    right
        .record_target_panic(
            CheckIdentity::PpuDecoder,
            None,
            vec![0],
            3,
            TargetPanicPayload::String("second wording".to_owned()),
        )
        .unwrap();

    assert_eq!(left.findings[0].fingerprint, right.findings[0].fingerprint);
    assert_ne!(
        left.findings[0].panic_payload,
        right.findings[0].panic_payload
    );
}
