use super::super::support::words;
use super::*;

#[test]
fn a_group_map_holds_each_field_and_each_free_part_and_zeros_elsewhere() {
    // The group has 23 blocks and 2 fragments of one more.
    let mut group = CylinderGroup::new(2, 128, 3, 2, 100, 94);
    group.set_free(36, 58, true);
    group.set_free(48, 5, false);
    assert_eq!(
        group.summary(),
        Summary {
            directories: 2,
            free_blocks: 12,
            free_inodes: 125,
            free_fragments: 5,
        }
    );
    let bytes = group.to_bytes();
    assert_eq!(bytes.len(), 16384);
    let expected = [
        // cg_magic, cg_cgx and cg_ndblk.
        (4, 0x0009_0255),
        (12, 2),
        (20, 94),
        // cg_cs.
        (24, 2),
        (28, 12),
        (32, 125),
        (36, 5),
        // cg_frsum: one run of 2 free fragments and one of 3.
        (60, 1),
        (64, 1),
        // cg_iusedoff, cg_freeoff, cg_nextfreeoff, cg_clustersumoff and
        // cg_clusteroff.
        (92, 168),
        (96, 184),
        (100, 236),
        (104, 196),
        (108, 232),
        // cg_nclusterblks, cg_niblk and cg_initediblk.
        (112, 23),
        (116, 128),
        (120, 128),
        // The used inodes.
        (168, 0x0700_0000),
        // The free fragments 36 to 47 and 53 to 93.
        (188, 0xF0FF_E0FF),
        (192, 0xFFFF_FF3F),
        // One run of 3 free blocks, and one of 8 or more.
        (208, 1),
        (228, 1),
        // The free blocks 9 to 11 and 14 to 22.
        (232, 0x00CE_7F00),
    ];
    assert_eq!(words(&bytes), expected);
    let mut last = CylinderGroup::new(0, 128, 0, 0, 96, 96);
    last.set_free(88, 8, true);
    assert_eq!(
        last.to_bytes()[200..204],
        u32::to_be_bytes(1),
        "a run of 2 free blocks at the end of the group"
    );
}

#[test]
fn the_initialized_inodes_are_whole_blocks_and_at_least_two() {
    for (inodes, used, initialized) in [(256, 0, 128), (256, 129, 192), (64, 0, 64)] {
        let bytes = CylinderGroup::new(0, inodes, used, 0, 96, 96).to_bytes();
        assert_eq!(bytes[120..124], u32::to_be_bytes(initialized), "{used}");
    }
}

#[test]
fn the_bytes_of_a_map_count_each_of_its_parts() {
    // The four parts are the inodes, the fragments, the runs and the blocks.
    let rows = [
        (128, 96, 180 + 16 + 12 + 32 + 3),
        (129, 100, 180 + 17 + 13 + 32 + 4),
    ];
    for (inodes, fragments, bytes) in rows {
        assert_eq!(cylinder_group_bytes(inodes, fragments), bytes, "{inodes}");
    }
}
