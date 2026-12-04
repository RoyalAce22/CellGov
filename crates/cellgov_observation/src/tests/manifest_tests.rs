//! Manifest TOML parsing: full and section-omitted forms, field defaults,
//! outcome-field isomorphism, and the checked-in micro-test manifests.

use super::*;
use strum::VariantArray;

const FULL_MANIFEST: &str = r#"
[test]
name = "mailbox_roundtrip_001"

[cellgov]
scenario = "mailbox_roundtrip"
scenario_args = { command = 66 }
max_steps = 10000

[rpcs3]
binary = "tests/micro/x/spu.elf"
decoder = "interpreter"
timeout_ms = 5000

[observe]
memory_regions = [
  { name = "result", addr = 65536, size = 64 },
]
mailbox_sequences = true
final_hashes = true
event_classes = ["mailbox", "dma", "wakeup"]

[expect]
outcome = "completed"
"#;

#[test]
fn parse_full_manifest() {
    let m = parse(FULL_MANIFEST).expect("parse");
    assert_eq!(m.test.name, "mailbox_roundtrip_001");

    let cg = m.cellgov.unwrap();
    assert_eq!(cg.scenario, "mailbox_roundtrip");
    assert_eq!(cg.max_steps, 10000);
    assert_eq!(
        cg.scenario_args.get("command").and_then(|v| v.as_integer()),
        Some(66)
    );

    let rpcs3 = m.rpcs3.unwrap();
    assert_eq!(rpcs3.binary, "tests/micro/x/spu.elf");
    assert!(matches!(rpcs3.decoder, DecoderField::Interpreter));
    assert_eq!(rpcs3.timeout_ms, 5000);

    assert_eq!(m.observe.memory_regions.len(), 1);
    assert_eq!(m.observe.memory_regions[0].name, "result");
    assert_eq!(m.observe.memory_regions[0].addr, 65536);
    assert_eq!(m.observe.memory_regions[0].size, 64);
    assert!(m.observe.mailbox_sequences);
    assert!(m.observe.final_hashes);
    assert_eq!(m.observe.event_classes, vec!["mailbox", "dma", "wakeup"]);

    assert!(matches!(m.expect.outcome, OutcomeField::Completed));
}

#[test]
fn parse_cellgov_only_manifest() {
    let text = r#"
[test]
name = "cellgov_only"

[cellgov]
scenario = "fairness"

[observe]
memory_regions = []

[expect]
outcome = "completed"
"#;
    let m = parse(text).expect("parse");
    assert!(m.cellgov.is_some());
    assert!(m.rpcs3.is_none());
    assert_eq!(m.cellgov.unwrap().max_steps, 10000);
}

#[test]
fn parse_rpcs3_only_manifest() {
    let text = r#"
[test]
name = "rpcs3_only"

[rpcs3]
binary = "test.elf"
decoder = "llvm"
timeout_ms = 3000

[observe]
memory_regions = []

[expect]
outcome = "completed"
"#;
    let m = parse(text).expect("parse");
    assert!(m.cellgov.is_none());
    assert!(m.rpcs3.is_some());
    let rpcs3 = m.rpcs3.unwrap();
    assert!(matches!(rpcs3.decoder, DecoderField::Llvm));
    assert_eq!(rpcs3.timeout_ms, 3000);
}

#[test]
fn defaults_apply_when_fields_omitted() {
    let text = r#"
[test]
name = "defaults"

[cellgov]
scenario = "isa"

[rpcs3]
binary = "test.elf"

[observe]

[expect]
outcome = "completed"
"#;
    let m = parse(text).expect("parse");
    assert_eq!(m.cellgov.unwrap().max_steps, 10000);
    let rpcs3 = m.rpcs3.unwrap();
    assert!(matches!(rpcs3.decoder, DecoderField::Interpreter));
    assert_eq!(rpcs3.timeout_ms, 5000);
    assert!(m.observe.memory_regions.is_empty());
    assert!(!m.observe.mailbox_sequences);
    assert!(!m.observe.final_hashes);
}

#[test]
fn all_outcome_variants_parse() {
    for (text, expected) in [
        ("completed", "Completed"),
        ("stalled", "Stalled"),
        ("timeout", "Timeout"),
        ("fault", "Fault"),
    ] {
        let toml_text = format!(
            r#"
[test]
name = "outcome_test"
[observe]
[expect]
outcome = "{text}"
"#
        );
        let m = parse(&toml_text).expect("parse");
        let mapped: ObservedOutcome = m.expect.outcome.into();
        assert_eq!(format!("{mapped:?}"), expected);
    }
}

