//! Console profiles: the tracked file, the hard-field check, soft fields
//! that never refuse, the refusal that names another satisfied profile,
//! and the load-time refusals.

use std::path::Path;

use super::*;

const PROFILES: &str = r#"
reference = "fixture-cex"

[load]
hot_c = 80
cool_c = 72
hdd_floor_mib = 1024
wait_poll_s = 15
wait_limit_s = 1800

[profile.fixture-cex]
models = ["CECH-20"]
kernel = "cex"
firmware = "4.93"
cfw = "EvilNAT"
cobra = "8.5"
debugger_attached = false
"#;

fn console() -> ConsoleFacts {
    ConsoleFacts {
        profile: "fixture-cex".to_string(),
        model: "CECH-2001A".to_string(),
        kernel: "cex".to_string(),
        firmware: "4.93".to_string(),
        cfw: "EvilNAT 4.93 PEX".to_string(),
        cobra: "8.5".to_string(),
        webman: Some("1.47.48t".to_string()),
        debugger_attached: false,
        load_at_start: None,
    }
}

fn profiles(text: &str) -> ConsoleProfiles {
    ConsoleProfiles::parse(text).expect("parses")
}

#[test]
fn the_tracked_file_loads_and_the_reference_console_satisfies_it() {
    let path = console_profiles_path(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let tracked = ConsoleProfiles::load(&path).expect("the tracked profiles load");
    let copy = PROFILES.replace("fixture-cex", &tracked.reference);
    assert_eq!(tracked, profiles(&copy), "the test copy matches the file");
    tracked
        .check(&tracked.reference, &console())
        .expect("the reference console satisfies the reference profile");
}

#[test]
fn a_wrong_hard_field_refuses_naming_the_profile_the_field_and_both_values() {
    let wrong = profiles(&PROFILES.replace("firmware = \"4.93\"", "firmware = \"4.92\""));
    let err = wrong.check("fixture-cex", &console()).expect_err("4.92");
    match &err {
        ConsoleProfileError::Mismatch {
            profile,
            mismatches,
            satisfied,
        } => {
            assert_eq!(profile, "fixture-cex");
            assert_eq!(
                mismatches,
                &[FieldMismatch {
                    field: "firmware",
                    expected: "\"4.92\"".to_string(),
                    observed: "4.93".to_string(),
                }]
            );
            assert!(satisfied.is_empty());
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        err.to_string(),
        "the console does not satisfy profile \"fixture-cex\": firmware is \"4.93\", \
         the profile requires \"4.92\"; no tracked profile matches it; add one to \
         tests/micro/console_profiles.toml"
    );
}

#[test]
fn soft_fields_never_refuse() {
    let mut other = console();
    other.webman = Some("1.47.50".to_string());
    other.model = "CECH-2004B".to_string();
    other.cfw = "EvilNAT 4.93.2 PEX".to_string();
    profiles(PROFILES)
        .check("fixture-cex", &other)
        .expect("only soft fields differ");
}

#[test]
fn a_refusal_names_every_other_profile_the_console_satisfies() {
    let text = format!(
        "{}\n[profile.fixture-cex-cobra84]\nmodels = [\"CECH-20\"]\nkernel = \"cex\"\n\
         firmware = \"4.93\"\ncfw = \"EvilNAT\"\ncobra = \"8.4\"\ndebugger_attached = false\n",
        PROFILES
    );
    let two = profiles(&text);
    let mut console = console();
    console.cobra = "8.4".to_string();
    let err = two.check("fixture-cex", &console).expect_err("cobra 8.4");
    match &err {
        ConsoleProfileError::Mismatch {
            mismatches,
            satisfied,
            ..
        } => {
            assert_eq!(mismatches.len(), 1);
            assert_eq!(mismatches[0].field, "cobra");
            assert_eq!(satisfied, &["fixture-cex-cobra84"]);
        }
        other => panic!("{other:?}"),
    }
    assert!(
        err.to_string()
            .ends_with("; it satisfies --profile fixture-cex-cobra84"),
        "{err}"
    );
}

#[test]
fn every_hard_field_is_checked_in_file_order() {
    let foreign = ConsoleFacts {
        profile: "fixture-cex".to_string(),
        model: "CECH-2501A".to_string(),
        kernel: "dex".to_string(),
        firmware: "4.92".to_string(),
        cfw: "EvilNATX 4.93".to_string(),
        cobra: "8.4".to_string(),
        webman: None,
        debugger_attached: true,
        load_at_start: None,
    };
    let fields: Vec<&str> = profiles(PROFILES).profile["fixture-cex"]
        .mismatches(&foreign)
        .iter()
        .map(|m| m.field)
        .collect();
    assert_eq!(
        fields,
        [
            "models",
            "kernel",
            "firmware",
            "cfw",
            "cobra",
            "debugger_attached"
        ]
    );
}

#[test]
fn the_cfw_name_matches_alone_or_before_a_build_string() {
    assert!(cfw_matches("EvilNAT", "EvilNAT"));
    assert!(cfw_matches("EvilNAT 4.93 PEX", "EvilNAT"));
    assert!(!cfw_matches("EvilNATX 4.93", "EvilNAT"));
    assert!(!cfw_matches("Rebug 4.93", "EvilNAT"));
}

#[test]
fn any_separator_that_is_not_a_letter_or_digit_starts_the_build_string() {
    for observed in [
        "EvilNAT-4.93",
        "EvilNAT\t4.93",
        "EvilNAT_4.93",
        "EvilNAT (4.93)",
    ] {
        assert!(cfw_matches(observed, "EvilNAT"), "{observed:?}");
    }
    for observed in ["EvilNAT4.93", "EvilNAT\u{e9}"] {
        assert!(!cfw_matches(observed, "EvilNAT"), "{observed:?}");
    }
}

#[test]
fn an_unknown_field_is_refused_at_load() {
    for text in [
        PROFILES.replace("cobra = \"8.5\"", "cobra = \"8.5\"\nwebman = \"1.47.48t\""),
        format!("owner = \"x\"\n{PROFILES}"),
    ] {
        assert!(
            matches!(
                ConsoleProfiles::parse(&text),
                Err(ConsoleProfileError::Parse(_))
            ),
            "{text}"
        );
    }
}

#[test]
fn a_missing_reference_and_an_empty_or_blank_model_list_are_refused_at_load() {
    assert!(matches!(
        ConsoleProfiles::parse(&PROFILES.replace(
            "reference = \"fixture-cex\"",
            "reference = \"cech25\""
        )),
        Err(ConsoleProfileError::UnknownReference(name)) if name == "cech25"
    ));
    assert!(matches!(
        ConsoleProfiles::parse(&PROFILES.replace("[\"CECH-20\"]", "[]")),
        Err(ConsoleProfileError::NoModels(name)) if name == "fixture-cex"
    ));
    assert!(matches!(
        ConsoleProfiles::parse(&PROFILES.replace("[\"CECH-20\"]", "[\"CECH-20\", \"\"]")),
        Err(ConsoleProfileError::NoModels(name)) if name == "fixture-cex"
    ));
}

#[test]
fn load_limits_with_no_band_to_cool_into_or_no_wait_are_refused_at_load() {
    for (from, to) in [
        ("cool_c = 72", "cool_c = 80"),
        ("cool_c = 72", "cool_c = 81"),
        ("wait_poll_s = 15", "wait_poll_s = 0"),
        ("wait_limit_s = 1800", "wait_limit_s = 0"),
    ] {
        assert!(
            matches!(
                ConsoleProfiles::parse(&PROFILES.replace(from, to)),
                Err(ConsoleProfileError::LoadLimits(_))
            ),
            "{to}"
        );
    }
    assert!(matches!(
        ConsoleProfiles::parse(&PROFILES.replace("cool_c = 72", "cool_c = 79")),
        Ok(ConsoleProfiles {
            load: LoadLimits { cool_c: 79, .. },
            ..
        })
    ));
    let without_load = PROFILES.replace("[load]", "[unread]");
    assert!(
        matches!(
            ConsoleProfiles::parse(&without_load),
            Err(ConsoleProfileError::Parse(_))
        ),
        "the limits are never assumed"
    );
}

#[test]
fn an_untracked_claim_names_the_tracked_profiles() {
    match profiles(PROFILES).check("cech25-dex-493", &console()) {
        Err(ConsoleProfileError::UnknownProfile { claimed, known }) => {
            assert_eq!(claimed, "cech25-dex-493");
            assert_eq!(known, "fixture-cex");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_suite_reads_the_reference_and_the_profile_names_the_parser_reads() {
    let suite = cellgov_micro_suite::micro_suite!();
    let tracked = ConsoleProfiles::load(&suite.profiles_path()).expect("the tracked profiles load");
    assert_eq!(
        suite.reference_profile().expect("a reference"),
        tracked.reference
    );
    let mut names = suite.profile_names().expect("the file reads");
    names.sort();
    assert_eq!(names, tracked.profile.keys().cloned().collect::<Vec<_>>());
}
