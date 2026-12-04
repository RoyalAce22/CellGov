use super::*;

fn put(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
    std::fs::write(path, text).expect("file");
}

/// Commits an lv1 capture whose `node.tsv` read 0x2008 and whose
/// `kernel.tsv` read 0x5010, both below 2^42.
fn mixed_capture(root: &Path) {
    put(
        root,
        "tests/micro/peeks/lv1_mixed/peek/p/node.tsv",
        "address\treads\n0x2008\t2\n",
    );
    put(
        root,
        "tests/micro/peeks/lv1_mixed/peek/p/kernel.tsv",
        "address\treads\n0x5010\t2\n",
    );
}

#[test]
fn a_capture_file_declared_lv2_names_no_page_below_the_real_address_end() {
    let root = cellgov_testkit::scratch::scratch();
    mixed_capture(&root);
    put(
        &root,
        LV1_PEEK_SPACES,
        "file\tspace\n\
         lv1_mixed/peek/p/kernel.tsv\tlv2\n\
         lv1_mixed/peek/p/node.tsv\tlv1\n",
    );
    let captured = CapturedLv1Pages::load(&root).expect("loads");
    assert_eq!(captured, CapturedLv1Pages::from_addresses([0x2000]));
}

#[test]
fn an_lv1_capture_file_with_no_space_row_is_refused_naming_it() {
    let root = cellgov_testkit::scratch::scratch();
    mixed_capture(&root);
    let cases: &[(&str, Option<&str>)] = &[
        ("no record", None),
        (
            "a record without the file",
            Some("file\tspace\nlv1_mixed/peek/p/node.tsv\tlv1\n"),
        ),
    ];
    for (name, record) in cases {
        let path = root.join(LV1_PEEK_SPACES);
        match record {
            Some(text) => put(&root, LV1_PEEK_SPACES, text),
            None => {
                if path.exists() {
                    std::fs::remove_file(&path).expect("remove");
                }
            }
        }
        let refused = CapturedLv1Pages::load(&root);
        assert!(
            matches!(
                &refused,
                Err(LedgerError::UndeclaredSpace { file })
                    if file == "lv1_mixed/peek/p/kernel.tsv"
            ),
            "{name}: {refused:?}"
        );
    }
}

#[test]
fn a_space_row_that_names_no_lv1_capture_file_is_malformed_at_its_line() {
    let root = cellgov_testkit::scratch::scratch();
    mixed_capture(&root);
    put(
        &root,
        "tests/micro/peeks/lv2_walk/peek/p/walk.tsv",
        "address\treads\n0xd000\t2\n",
    );
    let cases: &[(&str, &str)] = &[
        ("a missing file", "lv1_mixed/peek/p/gone.tsv"),
        ("a file outside an lv1 capture", "lv2_walk/peek/p/walk.tsv"),
        ("a path with backslashes", "lv1_mixed\\peek\\p\\node.tsv"),
    ];
    for (name, row) in cases {
        put(
            &root,
            LV1_PEEK_SPACES,
            &format!(
                "file\tspace\n\
                 lv1_mixed/peek/p/kernel.tsv\tlv2\n\
                 lv1_mixed/peek/p/node.tsv\tlv1\n\
                 {row}\tlv1\n"
            ),
        );
        let refused = CapturedLv1Pages::load(&root);
        assert!(
            matches!(
                &refused,
                Err(LedgerError::Malformed {
                    file: LV1_PEEK_SPACES,
                    line: 4,
                    ..
                })
            ),
            "{name}: {refused:?}"
        );
    }
}

#[test]
fn a_space_record_line_that_does_not_parse_is_malformed_at_its_line() {
    let root = cellgov_testkit::scratch::scratch();
    mixed_capture(&root);
    let node = "lv1_mixed/peek/p/node.tsv\tlv1";
    let kernel = "lv1_mixed/peek/p/kernel.tsv\tlv2";
    let cases: &[(&str, String, usize)] = &[
        (
            "another header",
            format!("path\tspace\n{node}\n{kernel}\n"),
            1,
        ),
        ("an empty file", String::new(), 1),
        (
            "one field",
            format!("file\tspace\n{node}\nlv1_mixed/peek/p/kernel.tsv\n"),
            3,
        ),
        (
            "three fields",
            format!("file\tspace\n{node}\n{kernel}\tyes\n"),
            3,
        ),
        (
            "a space that is not lv1 or lv2",
            format!("file\tspace\n{node}\nlv1_mixed/peek/p/kernel.tsv\tLV2\n"),
            3,
        ),
        (
            "a repeated file",
            format!("file\tspace\n{node}\n{kernel}\n{node}\n"),
            4,
        ),
        (
            "an empty line",
            format!("file\tspace\n{node}\n\n{kernel}\n"),
            3,
        ),
    ];
    for (name, text, line) in cases {
        put(&root, LV1_PEEK_SPACES, text);
        let refused = CapturedLv1Pages::load(&root);
        assert!(
            matches!(
                &refused,
                Err(LedgerError::Malformed { file: LV1_PEEK_SPACES, line: at, .. }) if at == line
            ),
            "{name}: {refused:?}"
        );
    }
}

