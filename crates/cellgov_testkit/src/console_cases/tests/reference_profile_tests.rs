use super::reference_profile;

#[test]
fn the_reference_profile_names_a_profile_the_suite_holds_captures_under() {
    let profile = reference_profile();
    let suite = cellgov_micro_suite::micro_suite!();
    let profiles = suite.profile_names().unwrap_or_else(|e| panic!("{e}"));
    assert!(
        profiles.contains(&profile),
        "{profile} is not among the profiles {profiles:?}"
    );
    let captured = suite
        .microtests()
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .filter(|entry| entry.capture_dir(&profile).is_dir())
        .count();
    assert!(captured > 0, "no microtest has a capture under {profile}");
}
