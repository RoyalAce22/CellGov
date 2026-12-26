//! What an install of a constructed PUP does with its `dev_flash3_*`
//! package.

use super::*;
use crate::scratch_dir::scratch;
use crate::test_support::{build_pup, build_scepkg, build_tar, synthetic_vault};

const VERSION_TXT: (&str, &[u8]) = ("dev_flash/vsh/etc/version.txt", b"release:04.9100:\n");

/// The name of a package, and the name and the bytes of each file in it.
type Package<'a> = (&'a str, &'a [(&'a str, &'a [u8])]);

/// A PUP for version 4.91 with one package of `dev_flash` and `packages`.
fn pup(keys: &KeyVault, packages: &[Package<'_>]) -> Vec<u8> {
    let built = |files| build_scepkg(keys, &build_tar(files));
    let mut outer = vec![("dev_flash_000.tar.aa", built(&[VERSION_TXT]))];
    outer.extend(packages.iter().map(|(name, files)| (*name, built(files))));
    let outer: Vec<_> = (outer.iter())
        .map(|(name, bytes)| (*name, bytes.as_slice()))
        .collect();
    let update_files = build_tar(&outer);
    build_pup(keys, 0, &[(ENTRY_ID_UPDATE_FILES, &update_files)])
}

/// The files below `root` with their bytes, by their path from `root`.
fn tree(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let mut directories = vec![root.to_path_buf()];
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                directories.push(path);
            } else {
                let inside = path.strip_prefix(root).unwrap().to_str().unwrap();
                found.push((inside.replace('\\', "/"), std::fs::read(&path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

#[test]
fn a_pup_with_a_dev_flash3_package_of_any_number_gets_a_dev_flash3_tree() {
    let keys = synthetic_vault();
    let files = [
        ("dev_flash3/a/ONE", &b"one"[..]),
        ("dev_flash3/a/b/TWO", b"two"),
    ];
    for name in ["dev_flash3_009.tar.aa.2006", "dev_flash3_1024.tar"] {
        let out = scratch();
        let others = [
            (name, &files[..]),
            ("dev_flash2_000.tar", &[]),
            ("UPL.xml.pkg", &[]),
        ];
        let pup = pup(&keys, &others);
        let outcome = install_pup(&pup, &keys, &out, false, &()).unwrap();
        assert_eq!(outcome.dev_flash3_files, Some(2), "{name}");
        assert_eq!(outcome.files, 3, "{name}");
        assert_eq!(outcome.unknown_packages, ["dev_flash2_000.tar"], "{name}");
        assert_eq!(outcome.not_installed, ["UPL.xml.pkg"], "{name}");
        assert_eq!(
            tree(&outcome.entry_dir.join("dev_flash3")),
            [
                ("a/ONE".to_owned(), b"one".to_vec()),
                ("a/b/TWO".to_owned(), b"two".to_vec())
            ],
            "{name}"
        );
        assert!(!outcome.entry_dir.join("dev_flash/dev_flash3").exists());
    }
}

#[test]
fn a_pup_without_a_dev_flash3_package_installs_and_says_so() {
    let keys = synthetic_vault();
    let out = scratch();
    let outcome = install_pup(&pup(&keys, &[]), &keys, &out, false, &()).unwrap();
    assert_eq!(outcome.dev_flash3_files, None);
    assert!(!outcome.entry_dir.join("dev_flash3").exists());
}

#[test]
fn a_dev_flash3_package_with_a_file_of_another_mount_stops_the_install() {
    let keys = synthetic_vault();
    for file in ["dev_flash2/x", "dev_flash/x", "x"] {
        let out = scratch();
        let files = [("dev_flash3/a", &b"a"[..]), (file, b"x")];
        let pup = pup(&keys, &[("dev_flash3_001.tar", &files)]);
        let error = install_pup(&pup, &keys, &out, false, &()).unwrap_err();
        let FirmwareInstallError::PartialInstall {
            files,
            packages,
            packages_failed,
            ..
        } = &error
        else {
            panic!("{file}: {error}");
        };
        assert_eq!((*files, *packages), (1, 2), "{file}");
        assert!(
            matches!(&packages_failed[..], [PackageFailure::ForeignFile { file: named, .. }]
                if named == file),
            "{file}: {packages_failed:?}"
        );
        assert!(!StoreLayout::new(&*out).firmware_staging_dir().exists());
    }
}

#[test]
fn a_second_install_with_force_gives_the_same_tree_and_the_same_record() {
    let keys = synthetic_vault();
    let out = scratch();
    let files = [("dev_flash3/a", &b"a"[..])];
    let pup = pup(&keys, &[("dev_flash3_001.tar", &files)]);
    let first = install_pup(&pup, &keys, &out, false, &()).unwrap();
    let before = tree(&out);
    assert!(before.len() >= 4, "{before:?}");
    // A file that no install wrote goes away.
    std::fs::write(first.entry_dir.join("dev_flash/extra"), b"extra").unwrap();

    let refused = install_pup(&pup, &keys, &out, false, &()).unwrap_err();
    assert!(matches!(
        refused,
        FirmwareInstallError::VersionInstalled { .. }
    ));
    assert!(first.entry_dir.join("dev_flash/extra").is_file());

    let second = install_pup(&pup, &keys, &out, true, &()).unwrap();
    assert!(second.replaced);
    assert_eq!(second.old_tree_left, None);
    assert_eq!(tree(&out), before);
}
