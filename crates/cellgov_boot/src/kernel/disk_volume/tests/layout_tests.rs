//! The place of each structure of the volume, and what the volume depends
//! on.

use std::fs::{File, FileTimes};
use std::time::{Duration, SystemTime};

use cellgov_lv1::{SectorSource, SectorSourceError};

use super::geometry::{Geometry, DEV_HDD0};
use super::place::{place, RunContent};
use super::support::{file, fragments, mount, pattern, put, tree, SMALL};
use super::DiskVolume;

#[test]
fn a_group_is_as_large_as_its_map_and_the_last_group_allow() {
    // The fragments of the region, and the groups, the fragments and the
    // inodes of each group.
    let rows = [
        (48, (1, 48, 64)),
        (512, (1, 512, 256)),
        // The map of 73,904 fragments and 36,992 inodes has 16,384 bytes.
        (73_904, (1, 73_904, 36_992)),
        // A last group of 1 or 10 fragments has no room for its inodes, so
        // the groups are smaller.
        (73_905, (2, 71_636, 35_840)),
        (73_914, (2, 71_644, 35_840)),
        (73_904 + 2_339, (2, 73_900, 36_992)),
        (73_904 + 2_340, (2, 73_904, 36_992)),
        // The last group has 28 fragments, 578 blocks of inodes and 1 fragment
        // of data.
        (73_904 + 2_341, (2, 73_904, 36_992)),
    ];
    for (region, (groups, group_fragments, group_inodes)) in rows {
        let expected = Geometry {
            region_sectors: 8 * region + 7,
            fragments: region,
            groups,
            group_fragments,
            group_inodes,
        };
        assert_eq!(Geometry::of_region(8 * region + 7), expected, "{region}");
    }
    let expected = Geometry {
        region_sectors: 0x0DB1_4B90,
        fragments: 28_715_378,
        groups: 389,
        group_fragments: 73_904,
        group_inodes: 36_992,
    };
    assert_eq!(DEV_HDD0, expected);
}

#[test]
fn files_and_directories_take_rising_blocks_and_inodes_in_the_order_of_their_names() {
    let long = pattern(16384 + 1);
    let root = tree([
        ("Z", &b"upper case comes first"[..]),
        ("b/INNER/X", b"x"),
        ("b/Y", b"y"),
        ("a", &long),
        ("c", b"c"),
    ]);
    let volume = DiskVolume::of_geometry(SMALL, &root).unwrap();
    // The path, the inode, and the block counted from the first data block.
    let expected = [
        ("", 2, 0),
        ("Z", 3, 1),
        ("a", 4, 2),
        ("b", 5, 4),
        ("b/INNER", 7, 5),
        ("b/INNER/X", 9, 6),
        ("b/Y", 8, 7),
        ("c", 6, 8),
    ];
    let entries = mount(&volume, SMALL.region_sectors).entries();
    let found: Vec<(&str, u32, u64)> = (entries.iter())
        .map(|entry| {
            let first = u64::from_be_bytes(entry.inode[112..120].try_into().unwrap());
            (entry.path.as_str(), entry.number, (first - 40) / 4)
        })
        .collect();
    assert_eq!(found, expected);
    for entry in &entries {
        let mode: u16 = if entry.content.is_some() {
            0o100_777
        } else {
            0o040_777
        };
        assert_eq!(entry.inode[..2], mode.to_be_bytes(), "{}", entry.path);
        // The owner and the group, and the time stamps.
        assert_eq!(entry.inode[4..12], [0; 8], "{}", entry.path);
        assert_eq!(entry.inode[32..80], [0; 48], "{}", entry.path);
    }
    assert!(fragments(&volume, 40 + 4 * 2, 5)[..16385] == long);
}

