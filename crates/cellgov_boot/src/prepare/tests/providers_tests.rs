//! EBOOT-directory derivation for the content and mount providers.

use std::path::Path;

use super::eboot_dir;

/// `(case, elf_path, directory eboot_dir must yield)`.
const CASES: &[(&str, &str, Option<&str>)] = &[
    (
        "an eboot under a directory yields that directory",
        "store/game/USRDIR/EBOOT.BIN",
        Some("store/game/USRDIR"),
    ),
    // `forwardable_eboot_path` spells a resolved path this way on
    // Windows; a POSIX host parses the same string identically.
    (
        "a forward-slash drive path yields its directory on every host",
        "D:/store/USRDIR/EBOOT.BIN",
        Some("D:/store/USRDIR"),
    ),
    // The loader read `EBOOT.BIN` from the cwd, so that is the
    // directory it sits in; `Path::parent` spells it as the empty
    // path, which the providers cannot probe or canonicalize.
    (
        "a bare eboot filename resolves to the cwd",
        "EBOOT.BIN",
        Some("."),
    ),
    ("an empty eboot path has no directory", "", None),
    ("a root-only eboot path has no directory", "/", None),
];

/// Rows only a Windows host parses: the backslash separator.
#[cfg(windows)]
const WINDOWS_CASES: &[(&str, &str, Option<&str>)] = &[(
    "a backslash path yields its directory",
    r"D:\store\USRDIR\EBOOT.BIN",
    Some(r"D:\store\USRDIR"),
)];

fn check_rows(rows: &[(&str, &str, Option<&str>)]) {
    for &(case, elf_path, want) in rows {
        let got = eboot_dir(elf_path);
        assert_eq!(got, want.map(Path::new), "{case}: eboot_dir({elf_path:?})");
        if let Some(dir) = got {
            assert!(
                !dir.as_os_str().is_empty(),
                "{case}: eboot_dir({elf_path:?}) handed a provider the empty path as a base",
            );
        }
    }
}

#[test]
fn eboot_dir_yields_the_directory_each_path_names() {
    assert_eq!(CASES.len(), 5);
    check_rows(CASES);
    #[cfg(windows)]
    {
        assert_eq!(WINDOWS_CASES.len(), 1);
        check_rows(WINDOWS_CASES);
    }
}
