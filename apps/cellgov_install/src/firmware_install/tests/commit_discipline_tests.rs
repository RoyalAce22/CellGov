//! What the commit sequence leaves behind when it faults part way, and
//! what the target gate answers when it cannot stat the target.

use std::collections::BTreeMap;

use super::*;
use crate::manifest::sha256_of;
use crate::scratch_dir::scratch;
use crate::store::staging::remove_record;

fn digest(byte: u8) -> manifest::Sha256 {
    manifest::Sha256(sha256_of(&[byte]))
}

/// A staged 4.91 whose entry directory already holds an installed tree
/// and the record naming it, as a `--force` replace finds them.
fn staged_over_an_installed_version(root: &Path) -> (PathBuf, Staged) {
    let layout = StoreLayout::new(root);
    let artifact = Artifact::Firmware {
        version: VersionKey::new("4.91").unwrap(),
    };
    let entry_dir = layout.entry_dir(&artifact);
    let record_path = layout.record_path(&artifact);
    let staging_root = layout.firmware_staging_dir();

    std::fs::create_dir_all(staging_root.join(FLASH_MOUNT)).unwrap();
    std::fs::write(
        staging_root.join(FLASH_MOUNT).join(MANIFEST_FILE),
        b"staged",
    )
    .unwrap();

    std::fs::create_dir_all(entry_dir.join(FLASH_MOUNT)).unwrap();
    std::fs::write(entry_dir.join(FLASH_MOUNT).join("stale.sprx"), b"old").unwrap();

    let record = InstallRecord {
        format_version: INSTALL_RECORD_FORMAT_VERSION,
        artifact: ArtifactRecord {
            kind: ArtifactKind::Firmware,
            version: "4.91".to_string(),
            store_path: "firmware/4.91".to_string(),
        },
        source: SourceRecord::local(FIRMWARE_SOURCE_KIND, digest(1)),
        title: None,
        files: BTreeMap::new(),
        rap: None,
        core_os: None,
    };
    std::fs::create_dir_all(record_path.parent().unwrap()).unwrap();
    std::fs::write(&record_path, record.to_toml().unwrap()).unwrap();

    (
        staging_root,
        Staged {
            record,
            version: "4.91".to_string(),
            record_path,
            entry_dir,
            manifest_entries: 0,
            omissions: Vec::new(),
            files: 1,
            dev_flash3_files: None,
            packages: Vec::new(),
            replaced: true,
        },
    )
}

#[test]
fn a_replace_whose_rename_fails_puts_the_old_tree_and_its_record_back() {
    let dir = scratch();
    let (staging, mut staged) = staged_over_an_installed_version(&dir);
    let old = std::fs::read(&staged.record_path).unwrap();
    staged.record.source.sha256 = digest(2);
    std::fs::remove_dir_all(&staging).unwrap();

    assert!(matches!(
        commit(&staging, &staged, &()),
        Err(FirmwareInstallError::CommitFailed { .. })
    ));
    let stale = staged.entry_dir.join(FLASH_MOUNT).join("stale.sprx");
    assert_eq!(std::fs::read(stale).unwrap(), b"old");
    assert_eq!(std::fs::read(&staged.record_path).unwrap(), old);
}

#[test]
fn a_record_that_the_host_does_not_write_leaves_both_trees_and_names_the_retry() {
    let dir = scratch();
    let (staging, staged) = staged_over_an_installed_version(&dir);
    // A directory at the path of the partial record refuses the write.
    let name = staged.record_path.file_name().unwrap().to_str().unwrap();
    let part = staged.record_path.with_file_name(format!(".{name}.part"));
    std::fs::create_dir(part).unwrap();

    let error = commit(&staging, &staged, &()).unwrap_err();
    assert!(
        matches!(&error, FirmwareInstallError::RecordNotWritten { path, entry_dir, .. }
            if *path == staged.record_path && *entry_dir == staged.entry_dir),
        "{error}"
    );
    assert!(error.to_string().contains("--force"), "{error}");
    assert!(!staged.record_path.exists());
    let new = staged.entry_dir.join(FLASH_MOUNT).join(MANIFEST_FILE);
    assert_eq!(std::fs::read(new).unwrap(), b"staged");
    let tombstone = staged.entry_dir.with_file_name(".uninstalling-4.91");
    let old = tombstone.join(FLASH_MOUNT).join("stale.sprx");
    assert_eq!(std::fs::read(old).unwrap(), b"old");
}

#[test]
fn a_first_install_commits_with_no_record_to_drop() {
    let dir = scratch();
    let layout = StoreLayout::new(&*dir);
    let artifact = Artifact::Firmware {
        version: VersionKey::new("4.93").unwrap(),
    };
    let staging_root = layout.firmware_staging_dir();
    std::fs::create_dir_all(staging_root.join(FLASH_MOUNT)).unwrap();

    let staged = Staged {
        record: InstallRecord {
            format_version: INSTALL_RECORD_FORMAT_VERSION,
            artifact: ArtifactRecord {
                kind: ArtifactKind::Firmware,
                version: "4.93".to_string(),
                store_path: "firmware/4.93".to_string(),
            },
            source: SourceRecord::local(FIRMWARE_SOURCE_KIND, digest(2)),
            title: None,
            files: BTreeMap::new(),
            rap: None,
            core_os: None,
        },
        version: "4.93".to_string(),
        record_path: layout.record_path(&artifact),
        entry_dir: layout.entry_dir(&artifact),
        manifest_entries: 0,
        omissions: Vec::new(),
        files: 0,
        dev_flash3_files: None,
        packages: Vec::new(),
        replaced: false,
    };
    commit(&staging_root, &staged, &()).expect("commit");
    assert!(staged.record_path.is_file());
}

#[test]
fn a_record_that_cannot_be_removed_is_named_rather_than_passed_over() {
    // A directory at the record path makes `remove_file` fail with an error other than `NotFound`.
    let dir = scratch();
    let occupied = dir.join("4.91.install.toml");
    std::fs::create_dir_all(&occupied).unwrap();
    assert!(matches!(
        remove_record(&occupied),
        Err(crate::store::StoreError::Io { op: "remove", .. })
    ));
}

#[test]
fn a_target_whose_stat_fails_is_not_reported_free() {
    let dir = scratch();
    assert!(matches!(
        dir_non_empty(&unstattable_path(&dir)),
        Err(crate::store::StoreError::Io { op: "stat", .. })
    ));
}

/// A path whose parent component is a regular file: the stat fails with
/// ENOTDIR rather than reaching the entry.
#[cfg(unix)]
fn unstattable_path(dir: &Path) -> PathBuf {
    let file = dir.join("not-a-directory");
    std::fs::write(&file, b"x").unwrap();
    file.join("4.91")
}

/// Win32 refuses `<` in a name before it looks anything up, so the stat
/// fails with ERROR_INVALID_NAME rather than reporting absence.
#[cfg(windows)]
fn unstattable_path(dir: &Path) -> PathBuf {
    dir.join("4<91")
}
