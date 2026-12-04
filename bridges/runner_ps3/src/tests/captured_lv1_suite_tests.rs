use cellgov_observation::console_profile::MICRO_DIR;

use super::*;

/// Writes `text` at `path` under `root`, with its directories.
fn put(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
    std::fs::write(path, text).expect("file");
}

/// The record row that declares the capture file `lv1_walk` holds lv1.
const WALK_RECORD: &str = "file\tspace\nlv1_walk/peek/p/walk.tsv\tlv1\n";

#[test]
fn two_subsystems_that_hold_one_lv1_capture_id_are_refused_naming_both() {
    let root = cellgov_testkit::scratch::scratch();
    for subsystem in ["lv1", "peeks"] {
        put(
            &root,
            &format!("{MICRO_DIR}/{subsystem}/lv1_walk/peek/p/walk.tsv"),
            "address\treads\n0x2008\t2\n",
        );
    }
    put(&root, LV1_PEEK_SPACES, WALK_RECORD);
    let failure = CapturedLv1Pages::load(&root);
    let Err(LedgerError::Suite(SuiteError::DuplicateId { id, first, second })) = &failure else {
        panic!("{failure:?}");
    };
    assert_eq!(id, "lv1_walk");
    let named: BTreeSet<PathBuf> = [first.clone(), second.clone()].into_iter().collect();
    let expected: BTreeSet<PathBuf> = ["lv1", "peeks"]
        .into_iter()
        .map(|subsystem| root.join(MICRO_DIR).join(subsystem).join("lv1_walk"))
        .collect();
    assert_eq!(named, expected);
}

#[test]
fn an_lv1_capture_left_directly_in_the_suite_directory_is_refused_naming_it() {
    let root = cellgov_testkit::scratch::scratch();
    let walk = &format!("{MICRO_DIR}/lv1_walk/peek/p/walk.tsv");
    put(&root, walk, "address\treads\n0x2008\t2\n");
    put(&root, LV1_PEEK_SPACES, WALK_RECORD);
    let failure = CapturedLv1Pages::load(&root);
    assert!(
        matches!(
            &failure,
            Err(LedgerError::Suite(SuiteError::Ungrouped(path)))
                if *path == root.join(MICRO_DIR).join("lv1_walk")
        ),
        "{failure:?}"
    );
}
