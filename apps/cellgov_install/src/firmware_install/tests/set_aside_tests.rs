//! The steps of a replacement that the host can refuse, and the state that
//! each refusal leaves.

use std::io;

use super::*;
use crate::scratch_dir::{scratch, ScratchDir};
use crate::store::rename::rename_with_retry;
use crate::store::StoreError;
use crate::test_support::write_file;

/// A store entry with a tree of one file and a record.
struct Entry {
    root: ScratchDir,
    entry_dir: PathBuf,
    record_path: PathBuf,
}

impl Entry {
    fn new() -> Self {
        let root = scratch();
        let entry = Self {
            entry_dir: root.join("firmware/4.91"),
            record_path: root.join("records/4.91.toml"),
            root,
        };
        write_file(&entry.entry_dir.join("dev_flash/file"), b"old");
        write_file(&entry.record_path, b"the old record");
        entry
    }

    fn take(&self, rename: Rename) -> Result<SetAside<'_>, FirmwareInstallError> {
        SetAside::take(&self.entry_dir, &self.record_path, rename)
    }

    fn tombstone(&self) -> PathBuf {
        self.root.join("firmware/.uninstalling-4.91")
    }

    /// Whether the entry has its old tree and its old record, and no copy of
    /// the tree is beside it.
    fn is_as_before(&self) -> bool {
        let record = std::fs::read(&self.record_path);
        std::fs::read(self.entry_dir.join("dev_flash/file")).is_ok_and(|b| b == b"old")
            && record.is_ok_and(|b| b == b"the old record")
            && !self.tombstone().exists()
    }
}

fn refuse(_: &Path, _: &Path) -> Result<u32, RenameRefused> {
    Err(RenameRefused {
        attempts: 1,
        source: io::Error::from(io::ErrorKind::PermissionDenied),
    })
}

/// Refuses only a move back to the entry.
fn refuse_the_way_back(from: &Path, to: &Path) -> Result<u32, RenameRefused> {
    match to.ends_with("4.91") {
        true => refuse(from, to),
        false => rename_with_retry(from, to),
    }
}

/// Moves the tree, and checks that no record names it while it moves.
fn rename_with_no_record(from: &Path, to: &Path) -> Result<u32, RenameRefused> {
    let root = from
        .parent()
        .and_then(Path::parent)
        .expect("the store root");
    assert!(
        !root.join("records/4.91.toml").exists(),
        "{}",
        from.display()
    );
    rename_with_retry(from, to)
}

fn cause() -> FirmwareInstallError {
    FirmwareInstallError::NoUpdateFiles
}

#[test]
fn an_old_tree_that_the_host_does_not_move_stays_with_its_record() {
    let entry = Entry::new();
    let error = entry.take(refuse).unwrap_err();
    assert!(
        matches!(&error, FirmwareInstallError::ReplaceRefused { entry_dir, .. }
            if *entry_dir == entry.entry_dir),
        "{error}"
    );
    assert!(entry.is_as_before());
}

#[test]
fn a_step_that_the_host_refuses_stops_the_take_with_the_entry_unchanged() {
    let entry = Entry::new();
    // Each host refuses to remove a file as a directory.
    std::fs::write(entry.tombstone(), b"a file").unwrap();
    let error = entry.take(rename_with_retry).unwrap_err();
    assert!(
        matches!(&error, FirmwareInstallError::Store(StoreError::Io { op: "remove", path, .. })
            if *path == entry.tombstone()),
        "{error}"
    );
    std::fs::remove_file(entry.tombstone()).unwrap();
    assert!(entry.is_as_before());

    // No host reads a directory as a record. The take continues only past a
    // record that is absent.
    std::fs::remove_file(&entry.record_path).unwrap();
    std::fs::create_dir(&entry.record_path).unwrap();
    let error = entry.take(rename_with_retry).unwrap_err();
    assert!(
        matches!(&error, FirmwareInstallError::Store(StoreError::Io { op: "read", path, .. })
            if *path == entry.record_path),
        "{error}"
    );
    assert!(entry.entry_dir.join("dev_flash/file").is_file() && entry.record_path.is_dir());
}

#[test]
fn the_old_tree_is_beside_the_entry_until_the_caller_puts_it_back_or_discards_it() {
    let entry = Entry::new();
    write_file(&entry.tombstone().join("dev_flash/stale"), b"stale");
    let aside = entry.take(rename_with_no_record).unwrap();
    assert!(aside.holds_tree());
    assert!(!entry.entry_dir.exists() && !entry.record_path.exists());
    assert!(entry.tombstone().join("dev_flash/file").is_file());
    assert!(!entry.tombstone().join("dev_flash/stale").exists());
    assert!(matches!(
        aside.put_back(cause()),
        FirmwareInstallError::NoUpdateFiles
    ));
    assert!(entry.is_as_before());

    let aside = entry.take(rename_with_retry).unwrap();
    assert_eq!(aside.discard(), None);
    assert!(!entry.tombstone().exists() && !entry.entry_dir.exists());
}

