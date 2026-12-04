use cellgov_observation::console_profile::MICRO_DIR;

use super::*;

/// Writes `text` at `path` under `root`, with its directories.
fn put(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
    std::fs::write(path, text).expect("file");
}

#[test]
fn only_address_cells_of_read_rows_in_lv1_capture_tsvs_name_pages() {
    let root = cellgov_testkit::scratch::scratch();
    put(
        &root,
        "tests/micro/peeks/lv1_walk/peek/p/walk.tsv",
        "fw\tnode_address\taddress\treads\tvalue\n\
         4.93\t0x1000\t0x2008\t2\t0x4000\n\
         4.93\t0x6000\t0x7000\t0\t0x0\n\
         4.93\t-\t0x8010\tmany\t0x0\n\
         4.93\tnone\t0x9200\t1\t0x0\n\
         4.93\t0x3000\t0x8000000000354d98\t2\t0x0\n\
         4.93\t0x3000\t0x3ffffffffff\t1\t0x0\n\
         4.93\t0x3000\t0x40000000000\t1\t0x0\n",
    );
    put(
        &root,
        "tests/micro/peeks/lv1_walk/peek/p/no_reads.tsv",
        "address\tvalue\n0xa000\t0x0\n",
    );
    put(
        &root,
        "tests/micro/peeks/lv1_walk/peek/p/walk.txt",
        "address\treads\n0xb000\t2\n",
    );
    put(
        &root,
        "tests/micro/peeks/lv1_walk/walk.tsv",
        "address\treads\n0xc000\t2\n",
    );
    put(
        &root,
        "tests/micro/peeks/lv2_walk/peek/p/walk.tsv",
        "address\treads\n0xd000\t2\n",
    );
    put(
        &root,
        LV1_PEEK_SPACES,
        "file\tspace\n\
         lv1_walk/peek/p/no_reads.tsv\tlv1\n\
         lv1_walk/peek/p/walk.tsv\tlv1\n",
    );
    let captured = CapturedLv1Pages::load(&root).expect("loads");
    // [CBE-Handbook p:79 s:4.2.1] The PPE implements a 42-bit real address:
    // the last byte below 1 << 42 is named, and 1 << 42 is not.
    assert_eq!(
        captured,
        CapturedLv1Pages::from_addresses([0x2000, 0x9200, 0x3ff_ffff_ffff])
    );
}

#[test]
fn a_micro_path_that_is_not_a_directory_is_an_io_error_naming_it() {
    let root = cellgov_testkit::scratch::scratch();
    put(&root, MICRO_DIR, "not a directory");
    let failure = CapturedLv1Pages::load(&root);
    assert!(
        matches!(&failure, Err(LedgerError::Io { path, .. }) if *path == root.join(MICRO_DIR)),
        "{failure:?}"
    );
}

#[test]
fn a_range_is_named_only_when_it_lies_in_one_named_page() {
    let captured = CapturedLv1Pages::from_addresses([0x689D78]);
    let page = 0x68_9C00;
    let cases: &[(&str, u64, u64, bool)] = &[
        ("the named page", page, page + PAGE - 1, true),
        ("one word of it", page + 0x178, page + 0x17F, true),
        ("the page before", page - PAGE, page - 1, false),
        ("the page after", page + PAGE, page + 2 * PAGE - 1, false),
        (
            "the named page and the next",
            page,
            page + 2 * PAGE - 1,
            false,
        ),
        ("a reversed range", page + PAGE - 1, page, false),
    ];
    for (name, first, last, named) in cases {
        assert_eq!(captured.names_page(*first, *last), *named, "{name}");
    }
}

#[test]
fn a_workspace_with_no_micro_directory_names_no_page() {
    let root = cellgov_testkit::scratch::scratch();
    let captured = CapturedLv1Pages::load(&root).expect("loads");
    assert_eq!(captured, CapturedLv1Pages::default());
}

#[test]
fn the_committed_repository_walk_names_the_page_of_the_mu_size_node() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let captured = CapturedLv1Pages::load(&root).expect("the committed tree loads");
    // lv1_repository_mu read v1 of the node at 0x689D10, at +104.
    assert!(captured.names_page(0x68_9C00, 0x68_9DFF));
    assert!(!captured.names_page(0x4_0000_0000, 0x4_0000_01FF));
    // lv1_repository_list's walk read the node at 0x12F5F0 from +48 on,
    // in the next page.
    assert!(!captured.names_page(0x12_F400, 0x12_F5FF));
    // lv1_repository_debug_support read this lv2 kernel page through
    // peek.lv2.
    assert!(!captured.names_page(0x8000_0000_0035_4C00, 0x8000_0000_0035_4DFF));
}