#[test]
fn a_double_indirect_block_names_each_indirect_block_below_it() {
    let blocks = 12 + 2 * 2048 + 1;
    let placed = place(&[file("a", blocks * 16384)], DEV_HDD0).unwrap();
    let inode = placed.inodes[3];
    let [single, double, triple] = inode.indirect;
    assert_eq!((double, triple), (single + 4 * 2049, 0));
    let below = [double + 4, double + 4 + 4 * 2049];
    let run = placed.runs.iter().find(|run| run.first == double).unwrap();
    let pointers = below.into_iter().flat_map(u64::to_be_bytes).collect();
    assert_eq!(run.content, RunContent::Bytes(pointers));
    assert_eq!(inode.sectors, (blocks + 4) * 32);
}

#[test]
fn each_group_has_a_copy_of_the_superblock() {
    let root = tree([("a", &b"a"[..])]);
    let volume = DiskVolume::of_geometry(SMALL, &root).unwrap();
    let superblock = fragments(&volume, 16, 2);
    assert!(superblock.iter().any(|&byte| byte != 0));
    for group in 0..5 {
        let copy = fragments(&volume, 256 * group + 20, 2);
        assert!(copy == superblock, "{group}");
    }
}

#[test]
fn a_read_of_any_range_gives_the_bytes_of_the_whole_region() {
    let bytes = pattern(5 * 16384 + 1);
    let root = tree([("a", &b"a"[..]), ("b", &bytes), ("c/d", b"d")]);
    let volume = DiskVolume::of_geometry(SMALL, &root).unwrap();
    let mut whole = vec![0xEE; SMALL.region_sectors as usize * 512];
    volume.read(0, &mut whole).unwrap();
    // The last 5 sectors are after the volume.
    assert!(whole[whole.len() - 5 * 512..].iter().all(|&b| b == 0));
    let end = SMALL.region_sectors as usize;
    let ranges = [
        (0, 1),
        (127, 130),
        (128, 1),
        (159, 2),
        (321, 7),
        (383, 66),
        (end - 7, 7),
    ];
    for (start, count) in ranges {
        let mut read = vec![0xEE; count * 512];
        volume.read(start as u64, &mut read).unwrap();
        let expected = &whole[start * 512..(start + count) * 512];
        assert!(read == expected, "{start}, {count}");
    }
    let sector = SMALL.region_sectors;
    let rows = [
        (sector - 1, 1024, sector),
        (sector, 512, sector),
        (u64::MAX, 512, u64::MAX),
    ];
    for (start, bytes, sector) in rows {
        let past = Err(SectorSourceError::PastEnd { sector });
        assert_eq!(volume.read(start, &mut vec![0; bytes]), past, "{start}");
    }
}

#[test]
fn only_the_region_and_the_names_and_bytes_of_the_files_change_the_volume() {
    let files = [("b/c", &b"c"[..]), ("a", b"a"), ("b/d", b"d"), ("e", b"")];
    let volume = |geometry, root: &std::path::Path| {
        let volume = DiskVolume::of_geometry(geometry, root).unwrap();
        let mut bytes = vec![0; 2 * 256 * 4096];
        volume.read(0, &mut bytes).unwrap();
        (volume.identity(), bytes)
    };
    let first = volume(SMALL, &tree(files));

    let mut backwards = files;
    backwards.reverse();
    let second = tree(backwards);
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let file = File::options().write(true).open(second.join("a")).unwrap();
    file.set_times(FileTimes::new().set_modified(old)).unwrap();
    drop(file);
    assert!(volume(SMALL, &second) == first);

    let changes = [
        ("a", &b"A"[..]),
        ("a", b"a\0"),
        ("b/f", b""),
        ("e", b"e"),
        ("g/", b""),
    ];
    for (path, bytes) in changes {
        let changed = tree(files);
        put(&changed, path, bytes);
        assert_ne!(volume(SMALL, &changed).0, first.0, "{path}");
    }
    // A name with the same place and the same size.
    let renamed = tree([("b/c", &b"c"[..]), ("a", b"a"), ("b/d", b"d"), ("f", b"")]);
    assert_ne!(volume(SMALL, &renamed).0, first.0);
    let mut longer = SMALL;
    longer.region_sectors += 1;
    assert_ne!(volume(longer, &tree(files)).0, first.0);
}
