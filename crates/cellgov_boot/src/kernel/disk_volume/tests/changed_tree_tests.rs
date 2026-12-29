//! A read of a file that changed after the volume was made.

use cellgov_lv1::{SectorSource, SectorSourceError};

use super::support::{fragments, pattern, put, tree, SMALL};
use super::DiskVolume;

/// The bytes of the file after the start, or `None` for a file that is gone,
/// and whether each of its three blocks still reads.
type Row<'a> = (&'a str, Option<&'a [u8]>, [bool; 3]);

#[test]
fn a_read_refuses_each_block_that_is_not_the_one_of_the_start() {
    let bytes = pattern(2 * 16384 + 100);
    let mut other = bytes.clone();
    other[16384] ^= 1;
    let rows: [Row<'_>; 3] = [
        (
            "other bytes with the same size",
            Some(&other),
            [true, false, true],
        ),
        ("shorter", Some(&bytes[..16384 + 7]), [true, false, false]),
        ("gone", None, [false, false, false]),
    ];
    for (row, after, reads) in rows {
        // The directories take the blocks at 40 and 44, d/changes those at 48
        // to 56, and d/stays the block at 60.
        let root = tree([("d/changes", &bytes[..]), ("d/stays", b"stays")]);
        let volume = DiskVolume::of_geometry(SMALL, &root).unwrap();
        let before = fragments(&volume, 40, 4 * 6);
        match after {
            Some(after) => put(&root, "d/changes", after),
            None => std::fs::remove_file(root.join("d/changes")).unwrap(),
        }
        let all = [true, true].into_iter().chain(reads).chain([true]);
        for (block, reads) in all.enumerate() {
            let mut now = vec![0; 16384];
            let result = volume.read(8 * (40 + 4 * block as u64), &mut now);
            let name = "d/changes".to_owned();
            let expected = match reads {
                true => Ok(()),
                false => Err(SectorSourceError::Changed { name }),
            };
            assert_eq!(result, expected, "{row}, block {block}");
            if reads {
                let at = 16384 * block;
                assert!(now == before[at..at + 16384], "{row}, block {block}");
            }
        }
    }
}