#[test]
fn an_entry_with_no_tree_and_no_record_has_nothing_to_put_back() {
    let entry = Entry::new();
    std::fs::remove_dir_all(&entry.entry_dir).unwrap();
    std::fs::remove_file(&entry.record_path).unwrap();
    let aside = entry.take(refuse).unwrap();
    assert!(!aside.holds_tree());
    assert!(matches!(
        aside.put_back(cause()),
        FirmwareInstallError::NoUpdateFiles
    ));
    assert!(!entry.entry_dir.exists() && !entry.record_path.exists());
}

#[test]
fn a_tree_that_an_earlier_pass_left_stays_until_the_caller_discards_it() {
    for (has_record, empty_entry) in [(false, false), (false, true), (true, false)] {
        let entry = Entry::new();
        rename_with_retry(&entry.entry_dir, &entry.tombstone()).unwrap();
        if !has_record {
            std::fs::remove_file(&entry.record_path).unwrap();
        }
        if empty_entry {
            std::fs::create_dir(&entry.entry_dir).unwrap();
        }
        let aside = entry.take(refuse).unwrap();
        assert!(aside.holds_tree(), "{has_record}");
        assert!(!entry.record_path.exists(), "{has_record}");
        assert!(matches!(
            aside.put_back(cause()),
            FirmwareInstallError::NoUpdateFiles
        ));
        let file = entry.tombstone().join("dev_flash/file");
        assert_eq!(std::fs::read(file).unwrap(), b"old", "{has_record}");
        assert!(!entry.entry_dir.exists(), "{has_record}");
        assert_eq!(entry.record_path.exists(), has_record);

        let aside = entry.take(refuse).unwrap();
        assert_eq!(aside.discard(), None, "{has_record}");
        assert!(!entry.tombstone().exists(), "{has_record}");
    }
}

#[test]
fn an_old_tree_that_the_host_does_not_remove_is_named_with_the_reason() {
    let entry = Entry::new();
    let aside = entry.take(rename_with_retry).unwrap();
    std::fs::remove_dir_all(entry.tombstone()).unwrap();
    // Each host refuses to remove a file as a directory.
    std::fs::write(entry.tombstone(), b"a file").unwrap();
    let left = aside.discard().unwrap();
    assert_eq!(left.path, entry.tombstone());
    let refused = std::fs::remove_dir_all(entry.tombstone()).unwrap_err();
    assert_eq!(left.reason, refused.to_string());
}

#[test]
fn a_refused_way_back_names_where_the_old_tree_is_and_the_first_failure() {
    let entry = Entry::new();
    let aside = entry.take(refuse_the_way_back).unwrap();
    let error = aside.put_back(FirmwareInstallError::CommitFailed {
        staging_root: entry.root.join("staging"),
        entry_dir: entry.entry_dir.clone(),
        source: refuse(&entry.root, &entry.root).unwrap_err(),
    });
    let FirmwareInstallError::RestoreFailed { tree, cause, .. } = &error else {
        panic!("{error}");
    };
    assert_eq!(*tree, Some(entry.tombstone()));
    assert!(matches!(**cause, FirmwareInstallError::CommitFailed { .. }));
    let message = error.to_string();
    assert!(message.starts_with(&cause.to_string()), "{message}");
    // The path of the error, because the host can print an equal path with
    // other separators.
    let named = tree.as_ref().expect("checked above").display().to_string();
    assert!(message.contains(&named), "{message}");
    // The first failure must not say that the old installation is in place.
    assert!(!message.contains("unchanged"), "{error}");
    assert!(entry.tombstone().join("dev_flash/file").is_file());
    assert!(!entry.record_path.exists());
}

#[test]
fn a_record_that_the_host_does_not_put_back_is_an_error_with_the_place_of_the_old_tree() {
    for start in ["at the entry", "at the tombstone path", "no tree"] {
        let entry = Entry::new();
        let old_tree = match start {
            "at the entry" => Some(entry.entry_dir.clone()),
            "at the tombstone path" => {
                rename_with_retry(&entry.entry_dir, &entry.tombstone()).unwrap();
                Some(entry.tombstone())
            }
            _ => {
                std::fs::remove_dir_all(&entry.entry_dir).unwrap();
                None
            }
        };
        let aside = entry.take(rename_with_retry).unwrap();
        // A directory at the path of the partial record refuses the write.
        std::fs::create_dir(entry.root.join("records/.4.91.toml.part")).unwrap();
        let error = aside.put_back(cause());
        let FirmwareInstallError::RestoreFailed { tree, .. } = &error else {
            panic!("{start}: {error}");
        };
        assert_eq!(*tree, old_tree, "{start}");
        assert_eq!(
            error.to_string().contains("its tree is"),
            old_tree.is_some(),
            "{start}: {error}"
        );
        if let Some(tree) = old_tree {
            let file = tree.join("dev_flash/file");
            assert_eq!(std::fs::read(file).unwrap(), b"old", "{start}");
        }
        assert!(!entry.record_path.exists(), "{start}");
    }
}
