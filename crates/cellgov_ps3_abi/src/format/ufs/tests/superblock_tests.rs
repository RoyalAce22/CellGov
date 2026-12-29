use super::super::support::words;
use super::*;

#[test]
fn a_superblock_holds_each_field_at_its_offset_and_zeros_elsewhere() {
    let superblock = Superblock {
        fragments: 0x1_0000_0A00,
        data_fragments: 0x2_0000_0900,
        groups: 3,
        group_fragments: 0x400,
        group_inodes: 128,
        group_bytes: 0x1000,
        summary_fragment: 36,
        summary_bytes: 0x2000,
        total: Summary {
            directories: 5,
            free_blocks: 6,
            free_inodes: 7,
            free_fragments: 8,
        },
    };
    let bytes = superblock.to_bytes();
    assert_eq!(bytes.len(), 8192);
    let expected = [
        // fs_sblkno, fs_cblkno, fs_iblkno and fs_dblkno.
        (8, 20),
        (12, 24),
        (16, 28),
        (20, 36),
        // fs_ncg, fs_bsize, fs_fsize, fs_frag and fs_minfree.
        (44, 3),
        (48, 16384),
        (52, 4096),
        (56, 4),
        (60, 8),
        // fs_bmask, fs_fmask, fs_bshift, fs_fshift, fs_maxcontig, fs_maxbpg,
        // fs_fragshift, fs_fsbtodb and fs_sbsize.
        (72, 0xFFFF_C000),
        (76, 0xFFFF_F000),
        (80, 14),
        (84, 12),
        (88, 8),
        (92, 2048),
        (96, 2),
        (100, 3),
        (104, 4096),
        // fs_nindir, fs_inopb, fs_cssize, fs_cgsize, fs_ipg and fs_fpg.
        (116, 2048),
        (120, 64),
        (156, 0x2000),
        (160, 0x1000),
        (184, 128),
        (188, 0x400),
        // fs_clean is the second byte, and fs_old_flags the last one.
        (208, 0x0001_0080),
        // fs_maxbsize.
        (860, 16384),
        // fs_sblockloc and fs_cstotal.
        (1004, 65536),
        (1012, 5),
        (1020, 6),
        (1028, 7),
        (1036, 8),
        // fs_size, fs_dsize and fs_csaddr.
        (1080, 1),
        (1084, 0xA00),
        (1088, 2),
        (1092, 0x900),
        (1100, 36),
        // fs_avgfilesize and fs_avgfpdir.
        (1196, 16384),
        (1200, 64),
        // fs_flags, fs_contigsumsize and fs_maxsymlinklen.
        (1312, 2),
        (1316, 8),
        (1320, 120),
        // fs_maxfilesize, fs_qbmask, fs_qfmask and fs_magic.
        (1328, 0x8010),
        (1332, 0x0202_FFFF),
        (1340, 16383),
        (1348, 4095),
        (1372, 0x1954_0119),
    ];
    assert_eq!(words(&bytes), expected);
}
