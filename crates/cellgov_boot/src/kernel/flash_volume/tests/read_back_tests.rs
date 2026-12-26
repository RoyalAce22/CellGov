//! A reader that is independent of the generator finds each name and each
//! byte of a tree.

use std::collections::BTreeMap;

use super::support::{mount, pattern, tree, REGION};
use super::FlashVolume;

#[test]
fn an_independent_reader_finds_each_name_and_byte_of_a_tree() {
    let clusters = pattern(3 * 4096 + 17);
    let one = pattern(4096);
    let deep = "one-name-of-255-characters-".repeat(10)[..255].to_owned();
    let mut files: Vec<(String, Vec<u8>)> = [
        ("empty", &b""[..]),
        ("firmware.toml", b"the manifest"),
        ("sys/external/firmware.toml", b"a file as any other"),
        ("sys/external/libsysutil_a.sprx", &clusters),
        ("sys/external/libsysutil_b.sprx", &one),
        ("sys/external/libsysutil+.sprx", b"tail"),
        ("sys/external/with space.and.stops", b"stops"),
        ("upper/SYS/EXACT8_3.BIN", b"exact"),
        ("vsh/exactly13char", b"13"),
        ("vsh/no_names/", b""),
    ]
    .map(|(path, bytes)| (path.to_owned(), bytes.to_vec()))
    .to_vec();
    files.push((format!("vsh/{deep}"), b"255".to_vec()));
    // With "." and "..", the 128 entries fill one cluster, and the empty
    // entry that ends the list is in a second one.
    files.extend((0..126).map(|n| (format!("full/{n}"), vec![n as u8])));
    // More names than one cluster of a directory holds.
    files.extend((0..200).map(|n| (format!("many/file_number_{n}"), vec![n as u8; n + 1])));

    let root = tree(files.iter().map(|(p, b)| (p.as_str(), b.as_slice())));
    let volume = FlashVolume::of_tree(&root).unwrap();
    let reader = mount(&volume, REGION);
    assert_eq!(reader.entry_bits(), 16);
    let entries = reader.entries();
    // The map below would hide a path that the volume lists two times.
    assert_eq!(entries.len(), 343);
    let found: BTreeMap<String, Option<Vec<u8>>> = (entries.into_iter())
        .map(|entry| (entry.path, entry.content))
        .collect();

    let mut expected: BTreeMap<String, Option<Vec<u8>>> = files
        .into_iter()
        .filter(|(path, _)| path != "firmware.toml")
        .map(|(path, bytes)| match path.strip_suffix('/') {
            Some(directory) => (directory.to_owned(), None),
            None => (path, Some(bytes)),
        })
        .collect();
    for directory in [
        "full",
        "many",
        "sys",
        "sys/external",
        "upper",
        "upper/SYS",
        "vsh",
    ] {
        expected.insert(directory.to_owned(), None);
    }
    assert_eq!(expected.len(), 343);
    assert!(found.keys().eq(expected.keys()), "{:?}", found.keys());
    for (path, content) in &expected {
        assert!(found[path] == *content, "the content of {path}");
    }
}

#[test]
fn the_short_names_of_a_directory_take_their_tails_in_the_order_of_the_names() {
    let root = tree(
        [
            "LIBSYS~2.SPR",
            "PLAIN.TXT",
            // The host makes this file before "a+b", because a host can give
            // "a+b" the alias A_B~1.
            "a_b~1",
            "a+b",
            "a,b",
            "lib.sprx",
            "libsysutil_a.sprx",
            "libsysutil_b.sprx",
            "libsysutil_c.sprx",
            "lower.txt",
        ]
        .map(|name| (name, &b""[..])),
    );
    let volume = FlashVolume::of_tree(&root).unwrap();
    let names: Vec<(String, String)> = (mount(&volume, REGION).entries().into_iter())
        .map(|entry| {
            let short = String::from_utf8(entry.entry[..11].to_vec()).unwrap();
            (entry.path, short)
        })
        .collect();
    let expected = [
        ("LIBSYS~2.SPR", "LIBSYS~2SPR"),
        ("PLAIN.TXT", "PLAIN   TXT"),
        // The exact name of "a_b~1" keeps the tail 1 from the converted names.
        ("a+b", "A_B~2      "),
        ("a,b", "A_B~3      "),
        ("a_b~1", "A_B~1      "),
        ("lib.sprx", "LIB~1   SPR"),
        ("libsysutil_a.sprx", "LIBSYS~1SPR"),
        ("libsysutil_b.sprx", "LIBSYS~3SPR"),
        ("libsysutil_c.sprx", "LIBSYS~4SPR"),
        ("lower.txt", "LOWER   TXT"),
    ]
    .map(|(name, short)| (name.to_owned(), short.to_owned()));
    assert_eq!(names, expected);
}
