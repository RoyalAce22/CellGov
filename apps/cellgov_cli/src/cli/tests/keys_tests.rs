//! Where the CLI reads the imported vault, given the PS3 VFS root a
//! subcommand was handed.

use super::*;

#[test]
fn the_default_vfs_root_lands_on_the_install_root_cellgov_install_writes() {
    let default_root = Path::new(cellgov_install::store::DEFAULT_VFS_ROOT);
    assert_eq!(
        install_root_of(&default_root.join("dev_hdd0")),
        default_root.to_path_buf(),
    );
}

#[test]
fn a_relocated_vfs_root_reads_the_vault_beside_it_not_under_the_working_directory() {
    assert_eq!(
        cellgov_install::keys::installed_keys_dir(&install_root_of(Path::new(
            "/dumps/ps3/dev_hdd0"
        ))),
        PathBuf::from("/dumps/ps3/.cellgov/keys"),
    );
}

/// Each portable root shape and the install root it maps to.
///
/// Every row names its expected parent. `Path` compares by component,
/// so a trailing separator is already invisible, and a comparison of
/// two calls passes even when `install_root_of` returns its argument.
const INSTALL_ROOTS: &[(&str, &str, &str)] = &[
    ("a bare relative root stays relative", "dev_hdd0", "."),
    ("a filesystem root stands in for its own parent", "/", "/"),
    (
        "a trailing separator does not move the root up a level",
        "ps3/dev_hdd0/",
        "ps3",
    ),
    ("a root with no trailing separator", "ps3/dev_hdd0", "ps3"),
    ("a working-directory root climbs out of it", ".", "./.."),
    ("a dot-dot root climbs above itself", "..", "../.."),
    (
        "a root ending in dot-dot is not read as the name before it",
        "ps3/..",
        "ps3/../..",
    ),
];

#[test]
fn each_portable_root_maps_to_its_install_root() {
    assert_eq!(INSTALL_ROOTS.len(), 7);
    for (name, root, want) in INSTALL_ROOTS {
        assert_eq!(
            install_root_of(Path::new(root)),
            PathBuf::from(want),
            "{name}: install_root_of({root:?})"
        );
    }
}

/// `C:` names the working directory on that drive, not the drive root.
#[cfg(windows)]
#[test]
fn a_drive_relative_root_is_not_mistaken_for_a_filesystem_root() {
    let root = Path::new("C:");
    assert_eq!(install_root_of(root), root.join(".."));
    assert_ne!(install_root_of(root), root.to_path_buf());
}

#[cfg(windows)]
#[test]
fn a_drive_root_stands_in_for_its_own_parent() {
    let root = Path::new("C:\\");
    assert_eq!(install_root_of(root), root.to_path_buf());
}

#[test]
fn two_mounts_under_one_install_root_agree_on_the_vault() {
    let cell = OnceLock::new();
    fix_vault_root_in(&cell, Path::new("ps3/dev_hdd0")).unwrap();
    fix_vault_root_in(&cell, Path::new("ps3/dev_bdvd")).unwrap();
    assert_eq!(cell.get().map(PathBuf::as_path), Some(Path::new("ps3")));
}

#[test]
fn a_second_root_under_a_different_install_root_is_refused_not_ignored() {
    let cell = OnceLock::new();
    fix_vault_root_in(&cell, Path::new("ps3/dev_hdd0")).unwrap();
    let error = fix_vault_root_in(&cell, Path::new("/dumps/ps3/dev_hdd0")).unwrap_err();
    assert_eq!(error.fixed, PathBuf::from("ps3"));
    assert_eq!(error.requested, PathBuf::from("/dumps/ps3"));
    assert!(error.to_string().contains("already fixed at ps3"));
}