#[test]
fn a_space_record_that_is_not_utf8_text_is_an_io_error_naming_it() {
    let root = cellgov_testkit::scratch::scratch();
    mixed_capture(&root);
    std::fs::write(root.join(LV1_PEEK_SPACES), [0xFF, 0xFE]).expect("record");
    let failure = CapturedLv1Pages::load(&root);
    assert!(
        matches!(
            &failure,
            Err(LedgerError::Io { path, .. }) if *path == root.join(LV1_PEEK_SPACES)
        ),
        "{failure:?}"
    );
}

#[test]
fn a_capture_file_declared_lv1_that_is_not_utf8_text_is_an_io_error_naming_it() {
    let root = cellgov_testkit::scratch::scratch();
    mixed_capture(&root);
    let node = root.join("tests/micro/peeks/lv1_mixed/peek/p/node.tsv");
    std::fs::write(&node, [0xFF, 0xFE]).expect("node");
    put(
        &root,
        LV1_PEEK_SPACES,
        "file\tspace\n\
         lv1_mixed/peek/p/kernel.tsv\tlv2\n\
         lv1_mixed/peek/p/node.tsv\tlv1\n",
    );
    let failure = CapturedLv1Pages::load(&root);
    assert!(
        matches!(&failure, Err(LedgerError::Io { path, .. }) if *path == node),
        "{failure:?}"
    );
}

/// A TSV file name that is not UTF-8 and whose lossy form is
/// `\u{FFFD}.tsv`: an unpaired surrogate on Windows, a 0xFF byte on Linux.
#[cfg(any(windows, target_os = "linux"))]
fn non_utf8_tsv_name() -> std::ffi::OsString {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        let wide: Vec<u16> = std::iter::once(0xD800)
            .chain(".tsv".encode_utf16())
            .collect();
        std::ffi::OsString::from_wide(&wide)
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStringExt;
        std::ffi::OsString::from_vec(b"\xFF.tsv".to_vec())
    }
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn a_capture_file_whose_name_is_not_utf8_is_refused_though_its_lossy_name_has_a_row() {
    let root = cellgov_testkit::scratch::scratch();
    mixed_capture(&root);
    let lossy = "lv1_mixed/peek/p/\u{FFFD}.tsv";
    std::fs::write(
        root.join("tests/micro/peeks/lv1_mixed/peek/p")
            .join(non_utf8_tsv_name()),
        "address\treads\n0x7010\t2\n",
    )
    .expect("file");
    put(
        &root,
        LV1_PEEK_SPACES,
        &format!(
            "file\tspace\n\
             lv1_mixed/peek/p/kernel.tsv\tlv2\n\
             lv1_mixed/peek/p/node.tsv\tlv1\n\
             {lossy}\tlv1\n"
        ),
    );
    let refused = CapturedLv1Pages::load(&root);
    assert!(
        matches!(
            &refused,
            Err(LedgerError::UndeclaredSpace { file }) if file == lossy
        ),
        "{refused:?}"
    );
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn a_capture_file_under_a_profile_directory_whose_name_is_not_utf8_is_refused_though_its_lossy_path_has_a_row(
) {
    let root = cellgov_testkit::scratch::scratch();
    mixed_capture(&root);
    let lossy = "lv1_mixed/peek/\u{FFFD}.tsv/words.tsv";
    let profile = root
        .join("tests/micro/peeks/lv1_mixed/peek")
        .join(non_utf8_tsv_name());
    std::fs::create_dir_all(&profile).expect("profile dir");
    std::fs::write(profile.join("words.tsv"), "address\treads\n0x7010\t2\n").expect("file");
    put(
        &root,
        LV1_PEEK_SPACES,
        &format!(
            "file\tspace\n\
             lv1_mixed/peek/p/kernel.tsv\tlv2\n\
             lv1_mixed/peek/p/node.tsv\tlv1\n\
             {lossy}\tlv1\n"
        ),
    );
    let refused = CapturedLv1Pages::load(&root);
    assert!(
        matches!(
            &refused,
            Err(LedgerError::UndeclaredSpace { file }) if file == lossy
        ),
        "{refused:?}"
    );
}

#[test]
fn the_committed_record_declares_only_the_debug_support_kernel_copy_lv2() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let spaces = load_spaces(&root).expect("the committed record parses");
    let lv2: Vec<&str> = spaces
        .iter()
        .filter(|(_, declared)| declared.space == Space::Lv2)
        .map(|(file, _)| file.as_str())
        .collect();
    // The debug-support capture's README says its kernel copy was read
    // through peek.lv2.
    let reference = cellgov_micro_suite::micro_suite!()
        .reference_profile()
        .expect("the tracked profiles load");
    assert_eq!(
        lv2,
        [format!(
            "lv1_repository_debug_support/peek/{reference}/kernel.tsv"
        )]
    );
    CapturedLv1Pages::load(&root).expect("every committed lv1 capture file has a row");
}