#[test]
fn a_malformed_manifest_is_a_parse_error() {
    const CASES: &[(&str, &str)] = &[
        ("invalid toml", "not valid toml {{{}}}"),
        (
            "missing required field",
            "[test]\n[observe]\n[expect]\noutcome = \"completed\"",
        ),
    ];
    assert_eq!(CASES.len(), 2);
    for &(case, text) in CASES {
        let result = parse(text);
        assert!(
            matches!(result, Err(ManifestError::Parse(_))),
            "{case}: {text:?} -> {result:?}"
        );
    }
}

#[test]
fn outcome_field_and_observed_outcome_are_isomorphic() {
    let field_count = OutcomeField::VARIANTS.len();
    let observed_count = ObservedOutcome::VARIANTS.len();
    assert_eq!(
        field_count, observed_count,
        "OutcomeField has {field_count} variants but ObservedOutcome has {observed_count}; \
         add the missing variant on both sides and a `From` arm",
    );
    for f in OutcomeField::VARIANTS {
        let observed: ObservedOutcome = f.clone().into();
        assert!(
            ObservedOutcome::VARIANTS.contains(&observed),
            "OutcomeField::{f:?} -> {observed:?} is not in ObservedOutcome::VARIANTS",
        );
    }
}

#[test]
fn process_exit_accepts_all_three_spellings() {
    let canonical: OutcomeField = toml::from_str(r#"value = "processexit""#)
        .map(|t: toml::Table| t["value"].clone())
        .and_then(|v| v.try_into())
        .expect("canonical lowercase spelling parses");
    let snake: OutcomeField = toml::from_str(r#"value = "process_exit""#)
        .map(|t: toml::Table| t["value"].clone())
        .and_then(|v| v.try_into())
        .expect("snake_case alias parses");
    let kebab: OutcomeField = toml::from_str(r#"value = "process-exit""#)
        .map(|t: toml::Table| t["value"].clone())
        .and_then(|v| v.try_into())
        .expect("kebab-case alias parses");
    assert_eq!(canonical, OutcomeField::ProcessExit);
    assert_eq!(snake, OutcomeField::ProcessExit);
    assert_eq!(kebab, OutcomeField::ProcessExit);
}

/// Memory regions as (name, size).
type Regions = &'static [(&'static str, u64)];

/// (microtest name, `has_cellgov`, `has_rpcs3`, memory regions).
/// A row with `has_rpcs3` set also expects the interpreter decoder.
const MICROTEST_MANIFESTS: &[(&str, bool, bool, Regions)] = &[
    ("spu_mailbox_write", true, false, &[]),
    ("spu_fixed_value", false, true, &[("result", 8)]),
    (
        "atomic_reservation",
        false,
        true,
        &[("header", 8), ("data", 128)],
    ),
    ("ls_to_shared", false, true, &[("header", 8), ("data", 128)]),
    (
        "barrier_wakeup",
        false,
        true,
        &[("spu0_result", 8), ("spu1_result", 8)],
    ),
];

#[test]
fn committed_microtest_manifests_load_as_recorded() {
    assert_eq!(MICROTEST_MANIFESTS.len(), 5);
    for &(name, has_cellgov, has_rpcs3, regions) in MICROTEST_MANIFESTS {
        let path = cellgov_micro_suite::microtest_dir!(name).join("manifest.toml");
        let m = load(&path).unwrap_or_else(|e| panic!("{name}: load {path:?}: {e:?}"));
        assert_eq!(m.test.name, name, "{name}: [test] name");
        assert_eq!(m.cellgov.is_some(), has_cellgov, "{name}: has_cellgov");
        assert_eq!(m.rpcs3.is_some(), has_rpcs3, "{name}: has_rpcs3");
        if let Some(side) = &m.rpcs3 {
            assert!(
                matches!(side.decoder, DecoderField::Interpreter),
                "{name}: decoder"
            );
        }
        let got: Vec<(&str, u64)> = m
            .observe
            .memory_regions
            .iter()
            .map(|r| (r.name.as_str(), r.size))
            .collect();
        assert_eq!(got, regions, "{name}: memory regions as (name, size)");
    }
}
