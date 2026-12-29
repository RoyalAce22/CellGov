//! A read of a file that changed after the volume was made.

use cellgov_lv1::{SectorSource, SectorSourceError};

use super::support::{pattern, put, sectors, tree};
use super::FlashVolume;

/// The bytes of the file after the start, or `None` for a file that is gone,
/// and whether each of its three clusters still reads.
type Row<'a> = (&'a str, Option<&'a [u8]>, [bool; 3]);

#[test]
fn a_read_refuses_each_cluster_that_is_not_the_one_of_the_start() {
    let bytes = pattern(2 * 4096 + 100);
    let mut other = bytes.clone();
    other[4096] ^= 1;
    let short = &bytes[..4096 + 7];
    let mut longer = bytes.clone();
    longer.extend([1, 2, 3]);
    let rows: [Row<'_>; 4] = [
        (
            "other bytes with the same size",
            Some(&other),
            [true, false, true],
        ),
        ("shorter", Some(short), [true, false, false]),
        ("longer", Some(&longer), [true, true, true]),
        ("gone", None, [false, false, false]),
    ];
    for (row, after, reads) in rows {
        // The directory d is cluster 2, d/changes 3 to 5 and d/stays 6.
        let root = tree([("d/changes", &bytes[..]), ("d/stays", b"stays")]);
        let volume = FlashVolume::of_tree(&root).unwrap();
        let before = sectors(&volume, 433, 8 * 5);
        match after {
            Some(after) => put(&root, "d/changes", after),
            None => std::fs::remove_file(root.join("d/changes")).unwrap(),
        }
        put(&root, "d/added", b"added");
        for (cluster, reads) in [true].into_iter().chain(reads).chain([true]).enumerate() {
            let mut now = vec![0; 4096];
            let result = volume.read(433 + 8 * cluster as u64, &mut now);
            let name = "d/changes".to_owned();
            let expected = match reads {
                true => Ok(()),
                false => Err(SectorSourceError::Changed { name }),
            };
            assert_eq!(result, expected, "{row}, cluster {cluster}");
            if reads {
                let at = 4096 * cluster;
                assert!(now == before[at..at + 4096], "{row}, cluster {cluster}");
            }
        }
    }
}

#[test]
fn a_file_that_the_host_cannot_read_is_unreadable_and_not_changed() {
    let root = tree([("a", &b"a"[..])]);
    let volume = FlashVolume::of_tree(&root).unwrap();
    std::fs::remove_file(root.join("a")).unwrap();
    // Windows refuses to open a directory as a file, and Unix refuses to
    // read one.
    std::fs::create_dir(root.join("a")).unwrap();
    let error = volume.read(433, &mut [0; 512]).unwrap_err();
    assert!(
        matches!(
            &error,
            SectorSourceError::Unreadable { name, reason } if name == "a" && !reason.is_empty()
        ),
        "{error}"
    );
}

#[test]
fn the_digest_refuses_a_file_of_another_size_than_the_walk_saw() {
    let root = tree([("a", &b"four"[..])]);
    for (row, size) in [("shorter", 5), ("longer", 3)] {
        let result = crate::kernel::host_tree::digest_file(&root, "a", size, 4096, &mut Vec::new());
        let error = result.expect_err(row);
        assert!(
            matches!(&error, SectorSourceError::Changed { name } if name == "a"),
            "{row}: {error}"
        );
    }
}
