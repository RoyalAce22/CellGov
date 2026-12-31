//! The base list the providers share: the composition's EBOOT
//! directories when the loaded executable is one of them, else the
//! executable's own directory alone.

use std::path::{Path, PathBuf};

use super::{same_directory, usrdir_bases};

fn dirs(list: &[&str]) -> Vec<PathBuf> {
    list.iter().map(PathBuf::from).collect()
}

#[test]
fn the_composition_order_stands_when_the_loaded_eboot_sits_in_it() {
    let composition = dirs(&["store/updates/02.10/game/USRDIR", "store/game/USRDIR"]);
    assert_eq!(
        usrdir_bases("store/game/USRDIR/EBOOT.BIN", &composition),
        composition,
        "the base's executable was loaded, and the update still shadows it"
    );
    assert_eq!(
        usrdir_bases("store/updates/02.10/game/USRDIR/EBOOT.BIN", &composition),
        composition
    );
}

#[test]
fn an_executable_outside_the_composition_keeps_its_own_directory_alone() {
    let composition = dirs(&["store/updates/02.10/game/USRDIR", "store/game/USRDIR"]);
    assert_eq!(
        usrdir_bases("build/out/EBOOT.BIN", &composition),
        dirs(&["build/out"])
    );
}

#[test]
fn no_composition_yields_the_eboot_directory_alone() {
    assert_eq!(
        usrdir_bases("build/out/EBOOT.BIN", &[]),
        dirs(&["build/out"])
    );
    assert_eq!(usrdir_bases("EBOOT.BIN", &[]), dirs(&["."]));
}

#[test]
fn no_composition_and_no_eboot_directory_yields_nothing() {
    assert!(usrdir_bases("", &[]).is_empty());
}

#[test]
fn another_spelling_of_a_composed_directory_keeps_the_composition_order() {
    // The `..` spelling resolves to the base directory on disk.
    let update = cellgov_testkit::scratch::scratch_labeled("bases_update");
    let base = cellgov_testkit::scratch::scratch_labeled("bases_base");
    std::fs::create_dir_all(base.join("sub")).unwrap();
    let composition = vec![update.to_path_buf(), base.to_path_buf()];
    // Resolve the sub/.. spelling against the distinct base fixture path.
    let elf_path = base.join("sub").join("..").join("EBOOT.BIN");
    let elf_path = elf_path.to_str().expect("a UTF-8 scratch path");
    assert_ne!(
        Path::new(elf_path).parent(),
        Some(&*base),
        "the spelling differs component-wise, or this test proves nothing"
    );
    assert_eq!(usrdir_bases(elf_path, &composition), composition);
}

#[test]
fn a_directory_that_does_not_resolve_is_compared_component_wise() {
    let base = cellgov_testkit::scratch::scratch_labeled("bases_unresolved");
    let absent = base.join("no-such-usrdir");
    let composition = vec![absent.clone()];
    let elf_path = absent.join("EBOOT.BIN");
    let elf_path = elf_path.to_str().expect("a UTF-8 scratch path");
    assert_eq!(usrdir_bases(elf_path, &composition), composition);
}

#[test]
fn two_spellings_are_one_directory_by_their_absolute_or_their_canonical_form() {
    let root = cellgov_testkit::scratch::scratch_labeled("same_directory");
    let below = root.join("below");
    std::fs::create_dir(&below).unwrap();
    let resolved = std::fs::canonicalize(&below).unwrap();
    let missing = Path::new("no-such-usrdir");
    let missing_in_full = std::path::absolute(missing).unwrap();
    let rows = [
        (root.to_path_buf(), resolved.join(".."), true),
        (root.to_path_buf(), below, false),
        (missing.to_path_buf(), missing_in_full.clone(), true),
        (missing.to_path_buf(), missing_in_full.join("below"), false),
    ];
    for (a, b, is_same) in rows {
        assert_eq!(same_directory(&a, &b), is_same, "{a:?} and {b:?}");
    }
}

#[cfg(windows)]
#[test]
fn a_forward_slash_spelling_matches_a_backslash_composition_entry() {
    // `forwardable_eboot_path` spells the loaded path with `/`; the
    // composition built it with the host separator. Both name one
    // directory.
    let composition = vec![PathBuf::from(r"D:\store\game\USRDIR")];
    assert_eq!(
        usrdir_bases("D:/store/game/USRDIR/EBOOT.BIN", &composition),
        composition
    );
}
