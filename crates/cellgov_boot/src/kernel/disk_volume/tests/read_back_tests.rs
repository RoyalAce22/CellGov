//! A reader that is independent of the generator finds each name and each
//! byte of a tree. It also holds the maps and the counts of the volume to the
//! files and directories.

use std::collections::BTreeMap;

use cellgov_ps3_abi::lv1::disk_region::DEV_HDD0_REGION_SECTORS;
use cellgov_testkit::ufs::UfsEntry;

use super::geometry::Geometry;
use super::support::{mount, pattern, tree, SMALL};
use super::DiskVolume;

/// Holds `entries` to `files` and to the directories `directories`.
fn assert_tree(entries: Vec<UfsEntry>, files: &[(String, Vec<u8>)], directories: &[&str]) {
    let count = entries.len();
    let found: BTreeMap<String, Option<Vec<u8>>> = (entries.into_iter())
        .map(|entry| (entry.path, entry.content))
        .collect();
    let files = files.iter().map(|(path, bytes)| (path, Some(bytes)));
    let directories: Vec<String> = directories.iter().map(|&path| path.to_owned()).collect();
    let expected: BTreeMap<&String, Option<&Vec<u8>>> = files
        .chain(directories.iter().map(|path| (path, None)))
        .collect();
    // The maps would hide a path that the volume lists two times.
    assert_eq!(count, expected.len());
    assert!(found.keys().eq(expected.keys().copied()), "the paths");
    for (path, content) in expected {
        assert!(found[path].as_ref() == content, "the content of {path}");
    }
}

#[test]
fn an_independent_reader_finds_each_name_and_byte_of_a_tree() {
    let block = 16384;
    let direct = 12 * block;
    let single = direct + 2048 * block;
    let sizes = [
        1,
        4096,
        4097,
        block,
        block + 1,
        direct - block + 1,
        direct,
        direct + 1,
        single,
        single + 1,
    ];
    let mut files: Vec<(String, Vec<u8>)> = [
        ("empty", &b""[..]),
        ("game/CGOV00001/PARAM.SFO", b"a parameter file"),
        ("game/CGOV00001/USRDIR/EBOOT.BIN", b"a program"),
        ("home/00000001/a name with spaces.and.stops", b"stops"),
        ("home/00000001/\u{e9}\u{4e16}", b"not ASCII"),
    ]
    .map(|(path, bytes)| (path.to_owned(), bytes.to_vec()))
    .to_vec();
    files.extend(sizes.map(|size| (format!("sizes/{size}"), pattern(size))));
    // Each name of 255 bytes fills one of the 32 parts of a block, so the
    // directory needs an indirect block.
    let long = "n".repeat(252);
    files.extend((0..400).map(|n| (format!("long/{n:03}{long}"), Vec::new())));
    let root = tree(files.iter().map(|(p, b)| (p.as_str(), b.as_slice())));
    std::fs::create_dir(root.join("no_names")).unwrap();

    let volume = DiskVolume::of_tree(&root).unwrap();
    let entries = mount(&volume, DEV_HDD0_REGION_SECTORS).entries();
    let directories = [
        "",
        "game",
        "game/CGOV00001",
        "game/CGOV00001/USRDIR",
        "home",
        "home/00000001",
        "long",
        "no_names",
        "sizes",
    ];
    assert_tree(entries, &files, &directories);
}

#[test]
fn files_and_inodes_go_on_in_the_next_cylinder_group() {
    // 150 files need the inodes of two groups. The file "c" takes blocks of
    // the first two groups. The small files take blocks of the second group
    // and of later groups.
    let mut files = vec![("c".to_owned(), pattern(89 * 16384 + 9))];
    files.extend((0..150).map(|n| (format!("d/{n}"), vec![n as u8])));
    let root = tree(files.iter().map(|(p, b)| (p.as_str(), b.as_slice())));
    let volume = DiskVolume::of_geometry(SMALL, &root).unwrap();
    let entries = mount(&volume, SMALL.region_sectors).entries();
    assert_tree(entries, &files, &["", "d"]);
}

#[test]
fn each_size_of_region_gives_a_volume_that_mounts() {
    let files = [("a/b".to_owned(), pattern(10_000))];
    let root = tree([(files[0].0.as_str(), files[0].1.as_slice())]);
    // The regions of the layout test and two more. Together, their last
    // blocks have each length from 1 to 4 fragments.
    let fragments = [
        48, 512, 73_904, 73_905, 73_906, 73_914, 76_243, 76_244, 76_245, 76_247,
    ];
    for fragments in fragments {
        let geometry = Geometry::of_region(8 * fragments);
        let volume = DiskVolume::of_geometry(geometry, &root).unwrap();
        let entries = mount(&volume, geometry.region_sectors).entries();
        assert_tree(entries, &files, &["", "a"]);
    }
}
