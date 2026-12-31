use super::*;
use crate::kernel::host_tree_support::tree;

#[test]
fn a_program_is_each_file_that_starts_with_its_whole_header() {
    let root = tree([
        ("z.self", &b"HEADER, body"[..]),
        ("sys/internal/a.self", b"HEADER"),
        // The directory `sys` comes before the name `sys.self`, but `.` comes
        // before `/` in a path.
        ("sys.self", b"HEADER"),
        ("sys/other.self", b"HEADEr, body"),
        ("short", b"HEADE"),
        ("late", b" HEADER"),
        ("empty/", b""),
    ]);
    let paths = program_paths(&root, b"HEADER").expect("the paths");
    assert_eq!(paths, ["sys.self", "sys/internal/a.self", "z.self"]);
    let none = program_paths(&root, b"HEADER, no body").expect("the paths");
    assert_eq!(none, Vec::<String>::new());

    let absent = root.join("absent");
    let refused = program_paths(&absent, b"HEADER").expect_err("no tree");
    assert!(
        matches!(&refused, HostTreeError::List { path, .. } if *path == absent),
        "{refused:?}"
    );
}
