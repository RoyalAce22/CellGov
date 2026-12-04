//! Every entry in a family's capture profile directories is the capture
//! directory of one of the family's cases. A file there, or a directory
//! no case names, is a capture that no lookup reads.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use cellgov_compare::hardware_capture::profile_directories;

use super::microtests;

/// The problems in the family directory `dir`, whose case IDs are
/// `cases`.
fn family_problems(dir: &Path, cases: &BTreeSet<String>) -> Vec<String> {
    let mut problems = Vec::new();
    let profiles = profile_directories(dir).unwrap_or_else(|e| panic!("{e}"));
    for profile in profiles {
        let listing =
            std::fs::read_dir(&profile).unwrap_or_else(|e| panic!("{}: {e}", profile.display()));
        for item in listing {
            let path = item
                .unwrap_or_else(|e| panic!("{}: {e}", profile.display()))
                .path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if !path.is_dir() {
                problems.push(format!("{}: a file, not a case directory", path.display()));
            } else if !cases.contains(name) {
                problems.push(format!("{}: names no case of the family", path.display()));
            }
        }
    }
    problems
}

#[test]
fn every_family_capture_directory_names_a_case_of_its_family() {
    let mut families: std::collections::BTreeMap<PathBuf, BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for entry in microtests().into_values().filter(|e| e.row.is_some()) {
        families.entry(entry.dir).or_default().insert(entry.id);
    }
    assert!(!families.is_empty(), "gate went vacuous: no family");
    let problems: Vec<String> = families
        .iter()
        .flat_map(|(dir, cases)| family_problems(dir, cases))
        .collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn family_problems_names_a_file_and_a_directory_no_case_names() {
    let tmp = cellgov_testkit::scratch::scratch_labeled("family_captures");
    let profile = tmp.join(cellgov_micro_suite::CAPTURE_DIR).join("profile_a");
    std::fs::create_dir_all(profile.join("fam_one")).expect("create the case directory");
    let cases = BTreeSet::from(["fam_one".to_string(), "fam_two".to_string()]);
    assert_eq!(family_problems(&tmp, &cases), Vec::<String>::new());

    std::fs::create_dir_all(profile.join("fam_stray")).expect("create the stray directory");
    std::fs::write(profile.join("fam_two"), b"not a directory").expect("write the loose file");
    let mut problems = family_problems(&tmp, &cases);
    problems.sort();
    let mut expected = vec![
        format!(
            "{}: names no case of the family",
            profile.join("fam_stray").display()
        ),
        format!(
            "{}: a file, not a case directory",
            profile.join("fam_two").display()
        ),
    ];
    expected.sort();
    assert_eq!(problems, expected);
}
