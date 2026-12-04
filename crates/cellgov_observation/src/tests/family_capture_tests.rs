use super::tests::{profiles, whole_capture, TestDir, PROFILE, TEST};
use super::*;

/// The capture of `whole_capture` moved into `<profile>/<case>` under
/// the same `ps3/` directory.
fn moved_under(profile: &str, case: &str) -> (TestDir, PathBuf) {
    let (test_dir, dir) = whole_capture();
    let staged = dir.with_file_name("staged");
    std::fs::rename(&dir, &staged).expect("stage");
    let target = dir.with_file_name(profile).join(case);
    std::fs::create_dir_all(target.parent().expect("parent")).expect("profile dir");
    std::fs::rename(&staged, &target).expect("move");
    (test_dir, target)
}

#[test]
fn a_family_case_capture_loads_from_its_case_directory_under_the_profile() {
    let (_guard, dir) = moved_under(PROFILE, TEST);
    load(&dir, &profiles()).expect("a case directory under its profile loads");
}

#[test]
fn a_family_case_capture_under_another_profile_directory_is_refused() {
    let (_guard, dir) = moved_under("other-profile", TEST);
    match load(&dir, &profiles()) {
        Err(HardwareCaptureError::ProfileDirectory { directory, profile }) => {
            assert_eq!(directory, "other-profile");
            assert_eq!(profile, PROFILE);
        }
        other => panic!("expected ProfileDirectory, got {other:?}"),
    }
}

#[test]
fn a_capture_in_another_cases_directory_under_its_profile_is_refused_for_its_test_name() {
    let (_guard, dir) = moved_under(PROFILE, "fam_other");
    match load(&dir, &profiles()) {
        Err(HardwareCaptureError::TestName { found, expected }) => {
            assert_eq!(found, TEST);
            assert_eq!(expected, "fam_other");
        }
        other => panic!("expected TestName, got {other:?}"),
    }
}
