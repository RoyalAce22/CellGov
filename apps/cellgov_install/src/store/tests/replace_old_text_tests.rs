#[cfg(windows)]
use super::tests::changes;
use super::tests::{replace_with, texts, three_files};
use super::*;

#[test]
fn a_change_refuses_to_write_over_the_old_text_of_an_earlier_one() {
    let (_dir, paths) = three_files();
    let torn = replace_with(&paths, &[3, 4]);
    assert!(
        matches!(&torn, Err(ReplaceFilesError::Torn { .. })),
        "{torn:?}"
    );

    let held = texts(&paths);
    let next = replace_with(&paths, &[]);
    assert!(
        matches!(&next, Err(ReplaceFilesError::OldTextKept { paths: kept }) if *kept == paths[..1]),
        "{next:?}"
    );
    assert_eq!(texts(&paths), held);
    let old = old_text_path(&paths[0]);
    assert_eq!(fs::read_to_string(&old).unwrap(), "old\n");

    fs::rename(&old, &paths[0]).unwrap();
    assert_eq!(texts(&paths), ["old\n"; 3]);
    replace_with(&paths, &[]).unwrap();
    assert_eq!(texts(&paths), ["new\n"; 3]);
}

#[test]
fn an_old_text_that_the_host_does_not_delete_is_named() {
    let (_dir, paths) = three_files();
    // Calls 1 to 3 replace the files. Calls 4 to 6 take the old texts away.
    let outcome = replace_with(&paths, &[5, 6]);
    assert!(
        matches!(&outcome, Err(ReplaceFilesError::OldTextStays { paths: stay, .. }) if *stay == paths[1..]),
        "{outcome:?}"
    );
    assert_eq!(texts(&paths), ["new\n"; 3]);
    let next = refuse_kept_old_texts(paths.iter().map(PathBuf::as_path));
    assert!(
        matches!(&next, Err(ReplaceFilesError::OldTextKept { paths: kept }) if *kept == paths[1..]),
        "{next:?}"
    );
}

#[test]
fn an_old_text_gets_its_own_name_only_as_a_whole() {
    let (_dir, paths) = three_files();
    fs::create_dir(staged_path(&paths[0])).unwrap();
    stage_old(&paths[0], "old\n").unwrap_err();
    assert!(!old_text_path(&paths[0]).exists());

    stage_old(&paths[1], "old\n").unwrap();
    assert_eq!(
        fs::read_to_string(old_text_path(&paths[1])).unwrap(),
        "old\n"
    );
    assert!(!staged_path(&paths[1]).exists());
}

/// Whether no handle is open on `path`. A scanner can hold a new file for a moment.
#[cfg(windows)]
fn closes(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt as _;

    (0..40).any(|_| {
        let closed = File::options().read(true).share_mode(0).open(path).is_ok();
        if !closed {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        closed
    })
}

#[cfg(windows)]
#[test]
fn a_restore_renames_onto_a_closed_file() {
    let (_dir, paths) = three_files();
    let mut call = 0;
    let outcome = replace_files_with(
        &changes(&paths),
        |from, to| {
            call += 1;
            // Call 3 replaces c. Calls 4 and 5 restore a and b.
            if call == 3 || (call > 3 && !closes(to)) {
                return Err(super::tests::refused());
            }
            rename_with_retry(from, to).map(|_| ())
        },
        date,
    );
    assert!(
        matches!(&outcome, Err(ReplaceFilesError::Refused { .. })),
        "{outcome:?}"
    );
}
