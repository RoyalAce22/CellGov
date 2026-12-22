//! Exercises classifier, formatter and summary guards with divergent
//! synthetic observations.
//!
//! The fixture must contain divergent bytes to reach the guards.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: unwrap panics on unexpected failure are the right behavior"
)]

use cellgov_compare::{
    classify, compare_observations, format_observation_compare_human, summarize, ByteDivergence,
    ClassifierContext, DivergenceClass, NamedMemoryRegion, Observation, ObservationMetadata,
    ObservedOutcome, RegionPairOutcome, CODE_REGION_NAME, ELF_HEADER_SIZE,
};

/// Builds a pair with three divergent runs in two regions.
///
/// `ClassifierContext::from_observation` requires at least `ELF_HEADER_SIZE` bytes in `code`.
fn synthetic_divergent_pair() -> (Observation, Observation) {
    let mut a_code = vec![0u8; ELF_HEADER_SIZE];
    let mut b_code = vec![0u8; ELF_HEADER_SIZE];
    // Run 1: 4 bytes at offset 8.
    a_code[8..12].copy_from_slice(&[0xAA, 0xAA, 0xAA, 0xAA]);
    b_code[8..12].copy_from_slice(&[0xBB, 0xBB, 0xBB, 0xBB]);
    // Run 2: 2 bytes at offset 32.
    a_code[32] = 0x11;
    a_code[33] = 0x22;
    b_code[32] = 0x33;
    b_code[33] = 0x44;

    let mut a_scratch = vec![0u8; 16];
    let mut b_scratch = vec![0u8; 16];
    // Run 3: 1 byte at offset 4.
    a_scratch[4] = 0xCC;
    b_scratch[4] = 0xDD;

    let regions_a = vec![
        NamedMemoryRegion {
            name: CODE_REGION_NAME.into(),
            addr: 0x0001_0000,
            data: a_code,
        },
        NamedMemoryRegion {
            name: "scratch".into(),
            addr: 0x0002_0000,
            data: a_scratch,
        },
    ];
    let regions_b = vec![
        NamedMemoryRegion {
            name: CODE_REGION_NAME.into(),
            addr: 0x0001_0000,
            data: b_code,
        },
        NamedMemoryRegion {
            name: "scratch".into(),
            addr: 0x0002_0000,
            data: b_scratch,
        },
    ];
    let make = |regions: Vec<NamedMemoryRegion>, runner: &str| Observation {
        outcome: ObservedOutcome::Completed,
        memory_regions: regions,
        events: Vec::new(),
        state_hashes: None,
        metadata: ObservationMetadata {
            runner: runner.into(),
            steps: None,
        },
        tty_log: Vec::new(),
        identity: cellgov_compare::RunIdentity::default(),
        runner_firmware: None,
    };
    (
        make(regions_a, "synthetic-a"),
        make(regions_b, "synthetic-b"),
    )
}

#[test]
fn divergence_classifier_cluster_fires_on_synthetic_pair() {
    let (a, b) = synthetic_divergent_pair();

    let result = compare_observations(&a, &b);

    let formatted = format_observation_compare_human(&result);
    assert!(
        !formatted.is_empty(),
        "format_observation_compare_human returned empty on a divergent pair; \
         the DIVERGE-emit branch is no longer wired"
    );

    // Producer output: every ByteDivergence carries length > 0 per
    // collect_byte_divergences' invariant.
    let mut byte_divs: Vec<(&str, u64, &ByteDivergence)> = Vec::new();
    for pair in &result.region_compare.pairs {
        if let RegionPairOutcome::ByteDivergence {
            name, addr, bytes, ..
        } = pair
        {
            for div in bytes {
                byte_divs.push((name.as_str(), *addr, div));
            }
        }
    }
    assert!(
        !byte_divs.is_empty(),
        "synthetic divergent pair produced zero ByteDivergence runs; \
         compare_observations no longer reaches the byte-divergence emit branch"
    );
    assert!(
        byte_divs.len() >= 2,
        "synthetic pair must produce >=2 runs across the two regions so \
         summarize's lowest-offset non-overlap guard at summary.rs:486 is exercised; \
         observed only {}",
        byte_divs.len()
    );

    let ctx = ClassifierContext::from_observation(&a)
        .expect("synthetic 'code' region is well-formed and large enough");
    let region_data = |obs: &'static str, name: &str| -> Vec<u8> {
        let o = if obs == "a" { &a } else { &b };
        o.memory_regions
            .iter()
            .find(|r| r.name == name)
            .map(|r| r.data.clone())
            .expect("divergent pair region present in both observations")
    };
    let classes: Vec<DivergenceClass> = byte_divs
        .iter()
        .map(|(name, addr, div)| {
            classify(
                div,
                *addr,
                &ctx,
                &region_data("a", name),
                &region_data("b", name),
            )
        })
        .collect();
    assert_eq!(classes.len(), byte_divs.len());

    // Summarize: feeds the classes into the lowest-offset non-overlap
    // guard. Structural exercise only; the output's contents are not
    // asserted on (this is a liveness test, not a snapshot).
    let _ = summarize(&result, &classes);
}

#[test]
fn synthetic_pair_is_constructed_divergent_not_identical() {
    let (a, b) = synthetic_divergent_pair();
    assert_ne!(
        a, b,
        "synthetic_divergent_pair returned identical observations -- \
         the liveness gate would pass vacuously"
    );
    assert!(
        a.memory_regions
            .iter()
            .any(|r| r.name == CODE_REGION_NAME && r.data.len() >= ELF_HEADER_SIZE),
        "synthetic_divergent_pair must include a 'code' region of >=ELF_HEADER_SIZE so \
         ClassifierContext::from_observation succeeds"
    );
}
