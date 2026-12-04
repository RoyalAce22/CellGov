use super::*;
use crate::test_support::build_param_sfo;

fn sfo(entries: &[(&str, &str)]) -> ParamSfo {
    parse(&build_param_sfo(entries)).expect("synthetic PARAM.SFO parses")
}

type NamedVersionCase = (
    &'static str,
    &'static [(&'static str, &'static str)],
    Option<(SfoVersionKey, &'static str)>,
);

/// Each row: label, the PARAM.SFO entries, the named version.
const NAMED_VERSION: &[NamedVersionCase] = &[
    (
        "app_ver_wins_over_version",
        &[("APP_VER", "01.05"), ("VERSION", "01.02")],
        Some((SfoVersionKey::AppVer, "01.05")),
    ),
    (
        "version_stands_in_when_app_ver_is_absent",
        &[("TITLE_ID", "NPAA00001"), ("VERSION", "01.02")],
        Some((SfoVersionKey::Version, "01.02")),
    ),
    (
        "an_empty_app_ver_falls_through_to_version",
        &[("APP_VER", ""), ("VERSION", "01.02")],
        Some((SfoVersionKey::Version, "01.02")),
    ),
    (
        "a_table_naming_no_version_reads_as_none",
        &[("TITLE_ID", "NPAA00001")],
        None,
    ),
    (
        "a_table_with_both_keys_empty_reads_as_none",
        &[("APP_VER", ""), ("VERSION", "")],
        None,
    ),
];

#[test]
fn named_version_picks_the_key_each_table_names() {
    assert_eq!(NAMED_VERSION.len(), 5);
    for &(label, entries, want) in NAMED_VERSION {
        assert_eq!(
            sfo(entries).named_version(),
            want,
            "{label}: entries {entries:?}"
        );
    }
}

#[test]
fn the_key_spells_itself_as_the_table_does() {
    assert_eq!(SfoVersionKey::AppVer.as_str(), "APP_VER");
    assert_eq!(SfoVersionKey::Version.as_str(), "VERSION");
}
