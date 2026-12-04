use cellgov_micro_suite::{EntryKind, SuiteEntry, CAPTURE_DIR, MANIFEST_FILE};
use cellgov_testkit::scratch::scratch;

use super::*;
use crate::hardware_capture::{capture_directories, HardwareCaptureError};

const FAMILY_MANIFEST: &str = "[test]\nname = \"fam\"\n\n[family]\n\n[observe]\n\
    memory_regions = [{ name = \"result\", addr = 0, size = 16 }]\n\n\
    [expect]\noutcome = \"completed\"\n";

fn case(dir: &std::path::Path, row: &str) -> SuiteEntry {
    SuiteEntry {
        id: format!("fam_{row}"),
        dir: dir.to_path_buf(),
        kind: EntryKind::Microtest,
        row: Some(row.to_string()),
    }
}

#[test]
fn a_family_case_reads_the_family_manifest_under_its_case_id() {
    let dir = scratch();
    std::fs::write(dir.join(MANIFEST_FILE), FAMILY_MANIFEST).unwrap();
    let m = load_console_entry(&case(&dir, "one")).unwrap();
    assert_eq!(m.test.name, "fam_one");
    assert_eq!(m.result_file_name(), "cgov_fam_one.bin");
    let whole = SuiteEntry::microtest(&dir).unwrap();
    assert_eq!(load_console_entry(&whole).unwrap().test.name, "fam");
}

#[test]
fn a_whole_microtests_capture_directories_are_its_profile_directories() {
    let dir = scratch();
    let a = dir.join(CAPTURE_DIR).join("profile-a");
    let b = dir.join(CAPTURE_DIR).join("profile-b");
    std::fs::create_dir_all(&b).unwrap();
    std::fs::create_dir_all(&a).unwrap();
    let whole = SuiteEntry::microtest(&dir).unwrap();
    assert_eq!(capture_directories(&whole).unwrap(), [a, b]);
}

#[test]
fn a_family_case_capture_directories_are_its_own_under_each_profile() {
    let dir = scratch();
    let a = dir.join(CAPTURE_DIR).join("profile-a");
    let b = dir.join(CAPTURE_DIR).join("profile-b");
    std::fs::create_dir_all(a.join("fam_one")).unwrap();
    std::fs::create_dir_all(a.join("fam_two")).unwrap();
    std::fs::create_dir_all(b.join("fam_two")).unwrap();
    assert_eq!(
        capture_directories(&case(&dir, "one")).unwrap(),
        [a.join("fam_one")]
    );
    assert_eq!(
        capture_directories(&case(&dir, "two")).unwrap(),
        [a.join("fam_two"), b.join("fam_two")]
    );
    std::fs::write(b.join("fam_one"), "").unwrap();
    assert!(matches!(
        capture_directories(&case(&dir, "one")),
        Err(HardwareCaptureError::LooseFile(path)) if path == b.join("fam_one")
    ));
}
