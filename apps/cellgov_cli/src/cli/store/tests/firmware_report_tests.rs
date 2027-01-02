use super::*;

#[test]
fn an_install_names_each_package_that_it_did_not_open() {
    let ok = |line: &str| ReportLine::Stdout(line.to_string());
    let err = |line: &str| ReportLine::Stderr(line.to_string());
    let rows = [
        (Some(1), "", "", vec![ok("  dev_flash3: 1 file")]),
        (
            None,
            "",
            "A.pkg",
            vec![
                err("  dev_flash3 not installed: the PUP carries no dev_flash3_* package"),
                ok("  not installed, no files for the store: A.pkg"),
            ],
        ),
        (
            Some(4),
            "dev_flash2_001.tar C.pkg",
            "B.pkg A.img",
            vec![
                ok("  dev_flash3: 4 files"),
                err("  dev_flash2_001.tar not installed: the installer does not know this package"),
                err("  C.pkg not installed: the installer does not know this package"),
                ok("  not installed, no files for the store: B.pkg, A.img"),
            ],
        ),
    ];
    let names = |text: &str| -> Vec<String> { text.split_whitespace().map(Into::into).collect() };
    for (dev_flash3_files, unknown, others, lines) in rows {
        assert_eq!(
            package_lines(dev_flash3_files, &names(unknown), &names(others)),
            lines,
            "{unknown:?}, {others:?}"
        );
    }
}

#[test]
fn a_single_omission_does_not_read_as_a_plural() {
    assert_eq!(plural(1, "file", "files"), "1 file");
    assert_eq!(plural(0, "file", "files"), "0 files");
    assert_eq!(plural(2, "file", "files"), "2 files");
}
